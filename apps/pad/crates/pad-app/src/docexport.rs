//! 문서 내보내기 명령(W7-8 EX2 잇기): 열린 문서 → docx·LaTeX·Markdown·HTML 파일 하나, 또는 저장된 문서 + 자산 묶음 `.odpadz`(보드는 `.odboardz`, 보드 설계서 6절)(변환은 `pad_file::export`, 출력 내용은 거기서 정한다).
//! 경로는 저장 대화상자(`dialog_pick`, saving)가 고른 것만 한 번 받는다 — 덮어쓰기 확인은 그 대화상자가 했다. 문서는 바뀌지 않는다.
//! 결과 글은 화면과 같은 글(`Shown::result` 의 `text`)이라, 계산하지 않은 편집이 있으면 xlsx 내보내기처럼 거절한다.
use crate::{Docs, Extras, Open, Resolved, Shown, doc_name_ok, each_region, has_ext, lex_key, not_open};
use pad_core::RegionBody;
use pad_file::{assets, export};
use serde_json::{Value as Json, json};
use std::path::Path;

type Convert = fn(&export::Input) -> Result<export::Export, String>;

/// 형식 이름 → 변환. 모르는 형식은 None.
fn convert(format: &str) -> Option<Convert> {
    match format {
        "docx" => Some(export::to_docx),
        "tex" => Some(|i| Ok(export::to_latex(i))),
        "md" => Some(|i| Ok(export::to_markdown(i))),
        "html" => Some(|i| Ok(export::to_html(i))),
        _ => None,
    }
}

impl Docs {
    /// 그림 링크 폴더 이름 = 문서 파일 이름(확장자 뺀), 저장 안 한 문서는 제목.
    fn export_title(open: &Open) -> String {
        let stem = open.path.as_deref().and_then(Path::file_stem).map(|s| s.to_string_lossy().into_owned());
        stem.unwrap_or_else(|| open.engine.document().meta.title.clone())
    }

    /// 열린 문서를 `to` 로 바꾼다 — 결과 글은 화면과 같은 글(`Shown::result` 의 `text`). 계산 안 된 편집 거절은 부르는 쪽이 한다.
    fn convert_open(&self, open: &Open, to: Convert, extras: &Extras) -> Result<export::Export, String> {
        self.with_input(open, extras, to)
    }

    /// 내보내기 입력(`export::Input`)을 만들어 `f` 에 건넨다. 내보내기와 인쇄(`board_print_items`)가 같은 입력을 쓴다.
    fn with_input<T>(&self, open: &Open, extras: &Extras, f: impl FnOnce(&export::Input) -> T) -> T {
        let allowed = open.trusted(&self.trust);
        let shown = Shown::of(&open.engine, &self.units);
        let result = |region: &str| shown.results.get(region).and_then(|e| shown.result(region, e)["text"].as_str().map(str::to_owned));
        let tools = if allowed { self.selector.as_ref().map(|e| e.tool_list()).unwrap_or_default() } else { Vec::new() };
        // 호환 절·후보 목록은 재계산이 만들지 않으므로(R0741 결함 찾기 7·8) 내보낼 때 싣는다 — 잠금 밖에서 미리 구한 `extras` 를 끼울 뿐 엔진을 부르지 않는다(신뢰한 문서만 물었다).
        let regions: std::collections::HashMap<String, String> = {
            let mut m = std::collections::HashMap::new();
            each_region(&open.engine.document().sections, &mut |_, r| {
                if let RegionBody::Selector(spec) = &r.body {
                    m.insert(r.id.clone(), spec.tool_id.clone());
                }
            });
            m
        };
        let board = !open.engine.document().board.is_empty();
        let selector = |region: &str| {
            let e = shown.results.get(region)?;
            // 계산이 오류로 끝난 영역: 판 문서는 화면처럼 오류 글을 옮긴다(결함 찾기 2회차 4). 판이 아닌 문서는 예전처럼 '결과 없음' 이다.
            if board && let pad_core::Value::Error { code, msg, .. } = &e.value {
                return Some(export::error_out(if code == "cancelled" { "중지됨" } else { msg.as_str() }));
            }
            let mut out = export::selector_report(&e.value)?;
            if let (Some(tool), Some(input)) = (regions.get(region), shown.results.get(region).and_then(|e| e.scene_inputs.as_deref())) {
                extras.apply(&mut out.report, tool, input);
            }
            extras.mark(&mut out.report);
            Some(out)
        };
        let title = Self::export_title(open);
        // 보드 파일은 읽는 순서(카드 제목 = 제목 줄)로 늘어놓은 사본을 내보낸다 — 선 끊김·위치는 싣지 않는다(보드 설계서 6절). 보드 아닌 문서는 복사 없이 그대로.
        let doc = open.engine.document();
        let ordered = (!doc.board.is_empty()).then(|| pad_file::board::reading_order(doc));
        f(&export::Input { doc: ordered.as_ref().unwrap_or(doc), result: &result, selector: &selector, tools: &tools, title: &title })
    }

