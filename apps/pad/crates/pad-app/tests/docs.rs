//! 명령 본체 시험(창·Tauri 런타임 없음). 기대값은 지시서 완료 조건과 design-plan 2.2 에서 직접 정한다.
use pad_app::{Docs, open_arg};
use serde_json::Value;
use std::{error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app", name)
}

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": {
    "title": "보",
    "format_version": {
      "major": 1,
      "minor": 0
    },
    "units_system": "SI"
  },
  "sections": [
    {
      "id": "s1",
      "name": "본문",
      "kind": "flow",
      "regions": [
        {
          "id": "r1",
          "type": "math",
          "calc": true,
          "source": "F := m * a\nsecond"
        }
      ],
      "children": []
    }
  ]
}
"#;

fn id_of(v: &Value) -> Result<String, Box<dyn StdError>> {
    Ok(v["id"].as_str().ok_or("id 없음")?.to_owned())
}

#[test]
fn regression_open_save_roundtrip_bytes() -> TestResult {
    let d = dir("roundtrip")?;
    let (a, b) = (d.join("a.odpad"), d.join("b.odpad"));
    // 먼저 pad-file 이 정한 표준 꼴로 만든다(SAMPLE 이 표준 꼴이 아니면 여기서 드러난다).
    let (doc, _) = pad_file::from_str(SAMPLE)?;
    pad_file::write(&a, &doc)?;
    let canonical = fs::read(&a)?;

    let mut docs = Docs::default();
    let s = docs.open(&a)?;
    assert_eq!(s["regions"][0]["kind"], "math");
    assert_eq!(s["regions"][0]["id"], "r1");
    assert_eq!(s["regions"][0]["section"], "s1");
    assert_eq!(s["regions"][0]["source"], "F := m * a\nsecond", "편집 화면은 source 전체를 받는다(여러 줄도 잃지 않게)");
    assert_eq!(s["title"], "보");
    let id = id_of(&s)?;

    docs.save(&id)?;
    assert_eq!(fs::read(&a)?, canonical, "같은 경로 저장은 바이트가 같다");
    let after = docs.save_as(&id, &b)?;
    assert_eq!(fs::read(&b)?, canonical, "다른 이름 저장도 바이트가 같다");
    assert_eq!(after["path"], b.to_string_lossy().as_ref());
    fs::write(&a, "x")?;
    docs.save(&id)?;
    assert_eq!(fs::read(&b)?, canonical, "다른 이름 저장 뒤 저장은 새 경로로 간다");
    Ok(())
}

#[test]
fn edge_open_errors() -> TestResult {
    let d = dir("open-errors")?;
    let mut docs = Docs::default();
    let missing = d.join("없음.odpad");
    let e = docs.open(&missing).err().ok_or("없는 경로가 열림")?;
    assert!(e.contains("없음.odpad"), "{e}");

    let bad = d.join("bad.odpad");
    fs::write(&bad, "{ not json")?;
    let e = docs.open(&bad).err().ok_or("잘못된 JSON 이 열림")?;
    assert!(e.contains("JSON"), "{e}");

    fs::write(&bad, "")?;
    assert!(docs.open(&bad).is_err(), "빈 파일은 오류");
    Ok(())
}

#[test]
fn edge_new_doc_has_no_path_and_save_fails() -> TestResult {
    let d = dir("new-doc")?;
    let mut docs = Docs::default();
    let s = docs.new_doc()?;
    assert!(s["path"].is_null());
    let id = id_of(&s)?;
    let e = docs.save(&id).err().ok_or("경로 없는 새 문서가 저장됨")?;
    assert!(e.contains("다른 이름"), "{e}");

    let p = d.join("new.odpad");
    docs.save_as(&id, &p)?;
    let (_, warnings) = pad_file::read(&p)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    docs.save(&id)?;
    assert!(docs.save("d999").is_err(), "모르는 id 는 오류");
    Ok(())
}

