use super::*;

const N: Cancel<'static> = Cancel::NONE;

fn con(id: &str, kind: &str, of: &[&str]) -> Json {
    json!({"id": id, "kind": kind, "of": of})
}

/// 직각삼각형 도면: 밑변 S1(수평, 구동 3), 높이 S2(수직, 구동 4), 빗변 S5 는 참조 치수(피타고라스 5, 손 계산).
fn triangle(extra: Vec<Json>, drop_vertical: bool) -> Spec {
    let shapes = json!([
        {"id":"S1","type":"line","p1":[0.1,0.1],"p2":[2.5,0.3]},
        {"id":"S2","type":"line","p1":[2.5,0.3],"p2":[2.8,3.0]},
        {"id":"S3","type":"dim","p1":[0,0],"p2":[2.5,0.3],"at":[0,-1],"driving":"3"},
        {"id":"S4","type":"dim","p1":[2.5,0.3],"p2":[2.8,3.0],"at":[4,0],"driving":"4"},
        {"id":"S5","type":"dim","p1":[0,0],"p2":[2.8,3.0],"at":[0,3]}
    ]);
    let mut cons = vec![
        json!({"id":"F","kind":"fix","of":["S1.p1"],"at":[0,0]}),
        con("K1", "coincident", &["S1.p2", "S2.p1"]),
        con("H", "horizontal", &["S1"]),
        con("D1", "coincident", &["S3.p1", "S1.p1"]),
        con("D2", "coincident", &["S3.p2", "S1.p2"]),
        con("D3", "coincident", &["S4.p1", "S2.p1"]),
        con("D4", "coincident", &["S4.p2", "S2.p2"]),
        con("D5", "coincident", &["S5.p1", "S1.p1"]),
        con("D6", "coincident", &["S5.p2", "S2.p2"]),
    ];
    if !drop_vertical {
        cons.push(con("V", "vertical", &["S2"]));
    }
    cons.extend(extra);
    Spec {
        fields: vec![
            ("shapes".into(), shapes.to_string()),
            ("constraints".into(), Json::Array(cons).to_string()),
            ("exports".into(), json!({"hyp":"S5","w":"S3","gone":"S9"}).to_string()),
            ("scale".into(), "2".into()),
        ],
    }
}

fn values() -> HashMap<String, f64> {
    HashMap::from([("S3".into(), 3.0), ("S4".into(), 4.0)])
}

fn export<'a>(r: &'a Report, name: &str) -> &'a Export {
    r.exports.iter().find(|e| e.name == name).unwrap()
}

#[test]
fn golden_right_triangle_exports() {
    let mut sk = Sketch::new(&triangle(vec![], false), &values()).unwrap();
    let r = sk.solve(N).unwrap();
    assert_eq!((r.diagnosis.clone(), r.dof), (Diagnosis::Solved, 0), "{r:?}");
    assert!((export(&r, "hyp").value - 5.0).abs() < 1e-6 && !export(&r, "hyp").partial);
    assert!(export(&r, "w").driving && (export(&r, "w").value - 3.0).abs() < 1e-12);
    assert_eq!(r.issues, vec!["내보내기 'gone': 치수 'S9' 가 없습니다".to_string()]);
    let shapes = sk.shapes();
    assert!((shapes[1]["p2"][1].as_f64().unwrap() - 4.0).abs() < 1e-6);
}

#[test]
fn golden_under_constrained_export_is_partial() {
    let mut sk = Sketch::new(&triangle(vec![], true), &values()).unwrap();
    let r = sk.solve(N).unwrap();
    assert_eq!((r.diagnosis.clone(), r.dof), (Diagnosis::Under, 1));
    assert!(export(&r, "hyp").partial, "수직이 없으면 빗변이 정해지지 않는다");
    assert!(!export(&r, "w").partial, "구동 치수는 항상 확정");
}

#[test]
fn edge_conflict_names_constraints_and_keeps_last_solution() {
    let spec = triangle(vec![json!({"id":"X","kind":"distance","of":["S1.p1","S1.p2"],"value":9})], false);
    let mut sk = Sketch::new(&spec, &values()).unwrap();
    let before = sk.shapes();
    let r = sk.solve(N).unwrap();
    assert!(matches!(r.diagnosis, Diagnosis::Conflict(_)), "{:?}", r.diagnosis);
    assert!(r.involved.contains(&"X".into()) && r.involved.contains(&"S3".into()), "{:?}", r.involved);
    assert_eq!(sk.shapes(), before);
    assert!(export(&r, "hyp").stale);
}

