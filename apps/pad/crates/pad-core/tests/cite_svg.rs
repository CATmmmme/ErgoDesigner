//! 교재 인용 그림 검사(`regions::cite::svg_check`)와 웹 정화(`web/books/state.js`)가 같은 표본에서 같은 판정을 내는지 본다.
//! 표본 묶음 `svg_samples.json`(`ok` = 허용 목록 안·거절 없음)은 웹 시험 `crates/pad-app/tests/cite_svg_parity.test.js` 도 읽는다 — 한쪽만 고치면 다른 쪽 시험이 깨진다(S4 결함 찾기 보안2).
use pad_core::regions::cite::svg_check;
use serde_json::Value;
use std::error::Error;

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn shared_samples_get_the_same_verdict_as_the_web_sanitizer() -> TestResult {
    let samples: Vec<Value> = serde_json::from_str(include_str!("svg_samples.json"))?;
    assert!(samples.len() > 40, "표본이 너무 적다: {}", samples.len());
    let mut wrong = Vec::new();
    for s in &samples {
        let (name, svg, ok) = (s["name"].as_str().unwrap_or("?"), s["svg"].as_str().unwrap_or(""), s["ok"].as_bool().unwrap_or(false));
        let got = svg_check(svg);
        if got.is_ok() != ok {
            wrong.push(format!("{name}: 기대 ok={ok}, 실제 {got:?}"));
        }
    }
    assert!(wrong.is_empty(), "판정이 다른 표본 {}개:\n{}", wrong.len(), wrong.join("\n"));
    Ok(())
}

/// 웹 정화(`svgJudge`)가 낸 글은 늘 `svg_check` 를 통과해야 한다(S4 결함 찾기 2회차 1번) — 어긋나면 정상 그림이 열 때 '그리지 않았어요' 가 된다.
/// 입력 묶음 `svg_web_out.json` 은 node 시험(`cite_svg_parity.test.js`)이 공용 표본 + 고정 시드 퍼징으로 만든다. 환경 변수 `SVG_WEB_OUT_EXTRA` 에 같은 꼴 파일을 주면(크롬 퍼징 결과) 그것도 본다.
#[test]
fn every_web_sanitizer_output_passes_svg_check() -> TestResult {
    let mut outs: Vec<String> = serde_json::from_str(include_str!("svg_web_out.json"))?;
    assert!(outs.len() > 800, "출력 묶음이 너무 적다: {}", outs.len());
    if let Ok(p) = std::env::var("SVG_WEB_OUT_EXTRA") {
        outs.extend(serde_json::from_str::<Vec<String>>(&std::fs::read_to_string(p)?)?);
    }
    let mut rejected: Vec<String> = Vec::new();
    for o in &outs {
        if let Err(e) = svg_check(o) {
            rejected.push(format!("{e} ← {}", o.chars().take(160).collect::<String>()));
        }
    }
    assert!(rejected.is_empty(), "웹 출력을 코어가 거절한 것 {}/{}개:\n{}", rejected.len(), outs.len(), rejected.iter().take(8).cloned().collect::<Vec<_>>().join("\n"));
    Ok(())
}