#[test]
fn edge_save_as_unwritable_path_keeps_old_path() -> TestResult {
    let d = dir("save-as-fail")?;
    let a = d.join("a.odpad");
    fs::write(&a, SAMPLE)?;
    let mut docs = Docs::default();
    let id = id_of(&docs.open(&a)?)?;
    let e = docs.save_as(&id, &d.join("없는폴더").join("x.odpad")).err().ok_or("쓸 수 없는 경로에 저장됨")?;
    assert!(e.contains("x.odpad"), "{e}");
    let s = docs.save(&id)?;
    assert_eq!(s["path"], a.to_string_lossy().as_ref(), "실패한 다른 이름 저장은 경로를 바꾸지 않는다");
    Ok(())
}

#[test]
fn regression_open_arg_picks_first_odpad_or_mdproj() {
    let cwd = Path::new("C:/w");
    let args = |v: &[&str]| v.iter().map(ToString::to_string).collect::<Vec<_>>();
    assert_eq!(open_arg(&args(&["pad.exe", "x.txt", "a.ODPAD", "b.odpad"]), cwd), Some(cwd.join("a.ODPAD")));
    assert_eq!(open_arg(&args(&["pad.exe", "x.txt", "p.MDPROJ", "b.odpad"]), cwd), Some(cwd.join("p.MDPROJ")), ".mdproj 도 인자로 받는다");
    assert_eq!(open_arg(&args(&["pad.exe", "x.txt", "보드.ODBOARD"]), cwd), Some(cwd.join("보드.ODBOARD")), ".odboard 도 인자로 받는다");
    assert_eq!(open_arg(&args(&["pad.exe", "보드.odboard.journal"]), cwd), None, "저널은 열 문서가 아니다");
    assert_eq!(open_arg(&args(&["pad.exe"]), cwd), None);
    assert_eq!(open_arg(&args(&["a.odpad"]), cwd), None, "첫 값은 실행 파일이라 건너뛴다");
    assert_eq!(open_arg(&args(&["pad.exe", "--flag", "odpad"]), cwd), None, "확장자 없는 이름은 아니다");
    let abs = if cfg!(windows) { "D:/문서/c.odpad" } else { "/문서/c.odpad" };
    assert_eq!(open_arg(&args(&["pad.exe", abs]), cwd), Some(PathBuf::from(abs)), "절대 경로는 그대로");
}

#[test]
fn regression_startup_and_second_instance_queue_in_order() -> TestResult {
    let d = dir("pending")?;
    fs::write(d.join("a.odpad"), SAMPLE)?;
    fs::write(d.join("b.odpad"), SAMPLE)?;
    let args = |p: &str| vec!["pad.exe".to_string(), p.to_string()];
    // Rust 쪽 길로 받은 경로는 받은 글자 그대로(표시 경로) 보인다(경로 범위 2차). 열기·저널은 정규화한 실제 경로로 한다.
    let path_of = |name: &str| Ok::<_, std::io::Error>(d.join(name).to_string_lossy().into_owned());
    let mut docs = Docs::default();
    // 웹이 꺼내기 전에 두 번째 실행 요청 둘(하나는 실패)이 먼저 도착해도 잃지 않고, 실행 인자 문서가 맨 앞이다.
    docs.queue_open(&d.join("b.odpad"));
    docs.queue_open(&d.join("없음.odpad"));
    let items = docs.take_pending(&args("a.odpad"), &d);
    assert_eq!(items.len(), 3, "{items:?}");
    assert_eq!(items[0]["opened"]["path"], path_of("a.odpad")?.as_str());
    assert_eq!(items[1]["opened"]["path"], path_of("b.odpad")?.as_str());
    assert!(items[2]["error"].as_str().is_some_and(|e| e.contains("없음.odpad")), "{items:?}");
    assert!(docs.take_pending(&args("a.odpad"), &d).is_empty(), "꺼낸 항목과 시작 문서는 다시 나오지 않는다");

    docs.queue_open(&d.join("a.odpad"));
    assert_eq!(docs.take_pending(&[], &d).len(), 1, "나중에 쌓인 것도 꺼낸다");

    let mut docs = Docs::default();
    assert!(docs.take_pending(&["pad.exe".to_string()], &d).is_empty(), "인자 문서 없으면 빈 목록");
    let mut docs = Docs::default();
    let items = docs.take_pending(&args("없음.odpad"), &d);
    assert!(items.len() == 1 && items[0]["error"].is_string(), "시작 문서 열기 실패도 오류 항목으로 간다: {items:?}");
    Ok(())
}

