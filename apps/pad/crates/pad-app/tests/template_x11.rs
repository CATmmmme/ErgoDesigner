//! 서식에서 새 문서 · 도움말 예제 '워크시트로 복사'(W8-9 X11, Q-TP ①): 목록·복사해 열기·폴더 밖 이름·링크 거절·원본 불변·저장 경로 없음·서식 그림 자산.
//! 예제 25개는 실행 파일 안(`EXAMPLES`) — `examples/` 7개와 원본 18개(library·골든)의 집합과 같고 전부 열려 오류 값 없이 계산되는지 본다.
use pad_app::{Docs, template::EXAMPLES};
use serde_json::Value;
use std::{error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-template", name)
}

fn doc(title: &str, source: &str) -> String {
    serde_json::json!({"id": "t", "meta": {"title": title, "format_version": {"major": 1, "minor": 7}, "units_system": "SI"},
        "sections": [{"id": "s1", "kind": "flow", "regions": [{"id": "a", "type": "math", "source": source}], "children": []}]})
    .to_string()
}

/// 서식 폴더 `t/`(서식 둘 + 서식 아닌 파일 + 폴더) 와 폴더 밖 파일 `outside.odpad` 를 만들고 Docs 를 돌려준다.
fn setup(name: &str) -> Result<(Docs, PathBuf), Box<dyn StdError>> {
    let root = dir(name)?;
    let t = root.join("t");
    fs::create_dir_all(t.join("하위"))?;
    fs::write(t.join("b서식.odpad"), doc("B 서식", "x := 2"))?;
    fs::write(t.join("a서식.odpad"), doc("", "x := 1"))?;
    fs::write(t.join("메모.txt"), "x")?;
    fs::write(t.join("하위").join("c.odpad"), doc("C", "x := 3"))?;
    fs::write(root.join("outside.odpad"), doc("밖", "z := 9"))?;
    let mut docs = Docs::default();
    docs.set_template_dir(t);
    Ok((docs, root))
}

fn names(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|x| format!("{}|{}", x["name"].as_str().unwrap_or("?"), x["title"].as_str().unwrap_or("?"))).collect()).unwrap_or_default()
}

fn pending_opened(docs: &mut Docs) -> Vec<Value> {
    docs.take_pending(&[], Path::new(".")).into_iter().filter_map(|i| i.get("opened").cloned()).collect()
}

#[test]
fn golden_list_is_sorted_files_only_with_title_or_stem() -> TestResult {
    let (docs, _) = setup("list")?;
    let list = docs.template_list();
    assert_eq!(names(&list["templates"]), ["a서식.odpad|a서식", "b서식.odpad|B 서식"], "이름순, 제목이 비면 파일 이름, 폴더·txt 는 없음");
    assert_eq!(list["examples"].as_array().map(Vec::len), Some(25), "예제는 실행 파일 안 25개");
    Ok(())
}

#[test]
fn edge_list_is_empty_without_folders() -> TestResult {
    let empty = Docs::default().template_list();
    assert_eq!((empty["templates"].as_array().map(Vec::len), empty["examples"].as_array().map(Vec::len)), (Some(0), Some(25)), "서식 폴더가 없어도 예제는 있다");
    let (mut docs, root) = setup("nodir")?;
    docs.set_template_dir(root.join("없는폴더"));
    assert_eq!(docs.template_list()["templates"].as_array().map(Vec::len), Some(0));
    assert!(docs.template_open("template", "a서식.odpad").is_err());
    Ok(())
}

#[test]
fn golden_open_makes_untitled_clean_doc_and_leaves_the_source_unchanged() -> TestResult {
    let (mut docs, root) = setup("open")?;
    let src = root.join("t").join("b서식.odpad");
    let before = fs::read(&src)?;
    let id = docs.template_open("template", "b서식.odpad")?["id"].as_str().ok_or("id 없음")?.to_owned();
    let opened = pending_opened(&mut docs);
    assert_eq!(opened.len(), 1, "열기 대기열에 하나");
    assert_eq!(opened[0]["id"], id.as_str());
    assert_eq!((opened[0]["path"].is_null(), opened[0]["dirty"].as_bool()), (true, Some(false)), "저장 경로 없음·수정 안 됨");
    assert_eq!(opened[0]["results"]["a"]["text"].as_str(), Some("2"), "내용은 서식 그대로 계산된다");
    // 저장은 새 경로를 묻는다(경로 없음 오류), 다른 이름으로 저장해도 원본은 그대로다.
    assert!(docs.save(&id).is_err_and(|e| e.contains("다른 이름")));
    docs.save_as(&id, &root.join("새.odpad"))?;
    assert_eq!(fs::read(&src)?, before, "원본 서식 불변");
    assert!(root.join("새.odpad").exists());
    // 같은 서식으로 또 열면 별개 문서가 하나 더 생긴다(서식은 열린 문서가 아니다).
    let again = docs.template_open("template", "b서식.odpad")?["id"].as_str().ok_or("id 없음")?.to_owned();
    assert_ne!(again, id);
    Ok(())
}

