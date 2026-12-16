//! include 영역(W6-2 P2-X12b) 보안·동작 시험: 문서 폴더 밖 경로 거부(글자·링크/정션), 순환, 신뢰 안 된 문서, 깨진 파일은 그 영역 오류, values 는 저장값, 열기. 창 없음.
use pad_app::{Docs, IncludeStep};
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::{Path, PathBuf}, process::Command};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real("pad-app-include", name)
}

fn doc_text(regions: &Value) -> String {
    json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]}).to_string()
}

fn write(path: &Path, regions: &Value) -> TestResult {
    fs::create_dir_all(path.parent().ok_or("부모 없음")?)?;
    fs::write(path, doc_text(regions))?;
    Ok(())
}

fn inc(path: &str, mode: &str) -> Value {
    json!({"id": "n1", "type": "include", "path": path, "mode": mode})
}

fn math(id: &str, source: &str) -> Value {
    json!({"id": id, "type": "math", "source": source})
}

fn open(docs: &mut Docs, p: &Path) -> Result<String, Box<dyn StdError>> {
    Ok(docs.open(p)?["id"].as_str().ok_or("id 없음")?.to_owned())
}

fn call(docs: &Docs, id: &str, name: &str) -> Result<Value, String> {
    docs.kind_call(id, "include", name, &json!({"region": "n1"}))
}

fn status(v: &Value) -> &str {
    v["status"].as_str().unwrap_or("?")
}

/// 폴더 링크: Windows 는 정션(권한 불필요), 그 밖은 심볼릭 링크.
fn link_dir(link: &Path, target: &Path) -> Result<(), Box<dyn StdError>> {
    #[cfg(windows)]
    {
        let out = Command::new("cmd").arg("/C").arg("mklink").arg("/J").arg(link).arg(target).output()?;
        if !out.status.success() {
            return Err(format!("정션을 만들지 못함: {}", String::from_utf8_lossy(&out.stdout)).into());
        }
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("true").output()?;
        std::os::unix::fs::symlink(target, link)?;
    }
    Ok(())
}

/// 링크는 대상까지 지우지 않게 링크만 뗀다.
fn unlink_dir(link: &Path) {
    let _ = fs::remove_dir(link);
}

#[test]
fn regression_defs_and_values_read_relative_file() -> TestResult {
    let root = dir("basic")?;
    write(&root.join("sub/b.odpad"), &json!([math("r1", "x := 3 mm"), math("r2", "k := 2")]))?;
    write(&root.join("a.odpad"), &json!([inc("sub/b.odpad", "defs")]))?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    let reply = call(&docs, &id, "load")?;
    assert_eq!(status(&reply), "ok", "{reply}");
    assert_eq!(reply["lines"], json!(["x := 3 mm", "k := 2"]));
    Ok(())
}

#[test]
fn regression_values_use_cache_until_refresh() -> TestResult {
    let root = dir("values")?;
    write(&root.join("b.odpad"), &json!([math("r1", "x := 3 mm"), math("r2", "f(t) := t")]))?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "values")]))?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    assert_eq!(status(&call(&docs, &id, "load")?), "no_cache", "저장값이 없으면 읽지 않고 알림");
    let fresh = call(&docs, &id, "refresh")?;
    assert_eq!(status(&fresh), "ok", "{fresh}");
    assert_eq!(fresh["values"], json!([{"name": "x", "text": "(3e-3 m)"}]));
    assert_eq!(fresh["skipped"], json!(["f"]), "함수는 저장값에 못 담고 알림");
    assert_eq!(fresh["spec"]["path"], "b.odpad");
    assert!(fresh["spec"]["cached_at"]["at"].as_str().is_some_and(|s| s.ends_with('Z')));
    // 저장값을 담은 문서: 원본을 지워도 load 는 저장값을 그대로 쓰고, refresh 만 오류가 된다.
    let cached = json!({"id": "n1", "type": "include", "path": "b.odpad", "mode": "values", "cached_at": fresh["spec"]["cached_at"]});
    write(&root.join("c.odpad"), &json!([cached]))?;
    fs::copy(root.join("b.odpad"), root.join("b.bak"))?;
    fs::remove_file(root.join("b.odpad"))?;
    let id = open(&mut docs, &root.join("c.odpad"))?;
    let stored = call(&docs, &id, "load")?;
    assert_eq!(status(&stored), "ok", "{stored}");
    assert_eq!(stored["values"], json!([{"name": "x", "text": "(3e-3 m)"}]));
    assert_eq!(status(&call(&docs, &id, "refresh")?), "error");
    Ok(())
}