#[test]
fn edge_redundant_is_reported_but_solved() {
    let spec = triangle(vec![con("H2", "horizontal", &["S1"])], false);
    let r = Sketch::new(&spec, &values()).unwrap().solve(N).unwrap();
    assert!(matches!(r.diagnosis, Diagnosis::Redundant(_)), "{:?}", r.diagnosis);
    assert!(r.involved.contains(&"H".into()) && r.involved.contains(&"H2".into()), "{:?}", r.involved);
}

#[test]
fn edge_unreadable_items_are_skipped_not_fatal() {
    let extra = vec![
        con("U", "tangent", &["S1", "S2"]),
        con("B", "parallel", &["S1", "S404"]),
        json!({"future": true}),
        json!({"id":"R","kind":"radius","of":["S1"],"value":2}),
    ];
    let mut sk = Sketch::new(&triangle(extra, false), &HashMap::from([("S3".into(), 3.0)])).unwrap();
    let r = sk.solve(N).unwrap();
    let text = r.issues.join("|");
    for needle in ["U:", "B:", "C13:", "R:", "S4: 구동 치수 값"] {
        assert!(text.contains(needle), "{needle} 없음: {text}");
    }
    assert!(r.diagnosis.is_solved(), "구동 S4 가 빠져도 나머지는 풀린다: {:?}", r.diagnosis);
}

#[test]
fn regression_report_json_contract() {
    let mut sk = Sketch::new(&triangle(vec![], true), &values()).unwrap();
    let j = sk.solve(N).unwrap().to_json();
    assert_eq!((j["status"].as_str(), j["dof"].as_u64()), (Some("under"), Some(1)));
    let hyp = j["exports"].as_array().unwrap().iter().find(|e| e["name"] == "hyp").unwrap();
    assert_eq!((hyp["partial"].as_bool(), hyp["driving"].as_bool()), (Some(true), Some(false)));
    assert!(j["involved"].as_array().unwrap().is_empty());
}

#[test]
fn edge_zero_and_bad_values() {
    let spec = triangle(vec![], false);
    for bad in [0.0, -1.0, f64::NAN] {
        let r = Sketch::new(&spec, &HashMap::from([("S3".into(), bad), ("S4".into(), 4.0)])).unwrap().solve(N).unwrap();
        assert!(r.issues.iter().any(|i| i.starts_with("S3:")), "{bad}: {:?}", r.issues);
    }
    assert!(Sketch::new(&Spec { fields: vec![("shapes".into(), "{}".into())] }, &HashMap::new()).is_err());
}

#[test]
fn regression_spec_roundtrip_keeps_other_keys_and_is_stable() {
    let spec = triangle(vec![], false);
    let mut sk = Sketch::new(&spec, &values()).unwrap();
    sk.solve(N).unwrap();
    let solved = sk.spec();
    assert_eq!(solved.get("scale"), Some("2"));
    assert_eq!(solved.get("constraints"), spec.get("constraints"));
    assert!(super::super::check(&solved).is_ok());
    // 푼 좌표에서 다시 열어 풀면 같은 해(다시 열 때 같은 해).
    let mut again = Sketch::new(&solved, &values()).unwrap();
    again.solve(N).unwrap();
    assert_eq!(again.spec(), solved);
}

#[test]
fn regression_drag_keeps_constraints_and_last_solution_on_conflict() {
    let mut sk = Sketch::new(&triangle(vec![], true), &values()).unwrap();
    sk.solve(N).unwrap();
    // 수직 구속이 없어 B(3,0) 에서 거리 4 인 원 위(-0.2,2.4)로 끌 수 있다(손 계산 3.2²+2.4²=16).
    let r = sk.drag("S2.p2", [-0.2, 2.4], N).unwrap();
    assert!(r.diagnosis.is_solved(), "{:?}", r.diagnosis);
    let p = sk.shapes()[1]["p2"].clone();
    assert!((p[0].as_f64().unwrap() + 0.2).abs() < 1e-6);
    // 길이 4 와 어긋나는 점으로 끌면 모순: 마지막 해 유지.
    let before = sk.shapes();
    let r = sk.drag("S2.p2", [0.5, 30.0], N).unwrap();
    assert!(matches!(r.diagnosis, Diagnosis::Conflict(_)));
    assert_eq!(sk.shapes(), before);
    assert!(sk.drag("S2.zz", [0.0, 0.0], N).is_err());
}

