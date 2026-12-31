//! 계산기 팩의 계산 파일(R0768, 처음은 R0762): 한 건 = JSON 파일 하나, 그 PC 의 앱 로컬 자료 폴더 `<로컬>/calc/<id>.json`. 볼트·동기화 폴더에 두지 않는다(사용자 R0762 8단계).
//! 설계 원본: Odyssey `work/engineer/ergodesigner/팩-화면-설계.md` 규칙 7. 파일은 봉투 `{tool, format, name, list, data}` 이고 앱은 봉투만 안다 —
//! `data` 는 팩 화면의 상태(풀이하지 않고 그대로 보관), `list` 는 목록에 보일 글 `[{label, text, tone?}]`, `format` 은 그 화면의 자료 판이다. `rev` = 이름·data 의 sha256(`list` 는 뺀다).
//! 이름은 파일 이름으로 쓰지 않고, id 는 앱이 만든 글자만 받는다. 아무것도 지우지 않는다 — 지우기는 `_지운것/` 로 옮기기다.
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{SystemTime, UNIX_EPOCH},
};

/// 파일 하나의 상한(쓰기·읽기).
pub const MAX_BYTES: u64 = 1 << 20;
/// 이름 글자 수 상한 `[AI 제안, 리더 승인 2026-12-28]`.
pub const MAX_NAME: usize = 200;
/// 목록에 보일 칸 수와 칸 글의 글자 수 상한(설계 3단계 `state@1`).
pub const MAX_LIST: usize = 4;
pub const MAX_LIST_TEXT: usize = 200;
/// 지운 것을 옮겨 두는 폴더(같은 자리).
pub const TRASH: &str = "_지운것";
/// 옛 LM 계산 폴더(0.1.13 까지)와, 변환한 뒤 원본을 남겨 두는 이름.
pub const OLD_DIR: &str = "lmcalc";
pub const OLD_KEPT: &str = "lmcalc-옛판";

/// 쓰기(rev 대조 → 바꿔치기)와 옮기기를 한 번에 하나만.
// shortcut: 프로세스 안만 막는다(다른 프로세스는 앱의 단일 인스턴스가 막음). 여러 프로세스가 같은 폴더를 쓰게 되면 파일 잠금으로 넓힌다.
static LOCK: Mutex<()> = Mutex::new(());

/// 저장 폴더. 만들지 않는다(처음 쓸 때 만든다).
pub struct CalcStore<'a> {
    pub dir: &'a Path,
}

/// 쓸 내용(봉투).
pub struct Write<'a> {
    pub tool: &'a str,
    pub format: u64,
    pub name: &'a str,
    pub list: &'a Value,
    pub data: &'a Value,
}

/// id 는 앱이 만든 모양만 받는다(`lm-` 은 옛 LM 계산에서 이어진 것) — 경로 구분자·`.` 이 못 들어오고 머리 때문에 Windows 장치 이름과도 안 겹친다.
pub fn id_ok(id: &str) -> bool {
    id.len() <= 64 && ["calc-", "lm-"].iter().any(|head| id.strip_prefix(head).is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')))
}

fn io_err(path: &Path, e: &io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// 판: 이름과 `data` 전체 — 연 뒤 목록 글만 고쳐 쓴 것이 다른 창의 다음 편집을 '다른 곳에서 바뀜' 으로 만들지 않게. 읽지 못하는 파일은 바이트 그대로.
fn rev_of(bytes: &[u8]) -> String {
    let content = parse(bytes).ok().and_then(|v| serde_json::to_vec(&(&v["name"], &v["data"])).ok());
    format!("{:x}", Sha256::digest(content.as_deref().unwrap_or(bytes)))
}

fn millis(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)).unwrap_or(0)
}

