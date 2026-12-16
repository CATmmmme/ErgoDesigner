//! 앱 상태에 두는 지연 시작 셀렉터: 첫 계산 때 보조를 띄우고, 오류로 세션이 끝나면 다음 계산에서 새로 띄운다.
//! 설치된 팩은 보조를 띄울 때마다(첫 계산·재시작) 서명·files 를 다시 대조하고 정상인 팩만 보조에 `--pack` 으로 넘긴다.
use crate::pack::{
    Consent, Hold, Installed, LoadedPack, PackError, PackInfo, PackState, PackStore, Stage,
};
use crate::{Cancellation, Error, Manifest, Outcome, Session};
use serde_json::Value;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// 보조 시작(파이썬 + numpy 불러오기) 제한. P0 실측 시작 최대 8.3 s(spikes/pysel/evidence/summary.json startup_ms.max) 의 3배 이상 `[사용자 2026-11-08]`.
const INIT_TIMEOUT: Duration = Duration::from_secs(30);

/// 묶인 엔진 폴더 안의 경로(scripts/bundle_selector.py 산출 배치).
const MANIFEST: &str = "manifest.json";
const PYTHON: &str = "runtime/python.exe";
const SCRIPT: &str = "runtime/sidecar.py";
const STDERR_LOG: &str = "selector.stderr.log";

struct Engine {
    dir: PathBuf,
    log_dir: PathBuf,
    python: PathBuf,
    /// 파일 대조(`verify_files`)까지 통과한 manifest. 엔진 폴더마다 한 번만 읽고 대조한다.
    manifest: Option<Manifest>,
}

/// 엔진 목록에 정상 팩의 도구·카탈로그 지문을 더한 목록.
fn merged(base: &Manifest, packs: &[LoadedPack]) -> Manifest {
    let metas: Vec<_> = packs
        .iter()
        .filter(|p| p.is_ok())
        .filter_map(|p| p.meta.as_ref())
        .collect();
    base.with_packs(&metas)
}

