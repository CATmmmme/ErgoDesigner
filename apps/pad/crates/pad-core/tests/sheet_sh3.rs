//! W9-1 SH3 시트 편집: 참조 조정·정렬·채우기·잘라 붙이기(`sheet::transform`). 기대값은 손으로 쓴 글.
use pad_core::regions::sheet::{shift_formula, transform};
use serde_json::{Value as Json, json};

fn run(spec: &Json, extra: &Json) -> Result<Json, String> {
    let mut args = extra.clone();
    args["spec"] = spec.clone();
    transform(&args).map(|v| v["spec"].clone())
}

fn cells(v: &Json) -> Vec<(String, String)> {
    v["cells"].as_object().unwrap().iter().map(|(k, v)| (k.clone(), v.as_str().unwrap().to_owned())).collect()
}

fn get<'a>(v: &'a Json, a: &str) -> Option<&'a str> {
    v["cells"][a].as_str()
}

#[test]
fn golden_shift_formula_moves_cells_and_ranges_not_strings_or_functions() {
    // B2 → D5(열 +2, 행 +3), 범위는 양 끝이 같이, 글 상수·LOG10( 은 그대로.
    assert_eq!(shift_formula("=B2*C3+SUM(A1:B2)", 2, 3).unwrap(), "=D5*E6+SUM(C4:D5)");
    assert_eq!(shift_formula("=\"A1\"+LOG10(100)+A1", 1, 1).unwrap(), "=\"A1\"+LOG10(100)+B2");
    assert_eq!(shift_formula("'=A1", 1, 1).unwrap(), "'=A1", "글 칸은 식이 아니다");
    assert_eq!(shift_formula("3 m", 1, 1).unwrap(), "3 m");
    assert_eq!(shift_formula("=x_A1 + A1.y + 1E5 + A1", 0, 1).unwrap(), "=x_A1 + A1.y + 1E5 + A2");
}

#[test]
fn edge_shift_leaves_address_shaped_name_pieces_and_spaced_calls() {
    // 결함 목록 2번: 이름의 첨자 `x_{A1}`·떨어진 호출 `LOG10 (100)` 은 칸 참조가 아니다. 경계는 렉서의 이름 조각(토큰) 기준.
    assert_eq!(shift_formula("=x_{A1}+A1", 0, 1).unwrap(), "=x_{A1}+A2");
    assert_eq!(shift_formula("=LOG10 (100)+LOG10(100)+A1", 0, 1).unwrap(), "=LOG10 (100)+LOG10(100)+A2");
    assert_eq!(shift_formula("=y_{B2}z+A1_x+A1.y+a.A1+A1", 1, 1).unwrap(), "=y_{B2}z+A1_x+A1.y+a.A1+B2");
    assert_eq!(shift_formula("=2A1+SUM( A1:B2 )", 1, 0).unwrap(), "=2B1+SUM( B1:C2 )", "붙은 수 곱·범위 안 공백");
    assert_eq!(shift_formula("=A1 & \"x\"", 0, 1).unwrap(), "=A1 & \"x\"", "렉서가 못 읽는 글(오류 칸)은 참조를 건드리지 않는다");
    // 정렬·잘라 붙이기도 같은 길(`rewrite_formula`)이다.
    let spec = json!({"cells": {"A1": "2", "B1": "=x_{A1}+LOG10 (A1)", "A2": "1", "B2": "=x_{A2}+LOG10 (A2)"}});
    let out = run(&spec, &json!({"action": "sort", "range": "A1:B2", "key": "A"})).unwrap();
    assert_eq!([get(&out, "B1"), get(&out, "B2")], [Some("=x_{A2}+LOG10 (A1)"), Some("=x_{A1}+LOG10 (A2)")], "행이 맞바뀌어도 첨자 이름은 그대로, 호출 인자의 A 칸만 따라간다");
}

#[test]
fn edge_shift_off_sheet_is_an_error() {
    assert!(shift_formula("=A1", -1, 0).is_err());
    assert!(shift_formula("=A1048576", 0, 1).is_err());
    assert!(shift_formula("=XFD1", 1, 0).is_err());
}

