//! 인쇄·내보내기가 싣는 호환 절(`compat`)·후보 목록(`cand_list`) (R0741 결함 찾기 7·8, 2회차 2).
//! 엔진을 부르는 일은 길다(영역마다 둘, wasmi 50~90 ms) — 문서 잠금을 쥔 채 부르면 그동안 화면의 모든 명령이 선다.
//! 그래서 3단계로 나눈다: ① 잠금 안에서 [`Docs::extras_plan`] 이 영역들의 입력만 복사해 나오고, ② 잠금 밖에서 [`ExtrasPlan::run`] 이 같은 입력은 한 번만·영역들은 한꺼번에 엔진에 묻고,
//! ③ 잠금 안에서 [`Docs::print_snapshot_with`]·[`Docs::export_doc_with`] 가 그 결과를 끼운다(③ 은 엔진을 부르지 않는다). 계산 사이에 문서가 바뀌어 입력이 달라졌으면 그 영역에는 옛 결과를 끼우지 않고 까닭 글을 남긴다.
use crate::{Docs, PACK_CHANGED, each_region, not_open};
use pad_core::{RegionBody, SelectorEngine, selector_extras as se};
use serde_json::{Value as Json, json};
use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

/// 문서가 계산 중에 바뀌어 이 영역의 입력이 달라졌을 때 문서에 남기는 까닭.
const DOC_CHANGED: &str = "계산하는 동안 문서가 바뀌었습니다 — 다시 인쇄·내보내기 하세요";

/// 잠금 안에서 복사해 나온 일감: 엔진·영역들이 엔진에 보낸 입력(도구, 입력 글)·엔진 세대. 엔진을 부르지 않았다.
pub struct ExtrasPlan {
    engine: Arc<dyn SelectorEngine>,
    asks: Vec<se::Ask>,
    epoch: Arc<AtomicU64>,
    at: u64,
}

/// 잠금 밖에서 얻은 결과(쌍 → 조각). `Extras::default()` 는 '안 물었다' — 끼우는 쪽이 아무것도 하지 않는다.
#[derive(Default)]
pub struct Extras {
    /// 팩 결과 설명 숨기기(R0749): 켜면 내보내기가 보고서에 '설명 숨김' 표지를 단다(그리는 단계에서만 숨김 — 값·판정·주의·문서는 그대로).
    hide_explain: bool,
    asked: bool,
    wants: HashMap<String, (bool, bool)>,
    found: HashMap<se::Ask, Json>,
}

impl ExtrasPlan {
    /// 엔진에 묻는다 — **문서 잠금을 쥔 채 부르지 않는다.** 같은 쌍은 한 번만, 영역들은 한꺼번에. 엔진(팩)이 도중에 바뀌었으면 전부 '팩이 바뀌었습니다' 로 둔다(입력의 단위 환산이 옛 팩 기준).
    pub fn run(self) -> Extras {
        let engine = &*self.engine;
        let wants: HashMap<String, (bool, bool)> = self.asks.iter().map(|(tool, _)| (tool.clone(), se::wants(engine, tool))).collect();
        let mut found = se::collect(engine, &self.asks);
        if self.epoch.load(Ordering::SeqCst) != self.at {
            for ((tool, _), piece) in &mut found {
                let (compat, partial) = wants.get(tool).copied().unwrap_or_default();
                *piece = json!({});
                if let Some(o) = piece.as_object_mut() {
                    if compat {
                        o.insert("compat_error".into(), PACK_CHANGED.into());
                    }
                    if partial {
                        o.insert("cand_list_error".into(), PACK_CHANGED.into());
                    }
                }
            }
        }
        Extras { hide_explain: false, asked: true, wants, found }
    }
}

impl Extras {
    /// 설명을 숨기는 내보내기로 바꾼다(`false` 면 그대로 — 기본은 보임).
    #[must_use]
    pub fn with_explain(mut self, explain: bool) -> Self {
        self.hide_explain = !explain;
        self
    }

    /// 설명을 숨기는 인쇄·내보내기인가.
    pub fn hide_explain(&self) -> bool {
        self.hide_explain
    }

    /// 설명 숨김이면 보고서에 표지를 단다 — 끼우기(`apply`)와 별개로 모든 셀렉터 영역에 적용한다.
    pub(crate) fn mark(&self, report: &mut Json) {
        if self.hide_explain {
            pad_file::export::hide_explain(report);
        }
    }

    /// 영역 하나의 보고서에 끼운다(엔진을 부르지 않는다). 안 물었으면 그대로, 물었는데 이 입력의 결과가 없으면(그 사이 문서가 바뀜) 까닭 글만 남긴다.
    pub(crate) fn apply(&self, report: &mut Json, tool: &str, input: &str) {
        let Some(&(compat, partial)) = self.wants.get(tool).filter(|_| self.asked) else { return };
        match self.found.get(&(tool.to_owned(), input.to_owned())) {
            Some(piece) => se::merge(report, piece),
            None => {
                let mut why = serde_json::Map::new();
                if compat {
                    why.insert("compat_error".into(), DOC_CHANGED.into());
                }
                if partial {
                    why.insert("cand_list_error".into(), DOC_CHANGED.into());
                }
                se::merge(report, &Json::Object(why));
            }
        }
    }
}

impl Docs {
    /// ① 인쇄·내보내기가 호환 절·후보 목록을 싣기 위해 엔진에 물을 일감을 복사한다. 엔진을 부르지 않는다(잠금 안에서 불러도 된다).
    /// 신뢰하지 않는 문서이거나 엔진이 없으면 '물을 것 없음' — [`Extras::default`] 와 같은 결과를 낸다.
    pub fn extras_plan(&self, id: &str) -> Result<Option<ExtrasPlan>, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        let Some(engine) = self.selector.as_ref().filter(|_| open.trusted(&self.trust)) else { return Ok(None) };
        let evaluated = open.engine.results();
        let mut asks: Vec<se::Ask> = Vec::new();
        each_region(&open.engine.document().sections, &mut |_, r| {
            if let RegionBody::Selector(spec) = &r.body
                && let Some(input) = evaluated.regions.get(r.id.as_str()).and_then(|e| e.scene_inputs.as_deref())
            {
                asks.push((spec.tool_id.clone(), input.to_owned()));
            }
        });
        let epoch = Arc::clone(&self.selector_gen);
        let at = epoch.load(Ordering::SeqCst);
        Ok(Some(ExtrasPlan { engine: Arc::clone(engine), asks, epoch, at }))
    }
}
