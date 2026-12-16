//! control(K1): 값·범위·선택 항목을 JSON 원문으로 보존한다.
//! 읽을 수 없는 옛/미래 설정은 열기·다시 저장 때 잃지 않는다. 실행 검사는 core::control::check 몫.
use pad_core::regions::{RawSpec, control};
use serde_json::{Map, Value};

pub(super) fn decode(map: &mut Map<String, Value>) -> RawSpec {
    super::raw_decode(map, control::KEYS)
}

pub(super) fn encode(spec: &RawSpec, map: &mut Map<String, Value>, at: &str) -> crate::Result<()> {
    super::raw_encode(spec, map, at)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pad_core::{Document, Region, RegionBody, Section, apply_op};
    use serde_json::json;

    type TestResult = Result<(), Box<dyn std::error::Error>>;
    fn doc(spec: RawSpec) -> Document {
        Document {
            meta: pad_core::DocMeta {
                format_version: crate::FORMAT_VERSION,
                ..Default::default()
            },
            sections: vec![Section {
                id: "s".into(),
                regions: vec![Region {
                    id: "c".into(),
                    body: RegionBody::Control(spec),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }
    }
    fn spec(value: Value) -> RawSpec {
        let mut map = value.as_object().cloned().unwrap_or_default();
        decode(&mut map)
    }
    #[test]
    fn all_six_controls_roundtrip_without_changing_value_types() -> TestResult {
        for body in [
            json!({"kind":"slider","bind":"x","value":0.5,"min":0,"max":1,"step":0.1}),
            json!({"kind":"combo","bind":"x","value":"2","options":[{"label":"둘","value":"2","future":7}]}),
            json!({"kind":"radio","bind":"x","value":2,"options":[{"label":"둘","value":2}]}),
            json!({"kind":"check","bind":"x","value":false}),
            json!({"kind":"textbox","bind":"x","value":"한글\n\r\t\u{0}\"\\"}),
            json!({"kind":"button","bind":"x","value":0}),
        ] {
            let d = doc(spec(body));
            let text = crate::to_string(&d)?;
            assert_eq!(crate::from_str(&text)?.0, d);
            assert_eq!(crate::to_string(&crate::from_str(&text)?.0)?, text);
        }
        Ok(())
    }
    #[test]
    fn incomplete_and_future_controls_are_preserved() -> TestResult {
        for body in [
            json!({}),
            json!({"kind":"slider","bind":"L"}),
            json!({"kind":"future","bind":[],"value":{"x":null}}),
        ] {
            let d = doc(spec(body));
            assert_eq!(crate::from_str(&crate::to_string(&d)?)?.0, d);
        }
        Ok(())
    }
    #[test]
    fn unknown_top_level_and_nested_keys_survive_value_edit() -> TestResult {
        let mut s = spec(
            json!({"kind":"combo","bind":"x","value":1,"options":[{"label":"a","value":1,"future":null},{"label":"b","value":2}]}),
        );
        let original = s.get("options").map(str::to_owned);
        s = control::set_value(&s, json!(2))?;
        assert_eq!(s.get("options"), original.as_deref());
        let mut d = doc(s);
        d.sections[0].regions[0].extra = "{\"future\":{\"x\":1}}".into();
        let text = crate::to_string(&d)?;
        let (back, _) = crate::from_str(&text)?;
        assert!(back.sections[0].regions[0].extra.contains("future"));
        assert_eq!(crate::to_string(&back)?, text);
        Ok(())
    }
    #[test]
    fn gesture_op_is_one_journal_line_and_recovers() -> TestResult {
        let initial = spec(json!({"kind":"slider","bind":"x","value":0,"min":0,"max":10,"step":1}));
        let mut d = doc(initial.clone());
        let op = crate::kind_op_from_json(
            json!({"op":"kind","kind":"control","name":"set","region":"c", "spec":{
                "kind":"slider","bind":"x","value":8,"min":0,"max":10,"step":1
            }}),
        )?;
        // 저널은 worktree target 안에만 쓴다. 시험 파일도 삭제하지 않고 재실행 시 고유 이름을 쓴다.
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/control-tests");
        std::fs::create_dir_all(&dir)?;
        let path = dir.join(format!(
            "gesture-{}-{}.journal",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        let mut journal = crate::Journal::start(&path, &d)?;
        let inverse = apply_op(&mut d, op.clone())?;
        journal.append(&[op])?;
        drop(journal);
        assert_eq!(
            std::fs::read_to_string(&path)?.lines().count(),
            2,
            "머리 한 줄 + op 한 줄"
        );
        let recovered = crate::Journal::recover(&path)?.ok_or("저널 없음")?;
        assert_eq!(recovered.applied, 1);
        assert!(recovered.warnings.is_empty());
        assert_eq!(recovered.doc, d);
        apply_op(&mut d, inverse)?;
        assert_eq!(d, doc(initial));
        Ok(())
    }
}
