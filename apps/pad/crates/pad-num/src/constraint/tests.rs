#![allow(clippy::unwrap_used)]
use super::*;
use std::sync::atomic::AtomicBool;

const N: Cancel<'static> = Cancel::NONE;

fn pt(x: &[f64], i: usize) -> [f64; 2] {
    [x[i], x[i + 1]]
}
pub(super) fn dist(x: &[f64], a: usize, b: usize) -> f64 {
    (x[b] - x[a]).hypot(x[b + 1] - x[a + 1])
}

/// 3-4-5 직각삼각형: A 고정, AB 수평 3, BC 수직 4 → AC = 5 (피타고라스, 손 계산).
fn triangle() -> (Problem, Vec<f64>) {
    let p = Problem {
        n: 6,
        cons: vec![
            Con::Fix(0, [0.0, 0.0]),
            Con::Horizontal(0, 2),
            Con::Vertical(2, 4),
            Con::Distance(0, 2, 3.0),
            Con::Distance(2, 4, 4.0),
        ],
    };
    (p, vec![0.1, -0.1, 2.5, 0.3, 2.8, 3.0])
}

#[test]
fn golden_right_triangle_3_4_5() {
    let (p, x0) = triangle();
    let s = solve(&p, &x0, N).unwrap();
    assert_eq!(s.diagnosis, Diagnosis::Solved);
    assert_eq!(s.dof, 0);
    assert!((pt(&s.x, 2)[0] - 3.0).abs() < 1e-6 && pt(&s.x, 2)[1].abs() < 1e-6);
    assert!((dist(&s.x, 0, 4) - 5.0).abs() < 1e-6);
}

/// 한 변 6 인 정사각형: 마주 변 평행, 이웃 변 직교, 이웃 변 같은 길이, 한 변 길이 6, 한 점 고정(손 계산: 대각선 6√2).
#[test]
fn golden_square_side_6() {
    // 점 A0 B2 C4 D6, 선 AB BC CD DA
    let (ab, bc, cd, da) = ((0, 2), (2, 4), (4, 6), (6, 0));
    let p = Problem {
        n: 8,
        cons: vec![
            Con::Fix(0, [0.0, 0.0]),
            Con::Parallel(ab, cd),
            Con::Parallel(bc, da),
            Con::Perpendicular(ab, bc),
            Con::EqualLength(ab, bc),
            Con::Distance(0, 2, 6.0),
            Con::Horizontal(0, 2),
        ],
    };
    let x0 = [0.1, 0.1, 5.5, 0.4, 6.4, 5.8, -0.3, 6.2];
    let s = solve(&p, &x0, N).unwrap();
    assert_eq!((s.diagnosis, s.dof), (Diagnosis::Solved, 0));
    assert!((dist(&s.x, 0, 4) - 6.0 * 2f64.sqrt()).abs() < 1e-6);
    assert!((dist(&s.x, 6, 2) - 6.0 * 2f64.sqrt()).abs() < 1e-6);
}

#[test]
fn golden_dof_is_n_minus_rank() {
    // 자유 선 하나(점 둘 = 미지수 4)에 구속 없음 → 4. 고정 한 점 + 수평 → 4 − 2 − 1 = 1.
    let free = Problem { n: 4, cons: vec![] };
    assert_eq!(solve(&free, &[0.0, 0.0, 1.0, 1.0], N).unwrap().dof, 4);
    let p = Problem { n: 4, cons: vec![Con::Fix(0, [0.0, 0.0]), Con::Horizontal(0, 2)] };
    let s = solve(&p, &[0.0, 0.0, 1.0, 1.0], N).unwrap();
    assert_eq!((s.dof, s.diagnosis), (1, Diagnosis::Under));
    assert!(s.x[3].abs() < 1e-8, "수평");
    assert!((s.x[2] - 1.0).abs() < 1e-8, "부족 구속은 시작값에서 가장 덜 움직임");
}

#[test]
fn golden_radius_and_unconstrained_slots() {
    // 원 하나: 중심 (x0,x1), 반지름 x2. 반지름만 구속 → 자유도 2.
    let p = Problem { n: 3, cons: vec![Con::Radius(2, 7.5)] };
    let s = solve(&p, &[1.0, 2.0, 1.0], N).unwrap();
    assert!((s.x[2] - 7.5).abs() < 1e-9 && s.x[0] == 1.0);
    assert_eq!(s.dof, 2);
}