/// 파일 바이트와 고친 시각. 없으면 `None`. 일반 파일만(링크·폴더 거절), 상한까지만 읽는다.
fn load(path: &Path) -> Result<Option<(Vec<u8>, SystemTime)>, String> {
    let meta = match fs::symlink_metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err(path, &e)),
    };
    if !meta.is_file() {
        return Err("계산 파일이 일반 파일이 아닙니다".into());
    }
    let mut bytes = Vec::new();
    File::open(path).map_err(|e| io_err(path, &e))?.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|e| io_err(path, &e))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!("계산 파일이 너무 큽니다(상한 {MAX_BYTES} 바이트)"));
    }
    Ok(Some((bytes, meta.modified().unwrap_or(UNIX_EPOCH))))
}

/// 봉투의 모양을 본다. `data` 의 속은 보지 않고, 모르는 키는 무시한다.
fn check(v: &Value) -> Result<(), String> {
    if !v["tool"].as_str().is_some_and(|t| !t.is_empty() && t.len() <= 64) || !v["format"].as_u64().is_some_and(|f| f >= 1) {
        return Err("이 앱이 모르는 모양의 계산 파일입니다".into());
    }
    let name = v["name"].as_str().ok_or("이름이 없습니다")?;
    if name.chars().count() > MAX_NAME {
        return Err(format!("이름이 너무 깁니다(최대 {MAX_NAME}자)"));
    }
    if !v["data"].is_object() {
        return Err("계산 파일에 내용(data)이 없습니다".into());
    }
    let short = |c: &Value, key: &str| c[key].as_str().is_some_and(|s| s.chars().count() <= MAX_LIST_TEXT);
    if !v["list"].as_array().is_some_and(|l| l.len() <= MAX_LIST && l.iter().all(|c| short(c, "label") && short(c, "text"))) {
        return Err(format!("목록에 보일 글은 최대 {MAX_LIST}칸, 한 칸 {MAX_LIST_TEXT}자입니다"));
    }
    Ok(())
}

fn parse(bytes: &[u8]) -> Result<Value, String> {
    let root: Map<String, Value> = serde_json::from_slice(bytes).map_err(|e| format!("JSON 이 아닙니다: {e}"))?;
    let v = Value::Object(root);
    check(&v)?;
    Ok(v)
}

/// 옛 LM 계산 파일(`{version:1, name, data:{version:1|2, tool?, input, summary, draft?}}`) → 새 봉투. 도구 표시가 없으면 THK(`lm_calc`)의 것이다.
fn convert(bytes: &[u8]) -> Result<Value, String> {
    let old: Value = serde_json::from_slice(bytes).map_err(|e| format!("JSON 이 아닙니다: {e}"))?;
    let data = &old["data"];
    let want = if data.get("tool").is_some() { 2 } else { 1 };
    if old["version"] != 1 || data["version"] != want || !data["input"].is_object() || !data["summary"].is_object() {
        return Err("모르는 판의 옛 계산 파일입니다".into());
    }
    let tool = if want == 2 { data["tool"].as_str().ok_or("도구 표시가 글이 아닙니다")? } else { "lm_calc" };
    let mut state = json!({"input": data["input"]});
    if let Some(draft) = data.get("draft") {
        state["draft"] = draft.clone();
    }
    let s = &data["summary"];
    let cell = |label: &str, key: &str| s[key].as_str().filter(|t| !t.is_empty()).map(|t| json!({"label": label, "text": t.chars().take(MAX_LIST_TEXT).collect::<String>()}));
    let mut list: Vec<Value> = [cell("형번", "model"), cell("판정", "verdict")].into_iter().flatten().collect();
    if let Some(mut order) = cell("주문 형번", "order") {
        if s["complete"] == json!(false) {
            order["tone"] = json!("warn");
        }
        list.push(order);
    }
    let v = json!({"tool": tool, "format": 1, "name": old["name"], "list": list, "data": state});
    check(&v)?;
    Ok(v)
}

