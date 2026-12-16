//! 경로 범위: 웹뷰가 넘기는 경로(doc_open·doc_save_as·doc_print_pdf·doc_recover·doc_discard)는 백엔드가 인정한 것만 받는다.
//! 인정 경로 = 백엔드 대화상자가 고른 경로(`approve_picked`), 시작 때 ui-state.json 의 탭, 이미 열린 문서.
use pad_app::Docs;
use std::{error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir_real_plain("pad-app-scope", name)
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// `dir/name` 에 빈 문서 파일을 만들어 두고(인정 없이 직접 쓴다) 경로를 돌려준다.
fn make_doc(dir: &Path, name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let mut maker = Docs::default();
    let id = maker.new_doc()?["id"].as_str().ok_or("id 없음")?.to_owned();
    let path = dir.join(name);
    maker.save_as(&id, &path)?;
    Ok(path)
}

fn rejected<T: std::fmt::Debug>(r: Result<T, String>) -> bool {
    r.is_err_and(|e| e.contains("거절") || e.contains("아닙니다"))
}

#[test]
fn regression_open_only_accepts_dialog_picked_paths() -> TestResult {
    let d = dir("open")?;
    let a = make_doc(&d, "a.odpad")?;
    let b = make_doc(&d, "b.odpad")?;
    let mut docs = Docs::default();
    assert!(rejected(docs.open_from_web(&s(&a))), "대화상자를 거치지 않은 경로는 거절");
    assert_eq!(docs.approve_picked(Some(a.clone()), "odpad", false)?, Some(s(&a)));
    assert!(docs.open_from_web(&s(&a)).is_ok(), "고른 경로는 열림");
    assert!(rejected(docs.open_from_web(&s(&b))), "고르지 않은 다른 문서는 거절");
    assert_eq!(docs.approve_picked(None, "odpad", false)?, None, "취소는 아무것도 인정하지 않음");
    Ok(())
}

#[test]
fn edge_relative_dotdot_extension_and_case() -> TestResult {
    let d = dir("edge")?;
    fs::create_dir_all(d.join("sub"))?;
    let a = make_doc(&d, "a.odpad")?;
    let b = make_doc(&d, "b.odpad")?;
    let mut docs = Docs::default();
    docs.approve_picked(Some(a.clone()), "odpad", false)?;
    assert!(rejected(docs.open_from_web("a.odpad")), "상대 경로");
    assert!(rejected(docs.open_from_web(&s(&d.join("sub").join("..").join("b.odpad")))), "`..` 로 인정 밖 문서에 닿기");
    assert!(docs.open_from_web(&s(&d.join("sub").join("..").join("a.odpad"))).is_ok(), "`..` 를 풀면 인정된 같은 파일");
    assert!(rejected(docs.open_from_web(&s(&d.join("a.txt")))), "다른 확장자");
    assert!(rejected(docs.open_from_web(&s(&b.with_extension("pdf")))), "다른 확장자");
    assert!(docs.approve_picked(Some(d.join("x.txt")), "odpad", false).is_err(), "열기 대화상자가 .odpad 아닌 파일을 고르면 인정하지 않음");
    if cfg!(windows) {
        assert!(docs.open_from_web(&s(&d.join("A.ODPAD"))).is_ok(), "Windows 는 대소문자 무시");
    }
    Ok(())
}

#[test]
#[cfg(windows)]
fn edge_unc_is_rejected_unless_picked_and_forms_match_after_picking() -> TestResult {
    let mut docs = Docs::default();
    assert!(rejected(docs.open_from_web(r"\\server\share\a.odpad")));
    assert!(rejected(docs.open_from_web(r"\\?\UNC\server\share\a.odpad")));
    assert!(rejected(docs.open_from_web(r"\\?\C:\Windows\x.odpad")));
    assert!(rejected(docs.save_as_from_web("d1", r"\\server\share\a.odpad")));
    docs.approve_picked(Some(PathBuf::from(r"\\server\share\a.odpad")), "odpad", false)?;
    // 인정한 뒤에는 `\\?\UNC\` 꼴·`/` 꼴·대소문자만 다른 꼴이 같은 파일이라 범위 검사를 통과한다(그 뒤 열기 자체는 서버가 없어 입출력 오류).
    for form in [r"\\?\UNC\server\share\a.odpad", "//server/share/a.odpad", r"\\SERVER\Share\A.odpad"] {
        let r = docs.open_from_web(form);
        assert!(r.as_ref().is_err_and(|e| !e.contains("거절")), "{form}: {r:?}");
    }
    assert!(rejected(docs.open_from_web(r"\\server\share\b.odpad")), "같은 공유의 다른 파일");
    Ok(())
}

#[test]
fn edge_symlink_is_compared_after_normalizing() -> TestResult {
    let d = dir("link")?;
    let real = d.join("real");
    let other = d.join("other");
    fs::create_dir_all(&real)?;
    fs::create_dir_all(&other)?;
    let a = make_doc(&real, "a.odpad")?;
    make_doc(&other, "c.odpad")?;
    let (link, link2) = (d.join("link"), d.join("link2"));
    dir_link(&real, &link)?;
    dir_link(&other, &link2)?;
    let mut docs = Docs::default();
    docs.approve_picked(Some(a), "odpad", false)?;
    let ok = docs.open_from_web(&s(&link.join("a.odpad")));
    let bad = docs.open_from_web(&s(&link2.join("c.odpad")));
    // 연결 자체만 떼고(대상 폴더는 그대로) 결과를 본다.
    unlink_dir(&link)?;
    unlink_dir(&link2)?;
    assert!(ok.is_ok(), "링크로 가도 인정된 같은 파일: {ok:?}");
    assert!(rejected(bad), "인정 밖 폴더로 가는 링크는 거절");
    Ok(())
}

/// 폴더 연결만 뗀다(대상은 그대로): 정션은 remove_dir, 리눅스 심볼릭 링크는 remove_file.
fn unlink_dir(link: &Path) -> TestResult {
    fs::remove_dir(link).or_else(|_| fs::remove_file(link))?;
    Ok(())
}

/// 폴더 연결: Windows 는 권한이 필요 없는 정션(`mklink /J`), 그 밖은 심볼릭 링크.
fn dir_link(target: &Path, link: &Path) -> TestResult {
    #[cfg(windows)]
    {
        let status = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(link).arg(target).output()?;
        if !status.status.success() {
            return Err(format!("정션을 만들지 못함: {}", String::from_utf8_lossy(&status.stdout)).into());
        }
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link)?;
    Ok(())
}

#[test]
fn regression_restored_tabs_and_open_docs_are_recognized_but_later_state_does_not_widen() -> TestResult {
    let d = dir("restore")?;
    let a = make_doc(&d, "a.odpad")?;
    let b = make_doc(&d, "b.odpad")?;
    let c = make_doc(&d, "c.odpad")?;
    let data = d.join("data");
    fs::create_dir_all(&data)?;
    fs::write(data.join("ui-state.json"), format!(r#"{{"v":1,"tabs":[{{"path":{}}}]}}"#, serde_json::to_string(&s(&a))?))?;
    let mut docs = Docs::default();
    docs.set_data_dir(data);
    assert!(docs.open_from_web(&s(&a)).is_ok(), "지난번 탭");
    assert!(rejected(docs.open_from_web(&s(&b))), "탭 목록에 없는 문서");
    docs.ui_state_save(&format!(r#"{{"v":1,"tabs":[{{"path":{}}}]}}"#, serde_json::to_string(&s(&b))?))?;
    assert!(rejected(docs.open_from_web(&s(&b))), "웹이 나중에 저장한 상태로 인정 경로가 넓어지지 않음");
    docs.open(&c)?;
    assert!(docs.open_from_web(&s(&c)).is_ok(), "이미 열린 문서");
    Ok(())
}

#[test]
fn regression_save_as_only_to_save_dialog_path() -> TestResult {
    let d = dir("save")?;
    let mut docs = Docs::default();
    let id = docs.new_doc()?["id"].as_str().ok_or("id 없음")?.to_owned();
    let target = d.join("t.odpad");
    assert!(rejected(docs.save_as_from_web(&id, &s(&target))));
    assert!(!target.exists(), "거절하면 아무것도 쓰지 않음");
    docs.approve_picked(Some(target.clone()), "odpad", true)?;
    assert!(rejected(docs.save_as_from_web(&id, &s(&d.join("sub").join("..").join("u.odpad")))), "고르지 않은 경로");
    assert!(rejected(docs.save_as_from_web(&id, "t.odpad")), "상대 경로");
    docs.save_as_from_web(&id, &s(&target))?;
    assert!(target.exists());
    Ok(())
}

#[test]
fn edge_save_dialog_adds_missing_extension_and_refuses_existing_file() -> TestResult {
    let d = dir("ext")?;
    let mut docs = Docs::default();
    assert_eq!(docs.approve_picked(Some(d.join("new")), "odpad", true)?, Some(s(&d.join("new.odpad"))));
    make_doc(&d, "have.odpad")?;
    assert!(docs.approve_picked(Some(d.join("have")), "odpad", true).is_err(), "덮어쓰기 확인을 못 거친 이름");
    assert_eq!(docs.approve_picked(Some(d.join("보고서.v2")), "odpad", true)?, Some(s(&d.join("보고서.v2.odpad"))), "다른 확장자로 보이는 이름에도 .odpad 를 덧붙인다");
    make_doc(&d, "have.v2.odpad")?;
    assert!(docs.approve_picked(Some(d.join("have.v2")), "odpad", true).is_err(), "덧붙인 이름의 파일이 이미 있으면 거절");
    assert!(docs.approve_picked(Some(d.join("a.txt")), "odpad", false).is_err(), "열기는 다른 확장자를 덧붙이지 않고 거절");
    assert!(docs.approve_picked(Some(d.join("a.odpad:x.odpad")), "odpad", true).is_err(), "대체 데이터 스트림 이름");
    assert!(docs.approve_picked(Some(PathBuf::from("rel.odpad")), "odpad", true).is_err(), "상대 경로");
    Ok(())
}

#[test]
fn regression_pdf_target_needs_the_pdf_dialog() -> TestResult {
    let d = dir("pdf")?;
    let mut docs = Docs::default();
    let pdf = d.join("o.pdf");
    assert!(rejected(docs.print_target(&s(&pdf))));
    docs.approve_picked(Some(pdf.clone()), "pdf", true)?;
    assert_eq!(docs.print_target(&s(&pdf))?, pdf);
    assert!(rejected(docs.print_target(&s(&d.join("other.pdf")))), "고르지 않은 PDF 경로");
    assert!(rejected(docs.print_target(&s(&d.join("o.odpad")))), "PDF 가 아닌 확장자");
    let a = d.join("a.odpad");
    docs.approve_picked(Some(a.clone()), "odpad", true)?;
    assert!(rejected(docs.print_target(&s(&a))), ".odpad 인정이 PDF 로 번지지 않음");
    Ok(())
}

#[test]
fn regression_journal_commands_need_a_recognized_document() -> TestResult {
    let d = dir("journal")?;
    let a = make_doc(&d, "a.odpad")?;
    let stray = d.join("zzz.odpad.journal");
    fs::write(&stray, "junk")?;
    let mut docs = Docs::default();
    assert!(rejected(docs.discard_from_web(&s(&stray))), "인정 밖 문서의 저널을 지우지 못함");
    assert!(rejected(docs.recover_from_web(&s(&stray))));
    assert!(stray.exists(), "거절하면 파일이 그대로");
    assert!(docs.discard_from_web(&s(&d.join("a.txt"))).is_err(), "저널 이름이 아닌 경로");
    docs.approve_picked(Some(a.clone()), "odpad", false)?;
    let mine = d.join("a.odpad.journal");
    fs::write(&mine, "junk")?;
    let r = docs.discard_from_web(&s(&mine));
    assert!(!r.as_ref().is_err_and(|e| e.contains("거절")), "인정 문서 옆 저널은 범위 검사를 통과한다: {r:?}");
    Ok(())
}

#[test]
fn regression_webview_has_no_dialog_or_fs_permission() -> TestResult {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let caps = fs::read_to_string(root.join("..").join("pad-desktop").join("capabilities").join("default.json"))?;
    let permissions: serde_json::Value = serde_json::from_str(&caps)?;
    let list = permissions["permissions"].as_array().ok_or("permissions 없음")?;
    assert!(list.iter().filter_map(|p| p.as_str()).all(|p| !p.starts_with("dialog:") && !p.starts_with("fs:")), "{list:?}");
    let app_js = fs::read_to_string(root.join("web").join("app.js"))?;
    assert!(!app_js.contains("__TAURI__.dialog"), "웹뷰가 dialog 플러그인을 쓰면 안 된다");
    Ok(())
}

// ---- 결함 찾기 1차(Codex·Claude) 고침 ----

fn id_of(v: &serde_json::Value) -> Result<String, Box<dyn StdError>> {
    Ok(v["id"].as_str().ok_or("id 없음")?.to_owned())
}

#[test]
fn regression_tabs_the_webview_writes_do_not_become_restorable_after_restart() -> TestResult {
    let d = dir("restart")?;
    let data = d.join("data");
    fs::create_dir_all(&data)?;
    let victim = make_doc(&d, "victim.odpad")?;
    let mine = make_doc(&d, "mine.odpad")?;
    let before = fs::read(&victim)?;
    {
        let mut first = Docs::default();
        first.set_data_dir(data.clone());
        first.approve_picked(Some(mine.clone()), "odpad", false)?;
        let tabs = serde_json::json!({"v":1,"tabs":[{"path": s(&victim)},{"path": s(&mine)}],"active": s(&victim)});
        first.ui_state_save(&tabs.to_string())?;
        let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(data.join("ui-state.json"))?)?;
        let paths: Vec<_> = saved["tabs"].as_array().ok_or("tabs 없음")?.iter().filter_map(|t| t["path"].as_str()).collect();
        assert_eq!(paths, [s(&mine).as_str()], "인정 안 된 탭은 쓰지 않는다");
        assert!(saved["active"].is_null(), "빠진 탭이 active 였으면 비운다");
    }
    let mut second = Docs::default();
    second.set_data_dir(data);
    assert!(rejected(second.open_from_web(&s(&victim))), "재시작 뒤에도 웹이 써 둔 경로로는 열리지 않는다");
    assert!(second.open_from_web(&s(&mine)).is_ok(), "인정된 탭은 복원된다");
    assert_eq!(fs::read(&victim)?, before);
    Ok(())
}

#[test]
fn regression_journal_of_a_document_opened_by_the_rust_route_can_be_recovered_and_discarded() -> TestResult {
    let d = dir("assoc")?;
    let data = d.join("data");
    fs::create_dir_all(&data)?;
    let a = make_doc(&d, "a.odpad")?;
    {
        let mut crashed = Docs::default();
        crashed.set_data_dir(data.clone());
        let id = id_of(&crashed.open(&a)?)?;
        crashed.apply(&id, &serde_json::json!({"op":"insert_region","after":null}))?;
        drop(crashed); // 강제 종료 흉내: 저널 파일은 남는다
    }
    let journal = d.join("a.odpad.journal");
    assert!(journal.exists());
    let args = ["ergo-pad.exe".to_owned(), s(&a)];
    let mut docs = Docs::default();
    docs.set_data_dir(data.clone());
    let items = docs.take_pending(&args, &d);
    let question = items.iter().find_map(|i| i.get("recover")).ok_or("복구 질문이 없다")?;
    let jpath = question["journal"].as_str().ok_or("journal 없음")?.to_owned();
    let recovered = docs.recover_from_web(&jpath);
    assert!(recovered.is_ok(), "실행 인자로 받은 문서의 저널은 복구된다: {recovered:?} / {jpath}");
    // 다음 실행: 같은 문서를 다시 받고 이번에는 버림으로 답한다
    drop(docs);
    let mut other = Docs::default();
    other.set_data_dir(data);
    let again = other.take_pending(&args, &d);
    assert!(again.iter().any(|i| i.get("recover").is_some()), "저널이 남아 있으니 또 묻는다");
    let r = other.discard_from_web(&jpath);
    assert!(r.is_ok(), "버림도 통과한다: {r:?}");
    assert!(!journal.exists(), "버리면 저널이 지워진다");
    // 같은 길로 받지 않은 문서의 저널은 여전히 거절
    let b = make_doc(&d, "b.odpad")?;
    let stray = d.join("b.odpad.journal");
    fs::write(&stray, "junk")?;
    assert!(rejected(other.discard_from_web(&s(&stray))));
    assert!(stray.exists());
    let _ = b;
    Ok(())
}

#[test]
fn regression_save_goes_to_the_checked_file_even_if_a_junction_is_repointed() -> TestResult {
    let d = dir("repoint")?;
    let (one, two) = (d.join("one"), d.join("two"));
    fs::create_dir_all(&one)?;
    fs::create_dir_all(&two)?;
    let a1 = make_doc(&one, "a.odpad")?;
    let a2 = make_doc(&two, "a.odpad")?;
    let before2 = fs::read(&a2)?;
    let link = d.join("link");
    dir_link(&one, &link)?;
    let mut docs = Docs::default();
    docs.approve_picked(Some(link.join("a.odpad")), "odpad", false)?;
    let id = id_of(&docs.open_from_web(&s(&link.join("a.odpad")))?)?;
    // 정션을 다른 폴더로 돌린다
    unlink_dir(&link)?;
    dir_link(&two, &link)?;
    docs.apply(&id, &serde_json::json!({"op":"insert_region","after":null}))?;
    let saved = docs.save(&id);
    let (changed1, same2) = (fs::read(&a1)? != make_doc_bytes()?, fs::read(&a2)? == before2);
    unlink_dir(&link)?;
    saved?;
    assert!(same2, "다시 가리킨 정션 대상의 같은 이름 파일을 덮어쓰지 않는다");
    assert!(changed1, "문서는 처음 검사한 실제 파일에 저장된다");
    Ok(())
}

/// 빈 새 문서를 저장한 바이트(편집 전 파일과 같다).
fn make_doc_bytes() -> Result<Vec<u8>, Box<dyn StdError>> {
    let d = dir("blank-bytes")?;
    Ok(fs::read(make_doc(&d, "x.odpad")?)?)
}

#[test]
fn regression_open_pick_cannot_authorize_overwriting_by_save_as() -> TestResult {
    let d = dir("kinds")?;
    let a = make_doc(&d, "a.odpad")?;
    let before = fs::read(&a)?;
    let mut docs = Docs::default();
    docs.approve_picked(Some(a.clone()), "odpad", false)?;
    let id = id_of(&docs.new_doc()?)?;
    assert!(rejected(docs.save_as_from_web(&id, &s(&a))), "열기로 고른 파일은 저장 인정이 아니다");
    assert_eq!(fs::read(&a)?, before);
    // 반대로 저장으로 고른 파일은 열기 인정이 아니다
    let t = d.join("t.odpad");
    docs.approve_picked(Some(t.clone()), "odpad", true)?;
    let bytes = make_doc(&d, "t.odpad")?;
    assert!(rejected(docs.open_from_web(&s(&bytes))));
    // 문서 자신의 경로는 다시 저장할 수 있다
    docs.save_as_from_web(&id, &s(&t))?;
    assert!(docs.save_as_from_web(&id, &s(&t)).is_ok(), "그 문서 자신의 경로");
    Ok(())
}

#[test]
fn edge_restored_tab_unreachable_at_start_is_recognized_when_it_appears() -> TestResult {
    let d = dir("late")?;
    let data = d.join("data");
    fs::create_dir_all(&data)?;
    let (link, real) = (d.join("link"), d.join("real"));
    // 시작 때는 link 도 real 도 없다(빠진 드라이브 흉내) — 상태 파일은 link 쪽 글자로 기억한다.
    fs::write(data.join("ui-state.json"), serde_json::json!({"v":1,"tabs":[{"path": s(&link.join("a.odpad"))}]}).to_string())?;
    let mut docs = Docs::default();
    docs.set_data_dir(data);
    fs::create_dir_all(&real)?;
    make_doc(&real, "a.odpad")?;
    dir_link(&real, &link)?;
    let r = docs.open_from_web(&s(&link.join("a.odpad")));
    unlink_dir(&link)?;
    assert!(r.is_ok(), "나중에 닿게 된 탭 경로도 같은 열쇠로 인정: {r:?}");
    Ok(())
}

#[test]
fn regression_plugin_commands_go_through_the_scope_checks() -> TestResult {
    let main = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("pad-plugin").join("src").join("commands.rs"))?;
    for needed in ["d.open_from_web(", "d.save_as_from_web(", "d.recover_from_web(", "d.discard_from_web(", "d.print_target(", "d.approve_picked("] {
        assert!(main.contains(needed), "commands.rs 가 {needed} 를 부르지 않는다");
    }
    for raw in ["d.open(", "d.save_as(", "d.recover(", "d.discard(", "pdf_path("] {
        assert!(!main.contains(raw), "commands.rs 의 명령이 범위 검사 없이 {raw} 를 부른다");
    }
    Ok(())
}

// ---- 결함 찾기 2차 고침: 표시 경로(사용자가 고른 글자)와 실제 경로(정규화)를 따로 든다 ----

fn state_tabs(data: &Path) -> Result<Vec<serde_json::Value>, Box<dyn StdError>> {
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(data.join("ui-state.json"))?)?;
    Ok(saved["tabs"].as_array().ok_or("tabs 없음")?.clone())
}

#[test]
fn regression_restored_tab_is_refused_when_the_junction_now_points_elsewhere() -> TestResult {
    let d = dir("restart-repoint")?;
    let data = d.join("data");
    let (one, two) = (d.join("one"), d.join("two"));
    for p in [&data, &one, &two] {
        fs::create_dir_all(p)?;
    }
    make_doc(&one, "a.odpad")?;
    make_doc(&two, "a.odpad")?;
    let link = d.join("link");
    dir_link(&one, &link)?;
    let picked = link.join("a.odpad");
    {
        let mut first = Docs::default();
        first.set_data_dir(data.clone());
        let shown = first.approve_picked(Some(picked.clone()), "odpad", false)?.ok_or("취소")?;
        let opened = first.open_from_web(&shown)?;
        // 웹이 끼워 넣은 real 과 모르는 탭은 믿지 않는다: 탭마다 real 은 백엔드가 열 때의 실제 경로로 쓴다.
        let forged = serde_json::json!({"v":1,"tabs":[{"path": opened["path"], "real": s(&two.join("a.odpad"))}, {"path": s(&link.join("evil.odpad")), "real": s(&one.join("a.odpad"))}]});
        first.ui_state_save(&forged.to_string())?;
    }
    let tabs = state_tabs(&data)?;
    let same = {
        let mut docs = Docs::default();
        docs.set_data_dir(data.clone());
        docs.open_from_web(&s(&picked))
    };
    unlink_dir(&link)?;
    dir_link(&two, &link)?;
    let moved = {
        let mut docs = Docs::default();
        docs.set_data_dir(data);
        docs.open_from_web(&s(&picked))
    };
    unlink_dir(&link)?;
    assert_eq!(tabs.len(), 1, "{tabs:?}");
    assert_eq!(tabs[0]["path"], s(&picked), "탭에는 고른 글자 그대로");
    assert_eq!(tabs[0]["real"], s(&one.join("a.odpad")), "열 때의 실제 경로");
    assert!(same.is_ok(), "정션이 그대로면 복원: {same:?}");
    assert!(moved.as_ref().is_err_and(|e| e.contains("경로가 바뀌었습니다")), "정션이 다른 폴더를 가리키면 거절: {moved:?}");
    Ok(())
}

#[test]
fn regression_old_format_tab_is_resolved_once_at_start() -> TestResult {
    let d = dir("old-format")?;
    let data = d.join("data");
    let (one, two) = (d.join("one"), d.join("two"));
    for p in [&data, &one, &two] {
        fs::create_dir_all(p)?;
    }
    make_doc(&one, "a.odpad")?;
    make_doc(&two, "a.odpad")?;
    let link = d.join("link");
    dir_link(&one, &link)?;
    let picked = link.join("a.odpad");
    fs::write(data.join("ui-state.json"), serde_json::json!({"v":1,"tabs":[{"path": s(&picked)}]}).to_string())?;
    let mut docs = Docs::default();
    docs.set_data_dir(data);
    unlink_dir(&link)?;
    dir_link(&two, &link)?;
    let moved = docs.open_from_web(&s(&picked));
    unlink_dir(&link)?;
    assert!(moved.as_ref().is_err_and(|e| e.contains("경로가 바뀌었습니다")), "시작 때 푼 실제 경로와 다르면 거절: {moved:?}");
    Ok(())
}

#[test]
#[cfg(windows)]
fn edge_unreachable_restored_tab_does_not_stall_open_or_ui_state_save() -> TestResult {
    use std::time::{Duration, Instant};
    let d = dir("unreachable")?;
    let data = d.join("data");
    fs::create_dir_all(&data)?;
    let a = make_doc(&d, "a.odpad")?;
    // 192.0.2.0/24 는 문서용 주소(RFC 5737)라 닿지 않는다. real:null = 지난번에 못 풀었다고 기억한 항목.
    let state = serde_json::json!({"v":1,"tabs":[{"path": r"\\192.0.2.7\share\gone.odpad", "real": null}, {"path": s(&a), "real": s(&a)}]});
    fs::write(data.join("ui-state.json"), state.to_string())?;
    let mut docs = Docs::default();
    docs.set_data_dir(data.clone());
    let started = Instant::now();
    let opened = docs.open_from_web(&s(&a))?;
    let text = serde_json::json!({"v":1,"tabs":[{"path": opened["path"]}]}).to_string();
    let mut took = vec![started.elapsed()];
    for _ in 0..2 {
        let t = Instant::now();
        docs.ui_state_save(&text)?;
        took.push(t.elapsed());
    }
    assert!(took.iter().all(|t| *t < Duration::from_secs(1)), "닿지 않는 탭이 있어도 각 1초 미만: {took:?}");
    assert_eq!(state_tabs(&data)?.len(), 1);
    Ok(())
}

#[test]
fn regression_ui_state_save_decides_by_text_without_resolving_paths() -> TestResult {
    let d = dir("no-resolve")?;
    let data = d.join("data");
    let (one, two) = (d.join("one"), d.join("two"));
    for p in [&data, &one, &two] {
        fs::create_dir_all(p)?;
    }
    make_doc(&one, "a.odpad")?;
    let link = d.join("link");
    dir_link(&one, &link)?;
    let mut docs = Docs::default();
    docs.set_data_dir(data.clone());
    let shown = docs.approve_picked(Some(link.join("a.odpad")), "odpad", false)?.ok_or("취소")?;
    let opened = docs.open_from_web(&shown)?;
    // 열린 뒤 정션이 다른 곳을 가리켜도 저장 판단은 글자 비교라 탭이 남고, real 은 열 때의 것이다.
    unlink_dir(&link)?;
    dir_link(&two, &link)?;
    let saved = docs.ui_state_save(&serde_json::json!({"v":1,"tabs":[{"path": opened["path"]}]}).to_string());
    unlink_dir(&link)?;
    saved?;
    let tabs = state_tabs(&data)?;
    assert_eq!(tabs.len(), 1, "{tabs:?}");
    assert_eq!(tabs[0]["real"], s(&one.join("a.odpad")));
    Ok(())
}

#[test]
fn regression_opened_and_recovered_paths_keep_the_text_the_user_picked() -> TestResult {
    let d = dir("shown")?;
    let real = d.join("RealFolder");
    fs::create_dir_all(&real)?;
    make_doc(&real, "a.odpad")?;
    make_doc(&real, "b.odpad")?;
    let link = d.join("MyDocs");
    dir_link(&real, &link)?;
    let picked = link.join("a.odpad");
    let slashed = s(&real.join("b.odpad")).replace('\\', "/");
    let outcome = (|| -> TestResult {
        let mut docs = Docs::default();
        let shown = docs.approve_picked(Some(picked.clone()), "odpad", false)?.ok_or("취소")?;
        assert_eq!(shown, s(&picked), "대화상자 답은 고른 글자 그대로");
        let id = id_of(&docs.open_from_web(&shown)?)?;
        assert_eq!(docs.summary_of(&id)?["path"], s(&picked), "제목·탭 경로도 고른 글자");
        docs.apply(&id, &serde_json::json!({"op":"insert_region","after":null}))?;
        drop(docs); // 강제 종료 흉내: 저널이 남는다
        let mut next = Docs::default();
        next.approve_picked(Some(picked.clone()), "odpad", false)?;
        let asked = next.open_from_web(&shown)?;
        let q = &asked["recover"];
        assert_eq!(q["path"], s(&picked), "복구 질문의 경로");
        assert_eq!(q["journal"], format!("{}.journal", s(&picked)));
        let journal = q["journal"].as_str().ok_or("journal 없음")?.to_owned();
        assert_eq!(next.recover_from_web(&journal)?["path"], s(&picked), "복구한 문서의 경로");
        let mut other = Docs::default();
        let shown = other.approve_picked(Some(PathBuf::from(&slashed)), "odpad", false)?.ok_or("취소")?;
        assert_eq!(other.open_from_web(&shown)?["path"], slashed, "구분자도 고른 대로");
        Ok(())
    })();
    unlink_dir(&link)?;
    outcome
}
