//! .odpad 읽기·쓰기 시험. 기대값은 design-plan 2.2절 규칙에서 직접 정한다(구현 출력을 정답으로 쓰지 않음).
use pad_core::{DocMeta, Document, Region, RegionBody, Section, SectionKind};
use pad_file::{Error, Warning, from_str, read, to_string, write};
use std::{error::Error as StdError, fs, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-file", name)
}

fn sample() -> Document {
    Document {
        id: "d1".into(),
        meta: DocMeta {
            title: "보".into(),
            format_version: (1, 7),
            units_system: "SI".into(),
            ..DocMeta::default()
        },
        sections: vec![Section {
            id: "s1".into(),
            name: Some("본문".into()),
            kind: SectionKind::Flow,
            regions: vec![
                Region { id: "r1".into(), calc_on: true, show_steps: false, body: RegionBody::Math { source: "F := m * a".into() }, extra: String::new(), ..Default::default() },
                Region {
                    id: "r2".into(),
                    calc_on: false, show_steps: false,
                    body: RegionBody::Text(r#"{"type":"doc","content":[]}"#.into()),
                    extra: String::new(), ..Default::default()
                },
            ],
            children: vec![Section {
                id: "s2".into(),
                name: None,
                kind: SectionKind::HiddenIf("x > 1".into()),
                regions: vec![],
                children: vec![],
                extra: String::new(), ..Default::default()
            }],
            extra: String::new(), ..Default::default()
        }],
        board: String::new(),
    }
}

const GOLDEN: &str = r#"{
  "id": "d1",
  "meta": {
    "title": "보",
    "format_version": {
      "major": 1,
      "minor": 7
    },
    "units_system": "SI",
    "page": {
      "size": "A4",
      "orientation": "portrait"
    }
  },
  "sections": [
    {
      "id": "s1",
      "name": "본문",
      "kind": "flow",
      "regions": [
        {
          "id": "r1",
          "type": "math",
          "calc_on": true,
          "source": "F := m * a"
        },
        {
          "id": "r2",
          "type": "text",
          "calc_on": false,
          "body": {
            "type": "doc",
            "content": []
          }
        }
      ],
      "children": [
        {
          "id": "s2",
          "kind": "hidden_if",
          "hidden_if": "x > 1",
          "regions": [],
          "children": []
        }
      ]
    }
  ]
}
"#;

// 부 판 8 파일(이 앱이 아는 가장 높은 판 1.7 보다 새 판): 모르는 키(루트·meta·구역·math·text)와 모르는 영역 종류, 키 순서는 일부러 사전순이 아니다.
const NEWER: &str = r#"{
  "id": "d1",
  "meta": {
    "title": "보",
    "format_version": {
      "major": 1,
      "minor": 11
    },
    "units_system": "SI",
    "page": {
      "size": "A4",
      "orientation": "portrait"
    },
    "zeta": 1,
    "alpha": {
      "q": [
        1,
        2.5
      ]
    }
  },
  "sections": [
    {
      "id": "s1",
      "kind": "flow",
      "regions": [
        {
          "id": "r1",
          "type": "math",
          "calc_on": true,
          "source": "a := 1",
          "layout": {
            "y": 2,
            "x": 1
          }
        },
        {
          "id": "r2",
          "type": "plot3",
          "calc_on": false,
          "traces": [
            {
              "z": 1,
              "a": 2
            }
          ]
        },
        {
          "id": "r3",
          "type": "text",
          "calc_on": true,
          "body": {
            "type": "doc"
          },
          "tags": [
            "b",
            "a"
          ]
        }
      ],
      "children": [],
      "collapsed": true
    }
  ],
  "styles": {
    "b": 1,
    "a": 2
  }
}
"#;

#[test]
fn golden_output_fixes_keys_indent_and_lf() -> TestResult {
    let text = to_string(&sample())?;
    assert_eq!(text, GOLDEN);
    assert!(!text.contains('\r') && !text.starts_with('\u{feff}'));
    Ok(())
}

#[test]
fn roundtrip_string_and_file() -> TestResult {
    let doc = sample();
    let (back, warnings) = from_str(&to_string(&doc)?)?;
    assert_eq!(back, doc);
    assert!(warnings.is_empty());

    let path = dir("roundtrip")?.join("a.odpad");
    write(&path, &doc)?;
    write(&path, &doc)?; // 덮어쓰기도 같은 결과
    let (back, warnings) = read(&path)?;
    assert_eq!(back, doc);
    assert!(warnings.is_empty());
    assert_eq!(fs::read_to_string(&path)?, GOLDEN);
    assert_eq!(fs::read_dir(path.parent().ok_or("부모 없음")?)?.count(), 1, "임시 파일이 남음");
    Ok(())
}

