//! 도구 → 팩 안내 표(M8-S9b): 팩을 안 가져온 도구도 어느 팩이 필요한지 알린다. 표(`crates/pad-sel/data/tool_packs.json`, exe 에 넣는다)에는 지금 내놓는 팩만 있고,
//! 걷은 옛 도구(pad-core `data/retired_tools.json`, R0768)는 팩을 권하지 않고 사실대로 알린다. 둘 다 도구 id 와 팩 이름만 든다.
//! 진짜 팩과 표가 맞는지는 `PAD_PACKS_TEST_DIR`(`.odpack` 들이 든 폴더)이 있을 때만 본다 — 서명이 든 옛 팩이 있으면 그 공개 키는 `PAD_PACKS_TEST_PUB`(없으면 시험 키), 서명 없는 팩은 키가 필요 없다.
mod common;
use common::real_pack_key_line;
use pad_core::{SelectorEngine, retired_tool};
use pad_sel::Manifest;
use pad_sel::bound::{PackCatalog, known_tool_packs, pack_names_with_known};
use pad_sel::pack::{Consent, LoadedPack, PackMeta, PackState, PackStore};
use std::{collections::BTreeMap, path::{Path, PathBuf}};

/// 걷은 옛 도구 → 그때 들었던 팩(묶음기가 읽는 파일 그대로).
fn retired() -> BTreeMap<String, String> {
    serde_json::from_str(include_str!("../../pad-core/data/retired_tools.json")).unwrap_or_default()
}

fn meta(name: &str, tools: &[&str]) -> PackMeta {
    PackMeta {
        name: name.into(), title: name.into(), version: "v".into(), serial: 1, pack_api: 4,
        tools: tools.iter().map(|t| (*t).to_owned()).collect(), catalogs: BTreeMap::new(), files: Vec::new(), input_keys: serde_json::Value::Null, wasm: None, signer_key: None, replaces: Vec::new(), screens: Vec::new(),
    }
}

fn loaded(name: &str, tools: &[&str], state: PackState) -> LoadedPack {
    LoadedPack { dir: PathBuf::from(name), name: name.into(), meta: Some(meta(name, tools)), signer: None, state }
}

#[test]
fn golden_the_table_names_only_the_pack_that_is_shipped_now() {
    assert_eq!(known_tool_packs(), &BTreeMap::from([("iko_lm_calc".to_owned(), "IKOLM".to_owned()), ("lm_calc".to_owned(), "LMCALC".to_owned())]));
    let raw = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("data/tool_packs.json")).unwrap_or_default();
    assert!(raw.ends_with("}\n") && raw.len() < 8192, "카탈로그 값이 섞이지 않은 작은 표여야 한다");
}

#[test]
fn edge_retired_tools_are_plain_old_pack_names_and_never_overlap_the_shipped_table() {
    let old = retired();
    assert!(old.len() >= 60, "걷은 도구 표가 비었거나 읽히지 않음: {}", old.len());
    for (tool, pack) in &old {
        assert!(!tool.is_empty() && !tool.contains(['/', '\\', ' ']), "도구 id 모양: {tool:?}");
        assert!(["BOOK", "IKO", "KSS", "NSK", "PNM", "SELECTOR", "THK", "WONST"].contains(&pack.as_str()), "{tool} → {pack}");
        assert!(!known_tool_packs().contains_key(tool) && retired_tool(tool), "{tool}");
    }
    assert!(!retired_tool("lm_calc") && !retired_tool("mysel") && !retired_tool("no_such_tool"));
}

