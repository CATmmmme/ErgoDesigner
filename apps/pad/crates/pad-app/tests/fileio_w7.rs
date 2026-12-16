//! W7-6 P5-IO2 통합 시험(pad-app): 신뢰한 문서에서 `readcsv` 영역이 값이 되고 파일을 바꿔 새로고침하면 값이 바뀜, 승인 없는 `writecsv` 는 파일을 만들지 않음,
//! 승인 뒤 한 번만 씀, 신뢰 안 된 문서는 unsupported, 경로 거절 목록(`..`·절대·드라이브·대체 스트림·장치 이름·.odpad·정션 밖), csv 를 표로 열기. 창 없음.
use pad_app::Docs;
use pad_core::RegionBody;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::{Path, PathBuf}, process::Command};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real("pad-app-fileio", name)
}

fn doc_text(sources: &[(&str, &str)]) -> String {
    let regions: Vec<Value> = sources.iter().map(|(id, s)| json!({"id": id, "type": "math", "source": s})).collect();
    json!({"id": "d", "meta": {"title": "t", "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": regions, "children": []}]}).to_string()
}

/// 문서를 쓰고 Rust 쪽으로 연다(신뢰한 문서).
fn open(root: &Path, sources: &[(&str, &str)]) -> Result<(Docs, String), Box<dyn StdError>> {
    let path = root.join("a.odpad");
    fs::write(&path, doc_text(sources))?;
    let mut docs = Docs::default();
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok((docs, id))
}

fn shown(docs: &Docs, id: &str, region: &str) -> Result<String, Box<dyn StdError>> {
    Ok(docs.summary_of(id)?["results"][region].to_string())
}

fn text(docs: &Docs, id: &str, region: &str) -> Result<String, Box<dyn StdError>> {
    Ok(docs.summary_of(id)?["results"][region]["text"].as_str().unwrap_or("?").to_owned())
}

fn status(sync: &Value, i: usize) -> &str {
    sync["writes"][i]["status"].as_str().unwrap_or("?")
}

#[test]
fn golden_readcsv_value_follows_the_file_after_refresh() -> TestResult {
    let root = dir("read")?;
    fs::write(root.join("d.csv"), "1,2\n3,4\n")?;
    let (mut docs, id) = open(&root, &[("s", "s := readcsv(\"d.csv\")[1, 0]"), ("t", "t := s + 1")])?;
    assert_ne!(text(&docs, &id, "s")?, "3", "읽기 전에는 값이 아니다");
    let sync = docs.files_sync(&id)?;
    assert_eq!((sync["status"].as_str(), sync["reads"].as_u64()), (Some("ok"), Some(1)));
    assert_eq!((text(&docs, &id, "s")?, text(&docs, &id, "t")?), ("3".into(), "4".into()));
    fs::write(root.join("d.csv"), "1,2\n30,4\n")?;
    assert_eq!(text(&docs, &id, "s")?, "3", "새로고침 전에는 그대로");
    docs.files_sync(&id)?;
    assert_eq!((text(&docs, &id, "s")?, text(&docs, &id, "t")?), ("30".into(), "31".into()), "내용이 바뀌면 다시 계산된다");
    fs::write(root.join("d.csv"), "1,x\n3,4\n")?;
    docs.files_sync(&id)?;
    assert!(shown(&docs, &id, "s")?.contains("수가 아닙니다"), "해독 오류는 그 영역의 오류: {}", shown(&docs, &id, "s")?);
    Ok(())
}