#[test]
fn edge_paths_leaving_document_folder_are_region_errors() -> TestResult {
    let root = dir("outside")?;
    let inner = root.join("doc");
    write(&root.join("outside.odpad"), &json!([math("r1", "secret := 1")]))?;
    write(&inner.join("ok.odpad"), &json!([math("r1", "x := 1")]))?;
    let absolute = root.join("outside.odpad").to_string_lossy().into_owned();
    let unc = format!(r"\\localhost\{}", absolute.replace(':', "$").trim_start_matches('\\'));
    let long = format!(r"\\?\{absolute}");
    for bad in [
        "../outside.odpad", "sub/../../outside.odpad", &absolute, &unc, &long, "C:outside.odpad", "ok.odpad:stream", "ok.odpad::$DATA",
        "ok.odpad.", "ok.odpad ", "OK.ODPAD ", "con.odpad", "ok.txt", "", "/outside.odpad", "sub\\..\\..\\outside.odpad",
    ] {
        write(&inner.join("a.odpad"), &json!([inc(bad, "defs")]))?;
        let mut docs = Docs::default();
        let id = open(&mut docs, &inner.join("a.odpad"))?; // 문서 전체는 열린다
        for name in ["load", "refresh"] {
            let reply = call(&docs, &id, name)?;
            assert_eq!(status(&reply), "error", "{bad:?} {name}: {reply}");
            assert!(!reply.to_string().contains("secret"), "밖의 내용이 새면 안 됨: {bad:?}");
        }
        assert!(docs.include_open(&id, "n1").is_err(), "열기도 거절: {bad:?}");
    }
    Ok(())
}

#[test]
fn edge_link_pointing_outside_is_rejected_but_inside_link_works() -> TestResult {
    let root = dir("junction")?;
    let inner = root.join("doc");
    write(&root.join("elsewhere/secret.odpad"), &json!([math("r1", "secret := 1")]))?;
    write(&inner.join("real/in.odpad"), &json!([math("r1", "x := 1")]))?;
    let (out_link, in_link) = (inner.join("out"), inner.join("inside"));
    link_dir(&out_link, &root.join("elsewhere"))?;
    link_dir(&in_link, &inner.join("real"))?;
    let result = (|| -> TestResult {
        let mut docs = Docs::default();
        write(&inner.join("a.odpad"), &json!([inc("out/secret.odpad", "defs")]))?;
        let id = open(&mut docs, &inner.join("a.odpad"))?;
        let reply = call(&docs, &id, "refresh")?;
        assert_eq!(status(&reply), "error", "{reply}");
        assert!(!reply.to_string().contains("secret :="), "링크 밖 내용이 새면 안 됨");
        assert!(docs.include_open(&id, "n1").is_err());
        write(&inner.join("b.odpad"), &json!([inc("inside/in.odpad", "defs")]))?;
        let id = open(&mut docs, &inner.join("b.odpad"))?;
        assert_eq!(call(&docs, &id, "load")?["lines"], json!(["x := 1"]), "폴더 안을 가리키는 링크는 통과");
        Ok(())
    })();
    unlink_dir(&out_link);
    unlink_dir(&in_link);
    result
}

