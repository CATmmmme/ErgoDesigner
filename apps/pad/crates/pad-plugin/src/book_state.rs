//! 교재 판의 마지막 연 장·진도 기억(`books_state.json`, 교재 팩 설계서 2-6) — tauri 에 기대지 않는 순수 읽기·쓰기.
//! 자료 폴더(`data_dirs` 의 앱 자료 폴더, 식별자 `app.odyssey.pad`) 한 파일이라 단독판과 ErgoDesigner 패드 탭이 같은 상태를 본다. 문서(.odpad)·동기화에는 안 실린다.
//! 모양: `{"v":1,"last":"<팩>/<책>/<장>"|null,"items":{"<팩>/<책>/<장>":{"opened":<ms>,"step":"<단계 id>"|null,"seen":true,"opening":false}}}`. 키는 판(팩 버전)이 바뀌어도 이어지게 버전을 안 넣는다.
//! `opening` 은 멈춤 대처 둘째 겹(설계서 2-4): 틀을 열기 전에 true 로 적고 교재 하네스가 `ready` 를 보내면 false 로 지운다 — 앱이 켜졌을 때 true 가 남은 장은 '지난번 열다 멈춤'이라 다음에 직접 열 때 스크립트를 끈 채 연다.
//! 장 id 가 없어진 줄도 지우지 않는다(목차에서만 안 보임). 쓰기는 `pad_file::write_atomic`(임시 파일 → 바꿔치기)라 쓰다 멈춰도 옛 파일이 남는다.
//! 쓰기는 `books_state.lock` 파일 잠금 안에서 읽고-고치고-쓴다(두 프로세스가 같은 파일을 써도 서로 덮지 않음). 깨진 파일은 덮어쓰기 전에 `books_state.json.broken` 으로 사본을 남긴다.
//! 화면이 보내는 값은 신뢰 경계라 키·단계 id 모양과 개수 상한을 여기서 다시 검사한다.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

pub const FILE: &str = "books_state.json";
const LOCK: &str = "books_state.lock";
/// 기억하는 장 수 상한 `[AI 제안 — 교재 후보 책 5권·장 수십 개]` — 넘으면 새 장은 기억하지 않는다(오류로 안 깨짐).
pub const MAX_ITEMS: usize = 2000;
const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// 단계 id 길이 상한 — 웹 `books/state.js` 의 `STEP` 정규식(`{0,63}` + 첫 글자 = 64)과 같아야 한다(시험 `books_state.test.js` 가 이 줄을 읽어 맞댄다).
pub const MAX_STEP: usize = 64;

fn part_ok(s: &str, allow_dot: bool) -> bool {
    let b = s.as_bytes();
    (1..=48).contains(&b.len()) && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-') || (allow_dot && *c == b'.'))
}

/// 책·장 id: 소문자로 시작, 소문자·숫자·`_-`(`book_serve` 색인 규칙과 같다)
fn id_ok(s: &str) -> bool {
    part_ok(s, false) && s.as_bytes()[0].is_ascii_lowercase() && !s.bytes().any(|c| c.is_ascii_uppercase())
}

/// `<팩>/<책>/<장>` 꼴인지(팩 이름은 영문·숫자·`_-.`, 책·장 id 는 `id_ok`)
pub fn key_ok(key: &str) -> bool {
    let p: Vec<&str> = key.split('/').collect();
    p.len() == 3 && part_ok(p[0], true) && id_ok(p[1]) && id_ok(p[2])
}

