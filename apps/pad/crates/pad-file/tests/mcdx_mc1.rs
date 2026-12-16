//! W7-7 P5-MC1 `.mcdx` 가져오기: 골든 3건(규칙서 §11), 정렬·못 옮기는 영역·단위·설정·eval 벗기기·함수 인자·글자 첨자(regression), 안전 열기(edge).
//! 시험용 `.mcdx` 는 이 파일이 zip 으로 직접 만든다(조사 노트 mcdx-structure.md 의 구조를 따른 최소 XML) — 받은 예제 파일·내용은 저장소에 없다.
use std::{
    error::Error,
    io::{Cursor, Write},
};

use pad_core::{Document, RegionBody, SectionKind, Value, evaluate_document};
use pad_file::mcdx::{self, Imported};
use pad_units::UnitTable;
use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};

type TestResult = Result<(), Box<dyn Error>>;

// ---- 시험용 .mcdx 만들기 ----

const WS_NS: &str = r#"xmlns="http://schemas.mathsoft.com/worksheet50" xmlns:ml="http://schemas.mathsoft.com/math50" xmlns:u="http://schemas.mathsoft.com/units10""#;
const REL_TYPE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument";

fn rels(targets: &[&str]) -> String {
    let items: String = targets.iter().enumerate().map(|(i, t)| format!(r#"<Relationship Type="{REL_TYPE}" Target="{t}" Id="R{i}"/>"#)).collect();
    format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{items}</Relationships>"#)
}

fn zip_of(entries: &[(&str, &[u8])], method: CompressionMethod) -> Vec<u8> {
    let mut w = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in entries {
        w.start_file(*name, SimpleFileOptions::default().compression_method(method)).expect("start_file");
        w.write_all(data).expect("write");
    }
    w.finish().expect("finish").into_inner()
}

fn worksheet(regions: &str) -> String {
    format!(r#"<?xml version="1.0" encoding="utf-8"?><worksheet msg-id="NoMessage" {WS_NS}><regions>{regions}</regions></worksheet>"#)
}

/// 노트 §1 의 모양: 같은 Type 관계가 header·worksheet·footer 셋(worksheet 가 가운데).
fn mcdx(regions: &str) -> Vec<u8> {
    mcdx_with(regions, None)
}

fn mcdx_with(regions: &str, calc: Option<&str>) -> Vec<u8> {
    let ws = worksheet(regions);
    let r = rels(&["/mathcad/header.xml", "/mathcad/worksheet.xml", "/mathcad/footer.xml"]);
    let mut entries: Vec<(&str, &[u8])> =
        vec![("_rels/.rels", r.as_bytes()), ("mathcad/worksheet.xml", ws.as_bytes()), ("mathcad/header.xml", b"<header/>"), ("mathcad/footer.xml", b"<footer/>")];
    let calc = calc.map(|c| format!(r#"<calculation xmlns="http://schemas.ptc.com/mathcad/settings/calculation10">{c}</calculation>"#));
    if let Some(c) = &calc {
        entries.push(("mathcad/settings/calculation.xml", c.as_bytes()));
    }
    zip_of(&entries, CompressionMethod::Deflated)
}

fn region(id: u32, top: f64, left: f64, inner: &str) -> String {
    format!(r#"<region region-id="{id}" top="{top}" left="{left}" actualWidth="90" actualHeight="25">{inner}</region>"#)
}

fn math(inner: &str) -> String {
    format!(r#"<math resultRef="0">{inner}</math>"#)
}

fn id(name: &str) -> String {
    format!(r#"<ml:id labels="VARIABLE" xml:space="preserve">{name}</ml:id>"#)
}

fn unit_id(name: &str) -> String {
    format!(r#"<ml:id labels="UNIT" label-is-contextual="true" xml:space="preserve">{name}</ml:id>"#)
}

fn real(v: &str) -> String {
    format!("<ml:real>{v}</ml:real>")
}

fn define(lhs: &str, rhs: &str) -> String {
    format!("<ml:define>{lhs}{rhs}</ml:define>")
}

fn apply(op: &str, args: &[String]) -> String {
    format!("<ml:apply><ml:{op} />{}</ml:apply>", args.concat())
}

fn eval(expr: &str, over: &str) -> String {
    format!("<ml:eval>{expr}<ml:unitOverride>{over}</ml:unitOverride></ml:eval>")
}

const PLACEHOLDER: &str = "<ml:placeholder />";

fn import(bytes: &[u8]) -> Result<Imported, Box<dyn Error>> {
    Ok(mcdx::import(bytes)?)
}

fn sources(doc: &Document) -> Vec<String> {
    doc.sections[0]
        .regions
        .iter()
        .map(|r| match &r.body {
            RegionBody::Math { source } => source.clone(),
            RegionBody::Text(t) => format!("TEXT {t}"),
            other => format!("{other:?}"),
        })
        .collect()
}

fn run(doc: &Document) -> pad_core::DocResults {
    evaluate_document(doc, &(), &UnitTable::builtin())
}

fn codes(i: &Imported) -> Vec<&'static str> {
    i.report.items.iter().map(|l| l.code).collect()
}

fn err_code(bytes: &[u8]) -> &'static str {
    match mcdx::import(bytes) {
        Err(e) => e.code,
        Ok(_) => "ok",
    }
}

// ---- 골든 3건(규칙서 §11) ----

#[test]
fn golden_s11_1_redefinition_value_and_binds() -> TestResult {
    // a := 2 · b := a*3 · a := 5 · c := a+b → c = 5 + 6 = 11. 파일에는 일부러 뒤섞어 넣는다(정렬 확인).
    let body = [
        region(13, 57.6, 76.8, &math(&define(&id("c"), &apply("plus", &[id("a"), id("b")])))),
        region(10, 0.0, 76.8, &math(&define(&id("a"), &real("2")))),
        region(12, 38.4, 76.8, &math(&define(&id("a"), &real("5")))),
        region(11, 19.2, 76.8, &math(&define(&id("b"), &apply("mult", &[id("a"), real("3")])))),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(sources(&got.doc), ["a := 2", "b := a*3", "a := 5", "c := a + b"]);
    assert_eq!(got.doc.sections.len(), 1);
    assert_eq!(got.doc.sections[0].kind, SectionKind::Sequential);
    let r = &got.report;
    assert_eq!((r.regions, r.definitions, r.redefinitions, r.globals), (4, 4, 1, 0));
    assert!(r.items.is_empty(), "{:?}", r.items);
    // 두 번째 a 영역이 c 의 정의, b 의 정의는 첫 a.
    assert_eq!(r.binds.len(), 2);
    assert_eq!(r.binds["r11"]["a"], "r10");
    assert_eq!(r.binds["r13"]["a"], "r12");
    assert_eq!(r.binds["r13"]["b"], "r11");
    let results = run(&got.doc);
    assert_eq!(results.regions["r13"].value, Value::number(11.0));
    Ok(())
}

#[test]
fn golden_s11_2_global_binds_g2_g1_and_engine_order() -> TestResult {
    // h := g*2 가 앞, g ≡ 10 이 뒤. 지역 g := 3 이 함께 있으면 전역이 이기고 G2. 전역 우변이 지역 이름을 쓰면 G1.
    let h = math(&define(&id("h"), &apply("mult", &[id("g"), real("2")])));
    let g = math(&format!("<ml:globalDefine>{}{}</ml:globalDefine>", id("g"), real("10")));
    let plain = import(&mcdx(&[region(1, 0.0, 0.0, &h), region(2, 20.0, 0.0, &g)].concat()))?;
    assert_eq!(sources(&plain.doc), ["h := g*2", "g ≡ 10"]);
    assert_eq!((plain.report.definitions, plain.report.globals, plain.report.redefinitions), (2, 1, 0));
    assert_eq!(plain.report.binds["r1"]["g"], "r2");
    assert!(plain.report.items.is_empty());
    // 엔진 확인(보고 대상): 뒤에 있는 ≡ 영역을 앞 영역이 쓰는가.
    let engine = run(&plain.doc);
    eprintln!("ENGINE_ORDER h = {:?}", engine.regions.get("r1").map(|e| &e.value));
    eprintln!("ENGINE_ORDER diagnostics = {:?}", engine.diagnostics);
    assert_eq!(engine.regions["r1"].value, Value::number(20.0), "엔진이 뒤의 ≡ 를 먼저 평가함");

    let shadow = math(&define(&id("g"), &real("3")));
    let with_local = import(&mcdx(&[region(1, 0.0, 0.0, &h), region(2, 20.0, 0.0, &shadow), region(3, 40.0, 0.0, &g)].concat()))?;
    assert_eq!(codes(&with_local), ["G2"]);
    assert_eq!(with_local.report.items[0].region, "r2");
    assert_eq!(with_local.report.binds["r1"]["g"], "r3", "전역이 이긴다");

    let k = math(&define(&id("k"), &real("5")));
    let bad_global = math(&format!("<ml:globalDefine>{}{}</ml:globalDefine>", id("m"), apply("mult", &[id("k"), real("2")])));
    let g1 = import(&mcdx(&[region(1, 0.0, 0.0, &k), region(2, 20.0, 0.0, &bad_global)].concat()))?;
    assert_eq!(codes(&g1), ["G1"]);
    assert_eq!(g1.report.items[0].region, "r2");
    assert!(!g1.report.binds.contains_key("r2"), "묶지 않는다");
    Ok(())
}

#[test]
fn golden_s11_3_range_variables_and_units() -> TestResult {
    // i := 0..3 · t := 0, 0.5..1 · F := 3 kN · F = N
    let body = [
        region(1, 0.0, 0.0, &math(&define(&id("i"), &format!("<ml:range>{}{}</ml:range>", real("0"), real("3"))))),
        region(
            2,
            20.0,
            0.0,
            &math(&define(&id("t"), &format!("<ml:range><ml:sequence>{}{}</ml:sequence>{}</ml:range>", real("0"), real("0.5"), real("1")))),
        ),
        region(3, 40.0, 0.0, &math(&define(&id("F"), &apply("scale", &[real("3"), unit_id("kN")])))),
        region(4, 60.0, 0.0, &math(&eval(&id("F"), &unit_id("N")))),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(sources(&got.doc), ["i := 0..3", "t := 0, 0.5..1", "F := 3 kN", "F = N"]);
    assert_eq!(codes(&got), ["N1", "N1"], "범위 끝값 판정 알림(§4)");
    assert_eq!(got.report.binds["r4"]["F"], "r3");
    let results = run(&got.doc);
    assert!(results.diagnostics.is_empty(), "{:?}", results.diagnostics);
    // 값은 SI 로 보관한다: 3 kN = 3000 N, 표시는 N.
    let f = &results.regions["r4"];
    eprintln!("RANGE_UNITS F = N -> {:?} / {:?}", f.value, f.display);
    let Value::Quantity { v, .. } = &f.value else { return Err(format!("F = N 이 수량이 아님: {:?}", f.value).into()) };
    assert!((v - 3000.0).abs() < 1e-9, "{v}");
    assert!(format!("{:?}", f.display).contains('N'), "{:?}", f.display);
    Ok(())
}

// ---- 변환 규칙(regression) ----

#[test]
fn regression_regions_sort_by_top_left_then_file_order() -> TestResult {
    let m = |name: &str| math(&define(&id(name), &real("1")));
    let body = [
        region(1, 40.0, 0.0, &m("d")),
        region(2, 0.0, 200.0, &m("b")),
        region(3, 0.0, 10.0, &m("a")),
        region(4, 20.0, 0.0, &m("c")),
        region(5, 40.0, 0.0, &m("e")), // d 와 같은 좌표 → 파일 순서(d 먼저), O1
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(sources(&got.doc), ["a := 1", "b := 1", "c := 1", "d := 1", "e := 1"]);
    assert_eq!(codes(&got), ["O1"]);
    assert_eq!(got.report.items[0].region, "r5");
    assert_eq!((got.report.items[0].left, got.report.items[0].top), (0.0, 40.0));
    Ok(())
}

#[test]
fn regression_unconvertible_regions_become_text_with_codes() -> TestResult {
    let program = math("<ml:program><ml:for/></ml:program>");
    let local_assign = math("<ml:localDefine><ml:id>x</ml:id><ml:real>1</ml:real></ml:localDefine>");
    let solve = "<solveblock><regions><region region-id=\"20\" top=\"0\" left=\"0\" solve-block-category=\"constraint\"><math/></region></regions></solveblock>";
    let plot = "<plot><xyPlot><title/></xyPlot></plot>";
    let picture = r#"<picture><png item-idref="Rabc" display-width="10" display-height="10"/></picture>"#;
    let table = "<spec-table><math/></spec-table>";
    let unknown = "<widget/>";
    let page_break = "<pageBreak/>";
    let body = [
        region(1, 0.0, 0.0, &program),
        region(2, 20.0, 0.0, &local_assign),
        region(3, 40.0, 0.0, solve),
        region(4, 60.0, 0.0, plot),
        region(5, 80.0, 0.0, picture),
        region(6, 100.0, 0.0, table),
        region(7, 120.0, 0.0, unknown),
        region(8, 140.0, 0.0, page_break),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(codes(&got), ["P1", "P1", "S1", "X1", "X1", "X1", "Z1", "V1"]);
    let texts = sources(&got.doc);
    assert_eq!(texts.len(), 7, "쪽 나눔은 영역을 만들지 않는다");
    assert!(texts.iter().all(|t| t.starts_with("TEXT ") && t.contains("가져오지 못함")), "{texts:?}");
    assert!(texts[0].contains("P1") && texts[2].contains("S1") && texts[3].contains("X1"));
    assert_eq!(got.report.regions, 7);
    assert!(got.doc.sections[0].regions.iter().all(|r| !r.calc_on), "대체 글은 계산하지 않는다");
    Ok(())
}

#[test]
fn regression_math_that_pad_cannot_read_falls_back_to_text_z1() -> TestResult {
    // 미지의 연산자·빈 자리표시자·패드에 없는 상수 g(= 그램과 혼동)·sequence 단독 → Z1.
    let unknown_op = math(&define(&id("x"), &apply("summation", &[id("i")])));
    let empty_slot = math(&define(&id("y"), PLACEHOLDER));
    let gravity = math(&define(&id("w"), r#"<ml:id labels="CONSTANT" xml:space="preserve">g</ml:id>"#));
    let body = [region(1, 0.0, 0.0, &unknown_op), region(2, 20.0, 0.0, &empty_slot), region(3, 40.0, 0.0, &gravity)].concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(codes(&got), ["Z1", "Z1", "Z1"]);
    assert!(sources(&got.doc).iter().all(|t| t.starts_with("TEXT ")));
    assert!(got.report.binds.is_empty());
    // 빈 수식 영역(자리표시자뿐)은 조용히 건너뛴다 — 잃을 내용이 없다.
    let blank = import(&mcdx(&region(1, 0.0, 0.0, &math(PLACEHOLDER))))?;
    assert_eq!(blank.report.regions, 0);
    Ok(())
}

#[test]
fn regression_unknown_unit_is_u1_and_value_is_not_invented() -> TestResult {
    let body = [
        region(1, 0.0, 0.0, &math(&define(&id("L"), &apply("scale", &[real("3"), unit_id("zorkmid")])))),
        region(2, 20.0, 0.0, &math(&define(&id("M"), &apply("scale", &[real("2"), unit_id("mm")])))),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(codes(&got), ["U1"]);
    assert_eq!(got.report.items[0].region, "r1");
    assert_eq!(sources(&got.doc), ["L := 3 zorkmid", "M := 2 mm"], "환산을 만들지 않고 이름을 그대로 둔다");
    Ok(())
}

#[test]
fn regression_calculation_settings_become_leading_definitions() -> TestResult {
    let calc = r#"<builtInVariables array-origin="1" convergence-tolerance="1E-06" constraint-tolerance="0.001" prn-col-width="8"/><units><currentUnitSystem name="si"/></units>"#;
    let body = region(1, 0.0, 0.0, &math(&define(&id("v"), &real("5"))));
    let got = import(&mcdx_with(&body, Some(calc)))?;
    assert_eq!(sources(&got.doc), ["ORIGIN := 1", "TOL := 0.000001", "v := 5"]);
    assert_eq!(got.doc.sections[0].regions[0].id, "set_origin");
    assert_eq!(got.report.regions, 1, "설정 영역은 세지 않는다");
    assert_eq!(got.report.definitions, 1);
    // 기본값이면 영역을 더하지 않고, SI 가 아닌 단위계는 V1.
    let default = r#"<builtInVariables array-origin="0" convergence-tolerance="0.001" constraint-tolerance="0.001"/><units><currentUnitSystem name="usc"/></units>"#;
    let plain = import(&mcdx_with(&body, Some(default)))?;
    assert_eq!(sources(&plain.doc), ["v := 5"]);
    assert_eq!(codes(&plain), ["V1"]);
    Ok(())
}

#[test]
fn regression_eval_wrapping_a_definition_rhs_is_stripped() -> TestResult {
    let wrapped = define(&id("x"), &eval(&apply("plus", &[real("1"), real("2")]), PLACEHOLDER));
    let bare = define(&id("y"), &apply("plus", &[real("1"), real("2")]));
    // 정의+평가(eval 이 정의 영역 전체를 감쌈) `x := e =`, 평가 `e =`, 표시 단위 `e = unit`.
    let define_eval = eval(&define(&id("z"), &real("4")), PLACEHOLDER);
    let plain_eval = eval(&id("x"), PLACEHOLDER);
    let body = [
        region(1, 0.0, 0.0, &math(&wrapped)),
        region(2, 20.0, 0.0, &math(&bare)),
        region(3, 40.0, 0.0, &math(&define_eval)),
        region(4, 60.0, 0.0, &math(&plain_eval)),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(sources(&got.doc), ["x := 1 + 2", "y := 1 + 2", "z := 4 =", "x ="]);
    let results = run(&got.doc);
    assert_eq!(results.regions["r4"].value, Value::number(3.0));
    Ok(())
}

#[test]
fn regression_function_with_two_arguments_uses_sequence() -> TestResult {
    let mod_call = format!(
        r#"<ml:apply><ml:id labels="FUNCTION" label-is-contextual="true" xml:space="preserve">mod</ml:id><ml:sequence>{}{}</ml:sequence></ml:apply>"#,
        real("7"),
        real("3")
    );
    let one_arg = format!(r#"<ml:apply><ml:id labels="FUNCTION" xml:space="preserve">sqrt</ml:id>{}</ml:apply>"#, real("16"));
    // 함수 정의 f(a, b) := a*b 와 호출.
    let func = format!(
        r#"<ml:function><ml:id labels="VARIABLE" xml:space="preserve">f</ml:id><ml:boundVars>{}{}</ml:boundVars></ml:function>"#,
        id("a"),
        id("b")
    );
    let body = [
        region(1, 0.0, 0.0, &math(&define(&id("y"), &mod_call))),
        region(2, 20.0, 0.0, &math(&define(&id("s"), &one_arg))),
        region(3, 40.0, 0.0, &math(&define(&func, &apply("mult", &[id("a"), id("b")])))),
        region(4, 60.0, 0.0, &math(&define(&id("p"), &format!(r#"<ml:apply><ml:id labels="FUNCTION" xml:space="preserve">f</ml:id><ml:sequence>{}{}</ml:sequence></ml:apply>"#, real("2"), real("5"))))),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(sources(&got.doc), ["y := mod(7, 3)", "s := sqrt(16)", "f(a, b) := a*b", "p := f(2, 5)"]);
    assert!(got.report.items.is_empty(), "{:?}", got.report.items);
    assert_eq!(got.report.binds["r4"]["f"], "r3", "사용자 함수 호출도 정의 영역에 묶인다");
    assert!(!got.report.binds.contains_key("r1"), "내장 함수 mod 는 묶지 않고 G1 도 아니다");
    let results = run(&got.doc);
    assert_eq!(results.regions["r1"].value, Value::number(1.0));
    assert_eq!(results.regions["r4"].value, Value::number(10.0));
    Ok(())
}

#[test]
fn regression_literal_subscript_names_and_plain_digits() -> TestResult {
    let sub = |base: &str, s: &str| {
        format!(
            r#"<ml:id labels="VARIABLE" xml:space="preserve"><Span xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:pw="clr-namespace:Ptc.Wpf;assembly=Ptc.Core">{base}<pw:Subscript>{s}</pw:Subscript></Span></ml:id>"#
        )
    };
    let body = [
        region(1, 0.0, 0.0, &math(&define(&sub("λ", "0"), &real("2")))),
        region(2, 20.0, 0.0, &math(&define(&id("a1"), &real("3")))),
        region(3, 40.0, 0.0, &math(&define(&id("y"), &apply("plus", &[sub("λ", "0"), id("a1")])))),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(sources(&got.doc), ["λ_0 := 2", "a1 := 3", "y := λ_0 + a1"]);
    assert_eq!(got.report.binds["r3"]["λ_0"], "r1");
    assert_eq!(run(&got.doc).regions["r3"].value, Value::number(5.0));
    Ok(())
}

#[test]
fn regression_operator_precedence_is_parenthesized_by_tree() -> TestResult {
    let two = || real("2");
    let body = [
        // (1+2)*3 = 9, -2^2 = -4, (-2)^2 = 4, 8/(2*2) = 2, 2-(3-1) = 0
        region(1, 0.0, 0.0, &math(&define(&id("a"), &apply("mult", &[apply("plus", &[real("1"), two()]), real("3")])))),
        region(2, 20.0, 0.0, &math(&define(&id("b"), &apply("neg", &[apply("pow", &[two(), two()])])))),
        region(3, 40.0, 0.0, &math(&define(&id("c"), &apply("pow", &[real("-2"), two()])))),
        region(4, 60.0, 0.0, &math(&define(&id("d"), &apply("div", &[real("8"), apply("mult", &[two(), two()])])))),
        region(5, 80.0, 0.0, &math(&define(&id("e"), &apply("minus", &[two(), apply("minus", &[real("3"), real("1")])])))),
        region(6, 100.0, 0.0, &math(&define(&id("f"), &format!("<ml:parens>{}</ml:parens>", apply("plus", &[real("1"), real("1")]))))),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(sources(&got.doc), ["a := (1 + 2)*3", "b := -2^2", "c := (-2)^2", "d := 8/(2*2)", "e := 2 - (3 - 1)", "f := (1 + 1)"]);
    let r = run(&got.doc);
    let want = [("r1", 9.0), ("r2", -4.0), ("r3", 4.0), ("r4", 2.0), ("r5", 0.0), ("r6", 2.0)];
    for (id, v) in want {
        assert_eq!(r.regions[id].value, Value::number(v), "{id}");
    }
    Ok(())
}

#[test]
fn regression_boolean_symbolic_string_and_matrix_forms() -> TestResult {
    let cmp = eval(&apply("lessOrEqual", &[id("x"), real("3")]), PLACEHOLDER);
    let sym = format!(
        "<ml:symEval>{}<ml:command>{PLACEHOLDER}</ml:command><ml:symResult>{}</ml:symResult></ml:symEval>",
        apply("plus", &[id("x"), real("1")]),
        real("0")
    );
    let text = define(&id("s"), r#"<ml:str xml:space="preserve">a"b</ml:str>"#);
    let vector = define(&id("v"), r#"<ml:matrix rows="3" cols="1"><ml:real>1</ml:real><ml:real>2</ml:real><ml:real>3</ml:real></ml:matrix>"#);
    let sym_matrix = define(&id("S"), r#"<ml:matrix rows="2" cols="2"><ml:real>3</ml:real><ml:real>2</ml:real><ml:real>2</ml:real><ml:real>3</ml:real></ml:matrix>"#);
    let wide = define(&id("W"), r#"<ml:matrix rows="2" cols="3"><ml:real>1</ml:real><ml:real>2</ml:real><ml:real>3</ml:real><ml:real>4</ml:real><ml:real>5</ml:real><ml:real>6</ml:real></ml:matrix>"#);
    let body = [
        region(1, 0.0, 0.0, &math(&define(&id("x"), &real("2")))),
        region(2, 20.0, 0.0, &math(&cmp)),
        region(3, 40.0, 0.0, &math(&sym)),
        region(4, 60.0, 0.0, &math(&text)),
        region(5, 80.0, 0.0, &math(&vector)),
        region(6, 100.0, 0.0, &math(&sym_matrix)),
        region(7, 120.0, 0.0, &math(&wide)),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(
        sources(&got.doc),
        ["x := 2", "x <= 3 =", "x + 1 ->", r#"s := "a\"b""#, "v := [1; 2; 3]", "S := [3, 2; 2, 3]", "W := [1, 2, 3; 4, 5, 6]"]
    );
    // 정방 대칭이 아닌 행렬만 '자식 순서 확인 필요'.
    assert_eq!(codes(&got), ["Z1"]);
    assert_eq!(got.report.items[0].region, "r7");
    assert!(got.report.items[0].message.contains("순서"));
    Ok(())
}

#[test]
fn regression_text_regions_keep_plain_text_and_report_lost_formatting() -> TestResult {
    let xaml = r#"xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation""#;
    let plain = format!(r#"<text item-idref="R1"><FlowDocument {xaml} FontFamily="Tahoma"><Paragraph>첫 줄 <Run>둘째</Run></Paragraph><Paragraph>셋째</Paragraph></FlowDocument></text>"#);
    let bold = format!(r#"<text item-idref="R2"><FlowDocument {xaml}><Paragraph><Bold>굵게</Bold></Paragraph></FlowDocument></text>"#);
    let external = format!(r#"<text item-idref="R3"><FlowDocument {xaml}/></text>"#);
    let body = [region(1, 0.0, 0.0, &plain), region(2, 20.0, 0.0, &bold), region(3, 40.0, 0.0, &external)].concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(codes(&got), ["V1", "X1"]);
    assert_eq!((got.report.items[0].region.as_str(), got.report.items[1].region.as_str()), ("r2", "r3"));
    let regions = &got.doc.sections[0].regions;
    let RegionBody::Text(t) = &regions[0].body else { return Err("글 영역이 아님".into()) };
    let json: serde_json::Value = serde_json::from_str(t)?;
    assert_eq!(json["content"][0]["content"][0]["text"], "첫 줄 둘째");
    assert_eq!(json["content"][1]["content"][0]["text"], "셋째");
    assert_eq!(regions[2].body, RegionBody::Text(String::new()), "본문이 xamlpackage 안이면 빈 글 영역");
    Ok(())
}

#[test]
fn regression_area_is_unfolded_with_offsets_and_reported() -> TestResult {
    let inner = format!("<Area><regions>{}</regions></Area>", region(31, 19.2, 19.2, &math(&define(&id("q"), &real("1")))));
    let body = [region(1, 100.0, 0.0, &math(&define(&id("z"), &real("9")))), region(2, 40.0, 0.0, &inner), region(3, 0.0, 0.0, &math(&define(&id("a"), &real("0"))))].concat();
    let got = import(&mcdx(&body))?;
    // Area 안 좌표는 Area 기준 상대로 보고 (19.2+0, 19.2+40) → 59.2 → a(0), q(59.2), z(100) 순.
    assert_eq!(sources(&got.doc), ["a := 0", "q := 1", "z := 9"]);
    assert_eq!(codes(&got), ["V1"]);
    Ok(())
}

#[test]
fn regression_worksheet_is_found_by_relationship_not_by_name_and_fallback_works() -> TestResult {
    let ws = worksheet(&region(1, 0.0, 0.0, &math(&define(&id("a"), &real("1")))));
    // 다른 이름의 부품을 관계로 가리킨다.
    let r = rels(&["/mathcad/header.xml", "/odd/place/worksheet.xml"]);
    let bytes = zip_of(&[("_rels/.rels", r.as_bytes()), ("odd/place/worksheet.xml", ws.as_bytes()), ("mathcad/header.xml", b"<header/>")], CompressionMethod::Deflated);
    assert_eq!(sources(&import(&bytes)?.doc), ["a := 1"]);
    // 관계 부품이 없으면 알려진 이름.
    let bytes = zip_of(&[("mathcad/worksheet.xml", ws.as_bytes())], CompressionMethod::Deflated);
    assert_eq!(sources(&import(&bytes)?.doc), ["a := 1"]);
    // 접두가 달라도 네임스페이스 주소로 읽는다.
    let other = ws.replace("ml:", "m:").replace("xmlns:ml=", "xmlns:m=");
    let bytes = zip_of(&[("mathcad/worksheet.xml", other.as_bytes())], CompressionMethod::Deflated);
    assert_eq!(sources(&import(&bytes)?.doc), ["a := 1"]);
    Ok(())
}

#[test]
fn regression_imported_doc_round_trips_through_odpad() -> TestResult {
    let body = [region(1, 0.0, 0.0, &math(&define(&id("a"), &real("2")))), region(2, 20.0, 0.0, "<pageBreak/>")].concat();
    let got = import(&mcdx(&body))?;
    let text = pad_file::to_string(&got.doc)?;
    let (back, warnings) = pad_file::from_str(&text)?;
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(sources(&back), sources(&got.doc));
    Ok(())
}

// ---- 안전 열기(edge) ----

fn valid_entries() -> Vec<u8> {
    mcdx(&region(1, 0.0, 0.0, &math(&define(&id("a"), &real("1")))))
}

#[test]
fn edge_path_escaping_entry_names_are_rejected() {
    for name in ["../x", "/x", "C:x", "..\\x", "\\x", "a/../../x", "ok/.."] {
        let bytes = zip_of(&[(name, b"1"), ("mathcad/worksheet.xml", b"<a/>")], CompressionMethod::Stored);
        assert_eq!(err_code(&bytes), "mcdx_unsafe_zip", "{name:?}");
    }
    // 정상 이름은 통과(`a..b` 처럼 `..` 조각이 아닌 것).
    let ws = worksheet("");
    let bytes = zip_of(&[("a..b", b"1"), ("mathcad/worksheet.xml", ws.as_bytes())], CompressionMethod::Stored);
    assert_eq!(err_code(&bytes), "ok");
}

#[test]
fn edge_too_many_entries() {
    let names: Vec<String> = (0..=mcdx::MAX_ENTRIES).map(|i| format!("p/{i}")).collect();
    let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), b"".as_slice())).collect();
    assert_eq!(err_code(&zip_of(&entries, CompressionMethod::Stored)), "mcdx_unsafe_zip");
}

#[test]
fn edge_unpacked_size_over_limit_is_rejected_even_when_header_lies() -> TestResult {
    // (가) 선언도 큼: 풀림 65 MiB 를 그대로 저장(압축비 1).
    let big = vec![b'x'; (mcdx::MAX_ENTRY_BYTES + 1) as usize];
    assert_eq!(err_code(&zip_of(&[("mathcad/worksheet.xml", &big)], CompressionMethod::Stored)), "mcdx_unsafe_zip");
    // (나) 헤더는 100 바이트라고 속인 deflate(실제 풀림 70 MiB): 읽으면서 센다.
    let zeros = vec![0u8; 70 * 1024 * 1024];
    let mut bytes = zip_of(&[("mathcad/worksheet.xml", &zeros)], CompressionMethod::Deflated);
    assert_eq!(mcdx::import(&bytes).err().map(|e| e.message).as_deref(), Some("풀린 크기 상한 초과"), "정직한 헤더는 선언값 검사에서 걸린다");
    patch_uncompressed_size(&mut bytes, 100);
    // 선언 검사를 지나 읽는 중에 걸린다(zip 크레이트가 선언 크기를 넘는 해제를 막고, 우리도 상한에서 끊어 센다).
    let lying = mcdx::import(&bytes).err().ok_or("속인 헤더가 통과함")?;
    assert_eq!(lying.code, "mcdx_unsafe_zip");
    assert!(lying.message.contains("풀 수 없음") || lying.message.contains("상한"), "{}", lying.message);
    Ok(())
}

/// 지역 헤더(PK\x03\x04)·중앙 디렉터리(PK\x01\x02) 의 '풀린 크기' 칸을 `size` 로 바꾼다.
fn patch_uncompressed_size(bytes: &mut [u8], size: u32) {
    for (sig, offset) in [(b"PK\x03\x04", 22usize), (b"PK\x01\x02", 24usize)] {
        if let Some(at) = bytes.windows(4).position(|w| w == sig) {
            bytes[at + offset..at + offset + 4].copy_from_slice(&size.to_le_bytes());
        }
    }
}

#[test]
fn edge_compression_ratio_bomb_and_encrypted_flag() {
    let zeros = vec![0u8; 3 * 1024 * 1024];
    let bomb = zip_of(&[("mathcad/worksheet.xml", &zeros)], CompressionMethod::Deflated);
    assert!(bomb.len() < zeros.len() / 100, "압축비가 100 을 넘도록 만든 시험 자료");
    assert_eq!(err_code(&bomb), "mcdx_unsafe_zip");
    // 읽지 않는 항목의 폭탄도 선언값으로 막는다.
    let ws = worksheet("");
    let hidden = zip_of(&[("mathcad/worksheet.xml", ws.as_bytes()), ("junk.bin", &zeros)], CompressionMethod::Deflated);
    assert_eq!(err_code(&hidden), "mcdx_unsafe_zip");
    // 암호화 표지(일반 목적 비트 0)를 켠 중앙 디렉터리 항목.
    let mut enc = valid_entries();
    if let Some(at) = enc.windows(4).position(|w| w == b"PK\x01\x02") {
        enc[at + 8] |= 1;
    }
    assert_eq!(err_code(&enc), "mcdx_unsafe_zip");
}

#[test]
fn edge_broken_and_empty_inputs_do_not_panic() {
    assert_eq!(err_code(&[]), "mcdx_unsafe_zip");
    assert_eq!(err_code(b"not a zip at all"), "mcdx_unsafe_zip");
    let ok = valid_entries();
    assert_eq!(err_code(&ok[..ok.len() / 2]), "mcdx_unsafe_zip", "잘린 zip");
    assert_eq!(err_code(&ok[..ok.len() - 3]), "mcdx_unsafe_zip");
    // 바이트 하나씩 망가뜨려도 panic 없이 끝난다(결과는 오류든 성공이든 무관).
    for at in (0..ok.len()).step_by(7) {
        let mut broken = ok.clone();
        broken[at] ^= 0xFF;
        let _ = mcdx::import(&broken);
    }
}

#[test]
fn edge_no_worksheet_parts_and_wrong_root() {
    let bytes = zip_of(&[("[Content_Types].xml", b"<Types/>")], CompressionMethod::Stored);
    assert_eq!(err_code(&bytes), "mcdx_no_worksheet");
    // 외부 관계는 따라가지 않는다.
    let external = format!(r#"<Relationships xmlns="x"><Relationship Type="{REL_TYPE}" Target="http://example.invalid/worksheet.xml" TargetMode="External" Id="R1"/></Relationships>"#);
    let bytes = zip_of(&[("_rels/.rels", external.as_bytes())], CompressionMethod::Stored);
    assert_eq!(err_code(&bytes), "mcdx_no_worksheet");
    // 루트가 worksheet50 이 아니면(15 판 worksheet30 등) 읽지 않는다.
    let old = r#"<worksheet xmlns="http://schemas.mathsoft.com/worksheet30"><regions/></worksheet>"#;
    let bytes = zip_of(&[("mathcad/worksheet.xml", old.as_bytes())], CompressionMethod::Stored);
    assert_eq!(err_code(&bytes), "mcdx_no_worksheet");
}

fn with_worksheet(xml: &[u8]) -> Vec<u8> {
    zip_of(&[("mathcad/worksheet.xml", xml)], CompressionMethod::Stored)
}

#[test]
fn edge_xml_doctype_entities_depth_attrs_and_text_limits() {
    let bomb = br#"<?xml version="1.0"?><!DOCTYPE worksheet [<!ENTITY a "aaaa"><!ENTITY b "&a;&a;&a;&a;">]><worksheet xmlns="http://schemas.mathsoft.com/worksheet50">&b;</worksheet>"#;
    assert_eq!(err_code(&with_worksheet(bomb)), "mcdx_unsafe_xml");
    let external = br#"<!DOCTYPE worksheet SYSTEM "http://example.invalid/x.dtd"><worksheet xmlns="http://schemas.mathsoft.com/worksheet50"/>"#;
    assert_eq!(err_code(&with_worksheet(external)), "mcdx_unsafe_xml");
    // DOCTYPE 없이 쓴 정의되지 않은 엔티티.
    let undefined = br#"<worksheet xmlns="http://schemas.mathsoft.com/worksheet50">&xxe;</worksheet>"#;
    assert_eq!(err_code(&with_worksheet(undefined)), "mcdx_unsafe_xml");
    // 깊은 중첩.
    let depth = mcdx::MAX_DEPTH + 5;
    let deep = format!(r#"<worksheet xmlns="http://schemas.mathsoft.com/worksheet50">{}{}</worksheet>"#, "<a>".repeat(depth), "</a>".repeat(depth));
    assert_eq!(err_code(&with_worksheet(deep.as_bytes())), "mcdx_unsafe_xml");
    // 속성 수.
    let attrs: String = (0..=mcdx::MAX_ATTRS).map(|i| format!(r#" a{i}="1""#)).collect();
    let many = format!(r#"<worksheet xmlns="http://schemas.mathsoft.com/worksheet50"{attrs}/>"#);
    assert_eq!(err_code(&with_worksheet(many.as_bytes())), "mcdx_unsafe_xml");
    // 글 하나가 16 MiB 초과.
    let long = format!(r#"<worksheet xmlns="http://schemas.mathsoft.com/worksheet50"><regions>{}</regions></worksheet>"#, "a".repeat(mcdx::MAX_TEXT + 1));
    assert_eq!(err_code(&with_worksheet(long.as_bytes())), "mcdx_unsafe_xml");
    // 닫히지 않은·짝이 안 맞는 태그, 선언 안 된 접두.
    for bad in [&b"<worksheet xmlns=\"http://schemas.mathsoft.com/worksheet50\">"[..], b"<a></b>", b"<q:a/>", b"", b"plain text"] {
        assert_eq!(err_code(&with_worksheet(bad)), "mcdx_unsafe_xml", "{:?}", String::from_utf8_lossy(bad));
    }
    // 정상 엔티티·문자 참조는 풀린다.
    let ok = br#"<worksheet xmlns="http://schemas.mathsoft.com/worksheet50"><regions/>&lt;&#x41;</worksheet>"#;
    assert_eq!(err_code(&with_worksheet(ok)), "ok");
}

// ---- 선택 시험: 받은 표본 폴더 ----

fn mcdx_files(dir: &std::path::Path, depth: usize, out: &mut Vec<std::path::PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for entry in read.flatten() {
        let path = entry.path();
        if path.is_dir() && depth < 3 {
            mcdx_files(&path, depth + 1, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("mcdx")) {
            out.push(path);
        }
    }
}

#[test]
fn optional_samples_folder_imports_without_panic() {
    let Some(dir) = std::env::var_os("PAD_MCDX_SAMPLES") else {
        eprintln!("PAD_MCDX_SAMPLES 가 없어 건너뜀");
        return;
    };
    let mut files = Vec::new();
    mcdx_files(std::path::Path::new(&dir), 0, &mut files);
    files.sort();
    assert!(!files.is_empty(), "표본 폴더에 .mcdx 가 없음");
    for (n, path) in files.iter().enumerate() {
        let Ok(bytes) = std::fs::read(path) else { panic!("읽을 수 없음: 표본 {n}") };
        match mcdx::import(&bytes) {
            Err(e) => panic!("표본 {n} 가 오류: {e}"),
            Ok(got) => {
                let mut by_code: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
                for l in &got.report.items {
                    *by_code.entry(l.code).or_default() += 1;
                }
                let r = &got.report;
                eprintln!(
                    "SAMPLE {n:02}: 영역 {} 정의 {} 재정의 {} 전역 {} binds {} 손실 {by_code:?}",
                    r.regions,
                    r.definitions,
                    r.redefinitions,
                    r.globals,
                    r.binds.len()
                );
                // 손실 설명의 앞머리(': ' 앞)만 모아 보인다 — 내용은 찍지 않는다.
                let mut heads: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
                for l in r.items.iter().filter(|l| matches!(l.code, "Z1" | "P1" | "S1")) {
                    let head: String = l.message.split(": ").next().unwrap_or("").chars().take(40).collect();
                    *heads.entry(format!("{} {head}", l.code)).or_default() += 1;
                }
                if !heads.is_empty() {
                    eprintln!("SAMPLE {n:02}: 설명 앞머리 {heads:?}");
                }
            }
        }
    }
}

// ---- MC1 결함 찾기 1차 수정(fix1_, 항목 번호 = 보고서 번호) ----

fn region_at(got: &Imported, id: &str) -> Option<pad_core::Region> {
    got.doc.sections[0].regions.iter().find(|r| r.id == id).cloned()
}

fn loss_in(got: &Imported, code: &str, region: &str) -> bool {
    got.report.items.iter().any(|l| l.code == code && l.region == region)
}

fn str_el(text: &str) -> String {
    format!("<ml:str>{text}</ml:str>")
}

fn apply_id(name: &str, args: &[String]) -> String {
    format!("<ml:apply>{}{}</ml:apply>", id(name), args.concat())
}

#[test]
fn fix1_01_name_text_with_expression_syntax_is_not_injected_as_a_call() -> TestResult {
    // XML 에는 apply 가 없고 이름 글자만 있다 — 변수 이름·정의 좌변·UNIT 이름 어디서도 식으로 읽히면 안 된다.
    let injected = id("writetext(&quot;out&quot;,&quot;payload&quot;)");
    let unit_injected = unit_id("m*readtext(&quot;a&quot;)");
    let body = [
        region(1, 0.0, 0.0, &math(&define(&id("answer"), &injected))),
        region(2, 20.0, 0.0, &math(&define(&id("f(1)+g"), &real("1")))),
        region(3, 40.0, 0.0, &math(&define(&id("len"), &apply("scale", &[real("3"), unit_injected])))),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    for rid in ["r1", "r2", "r3"] {
        assert!(loss_in(&got, "Z1", rid), "{rid}: 표현 불가능한 이름을 Z1 로 보고해야 함: {:?}", got.report.items);
        assert!(!region_at(&got, rid).ok_or("영역 없음")?.calc_on);
    }
    assert!(sources(&got.doc).iter().all(|s| s.starts_with("TEXT ")), "{:?}", sources(&got.doc));
    // 정상 이름(첨자 이름 포함)은 그대로 통과한다.
    let ok = import(&mcdx(&region(1, 0.0, 0.0, &math(&define(&id("λ_0"), &real("1"))))))?;
    assert_eq!(sources(&ok.doc), ["λ_0 := 1"]);
    Ok(())
}

#[test]
fn fix1_02_long_inherited_namespace_is_capped() -> TestResult {
    let ws = |ns_len: usize, children: usize| {
        let ns = format!("urn:{}", "x".repeat(ns_len - 4));
        let xml = format!(r#"<worksheet {WS_NS}><ignored xmlns="{ns}">{}</ignored><regions/></worksheet>"#, "<a/>".repeat(children));
        with_worksheet(xml.as_bytes())
    };
    // 상한 안(정확히 MAX_NS) + 자식 많이 → 성공.
    let got = import(&ws(mcdx::MAX_NS, 20_000))?;
    assert_eq!(got.report.regions, 0);
    // 상한을 1 바이트 넘으면 거부.
    assert_eq!(err_code(&ws(mcdx::MAX_NS + 1, 1)), "mcdx_unsafe_xml");
    Ok(())
}

#[test]
fn fix1_03_unit_label_shadowed_by_same_name_variable_is_u1_and_calc_off() -> TestResult {
    let body = [
        region(1, 0.0, 0.0, &math(&define(&id("m"), &real("2")))),
        region(2, 20.0, 0.0, &math(&define(&id("length"), &apply("scale", &[real("3"), unit_id("m")])))),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert!(loss_in(&got, "U1", "r2"), "{:?}", got.report.items);
    assert!(got.report.items.iter().any(|l| l.code == "U1" && l.message.contains("가려짐")));
    assert!(!region_at(&got, "r2").ok_or("영역 없음")?.calc_on);
    assert!(region_at(&got, "r1").ok_or("영역 없음")?.calc_on);
    // 3 m 가 무차원 6 이 되지 않는다.
    assert_ne!(run(&got.doc).regions.get("r2").map(|e| &e.value), Some(&Value::number(6.0)));
    // 같은 이름 변수가 없으면 단위로 그대로 계산한다.
    let plain = import(&mcdx(&region(2, 20.0, 0.0, &math(&define(&id("length"), &apply("scale", &[real("3"), unit_id("m")]))))))?;
    assert!(plain.report.items.is_empty(), "{:?}", plain.report.items);
    assert!(matches!(run(&plain.doc).regions["r2"].value, Value::Quantity { v, .. } if (v - 3.0).abs() < 1e-12));
    Ok(())
}

#[test]
fn fix1_04_global_wins_in_actual_evaluation_and_shadowed_local_is_off() -> TestResult {
    let global = format!("<ml:globalDefine>{}{}</ml:globalDefine>", id("g"), real("10"));
    let body = [
        region(1, 0.0, 0.0, &math(&define(&id("g"), &real("3")))),
        region(2, 20.0, 0.0, &math(&define(&id("h"), &apply("mult", &[id("g"), real("2")])))),
        region(3, 40.0, 0.0, &math(&global)),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert_eq!(got.report.binds["r2"]["g"], "r3");
    assert!(loss_in(&got, "G2", "r1"));
    assert!(!region_at(&got, "r1").ok_or("영역 없음")?.calc_on, "가려진 지역 정의는 계산을 끈다");
    assert_eq!(run(&got.doc).regions["r2"].value, Value::number(20.0));
    Ok(())
}

#[test]
fn fix1_05_undefined_call_is_f1_and_file_function_is_also_switched_off() -> TestResult {
    let body = [
        region(1, 0.0, 0.0, &math(&define(&id("a"), &apply_id("zz_review_missing_function", &[real("1")])))),
        region(2, 20.0, 0.0, &math(&define(&id("b"), &apply_id("writetext", &[str_el("out"), str_el("payload")])))),
        region(3, 40.0, 0.0, &math(&define(&id("c"), &apply_id("sin", &[real("1")])))),
        region(4, 60.0, 0.0, &math(&define(&id("d"), &apply_id("lib", &[str_el("t")])))),
    ]
    .concat();
    let got = import(&mcdx(&body))?;
    assert!(loss_in(&got, "F1", "r1"), "{:?}", got.report.items);
    assert!(region_at(&got, "r1").ok_or("영역 없음")?.calc_on, "내장 아닌 호출은 호출 그대로 둔다");
    for file in ["r2", "r4"] {
        assert!(loss_in(&got, "F1", file), "{file}: {:?}", got.report.items);
        assert!(!region_at(&got, file).ok_or("영역 없음")?.calc_on, "{file}: 파일 함수는 계산을 끈다");
    }
    assert!(!loss_in(&got, "F1", "r3"), "내장 함수는 F1 이 아님");
    // 문서 안에 정의가 있는 호출은 사용자 함수다.
    let lhs = format!("<ml:function>{}<ml:boundVars>{}</ml:boundVars></ml:function>", id("f"), id("x"));
    let user = import(&mcdx(
        &[region(1, 0.0, 0.0, &math(&define(&lhs, &id("x")))), region(2, 20.0, 0.0, &math(&define(&id("y"), &apply_id("f", &[real("1")]))))].concat(),
    ))?;
    assert!(user.report.items.is_empty(), "{:?}", user.report.items);
    Ok(())
}

#[test]
fn fix1_06_unconsumed_children_are_z1() -> TestResult {
    let bad_lhs = format!("<ml:function>{}<ml:boundVars>{}</ml:boundVars><ml:unknown/></ml:function>", id("f"), id("a"));
    let cases = [
        // 영역 본문: 첫 math 뒤의 요소.
        format!("{}<widget/>", math(&define(&id("x"), &real("1")))),
        // parens 의 둘째 자식.
        math(&define(&id("x"), &format!("<ml:parens>{}<ml:unknown/></ml:parens>", real("1")))),
        // 식 안 eval 의 둘째 자식(unitOverride 가 아님).
        math(&define(&id("x"), &format!("<ml:eval>{}<ml:unknown/></ml:eval>", real("1")))),
        // 함수 정의 좌변의 남는 자식.
        math(&define(&bad_lhs, &real("1"))),
        // 최상위 eval 의 남는 자식.
        math(&format!("<ml:eval>{}<ml:unitOverride>{PLACEHOLDER}</ml:unitOverride><ml:unknown/></ml:eval>", id("x"))),
    ];
    for inner in cases {
        let got = import(&mcdx(&region(1, 0.0, 0.0, &inner)))?;
        assert!(codes(&got).contains(&"Z1"), "소비하지 않은 자식이 사라짐: {inner} -> {:?}", got.report);
    }
    // 정상 모양은 그대로: 괄호 하나.
    let ok = import(&mcdx(&region(1, 0.0, 0.0, &math(&define(&id("x"), &format!("<ml:parens>{}</ml:parens>", real("1")))))))?;
    assert_eq!(sources(&ok.doc), ["x := (1)"]);
    assert!(ok.report.items.is_empty());
    // 식 안 eval 의 표시 단위 override 는 값이 아니라 표시만 바꾸므로 식은 살리고 V1.
    let shown = import(&mcdx(&region(1, 0.0, 0.0, &math(&define(&id("x"), &eval(&real("1"), &unit_id("N")))))))?;
    assert_eq!(sources(&shown.doc), ["x := 1"]);
    assert_eq!(codes(&shown), ["V1"]);
    Ok(())
}

#[test]
fn fix1_07_manual_calculation_setting_is_s1_but_calc_stays_on() -> TestResult {
    let body = region(1, 0.0, 0.0, &math(&define(&id("x"), &real("1"))));
    let manual = import(&mcdx_with(&body, Some(r#"<calculationBehavior automatic-recalculation="false"/>"#)))?;
    let s1: Vec<_> = manual.report.items.iter().filter(|l| l.code == "S1").collect();
    assert_eq!(s1.len(), 1, "{:?}", manual.report.items);
    assert!(s1[0].region.is_empty() && s1[0].message.contains("수동 계산"));
    assert!(region_at(&manual, "r1").ok_or("영역 없음")?.calc_on);
    let auto = import(&mcdx_with(&body, Some(r#"<calculationBehavior automatic-recalculation="true"/>"#)))?;
    assert!(auto.report.items.is_empty());
    Ok(())
}

#[test]
fn fix1_08_many_same_region_ids_do_not_take_quadratic_time() -> TestResult {
    // 같은 region-id 20,000개 + 같은 이름 정의·사용 20,000개: 번호 붙이기와 앞선 정의 찾기가 제곱이면 수십 초가 걸린다.
    let body: String = (0..20_000).map(|i| region(7, f64::from(i), 0.0, &math(&define(&id("x"), &apply("plus", &[id("x"), real("1")]))))).collect();
    let bytes = mcdx(&body);
    let start = std::time::Instant::now();
    let got = import(&bytes)?;
    let took = start.elapsed();
    assert_eq!(got.report.regions, 20_000);
    let ids: std::collections::HashSet<_> = got.doc.sections[0].regions.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids.len(), 20_000, "영역 id 는 모두 달라야 함");
    assert!(ids.contains("r7") && ids.contains("r7_2") && ids.contains("r7_20000"));
    assert!(took < std::time::Duration::from_secs(5), "{took:?}");
    Ok(())
}

#[test]
fn fix1_09_deeply_nested_parens_do_not_overflow_a_one_mib_stack() -> TestResult {
    // 깊이: worksheet(1) regions(2) region(3) math(4) 아래 parens 251겹 + real = 256(상한 그대로).
    let n = mcdx::MAX_DEPTH - 5;
    let inner = format!("{}{}{}", "<ml:parens>".repeat(n), real("1"), "</ml:parens>".repeat(n));
    let bytes = mcdx(&region(1, 0.0, 0.0, &math(&inner)));
    let worker = std::thread::Builder::new().stack_size(1024 * 1024).spawn(move || mcdx::import(&bytes).map(|g| g.report.regions))?;
    let regions = worker.join().map_err(|_| "스택 1 MiB 스레드가 panic 함")??;
    assert_eq!(regions, 1);
    Ok(())
}
