//! P3-C3 영역 계약 — 앱 경계: 새 종류 삽입·종류 op·View(kind·spec·defines·reads)·unsupported 평가·되돌리기. 창 없음.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "계약", "format_version": { "major": 1, "minor": 7 } },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [ { "id": "r1", "type": "math", "source": "k := 2" } ], "children": [] }
  ]
}
"#;

fn opened(name: &str) -> Result<(Docs, String), Box<dyn StdError>> {
    let (docs, id, _) = opened_sample(name, SAMPLE)?;
    Ok((docs, id))
}

/// 열기는 허용하지만 편집 검사는 거절하는 plot(hexbin)·analysis(future) 를 가진 문서(해석 영역은 2026-11-25 부터 읽기 전용).
const ALLOWED_BY_FILE: &str = r#"{
  "id": "d1",
  "meta": { "title": "계약", "format_version": { "major": 1, "minor": 7 } },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [
      { "id": "r1", "type": "math", "source": "k := 2" },
      { "id": "g1", "type": "plot", "kind": "hexbin" },
      { "id": "a1", "type": "analysis", "kind": "future" } ], "children": [] }
  ]
}
"#;

fn opened_sample(name: &str, sample: &str) -> Result<(Docs, String, PathBuf), Box<dyn StdError>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("pad-app-c3-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &pad_file::from_str(sample)?.0)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    let jpath = PathBuf::from(format!("{}.journal", path.display()));
    Ok((docs, id, jpath))
}

fn plot_edit() -> Value {
    json!({ "op": "kind", "kind": "plot", "region": "g1", "spec": { "kind": "xy", "traces": [] } })
}

/// pad-c3 1: 파일이 허용한 hexbin 본문을 정상 값으로 바꾼 뒤 되돌리기·다시 하기가 앱 경계(저널 포함)에서도 통한다.
#[test]
fn regression_app_undo_redo_of_file_allowed_kinds() -> TestResult {
    let (mut docs, id, jpath) = opened_sample("allowed", ALLOWED_BY_FILE)?;
    let first = pad_file::to_string(docs.document(&id).ok_or("문서")?)?;
    docs.apply(&id, &json!({ "op": "set_source", "region": "r1", "source": "k := 3" }))?;
    let edited = pad_file::to_string(docs.document(&id).ok_or("문서")?)?;
    docs.apply(&id, &plot_edit())?;
    let u = docs.undo(&id)?;
    assert_eq!(pad_file::to_string(docs.document(&id).ok_or("문서")?)?, edited);
    assert_eq!(u["can_undo"], true, "앞선 편집 기록이 남는다");
    docs.redo(&id)?;
    docs.undo(&id)?;
    docs.undo(&id)?;
    assert_eq!(pad_file::to_string(docs.document(&id).ok_or("문서")?)?, first);
    assert!(jpath.exists());
    Ok(())
}

/// pad-c3 1: 저널 덧붙이기가 실패해 편집을 취소할 때도 hexbin 본문으로 되돌아가며, 오류가 정직하게 나온다. 저널 파일 전체를 다른 핸들로
/// 잠가(Windows 의 필수 잠금) 덧붙이기를 실패시킨다.
#[cfg(windows)]
#[test]
fn regression_app_append_failure_reverts_file_allowed_body() -> TestResult {
    let (mut docs, id, jpath) = opened_sample("allowed-lock", ALLOWED_BY_FILE)?;
    docs.apply(&id, &json!({ "op": "set_source", "region": "r1", "source": "k := 3" }))?;
    let before = pad_file::to_string(docs.document(&id).ok_or("문서")?)?;
    let lock = fs::OpenOptions::new().read(true).write(true).open(&jpath)?;
    lock.lock()?;
    let e = docs.apply(&id, &plot_edit()).err().ok_or("잠긴 저널에 덧붙임이 성공함")?;
    assert!(e.contains("저널에 쓰지 못해 편집을 취소했습니다"), "{e}");
    assert_eq!(pad_file::to_string(docs.document(&id).ok_or("문서")?)?, before, "hexbin 본문 그대로");
    drop(lock);
    docs.apply(&id, &json!({ "op": "set_source", "region": "r1", "source": "k := 4" }))?;
    Ok(())
}