/// 파일에서 온 구속 값이 어떤 모양이어도 panic 이 아니라 읽지 못한 항목(issues)으로 돌아온다.
#[test]
fn regression_malformed_constraints_never_panic() {
    let shapes = json!([
        {"id":"S1","type":"line","p1":[0,0],"p2":[10,0]},
        {"id":"S2","type":"line","p1":[0,5],"p2":[10,5]},
        {"id":"S3","type":"circle","c":[20,0],"r":3}
    ]);
    let bad = [
        json!({"id":"a","kind":"fix","of":["S1.p1"],"at":[]}),
        json!({"id":"b","kind":"fix","of":["S1.p1"],"at":[1]}),
        json!({"id":"c","kind":"fix","of":["S1.p1"],"at":"x"}),
        json!({"id":"d","kind":"fix","of":["S1.p1"],"at":{}}),
        json!({"id":"e","kind":"fix","of":[],"at":[]}),
        json!({"id":"f","kind":"fix","of":[null,1,["S1.p1"]]}),
        json!({"id":"g","kind":"coincident","of":["S1.p1","S1.p1"]}),
        json!({"id":"h","kind":"parallel","of":["S1","S1"]}),
        json!({"id":"i","kind":"distance","of":["S1.p1","S1.p1"],"value":1}),
        json!({"id":"j","kind":"radius","of":["S1"],"value":1}),
        json!({"id":"k","kind":"radius","of":["S3"],"value":1e308}),
        json!({"id":"l","kind":"distance","of":["S1.p1","S2.p1"],"value":null}),
        json!({"id":"m","kind":["x"],"of":"S1"}),
        json!({"id":7,"kind":"horizontal","of":["S1.p1","S1.p2","S2.p1"]}),
        json!("nothing"),
        json!(null),
    ];
    for c in bad {
        let spec = Spec { fields: vec![("shapes".into(), shapes.to_string()), ("constraints".into(), Json::Array(vec![c.clone()]).to_string()), ("exports".into(), json!({"a":{"measure":"angle","of":["S1","S2"]}}).to_string())] };
        let mut sk = Sketch::new(&spec, &HashMap::new()).unwrap();
        let _ = sk.solve(N);
        let _ = sk.drag("S1.p2", [1.0, 1.0], N);
        let _ = sk.shapes();
        let _ = crate::regions::drawing::evaluate_drawing(&spec, &(), &pad_units::UnitTable::builtin());
    }
}

fn angle_spec(second: [[f64; 2]; 2], extra: Vec<Json>) -> Spec {
    let shapes = json!([
        {"id":"S1","type":"line","p1":[0,0],"p2":[10,0]},
        {"id":"S2","type":"line","p1":second[0],"p2":second[1]}
    ]);
    let mut cons = vec![
        json!({"id":"F1","kind":"fix","of":["S1.p1"],"at":[0,0]}),
        json!({"id":"F2","kind":"fix","of":["S1.p2"],"at":[10,0]}),
        json!({"id":"F3","kind":"fix","of":["S2.p1"],"at":second[0]}),
    ];
    cons.extend(extra);
    Spec { fields: vec![("shapes".into(), shapes.to_string()), ("constraints".into(), Json::Array(cons).to_string()), ("exports".into(), json!({"ang":{"measure":"angle","of":["S1","S2"]}}).to_string())] }
}

/// 두 선이 평행(0°·180°)이어도 한쪽 끝이 자유로 돌 수 있으면 각은 정해지지 않은 값(partial)이다. 평행 구속이 있으면 확정.
#[test]
fn regression_parallel_lines_angle_with_free_rotation_is_partial() {
    for (second, label) in [([[0.0, 5.0], [10.0, 5.0]], "0도"), ([[10.0, 5.0], [0.0, 5.0]], "180도")] {
        let r = Sketch::new(&angle_spec(second, vec![]), &HashMap::new()).unwrap().solve(N).unwrap();
        assert!(r.dof > 0 && export(&r, "ang").partial, "{label}: 자유 회전이 남았는데 확정으로 나감 {:?}", r.exports);
        let r = Sketch::new(&angle_spec(second, vec![con("P", "parallel", &["S1", "S2"])]), &HashMap::new()).unwrap().solve(N).unwrap();
        assert!(!export(&r, "ang").partial, "{label}: 평행 구속이 있으면 확정 {:?}", r.exports);
    }
    // 매끈한 곳(30°)은 같은 판정: 자유 회전이면 partial, 두 선이 모두 고정이면 확정.
    let r = Sketch::new(&angle_spec([[0.0, 5.0], [8.66, 10.0]], vec![]), &HashMap::new()).unwrap().solve(N).unwrap();
    assert!(export(&r, "ang").partial);
    let fixed = angle_spec([[0.0, 5.0], [8.66, 10.0]], vec![json!({"id":"F4","kind":"fix","of":["S2.p2"],"at":[8.66,10.0]})]);
    let r = Sketch::new(&fixed, &HashMap::new()).unwrap().solve(N).unwrap();
    assert!(!export(&r, "ang").partial, "{:?}", r.exports);
}
