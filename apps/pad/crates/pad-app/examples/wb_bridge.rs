//! 작업대·책 창 캡처용 다리(R0716 ②-D): 패드 화면이 `invoke` 로 부르는 명령을 실제 `pad_app`(문서 상태·팩 호스트·wasm 엔진)이 줄 단위 JSON 으로 처리한다.
//! 시험 전용 — Tauri 가 없고, 대화상자·창 명령은 없다. 쓰는 곳은 tests/wb_shots.mjs·tests/board_shots.mjs.
//! 규약: 표준 입력 한 줄 `{"id":n,"cmd":"…","args":{…}}` → 표준 출력 한 줄 `{"id":n,"ok":…}` 또는 `{"id":n,"err":"…"}`. 시작하면 `{"ready":true}` 한 줄.
//! 인자: `--data <자료 루트>`(저널·팩·서식이 이 아래로만 간다 — 진짜 앱 자료 폴더를 열지 않는다). 지금 문서를 건드리는 명령은 앱 명령과 이름·인자가 같다.
//! 다리 전용 명령: `pack_probe {path}`(믿음·낮은 판은 허락, 옛 팩 대신하기는 묻는다 → `{ask: 글}` 또는 `{installed|notice}`), `pack_decide {yes}`, `pack_probe_many {paths|folder}`(모은 확인이 있으면 `{ask: 글}`, 없으면 결과) · `pack_decide_many {yes}`, `pack_remove_many {names}`, `print_snapshot {id}`, `doc_export {id, format, path}`(저장 대화상자가 그 경로를 고른 셈 치고 인정한 뒤 앱 명령 `doc_export` 와 같은 길 — 호환 절·후보 목록도 싣는다).
use pad_app::{BatchImport, Docs, ExtrasPlan, PackHost, PackImport, Shared, odpacks_in, scenes::SceneReader};
use pad_sel::pack::{BatchConsent, Consent, PackStore};
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::PathBuf;

fn s(args: &Value, key: &str) -> Result<String, String> {
    args.get(key).and_then(Value::as_str).map(str::to_owned).ok_or_else(|| format!("인자 {key} 없음"))
}

fn with_docs<T>(state: &Shared, f: impl FnOnce(&mut Docs) -> Result<T, String>) -> Result<T, String> {
    let mut docs = state.lock().map_err(|_| "문서 상태 잠금 실패".to_string())?;
    f(&mut docs)
}

struct Bridge {
    shared: Shared,
    host: PackHost,
    scenes: SceneReader,
    pending: Option<(PathBuf, Consent)>,
    pending_batch: Option<(Vec<PathBuf>, BatchConsent)>,
}

impl Bridge {
    /// 대신하기 말고는 허락하며 이어 간다. 대신하기를 만나면 글을 돌려주고 멈춘다(`pack_decide` 가 이어 간다).
    fn install(&mut self, path: PathBuf, mut consent: Consent, replace_ok: bool) -> Result<Value, String> {
        for _ in 0..5 {
            match self.host.import_pack_file(&self.shared, &path, consent.clone())? {
                PackImport::Installed(done) => return Ok(json!({ "installed": done })),
                PackImport::Notice(text) => return Ok(json!({ "notice": text })),
                PackImport::Ask { text, consent: allowed } => {
                    if allowed.replace.is_some() && !replace_ok {
                        consent.trust_fingerprint = allowed.trust_fingerprint.or(consent.trust_fingerprint);
                        consent.older = allowed.older.or(consent.older);
                        self.pending = Some((path, Consent { replace: allowed.replace, ..consent }));
                        return Ok(json!({ "ask": text }));
                    }
                    consent.trust_fingerprint = allowed.trust_fingerprint.or(consent.trust_fingerprint);
                    consent.older = allowed.older.or(consent.older);
                    consent.replace = allowed.replace.or(consent.replace);
                }
            }
        }
        Err("팩 확인이 끝나지 않습니다".into())
    }

