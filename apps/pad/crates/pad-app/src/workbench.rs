//! 넓은 작업대(R0716 ②-B)의 엔진 길 둘: `selector_workbench`(문서 영역의 조건으로 후보 표·판정·개수를 묻는다)와 `selector_preview`(문서와 무관한 도구 계산 한 번 — 책 창의 값 칸·슬라이더).
//! 둘 다 후보 그래프(`CandidatesJob`)와 같은 틀이다: 문서 잠금 안에서는 쥐기만 하고 엔진 호출(`run`)은 잠금 밖에서 하며, 낡은 결과가 정상으로 보이지 않게 막는다(설계도 '후보 그래프' 네 길).
//! ① 수동 계산 모드에서 계산하지 않은 편집이 쌓였으면 영역 입력이 옛 것이라 `workbench` 는 엔진을 부르지 않고 `stale_input: …` 오류를 돌려준다(미리 보기는 문서가 없어 해당 없음).
//! ② 응답의 `input` 은 엔진에 보낸 도구 단위 입력이다 — 화면이 지금 영역 결과의 입력(`selector.inputs`)과 같은지 가려 다르면 '입력이 바뀜' 으로 보인다.
//! ③ 작업을 만든 뒤 팩이 바뀌면(`Docs::selector_gen`) 부르기 전·뒤에 버리고 `팩이 바뀌었습니다` 오류. ④ 도구 목록이 바뀔 때의 ticket 무효화는 화면 몫이다(팩 설치·지우기는 ③ 의 세대도 올린다).
use crate::{Docs, PACK_CHANGED, STALE_INPUT, not_open};
use pad_core::{RegionBody, SelectorEngine};
use serde_json::{Map, Value as Json, json};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

/// 비교에 올릴 형번 수와 형번 글자 수의 상한 — 화면 오작동이 엔진에 큰 요청을 보내지 않게.
const MAX_COMPARE: usize = 16;
const MAX_MODEL_BYTES: usize = 256;
/// 미리 보기 입력(JSON 글)의 크기 상한.
const MAX_PREVIEW_BYTES: usize = 256 * 1024;

/// 작업대 한 번 일([`Docs::workbench_job`]). `run` 은 엔진을 한 번 부르므로 문서 잠금을 쥔 채 부르지 않는다.
pub struct WorkbenchJob {
    engine: Arc<dyn SelectorEngine>,
    tool: String,
    /// 영역이 마지막 재계산에서 엔진에 보낸 도구 단위 입력(작업대 요청 제외) — 응답 `input` 이 된다.
    input: Json,
    /// 엔진에 보낼 `workbench` 요청(`{v, facets, checks, pick?, compare?}`).
    request: Json,
    epoch: Arc<AtomicU64>,
    at: u64,
}

impl WorkbenchJob {
    /// 후보 진입점을 `workbench` 요청과 함께 불러 `{input, request, workbench}` 로 돌려준다. `workbench` 는 엔진 응답의 `workbench` 절 그대로
    /// (`total`·`left`·`pass`·`fail`·`rows`·`facet_counts`·`hints`·`pick`·`compare`, 설계안 3.3). 엔진(팩)이 바뀐 일이면 부르기 전에도, 부른 뒤에도 버린다.
    pub fn run(&self) -> Result<Json, String> {
        let changed = || self.epoch.load(Ordering::SeqCst) != self.at;
        if changed() {
            return Err(PACK_CHANGED.into());
        }
        let mut sent = self.input.as_object().cloned().unwrap_or_default();
        sent.insert("workbench".into(), self.request.clone());
        let text = self.engine.candidates(&self.tool, &Json::Object(sent).to_string())?;
        if changed() {
            return Err(PACK_CHANGED.into());
        }
        let reply: Json = serde_json::from_str(&text).map_err(|_| "선정기 엔진 응답이 JSON 이 아닙니다".to_owned())?;
        if reply["ok"] != true {
            return Err(match reply["error"]["code"].as_str() {
                Some("unknown_tool") => format!("계산 항목 '{}' 에는 작업대가 없습니다", self.tool),
                _ => reply["error"]["message"].as_str().unwrap_or("작업대 계산이 실패했습니다").to_owned(),
            });
        }
        if !reply["workbench"].is_object() {
            return Err(format!("선정기 엔진 응답에 작업대 절이 없습니다 — 계산 항목 '{}' 의 팩이 작업대를 지원하지 않는 옛 판일 수 있습니다", self.tool));
        }
        Ok(json!({ "input": self.input, "request": self.request, "workbench": reply["workbench"] }))
    }
}

/// 문서와 무관한 도구 계산 한 번([`Docs::preview_job`]). 문서 잠금과 무관하게 `run` 으로 엔진을 한 번 부른다.
pub struct PreviewJob {
    engine: Arc<dyn SelectorEngine>,
    tool: String,
    input: Json,
    epoch: Arc<AtomicU64>,
    at: u64,
}

impl PreviewJob {
    /// 엔진 `calc` 한 번 → `{input, result}`. `result` 는 엔진 응답 그대로라 입력이 어긋난 경우도 `result.ok == false`·`result.error` 로 온다(값 칸을 치는 중의 정상 결과).
    /// 엔진을 못 부르거나 응답이 JSON 이 아니거나 팩이 바뀐 경우만 오류다. 영역·문서·저널·파일은 건드리지 않고 값은 도구 단위 그대로다(패드 식·단위 환산 없음).
    pub fn run(&self) -> Result<Json, String> {
        let changed = || self.epoch.load(Ordering::SeqCst) != self.at;
        if changed() {
            return Err(PACK_CHANGED.into());
        }
        let text = self.engine.calc(&self.tool, &self.input.to_string())?;
        if changed() {
            return Err(PACK_CHANGED.into());
        }
        let result: Json = serde_json::from_str(&text).map_err(|_| "선정기 엔진 응답이 JSON 이 아닙니다".to_owned())?;
        Ok(json!({ "input": self.input, "result": result }))
    }
}

