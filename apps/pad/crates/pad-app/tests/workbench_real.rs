//! 넓은 작업대(R0716 ②-B2)를 실제 wasm 팩으로 끝까지: THK 팩의 LM 가이드(`lmguide`)와 설계북 팩(BOOK)의 `physbook` 이 패드 Rust 길
//! (`Docs` 편집 → 재계산 → `workbench_job` → 고르기 → 조건 밖 → 대안 → 내보내기, `preview_job`)로 응답하는지 본다.
//! 환경 변수가 있을 때만 돈다(없으면 건너뜀) — 팩은 저장소에 없고 있는 자리에서 읽는다:
//!   PAD_PACKS_TEST_DIR  `THK-*.odpack`·`BOOK-*.odpack` 가 든 폴더(서명 없는 팩이면 키가 필요 없다)
//!   PAD_PACKS_TEST_PUB  서명이 든 옛 팩일 때만 — 그 팩을 서명한 공개 키 파일(없으면 시험 키 `crates/pad-sel/tests/fixtures/packs/test.pub`)
//!   만드는 법: `scripts/bundle_selector.py`(선정기 82186d58, `--wasm-dir`) → `scripts/make_packs.py --bundle <묶음> --out <새 폴더>`(서명 없음)
//! 제조사 카탈로그 값은 단언·출력에 쓰지 않는다 — 개수·판정·구조·같다/다르다만 본다(값은 응답에서 읽어 되먹일 뿐이다).
use pad_app::Docs;
use pad_core::CachedSelector;
use pad_sel::pack::{Consent, PackStore};
use pad_sel::packset::PackSet;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::{Path, PathBuf}, sync::Arc, time::Duration};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;

macro_rules! need_packs {
    ($name:expr) => {
        match std::env::var_os("PAD_PACKS_TEST_DIR") {
            Some(d) => {
                let d = Path::new(&d);
                if odpacks(d, "THK")?.is_empty() || odpacks(d, "BOOK")?.is_empty() {
                    eprintln!("건너뜀: PAD_PACKS_TEST_DIR 에 THK-*.odpack·BOOK-*.odpack 가 없다(지금은 내놓지 않는 옛 팩) — 작업대 실제 엔진 시험");
                    return Ok(());
                }
                Rig::new(d, $name)?
            }
            None => {
                eprintln!("건너뜀: PAD_PACKS_TEST_DIR(시험 키로 서명한 THK·BOOK .odpack 폴더) 없음 — 작업대 실제 엔진 시험");
                return Ok(());
            }
        }
    };
}

fn odpacks(dir: &Path, name: &str) -> Result<Vec<PathBuf>, String> {
    let mut hits: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "odpack") && p.file_name().is_some_and(|f| f.to_string_lossy().starts_with(&format!("{name}-"))))
        .collect();
    hits.sort();
    Ok(hits)
}

fn odpack(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let hits = odpacks(dir, name)?;
    match hits.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(format!("{} 에 {name}-*.odpack 가 하나여야 한다: {hits:?}", dir.display())),
    }
}

struct Rig {
    docs: Docs,
    id: String,
    dir: PathBuf,
}

