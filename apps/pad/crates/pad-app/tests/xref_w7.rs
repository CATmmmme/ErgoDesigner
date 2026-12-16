//! 외부 참조 자동 갱신(W7-11 P5-XR1) 통합: 원본 파일 메타 감시(`Watch`) → 바뀐 영역 → 기존 새로고침 길(`auto`) → 값이 바뀜 / 내용이 같으면 편집 없음. 창 없음.
use pad_app::{
    Docs,
    watch::{Change, State, Watch},
};
use serde_json::{Value, json};
use std::{
    error::Error as StdError,
    fs::{self, File},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real("pad-app-xref", name)
}

fn write(path: &Path, regions: &Value, secs: u64) -> TestResult {
    let text = json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]})
    .to_string();
    fs::write(path, text)?;
    File::options().write(true).open(path)?.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))?;
    Ok(())
}

fn inc(path: &str, mode: &str, xref: Value) -> Value {
    json!({"id": "n1", "type": "include", "path": path, "mode": mode, "xref": xref})
}

fn math(id: &str, source: &str) -> Value {
    json!({"id": id, "type": "math", "source": source})
}

fn open(docs: &mut Docs, p: &Path) -> Result<String, Box<dyn StdError>> {
    Ok(docs.open(p)?["id"].as_str().ok_or("id 없음")?.to_owned())
}

fn refresh(docs: &Docs, id: &str, auto: bool) -> Result<Value, String> {
    docs.kind_call(id, "include", "refresh", &json!({"region": "n1", "auto": auto}))
}

/// 화면이 하는 대로: 새로고침 응답의 본문을 편집 하나로 넣는다.
fn save_reply(docs: &mut Docs, id: &str, reply: &Value) -> Result<(), String> {
    docs.apply(id, &json!({"op": "kind", "kind": "include", "region": "n1", "spec": reply["spec"]})).map(|_| ())
}

fn dirty(docs: &Docs, id: &str) -> Result<bool, Box<dyn StdError>> {
    Ok(docs.summary_of(id)?["dirty"].as_bool().ok_or("dirty 없음")?)
}

fn changed(doc: &str) -> Change {
    Change { doc: doc.into(), region: "n1".into(), state: State::Changed }
}

#[test]
fn regression_source_change_is_polled_then_refresh_updates_value_once() -> TestResult {
    let root = dir("update")?;
    write(&root.join("b.odpad"), &json!([math("r1", "x := 3 mm")]), 1_000)?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "values", json!({"watch": true}))]), 1_000)?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    let mut watch = Watch::default();
    watch.set(docs.xref_targets());
    assert_eq!(watch.len(), 1);
    assert!(watch.poll().is_empty(), "처음엔 기준만");

    let first = refresh(&docs, &id, true)?;
    assert_eq!(first["values"], json!([{"name": "x", "text": "(3e-3 m)"}]), "{first}");
    assert!(first["unchanged"].is_null(), "지문이 아직 없으니 첫 자동 갱신은 저장한다");
    assert_eq!(first["spec"]["xref"]["cache"]["hash"], pad_file::assets::id_of(&fs::read(root.join("b.odpad"))?).as_str());
    assert_eq!(first["spec"]["xref"]["watch"], true);
    save_reply(&mut docs, &id, &first)?;

    write(&root.join("b.odpad"), &json!([math("r1", "x := 5 mm")]), 2_000)?;
    assert_eq!(watch.poll(), vec![changed(&id)]);
    assert!(watch.poll().is_empty());
    let second = refresh(&docs, &id, true)?;
    assert_eq!(second["values"], json!([{"name": "x", "text": "(5e-3 m)"}]), "{second}");
    assert_ne!(second["spec"]["xref"]["cache"]["hash"], first["spec"]["xref"]["cache"]["hash"]);
    save_reply(&mut docs, &id, &second)?;
    // 되돌리기 한 번이면 지문까지 첫 갱신 상태로 돌아온다(한 편집).
    let undone = docs.undo(&id)?;
    assert_eq!(undone["changed"][0]["spec"]["xref"]["cache"]["hash"], first["spec"]["xref"]["cache"]["hash"], "{undone}");
    Ok(())
}

#[test]
fn edge_same_content_new_mtime_makes_no_edit_and_leaves_document_clean() -> TestResult {
    let root = dir("same")?;
    let regions = json!([math("r1", "x := 3 mm")]);
    write(&root.join("b.odpad"), &regions, 1_000)?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "values", json!({"watch": true}))]), 1_000)?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    let first = refresh(&docs, &id, true)?;
    save_reply(&mut docs, &id, &first)?;
    docs.save(&id)?; // 지문을 담은 문서를 저장해 '수정 없음' 기준을 만든다
    assert!(!dirty(&docs, &id)?);

    let mut watch = Watch::default();
    watch.set(docs.xref_targets());
    write(&root.join("b.odpad"), &regions, 9_000)?; // 같은 내용을 다시 저장 — 수정 시각만 바뀜
    assert_eq!(watch.poll(), vec![changed(&id)], "감시는 시각이 달라진 것을 알린다");
    let reply = refresh(&docs, &id, true)?;
    assert_eq!(reply["unchanged"], true, "{reply}");
    assert!(reply["spec"].is_null(), "새 본문을 만들지 않으니 화면은 편집을 보내지 않는다");
    assert_eq!(reply["hash"], first["spec"]["xref"]["cache"]["hash"]);
    assert!(!dirty(&docs, &id)?, "문서가 '수정됨'이 되지 않는다");
    // 수동 새로고침은 같은 내용이어도 새 시각을 쓴다.
    assert!(refresh(&docs, &id, false)?["spec"].is_object());
    Ok(())
}

