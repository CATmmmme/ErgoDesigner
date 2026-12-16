//! W7-8 잇기 시험(pad-app): 표 영역 → csv(`Docs::table_to_csv`, 앱 명령 `table_to_csv`)와 문서 → `.odpadz` 묶음(`Docs::export_doc` format=odpadz). 창 없음.
//! csv: 표 → csv → 표 왕복이 같은 표, `=` 식 칸은 계산값, 있는 파일은 overwrite=true 일 때만 덮음, 문서 폴더 밖·다른 확장자·링크 거절, 계산 안 한 표 거절.
//! odpadz: 문서 바이트 + 가리키는 자산만 zip 으로, 저장 안 한 문서·저장 안 한 변경은 파일을 만들지 않고 거절, 저장 대화상자가 안 고른 경로 거절.
use pad_app::Docs;
use pad_core::{RegionBody, regions::table};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, io::Read, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;
type Opened = (Docs, String, PathBuf);
type Bundle = (Docs, String, PathBuf, String, String);
type Parts = Vec<(String, Vec<u8>)>;

const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x72, 0x76];

fn open(name: &str, regions: &Value) -> Result<Opened, Box<dyn StdError>> {
    let text = json!({
        "id": "d1",
        "meta": { "title": "표", "format_version": { "major": 1, "minor": 7 } },
        "sections": [{ "id": "s1", "kind": "flow", "children": [], "regions": regions }]
    })
    .to_string();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-export-csv-odpadz-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    fs::write(&path, text)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id, d))
}

fn plain_table() -> Value {
    json!([{ "id": "t", "type": "table", "columns": [{ "name": "길이, L", "unit": "mm" }, { "name": "힘" }], "cells": [["1", "2"], ["3.5", "4"]] }])
}

fn specs(docs: &Docs, id: &str) -> Result<Vec<(String, table::Spec)>, Box<dyn StdError>> {
    let doc = docs.document(id).ok_or("문서 없음")?;
    Ok(doc.sections.iter().flat_map(|s| &s.regions).filter_map(|r| if let RegionBody::Table(s) = &r.body { Some((r.id.clone(), s.clone())) } else { None }).collect())
}

fn unzip(bytes: &[u8]) -> Result<Parts, Box<dyn StdError>> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        let mut data = Vec::new();
        f.read_to_end(&mut data)?;
        out.push((f.name()?.into_owned(), data));
    }
    Ok(out)
}

#[test]
fn golden_table_round_trips_through_csv_with_unit_row() -> TestResult {
    let (mut docs, id, dir) = open("round", &plain_table())?;
    let out = docs.table_to_csv(&id, "t", "out.csv", false)?;
    assert_eq!((out["rows"].as_u64(), out["columns"].as_u64(), out["replaced"].as_bool()), (Some(2), Some(2), Some(false)), "{out}");
    assert_eq!(fs::read_to_string(dir.join("out.csv"))?, "\"길이, L\",힘\r\nmm,\r\n1,2\r\n3.5,4\r\n", "1행 이름(쉼표 칸은 따옴표), 단위가 있으면 2행 단위");
    let before = specs(&docs, &id)?;
    docs.csv_to_table(&id, "out.csv", None)?;
    let after = specs(&docs, &id)?;
    let copy = after.iter().find(|(n, _)| n != "t").map(|(_, s)| s).ok_or("새 표 없음")?;
    assert_eq!(copy, &before[0].1, "표 → csv → 표가 같은 표");
    Ok(())
}

#[test]
fn golden_formula_cells_are_written_as_calculated_values() -> TestResult {
    let regions = json!([{ "id": "t", "type": "table", "columns": [{ "name": "a", "unit": "mm" }, { "name": "b", "unit": "mm" }], "cells": [["1", "=2 mm * 3"], ["2", "=1 mm + 1 mm"]] }]);
    let (mut docs, id, dir) = open("formula", &regions)?;
    docs.table_to_csv(&id, "t", "f.csv", false)?;
    assert_eq!(fs::read_to_string(dir.join("f.csv"))?, "a,b\r\nmm,mm\r\n1,6\r\n2,2\r\n", "식 칸은 열 단위로 나타낸 계산값");
    Ok(())
}

