//! `ergo-lm` 이 AI 에게 보이는 글: 서버 안내·도구 설명·입력 스키마. 칸의 뜻은 팩 코드가 원본이다 —
//! `packs/rust/lmcase/src/{lib,input,case}.rs` · `packs/rust/pack-lmguide/src/{input,selection}.rs` · `packs/rust/pack-thk/src/lm_scenario_calc.rs`.
//! 스키마는 안내일 뿐이고 판정은 팩이 한다. `input` 안에는 필수·추가 칸 금지를 걸지 않는다(팩이 `missing`·`errors` 로 알린다).
//! Claude Code 는 긴 안내·설명을 잘라 읽는다(2.1.296 전에는 2,048자, https://code.claude.com/docs/en/mcp) — 한 글을 그 안에 둔다.
use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use serde_json::{Value, json};

pub const INSTRUCTIONS: &str = "\
THK LM 가이드(직선 안내) 선정 계산. lm_options(목록), lm_select(조건→후보), lm_check(형번 하나 판정). 호출끼리 기억하지 않으므로 조건은 매번 모두 보낸다.

[좌표] 원점: 블록 배치의 가운데, 레일 바닥. x: 달리는 방향(갈 때 +). y: 레일에 직각(+z 쪽에서 내려다봐 진행 방향의 왼쪽 +). z: 레일 바닥에서 블록 쪽 +. 힘 fx·fy·fz 도 이 축의 부호.
[posture.kind, 중력이 향하는 쪽]
horizontal: -z
vertical: -x (갈 때 올라감)
wall(벽면, 수평 주행): +y 가 아래
slant_lateral: 주행은 수평, 각도 + 면 +y 쪽이 낮아짐(180 은 거꾸로 매닮)
slant_frontal: 각도 + 면 +x 쪽이 올라감(갈 때 오르막)
[왕복] 1회 = 갈 때 + 올 때. 행정은 한 방향 길이. carried: both(늘)·go(갈 때만)·back(올 때만). 중력·관성력·구동 반력은 팩이 셈하니 forces 에 넣지 않는다. 올 때 방향이 바뀌는 힘(절삭·마찰)은 go 와 back 두 항목에 부호를 바꿔 넣는다.

[지킬 것]
- 빠진 조건은 지어내지 말고 묻는다. 무엇이 필요한지 모르면 lm_select 를 불러 missing 을 보고 한꺼번에 묻는다. 사용자가 알아서 잡으라고 한 값만 넣고 assumed 에 적고, 답 맨 위에 '가정'으로 밝힌다.
- errors 는 바로잡는다. 단위·방향이 두 가지로 읽히면 묻는다.
- 첫 후보와 recommended 는 가장 좋은 것이 아니라 조건을 넘는 가장 작은 쪽이다(계열 우선순위→레일 토막 수→높이→폭→길이). 고른 방식(picked_by)과 전체 개수(candidate_count)를 밝힌다.
- 비교할 후보는 lm_check 로 하나씩 확인한 뒤 답한다. 이때 input 은 lm_select 에 보낸 것을 한 칸도 빼지 않고 그대로 보낸다.
- 숫자는 도구 답에 있는 것만 쓴다. 직접 셈하거나(남는 길이·차이·몇 배 같은 간단한 셈도) 카탈로그 기억으로 메우지 않는다. 차이를 말하려면 두 값을 나란히 적는다(보기 좋은 반올림은 된다).
- criteria.fS_reason 에는 사용자가 말한 사유만 쓴다.
- criteria.life_h 가 없으면 수명은 판정되지 않은 것이다. 묻거나 '판정하지 않음'이라 적고 '수명 합격'이라 쓰지 않는다.
- warnings 와 확정 전 확인할 것(order.pending, order.confirm)은 빼지 않고 전한다.
- 후보가 없으면 없다고 말하고 rejected 의 이유를 전한다. 제한·조건을 빼거나 바꾼 계산은 참고용이라도 먼저 하지 않는다. 무엇을 풀지 묻고 사용자가 정한 뒤에 한다.";

const OPTIONS: &str = "고를 수 있는 계열(series)·기계 종류(machines)·재질(materials) 목록과 팩 판. 인자 없음.";

const SELECT: &str = "\
조건에 맞는 THK LM 가이드 후보를 찾는다.
- errors 나 missing 이 있으면 후보를 주지 않는다(candidates 빈 목록, recommended null). 이때 candidate_count 는 하중 판정 전의 수라 통과한 수가 아니다.
- pick: per_series(기본, 계열마다 팩 순서의 첫 하나) 또는 smallest(팩 순서 앞에서부터). 비교를 부탁받으면 per_series.
- limit: 1~20(기본 5). shown 은 보여 준 수, candidate_count 는 전체 수.
- input.series_priority 를 주면 그 계열만 후보가 되고, 고르지 않은 통과 계열은 other_series 에 요약된다.
- stages 는 단계별 남은 형번 수, rejected 는 탈락 단계별 개수와 예 하나.
- 앱 화면은 레일 2개·레일당 블록 2개만 고를 수 있다. 다른 배치도 계산은 되지만 앱 화면에서는 고를 수 없다.";

