//! W8-7 P5-LB2 — `library/beam/*.odpad` 보 계산 블록(블록 B1 위에서 도는 라이브러리 문서) 시험.
//! 문서를 실제 파일에서 읽어 인스턴스를 계산하고 인쇄 자릿수 허용오차로 견준다. 정답은 모두 손계산이며(식 → 숫자),
//! 교재에 인쇄된 값이 있는 것은 그 값이다: 예 11.1 y = −37.2 mm(Lord 외 11.1절, 아래 방향 음수 — 블록은 크기 37.2 mm), 예 9.4 |M_max| = 187.5 kN·m·S_min = 0.015625 m³(9장, 12 MPa 는 주어진 허용응력 σ_all). 구현값을 정답으로 쓰지 않는다.
use pad_core::{Document, RawSpec, Region, RegionBody, Value, evaluate_document};
use pad_units::UnitTable;
use std::path::Path;

const FILES: [&str; 4] = ["ss_uniform", "ss_center_point", "cantilever_end_point", "cantilever_uniform"];

fn load(file: &str) -> Document {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library/beam").join(format!("{file}.odpad"));
    let (doc, warnings) = pad_file::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(warnings.is_empty(), "{file}: 읽기 경고 {warnings:?}");
    doc
}

fn spec(inputs: &[(&str, &str)]) -> RawSpec {
    let object: serde_json::Map<String, serde_json::Value> = inputs.iter().map(|(k, v)| ((*k).to_owned(), serde_json::json!(v))).collect();
    RawSpec { fields: vec![("def".to_owned(), "\"def\"".to_owned()), ("inputs".to_owned(), serde_json::Value::Object(object).to_string())] }
}

/// 문서 계산 뒤 영역 `region` 의 Record 필드들.
fn fields_of(doc: &Document, region: &str) -> indexmap::IndexMap<String, Value> {
    let results = evaluate_document(doc, &(), &UnitTable::builtin());
    match results.regions.get(region).map(|e| e.value.clone()) {
        Some(Value::Record { fields, .. }) => fields,
        other => panic!("{region}: Record 아님 {other:?}"),
    }
}

/// 파일 문서의 예제 구역에 입력을 바꾼 인스턴스 `t` 를 더해 그 결과를 읽는다.
fn run_with(file: &str, inputs: &[(&str, &str)]) -> indexmap::IndexMap<String, Value> {
    let mut doc = load(file);
    let ex = doc.sections.iter_mut().find(|s| s.id == "ex").expect("예제 구역");
    ex.regions.push(Region { id: "t".into(), calc_on: true, body: RegionBody::Block(spec(inputs)), ..Default::default() });
    fields_of(&doc, "t")
}

fn si(fields: &indexmap::IndexMap<String, Value>, name: &str) -> f64 {
    match fields.get(name) {
        Some(Value::Quantity { v, .. }) => *v,
        other => panic!("{name}: 수가 아님 {other:?}"),
    }
}

fn code<'a>(fields: &'a indexmap::IndexMap<String, Value>, name: &str) -> &'a str {
    match fields.get(name) {
        Some(Value::Error { code, .. }) => code,
        other => panic!("{name}: 오류가 아님 {other:?}"),
    }
}

/// 상대 `rel` 안에서 같은가(정답 인쇄 자릿수의 반 단위가 rel 이 되도록 호출한다).
fn close(actual: f64, expected: f64, rel: f64) -> bool {
    (actual - expected).abs() <= rel * expected.abs()
}

fn assert_close(label: &str, actual: f64, expected: f64, rel: f64) {
    assert!(close(actual, expected, rel), "{label}: {actual} vs 손계산 {expected} (상대 허용 {rel})");
}

#[test]
fn golden_ss_uniform_textbook_example_11_1_midspan_deflection() {
    // Lord 외 예 11.1: L = 10 m, w = 20 kN/m, E = 200 GPa, I = 350e6 mm^4 → 인쇄 y = −37.2 mm(아래 방향 음수, 블록은 크기). 허용 = 마지막 인쇄 자리 반 단위 0.05 mm.
    let f = fields_of(&load("ss_uniform"), "ex1");
    let mm = si(&f, "delta_max") * 1000.0;
    assert!((mm - 37.2).abs() <= 0.05, "처짐 {mm} mm, 교재 인쇄 37.2 mm");
    // 손계산: R = wL/2 = 100 kN, M = wL²/8 = 250 kN·m, Z = I/c = 350e6 mm^4 / 175 mm = 2e-3 m³ → σ = 250e3/2e-3 = 125 MPa.
    assert_close("R", si(&f, "R"), 100e3, 1e-9);
    assert_close("M_max", si(&f, "M_max"), 250e3, 1e-9);
    assert_close("sigma_max", si(&f, "sigma_max"), 125e6, 1e-9);
}

