//! B4: 바인딩 불변 source 편집·변 교체·폴백을 전체 평가와 대조한다.
use pad_core::{
    Document, EditOp, Engine, Environment, Region, RegionBody, Section, SectionKind, Value,
    evaluate_document,
};
use pad_parse::Name;
use pad_units::UnitTable;
use std::{cell::Cell, error::Error};

struct Sequential(Cell<u8>);
impl Environment for Sequential {
    fn lookup(&self, _: &Name) -> Option<Value> {
        self.0.set(self.0.get().wrapping_add(1));
        None
    }
}

fn math(id: &str, source: &str) -> Region {
    Region {
        id: id.into(),
        calc_on: true, show_steps: false,
        body: RegionBody::Math {
            source: source.into(),
        },
        extra: String::new(), ..Default::default()
    }
}

fn doc(regions: &[(&str, &str)]) -> Document {
    Document {
        sections: vec![Section {
            id: "flow".into(),
            kind: SectionKind::Flow,
            regions: regions.iter().map(|(id, text)| math(id, text)).collect(),
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn check(engine: &Engine, units: &UnitTable) {
    let full = evaluate_document(engine.document(), &(), units);
    assert_eq!(engine.results().regions, full.regions);
    assert_eq!(engine.results().diagnostics, full.diagnostics);
}

fn edits(document: Document, changes: &[(&str, &str)]) -> Result<(), Box<dyn Error>> {
    let units = UnitTable::builtin();
    let seq = Sequential(Cell::new(0));
    let mut parallel = Engine::new(document.clone());
    let mut sequential = Engine::new(document);
    parallel.recompute_all(&(), &units);
    sequential.recompute_all(&seq, &units);
    for &(id, source) in changes {
        let op = EditOp::SetSource {
            region: id.into(),
            source: source.into(),
        };
        parallel.apply(op.clone(), &(), &units)?;
        sequential.apply(op, &seq, &units)?;
        check(&parallel, &units);
        check(&sequential, &units);
    }
    for _ in changes {
        assert!(parallel.undo(&(), &units).is_some());
        check(&parallel, &units);
    }
    for _ in changes {
        assert!(parallel.redo(&(), &units).is_some());
        check(&parallel, &units);
    }
    parallel.recompute_all(&(), &units);
    check(&parallel, &units);
    Ok(())
}

#[test]
fn incoming_edges_replaced_in_batches_and_cycles_appear_and_disappear() -> Result<(), Box<dyn Error>>
{
    edits(
        doc(&[
            ("a", "a := 1"),
            ("b", "b := 2"),
            ("c", "c := 3"),
            ("x", "x := a + b + c"),
            ("y", "y := x + 1"),
            ("z", "z := c + 1"),
        ]),
        &[
            ("x", "x := 9"),
            ("a", "a := 10"),
            ("b", "b := 20"),
            ("x", "x := y + b"),
            ("x", "x := x + a + b"),
            ("x", "x := c"),
            ("c", "c := 30"),
            ("x", "x := a + b + c"),
        ],
    )
}

#[test]
fn source_edits_change_transitive_function_reads_and_implicit_range_edges()
-> Result<(), Box<dyn Error>> {
    edits(
        doc(&[
            ("a", "a := 2"),
            ("b", "b := 7"),
            ("r", "r := 0..3"),
            ("f", "f(x) := x + a"),
            ("g", "g(x) := f(x) + 1"),
            ("y", "y := g(1)"),
        ]),
        &[
            ("f", "f(x) := x + b"),
            ("b", "b := 9"),
            ("f", "f(x) := x + sum(r, r)"),
            ("r", "r := 0..4"),
            ("g", "g(x) := x + a"),
            ("g", "g(x) := f(x) + 1"),
            ("f", "f := 3"),
            ("f", "f(x) := x + b"),
        ],
    )
}

#[test]
fn binding_changes_parse_errors_units_and_disabled_sources_fall_back_safely()
-> Result<(), Box<dyn Error>> {
    let mut document = doc(&[
        ("a", "a := 1"),
        ("m", "m := 3"),
        ("x", "x := a + m"),
        ("broken", "???"),
        ("off", "ignored := 5"),
    ]);
    document.sections[0].regions[4].calc_on = false;
    edits(
        document,
        &[
            ("a", "b := 2"),
            ("a", "a := 4"),
            ("m", "n := 8"),
            ("x", "x := 2 m"),
            ("m", "m := 6"),
            ("broken", "1 +"),
            ("broken", "a + 1"),
            ("x", "x := ???"),
            ("x", "x := a + m"),
            ("off", "ignored := 9"),
        ],
    )
}

#[test]
fn ambiguous_usage_diagnostics_keep_document_order() -> Result<(), Box<dyn Error>> {
    let mut document = doc(&[("a", "a := 1"), ("x", "x := 2"), ("y", "y := q")]);
    document.sections[0].children = (0..2)
        .map(|i| Section {
            id: format!("step{i}"),
            kind: SectionKind::Sequential,
            regions: vec![math(&format!("q{i}"), "q := 3")],
            ..Section::default()
        })
        .collect();
    edits(
        document,
        &[
            ("x", "x := q"),
            ("y", "y := a"),
            ("x", "x := a"),
            ("y", "y := q"),
        ],
    )
}

#[test]
fn sequential_same_name_chain_reads_previous_definition_and_edits_match_full()
-> Result<(), Box<dyn Error>> {
    const N: usize = 300;
    let units = UnitTable::builtin();
    let regions: Vec<Region> = (0..N)
        .map(|i| {
            math(
                &format!("r{i}"),
                if i == 0 { "x := 1" } else { "x := x + 1" },
            )
        })
        .collect();
    let mut engine = Engine::new(Document {
        sections: vec![Section {
            id: "steps".into(),
            kind: SectionKind::Sequential,
            regions,
            children: vec![Section {
                id: "after".into(),
                kind: SectionKind::Flow,
                regions: vec![math("out", "out := x")],
                ..Section::default()
            }],
            ..Section::default()
        }],
        ..Document::default()
    });
    engine.recompute_all(&(), &units);
    for i in 0..N {
        assert_eq!(
            engine.results().regions[&format!("r{i}")].value,
            Value::number((i + 1) as f64),
            "r{i} 는 바로 앞 정의를 읽는다"
        );
    }
    assert_eq!(
        engine.results().regions["out"].value,
        Value::number(N as f64)
    );
    for (id, source) in [
        ("r150", "x := x + 10"),
        ("r0", "x := 5"),
        ("r299", "x := x * 2"),
    ] {
        engine.apply(
            EditOp::SetSource {
                region: id.into(),
                source: source.into(),
            },
            &(),
            &units,
        )?;
        check(&engine, &units);
    }
    // r0=5, r1..r149 각 +1 → 154, r150 +10 → 164, r151..r298 각 +1 → 312, r299 ×2 → 624.
    assert_eq!(engine.results().regions["out"].value, Value::number(624.0));
    Ok(())
}