    /// 판 파일의 인쇄(PDF)용 영역 항목: 선정기 영역과 거른 표 카드의 영역을 **내보내기와 같은 항목**(보일 줄·열·★·'본 줄(n줄 중 m줄)'·부품 표·쓴 줄 이름)으로 돌려준다.
    /// 인쇄 화면(`print.js`)은 이것을 그대로 그린다 — 거르기를 JS 에서 다시 셈하지 않는다(결함 찾기 1회차 2, "화면에 보인 것 = 내보낸 것"). 판이 아니면 빈 목록.
    pub(crate) fn board_print_items(&self, id: &str, extras: &Extras) -> Vec<(String, Json)> {
        let Some(open) = self.open.get(id).filter(|o| !o.engine.document().board.is_empty()) else { return Vec::new() };
        let mut kinds = std::collections::HashMap::new();
        each_region(&open.engine.document().sections, &mut |_, r| {
            kinds.insert(r.id.clone(), match r.body {
                RegionBody::Selector(_) => "selector",
                RegionBody::Table(_) => "table",
                _ => "other",
            });
        });
        self.with_input(open, extras, |input| {
            export::region_items(input)
                .into_iter()
                .filter(|(rid, items)| match kinds.get(rid) {
                    Some(&"selector") => true, // 선정기: 늘
                    // 표 카드: 거르지 않은 표(항목 하나 = 표 전체)는 지금 그리기 그대로, 거른 때만
                    Some(&"table") => !(items.len() == 1 && matches!(items[0], export::Item::Table(_))),
                    _ => false,
                })
                .map(|(rid, items)| (rid, export::items_json(&items)))
                .collect()
        })
    }

    /// 문서를 `format`(docx·tex·md·html·odpadz·odboardz)으로 `path` 에 쓴다. odpadz 는 디스크에 저장된 문서 파일 + 가리키는 자산을 묶는다(저장 안 한 문서·저장 안 한 변경·바깥에서 바뀐 파일은 거절). 응답 `{path, format, bytes, skipped: [{region, kind}]}`(못 옮긴 영역).
    /// 호환 절·후보 목록은 싣지 않는다(엔진을 부르지 않는다) — 싣는 내보내기는 `extras_plan`(잠금 안) → `ExtrasPlan::run`(**잠금 밖**) → [`Docs::export_doc_with`](잠금 안) 3단계로 한다(R0741 2회차 2).
    pub fn export_doc(&mut self, id: &str, format: &str, path: impl Into<Resolved>) -> Result<Json, String> {
        self.export_doc_with(id, format, path, &Extras::default())
    }

    /// [`Docs::export_doc`] 에 잠금 밖에서 미리 구한 호환 절·후보 목록(`extras`)을 끼운다. 엔진을 부르지 않는다.
    pub fn export_doc_with(&mut self, id: &str, format: &str, path: impl Into<Resolved>, extras: &Extras) -> Result<Json, String> {
        let path = path.into();
        let to = if matches!(format, "odpadz" | "odboardz") { None } else { Some(convert(format).ok_or_else(|| format!("모르는 내보내기 형식입니다: {format}"))?) };
        if !doc_name_ok(Path::new(&path.text), format) {
            return Err(format!("{}: 절대 경로의 .{format} 파일이 아닙니다", path.text));
        }
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        // 묶음은 문서 종류와 짝이 맞아야 한다 — 보드는 odboardz, 옛 계산서는 odpadz(CLI 와 같은 규칙).
        match (format, open.engine.document().board.is_empty()) {
            ("odpadz", false) => return Err("보드 파일(.odboard)의 묶음은 .odboardz 입니다".into()),
            ("odboardz", true) => return Err("묶음(.odboardz)은 보드 파일(.odboard)만 만듭니다 — 옛 계산서는 .odpadz".into()),
            _ => {}
        }
        let done = match to {
            Some(to) => {
                if open.engine.stale() {
                    return Err("계산하지 않은 편집이 있습니다 — 먼저 계산(F9)한 뒤 내보내세요".into());
                }
                self.convert_open(open, to, extras)?
            }
            // 묶음은 디스크의 문서 파일을 그대로 담는다 — 저장 안 한 변경이 있으면 화면과 묶음 내용이 달라지므로 먼저 저장하라고 거절한다.
            None => {
                let src = open.path.as_deref().ok_or_else(|| format!("묶음(.{format})을 만들려면 먼저 문서를 저장해야 합니다"))?;
                if open.dirty() {
                    return Err(format!("저장하지 않은 변경이 있습니다 — 먼저 저장한 뒤 묶음(.{format})으로 내보내세요"));
                }
                // 열거나 저장한 뒤 다른 프로그램이 디스크 파일을 바꿨으면 화면과 다른 판을 묶는다 — 저장과 같은 지문 확인.
                open.check_disk(src, &src.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()))?;
                export::Export { bytes: export::to_odpadz(src)?, skipped: Vec::new() }
            }
        };
        // 링크가 문서(.odpad 등)를 가리키면 표시 확장자는 맞아도 실제 쓰기는 문서를 덮는다 — 쓰는 경로(정규화 뒤)의 확장자도 형식과 같아야 한다.
        if !has_ext(&path.real, format) {
            return Err(format!("{}: 실제 쓰기 경로({})가 .{format} 파일이 아니라 거절했습니다(링크가 다른 파일을 가리킴)", path.text, path.real.display()));
        }
        if !self.save_ok.remove(&lex_key(&path.real)) {
            return Err(format!("{}: 저장 대화상자에서 고른 경로가 아니라 거절했습니다", path.text));
        }
        pad_file::write_atomic(&path.real, &done.bytes).map_err(|e| format!("{}: {e}", path.text))?;
        let skipped: Vec<Json> = done.skipped.iter().map(|s| json!({ "region": s.region, "kind": s.kind })).collect();
        let mut out = json!({ "path": path.text, "format": format, "bytes": done.bytes.len(), "skipped": skipped });
        // html·md 는 그림을 `<원본 이름>.assets/<id>` 로 상대 참조한다 — 쓰인 그림을 내보낸 파일 옆 같은 상대 경로로 옮긴다.
        if let (true, Some(src)) = (matches!(format, "html" | "md"), open.path.as_deref()) {
            let failed = assets::copy_assets(src, &path.real, open.engine.document());
            if failed > 0 {
                out["notice"] = json!(assets::copy_notice(failed));
            }
        }
        Ok(out)
    }
}