/// 옛 부품(PARTS)·실린더 설계(CYL) 팩이 든 도구 마흔셋(재정리 직전 표). 도구 id 는 하나도 바뀌지 않아야 한다.
const OLD_PARTS_AND_CYL: [&str; 43] = [
    "actuator",
    "ball_spline",
    "ballscrew",
    "bearing",
    "cross_roller_ring",
    "crossroller_guide",
    "crossroller_table",
    "cyl_air",
    "cyl_buckling",
    "cyl_cushion",
    "cyl_force",
    "cyl_link",
    "cyl_load",
    "cyl_mass",
    "cyl_pitch",
    "cyl_rotation",
    "cyl_speed",
    "cyl_tierod",
    "cyl_tube",
    "flat_roller",
    "iko_lmguide",
    "jis_spring",
    "linear_ball_slide",
    "linear_bush",
    "linear_pack",
    "lm_roller",
    "lm_stroke",
    "lmguide",
    "lubrication",
    "misumi_ballscrew",
    "misumi_bolt",
    "misumi_chain",
    "misumi_linear_life",
    "misumi_tech_tables",
    "misumi_timing_belt",
    "misumi_unit_convert",
    "nut",
    "rod_end",
    "section_properties",
    "slide",
    "spherical_bearing",
    "spring",
    "track_roller",
];

#[test]
fn golden_new_packs_hold_exactly_the_old_parts_and_cyl_tools_plus_link_synth() {
    let table = retired();
    let new_packs = ["THK", "NSK", "IKO", "SELECTOR"];
    for tool in OLD_PARTS_AND_CYL {
        let pack = table.get(tool).map(String::as_str);
        assert!(pack.is_some_and(|p| new_packs.contains(&p)), "{tool} 가 새 팩 넷 어디에도 없다: {pack:?}");
    }
    let now: std::collections::BTreeSet<&str> = table.iter().filter(|(_, p)| new_packs.contains(&p.as_str())).map(|(t, _)| t.as_str()).collect();
    let old: std::collections::BTreeSet<&str> = OLD_PARTS_AND_CYL.into_iter().collect();
    assert_eq!(now.difference(&old).copied().collect::<Vec<_>>(), ["link_synth"], "새로 늘어난 도구는 링크 설계 하나뿐");
    // 제조사마다 팩 하나: 옛 THK·NSK·IKO 도구는 각자 팩으로, 실린더 설계 도구는 선정기로.
    assert_eq!(table.get("bearing").map(String::as_str), Some("NSK"));
    assert_eq!(table.get("iko_lmguide").map(String::as_str), Some("IKO"));
    assert_eq!(table.get("lmguide").map(String::as_str), Some("THK"));
    assert!(["cyl_air", "cyl_buckling", "cyl_cushion", "cyl_force", "cyl_link", "cyl_load", "cyl_mass", "cyl_pitch", "cyl_rotation", "cyl_speed", "cyl_tierod", "cyl_tube"].iter().all(|t| table.get(*t).map(String::as_str) == Some("SELECTOR")));
}

#[test]
fn golden_without_packs_a_shipped_tool_names_its_pack_a_retired_one_says_so_and_unknown_stays_unknown() {
    let catalog = PackCatalog::from_packs(&[]);
    let err = |tool: &str| catalog.calc(tool, "{}").err().unwrap_or_default();
    assert_eq!(catalog.pack_of("lm_calc").as_deref(), Some("LMCALC"));
    assert!(err("lm_calc").contains("LMCALC 팩을 가져오세요"), "{}", err("lm_calc"));
    for tool in retired().keys() {
        assert!(catalog.pack_of(tool).is_none() && catalog.tool(tool).is_none(), "{tool}");
        assert_eq!(err(tool), format!("도구 '{tool}' 는 걷은 옛 도구라 새로 계산할 수 없습니다 — 문서에 저장한 입력과 기록은 그대로입니다"));
    }
    assert_eq!(catalog.pack_of("no_such_tool"), None);
    assert!(err("no_such_tool").contains("그 도구의 팩을 가져오세요"), "{}", err("no_such_tool"));
}

