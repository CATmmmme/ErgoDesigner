//! W8 표 연결(TB1): 표 열이 문서 재계산의 그래프 마디가 된다 — 열 이름을 다른 영역이 읽고, 열끼리·문서 영역과 의존 순서로 풀린다.
//! 계산 의미는 표 설계 D1·D4~D8·D10(note-0371). 값은 손 계산(주석에 식).
use pad_core::regions::table::{Column, Spec};
use pad_core::{Document, EditOp, Engine, Environment, Evaluation, KindOp, Region, RegionBody, Section, SectionKind, SetSpec, Value};
use pad_parse::Name;
use pad_units::UnitTable;

fn col(name: &str, unit: &str) -> Column {
    Column { name: name.into(), unit: (!unit.is_empty()).then(|| unit.into()), extra: String::new() }
}

/// 열 머리 `(이름, 단위)` 와 열별 칸 글(`columns[열][행]`)로 표 본문을 만든다.
fn spec(heads: &[(&str, &str)], columns: &[&[&str]]) -> Spec {
    let rows = columns.first().map_or(0, |c| c.len());
    Spec {
        columns: heads.iter().map(|(n, u)| col(n, u)).collect(),
        cells: (0..rows).map(|r| columns.iter().map(|c| c[r].to_owned()).collect()).collect(),
    }
}

fn table(id: &str, spec: Spec) -> Region {
    Region { id: id.into(), body: RegionBody::Table(spec), ..Default::default() }
}

fn math(id: &str, source: &str) -> Region {
    Region { id: id.into(), body: RegionBody::Math { source: source.into() }, ..Default::default() }
}

fn doc(regions: Vec<Region>) -> Document {
    Document { id: "doc".into(), sections: vec![Section { id: "s1".into(), kind: SectionKind::Flow, regions, ..Section::default() }], ..Document::default() }
}

fn run(regions: Vec<Region>) -> Engine {
    let mut engine = Engine::new(doc(regions));
    engine.recompute_all(&(), &UnitTable::builtin());
    engine
}

fn set_table(id: &str, spec: Spec) -> EditOp {
    EditOp::Kind { region: id.into(), op: KindOp::Table(SetSpec(spec)) }
}

fn value<'a>(engine: &'a Engine, region: &str) -> &'a Value {
    &engine.results().regions.get(region).unwrap_or_else(|| panic!("결과 없음: {region}")).value
}

/// 표 영역 결과가 싣는 열별 결과.
fn columns<'a>(engine: &'a Engine, table: &str) -> &'a [Evaluation] {
    engine.results().regions.get(table).and_then(|e| e.cells.as_deref()).unwrap_or_else(|| panic!("표 결과 없음: {table}"))
}

/// 열 `c` 의 칸별 결과(행 순서).
fn cells<'a>(engine: &'a Engine, table: &str, c: usize) -> &'a [Evaluation] {
    columns(engine, table)[c].cells.as_deref().unwrap_or_else(|| panic!("칸 결과 없음: {table}[{c}]"))
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        other => panic!("오류가 아님: {other:?}"),
    }
}

