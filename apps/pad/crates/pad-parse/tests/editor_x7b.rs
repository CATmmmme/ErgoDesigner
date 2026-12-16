//! W6-6: 표시 명령의 확정 입력은 원래 LaTeX 그대로이며 latex_out·latex_in 왕복도 같은 AST 이다.
use pad_parse::{Kind, Name, latex_to_text, parse, print, to_latex};
use std::{error::Error, path::PathBuf, process::Command};

#[test]
fn editor_display_actions_preserve_latex_roundtrip_for_each_operator() -> Result<(), Box<dyn Error>>
{
    let cases: Vec<_> = include_str!("../../pad-app/tests/fixtures/math_editor_x7b.tsv")
        .lines()
        .filter(|line| !line.starts_with('#') && !line.is_empty())
        .collect();
    assert_eq!(cases.len(), 11);
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../pad-app/tests/common/mathfield_display.cjs");
    for source in cases {
        let ast = parse(source, Kind::Statement)?;
        // 단위 스타일이 있는/없는 내보내기를 모두 읽는다. 스타일은 현재 해소 계약대로 글을 바꾸지 않는다.
        for units in [false, true] {
            let tex = to_latex(&ast, &|name: &Name| {
                units && ["m", "mm"].contains(&name.to_string().as_str())
            })?;
            let out = Command::new("node")
                .arg(&script)
                .arg("--lines")
                .arg(&tex)
                .output()?;
            assert!(
                out.status.success(),
                "표시 실행: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            let output = String::from_utf8(out.stdout)?;
            let rows: Vec<_> = output.lines().collect();
            assert_eq!(rows.len(), 14, "7종 라벨 × 줄바꿈 켬/끔");
            for row in rows {
                let input = row.splitn(3, '\t').nth(2).ok_or("표시 뒤 입력 없음")?;
                assert_eq!(input, tex, "{source}: {row}");
                let back = latex_to_text(input, Kind::Statement)?;
                assert_eq!(back, print(&ast));
                assert_eq!(parse(&back, Kind::Statement)?, ast, "{source}: {row}");
            }
        }
    }
    Ok(())
}
