//! pad-i1 1회차 결함 찾기 재현 시험(그림 자산 저장의 데이터 손실). 기준 커밋 fbce16a 에서 실패하던 것들.
use pad_core::{EditOp, Engine};
use pad_file::assets;
use pad_units::UnitTable;
use std::{collections::BTreeSet, error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const PNG: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x72, 0x76];

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("assets-i1", name)
}

fn doc_with(id: &str) -> Result<pad_core::Document, Box<dyn StdError>> {
    let text = format!(
        r#"{{"id":"d1","meta":{{"title":"t","format_version":{{"major":1,"minor":0}},"units_system":"SI"}},
"sections":[{{"id":"s1","name":"본문","kind":"flow","regions":[{{"id":"img","type":"image","calc":false,"asset_id":"{id}","alt":"도면"}}],"children":[]}}]}}"#
    );
    Ok(pad_file::from_str(&text)?.0)
}

fn doc_empty() -> Result<pad_core::Document, Box<dyn StdError>> {
    let text = r#"{"id":"d1","meta":{"title":"t","format_version":{"major":1,"minor":0},"units_system":"SI"},
"sections":[{"id":"s1","name":"본문","kind":"flow","regions":[],"children":[]}]}"#;
    Ok(pad_file::from_str(text)?.0)
}

/// 결함 3: 정리 뒤 undo 하면 그림 바이트 손실 — 엔진이 이력 속 자산 id 를 내고 호스트가 protected 로 넘긴다.
#[test]
fn regression_cleanup_keeps_history_assets_so_undo_restores_image() -> TestResult {
    let d = dir("undo")?;
    let a = d.join("a.odpad");
    let id = assets::put(&a, PNG)?;
    let mut engine = Engine::new(doc_with(&id)?);
    assets::save(&a, engine.document(), None, &BTreeSet::new())?;
    engine.apply(EditOp::DeleteRegion { region: "img".into() }, &(), &UnitTable::builtin())?;
    assert_eq!(engine.history_asset_ids(), BTreeSet::from([id.clone()]), "지운 그림은 undo 이력에 있다");
    let report = assets::save(&a, engine.document(), None, &engine.history_asset_ids())?;
    assert_eq!(report.removed, 0);
    engine.undo(&(), &UnitTable::builtin());
    assert_eq!(assets::read(&a, &id)?, PNG);
    // 이력 없이 비운 호스트는 예전처럼 지운다(보호는 호출자가 넘긴 id 만큼).
    assert_eq!(assets::save(&a, &doc_empty()?, None, &BTreeSet::new())?.removed, 1);
    Ok(())
}

/// 결함 4: 손상된 자산은 같은 그림을 다시 넣어 고친다.
#[test]
fn regression_reimport_repairs_corrupt_asset() -> TestResult {
    let d = dir("corrupt")?;
    let a = d.join("a.odpad");
    let id = assets::put(&a, PNG)?;
    fs::write(assets::dir_of(&a).join(&id), b"broken")?;
    assert!(assets::read(&a, &id).is_err());
    assert_eq!(assets::put(&a, PNG)?, id);
    assert_eq!(assets::read(&a, &id)?, PNG);
    Ok(())
}

/// 결함 5: 원본에 없는 id 가 protected 에 있어도 다른 이름 저장은 된다.
#[test]
fn regression_save_as_skips_protected_id_missing_in_source() -> TestResult {
    let d = dir("stale")?;
    let (a, b) = (d.join("a.odpad"), d.join("b.odpad"));
    let id = assets::put(&a, PNG)?;
    let with = doc_with(&id)?;
    assets::save(&a, &with, None, &BTreeSet::new())?;
    let stale = assets::id_of(b"gone");
    let report = assets::save(&b, &with, Some(&a), &BTreeSet::from([stale]))?;
    assert!(report.missing.is_empty());
    assert_eq!(assets::read(&b, &id)?, PNG);
    Ok(())
}

/// 결함 2: `.assets` 없이 `.odpad` 만 옮긴 문서도 저장된다. 문서 참조는 그대로, 건너뛴 id 만 알린다.
#[test]
fn edge_write_without_assets_folder_saves_and_keeps_reference() -> TestResult {
    let d = dir("moved")?;
    let x = d.join("x.odpad");
    let id = assets::id_of(b"never stored");
    let doc = doc_with(&id)?;
    pad_file::write(&x, &doc)?;
    let report = assets::save(&x, &doc, None, &BTreeSet::new())?;
    assert_eq!(report.missing, vec![id.clone()]);
    assert!(assets::referenced(&pad_file::read(&x)?.0).contains(&id));
    Ok(())
}

/// 결함 6: put 한 자산은 문서가 참조해 저장되기 전까지 정리가 지우지 않고, 참조된 뒤엔 보통대로 정리된다.
#[test]
fn regression_put_asset_survives_cleanup_until_referenced() -> TestResult {
    let d = dir("pending")?;
    let a = d.join("a.odpad");
    let picked = assets::put(&a, PNG)?;
    assert_eq!(assets::save(&a, &doc_empty()?, None, &BTreeSet::new())?.removed, 0);
    assert_eq!(assets::read(&a, &picked)?, PNG);
    assets::save(&a, &doc_with(&picked)?, None, &BTreeSet::new())?;
    assert_eq!(assets::save(&a, &doc_empty()?, None, &BTreeSet::new())?.removed, 1);
    Ok(())
}

