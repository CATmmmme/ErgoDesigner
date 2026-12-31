//! 선정기 팩 앱 시험(창 없음, 팩 설계 6절 통합 줄): 시험 키로 서명한 wasm 팩 `MINI`(pad-sel 시험 자료, 만드는 법 `scripts/make_test_packs.py mini`)를
//! 대화상자 뺀 `PackHost::import_pack_file` 로 가져와 팩 도구 계산이 complete 가 되고, 팩이 없을 때는 문서가 멈추지 않고 열리고,
//! 지우면 다시 unsupported 가 됨을 본다. 팩의 계산은 wasm 이 한다(M8-S9 — 가짜 파이썬 보조·tauri-cli 는 시험에 쓰지 않는다).
use pad_app::{BOOKS_LINE, CODE_RUNS_LINE, Docs, PackHost, PackImport, SELF_USE_LINE, Shared};
use pad_sel::pack::{Consent, PackStore};
use serde_json::Value;
use std::{
    error::Error as StdError,
    fs,
    path::{Path, PathBuf},
};

type TestResult = Result<(), Box<dyn StdError>>;

/// 팩 하나를 쓰는 문서: 영역 R 이 도구 mini(팩 도구)를 부르고 하류 `y` 가 그 결과를 쓴다.
const FILE: &str = r#"{"id":"d1","meta":{"title":"팩 시험","format_version":{"major":1,"minor":0},"units_system":"SI"},
 "sections":[{"id":"s1","kind":"flow","regions":[
  {"id":"R","type":"selector","calc_on":true,"tool_id":"mini","inputs":{"x":"3 mm"}},
  {"id":"y","type":"math","calc_on":true,"source":"y := R.twice + 1 mm"}],"children":[]}]}
"#;

/// 시험마다 새 임시 폴더. `make_packs.py` 가 저장소 안 출력·키를 거절하므로 OS 임시 폴더에 둔다(끝나면 지움).
struct Work(PathBuf);
impl Work {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pad-app-packs-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        Self(dir)
    }
}
impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Fixture {
    host: PackHost,
    docs: Shared,
    odpack: PathBuf,
    sheet: PathBuf,
    _work: Work,
}

/// 시험 팩 `MINI`(시험 키 서명) 사본 + 팩 폴더(비어 있음) + 팩 없는 문서 상태.
fn fixture(name: &str) -> Result<Fixture, Box<dyn StdError>> {
    let work = Work::new(name);
    fs::create_dir_all(&work.0)?;
    let odpack = work.0.join("MINI-s1.odpack");
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../pad-sel/tests/fixtures/packs/MINI-s1.odpack"), &odpack)?;
    // 우리 키 목록을 비워 시험 키가 '개인 키'(처음 보는 서명자)로 보이게 한다 — note-0365 믿음 확인 경로.
    let host = PackHost::new(PackStore::with_keys(&work.0.join("packs"), &[]));
    let docs = Shared::default();
    docs.lock().map_err(|e| e.to_string())?.set_selector(host.engine())?;
    let sheet = work.0.join("a.odpad");
    let (doc, _) = pad_file::from_str(FILE)?;
    pad_file::write(&sheet, &doc)?;
    Ok(Fixture { host, docs, odpack, sheet, _work: work })
}

fn open(f: &Fixture) -> Result<Value, Box<dyn StdError>> {
    let mut docs = f.docs.lock().map_err(|e| e.to_string())?;
    Ok(docs.open(&f.sheet)?)
}

fn summary(f: &Fixture, id: &str) -> Result<Value, Box<dyn StdError>> {
    Ok(f.docs.lock().map_err(|e| e.to_string())?.summary_of(id)?)
}

fn validity(s: &Value) -> &str {
    s["results"]["R"]["selector"]["validity"].as_str().unwrap_or_default()
}

