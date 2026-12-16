//! 직접 구현 대 kcl-ezpz 0.2.18(MIT) 비교 5사례 (Q-X03 ①). 같은 구속·같은 시작값으로 풀어 해와 시간을 견준다.
//! kcl-ezpz 는 이 시험에서만 쓰는 dev-dependency 다. 시간은 `--nocapture` 로 보는 참고 수치이고 단언하지 않는다.
#![allow(clippy::unwrap_used)]
use super::*;
use kcl_ezpz::datatypes::inputs::{DatumLineSegment as Seg, DatumPoint as Pt};
use kcl_ezpz::datatypes::AngleKind;
use kcl_ezpz::{Config, Constraint, ConstraintRequest, solve as ezpz_solve};
use super::tests::dist;
use std::time::Instant;

fn point(i: usize) -> Pt {
    Pt::new_xy(i as u32, i as u32 + 1)
}
fn seg((a, b): Line) -> Seg {
    Seg::new(point(a), point(b))
}

/// 같은 구속을 ezpz 에 옮겨 푼다. 점 첨자 목록의 좌표를 돌려주고, 못 풀면 Err.
fn run_ezpz(cons: &[Con], x0: &[f64], points: &[usize]) -> std::result::Result<Vec<[f64; 2]>, String> {
    let mut reqs = Vec::new();
    for c in cons {
        let cs = match c {
            Con::Fix(a, t) => vec![Constraint::Fixed(*a as u32, t[0]), Constraint::Fixed(*a as u32 + 1, t[1])],
            Con::Coincident(a, b) => vec![Constraint::PointsCoincident(point(*a), point(*b))],
            Con::Horizontal(a, b) => vec![Constraint::Horizontal(seg((*a, *b)))],
            Con::Vertical(a, b) => vec![Constraint::Vertical(seg((*a, *b)))],
            Con::Parallel(a, b) => vec![Constraint::LinesAtAngle(seg(*a), seg(*b), AngleKind::Parallel)],
            Con::Perpendicular(a, b) => vec![Constraint::LinesAtAngle(seg(*a), seg(*b), AngleKind::Perpendicular)],
            Con::EqualLength(a, b) => vec![Constraint::LinesEqualLength(seg(*a), seg(*b))],
            Con::Distance(a, b, d) => vec![Constraint::Distance(point(*a), point(*b), *d)],
            Con::Radius(..) => unreachable!("비교 사례에 반지름 없음"),
        };
        reqs.extend(cs.into_iter().map(ConstraintRequest::highest_priority));
    }
    let guesses = (0..x0.len()).map(|i| (i as u32, x0[i])).collect();
    let out = ezpz_solve(&reqs, guesses, Config::default()).map_err(|e| e.error.to_string())?;
    if !out.is_satisfied() {
        return Err("unsatisfied".into());
    }
    Ok(points.iter().map(|&i| {
        let p = out.final_value_point(&point(i));
        [p.x, p.y]
    }).collect())
}

fn timed<T>(mut f: impl FnMut() -> T) -> (T, f64) {
    let t = Instant::now();
    let mut last = f();
    for _ in 0..199 {
        last = f();
    }
    (last, t.elapsed().as_secs_f64() * 1e3 / 200.0)
}

/// 두 풀이기가 같은 해(허용 1e-5)를 내는지 보고 한 줄 출력.
fn compare(name: &str, p: &Problem, x0: &[f64], points: &[usize], check: impl Fn(&[f64])) {
    let (mine, t_mine) = timed(|| solve(p, x0, Cancel::NONE).unwrap());
    let (theirs, t_ezpz) = timed(|| run_ezpz(&p.cons, x0, points));
    assert!(mine.diagnosis.is_solved(), "{name}: {:?}", mine.diagnosis);
    check(&mine.x);
    let theirs = theirs.unwrap_or_else(|e| panic!("{name}: ezpz {e}"));
    for (k, &i) in points.iter().enumerate() {
        assert!(
            (mine.x[i] - theirs[k][0]).abs() < 1e-5 && (mine.x[i + 1] - theirs[k][1]).abs() < 1e-5,
            "{name}: 점 {i} 직접 {:?} ezpz {:?}", [mine.x[i], mine.x[i + 1]], theirs[k]
        );
    }
    println!("비교 {name}: 직접 {t_mine:.3} ms({}회) / ezpz {t_ezpz:.3} ms, 해 일치", mine.iterations);
}