#[test]
fn golden_sort_moves_values_and_adjusts_inside_references_only() {
    // 열 A 값 3·1·2 를 오름차순 → 1·2·3. B 는 같은 행 A 를 가리킨다(=A1*2 …): 옮겨 가며 같은 행 참조가 따라간다.
    // C1 은 범위 밖 Z9 를 가리켜 그대로.
    let spec = json!({"cells": {"A1": "3", "B1": "=A1*2+Z9", "A2": "1", "B2": "=A2*2+Z9", "A3": "2", "B3": "=A3*2+Z9", "Z9": "10"}});
    let out = run(&spec, &json!({"action": "sort", "range": "A1:B3", "key": "A"})).unwrap();
    assert_eq!([get(&out, "A1"), get(&out, "A2"), get(&out, "A3")], [Some("1"), Some("2"), Some("3")]);
    assert_eq!([get(&out, "B1"), get(&out, "B2"), get(&out, "B3")], [Some("=A1*2+Z9"), Some("=A2*2+Z9"), Some("=A3*2+Z9")]);
    assert_eq!(get(&out, "Z9"), Some("10"));
    let down = run(&spec, &json!({"action": "sort", "range": "A1:A3", "key": "A", "desc": true})).unwrap();
    assert_eq!([get(&down, "A1"), get(&down, "A2"), get(&down, "A3")], [Some("3"), Some("2"), Some("1")]);
    assert_eq!(get(&down, "B1"), Some("=A1*2+Z9"), "범위 밖 열 B 는 안 움직인다");
}

#[test]
fn edge_sort_orders_numbers_text_blank_and_uses_screen_keys() {
    // 수 < 글 < 빈 칸, 내림차순에서도 빈 칸은 뒤. 글은 대소문자 무시.
    let spec = json!({"cells": {"A1": "b", "A2": "10", "A4": "A", "A5": "2 m"}});
    let up = run(&spec, &json!({"action": "sort", "range": "A1:A5", "key": "A"})).unwrap();
    assert_eq!(cells(&up), [("A1", "2 m"), ("A2", "10"), ("A3", "A"), ("A4", "b")].map(|(a, b)| (a.to_owned(), b.to_owned())));
    let down = run(&spec, &json!({"action": "sort", "range": "A1:A5", "key": "A", "desc": true})).unwrap();
    assert_eq!(cells(&down), [("A1", "b"), ("A2", "A"), ("A3", "10"), ("A4", "2 m")].map(|(a, b)| (a.to_owned(), b.to_owned())));
    // 화면이 준 보이는 값으로 정렬: 식 칸 값이 1 인 행이 앞.
    let f = json!({"cells": {"A1": "=B1", "B1": "x", "A2": "=B2", "B2": "y"}});
    let by_keys = run(&f, &json!({"action": "sort", "range": "A1:A2", "key": "A", "keys": ["9", "1"]})).unwrap();
    assert_eq!([get(&by_keys, "A1"), get(&by_keys, "A2")], [Some("=B2"), Some("=B1")], "범위 밖(B) 참조는 옮겨도 그대로");
}

#[test]
fn edge_sort_rejects_bad_arguments() {
    let spec = json!({"cells": {"A1": "1"}});
    for bad in [
        json!({"action": "sort", "range": "A1:A3", "key": "B"}),
        json!({"action": "sort", "range": "A1:A3", "key": "A", "keys": ["1"]}),
        json!({"action": "sort", "range": "A1:A1048576", "key": "A"}),
        json!({"action": "nope", "range": "A1"}),
        json!({"action": "sort", "range": "zz", "key": "A"}),
    ] {
        assert!(run(&spec, &bad).is_err(), "{bad}");
    }
}

#[test]
fn golden_fill_down_and_right_adjust_relative_references() {
    // A1 = 5, B1 = =A1*2 를 3행까지 아래로: B2 = =A2*2, B3 = =A3*2. A2·A3 는 A1 글 그대로(5).
    let spec = json!({"cells": {"A1": "5", "B1": "=A1*2", "A2": "old"}});
    let out = run(&spec, &json!({"action": "fill_down", "range": "A1:B3"})).unwrap();
    assert_eq!(cells(&out).len(), 6);
    assert_eq!([get(&out, "A2"), get(&out, "A3"), get(&out, "B2"), get(&out, "B3")], [Some("5"), Some("5"), Some("=A2*2"), Some("=A3*2")]);
    // 오른쪽: 첫 열 A1 = =B$… 없이 =Z1 → B1 = =AA1. 첫 열이 빈 행의 나머지 칸은 지워진다.
    let right = run(&json!({"cells": {"A1": "=Z1", "B1": "1", "B2": "stay"}}), &json!({"action": "fill_right", "range": "A1:C2"})).unwrap();
    assert_eq!([get(&right, "B1"), get(&right, "C1"), get(&right, "B2")], [Some("=AA1"), Some("=AB1"), None]);
    assert!(run(&spec, &json!({"action": "fill_down", "range": "A1:B1"})).is_err());
    assert!(run(&json!({"cells": {"A1": "=A1"}}), &json!({"action": "fill_down", "range": "A1:A2"})).is_ok());
    assert!(run(&json!({"cells": {"A1": "=A1048576"}}), &json!({"action": "fill_down", "range": "A1:A2"})).is_err(), "채우다 시트 밖으로 나가면 거절");
}