/// R0726 연동 1단계: 링크로 연 문서는 항목에 `region` 이 실려 웹이 그 영역으로 굴린다. 영역을 안 주면 키가 없다(`queue_open` 과 같은 항목).
#[test]
fn regression_queue_open_at_carries_the_region_to_the_web() -> TestResult {
    let d = dir("queue-open-at")?;
    fs::write(d.join("a.odpad"), SAMPLE)?;
    let mut docs = Docs::default();
    docs.queue_open_at(&d.join("a.odpad"), Some("r12"), None);
    docs.queue_open_at(&d.join("a.odpad"), None, None);
    docs.queue_open_at(&d.join("없음.odpad"), Some("r3"), None);
    docs.queue_open_at(&d.join("a.odpad"), Some("r1"), Some("축 지름")); // 찾기 탭의 검색어(R0745)는 링크와 따로 `find` 키로 실린다
    let items = docs.take_pending(&[], &d);
    assert_eq!(items.len(), 4, "{items:?}");
    assert_eq!(items[3]["find"], "축 지름");
    assert!(items[0].get("find").is_none(), "검색어 없는 열기에는 키가 없다: {items:?}");
    assert_eq!(items[0]["region"], "r12");
    assert!(items[0]["opened"]["id"].is_string(), "{items:?}");
    assert!(items[1].get("region").is_none(), "영역 없는 열기에는 키가 없다: {items:?}");
    assert!(items[2]["error"].is_string() && items[2]["region"] == "r3", "오류 항목도 항목일 뿐 — 웹은 열린 문서 항목에서만 쓴다: {items:?}");
    Ok(())
}

#[test]
fn regression_new_doc_units_system_is_si() -> TestResult {
    let d = dir("new-doc-si")?;
    let mut docs = Docs::default();
    let id = id_of(&docs.new_doc()?)?;
    let p = d.join("si.odpad");
    docs.save_as(&id, &p)?;
    let (doc, _) = pad_file::read(&p)?;
    assert_eq!(doc.meta.units_system, "SI");
    Ok(())
}