#[test]
fn edge_cycles_are_errors_but_diamond_is_not() -> TestResult {
    let root = dir("cycle")?;
    // A → B → A, 자기 자신, 대소문자만 다른 같은 파일(Windows)
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "defs")]))?;
    write(&root.join("b.odpad"), &json!([math("r1", "x := 1"), json!({"id": "n2", "type": "include", "path": "a.odpad", "mode": "defs"})]))?;
    write(&root.join("self.odpad"), &json!([inc("self.odpad", "defs")]))?;
    let mut docs = Docs::default();
    for name in ["a.odpad", "self.odpad"] {
        let id = open(&mut docs, &root.join(name))?;
        for call_name in ["load", "refresh"] {
            let reply = call(&docs, &id, call_name)?;
            assert_eq!(status(&reply), "error", "{name}: {reply}");
            assert!(reply["message"].as_str().is_some_and(|m| m.contains("순환")), "{name}: {reply}");
        }
    }
    #[cfg(windows)]
    {
        write(&root.join("p.odpad"), &json!([inc("Q.ODPAD", "defs")]))?;
        write(&root.join("q.odpad"), &json!([json!({"id": "n2", "type": "include", "path": "P.odpad", "mode": "defs"})]))?;
        let id = open(&mut docs, &root.join("p.odpad"))?;
        let reply = call(&docs, &id, "load")?;
        assert!(reply["message"].as_str().is_some_and(|m| m.contains("순환")), "{reply}");
        write(&root.join("s.odpad"), &json!([inc("S.ODPAD", "defs")]))?;
        let id = open(&mut docs, &root.join("s.odpad"))?;
        assert_eq!(status(&call(&docs, &id, "load")?), "error");
    }
    // 마름모: top → left, right → bottom (순환 아님)
    write(&root.join("bottom.odpad"), &json!([math("r1", "z := 9")]))?;
    let to_bottom = |id: &str| json!({"id": id, "type": "include", "path": "bottom.odpad", "mode": "defs"});
    write(&root.join("left.odpad"), &json!([to_bottom("n1")]))?;
    write(&root.join("right.odpad"), &json!([to_bottom("n1")]))?;
    let two = json!([inc("left.odpad", "defs"), json!({"id": "n2", "type": "include", "path": "right.odpad", "mode": "defs"})]);
    write(&root.join("mid.odpad"), &two)?;
    write(&root.join("top.odpad"), &json!([inc("mid.odpad", "defs")]))?;
    let id = open(&mut docs, &root.join("top.odpad"))?;
    let reply = call(&docs, &id, "load")?;
    assert_eq!(status(&reply), "ok", "{reply}");
    assert_eq!(reply["lines"], json!(["z := 9", "z := 9"]));
    Ok(())
}

#[test]
fn regression_untrusted_document_cannot_read_includes() -> TestResult {
    let root = dir("untrusted")?;
    write(&root.join("b.odpad"), &json!([math("r1", "x := 1")]))?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "defs")]))?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    let a = root.join("a.odpad");
    docs.approve_picked(Some(a.clone()), "odpad", false)?;
    let id = docs.open_from_web(a.to_string_lossy().as_ref())?["id"].as_str().ok_or("id 없음")?.to_owned();
    assert_eq!(docs.is_trusted(&id), Ok(false));
    for name in ["load", "refresh"] {
        let err = call(&docs, &id, name).err().ok_or("신뢰 안 된 문서가 읽혔다")?;
        assert!(err.starts_with("unsupported"), "{err}");
    }
    assert!(docs.include_open(&id, "n1").is_err());
    let tabs = docs.summary_of(&id)?;
    assert!(tabs.to_string().contains("untrusted_code"), "화면에는 '이 문서 신뢰' 영역으로 보임");
    Ok(())
}

#[test]
fn edge_missing_broken_and_unreadable_files_are_region_errors() -> TestResult {
    let root = dir("broken")?;
    fs::write(root.join("broken.odpad"), "{ not json")?;
    fs::write(root.join("bom.odpad"), [0xff, 0xfe, 0x00])?; // UTF-8 이 아님
    fs::create_dir_all(root.join("folder.odpad"))?;
    write(&root.join("good.odpad"), &json!([math("r1", "x := 1")]))?;
    let mut docs = Docs::default();
    for bad in ["missing.odpad", "broken.odpad", "bom.odpad", "folder.odpad"] {
        write(&root.join("a.odpad"), &json!([inc(bad, "defs")]))?;
        let id = open(&mut docs, &root.join("a.odpad"))?;
        let reply = call(&docs, &id, "load")?;
        assert_eq!(status(&reply), "error", "{bad}: {reply}");
        assert!(docs.summary_of(&id).is_ok(), "문서는 열려 있다");
    }
    // 같은 문서의 다른 include 는 영향받지 않는다
    let two = json!([inc("missing.odpad", "defs"), json!({"id": "n2", "type": "include", "path": "good.odpad", "mode": "defs"})]);
    write(&root.join("two.odpad"), &two)?;
    let id = open(&mut docs, &root.join("two.odpad"))?;
    assert_eq!(status(&call(&docs, &id, "load")?), "error");
    assert_eq!(status(&docs.kind_call(&id, "include", "load", &json!({"region": "n2"}))?), "ok");
    // 모양이 깨진 영역 본문도 그 영역만 오류
    let weird = json!({"id": "n1", "type": "include", "path": "good.odpad", "mode": "values", "cached_at": {"at": "t", "values": {"L": "1; x := 2"}}});
    write(&root.join("weird.odpad"), &json!([weird]))?;
    let id = open(&mut docs, &root.join("weird.odpad"))?;
    assert_eq!(status(&call(&docs, &id, "load")?), "error");
    Ok(())
}

