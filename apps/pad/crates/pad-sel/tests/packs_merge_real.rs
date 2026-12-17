//! 팩 합치기(R0716 ①-C·①-D) 진짜 팩 시험: 옛 팩이 깔린 폴더에 부품·설계북 팩을 넣으면 확인이 두 번 나오고 옛 폴더가 사라지며,
//! 옛 팩으로 계산하던 `.odpad` 표본이 대신한 뒤에도 같은 결과를 낸다. 환경 변수가 둘 다 있을 때만 돈다(없으면 건너뜀) — 제조사 값은 저장소에 없고 있는 자리에서 읽는다:
//!   PAD_PACKS_OLD_DIR   옛 팩(THK·NSK·MISUMI·BOOK·HANDBOOK) `.odpack` 다섯이 든 폴더
//!   PAD_PACKS_TEST_DIR  새 팩(PARTS·BOOK·CYL) `.odpack` 셋이 든 폴더(`tool_packs.rs` 와 같은 변수)
//!   PAD_PACKS_TEST_PUB  두 폴더의 팩을 서명한 공개 키 파일(없으면 시험 키)
//! 결과 값은 어디에도 찍지 않는다 — 같다·다르다와 영역 id 만 알린다(제조사 자료 값이 로그에 남지 않게).
#![cfg(feature = "wasm")]
mod common;
use common::real_pack_key_line;
use pad_core::{Engine, Environment, RegionBody, Section, SelectorEngine, Value};
use pad_parse::Name;
use pad_sel::bound::{known_tool_packs, pack_names};
use pad_sel::pack::{Consent, Hold, PackError, PackStore};
use pad_sel::packset::{PackEngine, PackSet};
use pad_units::UnitTable;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// 옛 팩과 새 팩이 든 폴더. 하나라도 없으면 None(건너뜀).
fn dirs() -> Option<(PathBuf, PathBuf)> {
    Some((std::env::var_os("PAD_PACKS_OLD_DIR")?.into(), std::env::var_os("PAD_PACKS_TEST_DIR")?.into()))
}

macro_rules! need_dirs {
    () => {
        match dirs() {
            Some(d) => d,
            None => {
                eprintln!("건너뜀: PAD_PACKS_OLD_DIR·PAD_PACKS_TEST_DIR(서명한 .odpack 폴더) 없음 — 팩 합치기 진짜 팩 시험");
                return Ok(());
            }
        }
    };
}

fn odpack(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let mut hits: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "odpack") && p.file_name().is_some_and(|f| f.to_string_lossy().starts_with(&format!("{name}-"))))
        .collect();
    hits.sort();
    match hits.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(format!("{} 에 {name}-*.odpack 가 하나여야 한다: {hits:?}", dir.display())),
    }
}

/// `real_pack_key_line`(= 이 시험에서 '우리 키')으로 서명한 팩만 받는 저장소. 같은 폴더를 다시 열면 '앱을 다시 켠' 것과 같다.
fn open(root: &Path) -> PackSet {
    PackSet::new(PackStore::with_keys(root, &[real_pack_key_line().as_str()]))
}

fn fresh_root(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pad-sel-packs-merge").join(name).join("packs");
    let _ = fs::remove_dir_all(&root);
    let _ = fs::create_dir_all(&root);
    root
}

/// 옛 팩 다섯을 모두 넣는다(서명한 쪽이 '우리 키'라 확인 없이 들어간다).
fn install_old(set: &PackSet, old: &Path) -> TestResult {
    for name in ["THK", "NSK", "MISUMI", "BOOK", "HANDBOOK"] {
        let done = set.install_pack(&odpack(old, name)?, Consent::default())?;
        assert!(done.is_ok(), "옛 {name} 팩이 확인 없이 들어가야 한다: {:?}", done.err());
    }
    Ok(())
}

/// 팩 폴더에 놓인 팩(숨김 임시 폴더 제외) 이름.
fn folders(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(root).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| !n.starts_with('.')).collect()).unwrap_or_default();
    v.sort();
    v
}