/// 보드 1단계(보드 설계서 4.3·7.2 둘째 줄): 열린 판의 '바쁨'과 바깥 변경 다시 읽기.
/// 깨끗한 판은 동기화가 받을 수 있고(바쁘지 않음), 화면이 `board_check` 로 바뀐 파일을 다시 읽는다. 저장 안 한 편집이 있으면 바쁨·다시 읽지 않음.
#[test]
fn board_busy_and_reload() -> TestResult {
    use serde_json::json;
    let d = dir("board-busy")?;
    let p = d.join("판.odboard");
    let mut docs = Docs::default();
    let s = docs.new_board()?;
    assert_eq!(s["board"]["nodes"], json!([]), "새 판은 빈 보드를 요약에 싣는다");
    let id = id_of(&s)?;
    assert_eq!(docs.board_check(&id)?["state"], "other", "경로 없는 판은 살필 파일이 없다");
    docs.save_as(&id, &p)?;
    assert!(!docs.is_busy_path(&p), "깨끗한 열린 판은 바쁘지 않다");
    assert_eq!(docs.board_check(&id)?["state"], "same");
    assert_eq!(docs.summary_of(&id)?["trust"]["trusted"], true, "앱이 만든 새 판은 앱 신뢰");

    let u = docs.apply(&id, &json!({"op": "add_card", "kind": "memo", "x": 0, "y": 0, "width": 260, "height": 160}))?;
    assert_eq!(u["board"]["nodes"].as_array().map(Vec::len), Some(1), "보드가 바뀐 갱신은 board 를 싣는다");
    assert!(docs.is_busy_path(&p), "저장 안 한 편집이 있는 판은 바쁘다");
    let u = docs.apply(&id, &json!({"op": "set_units_system", "system": "USCS"}))?;
    assert!(u.get("board").is_none(), "보드가 그대로인 갱신은 board 를 싣지 않는다");

    // 다른 기기가 같은 파일을 고쳐 저장했다(동기화가 받음)
    // (같은 경로를 두 번째 Docs 로 열면 첫 Docs 의 저널을 복구 질문으로 본다 — 다른 폴더에서 만든 파일을 덮어 동기화 받기를 흉내 낸다)
    let q = d.join("other").join("board.odboard");
    fs::create_dir_all(q.parent().ok_or("부모 없음")?)?;
    let mut other = Docs::default();
    let o = id_of(&other.new_board()?)?;
    other.save_as(&o, &q)?; // 경로 없는 문서의 편집 저널은 앱 데이터 폴더가 있어야 한다 — 먼저 자리를 준다
    other.apply(&o, &json!({"op": "add_card", "kind": "memo", "x": 400, "y": 0, "width": 260, "height": 160}))?;
    other.apply(&o, &json!({"op": "add_card", "kind": "memo", "x": 800, "y": 0, "width": 260, "height": 160}))?;
    other.save(&o)?;
    fs::copy(&q, &p)?;
    assert_eq!(docs.board_check(&id)?["state"], "busy", "더러운 판은 다시 읽지 않는다");
    let e = docs.save(&id).err().ok_or("바깥 변경을 묻지 않고 덮어씀")?;
    assert!(e.starts_with("changed_on_disk"), "{e}");
    docs.save_force(&id)?;
    assert!(!docs.is_busy_path(&p));

    // 깨끗해진 뒤 다시 바깥 변경 → 다시 읽기
    other.apply(&o, &json!({"op": "remove_card", "card": "c1"}))?;
    other.save(&o)?;
    fs::copy(&q, &p)?;
    let r = docs.board_check(&id)?;
    assert_eq!(r["state"], "reloaded");
    // 결함 찾기 1회차 5: 바깥에서 바뀐 내용은 앱이 만든 것이 아니다 — 앱 신뢰를 버리고 경로 판정(신뢰 목록 밖이면 신뢰 안 함)
    assert_eq!(r["trust"]["trusted"], false, "바깥 변경으로 다시 읽은 판이 앱 신뢰를 이어 가면 안 된다");
    assert_eq!(r["board"]["nodes"].as_array().map(Vec::len), Some(1), "다시 읽은 판은 파일의 카드를 싣는다");
    assert_eq!(docs.board_check(&id)?["state"], "same");
    let u = docs.apply(&id, &json!({"op": "remove_card", "card": r["board"]["nodes"][0]["id"].clone()}))?;
    assert_eq!(u["board"]["nodes"].as_array().map(Vec::len), Some(0), "다시 읽은 판도 편집된다");
    docs.undo(&id)?;

    fs::remove_file(&p)?;
    assert_eq!(docs.board_check(&id)?["state"], "missing");
    // 결함 찾기 1회차 9: 자동 저장은 지워진 판을 되살리지 않는다(손 저장은 다시 만든다)
    docs.apply(&id, &json!({"op": "add_card", "kind": "memo", "x": 0, "y": 400, "width": 260, "height": 160}))?;
    let e = docs.save_auto(&id).err().ok_or("자동 저장이 지워진 파일을 되살림")?;
    assert!(e.starts_with("missing_on_disk"), "{e}");
    assert!(!p.exists());
    docs.save(&id)?;
    assert!(p.exists(), "손 저장은 다시 만든다");
    docs.apply(&id, &json!({"op": "add_card", "kind": "memo", "x": 0, "y": 800, "width": 260, "height": 160}))?;
    docs.save_auto(&id)?;
    assert_eq!(docs.board_check(&id)?["state"], "same", "있는 파일은 자동 저장이 그대로 쓴다");

    // 계산서(.odpad)는 열려 있으면 늘 바쁘다(지금 그대로)
    let a = d.join("계산.odpad");
    let (doc, _) = pad_file::from_str(SAMPLE)?;
    pad_file::write(&a, &doc)?;
    let mut docs2 = Docs::default();
    let a_id = id_of(&docs2.open(&a)?)?;
    assert!(docs2.is_busy_path(&a), "열린 계산서는 바쁘다");
    assert_eq!(docs2.board_check(&a_id)?["state"], "other");
    Ok(())
}