#[test]
fn golden_existing_csv_is_replaced_only_when_overwrite_is_true() -> TestResult {
    let (mut docs, id, dir) = open("overwrite", &plain_table())?;
    fs::write(dir.join("keep.csv"), b"keep me")?;
    let err = docs.table_to_csv(&id, "t", "keep.csv", false).err().ok_or("거절돼야 함")?;
    assert!(err.starts_with("파일이 이미 있습니다: "), "{err}");
    assert_eq!(fs::read(dir.join("keep.csv"))?, b"keep me", "거절은 내용을 바꾸지 않는다");
    let out = docs.table_to_csv(&id, "t", "keep.csv", true)?;
    assert_eq!(out["replaced"], true, "{out}");
    assert!(fs::read_to_string(dir.join("keep.csv"))?.starts_with("\"길이, L\""));
    // 대화상자가 주는 절대 경로도 문서 폴더 아래일 때만 받는다.
    let abs = fs::canonicalize(&dir)?.join("abs.csv");
    docs.table_to_csv(&id, "t", abs.to_str().ok_or("경로")?, false)?;
    assert!(abs.is_file());
    Ok(())
}

#[test]
fn edge_csv_refuses_other_places_names_and_missing_regions() -> TestResult {
    let (mut docs, id, dir) = open("refuse", &plain_table())?;
    let parent = dir.parent().ok_or("부모")?.to_path_buf();
    let files = || fs::read_dir(&parent).map(|d| d.filter_map(Result::ok).filter(|e| e.path().is_file()).count()); // 다른 시험이 폴더를 만들고 지우므로 파일만 센다
    let before = files()?;
    for bad in ["../w.csv", "/tmp/orca-w-csv-w.csv", "C:/w.csv", "w.csv:s", "a.odpad", "w.xlsx", "sub/w.csv"] {
        assert!(docs.table_to_csv(&id, "t", bad, true).is_err(), "내보내기 {bad}");
    }
    assert!(!parent.join("w.csv").exists() && !Path::new("/tmp/orca-w-csv-w.csv").exists());
    assert_eq!(files()?, before);
    assert!(docs.table_to_csv(&id, "nope", "w.csv", false).is_err(), "없는 영역");
    assert!(docs.table_to_csv("없는 문서", "t", "w.csv", false).is_err(), "없는 문서");
    Ok(())
}

#[test]
fn regression_stale_table_is_refused_for_csv_without_touching_files() -> TestResult {
    let (mut docs, id, dir) = open("stale", &plain_table())?;
    docs.calc_set_auto(&id, false)?;
    docs.apply(&id, &json!({ "op": "kind", "kind": "table", "region": "t", "spec": { "columns": [{ "name": "길이", "unit": "mm" }, { "name": "힘" }], "cells": [["=2+2", "2"]] } }))?;
    let err = docs.table_to_csv(&id, "t", "s.csv", false).err().ok_or("계산하지 않은 표는 거절돼야 함")?;
    assert!(err.contains("계산하지 않은 편집이 있습니다"), "{err}");
    assert!(!dir.join("s.csv").exists(), "거절은 파일을 만들지 않는다");
    docs.calc_now(&id, false)?;
    docs.table_to_csv(&id, "t", "s.csv", false)?;
    assert!(dir.join("s.csv").is_file());
    Ok(())
}

#[cfg(unix)]
#[test]
fn regression_csv_target_that_is_a_link_is_refused() -> TestResult {
    let (mut docs, id, dir) = open("link", &plain_table())?;
    fs::write(dir.join("real.csv"), b"keep me")?;
    std::os::unix::fs::symlink(dir.join("real.csv"), dir.join("alias.csv"))?;
    assert!(docs.table_to_csv(&id, "t", "alias.csv", true).is_err());
    assert_eq!(fs::read(dir.join("real.csv"))?, b"keep me", "원본은 안 바뀐다");
    Ok(())
}