#[test]
fn p3_real_odpack_import_calculates_complete_and_remove_returns_to_unsupported() -> TestResult {
    let f = fixture("flow")?;

    // (2) 팩이 없을 때: 문서는 멈추지 않고 열리고, 영역은 unsupported. 엔진 없는 목록은 설치된 팩에서만 도구를 아므로 팩 이름 대신 도구 이름이 나온다.
    let opened = open(&f)?;
    let id = opened["id"].as_str().ok_or("문서 id 없음")?.to_owned();
    assert_eq!(validity(&opened), "unsupported", "{opened}");
    let text = opened["results"]["R"]["text"].as_str().unwrap_or_default();
    assert!(text.contains("mini") && text.contains("팩을 가져오세요"), "{text}");
    assert!(f.host.list()?.as_array().is_some_and(Vec::is_empty), "팩 폴더가 비어 있음");
    assert!(f.host.summary()["pack_of"].get("mini").is_none(), "팩이 없으면 도구의 팩도 모른다");

    // (1) 가져오기: 처음 보는 개인 키라 풀기 전에 믿음 확인이 먼저 — 확인 문구 두 줄(note-0365)이 거기에 있다.
    let PackImport::Ask { text, consent } = f.host.import_pack_file(&f.docs, &f.odpack, Consent::default())? else {
        return Err("개인 키 첫 팩은 믿음 확인에서 멈춰야 함".into());
    };
    assert!(text.contains(SELF_USE_LINE) && text.contains(CODE_RUNS_LINE) && text.contains("믿고"), "{text}");
    assert!(f.host.list()?.as_array().is_some_and(Vec::is_empty), "허락 전에는 아무것도 설치되지 않음");
    let PackImport::Installed(done) = f.host.import_pack_file(&f.docs, &f.odpack, consent)? else {
        return Err("허락 뒤에는 설치되어야 함".into());
    };
    assert_eq!((done["name"].as_str(), done["replaced"].as_bool()), (Some("MINI"), Some(false)), "{done}");

    // 열려 있던 문서는 새 엔진으로 다시 계산돼 complete, 팩의 wasm 이 낸 값(2 × 3 mm = 6 mm)이 하류까지 간다.
    let after = summary(&f, &id)?;
    assert_eq!(validity(&after), "complete", "{after}");
    assert_eq!(after["results"]["R"]["selector"]["verdict"], "pass", "{after}");
    assert_eq!(after["results"]["y"]["text"], "0.007 (SI 단위)", "하류 y = 2×3 mm + 1 mm = 7 mm = 0.007 m: {after}");
    let tools = f.docs.lock().map_err(|e| e.to_string())?.selector_tools();
    assert!(tools.as_array().is_some_and(|l| l.iter().any(|t| t["id"] == "mini")), "도구 목록에 팩 도구: {tools}");
    let listed = f.host.list()?;
    assert_eq!((listed[0]["name"].as_str(), listed[0]["state"].as_str()), (Some("MINI"), Some("정상")), "{listed}");
    assert!(listed[0]["signer"].as_str().is_some_and(|s| s.starts_with("개인 ")), "{listed}");
    assert_eq!(f.host.summary()["installed"][0], "MINI");
    assert_eq!(f.host.summary()["pack_of"]["mini"], "MINI");

    // 같은 팩을 또 가져오면 바뀐 것 없이 '이미 있는 판'. 믿음은 한 번이면 되고 다시 묻지 않는다.
    let PackImport::Notice(notice) = f.host.import_pack_file(&f.docs, &f.odpack, Consent::default())? else {
        return Err("같은 판은 알림만".into());
    };
    assert!(notice.contains("이미 있는 판"), "{notice}");

    // (3) 지운 뒤: 다시 unsupported, 같은 문서가 멈추지 않는다.
    f.host.remove(&f.docs, "MINI")?;
    let gone = summary(&f, &id)?;
    assert_eq!(validity(&gone), "unsupported", "{gone}");
    assert!(f.host.list()?.as_array().is_some_and(Vec::is_empty));
    assert!(f.host.remove(&f.docs, "MINI").is_err(), "없는 팩 지우기는 오류");
    Ok(())
}

