//! 패드 화면이 부르는 명령 전부(`plugin:pad|<명령>`). 문서 상태·편집·저장·인쇄·팩·내 선정기·표 라이브러리·서식·대표색의 Rust 쪽 연결이다 —
//! 논리는 `pad_app`(창 없이 시험) 에 있고 여기는 Tauri 명령 겉(상태 꺼내기·대화상자·창 열기)만 둔다. 하나뿐인 것(트레이·끝내기·단일 실행)은 단독판 실행 파일 몫이라 여기 없다.
//! 대화상자는 웹뷰가 아니라 여기서 열고, 고른 경로만 `Docs` 가 인정 경로로 받는다(웹뷰에 dialog·fs 권한이 없다).
//! `Window` 는 부른 웹뷰가 속한 창이다 — 단독판에서는 주 창, ErgoDesigner 에서는 탭 웹뷰가 담긴 껍데기 창(대화상자 부모·`doc-trust-changed` 알림용).
use crate::{LaunchArgs, Options, books::Books, print};
use pad_app::{BatchImport, CancelFlag, Docs, Extras, ExtrasPlan, IncludeStep, PackHost, PrintWaits, Resolved, Shared, calcfile::{self, CalcStore}, mysel::MySel, scenes::SceneReader, with_scene_images};
use pad_sel::pack::BatchConsent;
use serde_json::{Value, json};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State, Window};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath, MessageDialogButtons, MessageDialogKind};

/// 대화상자의 부모 창(`set_parent`)
fn with_parent(dialog: FileDialogBuilder<tauri::Wry>, window: &Window) -> FileDialogBuilder<tauri::Wry> {
    dialog.set_parent(window)
}

/// 대화상자가 고른 파일 → 경로
fn to_path(f: FilePath) -> Result<PathBuf, String> {
    f.into_path().map_err(|e| e.to_string())
}

/// 확인창 한 번(경고 모양, 단추 둘). 취소는 `false`.
async fn confirm(window: &Window, title: &str, text: String, ok: &str) -> Result<bool, String> {
    Ok(window.dialog().message(text).title(title).kind(MessageDialogKind::Warning).buttons(MessageDialogButtons::OkCancelCustom(ok.to_string(), "취소".into())).blocking_show())
}

pub fn with_docs<T>(state: &Shared, f: impl FnOnce(&mut Docs) -> Result<T, String>) -> Result<T, String> {
    let mut docs = state.lock().map_err(|_| "문서 상태 잠금 실패".to_string())?;
    f(&mut docs)
}

/// 인쇄·내보내기가 싣는 후보 목록: 일감 복사(잠금 안) → 엔진에 묻기(**잠금 밖** — 영역마다 엔진을 부르므로 잠금을 쥔 채면 그동안 화면의 모든 명령이 선다).
/// 돌려받은 `Extras` 는 `print_snapshot_with`·`export_doc_with`(잠금 안, 엔진을 부르지 않는다)에 넘긴다.
pub fn extras_for(state: &Shared, id: &str) -> Result<Extras, String> {
    let plan = with_docs(state, |d| d.extras_plan(id))?;
    Ok(plan.map(ExtrasPlan::run).unwrap_or_default())
}

/// 열기·저장 대화상자는 웹뷰가 아니라 여기서 연다: 고른 경로만 `Docs` 가 인정 경로로 받아(경로 범위), 이후 doc_open·doc_save_as·doc_print_pdf 가 그 경로만 받는다.
pub fn approve(state: &Shared, file: Option<FilePath>, ext: &str, saving: bool) -> Result<Option<String>, String> {
    let picked = file.map(|f| to_path(f)).transpose()?;
    with_docs(state, |d| d.approve_picked(picked, ext, saving))
}

/// 판 열기 대화상자(`.odboard` 만 — 옛 `.odpad`·`.mdproj` 는 5단계부터 열지 않아 목록에 없다). 취소는 null. 응답은 경로 글.
#[tauri::command]
pub async fn dialog_open_doc(window: Window, state: State<'_, Shared>) -> Result<Option<String>, String> {
    let file = with_parent(window.dialog().file(), &window).add_filter("ErgoPad 판", &["odboard"]).blocking_pick_file();
    let picked = file.map(to_path).transpose()?;
    with_docs(&state, |d| d.approve_picked_any(picked, &["odboard"], false))
}

/// 문서 저장 대화상자(새 문서의 첫 저장·다른 이름 저장). 호스트가 `Options::save_dir` 를 주면(한 볼트 `<볼트>/패드`, R0739) 그 폴더에서 연다. 취소는 null.
#[tauri::command]
pub async fn dialog_save_doc(window: Window, state: State<'_, Shared>, options: State<'_, crate::Options>, board: Option<bool>) -> Result<Option<String>, String> {
    // 판(`board`)은 `.odboard` 하나만 받고 확장자가 없으면 그것을 덧붙인다(보드 설계서 7.1 1단계 '새 판').
    let exts: &[&str] = if board == Some(true) { &["odboard"] } else { &["odpad", "odboard"] };
    let mut dialog = with_parent(window.dialog().file(), &window).add_filter(if board == Some(true) { "ErgoPad 보드" } else { "ErgoPad 문서·보드" }, exts);
    if let Some(dir) = (options.save_dir)(window.app_handle()).filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    let file = dialog.blocking_save_file();
    let picked = file.map(to_path).transpose()?;
    with_docs(&state, |d| d.approve_picked_any(picked, exts, true)) // 고른 이름이 목록에 없으면 첫 확장자(문서 `.odpad`·판 `.odboard`)를 덧붙인다
}

/// PDF 저장 대화상자: 기본 위치·이름은 문서 경로의 .pdf. 취소는 null.
#[tauri::command]
pub async fn dialog_save_pdf(window: Window, state: State<'_, Shared>, id: String) -> Result<Option<String>, String> {
    let default = with_docs(&state, |d| Ok(d.pdf_default(&id)))?;
    let mut dialog = with_parent(window.dialog().file(), &window).add_filter("PDF", &["pdf"]);
    if let Some(path) = default {
        if let Some(dir) = path.parent() {
            dialog = dialog.set_directory(dir);
        }
        if let Some(name) = path.file_name() {
            dialog = dialog.set_file_name(name.to_string_lossy());
        }
    }
    approve(&state, dialog.blocking_save_file(), "pdf", true)
}

/// 확장자 목록을 받는 열기·저장 대화상자(P2-C1, 그림·표 가져오기 등). 경로 범위 규칙은 위 둘과 같다 — 고른 경로만 인정 경로가 된다. 취소는 null.
#[tauri::command]
pub async fn dialog_pick(window: Window, state: State<'_, Shared>, filter: String, exts: Vec<String>, saving: bool) -> Result<Option<String>, String> {
    if exts.is_empty() || exts.iter().any(|e| e.is_empty() || !e.chars().all(|c| c.is_ascii_alphanumeric())) {
        return Err("확장자 목록은 점 없는 영숫자 이름이어야 합니다".into());
    }
    let list: Vec<&str> = exts.iter().map(String::as_str).collect();
    let dialog = with_parent(window.dialog().file(), &window).add_filter(filter, &list);
    let file = if saving { dialog.blocking_save_file() } else { dialog.blocking_pick_file() };
    let picked = file.map(to_path).transpose()?;
    with_docs(&state, |d| d.approve_picked_any(picked, &list, saving))
}