#[test]
fn golden_example_opens_the_same_way() -> TestResult {
    let mut docs = Docs::default();
    docs.template_open("example", "units_stress.odpad")?;
    let opened = pending_opened(&mut docs);
    assert_eq!((opened[0]["path"].is_null(), opened[0]["dirty"].as_bool()), (true, Some(false)));
    assert!(docs.template_open("example", "없는.odpad").is_err_and(|e| e.contains("내장 예제")));
    Ok(())
}

#[test]
fn edge_names_outside_the_folder_are_rejected() -> TestResult {
    let (mut docs, root) = setup("scope")?;
    let abs = root.join("outside.odpad").to_string_lossy().into_owned();
    for bad in ["../outside.odpad", "..\\outside.odpad", "하위/c.odpad", "하위\\c.odpad", &abs, "..", ".", "", "메모.txt", "a서식", "a서식.odpad/", "x\0.odpad"] {
        let r = docs.template_open("template", bad);
        assert!(r.is_err_and(|e| e.contains("거절") || e.contains("찾지")), "{bad:?} 는 거절");
    }
    assert!(docs.template_open("template", "없는.odpad").is_err(), "없는 파일");
    assert!(docs.template_open("other", "a서식.odpad").is_err_and(|e| e.contains("종류")), "알 수 없는 종류");
    assert!(pending_opened(&mut docs).is_empty(), "거절하면 문서를 열지 않는다");
    Ok(())
}

#[cfg(unix)]
#[test]
fn edge_symlink_templates_are_skipped_in_list_and_rejected_on_open() -> TestResult {
    let (mut docs, root) = setup("link")?;
    std::os::unix::fs::symlink(root.join("outside.odpad"), root.join("t").join("링크.odpad"))?;
    std::os::unix::fs::symlink(root.join("t").join("a서식.odpad"), root.join("t").join("안쪽링크.odpad"))?;
    let list = docs.template_list();
    assert_eq!(names(&list["templates"]), ["a서식.odpad|a서식", "b서식.odpad|B 서식"], "링크는 목록에서 빠진다(밖 문서 제목을 읽지도 않는다)");
    for n in ["링크.odpad", "안쪽링크.odpad"] {
        assert!(docs.template_open("template", n).is_err_and(|e| e.contains("거절")), "{n} 링크는 열기 거절");
    }
    assert!(pending_opened(&mut docs).is_empty());
    Ok(())
}

/// 서식 결함 4: 그림 자산이 든 서식을 열어 새 경로로 저장하면 그림 파일이 새 문서 곁에 생기고 원본 서식·자산은 그대로다.
#[test]
fn regression_template_with_image_asset_copies_it_on_first_save() -> TestResult {
    let root = dir("asset")?;
    let t = root.join("t");
    fs::create_dir_all(&t)?;
    let src = t.join("그림.odpad");
    let png: &[u8] = &[0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x72, 0x76];
    let id = pad_file::assets::put(&src, png)?;
    let text = serde_json::json!({"id": "d1", "meta": {"title": "그림 서식", "format_version": {"major": 1, "minor": 0}, "units_system": "SI"},
        "sections": [{"id": "s1", "name": "본문", "kind": "flow", "regions": [{"id": "img", "type": "image", "calc": false, "asset_id": id, "alt": "도면"}], "children": []}]})
    .to_string();
    fs::write(&src, text)?;
    let before = fs::read(&src)?;
    let mut docs = Docs::default();
    docs.set_template_dir(t.clone());
    let did = docs.template_open("template", "그림.odpad")?["id"].as_str().ok_or("id")?.to_owned();
    let saved = docs.save_as(&did, &root.join("새.odpad"))?;
    assert_eq!(pad_file::assets::read(&root.join("새.odpad"), &id)?, png, "그림이 새 문서 곁에 있다");
    assert!(saved["warnings"].as_array().is_none_or(|w| w.is_empty()), "{saved}");
    assert_eq!(fs::read(&src)?, before, "원본 서식 불변");
    assert_eq!(pad_file::assets::read(&src, &id)?, png, "원본 자산 불변");
    Ok(())
}

#[test]
fn edge_broken_sources_are_errors_not_documents() -> TestResult {
    let (mut docs, root) = setup("broken")?;
    fs::write(root.join("t").join("깨짐.odpad"), "{oops")?;
    assert!(docs.template_open("template", "깨짐.odpad").is_err());
    assert!(pending_opened(&mut docs).is_empty());
    let list = docs.template_list();
    assert!(names(&list["templates"]).contains(&"깨짐.odpad|깨짐".to_owned()), "못 읽는 서식도 목록엔 파일 이름으로 보인다(열 때 오류)");
    Ok(())
}

