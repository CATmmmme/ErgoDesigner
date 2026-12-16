//! W7-9 LB4 — `library/section/*.odpad` 형강 단면 성질 블록(H·I 형, ㄷ 형, ㄱ 형, 각관, 원관) 시험.
//! 정답은 문서 식이 아닌 **독립 수치 적분**이다: 단면을 y 방향으로 얇게 썰어(구간 경계에서 나눠 중점법) 한 줄마다 x 구간의
//! 면적·1차·2차 모멘트를 닫힌 꼴로 더한다(필릿·모서리 반경은 원호 식 그대로). 규격 표 값은 쓰지 않는다 — 기대값은 모두 이 적분이나
//! 속 빈 직사각형·원관의 닫힌 식(출처: Wikipedia 'List of second moments of area')에서 온다.
use pad_core::{Document, RawSpec, Region, RegionBody, Section, Value, evaluate_document};
use pad_units::UnitTable;
use std::path::Path;

type Fields = indexmap::IndexMap<String, Value>;

fn load(file: &str) -> Document {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library/section").join(format!("{file}.odpad"));
    let (doc, warnings) = pad_file::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert!(warnings.is_empty(), "{file}: 읽기 경고 {warnings:?}");
    doc
}

fn find<'a>(sections: &'a mut [Section], id: &str) -> Option<&'a mut Section> {
    for s in sections {
        if s.id == id {
            return Some(s);
        }
        if let Some(found) = find(&mut s.children, id) {
            return Some(found);
        }
    }
    None
}

fn spec(inputs: &[(&str, &str)]) -> RawSpec {
    let object: serde_json::Map<String, serde_json::Value> = inputs.iter().map(|(k, v)| ((*k).to_owned(), serde_json::json!(v))).collect();
    RawSpec { fields: vec![("def".to_owned(), "\"def\"".to_owned()), ("inputs".to_owned(), serde_json::Value::Object(object).to_string())] }
}

/// 예제 구역의 블록 인스턴스 id 들(문서 순서).
fn example_ids(doc: &mut Document) -> Vec<String> {
    let ex = find(&mut doc.sections, "ex").expect("예제 구역");
    ex.regions.iter().filter(|r| matches!(r.body, RegionBody::Block(_))).map(|r| r.id.clone()).collect()
}

fn fields_of(doc: &Document, region: &str) -> Fields {
    let results = evaluate_document(doc, &(), &UnitTable::builtin());
    match results.regions.get(region).map(|e| e.value.clone()) {
        Some(Value::Record { fields, .. }) => fields,
        other => panic!("{region}: Record 아님 {other:?}"),
    }
}

/// 예제 `n`(0 부터) 번째 인스턴스의 결과.
fn example(file: &str, n: usize) -> Fields {
    let mut doc = load(file);
    let id = example_ids(&mut doc)[n].clone();
    fields_of(&doc, &id)
}

/// 예제 구역에 입력을 바꾼 인스턴스 `t` 를 더해 그 결과를 읽는다.
fn run_with(file: &str, inputs: &[(&str, &str)]) -> Fields {
    run_on(load(file), inputs)
}

fn run_on(mut doc: Document, inputs: &[(&str, &str)]) -> Fields {
    find(&mut doc.sections, "ex").expect("예제 구역").regions.push(Region { id: "t".into(), calc_on: true, body: RegionBody::Block(spec(inputs)), ..Default::default() });
    fields_of(&doc, "t")
}

fn si(f: &Fields, name: &str) -> f64 {
    match f.get(name) {
        Some(Value::Quantity { v, .. }) => *v,
        other => panic!("{name}: 수가 아님 {other:?}"),
    }
}

fn code<'a>(f: &'a Fields, name: &str) -> &'a str {
    match f.get(name) {
        Some(Value::Error { code, .. }) => code,
        other => panic!("{name}: 오류가 아님 {other:?}"),
    }
}

fn close(label: &str, actual: f64, expected: f64, rel: f64) {
    assert!((actual - expected).abs() <= rel * expected.abs(), "{label}: 문서 {actual} vs 독립 계산 {expected} (상대 허용 {rel})");
}

// ---------------------------------------------------------------- 독립 수치 적분

/// 중점법 한 구간당 조각 수. 경계에서 나눠 쓰므로 불연속 오차가 없고, 원호 끝의 √ 특이점만 h^1.5 로 남는다.
const SLICES: usize = 200_000;

struct Props {
    a: f64,
    xc: f64,
    yc: f64,
    ix: f64,
    iy: f64,
    ixy: f64,
}

