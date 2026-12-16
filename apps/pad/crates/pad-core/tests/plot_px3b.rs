//! W8-3 PX3b: plot 영역 통계 종류(bar·histogram·box) 프레임. 기대값은 손계산.
//! h8 = 0..7 (n=8, Sturges 구간 4개, 경계 0·1.75·3.5·5.25·7) · d9 = 1..9 (R-7 사분위 3·5·7) · o9 = 1..8 과 100.
use num_complex::Complex64;
use pad_core::regions::plot::{self, MAX_BINS, Shape};
use pad_core::{Environment, RawSpec, Validity, Value as Val};
use pad_parse::Name;
use pad_units::{Meta, UnitSystem, UnitTable};
use std::sync::Arc;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn row(v: &[f64]) -> Val {
    let data = v.iter().map(|x| Complex64::new(*x, 0.0)).collect();
    Val::Matrix { rows: 1, cols: v.len(), data: Arc::new(data), meta: Meta::default(), validity: Validity::Complete }
}

struct Env;
impl Environment for Env {
    fn lookup(&self, n: &Name) -> Option<Val> {
        let seq = |a: i32, b: i32| (a..=b).map(f64::from).collect::<Vec<_>>();
        Some(match n.to_string().as_str() {
            "h8" => row(&seq(0, 7)),
            "d9" => row(&seq(1, 9)),
            "o9" => row(&[seq(1, 8), vec![100.0]].concat()),
            "same" => row(&[3.0, 3.0, 3.0]),
            "one" => row(&[4.0]),
            "nan" => row(&[1.0, f64::NAN, 3.0]),
            "none" => row(&[]),
            "v" => row(&[0.0, 1.0, 2.0]),
            "edge" => row(&[-1.0, 0.555_555_555_555_555_5, 1.0]),
            "wide" => row(&[-1e308, 1e308]),
            "tiny" => row(&[0.0, 5e-324]),
            "big1" => row(&[1e16, 1e16]),
            "tenth" => row(&[0.1, 0.1, 0.1, 0.1, 0.1]),
            "m5" => row(&[-5.0, -1.0, 0.0]),
            "dec" => row(&[-0.5, 0.1, 0.2, 0.4]),
            g if g.starts_with('g') => {
                let p: Vec<f64> = g[1..].split('x').map(|t| t.parse::<f64>().map(|v| v - 10.0)).collect::<Result<_, _>>().ok()?;
                row(&p)
            }
            q if q.starts_with('q') => {
                let p: Vec<f64> = q[1..].split('x').map(|t| t.parse::<f64>().map(|v| v / 10.0)).collect::<Result<_, _>>().ok()?;
                row(&p)
            }
            _ => return None,
        })
    }
}

fn run_in(kind: &str, traces: &str, system: &UnitSystem) -> Result<plot::Frame, String> {
    let q = serde_json::to_string(kind).unwrap_or_default();
    plot::evaluate(&RawSpec { fields: vec![("kind".into(), q), ("traces".into(), traces.into())] }, &Env, &UnitTable::builtin(), system)
}

fn run(kind: &str, traces: &str) -> Result<plot::Frame, String> {
    run_in(kind, traces, &UnitSystem::si())
}

fn err(kind: &str, traces: &str) -> String {
    run(kind, traces).err().unwrap_or_default()
}

fn split(b: &[u8]) -> Result<(serde_json::Value, Vec<f64>), Box<dyn std::error::Error>> {
    let n = u32::from_le_bytes(b[4..8].try_into()?) as usize;
    let head = serde_json::from_slice(&b[8..8 + n])?;
    let body = b[(8 + n).next_multiple_of(8)..].chunks(8).map(|c| Ok(f64::from_le_bytes(c.try_into()?))).collect::<Result<_, std::array::TryFromSliceError>>()?;
    Ok((head, body))
}

