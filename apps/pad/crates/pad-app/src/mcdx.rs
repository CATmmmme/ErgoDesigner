//! `.mcdx`(Mathcad Prime) 가져오기와 '의존성 순서로 바꾸기' 명령(W8-5 P5-MC2, 규칙서 docs/mcdx-import.md §3.2·§6).
//! 파일은 열기 대화상자(`dialog_pick`, 확장자 mcdx)가 고른 경로만, 한 번만 받아 읽기만 한다. 읽기·변환은 `pad_file::mcdx::import`(MC1)이고,
//! 가져온 문서는 판 5단계부터 `pad_file::board::import` 를 한 번 더 거쳐 경로 없는 새 판(저장 안 함 표시)으로 열기 대기열에 쌓는다 — 실행 신뢰는 주지 않는다(저장해 경로가 생긴 뒤 승인 규칙을 따른다).
//! 바꾸기는 두 단계다: 미리보기(`mcdx_reorder_preview`, 문서를 바꾸지 않고 값이 달라지는 영역을 보고)와 적용(`mcdx_reorder_apply`, Batch 한 번 = 되돌리기 한 번).
//! 적용은 미리본 계획의 지문(`token`)이 지금 문서에서 다시 만든 것과 같을 때만 한다(미리본 뒤 문서가 바뀌거나 다른 문서면 거절).
//! `token` 은 열린 문서 id + 문서 내용·편집 op 의 지문이고 평가값(`time()` 등)에는 기대지 않는다.
use crate::{AppEnv, Docs, Resolved, doc_name_ok, each_region, lex_key, not_open, on_pool};
use pad_core::{RegionBody, convert::{Plan, plan_reorder}};
use pad_file::board::{self, ImportFrom};
use pad_file::mcdx::{self, Report};
use serde_json::{Value as Json, json};
use std::{fs, io::Read, path::Path, sync::Arc, sync::atomic::Ordering};

/// 파일 크기 상한(압축 상태) `[AI 제안]` — 풀린 크기 상한(항목 64 MiB·합계 256 MiB)은 `pad_file::mcdx` 가 따로 지킨다. 계산 값은 아니다.
pub const MAX_BYTES: u64 = 64 << 20;

/// 화면에 보일 영역 한 줄(수식 원문, 길면 자름). 수식이 아니면 영역 id 그대로.
const SHOWN_CHARS: usize = 60;

/// 열린 문서 `id` 에 묶은 계획 지문 — 다른 탭의 문서에는 같은 내용이어도 쓸 수 없다.
fn token_of(id: &str, plan: &Plan) -> String {
    format!("{id}:{}", plan.token())
}

fn report_json(r: &Report) -> Json {
    let items: Vec<Json> = r.items.iter().map(|l| json!({ "code": l.code, "region": l.region, "left": l.left, "top": l.top, "message": l.message })).collect();
    json!({ "regions": r.regions, "definitions": r.definitions, "redefinitions": r.redefinitions, "globals": r.globals, "items": items })
}