/// 팩 이름 → 도구 이름 모음(정상 팩만).
fn tools_by_pack(set: &PackSet) -> BTreeMap<String, BTreeSet<String>> {
    set.scan().iter().filter(|p| p.is_ok()).filter_map(|p| p.meta.as_ref()).map(|m| (m.name.clone(), m.tools.iter().cloned().collect())).collect()
}

/// 안내 표에서 이 시험이 넣지 않은 팩의 줄을 뺀 것.
fn table_without(packs: &[&str]) -> BTreeMap<String, String> {
    known_tool_packs().iter().filter(|(_, p)| !packs.contains(&p.as_str())).map(|(t, p)| (t.clone(), p.clone())).collect()
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

/// 새 팩 둘을 넣는다: 둘 다 처음엔 `NeedsReplace` 로 멈추고, 그 확인을 그대로 담아 다시 부르면 들어간다. 돌려주는 값 = (멈춘 횟수, 팩 이름 → (대신당한 폴더 이름들, 대신당한 도구 수)).
/// 팩 이름 → (대신당한 폴더 이름들, 대신당한 도구 수).
type Replaced = BTreeMap<String, (Vec<String>, usize)>;

fn install_new(set: &PackSet, new: &Path) -> Result<(usize, Replaced), Box<dyn std::error::Error>> {
    let (mut asked, mut seen) = (0, BTreeMap::new());
    for name in ["PARTS", "BOOK"] {
        let file = odpack(new, name)?;
        let Err(hold) = set.install_pack(&file, Consent::default())? else { return Err(format!("{name}: 확인 없이 들어갔다 — 대신하기 확인이 나와야 한다").into()) };
        let Hold::NeedsReplace { replaced, .. } = &hold else { return Err(format!("{name}: 대신하기 확인이 아니다: {hold:?}").into()) };
        asked += 1;
        let mut gone: Vec<String> = replaced.iter().map(|r| r.name.clone()).collect();
        gone.sort();
        seen.insert(name.to_owned(), (gone, replaced.iter().map(|r| r.tools).sum()));
        let consent = hold.consent().ok_or("확인에 담을 동의가 없다")?;
        let done = set.install_pack(&file, consent)?.map_err(|h| format!("{name}: 동의했는데 또 멈췄다: {h:?}"))?;
        assert_eq!(done.name, name);
    }
    Ok((asked, seen))
}

#[test]
fn golden_two_confirmations_replace_the_old_folders_and_keep_every_tool() -> TestResult {
    let (old, new) = need_dirs!();
    let root = fresh_root("replace");
    let set = open(&root);
    install_old(&set, &old)?;
    assert_eq!(folders(&root), ["BOOK", "HANDBOOK", "MISUMI", "NSK", "THK"]);
    let before = tools_by_pack(&set);
    let count = |m: &BTreeMap<String, BTreeSet<String>>, packs: &[&str]| packs.iter().map(|p| m.get(*p).map_or(0, BTreeSet::len)).sum::<usize>();
    assert_eq!((count(&before, &["THK", "NSK", "MISUMI"]), count(&before, &["BOOK", "HANDBOOK"])), (30, 8), "옛 팩의 도구 수");

    let (asked, seen) = install_new(&set, &new)?;
    assert_eq!(asked, 2, "확인은 부품·설계북 두 번");
    assert_eq!(seen["PARTS"], (names(&["MISUMI", "NSK", "THK"]), 30), "부품 팩이 대신하는 것");
    assert_eq!(seen["BOOK"], (names(&["HANDBOOK"]), 2), "설계북 팩이 대신하는 것(옛 BOOK 은 같은 이름이라 판을 올리는 것)");

    assert_eq!(folders(&root), ["BOOK", "PARTS"], "옛 폴더 THK·NSK·MISUMI·HANDBOOK 이 없어져야 한다");
    let after = tools_by_pack(&set);
    assert_eq!(after.keys().cloned().collect::<Vec<_>>(), ["BOOK", "PARTS"]);
    assert_eq!((count(&after, &["PARTS"]), count(&after, &["BOOK"])), (31, 9), "도구 수는 부품 31(옛 30 + 새 iko_lmguide)·설계북 9(옛 BOOK 6 + HANDBOOK 2 + 새 physbook 1, R0716 ②-A2)");
    let all = |m: &BTreeMap<String, BTreeSet<String>>| m.values().flatten().cloned().collect::<BTreeSet<_>>();
    let mut after_old_names = all(&after);
    assert!(after_old_names.remove("physbook"), "새 설계북 팩에는 옛 팩에 없던 physbook 이 든다");
    assert!(after_old_names.remove("iko_lmguide"), "새 부품 팩에는 옛 팩에 없던 iko_lmguide 가 든다");
    assert_eq!(all(&before), after_old_names, "대신한 뒤에도 옛 도구 이름이 하나도 빠지지 않았고, 늘어난 것은 physbook·iko_lmguide 뿐이다");
    assert_eq!(pack_names(&set.scan()), table_without(&["CYL", "MYSEL"]), "안내 표(tool_packs.json)가 지금 깔린 팩(CYL·MYSEL 은 안 넣었다)과 같다");

    // 거꾸로: 옛 THK 를 다시 넣으면 '이미 대신함' 으로 거절된다.
    assert!(matches!(set.install_pack(&odpack(&old, "THK")?, Consent::default()), Err(PackError::Replace(_))));
    assert_eq!(folders(&root), ["BOOK", "PARTS"]);

    // 앱을 다시 켜도(같은 폴더를 다시 열고 시작 정리) 그대로다.
    let again = open(&root);
    again.sweep_leftovers();
    assert_eq!(folders(&root), ["BOOK", "PARTS"]);
    assert_eq!(tools_by_pack(&again), after);
    Ok(())
}

// ---- ①-D: 옛 팩으로 계산하던 문서가 대신한 뒤에도 같은 결과 ----

/// 평가 환경: 입력 이름 없이 팩 엔진만 건다(`pad-cli` 의 `Env` 와 같다).
struct Env<'a>(&'a PackEngine);