/// 옛 LM 계산을 한 번 옮긴다(앱이 켜질 때): `<로컬>/lmcalc` → `<로컬>/calc`, 원본 폴더는 `lmcalc-옛판` 으로 남긴다. id 는 그대로라 문서의 요약과 이어진다.
/// 모르는 모양의 파일은 고치지 않고 그대로 복사해 목록에 '읽을 수 없음' 으로 보이게 한다. 못 옮긴 것이 있어도 나머지는 끝까지 옮기고, 원본 폴더를 그 자리에 두어 다음에 다시 한다 — 이미 옮긴 것(지운 것 포함)은 덮지 않는다.
/// 돌려주는 값 = 옮긴 파일 수(옛 폴더가 없으면 0).
pub fn migrate(local: &Path) -> Result<usize, String> {
    let old = local.join(OLD_DIR);
    let entries = match fs::read_dir(&old) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(io_err(&old, &e)),
    };
    let dir = local.join("calc");
    let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let (mut moved, mut failed) = (0, Vec::new());
    for entry in entries {
        let path = entry.map_err(|e| io_err(&old, &e))?.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()).filter(|n| n.strip_suffix(".json").is_some_and(id_ok)) else { continue };
        let to = dir.join(name);
        if fs::symlink_metadata(&to).is_ok() || fs::symlink_metadata(dir.join(TRASH).join(name)).is_ok() {
            continue;
        }
        fs::create_dir_all(&dir).map_err(|e| io_err(&dir, &e))?;
        match move_one(&path, &to) {
            Ok(()) => moved += 1,
            Err(e) => failed.push(e),
        }
    }
    if let Some(first) = failed.first() {
        return Err(format!("{}개를 못 옮겼습니다({first})", failed.len()));
    }
    let mut kept = local.join(OLD_KEPT);
    for n in 2.. {
        if fs::symlink_metadata(&kept).is_err() {
            break;
        }
        kept = local.join(format!("{OLD_KEPT}-{n}"));
    }
    fs::rename(&old, &kept).map_err(|e| io_err(&old, &e))?;
    Ok(moved)
}

/// 옛 계산 파일 하나를 새 자리에 쓴다. 읽지 못하면(잠김·권한) 아무것도 쓰지 않는다 — 다음에 다시 할 수 있게.
fn move_one(from: &Path, to: &Path) -> Result<(), String> {
    let size = fs::metadata(from).map_err(|e| io_err(from, &e))?.len();
    let bytes = fs::read(from).map_err(|e| io_err(from, &e))?;
    let when = fs::metadata(from).and_then(|m| m.modified()).ok();
    let made = (size <= MAX_BYTES).then(|| convert(&bytes).ok()).flatten().and_then(|v| serde_json::to_vec(&v).ok()).filter(|b| b.len() as u64 <= MAX_BYTES);
    pad_file::write_atomic(to, made.as_ref().unwrap_or(&bytes)).map_err(|e| format!("{}: {e}", to.display()))?;
    // 목록의 '고친 때' 를 잇는다. 시각을 못 적어도 내용은 옮겨졌다.
    if let Some(when) = when {
        let _ = File::options().write(true).open(to).and_then(|f| f.set_modified(when));
    }
    Ok(())
}