fn region<'a>(summary: &'a Value, id: &str) -> Result<&'a Value, Box<dyn StdError>> {
    summary["regions"].as_array().and_then(|rs| rs.iter().find(|r| r["id"] == id)).ok_or_else(|| format!("영역 {id} 없음").into())
}

#[test]
fn regression_each_new_kind_inserts_edits_views_and_undoes() -> TestResult {
    let (mut docs, id) = opened("ops")?;
    let cases = [
        ("program", json!({ "source": "return k * n", "name": "f(n)" }), json!(["f"]), json!(["k"])),
        ("solve", json!({ "source": "sol := find(x)" }), json!(["sol"]), json!(["x", "find"])),
        ("plot", json!({ "kind": "xy", "traces": [{ "x": "t", "y": "k*t" }] }), json!([]), json!(["t", "k"])),
    ];
    for (kind, spec, defines, reads) in cases {
        let u = docs.apply(&id, &json!({ "op": "insert_region", "after": "r1", "kind": kind }))?;
        let rid = u["changed"].as_array().and_then(|c| c.iter().find(|r| r["kind"] == kind)).ok_or("새 영역 없음")?["id"].as_str().ok_or("id")?.to_owned();
        assert_eq!(region(&docs.summary_of(&id)?, &rid)?["spec"], json!({}), "{kind}: 빈 본문");
        docs.apply(&id, &json!({ "op": "kind", "kind": kind, "region": rid, "spec": spec }))?;
        let summary = docs.summary_of(&id)?;
        let v = region(&summary, &rid)?;
        assert_eq!((v["spec"].clone(), v["defines"].clone(), v["reads"].clone()), (spec, defines, reads), "{kind}");
        // 물결 5 통합 뒤: program 은 함수 값(오류 아님), 구역 줄 없는 solve 는 가정값 정의 없음(undefined_name), plot 은 영역 값이 아직 없다(unsupported).
        let code = match kind { "program" => Value::Null, "solve" => json!("undefined_name"), _ => json!("unsupported") };
        assert_eq!(summary["results"][&rid]["code"], code, "{kind}: {}", summary["results"][&rid]);
        docs.undo(&id)?;
        assert_eq!(region(&docs.summary_of(&id)?, &rid)?["spec"], json!({}), "{kind}: 되돌리면 빈 본문");
    }
    Ok(())
}

#[test]
fn edge_bad_new_kind_ops_are_rejected_and_leave_the_document() -> TestResult {
    let (mut docs, id) = opened("bad")?;
    let u = docs.apply(&id, &json!({ "op": "insert_region", "after": "r1", "kind": "plot" }))?;
    let pid = u["changed"].as_array().and_then(|c| c.iter().find(|r| r["kind"] == "plot")).ok_or("그래프 없음")?["id"].as_str().ok_or("id")?.to_owned();
    let before = pad_file::to_string(docs.document(&id).ok_or("문서")?)?;
    for op in [
        json!({ "op": "kind", "kind": "plot", "region": pid, "spec": { "kind": "hexbin" } }),
        json!({ "op": "kind", "kind": "plot", "region": pid, "spec": { "nope": 1 } }),
        json!({ "op": "kind", "kind": "solve", "region": pid, "spec": {} }),
        json!({ "op": "kind", "kind": "analysis", "region": pid, "spec": { "kind": "beam" } }),
        json!({ "op": "kind", "kind": "program", "region": "r1", "spec": { "source": "x" } }),
    ] {
        assert!(docs.apply(&id, &op).is_err(), "거부해야 함: {op}");
    }
    assert_eq!(pad_file::to_string(docs.document(&id).ok_or("문서")?)?, before);
    Ok(())
}