impl Rig {
    fn new(packs: &Path, name: &str) -> Result<Self, Box<dyn StdError>> {
        let dir = tmp_dir::temp_dir("pad-app-wb-real", name)?;
        let pubkey = fs::read_to_string(std::env::var_os("PAD_PACKS_TEST_PUB").map_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../pad-sel/tests/fixtures/packs/test.pub"), PathBuf::from))?;
        let set = PackSet::new(PackStore::with_keys(&dir.join("packs"), &[pubkey.lines().nth(1).unwrap_or_default().trim()]));
        for pack in ["THK", "BOOK"] {
            let done = set.install_pack(&odpack(packs, pack)?, Consent::default())?;
            assert!(done.is_ok(), "{pack} 팩이 확인 없이 들어가야 한다: {:?}", done.err());
        }
        let engine = set.engine();
        let wasm = engine.packs().cloned().ok_or("팩 모음이 없다")?;
        assert!(wasm.wait_ready(Duration::from_secs(300)), "팩 시작 실패: {:?}", wasm.failures());
        let mut docs = Docs::default();
        docs.set_data_dir(dir.join("data"));
        docs.set_selector(Arc::new(CachedSelector::new(engine)))?;
        let id = docs.new_doc()?["id"].as_str().ok_or("id")?.to_owned();
        Ok(Self { docs, id, dir })
    }

    fn apply(&mut self, op: &Value) -> Result<Value, Box<dyn StdError>> {
        Ok(self.docs.apply(&self.id, op)?)
    }

    /// LM 가이드 영역(`r1`) 하나를 넣고 질량 입력을 준다.
    fn insert_lmguide(&mut self) -> Result<Value, Box<dyn StdError>> {
        let u = self.apply(&json!({"op": "insert_region", "kind": "selector", "tool_id": "lmguide"}))?;
        assert_eq!(u["changed"][0]["id"], "r1", "{u}");
        Ok(u)
    }

    fn set(&mut self, selection: Value, workbench: Value) -> Result<Value, Box<dyn StdError>> {
        self.apply(&json!({"op": "set_selector", "region": "r1", "inputs": [{"pin": "mass_kg", "text": "500 kg"}], "selection": selection, "workbench": workbench}))
    }

    fn workbench(&self, compare: &[String]) -> Result<Value, Box<dyn StdError>> {
        Ok(self.docs.workbench_job(&self.id, "r1", compare)?.run()?["workbench"].clone())
    }
}

fn n(v: &Value) -> u64 {
    v.as_u64().unwrap_or(u64::MAX)
}

#[test]
fn lmguide_workbench_filters_judges_picks_goes_outside_and_offers_alternatives_then_exports() -> TestResult {
    let mut rig = need_packs!("lm");
    let first = rig.insert_lmguide()?;
    assert_eq!(first["results"]["r1"]["selector"]["validity"], "complete", "{first}");

    // ① 조건 없음 = 후보 전부, 검토는 안 켰으니 판정 없음(`checks` 가 비면 attrs 만).
    let all = rig.workbench(&[])?;
    let total = n(&all["total"]);
    assert!(total > 50, "LM 가이드 후보 수: {total}");
    assert_eq!((n(&all["left"]), n(&all["pass"]), n(&all["fail"])), (total, 0, 0), "조건·검토 없음: {all}");

    // ② 글자 조건: 후보가 있는 시리즈 하나(응답의 facet_counts 에서 읽는다) → 남은 수가 그 개수와 같다.
    let counts = all["facet_counts"]["series"].as_object().ok_or("facet_counts.series 없음")?;
    let (series, count) = counts.iter().filter(|(_, c)| n(c) > 1).map(|(k, c)| (k.clone(), n(c))).next().ok_or("후보가 둘 이상인 시리즈 없음")?;
    let state = json!({"facets": [{"key": "series", "op": "in", "values": [series]}], "groups": ["load"], "checks": ["fs"]});
    rig.set(Value::Null, state.clone())?;
    let wb = rig.workbench(&[])?;
    assert_eq!(n(&wb["left"]), count, "시리즈 조건으로 남은 수");
    assert_eq!(n(&wb["pass"]) + n(&wb["fail"]), count, "켠 검토(fs)로 남은 것 모두 판정: {wb}");
    let rows = wb["rows"].as_array().ok_or("rows 없음")?;
    assert_eq!(rows.len() as u64, count);
    assert!(rows.iter().all(|r| r["checks"]["fs"]["status"].is_string() && r["checks"]["life"]["status"].as_str().is_none_or(|s| s == "skipped")), "안 켠 검토(life)는 skipped");

    // ③ 고르기: 충족한 행 하나 → 영역 결과에 판정이 오고, 작업대 pick 은 조건 안(in).
    // 충족한 행 가운데 레일이 가장 넓은 것을 고른다 — 조건을 좁혀도 더 좁은 대안이 조건 안에 남는다.
    let passing: Vec<&Value> = rows.iter().filter(|r| r["state"] == "pass").collect();
    let width = |r: &Value| r["attrs"]["W1"].as_f64().unwrap_or(f64::NAN);
    let max_w1 = passing.iter().map(|r| width(r)).fold(f64::MIN, f64::max);
    assert!(passing.iter().any(|r| width(r) < max_w1), "더 좁은 충족 행이 있어야 대안을 시험한다");
    let model = passing.iter().find(|r| width(r) == max_w1).and_then(|r| r["model"].as_str()).ok_or("충족한 행 없음")?.to_owned();
    let attr = |name: &str| rows.iter().find(|r| r["model"] == model.as_str()).and_then(|r| r["attrs"][name].as_f64()).ok_or(format!("{name} 속성 없음"));
    let (w1, c) = (attr("W1")?, attr("C")?);
    let narrow = passing.iter().filter(|r| r["attrs"]["W1"].as_f64().is_some_and(|w| w <= w1 - 0.5) && r["attrs"]["C"].as_f64().is_some_and(|x| x >= c / 2.0)).count() as u64;
    assert!(narrow > 0, "조건을 좁힌 뒤에도 남을 대안이 있다");
    // 고른 것이 조건 안인 상태: 시리즈 + 정격하중 하한(고른 것의 절반). 정격하중은 레일 폭 가까운 대안을 찾는 기준(near_by 에 없는 조건)이다.
    let state = json!({"facets": [{"key": "series", "op": "in", "values": [series]}, {"key": "C", "op": "ge", "text": format!("{} kN", c / 2.0), "unit": "kN"}], "groups": ["load"], "checks": ["fs"]});
    let u = rig.set(json!({"model": model}), state.clone())?;
    assert_eq!(u["results"]["r1"]["selector"]["validity"], "complete", "{u}");
    let picked = rig.workbench(&[])?;
    assert_eq!(picked["pick"]["state"], "in", "{picked}");

    // ④ 조건 밖 만들기: 고른 것의 레일 폭보다 좁게 → 고른 것은 지워지지 않고 out, 어긴 조건은 W1, 가까운 대안이 온다.
    let mut narrower = state.clone();
    narrower["facets"].as_array_mut().ok_or("facets")?.push(json!({"key": "W1", "op": "le", "text": format!("{} mm", w1 - 0.5), "unit": "mm"}));
    let u = rig.set(json!({"model": model}), narrower.clone())?;
    let out = rig.workbench(&[])?;
    assert_eq!(out["pick"]["state"], "out", "{out}");
    assert!(out["pick"]["why"].as_array().is_some_and(|w| w.iter().any(|x| x == "facet:W1")), "{out}");
    let near = out["pick"]["near"].as_array().ok_or("near 없음")?;
    assert!(!near.is_empty() && near.iter().all(|m| m.as_str().is_some_and(|m| m != model)), "대안은 고른 형번이 아닌 형번: {out}");
    assert!(n(&out["left"]) < n(&picked["left"]) && n(&out["left"]) >= narrow, "조건을 더하면 남은 수가 준다(충족한 대안 {narrow}개 이상 남는다)");
    // 재계산 길(문서 영역)도 같은 사실을 알린다: report.workbench.outside.
    assert_eq!(u["results"]["r1"]["selector"]["validity"], "complete", "{u}");

    eprintln!(
        "작업대 실제 응답: 후보 {total} · 한 시리즈 {count} · 시리즈+정격하중 {} (충족 {}·미달 {}) · 폭 조건 뒤 {} · 대안 {}개",
        n(&picked["left"]), n(&picked["pass"]), n(&picked["fail"]), n(&out["left"]), near.len()
    );
    // ⑤ 닫을 때 숫자를 찍어 둔다(snapshot) → 내보내기가 엔진을 다시 부르지 않고 그 숫자를 쓴다.
    let mut closed = narrower;
    closed["snapshot"] = json!({"total": out["total"], "left": out["left"], "pass": out["pass"], "skipped": ["life"], "at": "2026-12-01 12:00"});
    rig.set(json!({"model": model}), closed)?;
    let md_path = rig.dir.join("text.md");
    rig.docs.approve_picked_any(Some(md_path.clone()), &["md"], true)?;
    rig.docs.export_doc(&rig.id, "md", md_path.to_string_lossy().as_ref())?;
    let md = fs::read_to_string(&md_path)?;
    let want = format!("후보 {total}개 가운데 조건에 맞는 {}개, 충족 {}개 (2026-12-01 12:00)", n(&out["left"]), n(&out["pass"]));
    for p in [want.as_str(), "| 항목 | 값 | 구분 |", "| 시리즈 |", "| 레일 폭 W1 | ≤", "| 정적 안전율 fS |", "| 정격수명 Lh | 안 봄 | 조건 없음 |", "지금 조건 밖(레일 폭 W1)"] {
        assert!(md.contains(p), "{p}:\n{md}");
    }
    let (at, pick) = (md.find("**조건**").ok_or("조건 머리 없음")?, md.find("고른 형번:").ok_or("고른 형번 줄 없음")?);
    assert!(at < md.find("**검토**").ok_or("검토 머리 없음")? && md.find("**검토**").ok_or("")? < md.find(&want).ok_or("")? && md.find(&want).ok_or("")? < pick, "인쇄 순서");
    // 파일로: 네 형식 모두 같은 영역을 옮긴다(옮기지 못한 영역 없음).
    for format in ["md", "html", "tex", "docx"] {
        let path = rig.dir.join(format!("out.{format}"));
        rig.docs.approve_picked_any(Some(path.clone()), &[format], true)?;
        let done = rig.docs.export_doc(&rig.id, format, path.to_string_lossy().as_ref())?;
        assert_eq!(done["skipped"], json!([]), "{format}: {done}");
    }
    Ok(())
}

#[test]
fn physbook_preview_answers_hertz_views_4_and_7_with_numbers_and_a_figure() -> TestResult {
    let rig = need_packs!("phys");
    for view in [4, 7] {
        let input = json!({"chapter": "hertz", "view": view});
        let done = rig.docs.preview_job("physbook", &input)?.run()?;
        let result = &done["result"];
        assert_eq!(result["ok"], true, "view {view}: {result}");
        eprintln!("physbook view {view}: {}", result["headline"].as_str().unwrap_or_default());
        let items = result["items"].as_array().ok_or("items 없음")?;
        assert!(!items.is_empty(), "view {view}: 결과 항목이 있다");
        assert!(items.iter().any(|i| i["value_state"] == "finite"), "view {view}: 수치가 하나 이상");
        let svg = result["card"]["figure_svg"].as_str().unwrap_or_default();
        assert!(svg.starts_with("<svg") && svg.contains("viewBox"), "view {view}: 도식");
        let card = &result["card"];
        assert_eq!((card["view"].as_i64(), card["chapter"].as_str()), (Some(view), Some("hertz")), "view {view}: 카드가 그 단계");
        assert!(["title", "lead"].iter().all(|k| card["step"][k].as_str().is_some_and(|t| !t.is_empty())), "view {view}: 단계 제목·머리글");
    }
    // 입력을 바꾸면 값이 바뀐다(엔진이 계산한다 — 화면이 아니다).
    let at = |f: f64| -> Result<Value, Box<dyn StdError>> { Ok(rig.docs.preview_job("physbook", &json!({"chapter": "hertz", "view": 4, "F_N": f}))?.run()?["result"]["items"].clone()) };
    assert_ne!(at(100.0)?, at(400.0)?);
    Ok(())
}