#[test]
fn golden_write_needs_approval_and_happens_once() -> TestResult {
    let root = dir("write")?;
    let out = root.join("out.csv");
    let (mut docs, id) = open(&root, &[("w", "w := writecsv(\"out.csv\", [1, 2; 3, 4])")])?;
    let first = docs.files_sync(&id)?;
    assert_eq!(status(&first, 0), "approval_needed", "{first}");
    assert!(!out.exists(), "승인 없이는 파일을 만들지 않는다");
    assert!(shown(&docs, &id, "w")?.contains("쓰기 승인 필요"), "{}", shown(&docs, &id, "w")?);
    grant(&mut docs, &id, "out.csv", &out)?;
    let second = docs.files_sync(&id)?;
    assert_eq!(status(&second, 0), "written", "{second}");
    assert_eq!(fs::read_to_string(&out)?, "1,2\r\n3,4\r\n");
    assert_eq!(text(&docs, &id, "w")?, "2", "끝난 쓰기는 쓴 행 수");
    fs::write(&out, "손댄 내용")?;
    let third = docs.files_sync(&id)?;
    assert!(third["writes"].as_array().is_some_and(Vec::is_empty), "{third}");
    assert_eq!(fs::read_to_string(&out)?, "손댄 내용", "자동 재계산·새로고침이 같은 파일을 되풀이해 쓰지 않는다");
    docs.calc_now(&id, true)?;
    assert!(docs.files_sync(&id)?["writes"].as_array().is_some_and(Vec::is_empty));
    assert_eq!(fs::read_to_string(&out)?, "손댄 내용");
    Ok(())
}

#[test]
fn regression_existing_file_is_not_overwritten_and_other_approvals_do_not_apply() -> TestResult {
    let root = dir("exist")?;
    fs::write(root.join("old.csv"), "원본")?;
    let (mut docs, id) = open(&root, &[("w", "w := writecsv(\"old.csv\", [1])"), ("v", "v := writetext(\"t.txt\", \"x\")")])?;
    grant(&mut docs, &id, "old.csv", &root.join("old.csv"))?;
    assert!(docs.approve_write(&id, "t.txt", Some(root.join("other.txt"))).is_err(), "식이 쓰려는 파일이 아닌 경로의 승인은 받지 않는다");
    let sync = docs.files_sync(&id)?;
    let writes: Vec<&str> = sync["writes"].as_array().map(|a| a.iter().filter_map(|w| w["status"].as_str()).collect()).unwrap_or_default();
    assert!(writes.contains(&"error") && writes.contains(&"approval_needed"), "{sync}");
    assert_eq!(fs::read_to_string(root.join("old.csv"))?, "원본", "기존 파일은 덮어쓰지 않는다");
    assert!(!root.join("t.txt").exists() && !root.join("other.txt").exists(), "다른 경로 승인은 쓰지 않는다");
    Ok(())
}

fn set_src(docs: &mut Docs, id: &str, region: &str, source: &str) -> TestResult {
    docs.apply(id, &json!({"op": "set_source", "region": region, "source": source}))?;
    Ok(())
}

/// 식이 쓰려는 `rel` 파일(`path` 는 그 실제 경로)의 쓰기 승인.
fn grant(docs: &mut Docs, id: &str, rel: &str, path: &Path) -> TestResult {
    docs.approve_write(id, rel, Some(path.to_owned()))?;
    Ok(())
}

#[test]
fn regression_w7_save_as_into_another_folder_does_not_inherit_write_history() -> TestResult {
    let root = dir("w7-saveas")?;
    let (mut docs, id) = open(&root, &[("w", "w := writetext(\"out.txt\", \"ours\")")])?;
    grant(&mut docs, &id, "out.txt", &root.join("out.txt"))?;
    assert_eq!(status(&docs.files_sync(&id)?, 0), "written");
    let other = root.join("other");
    fs::create_dir_all(&other)?;
    fs::write(other.join("out.txt"), "unrelated original")?;
    docs.save_as(&id, &other.join("b.odpad"))?;
    set_src(&mut docs, &id, "w", "w := writetext(\"out.txt\", \"replacement\")")?;
    grant(&mut docs, &id, "out.txt", &other.join("out.txt"))?;
    let sync = docs.files_sync(&id)?;
    assert_eq!(status(&sync, 0), "error", "{sync}");
    assert_eq!(fs::read_to_string(other.join("out.txt"))?, "unrelated original", "다른 폴더의 같은 이름 기존 파일을 덮지 않는다");
    assert_eq!(fs::read_to_string(root.join("out.txt"))?, "ours");
    Ok(())
}

