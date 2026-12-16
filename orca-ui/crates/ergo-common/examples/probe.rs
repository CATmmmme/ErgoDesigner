//! 시험용: `probe running <식별자>` · `probe forward <식별자> <탭>` · `probe defer <탭>`(진짜 식별자 `app.ergo.designer` 로 단독판 시작 맨 앞과 같은 길) — 결과를 `true`/`false` 한 줄로 찍는다.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let id = a.get(2).map(String::as_str).unwrap_or(ergo_common::designer::IDENTIFIER);
    match a.get(1).map(String::as_str) {
        Some("running") => println!("{}", ergo_common::designer::running_as(id)),
        Some("forward") => println!("{}", ergo_common::designer::forward_to(id, a.get(3).map(String::as_str).unwrap_or("note"))),
        Some("defer") => println!("{}", ergo_common::designer::defer_to_running(a.get(2).map(String::as_str).unwrap_or("note"))),
        _ => eprintln!("사용: probe running <식별자> | probe forward <식별자> <탭> | probe defer <탭>"),
    }
}
