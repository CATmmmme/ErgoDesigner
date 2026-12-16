//! 탭 안 시계 명령(R0707) — 원본 ui/tabs/todo.py 의 시계 자리(`clock_pos_state`·`set_clock_pos`·`overlay_xy`·`frac_of`·`clock_right_menu`·`clock_menu`)와
//! ui/clock.py `Clock`(`fit`·`tick`). 값 계산은 `float::desk`(탭 안 시계 절)에 있고 여기는 `todo_call` 입구만 맡는다.
//! 화면(web/js/tools/todo/clock.js)이 그릴 값·메뉴·자리를 이 명령으로 받는다. 모양(`clock.style`)은 설정 파일 하나를 모든 시계가 같이 쓴다.

use serde_json::{json, Value};

use super::{gb, gi, gos, gs, Env, R};
use crate::float::{clockstyle as CS, desk};
use crate::tools::todo::jnum;

fn f(a: &Value, k: &str) -> Option<f64> {
    a.get(k).and_then(Value::as_f64)
}

fn pair(a: &Value, k: &str) -> Option<[f64; 2]> {
    let v = a.get(k)?.as_array()?;
    Some([v.first()?.as_f64()?, v.get(1)?.as_f64()?])
}

pub fn call(env: &mut Env, name: &str, a: &Value) -> Option<R> {
    Some(match name {
        "clock_state" => Ok(desk::tab_clock_state(a.get("set"))),
        "clock_view" => view(env, a),
        "clock_menu" => Ok(desk::tab_menu(
            &gs(a, "mode"),
            f(a, "scale").unwrap_or(1.0),
            &gs(a, "pos"),
            gb(a, "locked"),
            gb(a, "controls_hidden"),
            &gs(a, "float_bg"),
            &CS::load_style(None),
        )),
        "clock_set_pos" => set_pos(a),
        "clock_scale" => scale(a),
        "clock_place" => place(a),
        "clock_frac" => frac(a),
        "clock_fit" => fit(a),
        "clock_style_set" => style_set(a),
        _ => return None,
    })
}

/// 지금 그릴 값 — 상태·모양·글자·바늘(`tick_value`). `next` 가 참이고 모양 `show_next` 가 켜졌으면 다음 알람·할 일 한 줄도(원본 `next_line` 은 30초마다 — 부르는 쪽이 센다)
fn view(env: &mut Env, a: &Value) -> R {
    let style = CS::load_style(None);
    let mut v = desk::tab_view(&gs(a, "mode"), f(a, "scale").unwrap_or(1.0), &style, env.now);
    let next = if gb(a, "next") && style.show_next {
        let board = env.board();
        let tasks = env.tasks(&board);
        Value::String(CS::next_line(&tasks, &board, env.now))
    } else {
        Value::Null
    };
    v["next"] = next;
    Ok(v)
}

/// 자리 바꾸기 — `{pos, xy, label}`. 모르는 자리는 오류
fn set_pos(a: &Value) -> R {
    let cur = pair(a, "cur_xy").unwrap_or([1.0, 0.0]);
    match desk::tab_set_pos(&gs(a, "pos"), cur, pair(a, "xy")) {
        Some((pos, xy)) => Ok(json!({"pos": pos, "xy": xy, "label": desk::pos_text(pos)})),
        None => super::err(format!("알 수 없는 시계 자리: {}", gs(a, "pos"))),
    }
}

/// 배율 바꾸기 — `delta`(±1 한 단계)·`size`(옛 3단계 이름)·`scale`(값)·없으면 100%. `{scale, size, label}`
fn scale(a: &Value) -> R {
    let cur = CS::norm_scale(a.get("cur"), 1.0);
    let next = if let Some(d) = gi(a, "delta") {
        CS::scale_step(cur, d.signum())
    } else if let Some(sz) = gos(a, "size") {
        CS::SCALE_OF.iter().find(|x| x.0 == sz).map_or(cur, |x| x.1)
    } else if let Some(s) = a.get("scale") {
        CS::norm_scale(Some(s), cur)
    } else {
        1.0
    };
    Ok(json!({"scale": jnum(next), "size": CS::size_name(next), "label": CS::scale_label(next)}))
}

fn place(a: &Value) -> R {
    let (Some(fr), Some(b), Some(c)) = (pair(a, "frac"), pair(a, "box"), pair(a, "clock")) else { return super::err("frac·box·clock 가 필요합니다") };
    Ok(json!(desk::overlay_xy(fr, b, c, desk::OVERLAY_PAD)))
}

fn frac(a: &Value) -> R {
    let (Some(p), Some(b), Some(c)) = (pair(a, "px"), pair(a, "box"), pair(a, "clock")) else { return super::err("px·box·clock 가 필요합니다") };
    Ok(json!(desk::frac_of(p, b, c, desk::OVERLAY_PAD)))
}

/// 칸이 좁을 때 한 단계 줄여 보이는 배율 — `{scale}`(바꿀 것이 없으면 null)
fn fit(a: &Value) -> R {
    let r = desk::fit_scale(f(a, "shown").unwrap_or(1.0), f(a, "saved").unwrap_or(1.0), gb(a, "too_wide"), gb(a, "roomy"));
    Ok(json!({"scale": r.map(jnum)}))
}

/// 시계 모양 값 바꾸기(우클릭 메뉴) — 설정 `clock.style` 에 저장하고 모든 시계가 따른다. 저장한 모양을 돌려준다
fn style_set(a: &Value) -> R {
    let st = CS::save_style(a.get("values").unwrap_or(&Value::Null), None)?;
    Ok(st.to_value())
}
