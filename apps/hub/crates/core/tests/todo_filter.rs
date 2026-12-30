//! 태그 필터(`filter: {tags, untagged}`) 흐름 시험 — 칸반·달력·그날 목록·날짜 없음·일정·회의가 같은 필터로 걸러지고,
//! 거른 채 카드를 옮겨도 숨은 카드의 순서가 흐트러지지 않는지. 값은 모두 지어낸 것.

use chrono::{NaiveDate, NaiveDateTime};
use drawbom_core::tools::todo::api::call_at;
use serde_json::{json, Value};

fn now() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 11, 18).unwrap().and_hms_opt(9, 30, 0).unwrap()
}

fn c(name: &str, args: Value) -> Value {
    call_at(name, &args, now()).unwrap_or_else(|e| panic!("{name} 실패: {e}"))
}

fn titles(v: &Value, key: &str) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x[key].as_str().unwrap().to_string()).collect()
}

fn cards(filter: Value) -> Vec<String> {
    titles(&c("kanban", json!({"filter": filter}))["columns"][0]["cards"], "title")
}

#[test]
fn filter_flow() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("ERGOHUB_TODO_DIR", dir.path());
    let (home, work) = ("green", "#123abc");
    let cid = c("kanban", json!({}))["columns"][0]["id"].as_str().unwrap().to_string();
    let mut id = std::collections::HashMap::new();
    for (title, label, due) in [("집1", home, "2026-11-20"), ("일1", work, "2026-11-20"), ("집2", home, ""), ("일2", work, ""), ("맨1", "", "2026-11-20")] {
        let r = c("save_form", json!({"form": {"title": title, "cid": cid, "priority": "normal", "start": "", "due": due, "note": "", "label": label}}));
        assert_eq!(r["ok"], true, "{r}");
        id.insert(title, r["saved_id"].as_str().unwrap().to_string());
    }
    // 순서를 정해 놓는다: 집1 일1 집2 일2 맨1
    for t in ["집1", "일1", "집2", "일2", "맨1"] {
        c("drop_column", json!({"moved": id[t], "cid": cid}));
    }
    assert_eq!(cards(Value::Null), ["집1", "일1", "집2", "일2", "맨1"]);

    // ── 거르기: 태그 하나·여럿·태그 없음·빈 필터 ──
    assert_eq!(cards(json!({"tags": [home]})), ["집1", "집2"]);
    assert_eq!(cards(json!({"tags": ["#123ABC"]})), ["일1", "일2"], "색 키의 대소문자는 가리지 않는다");
    assert_eq!(cards(json!({"tags": [home, work]})), ["집1", "일1", "집2", "일2"]);
    assert_eq!(cards(json!({"tags": [home], "untagged": true})), ["집1", "집2", "맨1"]);
    assert_eq!(cards(json!({"tags": [], "untagged": true})), ["맨1"]);
    assert_eq!(cards(json!({"tags": [], "untagged": false})).len(), 5, "빈 필터 = 모두");
    let k = c("kanban", json!({"filter": {"tags": [home]}}));
    assert_eq!(k["columns"][0]["count"], 2);
    assert_eq!(k["order"].as_array().unwrap().len(), 2);

    // ── 거른 채 옮기기: 집2 를 집1 앞으로 → 숨은 카드들의 앞뒤는 그대로 ──
    c("drop_card", json!({"moved": id["집2"], "target": id["집1"], "filter": {"tags": [home]}}));
    assert_eq!(cards(json!({"tags": [home]})), ["집2", "집1"]);
    let rest: Vec<String> = cards(Value::Null).into_iter().filter(|t| !t.starts_with('집')).collect();
    assert_eq!(rest, ["일1", "일2", "맨1"]);
    // 위/아래로도 보이는 카드 기준(집1 은 보이는 끝이라 더 못 내려간다)
    assert_eq!(c("nudge", json!({"tid": id["집1"], "delta": 1, "filter": {"tags": [home]}})), json!(false));
    c("nudge", json!({"tid": id["집1"], "delta": -1, "filter": {"tags": [home]}}));
    assert_eq!(cards(json!({"tags": [home]})), ["집1", "집2"]);

    // ── 일정: 편집 창이 태그를 함께 저장하고, 새 창은 기본 태그를 받는다 ──
    let o = c("sched_open", json!({"defaults": {"start": "2026-11-20", "end": "2026-11-20", "label": home}}));
    assert_eq!(o["fields"]["label"], home);
    let mut form = o["fields"].clone();
    form["title"] = json!("병원");
    let s = c("sched_save", json!({"form": form, "opened": o["fields"]}));
    assert_eq!(s["ok"], true, "{s}");
    assert_eq!(s["item"]["label"], home);
    let sid = s["plan"]["id"].as_str().unwrap().to_string();
    let mut f2 = o["fields"].clone();
    f2["title"] = json!("출장");
    f2["label"] = json!(work);
    c("sched_save", json!({"form": f2, "opened": o["fields"]}));
    assert_eq!(titles(&c("schedule_list", json!({"filter": {"tags": [home]}}))["rows"], "title"), ["병원"]);
    assert_eq!(c("schedule_list", json!({}))["count"], 2);

    // 태그 칸이 없는 입력은 저장된 태그를 지우지 않는다 · 빈 값은 지운다
    let o = c("sched_open", json!({"sid": sid}));
    let mut old = o["fields"].clone();
    old.as_object_mut().unwrap().remove("label");
    old["title"] = json!("병원 예약");
    let r = c("sched_save", json!({"sid": sid, "form": old, "opened": o["fields"]}));
    assert_eq!((r["item"]["title"].as_str(), r["item"]["label"].as_str()), (Some("병원 예약"), Some(home)));

    // ── 회의 ──
    let m = c("meeting_new", json!({"day": "2026-11-20", "title": "주간"}));
    c("plan_update", json!({"kind": "meeting", "id": m["plan"]["id"], "values": {"label": work}}));
    assert_eq!(c("meeting_list", json!({"filter": {"tags": [work]}}))["found"], 1);
    assert_eq!(c("meeting_list", json!({"filter": {"tags": [home]}}))["found"], 0);
    let m2 = c("meeting_new", json!({"day": "2026-10-01", "title": "", "label": home}));
    assert_eq!(m2["item"]["label"], home, "태그 하나만 보는 필터에서 만든 회의는 그 태그로");

    // ── 달력·그날 목록·날짜 없음: 할 일·일정·회의가 함께 걸러진다 ──
    let bars = |f: Value| -> Vec<String> {
        let v = c("calendar", json!({"month": [2026, 11], "sel": "2026-11-20", "lanes": 9, "filter": f}));
        v["weeks"].as_array().unwrap().iter().flat_map(|w| titles(&w["bars"], "title")).collect()
    };
    assert_eq!(bars(Value::Null).len(), 6);
    let b = bars(json!({"tags": [home]}));
    assert_eq!(b.len(), 2, "{b:?}");
    let d = c("day_list", json!({"date": "2026-11-20", "filter": {"tags": [work]}}));
    assert_eq!(titles(&d["rows"], "title"), ["일1"]);
    assert_eq!(d["plan"].as_array().unwrap().len(), 2, "출장·주간 회의");
    assert!(d["plan"].as_array().unwrap().iter().all(|p| p["label"] == work), "그날 목록의 일정·회의도 태그를 준다(왼쪽 표시 색) {d}");
    assert_eq!(titles(&c("undated", json!({"filter": {"tags": [home]}}))["rows"], "title"), ["집2"]);

    // 빈 태그로 저장하면 지워진다
    let o = c("sched_open", json!({"sid": sid}));
    let mut f3 = o["fields"].clone();
    f3["label"] = json!("");
    let r = c("sched_save", json!({"sid": sid, "form": f3, "opened": o["fields"]}));
    assert!(r["item"].get("label").is_none(), "{r}");
}