/// `breaks`(오름차순)로 나눈 각 구간에서 y 마다 `x_intervals(y)` 의 구간 [x1, x2] 들을 적분한다.
fn integrate(breaks: &[f64], x_intervals: impl Fn(f64) -> Vec<(f64, f64)>) -> Props {
    let (mut a, mut sx, mut sy, mut ixx, mut iyy, mut ixy) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for pair in breaks.windows(2) {
        let (lo, hi) = (pair[0], pair[1]);
        if hi - lo <= 0.0 {
            continue;
        }
        let dy = (hi - lo) / SLICES as f64;
        for i in 0..SLICES {
            let y = lo + (i as f64 + 0.5) * dy;
            for (x1, x2) in x_intervals(y) {
                let w = x2 - x1;
                let m1 = (x2 * x2 - x1 * x1) / 2.0; // ∫x dx
                let m2 = (x2 * x2 * x2 - x1 * x1 * x1) / 3.0; // ∫x² dx
                a += w * dy;
                sx += y * w * dy;
                sy += m1 * dy;
                ixx += y * y * w * dy;
                iyy += m2 * dy;
                ixy += y * m1 * dy;
            }
        }
    }
    let (xc, yc) = (sy / a, sx / a);
    Props { a, xc, yc, ix: ixx - a * yc * yc, iy: iyy - a * xc * xc, ixy: ixy - a * xc * yc }
}

fn sorted(mut v: Vec<f64>) -> Vec<f64> {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v.dedup();
    v
}

/// 반경 r 원호 위의 √ (원호 밖으로 나가면 0).
fn arc(r: f64, d: f64) -> f64 {
    (r * r - d * d).max(0.0).sqrt()
}

/// 쌍대칭 H 형(원점 중심): 폭 반쪽 함수.
fn h_half_width(h: f64, b: f64, tw: f64, tf: f64, r: f64, y: f64) -> f64 {
    let hw2 = h / 2.0 - tf;
    let ay = y.abs();
    if ay >= hw2 {
        b / 2.0
    } else if ay > hw2 - r {
        tw / 2.0 + r - arc(r, ay - (hw2 - r))
    } else {
        tw / 2.0
    }
}

fn h_props(h: f64, b: f64, tw: f64, tf: f64, r: f64) -> Props {
    let hw2 = h / 2.0 - tf;
    let breaks = sorted(vec![-h / 2.0, -hw2, -hw2 + r, hw2 - r, hw2, h / 2.0]);
    integrate(&breaks, |y| {
        let x = h_half_width(h, b, tw, tf, r, y);
        vec![(-x, x)]
    })
}

/// ㄷ 형(웹 뒷면 x = 0, 원점 y 중심).
fn channel_props(h: f64, b: f64, tw: f64, tf: f64, r: f64) -> Props {
    let hw2 = h / 2.0 - tf;
    let breaks = sorted(vec![-h / 2.0, -hw2, -hw2 + r, hw2 - r, hw2, h / 2.0]);
    integrate(&breaks, |y| {
        let ay = y.abs();
        let x = if ay >= hw2 {
            b
        } else if ay > hw2 - r {
            tw + r - arc(r, ay - (hw2 - r))
        } else {
            tw
        };
        vec![(0.0, x)]
    })
}

/// ㄱ 형(바깥 모서리 꼭짓점이 원점, 세로 다리 +y, 가로 다리 +x).
fn angle_props(h: f64, b: f64, t: f64, r: f64) -> Props {
    let breaks = sorted(vec![0.0, t, t + r, h]);
    integrate(&breaks, |y| {
        let x = if y < t {
            b
        } else if y < t + r {
            t + r - arc(r, t + r - y)
        } else {
            t
        };
        vec![(0.0, x)]
    })
}

/// 둥근 직사각형 한 변 반쪽 폭: 모서리 반경 r.
fn rounded_half(w: f64, h: f64, r: f64, y: f64) -> f64 {
    let ay = y.abs();
    if ay > h / 2.0 - r { w / 2.0 - r + arc(r, ay - (h / 2.0 - r)) } else { w / 2.0 }
}

/// 안쪽 구멍은 바깥 윤곽으로 자른다(`xi.min(xo)`) — 구멍 모서리가 바깥 모서리 밖으로 나가는 입력에서 문서처럼 음수 면적을 내지 않는 실제 도형.
fn rect_tube_props(h: f64, b: f64, t: f64, ro: f64, ri: f64) -> Props {
    let (hi, bi) = (h - 2.0 * t, b - 2.0 * t);
    let breaks = sorted(vec![-h / 2.0, -(h / 2.0 - ro), -hi / 2.0, -(hi / 2.0 - ri), 0.0, hi / 2.0 - ri, hi / 2.0, h / 2.0 - ro, h / 2.0]);
    integrate(&breaks, |y| {
        let xo = rounded_half(b, h, ro, y);
        if y.abs() < hi / 2.0 {
            let xi = rounded_half(bi, hi, ri, y).min(xo);
            vec![(-xo, -xi), (xi, xo)]
        } else {
            vec![(-xo, xo)]
        }
    })
}