#[test]
fn edge_w7_rename_inside_the_same_folder_keeps_write_history() -> TestResult {
    let root = dir("w7-rename")?;
    let (mut docs, id) = open(&root, &[("w", "w := writetext(\"out.txt\", \"v1\")")])?;
    grant(&mut docs, &id, "out.txt", &root.join("out.txt"))?;
    assert_eq!(status(&docs.files_sync(&id)?, 0), "written");
    docs.save_as(&id, &root.join("renamed.odpad"))?;
    assert!(docs.files_sync(&id)?["writes"].as_array().is_some_and(Vec::is_empty), "이미 쓴 내용은 다시 쓰이지 않는다");
    set_src(&mut docs, &id, "w", "w := writetext(\"out.txt\", \"v2\")")?;
    grant(&mut docs, &id, "out.txt", &root.join("out.txt"))?;
    assert_eq!(status(&docs.files_sync(&id)?, 0), "written");
    assert_eq!(fs::read_to_string(root.join("out.txt"))?, "v2");
    Ok(())
}

#[test]
fn regression_w7_only_a_file_whose_content_is_what_we_wrote_is_overwritten() -> TestResult {
    let root = dir("w7-ours")?;
    let out = root.join("out.txt");
    let (mut docs, id) = open(&root, &[("w", "w := writetext(\"out.txt\", \"v1\")")])?;
    grant(&mut docs, &id, "out.txt", &out)?;
    assert_eq!(status(&docs.files_sync(&id)?, 0), "written");
    set_src(&mut docs, &id, "w", "w := writetext(\"out.txt\", \"v2\")")?;
    grant(&mut docs, &id, "out.txt", &out)?;
    assert_eq!(status(&docs.files_sync(&id)?, 0), "written", "바뀌지 않은 우리 파일은 새 승인으로 덮는다");
    assert_eq!(fs::read_to_string(&out)?, "v2");
    fs::write(&out, "edited outside")?;
    set_src(&mut docs, &id, "w", "w := writetext(\"out.txt\", \"v3\")")?;
    grant(&mut docs, &id, "out.txt", &out)?;
    let sync = docs.files_sync(&id)?;
    assert_eq!(status(&sync, 0), "error", "{sync}");
    assert_eq!(fs::read_to_string(&out)?, "edited outside", "밖에서 바뀐 파일은 덮지 않는다");
    Ok(())
}

#[test]
fn regression_w7_approval_is_bound_to_the_content_it_was_given_for() -> TestResult {
    let root = dir("w7-approval")?;
    let out = root.join("out.txt");
    let (mut docs, id) = open(&root, &[("w", "w := writetext(\"out.txt\", \"reviewed\")")])?;
    grant(&mut docs, &id, "out.txt", &out)?;
    set_src(&mut docs, &id, "w", "w := writetext(\"out.txt\", \"changed after approval\")")?;
    let sync = docs.files_sync(&id)?;
    assert_eq!(status(&sync, 0), "approval_needed", "{sync}");
    assert!(sync["writes"][0]["message"].as_str().is_some_and(|m| m.contains("다시 승인")), "{sync}");
    assert!(!out.exists(), "승인한 내용이 아닌 것은 쓰이지 않는다");
    let again = docs.files_sync(&id)?;
    assert_eq!(status(&again, 0), "approval_needed", "버려진 승인은 남지 않는다: {again}");
    assert!(again["writes"][0]["message"].as_str().is_some_and(|m| m.contains("명시 승인")), "{again}");
    assert!(!out.exists());
    grant(&mut docs, &id, "out.txt", &out)?;
    assert_eq!(status(&docs.files_sync(&id)?, 0), "written", "바뀐 내용을 다시 승인하면 쓰인다");
    assert_eq!(fs::read_to_string(&out)?, "changed after approval");
    assert!(docs.approve_write(&id, "out.txt", Some(out.clone())).is_err(), "이미 쓴 내용은 승인할 것이 없다");
    assert!(docs.approve_write(&id, "nope.txt", Some(root.join("nope.txt"))).is_err(), "쓸 것이 없는 경로는 승인하지 않는다");
    Ok(())
}

