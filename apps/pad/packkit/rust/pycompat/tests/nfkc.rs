//! `unicodedata.normalize("NFKC", s)` 표본 대조(`tests/data/nfkc_samples.jsonl`, `scripts/rust_gen_nfkc.py`).

use pycompat::json::{self, LoadOptions, Value};
use pycompat::nfkc::nfkc;

#[test]
fn nfkc_matches_python_unicodedata() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/nfkc_samples.jsonl")).unwrap();
    let mut n = 0;
    for line in text.lines() {
        let v = json::loads(line, LoadOptions::default()).unwrap();
        let (Some(Value::Str(i)), Some(Value::Str(o))) = (v.get("in"), v.get("out")) else {
            panic!("줄이 이상하다: {line}");
        };
        assert_eq!(&nfkc(i), o, "nfkc({i:?})");
        n += 1;
    }
    assert!(n > 3000, "{n}");
}

#[test]
fn decimal_value_matches_python_unicodedata() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/decimal_samples.jsonl")).unwrap();
    let (mut n, mut digits) = (0, 0);
    for line in text.lines() {
        let v = json::loads(line, LoadOptions::default()).unwrap();
        let (Some(Value::Int(cp)), Some(Value::Int(d))) = (v.get("cp"), v.get("d")) else {
            panic!("줄이 이상하다: {line}");
        };
        let c = char::from_u32(u32::try_from(*cp).unwrap()).unwrap();
        let want = u32::try_from(*d).ok();
        assert_eq!(pycompat::nfkc::decimal_value(c), want, "U+{cp:X}");
        n += 1;
        digits += usize::from(want.is_some());
    }
    assert!(n > 3000 && digits > 600, "{n} {digits}");
    assert_eq!(pycompat::nfkc::ascii_digits("a٣１5.٤"), "a315.4");
}