fn round_tube_props(d: f64, t: f64) -> Props {
    let (ro, ri) = (d / 2.0, d / 2.0 - t);
    let breaks = sorted(vec![-ro, -ri, ri, ro]);
    integrate(&breaks, |y| {
        let xo = arc(ro, y);
        if y.abs() < ri {
            let xi = arc(ri, y);
            vec![(-xo, -xi), (xi, xo)]
        } else {
            vec![(-xo, xo)]
        }
    })
}

/// 극단 섬유까지 먼 거리로 나눈 단면계수(문서 식의 정의와 같은 W = I / 거리).
fn modulus(i: f64, centroid: f64, lo: f64, hi: f64) -> f64 {
    i / (centroid - lo).max(hi - centroid)
}

/// 문서 결과 A·Ix·Iy·Zx·Zy·ix·iy 를 독립 적분과 견준다. `x_range`·`y_range` 는 단면의 바깥 한계.
fn check(label: &str, f: &Fields, p: &Props, x_range: (f64, f64), y_range: (f64, f64)) {
    const REL: f64 = 1e-6;
    close(&format!("{label} A"), si(f, "A"), p.a, REL);
    close(&format!("{label} Ix"), si(f, "Ix"), p.ix, REL);
    close(&format!("{label} Iy"), si(f, "Iy"), p.iy, REL);
    close(&format!("{label} Zx"), si(f, "Zx"), modulus(p.ix, p.yc, y_range.0, y_range.1), REL);
    close(&format!("{label} Zy"), si(f, "Zy"), modulus(p.iy, p.xc, x_range.0, x_range.1), REL);
    close(&format!("{label} ix"), si(f, "ix"), (p.ix / p.a).sqrt(), REL);
    close(&format!("{label} iy"), si(f, "iy"), (p.iy / p.a).sqrt(), REL);
}

// ---------------------------------------------------------------- H·I 형

#[test]
fn h_beam_examples_match_numerical_integration() {
    // 예제 1: H 180, B 90, tw 7, tf 10, r 9 mm. 예제 2: 같은 치수 r = 0.
    let (h, b, tw, tf) = (0.180, 0.090, 0.007, 0.010);
    for (n, r) in [(0, 0.009), (1, 0.0)] {
        let f = example("h_beam", n);
        check(&format!("H ex{}", n + 1), &f, &h_props(h, b, tw, tf, r), (-b / 2.0, b / 2.0), (-h / 2.0, h / 2.0));
    }
    // 필릿은 면적·I 를 키운다(예제 1 > 예제 2).
    assert!(si(&example("h_beam", 0), "A") > si(&example("h_beam", 1), "A"));
}

#[test]
fn h_beam_without_fillet_is_the_closed_form_rectangle_composition() {
    // r = 0: A = 2 B tf + (H − 2tf) tw, Ix = (B H³ − (B − tw)(H − 2tf)³)/12, Iy = (2 tf B³ + (H − 2tf) tw³)/12 — 손계산.
    let f = example("h_beam", 1);
    let (h, b, tw, tf) = (0.180f64, 0.090f64, 0.007f64, 0.010f64);
    let hw = h - 2.0 * tf;
    close("A", si(&f, "A"), 2.0 * b * tf + hw * tw, 1e-12);
    close("Ix", si(&f, "Ix"), (b * h.powi(3) - (b - tw) * hw.powi(3)) / 12.0, 1e-12);
    close("Iy", si(&f, "Iy"), (2.0 * tf * b.powi(3) + hw * tw.powi(3)) / 12.0, 1e-12);
}

#[test]
fn h_beam_other_dimensions_and_limits() {
    // 다른 치수, 필릿이 웹-플랜지 사이를 꽉 채우는 한계(2r = hw, r = (B − tw)/2 가 아닌 hw 쪽).
    let f = run_with("h_beam", &[("H", "300 mm"), ("B", "200 mm"), ("tw", "9 mm"), ("tf", "14 mm"), ("r", "13 mm")]);
    check("H 300", &f, &h_props(0.300, 0.200, 0.009, 0.014, 0.013), (-0.1, 0.1), (-0.15, 0.15));
    let f = run_with("h_beam", &[("H", "60 mm"), ("B", "50 mm"), ("tw", "6 mm"), ("tf", "10 mm"), ("r", "19.5 mm")]);
    check("H 필릿 한계 안쪽", &f, &h_props(0.060, 0.050, 0.006, 0.010, 0.0195), (-0.025, 0.025), (-0.03, 0.03));
}

// ---------------------------------------------------------------- ㄷ 형

