//! W6-6: 실제 JS 표시 명령 전후의 확정 LaTeX 를 기존 파서·평가기로 왕복한다.
//! 라벨 7종·줄바꿈 켬/끔은 이름 해소·단위·값·정본 AST 에 영향을 주면 안 된다(Q-LBL ①).
use pad_core::evaluate;
use pad_parse::{Kind, Name, latex_to_text, parse, print, to_latex};
use pad_units::UnitTable;
use std::{error::Error, path::PathBuf, process::Command};

#[test]
fn display_labels_and_line_breaks_preserve_ast_source_and_calculation() -> Result<(), Box<dyn Error>>
{
    // 출처: grammar.md §8·§9의 연산자·단위·행렬·첨자·전치·환산 계약. 공학 수식이 아닌 합성 시험 입력.
    let cases: Vec<_> = include_str!("../../pad-app/tests/fixtures/math_editor_x7b.tsv")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .collect();
    let units = UnitTable::builtin();
    let tex: Vec<String> = cases
        .iter()
        .map(|source| {
            to_latex(&parse(source, Kind::Statement)?, &|n: &Name| {
                n.to_string() == "m" || n.to_string() == "mm"
            })
        })
        .collect::<Result<_, _>>()?;
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../pad-app/tests/common/mathfield_display.cjs");
    let out = Command::new("node")
        .arg(script)
        .arg(serde_json::to_string(&tex)?)
        .output()?;
    assert!(
        out.status.success(),
        "JS 표시 실행: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let groups: Vec<Vec<serde_json::Value>> = serde_json::from_slice(&out.stdout)?;
    assert_eq!(groups.len(), cases.len());
    for (source, samples) in cases.iter().zip(groups) {
        let ast = parse(source, Kind::Statement)?;
        let original = evaluate(&ast, &(), &units);
        assert!(
            !original.value.is_error(),
            "시험 입력 {source}: {:?}",
            original.value
        );
        assert_eq!(samples.len(), 14);
        for sample in samples {
            assert_eq!(sample["after"], sample["before"], "{source}: {sample}");
            let input = sample["after"].as_str().ok_or("편집값 없음")?;
            let text = latex_to_text(input, Kind::Statement)?;
            let back = parse(&text, Kind::Statement)?;
            assert_eq!(back, ast, "{source}: {sample}");
            assert_eq!(text, print(&ast));
            let computed = evaluate(&back, &(), &units);
            assert_eq!(computed.value, original.value, "{source}: {sample}");
            assert_eq!(computed.display, original.display, "{source}: {sample}");
        }
    }
    Ok(())
}
