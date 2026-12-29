//! LM 가이드 계산기의 계산 파일(R0762): 한 건 = JSON 파일 하나, 그 PC 의 앱 로컬 자료 폴더 `<로컬>/lmcalc/<id>.json`. 볼트·동기화 폴더에 두지 않는다(사용자 8단계).
//! 파일 모양 `{version:1, name, data}`, `data` = `{version:1, input, summary:{model, verdict, order}}`(화면이 만든 그대로 보관). `rev` = 이름·input·draft 의 sha256(요약은 뺀다).
//! 이름은 파일 이름으로 쓰지 않고, id 는 여기서 만든 글자(`lm-` + 소문자·숫자·`-`)만 받는다. 아무것도 지우지 않는다 — 지우기는 `_지운것/` 로 옮기기다.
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
/// 지운 것을 옮겨 두는 폴더(같은 자리).
pub const TRASH: &str = "_지운것";

/// 쓰기(rev 대조 → 바꿔치기)와 옮기기를 한 번에 하나만.
// shortcut: 프로세스 안만 막는다(다른 프로세스는 앱의 단일 인스턴스가 막음). 여러 프로세스가 같은 폴더를 쓰게 되면 파일 잠금으로 넓힌다.
static LOCK: Mutex<()> = Mutex::new(());

/// 저장 폴더. 만들지 않는다(처음 쓸 때 만든다).
pub struct LmCalcStore<'a> {
    pub dir: &'a Path,
}

/// id 는 앱이 만든 모양만 받는다 — 경로 구분자·`.` 이 못 들어오고 `lm-` 머리 때문에 Windows 장치 이름과도 안 겹친다.
pub fn id_ok(id: &str) -> bool {
    id.len() <= 64 && id.strip_prefix("lm-").is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'))
}

fn io_err(path: &Path, e: &io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// 판: 이름·입력·draft 만 셈한다 — 연 뒤 요약만 고쳐 쓴 것이 다른 창의 다음 편집을 '다른 곳에서 바뀜' 으로 만들지 않게. 읽지 못하는 파일은 바이트 그대로.
fn rev_of(bytes: &[u8]) -> String {
    let content = parse(bytes).ok().and_then(|(name, data)| serde_json::to_vec(&(name, &data["input"], &data["draft"])).ok());
    format!("{:x}", Sha256::digest(content.as_deref().unwrap_or(bytes)))
}

fn millis(t: SystemTime) -> u64 {
    t.duration_since(UNIX_EPOCH).map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)).unwrap_or(0)
}

/// 파일 바이트와 고친 시각. 없으면 `None`. 일반 파일만(링크·폴더 거절), 상한까지만 읽는다.
fn load(path: &Path) -> Result<Option<(Vec<u8>, u64)>, String> {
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
    Ok(Some((bytes, meta.modified().map(millis).unwrap_or(0))))
}

/// `data` 의 모양: `{version:1, input:{…}, summary:{…}}`. 그 밖의 키는 그대로 둔다.
fn check_data(data: &Value) -> Result<(), String> {
    if data["version"] != 1 {
        return Err("계산 파일의 data.version 은 1 이어야 합니다".into());
    }
    if !data["input"].is_object() || !data["summary"].is_object() {
        return Err("계산 파일에는 input 과 summary 객체가 있어야 합니다".into());
    }
    Ok(())
}

/// 파일 글 → (이름, data).
fn parse(bytes: &[u8]) -> Result<(String, Value), String> {
    let mut root: Map<String, Value> = serde_json::from_slice(bytes).map_err(|e| format!("JSON 이 아닙니다: {e}"))?;
    if root.get("version") != Some(&json!(1)) {
        return Err("이 앱이 모르는 판의 계산 파일입니다".into());
    }
    let name = root.get("name").and_then(Value::as_str).ok_or("이름이 없습니다")?.to_owned();
    let data = root.remove("data").ok_or("data 가 없습니다")?;
    check_data(&data)?;
    Ok((name, data))
}

