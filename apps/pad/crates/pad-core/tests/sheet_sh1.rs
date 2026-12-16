//! W8-1 SH1 시트 엔진: 칸 계산·이름 범위·문서 재계산 연결. 값은 손 계산(주석에 식).
use pad_core::regions::sheet;
use pad_core::{Document, EditOp, Engine, Environment, KindOp, RawSpec, Region, RegionBody, Section, SetSpec, Value};
use pad_parse::Name;
use pad_units::UnitTable;
use serde_json::{Value as Json, json};

fn raw(cells: &Json, names: &Json) -> RawSpec {
    RawSpec { fields: vec![("cells".into(), cells.to_string()), ("names".into(), names.to_string())] }
}

fn math(id: &str, source: &str) -> Region {
    Region { id: id.into(), body: RegionBody::Math { source: source.into() }, ..Default::default() }
}

fn sheet_region(cells: &Json, names: &Json) -> Region {
    Region { id: "sh".into(), body: RegionBody::Sheet(raw(cells, names)), ..Default::default() }
}

fn doc(regions: Vec<Region>) -> Document {
    Document { id: "doc".into(), sections: vec![Section { id: "s1".into(), regions, ..Section::default() }], ..Document::default() }
}

fn run(regions: Vec<Region>) -> Engine {
    let mut engine = Engine::new(doc(regions));
    engine.recompute_all(&(), &UnitTable::builtin());
    engine
}

fn value<'a>(engine: &'a Engine, region: &str) -> &'a Value {
    &engine.results().regions.get(region).unwrap_or_else(|| panic!("결과 없음: {region}")).value
}

fn cell<'a>(engine: &'a Engine, addr: &str) -> &'a Value {
    let (cells, _) = sheet::results(value(engine, "sh")).unwrap_or_else(|| panic!("시트 값이 아님: {:?}", value(engine, "sh")));
    cells.get(addr).unwrap_or_else(|| panic!("칸 결과 없음: {addr}"))
}

fn name<'a>(engine: &'a Engine, key: &str) -> &'a Value {
    let (_, names) = sheet::results(value(engine, "sh")).expect("시트 값");
    names.get(key).unwrap_or_else(|| panic!("이름 결과 없음: {key}"))
}

/// SI 수치와 무차원 여부.
fn q(v: &Value) -> (f64, bool) {
    match v {
        Value::Quantity { v, meta, .. } => (*v, meta.dim.is_dimensionless()),
        other => panic!("수량이 아님: {other:?}"),
    }
}

fn code(v: &Value) -> &str {
    match v {
        Value::Error { code, .. } => code,
        other => panic!("오류가 아님: {other:?}"),
    }
}

fn text(v: &Value) -> &str {
    match v {
        Value::Str(s) => s,
        other => panic!("글이 아님: {other:?}"),
    }
}

fn set_sheet(cells: &Json, names: &Json) -> EditOp {
    EditOp::Kind { region: "sh".into(), op: KindOp::Sheet(SetSpec(raw(cells, names))) }
}

#[test]
fn golden_pythagoras_names_ranges_and_document_variable() -> Result<(), Box<dyn std::error::Error>> {
    // C1 = sqrt(3² + 4²) m = 5 m, D1 = A1*k = 3 m * 2 = 6 m, x := L*2 = 5 m * 2 = 10 m, 범위 v = A1:B1 = [3 m, 4 m] (1×2).
    let cells = json!({"A1": "3 m", "B1": "4 m", "C1": "=sqrt(A1^2+B1^2)", "D1": "=A1*k", "E1": "2.5 kN/m"});
    let names = json!({"L": "C1", "v": "A1:B1"});
    let units = UnitTable::builtin();
    let mut engine = run(vec![math("m1", "k := 2"), sheet_region(&cells, &names), math("m2", "x := L*2"), math("m3", "w := v")]);
    assert_eq!(q(cell(&engine, "A1")), (3.0, false));
    assert_eq!(q(cell(&engine, "C1")), (5.0, false));
    assert_eq!(q(cell(&engine, "D1")), (6.0, false));
    assert_eq!(q(cell(&engine, "E1")), (2500.0, false), "2.5 kN/m = 2500 N/m");
    assert_eq!(q(name(&engine, "L")), (5.0, false));
    assert_eq!(q(value(&engine, "m2")), (10.0, false));
    assert!(matches!(value(&engine, "m3"), Value::Matrix { rows: 1, cols: 2, .. }), "{:?}", value(&engine, "m3"));
    assert!(matches!(name(&engine, "v"), Value::Matrix { rows: 1, cols: 2, .. }));
    // 문서 변수 k 를 바꾸면 칸 값이 바뀐다: D1 = 3 m * 3 = 9 m.
    engine.apply(EditOp::SetSource { region: "m1".into(), source: "k := 3".into() }, &(), &units)?;
    assert_eq!(q(cell(&engine, "D1")), (9.0, false));
    assert_eq!(q(cell(&engine, "C1")), (5.0, false));
    Ok(())
}