#[test]
fn golden_cut_paste_moves_cells_and_follows_references() {
    // A1:A2 를 C1 로 옮긴다. B1 = =A1+A2, B2 = =SUM(A1:A2), B3 = =A3(옮기지 않은 칸) → B1·B2 의 참조가 C 로 따라가고 B3 는 그대로.
    // 옮긴 C2 의 식 =A1 도 같은 규칙으로 =C1.
    let spec = json!({"cells": {"A1": "1", "A2": "=A1", "B1": "=A1+A2", "B2": "=SUM(A1:A2)", "B3": "=A3", "A3": "7"}, "names": {"v": "A1:A2", "w": "A3", "k": "A1:A3"}});
    let out = run(&spec, &json!({"action": "move", "range": "A1:A2", "to": "C1"})).unwrap();
    assert_eq!([get(&out, "A1"), get(&out, "A2"), get(&out, "C1"), get(&out, "C2")], [None, None, Some("1"), Some("=C1")]);
    assert_eq!([get(&out, "B1"), get(&out, "B2"), get(&out, "B3")], [Some("=C1+C2"), Some("=SUM(C1:C2)"), Some("=A3")]);
    assert_eq!([out["names"]["v"].as_str(), out["names"]["w"].as_str(), out["names"]["k"].as_str()], [Some("C1:C2"), Some("A3"), Some("A1:A3")], "범위 일부만 옮기면 이름은 그대로");
}

#[test]
fn edge_cut_paste_partial_range_keeps_range_references() {
    // 결함 목록 3번 — 결함 아님(엑셀과 같음): 범위 전체가 옮겨질 때만 범위 참조가 따라가고, 일부만이면 범위·이름 범위는 그대로(값이 빌 뿐).
    let spec = json!({"cells": {"A1": "1", "A2": "2", "B1": "=sum(A1:A2)", "B2": "=A1"}, "names": {"v": "A1:A2", "one": "A1"}});
    let part = run(&spec, &json!({"action": "move", "range": "A1", "to": "C1"})).unwrap();
    assert_eq!([get(&part, "A1"), get(&part, "C1"), get(&part, "B1"), get(&part, "B2")], [None, Some("1"), Some("=sum(A1:A2)"), Some("=C1")]);
    assert_eq!([part["names"]["v"].as_str(), part["names"]["one"].as_str()], [Some("A1:A2"), Some("C1")]);
    let whole = run(&spec, &json!({"action": "move", "range": "A1:A2", "to": "C1"})).unwrap();
    assert_eq!([get(&whole, "B1"), whole["names"]["v"].as_str()], [Some("=sum(C1:C2)"), Some("C1:C2")]);
}

#[test]
fn edge_cut_paste_overwrites_destination_and_rejects_off_sheet() {
    let spec = json!({"cells": {"A1": "1", "B1": "old", "B2": "old2", "C9": "keep"}});
    let out = run(&spec, &json!({"action": "move", "range": "A1", "to": "B1"})).unwrap();
    assert_eq!([get(&out, "A1"), get(&out, "B1"), get(&out, "B2"), get(&out, "C9")], [None, Some("1"), Some("old2"), Some("keep")]);
    let over = run(&spec, &json!({"action": "move", "range": "A1:B2", "to": "B2"})).unwrap();
    assert_eq!([get(&over, "B2"), get(&over, "C3"), get(&over, "B1")], [Some("1"), Some("old2"), None]);
    assert!(run(&spec, &json!({"action": "move", "range": "A1:B2", "to": "XFD1"})).is_err());
    assert!(run(&spec, &json!({"action": "move", "range": "A1", "to": "?"})).is_err());
}

#[test]
fn edge_other_keys_survive_and_result_is_checked() {
    let spec = json!({"cells": {"A1": "2", "A2": "1"}, "cols": {"A": 120}, "rows": {"1": 30}});
    let out = run(&spec, &json!({"action": "sort", "range": "A1:A2", "key": "A"})).unwrap();
    assert_eq!(out["cols"], spec["cols"]);
    assert_eq!(out["rows"], spec["rows"]);
    assert_eq!(run(&json!({"cells": {"A1": 5}}), &json!({"action": "sort", "range": "A1", "key": "A"})), Err("칸 글이 글이 아닙니다".into()));
}