#[test]
fn channel_examples_match_numerical_integration() {
    let (h, b, tw, tf) = (0.150, 0.060, 0.006, 0.009);
    for (n, r) in [(0, 0.008), (1, 0.0)] {
        let f = example("channel", n);
        let p = channel_props(h, b, tw, tf, r);
        check(&format!("ㄷ ex{}", n + 1), &f, &p, (0.0, b), (-h / 2.0, h / 2.0));
        close("xc", si(&f, "xc"), p.xc, 2e-6);
    }
}

#[test]
fn channel_without_fillet_matches_the_hand_composition() {
    // 손계산: A = tw H + 2 (B − tw) tf, xc = [tw H tw/2 + 2 (B − tw) tf (tw + (B − tw)/2)]/A, Ix = tw H³/12 + 2[(B − tw) tf³/12 + (B − tw) tf ((H − tf)/2)²].
    let f = example("channel", 1);
    let (h, b, tw, tf) = (0.150f64, 0.060f64, 0.006f64, 0.009f64);
    let fl = b - tw;
    let a = tw * h + 2.0 * fl * tf;
    close("A", si(&f, "A"), a, 1e-12);
    close("xc", si(&f, "xc"), (tw * h * tw / 2.0 + 2.0 * fl * tf * (tw + fl / 2.0)) / a, 1e-12);
    close("Ix", si(&f, "Ix"), tw * h.powi(3) / 12.0 + 2.0 * (fl * tf.powi(3) / 12.0 + fl * tf * ((h - tf) / 2.0).powi(2)), 1e-12);
}

#[test]
fn channel_other_dimensions() {
    let f = run_with("channel", &[("H", "250 mm"), ("B", "80 mm"), ("tw", "8 mm"), ("tf", "13 mm"), ("r", "12 mm")]);
    check("ㄷ 250", &f, &channel_props(0.250, 0.080, 0.008, 0.013, 0.012), (0.0, 0.080), (-0.125, 0.125));
}

// ---------------------------------------------------------------- ㄱ 형

fn check_angle(label: &str, f: &Fields, h: f64, b: f64, t: f64, r: f64) {
    let p = angle_props(h, b, t, r);
    check(label, f, &p, (0.0, b), (0.0, h));
    close(&format!("{label} xc"), si(f, "xc"), p.xc, 2e-6);
    close(&format!("{label} yc"), si(f, "yc"), p.yc, 2e-6);
    // 곱 관성은 부호가 있고 0 에 가까울 수 있어 I 의 크기로 견준다. 주축은 그 위의 식(Mohr 원): 독립 값으로 다시 만든다.
    let scale = p.ix.max(p.iy);
    assert!((si(f, "Ixy") - p.ixy).abs() <= 2e-6 * scale, "{label} Ixy: 문서 {} vs 독립 {}", si(f, "Ixy"), p.ixy);
    let (avg, rad) = ((p.ix + p.iy) / 2.0, (((p.ix - p.iy) / 2.0).powi(2) + p.ixy.powi(2)).sqrt());
    close(&format!("{label} I_max"), si(f, "I_max"), avg + rad, 2e-6);
    close(&format!("{label} I_min"), si(f, "I_min"), avg - rad, 2e-6);
    close(&format!("{label} i_min"), si(f, "i_min"), ((avg - rad) / p.a).sqrt(), 2e-6);
}

#[test]
fn angle_examples_match_numerical_integration() {
    check_angle("ㄱ ex1", &example("angle", 0), 0.090, 0.060, 0.008, 0.007);
    check_angle("ㄱ ex2", &example("angle", 1), 0.075, 0.075, 0.009, 0.0);
}

#[test]
fn equal_angle_without_fillet_has_ix_equal_iy_and_diagonal_principal_axes() {
    // 같은 변 앵글(r = 0): 대칭이라 Ix = Iy, 주축은 대각선 ⇒ I_max = Ix + |Ixy|, I_min = Ix − |Ixy|.
    let f = example("angle", 1);
    close("Ix = Iy", si(&f, "Ix"), si(&f, "Iy"), 1e-12);
    close("I_max", si(&f, "I_max"), si(&f, "Ix") + si(&f, "Ixy").abs(), 1e-9);
    close("I_min", si(&f, "I_min"), si(&f, "Ix") - si(&f, "Ixy").abs(), 1e-9);
    // 손계산: 두 직사각형(t×H, (B−t)×t) 합성 — A = t(H + B − t).
    let (h, t) = (0.075f64, 0.009f64);
    close("A", si(&f, "A"), t * (2.0 * h - t), 1e-12);
}

#[test]
fn angle_other_dimensions() {
    let f = run_with("angle", &[("H", "130 mm"), ("B", "65 mm"), ("t", "10 mm"), ("r", "10 mm")]);
    check_angle("ㄱ 130x65", &f, 0.130, 0.065, 0.010, 0.010);
}

