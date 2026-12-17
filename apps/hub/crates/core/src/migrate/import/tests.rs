//! DrawBOM 자료 합치기 시험 — 임시 폴더와 지어낸 표본만 쓴다(환경은 `split` 시험의 `env`).

use super::*;
use crate::migrate::split::tests::{env, json_of, put, snap, Env};
use crate::tools::todo::notes;

const SETTINGS: &str = settings::SETTINGS_FILE;

fn ids(v: &Value) -> Vec<&str> {
    v.as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap()).collect()
}

/// DrawBOM 쪽 표본 — `same` 은 허브에도 있는 id
fn make_drawbom(e: &Env) {
    let d = e.old();
    put(&d, SETTINGS, r##"{"schema": 1, "ui": {"tab": "bom"}, "classify": {"work_dir": "D:/가짜"}, "label_tags": {"entries": [{"key": "red", "name": "급함"}, {"key": "#112233", "name": "보류색"}]}}"##);
    put(&d, "data/todo/tasks/same.json", r#"{"id": "same", "title": "DrawBOM 제목"}"#);
    put(&d, "data/todo/tasks/d1.json", r#"{"id": "d1", "title": "DrawBOM 할 일", "column": "cX"}"#);
    put(&d, "data/todo/todo_notes/n1.json", r#"{"id": "n1", "body": "메모"}"#);
    put(&d, "data/todo/schedule/s1.json", r#"{"id": "s1", "kind": "k2"}"#);
    put(&d, "data/todo/meetings/m1.json", r#"{"id": "m1"}"#);
    put(&d, BOARD, r#"{"schema": 1, "week_start": "sun", "columns": [{"id": "todo", "name": "할 것", "done": false}, {"id": "cY", "name": "검토", "done": false}, {"id": "cX", "name": "끝", "done": true}]}"#);
    put(&d, KINDS, r##"{"schema": 1, "kinds": [{"id": "k2", "name": "세미나", "color": "#58C98A"}]}"##);
    put(&d, PROJECTS, r#"{"schema": 1, "projects": [{"id": "p2", "name": "나"}, {"id": "틀린 id", "name": "다"}]}"#);
    // 둘째 단추는 id 가 없는 옛 모양
    put(&d, shortcuts::DATA_REL, r#"{"version": 1, "categories": [{"name": "폴더", "items": [{"id": "s00000002", "name": "둘", "kind": "folder", "target": "D:/b"}, {"name": "옛 단추", "kind": "url", "target": "example.com"}]}, {"name": "웹", "items": [{"id": "s00000001", "name": "겹침", "kind": "url", "target": "x"}, {"id": "s00000003", "name": "셋", "kind": "url", "target": "y"}]}]}"#);
    put(&d, "shortcuts/icons/s00000002.png", "그림");
    put(&d, "data/drawing_search/index.json", "{}");
    put(&d, "backups/old.zip", "zip");
    put(&d, "location.json", "{}");
}

/// 허브 쪽 표본
fn make_hub(root: &Path) {
    put(root, SETTINGS, r#"{"schema": 1, "ui": {"tab": "todo"}, "label_tags": {"entries": [{"key": "red", "name": "중요"}]}}"#);
    put(root, "data/todo/tasks/same.json", r#"{"id": "same", "title": "허브 제목"}"#);
    put(root, "data/todo/tasks/h1.json", r#"{"id": "h1", "title": "허브 할 일"}"#);
    put(root, BOARD, r#"{"schema": 1, "week_start": "mon", "columns": [{"id": "todo", "name": "할 일", "done": false}, {"id": "done", "name": "완료", "done": true}]}"#);
    put(root, KINDS, r##"{"schema": 1, "kinds": [{"id": "k1", "name": "세미나", "color": "#5DADE2"}, {"id": "meeting", "name": "회의", "color": "#B07CC6"}]}"##);
    put(root, PROJECTS, r#"{"schema": 1, "projects": [{"id": "p1", "name": "가"}]}"#);
    put(root, shortcuts::DATA_REL, r#"{"version": 1, "columns": "3", "categories": [{"name": "폴더", "items": [{"id": "s00000001", "name": "하나", "kind": "folder", "target": "D:/a"}]}]}"#);
}

fn run(e: &Env, backup: &dyn Fn() -> Result<PathBuf, String>, write: &dyn Fn(&Path, &[u8]) -> io::Result<()>) -> Result<String, String> {
    merge_into(&Plan { dst: e.now(), ..split::source_plan() }, backup, write)
}

fn no_backup() -> Result<PathBuf, String> {
    Ok(PathBuf::from("백업.zip"))
}

/// 허브 자리 사진 — 잠금 파일은 빼고
fn hub(e: &Env) -> Vec<(String, Option<Vec<u8>>)> {
    let mut s = snap(&e.now());
    s.retain(|k, _| !k.ends_with(".lock") && !k.ends_with('/'));
    s.into_iter().map(|(k, (bytes, _))| (k, bytes)).collect()
}

/// 예약 → 다음 시작: 양쪽 할 일·메모·일정·회의·바로가기가 모두 남고, 겹치는 값은 허브 것이고, 백업이 생기고, DrawBOM 은 바이트·시각까지 그대로다
#[test]
fn golden_both_sides_are_kept_and_hub_values_win() {
    let e = env();
    make_drawbom(&e);
    make_hub(&e.now());
    let before = snap(&e.old());
    assert_eq!((state()["available"].clone(), state()["requested"].clone()), (json!(true), json!(false)));
    assert_eq!(run_if_requested(), Ok(None), "예약이 없으면 아무것도 안 한다");
    request().unwrap();
    assert_eq!(state()["requested"], true);
    let n = run_if_requested().unwrap().unwrap();
    assert_eq!(n.level, "ok", "{}", n.text);
    assert_eq!((state()["requested"].clone(), state()["text"].clone()), (json!(false), json!(n.text)));
    assert_eq!(snap(&e.old()), before);

    let r = e.now();
    let task = |id: &str| json_of(&r.join(format!("data/todo/tasks/{id}.json")))["title"].clone();
    assert_eq!([task("same"), task("h1"), task("d1")], ["허브 제목", "허브 할 일", "DrawBOM 할 일"]);
    for rel in ["todo_notes/n1.json", "schedule/s1.json", "meetings/m1.json"] {
        assert!(r.join("data/todo").join(rel).is_file(), "{rel}");
    }
    let st = json_of(&r.join(SETTINGS));
    assert_eq!((&st["ui"]["tab"], &st["classify"]["work_dir"]), (&json!("todo"), &json!("D:/가짜")));
    assert_eq!(st["label_tags"]["entries"], json!([{"key": "red", "name": "중요"}, {"key": "#112233", "name": "보류색"}]));
    let b = json_of(&r.join(BOARD));
    assert_eq!((ids(&b["columns"]), &b["week_start"]), (vec!["todo", "cY", "done"], &json!("mon")));
    assert_eq!((&b["columns"][0]["name"], &b["columns"][1]["done"]), (&json!("할 일"), &json!(false)));
    assert_eq!(json_of(&r.join("data/todo/tasks/d1.json")), json!({"id": "d1", "title": "DrawBOM 할 일", "column": "done"}), "끝난 일은 끝난 일로");
    assert!(board::board_problems(&b).is_empty());
    let k = json_of(&r.join(KINDS));
    assert_eq!(ids(&k["kinds"]), ["k1", "k2", "meeting"]);
    assert_eq!(k["kinds"][1]["name"], "세미나 (2)");
    assert_eq!(notes::Store::new(r.join("data/todo")).load_projects().unwrap().len(), 2, "틀린 줄은 빼서 목록이 읽힌다");
    let s = json_of(&r.join(shortcuts::DATA_REL));
    let cats = s["categories"].as_array().unwrap();
    assert_eq!((cats.len(), &s["columns"]), (2, &json!("3")));
    let names = |c: &Value| c["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap().to_string()).collect::<Vec<_>>();
    assert_eq!((names(&cats[0]), names(&cats[1])), (vec!["하나".into(), "둘".into(), "옛 단추".into()], vec!["셋".to_string()]));
    assert!(r.join("shortcuts/icons/s00000002.png").is_file());
    for rel in ["data/drawing_search/index.json", "backups/old.zip", "location.json"] {
        assert!(!r.join(rel).exists(), "{rel}");
    }
    let zips: Vec<_> = fs::read_dir(r.join("backups")).unwrap().flatten().collect();
    assert_eq!(zips.len(), 1);
    assert!(!split::tmp_of(&r, STAGE_SUFFIX).exists());
}

/// 두 번 눌러도 늘어나지 않는다 — 두 번째는 쓰지도 백업하지도 않는다
#[test]
fn regression_a_second_run_adds_nothing() {
    let e = env();
    make_drawbom(&e);
    make_hub(&e.now());
    run(&e, &no_backup, &write_file).unwrap();
    let before = hub(&e);
    let text = run(&e, &|| panic!("백업할 것이 없다"), &|_, _| panic!("쓸 것이 없다")).unwrap();
    assert!(text.contains("새로 가져올 것이 없습니다"), "{text}");
    assert!(hub(&e) == before);
}

/// 백업이 실패하면 허브는 그대로다
#[test]
fn regression_a_failed_backup_changes_nothing() {
    let e = env();
    make_drawbom(&e);
    make_hub(&e.now());
    let before = hub(&e);
    let why = run(&e, &|| Err("디스크 가득".into()), &|_, _| panic!("쓰면 안 된다")).unwrap_err();
    assert!(why.contains("디스크 가득"), "{why}");
    recover(&e.now()).unwrap();
    assert!(hub(&e) == before && !split::tmp_of(&e.now(), STAGE_SUFFIX).exists());
}

/// 몇 번째 쓰기에서 멈추든 되돌리면 허브는 처음과 같다. 다음 시작이 되돌리는 길(앱이 죽음)도 같고, 그 뒤에 고친 파일은 건드리지 않는다
#[test]
fn regression_a_stop_in_the_middle_leaves_no_half_data() {
    let e = env();
    make_drawbom(&e);
    make_hub(&e.now());
    let before = hub(&e);
    let mut stop = 0;
    loop {
        let n = std::cell::Cell::new(0);
        let res = run(&e, &no_backup, &|p, b| {
            if n.get() == stop {
                return Err(io::Error::other("끊김"));
            }
            n.set(n.get() + 1);
            write_file(p, b)
        });
        if res.is_ok() {
            break;
        }
        assert_eq!(run_if_requested(), Ok(None), "다음 시작은 되돌리기만 한다");
        assert!(hub(&e) == before, "{stop}번째 쓰기에서 멈춤");
        stop += 1;
    }
    assert!(stop > 8, "파일마다 멈춰 봤다: {stop}");

    let e2 = e.now().join("data/todo/tasks/d1.json");
    let stage = split::tmp_of(&e.now(), STAGE_SUFFIX);
    put(&stage, "done/data/todo/tasks/d1.json", "옛 내용");
    put(&stage, READY, "");
    recover(&e.now()).unwrap();
    assert!(e2.is_file() && !stage.exists());
}

/// 볼트를 쓰는 PC(자리를 환경변수가 정함)는 볼트 안에 합친다 · 허브가 비어 있으면 DrawBOM 칸 그대로
#[test]
fn edge_a_vault_gets_the_data_and_an_empty_hub_keeps_drawbom_columns() {
    let mut e = env();
    make_drawbom(&e);
    let vault = e.now().with_file_name("볼트").join(".ergo").join("hub");
    e.g.set(paths::ENV_USER_DIR, Some(vault.to_str().unwrap()));
    request().unwrap();
    assert_eq!(run_if_requested().unwrap().unwrap().level, "ok");
    assert_eq!(json_of(&vault.join(BOARD)), json_of(&e.old().join(BOARD)));
    let task = "data/todo/tasks/d1.json";
    assert_eq!(fs::read(vault.join(task)).unwrap(), fs::read(e.old().join(task)).unwrap(), "칸이 같으니 할 일도 그대로");
    assert!(!e.now().exists());
}

/// 허브 보드 파일이 없어도 할 일이 있으면 기본 칸을 남긴다(그 할 일의 칸이 사라지지 않게)
#[test]
fn edge_default_columns_stay_when_the_hub_has_tasks_but_no_board() {
    let e = env();
    make_drawbom(&e);
    put(&e.now(), "data/todo/tasks/h1.json", r#"{"id": "h1", "column": "hold"}"#);
    run(&e, &no_backup, &write_file).unwrap();
    let b = json_of(&e.now().join(BOARD));
    assert_eq!(ids(&b["columns"]), ["todo", "doing", "hold", "cY", "done"]);
    assert!(board::board_problems(&b).is_empty());
}

/// 새로 들어온 할 일은 DrawBOM 에서 끝났으면 끝난 일, 아니면 안 끝난 일로 남는다(지운 것·모르는 칸·보드 파일이 없는 DrawBOM 도). 칸 말고는 그대로고 허브에 있던 할 일은 안 건드린다
#[test]
fn regression_imported_tasks_keep_their_done_state() {
    let hub_board = r#"{"schema": 1, "week_start": "mon", "columns": [{"id": "c9", "name": "완료", "done": true}, {"id": "done", "name": "할 일", "done": false}, {"id": "c8", "name": "진행", "done": false}]}"#;
    let drawbom_board = r#"{"schema": 1, "week_start": "mon", "columns": [{"id": "c9", "name": "할 일", "done": false}, {"id": "c8", "name": "진행", "done": false}, {"id": "c7", "name": "끝", "done": true}]}"#;
    // (DrawBOM 보드, 할 일의 칸 → 합친 뒤 칸)
    let cases = [
        (Some(drawbom_board), vec![("c7", "c9"), ("c9", "done"), ("c8", "c8"), ("모르는 칸", "done")]),
        (None, vec![("done", "c9"), ("todo", "done")]), // 기본 보드를 쓰던 DrawBOM
    ];
    for (theirs, moves) in cases {
        let e = env();
        put(&e.now(), BOARD, hub_board);
        let mine = r#"{"id": "h", "title": "허브", "column": "c9", "order": 1}"#;
        put(&e.now(), "data/todo/tasks/h.json", mine);
        put(&e.old(), "data/todo/tasks/h.json", r#"{"id": "h", "title": "DrawBOM", "column": "c8", "order": 1}"#);
        if let Some(b) = theirs {
            put(&e.old(), BOARD, b);
        }
        let task = |i: usize, column: &str| json!({"id": format!("t{i}"), "title": "일", "column": column, "order": 2.5, "deleted": i == 0, "모르는 키": [1]});
        for (i, (from, _)) in moves.iter().enumerate() {
            put(&e.old(), &format!("data/todo/tasks/t{i}.json"), &task(i, from).to_string());
        }
        run(&e, &no_backup, &write_file).unwrap();
        for (i, (from, to)) in moves.iter().enumerate() {
            assert_eq!(json_of(&e.now().join(format!("data/todo/tasks/t{i}.json"))), task(i, to), "{from}");
        }
        assert_eq!(fs::read_to_string(e.now().join("data/todo/tasks/h.json")).unwrap(), mine);
        assert_eq!(ids(&json_of(&e.now().join(BOARD))["columns"]), ["c9", "done", "c8"], "DrawBOM 완료칸은 더하지 않는다");
    }
}

/// 설정: 허브의 빈 칸과 기본값 그대로인 칸은 채우고 바꾼 값(false·0 도)은 그대로다. 창·시계·글자 크기와 이 PC 전용 키는 들이지 않고, 직접 만든 목록은 허브 것이 비었을 때만 들인다
#[test]
fn regression_blank_settings_are_filled_and_screen_settings_stay_out() {
    let theirs = json!({"schema": 1,
        "drawing_index": {"target_root": "D:/가짜", "target_roots": ["D:/가짜"], "max_results": 5, "auto_index": true, "exclude_keywords": ["가"], "last_path": "D:/옛", "recent_queries": ["옛"]},
        "drawing_path#2": {"last_distribute": "D:/옛", "copy_dir": "도면"},
        "classify": {"class_map": {"가": "나"}, "class_col": "B"},
        "ui": {"font_scale": 1.5, "width": 900, "theme": {"preset": "cad"}, "layout_presets": [{"name": "옛"}], "theme_presets": [{"name": "옛 색"}]},
        "ui_window": {"todo": {"width": 900}}, "todo": {"clock_scale": 2, "가짜 칸": "값"},
        "clock": {"style": {"scale": 2}, "desktop": {"on": true}, "breaks": [{"id": "b1"}]}});
    let mine = json!({"schema": 1,
        "drawing_index": {"target_root": "", "target_roots": [], "max_results": 0, "auto_index": false, "exclude_keywords": ["폐기"], "recent_queries": []},
        "classify": {"class_map": {}, "class_col": null},
        "ui": {"tab": "todo", "layout_presets": [{"name": "내 것"}], "theme_presets": []}});
    let want = json!({"schema": 1,
        "drawing_index": {"target_root": "D:/가짜", "target_roots": ["D:/가짜"], "max_results": 0, "auto_index": false, "exclude_keywords": ["가"], "recent_queries": []},
        "drawing_path#2": {"copy_dir": "도면"},
        "classify": {"class_map": {"가": "나"}, "class_col": "B"},
        "ui": {"tab": "todo", "layout_presets": [{"name": "내 것"}], "theme_presets": [{"name": "옛 색"}]},
        "todo": {"가짜 칸": "값"},
        "clock": {"breaks": [{"id": "b1"}]}});
    assert_eq!(merge_settings(&mine, &theirs), want);
    assert_eq!(merge_settings(&want, &theirs), want, "두 번째는 바뀌는 것이 없다");
    assert_eq!(merge_settings(&json!({}), &json!({"ui": {"width": 900}, "clock": 5})), json!({}));
}

/// 깨진 파일: DrawBOM 쪽은 빼고 알리고, 허브 쪽이면 아무것도 바꾸지 않는다 · DrawBOM 이 없으면 예약하지 않는다
#[test]
fn edge_broken_files_and_a_missing_source() {
    let e = env();
    assert!(request().is_err() && state()["available"] == false);
    make_drawbom(&e);
    make_hub(&e.now());
    put(&e.old(), BOARD, "깨짐");
    let text = run(&e, &no_backup, &write_file).unwrap();
    assert!(text.ends_with(&format!("읽지 못해 뺀 DrawBOM 파일: {BOARD}")), "{text}");
    put(&e.now(), SETTINGS, "깨짐");
    put(&e.old(), "data/todo/tasks/d2.json", "{}");
    request().unwrap();
    let before = hub(&e);
    assert_eq!(run_if_requested().unwrap().unwrap().level, "warn");
    assert!(hub(&e) == before && state()["requested"] == false);
}

/// 읽을 수 없는 자리(자기를 가리키는 링크)
fn unreadable(at: &Path) {
    let at = &at.components().collect::<PathBuf>(); // mklink 는 '/' 를 옵션으로 읽는다
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(at, at).unwrap();
    #[cfg(windows)]
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).args([at, at]).output().unwrap().status.success());
}

/// 허브 파일이 있는지 알 수 없으면(접근 오류·자리가 안 보임) "없음"으로 보지 않고, 아무것도 바꾸지 않고 멈춘다
#[test]
fn regression_an_unreadable_hub_file_is_not_taken_as_missing() {
    let e = env();
    make_drawbom(&e);
    make_hub(&e.now());
    unreadable(&e.now().join("data/todo/tasks/d1.json"));
    let before = hub(&e);
    let why = run(&e, &|| panic!("백업 전에 멈춘다"), &|_, _| panic!("쓰면 안 된다")).unwrap_err();
    assert!(why.contains("d1.json"), "{why}");
    assert!(hub(&e) == before);
    assert!(absent(&e.now().join("끊긴 자리"), Path::new("a.json")).is_err());
}

/// 합치는 사이 허브에 생긴 파일은 덮지 않고, 실패해 되돌릴 때 DrawBOM 것과 내용이 같아도 지우지 않는다
#[test]
fn regression_a_file_that_appears_meanwhile_is_kept() {
    let e = env();
    make_drawbom(&e);
    make_hub(&e.now());
    let (task, memo) = ("data/todo/tasks/d1.json", "data/todo/todo_notes/n1.json");
    let same = fs::read_to_string(e.old().join(task)).unwrap();
    let appear = || {
        put(&e.now(), task, &same);
        put(&e.now(), memo, "허브가 방금 쓴 메모");
        no_backup()
    };
    let kept = || fs::read_to_string(e.now().join(task)).unwrap() == same && fs::read_to_string(e.now().join(memo)).unwrap() == "허브가 방금 쓴 메모";
    assert!(run(&e, &appear, &|_, _| Err(io::Error::other("끊김"))).is_err());
    recover(&e.now()).unwrap();
    assert!(kept());
    for rel in [task, memo] {
        fs::remove_file(e.now().join(rel)).unwrap();
    }
    run(&e, &appear, &write_file).unwrap();
    assert!(kept() && e.now().join("data/todo/schedule/s1.json").is_file());
}

/// DrawBOM 이 정한 저장 위치에 닿지 않으면 기본 자리의 옛 사본을 가져오지 않고 예약을 남긴다 — 닿으면 그때 가져온다
#[test]
fn regression_an_unreachable_drawbom_location_waits() {
    let e = env();
    make_drawbom(&e);
    let shared = e.now().with_file_name("공유 자료");
    let point = |to: &Path| put(&e.old(), paths::LOCATION_FILE, &json!({"user_root": to}).to_string());
    point(&e.old()); // 기본 자리 자신을 가리키면 정상
    assert_eq!((state()["available"].clone(), state()["away"].clone()), (json!(true), json!(false)));
    request().unwrap();
    point(&shared);
    assert_eq!((state()["available"].clone(), state()["away"].clone()), (json!(false), json!(true)));
    let n = run_if_requested().unwrap().unwrap();
    assert!(n.level == "warn" && n.text.contains("미뤘습니다"), "{}", n.text);
    assert!(!e.now().join("data").exists() && state()["requested"] == true);
    assert_eq!(request(), Err(AWAY.into()));
    put(&shared, "data/todo/tasks/새것.json", "{}");
    assert_eq!(run_if_requested().unwrap().unwrap().level, "ok");
    assert!(e.now().join("data/todo/tasks/새것.json").is_file() && !e.now().join("data/todo/tasks/d1.json").exists());
}

/// 예약할 때와 허브 자리가 다르면(볼트가 안 붙음) 합치지 않고 예약을 남긴다. 다시 누르면 지금 자리로 예약된다
#[test]
fn regression_a_different_hub_place_waits_until_asked_again() {
    let mut e = env();
    make_drawbom(&e);
    let vault = e.now().with_file_name("볼트");
    e.g.set(paths::ENV_USER_DIR, Some(vault.to_str().unwrap()));
    request().unwrap();
    assert_eq!(state()["moved"], false);
    e.g.set(paths::ENV_USER_DIR, None);
    assert_eq!(run_if_requested().unwrap().unwrap().level, "warn");
    assert!(!e.now().join("data").exists());
    assert_eq!((state()["requested"].clone(), state()["moved"].clone()), (json!(true), json!(true)));
    request().unwrap();
    assert_eq!(state()["moved"], false);
    assert_eq!(run_if_requested().unwrap().unwrap().level, "ok");
    assert!(e.now().join("data/todo/tasks/d1.json").is_file() && !vault.join("data").exists());
}

/// 허브에 프로젝트 목록이 없어도 DrawBOM 의 틀린 줄은 빼서 목록이 읽힌다
#[test]
fn edge_bad_project_rows_are_dropped_when_the_hub_has_no_list() {
    let e = env();
    make_drawbom(&e);
    run(&e, &no_backup, &write_file).unwrap();
    assert_eq!(notes::Store::new(e.now().join("data/todo")).load_projects().unwrap().len(), 1);
}

/// 기본값이 모두 적힌 실제 모양의 허브 설정: 기본값 그대로인 칸은 DrawBOM 값이 되고, 바꾼 칸과 DrawBOM 에 없는 칸은 그대로다
#[test]
fn golden_hub_settings_still_at_their_defaults_take_drawbom_values() {
    let mut mine = settings::defaults();
    mine["drawing_path"]["source_col"] = json!("G");
    mine["drawing_index"]["max_results_view"] = json!(50);
    mine["drawing_path#2"] = mine["drawing_path"].clone();
    let theirs = json!({"schema": 1,
        "drawing_path": {"source_col": "B", "write_col": "C", "dirs": ["D:/가짜"], "recursive": false, "subst": [], "copy_dir": null},
        "drawing_path#2": {"source_col": "B", "write_col": "D"},
        "drawing_index": {"max_results_view": 9, "exclude_keywords": [], "stale_days": 3},
        "todo": {"page": "calendar", "hide_done": true}});
    let mut want = mine.clone();
    want["drawing_path"]["write_col"] = json!("C");
    want["drawing_path"]["dirs"] = json!(["D:/가짜"]);
    want["drawing_path"]["recursive"] = json!(false);
    want["drawing_path"]["subst"] = json!([]);
    want["drawing_path#2"]["write_col"] = json!("D");
    want["drawing_index"]["exclude_keywords"] = json!([]);
    want["drawing_index"]["stale_days"] = json!(3);
    want["todo"] = json!({"page": "calendar", "hide_done": true});
    assert_eq!(merge_settings(&mine, &theirs), want);
    assert_eq!(merge_settings(&want, &theirs), want, "두 번째는 바뀌는 것이 없다");
}

/// 도면 검색 대상 폴더 두 칸은 한 묶음이다 — 허브가 하나라도 정했으면 둘 다 허브 값, 둘 다 비었으면 둘 다 DrawBOM 값
#[test]
fn regression_target_folders_are_filled_together() {
    let theirs = json!({"drawing_index": {"target_root": "D:/옛", "target_roots": ["D:/옛", "D:/옛2"]}});
    for (root, roots, kept) in [("D:/내 것", json!([]), true), ("", json!(["D:/내 것"]), true), ("", json!([]), false)] {
        let mine = json!({"drawing_index": {"target_root": root, "target_roots": roots}});
        let want = if kept { &mine } else { &theirs };
        assert_eq!(merge_settings(&mine, &theirs)["drawing_index"], want["drawing_index"], "{mine}");
    }
}

/// 허브 완료칸이 맨 앞이면 더하는 칸은 그 뒤로 간다 — 첫 칸이 바뀌지 않는다
#[test]
fn edge_columns_go_after_a_leading_done_column() {
    let board = |cols: &[(&str, bool)]| json!({"schema": 1, "week_start": "mon", "columns": cols.iter().map(|(id, done)| json!({"id": id, "name": id, "done": done})).collect::<Vec<_>>()});
    let theirs = board(&[("c1", false), ("c2", false), ("c3", true)]);
    assert_eq!(ids(&merge_board(&board(&[("c9", true), ("c8", false)]), &theirs)["columns"]), ["c9", "c1", "c2", "c8"]);
    assert_eq!(ids(&merge_board(&board(&[("c8", false), ("c9", true)]), &theirs)["columns"]), ["c8", "c1", "c2", "c9"]);
}

/// 저장 위치 폴더가 다른 사용자의 것이면 기다리지 않고 DrawBOM 이 쓰는 기본 자리를 가져온다
#[test]
fn regression_another_users_location_imports_the_default_place() {
    let mut e = env();
    make_drawbom(&e);
    let shared = e.now().with_file_name("공유 자료");
    put(&shared, "data/todo/tasks/x1.json", r#"{"id": "x1", "title": "남의 일"}"#);
    e.g.set("USERNAME", Some("다른사용자"));
    crate::owner::claim(&shared).unwrap();
    e.g.set("USERNAME", Some("가짜사용자"));
    put(&e.old(), paths::LOCATION_FILE, &json!({"user_root": &shared}).to_string());
    assert_eq!((state()["available"].clone(), state()["away"].clone()), (json!(true), json!(false)));
    request().unwrap();
    assert_eq!(run_if_requested().unwrap().unwrap().level, "ok");
    assert!(e.now().join("data/todo/tasks/d1.json").is_file() && !e.now().join("data/todo/tasks/x1.json").exists());
}
