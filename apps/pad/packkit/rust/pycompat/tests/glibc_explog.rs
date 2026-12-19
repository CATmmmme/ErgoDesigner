//! glibc `exp`·`log` 이식(`pycompat::glibc_explog`)을 파이썬 `math.exp`·`math.log` 의 비트와 맞춘다.
//! 시험 자료는 `scripts/rust_gen_glibc_explog_cases.py` 가 만든 줄 `x비트 결과비트`(16진). 기본은 `tests/data/glibc_{exp,log}_cases.txt`(각 2만 줄, 씨앗 7)이고,
//! 환경변수 `GLIBC_EXP_CASES`·`GLIBC_LOG_CASES`(쉼표로 여러 파일)로 큰 자료(개발 때는 각 400만 줄 — 씨앗 1·2)를 바꿔 건넬 수 있다.

use pycompat::glibc_explog::{exp, log};
use std::io::BufRead;

fn check(name: &str, env: &str, default: &str, f: fn(f64) -> f64) {
    let paths = std::env::var(env).unwrap_or_else(|_| format!("{}/tests/data/{default}", env!("CARGO_MANIFEST_DIR")));
    let (mut n, mut bad) = (0u64, 0u64);
    for path in paths.split(',') {
        let file = std::fs::File::open(path).expect("자료");
        for line in std::io::BufReader::new(file).lines() {
            let line = line.unwrap();
            let v: Vec<u64> = line.split(' ').map(|t| u64::from_str_radix(t, 16).unwrap()).collect();
            let x = f64::from_bits(v[0]);
            let got = f(x).to_bits();
            n += 1;
            if got != v[1] {
                bad += 1;
                if bad <= 10 {
                    eprintln!("{name}({x:e}) got={:e} want={:e}", f64::from_bits(got), f64::from_bits(v[1]));
                }
            }
        }
    }
    eprintln!("glibc_{name}: {n} 줄, 어긋남 {bad}");
    assert_eq!(bad, 0);
}

#[test]
fn exp_matches_python_bits() {
    check("exp", "GLIBC_EXP_CASES", "glibc_exp_cases.txt", exp);
}

#[test]
fn log_matches_python_bits() {
    check("log", "GLIBC_LOG_CASES", "glibc_log_cases.txt", log);
}
