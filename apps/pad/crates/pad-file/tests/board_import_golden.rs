//! 가져오기 정답지(보드 설계서 7.1 0단계): 저장소의 계산서(`examples/`·`library/`·`pad-core/tests/golden/`)를 보드로 가져와
//! **영역마다 결과 글이 가져오기 전과 같은지**, 파일로 쓰고 다시 읽어도 같은지, 불변식이 맞는지 본다.
//! 요약은 `cargo test -p pad-file --test board_import_golden -- --nocapture`.
use pad_core::{Document, evaluate_document};
use pad_file::board::{self, ImportFrom};
use pad_file::{from_str, to_string};
use pad_units::UnitTable;
use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

fn odpads(dir: &Path, out: &mut Vec<PathBuf>) -> TestResult {
    let mut entries: Vec<PathBuf> = fs::read_dir(dir)?.map(|e| e.map(|e| e.path())).collect::<Result<_, _>>()?;
    entries.sort();
    for p in entries {
        if p.is_dir() {
            odpads(&p, out)?;
        } else if p.extension().is_some_and(|e| e == "odpad") {
            out.push(p);
        }
    }
    Ok(())
}

fn results(doc: &Document) -> Vec<(String, String)> {
    evaluate_document(doc, &(), &UnitTable::builtin()).regions.into_iter().map(|(id, e)| (id, format!("{e:?}"))).collect()
}

#[test]
fn golden_import_keeps_every_region_result_over_repo_documents() -> TestResult {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    for dir in ["examples", "library", "crates/pad-core/tests/golden"] {
        odpads(&root.join(dir), &mut files)?;
    }
    assert!(files.len() >= 25, "정답지 문서가 줄었습니다: {}", files.len());
    let (mut compared, mut same, mut dropped, mut groups_docs, mut flat_docs, mut cards, mut group_nodes, mut flattened) = (0, 0, 0, 0, 0, 0, 0, 0);
    for path in &files {
        let name = path.strip_prefix(&root)?.display().to_string();
        let (old, _) = pad_file::read(path)?;
        let from = ImportFrom { path: name.clone(), sha256: "00".repeat(32), at: "2026-12-12T00:00:00Z".into() };
        let (doc, report) = board::import(&old, &from);
        assert!(report.mismatched_regions.is_empty(), "{name}: 결과가 달라진 영역 {:?}", report.mismatched_regions);
        assert_eq!(report.compared, report.same, "{name}");
        assert!(board::check(&doc).is_empty(), "{name}: 불변식 {:?}", board::check(&doc));
        // 모든 영역이 카드에 든다(영역 수 = 카드 줄 수).
        let region_count = doc.sections.iter().map(count).sum::<usize>();
        let board: serde_json::Value = serde_json::from_str(&doc.board)?;
        let lines: usize = board["nodes"].as_array().ok_or("nodes")?.iter().filter_map(|n| n["regions"].as_array()).map(Vec::len).sum();
        assert_eq!(lines, region_count, "{name}: 카드가 모든 영역을 가진다");
        // 쓰고 다시 읽어도 같은 바이트·같은 결과.
        let text = to_string(&doc)?;
        let (again, warnings) = from_str(&text)?;
        assert!(warnings.iter().all(|w| !matches!(w, pad_file::Warning::BoardHealed { .. })), "{name}: {warnings:?}");
        assert_eq!(to_string(&again)?, text, "{name}: 왕복 바이트");
        assert_eq!(results(&again), results(&doc), "{name}: 다시 읽은 결과");
        // 옛 문서(도면 없음)의 결과와도 같다.
        assert_eq!(results(&doc), results(&old), "{name}: 가져오기 전 결과");
        assert!(report.dropped_drawings.is_empty(), "{name}: 정답지 문서에는 도면이 없다");
        compared += report.compared;
        same += report.same;
        dropped += report.dropped_drawings.len();
        cards += report.cards;
        group_nodes += report.groups;
        flattened += report.flattened_sections;
        if report.strategy == "groups" {
            groups_docs += 1;
            eprintln!("  묶음으로 둔 문서: {name} — {:?}", report.notes);
        } else {
            flat_docs += 1;
        }
    }
    eprintln!("가져오기 정답지: 문서 {}개 · 영역 {compared}개 비교 · 같음 {same} · 다름 {} · 풀어서 {flat_docs}개 · 묶음으로 {groups_docs}개 · 카드 {cards}개 · 묶음 틀 {group_nodes}개 · 푼 구역 {flattened}개 · 도면 때문에 빠진 것 {dropped}", files.len(), compared - same);
    assert_eq!(compared, same);
    Ok(())
}

fn count(s: &pad_core::Section) -> usize {
    s.regions.len() + s.children.iter().map(count).sum::<usize>()
}
