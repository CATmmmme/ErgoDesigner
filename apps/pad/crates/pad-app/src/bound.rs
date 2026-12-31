//! 앱 쪽 팩 가져오기·목록·지우기(`PackHost`) — 팩 카탈로그(`PackCatalog`)와 wasm 실행(`WasmRouted`)은 콘솔과 같이 쓰려고 pad-sel 에 있다(`pad_sel::packset::PackSet`).
//! 팩 설치·목록·지우기는 경로가 웹을 오가지 않는다 — 파일 고르기는 pad-plugin 의 Rust 대화상자가 하고 여기는 고른 경로만 받는다.
use crate::Shared;
use pad_core::{CachedSelector, SelectorEngine};
use pad_sel::bound::pack_names_with_known;
use pad_sel::pack::{BatchAsks, BatchConsent, BatchDone, BatchPrep, BatchRun, Consent, Hold, Outcome, PackInfo, PackStore};
use pad_sel::packset::PackSet;
use serde_json::{Value, json};
use std::{path::{Path, PathBuf}, sync::Arc};

const LOCK_ERR: &str = "문서 상태 잠금 실패";

/// 웹으로 나가는 팩 상태: 손상 이유에 경로(사용자명·설치 위치)가 섞였으면 짧은 말로 바꾼다. 팩 이름은 목록 행이 따로 갖는다.
fn public_state(state: &str) -> String {
    // 절대경로(드라이브 `C:\`·`C:/`, UNC `\\`, 유닉스 ` /`)만 숨기고 팩 안 상대경로 사유(`app/tools/x.py`)는 남긴다.
    let absolute = [":\\", ":/", "\\\\", " /"].iter().any(|p| state.contains(p));
    if state.starts_with("손상") && absolute {
        return "손상: 팩 파일을 읽지 못함 — 지우고 다시 가져오세요".into();
    }
    state.to_owned()
}

/// 믿음 확인 문구의 두 줄(note-0365): 제조사 카탈로그 자료의 재배포 금지와 팩 코드 실행 고지.
pub const SELF_USE_LINE: &str = "본인 사용 한정 — 제조사 카탈로그 자료는 다시 나눠 주지 마세요.";
pub const CODE_RUNS_LINE: &str = "이 팩의 계산 코드가 PC 에서 실행됩니다.";
/// 교재가 든 팩의 확인 문구에 더하는 한 줄(교재 팩 설계서 1-4) — 교재 html 은 스크립트가 들 수 있고, 패드는 그것을 격리된 틀에서만 연다.
pub const BOOKS_LINE: &str = "이 팩은 스크립트가 든 교재를 싣습니다 — 교재는 격리된 틀 안에서만 열립니다.";
/// 계산기 화면이 든 팩을 받을 때 더하는 줄(R0768)
pub const SCREENS_LINE: &str = "이 팩에는 계산기 화면이 들어 있습니다 — 화면은 격리된 틀 안에서만 열리고 파일과 인터넷에 닿지 못합니다.";

/// `PackHost::import_pack_file` 의 결과.
#[derive(Debug)]
pub enum PackImport {
    /// 넣었다: `{name, title, version, tools, replaced}`.
    Installed(Value),
    /// 바뀐 것 없음(이미 있는 판).
    Notice(String),
    /// 사용자 확인이 필요하다: `text` 를 보여 주고 허락하면 `consent` 를 합쳐 다시 부른다.
    Ask { text: String, consent: Consent },
}

/// `PackHost::import_batch` 의 결과.
#[derive(Debug)]
pub enum BatchImport {
    /// 한 번에 물을 것(믿음·낮은 판·옛 팩 빼기) — 허락하면 `consent` 를 담아 같은 파일 목록으로 다시 부른다.
    Ask { text: String, consent: BatchConsent },
    /// 끝났다: `{lines:[{file, name, title, status, tools, replaced, superseded, reason}], removed:[{name, title, tools}], counts:{installed, unchanged, failed, removed}}`. 경로는 싣지 않는다.
    Done(Value),
}

/// 폴더 하나 안의 `.odpack` 파일(하위 폴더는 보지 않는다), 이름순. 많아도 `MAX_FOLDER_PACKS` 개까지만 — 실수로 큰 폴더를 골랐을 때 오래 걸리지 않게.
pub const MAX_FOLDER_PACKS: usize = 100;

