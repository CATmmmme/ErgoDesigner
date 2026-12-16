//! 골든 러너(design-plan 11절, P1 종료 기준 '골든 CT·FE 판·Lamé').
//!
//! `tests/golden/<ID>.json`(사례) + `<ID>.odpad`(패드 식으로 쓴 계산서)를 열어 계산하고, 사례의 각 변수를
//! 영역 id = 변수 이름으로 찾아 reference 단위로 환산해 허용치 안인지 본다.
//! 정답은 솔버 `benchmarks/cases/*.json` 의 문헌·카탈로그 값을 그대로 옮긴 것이다(구현값을 정답으로 쓰지 않음, verify.md).
//! 솔버 사례의 `tol_rel`/`tol_abs`·`tol_source` 는 그대로 기록하고 출력에만 쓴다(FE 해석용 ±5 % 라 닫힌 식의 항 누락을 가린다).
//! 패드 판정은 사례의 `pad_tol{rel, source}` 로 한다: |실제/기대 − 1| ≤ rel (verify.md 허용오차는 정답의 인쇄 자릿수에 맞춘다).
//! 정답이 솔버 closed_form.py 의 배정밀도 값이면 1e-9, 문헌 인쇄값이면 마지막 인쇄 자리의 반 단위.
//! 건너뛴 사례는 `golden/_skipped.json`(사유·필요한 함수). 요약은 `cargo test -p pad-core --test golden -- --nocapture`.
use pad_core::{DocDiagnostic, Document, RegionBody, Validity, Value, evaluate_document};
use pad_parse::{Kind, deps, parse};
use pad_units::{Dim, UnitTable, to_unit};
use serde_json::Value as Json;
use std::{
    collections::BTreeSet,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

type TestResult = Result<(), Box<dyn Error>>;

/// 솔버 정답지에서 이 범위의 사례 ID(FE-15~19 는 셀렉터 영역 뒤라 이번 범위 밖).
fn scope_ids() -> BTreeSet<String> {
    (1..=9)
        .map(|n| format!("CT-{n:02}"))
        .chain((1..=14).map(|n| format!("FE-{n:02}")))
        .collect()
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("golden")
}

#[derive(Clone, Debug)]
struct Reference {
    var: String,
    value: f64,
    unit: String,
    /// 솔버 사례의 허용치(기록·출력용).
    tol_rel: Option<f64>,
    tol_abs: Option<f64>,
    /// 패드 판정에 쓰는 상대 허용치(사례의 `pad_tol.rel`).
    pad_rel: f64,
}

#[derive(Clone, Debug)]
struct Case {
    id: String,
    document: String,
    refs: Vec<Reference>,
}

impl Reference {
    fn solver_tol_text(&self) -> String {
        match (self.tol_rel, self.tol_abs) {
            (Some(t), _) => format!("±{}%", t * 100.0),
            (None, Some(t)) => format!("±{t} {}", self.unit),
            (None, None) => "없음".into(),
        }
    }
}

fn text<'a>(obj: &'a Json, key: &str, at: &str) -> Result<&'a str, String> {
    match obj.get(key).and_then(Json::as_str) {
        Some(s) if !s.trim().is_empty() => Ok(s),
        _ => Err(format!("{at}.{key}: 비어 있지 않은 문자열이 있어야 합니다")),
    }
}

fn finite(obj: &Json, key: &str, at: &str) -> Result<Option<f64>, String> {
    match obj.get(key) {
        None => Ok(None),
        Some(v) => match v.as_f64() {
            Some(x) if x.is_finite() => Ok(Some(x)),
            _ => Err(format!("{at}.{key}: 유한한 수여야 합니다")),
        },
    }
}