impl Environment for Env<'_> {
    fn parallel_environment(&self) -> Option<&(dyn Environment + Sync)> {
        Some(self)
    }

    fn selector(&self) -> Option<&dyn SelectorEngine> {
        Some(self.0)
    }

    fn lookup(&self, _name: &Name) -> Option<Value> {
        None
    }
}

/// 저장소 안 표본: 지어낸 입력뿐인 `.odpad`. 차례로 기본 입력(`{}`) 셀렉터 둘·부품 THK 도구·설계북 교재와 편람 도구.
const DOCS: [&str; 3] = [
    "tests/fixtures/docs/merge_defaults.odpad",
    "tests/fixtures/docs/merge_thk.odpad",
    "tests/fixtures/docs/merge_book.odpad",
];

/// 새 선정기가 내용을 채워 글이 달라진 영역(표본, 영역 id) — 메커니즘북 결과 항목이 23 → 33개가 되고 항목 이름이 바뀌었다.
/// 겹치는 항목의 숫자는 집 서버에서 견줘 차이가 없었다(2026-12-16). 상태(`ok`)는 그대로 견준다.
const REWRITTEN: [(&str, &str); 1] = [("tests/fixtures/docs/merge_book.odpad", "mc")];

fn selector_regions(sections: &[Section], out: &mut Vec<(String, String)>) {
    for s in sections {
        for r in &s.regions {
            if let RegionBody::Selector(spec) = &r.body {
                out.push((r.id.clone(), spec.tool_id.clone()));
            }
        }
        selector_regions(&s.children, out);
    }
}

/// 문서 하나를 엔진으로 평가한 결과: 영역 id → 평가 전체(값·표시·대입 줄·도식 입력)의 글. 값은 로그에 찍지 않으려고 글로만 쥔다.
struct Opened {
    results: BTreeMap<String, String>,
    /// 셀렉터 영역(id, 도구 id, 상태 — 값을 줬으면 `ok`, 아니면 오류 코드·글이나 `unsupported`; 값은 담지 않는다).
    selectors: Vec<(String, String, String)>,
}