pub fn odpacks_in(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|_| "폴더를 읽지 못했습니다".to_string())?
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("odpack")))
        .collect();
    found.sort();
    found.truncate(MAX_FOLDER_PACKS);
    Ok(found)
}

/// 팩에 든 것 가운데 스크립트가 든 것(교재·계산기 화면)을 알리는 줄.
fn contents_lines(books: bool, screens: bool) -> String {
    [(books, BOOKS_LINE), (screens, SCREENS_LINE)].iter().filter(|(on, _)| *on).map(|(_, line)| format!("\n{line}")).collect()
}

/// 묶음 확인 문구 하나 — 믿음·낮은 판·옛 팩 빼기를 한 창에 모아 보여 준다.
fn batch_ask_text(asks: &BatchAsks) -> String {
    let mut parts: Vec<String> = Vec::new();
    for t in &asks.trust {
        let books_line = contents_lines(t.books, t.screens);
        parts.push(format!(
            "{} 팩(계산 항목 {}개)은 처음 보는 만든 이(키 지문 {})가 서명했습니다.\n{SELF_USE_LINE}\n{CODE_RUNS_LINE}{books_line}\n이 만든 이를 믿고 받을까요?",
            t.packs.join("·"),
            t.tools,
            t.fingerprint
        ));
    }
    for o in &asks.older {
        parts.push(format!(
            "팩 {} 은 이미 더 새로운 판이 있습니다. 지금 {} (일련 {}) → 받을 {} (일련 {}) — 낮은 판으로 바꿀까요?",
            o.name, o.installed_version, o.installed_serial, o.incoming_version, o.incoming_serial
        ));
    }
    for r in &asks.remove {
        parts.push(format!("옛 팩 {} 를 빼고 새 팩 {} 개를 넣습니다. (옛 팩의 계산 항목 {}개는 새 팩에서 그대로 씁니다.)", r.name, r.by.len(), r.tools));
    }
    parts.join("\n\n")
}

fn batch_json(done: &BatchDone) -> Value {
    let (mut installed, mut unchanged, mut failed) = (0, 0, 0);
    let lines: Vec<Value> = done
        .lines
        .iter()
        .map(|l| match &l.outcome {
            Outcome::Installed { title, version, tools, replaced, superseded } => {
                installed += 1;
                json!({"file": l.file, "name": l.name, "title": title, "version": version, "status": "installed", "tools": tools, "replaced": replaced, "superseded": superseded})
            }
            Outcome::Unchanged(why) => {
                unchanged += 1;
                json!({"file": l.file, "name": l.name, "status": "unchanged", "reason": why})
            }
            Outcome::Failed(why) => {
                failed += 1;
                json!({"file": l.file, "name": l.name, "status": "failed", "reason": why, "detail": l.detail})
            }
        })
        .collect();
    let removed: Vec<Value> = done.removed.iter().map(|r| json!({"name": r.name, "title": r.title, "tools": r.tools})).collect();
    json!({"lines": lines, "removed": removed, "counts": {"installed": installed, "unchanged": unchanged, "failed": failed, "removed": removed.len()}})
}

fn ask_text(hold: &Hold) -> String {
    match hold {
        Hold::NeedsTrust { name, title, tools, fingerprint, books, screens } => {
            let books_line = contents_lines(*books, *screens);
            let shown = tools.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
            let more = if tools.len() > 5 { " …" } else { "" };
            format!(
                "'{title}' 팩({name}, 계산 항목 {}개: {shown}{more})은 처음 보는 만든 이(키 지문 {fingerprint})가 서명했습니다.\n\n{SELF_USE_LINE}\n{CODE_RUNS_LINE}{books_line}\n\n이 만든 이를 믿고 팩을 받을까요?",
                tools.len()
            )
        }
        Hold::NeedsOlder { name, installed_version, incoming_version, installed_serial, incoming_serial } => format!(
            "팩 {name} 은 이미 더 새로운 판이 있습니다.\n지금 {installed_version} (일련 {installed_serial}) → 받을 {incoming_version} (일련 {incoming_serial})\n\n낮은 판으로 바꿀까요?"
        ),
        Hold::NeedsReplace { replaced, .. } => {
            let names = replaced.iter().map(|r| r.name.as_str()).collect::<Vec<_>>().join("·");
            let tools: usize = replaced.iter().map(|r| r.tools).sum();
            format!("이 팩이 {names} 팩을 대신합니다.\n\n옛 팩의 계산 항목 {tools}개는 새 팩에서 그대로 쓰고, 옛 팩은 지워집니다.")
        }
        Hold::AlreadyInstalled { name, version } => format!("팩 {name} {version} 은 이미 있는 판입니다."),
    }
}