/// 해석 기능을 걷은 뒤(2026-11-25): 해석 영역이 든 옛 문서는 열리고, 화면 요약에는 저장된 본문이 그대로(낡음·보조 설치됨 칸 없이) 실리며,
/// 다른 영역을 고쳐 저장해도 그 영역의 저장 내용이 한 글자도 바뀌지 않는다. 새로 만들기·고치기는 거절한다.
const SAVED_ANALYSIS: &str = r#"{
  "id": "d1",
  "meta": { "title": "옛 해석", "format_version": { "major": 1, "minor": 7 } },
  "sections": [
    { "id": "s1", "kind": "flow", "regions": [
      { "id": "r1", "type": "math", "source": "k := 2" },
      { "id": "a1", "type": "analysis", "kind": "beam", "engine": "orca-solver",
        "model": { "support": "cantilever", "length_mm": "200 mm", "load_N": "100 N" }, "options": { "mesh": { "nx": 20, "ny": 4, "nz": 4 } },
        "result": { "template": "beam", "input": { "length_mm": 200.0 }, "data": { "summary": { "max_displacement_mm": 1.52123 } }, "ms": 812 },
        "pins": { "solver_tag": "0.4.0" } } ], "children": [] }
  ]
}
"#;

#[test]
fn regression_removed_analysis_feature_old_document_opens_shows_saved_result_and_resaves_unchanged() -> TestResult {
    let (mut docs, id, jpath) = opened_sample("analysis-kept", SAVED_ANALYSIS)?;
    let path = PathBuf::from(jpath.to_string_lossy().trim_end_matches(".journal"));
    let want = pad_file::to_string(&pad_file::from_str(SAVED_ANALYSIS)?.0)?;
    let summary = docs.summary_of(&id)?;
    let a1 = region(&summary, "a1")?;
    assert_eq!(a1["kind"], "analysis");
    assert_eq!(a1["spec"]["result"]["data"]["summary"]["max_displacement_mm"], 1.52123, "저장된 결과가 화면 요약에 실린다");
    assert_eq!(a1["spec"]["pins"], json!({ "solver_tag": "0.4.0" }));
    assert!(a1.get("stale").is_none() && a1.get("installed").is_none(), "낡음·보조 설치됨 칸은 없다: {a1}");
    assert_eq!((a1["defines"].clone(), a1["reads"].clone()), (json!([]), json!([])), "식을 읽지도 정의하지도 않는다");
    // 이 문서는 신뢰 목록에 없지만 화면 종류가 untrusted_code 로 바뀌지 않는다 — 해석 영역은 돌리는 코드가 없어 막힌 종류가 아니다.

    docs.apply(&id, &json!({ "op": "set_source", "region": "r1", "source": "k := 3" }))?;
    let resaved = pad_file::to_string(docs.document(&id).ok_or("문서")?)?;
    assert_eq!(resaved, want.replace("k := 2", "k := 3"), "다른 영역만 바뀌고 해석 영역은 그대로");
    docs.save(&id)?;
    let on_disk = fs::read_to_string(&path)?;
    assert_eq!(on_disk, resaved, "저장한 파일에서도 해석 영역의 저장 내용(kind·engine·model·options·result·pins)이 그대로");

    let before = resaved;
    for op in [
        json!({ "op": "kind", "kind": "analysis", "region": "a1", "spec": { "kind": "plate" } }),
        json!({ "op": "insert_region", "after": "r1", "kind": "analysis" }),
    ] {
        let e = docs.apply(&id, &op).err().ok_or_else(|| format!("거부해야 함: {op}"))?;
        assert!(e.contains("해석") || e.contains("analysis"), "{op}: {e}"); // 고치기는 '해석 기능은 뺐습니다', 새로 만들기는 '모르는 영역 종류입니다: analysis'
    }
    assert_eq!(pad_file::to_string(docs.document(&id).ok_or("문서")?)?, before, "거절한 편집은 문서를 바꾸지 않는다");
    Ok(())
}
