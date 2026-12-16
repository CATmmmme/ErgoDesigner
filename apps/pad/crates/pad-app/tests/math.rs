//! 편집 화면 2단계(수식 영역 MathLive) Rust 쪽 시험(창 없음): 영역 source → LaTeX(요약의 `latex`)와
//! LaTeX → 패드 글(`latex_to_source`). 기대값은 tests/fixtures/mathlive_expected.tsv(MathLive 실측 LaTeX ↔ 기대 선형 문법)와
//! crates/pad-parse/grammar.md §8 에서 직접 정한다. 정규화 규칙: 끝 첨자 중괄호는 같은 조각.
use pad_app::{Docs, latex_to_source};
use serde_json::{Value, json};
use std::error::Error as StdError;

type TestResult = Result<(), Box<dyn StdError>>;

const TSV: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mathlive_expected.tsv"));

/// (번호, 입력 열, MathLive LaTeX, 기대 패드 글). 20r·18r(IME 순서 뒤바꿈 재현 행)은 뺀다.
fn rows() -> Vec<(String, String, String)> {
    TSV.lines()
        .skip(1)
        .map(|l| l.split('\t').map(str::to_owned).collect::<Vec<_>>())
        .filter(|c| !c[0].ends_with('r'))
        .map(|c| (c[0].clone(), c[3].clone(), c[4].clone()))
        .collect()
}

/// 새 문서에 영역 하나를 넣고 `source` 로 확정한다. (Docs, 문서 id, 영역 id, 확정 응답)
fn with_region(source: &str) -> Result<(Docs, String, String, Value), Box<dyn StdError>> {
    let mut docs = Docs::default();
    static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    docs.set_data_dir(std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-math-data-{n}")));
    let id = docs.new_doc()?["id"].as_str().ok_or("id 없음")?.to_owned();
    let region = docs.apply(&id, &json!({ "op": "insert_region" }))?["focus"].as_str().ok_or("영역 id 없음")?.to_owned();
    let u = docs.apply(&id, &json!({ "op": "set_source", "region": region, "source": source }))?;
    Ok((docs, id, region, u))
}

fn latex_of(u: &Value, region: &str) -> Option<String> {
    u["changed"].as_array()?.iter().find(|v| v["id"] == region)?["latex"].as_str().map(str::to_owned)
}

#[test]
fn golden_mathlive_rows_become_expected_pad_text() {
    let mut fails = Vec::new();
    let rows = rows();
    for (no, tex, want) in &rows {
        match latex_to_source(tex) {
            Ok(got) if got == *want => {}
            other => fails.push(format!("#{no} `{tex}` → {other:?}, 기대 `{want}`")),
        }
    }
    assert_eq!(rows.len(), 52, "행 수(1~50 + 6b·6c)");
    assert!(fails.is_empty(), "{} 건 실패:\n{}", fails.len(), fails.join("\n"));
}

#[test]
fn regression_pad_text_to_latex_back_to_same_pad_text() -> TestResult {
    let mut fails = Vec::new();
    for (no, _, want) in rows() {
        let (_docs, _, region, u) = with_region(&want)?;
        let Some(latex) = latex_of(&u, &region) else {
            fails.push(format!("#{no} `{want}`: latex 없음"));
            continue;
        };
        match latex_to_source(&latex) {
            Ok(back) if back == want => {}
            other => fails.push(format!("#{no} `{want}` → `{latex}` → {other:?}")),
        }
    }
    assert!(fails.is_empty(), "{} 건 왕복 실패:\n{}", fails.len(), fails.join("\n"));
    Ok(())
}

#[test]
fn regression_summary_carries_latex_and_units_use_mathrm() -> TestResult {
    let (mut docs, id, region, u) = with_region("F := 5 kN")?;
    let latex = latex_of(&u, &region).ok_or("latex 없음")?;
    assert!(latex.contains(r"\mathrm{kN}"), "단위 표로 풀리는 이름은 \\mathrm: {latex}");
    // 열기 요약도 같은 모양을 쓴다(저장 → 다시 열기).
    let path = std::path::PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-app-math-open.odpad");
    docs.save_as(&id, &path)?;
    let mut other = Docs::default();
    let s = other.open(&path)?;
    assert_eq!(s["regions"][0]["latex"], json!(latex));
    Ok(())
}

#[test]
fn edge_latex_is_null_when_source_cannot_become_latex() -> TestResult {
    for bad in ["F := m * a\nsecond", "1 +", "$$ ??"] {
        let (_docs, _, region, u) = with_region(bad)?;
        let v = u["changed"].as_array().and_then(|a| a.iter().find(|v| v["id"] == region)).ok_or("변경 영역 없음")?;
        assert_eq!(v["source"], json!(bad));
        assert!(v["latex"].is_null(), "`{bad}` 는 수식으로 못 보인다: {v}");
    }
    let (mut docs, id, region, _) = with_region("x")?;
    let u = docs.apply(&id, &json!({ "op": "set_source", "region": region, "source": "" }))?;
    assert_eq!(latex_of(&u, &region).as_deref(), Some(""), "빈 식은 빈 LaTeX(빈 수식칸)");
    Ok(())
}

#[test]
fn edge_bad_latex_is_an_error_value_not_a_panic() {
    for bad in [r"\unknowncommand{x}", r"\frac{1}", r"\left(", "}{", r"x\mathrm{", &"\\frac{".repeat(5000), &"x".repeat(100_000)] {
        let r = latex_to_source(bad);
        assert!(r.is_err(), "`{}` 는 거부돼야 한다: {r:?}", bad.chars().take(20).collect::<String>());
    }
    assert_eq!(latex_to_source("   "), Ok(String::new()));
}

#[test]
fn regression_confirming_latex_is_one_set_source_op() -> TestResult {
    let (mut docs, id, region, _) = with_region("a := 1")?;
    let text = latex_to_source(r"a\mathrel{\coloneq}2\cdot3")?;
    assert_eq!(text, "a := 2*3");
    let u = docs.apply(&id, &json!({ "op": "set_source", "region": region, "source": text }))?;
    assert_eq!(u["changed"][0]["source"], "a := 2*3");
    assert_eq!(latex_to_source(&latex_of(&u, &region).ok_or("latex 없음")?)?, "a := 2*3", "확정 응답의 latex 가 다시 같은 글로");
    // 확정 한 번 = 되돌리기 한 번.
    let back = docs.undo(&id)?;
    assert_eq!(back["changed"][0]["source"], "a := 1");
    Ok(())
}