/// 팩 가져오기·목록·지우기의 앱 쪽 주인: 팩 폴더(`PackSet`)를 쥐고, 바뀔 때마다 열린 문서를 새 엔진으로 다시 계산한다.
/// 파일 고르기(대화상자)는 여기 없다 — pad-plugin 이 고른 경로만 `import_pack_file` 에 준다(경로는 웹을 오가지 않는다).
pub struct PackHost {
    packs: PackSet,
}

impl PackHost {
    /// 팩 폴더를 정한다(시작 정리 포함 — 앱이 이 폴더의 주인이다, 같은 폴더를 읽는 콘솔은 정리하지 않는다).
    pub fn new(store: PackStore) -> Self {
        let packs = PackSet::new(store);
        packs.sweep_leftovers();
        Self { packs }
    }

    /// 지금 팩 폴더의 정상 팩으로 만든 엔진(팩의 wasm 이 계산한다) — `Docs::set_selector` 에 건다.
    pub fn engine(&self) -> Arc<dyn SelectorEngine> {
        Arc::new(CachedSelector::new(self.packs.engine()))
    }

    /// 고른 `.odpack` 하나를 넣는다(서명 확인 → 풀기 → 바꿔 끼우기). 넣었으면 열린 문서를 다시 계산한다.
    /// 설치와 엔진 교체는 문서 잠금 하나 아래서 한다 — 계산도 같은 잠금에서 돌므로 옛 엔진 메타(단위)로 새 팩 코드를 부르는 틈이 없다.
    /// 잠금 순서는 늘 문서 → 셀렉터(보조·팩 폴더)다. shortcut: 풀기 동안 문서 조작이 잠깐 기다린다, 팩이 커서 거슬리면 세대 번호로 바꾼다.
    pub fn import_pack_file(&self, docs: &Shared, odpack: &Path, consent: Consent) -> Result<PackImport, String> {
        let mut docs = docs.lock().map_err(|_| LOCK_ERR.to_string())?;
        docs.bump_selector_gen(); // 문서 잠금 밖에서 도는 후보 작업이 바꿔 끼우는 사이의 새 팩 코드를 부르지 못하게(set_selector 가 끝에 또 올린다)
        match self.packs.install_pack(odpack, consent).map_err(|e| e.to_string())? {
            Ok(done) => {
                docs.set_selector(self.engine())?;
                let installed = json!({"name": done.name, "title": done.title, "version": done.version, "tools": done.tools, "replaced": done.replaced, "superseded": done.superseded});
                Ok(PackImport::Installed(installed))
            }
            Err(hold) => match hold.consent() {
                Some(consent) => Ok(PackImport::Ask { text: ask_text(&hold), consent }),
                None => Ok(PackImport::Notice(ask_text(&hold))),
            },
        }
    }

    /// 고른 `.odpack` 여러 개를 한 번에 넣는다. 파일마다 따로 확인하고(서명·pack_api), 틀린 파일은 그 줄만 실패로 남긴다.
    /// 풀기·대조는 문서 잠금 밖이고, 이름 바꾸기와 엔진 교체는 문서 잠금 하나 아래서 한다(`import_pack_file` 과 같은 까닭). 중간에 틀어지면 넣기 전으로 되돌아간다.
    pub fn import_batch(&self, docs: &Shared, odpacks: &[PathBuf], consent: &BatchConsent) -> Result<BatchImport, String> {
        let ready = match self.packs.batch_stage(odpacks, consent).map_err(|e| e.to_string())? {
            BatchPrep::Ask(asks) => return Ok(BatchImport::Ask { text: batch_ask_text(&asks), consent: asks.consent() }),
            BatchPrep::Ready(ready) => ready,
        };
        let mut docs = docs.lock().map_err(|_| LOCK_ERR.to_string())?;
        docs.bump_selector_gen();
        match self.packs.batch_commit(*ready).map_err(|e| e.to_string())? {
            BatchRun::Ask(asks) => Ok(BatchImport::Ask { text: batch_ask_text(&asks), consent: asks.consent() }), // 풀어 두는 사이 설치 상태가 바뀜
            BatchRun::Done(done) => {
                docs.set_selector(self.engine())?;
                Ok(BatchImport::Done(batch_json(&done)))
            }
        }
    }