/// 그림 영역 하나(자산 `PNG`)와 안 쓰는 자산 하나를 가진 저장된 문서. 돌려주는 것: (Docs, 문서 id, 폴더, 쓰는 자산 id, 안 쓰는 자산 id).
fn bundle_doc(name: &str) -> Result<Bundle, Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-export-csv-odpadz-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let a = d.join("a.odpad");
    let used = pad_file::assets::put(&a, PNG)?;
    let unused = pad_file::assets::put(&a, b"unused-bytes")?;
    let text = json!({
        "id": "d1", "meta": { "title": "묶음", "format_version": { "major": 1, "minor": 7 } },
        "sections": [{ "id": "s1", "kind": "flow", "children": [], "regions": [{ "id": "img", "type": "image", "calc": false, "asset_id": used, "alt": "도면" }, { "id": "r1", "type": "math", "source": "x := 2 m" }] }]
    });
    fs::write(&a, text.to_string())?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&a)?["id"].as_str().ok_or("id")?.to_owned();
    Ok((docs, id, d, used, unused))
}

fn pack(docs: &mut Docs, id: &str, dir: &Path, file: &str) -> Result<Value, String> {
    let path = dir.join(file);
    docs.approve_picked_any(Some(path.clone()), &["odpadz"], true)?;
    docs.export_doc(id, "odpadz", path.to_string_lossy().as_ref())
}

#[test]
fn golden_odpadz_holds_the_saved_document_and_only_the_assets_it_uses() -> TestResult {
    let (mut docs, id, dir, used, unused) = bundle_doc("bundle")?;
    let out = pack(&mut docs, &id, &dir, "out.odpadz")?;
    let bytes = fs::read(dir.join("out.odpadz"))?;
    assert_eq!((out["format"].as_str(), out["bytes"].as_u64()), (Some("odpadz"), Some(bytes.len() as u64)), "{out}");
    let parts = unzip(&bytes)?;
    let get = |n: &str| parts.iter().find(|p| p.0 == n).map(|p| p.1.clone());
    assert_eq!(get("a.odpad"), Some(fs::read(dir.join("a.odpad"))?), "문서 바이트가 저장된 파일과 같다");
    assert_eq!(get(&format!("a.assets/{used}")), Some(PNG.to_vec()), "쓰는 자산은 들어간다");
    assert!(get(&format!("a.assets/{unused}")).is_none(), "안 쓰는 자산은 없다");
    assert_eq!(parts.len(), 2);
    Ok(())
}

#[test]
fn edge_odpadz_refuses_unsaved_document_unsaved_changes_and_unpicked_paths() -> TestResult {
    let (mut docs, id, dir, _, _) = bundle_doc("odpadzrefuse") /* open("refuse") 와 폴더가 겹쳐 병렬 시험이 서로 지웠다 */?;
    // 저장 대화상자가 고르지 않은 경로·확장자가 다른 경로는 파일을 만들지 않는다.
    let never = dir.join("never.odpadz");
    let err = docs.export_doc(&id, "odpadz", never.to_string_lossy().as_ref()).unwrap_err();
    assert!(err.contains("저장 대화상자"), "{err}");
    let other = dir.join("b.md");
    docs.approve_picked_any(Some(other.clone()), &["md"], true)?;
    assert!(docs.export_doc(&id, "odpadz", other.to_string_lossy().as_ref()).unwrap_err().contains(".odpadz"));
    assert!(!never.exists() && !other.exists());
    // 저장 안 한 변경이 있으면 묶음이 화면과 달라지므로 거절한다 — 저장하면 된다.
    docs.apply(&id, &json!({ "op": "set_source", "region": "r1", "source": "x := 3 m" }))?;
    let err = pack(&mut docs, &id, &dir, "dirty.odpadz").unwrap_err();
    assert!(err.contains("저장하지 않은 변경") && err.contains("먼저 저장"), "{err}");
    assert!(!dir.join("dirty.odpadz").exists());
    docs.save(&id)?;
    pack(&mut docs, &id, &dir, "saved.odpadz")?;
    assert!(dir.join("saved.odpadz").is_file());
    Ok(())
}

#[test]
fn edge_odpadz_of_an_unsaved_new_document_asks_to_save_first() -> TestResult {
    let mut docs = Docs::default();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-app-export-csv-odpadz-new");
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    docs.set_data_dir(d.join("data"));
    let id = docs.new_doc()?["id"].as_str().ok_or("id")?.to_owned();
    let err = pack(&mut docs, &id, &d, "n.odpadz").unwrap_err();
    assert!(err.contains("먼저 문서를 저장"), "{err}");
    assert!(!d.join("n.odpadz").exists());
    Ok(())
}

