//! R0741: 실제 엔진(`PAD_ENGINE_DIR` — `scripts/sel_dev_engine.py` 산출 폴더, 없으면 건너뜀)으로 LM가이드 영역의 호환 형번 절과 후보 목록(partial)을 본다. 창 없음.
//! 기대값은 파이썬 엔진이 같은 입력에 낸 것(호환 형번 개수·판정)과의 관계로만 적는다 — 카탈로그 값을 이 파일에 옮겨 적지 않는다.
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
        eprintln!("건너뜀: PAD_ENGINE_DIR 없음 — LM가이드 호환·후보 목록 실제 엔진 시험");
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
fn tools_declare_compat_and_partial_and_the_compat_section_comes_only_when_asked() -> TestResult {
    let Some((mut docs, id, selector)) = rig("thk")? else { return Ok(()) };
    let tools = docs.selector_tools();
    for (tool, maker) in [("lmguide", "THK"), ("iko_lmguide", "IKO")] {
        let t = tools.as_array().ok_or("목록 없음")?.iter().find(|t| t["id"] == tool).ok_or_else(|| format!("{tool} 없음"))?;
        assert_eq!((t["compat"].as_bool(), t["partial"].as_bool(), t["maker"].as_str()), (Some(true), Some(true), Some(maker)), "{t}");
    }
    let shown = set(&mut docs, &id, "lmguide", &[("model", "\"HSR 25C\""), ("mount_type", "\"1_block\""), ("P_direct_N", "6000 N")])?;
    let r = &shown["results"]["r1"]["selector"];
    assert_eq!(r["validity"], "complete", "{}", shown["results"]["r1"]);
    // 결함 찾기 7: 재계산은 호환 절을 싣지 않는다(응답 수백 KB) — 절을 펼칠 때(compat_job) 따로 받는다.
    assert!(r["report"].get("compat").is_none(), "재계산 응답에 호환 절이 있다");
    let reply = docs.compat_job(&id, "r1")?.run()?;
    let compat = &reply["compat"];
    assert_eq!((compat["from"].as_str(), compat["to"].as_str()), (Some("THK"), Some("IKO")), "{compat}");
    let items = compat["items"].as_array().ok_or("compat.items 없음")?;
    assert_eq!(compat["count"].as_u64(), Some(items.len() as u64));
    assert!(!items.is_empty(), "이 형번은 호환 형번이 있다");
    assert_eq!(compat["undecidable"], false);
    // 해석[AI 제안] 글은 응답에 늘 실려 펼친 절·인쇄가 접지 않고 보인다(해석 다섯 — 2블록 밀착 하중·4블록 하중 대응 포함).
    assert!(compat["notes"].as_array().ok_or("notes 없음")?.iter().filter(|n| n.as_str().is_some_and(|t| t.contains("[AI 제안]"))).count() >= 5);
    // 3D 도식·후보가 읽는 입력(selector.inputs)과 응답 input 에는 compat 가 없다.
    assert!(r["inputs"].get("compat").is_none() && reply["input"].get("compat").is_none(), "{}", r["inputs"]);
    // 인쇄는 한 번 물어 보고서에 싣는다.
    let extras = docs.extras_plan(&id)?.map(ExtrasPlan::run).unwrap_or_default();
    let snap = docs.print_snapshot_with(&id, &extras)?;
    assert_eq!(snap["results"]["r1"]["selector"]["report"]["compat"]["count"], compat["count"]);
    assert!(snap["results"]["r1"]["selector"]["report"]["cand_list"]["rows"].as_array().is_some_and(|r| r.len() > 100), "후보 목록도 인쇄에 실린다");
    // 치수 칸이 비어 판정 못 하는 형번은 '호환 형번 없음' 과 다른 표지(undecidable)로 온다(결함 찾기 5).
    set(&mut docs, &id, "lmguide", &[("model", "\"RSR 2N\""), ("mount_type", "\"1_block\""), ("P_direct_N", "100 N")])?;
    let unk = docs.compat_job(&id, "r1")?.run()?;
    assert_eq!((unk["compat"]["count"].as_u64(), unk["compat"]["undecidable"].as_bool()), (Some(0), Some(true)), "{}", unk["compat"]);
    selector.shutdown();
    Ok(())
}

#[test]
fn iko_region_lists_thk_models_with_a_result_each() -> TestResult {
    let Some((mut docs, id, selector)) = rig("iko")? else { return Ok(()) };
    let shown = set(&mut docs, &id, "iko_lmguide", &[("series", "\"MH\""), ("model", "\"MH 25\"")])?;
    let r = &shown["results"]["r1"]["selector"];
    assert_eq!(r["validity"], "complete", "{}", shown["results"]["r1"]);
    assert!(r["report"].get("compat").is_none(), "재계산 응답에 호환 절이 있다");
    let reply = docs.compat_job(&id, "r1")?.run()?;
    let compat = &reply["compat"];
    assert_eq!((compat["from"].as_str(), compat["to"].as_str()), (Some("IKO"), Some("THK")), "{compat}");
    for it in compat["items"].as_array().ok_or("compat.items 없음")? {
        assert!(it["result"].is_object() || it["error"].is_string(), "결과나 까닭 중 하나: {it}");
    }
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