fn write_sections(path: &Path, sections: &Value) -> TestResult {
    fs::create_dir_all(path.parent().ok_or("부모 없음")?)?;
    fs::write(path, json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"}, "sections": sections}).to_string())?;
    Ok(())
}

const CALC_OFF: fn() -> Value = || json!({"collapsed": false, "protected": false, "calc_off": true});

/// 검토 3: 계산을 끈 구역(상위 구역 포함)의 수식·include 는 읽지도 모으지도 않는다(본래 엔진 resolve.rs 와 같은 규칙).
#[test]
fn edge_calc_off_sections_are_not_read() -> TestResult {
    let root = dir("calc-off")?;
    let sections = json!([
        {"id": "s1", "kind": "flow", "area": CALC_OFF(), "regions": [math("r1", "off := 1"), inc("missing.odpad", "defs")],
         "children": [{"id": "s1c", "kind": "flow", "regions": [math("r2", "child_off := 2"), json!({"id": "n2", "type": "include", "path": "missing2.odpad", "mode": "defs"})], "children": []}]},
        {"id": "s2", "kind": "flow", "regions": [math("r3", "on := 3")], "children": []},
    ]);
    write_sections(&root.join("b.odpad"), &sections)?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "defs")]))?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    let reply = call(&docs, &id, "load")?;
    assert_eq!(status(&reply), "ok", "{reply}");
    assert_eq!(reply["lines"], json!(["on := 3"]));
    Ok(())
}

/// 검토 4: values 새로고침은 재귀로 모은 정의(중첩 include)를 계산 입력에 넣는다.
#[test]
fn regression_values_refresh_sees_nested_definitions() -> TestResult {
    let root = dir("nested-values")?;
    write(&root.join("c.odpad"), &json!([math("r1", "x := 2")]))?;
    write(&root.join("b.odpad"), &json!([inc("c.odpad", "defs"), math("r2", "y := x + 1")]))?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "values")]))?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    let reply = call(&docs, &id, "refresh")?;
    assert_eq!(status(&reply), "ok", "{reply}");
    let stored = reply["values"].as_array().ok_or("values 없음")?;
    assert!(stored.contains(&json!({"name": "y", "text": "3e0"})), "{reply}");
    assert_eq!(reply["skipped"], json!([]), "{reply}");
    Ok(())
}

/// 검토 2(통합): 저장값 칸의 일반 식은 그 영역의 오류다.
#[test]
fn edge_cached_expression_values_are_region_errors() -> TestResult {
    let root = dir("cache-expr")?;
    write(&root.join("b.odpad"), &json!([math("r1", "x := 1")]))?;
    let mut docs = Docs::default();
    for bad in ["foreign + 1", "f(2)", "1 / 0", "1e999"] {
        let cached = json!({"id": "n1", "type": "include", "path": "b.odpad", "mode": "values", "cached_at": {"at": "t", "values": {"x": bad}}});
        write(&root.join("a.odpad"), &json!([cached]))?;
        let id = open(&mut docs, &root.join("a.odpad"))?;
        let reply = call(&docs, &id, "load")?;
        assert_eq!(status(&reply), "error", "{bad}: {reply}");
        docs.close(&id)?;
    }
    Ok(())
}