fn evaluate(rel: &str, engine: &PackEngine) -> Opened {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(rel);
    let (doc, _) = pad_file::read(&path).unwrap_or_else(|e| panic!("{rel}: 문서를 읽지 못했다: {e}"));
    let mut found = Vec::new();
    selector_regions(&doc.sections, &mut found);
    let (units, env) = (UnitTable::builtin(), Env(engine));
    let mut run = Engine::new(doc);
    run.recompute_all(&env, &units);
    let results = run.results().regions.iter().map(|(id, e)| (id.clone(), format!("{e:?}"))).collect();
    let status = |id: &str| match run.results().regions.get(id).map(|e| &e.value) {
        None => "결과 없음".to_owned(),
        Some(Value::Error { code, msg, .. }) => format!("오류 {code}: {msg}"),
        Some(Value::Record { fields, .. }) if matches!(fields.get("verdict"), Some(Value::Str(s)) if &**s == "unsupported") => "unsupported".to_owned(),
        Some(_) => "ok".to_owned(),
    };
    Opened { selectors: found.into_iter().map(|(id, tool)| { let st = status(&id); (id, tool, st) }).collect(), results }
}

/// 팩이 모두 번역될 때까지 기다린 엔진으로 표본을 전부 평가한다.
fn evaluate_all(set: &PackSet) -> BTreeMap<&'static str, Opened> {
    evaluate_all_of(set, &DOCS)
}

