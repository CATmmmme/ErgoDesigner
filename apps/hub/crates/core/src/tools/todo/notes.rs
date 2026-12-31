//! 할 일 관리 메모 저장소(1.19.0) — 원본 core/todo_notes.py. 일정 저장소의 파일 잠금·필드별 저장·조건부 되돌리기를 함께 쓴다.
//! 할 일/일정/회의 항목으로 만들지 않으므로 달력·알람·보고서에 들어가지 않는다. 자료 자리: `<할 일 데이터>/todo_notes/<id>.json`, `notes_projects.json`(메모 폴더 밖 — 옛 판이 메모로 읽지 않게).

use std::collections::BTreeSet;
use std::path::PathBuf;

use chrono::NaiveDateTime;
use serde_json::{json, Value};

use super::fsio::{self, read_json, write_json_if_changed, ReadJson};
use super::rng::{uuid4_hex, Rng};
use super::schedule::{new_id, py_str, valid_id, valid_id_v, ItemKind, ItemStore};
use super::{jstr, s_of, truthy, Error, Obj, Res};

pub const KIND: &str = "note";
pub const DATA_REL: &str = "todo_notes";
pub const TITLE_MAX: usize = 200;
pub const BODY_MAX: usize = 20000;
pub const FIELDS: [&str; 14] = ["title", "body", "label", "deleted", "x", "y", "w", "h", "z", "schema", "collapsed", "links", "project", "note"];
/// 노트 카드(사용자 2026-12-30 "노트를 메모에 카드로 불러오거나")의 칸 `note`: `{path(볼트 기준), vault(이름), print(글 지문)}`. 노트 본문은 담지 않는다 — 본문(`body`)에는 `[제목](ergo://note/…)` 링크 한 줄만 두어
/// 이 칸을 모르는 옛 판에서도 눌러 갈 수 있는 보통 메모로 보인다(옛 판은 모르는 칸을 그대로 보존한다).
pub const NOTE_KEYS: [&str; 3] = ["path", "vault", "print"];
pub const NOTE_SIZE: (f64, f64) = (240.0, 160.0);
pub const PROJECTS_FILE: &str = "notes_projects.json";
/// 격자 한 칸 [사용자 2026-11-06] (옛 8)
pub const GRID: f64 = 16.0;
pub const SIZE: (f64, f64) = (224.0, 160.0);
pub const MIN_SIZE: (f64, f64) = (96.0, 64.0);

fn f64_of(v: Option<&Value>, default: f64) -> Result<f64, String> {
    match v {
        None => Ok(default),
        Some(Value::Number(n)) => n.as_f64().ok_or_else(|| "수가 아님".to_string()),
        Some(Value::String(s)) => s.trim().parse::<f64>().map_err(|_| "수가 아님".to_string()),
        Some(Value::Bool(b)) => Ok(*b as i64 as f64),
        Some(_) => Err("수가 아님".into()),
    }
}

/// 원본 `snap` — 격자에 맞춘다(`floor(v/grid+.5)*grid`), 유한하지 않으면 오류
pub fn snap(value: f64, minimum: Option<f64>, grid: f64) -> Result<f64, String> {
    if !value.is_finite() {
        return Err("유한한 좌표가 필요합니다".into());
    }
    let v = (value / grid + 0.5).floor() * grid;
    Ok(minimum.map_or(v, |m| v.max(m)))
}

/// 원본 `geometry` — 자리·크기를 격자에 맞춰 `[x,y,w,h]`(`grid` 가 거짓이면 x·y 는 그대로 f64)
pub fn geometry(item: &Obj, grid: bool) -> Result<[f64; 4], String> {
    let x = snap(f64_of(item.get("x"), 0.0)?, None, GRID)?;
    let y = snap(f64_of(item.get("y"), 0.0)?, None, GRID)?;
    let w = snap(f64_of(item.get("w"), SIZE.0)?, Some(MIN_SIZE.0), GRID)?;
    let h = snap(f64_of(item.get("h"), SIZE.1)?, Some(MIN_SIZE.1), GRID)?;
    if grid {
        Ok([x, y, w, h])
    } else {
        Ok([f64_of(item.get("x"), 0.0)?, f64_of(item.get("y"), 0.0)?, w, h])
    }
}

/// 격자에 맞춘 값은 파이썬에서 정수(`floor(..)*grid`)라 정수로 쓴다 — 파일 모양이 같게.
fn gnum(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 9.0e15 {
        json!(v as i64)
    } else {
        super::jnum(v)
    }
}

