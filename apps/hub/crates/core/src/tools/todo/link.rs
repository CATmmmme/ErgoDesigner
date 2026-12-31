//! 할 일에 붙이는 앱 사이 링크 — 키 `links`(R0726 연동 2단계, ErgoDesigner `docs/연동.md` §3).
//! 꼴: `"links": [{"id":"l<무작위 16진 8>","uri":"ergo://…","title":"…","added":"YYYY-MM-DDTHH:MM:SS"}]`.
//! 형식 판 번호는 올리지 않는다 — 옛 판은 모르는 키를 그대로 보존한다(`task::check_task_dict`). 링크 글자를 **끝까지** 검사하는 곳은 ErgoDesigner 껍데기(`links::parse`) 하나다 — 여기는 모양만 거른다(바깥에서 온 글이 저장 파일을 못 키우게).
//! 노트·패드가 허브 할 일을 바로 만드는 길(`task_new`)과 노트 카드가 상태를 묻는 길(`peek`)도 여기서 푼다.

use chrono::NaiveDateTime;
use serde_json::{json, Value};

use super::board::{column_name, effective_column, is_done};
use super::dates::iso_now;
use super::rng::Rng;
use super::schedule::{valid_id, ItemKind, ItemStore};
use super::store::Store;
use super::task::NewOpts;
use super::{is_true, jstr, s_of, Error, Obj, Res};

pub const KEY: &str = "links";
/// 할 일 하나에 붙일 수 있는 링크 수 · 이름표 글자 수 · 메모 글자 수 · 링크 글자 수(껍데기 `links::MAX_CHARS` 와 같다)
pub const MAX_LINKS: usize = 20;
pub const MAX_TITLE_CHARS: usize = 200;
pub const MAX_NOTE_CHARS: usize = 20_000;
pub const MAX_URI_CHARS: usize = 2048;

/// `ergo://(note|pad|hub|inbox|library)/…` 꼴인가(inbox·library 는 ErgoDesigner 요청함·자료실, R0714)(대소문자 무시, 공백·제어 문자 없음, 길이 상한). 껍데기의 엄격한 `parse` 가 아니라 저장 파일을 지키는 모양 검사다.
pub fn shape_ok(uri: &str) -> bool {
    let n = uri.chars().count();
    if n > MAX_URI_CHARS || uri.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Some(rest) = uri.get(..7).filter(|h| h.eq_ignore_ascii_case("ergo://")).map(|_| &uri[7..]) else { return false };
    ["note/", "pad/", "hub/", "inbox/", "library/"].iter().any(|app| rest.get(..app.len()).is_some_and(|a| a.eq_ignore_ascii_case(app)) && rest.len() > app.len())
}

/// 노트 탭이 노트를 옮기거나 이름을 바꿨을 때 그 노트를 가리키는 메모판 카드를 따라가게 한다. `moves` 는 `(옛 경로, 새 경로, 새 링크 줄)`, `vault` 는 지금 볼트 이름 — 다른 볼트를 가리키는 카드는 두고, 고친 카드 수를 돌려준다.
pub fn notes_moved(store: &Store, vault: &str, moves: &[(String, String, String)]) -> Res<usize> {
    let (store, now) = (super::notes::Store::new(&store.data_dir), chrono::Local::now().naive_local());
    let mut n = 0;
    for mut item in store.load_all().0 {
        let Some(mut note) = item.get("note").and_then(Value::as_object).cloned() else { continue };
        let other = note.get("vault").and_then(Value::as_str).is_some_and(|v| !v.is_empty() && v != vault);
        let Some((_, to, body)) = moves.iter().find(|(from, _, _)| !other && note.get("path").and_then(Value::as_str) == Some(from)) else { continue };
        note.insert("path".into(), jstr(to.clone()));
        item.insert("note".into(), Value::Object(note));
        item.insert("body".into(), jstr(body.clone()));
        store.save_fields(&item, &["note", "body"], now)?;
        n += 1;
    }
    Ok(n)
}

fn clip(s: &str, max: usize) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// 새 붙임 줄 id — `l` + 무작위 16진 8글자(연동.md §3)
pub fn new_link_id(rng: &mut dyn Rng, taken: &[String]) -> String {
    loop {
        let id = format!("l{:08x}", rng.getrandbits(32));
        if !taken.contains(&id) {
            return id;
        }
    }
}