// ---------------------------------------------------------------- 각관

#[test]
fn rect_tube_examples_match_numerical_integration() {
    let (h, b, t) = (0.100, 0.060, 0.004);
    for (n, ro, ri) in [(0, 0.006, 0.002), (1, 0.0, 0.0)] {
        let f = example("rect_tube", n);
        check(&format!("각관 ex{}", n + 1), &f, &rect_tube_props(h, b, t, ro, ri), (-b / 2.0, b / 2.0), (-h / 2.0, h / 2.0));
    }
}

#[test]
fn rect_tube_sharp_corners_is_the_hollow_rectangle_formula() {
    // Wikipedia 'Rectangular hollow section': Ix = (b h³ − b₁ h₁³)/12, Iy = (b³ h − b₁³ h₁)/12.
    let f = example("rect_tube", 1);
    let (h, b, t) = (0.100f64, 0.060f64, 0.004f64);
    let (h1, b1) = (h - 2.0 * t, b - 2.0 * t);
    close("A", si(&f, "A"), b * h - b1 * h1, 1e-12);
    close("Ix", si(&f, "Ix"), (b * h.powi(3) - b1 * h1.powi(3)) / 12.0, 1e-12);
    close("Iy", si(&f, "Iy"), (b.powi(3) * h - b1.powi(3) * h1) / 12.0, 1e-12);
}

#[test]
fn rect_tube_square_with_full_outer_radius_and_thin_wall() {
    // 정사각관, 바깥 반경이 한 변의 반(= 원)에 가까운 한계(ro = B/2, ri = ro − t) — 독립 적분과 견준다.
    let f = run_with("rect_tube", &[("H", "80 mm"), ("B", "80 mm"), ("t", "3 mm"), ("ro", "40 mm"), ("ri", "37 mm")]);
    check("각관 둥근 한계", &f, &rect_tube_props(0.080, 0.080, 0.003, 0.040, 0.037), (-0.04, 0.04), (-0.04, 0.04));
}

// ---------------------------------------------------------------- 원관

#[test]
fn round_tube_examples_match_numerical_integration_and_closed_form() {
    for (n, d, t) in [(0, 0.0605, 0.0032), (1, 0.100, 0.050)] {
        let f = example("round_tube", n);
        check(&format!("원관 ex{}", n + 1), &f, &round_tube_props(d, t), (-d / 2.0, d / 2.0), (-d / 2.0, d / 2.0));
    }
    // 닫힌 식(Wikipedia 'Hollow circle'): I = π(R⁴ − r⁴)/4, A = π(R² − r²). 중실 원(t = D/2)은 I = πD⁴/64, i = D/4.
    let f = example("round_tube", 0);
    let (ro, ri) = (0.0605f64 / 2.0, 0.0605f64 / 2.0 - 0.0032);
    close("I", si(&f, "Ix"), std::f64::consts::PI * (ro.powi(4) - ri.powi(4)) / 4.0, 1e-12);
    close("A", si(&f, "A"), std::f64::consts::PI * (ro * ro - ri * ri), 1e-12);
    let solid = example("round_tube", 1);
    close("중실 I", si(&solid, "Ix"), std::f64::consts::PI * 0.1f64.powi(4) / 64.0, 1e-12);
    close("중실 i", si(&solid, "ix"), 0.1 / 4.0, 1e-12);
}

// ---------------------------------------------------------------- 입력 검사·문서 꼴

type Case = (&'static str, &'static [(&'static str, &'static str)]);

