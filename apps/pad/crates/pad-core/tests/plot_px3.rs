//! W8-3 PX3a: plot 영역 종류별 프레임(polar·contour·surface·scatter3d). 기대값은 손계산 — 격자 2x3: x=[0,1,2], y=[0,1], z=[[1,2,3],[4,5,6]].
use num_complex::Complex64;
use pad_core::regions::plot::{self, MAX_POINTS, Shape};
use pad_core::{Environment, RawSpec, Validity, Value as Val};
use pad_parse::Name;
use pad_units::{Meta, UnitSystem, UnitTable};
use std::sync::Arc;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn mat(rows: usize, cols: usize, v: &[f64]) -> Val {
    let data = v.iter().map(|x| Complex64::new(*x, 0.0)).collect();
    Val::Matrix { rows, cols, data: Arc::new(data), meta: Meta::default(), validity: Validity::Complete }
}

/// `t` 범위 0..2, `v` [0,1,2], `w` [0,1], `g` 2x3 [[1..3],[4..6]], `bad` 3x2, `big` 500 개 행벡터.
struct Env {
    cancel: bool,
}
impl Environment for Env {
    fn cancelled(&self) -> bool {
        self.cancel
    }
    fn lookup(&self, n: &Name) -> Option<Val> {
        Some(match n.to_string().as_str() {
            "t" => Val::Range(pad_core::Range { start: 0.0, step: 1.0, end: 2.0 }),
            "v" => mat(1, 3, &[0.0, 1.0, 2.0]),
            "w" => mat(1, 2, &[0.0, 1.0]),
            "g" => mat(2, 3, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]),
            "bad" => mat(3, 2, &[1.0; 6]),
            "big" => mat(1, 500, &[0.0; 500]),
            _ => return None,
        })
    }
}

fn spec(kind: &str, traces: &str) -> RawSpec {
    let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
    RawSpec { fields: vec![("kind".into(), q(kind)), ("traces".into(), traces.into())] }
}

fn run(kind: &str, traces: &str) -> Result<plot::Frame, String> {
    plot::evaluate(&spec(kind, traces), &Env { cancel: false }, &UnitTable::builtin(), &UnitSystem::si())
}

fn err(kind: &str, traces: &str) -> String {
    run(kind, traces).err().unwrap_or_default()
}

/// 프레임 바이트를 머리 JSON 과 본문 f64 열로.
fn split(b: &[u8]) -> Result<(serde_json::Value, Vec<f64>), Box<dyn std::error::Error>> {
    assert_eq!(&b[..4], b"PLT1");
    let n = u32::from_le_bytes(b[4..8].try_into()?) as usize;
    let head = serde_json::from_slice(&b[8..8 + n])?;
    let body = b[(8 + n).next_multiple_of(8)..].chunks(8).map(|c| Ok(f64::from_le_bytes(c.try_into()?))).collect::<Result<_, std::array::TryFromSliceError>>()?;
    Ok((head, body))
}