fn link_obj(id: String, uri: &str, title: &str, added: String) -> Value {
    json!({"id": id, "uri": uri, "title": clip(title, MAX_TITLE_CHARS), "added": added})
}

/// 링크 글자를 저장 꼴로 맞춘다 — 머리글(`ergo://`)과 앱 이름은 소문자, 나머지는 퍼센트 부호화를 하나로(비예약 글자 `A-Za-z0-9-._~` 와 구분 글자 `/ # ? = &` 밖은 모두 `%XX` 대문자).
/// 껍데기 `to_uri` 가 만드는 꼴과 같다 — 같은 링크를 다르게 적어도(`%ed` · `%ED` · 날 한글) 하나로 가려 중복을 막는다. 경로 글자의 대소문자는 구분한다(`shape_ok` 를 먼저 통과한 글만 넣는다).
pub fn canonical_uri(uri: &str) -> String {
    let rest = &uri[7..];
    let (app, tail) = rest.split_once('/').unwrap_or((rest, ""));
    let mut out = format!("ergo://{}/", app.to_ascii_lowercase());
    let bytes = tail.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16);
    let mut i = 0;
    let push = |out: &mut String, b: u8| {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    };
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' && i + 2 < bytes.len() && hex(bytes[i + 1]).is_some() && hex(bytes[i + 2]).is_some() {
            push(&mut out, (hex(bytes[i + 1]).unwrap() * 16 + hex(bytes[i + 2]).unwrap()) as u8);
            i += 3;
        } else if matches!(b, b'/' | b'#' | b'?' | b'=' | b'&') {
            out.push(b as char);
            i += 1;
        } else {
            push(&mut out, b);
            i += 1;
        }
    }
    out
}

/// 화면이 보낸 붙임 목록을 저장 꼴로 다듬는다. `known` 은 편집창을 연 때 이미 붙어 있던 줄의 id.
/// - 이미 붙어 있던 줄(id 가 `known` 에 있음)은 **모르는 칸·모르는 앱 링크도 그대로** 둔다 — 검사는 새로 붙이는 줄에만 한다(옛·새 판이 섞여도 말없이 잃지 않게).
/// - 새 줄은 `shape_ok` 를 통과해야 하고(아니면 오류 — 붙인 링크가 말없이 사라지지 않게) 링크 글자를 `canonical_uri` 로 맞춘다. 같은 링크는 한 번만, id 가 없거나 겹치면 새로 매기고 `added` 가 없으면 `now`.
/// - 상한(`MAX_LINKS`)은 **새로 붙이는 것**에만 건다: 동기화 합치기로 이미 20개를 넘은 할 일도 그대로 저장되고, 새 줄을 더해 넘을 때만 오류.
pub fn clean_list(v: &Value, now: NaiveDateTime, rng: &mut dyn Rng, known: &[String]) -> Res<Vec<Value>> {
    let mut out: Vec<Value> = vec![];
    let mut ids: Vec<String> = vec![];
    let mut uris: Vec<String> = vec![];
    let mut fresh = 0usize;
    for it in v.as_array().into_iter().flatten() {
        let Some(o) = it.as_object() else { continue };
        let given = s_of(o, "id");
        if valid_id(given) && known.iter().any(|k| k == given) && !ids.iter().any(|x| x == given) {
            ids.push(given.to_string());
            let u = s_of(o, "uri").trim();
            uris.push(if shape_ok(u) { canonical_uri(u) } else { u.to_string() });
            out.push(it.clone());
            continue;
        }
        let uri = s_of(o, "uri").trim().to_string();
        if !shape_ok(&uri) {
            return Err(Error::Value(format!("링크 모양이 틀립니다: {uri}")));
        }
        let uri = canonical_uri(&uri);
        if uris.contains(&uri) {
            continue;
        }
        let id = Some(given).filter(|i| valid_id(i) && !ids.iter().any(|x| x == i)).map(str::to_string).unwrap_or_else(|| new_link_id(rng, &ids));
        let added = Some(s_of(o, "added")).filter(|a| super::dates::parse_stamp(Some(&jstr(*a))).is_some()).map(str::to_string).unwrap_or_else(|| iso_now(now));
        ids.push(id.clone());
        uris.push(uri.clone());
        fresh += 1;
        out.push(link_obj(id, &uri, s_of(o, "title"), added));
    }
    if fresh > 0 && out.len() > MAX_LINKS {
        return Err(Error::Value(format!("붙임은 {MAX_LINKS}개까지입니다")));
    }
    Ok(out)
}