/// 문서마다 검사 절 하나만 어기는 입력들. 아래 시험이 절을 하나씩 지워 보며 이 입력 중 하나가 통과하는지(= 그 절이 혼자 막고 있는지) 확인한다.
const ERROR_CASES: &[Case] = &[
    // H·I 형 (기본 H 180, B 90, tw 7, tf 10, r 9)
    ("h_beam", &[("tw", "0 mm")]),                                     // tw > 0
    ("h_beam", &[("tf", "0 mm")]),                                     // tf > 0
    ("h_beam", &[("r", "-1 mm")]),                                     // r ≥ 0
    ("h_beam", &[("tf", "90 mm"), ("r", "0 mm")]),                     // 2 tf < H
    ("h_beam", &[("tw", "90 mm"), ("r", "0 mm")]),                     // tw < B
    ("h_beam", &[("B", "200 mm"), ("r", "81 mm")]),                    // 2r ≤ H − 2tf (162 > 160, 플랜지 쪽 여유는 충분)
    ("h_beam", &[("r", "45 mm")]),                                     // 2r ≤ B − tw (90 > 83, 웹 높이는 충분)
    // ㄷ 형 (기본 H 150, B 60, tw 6, tf 9, r 8)
    ("channel", &[("tw", "0 mm")]),
    ("channel", &[("tf", "0 mm")]),
    ("channel", &[("r", "-1 mm")]),
    ("channel", &[("tf", "75 mm"), ("r", "0 mm")]),
    ("channel", &[("tw", "60 mm"), ("r", "0 mm")]),
    ("channel", &[("B", "100 mm"), ("r", "67 mm")]),                   // 2r ≤ H − 2tf (134 > 132)
    ("channel", &[("r", "55 mm")]),                                    // r ≤ B − tw (55 > 54)
    // ㄱ 형 (기본 H 90, B 60, t 8, r 7)
    ("angle", &[("t", "0 mm")]),
    ("angle", &[("r", "-1 mm")]),
    ("angle", &[("B", "120 mm"), ("t", "90 mm"), ("r", "0 mm")]),      // t < H
    ("angle", &[("H", "200 mm"), ("t", "60 mm"), ("r", "0 mm")]),      // t < B
    ("angle", &[("B", "200 mm"), ("r", "83 mm")]),                     // r ≤ H − t (83 > 82)
    ("angle", &[("r", "53 mm")]),                                      // r ≤ B − t (53 > 52)
    // 각관 (기본 H 100, B 60, t 4, ro 6, ri 2)
    ("rect_tube", &[("t", "-1 mm"), ("ro", "0 mm"), ("ri", "5 mm")]),  // t > 0
    ("rect_tube", &[("ro", "-1 mm")]),                                 // ro ≥ 0
    ("rect_tube", &[("ri", "-1 mm")]),                                 // ri ≥ 0
    ("rect_tube", &[("B", "200 mm"), ("t", "50 mm"), ("ri", "0 mm")]), // 2t < H
    ("rect_tube", &[("H", "200 mm"), ("B", "100 mm"), ("t", "50 mm"), ("ri", "0 mm")]), // 2t < B
    ("rect_tube", &[("B", "200 mm"), ("ro", "51 mm"), ("ri", "40 mm")]), // 2ro ≤ H
    ("rect_tube", &[("H", "200 mm"), ("B", "100 mm"), ("ro", "51 mm"), ("ri", "40 mm")]), // 2ro ≤ B
    ("rect_tube", &[("B", "200 mm"), ("ro", "48 mm"), ("ri", "47 mm")]), // 2ri ≤ H − 2t
    ("rect_tube", &[("H", "200 mm"), ("B", "100 mm"), ("ro", "48 mm"), ("ri", "47 mm")]), // 2ri ≤ B − 2t
    ("rect_tube", &[("H", "100 mm"), ("B", "100 mm"), ("ro", "50 mm"), ("ri", "0 mm")]), // 안쪽 구멍이 바깥 모서리 밖으로 나옴(결함 1)
    ("rect_tube", &[("ro", "14 mm"), ("ri", "0 mm")]),                 // 같은 조건, 한계 13.66 mm 바로 위
    // 원관 (기본 D 60.5, t 3.2)
    ("round_tube", &[("t", "-1 mm")]),                                 // t > 0 (t = 0 은 A = 0 이라 ix·iy 만 오류가 되므로 음수로)
    ("round_tube", &[("t", "31 mm")]),                                 // 2t ≤ D
    ("round_tube", &[("D", "0 mm"), ("t", "0.0000001 mm")]),           // D > 0 (여유 1 nm 때문에 2t ≤ D + 1 nm 만으로는 막히지 않음)
    ("round_tube", &[("D", "-0.0000003 mm"), ("t", "0.0000002 mm")]),  // 같은 절, 절을 지우면 D = 0 처럼 Zx 가 0 나누기가 되지 않고 결과 일곱 개가 모두 숫자(A < 0)
];

const OUTPUTS: [&str; 7] = ["A", "Ix", "Iy", "Zx", "Zy", "ix", "iy"];

fn is_error(f: &Fields) -> bool {
    OUTPUTS.iter().all(|n| matches!(f.get(*n), Some(Value::Error { code, .. }) if code == "division_by_zero"))
}

fn all_numbers(f: &Fields) -> bool {
    OUTPUTS.iter().all(|n| matches!(f.get(*n), Some(Value::Quantity { .. })))
}

#[test]
fn bad_dimensions_are_errors_not_numbers() {
    // 어긋난 입력 하나씩: 결과 전부(A·Ix·Iy·Zx·Zy·ix·iy)가 0 나누기 오류가 된다.
    for (file, inputs) in ERROR_CASES {
        let f = run_with(file, inputs);
        for name in OUTPUTS {
            assert_eq!(code(&f, name), "division_by_zero", "{file} {inputs:?} → {name}");
        }
    }
}