/// 같은 방식으로 고른 표본만 평가한다.
fn evaluate_all_of(set: &PackSet, docs: &[&'static str]) -> BTreeMap<&'static str, Opened> {
    let engine = set.engine();
    let packs = engine.packs().cloned().unwrap_or_else(|| panic!("팩 모음이 없다"));
    assert!(packs.wait_ready(Duration::from_secs(300)), "팩 시작 실패: {:?}", packs.failures());
    docs.iter().map(|rel| (*rel, evaluate(rel, &engine))).collect()
}

#[test]
fn golden_documents_open_with_the_same_results_before_and_after_the_replacement() -> TestResult {
    let (old, new) = need_dirs!();
    let root = fresh_root("documents");
    let set = open(&root);
    install_old(&set, &old)?;
    let before = evaluate_all(&set);

    let (asked, _) = install_new(&set, &new)?;
    assert_eq!(asked, 2);
    assert_eq!(folders(&root), ["BOOK", "PARTS"]);
    let after = evaluate_all(&set);

    // 표본이 모든 옛 팩(THK·NSK·MISUMI·BOOK·HANDBOOK)의 도구를 실제로 부르고, 옛 팩에서 값을 냈다 — 오류끼리 같아서 통과하는 일을 막는다.
    let used: BTreeSet<String> = before.values().flat_map(|o| o.selectors.iter().map(|(_, tool, _)| tool.clone())).collect();
    let owners: BTreeSet<&str> = used.iter().filter_map(|t| known_tool_packs().get(t).map(String::as_str)).collect();
    assert_eq!(owners, BTreeSet::from(["BOOK", "PARTS"]), "표본이 부르는 도구: {used:?}");
    let silent: Vec<String> = before.iter().flat_map(|(rel, o)| o.selectors.iter().filter(|s| s.2 != "ok").map(move |s| format!("{rel}:{}({}) {}", s.0, s.1, s.2))).collect();
    assert!(silent.is_empty(), "대신하기 전부터 값을 못 낸 셀렉터 영역 — 표본 입력을 고친다: {silent:?}");
    let mut sides = BTreeSet::new();
    for tool in &used {
        let pack = known_tool_packs().get(tool).map(String::as_str).unwrap_or_default();
        let old_pack = match (pack, tool.as_str()) {
            ("PARTS", "bearing") => "NSK",
            ("PARTS", t) if t.starts_with("misumi_") => "MISUMI",
            ("PARTS", _) => "THK",
            ("BOOK", "designbook" | "mfgbook") => "HANDBOOK",
            (p, _) => p,
        };
        sides.insert(old_pack);
    }
    assert_eq!(sides, BTreeSet::from(["BOOK", "HANDBOOK", "MISUMI", "NSK", "THK"]), "표본이 옛 다섯 팩을 모두 불러야 한다");

    for (rel, was) in &before {
        let now = &after[rel];
        let ids: BTreeSet<&String> = was.results.keys().chain(now.results.keys()).collect();
        let diff: Vec<&String> = ids.into_iter().filter(|id| !REWRITTEN.contains(&(*rel, id.as_str())) && was.results.get(*id) != now.results.get(*id)).collect();
        assert!(diff.is_empty(), "{rel}: 대신하기 전후로 결과가 다른 영역 {diff:?}");
        assert_eq!(was.selectors, now.selectors, "{rel}");
    }
    Ok(())
}

// ---- R0723: 실린더 설계 팩(CYL) — 대신할 옛 팩이 없는 새 팩 ----

/// CYL 도구 셋(cyl_force·cyl_mass·cyl_load)을 부르는 지어낸 표본.
const CYL_DOC: &str = "tests/fixtures/docs/merge_cyl.odpad";

/// CYL 이 든 도구(셀렉터 `webapp/tools/packs.json` 의 CYL 팩, 열두 개).
const CYL_TOOLS: [&str; 12] = [
    "cyl_air", "cyl_buckling", "cyl_cushion", "cyl_force", "cyl_link", "cyl_load", "cyl_mass", "cyl_pitch", "cyl_rotation", "cyl_speed", "cyl_tierod", "cyl_tube",
];

#[test]
fn golden_cyl_pack_installs_without_confirmation_calculates_and_leaves_the_other_packs_alone() -> TestResult {
    let (old, new) = need_dirs!();
    let root = fresh_root("cyl");
    let set = open(&root);
    install_old(&set, &old)?;
    let (asked, _) = install_new(&set, &new)?;
    assert_eq!(asked, 2, "확인은 부품·설계북 두 번 — CYL 은 더하지 않는다");
    assert_eq!(folders(&root), ["BOOK", "PARTS"]);
    let tools_before = tools_by_pack(&set);
    let docs_before = evaluate_all(&set);
    let cyl_before = evaluate_all_of(&set, &[CYL_DOC]);
    // 팩을 넣기 전: CYL 도구를 쓰는 영역은 계산하지 못한다(unsupported) — 팩 이름은 표가 안내한다.
    assert!(cyl_before[CYL_DOC].selectors.iter().all(|s| s.2 == "unsupported"), "{:?}", cyl_before[CYL_DOC].selectors);
    assert_eq!(cyl_before[CYL_DOC].selectors.len(), 3);

    // 대신할 옛 팩이 없으므로 확인 없이 들어간다.
    let done = set.install_pack(&odpack(&new, "CYL")?, Consent::default())?;
    assert_eq!(done.map_err(|h| format!("CYL 은 확인 없이 들어가야 한다: {h:?}"))?.name, "CYL");
    assert_eq!(folders(&root), ["BOOK", "CYL", "PARTS"], "옛 폴더를 지우지 않고 CYL 폴더만 늘었다");
    let tools_after = tools_by_pack(&set);
    assert_eq!(tools_after["CYL"], CYL_TOOLS.iter().map(|t| (*t).to_owned()).collect::<BTreeSet<_>>(), "CYL 도구 열두 개");
    for pack in ["BOOK", "PARTS"] {
        assert_eq!(tools_after[pack], tools_before[pack], "{pack} 팩 도구가 그대로");
    }
    assert_eq!(pack_names(&set.scan()), table_without(&["MYSEL"]), "안내 표(tool_packs.json)가 지금 깔린 팩(MYSEL 은 안 넣었다)과 같다");

    // 넣은 뒤: CYL 표본은 값을 내고, 다른 표본의 결과는 한 글자도 안 바뀐다.
    let cyl_after = evaluate_all_of(&set, &[CYL_DOC]);
    assert!(cyl_after[CYL_DOC].selectors.iter().all(|s| s.2 == "ok"), "{:?}", cyl_after[CYL_DOC].selectors);
    let docs_after = evaluate_all(&set);
    for (rel, was) in &docs_before {
        assert_eq!(was.results, docs_after[rel].results, "{rel}: CYL 을 넣은 뒤 결과가 바뀌었다");
    }

    // 앱을 다시 켜도(같은 폴더를 다시 열고 시작 정리) 그대로다.
    let again = open(&root);
    again.sweep_leftovers();
    assert_eq!(folders(&root), ["BOOK", "CYL", "PARTS"]);
    assert_eq!(tools_by_pack(&again), tools_after);
    Ok(())
}