/// 계약: 사례 파일에는 정답 출처(`source`)와 변수마다 `value`·`unit`·`tol_rel`/`tol_abs`·`tol_source` 가 있어야 한다.
fn parse_case(json: &Json) -> Result<Case, String> {
    let id = text(json, "id", "$")?.to_owned();
    let at = id.as_str();
    let document = text(json, "document", at)?.to_owned();
    let source = json.get("source").ok_or(format!("{at}.source: 정답 출처가 있어야 합니다"))?;
    for key in ["solver_file", "lines"] {
        text(source, key, &format!("{at}.source"))?;
    }
    match source.get("literature").and_then(Json::as_array) {
        Some(a) if !a.is_empty() && a.iter().all(|s| s.as_str().is_some_and(|s| !s.trim().is_empty())) => {}
        _ => return Err(format!("{at}.source.literature: 문헌 문자열 목록이 있어야 합니다")),
    }
    let reference = match json.get("reference").and_then(Json::as_object) {
        Some(r) if !r.is_empty() => r,
        _ => return Err(format!("{at}.reference: 변수별 정답이 하나 이상 있어야 합니다")),
    };
    let pad_tol = json.get("pad_tol").ok_or(format!("{at}.pad_tol: 패드 판정 허용치 {{rel, source}} 가 있어야 합니다"))?;
    text(pad_tol, "source", &format!("{at}.pad_tol"))?;
    let pad_rel = finite(pad_tol, "rel", &format!("{at}.pad_tol"))?
        .filter(|t| *t > 0.0)
        .ok_or(format!("{at}.pad_tol.rel: 0 보다 큰 수가 있어야 합니다"))?;
    let mut refs = Vec::new();
    for (var, r) in reference {
        let at = format!("{at}.reference.{var}");
        let value = finite(r, "value", &at)?.ok_or(format!("{at}.value: 정답 값이 있어야 합니다"))?;
        let unit = text(r, "unit", &at)?.to_owned();
        text(r, "tol_source", &at)?;
        let tol_rel = finite(r, "tol_rel", &at)?;
        let tol_abs = finite(r, "tol_abs", &at)?;
        if tol_rel.is_none() && tol_abs.is_none() {
            return Err(format!("{at}: 허용치 tol_rel 또는 tol_abs 가 있어야 합니다"));
        }
        if tol_rel.is_some_and(|t| t <= 0.0) || tol_abs.is_some_and(|t| t <= 0.0) {
            return Err(format!("{at}: 허용치는 0 보다 커야 합니다"));
        }
        if value == 0.0 {
            return Err(format!("{at}: 정답 0 에는 상대 허용치(pad_tol.rel)를 쓸 수 없습니다"));
        }
        if tol_rel.is_some_and(|t| pad_rel > t) {
            return Err(format!("{at}: pad_tol.rel {pad_rel} 이 솔버 tol_rel 보다 느슨합니다"));
        }
        refs.push(Reference { var: var.clone(), value, unit, tol_rel, tol_abs, pad_rel });
    }
    Ok(Case { id, document, refs })
}

fn load_json(path: &Path) -> Result<Json, Box<dyn Error>> {
    Ok(serde_json::from_str(&fs::read_to_string(path)?).map_err(|e| format!("{}: {e}", path.display()))?)
}

fn case_files() -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut files: Vec<PathBuf> = fs::read_dir(golden_dir())?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| x == "json")
                && p.file_name().is_some_and(|n| !n.to_string_lossy().starts_with('_'))
        })
        .collect();
    files.sort();
    Ok(files)
}

/// 사례 ID 는 유일해야 하고 파일 이름은 `<ID>.json` 이다(복제한 사례 파일이 집합에 삼켜지지 않게).
fn ensure_unique(ids: &[String]) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    match ids.iter().find(|id| !seen.insert(id.as_str())) {
        Some(dup) => Err(format!("사례 ID {dup} 가 두 번 이상 있습니다")),
        None => Ok(()),
    }
}