#[test]
fn edge_unwatched_closed_and_missing_sources() -> TestResult {
    let root = dir("targets")?;
    write(&root.join("b.odpad"), &json!([math("r1", "x := 3 mm")]), 1_000)?;
    write(&root.join("off.odpad"), &json!([inc("b.odpad", "values", json!({"watch": false}))]), 1_000)?;
    write(&root.join("none.odpad"), &json!([json!({"id": "n1", "type": "include", "path": "b.odpad", "mode": "values"})]), 1_000)?;
    write(&root.join("odd.odpad"), &json!([inc("b.odpad", "values", json!({"watch": "yes"}))]), 1_000)?;
    write(&root.join("on.odpad"), &json!([inc("gone.odpad", "values", json!({"watch": true, "poll_s": 5}))]), 1_000)?;
    let mut docs = Docs::default();
    for name in ["off", "none", "odd"] {
        open(&mut docs, &root.join(format!("{name}.odpad")))?;
    }
    assert!(docs.xref_targets().is_empty(), "watch 꺼짐·xref 없음·모르는 모양은 목록에 없다");
    let on = open(&mut docs, &root.join("on.odpad"))?;
    let targets = docs.xref_targets();
    assert_eq!(targets.len(), 1, "모르는 안쪽 키(poll_s)는 있어도 감시한다");
    assert_eq!((targets[0].doc.as_str(), targets[0].region.as_str()), (on.as_str(), "n1"));
    // 원본이 아직 없다: 알리지 않고, 생기면 알린다. 문서를 닫으면 목록에서 빠진다.
    let mut watch = Watch::default();
    watch.set(targets);
    assert!(watch.poll().is_empty());
    write(&root.join("gone.odpad"), &json!([math("r1", "y := 1")]), 3_000)?;
    assert_eq!(watch.poll(), vec![changed(&on)]);
    docs.close(&on)?;
    watch.set(docs.xref_targets());
    assert!(watch.is_empty());
    write(&root.join("gone.odpad"), &json!([math("r1", "y := 2")]), 4_000)?;
    assert!(watch.poll().is_empty(), "닫은 문서의 원본은 보지 않는다");
    Ok(())
}

#[test]
fn golden_mutual_includes_settle_when_content_is_unchanged() -> TestResult {
    let root = dir("mutual")?;
    let watch_on = json!({"watch": true});
    write(&root.join("a.odpad"), &json!([math("r1", "x := 1 m"), inc("b.odpad", "values", watch_on.clone())]), 1_000)?;
    write(&root.join("b.odpad"), &json!([math("r1", "y := 2 m"), inc("a.odpad", "values", watch_on)]), 1_000)?;
    let mut docs = Docs::default();
    let (a, b) = (open(&mut docs, &root.join("a.odpad"))?, open(&mut docs, &root.join("b.odpad"))?);
    for id in [&a, &b] {
        let first = refresh(&docs, id, true)?;
        assert_eq!(first["status"], "ok", "{first}");
        save_reply(&mut docs, id, &first)?;
    }
    // 서로의 파일이 디스크에서 그대로면 자동 갱신은 더 이상 편집을 만들지 않는다 — 서로를 끝없이 깨우지 않는다.
    for _ in 0..3 {
        for id in [&a, &b] {
            assert_eq!(refresh(&docs, id, true)?["unchanged"], true);
        }
    }
    assert_eq!(docs.xref_targets().len(), 2);
    Ok(())
}

#[test]
fn regression_untrusted_document_is_not_watched_and_cannot_auto_refresh() -> TestResult {
    let root = dir("untrusted")?;
    write(&root.join("b.odpad"), &json!([math("r1", "x := 3 mm")]), 1_000)?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "values", json!({"watch": true}))]), 1_000)?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    let a = root.join("a.odpad");
    docs.approve_picked(Some(a.clone()), "odpad", false)?;
    let id = docs.open_from_web(a.to_string_lossy().as_ref())?["id"].as_str().ok_or("id 없음")?.to_owned();
    assert_eq!(docs.is_trusted(&id), Ok(false));
    assert!(docs.xref_targets().is_empty(), "신뢰하지 않은 문서는 원본을 보지 않는다");
    assert!(refresh(&docs, &id, true).is_err(), "자동 갱신이 수동 새로고침보다 더 허용하지 않는다");
    Ok(())
}