pub fn geo_obj(g: [f64; 4]) -> Obj {
    let mut o = Obj::new();
    for (k, v) in ["x", "y", "w", "h"].iter().zip(g) {
        o.insert((*k).into(), gnum(v));
    }
    o
}

fn overlap(a: &[f64; 4], o: &[f64; 4]) -> bool {
    a[0] < o[0] + o[2] && o[0] < a[0] + a[2] && a[1] < o[1] + o[3] && o[1] < a[1] + a[3]
}

/// 자리 없는 옛 메모만 빈 격자 칸에 배치한다. 기존 자리는 보존한다. `{id: 자리}`(id 순).
pub fn placements(items: &[Obj]) -> Vec<(String, [f64; 4])> {
    let (mut occupied, mut missing): (Vec<[f64; 4]>, Vec<&Obj>) = (vec![], vec![]);
    for item in items {
        let valid = item.contains_key("x") && item.contains_key("y");
        match geometry(item, true) {
            Ok(g) if valid => occupied.push(g),
            _ => missing.push(item),
        }
    }
    missing.sort_by(|a, b| s_of(a, "id").cmp(s_of(b, "id")));
    let mut changes = vec![];
    for item in missing {
        let mut rows: Vec<f64> = vec![0.0];
        rows.extend(occupied.iter().filter_map(|o| snap(o[1] + o[3] + 16.0, None, GRID).ok()));
        rows.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        rows.dedup();
        let g = rows
            .iter()
            .flat_map(|y| (0..4).map(move |x| [snap(x as f64 * 240.0, None, GRID).unwrap_or(0.0), *y, SIZE.0, SIZE.1]))
            .find(|g| !occupied.iter().any(|o| overlap(g, o)))
            .unwrap_or([0.0, 0.0, SIZE.0, SIZE.1]);
        changes.push((s_of(item, "id").to_string(), g));
        occupied.push(g);
    }
    changes
}

fn cut_chars(s: String, n: usize) -> String {
    s.chars().take(n).collect()
}
fn or_empty(v: Option<&Value>) -> String {
    match v {
        Some(x) if truthy(x) => py_str(Some(x)),
        _ => String::new(),
    }
}

/// 원본 `normalize` — 모르는 필드는 보존
pub fn normalize(data: &Value, stem: Option<&str>) -> Option<Obj> {
    let data = data.as_object()?;
    if !valid_id_v(data.get("id")) || stem.is_some_and(|s| s != s_of(data, "id")) {
        return None;
    }
    let mut out = data.clone();
    let schema = if data.get("schema") == Some(&json!(2)) { 2 } else { 1 };
    out.insert("schema".into(), json!(schema));
    out.insert("title".into(), jstr(cut_chars(or_empty(data.get("title")), TITLE_MAX)));
    out.insert("body".into(), jstr(cut_chars(or_empty(data.get("body")), BODY_MAX + if schema == 2 { TITLE_MAX + 4 } else { 0 })));
    out.insert("deleted".into(), Value::Bool(data.get("deleted") == Some(&Value::Bool(true))));
    if let Some(c) = data.get("collapsed") {
        out.insert("collapsed".into(), Value::Bool(c == &Value::Bool(true)));
    }
    if let Some(l) = data.get("links") {
        let me = s_of(data, "id");
        let set: BTreeSet<String> = l.as_array().map(|a| a.iter().filter_map(Value::as_str).filter(|v| valid_id(v) && *v != me).map(str::to_string).collect()).unwrap_or_default();
        out.insert("links".into(), Value::Array(set.into_iter().map(Value::String).collect()));
    }
    if !out.get("label").and_then(Value::as_str).is_some_and(|l| !l.is_empty()) {
        out.remove("label");
    }
    if out.get("note").is_some_and(|n| !n.get("path").and_then(Value::as_str).is_some_and(|p| !p.is_empty())) {
        out.remove("note");
    }
    for key in ["x", "y", "w", "h"] {
        if out.contains_key(key) {
            let mut one = Obj::new();
            one.insert(key.into(), out[key].clone());
            match geometry(&one, !matches!(key, "x" | "y")) {
                Ok(g) => {
                    let i = ["x", "y", "w", "h"].iter().position(|k| *k == key).unwrap_or(0);
                    out.insert(key.into(), gnum(g[i]));
                }
                Err(_) => {
                    out.remove(key);
                }
            }
        }
    }
    let z_ok = match out.get("z") {
        None => true,
        Some(Value::Number(n)) => n.as_f64().is_some_and(f64::is_finite),
        Some(Value::Bool(_)) => true,
        Some(_) => false,
    };
    if !z_ok {
        out.remove("z");
    }
    Some(out)
}