#[test]
fn edge_redundant_names_the_constraints() {
    let p = Problem {
        n: 4,
        cons: vec![Con::Fix(0, [0.0, 0.0]), Con::Horizontal(0, 2), Con::Horizontal(0, 2), Con::Distance(0, 2, 3.0)],
    };
    let s = solve(&p, &[0.0, 0.0, 2.0, 0.5], N).unwrap();
    assert_eq!(s.diagnosis, Diagnosis::Redundant(vec![1, 2]));
    assert!((dist(&s.x, 0, 2) - 3.0).abs() < 1e-6, "과잉이어도 일치하면 풀린 해를 쓴다");
}

#[test]
fn edge_conflict_keeps_start() {
    let x0 = [0.0, 0.0, 2.0, 0.0];
    let p = Problem { n: 4, cons: vec![Con::Distance(0, 2, 3.0), Con::Distance(0, 2, 5.0)] };
    let s = solve(&p, &x0, N).unwrap();
    assert_eq!(s.diagnosis, Diagnosis::Conflict(vec![0, 1]));
    assert_eq!(s.x, x0);
    // 같은 점을 서로 다른 곳에 고정
    let p = Problem { n: 2, cons: vec![Con::Fix(0, [0.0, 0.0]), Con::Fix(0, [1.0, 0.0])] };
    assert!(matches!(solve(&p, &[0.5, 0.0], N).unwrap().diagnosis, Diagnosis::Conflict(_)));
}

#[test]
fn edge_triangle_inequality_is_conflict() {
    // 변 1, 1, 5 삼각형은 존재하지 않는다(삼각 부등식).
    let p = Problem {
        n: 6,
        cons: vec![Con::Distance(0, 2, 1.0), Con::Distance(2, 4, 1.0), Con::Distance(4, 0, 5.0), Con::Fix(0, [0.0, 0.0]), Con::Horizontal(0, 2)],
    };
    let x0 = [0.0, 0.0, 1.0, 0.0, 1.0, 1.0];
    let s = solve(&p, &x0, N).unwrap();
    assert!(!s.diagnosis.is_solved(), "{:?}", s.diagnosis);
    assert_eq!(s.x, x0);
}

#[test]
fn edge_no_convergence_when_iteration_cap_hit() {
    let (p, x0) = triangle();
    let s = solve_with(&p, &x0, N, 1).unwrap();
    assert_eq!(s.diagnosis, Diagnosis::NoConvergence);
    assert_eq!(s.x, x0, "못 풀면 시작값 그대로");
    assert!(s.residual > TOL);
}

#[test]
fn edge_zero_length_line_and_zero_distance() {
    // 길이 0 인 선에 길이 5 를 주면 +x 로 펴지고 수평이 지켜진다.
    let p = Problem { n: 4, cons: vec![Con::Fix(0, [1.0, 1.0]), Con::Horizontal(0, 2), Con::Distance(0, 2, 5.0)] };
    let s = solve(&p, &[1.0, 1.0, 1.0, 1.0], N).unwrap();
    assert_eq!(s.diagnosis, Diagnosis::Solved);
    assert!((s.x[2] - 6.0).abs() < 1e-6 && (s.x[3] - 1.0).abs() < 1e-6);
    // 길이 0 평행·직교는 자명하게 만족(NaN 없음).
    let p = Problem { n: 8, cons: vec![Con::Parallel((0, 2), (4, 6)), Con::Perpendicular((0, 2), (4, 6))] };
    let s = solve(&p, &[0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 1.0], N).unwrap();
    assert!(s.x.iter().all(|v| v.is_finite()) && s.diagnosis.is_solved());
    // 거리 0 → 두 점이 겹침 쪽으로 수렴.
    let p = Problem { n: 4, cons: vec![Con::Fix(0, [0.0, 0.0]), Con::Distance(0, 2, 0.0)] };
    let s = solve(&p, &[0.0, 0.0, 1.0, 0.5], N).unwrap();
    assert!(dist(&s.x, 0, 2) < 1e-3);
}

#[test]
fn edge_bad_input_and_cancel() {
    let p = Problem { n: 2, cons: vec![Con::Fix(0, [0.0, 0.0])] };
    assert!(matches!(solve(&p, &[0.0], N), Err(NumError::Domain(_))));
    assert!(matches!(solve(&p, &[f64::NAN, 0.0], N), Err(NumError::Domain(_))));
    let p = Problem { n: 2, cons: vec![Con::Horizontal(0, 2)] };
    assert!(matches!(solve(&p, &[0.0, 0.0], N), Err(NumError::Domain(_))));
    let flag = AtomicBool::new(true);
    let (p, x0) = triangle();
    assert_eq!(solve(&p, &x0, Cancel::new(&flag)).unwrap_err(), NumError::Cancelled);
}