#[test]
fn golden_histogram_sturges_edges_and_counts() -> TestResult {
    let f = run("histogram", r#"[{"y":"h8"}]"#)?;
    assert_eq!(f.series[0].shape, Shape::Hist { bins: 4 });
    let (head, body) = split(&plot::encode(&f))?;
    assert_eq!(head["series"][0]["bins"], 4);
    assert_eq!(body, [0.0, 1.75, 3.5, 5.25, 7.0, 2.0, 2.0, 2.0, 2.0], "경계 5개 + 개수 4개, 마지막 구간만 오른쪽이 닫힘");
    assert_eq!((f.x_unit.as_str(), f.y_unit.as_str()), ("", ""));
    Ok(())
}

#[test]
fn golden_histogram_explicit_bins_and_units() -> TestResult {
    let f = run("histogram", r#"[{"x":"2","y":"h8"}]"#)?;
    assert_eq!(f.series[0].xy, [0.0, 3.5, 7.0, 4.0, 4.0]);
    let cm = run_in("histogram", r#"[{"x":"1","y":"h8*1 m"}]"#, &UnitSystem::cgs())?;
    assert_eq!((cm.x_unit.as_str(), cm.y_unit.as_str()), ("cm", ""), "값 단위는 x 축, 개수는 단위 없음");
    assert_eq!(cm.series[0].xy, [0.0, 700.0, 8.0]);
    let same = run("histogram", r#"[{"y":"same"}]"#)?;
    assert_eq!(same.series[0].xy, [2.5, 3.5, 3.0], "값이 모두 같으면 ±0.5 폭 구간 하나");
    let one = run("histogram", r#"[{"y":"one"}]"#)?;
    assert_eq!(one.series[0].xy, [3.5, 4.5, 1.0]);
    Ok(())
}

#[test]
fn golden_box_quartiles_whiskers_outliers() -> TestResult {
    let f = run("box", r#"[{"y":"d9","name":"a"},{"y":"o9"}]"#)?;
    assert_eq!((f.series[0].shape, f.series[1].shape), (Shape::Box { out: 0 }, Shape::Box { out: 1 }));
    assert_eq!(f.series[0].xy, [1.0, 3.0, 5.0, 7.0, 9.0], "R-7: Q1 3, 중앙값 5, Q3 7, 울타리 -3~13 안에 전부");
    assert_eq!(f.series[1].xy, [1.0, 3.0, 5.0, 7.0, 8.0, 100.0], "위 울타리 13 → 수염은 8, 100 은 이상점");
    let (head, _) = split(&plot::encode(&f))?;
    assert_eq!((&head["series"][0]["out"], &head["series"][1]["out"]), (&0.into(), &1.into()));
    let two = run("box", r#"[{"y":"v"}]"#)?;
    assert_eq!(two.series[0].xy, [0.0, 0.5, 1.0, 1.5, 2.0], "n=3: 사분위는 칸 사이 보간");
    Ok(())
}

#[test]
fn golden_bar_is_xy_pairs() -> TestResult {
    let f = run("bar", r#"[{"x":"v","y":"v*2","name":"b"}]"#)?;
    assert_eq!(f.series[0].shape, Shape::Xy);
    assert_eq!(f.series[0].xy, [0.0, 0.0, 1.0, 2.0, 2.0, 4.0]);
    assert!(err("bar", r#"[{"y":"v"}]"#).contains("traces[0].x"), "bar 는 x 필수");
    Ok(())
}

#[test]
fn edge_bad_values_are_errors() {
    for kind in ["histogram", "box"] {
        let e = err(kind, r#"[{"y":"none"}]"#); assert!(e.contains("traces[0].y"), "{kind} 빈 벡터(엔진이 빈 행렬을 거절): {e}");
        let e = err(kind, r#"[{"y":"nan"}]"#); assert!(e.contains("traces[0].y") && e.contains("유한하지 않"), "{kind} NaN(엔진이 거절): {e}");
        assert!(err(kind, r#"[{"y":"nope"}]"#).contains("traces[0]"), "{kind} 모르는 이름");
    }
    assert!(err("histogram", r#"[{"y":"h8"},{"y":"h8"}]"#).contains("계열 하나"));
    for bad in ["0", "1.5", "-2", "3 m", "v", "nope"] {
        assert!(err("histogram", &format!(r#"[{{"x":"{bad}","y":"h8"}}]"#)).contains("traces[0].x"), "구간 수 {bad}");
    }
    assert!(run("histogram", &format!(r#"[{{"x":"{MAX_BINS}","y":"h8"}}]"#)).is_ok());
    assert!(err("histogram", &format!(r#"[{{"x":"{}","y":"h8"}}]"#, MAX_BINS + 1)).contains("정수"));
}

#[test]
fn edge_mixed_units_in_box_is_error() {
    assert!(err("box", r#"[{"y":"d9*1 m"},{"y":"d9*1 s"}]"#).contains("단위"));
    assert!(run("box", r#"[{"y":"d9*1 m"},{"y":"d9*1 s","axis":"y2"}]"#).is_ok());
    let cm = run_in("box", r#"[{"y":"d9*1 m"}]"#, &UnitSystem::cgs()).map(|f| (f.y_unit, f.series[0].xy[1]));
    assert_eq!(cm, Ok(("cm".to_owned(), 300.0)));
}

#[test]
fn check_allows_missing_x_only_for_stat_kinds() {
    let spec = |kind: &str, traces: &str| RawSpec { fields: vec![("kind".into(), format!("\"{kind}\"")), ("traces".into(), traces.into())] };
    assert!(plot::check(&spec("histogram", r#"[{"y":"h8"}]"#)).is_ok());
    assert!(plot::check(&spec("box", r#"[{"y":"h8"}]"#)).is_ok());
    assert!(plot::check(&spec("bar", r#"[{"y":"h8"}]"#)).is_err());
    assert!(plot::check(&spec("xy", r#"[{"y":"h8"}]"#)).is_err());
    assert!(plot::check(&spec("histogram", r#"[{"x":"2","y":"h8"}]"#)).is_ok());
    assert!(plot::check(&spec("histogram", r#"[{"x":"2"}]"#)).is_err(), "y 는 늘 필수");
}

#[test]
fn fix1_histogram_counts_against_drawn_edges() -> TestResult {
    let (_, body) = split(&plot::encode(&run("histogram", r#"[{"x":"9","y":"edge"}]"#)?))?;
    let (edges, counts) = body.split_at(10);
    let v = 0.555_555_555_555_555_5;
    let k = (0..9).find(|i| edges[*i] <= v && v < edges[i + 1]).unwrap_or(99);
    assert_eq!(counts[k], 1.0, "가운데 값은 그리는 경계로 [경계i, 경계i+1) 인 구간에 센다: {edges:?} {counts:?}");
    assert_eq!(counts.iter().sum::<f64>(), 3.0);
    Ok(())
}

#[test]
fn fix1_histogram_extreme_ranges() -> TestResult {
    let (_, body) = split(&plot::encode(&run("histogram", r#"[{"x":"2","y":"wide"}]"#)?))?;
    assert_eq!(body, [-1e308, 0.0, 1e308, 1.0, 1.0], "넘치지 않고 양 끝이 각 구간에");
    let e = err("histogram", r#"[{"x":"2","y":"tiny"}]"#);
    assert!(e.contains("구간 경계"), "폭 소실은 오류로 거절: {e}");
    let (_, body) = split(&plot::encode(&run("histogram", r#"[{"y":"big1"}]"#)?))?;
    assert!(body[0] < 1e16 && 1e16 < body[1] && body[2] == 2.0, "큰 동일값도 폭이 남는다: {body:?}");
    Ok(())
}

#[test]
fn fix1_box_quartile_no_overflow() -> TestResult {
    let (_, body) = split(&plot::encode(&run("box", r#"[{"y":"wide"}]"#)?))?;
    assert_eq!(body, [-1e308, -5e307, 0.0, 5e307, 1e308], "이상점 없이 정상 사분위");
    let (_, body) = split(&plot::encode(&run("box", r#"[{"y":"tenth"}]"#)?))?;
    assert_eq!(body, [0.1; 5], "같은 값의 분위수는 그 값 그대로");
    Ok(())
}

#[test]
fn fix2_normal_input_keeps_first_implementation_rounding() -> TestResult {
    let (_, body) = split(&plot::encode(&run("histogram", r#"[{"x":"5","y":"m5"}]"#)?))?;
    assert_eq!(body[6..], [1.0, 0.0, 0.0, 0.0, 2.0], "경계 -1 이 그대로라 -1 은 마지막 구간");
    let (_, body) = split(&plot::encode(&run("box", r#"[{"y":"dec"}]"#)?))?;
    assert_eq!(body.len(), 5, "이상점 없음: {body:?}");
    Ok(())
}

/// 처음 구현(886d084)의 경계·개수 식 — 참조 구현.
fn first_histogram(vals: &[f64], bins: usize) -> Vec<f64> {
    let (lo, hi) = vals.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    let w = (hi - lo) / bins as f64;
    let mut counts = vec![0.0; bins];
    for v in vals {
        counts[(((v - lo) / w) as usize).min(bins - 1)] += 1.0;
    }
    (0..=bins).map(|i| if i == bins { hi } else { lo + w * i as f64 }).chain(counts).collect()
}

/// 처음 구현(886d084)의 사분위·상자 식 — 참조 구현.
fn first_box(vals: &[f64]) -> Vec<f64> {
    let q = |s: &[f64], p: f64| {
        let h = (s.len() - 1) as f64 * p;
        let i = h.floor() as usize;
        s[i] + (h - i as f64) * (s.get(i + 1).unwrap_or(&s[i]) - s[i])
    };
    let mut s = vals.to_vec();
    s.sort_by(f64::total_cmp);
    let (q1, med, q3) = (q(&s, 0.25), q(&s, 0.5), q(&s, 0.75));
    let fence = (q1 - 1.5 * (q3 - q1))..=(q3 + 1.5 * (q3 - q1));
    let (wl, wh) = s.iter().filter(|v| fence.contains(v)).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v)));
    [wl, q1, med, q3, wh].into_iter().chain(s.iter().copied().filter(|v| !fence.contains(v))).collect()
}

#[test]
fn fix2_grid_matches_first_implementation() -> TestResult {
    let (mut n, mut moved) = (0, 0);
    for lo in -10..=10 {
        for hi in lo + 2..=10 {
            for v in lo + 1..hi {
                for bins in 2..=20 {
                    let src = format!(r#"[{{"x":"{bins}","y":"g{}x{}x{}"}}]"#, lo + 10, v + 10, hi + 10);
                    let (_, body) = split(&plot::encode(&run("histogram", &src)?))?;
                    let want = first_histogram(&[f64::from(lo), f64::from(v), f64::from(hi)], bins);
                    assert_eq!(body[..=bins], want[..=bins], "경계 lo={lo} v={v} hi={hi} bins={bins}");
                    if body != want {
                        // 처음 구현의 truncation 이 자기 경계의 [경계i, 경계i+1) 규칙을 어긴 값(1회차 대조 고침이 바로잡는 것)만 다를 수 있다.
                        let (fv, fl, fh) = (f64::from(v), f64::from(lo), f64::from(hi));
                        let k = (((fv - fl) / ((fh - fl) / bins as f64)) as usize).min(bins - 1);
                        assert!(!(want[k] <= fv && fv < want[k + 1]), "다른 건 처음 구현이 규칙을 어긴 값뿐: lo={lo} v={v} hi={hi} bins={bins}");
                        assert_eq!(body[bins + 1..].iter().sum::<f64>(), 3.0);
                        moved += 1;
                    }
                    n += 1;
                }
            }
        }
    }
    for a in 0..10 {
        for b in a..10 {
            for c in b..10 {
                for d in c..10 {
                    let (_, body) = split(&plot::encode(&run("box", &format!(r#"[{{"y":"q{a}x{b}x{c}x{d}"}}]"#))?))?;
                    let vals: Vec<f64> = [a, b, c, d].iter().map(|t| f64::from(*t) / 10.0).collect();
                    assert_eq!(body, first_box(&vals), "{vals:?}");
                    n += 1;
                }
            }
        }
    }
    eprintln!("격자 대조 {n}건, 개수가 처음 구현의 규칙 위반 값만 달라진 것 {moved}건");
    Ok(())
}