pub fn step_ok(step: &str) -> bool {
    let b = step.as_bytes();
    (1..=MAX_STEP).contains(&b.len()) && b[0].is_ascii_alphanumeric() && b.iter().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

fn empty() -> Value {
    json!({"v": 1, "last": null, "items": {}})
}

/// 읽은 상태를 쓸 수 있는 모양으로 거른다: `v` 가 1 이고 `items` 가 객체여야 하고, 객체가 아닌 항목(손으로 고친 파일 등)은 버린다 — 뒤에서 `entry["opened"] = …` 가 패닉하지 않게. `last` 가 글이 아니면 null.
fn clean(mut v: Value) -> Option<Value> {
    if v["v"] != 1 {
        return None;
    }
    v["items"].as_object_mut()?.retain(|_, e| e.is_object());
    if !v["last"].is_string() {
        v["last"] = Value::Null;
    }
    Some(v)
}

/// 파일을 읽는다 → (상태, 깨졌는가). 파일이 없으면 빈 상태·깨짐 아님. 상한을 넘었거나 읽을 수 없거나 모양이 틀리면 빈 상태·깨짐.
fn read(dir: &Path) -> (Value, bool) {
    let path = dir.join(FILE);
    let Ok(meta) = std::fs::metadata(&path) else { return (empty(), false) };
    if meta.len() > MAX_FILE_BYTES {
        return (empty(), true);
    }
    match std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).and_then(clean) {
        Some(v) => (v, false),
        None => (empty(), true),
    }
}

/// 진도를 읽는다. 없거나 깨졌으면 빈 상태(진도는 편의라 오류로 막지 않는다 — 깨진 파일은 다음 쓰기 때 `.broken` 으로 남는다).
pub fn load(dir: &Path) -> Value {
    read(dir).0
}

/// 쓰는 동안 잡는 파일 잠금(`books_state.lock`) — 단독판과 ErgoDesigner 패드 탭이 같은 파일을 동시에 고쳐도 서로의 쓰기를 덮지 않는다.
/// 데이터 파일은 `write_atomic` 이 바꿔치기해서 거기에는 잠금을 걸 수 없어 따로 둔다. 잠금은 파일을 닫으면(변수가 사라지면) 풀린다.
fn lock(dir: &Path) -> Result<std::fs::File, String> {
    let f = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join(LOCK)).map_err(|e| format!("진도 잠금 파일을 열지 못했어요: {e}"))?;
    f.lock().map_err(|e| format!("진도 잠금을 잡지 못했어요: {e}"))?;
    Ok(f)
}