/// 덮어쓰기(편집 중 다른 곳에서 바뀐 뒤 '내 편집으로')의 붙임 합치기 — 내 목록(`mine`)에 있는 것은 그대로, 편집창을 연 뒤 다른 곳에서 새로 붙은 줄(`cur` 에는 있고 `base` 에는 없던 것)은 살린다.
/// 내가 지운 줄(`base` 에 있었는데 `mine` 에 없음)은 되살리지 않는다.
pub fn merge_overwrite(cur: &Obj, base: &Obj, mine: &[Value]) -> Vec<Value> {
    let ids_of = |o: &Obj| -> Vec<String> { o.get(KEY).and_then(Value::as_array).into_iter().flatten().filter_map(|l| l.get("id").and_then(Value::as_str)).map(str::to_string).collect() };
    let (base_ids, mine_ids) = (ids_of(base), mine.iter().filter_map(|l| l.get("id").and_then(Value::as_str)).map(str::to_string).collect::<Vec<_>>());
    let mut out: Vec<Value> = mine.to_vec();
    for l in cur.get(KEY).and_then(Value::as_array).into_iter().flatten() {
        let Some(id) = l.get("id").and_then(Value::as_str) else { continue };
        if !base_ids.iter().any(|b| b == id) && !mine_ids.iter().any(|m| m == id) {
            out.push(l.clone());
        }
    }
    out
}

/// 노트·패드가 할 일을 바로 만든다 — 보드 첫 칸 맨 위, 저장까지 하고 새 id 를 돌려준다. `links` 는 `(링크, 이름표)`. 입력 상한을 넘거나 모양이 틀리면 저장하지 않고 오류.
pub fn task_new(store: &Store, title: &str, note: &str, links: &[(String, String)], now: NaiveDateTime, rng: &mut dyn Rng) -> Res<String> {
    task_new_due(store, title, note, links, None, now, rng)
}

/// `task_new` + 마감일(`YYYY-MM-DD`, 없으면 None) — ErgoDesigner 요청함(R0714)이 요청의 마감을 할 일에 같이 넣는다. 날짜 모양이 틀리면 저장하지 않고 오류.
pub fn task_new_due(store: &Store, title: &str, note: &str, links: &[(String, String)], due: Option<&str>, now: NaiveDateTime, rng: &mut dyn Rng) -> Res<String> {
    let title = title.trim();
    if title.is_empty() {
        return Err(Error::Value("제목을 입력하세요".into()));
    }
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(Error::Value(format!("제목은 {MAX_TITLE_CHARS}자까지입니다")));
    }
    if note.chars().count() > MAX_NOTE_CHARS {
        return Err(Error::Value(format!("메모는 {MAX_NOTE_CHARS}자까지입니다")));
    }
    if links.len() > MAX_LINKS {
        return Err(Error::Value(format!("붙임은 {MAX_LINKS}개까지입니다")));
    }
    let mut list: Vec<Value> = vec![];
    let mut ids: Vec<String> = vec![];
    for (uri, label) in links {
        if !shape_ok(uri) {
            return Err(Error::Value(format!("링크 모양이 틀립니다: {uri}")));
        }
        let id = new_link_id(rng, &ids);
        ids.push(id.clone());
        list.push(link_obj(id, uri, label, iso_now(now)));
    }
    let due = due.map(str::trim).filter(|d| !d.is_empty());
    if let Some(d) = due {
        if chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err() {
            return Err(Error::Value(format!("마감일 형식이 틀렸습니다: {d}")));
        }
    }
    let mut t = store.new_task(title, now, &NewOpts { note: note.replace("\r\n", "\n"), due: due.map(str::to_owned), ..NewOpts::default() }, rng);
    if !list.is_empty() {
        t.insert(KEY.into(), Value::Array(list));
    }
    store.save_task(&mut t, now)?;
    Ok(s_of(&t, "id").to_string())
}

/// `task_new` 를 지금 시계로(플러그인이 부른다 — 시험은 시각을 넣는 `task_new` 를 쓴다)
pub fn task_new_now(store: &Store, title: &str, note: &str, links: &[(String, String)]) -> Res<String> {
    task_new(store, title, note, links, chrono::Local::now().naive_local(), &mut super::rng::Sys::new())
}

