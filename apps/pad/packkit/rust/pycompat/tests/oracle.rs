//! 파이썬 대조 시험 — `scripts/pycompat_oracle.py` 가 만든 `<함수>.tsv` 줄(인자…, 결과)을 읽어
//! 같은 입력의 Rust 결과를 글자 단위로 견준다(인코딩은 그 스크립트 머리말).
//!
//! - 저장소에 커밋된 작은 표본(`tests/data`)은 늘 돈다.
//! - 환경변수 `PYCOMPAT_ORACLE_DIR` 가 있으면 그 폴더의 큰 파일(함수당 100만 줄)도 돈다:
//!   `python scripts/pycompat_oracle.py gen --out DIR` → `PYCOMPAT_ORACLE_DIR=DIR cargo test --release --test oracle -- --nocapture`
//!   끝나면 `DIR/report.txt`(함수·줄 수·어긋난 수)를 쓴다. 병렬도는 최대 4.

use std::cmp::Ordering;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use pycompat::{Num, PyError, PyErrorKind, PyResult};
use pycompat::{bigrat, cmp, intops, math, numfmt, round, spec, strrepr, sum};

fn hex_bytes(s: &[u8]) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s {
        write!(out, "{b:02x}").unwrap();
    }
    out
}

fn unhex(h: &str) -> Vec<u8> {
    (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn a_f(h: &str) -> f64 {
    f64::from_bits(u64::from_str_radix(h, 16).unwrap())
}

fn a_i(h: &str) -> i64 {
    h.parse().unwrap()
}

fn a_s(h: &str) -> String {
    String::from_utf8(unhex(h)).unwrap()
}

fn a_list<T>(h: &str, f: impl Fn(&str) -> T) -> Vec<T> {
    if h == "-" { Vec::new() } else { h.split(',').map(f).collect() }
}

fn a_num(t: &str) -> Num {
    match t.as_bytes()[0] {
        b'i' => Num::Int(t[1..].parse().unwrap()),
        _ => Num::Float(a_f(&t[1..])),
    }
}

fn e_f(x: f64) -> String {
    if x.is_nan() {
        "f:nan".into()
    } else {
        format!("f:{:016x}", x.to_bits())
    }
}

fn e_i(v: i64) -> String {
    format!("i:{v}")
}

fn e_s(s: &str) -> String {
    format!("s:{}", hex_bytes(s.as_bytes()))
}

fn e_num(n: Num) -> String {
    match n {
        Num::Int(i) => e_i(i),
        Num::Float(f) => e_f(f),
    }
}

/// 오류 → 줄 글자. `Unsupported` 는 파이썬이 성공하는 큰 정수·복소수라서 `u`.
fn e_err(e: &PyError, with_msg: bool) -> String {
    if e.kind == PyErrorKind::Unsupported {
        return "u".into();
    }
    format!(
        "e:{}:{}",
        e.class_name(),
        if with_msg {
            hex_bytes(e.message.as_bytes())
        } else {
            String::new()
        }
    )
}

fn out<T>(r: PyResult<T>, f: impl FnOnce(T) -> String) -> String {
    match r {
        Ok(v) => f(v),
        Err(e) => e_err(&e, true),
    }
}

/// 서식 함수는 메시지를 견주지 않는다(분류만).
fn out_fmt(r: PyResult<String>) -> String {
    match r {
        Ok(v) => e_s(&v),
        Err(e) => e_err(&e, false),
    }
}

fn pair_i(r: PyResult<(i64, i64)>) -> String {
    out(r, |(a, b)| format!("{}|{}", e_i(a), e_i(b)))
}

fn run_num_bin(args: &[&str], f: impl FnOnce(Num, Num) -> PyResult<Num>) -> String {
    out(f(a_num(args[0]), a_num(args[1])), e_num)
}

/// 함수 이름과 인자 → Rust 결과 글자. 모르는 함수는 `None`.
fn run(name: &str, a: &[&str]) -> Option<String> {
    Some(match name {
        "repr_float" => e_s(&pycompat::repr_float(a_f(a[0]))),
        "num_text" => e_s(&numfmt::num_text(a_f(a[0]))),
        "format_float" => out_fmt(spec::format_float(a_f(a[0]), &a_s(a[1]))),
        "format_int" => out_fmt(spec::format_int(a_i(a[0]), &a_s(a[1]))),
        "format_str" => out_fmt(spec::format_str(&a_s(a[0]), &a_s(a[1]))),
        "repr_str" => e_s(&strrepr::repr_str(&a_s(a[0]))),
        "fmt_num" => out(numfmt::fmt_num(a_f(a[0]), a_i(a[1])), |s| e_s(&s)),
        "fmt_grouped" => out(numfmt::fmt_grouped(a_f(a[0]), a_i(a[1])), |s| e_s(&s)),
        "fmt_dec" => out(numfmt::fmt_dec(a_f(a[0]), a_i(a[1]), a_i(a[2])), |s| e_s(&s)),
        "round_to_int" => out(round::round_to_int(a_f(a[0])), e_i),
        "trunc_to_int" => out(round::trunc_to_int(a_f(a[0])), e_i),
        "round_ndigits" => out(round::round_ndigits(a_f(a[0]), a_i(a[1])), e_f),
        "round_half_up" => out(round::round_half_up(a_f(a[0]), a_i(a[1]) as i32), e_f),
        "decimal_mul_half_up" => out(round::decimal_mul_round_half_up(a_f(a[0]), a_f(a[1])), e_f),
        "int_truediv_dec" => out(bigrat::int_truediv_dec(&a_s(a[0]), &a_s(a[1])), e_f),
        "round_sig_half_up" => out(round::round_sig_half_up(a_f(a[0]), a_i(a[1]) as i32), e_f),
        "sum_f64" => e_f(sum::sum_f64(a_list(a[0], a_f))),
        "sum_f64_start" => e_f(sum::sum_f64_start(a_f(a[0]), a_list(a[1], a_f))),
        "sum_num" => out(sum::sum_num(a_num(a[0]), &a_list(a[1], a_num)), e_num),
        "fsum" => out(sum::fsum(a_list(a[0], a_f)), e_f),
        "sum_i64" => out(sum::sum_i64(a_list(a[0], a_i)), e_i),
        "truediv_f64" => out(intops::truediv_f64(a_f(a[0]), a_f(a[1])), e_f),
        "floordiv_f64" => out(intops::floordiv_f64(a_f(a[0]), a_f(a[1])), e_f),
        "mod_f64" => out(intops::mod_f64(a_f(a[0]), a_f(a[1])), e_f),
        "divmod_f64" => out(intops::divmod_f64(a_f(a[0]), a_f(a[1])), |(q, r)| {
            format!("{}|{}", e_f(q), e_f(r))
        }),
        "floordiv_i64" => out(intops::floordiv_i64(a_i(a[0]), a_i(a[1])), e_i),
        "mod_i64" => out(intops::mod_i64(a_i(a[0]), a_i(a[1])), e_i),
        "divmod_i64" => pair_i(intops::divmod_i64(a_i(a[0]), a_i(a[1]))),
        "int_from_str" => out(intops::int_from_str(&a_s(a[0])), e_i),
        "float_from_str" => out(intops::float_from_str(&a_s(a[0])), e_f),
        "max_index" => e_i(cmp::max_index(&a_list(a[0], a_f)).unwrap() as i64),
        "min_index" => e_i(cmp::min_index(&a_list(a[0], a_f)).unwrap() as i64),
        "max_by_key_first" => {
            let keys = a_list(a[0], a_f);
            e_i(cmp::max_by_key_first(0..keys.len(), |&i| keys[i]).unwrap() as i64)
        }
        "min_by_key_first" => {
            let keys = a_list(a[0], a_f);
            e_i(cmp::min_by_key_first(0..keys.len(), |&i| keys[i]).unwrap() as i64)
        }
        "stable_sort_perm" => {
            let keys = a_list(a[0], a_f);
            let mut idx: Vec<usize> = (0..keys.len()).collect();
            match cmp::stable_sort_by_key(&mut idx, |&i| keys[i]) {
                Ok(()) if idx.is_empty() => "-".into(),
                Ok(()) => idx.iter().map(usize::to_string).collect::<Vec<_>>().join("|"),
                Err(e) => e_err(&e, true),
            }
        }
        "math_sqrt" => out(math::sqrt(a_f(a[0])), e_f),
        "math_exp" => out(math::exp(a_f(a[0])), e_f),
        "math_ln" => out(math::ln(a_f(a[0])), e_f),
        "math_log10" => out(math::log10(a_f(a[0])), e_f),
        "math_log_base" => out(math::log_base(a_f(a[0]), a_f(a[1])), e_f),
        "math_sin" => out(math::sin(a_f(a[0])), e_f),
        "math_cos" => out(math::cos(a_f(a[0])), e_f),
        "math_tan" => out(math::tan(a_f(a[0])), e_f),
        "math_asin" => out(math::asin(a_f(a[0])), e_f),
        "math_acos" => out(math::acos(a_f(a[0])), e_f),
        "math_pow" => out(math::pow(a_f(a[0]), a_f(a[1])), e_f),
        "num_add" => run_num_bin(a, Num::add),
        "num_sub" => run_num_bin(a, Num::sub),
        "num_mul" => run_num_bin(a, Num::mul),
        "num_truediv" => run_num_bin(a, Num::truediv),
        "num_floordiv" => run_num_bin(a, Num::floordiv),
        "num_rem" => run_num_bin(a, Num::rem),
        "num_pow" => run_num_bin(a, Num::pow),
        "num_compare" => match a_num(a[0]).compare(a_num(a[1])) {
            None => "n".into(),
            Some(Ordering::Less) => "i:-1".into(),
            Some(Ordering::Equal) => "i:0".into(),
            Some(Ordering::Greater) => "i:1".into(),
        },
        "num_round_int" => out(a_num(a[0]).round_int(), e_i),
        "num_round_ndigits" => out(a_num(a[0]).round_ndigits(a_i(a[1])), e_num),
        "num_trunc_int" => out(a_num(a[0]).trunc_int(), e_i),
        "num_from_json" => out(Num::from_json_token(&a_s(a[0])), e_num),
        _ => return None,
    })
}

#[derive(Default)]
struct Tally {
    lines: usize,
    bad: usize,
    first: Vec<String>,
}

fn check_file(path: &Path, jobs: usize) -> (String, Tally) {
    let name = path.file_stem().unwrap().to_string_lossy().into_owned();
    let text = fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    let tally = Mutex::new(Tally::default());
    let chunk = lines.len().div_ceil(jobs.max(1)).max(1);
    std::thread::scope(|s| {
        for part in lines.chunks(chunk) {
            let (name, tally) = (&name, &tally);
            s.spawn(move || {
                let mut local = Tally::default();
                for line in part {
                    let fields: Vec<&str> = line.split('\t').collect();
                    let (want, args) = fields.split_last().unwrap();
                    let got = std::panic::catch_unwind(|| run(name, args))
                        .unwrap_or_else(|_| Some("PANIC".into()))
                        .unwrap_or_else(|| panic!("모르는 함수: {name}"));
                    local.lines += 1;
                    if got != *want {
                        local.bad += 1;
                        if local.first.len() < 5 {
                            local
                                .first
                                .push(format!("{name}\t{}\n  기대 {want}\n  Rust {got}", args.join("\t")));
                        }
                    }
                }
                let mut t = tally.lock().unwrap();
                t.lines += local.lines;
                t.bad += local.bad;
                for f in local.first {
                    if t.first.len() < 5 {
                        t.first.push(f);
                    }
                }
            });
        }
    });
    (name, tally.into_inner().unwrap())
}

fn tsv_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(dir) else { return Vec::new() };
    let mut v: Vec<PathBuf> = rd
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "tsv") && p.file_stem().is_some_and(|n| n != "report"))
        .collect();
    v.sort();
    v
}

