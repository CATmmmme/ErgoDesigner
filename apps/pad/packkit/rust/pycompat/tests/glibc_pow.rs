//! glibc `pow` 이식(`pycompat::glibc_pow`)을 파이썬 `**` 의 비트와 맞춘다.
//! 시험 자료는 `scripts/rust_gen_glibc_pow_cases.py` 가 만든 줄 `x비트 y비트 결과비트`(16진). 기본은 `tests/data/glibc_pow_cases.txt`(2만 줄, 씨앗 7)이고,
//! 환경변수 `GLIBC_POW_CASES` 로 큰 자료(개발 때는 800만 줄 — 씨앗 1·2·3)를 바꿔 건넬 수 있다.

use pycompat::glibc_pow::pow;
use std::io::BufRead;

#[test]
fn matches_python_bits() {
    let path = std::env::var("GLIBC_POW_CASES")
        .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/glibc_pow_cases.txt").to_string());
    let f = std::fs::File::open(path).expect("자료");
    let (mut n, mut bad) = (0u64, 0u64);
    let mut shown = 0;
    for line in std::io::BufReader::new(f).lines() {
        let line = line.unwrap();
        let v: Vec<u64> = line.split(' ').map(|t| u64::from_str_radix(t, 16).unwrap()).collect();
        let (x, y, want) = (f64::from_bits(v[0]), f64::from_bits(v[1]), v[2]);
        let got = pow(x, y).to_bits();
        n += 1;
        let same = got == want || (f64::from_bits(got).is_nan() && f64::from_bits(want).is_nan());
        if !same {
            bad += 1;
            if shown < 10 {
                shown += 1;
                eprintln!(
                    "x={x:e} y={y:e} got={:e} want={:e}",
                    f64::from_bits(got),
                    f64::from_bits(want)
                );
            }
        }
    }
    eprintln!("glibc_pow: {n} 줄, 어긋남 {bad}");
    assert_eq!(bad, 0);
}