#[test]
fn regression_odpadz_with_a_missing_asset_fails_without_writing() -> TestResult {
    let (mut docs, id, dir, used, _) = bundle_doc("missing")?;
    fs::remove_file(dir.join("a.assets").join(&used))?;
    let err = pack(&mut docs, &id, &dir, "m.odpadz").unwrap_err();
    assert!(err.contains(&used), "{err}");
    assert!(!dir.join("m.odpadz").exists(), "가리키는 자산이 없으면 조용히 빼지 않고 파일도 만들지 않는다");
    Ok(())
}

/// 1회차 보통 1: 계산을 끈 구역의 표는 식 원문(`=a*2`)이 csv 로 나가면 Excel 이 수식으로 읽는다 — 거절한다. xlsx 는 글 칸이라 그대로 된다.
#[test]
fn regression_calc_off_area_formula_cells_are_refused_for_csv_but_not_xlsx() -> TestResult {
    let regions = json!([{ "id": "t", "type": "table", "columns": [{ "name": "a", "unit": "mm" }, { "name": "b", "unit": "mm" }], "cells": [["1", "=a*2"], ["2", "=a*2"]] }]);
    let (mut docs, id, dir) = open("caloff", &regions)?;
    docs.apply(&id, &json!({ "op": "set_area", "section": "s1", "calc_off": true }))?;
    let err = docs.table_to_csv(&id, "t", "c.csv", false).err().ok_or("계산하지 않은 식 칸이 있는 표는 거절돼야 함")?;
    assert!(err.contains("계산하지 않은 식 칸이 있습니다"), "{err}");
    assert!(!dir.join("c.csv").exists(), "거절은 파일을 만들지 않는다");
    docs.table_to_xlsx(&id, "t", "c.xlsx", false)?;
    assert!(dir.join("c.xlsx").is_file(), "xlsx 는 식을 글 칸으로 써서 주입이 없다 — 동작을 바꾸지 않는다");
    Ok(())
}

/// 1회차 보통 2 + 낮음 2: 식 칸의 글 결과는 입력 글 칸과 같은 `"ab"` 글 상수 모양 — 되읽히고, `=` 로 시작하는 글이 맨 글로 나가지 않는다.
#[test]
fn regression_text_results_are_written_as_string_constants_and_read_back() -> TestResult {
    let regions = json!([{ "id": "t", "type": "table", "columns": [{ "name": "n" }, { "name": "s" }, { "name": "t" }, { "name": "u" }], "cells": [["1", "=\"ab\"", "=\"=cmd\"", "\"강\""]] }]);
    let (mut docs, id, dir) = open("textres", &regions)?;
    docs.table_to_csv(&id, "t", "r.csv", false)?;
    let csv = fs::read_to_string(dir.join("r.csv"))?;
    assert_eq!(csv, "n,s,t,u\r\n1,\"\"\"ab\"\"\",\"\"\"=cmd\"\"\",\"\"\"강\"\"\"\r\n", "식 칸 글 결과와 입력 글 칸이 같은 모양, `=` 로 시작하는 맨 글 없음");
    docs.csv_to_table(&id, "r.csv", None)?;
    let all = specs(&docs, &id)?;
    let copy = all.iter().find(|(n, _)| n != "t").map(|(_, s)| s).ok_or("새 표 없음")?;
    assert_eq!(copy.cells, vec![vec!["1".to_owned(), "\"ab\"".into(), "\"=cmd\"".into(), "\"강\"".into()]], "되읽으면 글 결과가 글 칸이 된다");
    Ok(())
}

/// 1회차 낮음 3: 열거나 저장한 뒤 다른 프로그램이 `.odpad` 를 바꿨으면 화면과 다른 판이 묶이지 않게 거절한다.
#[test]
fn regression_odpadz_refuses_a_document_changed_on_disk() -> TestResult {
    let (mut docs, id, dir, _, _) = bundle_doc("outside")?;
    let a = dir.join("a.odpad");
    let text = fs::read_to_string(&a)?;
    fs::write(&a, text.replace("x := 2 m", "x := 9 m"))?;
    let err = pack(&mut docs, &id, &dir, "o.odpadz").unwrap_err();
    assert!(err.starts_with(pad_app::CHANGED_ON_DISK), "{err}");
    assert!(!dir.join("o.odpadz").exists());
    Ok(())
}