/// 정상 팩을 모두 붙여 보조를 띄운다. 어긋나면(팩 하나 때문일 수 있다) 엔진만으로 띄운 뒤 팩을 하나씩 더해 보며
/// 어긋나게 하는 팩만 '손상' 으로 뺀다(엔진 도구와 다른 팩은 계속 쓴다). 엔진만으로도 안 되면 그 오류 그대로.
fn start_session(
    engine: &Engine,
    base: &Manifest,
    packs: &mut [LoadedPack],
    log: &File,
    cancel: &Cancellation,
) -> Result<Session, Error> {
    let attempt = |chosen: &[&LoadedPack]| -> Result<Session, Error> {
        let metas: Vec<_> = chosen.iter().filter_map(|p| p.meta.as_ref()).collect();
        let dirs: Vec<&Path> = chosen.iter().map(|p| p.dir.as_path()).collect();
        Session::start(
            &engine.python,
            &engine.dir.join(SCRIPT),
            &dirs,
            base.with_packs(&metas),
            log.try_clone()?,
            INIT_TIMEOUT,
            cancel,
        )
    };
    let ok: Vec<usize> = (0..packs.len()).filter(|&i| packs[i].is_ok()).collect();
    let all: Vec<&LoadedPack> = ok.iter().map(|&i| &packs[i]).collect();
    match attempt(&all) {
        Err(e) if !ok.is_empty() && !matches!(e, Error::Cancelled) => drop(e),
        done => return done,
    }
    let mut live = attempt(&[])?;
    let (mut kept, mut broken) = (Vec::new(), Vec::new());
    for &i in &ok {
        let trial: Vec<&LoadedPack> = kept.iter().chain([&i]).map(|&k| &packs[k]).collect();
        match attempt(&trial) {
            Ok(session) => {
                live = session;
                kept.push(i);
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => broken.push((i, e.to_string())),
        }
    }
    for (i, why) in broken {
        packs[i].state = PackState::Broken(format!("보조 시작 때 맞지 않아 뺌: {why}"));
    }
    Ok(live)
}

#[derive(Default)]
struct State {
    engine: Option<Engine>,
    session: Option<Session>,
    /// 팩 폴더. `configure` 로 엔진이 바뀌어도 그대로다.
    packs: Option<PackStore>,
    /// 팩 대조 결과 캐시. 설치·지우기·`reload` 때 비운다.
    loaded: Option<Vec<LoadedPack>>,
}

/// 보조 한 개를 앱이 나눠 쓴다. 요청은 한 번에 하나씩(보조 프로토콜이 한 줄 요청·한 줄 응답)이라 계산 중에는 다른 계산이 기다린다.
#[derive(Default)]
pub struct Selector {
    state: Mutex<State>,
    /// `shutdown` 이 세우는 신호 — 잠금을 쥔 채 init·계산을 기다리는 호출이 바로 물러나게 한다.
    stop: Cancellation,
}

impl Selector {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 엔진 폴더(manifest.json·runtime/)와 보조 stderr 로그 폴더를 정한다. 파일은 첫 계산 때 읽는다.
    pub fn configure(&self, engine_dir: &Path, log_dir: &Path) {
        let mut state = self.state();
        state.session = None; // 이전 엔진의 보조는 Drop 으로 끝난다
        state.loaded = None;
        state.engine = Some(Engine {
            dir: engine_dir.into(),
            log_dir: log_dir.into(),
            python: engine_dir.join(PYTHON),
            manifest: None,
        });
    }

    /// 팩 폴더를 정한다. 시작 정리(`PackStore::cleanup`: `.staging-*` 지움·`.old-*` 되돌림)도 여기서 한다.
    pub fn set_packs(&self, store: PackStore) {
        store.cleanup();
        let mut state = self.state();
        state.session = None;
        state.loaded = None;
        state.packs = Some(store);
    }

    /// 묶음의 `runtime/python.exe` 대신 다른 파이썬으로 보조를 띄운다(시험·개발용 — 가짜 보조를 파이썬 하나로 돌릴 때). `configure` 뒤에 부른다.
    pub fn use_python(&self, python: &Path) {
        if let Some(engine) = self.state().engine.as_mut() {
            engine.python = python.into();
        }
    }

    /// 보조를 끄고 팩 대조 결과를 비운다. 다음 계산이 새 팩 목록으로 보조를 다시 띄운다(잠금 안에서).
    pub fn reload(&self) {
        let mut state = self.state();
        state.session = None;
        state.loaded = None;
    }

    /// 목록에 없는 도구는 보조를 띄우지 않고 `Unsupported`. 오류(시간 초과·깨진 응답·init 불일치)면 세션을 버리고 오류를 낸다.
    /// 처음 한 번은 묶음 파일을 manifest 와 대조한다(누락·변경이면 `Mismatch` 에 파일 이름).
    pub fn calc(
        &self,
        tool: &str,
        input: Value,
        timeout: Duration,
        cancel: &Cancellation,
    ) -> Result<Outcome, Error> {
        let cancel = cancel.either(&self.stop);
        let mut state = self.state();
        let State {
            engine,
            session,
            packs,
            loaded,
        } = &mut *state;
        let engine = engine.as_mut().ok_or(Error::NotConfigured)?;
        if engine.manifest.is_none() {
            let manifest = Manifest::load(&engine.dir.join(MANIFEST))?;
            manifest.verify_files(&engine.dir)?;
            engine.manifest = Some(manifest);
        }
        let base = engine.manifest.clone().ok_or(Error::NotConfigured)?;
        let restart = session.as_ref().is_none_or(Session::is_closed);
        if let Some(store) = packs.as_ref() {
            // 보조를 띄울 때마다(첫 계산·재시작) 서명·files 를 다시 대조한다. 깨진 팩은 그 팩만 빼고 계속한다(목록에는 '손상' 으로 남는다).
            if restart || loaded.is_none() {
                *loaded = Some(store.scan(&base));
            }
        }
        let scanned = loaded.get_or_insert_with(Vec::new);
        if !merged(&base, scanned).supports(tool) {
            return Ok(Outcome::Unsupported);
        }
        if restart {
            std::fs::create_dir_all(&engine.log_dir)?;
            let log = File::create(engine.log_dir.join(STDERR_LOG))?;
            *session = Some(start_session(engine, &base, scanned, &log, &cancel)?);
            // 팩 하나가 init 을 어긋나게 해 빠졌을 수 있다 — 빠진 팩의 도구면 보조는 그대로 두고 지원 안 함으로 답한다.
            if !merged(&base, scanned).supports(tool) {
                return Ok(Outcome::Unsupported);
            }
        }
        let Some(live) = session.as_mut() else {
            return Err(Error::Closed);
        };
        let outcome = live.calc(tool, input, timeout, &cancel);
        if outcome.is_err() {
            *session = None;
        }
        outcome
    }

    /// 엔진 manifest(파일 대조 없이 읽기만)와 팩 폴더. 팩 목록·설치에 쓴다.
    fn pack_context(&self) -> Result<(PackStore, Manifest), PackError> {
        let state = self.state();
        let (Some(engine), Some(store)) = (state.engine.as_ref(), state.packs.as_ref()) else {
            return Err(PackError::NotConfigured);
        };
        let manifest = match &engine.manifest {
            Some(m) => m.clone(),
            None => Manifest::load(&engine.dir.join(MANIFEST))
                .map_err(|e| PackError::Io(e.to_string()))?,
        };
        Ok((store.clone(), manifest))
    }

    /// 설치된 팩 목록(서명·files 를 대조한 결과, 설치·지우기·`reload` 전까지 캐시).
    pub fn packs(&self) -> Result<Vec<PackInfo>, PackError> {
        let (store, manifest) = self.pack_context()?;
        let mut state = self.state();
        let scanned = state.loaded.get_or_insert_with(|| store.scan(&manifest));
        Ok(scanned.iter().map(LoadedPack::info).collect())
    }

    /// 팩 가져오기: 확인·풀기는 잠금 밖에서(오래 걸려도 계산을 막지 않는다), 바꿔 끼우기만 잠금 안에서 보조를 끈 뒤 한다.
    /// 사용자 확인이 필요하면 `Err(Hold)` — 확인을 `Consent` 에 담아 다시 부른다.
    pub fn install_pack(
        &self,
        odpack: &Path,
        consent: Consent,
    ) -> Result<Result<Installed, Hold>, PackError> {
        let (store, manifest) = self.pack_context()?;
        let staged = match store.stage(odpack, &manifest, consent)? {
            Stage::Ready(staged) => staged,
            Stage::Hold(hold) => return Ok(Err(hold)),
        };
        let mut state = self.state();
        state.session = None; // 열린 파일을 놓아야 폴더 이름을 바꿀 수 있다
        state.loaded = None;
        staged.commit() // 설치 상태는 이 잠금 안에서 다시 판단한다(풀기 사이에 다른 설치가 있었을 수 있다)
    }

    /// 이름으로 팩 지우기(경로는 받지 않는다). 보조를 끄고 지우며 다음 계산이 새 목록으로 다시 띄운다.
    pub fn remove_pack(&self, name: &str) -> Result<(), PackError> {
        let (store, _) = self.pack_context()?;
        let mut state = self.state();
        state.session = None;
        state.loaded = None;
        store.remove(name)
    }

    /// 앱 종료 때 보조를 끈다. 앱이 먼저 죽어도 Job Object 가 끝낸다.
    /// 시작·계산을 기다리는 중이어도 신호로 먼저 물러나게 한 뒤 잠금을 얻는다.
    pub fn shutdown(&self) {
        self.stop.cancel();
        let mut state = self.state();
        state.session = None;
        self.stop.reset();
    }

    /// 보조가 떠 있으면 그 프로세스 id(시험·진단용).
    pub fn pid(&self) -> Option<u32> {
        self.state().session.as_ref().map(|s| s.client().pid())
    }
}