/// `ok := if(절 and 절 …, 1, 1 / 0)` 의 영역 id 와 절 목록.
fn ok_clauses(doc: &mut Document) -> (String, Vec<String>) {
    let def = find(&mut doc.sections, "def").expect("정의 구역");
    for r in &def.regions {
        if let RegionBody::Math { source } = &r.body
            && let Some(inner) = source.strip_prefix("ok := if(").and_then(|x| x.strip_suffix(", 1, 1 / 0)"))
        {
            return (r.id.clone(), inner.split(" and ").map(str::to_owned).collect());
        }
    }
    panic!("ok 줄 없음");
}

#[test]
fn every_check_clause_is_the_only_thing_stopping_some_error_case() {
    // 절 하나를 지우면 ERROR_CASES 중 하나는 결과 일곱 개가 모두 숫자로 바뀌어야 한다(일부만 오류로 남으면 안 됨) — 시험 입력이 검사 절을 하나씩 혼자 건드린다는 뜻.
    for file in ["h_beam", "channel", "angle", "rect_tube", "round_tube"] {
        let (id, clauses) = ok_clauses(&mut load(file));
        for (i, clause) in clauses.iter().enumerate() {
            let rest: Vec<&str> = clauses.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, c)| c.as_str()).collect();
            let mutated = format!("ok := if({}, 1, 1 / 0)", rest.join(" and "));
            let reaches = ERROR_CASES.iter().filter(|(f, _)| *f == file).any(|(_, inputs)| {
                let mut doc = load(file);
                let def = find(&mut doc.sections, "def").unwrap();
                def.regions.iter_mut().find(|r| r.id == id).unwrap().body = RegionBody::Math { source: mutated.clone() };
                all_numbers(&run_on(doc, inputs))
            });
            assert!(reaches, "{file}: 검사 절 `{clause}` 를 혼자 어기는 오류 입력이 없다");
        }
    }
}

// ---------------------------------------------------------------- 한계값 · 각관 모서리 조합

#[test]
fn limit_values_the_document_allows_are_accepted() {
    // 문서가 '이하'(허용)라고 적은 한계의 정확히 그 값. 부동소수 반올림(0.06 − 0.02 = 0.03999…)에도 오류가 되지 않는다.
    let f = run_with("h_beam", &[("H", "60 mm"), ("B", "50 mm"), ("tw", "6 mm"), ("tf", "10 mm"), ("r", "20 mm")]); // 2r = H − 2tf
    check("H r 한계(웹 높이)", &f, &h_props(0.060, 0.050, 0.006, 0.010, 0.020), (-0.025, 0.025), (-0.03, 0.03));
    let f = run_with("h_beam", &[("H", "100 mm"), ("B", "50 mm"), ("tw", "6 mm"), ("tf", "10 mm"), ("r", "22 mm")]); // 2r = B − tw
    check("H r 한계(플랜지)", &f, &h_props(0.100, 0.050, 0.006, 0.010, 0.022), (-0.025, 0.025), (-0.05, 0.05));
    let f = run_with("channel", &[("H", "60 mm"), ("B", "50 mm"), ("tw", "6 mm"), ("tf", "10 mm"), ("r", "20 mm")]); // 2r = H − 2tf
    check("ㄷ r 한계(웹 높이)", &f, &channel_props(0.060, 0.050, 0.006, 0.010, 0.020), (0.0, 0.050), (-0.03, 0.03));
    let f = run_with("channel", &[("H", "200 mm"), ("B", "50 mm"), ("tw", "6 mm"), ("tf", "10 mm"), ("r", "44 mm")]); // r = B − tw
    check("ㄷ r 한계(플랜지)", &f, &channel_props(0.200, 0.050, 0.006, 0.010, 0.044), (0.0, 0.050), (-0.1, 0.1));
    check_angle("ㄱ r = H − t", &run_with("angle", &[("H", "90 mm"), ("B", "200 mm"), ("t", "8 mm"), ("r", "82 mm")]), 0.090, 0.200, 0.008, 0.082);
    check_angle("ㄱ r = B − t", &run_with("angle", &[("H", "200 mm"), ("B", "60 mm"), ("t", "8 mm"), ("r", "52 mm")]), 0.200, 0.060, 0.008, 0.052);
    let f = run_with("rect_tube", &[("H", "100 mm"), ("B", "200 mm"), ("t", "4 mm"), ("ro", "48 mm"), ("ri", "46 mm")]); // 2ri = H − 2t
    check("각관 ri 한계", &f, &rect_tube_props(0.100, 0.200, 0.004, 0.048, 0.046), (-0.1, 0.1), (-0.05, 0.05));
    let f = run_with("round_tube", &[("D", "60.5 mm"), ("t", "30.25 mm")]); // 2t = D (중실)
    check("원관 중실 한계", &f, &round_tube_props(0.0605, 0.03025), (-0.03025, 0.03025), (-0.03025, 0.03025));
}