#[test]
fn regression_w7_approval_entry_accepts_only_the_target_the_formula_writes() -> TestResult {
    let root = dir("w7-entry")?;
    let out = root.join("out.txt");
    let (mut docs, id) = open(&root, &[("w", "w := writetext(\"out.txt\", \"hello\")")])?;
    let (target, digest) = docs.write_target_of(&id, "out.txt")?;
    assert_eq!((target.file_name().and_then(|n| n.to_str()), fs::canonicalize(target.parent().ok_or("부모")?)?), (Some("out.txt"), root.clone()));
    assert_ne!(digest, 0);
    assert!(docs.write_target_of(&id, "nope.txt").is_err());
    assert_eq!(docs.approve_write(&id, "out.txt", None)?, None, "취소");
    let wrong = docs.approve_write(&id, "out.txt", Some(root.join("other.txt")));
    assert!(wrong.is_err_and(|e| e.contains("다릅니다")), "다른 파일을 고르면 거절");
    assert_eq!(status(&docs.files_sync(&id)?, 0), "approval_needed");
    assert!(!out.exists() && !root.join("other.txt").exists());
    assert!(docs.approve_write(&id, "out.txt", Some(out.clone()))?.is_some());
    let sync = docs.files_sync(&id)?;
    assert_eq!(status(&sync, 0), "written", "{sync}");
    assert_eq!(fs::read_to_string(&out)?, "hello");
    assert!(docs.files_sync(&id)?["writes"].as_array().is_some_and(Vec::is_empty), "한 번만 쓰인다");
    Ok(())
}

#[test]
fn regression_w7_failed_evaluation_leaves_nothing_to_write() -> TestResult {
    let root = dir("w7-stale")?;
    let out = root.join("out.txt");
    let (mut docs, id) = open(&root, &[("w", "w := writetext(\"out.txt\", \"old payload\")")])?;
    set_src(&mut docs, &id, "w", "w := writetext(\"out.txt\", missing)")?;
    assert!(grant(&mut docs, &id, "out.txt", &out).is_err(), "지금 식이 쓰기를 부르지 못했으면 승인할 쓸 것이 없다");
    docs.files_sync(&id)?;
    assert!(!out.exists(), "지금 식이 실패했는데 이전 내용이 쓰였다");
    Ok(())
}

#[test]
fn regression_untrusted_document_reads_and_writes_nothing() -> TestResult {
    let root = dir("untrusted")?;
    fs::write(root.join("d.csv"), "7\n")?;
    let path = root.join("a.odpad");
    fs::write(&path, doc_text(&[("s", "s := readcsv(\"d.csv\")[0, 0]"), ("w", "w := writecsv(\"o.csv\", [1])")]))?;
    let mut docs = Docs::default();
    docs.set_data_dir(root.join("data"));
    docs.approve_picked(Some(path.clone()), "odpad", false)?;
    let id = docs.open_from_web(path.to_string_lossy().as_ref())?["id"].as_str().ok_or("id 없음")?.to_owned();
    assert_eq!(docs.is_trusted(&id), Ok(false));
    assert_eq!(docs.files_sync(&id)?["status"], "untrusted");
    let seen = docs.summary_of(&id)?["results"].to_string();
    assert!(!seen.contains('7'), "읽지 않았다: {seen}");
    assert!(seen.contains("unsupported"), "{seen}");
    assert!(docs.approve_write(&id, "o.csv", Some(root.join("o.csv"))).is_err());
    assert!(!root.join("o.csv").exists());
    Ok(())
}