/// 수량의 SI 값.
fn si(v: &Value) -> f64 {
    match v {
        Value::Quantity { v, .. } => *v,
        other => panic!("수량이 아님: {other:?}"),
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-12 * b.abs().max(1.0)
}

/// 열 값(n×1 행렬)의 원소.
fn elements(v: &Value) -> Vec<f64> {
    match v {
        Value::Matrix { cols: 1, data, .. } => data.iter().map(|c| c.re).collect(),
        other => panic!("n×1 행렬이 아님: {other:?}"),
    }
}

#[test]
fn golden_column_defines_a_vector_read_by_a_later_region() {
    // L(mm) = [100 mm, 200 mm] = [0.1 m, 0.2 m], x := L[1] = 0.2 m (ORIGIN 0).
    let engine = run(vec![table("t", spec(&[("L", "mm")], &[&["100", "200"]])), math("x", "x := L[1]")]);
    assert!(near(si(value(&engine, "x")), 0.2), "{:?}", value(&engine, "x"));
    let l = elements(&columns(&engine, "t")[0].value);
    assert!(near(l[0], 0.1) && near(l[1], 0.2), "{l:?}");
    assert_eq!(value(&engine, "t"), &Value::Str("열 1개 · 오류 0개".into()));
}

#[test]
fn golden_number_cell_takes_the_column_unit_and_formula_cell_is_checked_against_it() {
    // F(N): 숫자 칸 2 → 2 N, 식 칸 =3 N → 3 N, 식 칸 =4 m → 차원이 달라 그 칸만 오류.
    let engine = run(vec![table("t", spec(&[("F", "N")], &[&["2", "=3 N", "=4 m"]]))]);
    let c = cells(&engine, "t", 0);
    assert_eq!((si(&c[0].value), si(&c[1].value)), (2.0, 3.0));
    assert!(c[2].value.is_error(), "{:?}", c[2].value);
    assert!(columns(&engine, "t")[0].value.is_error(), "칸 오류가 하나면 열 값도 그 오류(리터럴 규칙)");
    // 표시는 열 단위로 환산한 글(표시 수치)이다.
    assert_eq!(c[0].display.as_ref().map(|d| d.unit_text.as_str()), Some("N"));
}

#[test]
fn golden_row_reads_the_same_row_of_another_column() {
    // M[r] = L[r]*2: L = [100, 200] mm → M = [0.2, 0.4] m.
    let engine = run(vec![table("t", spec(&[("L", "mm"), ("M", "")], &[&["100", "200"], &["=L[ROW]*2", "=L[ROW]*2"]]))]);
    let m = elements(&columns(&engine, "t")[1].value);
    assert!(near(m[0], 0.2) && near(m[1], 0.4), "{m:?}");
}

#[test]
fn golden_left_column_may_read_a_right_column() {
    // 표 안 왼쪽 제약 없음(D1): a[r] = b[r] + 1, b = [1, 2] → a = [2, 3].
    let engine = run(vec![table("t", spec(&[("a", ""), ("b", "")], &[&["=b[ROW]+1", "=b[ROW]+1"], &["1", "2"]]))]);
    assert_eq!(elements(&columns(&engine, "t")[0].value), vec![2.0, 3.0]);
    assert_eq!(elements(&columns(&engine, "t")[1].value), vec![1.0, 2.0]);
}

#[test]
fn regression_column_cycle_fails_only_those_columns() {
    // a 가 b 를 읽고 b 가 a 를 읽으면 순환(D7): a·b 만 오류, c = 7 은 그대로.
    let engine = run(vec![table("t", spec(&[("a", ""), ("b", ""), ("c", "")], &[&["=b[0]"], &["=a[0]"], &["7"]]))]);
    let cols = columns(&engine, "t");
    assert_eq!((code(&cols[0].value), code(&cols[1].value)), ("cycle", "cycle"));
    assert_eq!(elements(&cols[2].value), vec![7.0]);
    assert_eq!(code(&cells(&engine, "t", 0)[0].value), "cycle", "진단이 정한 열은 모든 칸에 그 오류");
    assert_eq!(value(&engine, "t"), &Value::Str("열 3개 · 오류 2개".into()));
}

#[test]
fn regression_column_then_document_expression_then_column_is_not_a_cycle() {
    // 열 a → 문서 x → 열 b: a[0] = x + 1, x := b[0]*2, b = [5] → x = 10, a = 11. 영역 하나로 묶으면 순환이 되는 모양이다.
    let engine = run(vec![table("t", spec(&[("a", ""), ("b", "")], &[&["=x+1"], &["5"]])), math("x", "x := b[0]*2")]);
    assert_eq!(elements(&columns(&engine, "t")[0].value), vec![11.0]);
    assert!(si(value(&engine, "x")) == 10.0);
    assert!(engine.results().diagnostics.is_empty(), "{:?}", engine.results().diagnostics);
}

#[test]
fn edge_empty_cell_marks_that_cell_and_column_but_keeps_other_cells() {
    // c = [1, (빈 칸), 3] → 칸 1 만 empty_cell, 열 값도 empty_cell, 다른 칸과 다른 열은 값 그대로.
    let engine = run(vec![table("t", spec(&[("c", ""), ("d", "")], &[&["1", "", "3"], &["4", "5", "6"]]))]);
    let c = cells(&engine, "t", 0);
    assert_eq!((si(&c[0].value), code(&c[1].value), si(&c[2].value)), (1.0, "empty_cell", 3.0));
    assert_eq!(code(&columns(&engine, "t")[0].value), "empty_cell");
    assert_eq!(elements(&columns(&engine, "t")[1].value), vec![4.0, 5.0, 6.0]);
}

#[test]
fn edge_header_problems_are_column_errors() {
    // 잘못된 이름(a+b)·중복 이름(r, r)·잘못된 단위(((): 그 열만 오류, 정상 열 ok 는 그대로.
    let heads = [("a+b", ""), ("r", ""), ("r", ""), ("u", "(("), ("ok", "")];
    let engine = run(vec![table("t", spec(&heads, &[&["1"], &["1"], &["2"], &["3"], &["4"]]))]);
    let cols = columns(&engine, "t");
    let codes: Vec<_> = cols.iter().map(|c| if c.value.is_error() { code(&c.value) } else { "" }).collect();
    assert_eq!(codes, ["invalid_name", "duplicate_name", "duplicate_name", "invalid_unit", ""]);
    assert_eq!(value(&engine, "t"), &Value::Str("열 5개 · 오류 4개".into()));
}

#[test]
fn edge_name_clash_with_another_region_is_the_existing_duplicate_name() {
    // 문서의 L := 5 와 표 열 L 이 같은 범위에서 겹친다 — 기존 DuplicateName 진단이 두 정의를 모두 오류로 만든다.
    let engine = run(vec![math("m", "L := 5"), table("t", spec(&[("L", ""), ("k", "")], &[&["1"], &["2"]]))]);
    assert_eq!(code(value(&engine, "m")), "duplicate_name");
    assert_eq!(code(&columns(&engine, "t")[0].value), "duplicate_name");
    assert_eq!(elements(&columns(&engine, "t")[1].value), vec![2.0]);
}

#[test]
fn regression_editing_one_cell_recomputes_only_that_column_and_its_readers() -> Result<(), Box<dyn std::error::Error>> {
    let units = UnitTable::builtin();
    // p, q 는 독립, r 은 q 를 읽는다. m 은 p 를 읽고 n 은 무관.
    let heads = [("p", ""), ("q", ""), ("r", "")];
    let before = spec(&heads, &[&["1", "2"], &["10", "20"], &["=q[ROW]+1", "=q[ROW]+1"]]);
    let mut engine = run(vec![table("t", before), math("m", "m := p[1]"), math("n", "n := 5")]);
    assert_eq!(si(value(&engine, "m")), 2.0);
    let q_before = columns(&engine, "t")[1].clone();
    let r_before = columns(&engine, "t")[2].clone();
    // p 의 한 칸만 고친다: 다시 계산 대상은 p 열 노드·표 영역·m 셋(q·r 열 노드와 n 은 지문이 같아 재사용).
    let after = spec(&heads, &[&["1", "7"], &["10", "20"], &["=q[ROW]+1", "=q[ROW]+1"]]);
    engine.apply(set_table("t", after.clone()), &(), &units)?;
    assert_eq!(engine.last_dirty(), 3, "p 열 노드·표 영역·m");
    assert_eq!(si(value(&engine, "m")), 7.0);
    assert_eq!((&columns(&engine, "t")[1], &columns(&engine, "t")[2]), (&q_before, &r_before), "손대지 않은 열 결과는 그대로");
    // 되돌리기·다시 하기.
    assert!(engine.undo(&(), &units).is_some());
    assert_eq!(si(value(&engine, "m")), 2.0);
    assert!(engine.redo(&(), &units).is_some());
    assert_eq!(si(value(&engine, "m")), 7.0);
    // q 를 고치면 q 열 노드·그것을 읽는 r 열 노드·표 영역이 다시 계산된다(p·m·n 은 재사용).
    engine.apply(set_table("t", spec(&heads, &[&["1", "7"], &["10", "30"], &["=q[ROW]+1", "=q[ROW]+1"]])), &(), &units)?;
    assert_eq!(engine.last_dirty(), 3, "q 열 노드·r 열 노드·표 영역");
    assert_eq!(elements(&columns(&engine, "t")[2].value), vec![11.0, 31.0]);
    Ok(())
}

#[test]
fn edge_calc_off_table_defines_nothing_and_unsupported_section_keeps_the_old_rule() {
    // 계산 끈 표: 결과도 열 노드도 없고 열 이름은 정의가 아니다.
    let mut off = table("t", spec(&[("L", "")], &[&["1"]]));
    off.calc_on = false;
    let engine = run(vec![off, math("x", "x := L")]);
    assert!(engine.results().regions.keys().all(|k| !k.starts_with('t')), "{:?}", engine.results().regions.keys().collect::<Vec<_>>());
    // 지원 안 되는 구역(solve 구역)의 표: 지금 규칙 그대로 unsupported, 열 노드 없음.
    let mut d = doc(vec![]);
    d.sections = vec![Section { id: "sv".into(), kind: SectionKind::Solve, regions: vec![table("t", spec(&[("L", "")], &[&["1"]]))], ..Section::default() }];
    let mut engine = Engine::new(d);
    engine.recompute_all(&(), &UnitTable::builtin());
    assert_eq!(code(value(&engine, "t")), "unsupported");
    assert_eq!(engine.results().regions.len(), 1);
}

struct Cancelled;
impl Environment for Cancelled {
    fn cancelled(&self) -> bool {
        true
    }
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

#[test]
fn edge_cancel_stops_cell_evaluation() {
    let mut engine = Engine::new(doc(vec![table("t", spec(&[("a", "")], &[&["1", "2"]]))]));
    engine.recompute_all(&Cancelled, &UnitTable::builtin());
    let c = cells(&engine, "t", 0);
    assert!(c.iter().all(|e| code(&e.value) == "cancelled"), "{c:?}");
}

#[test]
fn regression_64_column_chain_of_1000_rows_evaluates_once() {
    // c0 = 행 번호, c{k} = c{k-1}[ROW] + 1 → c63[r] = r + 63. 시간은 실측만 보고한다(상한 단언 없음).
    let heads: Vec<(String, String)> = (0..64).map(|k| (format!("c{k}"), String::new())).collect();
    let heads_ref: Vec<(&str, &str)> = heads.iter().map(|(n, u)| (n.as_str(), u.as_str())).collect();
    let texts: Vec<Vec<String>> = (0..64).map(|k| (0..1000).map(|r| if k == 0 { r.to_string() } else { format!("=c{}[ROW]+1", k - 1) }).collect()).collect();
    let refs: Vec<Vec<&str>> = texts.iter().map(|c| c.iter().map(String::as_str).collect()).collect();
    let columns_ref: Vec<&[&str]> = refs.iter().map(Vec::as_slice).collect();
    let regions = vec![table("t", spec(&heads_ref, &columns_ref))];
    let started = std::time::Instant::now();
    let _ = pad_core::resolve_document(&doc(regions.clone()), &UnitTable::builtin());
    let resolved = started.elapsed();
    let engine = run(regions);
    eprintln!("TB1 1000행×64열 한 번(해소만 {resolved:?}, 해소+계산 {:?})", started.elapsed() - resolved);
    let last = elements(&columns(&engine, "t")[63].value);
    assert_eq!((last.len(), last[0], last[999]), (1000, 63.0, 1062.0));
    assert_eq!(value(&engine, "t"), &Value::Str("열 64개 · 오류 0개".into()));
}

#[test]
fn regression_virtual_node_names_do_not_leak_into_the_name_index() {
    let resolved = pad_core::resolve_document(&doc(vec![table("t", spec(&[("L", "")], &[&["1"]])), math("x", "x := L")]), &UnitTable::builtin());
    assert_eq!(resolved.names["L"].definitions, ["t#0"], "열 이름은 열 노드가 정의한다");
    assert!(resolved.names.values().all(|n| n.definitions.iter().all(|d| !d.contains("table:"))));
}

#[test]
fn regression_volatile_table_column_reports_the_table_region() {
    let engine = run(vec![table("t", spec(&[("a", ""), ("b", "")], &[&["=time(0)"], &["=time(0)"]])), math("m", "m := time(0)")]);
    assert_eq!(engine.volatile_regions(), ["t", "m"], "열 마디 id(t#0) 가 아니라 문서의 표 영역 id");
}
