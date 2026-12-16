//! 노드 편집기 프로젝트 탭(W5-11 P5-NF2, Q-NF 권장 ① `[AI 제안 2026-11-10, 사용자 "답변 없는 건 권장대로"]` — 같은 창의 '프로젝트' 탭).
//! `.mdproj` 는 셀렉터 노드 편집기의 프로젝트 파일 v1(형식 원본: OdysseySelector `docs/nodeflow/project_format.md`, `mdesign/nodeflow/project.py`)이고,
//! v2(NF4, W8-4)는 v1 에 문서 노드 `pad:doc` 한 종류를 더한 판이다(`docs/설계도.md` '.mdproj v2'). 읽기는 1·2 를 받고, 저장 판은 화면이 정한다(pad:doc 이 있으면 2, 아니면 1).
//! 화면(`web/nodeflow/`)이 내용을 들고 고치고, 이쪽은 ① 열 수 있는 파일인지 가리고(판·크기·겉모양) ② 모르는 노드·키·순서를 건드리지 않고 되써 주고(원자 저장)
//! ③ 계산을 묶인 셀렉터 엔진 보조의 `nodeflow` 도구로 보낸다. 문서(`.odpad`)와 달리 undo 스택·저널은 없다(화면 이력이 맡는다).
use crate::{Docs, Resolved, Shared, doc_name_ok, has_ext, is_doc_file, lex_key, not_open, real_path, registry::ProjectDocs, shown_text};
use pad_core::nodeflow::{DOC_KIND, evaluate_project_web_docs};
use serde_json::{Value as Json, json};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// 프로젝트 파일 크기 상한 `[사용자 2026-11-10]` — 기존 `.odpad` 열기에는 크기 상한이 없어 "같게" 맞출 값이 없다. 노드 수백 개도 수 MiB 안쪽이라 넉넉히 둔 값이고 계산 값은 아니다.
pub const MAX_BYTES: u64 = 16 << 20;
const FORMAT: &str = "odyssey-selector-project";
/// 옛 이름(셀렉터 note-0327): 읽기만 받고 저장은 늘 `FORMAT`.
const LEGACY_FORMAT: &str = "mdesign-project";
/// 읽는 `format_version` 의 가장 높은 판: 1 = project.py `SUPPORTED_VERSION`, 2 = 문서 노드 `pad:doc`(NF4). 이보다 높으면 더 새 판으로 거절.
const VERSION: i64 = 2;

/// 열려 있는 프로젝트 탭. 내용은 화면이 들고 있어 경로만 쥔다(저장 때 웹이 경로를 넘기지 않는다).
pub(crate) struct Project {
    /// 실제 경로(정규화) — 읽기·쓰기가 쓴다.
    pub(crate) path: PathBuf,
    /// 표시 경로: 사용자가 고른 글자 그대로. 탭 경로와 창 틀 상태가 쓴다.
    pub(crate) shown: String,
    /// 파일이 UTF-8 BOM 으로 시작했는가 — 화면에는 BOM 을 뗀 글을 주고, 저장할 때 원래대로 붙인다(손대지 않은 바이트 보존) [사용자 2026-11-10].
    pub(crate) bom: bool,
}

