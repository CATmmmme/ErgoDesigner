//! 날짜 지난 것만 보기(`filter.late`)와 한꺼번에 완료(`complete_late`) 흐름 시험 — 무엇이 '지난 것' 인지, 화면이 준 것만 완료되는지,
//! 되돌리면 방금 완료한 것만 돌아오고 원래 완료였던 것은 그대로인지. 값은 모두 지어낸 것.

use chrono::{NaiveDate, NaiveDateTime};
use drawbom_core::tools::todo::api::call_at;
use serde_json::{json, Value};

fn now() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(2026, 11, 18).unwrap().and_hms_opt(9, 30, 0).unwrap()
}

fn c(name: &str, args: Value) -> Value {
    call_at(name, &args, now()).unwrap_or_else(|e| panic!("{name} 실패: {e}"))
}

fn titles(v: &Value) -> Vec<String> {
    v.as_array().unwrap().iter().map(|x| x["title"].as_str().unwrap().to_string()).collect()
}

fn late(tags: Value) -> Value {
    json!({"tags": tags, "late": true})
}

/// 완료칸을 뺀 칸들의 카드 제목
fn open_cards(filter: Value) -> Vec<String> {
    c("kanban", json!({"filter": filter}))["columns"].as_array().unwrap().iter().filter(|k| k["done"] == false).flat_map(|k| titles(&k["cards"])).collect()
}

#[test]
fn late_flow() {
    let dir = tempfile::tempdir().unwrap();
    std::env::set_var("ERGOHUB_TODO_DIR", dir.path());
    let columns = c("kanban", json!({}))["columns"].as_array().unwrap().clone();
    let (first, second) = (columns[0]["id"].clone(), columns[1]["id"].clone());
    let mut id = std::collections::HashMap::new();
    for (title, cid, label, due) in [
        ("지난달", &first, "green", "2026-10-30"),
        ("어제", &second, "", "2026-11-17"),
        ("오늘", &first, "green", "2026-11-18"),
        ("내일", &first, "", "2026-11-19"),
        ("날짜 없음", &first, "", ""),
        ("벌써 완료", &first, "", "2026-11-10"),
    ] {
        let r = c("save_form", json!({"form": {"title": title, "cid": cid, "priority": "normal", "start": "", "due": due, "note": "", "label": label}}));
        assert_eq!(r["ok"], true, "{r}");
        id.insert(title, r["saved_id"].as_str().unwrap().to_string());
    }
    c("toggle_done", json!({"tid": id["벌써 완료"]}));
    c("sched_save", json!({"form": {"person": "가나", "title": "출장", "start": "2026-11-17", "end": "2026-11-17", "kind": "출장", "note": ""}}));

    // ── 지난 것 = 마감이 오늘보다 앞이고 완료 전. 오늘 마감·날짜 없음·완료한 것은 아니다 ──
    let mut k = open_cards(late(json!([])));
    k.sort();
    assert_eq!(k, ["어제", "지난달"]);
    assert_eq!(open_cards(late(json!(["green"]))), ["지난달"], "태그 필터와 같이 걸린다");
    assert_eq!(c("undated", json!({"filter": late(json!([]))}))["count"], 0);
    let cal = c("calendar", json!({"month": [2026, 11], "sel": "2026-11-18", "lanes": 9, "filter": late(json!([]))}));
    let bars: Vec<String> = cal["weeks"].as_array().unwrap().iter().flat_map(|w| titles(&w["bars"])).collect();
    assert_eq!(bars, ["지난달", "어제"], "달력에는 지난 할 일만 — 완료·일정은 빠진다");
    // 그날 목록은 고른 날과 상관없이 지난 것 전부를 오래된 것부터
    let d = c("day_list", json!({"date": "2026-11-18", "filter": late(json!([]))}));
    assert_eq!((titles(&d["rows"]), &d["late"], d["plan"].as_array().unwrap().len()), (vec!["지난달".to_string(), "어제".into()], &json!(true), 0));
    let st = c("state", json!({"filter": late(json!([]))}));
    assert_eq!(st["late"].as_array().unwrap().len(), 2);
    assert_eq!(c("state", json!({"filter": {"tags": ["green"]}}))["late"], json!([id["지난달"]]), "건수는 지난 것만 보기를 켜기 전에도 태그 필터를 따른다");

    // ── 한꺼번에 완료: 넘긴 것 가운데 지금도 지난 것만 ──
    let before_done = c("task_get", json!({"tid": id["벌써 완료"]}))["task"].clone();
    let r = c("complete_late", json!({"ids": [id["지난달"], id["어제"], id["내일"], id["벌써 완료"]]}));
    assert!(r["msg"].as_str().unwrap().starts_with("지난 할 일 2건 완료"), "{r}");
    assert_eq!(open_cards(late(json!([]))).len(), 0);
    assert!(open_cards(Value::Null).contains(&"내일".to_string()));
    assert_eq!(c("complete_late", json!({"ids": [id["지난달"]]})), json!(false), "이미 완료 = 바뀐 것 없음");

    // ── 되돌리기: 방금 완료한 둘만 원래 칸으로, 벌써 완료였던 것은 그대로 ──
    let (b, a) = (r["before"].as_object().unwrap(), r["after"].as_object().unwrap());
    assert_eq!(b.len(), 2);
    let items: Vec<Value> = b.iter().map(|(i, x)| json!({"id": i, "want": x, "expect": a[i]})).collect();
    c("put_tasks", json!({"items": items, "verb": "되돌림"}));
    let k = c("kanban", json!({"filter": late(json!([]))}));
    assert_eq!((titles(&k["columns"][0]["cards"]), titles(&k["columns"][1]["cards"])), (vec!["지난달".to_string()], vec!["어제".to_string()]));
    assert_eq!(c("task_get", json!({"tid": id["벌써 완료"]}))["task"], before_done);
}