#[test]
fn rect_tube_inner_corner_must_stay_inside_the_outer_corner() {
    // 결함 1: 안쪽 구멍 모서리가 바깥 모서리 밖으로 나가는 입력(ro ≥ ri + (2 + √2) t)은 오류. 고치기 전 문서는 이 입력에서 A = −610 mm² 를 냈다.
    let bad = [("H", "100 mm"), ("B", "100 mm"), ("t", "4 mm"), ("ro", "50 mm"), ("ri", "0 mm")];
    assert!(is_error(&run_with("rect_tube", &bad)));
    // 실제 도형(구멍을 바깥 윤곽으로 자른 독립 적분)은 양수 면적 — 문서의 옛 식이 음수를 내면 시험이 어긋난다.
    let real = rect_tube_props(0.100, 0.100, 0.004, 0.050, 0.0);
    assert!(real.a > 0.0 && real.ix > 0.0, "독립 적분 A {} Ix {}", real.a, real.ix);
    // 한계 바로 안쪽(ro < ri + 3.414 t)은 독립 적분과 맞는다: ri 0 → ro < 13.657 mm, ri 5 mm → ro < 18.657 mm.
    for (ro, ri) in [(13.6, 0.0), (18.6, 5.0)] {
        let (ros, ris) = (format!("{ro} mm"), format!("{ri} mm"));
        let f = run_with("rect_tube", &[("ro", &ros), ("ri", &ris)]);
        check(&format!("각관 ro {ro} ri {ri}"), &f, &rect_tube_props(0.100, 0.060, 0.004, ro / 1000.0, ri / 1000.0), (-0.03, 0.03), (-0.05, 0.05));
    }
}

#[test]
fn unit_choice_does_not_change_the_result() {
    // 같은 치수를 m 로 줘도 mm 와 같은 SI 값(단위를 적은 입력).
    let a = run_with("h_beam", &[("H", "0.18 m"), ("B", "0.09 m"), ("tw", "0.007 m"), ("tf", "0.01 m"), ("r", "0.009 m")]);
    let b = example("h_beam", 0);
    close("Ix", si(&a, "Ix"), si(&b, "Ix"), 1e-12);
}

#[test]
fn every_formula_line_has_a_source_or_check_note_and_scope_is_written() {
    for file in ["h_beam", "channel", "angle", "rect_tube", "round_tube"] {
        let mut doc = load(file);
        let def = find(&mut doc.sections, "def").expect("정의 구역");
        let mut math = 0;
        for r in &def.regions {
            if let RegionBody::Math { .. } = r.body {
                math += 1;
                assert!(["출처:", "입력:", "검사:", "보조:", "검사된 입력:"].iter().any(|p| r.memo.starts_with(p)), "{file} {}: 메모 `{}`", r.id, r.memo);
            }
        }
        assert!(math >= 10, "{file}: 수식 줄 {math}개");
        let text = def.regions.iter().find_map(|r| if let RegionBody::Text(t) = &r.body { Some(t.clone()) } else { None }).expect("설명 글");
        for needle in ["적용 범위", "필릿", "출처"] {
            assert!(text.contains(needle), "{file}: 설명 글에 `{needle}` 없음");
        }
        // 결함 6: AISC 표의 Zx 는 소성 단면계수라 이름이 겹친다 — 설명 글과 Zx·Zy 메모가 이 뜻을 밝힌다.
        assert!(text.contains("소성 단면계수 아님"), "{file}: 설명 글에 Z 뜻이 없다");
        for r in def.regions.iter().filter(|r| matches!(&r.body, RegionBody::Math { source } if source.starts_with("Zx ") || source.starts_with("Zy "))) {
            assert!(r.memo.contains("AISC 표의 S 에 해당, 소성 단면계수 아님"), "{file} {}: Z 메모", r.id);
        }
        // 결함 7: 예제 치수는 규격 호칭과 같아 보여도 표 값이 아니라 계산 확인용이라고 적는다(규격 표 호칭이 아니라는 단정은 쓰지 않는다).
        let ex = find(&mut doc.sections, "ex").expect("예제 구역");
        let intro = ex.regions.iter().find_map(|r| if let RegionBody::Text(t) = &r.body { Some(t.clone()) } else { None }).expect("예제 설명");
        assert!(intro.contains("계산 확인용 임의 값이다") && intro.contains("규격 표 값은 싣지 않았고"), "{file}: 예제 치수 설명");
        assert!(example_ids(&mut doc).len() == 2, "{file}: 예제 둘");
    }
}
