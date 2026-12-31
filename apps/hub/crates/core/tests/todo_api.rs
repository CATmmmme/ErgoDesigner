//! 할 일 관리 화면 다리(`api::call_at`) 흐름 시험 — 화면이 보내는 명령 그대로 한 묶음을 돌린다. 값은 모두 지어낸 것.
//! 환경변수는 프로세스 하나라 시험 하나(`flow`)가 순서대로 모두 본다.

use chrono::{NaiveDate, NaiveDateTime};
use drawbom_core::tools::todo::api::call_at;
use serde_json::{json, Value};

fn now() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 11, 18).unwrap().and_hms_opt(9, 30, 0).unwrap()
}

fn c(name: &str, args: Value) -> Value {
    call_at(name, &args, now()).unwrap_or_else(|e| panic!("{name} 실패: {e}"))
}

fn item(id: &str) -> Value {
    c("memo_list", json!({}))["items"].as_array().unwrap().iter().find(|n| n["id"] == id).cloned().unwrap()
}

fn ids(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect()
}

#[test]
fn flow() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("ERGOHUB_TODO_DIR", dir.path());

    // ── 읽기: 빈 데이터 ──
    let st = c("state", json!({}));
    assert_eq!(st["today"], "2026-11-18");
    assert_eq!(st["board_ok"], true);
    let k = c("kanban", json!({}));
    let cols: Vec<String> = k["columns"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect();
    assert!(cols.len() >= 3, "{cols:?}");

    // ── 할 일 만들기(편집 창 저장) ──
    let open = c("dialog_open", json!({"defaults": {"due": "2026-11-20"}}));
    assert_eq!(open["is_new"], true);
    let mut ids_made = vec![];
    for (title, due) in [("보고서 정리", "2026-11-20"), ("자재 발주", "2026-11-25"), ("날짜 없는 일", "")] {
        let r = c("save_form", json!({"form": {"title": title, "cid": cols[0], "priority": "normal", "start": "", "due": due, "note": "", "label": ""}}));
        assert_eq!(r["ok"], true, "{r}");
        ids_made.push(r["saved_id"].as_str().unwrap().to_string());
    }
    let k = c("kanban", json!({}));
    let first = &k["columns"][0];
    assert_eq!(first["count"], 3);
    let titles: Vec<String> = first["cards"].as_array().unwrap().iter().map(|x| x["title"].as_str().unwrap().to_string()).collect();
    assert_eq!(titles.len(), 3);
    assert!(titles.contains(&"자재 발주".to_string()));

    // ── 칸 사이 끌기 → 되돌리기 ──
    let moved = c("drop_column", json!({"moved": ids_made[0], "cid": cols[1]}));
    assert!(moved["msg"].as_str().unwrap().starts_with("옮김: "), "{moved}");
    let k = c("kanban", json!({}));
    assert_eq!(k["columns"][1]["count"], 1);
    // 되돌리기 = put_tasks(want=before, expect=after)
    let (before, after) = (moved["before"].as_object().unwrap().clone(), moved["after"].as_object().unwrap().clone());
    let items: Vec<Value> = before.iter().map(|(id, b)| json!({"id": id, "want": b, "expect": after[id]})).collect();
    let undo = c("put_tasks", json!({"items": items}));
    assert!(undo["state"].is_object(), "{undo}");
    assert_eq!(c("kanban", json!({}))["columns"][1]["count"], 0);

    // ── 달력 ──
    let cal = c("calendar", json!({"view": "month", "month": [2026, 11], "sel": "2026-11-20", "hide_done": false, "lanes": 3}));
    assert_eq!(cal["title"], "2026년 11월");
    let bars: usize = cal["weeks"].as_array().unwrap().iter().map(|w| w["bars"].as_array().unwrap().len()).sum();
    assert!(bars >= 2, "막대 {bars} {}", cal.to_string().chars().take(1500).collect::<String>());
    let day = c("day_list", json!({"date": "2026-11-20", "view": "month", "hide_done": false}));
    assert_eq!(ids(&day["rows"]).len(), 1);
    let und = c("undated", json!({"hide_done": false}));
    assert_eq!(und["rows"].as_array().map(Vec::len).or(und["items"].as_array().map(Vec::len)), Some(1), "{und}");

    // ── 삭제(휴지통) → 되살리기 ──
    let del = c("delete_task", json!({"tid": ids_made[2]}));
    assert!(del["msg"].as_str().unwrap().contains("휴지통으로"), "{del}");
    assert_eq!(c("trash", json!({}))["rows"].as_array().map(Vec::len).or(c("trash", json!({}))["items"].as_array().map(Vec::len)), Some(1));
    let res = c("restore_tasks", json!({"tids": [ids_made[2]]}));
    assert!(res["msg"].as_str().unwrap().starts_with("되살림"), "{res}");

    // ── 일정 ──
    let s = c("sched_save", json!({"form": {"person": "가나", "title": "교육", "start": "2026-11-19", "end": "2026-11-20", "kind": "교육", "note": ""}}));
    assert_eq!(s["ok"], true, "{s}");
    assert!(s["msg"].as_str().unwrap().starts_with("일정을 더했습니다"), "{s}");
    let list = c("schedule_list", json!({}));
    assert_eq!(list["count"], 1);
    let sid = list["rows"][0]["id"].as_str().unwrap().to_string();
    let bad = c("sched_save", json!({"form": {"person": "", "title": "", "start": "2026-11-19", "end": "2026-11-19", "kind": "교육"}}));
    assert_eq!(bad["error"], "사람이나 제목 중 하나는 적으세요");
    let upd = c("plan_update", json!({"kind": "schedule", "id": sid, "values": {"deleted": true}, "label": "일정 지움"}));
    assert_eq!(upd["plan"]["changed"], true, "{upd}");
    assert_eq!(c("schedule_list", json!({}))["count"], 0);
    assert_eq!(c("schedule_list", json!({"deleted": true}))["count"], 1);
    // 일정 되돌리기(조건부)
    let p = &upd["plan"];
    let put = c("plan_put", json!({"kind": "schedule", "want": p["before"], "expect": p["after"], "fields": p["fields"], "verb": "되돌림"}));
    assert!(put["msg"].as_str().unwrap().starts_with("되돌림"), "{put}");
    assert_eq!(c("schedule_list", json!({}))["count"], 1);

    // ── 회의 → 할 일로 보내기(겹치지 않음) ──
    let m = c("meeting_new", json!({"day": "2026-11-18", "title": "주간 점검"}));
    assert_eq!(m["ok"], true, "{m}");
    let mid = m["plan"]["id"].as_str().unwrap().to_string();
    let line = c("line_new", json!({"kind": "todo", "text": "도면 확인 11/24"}));
    let lid = line["line"]["id"].as_str().unwrap().to_string();
    let saved = c("meeting_save", json!({"mid": mid, "edit": {"id": mid, "lines": [line["line"]]}, "base": m["item"], "fields": ["lines"]}));
    assert_eq!(saved["ok"], true, "{saved}");
    let sent = c("send_line", json!({"mid": mid, "lid": lid}));
    assert_eq!(sent["ok"], true, "{sent}");
    let again = c("send_line", json!({"mid": mid, "lid": lid}));
    assert_eq!(again["already"], true, "{again}");
    assert_eq!(c("meeting_of_task", json!({"tid": sent["task"]}))["mid"], mid);
    assert_eq!(c("meeting_get", json!({"mid": mid}))["linked"], json!([true]));
    let band = c("band", json!({}));
    assert!(band["rows"].is_array());

    // ── 종류 ──
    let ka = c("kind_add", json!({"name": "휴가2", "color": "#336699"}));
    assert_eq!(ka["ok"], true, "{ka}");
    let dup = c("kind_add", json!({"name": "휴가2", "color": "#336699"}));
    assert_eq!(dup["ok"], false);

    // ── 메모판 ──
    let n1 = c("memo_new", json!({"x": 20, "y": 10, "body": "# 첫 메모\n- [ ] 할 일"}));
    let n2 = c("memo_new", json!({"x": 400, "y": 10, "body": "둘째"}));
    let (i1, i2) = (n1["id"].as_str().unwrap().to_string(), n2["id"].as_str().unwrap().to_string());
    let list = c("memo_list", json!({"prepare": true}));
    assert_eq!(list["items"].as_array().unwrap().len(), 2);
    assert_eq!(list["items"][0]["x"], 16.0); // 격자(16)에 붙음
    // 같은 시각이라도 나중에 만든 것이 위(z 가 계속 커짐)
    assert_eq!(list["items"][1]["id"], i2);
    // 체크 줄
    let t = c("memo_toggle_check", json!({"id": i1, "line": 1, "body": "# 첫 메모\n- [ ] 할 일"}));
    assert_eq!(t["changes"].as_array().unwrap().len(), 1, "{t}");
    assert_eq!(item(&i1)["body"], "# 첫 메모\n- [x] 할 일");
    assert_eq!(c("memo_list", json!({}))["items"][1]["id"], i1); // 바꾼 메모는 맨 앞(위)으로
    // 그 사이 글이 바뀐 줄은 건너뜀
    let t = c("memo_toggle_check", json!({"id": i1, "line": 1, "body": "다른 글\n- [ ] 할 일"}));
    assert_eq!(t["changes"], json!([]));
    // 연결 → 목록의 연결선
    c("memo_link", json!({"source": i1, "target": i2}));
    assert_eq!(c("memo_list", json!({}))["links"].as_array().unwrap().len(), 1);
    // 끌기 미리보기·놓기: 둘 다 (+19, +13) → 격자 (16→32?) 아님 — 20→16, +19 = 39 → 32
    let items = c("memo_list", json!({}))["items"].clone();
    let g = c("memo_geo", json!({"items": items, "op": "move", "ids": [i1], "dx": 19, "dy": 13}));
    assert_eq!(g["previews"][&i1]["x"], 32.0);
    assert_eq!(g["shown"][&i1]["x"], 16.0 + 19.0); // 그리는 자리는 포인터를 그대로
    let done = c("memo_commit", json!({"items": items, "op": "move", "ids": [i1], "dx": 19, "dy": 13}));
    assert_eq!(done["changes"].as_array().unwrap().len(), 1);
    assert_eq!(done["changes"][0]["fields"], json!(["x", "y"]));
    // 되돌리기
    let ch = &done["changes"][0];
    let put = c("memo_put", json!({"puts": [{"want": ch["before"], "expect": ch["after"], "fields": ch["fields"]}]}));
    assert_eq!(put["msg"], "메모를 되돌렸습니다");
    assert_eq!(c("memo_list", json!({}))["items"].as_array().unwrap().iter().find(|n| n["id"] == i1).unwrap()["x"], 16.0);
    // 접기
    c("memo_collapse", json!({"ids": [i1, i2]}));
    assert!(c("memo_list", json!({}))["items"].as_array().unwrap().iter().all(|n| n["collapsed"] == true && n["h"] == 40.0));
    // 지우기 → 지운 메모 목록 → 영구 삭제(연결도 지워짐)
    c("memo_change", json!({"changes": {i2.clone(): {"deleted": true}}}));
    assert_eq!(c("memo_list", json!({"deleted": true}))["items"].as_array().unwrap().len(), 1);
    let pg = c("memo_purge", json!({"ids": [i2], "expected": {i2.clone(): {"deleted": true, "project": null}}}));
    assert_eq!(pg["count"], 1, "{pg}");
    assert_eq!(c("memo_list", json!({}))["links"], json!([]));
    // 글 저장(자르기·되돌리기 기준)
    let body = c("memo_body", json!({"id": i1, "body": "바뀐 글"}));
    assert_eq!(body["ok"], true, "{body}");
    assert_eq!(body["changes"].as_array().unwrap().len(), 1);
    // 노트 카드: 경로만 담고 본문은 링크 한 줄, 크기는 넓게, 붙여넣어도 카드로, 자리 고침은 되돌리기·맨 앞으로에 안 들어간다
    let link = "[시험 준비](ergo://note/a.md?vault=V)";
    let nc = c("memo_new", json!({"x": 0, "y": 600, "body": link, "note": {"path": "a.md", "vault": "V", "print": "1", "text": "본문은 안 담는다"}}));
    let (nid, made) = (nc["id"].as_str().unwrap().to_string(), &nc["item"]);
    assert_eq!((&made["note"], &made["w"], &made["body"]), (&json!({"path": "a.md", "vault": "V", "print": "1"}), &json!(240.0), &json!(link)), "{nc}");
    let z = item(&nid)["z"].clone();
    let fx = c("memo_note_fix", json!({"id": nid, "note": {"path": "b/a.md", "vault": "V", "print": "2"}, "body": "[시험 준비](ergo://note/b/a.md?vault=V)"}));
    assert_eq!((fx["ok"].clone(), fx["changes"].is_null()), (json!(true), true), "{fx}");
    assert_eq!((item(&nid)["note"]["path"].clone(), item(&nid)["z"].clone()), (json!("b/a.md"), z));
    assert_eq!(c("memo_note_fix", json!({"id": i1, "note": {"path": "x.md"}}))["ok"], false); // 보통 메모는 노트 카드가 되지 않는다
    let dup = c("memo_duplicate", json!({"items": [item(&nid)], "x": 0, "y": 900}));
    let did = dup["ids"][0].as_str().unwrap().to_string();
    assert_eq!(item(&did)["note"]["path"], "b/a.md");
    assert_eq!(c("memo_blocks", json!({"texts": {"k": "# 제목\n- 하나"}}))["k"][0]["kind"], "h1");
    // 노트 탭이 옮기면 같은 볼트의 카드만 모두 따라간다
    let store = drawbom_core::tools::todo::store::Store::open();
    let mv = [("b/a.md".to_string(), "c/새 이름.md".to_string(), "[새 이름](ergo://note/c/x.md?vault=V)".to_string())];
    assert_eq!(drawbom_core::tools::todo::link::notes_moved(&store, "다른 볼트", &mv).unwrap(), 0);
    assert_eq!(drawbom_core::tools::todo::link::notes_moved(&store, "V", &mv).unwrap(), 2);
    assert_eq!((item(&nid)["note"]["path"].clone(), item(&did)["body"].clone()), (json!("c/새 이름.md"), json!("[새 이름](ergo://note/c/x.md?vault=V)")));
    // 화면이 옛 경로를 알던 채로 늦게 적는 지문은 옮긴 경로를 덮지 않는다
    let late = c("memo_note_fix", json!({"id": nid, "from": "b/a.md", "note": {"path": "b/a.md", "vault": "V", "print": "3"}, "body": link}));
    assert_eq!((late["ok"].clone(), item(&nid)["note"]["path"].clone(), item(&nid)["note"]["print"].clone()), (json!(false), json!("c/새 이름.md"), json!("2")), "{late}");
    let ok = c("memo_note_fix", json!({"id": nid, "from": "c/새 이름.md", "note": {"path": "c/새 이름.md", "vault": "V", "print": "3"}}));
    assert_eq!((ok["ok"].clone(), item(&nid)["note"]["print"].clone()), (json!(true), json!("3")), "{ok}");
    c("memo_change", json!({"changes": {nid.clone(): {"deleted": true}, did.clone(): {"deleted": true}}}));
    // 프로젝트
    let p = c("memo_project_change", json!({"name": "현장"}));
    assert_eq!(p["ok"], true, "{p}");
    assert_eq!(c("memo_project_check", json!({"name": "현장"}))["error"], "이미 쓰는 프로젝트 이름입니다");
    let pid = p["id"].as_str().unwrap().to_string();
    assert_eq!(c("memo_list", json!({"project": pid}))["items"], json!([]));
    assert_eq!(c("memo_list", json!({"project": ""}))["items"].as_array().unwrap().len(), 1); // 미분류
    // 폴링: 서명이 같으면 변화 없음
    let s1 = c("state", json!({}))["sig"].clone();
    let po = c("poll", json!({"sig": s1}));
    assert_eq!((po["tasks"].clone(), po["plan"].clone(), po["notes"].clone()), (json!(false), json!(false), json!(false)));
    c("memo_new", json!({"x": 0, "y": 0}));
    let po = c("poll", json!({"sig": s1}));
    assert_eq!(po["notes"], true);
    assert_eq!(po["tasks"], false);
}
