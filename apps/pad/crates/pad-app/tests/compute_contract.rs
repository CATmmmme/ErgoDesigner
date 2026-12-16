//! 계산 호출 계약 시험(G10, design-plan 3.5): 앱의 엔진 호출은 64 MiB 스택 전용 풀에서 돌아,
//! 호출 스레드의 스택이 작아도 스택 넘침으로 프로세스가 죽지 않고 오류 값이 된다(grammar.md §10).
//! 앱 쪽 취소 연결(새 편집이 앞 계산을 멈춤)은 화면이 겹친 편집을 보내도록 설계한 뒤 따로 한다(설계도 '확인 못 한 것').
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fmt::Write as _, path::PathBuf};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-compute", name)
}

/// 구역 하나에 수식 영역 `sources` 를 r1.. 순서로 넣은 문서 글.
fn doc_text(sources: &[String]) -> Result<String, Box<dyn StdError>> {
    let mut regions = String::new();
    for (i, s) in sources.iter().enumerate() {
        if i > 0 {
            regions.push(',');
        }
        write!(regions, r#"{{ "id": "r{}", "type": "math", "calc": true, "source": {} }}"#, i + 1, serde_json::to_string(s)?)?;
    }
    Ok(format!(
        r#"{{ "id": "d1", "meta": {{ "title": "t", "format_version": {{ "major": 1, "minor": 0 }}, "units_system": "SI" }},
  "sections": [ {{ "id": "s1", "name": "본문", "kind": "flow", "regions": [ {regions} ], "children": [] }} ] }}"#
    ))
}

fn write_doc(d: &std::path::Path, sources: &[String]) -> Result<PathBuf, Box<dyn StdError>> {
    let (doc, _) = pad_file::from_str(&doc_text(sources)?)?;
    let path = d.join("a.odpad");
    pad_file::write(&path, &doc)?;
    Ok(path)
}

fn set(region: &str, source: &str) -> Value {
    json!({ "op": "set_source", "region": region, "source": source })
}

/// 호출 스레드의 스택이 이 크기뿐인 곳에서 앱 쪽 호출을 한다(시험 스레드 기본은 2 MiB, 창 쪽 스레드는 더 작을 수 있다).
const SMALL_STACK: usize = 192 * 1024;

#[test]
fn edge_deep_chain_and_deep_recursion_become_error_values_on_a_small_caller_stack() -> TestResult {
    let d = dir("stack")?;
    // 의존 사슬 1000 칸 + 함수 인자로 자기 자신을 받는 재귀(문서의 순환 검사에 걸리지 않는다: 본문이 h 를 이름으로 안 부른다)
    // 깊이 1,500(상한 안)·2,500(MAX_CALL_DEPTH 2,000 밖) + 파서 깊이 상한을 넘는 괄호.
    let mut sources = vec!["x0 := 1".to_owned()];
    sources.extend((1..=1000).map(|i| format!("x{i} := x{} + 1", i - 1)));
    sources.push("h(fun, n) := if(n == 0, 0, 1 + fun(fun, n - 1))".into());
    sources.push("h(h, 1500)".into());
    sources.push("h(h, 2500)".into());
    sources.push(format!("{}1{}", "(".repeat(5000), ")".repeat(5000)));
    let last = sources.len();
    let path = write_doc(&d, &sources)?;
    let out = std::thread::Builder::new().stack_size(SMALL_STACK).spawn(move || -> Result<(Value, Value), String> {
        let mut docs = Docs::default();
        docs.set_data_dir(path.with_file_name("data"));
        let opened = docs.open(&path)?;
        let id = opened["id"].as_str().ok_or("id 없음")?.to_owned();
        Ok((opened, docs.apply(&id, &set("r1", "x0 := 2"))?))
    })?;
    let (opened, update) = out.join().map_err(|_| "호출 스레드가 패닉했다")??;
    let results = &opened["results"];
    assert_eq!(results["r1001"]["text"], "1001", "열 때 사슬 끝까지 계산(x1000 = 1 + 1000)");
    assert_eq!(results[format!("r{}", last - 2)]["text"], "1500", "상한 안의 깊은 재귀는 값");
    assert_eq!(results[format!("r{}", last - 1)]["code"], "call_depth", "재귀 2,000 호출 상한은 오류 값(grammar.md §10, MAX_CALL_DEPTH)");
    assert!(results[format!("r{last}")]["error"].is_string(), "깊은 괄호는 파서 상한의 오류 값");
    assert_eq!(update["results"]["r1001"]["text"], "1002", "편집 뒤 사슬 끝까지 다시 계산(x1000 = 2 + 1000)");
    Ok(())
}