/// 장 하나의 기록을 바꾼다: `opened`(열린 시각 ms)가 있으면 `last` 도 이 장으로, `step`(Some(Some)=기록, Some(None)=지움)·`seen`·`opening` 은 있을 때만 바꾼다. 바뀐 전체 상태를 돌려준다.
pub fn update(dir: &Path, key: &str, opened: Option<u64>, step: Option<Option<&str>>, seen: Option<bool>, opening: Option<bool>) -> Result<Value, String> {
    if !key_ok(key) {
        return Err(format!("교재 키가 올바르지 않아요: {key}"));
    }
    if let Some(Some(s)) = step
        && !step_ok(s)
    {
        return Err("단계 id 가 올바르지 않아요".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("자료 폴더를 만들지 못했어요: {e}"))?;
    let _lock = lock(dir)?; // 읽기 → 고치기 → 쓰기 사이를 한 줄로(다른 프로세스 포함)
    let (mut state, broken) = read(dir);
    if broken {
        // 깨진 파일을 덮어쓰기 전에 사본을 남긴다(사용자가 되살릴 수 있게). 사본이 이미 있으면 가장 최근 것으로 바꾼다.
        let _ = std::fs::copy(dir.join(FILE), dir.join(format!("{FILE}.broken")));
    }
    let items = state["items"].as_object_mut().ok_or("상태 모양 오류")?;
    if !items.contains_key(key) && items.len() >= MAX_ITEMS {
        return Err("기억할 수 있는 장 수를 넘었어요".into());
    }
    let entry = items.entry(key).or_insert_with(|| json!({"opened": 0, "step": null, "seen": false, "opening": false}));
    if let Some(ms) = opened {
        entry["opened"] = json!(ms);
    }
    if let Some(s) = step {
        entry["step"] = s.map_or(Value::Null, |s| json!(s));
    }
    if let Some(b) = seen {
        entry["seen"] = json!(b);
    }
    if let Some(b) = opening {
        entry["opening"] = json!(b);
    }
    if opened.is_some() {
        state["last"] = json!(key);
    }
    let text = serde_json::to_vec(&state).map_err(|e| e.to_string())?;
    pad_file::write_atomic(&dir.join(FILE), &text).map_err(|e| format!("진도를 저장하지 못했어요: {e}"))?;
    Ok(state)
}

/// 진도 파일 경로(시험·점검용)
pub fn path_in(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ergo-book-state-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn missing_or_broken_file_is_an_empty_state() {
        let d = dir("empty");
        assert_eq!(load(&d), empty());
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(path_in(&d), "{not json").unwrap();
        assert_eq!(load(&d), empty());
        std::fs::write(path_in(&d), r#"{"v":2,"items":{}}"#).unwrap();
        assert_eq!(load(&d), empty());
        std::fs::write(path_in(&d), r#"{"v":1,"items":[]}"#).unwrap();
        assert_eq!(load(&d), empty());
    }

    #[test]
    fn update_records_last_step_and_seen_and_keeps_the_rest() {
        let d = dir("update");
        let s = update(&d, "BOOK/physbook/hertz", Some(1000), Some(Some("s3")), Some(true), None).unwrap();
        assert_eq!(s["last"], "BOOK/physbook/hertz");
        assert_eq!(s["items"]["BOOK/physbook/hertz"], json!({"opened": 1000, "step": "s3", "seen": true, "opening": false}));
        // 단계만 바꾸면 last·opened 는 그대로, 다른 장은 건드리지 않는다
        update(&d, "BOOK/physbook/beam", Some(2000), None, Some(true), None).unwrap();
        let s = update(&d, "BOOK/physbook/hertz", None, Some(Some("s5")), None, None).unwrap();
        assert_eq!(s["last"], "BOOK/physbook/beam");
        assert_eq!(s["items"]["BOOK/physbook/hertz"]["opened"], 1000);
        assert_eq!(s["items"]["BOOK/physbook/hertz"]["step"], "s5");
        assert_eq!(s["items"]["BOOK/physbook/beam"]["step"], Value::Null);
        // 열다 멈춤 표시: 켜고 끄기는 다른 칸을 건드리지 않는다
        let s = update(&d, "BOOK/physbook/hertz", None, None, None, Some(true)).unwrap();
        assert_eq!((s["items"]["BOOK/physbook/hertz"]["opening"].clone(), s["items"]["BOOK/physbook/hertz"]["step"].clone()), (json!(true), json!("s5")));
        assert_eq!(update(&d, "BOOK/physbook/hertz", None, None, None, Some(false)).unwrap()["items"]["BOOK/physbook/hertz"]["opening"], false);
        // 지움
        assert_eq!(update(&d, "BOOK/physbook/hertz", None, Some(None), None, None).unwrap()["items"]["BOOK/physbook/hertz"]["step"], Value::Null);
        // 다시 읽어도 같다(다른 창·다른 앱이 같은 파일을 본다)
        assert_eq!(load(&d)["items"].as_object().unwrap().len(), 2);
        // 임시 파일이 남지 않는다
        let mut names: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        names.retain(|n| n != LOCK); // 잠금 파일은 늘 남는다
        assert_eq!(names, vec![FILE.to_string()]);
    }

    #[test]
    fn keys_and_steps_are_validated_and_nothing_is_written_on_refusal() {
        let d = dir("bad");
        for k in ["", "a", "BOOK/physbook", "BOOK/physbook/hertz/x", "../x/y/z", "BOOK/Phys/hertz", "BOOK/physbook/한글", "BOOK//hertz", "BOOK/physbook/he rtz", "BOOK/physbook/%2e", &"a".repeat(49)] {
            assert!(update(&d, k, Some(1), None, None, None).is_err(), "{k}");
        }
        assert!(update(&d, "BOOK/physbook/hertz", None, Some(Some("a b")), None, None).is_err());
        assert!(update(&d, "BOOK/physbook/hertz", None, Some(Some("")), None, None).is_err());
        assert!(!path_in(&d).exists());
        // 팩 이름은 점을 허용하고 책·장은 허용하지 않는다
        assert!(key_ok("BOOK.v2/physbook/hertz") && !key_ok("BOOK/phys.book/hertz"));
    }

    #[test]
    fn item_cap_refuses_new_keys_but_updates_old_ones() {
        let d = dir("cap");
        std::fs::create_dir_all(&d).unwrap();
        let items: serde_json::Map<String, Value> = (0..MAX_ITEMS).map(|i| (format!("BOOK/b{i}/c"), json!({"opened": 1, "step": null, "seen": true}))).collect();
        std::fs::write(path_in(&d), json!({"v": 1, "last": null, "items": items}).to_string()).unwrap();
        assert!(update(&d, "BOOK/new/c", Some(1), None, None, None).is_err());
        assert!(update(&d, "BOOK/b7/c", Some(5), None, None, None).is_ok());
    }

    #[test]
    fn items_that_are_not_objects_do_not_panic_and_are_dropped() {
        let d = dir("nonobj");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(path_in(&d), r#"{"v":1,"last":5,"items":{"BOOK/physbook/hertz":5,"BOOK/physbook/beam":[],"BOOK/physbook/zero":null,"BOOK/physbook/ok":{"opened":1,"step":null,"seen":true,"opening":false}}}"#).unwrap();
        let s = load(&d);
        assert_eq!(s["items"].as_object().unwrap().len(), 1, "객체가 아닌 항목은 버린다");
        assert_eq!(s["last"], Value::Null);
        let s = update(&d, "BOOK/physbook/hertz", Some(9), Some(Some("s1")), Some(true), Some(true)).expect("패닉 없이 쓴다");
        assert_eq!(s["items"]["BOOK/physbook/hertz"]["step"], "s1");
        assert!(update(&d, "BOOK/physbook/beam", None, None, None, Some(false)).is_ok());
    }

    #[test]
    fn a_broken_file_is_kept_as_broken_before_it_is_overwritten() {
        let d = dir("broken");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(path_in(&d), "{not json at all").unwrap();
        update(&d, "BOOK/physbook/hertz", Some(1), None, Some(true), None).unwrap();
        assert_eq!(std::fs::read_to_string(d.join(format!("{FILE}.broken"))).unwrap(), "{not json at all");
        assert_eq!(load(&d)["items"].as_object().unwrap().len(), 1);
        // 멀쩡한 파일은 .broken 을 새로 만들지 않는다
        let before = std::fs::read(d.join(format!("{FILE}.broken"))).unwrap();
        update(&d, "BOOK/physbook/beam", Some(2), None, None, None).unwrap();
        assert_eq!(std::fs::read(d.join(format!("{FILE}.broken"))).unwrap(), before);
        // 잘못된 모양(v 가 다름)·상한 초과도 깨진 것으로 본다
        std::fs::write(path_in(&d), r#"{"v":2,"items":{}}"#).unwrap();
        update(&d, "BOOK/physbook/zero", Some(3), None, None, None).unwrap();
        assert_eq!(std::fs::read_to_string(d.join(format!("{FILE}.broken"))).unwrap(), r#"{"v":2,"items":{}}"#);
    }

    #[test]
    fn step_id_limit_is_64_like_the_web_side() {
        assert_eq!(MAX_STEP, 64);
        assert!(step_ok(&"a".repeat(64)) && !step_ok(&"a".repeat(65)) && !step_ok(""));
        assert!(!step_ok("-a") && !step_ok("a b") && step_ok("A0_-z"));
        // 장 키의 조각은 그대로 48
        assert!(!key_ok(&format!("BOOK/{}/c", "a".repeat(49))));
    }

    #[test]
    fn concurrent_writers_lose_nothing() {
        let d = std::sync::Arc::new(dir("concurrent"));
        let handles: Vec<_> = (0..8)
            .map(|t| {
                let d = d.clone();
                std::thread::spawn(move || {
                    for i in 0..15 {
                        update(&d, &format!("BOOK/b{t}/c{i}"), Some(1), Some(Some("s1")), Some(true), None).expect("쓰기");
                    }
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(load(&d)["items"].as_object().unwrap().len(), 8 * 15, "동시에 써도 진도가 사라지지 않는다");
    }
}