fn load_cases() -> Result<Vec<Case>, Box<dyn Error>> {
    let mut cases = Vec::new();
    for path in case_files()? {
        let case = parse_case(&load_json(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if stem != case.id {
            return Err(format!("{}: 파일 이름이 사례 ID {} 와 다름", path.display(), case.id).into());
        }
        cases.push(case);
    }
    ensure_unique(&cases.iter().map(|c| c.id.clone()).collect::<Vec<_>>())?;
    Ok(cases)
}

fn skipped() -> Result<Vec<Json>, Box<dyn Error>> {
    let json = load_json(&golden_dir().join("_skipped.json"))?;
    Ok(json.get("skipped").and_then(Json::as_array).cloned().ok_or("_skipped.json: skipped 배열이 없습니다")?)
}

/// 변수 하나의 실제 값을 reference 단위로 환산한다. 단위 `-` 는 무차원이어야 한다.
fn actual_in(value: &Value, unit: &str, units: &UnitTable) -> Result<f64, String> {
    let Value::Quantity { v, meta, validity } = value else {
        return Err(format!("수치 단위량이 아닙니다: {value:?}"));
    };
    if *validity != Validity::Complete {
        return Err(format!("완전한 값이 아닙니다: {validity:?}"));
    }
    if unit == "-" {
        return if meta.dim == Dim::from_integers([0; 8]) {
            Ok(*v)
        } else {
            Err(format!("무차원이어야 하는데 차원이 {:?}", meta.dim))
        };
    }
    let target = units.lookup(unit).map_err(|e| format!("단위 '{unit}': {e:?}"))?;
    to_unit(*v, meta, target).map_err(|e| format!("'{unit}' 로 환산 실패: {e:?}"))
}

fn open(case: &Case) -> Result<Document, Box<dyn Error>> {
    let (doc, warnings) = pad_file::read(golden_dir().join(&case.document))?;
    if !warnings.is_empty() {
        return Err(format!("{}: .odpad 경고 {warnings:?}", case.id).into());
    }
    Ok(doc)
}

/// 사례 하나를 계산해 판정한다. 실패 줄(사례 ID·변수·기대·실제·차이)과 통과 줄을 돌려준다.
fn check_case(case: &Case, doc: &Document) -> (Vec<String>, Vec<String>) {
    let units = UnitTable::builtin();
    let results = evaluate_document(doc, &(), &units);
    let (mut failures, mut passes) = (Vec::new(), Vec::new());
    for d in &results.diagnostics {
        let kind = match d {
            DocDiagnostic::DuplicateName { .. } => "이름 중복",
            DocDiagnostic::AmbiguousName { .. } => "이름 모호",
            DocDiagnostic::Cycle { .. } => "순환 참조",
        };
        failures.push(format!("{} 문서 진단 {kind}: {d:?}", case.id));
    }
    for region in doc.sections.iter().flat_map(|s| &s.regions) {
        let RegionBody::Math { source } = &region.body else { continue };
        if let Some(ev) = results.regions.get(&region.id)
            && let Value::Error { code, msg, .. } = &ev.value
        {
            failures.push(format!("{} 영역 '{}' ({source}) 오류 {code}: {msg}", case.id, region.id));
        }
        // 결과는 영역 id 로 읽으므로, id 와 정의 이름이 다르면(정의 이름 오타) 실패시킨다.
        if region.calc_on
            && let Ok(parsed) = parse(source, Kind::Statement)
        {
            let defined: Vec<String> = deps(&parsed, &|_| false).defines.iter().map(ToString::to_string).collect();
            if defined != [region.id.clone()] {
                failures.push(format!(
                    "{} 영역 id '{}' 와 정의 이름 {defined:?} 가 다름 ({source})",
                    case.id, region.id
                ));
            }
        }
    }
    for r in &case.refs {
        let Some(ev) = results.regions.get(&r.var) else {
            failures.push(format!("{} {}: 이 이름의 계산 영역이 문서에 없습니다", case.id, r.var));
            continue;
        };
        let actual = match actual_in(&ev.value, &r.unit, &units) {
            Ok(a) => a,
            Err(why) => {
                failures.push(format!("{} {}: 기대 {} {}, 실제 값을 읽지 못함 — {why}", case.id, r.var, r.value, r.unit));
                continue;
            }
        };
        let diff = actual - r.value;
        let rel = diff / r.value;
        let ok = rel.abs() <= r.pad_rel;
        let line = format!(
            "{} {}: 기대 {} {u}, 실제 {actual} {u}, 차이 {diff:+e} {u} ({:+.4e}%), 패드 허용 ±{:.4e}% (솔버 허용 {})",
            case.id,
            r.var,
            r.value,
            rel * 100.0,
            r.pad_rel * 100.0,
            r.solver_tol_text(),
            u = r.unit
        );
        if ok { passes.push(line) } else { failures.push(line) }
    }
    (failures, passes)
}

// ── 계약 시험: 정답 출처·허용치가 빠지면 러너가 실패한다 ───────────────────────────────────────

fn sample() -> Json {
    serde_json::json!({
        "id": "T-01", "document": "T-01.odpad",
        "source": {"solver_file": "x.json", "lines": "1-2", "literature": ["Johnson 1985 §4.2"]},
        "pad_tol": {"rel": 1e-9, "source": "배정밀도 계산값"},
        "reference": {"p0": {"value": 1.0, "unit": "MPa", "tol_rel": 0.05, "tol_source": "±5%"}}
    })
}

#[test]
fn contract_complete_case_is_accepted() -> TestResult {
    let case = parse_case(&sample())?;
    assert_eq!((case.id.as_str(), case.refs.len()), ("T-01", 1));
    Ok(())
}

#[test]
fn contract_rejects_missing_reference_parts() {
    let cut = |path: &[&str]| {
        let mut j = sample();
        let mut node = &mut j;
        for key in &path[..path.len() - 1] {
            node = &mut node[*key];
        }
        node.as_object_mut().map(|o| o.remove(path[path.len() - 1]));
        parse_case(&j)
    };
    for (path, word) in [
        (vec!["reference"], "reference"),
        (vec!["source"], "source"),
        (vec!["source", "literature"], "literature"),
        (vec!["document"], "document"),
        (vec!["reference", "p0", "value"], "value"),
        (vec!["reference", "p0", "unit"], "unit"),
        (vec!["reference", "p0", "tol_source"], "tol_source"),
        (vec!["reference", "p0", "tol_rel"], "tol_rel"),
        (vec!["pad_tol"], "pad_tol"),
        (vec!["pad_tol", "rel"], "pad_tol.rel"),
        (vec!["pad_tol", "source"], "pad_tol"),
    ] {
        let err = cut(&path).expect_err(&format!("{path:?} 가 빠졌는데 받아들임"));
        assert!(err.contains(word), "{path:?}: {err}");
    }
}

#[test]
fn contract_rejects_bad_tolerances() {
    for (patch, word) in [
        (serde_json::json!({"tol_rel": 0.0}), "0 보다"),
        (serde_json::json!({"tol_rel": -0.05}), "0 보다"),
        (serde_json::json!({"tol_source": "  "}), "tol_source"),
        (serde_json::json!({"value": 0.0}), "정답 0"),
    ] {
        let mut j = sample();
        for (k, v) in patch.as_object().into_iter().flatten() {
            j["reference"]["p0"][k] = v.clone();
        }
        let err = parse_case(&j).expect_err("잘못된 허용치를 받아들임");
        assert!(err.contains(word), "{err}");
    }
    for (patch, word) in [
        (serde_json::json!({"rel": 0.0}), "pad_tol.rel"),
        (serde_json::json!({"rel": -1e-9}), "pad_tol.rel"),
        (serde_json::json!({"rel": 0.06}), "느슨"),
        (serde_json::json!({"source": ""}), "pad_tol"),
    ] {
        let mut j = sample();
        for (k, v) in patch.as_object().into_iter().flatten() {
            j["pad_tol"][k] = v.clone();
        }
        let err = parse_case(&j).expect_err("잘못된 pad_tol 을 받아들임");
        assert!(err.contains(word), "{err}");
    }
}

#[test]
fn contract_duplicate_case_ids_are_rejected() {
    let ids = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert!(ensure_unique(&ids(&["CT-01", "CT-04"])).is_ok());
    let err = ensure_unique(&ids(&["CT-01", "CT-04", "CT-01"])).expect_err("중복 ID 를 받아들임");
    assert!(err.contains("CT-01"), "{err}");
}

#[test]
fn contract_every_case_file_satisfies_it() -> TestResult {
    let cases = load_cases()?;
    assert!(!cases.is_empty());
    for c in &cases {
        assert!(golden_dir().join(&c.document).is_file(), "{}: 문서 {} 없음", c.id, c.document);
        assert_eq!(c.document, format!("{}.odpad", c.id), "{}: 문서 이름은 <ID>.odpad", c.id);
    }
    Ok(())
}

#[test]
fn contract_every_scope_case_is_run_or_skipped_once() -> TestResult {
    let run: BTreeSet<String> = load_cases()?.into_iter().map(|c| c.id).collect();
    let mut skip = BTreeSet::new();
    for s in skipped()? {
        let id = s.get("id").and_then(Json::as_str).ok_or("건너뜀 항목에 id 없음")?.to_owned();
        for key in ["kind", "reason", "solver_file", "lines"] {
            text(&s, key, &id)?;
        }
        let kind = s["kind"].as_str().unwrap_or_default();
        assert!(
            ["missing_function", "needs_solver", "solver_output_ratio", "needs_confirmation"].contains(&kind),
            "{id}: 모르는 kind {kind}"
        );
        if kind == "missing_function" {
            assert!(s["needs"].as_array().is_some_and(|a| !a.is_empty()), "{id}: 모자란 함수 목록이 비었음");
        }
        assert!(skip.insert(id.clone()), "{id}: 건너뜀 목록에 두 번");
    }
    assert!(run.is_disjoint(&skip), "돌리면서 건너뜀에도 있는 사례: {:?}", run.intersection(&skip).collect::<Vec<_>>());
    let all: BTreeSet<String> = run.union(&skip).cloned().collect();
    assert_eq!(all, scope_ids(), "범위 사례와 (돌림 ∪ 건너뜀)이 다름");
    Ok(())
}

// ── 러너 ────────────────────────────────────────────────────────────────────────────────────

#[test]
fn golden_cases_match_references() -> TestResult {
    let cases = load_cases()?;
    let (mut failures, mut passed, mut lines) = (Vec::new(), 0, Vec::new());
    for case in &cases {
        let (f, p) = check_case(case, &open(case)?);
        passed += usize::from(f.is_empty());
        lines.extend(p.into_iter().map(|l| format!("통과 {l}")));
        failures.extend(f);
    }
    println!("{}", lines.join("\n"));
    let ids: Vec<String> = skipped()?.iter().filter_map(|s| s["id"].as_str().map(str::to_owned)).collect();
    println!("건너뜀 {}건: {}", ids.len(), ids.join(", "));
    println!("골든 사례 {}건 중 통과 {passed}, 실패 {}", cases.len(), cases.len() - passed);
    assert!(failures.is_empty(), "골든 실패 {}줄:\n{}", failures.len(), failures.join("\n"));
    Ok(())
}

/// 러너가 실제로 실패를 낸다: 정답을 허용치 밖으로 어긋나게 하면 사례 ID·변수·기대·실제·차이가 나온다.
#[test]
fn runner_reports_id_variable_expected_actual_and_difference() -> TestResult {
    let mut case = load_cases()?.into_iter().find(|c| c.id == "CT-01").ok_or("CT-01 없음")?;
    let doc = open(&case)?;
    let (failures, _) = check_case(&case, &doc);
    assert!(failures.is_empty(), "{failures:?}");
    case.refs.iter_mut().find(|r| r.var == "p0").ok_or("p0 없음")?.value *= 1.10;
    let (failures, passes) = check_case(&case, &doc);
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert_eq!(passes.len(), 2, "{passes:?}");
    for word in ["CT-01", "p0", "기대", "실제", "차이", "MPa", "패드 허용", "솔버 허용 ±5%"] {
        assert!(failures[0].contains(word), "{word}: {}", failures[0]);
    }
    Ok(())
}

#[test]
fn runner_fails_on_missing_region_wrong_unit_and_document_errors() -> TestResult {
    let case = load_cases()?.into_iter().find(|c| c.id == "CT-01").ok_or("CT-01 없음")?;
    let doc = open(&case)?;
    let mut gone = case.clone();
    gone.refs[0].var = "없는변수".into();
    assert!(check_case(&gone, &doc).0.iter().any(|l| l.contains("없는변수")));
    let mut wrong_unit = case.clone();
    wrong_unit.refs[0].unit = "mm".into();
    assert!(check_case(&wrong_unit, &doc).0.iter().any(|l| l.contains("환산 실패")));
    let mut dimensionless = case.clone();
    dimensionless.refs[0].unit = "-".into();
    assert!(check_case(&dimensionless, &doc).0.iter().any(|l| l.contains("무차원")));
    let mut broken = doc.clone();
    if let Some(region) = broken.sections[0].regions.iter_mut().find(|r| r.id == "R") {
        region.body = RegionBody::Math { source: "R := 1/0".into() };
    }
    assert!(!check_case(&case, &broken).0.is_empty());
    Ok(())
}

fn set_source(doc: &mut Document, id: &str, source: &str) -> TestResult {
    let region = doc
        .sections
        .iter_mut()
        .flat_map(|s| &mut s.regions)
        .find(|r| r.id == id)
        .ok_or_else(|| format!("영역 {id} 없음"))?;
    region.body = RegionBody::Math { source: source.into() };
    Ok(())
}

/// 솔버의 ±5 % 로는 FE-03 의 전단항(−1.0097 %)이 빠져도 통과한다 — 패드 판정(pad_tol)은 잡아야 한다.
#[test]
fn regression_dropping_the_shear_term_fails_under_pad_tol() -> TestResult {
    let case = load_cases()?.into_iter().find(|c| c.id == "FE-03").ok_or("FE-03 없음")?;
    let mut doc = open(&case)?;
    assert!(check_case(&case, &doc).0.is_empty());
    set_source(&mut doc, "tip_deflection", "tip_deflection := bend")?;
    let (failures, _) = check_case(&case, &doc);
    assert_eq!(failures.len(), 1, "{failures:?}");
    assert!(failures[0].contains("FE-03 tip_deflection") && failures[0].contains("-1.0097"), "{}", failures[0]);
    assert!(case.refs[0].tol_rel.is_some_and(|t| t > 0.010098), "솔버 허용치로는 이 누락이 통과해야 이 시험이 뜻이 있다");
    Ok(())
}

/// 결과는 영역 id 로 읽으므로, 정의 이름만 틀린 문서(`pO :=`)도 실패해야 한다.
#[test]
fn regression_typo_in_defined_name_fails_even_if_region_id_is_kept() -> TestResult {
    let case = load_cases()?.into_iter().find(|c| c.id == "CT-01").ok_or("CT-01 없음")?;
    let mut doc = open(&case)?;
    set_source(&mut doc, "p0", "pO := 3*W_load/(2*π*a^2)")?;
    let (failures, _) = check_case(&case, &doc);
    assert!(failures.iter().any(|l| l.contains("정의 이름") && l.contains("pO") && l.contains("'p0'")), "{failures:?}");
    Ok(())
}
