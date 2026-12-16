//! 화면 시험 자료(tests/fixtures/float/)를 진짜 Rust 규칙으로 만든다 — `cargo run -p drawbom-core --example float_fixture -- <폴더>`.
//! 시계 창이 받는 `float_clock_tick` 값 모양을 시험의 가짜 명령이 흉내 내지 않고 진짜 값을 쓰게 하려는 것.

use chrono::NaiveDate;
use drawbom_core::float::{clockstyle as CS, desk};

fn main() {
    let dir = std::env::args().nth(1).expect("저장할 폴더");
    std::fs::create_dir_all(&dir).expect("폴더");
    let now = NaiveDate::from_ymd_opt(2026, 9, 29).unwrap().and_hms_opt(14, 5, 9).unwrap();
    let mut st = desk::DeskState::default();
    let mut style = CS::Style::default();
    let write = |name: &str, v: serde_json::Value| std::fs::write(format!("{dir}/{name}.json"), serde_json::to_string_pretty(&v).unwrap() + "\n").expect("쓰기");
    write("clock_digital", desk::tick_value(&st, &style, now));
    st.mode = "analog".into();
    write("clock_analog", desk::tick_value(&st, &style, now));
    st.scale = 1.5;
    st.size = "large".into();
    style.ticks = "60".into();
    style.hands = "thick".into();
    write("clock_analog_large", desk::tick_value(&st, &style, now));
    st.mode = "digital".into();
    st.scale = 3.0;
    style.hour24 = true;
    style.show_next = true;
    st.menu_hidden = false;
    write("clock_digital_max", desk::tick_value(&st, &style, now));
}