#[test]
fn golden_grid_2x3_byte_layout() -> TestResult {
    for kind in ["contour", "surface"] {
        let f = run(kind, r#"[{"x":"v","y":"w","z":"g","name":"h"}]"#)?;
        assert_eq!(f.series[0].shape, Shape::Grid { nx: 3, ny: 2 });
        let (head, body) = split(&plot::encode(&f))?;
        assert_eq!(head["kind"], kind);
        assert_eq!((&head["series"][0]["nx"], &head["series"][0]["ny"]), (&3.into(), &2.into()));
        assert!(head["series"][0].get("n").is_none());
        assert_eq!(head["units"]["z"], "");
        assert_eq!(body, [0.0, 1.0, 2.0, 0.0, 1.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0], "x 3개, y 2개, z 행 우선");
    }
    Ok(())
}

#[test]
fn golden_scatter3d_triples_and_range() -> TestResult {
    let f = run("scatter3d", r#"[{"x":"v","y":"v*2","z":"v*3"},{"x":"t","y":"t","z":"t*10"}]"#)?;
    let (head, body) = split(&plot::encode(&f))?;
    assert_eq!((&head["series"][0]["n3"], &head["series"][1]["n3"]), (&3.into(), &3.into()));
    assert_eq!(body[..9], [0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 2.0, 4.0, 6.0]);
    assert_eq!(body[9..], [0.0, 0.0, 0.0, 1.0, 1.0, 10.0, 2.0, 2.0, 20.0], "범위 변수는 y·z 를 점마다 돌린다");
    Ok(())
}

#[test]
fn golden_polar_is_xy_pairs_in_rad() -> TestResult {
    let f = run("polar", r#"[{"x":"t","y":"t*2"}]"#)?;
    assert_eq!(f.x_unit, "rad");
    let (head, body) = split(&plot::encode(&f))?;
    assert_eq!(head["series"][0]["n"], 3);
    assert_eq!(body, [0.0, 0.0, 1.0, 2.0, 2.0, 4.0]);
    let deg = run("polar", r#"[{"x":"v*180 deg","y":"v"}]"#)?;
    assert!((deg.series[0].xy[2] - std::f64::consts::PI).abs() < 1e-12, "180 deg 는 pi rad 로 나간다: {:?}", deg.series[0].xy);
    Ok(())
}

#[test]
fn regression_xy_frame_bytes_unchanged() -> TestResult {
    let f = run("xy", r#"[{"x":"t","y":"t","name":"a"}]"#)?;
    let b = plot::encode(&f);
    let n = u32::from_le_bytes(b[4..8].try_into()?) as usize;
    let head = std::str::from_utf8(&b[8..8 + n])?;
    // 3D 로 넓히기 전과 같은 머리(키 순서 포함): z·nx·ny·n3 키가 없다.
    assert_eq!(
        head,
        r#"{"kind":"xy","units":{"x":"","y":"","y2":""},"axes":null,"legend":null,"markers":null,"series":[{"name":"a","axis":"y","style":null,"n":3}]}"#
    );
    assert_eq!(b.len(), (8 + n).next_multiple_of(8) + 3 * 16);
    assert_eq!(&run("scatter", r#"[{"x":"t","y":"t"}]"#).map(|f| f.z_unit)?, &None);
    Ok(())
}

#[test]
fn edge_grid_shape_errors_name_the_field() {
    let e = err("surface", r#"[{"x":"v","y":"w","z":"bad"}]"#);
    assert!(e.contains("traces[0].z") && e.contains("3x2") && e.contains("2x3"), "{e}");
    assert!(err("surface", r#"[{"x":"v","y":"w","z":"v"}]"#).contains("z: 1x3"));
    assert!(err("surface", r#"[{"x":"v","y":"w","z":"5"}]"#).contains("행렬이 필요"));
    assert!(err("contour", r#"[{"x":"v","y":"w"}]"#).contains("traces[0].z"));
    assert!(err("contour", r#"[{"x":"v","y":"w","z":"g"},{"x":"v","y":"w","z":"g"}]"#).contains("계열 하나"));
    assert!(err("surface", r#"[{"x":"nope","y":"w","z":"g"}]"#).contains("traces[0]"));
}

#[test]
fn edge_length_mismatch_and_polar_dimension() {
    assert!(err("scatter3d", r#"[{"x":"v","y":"w","z":"v"}]"#).contains("길이"));
    assert!(err("scatter3d", r#"[{"x":"v","y":"v"}]"#).contains("traces[0].z"));
    assert!(err("polar", r#"[{"x":"5 m","y":"1"}]"#).contains("각도"));
    assert!(err("xy", r#"[{"x":"v","y":"w"}]"#).contains("길이"));
}

#[test]
fn edge_z_units_must_agree_and_show() -> TestResult {
    let f = run("scatter3d", r#"[{"x":"v","y":"v","z":"v*1 m"}]"#)?;
    assert_eq!(f.z_unit.as_deref(), Some("m"));
    assert!(err("scatter3d", r#"[{"x":"v","y":"v","z":"v*1 m"},{"x":"v","y":"v","z":"v*1 s"}]"#).contains("z 축 단위"));
    let cm = plot::evaluate(&spec("scatter3d", r#"[{"x":"v","y":"v","z":"v*1 m"}]"#), &Env { cancel: false }, &UnitTable::builtin(), &UnitSystem::cgs())?;
    assert_eq!((cm.z_unit.as_deref(), cm.series[0].xy[5]), (Some("cm"), 100.0));
    Ok(())
}

#[test]
fn edge_limits_and_cancel() {
    let e = err("surface", r#"[{"x":"big","y":"big","z":"g"}]"#);
    assert!(e.contains("격자 칸") && e.contains(&MAX_POINTS.to_string()), "500x500 은 상한 초과: {e}");
    let cancelled = plot::evaluate(&spec("scatter3d", r#"[{"x":"t","y":"t","z":"t"}]"#), &Env { cancel: true }, &UnitTable::builtin(), &UnitSystem::si());
    assert!(cancelled.err().is_some_and(|e| e.starts_with("traces[0]") && e.contains("취소")));
}