#[test]
fn edge_free_directions_and_determined() {
    // A 고정 + AB 수평: 자유 방향 1개(B.x), 길이는 정해지지 않고 B.y 는 정해짐.
    let p = Problem { n: 4, cons: vec![Con::Fix(0, [0.0, 0.0]), Con::Horizontal(0, 2)] };
    let x = [0.0, 0.0, 4.0, 0.0];
    let free = free_directions(&p, &x).unwrap();
    assert_eq!(free.len(), 1);
    assert!(!is_determined(&[0.0, 0.0, 1.0, 0.0], &free), "길이(B.x)는 안 정해짐");
    assert!(is_determined(&[0.0, 0.0, 0.0, 1.0], &free), "B.y 는 정해짐");
    // 구속 없는 문제는 단위 벡터 n 개.
    let none = Problem { n: 3, cons: vec![] };
    assert_eq!(free_directions(&none, &[0.0; 3]).unwrap().len(), 3);
}

#[test]
fn regression_last_solution_kept_on_failure() {
    let (p, x0) = triangle();
    let mut s = Session::new(p, x0);
    let good = s.solve(N).unwrap();
    assert_eq!(good.diagnosis, Diagnosis::Solved);
    let kept = s.last.clone();
    // 모순 구속을 더하면 마지막 해가 그대로.
    s.problem.cons.push(Con::Distance(0, 2, 9.0));
    let bad = s.solve(N).unwrap();
    assert!(matches!(bad.diagnosis, Diagnosis::Conflict(_)));
    assert_eq!(s.last, kept);
}

#[test]
fn regression_drag_warm_start() {
    // 삼각형에서 C 를 끌면 BC 수직·길이 4 가 지켜지며 따라온다. 끌기 구속은 문제에 남지 않는다.
    let (p, x0) = triangle();
    let ncons = p.cons.len();
    let mut s = Session::new(p, x0);
    s.solve(N).unwrap();
    // C=(3,4) 를 (3,4) 근처로 조금씩 끈다: 고정 점 하나가 길이 4 와 맞게 목표 (3,3.5)는 모순, (3,4) 근처만 허용.
    let drag_ok = s.drag(4, [3.0, 4.0], N).unwrap();
    assert!(drag_ok.diagnosis.is_solved());
    assert!(drag_ok.iterations <= 2, "이미 해라서 거의 안 움직임: {}", drag_ok.iterations);
    let before = s.last.clone();
    // 길이 4 와 어긋나는 끌기는 모순 → 마지막 해 유지.
    let drag_bad = s.drag(4, [3.0, 7.0], N).unwrap();
    assert!(matches!(drag_bad.diagnosis, Diagnosis::Conflict(_)), "{:?}", drag_bad.diagnosis);
    assert_eq!(s.last, before);
    assert_eq!(s.problem.cons.len(), ncons);
}

#[test]
fn regression_drag_underconstrained_follows_cursor() {
    // 사슬 A-B-C: A 고정, 길이 3 · 4. 끌면 C 가 목표(3.2 거리 안)로, B 는 길이 3 을 지키며 따라온다.
    let p = Problem { n: 6, cons: vec![Con::Fix(0, [0.0, 0.0]), Con::Distance(0, 2, 3.0), Con::Distance(2, 4, 4.0)] };
    let mut s = Session::new(p, vec![0.0, 0.0, 3.0, 0.0, 7.0, 0.0]);
    s.solve(N).unwrap();
    for step in 1..=10 {
        let t = [7.0 - 0.3 * f64::from(step), 0.4 * f64::from(step)];
        let r = s.drag(4, t, N).unwrap();
        assert!(r.diagnosis.is_solved(), "{step}: {:?}", r.diagnosis);
        assert!((dist(&s.last, 0, 2) - 3.0).abs() < 1e-6 && (dist(&s.last, 2, 4) - 4.0).abs() < 1e-6);
        assert!((s.last[4] - t[0]).abs() < 1e-6 && (s.last[5] - t[1]).abs() < 1e-6);
        assert!(r.iterations <= 8, "warm start 로 몇 번 안에: {}", r.iterations);
    }
}