/// 판 5단계(보드 설계서 15.2): 거절을 켜면 열기 대기열·웹 열기가 옛 `.odpad` 를 열지 않고(안내 오류), 파일·저널·자산 폴더를 만들지 않는다.
/// `.odboard` 는 그대로 열리고, 신뢰한 Rust 호출자용 `open`(CLI·시험)은 거절하지 않는다.
#[test]
fn regression_refuse_odpad_open_leaves_files_alone_and_board_still_opens() -> TestResult {
    let d = dir("refuse-odpad")?;
    fs::write(d.join("a.odpad"), SAMPLE)?;
    let before = fs::read(d.join("a.odpad"))?;
    let mut docs = Docs::default();
    docs.refuse_odpad_open(true);
    let board = docs.new_board()?;
    docs.save_as(&id_of(&board)?, &d.join("b.odboard"))?;
    docs.close(&id_of(&board)?)?;

    docs.queue_open(&d.join("a.odpad"));
    docs.queue_open(&d.join("b.odboard"));
    let items = docs.take_pending(&[], &d);
    assert_eq!(items.len(), 2, "{items:?}");
    let msg = items[0]["error"].as_str().ok_or("거절 항목이 오류가 아님")?;
    assert!(msg.contains("옛 계산서(.odpad)") && msg.contains("지우지 않습니다") && !msg.contains("ergo-pad-cli"), "{msg}");
    assert!(items[1]["opened"]["board"].is_object(), "판은 열린다: {:?}", items[1]);
    assert_eq!(fs::read(d.join("a.odpad"))?, before, "옛 파일은 그대로");
    let mut names: Vec<String> = fs::read_dir(&d)?.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    assert!(!names.iter().any(|n| n.starts_with("a.odpad.")), "저널·자산을 만들지 않는다: {names:?}");

    assert!(docs.open(&d.join("a.odpad")).is_ok(), "신뢰한 호출자용 open(CLI·시험)은 거절하지 않는다");
    Ok(())
}

/// 판 5단계 커밋 6: 노드 편집기 화면을 걷었으니 `.mdproj` 도 열기 대기열·웹 열기가 안내 오류로 거절하고 파일은 건드리지 않는다. 신뢰한 Rust 호출자용 길(project.rs 시험)은 그대로.
#[test]
fn regression_refuse_open_also_covers_mdproj_and_leaves_the_file_alone() -> TestResult {
    let d = dir("refuse-mdproj")?;
    let text = "{\"format_version\": 1}";
    fs::write(d.join("a.mdproj"), text)?;
    let mut docs = Docs::default();
    docs.refuse_odpad_open(true);
    docs.queue_open(&d.join("a.mdproj"));
    let items = docs.take_pending(&[], &d);
    assert_eq!(items.len(), 1, "{items:?}");
    let msg = items[0]["error"].as_str().ok_or("거절 항목이 오류가 아님")?;
    assert!(msg.contains("노드 편집기 프로젝트(.mdproj)"), "{msg}");
    let web_path = d.join("a.mdproj").to_string_lossy().into_owned();
    assert!(docs.project_open(&web_path).is_err(), "웹 열기도 거절");
    assert_eq!(fs::read_to_string(d.join("a.mdproj"))?, text, "파일은 그대로");
    let names: Vec<String> = fs::read_dir(&d)?.filter_map(Result::ok).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["a.mdproj".to_string()], "저널 따위를 만들지 않는다");
    Ok(())
}

