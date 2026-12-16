//! 프리셋 순서 바꾸기(`move_preset`) — 원본 `ui/workspace.py` 1.6.1 `move_preset` 의 기대값. 최대 수(PRESET_MAX 20)도 함께 고정한다.
use drawbom_core::workspace::{self as W, Preset};

fn list(names: &[&str]) -> Vec<Preset> {
    let avail: Vec<String> = vec!["todo".into(), "shortcuts".into()];
    let ws = W::new_workspace(&["todo"], &avail);
    names.iter().fold(vec![], |acc, n| W::save_preset(&acc, n, &ws).unwrap().0)
}
fn names(p: &[Preset]) -> Vec<&str> {
    p.iter().map(|x| x.name.as_str()).collect()
}

#[test]
fn move_matches_original() {
    let p = list(&["가", "나", "다", "라"]);
    assert_eq!(names(&W::move_preset(&p, "가", 2).unwrap()), ["나", "다", "가", "라"], "앞에서 뽑아 그 자리(뽑은 뒤 목록 기준)에 끼운다");
    assert_eq!(names(&W::move_preset(&p, "라", 0).unwrap()), ["라", "가", "나", "다"]);
    assert_eq!(names(&W::move_preset(&p, "나", 99).unwrap()), ["가", "다", "라", "나"], "범위 밖은 맨 끝");
    assert_eq!(names(&W::move_preset(&p, "나", -5).unwrap()), ["나", "가", "다", "라"], "범위 밖은 맨 앞");
    assert_eq!(names(&W::move_preset(&p, "다", 2).unwrap()), ["가", "나", "다", "라"], "제자리");
    assert_eq!(names(&W::move_preset(&p, "  나 ", 0).unwrap()), ["나", "가", "다", "라"], "이름은 다듬어 찾는다");
    assert!(W::move_preset(&p, "없음", 0).is_none());
    assert!(W::move_preset(&[], "가", 0).is_none());
    // 레이아웃은 그대로 따라 움직인다
    let moved = W::move_preset(&p, "가", 3).unwrap();
    assert_eq!(moved.last().unwrap().layout, p[0].layout);
}

#[test]
fn preset_max_is_twenty() {
    assert_eq!(W::PRESET_MAX, 20);
    let many: Vec<String> = (0..20).map(|i| format!("p{i}")).collect();
    let refs: Vec<&str> = many.iter().map(String::as_str).collect();
    let full = list(&refs);
    assert_eq!(full.len(), 20);
    let ws = W::new_workspace(&["todo"], &["todo".to_string()]);
    assert!(W::save_preset(&full, "넘침", &ws).is_none());
    assert!(W::save_preset(&full, "p3", &ws).is_some(), "같은 이름이면 덮어쓰기라 가득 차도 된다");
}