impl CalcStore<'_> {
    fn path(&self, id: &str) -> Result<PathBuf, String> {
        if !id_ok(id) {
            return Err(format!("계산 파일 id 가 아닙니다: {id:?}"));
        }
        Ok(self.dir.join(format!("{id}.json")))
    }

    /// `[{id, name, modified_ms, tool, format, list}]` 최근 것 먼저. 못 읽는 파일은 `{id, name, modified_ms, error}`(이름은 id).
    pub fn list(&self) -> Result<Value, String> {
        let entries = match fs::read_dir(self.dir) {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(json!([])),
            Err(e) => return Err(io_err(self.dir, &e)),
        };
        let mut items: Vec<(u64, String, Value)> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| io_err(self.dir, &e))?;
            let file = entry.file_name();
            let Some(id) = file.to_str().and_then(|n| n.strip_suffix(".json")).filter(|id| id_ok(id)) else { continue };
            let when = entry.metadata().ok().and_then(|m| m.modified().ok()).map(millis).unwrap_or(0);
            let read = load(&entry.path()).and_then(|f| f.ok_or_else(|| "파일이 없어졌습니다".into())).and_then(|(bytes, _)| parse(&bytes));
            let item = match read {
                Ok(v) => json!({"id": id, "name": v["name"], "modified_ms": when, "tool": v["tool"], "format": v["format"], "list": v["list"]}),
                Err(why) => json!({"id": id, "name": id, "modified_ms": when, "error": why}),
            };
            items.push((when, id.to_owned(), item));
        }
        items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        Ok(Value::Array(items.into_iter().map(|(_, _, v)| v).collect()))
    }

    /// `{id, modified_ms, rev, tool, format, name, list, data}`.
    pub fn read(&self, id: &str) -> Result<Value, String> {
        let path = self.path(id)?;
        let (bytes, when) = load(&path)?.ok_or("계산 파일이 없습니다")?;
        let v = parse(&bytes)?;
        Ok(json!({"id": id, "modified_ms": millis(when), "rev": rev_of(&bytes), "tool": v["tool"], "format": v["format"], "name": v["name"], "list": v["list"], "data": v["data"]}))
    }

    /// `{id, rev, modified_ms}`. `id` 가 없으면 새로 만든다. 있으면 디스크의 rev(없는 파일은 '없음')가 `base_rev` 와 같을 때만 바꿔 쓴다 — 다르면 `changed: …`.
    /// 다른 도구의 파일이나 더 새 `format` 의 파일은 rev 가 맞아도 덮지 않는다.
    pub fn write(&self, id: Option<&str>, w: &Write, base_rev: Option<&str>) -> Result<Value, String> {
        let v = json!({"tool": w.tool, "format": w.format, "name": w.name.trim(), "list": w.list, "data": w.data});
        check(&v)?;
        let bytes = serde_json::to_vec(&v).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(format!("계산 파일이 너무 큽니다(상한 {MAX_BYTES} 바이트)"));
        }
        let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let (id, path) = match id {
            Some(id) => {
                let path = self.path(id)?;
                let disk = load(&path)?.map(|(b, _)| b);
                if disk.as_deref().map(rev_of).as_deref() != base_rev {
                    return Err(if disk.is_none() { "changed: 계산 파일이 없습니다" } else { "changed: 계산 파일이 다른 곳에서 바뀌었습니다" }.into());
                }
                if let Some(Ok(was)) = disk.as_deref().map(parse) {
                    if was["tool"] != w.tool {
                        return Err("다른 계산기의 파일입니다".into());
                    }
                    if was["format"].as_u64() > Some(w.format) {
                        return Err("이 계산은 더 새 팩으로 만들었습니다 — 팩을 새 판으로 바꾸세요".into());
                    }
                }
                (id.to_owned(), path)
            }
            None => self.fresh()?,
        };
        fs::create_dir_all(self.dir).map_err(|e| io_err(self.dir, &e))?;
        pad_file::write_atomic(&path, &bytes).map_err(|e| format!("{}: {e}", path.display()))?;
        let modified_ms = fs::metadata(&path).and_then(|m| m.modified()).map(millis).unwrap_or(0);
        Ok(json!({"id": id, "rev": rev_of(&bytes), "modified_ms": modified_ms}))
    }

    /// 안 쓰는 새 id(잠금 안에서 부른다).
    fn fresh(&self) -> Result<(String, PathBuf), String> {
        let now = millis(SystemTime::now());
        for n in 0..1000u32 {
            let id = format!("calc-{now:x}-{n:x}");
            let path = self.path(&id)?;
            if fs::symlink_metadata(&path).is_err() {
                return Ok((id, path));
            }
        }
        Err("새 계산 파일 자리를 만들지 못했습니다".into())
    }

    /// `_지운것/` 로 옮긴다. 거기 같은 이름이 있으면 번호를 붙인다(덮어쓰지 않는다).
    pub fn delete(&self, id: &str) -> Result<(), String> {
        let path = self.path(id)?;
        let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        if fs::symlink_metadata(&path).is_err() {
            return Err("계산 파일이 없습니다".into());
        }
        let trash = self.dir.join(TRASH);
        fs::create_dir_all(&trash).map_err(|e| io_err(&trash, &e))?;
        let mut to = trash.join(format!("{id}.json"));
        for n in 2.. {
            if fs::symlink_metadata(&to).is_err() {
                break;
            }
            to = trash.join(format!("{id}_{n}.json"));
        }
        fs::rename(&path, &to).map_err(|e| io_err(&path, &e))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// 시험마다 새 폴더(임시 폴더 아래 — 지우지 않는다).
    fn dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("pad-calc-{name}-{}-{}", std::process::id(), millis(SystemTime::now())))
    }
    fn put(store: &CalcStore, id: Option<&str>, name: &str, data: &Value, base: Option<&str>) -> Result<Value, String> {
        store.write(id, &Write { tool: "echo", format: 1, name, list: &json!([{"label": "넓이", "text": "6"}]), data }, base)
    }
    fn text<'a>(v: &'a Value, key: &str) -> &'a str {
        v[key].as_str().unwrap()
    }

    #[test]
    fn write_read_list_and_the_folder_is_made_on_first_write() {
        let d = dir("basic");
        let store = CalcStore { dir: &d };
        assert_eq!(store.list().unwrap(), json!([]));
        assert!(!d.exists(), "목록만 보면 폴더를 만들지 않는다");
        let a = put(&store, None, "  첫 건 ", &json!({"a": 1}), None).unwrap();
        let id = text(&a, "id");
        assert!(id_ok(id) && id.starts_with("calc-"), "{id}");
        let got = store.read(id).unwrap();
        assert_eq!((&got["name"], &got["data"], &got["rev"], &got["tool"], &got["format"]), (&json!("첫 건"), &json!({"a": 1}), &a["rev"], &json!("echo"), &json!(1)));
        let list = store.list().unwrap();
        assert_eq!((&list[0]["id"], &list[0]["tool"], &list[0]["list"][0]["text"]), (&a["id"], &json!("echo"), &json!("6")));
        assert!(list[0].get("data").is_none(), "목록은 내용을 싣지 않는다");
        let names: Vec<_> = fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(names, vec![format!("{id}.json")], "이름은 파일 이름이 아니고, 임시 파일이 남지 않는다");
    }

    #[test]
    fn a_changed_or_missing_file_is_refused_and_rev_ignores_only_the_list() {
        let d = dir("rev");
        let store = CalcStore { dir: &d };
        let a = put(&store, None, "건", &json!({"a": 1}), None).unwrap();
        let (id, rev) = (text(&a, "id"), text(&a, "rev"));
        // 한 창이 목록 글만 고쳐 써도 판은 그대로 — 옛 rev 를 쥔 다른 창의 편집이 받아진다
        let relisted = store.write(Some(id), &Write { tool: "echo", format: 1, name: "건", list: &json!([]), data: &json!({"a": 1}) }, Some(rev)).unwrap();
        assert_eq!(relisted["rev"], a["rev"]);
        let b = put(&store, Some(id), "건", &json!({"a": 2}), Some(rev)).unwrap();
        assert_ne!(b["rev"], a["rev"]);
        for base in [Some(rev), None] {
            assert!(put(&store, Some(id), "건", &json!({"a": 3}), base).unwrap_err().starts_with("changed: "));
        }
        assert_eq!(store.read(id).unwrap()["data"], json!({"a": 2}));
        let c = put(&store, Some(id), "다른 이름", &json!({"a": 2}), b["rev"].as_str()).unwrap();
        assert_ne!(c["rev"], b["rev"]);
        store.delete(id).unwrap();
        assert_eq!(put(&store, Some(id), "건", &json!({"a": 2}), c["rev"].as_str()).unwrap_err(), "changed: 계산 파일이 없습니다");
    }

    #[test]
    fn another_tools_or_a_newer_file_is_never_overwritten() {
        let d = dir("owner");
        let store = CalcStore { dir: &d };
        let newer = store.write(None, &Write { tool: "echo", format: 3, name: "새 팩", list: &json!([]), data: &json!({"z": 1}) }, None).unwrap();
        let (id, rev) = (text(&newer, "id"), newer["rev"].as_str());
        assert!(put(&store, Some(id), "옛 팩", &json!({}), rev).unwrap_err().contains("더 새 팩"));
        let other = Write { tool: "cats", format: 3, name: "남", list: &json!([]), data: &json!({}) };
        assert!(store.write(Some(id), &other, rev).unwrap_err().contains("다른 계산기"));
        assert_eq!(store.read(id).unwrap()["data"], json!({"z": 1}));
    }

    #[test]
    fn delete_moves_and_never_overwrites() {
        let d = dir("del");
        let store = CalcStore { dir: &d };
        let id = text(&put(&store, None, "건", &json!({"a": 1}), None).unwrap(), "id").to_owned();
        store.delete(&id).unwrap();
        assert!(store.delete(&id).is_err(), "없는 것은 지울 수 없다");
        put(&store, Some(&id), "건", &json!({"a": 2}), None).unwrap(); // 같은 id 로 다시 쓴 것을 또 지워도 앞 것이 남는다
        store.delete(&id).unwrap();
        assert_eq!(store.list().unwrap(), json!([]));
        assert!(d.join(TRASH).join(format!("{id}.json")).is_file() && d.join(TRASH).join(format!("{id}_2.json")).is_file());
    }

    #[test]
    fn bad_ids_shapes_and_sizes_are_refused_and_broken_files_are_listed() {
        let d = dir("bad");
        let store = CalcStore { dir: &d };
        for id in ["../x", "lm-../x", "calc-A", "calc-", "con", "lm-a/b", "calc-a.b", "", "/etc/passwd"] {
            assert!(store.read(id).is_err() && store.delete(id).is_err() && put(&store, Some(id), "n", &json!({}), None).is_err(), "{id:?}");
        }
        let ok = json!([]);
        let five = json!([{"label": "", "text": ""}, {"label": "", "text": ""}, {"label": "", "text": ""}, {"label": "", "text": ""}, {"label": "", "text": ""}]);
        for (tool, format, list, data) in [("", 1, &ok, json!({})), ("echo", 0, &ok, json!({})), ("echo", 1, &ok, json!([])), ("echo", 1, &five, json!({})), ("echo", 1, &json!([{"label": 1, "text": ""}]), json!({}))] {
            assert!(store.write(None, &Write { tool, format, name: "n", list, data: &data }, None).is_err(), "{tool} {format} {list} {data}");
        }
        assert!(put(&store, None, &"가".repeat(MAX_NAME + 1), &json!({}), None).is_err());
        assert!(put(&store, None, "n", &json!({"x": "a".repeat(MAX_BYTES as usize)}), None).is_err());
        assert!(!d.exists(), "거절한 쓰기는 아무것도 만들지 않는다");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("calc-broken.json"), "{").unwrap();
        fs::write(d.join("calc-odd.json"), r#"{"version":9,"name":"n","data":{}}"#).unwrap();
        fs::write(d.join("lm-huge.json"), vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        fs::write(d.join("메모.txt"), "남의 파일").unwrap();
        let list = store.list().unwrap();
        let mut ids: Vec<_> = list.as_array().unwrap().iter().map(|i| (text(i, "id"), text(i, "name"), i["error"].is_string())).collect();
        ids.sort_unstable();
        assert_eq!(ids, vec![("calc-broken", "calc-broken", true), ("calc-odd", "calc-odd", true), ("lm-huge", "lm-huge", true)]);
    }

    #[test]
    fn regression_one_unreadable_old_file_does_not_hold_back_the_rest() {
        let local = dir("stuck");
        let old = local.join(OLD_DIR);
        fs::create_dir_all(old.join("lm-1.json")).unwrap(); // 파일 이름의 폴더 = 늘 못 읽는 것
        let ok = json!({"version": 1, "name": "뒤", "data": {"version": 1, "input": {}, "summary": {}}});
        for id in ["lm-0", "lm-2"] {
            fs::write(old.join(format!("{id}.json")), ok.to_string()).unwrap();
        }
        assert!(migrate(&local).unwrap_err().starts_with("1개를 못 옮겼습니다"));
        let calc = local.join("calc");
        let store = CalcStore { dir: &calc };
        assert!(store.read("lm-0").is_ok() && store.read("lm-2").is_ok());
        assert!(old.join("lm-2.json").is_file() && !calc.join("lm-1.json").exists(), "원본은 그 자리, 못 읽은 것은 만들지 않는다");
    }

    #[test]
    fn old_lm_files_are_moved_once_and_the_originals_stay() {
        let local = dir("old");
        let old = local.join(OLD_DIR);
        fs::create_dir_all(old.join(TRASH)).unwrap();
        let thk = json!({"version": 1, "name": "갠트리", "data": {"version": 1, "input": {"layout": {"rails": 2}}, "draft": {"masses": [{"index": 0}]}, "summary": {"model": "M1", "verdict": "합격", "order": "M1-A", "complete": false}}});
        let iko = json!({"version": 1, "name": "반송", "data": {"version": 2, "tool": "iko_lm_calc", "input": {}, "summary": {"model": "", "verdict": "", "order": "", "complete": false}}});
        let odd = json!({"version": 1, "name": "?", "data": {"version": 2, "input": {}, "summary": {}}});
        fs::write(old.join("lm-1.json"), thk.to_string()).unwrap();
        fs::write(old.join("lm-2.json"), iko.to_string()).unwrap();
        fs::write(old.join("lm-3.json"), "{깨짐").unwrap();
        fs::write(old.join("lm-4.json"), odd.to_string()).unwrap();
        fs::write(old.join(TRASH).join("lm-9.json"), "지운 것").unwrap();
        let when = UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000);
        File::options().write(true).open(old.join("lm-1.json")).unwrap().set_modified(when).unwrap();

        assert_eq!(migrate(&local).unwrap(), 4);
        let calc = local.join("calc");
        let store = CalcStore { dir: &calc };
        let a = store.read("lm-1").unwrap();
        assert_eq!((&a["tool"], &a["format"], &a["name"]), (&json!("lm_calc"), &json!(1), &json!("갠트리")));
        assert_eq!(a["data"], json!({"input": {"layout": {"rails": 2}}, "draft": {"masses": [{"index": 0}]}}));
        assert_eq!(a["list"], json!([{"label": "형번", "text": "M1"}, {"label": "판정", "text": "합격"}, {"label": "주문 형번", "text": "M1-A", "tone": "warn"}]));
        assert_eq!(a["modified_ms"], json!(1_700_000_000_000u64), "고친 때를 잇는다");
        let b = store.read("lm-2").unwrap();
        assert_eq!((&b["tool"], &b["list"], &b["data"]), (&json!("iko_lm_calc"), &json!([]), &json!({"input": {}})));
        for id in ["lm-3", "lm-4"] {
            assert!(store.list().unwrap().as_array().unwrap().iter().any(|i| i["id"] == id && i["error"].is_string()), "{id} 은 읽을 수 없음으로 보인다");
        }
        assert!(!old.exists());
        let kept = local.join(OLD_KEPT);
        assert_eq!(fs::read_to_string(kept.join("lm-1.json")).unwrap(), thk.to_string());
        assert!(kept.join(TRASH).join("lm-9.json").is_file());

        // 다시 켜도 그대로. 옛 앱이 다시 만든 폴더는 덮지 않고 더한다
        assert_eq!(migrate(&local).unwrap(), 0);
        put_raw(&calc, "lm-1", "고친 뒤");
        store.delete("lm-2").unwrap();
        fs::create_dir_all(&old).unwrap();
        for id in ["lm-1", "lm-2", "lm-5"] {
            fs::write(old.join(format!("{id}.json")), thk.to_string()).unwrap();
        }
        assert_eq!(migrate(&local).unwrap(), 1, "이미 옮긴 것과 지운 것은 되살리지 않는다");
        assert_eq!(store.read("lm-1").unwrap()["name"], "고친 뒤");
        assert!(store.read("lm-2").is_err() && store.read("lm-5").is_ok());
        assert!(local.join(format!("{OLD_KEPT}-2")).join("lm-2.json").is_file());
    }
    fn put_raw(dir: &Path, id: &str, name: &str) {
        fs::write(dir.join(format!("{id}.json")), json!({"tool": "lm_calc", "format": 1, "name": name, "list": [], "data": {}}).to_string()).unwrap();
    }
}