impl Docs {
    /// 작업대 한 번 일: 영역이 마지막 재계산에서 엔진에 보낸 입력(`scene_inputs`)에, 그때 보낸 작업대 요청(`Evaluation::workbench` — 조건 칩 식을 도구 단위 숫자로 평가한 것,
    /// 작업대 상태가 없으면 조건 없는 빈 요청)과 고른 형번(`selection.model` → `pick`)·비교에 올린 형번(`compare`)을 더한다. 영역이 셀렉터가 아니거나, 도구에 작업대 절이 없거나,
    /// 엔진에 입력을 보낸 적이 없거나(오류·지원 안 함·미계산), 계산하지 않은 편집이 쌓여 있으면 오류. 쥐기만 하고 엔진 호출은 잠금 밖(`run`)에서 한다.
    pub fn workbench_job(&self, id: &str, region: &str, compare: &[String]) -> Result<WorkbenchJob, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        if !open.trusted(&self.trust) {
            return Err("신뢰하지 않는 문서라 선정기 엔진을 부르지 않습니다".into());
        }
        let engine = Arc::clone(self.selector.as_ref().ok_or("선정기 엔진이 묶여 있지 않습니다")?);
        if open.engine.stale() {
            return Err(format!("{STALE_INPUT}: 입력이 바뀜 — 계산하지 않은 편집이 있습니다. 먼저 계산하세요"));
        }
        let spec = selector_of(open.engine.document(), region).ok_or_else(|| format!("선정기 영역이 아닙니다: {region}"))?;
        if !engine.has_workbench(&spec.tool_id) {
            return Err(format!("계산 항목 '{}' 에는 작업대가 없습니다", spec.tool_id));
        }
        let results = open.engine.results();
        let evaluated = results.regions.get(region);
        let input: Json = evaluated
            .and_then(|e| e.scene_inputs.as_deref())
            .and_then(|t| serde_json::from_str(t).ok())
            .ok_or("이 영역은 계산된 입력이 없어 작업대를 열 수 없습니다 — 입력과 결과를 먼저 확인하세요")?;
        let mut request: Map<String, Json> = match evaluated.and_then(|e| e.workbench.as_deref()).map(serde_json::from_str::<Json>) {
            Some(Ok(Json::Object(m))) => m,
            _ => json!({ "v": 1, "facets": [], "checks": [] }).as_object().cloned().unwrap_or_default(),
        };
        if let Some(model) = serde_json::from_str::<Json>(&spec.selection).ok().and_then(|s| s["model"].as_str().map(str::to_owned)) {
            request.insert("pick".into(), Json::String(model));
        }
        if compare.len() > MAX_COMPARE || compare.iter().any(|m| m.is_empty() || m.len() > MAX_MODEL_BYTES) {
            return Err(format!("비교에 올릴 형번은 {MAX_COMPARE}개 이하, 형번마다 1~{MAX_MODEL_BYTES}바이트여야 합니다"));
        }
        if !compare.is_empty() {
            request.insert("compare".into(), json!(compare));
        }
        let epoch = Arc::clone(&self.selector_gen);
        let at = epoch.load(Ordering::SeqCst);
        Ok(WorkbenchJob { engine, tool: spec.tool_id.clone(), input, request: Json::Object(request), epoch, at })
    }

    /// 문서와 무관한 도구 계산 한 번의 일(책 창의 값 칸·슬라이더). `input` 은 도구 단위 입력 JSON 객체(`selector_tools` 의 입력 키)이고 크기 상한이 있다.
    /// 엔진이 없거나 모르는 도구는 오류. 같은 입력은 엔진 캐시(`CachedSelector`)가 받는다.
    pub fn preview_job(&self, tool: &str, input: &Json) -> Result<PreviewJob, String> {
        let engine = Arc::clone(self.selector.as_ref().ok_or("선정기 엔진이 묶여 있지 않습니다")?);
        if !input.is_object() {
            return Err("미리 보기 입력은 JSON 객체여야 합니다".into());
        }
        if input.to_string().len() > MAX_PREVIEW_BYTES {
            return Err("미리 보기 입력이 너무 큽니다".into());
        }
        if engine.tool(tool).is_none() {
            return Err(pad_core::missing_tool_text(engine.as_ref(), tool, false));
        }
        let epoch = Arc::clone(&self.selector_gen);
        let at = epoch.load(Ordering::SeqCst);
        Ok(PreviewJob { engine, tool: tool.to_owned(), input: input.clone(), epoch, at })
    }
}

/// 영역 id 의 셀렉터 영역 명세(없거나 셀렉터가 아니면 None).
fn selector_of<'a>(doc: &'a pad_core::Document, region: &str) -> Option<&'a pad_core::SelectorSpec> {
    fn walk<'a>(sections: &'a [pad_core::Section], region: &str) -> Option<&'a pad_core::SelectorSpec> {
        sections.iter().find_map(|s| {
            s.regions
                .iter()
                .find_map(|r| match &r.body {
                    RegionBody::Selector(spec) if r.id == region => Some(spec),
                    _ => None,
                })
                .or_else(|| walk(&s.children, region))
        })
    }
    walk(&doc.sections, region)
}