#[tauri::command(async)]
pub fn doc_open(state: State<Shared>, path: String) -> Result<Value, String> {
    let path = Resolved::from(&path); // 경로 풀기는 잠금 밖에서(닿지 않는 네트워크 경로가 다른 명령을 막지 않게)
    with_docs(&state, |d| d.open_from_web(path))
}

/// 노드 편집기 프로젝트(.mdproj v1) 열기: 열기 대화상자·끌어 놓기·지난번 탭 목록의 경로만. 응답은 `{kind:"project", id, path, title, text, trusted, warnings}`.
#[tauri::command(async)]
pub fn project_open(state: State<Shared>, path: String) -> Result<Value, String> {
    let path = Resolved::from(&path);
    with_docs(&state, |d| d.project_open(path))
}

/// 프로젝트 저장: 화면이 보낸 글을 그 탭의 파일에 원자 저장한다(경로는 받지 않는다).
#[tauri::command(async)]
pub fn project_save(state: State<Shared>, id: String, text: String) -> Result<Value, String> {
    with_docs(&state, |d| d.project_save(&id, &text))
}

#[tauri::command]
pub fn project_close(state: State<Shared>, id: String) -> Result<(), String> {
    with_docs(&state, |d| d.project_close(&id))
}

/// 프로젝트 계산: 내장 노드만 있으면 Rust, 그 밖은 엔진 보조의 `nodeflow` 도구. 엔진 호출은 문서 잠금 밖에서 돈다.
#[tauri::command(async)]
pub fn project_calc(state: State<Shared>, id: String, project: String) -> Result<String, String> {
    pad_app::project_calc(&state, &id, &project)
}

/// 새 문서. `board` 가 참이면 새 판(보드 설계서 7.1 1단계 — 카드 없는 보드, 화면이 바로 `.odboard` 저장 자리를 묻는다).
#[tauri::command]
pub fn doc_new(state: State<Shared>, board: Option<bool>) -> Result<Value, String> {
    with_docs(&state, |d| if board == Some(true) { d.new_board() } else { d.new_doc() })
}

/// 열린 판의 파일이 바깥에서 바뀌었으면 저장 안 한 편집이 없을 때만 다시 읽는다(보드 설계서 4.3·7.2). 답은 `Docs::board_check`.
#[tauri::command(async)]
pub fn doc_board_check(state: State<Shared>, id: String) -> Result<Value, String> {
    with_docs(&state, |d| d.board_check(&id))
}

/// 편집 하나(op JSON). 바뀐 영역·결과·undo/redo 가능 여부를 돌려준다. 저널에 못 남기면 오류.
#[tauri::command(async)]
pub fn doc_apply(state: State<Shared>, id: String, op: Value) -> Result<Value, String> {
    with_docs(&state, |d| d.apply(&id, &op))
}

/// 계산 제어 상태: 자동 계산 여부·낡음·휘발 영역·시스템 변수 화면.
#[tauri::command(async)]
pub fn calc_state(state: State<Shared>, id: String) -> Result<Value, String> {
    with_docs(&state, |d| d.calc_state(&id))
}

/// 계산 옵션 '자동 계산' 켜기·끄기.
#[tauri::command(async)]
pub fn calc_set_auto(state: State<Shared>, id: String, auto: bool) -> Result<Value, String> {
    with_docs(&state, |d| d.calc_set_auto(&id, auto))
}

/// 지금 계산(F9, `full` 거짓) 또는 전체 다시 계산(F5, `full` 참).
#[tauri::command(async)]
pub fn calc_now(state: State<Shared>, id: String, full: bool) -> Result<Value, String> {
    with_docs(&state, |d| d.calc_now(&id, full))
}

/// 값 고정(Capture Values): 영역의 현재 결과를 숫자 리터럴로 바꾼다(되돌리기 = 고정 풀기).
#[tauri::command(async)]
pub fn calc_capture(state: State<Shared>, id: String, region: String) -> Result<Value, String> {
    with_docs(&state, |d| d.calc_capture(&id, &region))
}

/// 파일 함수(readcsv·writecsv 등) 새로고침: 식이 가리키는 파일을 다시 읽고, 쓰기 승인을 받은 쓸 것을 한 번씩 쓴다(W7-6).
#[tauri::command(async)]
pub fn files_sync(state: State<Shared>, id: String) -> Result<Value, String> {
    with_docs(&state, |d| d.files_sync(&id))
}

/// 파일 쓰기 승인(W7-6): 식 `path`(문서 폴더 기준 상대 경로) 쓰기의 대상 폴더·이름을 미리 채운 저장 대화상자를 띄워 고른 경로를 승인으로 넘긴다.
/// 다른 파일을 고르면 오류, 취소는 null. 화면 단추는 아직 없다(명령만).
#[tauri::command]
pub async fn files_approve_write(window: Window, state: State<'_, Shared>, id: String, path: String) -> Result<Option<String>, String> {
    let (target, _) = with_docs(&state, |d| d.write_target_of(&id, &path))?;
    let ext = target.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let mut dialog = with_parent(window.dialog().file(), &window).add_filter("쓸 파일", &[ext.as_str()]);
    if let Some(dir) = target.parent() {
        dialog = dialog.set_directory(dir);
    }
    if let Some(name) = target.file_name() {
        dialog = dialog.set_file_name(name.to_string_lossy());
    }
    let picked = dialog.blocking_save_file().map(to_path).transpose()?;
    with_docs(&state, |d| d.approve_write(&id, &path, picked))
}

/// csv 를 표로 열기(W7-6): 문서 폴더 아래 csv 한 개로 새 표 영역을 넣는다. 화면은 영역 넣기 메뉴 'csv 를 표로…'(`xlsxview.js`).
#[tauri::command(async)]
pub fn csv_to_table(state: State<Shared>, id: String, path: String, after: Option<String>, card: Option<Value>) -> Result<Value, String> {
    with_docs(&state, |d| d.csv_to_table_at(&id, &path, after.as_deref(), card_at(card.as_ref())))
}

/// 판 점 `{x, y}`(보드 설계서 15.3): csv·xlsx 가져오기가 판에서는 이 자리에 표 카드로 들어간다. 안 주거나 꼴이 틀리면 맨 아래 카드 밑.
fn card_at(card: Option<&Value>) -> Option<(i64, i64)> {
    let c = card?;
    Some((c.get("x")?.as_i64()?, c.get("y")?.as_i64()?))
}