/// `task_new_due` 를 지금 시계로
pub fn task_new_due_now(store: &Store, title: &str, note: &str, links: &[(String, String)], due: Option<&str>) -> Res<String> {
    task_new_due(store, title, note, links, due, chrono::Local::now().naive_local(), &mut super::rng::Sys::new())
}

/// 할 일 하나를 완료로 체크하거나(done=true) 완료 전 칸으로 되돌린다(done=false) — 완료 체크칸 규칙은 `task::check_done` 그대로.
/// 이미 그 상태면 아무것도 쓰지 않고 `Ok(false)`, 바꿨으면 `Ok(true)`. 없는 id·지운 할 일은 오류(ErgoDesigner 요청함이 끝낼 때·다시 열 때만 부른다).
pub fn set_done(store: &Store, id: &str, done: bool, now: NaiveDateTime, rng: &mut dyn Rng) -> Res<bool> {
    if !valid_id(id) {
        return Err(Error::Value(format!("허브 항목 id 가 틀립니다: {id}")));
    }
    let Some(task) = store.load_task(id) else { return Err(Error::Value("허브 할 일이 없습니다".into())) };
    if is_true(&task, "deleted") {
        return Err(Error::Value("허브 할 일이 지워졌습니다".into()));
    }
    let board = store.load_board(false).map(|b| b.0).unwrap_or_else(|_| super::board::default_board());
    let Some(mut changed) = super::task::check_done(&task, &board, now, done, rng) else { return Ok(false) };
    store.save_task(&mut changed, now)?;
    Ok(true)
}

/// `set_done` 를 지금 시계로
pub fn set_done_now(store: &Store, id: &str, done: bool) -> Res<bool> {
    set_done(store, id, done, chrono::Local::now().naive_local(), &mut super::rng::Sys::new())
}