/// 검토 5: 새로고침이 읽는 쪽 상한(이름 256 B)을 넘는 캐시를 만들면 오류로 끝난다(spec 없음 = 기존 캐시 그대로).
#[test]
fn edge_refresh_error_when_generated_cache_would_not_parse() -> TestResult {
    let root = dir("cache-limit")?;
    let name256 = "a".repeat(256);
    write(&root.join("b.odpad"), &json!([math("r1", &format!("{name256} := 1"))]))?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "values")]))?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    let ok = call(&docs, &id, "refresh")?;
    assert_eq!(status(&ok), "ok", "256 B 는 된다: {ok}");
    write(&root.join("b.odpad"), &json!([math("r1", &format!("{name256}a := 1"))]))?;
    let reply = call(&docs, &id, "refresh")?;
    assert_eq!(status(&reply), "error", "{reply}");
    assert!(reply.get("spec").is_none(), "{reply}");
    Ok(())
}

/// 검토 6: 깨진 캐시가 있어도 원본이 정상이면 새로고침이 새 캐시로 바꾼다.
#[test]
fn regression_refresh_repairs_broken_cache() -> TestResult {
    let root = dir("repair")?;
    write(&root.join("b.odpad"), &json!([math("r1", "x := 3 mm")]))?;
    for broken in [json!({"at": "t", "values": {"x": 5}}), json!({"at": "t", "zz": 1}), json!(5)] {
        let region = json!({"id": "n1", "type": "include", "path": "b.odpad", "mode": "values", "cached_at": broken});
        write(&root.join("a.odpad"), &json!([region]))?;
        let mut docs = Docs::default();
        let id = open(&mut docs, &root.join("a.odpad"))?;
        assert_eq!(status(&call(&docs, &id, "load")?), "error", "깨진 캐시 load: {broken}");
        let fresh = call(&docs, &id, "refresh")?;
        assert_eq!(status(&fresh), "ok", "{broken}: {fresh}");
        let fixed = json!({"id": "n1", "type": "include", "path": "b.odpad", "mode": "values", "cached_at": fresh["spec"]["cached_at"]});
        write(&root.join("c.odpad"), &json!([fixed]))?;
        let id = open(&mut docs, &root.join("c.odpad"))?;
        assert_eq!(status(&call(&docs, &id, "load")?), "ok");
        docs.close(&id)?;
    }
    Ok(())
}

/// 검토 8: 읽기·계산(`IncludeJob::run`)은 `Docs` 를 빌리지 않고 돈다 — 그 사이 문서가 바뀌면(편집) 결과를 버리고, 중지 신호(`calc_cancel`)는 values 계산을 멈춘다.
#[test]
fn regression_include_job_runs_outside_docs_and_drops_stale_result() -> TestResult {
    let root = dir("job")?;
    write(&root.join("b.odpad"), &json!([math("r1", "x := 3 mm")]))?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "values")]))?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    let args = json!({"region": "n1"});
    let begin = |docs: &Docs| match docs.include_begin(&id, "refresh", &args) {
        Ok(IncludeStep::Run(job)) => Ok(job),
        other => Err(format!("일감이 아님: {}", other.map(|_| "Done").unwrap_or("Err"))),
    };
    // 일감이 `docs` 를 빌리지 않으므로(잠금 밖) 읽는 사이에 `&mut docs` 편집이 컴파일되고, 편집이 끼면 결과를 버린다.
    let job = begin(&docs)?;
    docs.apply(&id, &json!({"op": "kind", "kind": "include", "region": "n1", "spec": {"path": "other.odpad", "mode": "values"}}))?;
    let reply = job.run();
    assert_eq!(status(&reply), "ok", "{reply}");
    let ended = docs.include_end(&job, reply)?;
    assert_eq!(status(&ended), "error", "{ended}");
    assert!(ended["message"].as_str().is_some_and(|m| m.contains("바뀌어")), "{ended}");
    // 바뀐 것이 없으면 그대로 돌려준다
    docs.apply(&id, &json!({"op": "kind", "kind": "include", "region": "n1", "spec": {"path": "b.odpad", "mode": "values"}}))?;
    let job = begin(&docs)?;
    let reply = job.run();
    assert_eq!(docs.include_end(&job, reply.clone())?, reply);
    assert_eq!(reply["values"], json!([{"name": "x", "text": "(3e-3 m)"}]));
    // 중지 신호가 켜지면 values 계산은 오류로 끝난다
    let job = begin(&docs)?;
    docs.cancel_handle().store(true, std::sync::atomic::Ordering::Relaxed);
    let cancelled = job.run();
    assert_eq!(status(&cancelled), "error", "{cancelled}");
    Ok(())
}