#[test]
fn compare_1_right_triangle() {
    let p = Problem {
        n: 6,
        cons: vec![Con::Fix(0, [0.0, 0.0]), Con::Horizontal(0, 2), Con::Vertical(2, 4), Con::Distance(0, 2, 3.0), Con::Distance(2, 4, 4.0)],
    };
    compare("직각삼각형", &p, &[0.1, -0.1, 2.5, 0.3, 2.8, 3.0], &[0, 2, 4], |x| {
        assert!((x[2] - 3.0).abs() < 1e-6 && (x[5] - 4.0).abs() < 1e-6);
    });
}

#[test]
fn compare_2_rectangle() {
    // 점 A0 B2 C4 D6, 10 × 5 직사각형.
    let p = Problem {
        n: 8,
        cons: vec![
            Con::Fix(0, [1.0, 1.0]),
            Con::Horizontal(0, 2),
            Con::Vertical(2, 4),
            Con::Horizontal(6, 4),
            Con::Vertical(0, 6),
            Con::Distance(0, 2, 10.0),
            Con::Distance(2, 4, 5.0),
        ],
    };
    compare("직사각형", &p, &[1.2, 0.8, 9.0, 1.5, 9.5, 5.0, 0.7, 5.5], &[0, 2, 4, 6], |x| {
        assert!((x[4] - 11.0).abs() < 1e-6 && (x[5] - 6.0).abs() < 1e-6);
    });
}

#[test]
fn compare_3_square_by_relations() {
    let (ab, bc, cd, da) = ((0, 2), (2, 4), (4, 6), (6, 0));
    let p = Problem {
        n: 8,
        cons: vec![
            Con::Fix(0, [0.0, 0.0]),
            Con::Horizontal(0, 2),
            Con::Distance(0, 2, 6.0),
            Con::Perpendicular(ab, bc),
            Con::EqualLength(ab, bc),
            Con::Parallel(ab, cd),
            Con::Parallel(bc, da),
        ],
    };
    compare("정사각형(관계 구속)", &p, &[0.1, 0.1, 5.5, 0.4, 6.4, 5.8, -0.3, 6.2], &[0, 2, 4, 6], |x| {
        assert!((x[4] - 6.0).abs() < 1e-6 && (x[5] - 6.0).abs() < 1e-6);
    });
}

#[test]
fn compare_4_under_constrained_chain() {
    // A 고정, AB 길이 3, BC 길이 4: 자유도 2 → 풀린 해가 시작값 근처에서 두 풀이기가 같은 쪽(최소 이동)인지만 본다.
    let p = Problem { n: 6, cons: vec![Con::Fix(0, [0.0, 0.0]), Con::Distance(0, 2, 3.0), Con::Distance(2, 4, 4.0)] };
    let x0 = [0.0, 0.0, 2.9, 0.2, 3.1, 4.1];
    let mine = solve(&p, &x0, Cancel::NONE).unwrap();
    assert_eq!((mine.diagnosis.clone(), mine.dof), (Diagnosis::Under, 2));
    let theirs = run_ezpz(&p.cons, &x0, &[0, 2, 4]).unwrap();
    // 두 풀이기 모두 구속을 만족한다(해가 하나로 정해지지 않으므로 거리만 견준다).
    let d = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    assert!((d(theirs[0], theirs[1]) - 3.0).abs() < 1e-5 && (d(theirs[1], theirs[2]) - 4.0).abs() < 1e-5);
    assert!((dist(&mine.x, 0, 2) - 3.0).abs() < 1e-6 && (dist(&mine.x, 2, 4) - 4.0).abs() < 1e-6);
    let gap = d([mine.x[2], mine.x[3]], theirs[1]).max(d([mine.x[4], mine.x[5]], theirs[2]));
    println!("비교 부족구속 사슬: 직접·ezpz 해 차이 최대 {gap:.4} (자유도 2, 해가 유일하지 않음)");
    let (_, t_mine) = timed(|| solve(&p, &x0, Cancel::NONE).unwrap());
    let (_, t_ezpz) = timed(|| run_ezpz(&p.cons, &x0, &[0, 2, 4]));
    println!("비교 부족구속 사슬: 직접 {t_mine:.3} ms / ezpz {t_ezpz:.3} ms");
}

#[test]
fn compare_5_conflict() {
    let p = Problem { n: 4, cons: vec![Con::Distance(0, 2, 3.0), Con::Distance(0, 2, 5.0)] };
    let x0 = [0.0, 0.0, 2.0, 0.0];
    let mine = solve(&p, &x0, Cancel::NONE).unwrap();
    assert!(matches!(mine.diagnosis, Diagnosis::Conflict(_)));
    let theirs = run_ezpz(&p.cons, &x0, &[0, 2]);
    assert!(theirs.is_err(), "ezpz 도 모순을 못 푼 것으로 보고해야 함");
    println!("비교 모순: 직접 {:?} / ezpz {}", mine.diagnosis, theirs.unwrap_err());
}