/// 파일 글자 → (읽은 JSON, 알림). 열 수 없으면 한국어 이유. 겉모양(형식 이름·판·`graph` 모양)만 보고 노드 종류는 보지 않는다 —
/// 모르는 노드·키는 화면이 점선 카드로 들고 있다가 그대로 되쓴다. BOM 은 호출한 쪽이 뗀 글을 받는다(화면의 JSON.parse 도 BOM 을 거절한다).
pub(crate) fn check(text: &str) -> Result<(Json, Vec<String>), String> {
    if text.len() as u64 > MAX_BYTES {
        return Err(format!("프로젝트 파일이 너무 큽니다(상한 {} MiB)", MAX_BYTES >> 20));
    }
    let root: Json = serde_json::from_str(text).map_err(|e| format!("JSON 으로 읽을 수 없는 파일입니다: {e}"))?;
    let not_project = "Odyssey Selector 프로젝트 파일이 아닙니다.";
    let top = root.as_object().ok_or(not_project)?;
    let legacy = match top.get("format").and_then(Json::as_str) {
        Some(FORMAT) => false,
        Some(LEGACY_FORMAT) => true,
        _ => return Err(not_project.into()),
    };
    match top.get("format_version").and_then(Json::as_i64) {
        Some(v) if v > VERSION => return Err(format!("이 파일은 더 새 판({v})으로 저장되었습니다. 앱을 업데이트하세요.")),
        Some(v) if v < 1 => return Err("format_version 이 올바르지 않습니다.".into()),
        Some(_) => {}
        None => return Err("format_version 이 올바르지 않습니다.".into()),
    }
    let graph = top.get("graph").and_then(Json::as_object).ok_or("graph 가 없습니다.")?;
    let list = |key: &str| match graph.get(key) {
        None | Some(Json::Null) => Ok(&[][..]),
        Some(Json::Array(a)) => Ok(a.as_slice()),
        Some(_) => Err(format!("graph.{key} 가 목록이 아닙니다.")),
    };
    let named = |n: &Json| n.get("id").and_then(Json::as_str).is_some_and(|id| !id.is_empty());
    if !list("nodes")?.iter().all(named) {
        return Err("노드 id 가 비어 있습니다.".into());
    }
    list("links")?;
    let notes = legacy.then(|| format!("옛 형식 이름({LEGACY_FORMAT})의 파일입니다 — 저장하면 새 이름({FORMAT})으로 바뀝니다.")).into_iter().collect();
    Ok((root, notes))
}

/// 화면이 보낸 글 → 파일에 쓸 글: `check` 를 다시 거치고(깨진 글·옛 판을 쓰지 않는다), 끝 개행 하나로 쓴다(project_format.md 2절).
/// 새 형식 이름의 글은 화면이 이미 정본 모양(2칸 들여쓰기·키 순서·숫자 원문)으로 만든 것이라 그대로 쓴다 — serde 로 다시 쓰면 `1e5` 가 `1e+5` 로 바뀐다.
/// 옛 형식 이름의 글만 serde 로 새 이름을 붙여 다시 쓴다.
fn canonical(text: &str, bom: bool) -> Result<String, String> {
    let (mut root, _) = check(text)?;
    let mut out = if bom { String::from('\u{feff}') } else { String::new() };
    if root["format"] == FORMAT {
        out.push_str(text.trim_end());
    } else {
        root["format"] = json!(FORMAT);
        out.push_str(&serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?);
    }
    out.push('\n');
    if out.len() as u64 > MAX_BYTES {
        return Err(format!("프로젝트 파일이 너무 큽니다(상한 {} MiB)", MAX_BYTES >> 20));
    }
    Ok(out)
}