#[test]
fn regression_an_installed_pack_still_names_its_old_tools_and_wins_over_the_table() {
    // 옛 팩을 깔아 둔 PC: 그 팩이 든 도구는 지금처럼 팩 이름으로 안내한다(걷은 도구 표는 끼어들지 않는다). 맞지 않는 팩(Incompatible)도 읽은 것이다.
    for state in [PackState::Ok, PackState::Incompatible] {
        let catalog = PackCatalog::from_packs(&[loaded("THK", &["ballscrew"], state)]);
        assert_eq!(catalog.pack_of("ballscrew").as_deref(), Some("THK"));
    }
    // 읽은 팩과 같은 이름의 표 줄은 버린다 — 그 팩이 모르는 도구는 팩이 맞다. pack.json 을 못 읽은 팩(meta 없음)은 표가 그대로 안내한다.
    let names = pack_names_with_known(&[loaded("LMCALC", &["only_here"], PackState::Ok)]);
    assert_eq!((names.get("only_here").map(String::as_str), names.get("lm_calc")), (Some("LMCALC"), None));
    let broken = LoadedPack { dir: PathBuf::from("LMCALC"), name: "LMCALC".into(), meta: None, signer: None, state: PackState::Broken("없음".into()) };
    assert_eq!(pack_names_with_known(&[broken]).get("lm_calc").map(String::as_str), Some("LMCALC"));
}

/// `pack.json` 을 못 읽은 설치 팩(폴더 이름만 안다).
fn unread(folder: &str) -> LoadedPack {
    LoadedPack { dir: PathBuf::from(folder), name: folder.into(), meta: None, signer: None, state: PackState::Broken("pack.json: 깨짐".into()) }
}

#[test]
fn regression_an_unreadable_folder_is_blamed_for_a_retired_tool_only_when_it_is_that_tools_old_pack() {
    let err = |folder: &str, tool: &str| PackCatalog::from_packs(&[unread(folder)]).calc(tool, "{}").err().unwrap_or_default();
    let own = err("THK", "ballscrew");
    assert!(own.contains("깔린 THK 팩") && own.contains("제공되지 않습니다") && !own.contains("가져오"), "{own}");
    for folder in ["LMCALC", "backup", "NSK"] {
        let e = err(folder, "ballscrew");
        assert!(e.contains("걷은 옛 도구") && !e.contains("폴더") && !e.contains("가져오"), "{folder}: {e}");
    }
    let unknown = err("backup", "no_such_tool");
    assert!(unknown.contains("읽지 못한 팩(폴더 backup)") && unknown.contains("다시 가져오세요"), "{unknown}");
    assert!(err("LMCALC", "lm_calc").contains("LMCALC 팩을 가져오세요"), "안내 표의 팩은 그대로");
}

#[test]
fn regression_an_old_pack_that_cannot_run_is_not_recommended() {
    for state in [PackState::Incompatible, PackState::Broken("손상".into())] {
        let catalog = PackCatalog::from_packs(&[loaded("THK", &["ballscrew"], state)]);
        let e = catalog.calc("ballscrew", "{}").err().unwrap_or_default();
        assert!(e.contains("THK 팩") && e.contains("제공되지 않습니다") && !e.contains("가져오"), "{e}");
    }
}