/// 폴더 링크: Windows 는 정션(권한 불필요), 그 밖은 심볼릭 링크.
fn link_dir(link: &Path, target: &Path) -> TestResult {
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

#[test]
fn edge_bad_paths_are_rejected_for_read_and_write() -> TestResult {
    let root = dir("paths")?;
    let outside = dir("paths-outside")?;
    fs::write(outside.join("secret.csv"), "99\n")?;
    fs::write(root.join("ok.csv"), "1\n")?;
    link_dir(&root.join("link"), &outside)?;
    let bad = ["../secret.csv", "C:/secret.csv", "ok.csv:stream", "CON.csv", "sub/../ok.csv", "/secret.csv", "link/secret.csv", "a.odpad", "ok.exe"];
    let sources: Vec<(String, String)> = bad.iter().enumerate().map(|(i, p)| (format!("r{i}"), format!("r{i} := readcsv(\"{p}\")"))).collect();
    let borrowed: Vec<(&str, &str)> = sources.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let (mut docs, id) = open(&root, &borrowed)?;
    docs.files_sync(&id)?;
    let results = docs.summary_of(&id)?["results"].to_string();
    assert!(!results.contains("99"), "문서 폴더 밖 파일을 읽었다: {results}");
    for (i, path) in bad.iter().enumerate() {
        let r = shown(&docs, &id, &format!("r{i}"))?;
        let why = if *path == "link/secret.csv" { "밖을 가리킵니다" } else { "쓸 수 없습니다" };
        assert!(r.contains("file_error") && r.contains(why), "{path}: {r}");
        assert!(!r.contains("\"text\":\"1\"") && !r.contains("\"text\":\"99\""), "{path}: 읽혔다 {r}");
    }
    // 쓰기: 같은 거절 + 승인이 있어도 폴더 밖·.odpad 자신은 쓰지 않는다.
    let wbad = ["../w.csv", "link/w.csv", "a.odpad", "NUL.csv"];
    let wsrc: Vec<(String, String)> = wbad.iter().enumerate().map(|(i, p)| (format!("w{i}"), format!("w{i} := writecsv(\"{p}\", [1])"))).collect();
    let wb: Vec<(&str, &str)> = wsrc.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let before = fs::read_to_string(root.join("a.odpad"))?;
    let (mut docs, id) = open(&root, &wb)?;
    let after_open = fs::read_to_string(root.join("a.odpad"))?;
    for p in [root.join("a.odpad"), outside.join("w.csv"), root.join("link/w.csv")] {
        let _ = docs.approve_code_write(&id, Some(p), &["csv", "odpad"], 0);
    }
    let sync = docs.files_sync(&id)?;
    assert!(sync["writes"].as_array().is_some_and(|w| w.iter().all(|x| x["status"] == "error")), "{sync}");
    assert!(!outside.join("w.csv").exists() && !root.parent().ok_or("부모")?.join("w.csv").exists());
    assert_eq!(fs::read_to_string(root.join("a.odpad"))?, after_open, "{before}");
    let _ = fs::remove_dir(root.join("link"));
    Ok(())
}

#[test]
fn golden_csv_opens_as_one_undoable_table_edit() -> TestResult {
    let root = dir("table")?;
    fs::write(root.join("t.csv"), "길이,힘\nmm,N\n1,2\n3,4\n")?;
    fs::write(root.join("w.csv"), "a,b\n1,2\n")?;
    let (mut docs, id) = open(&root, &[("m", "m := 1")])?;
    let update = docs.csv_to_table(&id, "t.csv", None)?;
    assert!(update.to_string().contains("table"), "{update}");
    let spec = docs
        .document(&id)
        .and_then(|d| d.sections.iter().flat_map(|s| &s.regions).find_map(|r| if let RegionBody::Table(spec) = &r.body { Some(spec.clone()) } else { None }))
        .ok_or("표 영역이 없다")?;
    assert_eq!(spec.columns.iter().map(|c| (c.name.as_str(), c.unit.as_deref())).collect::<Vec<_>>(), [("길이", Some("mm")), ("힘", Some("N"))]);
    assert_eq!(spec.cells, vec![vec!["1", "2"], vec!["3", "4"]]);
    docs.undo(&id)?;
    assert!(docs.document(&id).is_some_and(|d| d.sections.iter().flat_map(|s| &s.regions).all(|r| !matches!(r.body, RegionBody::Table(_)))), "되돌리기 한 번에 사라진다");
    for bad in ["../t.csv", "C:/t.csv", "t.csv:x", "nope.csv", "a.odpad"] {
        assert!(docs.csv_to_table(&id, bad, None).is_err(), "{bad}");
    }
    Ok(())
}

#[test]
fn golden_csv_menu_passes_the_dialog_absolute_path_inside_the_doc_folder_and_refuses_outside() -> TestResult {
    let root = dir("table_abs")?;
    let other = dir("table_abs_other")?;
    fs::write(root.join("t.csv"), "길이\n1\n")?;
    fs::write(other.join("o.csv"), "길이\n1\n")?;
    let (mut docs, id) = open(&root, &[("m", "m := 1")])?;
    let inside = root.join("t.csv");
    assert!(docs.csv_to_table(&id, inside.to_str().ok_or("경로")?, None)?.to_string().contains("table"));
    let outside = other.join("o.csv");
    assert!(docs.csv_to_table(&id, outside.to_str().ok_or("경로")?, None).is_err(), "문서 폴더 밖은 거절");
    Ok(())
}

// R0748 폰 SAF 결함 찾기 4·5·8: 폰 가져오기가 쓰는 세 물음 — 문서 폴더(하위 폴더 문서면 그 폴더·저장 안 한 문서는 오류), 저장 인정 여부, 저장 안 한 편집이 있는 열린 파일.
#[test]
fn phone_import_helpers_know_the_doc_folder_the_approval_and_unsaved_edits() -> TestResult {
    let root = dir("phone_helpers")?;
    let sub = root.join("프로젝트");
    fs::create_dir_all(&sub)?;
    let path = sub.join("a.odpad");
    fs::write(&path, doc_text(&[("m", "m := 1")]))?;
    let mut docs = Docs::default();
    let id = docs.open(&path)?["id"].as_str().ok_or("id 없음")?.to_owned();
    assert!(!docs.has_unsaved_edits_at(&path), "방금 연 문서는 깨끗하다");
    // 하위 폴더 문서: csv 는 그 문서의 폴더로 복사해야 표 가져오기가 받아 준다(루트에 복사하면 '문서 폴더 밖' 거절)
    assert_eq!(docs.doc_folder(&id, "표를 넣으려면")?, sub);
    fs::write(root.join("t.csv"), "길이\n1\n")?;
    assert!(docs.csv_to_table(&id, root.join("t.csv").to_str().ok_or("경로")?, None).is_err(), "루트에 복사한 csv 는 하위 폴더 문서에서 거절된다");
    fs::write(sub.join("t.csv"), "길이\n1\n")?;
    assert!(docs.csv_to_table(&id, sub.join("t.csv").to_str().ok_or("경로")?, None)?.to_string().contains("table"), "문서 폴더로 복사한 csv 는 된다");
    // 저장 안 한 문서는 폴더를 모른다 — 복사 전에 거절하는 근거
    let fresh = docs.new_doc()?["id"].as_str().ok_or("id 없음")?.to_owned();
    assert!(docs.doc_folder(&fresh, "표를 넣으려면").unwrap_err().starts_with("표를 넣으려면"));
    // 저장 인정: 저장 대화상자가 고른 경로만
    let out = pad_app::Resolved::from(root.join("o.md").to_str().ok_or("경로")?);
    assert!(!docs.save_approved(&out));
    docs.approve_picked(Some(root.join("o.md")), "md", true)?;
    assert!(docs.save_approved(&out));
    // 저장 안 한 편집이 있는 열린 파일만 '바쁨'(위 표 넣기가 이미 편집이다) — 다른 파일은 아니다
    assert!(docs.has_unsaved_edits_at(&path), "표를 넣은 뒤");
    assert!(!docs.has_unsaved_edits_at(&root.join("other.odpad")), "다른 파일");
    Ok(())
}

// R0716 ②-B 사용자 결정: 모든 넣기는 고른 영역 아래에 들어가고, 고른 것이 없으면(또는 문서에 없으면) 문서 맨 뒤다. csv 가져오기도 같다.
#[test]
fn csv_import_lands_below_the_chosen_region_or_at_the_end_in_one_undo_step() -> TestResult {
    let root = dir("table-below")?;
    fs::write(root.join("t.csv"), "길이,힘\nmm,N\n1,2\n")?;
    let (mut docs, id) = open(&root, &[("a", "a := 1"), ("b", "b := 2"), ("c", "c := 3")])?;
    let order = |docs: &Docs| -> Vec<String> {
        docs.document(&id).map(|d| d.sections.iter().flat_map(|s| s.regions.iter().map(|r| format!("{}{}", r.id, if matches!(r.body, RegionBody::Table(_)) { "*" } else { "" }))).collect()).unwrap_or_default()
    };
    let ids = |docs: &Docs| -> Vec<String> { order(docs).into_iter().map(|s| s.trim_end_matches('*').to_owned()).collect() };
    let new_table = |docs: &Docs| order(docs).into_iter().position(|s| s.ends_with('*'));
    docs.csv_to_table(&id, "t.csv", Some("a"))?;
    assert_eq!(new_table(&docs), Some(1), "a 아래 {:?}", order(&docs));
    docs.undo(&id)?;
    assert_eq!(ids(&docs), ["a", "b", "c"], "되돌리기 한 번");
    docs.csv_to_table(&id, "t.csv", None)?;
    assert_eq!(new_table(&docs), Some(3), "고른 것이 없으면 문서 맨 뒤 {:?}", order(&docs));
    docs.undo(&id)?;
    docs.csv_to_table(&id, "t.csv", Some("없는영역"))?;
    assert_eq!(new_table(&docs), Some(3), "문서에 없는 영역이면 문서 맨 뒤");
    Ok(())
}

/// 판 5단계(보드 설계서 15.3): 판에서는 csv 가져오기가 표 카드 하나로 들어오고(영역과 카드가 한 묶음), 되돌리기 한 번에 영역·카드가 함께 사라진다.
#[test]
fn golden_csv_import_into_a_board_makes_one_table_card_with_one_undo() -> TestResult {
    let root = dir("table-board")?;
    fs::write(root.join("t.csv"), "길이,힘\nmm,N\n1,2\n")?;
    let mut docs = Docs::default();
    let id = docs.new_board()?["id"].as_str().ok_or("id")?.to_owned();
    docs.save_as(&id, &root.join("b.odboard"))?;
    let update = docs.csv_to_table_at(&id, "t.csv", None, Some((120, 80)))?;
    let board = &update["board"];
    let cards = board["nodes"].as_array().ok_or("nodes")?;
    assert_eq!(cards.len(), 1, "{board}");
    assert_eq!((cards[0]["kind"].as_str(), cards[0]["x"].as_i64(), cards[0]["y"].as_i64()), (Some("table"), Some(120), Some(80)));
    assert_eq!(cards[0]["regions"].as_array().map(Vec::len), Some(1));
    docs.undo(&id)?;
    let after = docs.summary_of(&id)?;
    assert_eq!(after["board"]["nodes"].as_array().map(Vec::len), Some(0), "카드도 함께 사라진다: {}", after["board"]);
    assert!(docs.document(&id).is_some_and(|d| d.sections.iter().flat_map(|s| &s.regions).all(|r| !matches!(r.body, RegionBody::Table(_)))));
    Ok(())
}