/// 일반 파일 하나를 상한까지만 읽는다(상한 +1 바이트에서 멈춰 거대한 파일을 통째로 올리지 않는다).
fn read_capped(path: &Path) -> Result<String, String> {
    let failed = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let file = fs::File::open(path).map_err(|e| failed(&e))?;
    if !file.metadata().map_err(|e| failed(&e))?.is_file() {
        return Err(failed(&"일반 파일이 아닙니다"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes).map_err(|e| failed(&e))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(failed(&format!("프로젝트 파일이 너무 큽니다(상한 {} MiB)", MAX_BYTES >> 20)));
    }
    String::from_utf8(bytes).map_err(|_| failed(&"UTF-8 글이 아닙니다"))
}

/// 끌어 놓은 경로 중 이 앱이 여는 파일(`.odpad`·`.odboard`·`.mdproj`)만, 받은 순서대로.
pub fn dropped_docs(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths.iter().filter(|p| is_doc_file(p) || has_ext(p, "mdproj")).cloned().collect()
}

impl Docs {
    /// 웹뷰 요청의 프로젝트 열기: 열기 대화상자·Rust 쪽 길로 받은 경로나 지난번 탭 목록의 경로만(`.odpad` 열기와 같은 범위 규칙).
    /// 응답 `{kind:"project", id, path, title, text, trusted, warnings}`. 이미 열려 있으면 `text` 없이 `already: true` 로 그 탭을 가리킨다.
    pub fn project_open(&mut self, path: impl Into<Resolved>) -> Result<Json, String> {
        let path = path.into();
        let p = Path::new(&path.text);
        if self.refuse_odpad {
            return Err(format!("{}: {}", path.text, crate::MDPROJ_REFUSED)); // 5단계: 노드 편집기 화면이 없다 — 파일은 건드리지 않는다
        }
        if !doc_name_ok(p, "mdproj") {
            return Err(format!("{}: 절대 경로의 .mdproj 파일이 아닙니다", path.text));
        }
        let shown = shown_text(p);
        if !self.open_known(&shown, &path.real)? {
            return Err(format!("{}: 열기 대화상자나 지난번 탭 목록에서 온 경로가 아니라 거절했습니다", path.text));
        }
        self.project_open_real(&path.real, &shown)
    }

    /// Rust 쪽 길(끌어 놓기·두 번째 실행)로 받은 `.mdproj` 를 열기 결과 항목으로 만든다: `{"project": 요약}` 또는 `{"error": 글}`.
    /// 웹뷰를 거치지 않은 믿을 수 있는 입력이라 열기 인정에 넣는다(`open_item` 과 같다).
    pub(crate) fn project_item(&mut self, path: &Path) -> Json {
        if self.refuse_odpad {
            return json!({ "error": format!("{}: {}", path.display(), crate::MDPROJ_REFUSED) });
        }
        if !doc_name_ok(path, "mdproj") {
            return json!({ "error": format!("{}: 절대 경로의 .mdproj 파일이 아닙니다", path.display()) });
        }
        let shown = shown_text(path);
        let real = real_path(path);
        self.open_ok.insert(lex_key(&real));
        self.picked.insert(shown.clone(), real.to_string_lossy().into_owned());
        match self.project_open_real(&real, &shown) {
            Ok(project) => json!({ "project": project }),
            Err(e) => json!({ "error": e }),
        }
    }

    /// 창에 끌어 놓은 파일들을 열기 대기열에 쌓는다(`.odpad`·`.mdproj` 만). 쌓은 것이 있으면 true.
    pub fn queue_dropped(&mut self, paths: &[PathBuf]) -> bool {
        let docs = dropped_docs(paths);
        for path in &docs {
            self.queue_open(path);
        }
        !docs.is_empty()
    }

    fn project_open_real(&mut self, real: &Path, shown: &str) -> Result<Json, String> {
        let key = lex_key(real);
        if let Some(id) = self.projects.iter().find(|(_, p)| lex_key(&p.path) == key).map(|(id, _)| id.clone()) {
            let mut same = self.project_summary(&id)?;
            same["already"] = json!(true);
            return Ok(same);
        }
        let text = read_capped(real)?;
        let body = text.strip_prefix('\u{feff}');
        let (_, warnings) = check(body.unwrap_or(&text)).map_err(|e| format!("{}: {e}", real.display()))?;
        self.next += 1;
        let id = format!("p{}", self.next);
        self.projects.insert(id.clone(), Project { path: real.to_path_buf(), shown: shown.to_owned(), bom: body.is_some() });
        let mut open = self.project_summary(&id)?;
        open["text"] = json!(body.unwrap_or(&text));
        open["warnings"] = json!(warnings);
        Ok(open)
    }

    /// 프로젝트 탭 요약 `{kind:"project", id, path, title, trusted}` — 신뢰는 열려 있는 문서와 같은 목록(`doc_trust` 가 갱신)으로 매번 다시 묻는다.
    pub fn project_summary(&self, id: &str) -> Result<Json, String> {
        let p = self.projects.get(id).ok_or_else(|| not_open(id))?;
        let title = p.path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        Ok(json!({ "kind": "project", "id": id, "path": p.shown, "title": title, "trusted": self.trust.contains(&p.path) }))
    }

    /// 화면이 보낸 글을 이 탭의 파일에 원자 저장한다(경로는 열 때 정한 것뿐). 글이 `check` 를 못 넘으면 파일은 그대로다.
    pub fn project_save(&mut self, id: &str, text: &str) -> Result<Json, String> {
        let p = self.projects.get(id).ok_or_else(|| not_open(id))?;
        let out = canonical(text, p.bom)?;
        let was_trusted = self.trust.doc_trusted(&p.path); // 승인된 프로젝트 파일을 앱이 저장하면 새 내용을 이어서 승인한 것으로 한다(신뢰는 내용에 묶여 있다, B3)
        pad_file::write_atomic(&p.path, out.as_bytes()).map_err(|e| format!("{}: {e}", p.path.display()))?;
        if was_trusted {
            let path = p.path.clone();
            self.trust.rehash(&path)?;
        }
        self.project_summary(id)
    }

    pub fn project_close(&mut self, id: &str) -> Result<(), String> {
        self.projects.remove(id).map(drop).ok_or_else(|| not_open(id))
    }

    /// 문서 노드(`pad:doc`)를 읽을 호스트: 이 프로젝트 파일 폴더 기준, 신뢰하지 않은 위치면 읽지 않는다.
    fn project_docs(&self, id: &str) -> Result<ProjectDocs, String> {
        let p = self.projects.get(id).ok_or_else(|| not_open(id))?;
        Ok(ProjectDocs::new(p.path.clone(), self.trust.contains(&p.path), self.units.clone(), self.cancel_handle()))
    }

    /// 열린 프로젝트 탭의 신뢰 여부(시험·진단).
    #[doc(hidden)]
    pub fn project_trusted(&self, id: &str) -> Result<bool, String> {
        Ok(self.project_summary(id)?["trusted"] == true)
    }
}

/// 노드 계산(M8-S4·S8): 파이썬 엔진 없이 Rust(`pad_core::nodeflow`)가 직접 계산한다 — 내장 노드(숫자·더하기·곱하기·결과 표시·단위 변환)와 문서 노드(`pad:doc`)는 값을 내고,
/// 선정기(`tool:`/`sel:`) 노드는 도구를 부르지 않고 '웹 미지원' 으로 빼 하류를 비운다(옛 엔진 `nodeflow` 도구가 하던 답과 같은 응답 `{ok, nodes, unsupported, warnings, app_version}`).
/// 문서 노드(`pad:doc`)는 프로젝트 폴더 아래 `.odpad` 를 include 와 같은 검사로 읽고 신뢰한 위치에서만 읽는다(읽은 문서의 프로그램·셀렉터·해석 영역은 신뢰와 무관하게 돌리지 않는다).
/// 코드를 돌리지 않으므로 신뢰·엔진 유무와 무관하게 늘 계산한다. 열려 있지 않은 탭이면 거절한다.
pub fn project_calc(shared: &Shared, id: &str, project: &str) -> Result<String, String> {
    let mut docs = shared.lock().map_err(|_| "문서 상태 잠금 실패".to_string())?.project_docs(id)?;
    if project.len() as u64 > MAX_BYTES {
        return Err(format!("프로젝트가 너무 큽니다(상한 {} MiB)", MAX_BYTES >> 20));
    }
    if project.contains(DOC_KIND) {
        docs.cancel.store(false, std::sync::atomic::Ordering::Relaxed);
    }
    Ok(evaluate_project_web_docs(project, &mut docs).to_string())
}