#[test]
fn golden_every_listed_real_pack_matches_the_table_exactly() {
    let Some(dir) = std::env::var_os("PAD_PACKS_TEST_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_PACKS_TEST_DIR(.odpack 들이 든 폴더)가 없다");
        return;
    };
    let work = std::env::temp_dir().join(format!("pad-sel-toolpacks-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let store = PackStore::with_keys(&work, &[real_pack_key_line().as_str()]);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "odpack")).collect()).unwrap_or_default();
    files.sort();
    for f in &files {
        assert!(matches!(store.install(f, &Manifest::wasm_host(), Consent::default()), Ok(Ok(_))), "{} 설치 실패", f.display());
    }
    let scanned = store.scan(&Manifest::wasm_host());
    assert!(scanned.iter().all(LoadedPack::is_ok));
    let _ = std::fs::remove_dir_all(&work);
    // 이 폴더에 묶인 팩만 견준다. 표의 도구가 다른 팩에 들었거나, 표의 팩이 표에 없는 도구를 내면 어긋남이다.
    let mut actual: BTreeMap<String, String> = pad_sel::bound::pack_names(&scanned);
    actual.retain(|tool, pack| known_tool_packs().contains_key(tool) || known_tool_packs().values().any(|p| p == pack));
    let mut expected = known_tool_packs().clone();
    expected.retain(|_, pack| scanned.iter().any(|p| &p.name == pack));
    assert_eq!(actual, expected, "표(crates/pad-sel/data/tool_packs.json)가 이 팩들의 도구와 다르다 — 다시 묶었으면 `묶음기가 알려 주는 대로 표를 고친다");
}

/// M8-R1: 진짜 팩이 읽을 때 대조(서명된 files 위에서만 읽기)·호출 스택 규칙·시간 제한을 넘어 정상으로 설치되고 첫 계산이 된다.
/// `PAD_PACKS_TEST_DIR`(위와 같은 폴더)가 있을 때만 돈다. `PAD_CASES_FILE`(줄마다 `{"tool","fn":"calc"|"candidates","in":"<JSON 글>"}`)이 있으면 그 줄을 모두 부르고,
/// 없으면 도구마다 빈 입력 하나를 부른다. 어느 쪽이든 호스트 쪽 실패(`pack_*` 오류 코드)·시작 실패가 없어야 한다.
#[test]
fn golden_real_packs_install_start_and_calculate() {
    let Some(dir) = std::env::var_os("PAD_PACKS_TEST_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_PACKS_TEST_DIR 가 없다");
        return;
    };
    let work = std::env::temp_dir().join(format!("pad-sel-realcalc-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&work);
    let store = PackStore::with_keys(&work, &[real_pack_key_line().as_str()]);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir).map(|d| d.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x == "odpack")).collect()).unwrap_or_default();
    files.sort();
    for f in &files {
        assert!(matches!(store.install(f, &Manifest::wasm_host(), Consent::default()), Ok(Ok(_))), "{} 설치 실패", f.display());
    }
    let set = pad_sel::packset::PackSet::new(store);
    let engine = set.engine();
    let packs = engine.packs().cloned().unwrap_or_else(|| panic!("팩 모음이 없다"));
    assert!(packs.wait_ready(std::time::Duration::from_secs(300)), "팩 시작 실패: {:?}", packs.failures());
    let calls: Vec<(String, bool, String)> = match std::env::var_os("PAD_CASES_FILE") {
        Some(file) => std::fs::read_to_string(file)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
            .map(|v| (v["tool"].as_str().unwrap_or_default().to_owned(), v["fn"] == "candidates", v["in"].as_str().unwrap_or("{}").to_owned()))
            .collect(),
        None => pad_sel::bound::pack_names(&set.scan()).into_keys().map(|t| (t, false, "{}".to_owned())).collect(),
    };
    assert!(!calls.is_empty());
    let (mut ok_true, mut host_failures) = (0usize, Vec::new());
    for (tool, cand, input) in &calls {
        let text = if *cand { engine.candidates(tool, input) } else { engine.calc(tool, input) };
        let text = text.unwrap_or_else(|e| panic!("{tool}: 계산이 시작 오류로 끝남: {e}"));
        let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        if v["ok"] == true {
            ok_true += 1;
        }
        if v["error"]["code"].as_str().is_some_and(|c| c.starts_with("pack_")) {
            host_failures.push(format!("{tool}: {text}"));
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    assert!(host_failures.is_empty(), "호스트 쪽 실패 {}건: {:?}", host_failures.len(), host_failures.first());
    eprintln!("진짜 팩 계산 {}건 중 ok:true {ok_true}건", calls.len());
}