fn run_dir(dir: &Path, report: bool) -> usize {
    let mut report_text = String::from("함수\t줄수\t어긋남\n");
    let mut total_bad = 0;
    let mut total_lines = 0;
    for path in tsv_files(dir) {
        let (name, t) = check_file(&path, 4);
        println!("{name}\t{}\t{}", t.lines, t.bad);
        for f in &t.first {
            println!("{f}");
        }
        writeln!(report_text, "{name}\t{}\t{}", t.lines, t.bad).unwrap();
        total_bad += t.bad;
        total_lines += t.lines;
    }
    println!("합계\t{total_lines}\t{total_bad}");
    if report {
        fs::write(dir.join("report.txt"), report_text).unwrap();
    }
    total_bad
}

#[test]
fn committed_samples_match_python() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    assert!(
        !tsv_files(&dir).is_empty(),
        "표본이 없다: python scripts/pycompat_oracle.py sample"
    );
    assert_eq!(run_dir(&dir, false), 0, "표본 어긋남");
}

#[test]
fn large_oracle_matches_python() {
    let Ok(dir) = std::env::var("PYCOMPAT_ORACLE_DIR") else {
        eprintln!("PYCOMPAT_ORACLE_DIR 가 없어 큰 대조는 건너뛴다");
        return;
    };
    assert_eq!(run_dir(Path::new(&dir), true), 0, "큰 대조 어긋남");
}