/// 0 바이트·그림 아님·.. 경로·승인 밖 경로는 거부한다.
#[test]
fn edge_import_rejects_bad_inputs() -> TestResult {
    let d = dir("import")?;
    let a = d.join("a.odpad");
    let empty = d.join("e.png");
    fs::write(&empty, b"")?;
    let text = d.join("t.png");
    fs::write(&text, b"<svg onload=alert(1)>")?;
    for p in [&empty, &text] {
        let c = fs::canonicalize(p)?;
        assert!(assets::import_picked(&a, p, &[c]).is_err());
    }
    let ok = d.join("ok.png");
    fs::write(&ok, PNG)?;
    fs::create_dir_all(d.join("sub"))?;
    let dotted = d.join("sub").join("..").join("ok.png");
    assert!(assets::import_picked(&a, &dotted, &[fs::canonicalize(&ok)?]).is_ok());
    assert!(assets::import_picked(&a, &dotted, &[fs::canonicalize(&text)?]).is_err());
    for id in ["..".to_string(), "../a".to_string(), "A".repeat(64), format!("{}:x", "a".repeat(62))] {
        assert!(assets::read(&a, &id).is_err());
    }
    Ok(())
}

/// 대문자 파일명 자산은 정리에서 지우지 않는다.
#[test]
fn edge_uppercase_named_asset_is_not_deleted() -> TestResult {
    let d = dir("case")?;
    let a = d.join("a.odpad");
    let id = assets::put(&a, PNG)?;
    let other = assets::put(&a, b"other")?;
    fs::rename(assets::dir_of(&a).join(&other), assets::dir_of(&a).join(other.to_uppercase()))?;
    assets::save(&a, &doc_with(&id)?, None, &BTreeSet::new())?;
    assert!(assets::dir_of(&a).join(other.to_uppercase()).exists());
    Ok(())
}

fn doc_select() -> Result<pad_core::Document, Box<dyn StdError>> {
    let text = r#"{"id":"d1","meta":{"title":"t","format_version":{"major":1,"minor":0},"units_system":"SI"},
"sections":[{"id":"s1","name":"본문","kind":"flow","regions":[{"id":"img","type":"image","select":"picture","alt":"도면"}],"children":[]}]}"#;
    Ok(pad_file::from_str(text)?.0)
}

/// 새 프로세스에서 연 것처럼 자산을 디스크에만 둔다(PENDING 에 없음).
fn disk_only_asset(d: &std::path::Path, a: &std::path::Path) -> Result<String, Box<dyn StdError>> {
    let other = d.join("other.odpad");
    let id = assets::put(&other, PNG)?;
    fs::create_dir_all(assets::dir_of(a))?;
    fs::copy(assets::dir_of(&other).join(&id), assets::dir_of(a).join(&id))?;
    Ok(id)
}

/// pad-i1 2회차 1: 이력에만 남은 `select` 그림(선택식이 부르는 자산은 모름)도 정리가 지우지 않는다.
#[test]
fn regression_cleanup_keeps_assets_when_history_holds_a_select_expression() -> TestResult {
    let d = dir("select-history")?;
    let a = d.join("a.odpad");
    let id = disk_only_asset(&d, &a)?;
    let mut engine = Engine::new(doc_select()?);
    engine.apply(EditOp::DeleteRegion { region: "img".into() }, &(), &UnitTable::builtin())?;
    let report = assets::save(&a, engine.document(), None, &engine.history_asset_ids())?;
    assert_eq!(report.removed, 0, "선택식 그림의 자산이 정리됨");
    engine.undo(&(), &UnitTable::builtin());
    assert_eq!(assets::read(&a, &id)?, PNG);
    Ok(())
}

/// 같은 뿌리의 KindOp::Image: 선택식을 없애는 편집의 역 op(옛 선택식)도 이력의 선택식이다.
#[test]
fn regression_cleanup_keeps_assets_when_kind_image_op_drops_select() -> TestResult {
    let d = dir("select-kind")?;
    let a = d.join("a.odpad");
    let id = disk_only_asset(&d, &a)?;
    let mut engine = Engine::new(doc_select()?);
    let other = assets::id_of(b"another");
    let spec = pad_core::RawSpec { fields: vec![("asset_id".into(), format!("\"{other}\"")), ("alt".into(), "\"도면\"".into())] };
    let op = EditOp::Kind { region: "img".into(), op: pad_core::KindOp::Image(pad_core::SetSpec(spec)) };
    engine.apply(op, &(), &UnitTable::builtin())?;
    assert_eq!(assets::save(&a, engine.document(), None, &engine.history_asset_ids())?.removed, 0);
    assert_eq!(assets::read(&a, &id)?, PNG);
    // 이력이 없으면 예전처럼 정리된다.
    let r = assets::save(&a, engine.document(), None, &BTreeSet::new())?;
    assert_eq!(r.removed, 1);
    Ok(())
}