/// 파일 하나를 정확히 `len` 바이트로: 정상 JSON 뒤에 공백.
fn padded(path: &Path, len: usize) -> TestResult {
    let mut text = doc_text(&json!([math("r1", "x := 1")]));
    text.push_str(&" ".repeat(len - text.len()));
    fs::write(path, text)?;
    Ok(())
}

/// 검토 7: 32 MiB 상한은 load 와 '문서 열기' 둘 다에 걸린다(32 MiB 는 되고 +1 바이트는 거절).
#[test]
fn edge_oversize_file_is_rejected_by_load_and_open() -> TestResult {
    const MAX: usize = 32 * 1024 * 1024;
    let root = dir("oversize")?;
    write(&root.join("a.odpad"), &json!([inc("b.odpad", "defs")]))?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    let result = (|| -> TestResult {
        padded(&root.join("b.odpad"), MAX)?;
        assert_eq!(status(&call(&docs, &id, "load")?), "ok");
        padded(&root.join("b.odpad"), MAX + 1)?;
        let reply = call(&docs, &id, "load")?;
        assert_eq!(status(&reply), "error", "{reply}");
        assert!(docs.include_open(&id, "n1").is_err(), "열기도 같은 상한");
        padded(&root.join("b.odpad"), MAX)?;
        assert!(docs.include_open(&id, "n1").is_ok(), "상한 이하는 열린다");
        Ok(())
    })();
    let _ = fs::remove_dir_all(&root); // 33 MB 임시 파일은 시험이 지운다
    result
}

/// 검토 10: 같은 파일의 하드 링크 별칭으로 자기 자신을 다시 포함해도 순환이다(파일 식별자로 같은 파일을 알아본다).
#[test]
fn edge_hard_link_alias_is_a_cycle() -> TestResult {
    let root = dir("hardlink")?;
    write(&root.join("a.odpad"), &json!([inc("sub/a.odpad", "defs")]))?;
    fs::create_dir_all(root.join("sub"))?;
    fs::hard_link(root.join("a.odpad"), root.join("sub/a.odpad"))?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    let reply = call(&docs, &id, "load")?;
    assert_eq!(status(&reply), "error", "{reply}");
    assert!(reply["message"].as_str().is_some_and(|m| m.contains("순환")), "{reply}");
    Ok(())
}

/// 깊이 상한(덤): 최상위 문서를 포함해 문서 8개가 겹친 사슬 `[AI 제안]` — 포함 간선으로는 7단계까지 된다(7 ok, 8·9 오류).
#[test]
fn edge_depth_limit_counts_top_document_seven_edges_pass() -> TestResult {
    let root = dir("depth")?;
    let mut docs = Docs::default();
    for levels in [7usize, 8, 9] {
        let folder = root.join(format!("l{levels}"));
        for i in 0..levels {
            write(&folder.join(format!("d{i}.odpad")), &json!([inc(&format!("d{}.odpad", i + 1), "defs")]))?;
        }
        write(&folder.join(format!("d{levels}.odpad")), &json!([math("r1", "x := 1")]))?;
        let id = open(&mut docs, &folder.join("d0.odpad"))?;
        let reply = call(&docs, &id, "load")?;
        let want = if levels <= 7 { "ok" } else { "error" };
        assert_eq!(status(&reply), want, "{levels}단계: {reply}");
        if levels > 7 {
            assert!(reply["message"].as_str().is_some_and(|m| m.contains("너무 깊")), "{reply}");
        }
    }
    Ok(())
}

#[test]
fn regression_include_open_opens_checked_file_as_untrusted_tab() -> TestResult {
    let root = dir("open")?;
    write(&root.join("sub/b.odpad"), &json!([math("r1", "x := 1")]))?;
    write(&root.join("a.odpad"), &json!([inc("sub/b.odpad", "defs")]))?;
    let mut docs = Docs::default();
    let id = open(&mut docs, &root.join("a.odpad"))?;
    let tab = docs.include_open(&id, "n1")?;
    let opened = tab["id"].as_str().ok_or("id 없음")?;
    assert_ne!(opened, id);
    assert_eq!(docs.is_trusted(opened), Ok(false), "열어 본 포함 문서는 신뢰가 생기지 않는다");
    assert!(docs.include_open(&id, "nope").is_err(), "없는 영역");
    Ok(())
}