#[test]
fn p3_pack_pin_includes_serial_so_old_pins_are_stale() -> TestResult {
    let f = fixture("pin")?;
    let consent = match f.host.import_pack_file(&f.docs, &f.odpack, Consent::default())? {
        PackImport::Ask { consent, .. } => consent,
        other => return Err(format!("{other:?}").into()),
    };
    f.host.import_pack_file(&f.docs, &f.odpack, consent)?;
    // 핀 값은 엔진이 도구에 붙인 것을 그대로 적는다 — 판은 `<팩 판>#<일련>+wasm:<팩>:<wasm 지문>`(M8: 계산하는 코드가 wasm 이라 지문이 들어간다).
    let engine = f.host.engine();
    let current = engine.tool_version("mini");
    let catalog = engine.tool("mini").and_then(|t| t.catalog_sha256).ok_or("팩 도구의 카탈로그 지문 없음")?;
    assert!(current.starts_with("v-mini-1#1+wasm:MINI:"), "{current}");
    // 판만 적은 옛 꼴·`<판>#<serial>`(wasm 지문 없음 — 파이썬 엔진 때 핀)·다른 serial 은 낡음, 지금 판은 complete. 데이터(입력)는 그대로 돌려진다.
    for (n, (pin, want)) in [("v-mini-1", "stale"), ("v-mini-1#1", "stale"), (current.as_str(), "complete"), ("v-mini-1#2", "stale")].into_iter().enumerate() {
        let text = FILE
            .replace(r#""id":"d1""#, &format!(r#""id":"pin-{n}""#))
            .replace(r#""tool_id":"mini","#, &format!(r#""tool_id":"mini","pins":{{"selector_version":"{pin}","catalog_sha256":"{catalog}"}},"#));
        let sheet = f._work.0.join(format!("pin-{n}.odpad"));
        pad_file::write(&sheet, &pad_file::from_str(&text)?.0)?;
        let opened = f.docs.lock().map_err(|e| e.to_string())?.open(&sheet)?;
        assert_eq!(validity(&opened), want, "핀 {pin}: {opened}");
    }
    Ok(())
}

#[test]
fn p3_install_and_remove_wait_for_the_document_lock() -> TestResult {
    let f = fixture("lock")?;
    let consent = match f.host.import_pack_file(&f.docs, &f.odpack, Consent::default())? {
        PackImport::Ask { consent, .. } => consent,
        other => return Err(format!("{other:?}").into()),
    };
    // 문서 잠금을 쥔 동안(= 계산이 도는 동안) 설치·지우기는 시작도 못 한다 — 옛 엔진 메타로 새 팩 코드를 부르는 틈이 없다.
    std::thread::scope(|s| -> TestResult {
        let guard = f.docs.lock().map_err(|e| e.to_string())?;
        let install = s.spawn(|| f.host.import_pack_file(&f.docs, &f.odpack, consent));
        std::thread::sleep(std::time::Duration::from_millis(1500));
        assert!(f.host.list()?.as_array().is_some_and(Vec::is_empty), "잠금 동안 설치가 시작되면 안 됨");
        drop(guard);
        assert!(matches!(install.join().map_err(|_| "설치 스레드 패닉")??, PackImport::Installed(_)));
        let guard = f.docs.lock().map_err(|e| e.to_string())?;
        let remove = s.spawn(|| f.host.remove(&f.docs, "MINI"));
        std::thread::sleep(std::time::Duration::from_millis(500));
        assert_eq!(f.host.list()?.as_array().map(Vec::len), Some(1), "잠금 동안 지우기가 시작되면 안 됨");
        drop(guard);
        remove.join().map_err(|_| "지우기 스레드 패닉")??;
        Ok(())
    })?;
    assert!(f.host.list()?.as_array().is_some_and(Vec::is_empty));
    Ok(())
}

#[test]
fn p3_broken_pack_list_hides_absolute_paths() -> TestResult {
    let f = fixture("path")?;
    let consent = match f.host.import_pack_file(&f.docs, &f.odpack, Consent::default())? {
        PackImport::Ask { consent, .. } => consent,
        other => return Err(format!("{other:?}").into()),
    };
    f.host.import_pack_file(&f.docs, &f.odpack, consent)?;
    fs::remove_file(f._work.0.join("packs").join("MINI").join("pack.json"))?;
    let listed = f.host.list()?;
    let state = listed[0]["state"].as_str().unwrap_or_default();
    assert!(state.starts_with("손상"), "{listed}");
    assert!(!listed.to_string().contains("pad-app-packs") && !state.contains(['\\', '/']), "경로가 웹으로 나감: {listed}");
    assert_eq!(listed[0]["name"], "MINI");
    Ok(())
}

#[test]
fn p3_declined_trust_installs_nothing_and_tampered_pack_is_refused() -> TestResult {
    let f = fixture("refuse")?;
    // 허락하지 않으면(확인을 `Consent::default()` 로 되풀이) 아무것도 설치되지 않는다.
    for _ in 0..2 {
        assert!(matches!(f.host.import_pack_file(&f.docs, &f.odpack, Consent::default())?, PackImport::Ask { .. }));
    }
    assert!(f.host.list()?.as_array().is_some_and(Vec::is_empty));
    // 1바이트 바꾼 팩은 서명(pack.json)이 아니라 몸통이 어긋나므로 풀기에서 거절되고 팩 폴더에 임시 폴더가 남지 않는다.
    let mut bytes = fs::read(&f.odpack)?;
    let last = bytes.len() / 2;
    bytes[last] ^= 0xFF;
    let bad = f.odpack.with_file_name("bad.odpack");
    fs::write(&bad, bytes)?;
    let consent = match f.host.import_pack_file(&f.docs, &f.odpack, Consent::default())? {
        PackImport::Ask { consent, .. } => consent,
        other => return Err(format!("{other:?}").into()),
    };
    assert!(f.host.import_pack_file(&f.docs, &bad, consent).is_err(), "변조 팩 거절");
    assert!(f.host.list()?.as_array().is_some_and(Vec::is_empty));
    let leftovers = fs::read_dir(f._work.0.join("packs")).map(|d| d.flatten().count()).unwrap_or(0);
    assert_eq!(leftovers, 0, "임시 폴더가 남지 않음");
    Ok(())
}

/// 팩 없이 안내 표에 든 도구(`ballscrew` = THK 팩)와 표가 모르는 도구를 쓴 문서.
const TABLE_FILE: &str = r#"{"id":"d2","meta":{"title":"팩 없는 도구","format_version":{"major":1,"minor":0},"units_system":"SI"},
 "sections":[{"id":"s1","kind":"flow","regions":[
  {"id":"A","type":"selector","calc_on":true,"tool_id":"ballscrew","inputs":{}},
  {"id":"B","type":"selector","calc_on":true,"tool_id":"ballscrew","inputs":{}},
  {"id":"C","type":"selector","calc_on":true,"tool_id":"no_such_tool","inputs":{}}],"children":[]}]}
"#;

#[test]
fn regression_without_packs_the_open_warning_says_a_retired_tool_is_retired_and_offers_no_pack() -> TestResult {
    let f = fixture("table")?;
    let (doc, _) = pad_file::from_str(TABLE_FILE)?;
    pad_file::write(&f.sheet, &doc)?;
    let opened = open(&f)?;
    let warnings: Vec<&str> = opened["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    assert!(warnings.iter().any(|w| w.contains("영역 2개는 걷은 옛 도구라") && !w.contains("팩 가져오기") && !w.contains("THK")), "걷은 도구는 팩을 권하지 않는다: {warnings:?}");
    assert!(warnings.iter().any(|w| w.contains("영역 1개는 계산 항목 'no_such_tool' 의 팩이")), "표가 모르는 계산 항목은 그 이름: {warnings:?}");
    assert_eq!(opened["results"]["A"]["selector"]["validity"], "unsupported", "{opened}");
    let text = opened["results"]["A"]["text"].as_str().unwrap_or_default();
    assert!(text.contains("걷은 옛 도구라 새로 계산할 수 없습니다") && text.contains("저장한 입력") && !text.contains("가져오세요"), "{text}");
    // 화면 안내 요약: 지금 내놓는 팩의 도구만 안 가져왔어도 팩 이름이 나온다. 도구 목록(고를 수 있는 것)에는 없다.
    let summary = f.host.summary();
    assert_eq!(summary["pack_of"]["lm_calc"], "LMCALC", "{summary}");
    assert!(summary["pack_of"].get("ballscrew").is_none(), "{summary}");
    assert!(summary["pack_of"].get("no_such_tool").is_none() && summary["installed"].as_array().is_some_and(Vec::is_empty), "{summary}");
    let tools = f.docs.lock().map_err(|e| e.to_string())?.selector_tools();
    assert!(tools.as_array().is_some_and(Vec::is_empty), "팩이 없으면 고를 수 있는 도구는 없다: {tools}");
    // pack.json 이 깨진 팩 폴더: 걷은 도구는 그 도구의 옛 팩 폴더일 때만 그 탓이고, 모르는 도구만 다시 가져오라고 한다.
    for (folder, retired, preview_says) in [("THK", "영역 2개는 깔린 THK 팩을 쓸 수 없어", "깔린 THK 팩"), ("backup", "영역 2개는 걷은 옛 도구라", "걷은 옛 도구")] {
        let broken = f._work.0.join("packs").join(folder);
        fs::create_dir_all(&broken)?;
        fs::write(broken.join("pack.json"), "{ 깨짐")?;
        let mut docs = Docs::default();
        docs.set_selector(PackHost::new(PackStore::with_keys(&f._work.0.join("packs"), &[])).engine())?;
        let opened = docs.open(&f.sheet)?;
        let warnings: Vec<&str> = opened["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        assert!(warnings.iter().any(|w| w.contains(retired) && !w.contains("가져오")), "{folder}: {warnings:?}");
        let unknown = format!("영역 1개는 읽지 못한 팩(폴더 {folder})");
        assert!(warnings.iter().any(|w| w.contains(&unknown) && w.contains("다시 가져오")), "{folder}: {warnings:?}");
        let preview = docs.preview_job("ballscrew", &serde_json::json!({})).err().unwrap_or_default();
        assert!(preview.starts_with("계산 항목 'ballscrew'") && preview.contains(preview_says) && !preview.contains("가져오"), "{preview}");
        fs::remove_dir_all(&broken)?;
    }
    // 다른 팩(MINI)을 넣어도 표의 안내는 그대로(표 줄은 그 팩을 읽을 때만 버려진다).
    let PackImport::Ask { consent, .. } = f.host.import_pack_file(&f.docs, &f.odpack, Consent::default())? else { return Err("믿음 확인에서 멈춰야 함".into()) };
    f.host.import_pack_file(&f.docs, &f.odpack, consent)?;
    assert_eq!(f.host.summary()["pack_of"]["lm_calc"], "LMCALC");
    assert_eq!(f.host.summary()["pack_of"]["mini"], "MINI");
    Ok(())
}

/// R0716 ①-B: 새 팩 `MINIR` 이 옛 팩 `MINI` 를 대신한다 — 한 번 묻고(확인 문구 한 줄), 허락하면 옛 팩 폴더가 없어지며, 열려 있던 문서는 다시 계산돼 값이 그대로다.
#[test]
fn replacing_pack_asks_once_and_the_open_document_recalculates_to_the_same_value() -> TestResult {
    let f = fixture("replace")?;
    let PackImport::Ask { consent, .. } = f.host.import_pack_file(&f.docs, &f.odpack, Consent::default())? else { return Err("믿음 확인에서 멈춰야 함".into()) };
    f.host.import_pack_file(&f.docs, &f.odpack, consent)?;
    let id = open(&f)?["id"].as_str().ok_or("문서 id 없음")?.to_owned();
    let before = summary(&f, &id)?;
    assert_eq!(validity(&before), "complete", "{before}");

    let newer = f._work.0.join("MINIR-s1.odpack");
    fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("../pad-sel/tests/fixtures/packs/MINIR-s1.odpack"), &newer)?;
    // 같은 키가 이미 믿는 목록에 있으니 믿음은 묻지 않고, 대신하기만 한 번 묻는다.
    let PackImport::Ask { text, consent } = f.host.import_pack_file(&f.docs, &newer, Consent::default())? else { return Err("대신하기 확인에서 멈춰야 함".into()) };
    assert!(text.starts_with("이 팩이 MINI 팩을 대신합니다.") && !text.contains(CODE_RUNS_LINE), "{text}");
    assert_eq!(f.host.list()?.as_array().map(Vec::len), Some(1), "허락 전에는 옛 팩 하나뿐");
    let PackImport::Installed(done) = f.host.import_pack_file(&f.docs, &newer, consent)? else { return Err("허락 뒤에는 설치되어야 함".into()) };
    assert_eq!((done["name"].as_str(), done["superseded"][0].as_str()), (Some("MINIR"), Some("MINI")), "{done}");
    let listed = f.host.list()?;
    assert!(listed.as_array().is_some_and(|l| l.len() == 1) && listed[0]["name"] == "MINIR", "{listed}");
    assert_eq!(f.host.summary()["pack_of"]["mini"], "MINIR");

    let after = summary(&f, &id)?;
    assert_eq!(validity(&after), "complete", "{after}");
    assert_eq!(after["results"]["y"]["text"], before["results"]["y"]["text"], "대체 전후 값이 같다: {after}");
    // 옛 팩을 다시 넣으면 거절된다(가져오기 오류).
    let back = f.host.import_pack_file(&f.docs, &f.odpack, Consent::default());
    assert!(back.is_err_and(|e| e.contains("이미 대신")), "옛 팩 되돌려 넣기는 거절");
    Ok(())
}

/// 교재 팩 S2(설계서 1-4): 처음 보는 개인 키의 팩이 교재(`app/books/`)를 실으면 가져오기 확인 문구에 한 줄이 더해진다. 교재가 없는 팩에는 없다.
#[test]
fn personal_key_pack_with_books_gets_one_more_line_in_the_consent_text() -> TestResult {
    let f = fixture("books-line")?;
    let ask = |odpack: &Path| -> Result<String, Box<dyn StdError>> {
        match f.host.import_pack_file(&f.docs, odpack, Consent::default())? {
            PackImport::Ask { text, .. } => Ok(text),
            other => Err(format!("믿음 확인이어야 함: {other:?}").into()),
        }
    };
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../pad-sel/tests/fixtures/packs");
    let with_books = ask(&packs.join("BOOKT-s1.odpack"))?;
    assert!(with_books.contains(BOOKS_LINE) && with_books.contains(SELF_USE_LINE) && with_books.contains(CODE_RUNS_LINE), "{with_books}");
    let without = ask(&f.odpack)?; // MINI — 교재 없음
    assert!(!without.contains(BOOKS_LINE) && without.contains(CODE_RUNS_LINE), "{without}");
    assert!(f.host.list()?.as_array().is_some_and(Vec::is_empty), "확인만 했으니 설치된 것은 없다");
    Ok(())
}