    /// 이름들로 팩을 한 번에 지운다(하나라도 없으면 아무것도 지우지 않는다). 지운 뒤 열린 문서를 다시 계산한다.
    pub fn remove_many(&self, docs: &Shared, names: &[String]) -> Result<(), String> {
        let mut docs = docs.lock().map_err(|_| LOCK_ERR.to_string())?;
        docs.bump_selector_gen();
        let removed = self.packs.remove_packs(names);
        docs.set_selector(self.engine())?;
        removed.map_err(|e| e.to_string())
    }

    /// 설치된 팩 목록 `[{name, title, version, tools, state, signer}]`.
    pub fn list(&self) -> Result<Value, String> {
        Ok(Value::Array(self.packs.packs().into_iter().map(|p| PackInfo { state: public_state(&p.state), ..p }.to_json()).collect()))
    }

    /// 이름으로 지운다(경로는 받지 않는다). 지운 뒤 열린 문서를 다시 계산한다.
    pub fn remove(&self, docs: &Shared, name: &str) -> Result<(), String> {
        let mut docs = docs.lock().map_err(|_| LOCK_ERR.to_string())?;
        docs.bump_selector_gen();
        let removed = self.packs.remove_pack(name);
        docs.set_selector(self.engine())?;
        removed.map_err(|e| e.to_string())
    }

    /// 화면의 팩 안내용: `pack_of` = 설치된 팩이 든 도구 → 팩 이름(정상이 아닌 팩도 — 어느 팩이 필요한지는 안다)에 안 가져온 팩의 도구는 안에 든 안내 표로 채운 것, `installed` = 정상인 설치 팩 이름.
    pub fn summary(&self) -> Value {
        let scanned = self.packs.scan();
        let installed: Vec<&str> = scanned.iter().filter(|p| p.is_ok()).map(|p| p.name.as_str()).collect();
        json!({"pack_of": pack_names_with_known(&scanned), "installed": installed})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pad_sel::pack::ReplacedPack;

    #[test]
    fn edge_public_state_hides_paths_but_keeps_plain_reasons() {
        assert_eq!(public_state("정상"), "정상");
        assert_eq!(public_state("손상: 서명이 맞지 않음"), "손상: 서명이 맞지 않음");
        assert_eq!(public_state("손상: files: 내용 다름 app/tools/mini.py"), "손상: files: 내용 다름 app/tools/mini.py");
        for raw in [r"손상: C:\Users\kim\AppData\packs\MINI\pack.json: 찾을 수 없음", "손상: /home/kim/packs/MINI/pack.json: 없음"] {
            let shown = public_state(raw);
            assert!(shown.starts_with("손상") && !shown.contains("kim") && !shown.contains("pack.json"), "{shown}");
        }
    }

    #[test]
    fn replace_prompt_names_the_old_packs_in_one_short_line() {
        let pack = |name: &str, tools| ReplacedPack { name: name.into(), title: format!("{name} 카탈로그"), tools };
        let hold = Hold::NeedsReplace { name: "PARTS".into(), title: "부품".into(), serial: 1, replaced: vec![pack("THK", 12), pack("NSK", 10), pack("MISUMI", 8)] };
        let text = ask_text(&hold);
        assert!(text.starts_with("이 팩이 THK·NSK·MISUMI 팩을 대신합니다."), "{text}");
        assert!(text.contains("계산 항목 30개") && text.contains("옛 팩은 지워집니다"), "{text}");
        assert!(text.chars().count() < 100, "짧아야 한다: {}", text.chars().count());
    }

    #[test]
    fn regression_older_pack_prompt_shows_both_serials() {
        let hold = Hold::NeedsOlder { name: "THK".into(), installed_version: "v1".into(), incoming_version: "v1".into(), installed_serial: 7, incoming_serial: 5 };
        let text = ask_text(&hold);
        assert!(text.contains("v1 (일련 7) → 받을 v1 (일련 5)"), "{text}");
    }

}