/// 노트 카드가 허브 항목의 지금 상태를 가볍게 묻는다(`ergo_peek`, 연동.md §2). 파일 하나만 읽는다. 없으면 `found:false`.
/// 종류별 칸: 할 일 `title done column due start deleted` · 메모 `title deleted` · 회의 `title date deleted` · 일정 `title start end deleted`.
pub fn peek(store: &Store, kind: &str, id: &str) -> Result<Value, String> {
    if !valid_id(id) {
        return Err(format!("허브 항목 id 가 틀립니다: {id}"));
    }
    let missing = json!({"kind": kind, "id": id, "found": false});
    match kind {
        "task" => {
            let Some(t) = store.load_task(id) else { return Ok(missing) };
            let board = store.load_board(false).map(|b| b.0).unwrap_or_else(|_| super::board::default_board());
            let opt = |k: &str| Some(s_of(&t, k)).filter(|s| !s.is_empty()).map(Value::from).unwrap_or(Value::Null);
            Ok(json!({"kind": kind, "id": id, "found": true, "title": s_of(&t, "title"), "deleted": is_true(&t, "deleted"), "done": is_done(&t, &board),
                "column": column_name(&board, &effective_column(&t, &board)), "due": opt("due"), "start": opt("start")}))
        }
        "memo" | "meeting" | "schedule" => {
            let item_kind = match kind {
                "memo" => ItemKind::Note,
                "meeting" => ItemKind::Meet,
                _ => ItemKind::Sched,
            };
            let Some(o) = ItemStore::new(item_kind, &store.data_dir).load(id) else { return Ok(missing) };
            let title = if item_kind == ItemKind::Meet { super::schedule::meeting_title(&o) } else { s_of(&o, "title").to_string() };
            let mut v = json!({"kind": kind, "id": id, "found": true, "title": title, "deleted": is_true(&o, "deleted")});
            for k in ["date", "start", "end"].into_iter().filter(|k| !s_of(&o, k).is_empty()) {
                v[k] = jstr(s_of(&o, k));
            }
            Ok(v)
        }
        other => Err(format!("허브 항목 종류가 틀립니다: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::super::rng::Fixed;
    use super::*;
    use crate::tools::todo::tests::{now, tmp};

    /// 요청함(R0714): 마감일을 넣어 만들고, 완료 체크·되돌리기는 사용자가 옮겨 둔 칸을 지키며 같은 상태면 쓰지 않는다
    #[test]
    fn task_new_due_and_set_done_round_trip() {
        let dir = tmp();
        let store = Store::new(dir.path());
        let mut rng = super::super::rng::Sys::new();
        let id = task_new_due(&store, "[요청] 시험", "", &[("ergo://inbox/20261205-143012-a3f9".into(), "요청".into())], Some("2026-12-12"), now(), &mut rng).unwrap();
        let t = store.load_task(&id).unwrap();
        assert_eq!(s_of(&t, "due"), "2026-12-12");
        assert_eq!(t[KEY][0]["uri"], "ergo://inbox/20261205-143012-a3f9");
        assert!(task_new_due(&store, "x", "", &[], Some("12/12"), now(), &mut rng).is_err(), "날짜 모양이 틀리면 저장하지 않는다");
        assert!(set_done(&store, &id, true, now(), &mut rng).unwrap());
        assert!(!set_done(&store, &id, true, now(), &mut rng).unwrap(), "이미 완료면 쓰지 않는다");
        assert_eq!(peek(&store, "task", &id).unwrap()["done"], json!(true));
        assert!(set_done(&store, &id, false, now(), &mut rng).unwrap());
        assert_eq!(peek(&store, "task", &id).unwrap()["done"], json!(false));
        assert!(!set_done(&store, &id, false, now(), &mut rng).unwrap());
        assert!(set_done(&store, "l0000000x", true, now(), &mut rng).is_err());
        assert!(set_done(&store, "../x", true, now(), &mut rng).is_err());
    }

    /// 사용자가 허브에서 옮겨 둔 칸은 완료 체크 전에는 건드리지 않고, 완료를 풀면 완료 전 칸(그 칸)으로 돌아간다
    #[test]
    fn set_done_returns_to_the_column_the_user_had_chosen() {
        let dir = tmp();
        let store = Store::new(dir.path());
        let mut rng = super::super::rng::Sys::new();
        let id = task_new(&store, "[요청] 칸 시험", "", &[], now(), &mut rng).unwrap();
        let board = store.load_board(false).unwrap().0;
        let mid = super::super::board::column_ids(&board).get(1).cloned().expect("둘째 칸");
        let mut t = store.load_task(&id).unwrap();
        t = super::super::task::move_to_column(&t, &mid, &board, now(), &mut rng);
        store.save_task(&mut t, now()).unwrap();
        set_done(&store, &id, true, now(), &mut rng).unwrap();
        set_done(&store, &id, false, now(), &mut rng).unwrap();
        let back = store.load_task(&id).unwrap();
        assert_eq!(super::super::board::effective_column(&back, &board), mid);
    }

    #[test]
    fn shape_accepts_the_three_apps_and_rejects_the_rest() {
        for ok in ["ergo://note/a.md", "ERGO://Pad/축/a.odpad#r1", "ergo://hub/task/t20261204-100000-abcdef", "ergo://note/설계/축.md?vault=연구#하중", "ergo://inbox/20261205-143012-a3f9", "ergo://library/it-5d21c0aa#출처"] {
            assert!(shape_ok(ok), "{ok}");
        }
        for bad in ["", "ergo://", "ergo://note/", "ergo://web/x", "https://a.b/c", "javascript:alert(1)", "ergo://note/a b", "ergo://note/a\nb", "ergo://note/a\u{0}", "ergonote://note/a", &format!("ergo://note/{}", "a".repeat(2050))] {
            assert!(!shape_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn clean_list_keeps_valid_rows_assigns_ids_and_refuses_bad_new_rows() {
        let mut rng = Fixed(vec![0x1234_5678, 0xdead_beef, 0x0bad_f00d], 0);
        let v = json!([
            {"id": "lkeep0001", "uri": "ergo://note/a.md", "title": "  노트   A ", "added": "2026-12-01T09:00:00"},
            {"uri": "ergo://pad/x.odpad#r1", "title": "패드"},
            {"id": "lkeep0001", "uri": "ergo://hub/task/t1", "title": "같은 id"},
            {"id": "bad id", "uri": "ergo://hub/memo/m1"},
            "text", 7
        ]);
        let out = clean_list(&v, now(), &mut rng, &[]).unwrap();
        assert_eq!(out.len(), 4);
        assert_eq!(out[0], json!({"id": "lkeep0001", "uri": "ergo://note/a.md", "title": "노트 A", "added": "2026-12-01T09:00:00"}));
        assert_eq!(out[1]["id"], "l12345678");
        assert_eq!(out[1]["added"], "2026-09-11T10:00:00");
        assert_eq!(out[2]["id"], "ldeadbeef", "같은 id 의 뒤 줄은 새 id 로 산다");
        assert_eq!(out[3]["id"], "l0badf00d", "id 모양이 틀린 줄도 새 id");
        assert!(clean_list(&Value::Null, now(), &mut rng, &[]).unwrap().is_empty());
        // 새로 붙이는 줄의 모양이 틀리면 말없이 버리지 않고 오류
        assert!(clean_list(&json!([{"uri": "http://evil", "title": "x"}]), now(), &mut rng, &[]).is_err());
    }

    /// 상한은 새로 붙이는 것에만: 이미 20개를 넘은 할 일(합치기 결과)은 그대로 저장되고, 새 줄이 넘기면 오류
    #[test]
    fn the_cap_only_stops_new_rows() {
        let mut rng = super::super::rng::Sys::new();
        let old: Vec<Value> = (0..22).map(|i| json!({"id": format!("lold{i:04}"), "uri": format!("ergo://note/{i}.md"), "title": "", "added": "2026-12-01T09:00:00"})).collect();
        let known: Vec<String> = old.iter().map(|l| l["id"].as_str().unwrap().to_string()).collect();
        assert_eq!(clean_list(&Value::Array(old.clone()), now(), &mut rng, &known).unwrap().len(), 22, "이미 붙어 있던 22줄은 그대로");
        let mut more = old.clone();
        more.push(json!({"uri": "ergo://note/new.md"}));
        assert!(clean_list(&Value::Array(more), now(), &mut rng, &known).is_err(), "새 줄이 상한을 넘기면 오류");
        let many: Vec<Value> = (0..=MAX_LINKS).map(|i| json!({"uri": format!("ergo://note/{i}.md")})).collect();
        assert!(clean_list(&Value::Array(many), now(), &mut rng, &[]).is_err());
        let exactly: Vec<Value> = (0..MAX_LINKS).map(|i| json!({"uri": format!("ergo://note/{i}.md")})).collect();
        assert_eq!(clean_list(&Value::Array(exactly), now(), &mut rng, &[]).unwrap().len(), MAX_LINKS);
    }

    /// 이미 붙어 있던 줄은 모르는 칸·모르는 앱 링크도 그대로(검사는 새로 붙이는 것에만)
    #[test]
    fn rows_that_were_already_attached_keep_unknown_fields_and_unknown_apps() {
        let mut rng = super::super::rng::Sys::new();
        let odd = json!({"id": "lodd00001", "uri": "ergo://viewer/도면.dwg", "title": "새 앱", "added": "2026-12-01T09:00:00", "future": {"x": 1}});
        let out = clean_list(&json!([odd.clone()]), now(), &mut rng, &["lodd00001".to_string()]).unwrap();
        assert_eq!(out, vec![odd.clone()]);
        assert!(clean_list(&json!([odd]), now(), &mut rng, &[]).is_err(), "새로 붙이면 모르는 앱은 거절");
    }

    /// 새 줄의 링크 글자는 껍데기와 같은 꼴로 맞춰 중복을 가린다: 머리글·앱 이름은 소문자, 퍼센트 부호화는 대문자·날 한글 → 부호화, 경로 대소문자는 구분
    #[test]
    fn new_rows_are_normalized_and_deduplicated_but_path_case_is_kept() {
        assert_eq!(canonical_uri("ERGO://Note/하.md#제목"), "ergo://note/%ED%95%98.md#%EC%A0%9C%EB%AA%A9");
        assert_eq!(canonical_uri("ergo://note/%ed%95%98.md"), "ergo://note/%ED%95%98.md");
        assert_eq!(canonical_uri("ergo://note/%41%2f.md?vault=a%20b"), "ergo://note/A%2F.md?vault=a%20b");
        assert_ne!(canonical_uri("ergo://note/A.md"), canonical_uri("ergo://note/a.md"));
        let mut rng = super::super::rng::Sys::new();
        let v = json!([{"uri": "ergo://note/하.md"}, {"uri": "ERGO://NOTE/%ED%95%98.md"}, {"uri": "ergo://note/%ed%95%98.md"}, {"uri": "ergo://note/A.md"}, {"uri": "ergo://note/a.md"}]);
        let out = clean_list(&v, now(), &mut rng, &[]).unwrap();
        let uris: Vec<&str> = out.iter().map(|l| l["uri"].as_str().unwrap()).collect();
        assert_eq!(uris, ["ergo://note/%ED%95%98.md", "ergo://note/A.md", "ergo://note/a.md"]);
    }

    #[test]
    fn overwrite_merge_keeps_mine_and_new_remote_rows_but_not_rows_i_deleted() {
        let row = |id: &str| json!({"id": id, "uri": format!("ergo://note/{id}.md")});
        let o = |ls: Vec<Value>| super::super::tests::o(json!({"links": ls}));
        let (base, cur) = (o(vec![row("la"), row("lb")]), o(vec![row("la"), row("lb"), row("lc")]));
        let merged = merge_overwrite(&cur, &base, &[row("la")]); // 나는 lb 를 지웠고, 다른 곳에서 lc 가 붙었다
        let ids: Vec<&str> = merged.iter().map(|l| l["id"].as_str().unwrap()).collect();
        assert_eq!(ids, ["la", "lc"]);
    }

    /// 덮어쓰기 합치기도 상한으로 거절하지 않는다 — 20개에 다른 곳의 둘이 붙어 22개가 돼도 저장된다
    #[test]
    fn overwrite_merge_accepts_more_than_the_cap() {
        let row = |i: usize| json!({"id": format!("lrow{i:04}"), "uri": format!("ergo://note/{i}.md")});
        let o = |ls: Vec<Value>| super::super::tests::o(json!({"links": ls}));
        let base: Vec<Value> = (0..20).map(row).collect();
        let cur: Vec<Value> = (0..22).map(row).collect();
        let merged = merge_overwrite(&o(cur), &o(base.clone()), &base);
        assert_eq!(merged.len(), 22);
    }

    #[test]
    fn task_new_puts_a_task_on_top_of_the_first_column_with_links() {
        let t = tmp();
        let store = Store::new(t.path());
        let links = vec![("ergo://note/설계/축.md".to_string(), "축".to_string())];
        let id = task_new(&store, "  베어링 발주  ", "메모\r\n둘째 줄", &links, now(), &mut Fixed(vec![0xabcdef, 0x7, 0x9], 0)).unwrap();
        let got = store.load_task(&id).unwrap();
        assert_eq!(s_of(&got, "title"), "베어링 발주");
        assert_eq!(s_of(&got, "note"), "메모\n둘째 줄");
        assert_eq!(got["links"][0]["uri"], "ergo://note/설계/축.md");
        assert_eq!(got["links"][0]["title"], "축");
        assert_eq!(got["links"][0]["added"], "2026-09-11T10:00:00");
        // 두 번째는 첫 칸 맨 위(순서값이 더 작다)
        let id2 = task_new(&store, "둘째", "", &[], now(), &mut Fixed(vec![0x111111, 0x2, 0x3], 0)).unwrap();
        let second = store.load_task(&id2).unwrap();
        assert!(second["order"].as_f64() < got["order"].as_f64());
        assert!(second.get("links").is_none(), "붙임이 없으면 키도 없다");
        for (title, note, ls) in [("", "", vec![]), ("   ", "", vec![]), (&"가".repeat(201)[..], "", vec![]), ("t", &"가".repeat(MAX_NOTE_CHARS + 1)[..], vec![]), ("t", "", vec![("http://x".to_string(), String::new())])] {
            assert!(task_new(&store, title, note, &ls, now(), &mut Fixed(vec![5], 0)).is_err(), "{title:?}");
        }
        assert_eq!(store.load_tasks(None).0.len(), 2, "거절한 것은 저장하지 않는다");
    }

    #[test]
    fn peek_reads_one_file_per_kind_and_refuses_bad_ids() {
        let t = tmp();
        let store = Store::new(t.path());
        let id = task_new(&store, "발주", "", &[], now(), &mut Fixed(vec![0xabc], 0)).unwrap();
        let p = peek(&store, "task", &id).unwrap();
        assert_eq!((p["found"].as_bool(), p["title"].as_str(), p["done"].as_bool(), p["deleted"].as_bool()), (Some(true), Some("발주"), Some(false), Some(false)));
        assert!(p["column"].as_str().is_some_and(|c| !c.is_empty()));
        assert_eq!(peek(&store, "task", "t-nope").unwrap()["found"], false);
        for kind in ["memo", "meeting", "schedule"] {
            assert_eq!(peek(&store, kind, "x1").unwrap()["found"], false, "{kind}");
        }
        for bad in ["../x", "a/b", "", &"a".repeat(65), "a b"] {
            assert!(peek(&store, "task", bad).is_err(), "{bad:?}");
        }
        assert!(peek(&store, "board", "x").is_err());
    }
}