    /// 여러 개 한 번에 넣기: 확인이 필요하면 모은 글 하나를 돌려주고 멈춘다(`pack_decide_many` 가 이어 간다).
    fn install_many(&mut self, files: Vec<PathBuf>, mut consent: BatchConsent, answered: bool) -> Result<Value, String> {
        for _ in 0..5 {
            match self.host.import_batch(&self.shared, &files, &consent)? {
                BatchImport::Done(done) => return Ok(done),
                BatchImport::Ask { text, consent: allowed } => {
                    if !answered && consent == BatchConsent::default() {
                        self.pending_batch = Some((files, allowed));
                        return Ok(json!({ "ask": text }));
                    }
                    consent = allowed;
                }
            }
        }
        Err("팩 확인이 끝나지 않습니다".into())
    }

    fn call(&mut self, cmd: &str, a: &Value) -> Result<Value, String> {
        let st = &self.shared;
        let id = || s(a, "id");
        match cmd {
            "doc_take_pending" => Ok(json!([])),
            "perf_enabled" => Ok(json!(false)),
            "doc_new" => with_docs(st, |d| if a.get("board").and_then(Value::as_bool) == Some(true) { d.new_board() } else { d.new_doc() }),
            // 판 화면 시험(board_shots.mjs): 경로 인정 대화상자가 없어 열기·다른 이름 저장은 경로를 그대로 믿는다 — 다리 자료 루트 아래 지어낸 파일만 쓴다
            "doc_open" => with_docs(st, |d| d.open(&PathBuf::from(s(a, "path")?))),
            "doc_save" => with_docs(st, |d| if a.get("force").and_then(Value::as_bool) == Some(true) { d.save_force(&id()?) } else if a.get("auto").and_then(Value::as_bool) == Some(true) { d.save_auto(&id()?) } else { d.save(&id()?) }),
            "doc_save_as" => with_docs(st, |d| d.save_as(&id()?, &PathBuf::from(s(a, "path")?))),
            "doc_board_check" => with_docs(st, |d| d.board_check(&id()?)),
            "doc_apply" => with_docs(st, |d| d.apply(&id()?, a.get("op").unwrap_or(&Value::Null))),
            "doc_summary" => with_docs(st, |d| d.summary_of(&id()?)),
            "doc_undo" => with_docs(st, |d| d.undo(&id()?)),
            "doc_redo" => with_docs(st, |d| d.redo(&id()?)),
            "doc_close" => with_docs(st, |d| d.close(&id()?)).map(|()| Value::Null),
            "calc_state" => with_docs(st, |d| d.calc_state(&id()?)),
            "calc_now" => with_docs(st, |d| d.calc_now(&id()?, a.get("full").and_then(Value::as_bool).unwrap_or(false))),
            "doc_kind" => with_docs(st, |d| d.kind_call(&id()?, &s(a, "kind")?, &s(a, "name")?, a.get("args").unwrap_or(&Value::Null))),
            "ui_state_load" => with_docs(st, |d| d.ui_state_load()).map(Value::String),
            "ui_state_save" => with_docs(st, |d| d.ui_state_save(&s(a, "text")?)).map(|()| Value::Null),
            "selector_tools" => with_docs(st, |d| Ok(d.selector_tools())),
            "selector_workbench" => {
                let compare: Vec<String> = a.get("compare").and_then(Value::as_array).map(|v| v.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default();
                with_docs(st, |d| d.workbench_job(&id()?, &s(a, "region")?, &compare))?.run()
            }
            "selector_preview" => with_docs(st, |d| d.preview_job(&s(a, "tool")?, a.get("input").unwrap_or(&Value::Null)))?.run(),
            "selector_candidates" => with_docs(st, |d| d.candidates_job(&id()?, &s(a, "region")?))?.run(),
            "selector_partial" => with_docs(st, |d| d.partial_job(&id()?, &s(a, "region")?))?.run(),
            "selector_scene" => self.scenes.read(&s(a, "tool")?, &s(a, "path")?).map(|v| json!(v)),
            "selector_figure" => self.scenes.figure(&s(a, "tool")?).map(|v| json!(v)),
            "selector_mech_info" => Ok(self.scenes.mech_info()),
            "selector_packs" => Ok(self.host.summary()),
            "pack_list" => self.host.list(),
            "pack_remove" => self.host.remove(st, &s(a, "name")?).map(|()| Value::Null),
            "doc_latex_to_text" => pad_app::latex_to_source(&s(a, "latex")?).map(Value::String),
            "pack_remove_many" => {
                let names: Vec<String> = a.get("names").and_then(Value::as_array).map(|v| v.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default();
                self.host.remove_many(st, &names).map(|()| Value::Null)
            }
            // 팩 여러 개: `paths`(고른 셈 칠 파일들) 또는 `folder`(고른 셈 칠 폴더).
            "pack_probe_many" => {
                let files: Vec<PathBuf> = match a.get("folder").and_then(Value::as_str) {
                    Some(dir) => odpacks_in(&PathBuf::from(dir))?,
                    None => a.get("paths").and_then(Value::as_array).map(|v| v.iter().filter_map(|x| x.as_str().map(PathBuf::from)).collect()).unwrap_or_default(),
                };
                if files.is_empty() {
                    return Ok(json!({"lines": [], "removed": [], "counts": {"installed": 0, "unchanged": 0, "failed": 0, "removed": 0}, "empty": true}));
                }
                self.install_many(files, BatchConsent::default(), false)
            }
            "pack_decide_many" => {
                let (files, consent) = self.pending_batch.take().ok_or("대기 중인 팩 확인이 없습니다")?;
                if a.get("yes").and_then(Value::as_bool) != Some(true) {
                    return Ok(Value::Null);
                }
                self.install_many(files, consent, true)
            }
            "pack_probe" => self.install(PathBuf::from(s(a, "path")?), Consent::default(), false),
            "pack_decide" => {
                let (path, consent) = self.pending.take().ok_or("대기 중인 팩 확인이 없습니다")?;
                if a.get("yes").and_then(Value::as_bool) != Some(true) {
                    return Ok(Value::Null);
                }
                self.install(path, consent, true)
            }
            // 보드 4단계 내보내기 시험(board_r4.mjs): 대화상자가 없어 고른 경로를 바로 인정한다 — 다리 자료 루트 아래 지어낸 파일만 쓴다.
            "doc_export" => {
                let (format, path) = (s(a, "format")?, PathBuf::from(s(a, "path")?));
                let extras = with_docs(st, |d| d.extras_plan(&id()?))?.map(ExtrasPlan::run).unwrap_or_default();
                with_docs(st, |d| {
                    d.approve_picked_any(Some(path.clone()), &[format.as_str()], true)?;
                    d.export_doc_with(&id()?, &format, path.to_string_lossy().as_ref(), &extras)
                })
            }
            "print_snapshot" => {
                let mut snap = with_docs(st, |d| d.print_snapshot(&id()?))?;
                let mech = self.scenes.mech_info();
                if mech.as_object().is_some_and(|o| !o.is_empty()) {
                    snap["mech_info"] = mech;
                }
                Ok(snap)
            }
            other => Err(format!("다리가 모르는 명령: {other}")),
        }
    }
}

fn main() -> Result<(), String> {
    let argv: Vec<String> = std::env::args().collect();
    let root = argv.iter().position(|x| x == "--data").and_then(|i| argv.get(i + 1)).ok_or("--data <자료 루트> 가 필요합니다")?;
    let (dir, local) = (PathBuf::from(root).join("roaming"), PathBuf::from(root).join("local"));
    let packs = PackStore::new(&local.join("packs"));
    let scenes = SceneReader::new(packs.clone());
    let host = PackHost::new(packs);
    let shared = Shared::default();
    with_docs(&shared, |d| {
        d.set_selector(host.engine())?;
        d.set_data_dir(dir);
        d.set_library_dir(pad_app::default_library_dir(&local));
        d.set_template_dir(local.join("templates"));
        Ok(())
    })?;
    let mut bridge = Bridge { shared, host, scenes, pending: None, pending_batch: None };
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{{\"ready\":true}}");
    let _ = out.flush();
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let Ok(req) = serde_json::from_str::<Value>(&line) else { continue };
        let reply = match bridge.call(req["cmd"].as_str().unwrap_or(""), &req["args"]) {
            Ok(v) => json!({ "id": req["id"], "ok": v }),
            Err(e) => json!({ "id": req["id"], "err": e }),
        };
        let _ = writeln!(out, "{reply}");
        let _ = out.flush();
    }
    Ok(())
}