const CHECK: &str = "\
형번 하나(model)를 판정한다.
- focus: 그 형번의 판정. verdict.ok 는 true 합격, false 불합격, null 판정 안 함. missing·errors 가 있으면 판정이 온전하지 않다.
- preload·accuracy: 예압·정도 추천과 까닭. 사용자가 확정한 등급만 input.selected 에 넣는다.
- order: 주문 형번. complete 가 false 면 미완성이고 pending 에 남은 일, confirm 에 확인할 것이 있다.
- rail(레일 길이), static_safety(안전계수 하한과 고른 까닭), fW, premises(계산 전제).
- steps: true 면 계산 과정도 준다(길다. 사용자가 달라고 할 때만).";

fn num(description: &str) -> Value {
    json!({ "type": "number", "description": description })
}

fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn flag(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

fn one_of(values: &[&str], description: &str) -> Value {
    json!({ "type": "string", "enum": values, "description": description })
}

fn group(description: &str, properties: Value) -> Value {
    json!({ "type": "object", "description": description, "properties": properties })
}

fn list(description: &str, items: Value) -> Value {
    json!({ "type": "array", "description": description, "items": items })
}

fn carried() -> Value {
    one_of(&["both", "go", "back"], "실리는(걸리는) 때: both 늘(기본), go 갈 때만, back 올 때만")
}

/// 팩 입력 `input`. `selected` 는 lm_check 에만 있다.
fn input(check: bool) -> Value {
    let mut properties = json!({
        "layout": group("레일·블록 배치", json!({
            "rails": { "type": "integer", "enum": [1, 2], "description": "레일 수. 필요. 앱 화면은 2 만 고를 수 있음" },
            "blocks_per_rail": { "type": "integer", "enum": [1, 2], "description": "레일 하나의 블록 수. 필요. 앱 화면은 2 만 고를 수 있음" },
            "rail_span_mm": num("두 레일 중심 사이 거리(y) [mm]. 레일 2개일 때 필요"),
            "block_span_mm": num("한 레일의 두 블록 중심 사이 거리(x) [mm]. 레일당 2개이고 맞붙이지 않았을 때 필요"),
            "contact": flag("두 블록을 맞붙였는지. 레일 1개·블록 2개일 때만 필요"),
        })),
        "posture": group("장착 자세", json!({
            "kind": one_of(&["horizontal", "vertical", "wall", "slant_lateral", "slant_frontal"], "필요. 뜻은 서버 안내의 중력 방향"),
            "angle_deg": num("기울기 [도]. slant_* 일 때 필요. slant_lateral -180~180, slant_frontal -90~90"),
        })),
        "motion": group("운전. 올 때도 속도·가감속이 같다", json!({
            "stroke_mm": num("행정(한 방향) [mm]. 0 초과, 필요"),
            "speed_m_s": num("속도 [m/s]. 0 초과, 필요"),
            "accel_time_s": num("가속 시간 [s]. 필요. 가감속이 없으면 0"),
            "decel_time_s": num("감속 시간 [s]. 비우면 가속 시간과 같게. 가속·감속은 둘 다 0 이거나 둘 다 0 초과"),
        })),
        "usage": group("왕복 횟수(갈 때+올 때 = 1회). 둘 중 하나만, 필요", json!({
            "cycles_per_hour": num("시간당 왕복 횟수"),
            "cycles_per_day": num("하루 왕복 횟수. 24시간에 고르게 나눠 셈하므로 수명 시간은 달력 시간"),
        })),
        "masses": list("실리는 질량(100개까지). 필요. 갈 때와 올 때 각각 0 kg 초과가 하나는 있어야 함", group("질량 하나", json!({
            "name": text("이름(선택)"),
            "mass_kg": num("무게 [kg]. 이것이나 size_mm+material/density_kg_m3 중 하나"),
            "size_mm": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": "직육면체 크기 [x, y, z 방향] [mm]. 무게를 모를 때" },
            "material": text("lm_options 의 materials 이름. density_kg_m3 와 함께 쓰지 않음"),
            "density_kg_m3": num("밀도 [kg/m3]. material 과 함께 쓰지 않음"),
            "x_mm": num("무게중심 x [mm]. 필요"),
            "y_mm": num("무게중심 y [mm]. 필요"),
            "z_mm": num("무게중심 z [mm], 레일 바닥에서. 필요"),
            "carried": carried(),
        }))),
        "forces": list("외력(100개까지, 선택). 중력·관성력·구동 반력은 넣지 않는다", group("힘 하나. fx_N·fy_N·fz_N 중 하나 이상, 빈 성분은 0", json!({
            "name": text("이름(선택)"),
            "fx_N": num("x 성분 [N]"),
            "fy_N": num("y 성분 [N]"),
            "fz_N": num("z 성분 [N]. 레일 바닥으로 누르면 -"),
            "x_mm": num("작용점 x [mm]. 필요"),
            "y_mm": num("작용점 y [mm]. 필요"),
            "z_mm": num("작용점 z [mm], 레일 바닥에서. 필요"),
            "phase": one_of(&["all", "accel", "steady", "decel"], "걸리는 구간: all 모든 구간(기본), accel 가속, steady 등속, decel 감속. 가감속이 0 이면 accel·decel 불가"),
            "carried": carried(),
        }))),
        "drive": group("구동(볼나사·벨트 등)이 미는 위치(선택). 하나를 넣으면 둘 다. 비우면 y=0, z=0", json!({
            "y_mm": num("y [mm]"),
            "z_mm": num("z [mm], 레일 바닥에서"),
        })),
        "space": group("치수 제한(선택)", json!({
            "max_height_mm": num("조립 높이(치수 M) 상한 [mm]"),
            "max_block_width_mm": num("블록 폭(치수 W) 상한 [mm]"),
            "max_rail_width_mm": num("레일 폭(치수 W1) 상한 [mm]"),
        })),
        "series_priority": list("lm_options 의 계열 이름(선택, 중복 없이). 주면 이 계열만 후보이고 적은 순서가 우선순위", json!({ "type": "string" })),
        "machine": text("lm_options 의 machines 이름(선택). 예압·정도 추천에 씀"),
        "criteria": group("판정 기준(선택)", json!({
            "fS_min": num("정적안전계수 하한. 비우면 자동(가감속이나 진동·충격이 있으면 5, 없으면 2). 2 미만 불가, 자동보다 낮추면 fS_reason 필요"),
            "fS_reason": text("사용자가 말한 사유. fS_min 과 함께만"),
            "life_h": num("요구 수명 [h]. 없으면 수명은 판정하지 않음"),
        })),
        "fW": num("하중계수 fW(선택, 표12 A1-70). 비우면 속도 구간의 큰 값을 팩이 씀. 구간 범위 밖이면 오류"),
        "vibration_or_impact": flag("진동·충격이 있으면 true(선택)"),
        "rail": group("레일 길이", json!({
            "end_margin_mm": num("레일 한쪽 끝의 여유 [mm]. 비우면 0 으로 셈하고 경고"),
            "length_mm": num("레일 길이를 직접 지정 [mm](선택). 필요한 길이보다 짧으면 불합격"),
            "tapped": flag("탭 타입 레일(K)(선택)"),
        })),
    });
    if check {
        properties["selected"] = group(
            "고른 형번의 확정 값(선택). 사용자가 정한 것만",
            json!({
                "model": text("보통 비우고 인자 model 을 쓴다. 넣으면 인자와 같아야 함"),
                "series": text("보통 비우고 인자 series 를 쓴다. 넣으면 인자와 같아야 함"),
                "preload": one_of(&["보통", "C1", "C0", "CN1", "CN2"], "사용자가 확정한 예압"),
                "preload_reason": text("사용자가 말한 예압 선택 사유"),
                "accuracy": one_of(&["보통", "H", "P", "SP", "UP"], "사용자가 확정한 정도 등급"),
                "accuracy_reason": text("사용자가 말한 정도 선택 사유"),
            }),
        );
    }
    group("계산 조건. 단위는 칸 이름에 있다. 모르는 칸은 비운다(팩이 missing 으로 알림)", properties)
}

fn tool(name: &'static str, description: &'static str, properties: Value, required: &[&str]) -> Tool {
    let mut schema = JsonObject::new();
    schema.insert("type".into(), "object".into());
    schema.insert("properties".into(), properties);
    schema.insert("required".into(), required.into());
    schema.insert("additionalProperties".into(), false.into());
    Tool::new(name, description, schema).with_annotations(ToolAnnotations::new().read_only(true).destructive(false).open_world(false))
}

pub fn tools() -> Vec<Tool> {
    let assumed = list("사용자가 알아서 잡으라고 해서 넣은 값(칸 이름과 값). 답에 그대로 돌아온다", json!({ "type": "string" }));
    vec![
        tool("lm_options", OPTIONS, json!({}), &[]),
        tool(
            "lm_select",
            SELECT,
            json!({
                "input": input(false),
                "pick": one_of(&["per_series", "smallest"], "후보 고르는 방식(기본 per_series)"),
                "limit": { "type": "integer", "minimum": 1, "maximum": 20, "description": "보여 줄 후보 수(기본 5)" },
                "assumed": assumed,
            }),
            &["input"],
        ),
        tool(
            "lm_check",
            CHECK,
            json!({
                "input": input(true),
                "model": text("형번. 필요"),
                "series": text("계열 이름(선택)"),
                "steps": flag("계산 과정도 받기(기본 false)"),
                "assumed": assumed,
            }),
            &["input", "model"],
        ),
    ]
}