/// 결함 찾기 1회차 1: 이름만 고른(확장자 없는) 판의 첫 저장은 `.odboard` 가 되고 `.odpad` 는 고를 수 없으며 다시 열린다.
#[test]
fn regression_board_save_dialog_name_without_extension_becomes_odboard_and_reopens() -> TestResult {
    let d = dir("board-save-name")?;
    let mut docs = Docs::default();
    let board = docs.new_board()?;
    let id = id_of(&board)?;
    let picked = docs.approve_picked_any(Some(d.join("내 판")), &["odboard"], true)?.ok_or("고른 경로 없음")?;
    assert!(picked.ends_with("내 판.odboard"), "{picked}");
    let odpad_named = docs.approve_picked_any(Some(d.join("딴.odpad")), &["odboard"], true)?.ok_or("고른 경로 없음")?;
    assert!(odpad_named.ends_with(".odboard"), "판 저장은 .odpad 이름을 골라도 .odboard 로 끝난다: {odpad_named}");
    docs.save_as_from_web(&id, picked.as_str())?;
    docs.close(&id)?;
    let reopened = docs.open(&d.join("내 판.odboard"))?;
    assert!(reopened["board"].is_object(), "다시 열리고 판이다: {reopened}");
    assert!(!d.join("내 판.odpad").exists());
    Ok(())
}

/// 결함 찾기 1회차 2: 저장 안 한 편집 저널이 남은 옛 `.odpad` 는 거절하기 전에 편집을 파일에 반영하고 원본을 `.bak` 으로 둔다. 판은 영향 없음.
#[test]
fn regression_refused_odpad_with_a_leftover_journal_keeps_the_edits_and_the_original() -> TestResult {
    let d = dir("refuse-odpad-journal")?;
    let path = d.join("a.odpad");
    fs::write(&path, SAMPLE)?;
    let original = fs::read(&path)?;
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    let id = id_of(&docs.open(&path)?)?;
    docs.apply(&id, &serde_json::json!({ "op": "set_source", "region": "r1", "source": "1+2" }))?;
    drop(docs); // 확정하지 않은 채 끝남 — 저널만 남는다
    let journal = d.join("a.odpad.journal");
    assert!(journal.exists(), "시험 전제: 저널이 남았다");

    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    docs.refuse_odpad_open(true);
    docs.queue_open(&path);
    let items = docs.take_pending(&[], &d);
    let msg = items[0]["error"].as_str().ok_or("거절 항목이 오류가 아님")?;
    assert!(msg.contains("옛 계산서(.odpad)") && msg.contains("파일에 반영했고") && msg.contains("a.odpad.bak"), "{msg}");
    assert_eq!(fs::read(d.join("a.odpad.bak"))?, original, "원본은 .bak 으로 그대로");
    assert!(!journal.exists(), "반영했으니 저널은 지운다");
    assert!(fs::read_to_string(&path)?.contains("1+2"), "편집이 파일에 남았다");
    assert!(pad_file::read(&path).is_ok(), "파일은 읽힌다");

    docs.queue_open(&path); // 다시 눌러도 이번엔 반영할 것이 없고 .bak 을 덮지 않는다
    let again = docs.take_pending(&[], &d);
    let msg = again[0]["error"].as_str().ok_or("오류")?;
    assert!(!msg.contains("반영"), "{msg}");
    assert_eq!(fs::read(d.join("a.odpad.bak"))?, original);
    Ok(())
}
