//! R0741: 실제 엔진(`PAD_ENGINE_DIR` — `scripts/sel_dev_engine.py` 산출 폴더, 없으면 건너뜀)으로 LM가이드 영역의 후보 목록(partial)을 본다. 창 없음.
//! 기대값은 파이썬 엔진이 같은 입력에 낸 것과의 관계로만 적는다 — 카탈로그 값을 이 파일에 옮겨 적지 않는다.
#![cfg(feature = "py-oracle")]
mod common;
use pad_app::{Docs, ExtrasPlan};
use pad_core::CachedSelector;
use serde_json::{Value, json};
use std::{error::Error as StdError, path::PathBuf, sync::Arc};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;

fn rig(name: &str) -> Result<Option<(Docs, String, Arc<pad_sel::Selector>)>, Box<dyn StdError>> {
    let Some(engine_dir) = std::env::var_os("PAD_ENGINE_DIR").map(PathBuf::from) else {
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — LM가이드 후보 목록 실제 엔진 시험");
        return Ok(None);
    };
    let selector = Arc::new(pad_sel::Selector::default());
    common::configure(&selector, &engine_dir, &tmp_dir::temp_dir("pad-app-lmcompat", &format!("{name}-log"))?);
    let mut docs = Docs::default();
    docs.set_data_dir(tmp_dir::temp_dir("pad-app-lmcompat", name)?);
    docs.set_selector(Arc::new(CachedSelector::new(common::bound(&selector, &engine_dir))))?;
    let id = docs.new_doc()?["id"].as_str().ok_or("id 없음")?.to_owned();
    Ok(Some((docs, id, selector)))
}

fn set(docs: &mut Docs, id: &str, tool: &str, pins: &[(&str, &str)]) -> Result<Value, Box<dyn StdError>> {
    docs.apply(id, &json!({"op": "insert_region", "kind": "selector", "tool_id": tool}))?;
    let inputs: Vec<Value> = pins.iter().map(|(p, t)| json!({"pin": p, "text": t})).collect();
    Ok(docs.apply(id, &json!({"op": "set_selector", "region": "r1", "inputs": inputs}))?)
}

#[test]
fn golden_tools_declare_partial_and_the_candidate_list_comes_only_when_asked() -> TestResult {
    let Some((mut docs, id, selector)) = rig("thk")? else { return Ok(()) };
    let tools = docs.selector_tools();
    for (tool, maker) in [("lmguide", "THK"), ("iko_lmguide", "IKO")] {
        let t = tools.as_array().ok_or("목록 없음")?.iter().find(|t| t["id"] == tool).ok_or_else(|| format!("{tool} 없음"))?;
        assert_eq!((t["partial"].as_bool(), t["maker"].as_str()), (Some(true), Some(maker)), "{t}");
        assert!(t.get("compat").is_none(), "걷어낸 호환 선언이 남았다: {t}");
    }
    let shown = set(&mut docs, &id, "lmguide", &[("model", "\"HSR 25C\""), ("mount_type", "\"1_block\""), ("P_direct_N", "6000 N")])?;
    let r = &shown["results"]["r1"]["selector"];
    assert_eq!(r["validity"], "complete", "{}", shown["results"]["r1"]);
    assert!(r["report"].get("compat").is_none() && r["report"].get("cand_list").is_none(), "재계산 응답에 호환·후보 절이 있다");
    // 인쇄는 한 번 물어 보고서에 싣는다.
    let extras = docs.extras_plan(&id)?.map(ExtrasPlan::run).unwrap_or_default();
    let snap = docs.print_snapshot_with(&id, &extras)?;
    assert!(snap["results"]["r1"]["selector"]["report"]["cand_list"]["rows"].as_array().is_some_and(|r| r.len() > 100), "후보 목록도 인쇄에 실린다");
    selector.shutdown();
    Ok(())
}

#[test]
fn partial_list_counts_only_entered_pins_and_sorts_by_margin() -> TestResult {
    let Some((mut docs, id, selector)) = rig("partial")? else { return Ok(()) };
    // 하중 하나만 넣는다 — 영역 입력에 없는 칸(수명 조건)은 엔진 기본값으로 계산되지만 '넣은 조건' 이 아니다.
    set(&mut docs, &id, "lmguide", &[("mount_type", "\"1_block\""), ("P_direct_N", "6000 N")])?;
    let out = docs.partial_job(&id, "r1")?.run()?;
    let given: Vec<&str> = out["partial"]["given"].as_array().ok_or("given 없음")?.iter().filter_map(Value::as_str).collect();
    assert!(given.contains(&"P_direct_N") && !given.contains(&"stroke_mm") && !given.contains(&"required_life_h"), "{given:?}");
    assert_eq!(out["partial"]["sort"], "margin_asc");
    // 결함 찾기 1: 안 넣은 칸을 기본값으로 채웠으면 '가정한 값' 으로 싣고, 그 가정에 기댄 통과는 충족이 아니라 일부 판정(partial)이다.
    let assumed: Vec<&str> = out["partial"]["assumed"].as_array().ok_or("assumed 없음")?.iter().filter_map(|a| a["key"].as_str()).collect();
    assert!(assumed.contains(&"MA_N_mm") && !assumed.contains(&"P_direct_N"), "{assumed:?}");
    assert!(out["partial"]["series"].is_null(), "계열을 안 골랐으면 전체 계열(결함 찾기 3)");
    assert!(out["rows"].as_array().ok_or("rows 없음")?.iter().all(|r| r["verdict"] != "ok"), "가정에 기댄 줄이 충족으로 나왔다");
    let rows = out["rows"].as_array().ok_or("rows 없음")?;
    assert!(rows.len() > 100, "모든 형번이 줄로 온다: {}", rows.len());
    // 정렬 계약: 판정한 통과 줄(ok·partial)이 앞이고 그 안에서 여유가 오름차순.
    let pass: Vec<f64> = rows.iter().take_while(|r| matches!(r["verdict"].as_str(), Some("ok" | "partial"))).filter_map(|r| r["margin"].as_f64()).collect();
    assert!(!pass.is_empty() && pass.windows(2).all(|w| w[0] <= w[1]), "{pass:?}");
    // 응답의 `input` 은 영역이 엔진에 보낸 입력 그대로(화면이 낡음을 가리는 열쇠)라 `partial` 표지가 없다.
    assert!(out["input"].get("partial").is_none() && out["input"]["P_direct_N"].is_number(), "{}", out["input"]);
    selector.shutdown();
    Ok(())
}