#[test]
fn regression_editing_a_cell_updates_readers_names_and_follows_undo_redo() -> Result<(), Box<dyn std::error::Error>> {
    let units = UnitTable::builtin();
    let mut engine = run(vec![sheet_region(&json!({"A1": "1", "B1": "=A1+1", "C1": "=B1*10", "Z9": "7"}), &json!({"t": "C1"})), math("m", "y := t+1")]);
    assert_eq!((q(cell(&engine, "C1")).0, q(value(&engine, "m")).0), (20.0, 21.0), "C1 = (1+1)*10, y = 20+1");
    engine.apply(set_sheet(&json!({"A1": "4", "B1": "=A1+1", "C1": "=B1*10", "Z9": "7"}), &json!({"t": "C1"})), &(), &units)?;
    assert_eq!((q(cell(&engine, "B1")).0, q(cell(&engine, "C1")).0, q(value(&engine, "m")).0), (5.0, 50.0, 51.0), "A1=4: B1=5, C1=50, y=51");
    assert!(engine.undo(&(), &units).is_some());
    assert_eq!(q(value(&engine, "m")).0, 21.0, "되돌리기 뒤 옛 값");
    assert!(engine.redo(&(), &units).is_some());
    assert_eq!(q(value(&engine, "m")).0, 51.0, "다시 하기 뒤 새 값");
    Ok(())
}

#[test]
fn regression_error_cell_does_not_block_unrelated_cells_and_is_inherited() {
    let engine = run(vec![sheet_region(&json!({"A1": "=1 +", "B1": "=A1+1", "C1": "=2*3", "D1": "=C1+1"}), &json!({"e": "A1", "ok": "D1"})), math("m", "y := e"), math("n", "z := ok")]);
    assert_eq!(code(cell(&engine, "A1")), "parse_error");
    assert_eq!(code(cell(&engine, "B1")), "parse_error", "오류 칸을 읽은 칸은 그 오류를 이어받는다");
    assert_eq!((q(cell(&engine, "C1")).0, q(cell(&engine, "D1")).0), (6.0, 7.0), "관계없는 칸은 계산된다");
    assert_eq!(code(name(&engine, "e")), "parse_error", "오류 칸을 가리키는 이름은 그 오류");
    assert_eq!(code(value(&engine, "m")), "parse_error");
    assert_eq!(q(value(&engine, "n")).0, 7.0);
}

#[test]
fn regression_cell_beats_document_variable_and_text_forms() {
    // 문서의 A1 := 9 가 있어도 시트 안 A1 은 칸: B1 = 1 + 1 = 2. 문서 쪽 A1 은 그대로 9.
    let engine = run(vec![
        math("m1", "A1 := 9"),
        math("m2", "u := A1"),
        sheet_region(&json!({"A1": "1", "B1": "=A1+1", "C1": "'=글", "D1": "부품명", "E1": "M12", "F1": "12", "G1": "   ", "H1": "-5", "I1": "3 foo"}), &json!({})),
    ]);
    assert_eq!(q(cell(&engine, "B1")).0, 2.0);
    assert_eq!(q(value(&engine, "m2")).0, 9.0);
    assert_eq!((text(cell(&engine, "C1")), text(cell(&engine, "D1")), text(cell(&engine, "E1"))), ("=글", "부품명", "M12"));
    assert_eq!((q(cell(&engine, "F1")), q(cell(&engine, "H1"))), ((12.0, true), (-5.0, true)));
    assert_eq!(text(cell(&engine, "I1")), "3 foo", "단위가 아닌 이름이 든 글은 글");
    let (cells, _) = sheet::results(value(&engine, "sh")).expect("시트 값");
    assert!(!cells.contains_key("G1"), "공백뿐인 칸은 빈 칸");
}

#[test]
fn regression_reads_and_defines_exclude_cells_ranges_and_sheet_names() {
    let spec = raw(&json!({"A1": "=k*B1", "B1": "=sum_f(A1:B2)+L+sqrt(x)", "C1": "3 m"}), &json!({"L": "A1", "M": "A1:B2"}));
    assert_eq!(sheet::defines(&spec).len(), 2);
    let reads = sheet::reads(&spec, &|t| t == "m");
    assert_eq!(reads, ["k", "x", "sum_f", "sqrt"], "{reads:?}");
}