#[test]
fn newer_minor_opens_with_warnings_and_preserves_unknowns_byte_for_byte() -> TestResult {
    let (doc, warnings) = from_str(NEWER)?;
    assert_eq!(doc.meta.format_version, (1, 11));
    assert!(warnings.contains(&Warning::NewerMinor { file: (1, 11) }));
    assert!(warnings.contains(&Warning::UnknownRegion { id: "r2".into(), kind: "plot3".into() }));
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownKeys { at, keys } if at == "$" && keys == &["styles"])));
    assert!(warnings.iter().any(|w| matches!(w, Warning::UnknownKeys { at, .. } if at == "sections[0].regions[0]")));
    // 알려진 영역은 평소처럼 모델에 올라온다.
    assert_eq!(doc.sections[0].regions[0].body, RegionBody::Math { source: "a := 1".into() });
    assert_eq!(doc.sections[0].regions[2].body, RegionBody::Text(r#"{"type":"doc"}"#.into()));

    let text = to_string(&doc)?;
    assert_eq!(text, NEWER, "모르는 영역·키가 원문 그대로(키 순서 포함) 돌아오지 않음");
    // 한 번 더 왕복해도 같다(멱등).
    assert_eq!(to_string(&from_str(&text)?.0)?, NEWER);
    Ok(())
}

#[test]
fn older_version_reads_and_save_upgrades() -> TestResult {
    let old = GOLDEN.replace(r#""major": 1"#, r#""major": 0"#);
    let (doc, warnings) = from_str(&old)?;
    assert_eq!(warnings, vec![Warning::OlderVersion { file: (0, 7) }]);
    assert_eq!(doc.meta.format_version, (0, 7));
    assert_eq!(to_string(&doc)?, GOLDEN);
    Ok(())
}

#[test]
fn newer_major_is_rejected_before_structure_checks() {
    let text = r#"{"meta":{"format_version":{"major":2,"minor":0}},"sections":"이제 배열이 아님"}"#;
    assert!(matches!(from_str(text), Err(Error::UnsupportedMajor { file: (2, 0) })));
    let msg = from_str(text).map(|_| ()).unwrap_err().to_string();
    assert!(msg.contains("2.0") && msg.contains("1.7"), "{msg}");
}

#[test]
fn bad_input_is_an_error_not_a_panic() {
    assert!(matches!(from_str(""), Err(Error::Empty)));
    assert!(matches!(from_str("  \n"), Err(Error::Empty)));
    assert!(matches!(from_str("{"), Err(Error::Json(_))));
    assert!(matches!(from_str("[]"), Err(Error::Invalid { .. })));
    assert!(matches!(from_str("{}"), Err(Error::Invalid { .. })), "meta 없음");
    let fv = r#""meta":{"format_version":{"major":1,"minor":1}}"#;
    for body in [
        r#""sections":{}"#,
        r#""sections":[{"kind":"warp"}]"#,
        r#""sections":[{"kind":"hidden_if"}]"#,
        r#""sections":[{"regions":[{"type":"math","id":"a"}]}]"#,
        r#""sections":[{"regions":[{"id":"a"}]}]"#,
        r#""sections":[{"regions":[{"type":"math","source":"a","calc_on":"yes"}]}]"#,
        r#""sections":[7]"#,
    ] {
        let text = format!("{{{fv},{body}}}");
        assert!(matches!(from_str(&text), Err(Error::Invalid { .. })), "{text}");
    }
    let bad_version = r#"{"meta":{"format_version":{"major":-1,"minor":1}}}"#;
    assert!(matches!(from_str(bad_version), Err(Error::Invalid { .. })));
}

#[test]
fn bom_is_tolerated_on_read_and_never_written() -> TestResult {
    let (doc, _) = from_str(&format!("\u{feff}{GOLDEN}"))?;
    assert_eq!(doc, sample());
    Ok(())
}

#[test]
fn duplicate_ids_keep_their_own_unknown_keys() -> TestResult {
    let text = r#"{"meta":{"format_version":{"major":1,"minor":7}},"sections":[
        {"id":"s","kind":"flow","regions":[],"children":[],"k":1},
        {"id":"s","kind":"flow","regions":[],"children":[],"k":2}]}"#;
    let (doc, _) = from_str(text)?;
    let out = to_string(&doc)?;
    assert!(out.find(r#""k": 1"#) < out.find(r#""k": 2"#));
    assert_eq!(from_str(&out)?.0, doc);
    Ok(())
}

#[test]
fn deleted_node_drops_its_unknown_keys() -> TestResult {
    let (mut doc, _) = from_str(NEWER)?;
    doc.sections[0].regions.remove(0);
    let out = to_string(&doc)?;
    assert!(!out.contains("layout"));
    assert!(out.contains("traces") && out.contains("styles"));
    Ok(())
}

#[test]
fn failed_save_leaves_original_untouched() -> TestResult {
    let d = dir("fail")?;
    let path = d.join("a.odpad");
    write(&path, &sample())?;

    // 직렬화 단계 실패(보관 원문이 깨짐): 원본 그대로, 임시 파일 없음
    let mut broken = sample();
    broken.meta.root_extra = "{깨짐".into();
    assert!(matches!(write(&path, &broken), Err(Error::Invalid { .. })));
    assert_eq!(fs::read_to_string(&path)?, GOLDEN);

    let mut broken = sample();
    broken.sections[0].regions[1].body = RegionBody::Text("{깨짐".into());
    assert!(write(&path, &broken).is_err());
    assert_eq!(fs::read_to_string(&path)?, GOLDEN);
    assert_eq!(fs::read_dir(&d)?.count(), 1, "임시 파일이 남음");

    // 교체 단계 실패(대상이 폴더): 폴더 그대로, 임시 파일 없음
    let target = d.join("folder.odpad");
    fs::create_dir(&target)?;
    fs::write(target.join("keep.txt"), "x")?;
    assert!(matches!(write(&target, &sample()), Err(Error::Io(_))));
    assert_eq!(fs::read_to_string(target.join("keep.txt"))?, "x");
    assert_eq!(fs::read_dir(&d)?.count(), 2, "임시 파일이 남음");

    // 잘못된 경로
    assert!(matches!(write(d.join("없는폴더").join("a.odpad"), &sample()), Err(Error::Io(_))));
    assert!(matches!(write(&d, &sample()), Err(Error::Io(_))), "폴더 자체를 파일로 씀");
    assert!(matches!(read(d.join("없음.odpad")), Err(Error::Io(_))));
    Ok(())
}

#[test]
fn read_empty_file_is_error() -> TestResult {
    let path = dir("empty")?.join("e.odpad");
    fs::write(&path, "")?;
    assert!(matches!(read(&path), Err(Error::Empty)));
    Ok(())
}
