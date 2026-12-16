//! W6 통합 2단계: include 영역이 앱 문서의 계산에 실제로 이어졌는지(x12b 엔진 연결). 읽기는 잠금 밖(`IncludeJob::run`), 결과는 `include_apply` 가 엔진에 넣고 `update` 로 알린다.
use pad_app::{Docs, IncludeStep};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real("pad-app-include-wire", name)
}

fn write(path: &Path, regions: &Value) -> TestResult {
    let text = json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]});
    fs::write(path, text.to_string())?;
    Ok(())
}

fn math(id: &str, source: &str) -> Value {
    json!({"id": id, "type": "math", "source": source})
}

fn inc(path: &str) -> Value {
    json!({"id": "n1", "type": "include", "path": path, "mode": "defs"})
}

/// 웹 호스트(pad-plugin `doc_kind`)와 같은 세 단계: begin → run → apply. 응답을 돌려준다.
fn load(docs: &mut Docs, id: &str, name: &str) -> Result<Value, Box<dyn StdError>> {
    match docs.include_begin(id, name, &json!({"region": "n1"}))? {
        IncludeStep::Done(reply) => Ok(reply),
        IncludeStep::Run(job) => {
            let reply = job.run();
            Ok(docs.include_apply(&job, reply)?)
        }
    }
}

fn text(v: &Value, region: &str) -> String {
    v["results"][region]["text"].as_str().or_else(|| v["results"][region]["error"].as_str()).unwrap_or("").to_owned()
}

#[test]
fn golden_include_defs_reach_regions_below_through_the_app() -> TestResult {
    let root = dir("defs")?;
    write(&root.join("b.odpad"), &json!([math("r1", "x := 3"), math("r2", "z := x * 2")]))?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad"), math("y", "y := z + 1")]))?;
    let mut docs = Docs::default();
    let id = docs.open(&root.join("a.odpad"))?["id"].as_str().ok_or("id")?.to_owned();
    let before = docs.summary_of(&id)?;
    assert!(!text(&before, "y").starts_with('7'), "읽기 전에는 z 가 없다: {before}");
    let reply = load(&mut docs, &id, "load")?;
    assert_eq!(reply["status"], "ok", "{reply}");
    assert_eq!(text(&reply["update"], "y"), "7", "가져온 정의로 아래 영역이 계산된다: {reply}");
    assert!(text(&reply["update"], "n1").contains("정의 2줄"), "{reply}");
    let ids: Vec<&str> = reply["update"]["results"].as_object().ok_or("results")?.keys().map(String::as_str).collect();
    assert!(ids.iter().all(|k| !k.contains('#')), "풀린 정의 줄은 화면 결과에 나오지 않는다: {ids:?}");
    let after = docs.summary_of(&id)?;
    assert_eq!(text(&after, "y"), "7");
    assert!(after["results"].as_object().ok_or("results")?.keys().all(|k| !k.contains('#')), "{after}");
    // 같은 것을 또 읽으면 다시 계산하지 않는다(웹이 update 마다 load 를 부른다).
    assert!(load(&mut docs, &id, "load")?.get("update").is_none());
    // 원본이 바뀌면 다음 읽기가 다시 계산한다.
    write(&root.join("b.odpad"), &json!([math("r1", "x := 10"), math("r2", "z := x * 2")]))?;
    let again = load(&mut docs, &id, "load")?;
    assert_eq!(text(&again["update"], "y"), "21", "{again}");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}

#[test]
fn edge_include_cycle_is_that_regions_error_and_rest_computes() -> TestResult {
    let root = dir("cycle")?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad"), math("y", "y := 5")]))?;
    write(&root.join("b.odpad"), &json!([{"id": "n9", "type": "include", "path": "a.odpad", "mode": "defs"}]))?;
    let mut docs = Docs::default();
    let id = docs.open(&root.join("a.odpad"))?["id"].as_str().ok_or("id")?.to_owned();
    let reply = load(&mut docs, &id, "load")?;
    assert_eq!(reply["status"], "error", "{reply}");
    assert!(text(&reply["update"], "n1").contains("순환"), "{reply}");
    assert_eq!(text(&docs.summary_of(&id)?, "y"), "5");
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
