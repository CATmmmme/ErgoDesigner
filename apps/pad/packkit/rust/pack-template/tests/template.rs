//! 빈 팩 틀 시험 — 지어낸 ACME 카탈로그(`example/`)로 늘 돈다. 실제 카탈로그는 환경 변수 `PACK_CATALOG_DIR`(자료 뿌리, `catalog/` 가 든 폴더)가 있을 때만 읽는다.
//! 이름: `golden_`(카탈로그 예제)·`edge_`(빈·0·음수·없는 형번)·`regression_`(고친 결함 재현).

use pack_template::{DATA_GLOBS, Pack, TOOLS};
use pycompat::json::{self, LoadOptions, Value};

const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/example");

/// 호스트가 하는 일: 자료 뿌리에서 `DATA_GLOBS` 를 펼쳐 이름순으로 올린다.
fn load(root: &str) -> Pack {
    let mut pack = Pack::default();
    for glob in DATA_GLOBS {
        let (dir, pattern) = glob.rsplit_once('/').unwrap();
        let ext = format!(".{}", pattern.strip_prefix("*.").unwrap());
        let mut names: Vec<String> = std::fs::read_dir(format!("{root}/{dir}"))
            .unwrap()
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(&ext))
            .collect();
        names.sort();
        for n in names {
            pack.load_catalog(&format!("{dir}/{n}"), &std::fs::read(format!("{root}/{dir}/{n}")).unwrap()).unwrap();
        }
    }
    pack
}

fn call(pack: &Pack, input: &str) -> Value {
    json::loads(&pack.call(TOOLS[0], input), LoadOptions::default()).unwrap()
}

fn error_code(v: &Value) -> &str {
    v.get("error").and_then(|e| e.get("code")).and_then(Value::as_str).unwrap_or("")
}

/// 인쇄 글자의 마지막 자리 반 단위(`1525.9` → 0.05, `50000` → 0.5).
fn half_last_digit(printed: &str) -> f64 {
    let decimals = printed.split_once('.').map_or(0, |(_, d)| d.len());
    0.5 * 10f64.powi(-(decimals as i32))
}

/// 카탈로그의 예제마다 도구를 돌려 인쇄값과 견준다. 견준 예제 수를 돌려준다.
fn check_examples(pack: &Pack, series: &str) -> usize {
    let cat = pack.catalog(series).unwrap();
    let mut n = 0;
    for ex in cat.get("examples").and_then(Value::as_array).unwrap_or(&[]) {
        let inp = ex.get("inputs").unwrap();
        let model = inp.get("model").and_then(|m| m.get("value")).and_then(Value::as_str).unwrap();
        let p = inp.get("P").and_then(|m| m.get("value")).and_then(Value::to_f64).unwrap().unwrap();
        let printed = ex.get("outputs").and_then(|o| o.get("L")).and_then(|l| l.get("printed")).and_then(Value::as_str).unwrap();
        let out = call(pack, &format!("{{\"model\": \"{model}\", \"load_N\": {p}}}"));
        let got = out.get("life_km").and_then(Value::to_f64).unwrap().unwrap();
        let want: f64 = printed.parse().unwrap();
        assert!((got - want).abs() <= half_last_digit(printed), "{model}: {got} ≠ {printed}");
        n += 1;
    }
    n
}

#[test]
fn golden_made_up_catalog_examples() {
    let pack = load(EXAMPLE);
    assert!(pack.ready());
    assert_eq!(check_examples(&pack, "XG"), 2);
    let out = call(&pack, r#"{"model": "XG 10", "load_N": 100}"#);
    assert_eq!(json::dumps(&out).unwrap(), r#"{"ok": true, "tool": "acme_life", "model": "XG 10", "life_km": 50000.0, "source": {"file": "acme/xg.pdf", "page": 12}}"#);
}

#[test]
fn golden_real_catalog_examples_when_given() {
    let Ok(root) = std::env::var("PACK_CATALOG_DIR") else {
        eprintln!("PACK_CATALOG_DIR 가 없어 실제 카탈로그 시험은 건너뛴다");
        return;
    };
    let pack = load(&root);
    assert!(pack.ready(), "{root} 에 필요한 카탈로그가 다 없다");
    assert!(check_examples(&pack, "XG") > 0);
}

#[test]
fn golden_info_lists_tools_and_globs() {
    let info = Pack::info();
    assert_eq!(info, r#"{"abi": 1, "pack": "acme", "tools": ["acme_life"], "catalog_files": [], "data_globs": ["catalog/ACME/*.json"]}"#);
}

#[test]
fn edge_bad_inputs_are_invalid_input() {
    let pack = load(EXAMPLE);
    for input in ["", "{}", r#"{"model": "XG 99", "load_N": 100}"#, r#"{"model": "XG 10"}"#, r#"{"model": "XG 10", "load_N": 0}"#,
        r#"{"model": "XG 10", "load_N": -5}"#, r#"{"model": "XG 10", "load_N": "100"}"#, r#"{"model": 10, "load_N": 100}"#]
    {
        let out = call(&pack, input);
        assert_eq!(out.get("ok"), Some(&Value::Bool(false)), "{input}");
        assert_eq!(error_code(&out), "invalid_input", "{input}");
    }
}

#[test]
fn edge_not_ready_unknown_tool_and_unknown_data() {
    let mut empty = Pack::default();
    assert!(!empty.ready());
    assert!(empty.call("acme_life", "{}").contains("카탈로그가 아직 올라오지 않았습니다"));
    assert!(load(EXAMPLE).call("acme_nope", "{}").contains("unsupported"));
    assert!(empty.load_catalog("catalog/OTHER/XG.json", b"{}").is_err());
    assert!(empty.load_catalog("catalog/ACME/sub/XG.json", b"{}").is_err());
    assert!(empty.load_catalog("catalog/ACME/XG.json", b"{").is_err());
}

#[test]
fn regression_reloading_a_catalog_replaces_it() {
    let mut pack = load(EXAMPLE);
    let text = std::fs::read_to_string(format!("{EXAMPLE}/catalog/ACME/XG.json")).unwrap().replace("\"value\": 1.0", "\"value\": 2.0");
    pack.load_catalog("catalog/ACME/XG.json", text.as_bytes()).unwrap();
    let got = call(&pack, r#"{"model": "XG 10", "load_N": 100}"#).get("life_km").and_then(Value::to_f64).unwrap().unwrap();
    assert_eq!(got, 400000.0, "옛 카탈로그가 남아 있다");
}

#[test]
fn regression_broken_json_input_is_an_error_result() {
    let out = call(&load(EXAMPLE), "{");
    assert_eq!(error_code(&out), "invalid_input");
}