/// 문서 내보내기(W7-8): `format` = docx·tex·md·html·odpadz·odboardz(저장된 문서 + 자산 묶음). 저장 대화상자(`dialog_pick`, saving)가 고른 경로만 받고 문서는 바뀌지 않는다. 응답 `{path, format, bytes, skipped}`.
#[tauri::command(async)]
pub fn doc_export(state: State<Shared>, id: String, format: String, path: String, explain: Option<bool>) -> Result<Value, String> {
    let path = Resolved::from(&path);
    // md·html·docx·tex 만 후보 목록을 싣는다(묶음 odpadz·odboardz 는 문서 파일 그대로) — 엔진은 잠금 밖에서 부른다.
    // `explain`(R0749): 팩 결과 설명(AI 제안·가정·출처·사유 글)을 싣는가 — 없으면 싣는다(기본 보임). 거짓이면 그리는 단계에서만 뺀다.
    let extras = if matches!(format.as_str(), "odpadz" | "odboardz") { Ok(Extras::default()) } else { extras_for(&state, &id) };
    extras.and_then(|e| with_docs(&state, |d| d.export_doc_with(&id, &format, path, &e.with_explain(explain.unwrap_or(true)))))
}

/// xlsx 를 표로 열기(P6b): 문서 폴더 아래 xlsx 한 시트(`sheet` 없으면 첫 시트)로 새 표 영역을 넣는다. 응답 `notice` 에 수식 칸 수.
#[tauri::command(async)]
pub fn xlsx_to_table(state: State<Shared>, id: String, path: String, sheet: Option<String>, after: Option<String>, card: Option<Value>) -> Result<Value, String> {
    with_docs(&state, |d| d.xlsx_to_table_at(&id, &path, sheet.as_deref(), after.as_deref(), card_at(card.as_ref())))
}

/// 표 영역을 xlsx 로 내보내기(P6b): 문서 폴더 아래 `path`. 이미 있는 파일은 `overwrite` 가 참일 때만 덮는다(화면이 묻고 나서만 참으로 부른다).
#[tauri::command(async)]
pub fn table_to_xlsx(state: State<Shared>, id: String, region: String, path: String, overwrite: bool) -> Result<Value, String> {
    with_docs(&state, |d| d.table_to_xlsx(&id, &region, &path, overwrite))
}

/// 표 영역을 csv 로 내보내기(W7-8): `table_to_xlsx` 와 같은 규칙(문서 폴더 아래, 있는 파일은 `overwrite` 가 참일 때만 덮음). 응답 `{path, rows, columns, replaced}`.
#[tauri::command(async)]
pub fn table_to_csv(state: State<Shared>, id: String, region: String, path: String, overwrite: bool) -> Result<Value, String> {
    with_docs(&state, |d| d.table_to_csv(&id, &region, &path, overwrite))
}