pub fn stamp(now: NaiveDateTime) -> String {
    now.format("%Y-%m-%dT%H:%M:%S%.6f").to_string()
}

pub fn new_note(title: &str, body: &str, now: NaiveDateTime, rng: &mut dyn Rng, taken: &[String], project: Option<&str>) -> Option<Obj> {
    let st = stamp(now);
    normalize(
        &json!({"id": new_id(ItemKind::Note, now, rng, taken), "title": title, "body": body, "created": st, "updated": st, "project": project}),
        None,
    )
}

pub fn project_id(item: &Obj, projects: &[Obj]) -> Option<String> {
    let v = item.get("project")?.as_str()?;
    projects.iter().any(|p| s_of(p, "id") == v).then(|| v.to_string())
}

pub fn project_name_error(name: &str, projects: &[Obj], iid: Option<&str>) -> Option<String> {
    if name.is_empty() || name.chars().count() > TITLE_MAX {
        return Some(format!("프로젝트 이름은 1~{TITLE_MAX}자로 적으세요"));
    }
    if name == "전체" || name == "미분류" || projects.iter().any(|p| s_of(p, "name") == name && Some(s_of(p, "id")) != iid) {
        return Some("이미 쓰는 프로젝트 이름입니다".into());
    }
    None
}

fn num_or0(n: &Obj, k: &str) -> f64 {
    n.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

/// 노트 카드 칸을 받은 값에서 아는 글자 칸만 추려 만든다(경로가 없으면 None)
pub fn note_ref(v: &Value) -> Option<Value> {
    v.get("path").and_then(Value::as_str).filter(|p| !p.is_empty())?;
    Some(Value::Object(NOTE_KEYS.iter().filter_map(|k| Some(((*k).to_string(), jstr(v.get(*k)?.as_str()?.to_string())))).collect()))
}

/// 본문에서 낱말 모두가 들어 있는 메모(`deleted` 가 같은 것) — 위→아래·왼→오른 순
pub fn search(items: &[Obj], query: &str, deleted: bool) -> Vec<Obj> {
    let q = query.to_lowercase();
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut found: Vec<Obj> = items.iter().filter(|n| (n.get("deleted") == Some(&Value::Bool(true))) == deleted && words.iter().all(|w| s_of(n, "body").to_lowercase().contains(w))).cloned().collect();
    found.sort_by(|a, b| {
        num_or0(a, "y")
            .partial_cmp(&num_or0(b, "y"))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(num_or0(a, "x").partial_cmp(&num_or0(b, "x")).unwrap_or(std::cmp::Ordering::Equal))
            .then(s_of(a, "id").cmp(s_of(b, "id")))
    });
    found
}

/// 할 일 데이터 자리/todo_notes/<id>.json. 읽기만 할 때 폴더를 만들지 않는다.
#[derive(Debug, Clone)]
pub struct Store {
    pub items: ItemStore,
    pub projects_path: PathBuf,
}

impl Store {
    pub fn new(data_dir: impl Into<PathBuf>) -> Store {
        let items = ItemStore::new(ItemKind::Note, data_dir);
        let projects_path = items.data_dir.join(PROJECTS_FILE);
        Store { items, projects_path }
    }

    fn projects_data(&self) -> Res<Obj> {
        let bad = || Error::Value("프로젝트 목록을 읽을 수 없습니다".into());
        let data = match read_json(&self.projects_path)? {
            ReadJson::Missing => return Ok(json!({"schema": 1, "projects": []}).as_object().cloned().unwrap_or_default()),
            ReadJson::Broken => return Err(Error::Io(std::io::Error::other("프로젝트 목록을 읽을 수 없습니다"))),
            ReadJson::Ok(v) => v,
        };
        let o = data.as_object().ok_or_else(bad)?;
        if o.get("schema") != Some(&json!(1)) {
            return Err(bad());
        }
        let list = o.get("projects").and_then(Value::as_array).ok_or_else(bad)?;
        let mut ids = BTreeSet::new();
        for p in list {
            let p = p.as_object().ok_or_else(bad)?;
            if !valid_id_v(p.get("id")) || !ids.insert(s_of(p, "id").to_string()) || !p.get("name").and_then(Value::as_str).is_some_and(|n| !n.trim().is_empty()) {
                return Err(bad());
            }
        }
        Ok(o.clone())
    }

    pub fn load_projects(&self) -> Res<Vec<Obj>> {
        Ok(self.projects_data()?.get("projects").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_object).cloned().collect()).unwrap_or_default())
    }

    /// 프로젝트 만들기(`iid` 없음)·이름 바꾸기(`iid`, `name`)·지우기(`delete`) — 프로젝트 id
    pub fn change_project(&self, name: Option<&str>, iid: Option<&str>, delete: bool, rng: &mut dyn Rng) -> Res<Option<String>> {
        let _l = fsio::lock(&self.projects_path)?;
        let mut data = self.projects_data()?;
        let mut projects: Vec<Value> = data.get("projects").and_then(Value::as_array).cloned().unwrap_or_default();
        let pos = iid.and_then(|i| projects.iter().position(|p| p.get("id").and_then(Value::as_str) == Some(i)));
        if iid.is_some() && pos.is_none() {
            return Err(Error::Value("프로젝트가 이미 지워졌습니다".into()));
        }
        let mut out_id = iid.map(str::to_string);
        if delete {
            if let Some(p) = pos {
                projects.remove(p);
            }
        } else {
            let name = name.unwrap_or("").trim().to_string();
            let objs: Vec<Obj> = projects.iter().filter_map(Value::as_object).cloned().collect();
            if let Some(e) = project_name_error(&name, &objs, iid) {
                return Err(Error::Value(e));
            }
            match pos {
                None => {
                    let id = format!("p{}", uuid4_hex(rng));
                    projects.push(json!({"id": id, "name": name}));
                    out_id = Some(id);
                }
                Some(p) => {
                    if let Some(o) = projects[p].as_object_mut() {
                        o.insert("name".into(), jstr(name));
                    }
                }
            }
        }
        data.insert("projects".into(), Value::Array(projects));
        write_json_if_changed(&self.projects_path, &Value::Object(data))?;
        Ok(out_id)
    }

    pub fn path(&self, iid: &str) -> Res<PathBuf> {
        self.items.path(iid)
    }
    pub fn load_all(&self) -> (Vec<Obj>, Vec<String>) {
        self.items.load_all()
    }
    pub fn load(&self, iid: &str) -> Option<Obj> {
        self.items.load(iid)
    }

    pub fn save_fields(&self, item: &Obj, fields: &[&str], now: NaiveDateTime) -> Res<Obj> {
        if fields.iter().any(|f| !FIELDS.contains(f)) {
            return Err(Error::Value("메모 필드가 틀렸습니다".into()));
        }
        self.items.save_fields(item, fields, None, now)
    }

    /// 첫 캔버스 읽기: 잠금 안에서 최신 제목을 옮기고 없는 자리만 채운다.
    pub fn prepare(&self, now: NaiveDateTime) -> Res<()> {
        let (items, _) = self.load_all();
        let places = placements(&items);
        for item in &items {
            let place = places.iter().find(|(i, _)| i == s_of(item, "id")).map(|(_, g)| *g);
            if s_of(item, "title").is_empty() && place.is_none() {
                continue;
            }
            let p = self.path(s_of(item, "id"))?;
            let _l = fsio::lock(&p)?;
            let Some(cur) = self.load(s_of(item, "id")) else { continue };
            let mut values = Obj::new();
            if !s_of(&cur, "title").is_empty() {
                let heading = format!("# {}", s_of(&cur, "title"));
                let body = s_of(&cur, "body");
                values.insert("schema".into(), json!(2));
                values.insert("title".into(), jstr(""));
                let nb = if body == heading || body.starts_with(&format!("{heading}\n")) { body.to_string() } else { format!("{heading}\n\n{body}") };
                values.insert("body".into(), jstr(nb));
            }
            if let Some(g) = place {
                if !(cur.contains_key("x") && cur.contains_key("y")) {
                    for (k, v) in geo_obj(g) {
                        values.insert(k, v);
                    }
                }
            }
            if !values.is_empty() {
                let mut merged = cur.clone();
                for (k, v) in &values {
                    merged.insert(k.clone(), v.clone());
                }
                let keys: Vec<&str> = values.keys().map(String::as_str).collect();
                self.save_fields(&merged, &keys, now)?;
            }
        }
        Ok(())
    }

    /// 되돌리기 — 파일 상태가 `expect` 와 같을 때만. `z`(맨 앞) 가 `fields` 에 없으면 맨 앞으로 올린다(`z_ns`).
    pub fn put_fields(&self, want: &Obj, expect: Option<&Obj>, fields: &[&str], now: NaiveDateTime, z_ns: u64) -> Res<bool> {
        if fields.iter().any(|f| !FIELDS.contains(f)) {
            return Err(Error::Value("메모 필드가 틀렸습니다".into()));
        }
        let p = self.path(s_of(want, "id"))?;
        let _l = fsio::lock(&p)?;
        let (Some(cur), Some(expect)) = (self.load(s_of(want, "id")), expect) else { return Ok(false) };
        if fields.contains(&"links") {
            let ls = want.get("links").and_then(Value::as_array).cloned().unwrap_or_default();
            if ls.iter().any(|v| v.as_str().is_none_or(|i| self.load(i).is_none())) {
                return Ok(false);
            }
        }
        let mut w = want.clone();
        w.insert("updated".into(), jstr(stamp(now)));
        let mut e = expect.clone();
        match cur.get("updated") {
            Some(u) => e.insert("updated".into(), u.clone()),
            None => e.remove("updated"),
        };
        let mut fl: Vec<&str> = fields.to_vec();
        fl.push("updated");
        if !fields.contains(&"z") {
            w.insert("z".into(), json!(z_ns));
            match cur.get("z") {
                Some(z) => e.insert("z".into(), z.clone()),
                None => e.remove("z"),
            };
            fl.push("z");
        }
        self.items.put_fields(&w, Some(&e), &fl)
    }

    /// 파일 잠금 안에서 확인창을 열 때의 삭제 상태·프로젝트와 대조한다.
    pub fn purge(&self, iid: &str, expected: Option<&Obj>, now: NaiveDateTime) -> Res<bool> {
        let p = self.path(iid)?;
        {
            let _l = fsio::lock(&p)?;
            if std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink()) {
                return Ok(false);
            }
            let Some(cur) = self.load(iid) else { return Ok(false) };
            if cur.get("deleted") != Some(&Value::Bool(true)) {
                return Ok(false);
            }
            if let Some(ex) = expected {
                if ["deleted", "project"].iter().any(|k| cur.get(*k) != ex.get(*k)) {
                    return Ok(false);
                }
            }
            std::fs::remove_file(&p)?;
        }
        // 영구 삭제한 카드로 향하는 연결도 제거. 되살릴 수 있는 삭제는 links 를 그대로 둔다.
        let (items, _) = self.load_all();
        for item in &items {
            let has = |o: &Obj| o.get("links").and_then(Value::as_array).is_some_and(|a| a.iter().any(|v| v.as_str() == Some(iid)));
            if !has(item) {
                continue;
            }
            let ip = self.path(s_of(item, "id"))?;
            let _l = fsio::lock(&ip)?;
            if let Some(cur) = self.load(s_of(item, "id")) {
                if has(&cur) {
                    let mut n = cur.clone();
                    let ls: Vec<Value> = cur.get("links").and_then(Value::as_array).map(|a| a.iter().filter(|v| v.as_str() != Some(iid)).cloned().collect()).unwrap_or_default();
                    n.insert("links".into(), Value::Array(ls));
                    self.save_fields(&n, &["links"], now)?;
                }
            }
        }
        Ok(true)
    }

    /// 폴링 비교용 — 프로젝트 파일 + 메모 파일들
    pub fn snapshot(&self) -> Vec<(String, u128, u64)> {
        let mut out = vec![];
        if let Some((m, s)) = fsio::mtime_size(&self.projects_path) {
            out.push((PROJECTS_FILE.to_string(), m, s));
        }
        let mut files: Vec<(String, u128, u64)> = vec![];
        if let Ok(rd) = std::fs::read_dir(self.items.dir()) {
            for e in rd.filter_map(Result::ok) {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.ends_with(".json") && e.path().is_file() {
                    if let Some((m, s)) = fsio::mtime_size(&e.path()) {
                        files.push((n, m, s));
                    }
                }
            }
        }
        files.sort();
        out.extend(files);
        out
    }
}