#[test]
fn golden_ss_uniform_textbook_example_9_4_moment_and_stress() {
    // Lord 외 예 9.4: L = 10 m, w = 15 kN/m → 인쇄 |M_max| = 187.5 kN·m 와 S_min = 0.015625 m³. 12 MPa 는 주어진 허용응력 σ_all 이고
    // S_min = M/σ_all 이 인쇄됨 — 같은 관계 σ = M/S 를 거꾸로 확인(12e6 = 187.5e3 / 0.015625).
    let f = fields_of(&load("ss_uniform"), "ex2");
    assert_close("M_max", si(&f, "M_max"), 187.5e3, 1e-9);
    assert_close("sigma_max", si(&f, "sigma_max"), 12e6, 1e-9);
    assert_close("R", si(&f, "R"), 75e3, 1e-9);
}

#[test]
fn golden_hand_calculated_cases_for_the_other_three_tables() {
    // 단순지지·중앙 집중: P = 10 kN, L = 4 m, EI = 200e9·8e-5 = 1.6e7 N m², Z = 8e-5/0.1 = 8e-4 m³.
    let f = fields_of(&load("ss_center_point"), "ex1");
    assert_close("ss_p R", si(&f, "R"), 5e3, 1e-9);
    assert_close("ss_p M", si(&f, "M_max"), 10e3, 1e-9);
    assert_close("ss_p δ", si(&f, "delta_max"), 10e3 * 64.0 / (48.0 * 1.6e7), 1e-9);
    assert_close("ss_p σ", si(&f, "sigma_max"), 12.5e6, 1e-9);
    // 외팔·끝 집중: P = 1 kN, L = 2 m, EI = 200e9·1e-5 = 2e6, Z = 1e-5/0.05 = 2e-4.
    let f = fields_of(&load("cantilever_end_point"), "ex1");
    assert_close("cp R", si(&f, "R"), 1e3, 1e-9);
    assert_close("cp M", si(&f, "M_max"), 2e3, 1e-9);
    assert_close("cp δ", si(&f, "delta_max"), 1e3 * 8.0 / (3.0 * 2e6), 1e-9);
    assert_close("cp σ", si(&f, "sigma_max"), 10e6, 1e-9);
    // 외팔·등분포: w = 5 kN/m, L = 2 m, 같은 단면.
    let f = fields_of(&load("cantilever_uniform"), "ex1");
    assert_close("cw R", si(&f, "R"), 10e3, 1e-9);
    assert_close("cw M", si(&f, "M_max"), 10e3, 1e-9);
    assert_close("cw δ", si(&f, "delta_max"), 5e-3, 1e-9);
    assert_close("cw σ", si(&f, "sigma_max"), 50e6, 1e-9);
}

#[test]
fn regression_cross_check_between_cases_by_hand_ratios() {
    // 표 식 사이의 손 관계: 같은 EI·L 에서 외팔 끝 집중 δ = PL³/3EI 는 단순지지 중앙 집중 δ = PL³/48EI 의 16배(L 같고 P 같을 때).
    let ss = run_with("ss_center_point", &[("P", "1 kN"), ("L", "2 m"), ("E", "200 GPa"), ("I", "1e7 mm^4")]);
    let cp = run_with("cantilever_end_point", &[("P", "1 kN"), ("L", "2 m"), ("E", "200 GPa"), ("I", "1e7 mm^4")]);
    assert_close("16배", si(&cp, "delta_max"), 16.0 * si(&ss, "delta_max"), 1e-12);
    // 같은 w·L 에서 외팔 등분포 δ = wL⁴/8EI 는 단순지지 등분포 5wL⁴/384EI 의 48/5 배.
    let a = run_with("ss_uniform", &[("w", "5 kN/m"), ("L", "2 m"), ("E", "200 GPa"), ("I", "1e7 mm^4")]);
    let b = run_with("cantilever_uniform", &[("w", "5 kN/m"), ("L", "2 m"), ("E", "200 GPa"), ("I", "1e7 mm^4")]);
    assert_close("48/5배", si(&b, "delta_max"), 9.6 * si(&a, "delta_max"), 1e-12);
}

#[test]
fn edge_negative_load_flips_reaction_moment_and_deflection_but_not_stress_magnitude() {
    let f = run_with("ss_uniform", &[("w", "-20 kN/m"), ("L", "10 m"), ("E", "200 GPa"), ("I", "350e6 mm^4")]);
    assert_close("R", si(&f, "R"), -100e3, 1e-9);
    assert_close("M_max", si(&f, "M_max"), -250e3, 1e-9);
    assert!((si(&f, "delta_max") * 1000.0 + 37.2).abs() <= 0.05, "처짐 {}", si(&f, "delta_max"));
    assert_close("sigma_max", si(&f, "sigma_max"), 125e6, 1e-9);
    for file in ["ss_center_point", "cantilever_end_point"] {
        let f = run_with(file, &[("P", "-1 kN")]);
        assert!(si(&f, "R") < 0.0 && si(&f, "M_max") < 0.0 && si(&f, "delta_max") < 0.0 && si(&f, "sigma_max") > 0.0, "{file}: {f:?}");
    }
}

