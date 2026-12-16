//! 도면 저장은 D1 도형·안정 id·라벨/구동 식과 미래 키를 원문으로 보존한다.
//! 모르는 도형도 열고 다시 저장할 수 있어야 하므로 여기서는 기하를 강제하지 않는다.
//! 편집·평가 어댑터는 drawing::check 를 먼저 부른다.
use pad_core::regions::{RawSpec, drawing};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, drawing::KEYS)
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    super::raw_encode(spec, map, at)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use pad_core::{Document, KindOp, Region, RegionBody, Section, SetSpec, apply_op};
    use serde_json::json;

    fn spec() -> RawSpec {
        let mut map = json!({"shapes":[
            {"id":"S12","type":"dim","p1":[0,0],"p2":[10,0],"at":[0,4],"label_expr":"L/mm","driving":"2*L","future":{"x":1}},
            {"id":"S15","type":"arc","c":[0,0],"r":4,"start":350,"sweep":-270}
        ],"constraints":[{"future":true}],"exports":{"x":"S12"},"snap":{"osnap":1},"scale":2}).as_object().unwrap().clone();
        decode(&mut map)
    }

    #[test]
    fn all_fields_roundtrip_and_future_shapes_survive() {
        let mut s = spec();
        s.fields[0].1 = json!([{"id":"future","type":"future-shape","data":[1,2]}]).to_string();
        let mut map = Map::new();
        encode(&s, &mut map, "drawing").unwrap();
        assert_eq!(s, decode(&mut map));
        assert!(map.is_empty());
    }

    #[test]
    fn placement_is_one_reversible_op_and_journal_roundtrip() {
        let before = RawSpec::default();
        let mut doc = Document {
            sections: vec![Section {
                id: "s".into(),
                regions: vec![Region {
                    id: "r".into(),
                    body: RegionBody::Drawing(before.clone()),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let op = KindOp::Drawing(SetSpec(spec()));
        let value = super::super::op_to_value("r", &op).unwrap();
        let parsed = crate::kind_op_from_json(value).unwrap();
        let undo = apply_op(&mut doc, parsed).unwrap();
        assert_eq!(doc.sections[0].regions[0].body, RegionBody::Drawing(spec()));
        apply_op(&mut doc, undo).unwrap();
        assert_eq!(doc.sections[0].regions[0].body, RegionBody::Drawing(before));
    }

    #[test]
    fn document_roundtrip_keeps_expressions_and_metadata() {
        let doc = Document {
            sections: vec![Section {
                id: "s".into(),
                regions: vec![Region {
                    id: "r".into(),
                    body: RegionBody::Drawing(spec()),
                    extra: "{\"future_region\":true}".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let text = crate::to_string(&doc).unwrap();
        let (read, _) = crate::from_str(&text).unwrap();
        assert_eq!(read.sections[0].regions[0], doc.sections[0].regions[0]);
        drawing::check(match &read.sections[0].regions[0].body {
            RegionBody::Drawing(s) => s,
            _ => unreachable!(),
        })
        .unwrap();
    }

    #[test]
    fn malformed_raw_json_fails_without_overwriting_output() {
        let s = RawSpec {
            fields: vec![("shapes".into(), "[".into())],
        };
        assert!(encode(&s, &mut Map::new(), "drawing").is_err());
        let bad = json!({"op":"kind","kind":"drawing","region":"r","spec":{"foreign":1}});
        assert!(crate::kind_op_from_json(bad).is_err());
    }
}