#[test]
fn golden_embedded_examples_match_the_examples_folder_and_open_without_error_values() -> TestResult {
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let folder = repo.join("examples");
    // 예제 25개 = `examples/` 의 7개 + 원본을 바로 싣는 18개(보 블록 4 · 단면 성질 5 · 골든 9).
    let originals: Vec<(String, PathBuf)> = ["cantilever_end_point", "cantilever_uniform", "ss_center_point", "ss_uniform"]
        .iter()
        .map(|n| (format!("{n}.odpad"), repo.join("library").join("beam").join(format!("{n}.odpad"))))
        .chain(["angle", "channel", "h_beam", "rect_tube", "round_tube"].iter().map(|n| (format!("{n}.odpad"), repo.join("library").join("section").join(format!("{n}.odpad")))))
        .chain(["CT-01", "CT-04", "FE-03", "FE-04", "FE-05", "FE-06", "FE-10", "FE-11", "FE-12"].iter().map(|n| (format!("{n}.odpad"), repo.join("crates").join("pad-core").join("tests").join("golden").join(format!("{n}.odpad")))))
        .collect();
    assert_eq!(originals.len(), 18);
    // 옛 사본이 `examples/` 에 남아 있어도(원본과 같은 이름) 세지 않는다 — 원본이 우선이다.
    let mut expected: Vec<(String, PathBuf)> = fs::read_dir(&folder)?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".odpad") && !originals.iter().any(|(o, _)| o == n))
        .map(|n| (n.clone(), folder.join(n)))
        .chain(originals.iter().cloned())
        .collect();
    expected.sort_unstable();
    let embedded: Vec<&str> = EXAMPLES.iter().map(|(n, _)| *n).collect();
    let names: Vec<&str> = expected.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(embedded, names, "examples/ 에 파일을 더하거나 빼면 template.rs EXAMPLES 도 고친다(원본 18개는 이름이 겹치면 안 된다)");
    for (n, text) in EXAMPLES {
        let Some((_, path)) = expected.iter().find(|(name, _)| name == n) else { continue };
        assert_eq!(fs::read_to_string(path)?, text, "{n} 내용");
    }
    let mut docs = Docs::default();
    for (name, _) in EXAMPLES {
        docs.template_open("example", name)?;
    }
    let opened = pending_opened(&mut docs);
    assert_eq!(opened.len(), 25);
    // 오류 값 검출기가 실제로 오류를 잡는지(0 나눔 문서) 먼저 본다 — 못 잡으면 아래 통과가 빈 약속이다.
    let (mut probe, _) = setup("probe")?;
    let root = dir("probe-dir")?;
    fs::write(root.join("깨진계산.odpad"), doc("깨진 계산", "z := 1 / 0"))?;
    probe.set_template_dir(root);
    probe.template_open("template", "깨진계산.odpad")?;
    let seen = pending_opened(&mut probe);
    assert!(seen[0]["results"]["a"]["error"].is_string(), "0 나눔은 error 글을 가진다: {}", seen[0]["results"]["a"]);
    for o in &opened {
        assert!(o["results"].as_object().is_some_and(|r| !r.is_empty()), "{} 는 결과가 있어야 한다", o["title"]);
        let bad: Vec<_> = o["results"].as_object().into_iter().flatten().filter(|(_, r)| r["error"].is_string()).map(|(k, _)| k.clone()).collect();
        assert!(bad.is_empty(), "{} 의 오류 값 영역: {bad:?}", o["title"]);
        assert_eq!((o["path"].is_null(), o["dirty"].as_bool()), (true, Some(false)));
    }
    Ok(())
}

/// 확인과 읽기 사이 바꿔치기: 서식 이름 자리를 일반 파일과 폴더 밖 링크로 계속 바꿔 놓아도 밖 문서('밖')는 한 번도 열리면 안 된다.
#[cfg(unix)]
#[test]
fn edge_swap_between_check_and_read_never_opens_the_outside_file() -> TestResult {
    use std::sync::atomic::{AtomicBool, Ordering};
    let (mut docs, root) = setup("swap")?;
    let t = root.join("t");
    let (plain, tmp, target) = (t.join("교체.plain"), t.join("교체.tmp"), t.join("교체.odpad"));
    fs::write(&plain, doc("안", "x := 1"))?;
    fs::copy(&plain, &target)?;
    let outside = root.join("outside.odpad");
    let stop = AtomicBool::new(false);
    let mut opened_outside = 0;
    std::thread::scope(|s| {
        s.spawn(|| {
            // 링크 → 일반 파일 → 링크 … 를 이름 자리에 rename(원자적)으로 번갈아 놓는다.
            while !stop.load(Ordering::Relaxed) {
                let _ = std::os::unix::fs::symlink(&outside, &tmp).and_then(|()| fs::rename(&tmp, &target));
                let _ = fs::copy(&plain, &tmp).and_then(|_| fs::rename(&tmp, &target));
            }
        });
        for _ in 0..20000 {
            if docs.template_open("template", "교체.odpad").is_ok()
                && pending_opened(&mut docs).iter().any(|o| o["results"]["a"]["text"].as_str() == Some("9"))
            {
                opened_outside += 1;
            }
        }
        stop.store(true, Ordering::Relaxed);
    });
    assert_eq!(opened_outside, 0, "폴더 밖 문서가 서식으로 열렸다");
    Ok(())
}