#[test]
fn edge_zero_or_negative_length_and_stiffness_are_errors_not_zeros() {
    for file in FILES {
        let load = if file.contains("uniform") { ("w", "5 kN/m") } else { ("P", "1 kN") };
        for bad in ["0 m", "-2 m"] {
            let f = run_with(file, &[load, ("L", bad)]);
            // 집중하중의 반력(P/2·P)은 지간을 쓰지 않아 L 이 틀려도 값이 나온다 — 나머지는 오류.
            for name in ["Lc", "M_max", "delta_max", "sigma_max"].into_iter().chain(file.contains("uniform").then_some("R")) {
                assert_eq!(code(&f, name), "division_by_zero", "{file} L = {bad} → {name}");
            }
        }
        let f = run_with(file, &[load, ("E", "0 GPa")]);
        assert_eq!(code(&f, "delta_max"), "division_by_zero", "{file} E = 0");
        assert!(si(&f, "R") != 0.0, "{file}: E 는 반력에 쓰이지 않는다");
        let f = run_with(file, &[load, ("c", "0 mm")]);
        assert_eq!(code(&f, "sigma_max"), "division_by_zero", "{file} c = 0");
    }
}

#[test]
fn edge_negative_section_and_double_negative_stiffness_are_errors_not_negative_stress() {
    // 고치기 전 결함(결함 찾기 1회차): c<0·Z<0 은 음수 응력으로, E<0 且 I<0 은 곱이 양수라 검사를 통과했다.
    for file in FILES {
        let load = if file.contains("uniform") { ("w", "5 kN/m") } else { ("P", "1 kN") };
        let f = run_with(file, &[load, ("c", "-50 mm")]);
        assert_eq!(code(&f, "sigma_max"), "division_by_zero", "{file} c < 0");
        let f = run_with(file, &[load, ("Z", "-0.002 m^3")]);
        assert_eq!(code(&f, "sigma_max"), "division_by_zero", "{file} Z < 0");
        let f = run_with(file, &[load, ("E", "-200 GPa"), ("I", "-350e6 mm^4")]);
        assert_eq!(code(&f, "delta_max"), "division_by_zero", "{file} E < 0 且 I < 0");
        assert!(si(&f, "R") != 0.0, "{file}: E·I 는 반력에 쓰이지 않는다");
    }
}

#[test]
fn edge_unit_mismatch_is_a_dimension_error() {
    // 입력 단위가 정의 줄(길이·힘/길이·압력 …)과 다르면 인스턴스 전체가 block_unit 오류다.
    for (file, name, text) in [
        ("ss_uniform", "w", "20 kN"),
        ("ss_uniform", "L", "3 s"),
        ("ss_uniform", "E", "200 mm"),
        ("ss_uniform", "I", "350 mm^2"),
        ("ss_center_point", "P", "10 kN/m"),
        ("cantilever_end_point", "c", "50 kg"),
        ("cantilever_uniform", "Z", "2 mm^2"),
    ] {
        let mut doc = load(file);
        let ex = doc.sections.iter_mut().find(|s| s.id == "ex").expect("예제 구역");
        ex.regions.push(Region { id: "t".into(), calc_on: true, body: RegionBody::Block(spec(&[(name, text)])), ..Default::default() });
        let results = evaluate_document(&doc, &(), &UnitTable::builtin());
        match results.regions.get("t").map(|e| &e.value) {
            Some(Value::Error { code, .. }) => assert_eq!(code, "block_unit", "{file} {name} = {text}"),
            other => panic!("{file} {name} = {text}: block_unit 오류가 아님 {other:?}"),
        }
    }
}

/// 문서 형식 규칙(식마다 출처, 적용 범위 글): 정의 구역의 수식 줄은 모두 메모가 있고, 식(`출처:`)은 URL 과 조회일을 달고, 글 영역에 적용 범위가 있다.
#[test]
fn regression_every_formula_line_carries_a_source_and_scope_is_written() {
    for file in FILES {
        let doc = load(file);
        let def = doc.sections.iter().find(|s| s.id == "def").expect("정의 구역");
        let mut formulas = 0;
        for r in &def.regions {
            match &r.body {
                RegionBody::Math { source } => {
                    let kind = ["입력:", "검사:", "출처:"].into_iter().find(|p| r.memo.starts_with(p));
                    assert!(kind.is_some(), "{file}/{}: 메모가 입력·검사·출처 중 하나로 시작해야 함: {source}", r.id);
                    if r.memo.starts_with("출처:") {
                        formulas += 1;
                        assert!(r.memo.contains("https://") && r.memo.contains("조회 2026-11-15"), "{file}/{}: 출처에 URL·조회일이 없음", r.id);
                    }
                }
                RegionBody::Text(body) => assert!(body.contains("적용 범위") && body.contains("미소 처짐") && body.contains("전단 변형"), "{file}: 글 영역에 적용 범위가 없음"),
                other => panic!("{file}/{}: 뜻밖의 영역 {other:?}", r.id),
            }
        }
        assert_eq!(formulas, 5, "{file}: 출처 식 5개(R·M_max·delta_max·Z·sigma_max)");
    }
}