impl LmCalcStore<'_> {
    fn path(&self, id: &str) -> Result<PathBuf, String> {
        if !id_ok(id) {
            return Err(format!("계산 파일 id 가 아닙니다: {id:?}"));
        }
        Ok(self.dir.join(format!("{id}.json")))
    }

    /// `[{id, name, modified_ms, model, verdict, order, complete}]` 최근 것 먼저. 못 읽는 파일은 `{id, name, error}`(이름은 id).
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
                Ok((name, data)) => {
                    let s = &data["summary"];
                    json!({"id": id, "name": name, "modified_ms": when, "model": s["model"], "verdict": s["verdict"], "order": s["order"], "complete": s["complete"]})
                }
                Err(why) => json!({"id": id, "name": id, "error": why}),
            };
            items.push((when, id.to_owned(), item));
        }
        items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        Ok(Value::Array(items.into_iter().map(|(_, _, v)| v).collect()))
    }

    /// `{id, name, modified_ms, rev, data}`.
    pub fn read(&self, id: &str) -> Result<Value, String> {
        let path = self.path(id)?;
        let (bytes, modified_ms) = load(&path)?.ok_or("계산 파일이 없습니다")?;
        let (name, data) = parse(&bytes)?;
        Ok(json!({"id": id, "name": name, "modified_ms": modified_ms, "rev": rev_of(&bytes), "data": data}))
    }

    /// `{id, rev, modified_ms}`. `id` 가 없으면 새로 만든다. 있으면 디스크의 rev(없는 파일은 '없음')가 `base_rev` 와 같을 때만 바꿔 쓴다 — 다르면 `changed: …`.
    pub fn write(&self, id: Option<&str>, name: &str, data: &Value, base_rev: Option<&str>) -> Result<Value, String> {
        let name = name.trim();
        if name.chars().count() > MAX_NAME {
            return Err(format!("이름이 너무 깁니다(최대 {MAX_NAME}자)"));
        }
        check_data(data)?;
        let bytes = serde_json::to_vec(&json!({"version": 1, "name": name, "data": data})).map_err(|e| e.to_string())?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(format!("계산 파일이 너무 큽니다(상한 {MAX_BYTES} 바이트)"));
        }
        let _guard = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let (id, path) = match id {
            Some(id) => {
                let path = self.path(id)?;
                let disk = load(&path)?.map(|(b, _)| rev_of(&b));
                if disk.as_deref() != base_rev {
                    return Err(if disk.is_none() { "changed: 계산 파일이 없습니다" } else { "changed: 계산 파일이 다른 곳에서 바뀌었습니다" }.into());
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
            let id = format!("lm-{now:x}-{n:x}");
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
mod tests {
    use super::*;

    /// 시험마다 새 폴더(임시 폴더 아래 — 지우지 않는다).
    fn dir(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("pad-lmcalc-{name}-{}-{}", std::process::id(), millis(SystemTime::now())))
    }
    fn data(model: &str) -> Value {
        json!({"version": 1, "input": {"layout": {"rails": 2}}, "summary": {"model": model, "verdict": "합격", "order": "SHS15 V", "complete": false}})
    }

    #[test]
    fn write_read_list_and_the_folder_is_made_on_first_write() {
        let d = dir("basic");
        let store = LmCalcStore { dir: &d };
        assert_eq!(store.list().unwrap(), json!([]));
        assert!(!d.exists(), "목록만 보면 폴더를 만들지 않는다");
        let a = store.write(None, "  첫 건 ", &data("SHS 15V"), None).unwrap();
        let id = a["id"].as_str().unwrap().to_owned();
        assert!(id_ok(&id), "{id}");
        let got = store.read(&id).unwrap();
        assert_eq!((got["name"].as_str(), &got["data"], &got["rev"]), (Some("첫 건"), &data("SHS 15V"), &a["rev"]));
        let list = store.list().unwrap();
        assert_eq!((list[0]["id"].as_str(), list[0]["model"].as_str(), list[0]["order"].as_str()), (Some(id.as_str()), Some("SHS 15V"), Some("SHS15 V")));
        assert_eq!(list[0]["complete"], json!(false));
        // 이름은 파일 이름이 아니다
        let names: Vec<_> = fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        assert_eq!(names, vec![format!("{id}.json")], "임시 파일이 남지 않는다");
    }

    #[test]
    fn a_changed_or_missing_file_is_refused() {
        let d = dir("rev");
        let store = LmCalcStore { dir: &d };
        let a = store.write(None, "건", &data("A"), None).unwrap();
        let (id, rev) = (a["id"].as_str().unwrap().to_owned(), a["rev"].as_str().unwrap().to_owned());
        let mut next = data("B");
        next["input"]["layout"]["rails"] = json!(1);
        let b = store.write(Some(&id), "건", &next, Some(&rev)).unwrap();
        assert_ne!(b["rev"], a["rev"]);
        // 옛 rev·rev 없음은 거절, 파일은 그대로
        for base in [Some(rev.as_str()), None] {
            let e = store.write(Some(&id), "건", &data("C"), base).unwrap_err();
            assert!(e.starts_with("changed: "), "{e}");
        }
        assert_eq!(store.read(&id).unwrap()["data"], next);
        store.delete(&id).unwrap();
        let e = store.write(Some(&id), "건", &data("C"), b["rev"].as_str()).unwrap_err();
        assert!(e.starts_with("changed: "), "{e}");
    }

    #[test]
    fn rev_follows_name_input_and_draft_but_not_the_summary() {
        let d = dir("content");
        let store = LmCalcStore { dir: &d };
        let a = store.write(None, "건", &data("A"), None).unwrap();
        let (id, rev) = (a["id"].as_str().unwrap().to_owned(), a["rev"].as_str().unwrap().to_owned());
        // 한 창이 요약만 고쳐 써도 판은 그대로 — 옛 rev 를 쥔 다른 창의 편집이 받아진다
        assert_eq!(store.write(Some(&id), "건", &data("B"), Some(&rev)).unwrap()["rev"], a["rev"]);
        assert_eq!(store.read(&id).unwrap()["rev"], a["rev"]);
        let mut edited = data("B");
        edited["input"]["layout"]["rails"] = json!(1);
        let b = store.write(Some(&id), "건", &edited, Some(&rev)).unwrap();
        assert_ne!(b["rev"], a["rev"]);
        let mut draft = edited.clone();
        draft["draft"] = json!({"masses": []});
        let c = store.write(Some(&id), "건", &draft, b["rev"].as_str()).unwrap();
        assert_ne!(c["rev"], b["rev"]);
        assert_ne!(store.write(Some(&id), "다른 이름", &draft, c["rev"].as_str()).unwrap()["rev"], c["rev"]);
        store.delete(&id).unwrap();
        assert_eq!(store.write(Some(&id), "건", &draft, c["rev"].as_str()).unwrap_err(), "changed: 계산 파일이 없습니다");
    }

    #[test]
    fn delete_moves_and_never_overwrites() {
        let d = dir("del");
        let store = LmCalcStore { dir: &d };
        let id = store.write(None, "건", &data("A"), None).unwrap()["id"].as_str().unwrap().to_owned();
        store.delete(&id).unwrap();
        assert!(store.delete(&id).is_err(), "없는 것은 지울 수 없다");
        // 같은 id 로 다시 쓴 것을 또 지워도 앞 것이 남는다
        store.write(Some(&id), "건", &data("B"), None).unwrap();
        store.delete(&id).unwrap();
        assert_eq!(store.list().unwrap(), json!([]));
        assert!(d.join(TRASH).join(format!("{id}.json")).is_file() && d.join(TRASH).join(format!("{id}_2.json")).is_file());
    }

    #[test]
    fn bad_ids_shapes_and_sizes_are_refused_and_broken_files_are_listed() {
        let d = dir("bad");
        let store = LmCalcStore { dir: &d };
        for id in ["../x", "lm-../x", "lm-A", "lm-", "con", "lm-a/b", "lm-a.b", "", "/etc/passwd"] {
            assert!(store.read(id).is_err() && store.delete(id).is_err() && store.write(Some(id), "n", &data("A"), None).is_err(), "{id:?}");
        }
        for bad in [json!({}), json!({"version": 2, "input": {}, "summary": {}}), json!({"version": 1, "input": [], "summary": {}})] {
            assert!(store.write(None, "n", &bad, None).is_err(), "{bad}");
        }
        assert!(store.write(None, &"가".repeat(MAX_NAME + 1), &data("A"), None).is_err());
        let big = json!({"version": 1, "input": {"x": "a".repeat(MAX_BYTES as usize)}, "summary": {}});
        assert!(store.write(None, "n", &big, None).is_err());
        assert!(!d.exists(), "거절한 쓰기는 아무것도 만들지 않는다");
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("lm-broken.json"), "{").unwrap();
        fs::write(d.join("lm-newer.json"), r#"{"version":9,"name":"n","data":{}}"#).unwrap();
        fs::write(d.join("lm-huge.json"), vec![b' '; MAX_BYTES as usize + 1]).unwrap();
        fs::write(d.join("메모.txt"), "남의 파일").unwrap();
        let list = store.list().unwrap();
        let mut ids: Vec<_> = list.as_array().unwrap().iter().map(|i| (i["id"].as_str().unwrap(), i["name"].as_str().unwrap(), i["error"].is_string())).collect();
        ids.sort_unstable();
        assert_eq!(ids, vec![("lm-broken", "lm-broken", true), ("lm-huge", "lm-huge", true), ("lm-newer", "lm-newer", true)]);
        assert!(store.read("lm-broken").is_err());
    }
}