impl Docs {
    /// 대화상자(`dialog_pick`, 확장자 mcdx)가 고른 `.mcdx` 한 개를 가져와 새 문서로 열기 대기열에 쌓는다. 응답 `{id, report}`. 웹은 이어서 `doc-pending` 을 알려 대기열을 비운다.
    pub fn mcdx_import(&mut self, path: impl Into<Resolved>) -> Result<Json, String> {
        let path = path.into();
        if !doc_name_ok(Path::new(&path.text), "mcdx") {
            return Err(format!("{}: 절대 경로의 .mcdx 파일이 아닙니다", path.text));
        }
        if !self.open_ok.remove(&lex_key(&path.real)) {
            return Err(format!("{}: 열기 대화상자에서 고른 경로가 아니라 거절했습니다", path.text));
        }
        let fail = |e: std::io::Error| format!("{}: 읽지 못했습니다: {e}", path.text);
        let mut bytes = Vec::new();
        fs::File::open(&path.real).map_err(fail)?.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(fail)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(format!("{}: 파일이 너무 큽니다({} MB 넘음)", path.text, MAX_BYTES >> 20));
        }
        let mut imported = mcdx::import(&bytes).map_err(|e| format!("{}: {e}", path.text))?;
        if imported.doc.meta.title.is_empty() {
            imported.doc.meta.title = Path::new(&path.text).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        }
        // 판 5단계(보드 설계서 15.3): 가져온 문서는 늘 새 판으로 연다 — 같은 순수 함수가 CLI `import` 에도 쓰인다. 도면은 없고 구역은 풀 수 있으면 풀어 카드로, 아니면 묶음으로 든다.
        // 출처 경로는 파일 이름만 — 새 판은 아직 자리가 없어 CLI `import` 처럼 상대 경로로 적고(절대 경로를 판 파일에 박지 않는다), 이름이 비면 전체 글을 쓴다.
        let from = ImportFrom { path: Path::new(&path.text.replace('\\', "/")).file_name().map_or_else(|| path.text.replace('\\', "/"), |n| n.to_string_lossy().into_owned()), sha256: pad_file::assets::id_of(&bytes), at: crate::registry::utc_stamp(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())) };
        let (mut board_doc, board_report) = board::import(&imported.doc, &from);
        if board_doc.board.len() > pad_core::board::MAX_BOARD_BYTES {
            return Err(format!("{}: 가져온 판이 {} 바이트로 상한 {} 바이트를 넘어 열지 않았습니다", path.text, board_doc.board.len(), pad_core::board::MAX_BOARD_BYTES));
        }
        board_doc.meta.format_version = pad_file::BOARD_FORMAT_VERSION;
        let id = self.insert(board_doc, None, None, None, true, false, None)?;
        let note = format!("Mathcad 문서를 새 판으로 가져왔습니다(변환 보고서 {}건, 카드 {}장).", imported.report.items.len(), board_report.cards);
        let summary = self.summary(&id, vec![note])?;
        self.pending.push(json!({ "opened": summary }));
        let mut report = report_json(&imported.report);
        report["board"] = board_report.to_json();
        Ok(json!({ "id": id, "report": report }))
    }

    /// 지금 문서의 의존성 순서 계획(문서는 바꾸지 않는다). 평가는 계산 풀에서 한다.
    fn reorder_plan(&mut self, id: &str) -> Result<Plan, String> {
        self.cancel.store(false, Ordering::Relaxed);
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        open.check_unlocked()?;
        let allowed = open.trusted(&self.trust);
        let view = Arc::clone(&open.view);
        let env = AppEnv(allowed.then_some(self.selector.as_deref()).flatten(), Some(&*view), &self.cancel, allowed);
        on_pool(|| plan_reorder(open.engine.document(), &env, &self.units))?.map_err(|e| e.to_string())
    }

    fn plan_json(&self, id: &str, plan: &Plan) -> Result<Json, String> {
        let doc = self.document(id).ok_or_else(|| not_open(id))?;
        let mut text = std::collections::HashMap::new();
        each_region(&doc.sections, &mut |_, r| {
            let shown = match &r.body {
                RegionBody::Math { source } => source.chars().take(SHOWN_CHARS).collect(),
                _ => r.id.clone(),
            };
            text.insert(r.id.clone(), shown);
        });
        let shown = |region: &str| text.get(region).cloned().unwrap_or_else(|| region.to_owned());
        let changes: Vec<Json> = plan.changes.iter().map(|c| json!({ "region": c.region, "text": shown(&c.region), "before": c.before, "after": c.after })).collect();
        let forward: Vec<Json> = plan.forward.iter().map(|f| json!({ "region": f.region, "text": shown(&f.region), "name": f.name, "defined_in": f.defined_in })).collect();
        let kept: Vec<Json> = plan.kept.iter().map(|k| json!({ "section": k.section, "regions": k.regions.len(), "names": k.names })).collect();
        let uncomparable: Vec<Json> = plan.uncomparable.iter().map(|u| json!({ "region": u.region, "text": shown(&u.region), "reason": u.reason })).collect();
        Ok(json!({
            "token": token_of(id, plan), "empty": plan.op.is_none(), "moved": plan.moved.len(), "kept": kept, "forward": forward, "changes": changes,
            "uncomparable": uncomparable, "skipped": plan.skipped.len(),
        }))
    }

    /// 미리보기: 바꾸면 값(또는 오류)이 달라지는 영역·앞 정의 없이 뒤 정의를 쓰는 영역·단계 구간으로 남는 영역. 문서·저널·되돌리기 기록은 그대로다.
    pub fn mcdx_reorder_preview(&mut self, id: &str) -> Result<Json, String> {
        let plan = self.reorder_plan(id)?;
        self.plan_json(id, &plan)
    }

    /// 적용: `token` 이 지금 문서의 계획과 같을 때만 Batch 하나(되돌리기 한 번)로 바꾼다. 응답은 편집 응답에 `report`(미리보기와 같은 모양)를 더한 것.
    pub fn mcdx_reorder_apply(&mut self, id: &str, token: &str) -> Result<Json, String> {
        let plan = self.reorder_plan(id)?;
        if token_of(id, &plan) != token {
            return Err("미리본 뒤에 문서가 바뀌었습니다. 다시 미리보기를 하세요".into());
        }
        let op = plan.op.clone().ok_or("바꿀 것이 없습니다")?;
        let report = self.plan_json(id, &plan)?;
        let mut update = self.apply_edit(id, op, None)?;
        update["report"] = report;
        Ok(update)
    }
}