/// 계산 중지: 진행 중 계산에 신호만 켠다. Docs 잠금을 잡지 않아 계산 중에도 곧장 처리된다.
#[tauri::command]
pub fn calc_cancel(flag: State<CancelFlag>) {
    flag.0.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// 종류별 명령(JSON 응답): 영역 종류 갈래가 채운다. 문서는 읽기만 하고, 바꾸는 일은 doc_apply 의 op 로만.
#[tauri::command(async)]
pub fn doc_kind(state: State<Shared>, id: String, kind: String, name: String, args: Value) -> Result<Value, String> {
    // include 는 경로 해석·파일 읽기·values 계산이 잠금 밖에서 돈다(느린 드라이브가 다른 문서 명령을 막지 않게). 끝난 뒤 문서·영역이 바뀌었으면 결과는 버려진다.
    if kind == "include" {
        return match with_docs(&state, |d| d.include_begin(&id, &name, &args))? {
            IncludeStep::Done(reply) => Ok(reply),
            IncludeStep::Run(job) => {
                let reply = job.run();
                with_docs(&state, |d| d.include_apply(&job, reply))
            }
        };
    }
    with_docs(&state, |d| d.kind_call(&id, &kind, &name, &args))
}

/// 포함 영역의 '문서 열기': 같은 경로 검사를 거친 핸들에서 읽은 글로 새 탭을 연다. 읽기는 잠금 밖이다.
#[tauri::command(async)]
pub fn include_open(state: State<Shared>, id: String, region: String) -> Result<Value, String> {
    let job = with_docs(&state, |d| d.include_open_begin(&id, &region))?;
    let (real, text) = job.read()?;
    with_docs(&state, |d| d.include_open_end(&job, &real, &text))
}

/// 종류별 명령(이진 응답, 그래프 SVG·이미지 등): 응답 본문이 바이트 그대로 웹뷰에 간다.
#[tauri::command]
pub fn doc_kind_bin(state: State<Shared>, id: String, kind: String, name: String, args: Value) -> Result<tauri::ipc::Response, String> {
    with_docs(&state, |d| d.kind_call_bin(&id, &kind, &name, &args)).map(tauri::ipc::Response::new)
}

/// 옛 셀렉터 작업(.odsel.json) 가져오기: 열기 대화상자(`dialog_pick`, json)가 고른 경로만. 새 문서 하나를 만들어 열기 대기열에 쌓는다.
#[tauri::command(async)]
pub fn odsel_import(state: State<Shared>, path: String) -> Result<Value, String> {
    with_docs(&state, |d| d.odsel_import(&path))
}

/// 서식·예제 폴더의 .odpad 목록(W8-9 X11): `{templates, examples}` 각 `[{name, title}]`.
#[tauri::command(async)]
pub fn template_list(state: State<Shared>) -> Result<Value, String> {
    with_docs(&state, |d| Ok(d.template_list()))
}

/// 서식·예제를 '제목 없음' 새 문서로 복사해 열기(W8-9 X11): `kind` template·example, `name` 은 그 폴더 안 파일 이름. 새 문서를 열기 대기열에 쌓고 응답은 `{id}`.
#[tauri::command(async)]
pub fn template_open(state: State<Shared>, kind: String, name: String) -> Result<Value, String> {
    with_docs(&state, |d| d.template_open(&kind, &name))
}

/// 메뉴 '라이브러리 폴더 열기'(W7-9 LB4): 폴더가 없으면 만들고 파일 탐색기로 연다. 경로를 되돌려 준다.
#[tauri::command(async)]
pub fn library_dir_open(state: State<Shared>) -> Result<String, String> {
    let dir = with_docs(&state, |d| d.library_dir_ensure())?;
    // shortcut: 탐색기 실행 결과(종료 코드)는 보지 않는다 — explorer 는 성공해도 1 을 주고, 열기만 할 뿐 앱 상태를 안 바꾼다. 새 의존성(opener 플러그인)이 필요해지면 바꾼다.
    let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let mut child = std::process::Command::new(opener).arg(&dir).spawn().map_err(|e| format!("{}: 폴더를 열지 못했습니다: {e}", dir.display()))?;
    // 끝난 자식을 회수한다(유닉스에서 wait 없이 버리면 앱이 끝날 때까지 좀비로 남는다). 기다림은 별도 스레드라 명령은 바로 돌아간다.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(dir.to_string_lossy().into_owned())
}

/// Mathcad Prime(.mcdx) 가져오기(W8-5 MC2): 열기 대화상자(`dialog_pick`, mcdx)가 고른 경로만. 새 문서 하나를 열기 대기열에 쌓고 응답은 `{id, report}`(변환 보고서).
#[tauri::command(async)]
pub fn mcdx_import(state: State<Shared>, path: String) -> Result<Value, String> {
    with_docs(&state, |d| d.mcdx_import(&path))
}

/// '의존성 순서로 바꾸기' 미리보기: 문서를 바꾸지 않고 값이 달라지는 영역을 보고한다(응답에 적용용 `token`).
#[tauri::command(async)]
pub fn mcdx_reorder_preview(state: State<Shared>, id: String) -> Result<Value, String> {
    with_docs(&state, |d| d.mcdx_reorder_preview(&id))
}

/// '의존성 순서로 바꾸기' 적용: 미리본 `token` 이 지금 문서와 맞을 때만 편집 하나(되돌리기 한 번)로 바꾼다. 응답은 편집 응답 + `report`.
#[tauri::command(async)]
pub fn mcdx_reorder_apply(state: State<Shared>, id: String, token: String) -> Result<Value, String> {
    with_docs(&state, |d| d.mcdx_reorder_apply(&id, &token))
}

/// DXF 가져오기: 열기 대화상자(`dialog_pick`, dxf)가 고른 경로만. 도면 영역의 도형 뒤에 더하는 편집 하나이고, 응답은 편집 응답 + `report`.
#[tauri::command(async)]
pub fn dxf_import(state: State<Shared>, id: String, region: String, path: String) -> Result<Value, String> {
    with_docs(&state, |d| d.dxf_import(&id, &region, &path))
}

/// DXF 내보내기: 저장 대화상자(`dialog_pick`, saving)가 고른 새 파일만(있는 파일·열린 문서 파일은 덮어쓰지 않음). 응답은 `{report}`.
#[tauri::command(async)]
pub fn dxf_export(state: State<Shared>, id: String, region: String, path: String) -> Result<Value, String> {
    with_docs(&state, |d| d.dxf_export(&id, &region, &path))
}

/// 그림 영역(그림 가져오기): 열기 대화상자(`dialog_pick`, 그림 확장자)가 고른 파일을 문서 옆 `.assets` 자산으로 넣는다. 응답 `{asset_id}`. 저장 전 문서는 거절.
#[tauri::command(async)]
pub fn image_import(state: State<Shared>, id: String, path: String) -> Result<Value, String> {
    with_docs(&state, |d| d.image_import(&id, path.as_str()))
}

/// 그림 영역(축소해 넣기 1/2): 고른 그림 파일의 바이트. 화면이 줄여 `image_put` 으로 보낸다.
#[tauri::command(async)]
pub fn image_read(state: State<Shared>, id: String, path: String) -> Result<tauri::ipc::Response, String> {
    with_docs(&state, |d| d.image_read(&id, path.as_str())).map(tauri::ipc::Response::new)
}

/// 그림 영역(축소해 넣기 2/2): 본문이 그림 바이트이고 문서 id 는 머리글 `x-doc-id`. 응답 `{asset_id}`.
#[tauri::command(async)]
pub fn image_put(state: State<Shared>, request: tauri::ipc::Request<'_>) -> Result<Value, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else { return Err("그림 바이트가 없습니다".into()) };
    let id = request.headers().get("x-doc-id").and_then(|v| v.to_str().ok()).ok_or("x-doc-id 머리글이 없습니다")?.to_owned();
    with_docs(&state, |d| d.image_put(&id, bytes.clone()))
}

/// 그림 영역 표시: 문서 자산 한 장의 바이트(해시·형식·한 장 상한 확인).
#[tauri::command(async)]
pub fn image_load(state: State<Shared>, id: String, asset: String) -> Result<tauri::ipc::Response, String> {
    with_docs(&state, |d| d.image_load(&id, &asset)).map(tauri::ipc::Response::new)
}

/// 내 선정기 저장 폴더(`%LOCALAPPDATA%/<식별자>/mysel` `[AI 제안]`) — 만들지 않는다(처음 들일 때 만든다).
pub struct MyselDir(pub PathBuf);

/// 내 선정기 목록: `{items:[{id, name, pdfs:[{id, pdf, present}]}], errors:[{file, error}]}`. 엔진을 부르지 않는다.
#[tauri::command(async)]
pub fn mysel_list(dir: State<MyselDir>) -> Result<Value, String> {
    MySel::new(&dir.0, None).list()
}

/// 정의를 열어 엔진 `check` 응답 글(`{ok, problems, definition, initial}`)을 그대로 돌려준다. 신뢰 승인 없이(정의는 코드가 아니다), 엔진 호출은 문서 잠금 밖.
#[tauri::command(async)]
pub fn mysel_open(state: State<Shared>, dir: State<MyselDir>, id: String) -> Result<String, String> {
    let engine = with_docs(&state, |d| Ok(d.selector_engine()))?;
    MySel::new(&dir.0, engine.as_deref()).open(&id)
}

/// 계산: `values` 는 입력 객체의 JSON 글(없으면 초기값). 엔진 `run` 응답 글을 그대로 돌려준다.
#[tauri::command(async)]
pub fn mysel_run(state: State<Shared>, dir: State<MyselDir>, id: String, values: Option<String>) -> Result<String, String> {
    let engine = with_docs(&state, |d| Ok(d.selector_engine()))?;
    MySel::new(&dir.0, engine.as_deref()).run(&id, values.as_deref())
}

/// `.mdsel`·`.mdpack` 가져오기: 열기 대화상자(`dialog_pick`, 확장자 mdsel·mdpack)가 고른 경로만. 응답 `{status: imported|same|conflict|invalid, id, name, pdf_count, warnings, problems}`.
/// `conflict`(같은 id·다른 내용)면 아무것도 바꾸지 않고, 같은 경로로 `replace` 를 참으로 다시 부르면 옛 정의를 `replaced/` 에 복사한 뒤 바꾼다.
#[tauri::command(async)]
pub fn mysel_import(state: State<Shared>, dir: State<MyselDir>, path: String, replace: bool) -> Result<Value, String> {
    let path = Resolved::from(&path);
    let real = with_docs(&state, |d| d.mysel_pick(path, &["mdsel", "mdpack"], false))?;
    let engine = with_docs(&state, |d| Ok(d.selector_engine()))?;
    let done = MySel::new(&dir.0, engine.as_deref()).import(&real, replace);
    if !done.as_ref().is_ok_and(|r| r["status"] != "conflict") {
        // 바꾸기를 이어 부를 수 있게(오류도 다시 시도 가능)
        with_docs(&state, |d| {
            d.mysel_keep(&real);
            Ok(())
        })?;
    }
    done
}

/// 원본 PDF 첨부: 열기 대화상자(`dialog_pick`, pdf)가 고른 경로만. 응답 `{id, source, moved_old}`.
#[tauri::command(async)]
pub fn mysel_attach_pdf(state: State<Shared>, dir: State<MyselDir>, id: String, path: String) -> Result<Value, String> {
    let path = Resolved::from(&path);
    let real = with_docs(&state, |d| d.mysel_pick(path, &["pdf"], false))?;
    let engine = with_docs(&state, |d| Ok(d.selector_engine()))?;
    MySel::new(&dir.0, engine.as_deref()).attach_pdf(&id, &real)
}

/// 내보내기: 저장 대화상자(`dialog_pick`, saving)가 고른 새 파일만(있는 파일은 덮어쓰지 않음). 첨부 PDF 가 있고 `include_pdf` 면 `.mdpack`, 아니면 `.mdsel` 로 저장해야 한다. 응답 `{format, pdf_count}`.
#[tauri::command(async)]
pub fn mysel_export(state: State<Shared>, dir: State<MyselDir>, id: String, path: String, include_pdf: bool) -> Result<Value, String> {
    let path = Resolved::from(&path);
    let real = with_docs(&state, |d| d.mysel_pick(path, &["mdsel", "mdpack"], true))?;
    MySel::new(&dir.0, None).export(&id, &real, include_pdf)
}

/// 정의 저장(편집·새로 만들기, W8-10 L6): `id` 없음 = 새로 만들기, 있음 = 고치기(`expected` = `mysel_open` 응답의 `hash`). 응답 `{status: saved|invalid|conflict|stale, …}`, 계약은 `MySel::save`.
#[tauri::command(async)]
pub fn mysel_save(state: State<Shared>, dir: State<MyselDir>, id: Option<String>, text: String, expected: Option<String>) -> Result<Value, String> {
    let engine = with_docs(&state, |d| Ok(d.selector_engine()))?;
    MySel::new(&dir.0, engine.as_deref()).save(id.as_deref(), &text, expected.as_deref())
}

/// 계산기 팩의 계산 파일 폴더(R0768, 처음은 R0762): 늘 이 PC 의 앱 로컬 자료 폴더 `<로컬>/calc` — 볼트가 있어도 볼트에 두지 않는다. 만들지 않는다(처음 쓸 때).
pub struct CalcFileDir(pub PathBuf);

/// 계산 파일 목록(최근 것 먼저). 계약은 `pad_app::calcfile`.
#[tauri::command(async)]
pub fn calcfile_list(dir: State<CalcFileDir>) -> Result<Value, String> {
    CalcStore { dir: &dir.0 }.list()
}

#[tauri::command(async)]
pub fn calcfile_read(dir: State<CalcFileDir>, id: String) -> Result<Value, String> {
    CalcStore { dir: &dir.0 }.read(&id)
}

/// `id` 가 없으면 새로. 디스크의 rev 가 `baseRev` 와 다르면 `changed: …`.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)] // 화면이 보내는 봉투 칸 그대로
pub fn calcfile_write(dir: State<CalcFileDir>, id: Option<String>, tool: String, format: u64, name: String, list: Value, data: Value, base_rev: Option<String>) -> Result<Value, String> {
    CalcStore { dir: &dir.0 }.write(id.as_deref(), &calcfile::Write { tool: &tool, format, name: &name, list: &list, data: &data }, base_rev.as_deref())
}

/// 바로 지우지 않고 `_지운것/` 로 옮긴다.
#[tauri::command(async)]
pub fn calcfile_delete(dir: State<CalcFileDir>, id: String) -> Result<(), String> {
    CalcStore { dir: &dir.0 }.delete(&id)
}

/// 이미 열린 문서의 요약: 탭을 바꿀 때 그 문서를 다시 그린다(문서는 닫히지 않고 undo 스택도 그대로).
#[tauri::command]
pub fn doc_summary(state: State<Shared>, id: String) -> Result<Value, String> {
    with_docs(&state, |d| d.summary_of(&id))
}

/// 코드 실행 신뢰는 열기 대화상자와 별도로 네이티브 확인을 받는다.
#[tauri::command]
pub async fn doc_trust(window: Window, state: State<'_, Shared>, id: String, folder: bool) -> Result<Option<Value>, String> {
    let path = with_docs(&state, |d| d.trust_path(&id))?;
    let target = if folder { path.parent().unwrap_or(&path) } else { &path };
    let message = format!("{}\n{}\n코드 영역과 외부 엔진 실행을 허용합니다. 출처를 확인한 경우에만 승인하세요.\n{}",
        if folder { "이 폴더 아래 문서를 신뢰하시겠습니까?" } else { "이 문서를 신뢰하시겠습니까?" }, target.display(),
        if folder { "폴더를 신뢰하면 이 폴더를 다른 기기와 동기화할 때 다른 기기가 올린 문서도 신뢰하게 됩니다. 문서 하나만 신뢰하면 그 내용이 바뀌었을 때 다시 묻습니다." }
        else { "이 문서의 지금 내용만 신뢰합니다. 다른 기기나 프로그램이 내용을 바꾸면 다시 묻습니다." });
    if !confirm(&window, "문서 신뢰", message, "신뢰").await? { return Ok(None); }
    let summary = with_docs(&state, |d| d.trust_document(&id, &path, folder))?;
    // W3-A1 화면은 이 알림에서 편집 flush 뒤 doc_summary 를 받아 다시 그리면 된다.
    window.emit("doc-trust-changed", &summary).map_err(|e| e.to_string())?;
    Ok(Some(summary))
}

/// 창 틀 상태(탭 모음·테마) 글. 처음 켜면 빈 글.
#[tauri::command]
pub fn ui_state_load(state: State<Shared>) -> Result<String, String> {
    with_docs(&state, |d| d.ui_state_load())
}

#[tauri::command]
pub fn ui_state_save(state: State<Shared>, text: String) -> Result<(), String> {
    with_docs(&state, |d| d.ui_state_save(&text))
}

/// 묶인 셀렉터 엔진의 도구 목록(셀렉터 영역 넣기·핀 이름표). 엔진이 없으면 빈 배열.
#[tauri::command]
pub fn selector_tools(state: State<Shared>) -> Result<Value, String> {
    with_docs(&state, |d| Ok(d.selector_tools()))
}

/// 후보 사용률 그래프(셀렉터 영역의 '후보 그래프' 단추): 그 영역이 엔진에 보낸 입력으로 엔진의 후보 진입점을 한 번 부른다.
/// 응답 `{input, points: [{label, graph}]}`. 재계산 결과·저널·파일은 건드리지 않는다. 엔진 호출은 문서 잠금 밖에서 한다.
#[tauri::command]
pub async fn selector_candidates(state: State<'_, Shared>, id: String, region: String) -> Result<Value, String> {
    let job = with_docs(&state, |d| d.candidates_job(&id, &region))?;
    job.run()
}

/// 일부 조건만 넣은 후보 목록(R0741, 셀렉터 영역의 '후보 목록' 단추): 영역이 엔진에 보낸 입력에서 빈 칸을 빼고 `partial: true` 로 후보 진입점을 한 번 부른다.
/// 응답 `{input, partial: {given, missing, sort}, rows: [{model, verdict, verdict_label, verdict_color, margin, missing, …}]}`(엔진이 여유 작은 순으로 정렬). 낡음 막이·잠금 규칙은 후보 그래프와 같다.
#[tauri::command]
pub async fn selector_partial(state: State<'_, Shared>, id: String, region: String) -> Result<Value, String> {
    let job = with_docs(&state, |d| d.partial_job(&id, &region))?;
    job.run()
}

/// 넓은 작업대(R0716 ②-B): 영역의 조건(작업대 상태)으로 후보 표·판정·남은 개수를 엔진에 묻는다. `compare` 는 비교에 올린 형번(화면 상태 — 문서에 없다, 16개 이하).
/// 응답 `{input, request, workbench}`: `input` = 영역이 마지막 재계산에서 엔진에 보낸 도구 단위 입력(화면이 지금 영역 입력과 같은지 가린다), `request` = 보낸 작업대 요청,
/// `workbench` = 엔진의 `workbench` 절(`total`·`left`·`pass`·`fail`·`rows`·`facet_counts`·`hints`·`pick`·`compare`). 낡음 막이는 후보 그래프와 같다(`stale_input: …`·`팩이 바뀌었습니다`).
/// 문서·저널·파일은 건드리지 않는다. 엔진 호출은 문서 잠금 밖에서 한다.
#[tauri::command]
pub async fn selector_workbench(state: State<'_, Shared>, id: String, region: String, compare: Option<Vec<String>>) -> Result<Value, String> {
    let job = with_docs(&state, |d| d.workbench_job(&id, &region, compare.as_deref().unwrap_or_default()))?;
    job.run()
}

/// 문서와 무관한 도구 계산 한 번(책 창의 값 칸·슬라이더): `input` 은 도구 단위 입력 JSON 객체. 응답 `{input, result}`, `result` 는 엔진 응답 그대로
/// (입력이 어긋나도 `result.ok == false` 로 온다). 엔진이 없거나 모르는 도구·팩이 바뀐 경우만 오류. 엔진 호출은 문서 잠금 밖에서 한다.
#[tauri::command]
pub async fn selector_preview(state: State<'_, Shared>, tool: String, input: Value) -> Result<Value, String> {
    let job = with_docs(&state, |d| d.preview_job(&tool, &input))?;
    job.run()
}

/// 도구의 3D 도식 장면 글(`mdscene/1` JSON). 그 도구 tool.json 이 가리킨 `scene/….json` 만 읽고, 장면 없는 도구·모르는 도구는 null.
#[tauri::command]
pub fn selector_scene(scenes: State<SceneReader>, tool: String, path: String) -> Result<Option<String>, String> {
    scenes.read(&tool, &path)
}

/// 계산 도구의 구조 그림 글(`{id,title,caption,svg}` JSON). 그림 없는 도구·모르는 도구는 null, 묶음이 어긋났으면 오류(화면은 칸을 안 그린다).
#[tauri::command(async)] // 메인 스레드 밖에서: 부를 때마다 팩 목록 지문을 다시 세므로 동기 명령이면 화면이 선다
pub fn selector_figure(scenes: State<SceneReader>, tool: String) -> Result<Option<String>, String> {
    scenes.figure(&tool)
}

/// BOOK 팩의 기구 설명·출처 `{기구 id: {summary, source}}`. 팩이 없거나 못 읽으면 `{}`(화면은 그림·이름만 보인다).
#[tauri::command]
pub fn selector_mech_info(scenes: State<SceneReader>) -> Value {
    scenes.mech_info()
}

/// 팩 한 번에 가져오기: 파일(여러 개)이나 폴더 고르기는 여기(Rust 대화상자)서 하고 경로는 웹으로 나가지 않는다. 취소(고르기·확인)는 null.
/// `mode` = "files"(여러 파일 고르기) 또는 "folder"(폴더 안 `.odpack` 모두). 파일마다 따로 확인하고, 사용자 확인이 필요하면(처음 보는 개인 키의 믿음, 낮은 판, 옛 팩 빼기)
/// 모아서 확인 창 하나로 묻는다. 응답: `{lines:[{file,name,title,status,tools,replaced,superseded,reason}], removed:[{name,title,tools}], counts:{installed,unchanged,failed,removed}}`
/// (빈 폴더는 lines 가 비고 `empty: true`).
#[tauri::command]
pub async fn pack_import_many(window: Window, state: State<'_, Shared>, host: State<'_, PackHost>, mode: String) -> Result<Option<Value>, String> {
    let files: Vec<PathBuf> = match mode.as_str() {
        "files" => {
            let picked = with_parent(window.dialog().file(), &window).add_filter("ErgoPad 팩", &["odpack"]).blocking_pick_files();
            let Some(list) = picked else { return Ok(None) };
            list.into_iter().map(to_path).collect::<Result<_, _>>()?
        }
        "folder" => {
            let Some(dir) = with_parent(window.dialog().file(), &window).blocking_pick_folder().map(to_path).transpose()? else { return Ok(None) };
            let found = pad_app::odpacks_in(&dir)?;
            if found.is_empty() {
                return Ok(Some(json!({"lines": [], "removed": [], "counts": {"installed": 0, "unchanged": 0, "failed": 0, "removed": 0}, "empty": true})));
            }
            found
        }
        other => return Err(format!("알 수 없는 가져오기 방식: {other}")),
    };
    pack_batch_asked(&window, &state, &host, &files).await
}

/// 끌어다 놓은 `.odpack`(폴더면 그 안의 `.odpack`)를 한 번에 넣는다 — 단독판 창의 끌어 놓기에서 부른다. 끝나면 `pack-import-done` 알림에 결과(취소는 null, 실패는 `{error}`)를 싣는다.
/// 팩이 아닌 것만 놓였으면 false 를 돌려 다른 처리(계산서 열기)에 넘긴다.
pub fn import_dropped_packs(window: &Window, dropped: &[PathBuf]) -> bool {
    let mut files: Vec<PathBuf> = Vec::new();
    for p in dropped {
        if p.is_dir() {
            files.extend(pad_app::odpacks_in(p).unwrap_or_default());
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("odpack")) {
            files.push(p.clone());
        }
    }
    if files.is_empty() {
        return false;
    }
    let window = window.clone();
    tauri::async_runtime::spawn(async move {
        let result = {
            let state = window.state::<Shared>();
            let host = window.state::<PackHost>();
            pack_batch_asked(&window, &state, &host, &files).await
        };
        let payload = match result {
            Ok(v) => v.unwrap_or(Value::Null),
            Err(e) => json!({ "error": e }),
        };
        let _ = window.emit("pack-import-done", payload);
    });
    true
}

/// `pack_import_many` 의 확인·설치 되풀이(확인 창은 한 번에 모아서 — 같은 질문에 대한 허락은 다시 묻지 않는다).
async fn pack_batch_asked(window: &Window, state: &Shared, host: &PackHost, files: &[PathBuf]) -> Result<Option<Value>, String> {
    let mut consent = BatchConsent::default();
    for _ in 0..4 {
        match host.import_batch(state, files, &consent)? {
            BatchImport::Done(done) => return Ok(Some(done)),
            BatchImport::Ask { text, consent: allowed } => {
                let yes = confirm(window, "팩 넣기", text, "넣기").await?;
                if !yes {
                    return Ok(None);
                }
                consent = allowed;
            }
        }
    }
    Err("팩 확인이 끝나지 않습니다".into())
}

/// 설치된 팩 목록 `[{name, title, version, tools, state, signer}]`.
#[tauri::command]
pub async fn pack_list(host: State<'_, PackHost>) -> Result<Value, String> {
    host.list()
}

/// 이름으로 팩을 지운다(경로는 받지 않는다). 확인은 화면이 이미 물었다.
#[tauri::command]
pub async fn pack_remove(state: State<'_, Shared>, host: State<'_, PackHost>, name: String) -> Result<(), String> {
    host.remove(&state, &name)
}

/// 이름들로 팩을 한 번에 지운다(하나라도 없으면 아무것도 지우지 않는다). 확인은 화면이 이미 한 번 물었다.
#[tauri::command]
pub async fn pack_remove_many(state: State<'_, Shared>, host: State<'_, PackHost>, names: Vec<String>) -> Result<(), String> {
    host.remove_many(&state, &names)
}

/// 팩 안내용 요약 `{pack_of: {도구: 팩}, installed: [팩 이름]}` — 도구 목록이 비었을 때 어느 팩이 필요한지 알린다.
#[tauri::command]
pub fn selector_packs(host: State<PackHost>) -> Value {
    host.summary()
}

/// 교재 판(교재 팩 설계서 S2): 정상 BOOK 팩의 교재 색인을 새로 만들어 돌려준다 — `{packs:[{pack,version,books:[{id,title,kind,chapters:[{id,title,sha256,bytes,theme,bg,cite}]}]}], problems, scheme, base, themes:{dark,light}}`.
/// 파일 경로는 내보내지 않는다. 팩을 넣거나 뺀 뒤·판을 열 때마다 부르면 최신이다. 팩 폴더 대조(서명·sha256)를 하니 문서 잠금 밖 스레드에서 돈다.
#[tauri::command]
pub async fn book_index(books: State<'_, Books>) -> Result<Value, String> {
    let mut v = books.index(true).to_json();
    v["base"] = json!(crate::books::frame_base());
    Ok(v)
}

/// 정상 팩에 든 계산기 화면 목록(R0768) `{screens:[{pack, version, id, title, tool, wants, src}]}` — 메뉴를 이 목록으로 만든다. 팩 폴더를 볼 수 있어 async.
#[tauri::command]
pub async fn calc_screens(books: State<'_, Books>) -> Result<Value, String> {
    Ok(books.calc_screens())
}

/// 교재 진도 기억 읽기 `{v, last, items:{"<팩>/<책>/<장>":{opened, step, seen}}}` — 없거나 깨졌으면 빈 상태. 파일 잠금을 기다릴 수 있어 async(sync 명령은 화면 스레드에서 돈다).
#[tauri::command]
pub async fn book_state_get(books: State<'_, Books>) -> Result<Value, String> {
    Ok(books.state_get())
}

/// 장 하나의 진도를 쓴다. `opened`(ms)가 있으면 마지막 연 장도 이 장으로, `step` 은 글(기록)·빈 글 ""(지움)·생략(그대로) — JSON null 은 생략과 같아 지우는 표시로 못 쓴다,
/// `seen`·`opening`(틀을 열기 전 true, `ready` 가 오면 false — 멈춤 대처) 은 생략하면 그대로. 키·단계 id 모양과 개수 상한을 여기서 검사한다.
#[tauri::command]
pub async fn book_state_set(books: State<'_, Books>, key: String, opened: Option<u64>, step: Option<String>, seen: Option<bool>, opening: Option<bool>) -> Result<Value, String> {
    books.state_set(&key, opened, step.as_deref(), seen, opening)
}

/// 장 하나의 판정(인용용, 설계서 4-5) `{state: "same"|"changed"|"missing", sha256?, version?, anchors?: {present, missing, alias}, cite?, cite_error?}`.
/// `anchors` 를 주면 앵커 존재·별칭을, `with_cite` 면 인용 자료 본문을 더한다(S4). 앵커는 개수·길이를 여기서 잘라 낸다.
#[tauri::command]
pub async fn book_status(books: State<'_, Books>, pack: String, book: String, chapter: String, sha256: Option<String>, anchors: Option<Vec<String>>, with_cite: Option<bool>) -> Result<Value, String> {
    let anchors: Vec<String> = anchors.unwrap_or_default().into_iter().filter(|a| a.len() <= 64).take(64).collect();
    Ok(books.status(&pack, &book, &chapter, sha256.as_deref(), &anchors, with_cite.unwrap_or(false)))
}

/// 수식칸의 LaTeX → 패드 글(확정 직전). 못 바꾸면 오류 글이고 문서는 그대로다. 문서 상태가 필요 없다.
#[tauri::command]
pub fn doc_latex_to_text(latex: String) -> Result<String, String> {
    pad_app::latex_to_source(&latex)
}

#[tauri::command(async)]
pub fn doc_undo(state: State<Shared>, id: String) -> Result<Value, String> {
    with_docs(&state, |d| d.undo(&id))
}

#[tauri::command(async)]
pub fn doc_redo(state: State<Shared>, id: String) -> Result<Value, String> {
    with_docs(&state, |d| d.redo(&id))
}

/// 문서를 닫고 저널을 지운다(저장 안 한 변경을 버릴지는 화면이 이미 물었다).
#[tauri::command]
pub fn doc_close(state: State<Shared>, id: String) -> Result<(), String> {
    with_docs(&state, |d| d.close(&id))
}

/// 남은 저널로 문서를 연다(복구). `journal` 은 열기가 돌려준 복구 질문의 값.
#[tauri::command]
pub fn doc_recover(state: State<Shared>, journal: String) -> Result<Value, String> {
    with_docs(&state, |d| d.recover_from_web(&journal))
}

/// 남은 저널을 버린다. 문서 옆 저널이면 이어서 그 문서를 열어 요약을, 아니면 null 을 돌려준다.
#[tauri::command]
pub fn doc_discard(state: State<Shared>, journal: String) -> Result<Value, String> {
    with_docs(&state, |d| d.discard_from_web(&journal))
}

#[tauri::command]
pub fn doc_save(state: State<Shared>, id: String, force: Option<bool>, auto: Option<bool>) -> Result<Value, String> {
    // force: 바깥 변경 질문에서 '덮어쓰기'를 고른 뒤에만 true. auto: 판 자동 저장 — 지워진 파일은 되살리지 않는다(`missing_on_disk`).
    with_docs(&state, |d| if force == Some(true) { d.save_force(&id) } else if auto == Some(true) { d.save_auto(&id) } else { d.save(&id) })
}

#[tauri::command]
pub fn doc_save_as(state: State<Shared>, id: String, path: String) -> Result<Value, String> {
    let path = Resolved::from(&path);
    with_docs(&state, |d| d.save_as_from_web(&id, path))
}

/// 배포용으로 저장(사본에 보호 구역을 결과만 남김). 원본·열린 문서 상태는 그대로.
#[tauri::command]
pub fn doc_save_protected(state: State<Shared>, id: String, path: String) -> Result<Value, String> {
    let path = Resolved::from(&path);
    with_docs(&state, |d| d.save_protected_from_web(&id, path))
}

/// 문서를 PDF 로 쓴다: 이 순간의 문서 판(rev 고정)을 숨은 인쇄 창에 그려 WebView2 PrintToPdf 로 찍는다. 실패·시간 초과는 오류 글이고 창은 늘 닫힌다.
#[tauri::command]
pub async fn doc_print_pdf(
    app: AppHandle,
    state: State<'_, Shared>,
    id: String,
    path: String,
    scene_images: Option<std::collections::BTreeMap<String, String>>,
    explain: Option<bool>,
    scenes: State<'_, SceneReader>,
    options: State<'_, Options>,
) -> Result<(), String> {
    let resolved = Resolved::from(&path);
    let path = with_docs(&state, |d| d.print_target(resolved))?;
    let extras = extras_for(&state, &id)?.with_explain(explain.unwrap_or(true)); // R0749: 거짓이면 인쇄 화면이 설명 글을 그리지 않는다
    let snapshot = with_docs(&state, |d| d.print_snapshot_with(&id, &extras))?;
    let mut snapshot = with_scene_images(snapshot, scene_images.unwrap_or_default());
    // 인쇄 창은 팩을 못 읽으므로 BOOK 팩 기구 설명을 요약에 실어 보낸다(없으면 칸을 만들지 않는다).
    let mech = scenes.mech_info();
    if mech.as_object().is_some_and(|o| !o.is_empty()) {
        snapshot["mech_info"] = mech;
    }
    print::export(&app, &options, snapshot, &path).await
}

/// 숨은 인쇄 창이 요약을 다 그렸다(error 없음)거나 못 그렸다(error)는 신호. 기다리는 인쇄 창이 아닌 창이 부르면 오류.
#[tauri::command]
pub fn doc_print_ready(window: Window, waits: State<PrintWaits>, error: Option<String>) -> Result<(), String> {
    waits.ready(window.label(), error)
}

/// 손 시험 측정 장치(docs/manual-test.md)를 켰는가: 환경변수 ERGO_PAD_PERF 가 정확히 "1" 일 때만.
#[tauri::command]
pub fn perf_enabled() -> bool {
    std::env::var("ERGO_PAD_PERF").is_ok_and(|v| v == "1")
}

/// 웹이 아직 못 받은 열기 결과를 모두 꺼낸다(오래된 순). 처음 부를 때 실행 인자(단독판이 `Options` 로 넘긴 것 — ErgoDesigner 는 비움)의 문서가 맨 앞에 붙는다.
/// 웹이 `doc-pending` 구독을 마친 뒤 부른다.
#[tauri::command]
pub fn doc_take_pending(state: State<Shared>, launch: State<LaunchArgs>) -> Result<Vec<Value>, String> {
    let args = &launch.0;
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    with_docs(&state, |d| Ok(d.take_pending(args, &cwd)))
}

#[cfg(test)]
mod calcfile_ipc {
    //! 계산 파일 명령 넷을 화면이 부르는 모양(IPC 인자 이름 `baseRev` 등) 그대로, 실제 파일까지(R0762·R0768).
    use super::{CalcFileDir, calcfile_delete, calcfile_list, calcfile_read, calcfile_write};
    use serde_json::{Value, json};
    use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder, mock_context, noop_assets};
    use tauri::{WebviewWindow, WebviewWindowBuilder};

    fn call(window: &WebviewWindow<MockRuntime>, cmd: &str, args: Value) -> Result<Value, String> {
        let origin = if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" };
        let request = tauri::webview::InvokeRequest {
            cmd: cmd.into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: origin.parse().map_err(|_| "url".to_owned())?,
            body: tauri::ipc::InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_string(),
        };
        match get_ipc_response(window, request) {
            Ok(body) => body.deserialize::<Value>().map_err(|e| e.to_string()),
            Err(e) => Err(e.as_str().map_or_else(|| e.to_string(), str::to_owned)),
        }
    }

    #[test]
    fn golden_write_read_list_delete_through_ipc() -> Result<(), String> {
        let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
        let dir = tmp.path().join("calc");
        let app = mock_builder()
            .manage(CalcFileDir(dir.clone()))
            .invoke_handler(tauri::generate_handler![calcfile_list, calcfile_read, calcfile_write, calcfile_delete])
            .build(mock_context(noop_assets()))
            .map_err(|e| e.to_string())?;
        let window = WebviewWindowBuilder::new(&app, "main", Default::default()).build().map_err(|e| e.to_string())?;

        assert_eq!(call(&window, "calcfile_list", json!({}))?, json!([]));
        let data = json!({"input": {"a": 1}, "draft": {"b": ["100", "", ""]}});
        let list = json!([{"label": "형번", "text": "AAA 15"}, {"label": "판정", "text": "합격", "tone": "ok"}]);
        let body = |id: Value, name: &str, rev: Value| json!({"id": id, "tool": "echo", "format": 1, "name": name, "list": list, "data": data, "baseRev": rev});
        let made = call(&window, "calcfile_write", body(Value::Null, "새 계산", Value::Null))?;
        let (id, rev) = (made["id"].as_str().ok_or("id")?.to_owned(), made["rev"].as_str().ok_or("rev")?.to_owned());
        assert!(dir.join(format!("{id}.json")).is_file());

        let read = call(&window, "calcfile_read", json!({"id": id}))?;
        assert_eq!((&read["name"], &read["rev"], &read["data"]), (&json!("새 계산"), &json!(rev), &data));
        let listed = call(&window, "calcfile_list", json!({}))?;
        assert_eq!((&listed[0]["id"], &listed[0]["tool"], &listed[0]["list"]), (&json!(id), &json!("echo"), &list));

        let next = call(&window, "calcfile_write", body(json!(id), "이름 바꿈", json!(rev)))?;
        assert_ne!(next["rev"], json!(rev));
        let stale = call(&window, "calcfile_write", body(json!(id), "늦은 창", json!(rev)));
        assert!(stale.as_ref().is_err_and(|e| e.starts_with("changed:")), "{stale:?}");
        assert!(call(&window, "calcfile_read", json!({"id": "../x"})).is_err());

        call(&window, "calcfile_delete", json!({"id": id}))?;
        assert_eq!(call(&window, "calcfile_list", json!({}))?, json!([]));
        assert!(dir.join("_지운것").join(format!("{id}.json")).is_file());
        Ok(())
    }
}