#[test]
fn edge_cycles_self_reference_and_downstream() {
    // A1 ↔ B1 순환, D1 은 A1 을 읽으니 같이 cycle, C1 은 무관해 계산된다.
    let engine = run(vec![sheet_region(&json!({"A1": "=B1", "B1": "=A1", "C1": "1", "D1": "=A1+1", "E1": "=E1", "F1": "=C1+1"}), &json!({"c": "A1"}))]);
    for addr in ["A1", "B1", "D1", "E1"] {
        assert_eq!(code(cell(&engine, addr)), "cycle", "{addr}");
    }
    assert_eq!((q(cell(&engine, "C1")).0, q(cell(&engine, "F1")).0), (1.0, 2.0));
    assert_eq!(code(name(&engine, "c")), "cycle");
}

#[test]
fn edge_empty_cells_ranges_and_broken_range() {
    let engine = run(vec![sheet_region(
        &json!({"A1": "1", "C1": "=B1", "D1": "=A1:B1", "E1": "=A1:", "F1": "=\"A1:B2\"", "G1": "=A1:A1+1", "H1": "=B1:A1", "I1": "=A1:XFD1048576", "J1": "=𝖱A1𝖱A1"}),
        &json!({}),
    )]);
    assert_eq!(code(cell(&engine, "C1")), "empty_cell");
    assert_eq!(code(cell(&engine, "D1")), "empty_cell", "범위 안 빈 칸");
    assert_eq!(code(cell(&engine, "E1")), "parse_error", "깨진 범위");
    assert_eq!(text(cell(&engine, "F1")), "A1:B2", "글 상수 안 범위 글은 그대로");
    assert_eq!(q(cell(&engine, "G1")).0, 2.0, "한 칸 범위는 그 칸의 값");
    assert_eq!(code(cell(&engine, "H1")), "empty_cell", "거꾸로 쓴 범위도 같은 직사각형");
    assert_eq!(code(cell(&engine, "I1")), "range_too_large");
    assert_eq!(code(cell(&engine, "J1")), "parse_error", "범위 내부 이름은 사용자 글로 만들 수 없다");
}

#[test]
fn edge_range_matrix_row_major_and_far_range_does_not_allocate() {
    // 2×2 범위 [A1 B1; A2 B2] = [1 2; 3 4], 행 우선.
    let engine = run(vec![sheet_region(&json!({"A1": "1", "B1": "2", "A2": "3", "B2": "4", "D1": "=A1:B2", "D2": "=A2:B2"}), &json!({"all": "A1:B2"})), math("m", "t := all[1, 0]")]);
    assert!(matches!(cell(&engine, "D1"), Value::Matrix { rows: 2, cols: 2, .. }));
    assert!(matches!(cell(&engine, "D2"), Value::Matrix { rows: 1, cols: 2, .. }));
    assert_eq!(q(value(&engine, "m")).0, 3.0, "all[1,0] = A2 = 3 (ORIGIN 0)");
}

#[test]
fn edge_hundred_thousand_chain_finishes_without_stack_overflow() {
    // A1 = 1, A(n) = A(n-1)+1 → A100000 = 100000. 걸린 시간은 단언하지 않고 출력만 한다.
    let mut cells = serde_json::Map::new();
    cells.insert("A1".into(), json!("1"));
    for r in 2..=sheet::MAX_CELLS {
        cells.insert(format!("A{r}"), json!(format!("=A{}+1", r - 1)));
    }
    let spec = raw(&Json::Object(cells), &json!({"last": "A100000"}));
    assert_eq!(sheet::check(&spec), Ok(()));
    let start = std::time::Instant::now();
    let result = sheet::evaluate(&spec, &(), &UnitTable::builtin());
    eprintln!("100,000 칸 사슬: {:?}", start.elapsed());
    let (cells, names) = sheet::results(&result.value).expect("시트 값");
    assert_eq!((cells.len(), q(&cells["A100000"]).0, q(&names["last"]).0), (100_000, 100_000.0, 100_000.0));
}

#[test]
fn edge_cancelled_environment_stops_with_cancelled() {
    struct Cancel;
    impl Environment for Cancel {
        fn cancelled(&self) -> bool {
            true
        }
        fn lookup(&self, _: &Name) -> Option<Value> {
            None
        }
    }
    let spec = raw(&json!({"A1": "1", "B1": "=A1+1"}), &json!({}));
    assert_eq!(code(&sheet::evaluate(&spec, &Cancel, &UnitTable::builtin()).value), "cancelled");
}

#[test]
fn edge_marker_name_cannot_be_written_by_users() {
    // 사용자는 MARK 를 쓴 식을 칸에 넣을 수 없다(칸 하나만 parse_error). 범위 이름은 오직 엔진이 만든다.
    let engine = run(vec![sheet_region(&json!({"A1": "1", "B1": "=𝖱A1𝖱A1", "C1": "=\"𝖱\"", "D1": "=A1:A1"}), &json!({}))]);
    assert_eq!((code(cell(&engine, "B1")), code(cell(&engine, "C1"))), ("parse_error", "parse_error"));
    assert_eq!(q(cell(&engine, "D1")).0, 1.0);
}
