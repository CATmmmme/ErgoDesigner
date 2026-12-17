//! 뜻으로 찾기(R0740, 사용자 2026-12-10 "기기 안 임베딩 — 노트·패드·허브 전부, 모델은 설치 파일에 포함") — 한 곳에서 찾기(`search.rs`)에 '낱말은 달라도 뜻이 가까운 글'을 더한다.
//! 모델: `minishlab/blink-multilingual-64M-int8` 의 어휘 가지치기판(정적 임베딩 256차원, MIT) — 파일 셋(`embed-model.json` 의 크기·sha256 과 맞아야 적재된다).
//! 실행기: `model2vec-rs`(local-only — 받기 코드 없음).
//! 규칙:
//! - **적재는 처음 쓸 때**(찾기 탭 열기·첫 질문) — 앱 시작에는 안 올린다. 한 번 올리면 프로세스가 끝날 때까지 쥔다(약 70~120 MB).
//! - **색인은 메모리에만**(디스크에 안 쓴다 — 스키마·무효화·동기화 충돌이 없다). 글을 (앱, id) 단위 문서로 보고 서명(`stamp`)이 같으면 다시 안 만든다. 문서마다 글을 덩이(≤ 400자)로 나눠 제목을 앞에 붙여 벡터 하나씩.
//! - **시간 상한**: 찾기 한 번이 색인에 쓰는 시간은 `budget` 까지(넘으면 만든 데까지로 찾고 `partial`). 다음 찾기가 이어서 만든다. 찾기 탭을 열 때 뒤에서 같은 일을 먼저 해 둔다(`warm`).
//! - 글자 찾기와 섞기·표지는 [`mix`] — 두 쪽의 상위 50 을 질의마다 min-max 로 맞춰 `0.7·뜻 + 0.3·글자`, 뜻만으로 올라오는 것은 코사인 0.30 이상일 때만([`MIN_COS`]). 시작값이다(실자료로 다시 잰다).
//! - 사내 자료(허브 도면 색인)는 글감에 없다. 진짜 노트·패드·허브 글은 이 기기 안에서만 벡터가 되고 어디로도 안 나간다(네트워크 코드 없음).
//!
//! shortcut: 정적 모델이라 어순·문맥을 못 본다(낱말 주머니). 한국어 실자료 품질이 모자라면 `ort`+e5-small int8 로 올린다(report §6-9).
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, TryLockError},
    time::{Duration, Instant},
};

// ---- 모델 ---------------------------------------------------------------------------------------

/// 모델 파일 목록과 sha256(셋) — 빌드 때 가져오는 자리와 같은 값이다(`scripts/embed_model.py check`).
pub const MANIFEST: &str = include_str!("../embed-model.json");
/// 시험·개발용으로 모델 폴더를 직접 가리킨다(그래도 sha256 은 맞아야 한다)
pub const ENV_MODEL_DIR: &str = "ERGO_EMBED_MODEL";
pub const MODEL_DIR_NAME: &str = "blink-v1";

pub trait Encoder: Send + Sync {
    /// 글마다 벡터 하나(길이 같음). 모델이 정규화하지만 부르는 쪽이 다시 한 번 맞춘다.
    fn encode(&self, texts: &[String]) -> Vec<Vec<f32>>;
}

struct Blink(model2vec_rs::model::StaticModel);

impl Encoder for Blink {
    fn encode(&self, texts: &[String]) -> Vec<Vec<f32>> {
        self.0.encode(texts)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSpec {
    pub name: String,
    pub bytes: u64,
    pub sha256: String,
}

/// `embed-model.json` 의 파일 목록
pub fn manifest_files() -> Vec<FileSpec> {
    let v: Value = serde_json::from_str(MANIFEST).unwrap_or(Value::Null);
    v["files"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|f| Some(FileSpec { name: f["name"].as_str()?.to_string(), bytes: f["bytes"].as_u64()?, sha256: f["sha256"].as_str()?.to_lowercase() }))
                .collect()
        })
        .unwrap_or_default()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// 폴더의 모델 파일 셋을 읽어 크기·sha256 을 맞춰 본다(읽은 바이트를 그대로 쓰므로 확인과 적재 사이에 바뀔 틈이 없다). 이름 → 바이트.
pub fn read_verified(dir: &Path) -> Result<HashMap<String, Vec<u8>>, String> {
    read_verified_with(dir, manifest_files())
}

fn read_verified_with(dir: &Path, specs: Vec<FileSpec>) -> Result<HashMap<String, Vec<u8>>, String> {
    if specs.is_empty() {
        return Err("embed-model.json 을 읽지 못했어요".into());
    }
    let mut out = HashMap::new();
    for s in specs {
        let p = dir.join(&s.name);
        let bytes = std::fs::read(&p).map_err(|e| format!("{} 를 읽지 못했어요: {e}", p.display()))?;
        check_file(&s, &p.display().to_string(), &bytes)?;
        out.insert(s.name, bytes);
    }
    Ok(out)
}

/// 파일 하나의 크기·sha256 을 맞춰 본다. `shown` 은 오류 글에 쓸 이름(경로 또는 자산 이름).
fn check_file(spec: &FileSpec, shown: &str, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 != spec.bytes {
        return Err(format!("{shown} 의 크기가 달라요({} B, 기대 {} B)", bytes.len(), spec.bytes));
    }
    if sha256_hex(bytes) != spec.sha256 {
        return Err(format!("{shown} 의 sha256 이 달라요(모델 파일이 바뀌었거나 깨졌어요)"));
    }
    Ok(())
}

/// 이미 읽은 바이트 셋(이름 → 바이트)이 매니페스트와 맞는지 보고 모델을 올린다 — 폴더가 아닌 곳(안드로이드 APK 자산, R0748)에서 읽은 바이트용. 확인과 적재가 같은 바이트를 쓴다.
#[cfg_attr(not(mobile), allow(dead_code))] // 폰(안드로이드)만 부른다
pub fn load_model_from_files(mut files: HashMap<String, Vec<u8>>) -> Result<Arc<dyn Encoder>, String> {
    let specs = manifest_files();
    if specs.is_empty() {
        return Err("embed-model.json 을 읽지 못했어요".into());
    }
    for s in &specs {
        let bytes = files.get(&s.name).ok_or_else(|| format!("{} 가 없어요", s.name))?;
        check_file(s, &s.name, bytes)?;
    }
    build_blink(&mut files)
}

fn build_blink(f: &mut HashMap<String, Vec<u8>>) -> Result<Arc<dyn Encoder>, String> {
    let (tok, model, cfg) = (f.remove("tokenizer.json"), f.remove("model.safetensors"), f.remove("config.json"));
    let (Some(tok), Some(model), Some(cfg)) = (tok, model, cfg) else { return Err("embed-model.json 의 파일 이름이 tokenizer.json·model.safetensors·config.json 이 아니에요".into()) };
    let m = model2vec_rs::model::StaticModel::from_bytes(tok, model, cfg, None).map_err(|e| format!("모델을 올리지 못했어요: {e}"))?;
    Ok(Arc::new(Blink(m)))
}

/// 모델 폴더 후보(앞이 먼저): 환경변수 → 설치 폴더의 `models/blink-v1`(실행 파일 폴더의 형제 — 자기 업데이트가 `designer\` 만 바꾸므로 모델은 그대로) → 실행 파일 옆 `models/blink-v1`(압축판·시험) → 상태 폴더 `models/blink-v1`
pub fn model_candidates(exe: Option<&Path>, state_dir: &Path) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some(e) = std::env::var_os(ENV_MODEL_DIR).filter(|e| !e.is_empty()) {
        v.push(PathBuf::from(e));
    }
    if let Some(dir) = exe.and_then(Path::parent) {
        if let Some(up) = dir.parent() {
            v.push(up.join("models").join(MODEL_DIR_NAME));
        }
        v.push(dir.join("models").join(MODEL_DIR_NAME));
    }
    v.push(state_dir.join("models").join(MODEL_DIR_NAME));
    v
}

/// 후보 폴더를 차례로 보아 처음 맞는 것으로 모델을 올린다. 없으면 까닭(어디를 봤는지)을 돌려준다.
pub fn load_model(dirs: &[PathBuf]) -> Result<Arc<dyn Encoder>, String> {
    let mut why = vec![];
    for d in dirs {
        if !d.is_dir() {
            continue;
        }
        match read_verified(d) {
            Ok(mut f) => return build_blink(&mut f),
            Err(e) => why.push(e),
        }
    }
    // 화면에는 짧은 말만(사용자 폴더 경로를 안 보인다) — 자세한 까닭은 표준 오류에만 적는다
    if why.is_empty() {
        eprintln!("[ErgoDesigner] 뜻으로 찾기 모델 없음 — 본 곳: {}", dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(" · "));
        Err("뜻으로 찾기 모델이 없어요 — 앱을 켤 때나 업데이트할 때 받아요".into())
    } else {
        eprintln!("[ErgoDesigner] 뜻으로 찾기 모델을 쓸 수 없음 — {}", why.join(" / "));
        Err("뜻으로 찾기 모델이 맞지 않아요 — 앱을 켤 때나 업데이트할 때 다시 받아요".into())
    }
}

// ---- 업데이트 때 모델 받기 ----------------------------------------------------------------------

/// `embed-model.json` 의 `asset` 이름 — 릴리스에 따로 올리는 모델 zip(`ergo-model-blink-v1.zip`, 세 파일이 최상위에 든다). 업데이트 zip 에는 안 싣는다(R0740 결함 찾기 3).
/// zip 바이트의 크기·sha256 은 적지 않는다(만드는 쪽 zlib 판에 묶이므로) — 풀어 낸 세 파일의 크기·sha256(`files`)만 맞춰 본다.
pub fn manifest_asset_name() -> Option<String> {
    let v: Value = serde_json::from_str(MANIFEST).ok()?;
    v["asset"]["name"].as_str().map(str::to_string)
}

/// 설치 폴더(`…\Ergo\designer`)의 옆 모델 자리 `…\Ergo\models\blink-v1`
pub fn install_model_dir(install_dir: &Path) -> Option<PathBuf> {
    Some(install_dir.parent()?.join("models").join(MODEL_DIR_NAME))
}

/// 설치기가 설치 폴더에 남기는 표지 — 이 파일이 없는 곳(업데이트 zip 을 아무 데나 푼 경우)에는 모델을 놓지 않는다
pub const INSTALL_MARK: &str = "files.lst";

#[derive(Debug, PartialEq, Eq)]
pub enum ModelFetch {
    /// 이미 있고 해시가 맞다
    Present,
    /// 새로 놓았다
    Placed,
    /// 받을 자산이 없다(업데이트 zip 옆·GitHub 릴리스) — 다음에 다시 본다
    NoAsset,
    /// 설치기가 깐 설치 폴더가 아니다(표지 파일이 없다) — 아무것도 놓지 않았다
    NotInstalled,
}

/// 자기 업데이트가 부른다: `models\blink-v1` 이 없거나 해시가 다를 때만, 업데이트 zip(`update_zip`)과 같은 폴더의 모델 zip 을 읽어
/// 풀어 낸 세 파일의 크기·sha256 을 맞춰 본 뒤 자리에 놓는다. 어느 단계든 어긋나면 아무것도 바꾸지 않고 오류(업데이트 자체는 막지 않는다 — 부르는 쪽이 적고 넘어간다).
/// 확인 폴더(`update_dir`)를 쓰는 설치의 길 — 폴더는 읽기만 한다. 자산은 릴리스 때 리더가 업데이트 zip 옆에 둔다. GitHub 를 쓰는 설치는 [`ensure_model_by`].
pub fn ensure_model_from(update_zip: &Path, install_dir: &Path) -> Result<ModelFetch, String> {
    let Some(name) = manifest_asset_name() else { return Err("embed-model.json 에 모델 자산(asset)이 없어요".into()) };
    ensure_model_with(update_zip, install_dir, &manifest_files(), &name)
}

/// [`ensure_model_from`] 과 같되 모델 zip 을 `find(자산 이름)` 이 가져온다 — 모델이 없거나 틀릴 때만 부른다. `None` 이면 자산이 없는 것.
pub fn ensure_model_by(install_dir: &Path, find: impl FnOnce(&str) -> Result<Option<PathBuf>, String>) -> Result<ModelFetch, String> {
    let name = manifest_asset_name().ok_or("embed-model.json 에 모델 자산(asset)이 없어요")?;
    place_model(install_dir, &manifest_files(), &name, || find(&name))
}

fn ensure_model_with(update_zip: &Path, install_dir: &Path, files: &[FileSpec], asset_name: &str) -> Result<ModelFetch, String> {
    place_model(install_dir, files, asset_name, || {
        let path = update_zip.parent().ok_or("업데이트 zip 의 폴더를 못 찾았어요")?.join(asset_name);
        Ok(path.is_file().then_some(path))
    })
}

fn place_model(install_dir: &Path, files: &[FileSpec], asset_name: &str, find: impl FnOnce() -> Result<Option<PathBuf>, String>) -> Result<ModelFetch, String> {
    let target = install_model_dir(install_dir).ok_or("설치 폴더의 윗 폴더를 못 찾았어요")?;
    let parent = target.parent().ok_or("모델 자리의 윗 폴더가 없어요")?;
    let root = parent.parent().ok_or("설치 폴더의 윗 폴더를 못 찾았어요")?;
    if !root.join(INSTALL_MARK).is_file() {
        return Ok(ModelFetch::NotInstalled);
    }
    if read_verified_with(&target, files.to_vec()).is_ok() {
        return Ok(ModelFetch::Present);
    }
    let Some(path) = find()? else { return Ok(ModelFetch::NoAsset) };
    // 크기는 풀어 낸 파일 합에 조금 더한 값까지만 받는다(이미 압축된 가중치라 zip 은 그보다 크지 않다) — 엉뚱한 큰 파일을 읽지 않게
    let len = std::fs::metadata(&path).map_err(|e| format!("{asset_name} 를 못 읽었어요: {e}"))?.len();
    let cap = files.iter().map(|f| f.bytes).sum::<u64>() + 4 * 1024 * 1024;
    if len > cap {
        return Err(format!("{asset_name} 가 너무 커요({len} B)"));
    }
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&path).map_err(|e| format!("{asset_name} 를 못 읽었어요: {e}"))?).map_err(|e| format!("{asset_name} 를 못 열었어요: {e}"))?;
    let part = parent.join(format!(".{MODEL_DIR_NAME}.part"));
    let old = parent.join(format!(".{MODEL_DIR_NAME}.old"));
    let _ = std::fs::remove_dir_all(&part);
    std::fs::create_dir_all(&part).map_err(|e| {
        let _ = std::fs::remove_dir_all(&part);
        format!("{} 를 못 만들었어요: {e}", part.display())
    })?;
    // 풀기 → 확인 → 바꿔 놓기. 어느 단계가 실패해도 아래에서 임시 폴더(.part)를 치운다
    let mut place = || -> Result<(), String> {
        use std::io::Read;
        for f in files {
            let entry = zip.by_name(&f.name).map_err(|e| format!("모델 zip 에 {} 가 없어요: {e}", f.name))?;
            let mut buf = Vec::with_capacity(f.bytes as usize);
            entry.take(f.bytes + 1).read_to_end(&mut buf).map_err(|e| format!("{} 를 풀지 못했어요: {e}", f.name))?;
            std::fs::write(part.join(&f.name), &buf).map_err(|e| format!("{} 를 쓰지 못했어요: {e}", f.name))?;
        }
        read_verified_with(&part, files.to_vec())?;
        // 옛 폴더(해시가 달랐던 것)는 옆으로 치웠다가 새 것이 자리 잡으면 지운다 — 도중에 실패하면 옛 것을 되돌린다
        let _ = std::fs::remove_dir_all(&old);
        let had = target.exists();
        if had {
            std::fs::rename(&target, &old).map_err(|e| format!("옛 모델 폴더를 치우지 못했어요: {e}"))?;
        }
        if let Err(e) = std::fs::rename(&part, &target) {
            if had {
                let _ = std::fs::rename(&old, &target);
            }
            return Err(format!("모델 폴더를 놓지 못했어요: {e}"));
        }
        let _ = std::fs::remove_dir_all(&old);
        Ok(())
    };
    let r = place();
    let _ = std::fs::remove_dir_all(&part); // 놓았으면 이미 없다 — 실패했으면 여기서 치운다
    r.map(|()| ModelFetch::Placed)
}

static ENGINE: Mutex<Option<Arc<dyn Encoder>>> = Mutex::new(None);
/// 모델 올리기가 실패한 때의 폴더 지문(파일 이름·크기·수정 시각)과 그 까닭 — 지문이 같으면 해시를 다시 읽지 않고 같은 까닭을 낸다(R0747 결함 14).
/// 모델 파일을 넣거나 바꾸면 지문이 달라져 바로 다시 시도한다.
type Fingerprint = Vec<(PathBuf, u64, Option<std::time::SystemTime>, u64)>;
static FAILED: Mutex<Option<(Fingerprint, String)>> = Mutex::new(None);

/// 폴더 안 파일마다 (경로, 크기, 수정 시각, 앞 4 KB 해시) — 수정 시각을 보존한 복사(`cp -p`)로 같은 크기의 다른 모델을 넣어도 앞머리가 달라 알아본다(R0747 2회차 5)
fn dirs_fingerprint(dirs: &[PathBuf]) -> Fingerprint {
    let mut out = vec![];
    for d in dirs.iter().filter(|d| d.is_dir()) {
        let mut names: Vec<_> = std::fs::read_dir(d).into_iter().flatten().flatten().collect();
        names.sort_by_key(|e| e.file_name());
        for e in names {
            if let Ok(m) = e.metadata() {
                let mut head = [0u8; 4096];
                let n = std::fs::File::open(e.path()).and_then(|mut f| std::io::Read::read(&mut f, &mut head)).unwrap_or(0);
                out.push((e.path(), m.len(), m.modified().ok(), fnv64(&[&head[..n]])));
            }
        }
    }
    out
}

/// 프로세스 안에서 한 번만 올린다(올리는 동안 다른 호출은 기다린다). 실패는 쥐지 않되, 폴더가 그대로면(지문 같음) 같은 까닭을 바로 돌려준다 — 모델 파일을 넣고 다시 찾으면 된다.
pub fn engine(dirs: &[PathBuf]) -> Result<Arc<dyn Encoder>, String> {
    let mut g = ENGINE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = g.as_ref() {
        return Ok(e.clone());
    }
    let fp = dirs_fingerprint(dirs);
    if let Some((f, why)) = FAILED.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if *f == fp {
            return Err(why.clone());
        }
    }
    match load_model(dirs) {
        Ok(e) => {
            *g = Some(e.clone());
            Ok(e)
        }
        Err(why) => {
            *FAILED.lock().unwrap_or_else(|e| e.into_inner()) = Some((fp, why.clone()));
            Err(why)
        }
    }
}

// ---- 덩이 나누기 --------------------------------------------------------------------------------

/// 덩이 하나의 글자 수 상한 · 같은 자리(anchor)가 아니어도 이만큼 못 채웠으면 다음 글과 합친다
pub const CHUNK_CHARS: usize = 400;
const MIN_CHUNK: usize = 60;
/// 문서 하나에서 보는 글자 수·덩이 수 상한(거대한 파일이 색인을 키우지 않게). shortcut: 앞부분만 본다, 긴 문서를 자주 찾으면 올린다
pub const MAX_DOC_CHARS: usize = 20_000;
pub const MAX_CHUNKS_PER_DOC: usize = 200;   // 글자 수 상한(MAX_DOC_CHARS)이 먼저 걸리도록 넉넉히 — 60 이면 짧은 문단 노트가 2만 자 전에 잘렸다(R0747 결함 1)
/// 색인 전체 덩이 수 상한(f32 256차원 5만 개 ≈ 51 MB). 넘으면 거기서 멈추고 '일부만'
pub const MAX_CHUNKS: usize = 50_000;
/// 결과 줄에 보일 발췌 글자 수
const SNIPPET_CHARS: usize = 90;
/// 덩이에 글자·숫자가 이만큼은 있어야 한다(`a+b` 같은 토막은 벡터가 잡음이다)
const MIN_ALNUM: usize = 4;

/// 문서 안 글 한 토막과 그 자리(패드 영역 id 등, 없으면 None)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unit {
    pub anchor: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub anchor: Option<String>,
    pub text: String,
}

/// 줄 하나가 `max` 글자를 넘으면 공백·문장부호 근처에서 잘라 조각들로(없으면 그냥 `max` 글자)
fn split_long(line: &str, max: usize) -> Vec<&str> {
    let mut out = vec![];
    let mut rest = line;
    while rest.chars().count() > max {
        let cut_at = |n: usize| rest.char_indices().nth(n).map_or(rest.len(), |(i, _)| i);
        let window_end = cut_at(max);
        let low = cut_at(max * 3 / 4);
        let cut = rest[low..window_end].rfind(|c: char| c.is_whitespace() || ".!?;,)。".contains(c)).map_or(window_end, |i| {
            let at = low + i;
            at + rest[at..].chars().next().map_or(0, char::len_utf8)
        });
        let (head, tail) = rest.split_at(cut);
        out.push(head.trim());
        rest = tail.trim_start();
    }
    if !rest.trim().is_empty() {
        out.push(rest.trim());
    }
    out
}

/// 글 토막들을 덩이로 묶는다: 줄 단위로 `CHUNK_CHARS` 까지 채우고, 자리가 바뀌는 곳에서는 이미 `MIN_CHUNK` 자 넘게 찼으면 끊는다(자리가 다른 두 토막이 한 덩이에 섞이지 않게 — 섞이면 앞 토막 자리로만 연결된다).
pub fn chunk(units: &[Unit]) -> Vec<Piece> {
    chunk_with(units, MAX_DOC_CHARS, MAX_CHUNKS_PER_DOC)
}

/// [`chunk`] 의 상한을 부르는 쪽이 정한다 — 앱 안 찾기(Ctrl+F)는 지금 문서 하나만 보므로 색인보다 넉넉히 본다
pub fn chunk_with(units: &[Unit], max_chars: usize, max_chunks: usize) -> Vec<Piece> {
    let mut out: Vec<Piece> = vec![];
    let (mut cur, mut cur_len, mut cur_anchor): (String, usize, Option<String>) = (String::new(), 0, None);
    let mut used = 0usize;
    let mut flush = |cur: &mut String, cur_len: &mut usize, anchor: &Option<String>| {
        if !cur.is_empty() {
            out.push(Piece { anchor: anchor.clone(), text: std::mem::take(cur) });
        }
        *cur_len = 0;
    };
    'all: for u in units {
        if cur_len >= MIN_CHUNK && u.anchor != cur_anchor {
            flush(&mut cur, &mut cur_len, &cur_anchor);
        }
        for line in u.text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            for seg in split_long(line, CHUNK_CHARS) {
                let n = seg.chars().count();
                if used + n > max_chars {
                    break 'all;
                }
                used += n;
                if cur_len > 0 && cur_len + 1 + n > CHUNK_CHARS {
                    flush(&mut cur, &mut cur_len, &cur_anchor);
                }
                if cur.is_empty() {
                    cur_anchor = u.anchor.clone();
                } else {
                    cur.push('\n');
                    cur_len += 1;
                }
                cur.push_str(seg);
                cur_len += n;
            }
        }
    }
    flush(&mut cur, &mut cur_len, &cur_anchor);
    out.retain(|p| p.text.chars().filter(|c| c.is_alphanumeric()).count() >= MIN_ALNUM);
    out.truncate(max_chunks);
    out
}

/// 덩이의 발췌 한 줄: 첫 줄(마크다운 머리표 `#` 뗌), 공백 하나로, `SNIPPET_CHARS` 자
pub fn snippet_of(text: &str) -> String {
    let line = text.lines().map(|l| l.trim().trim_start_matches('#').trim()).find(|l| !l.is_empty()).unwrap_or("");
    let flat: String = line.split_whitespace().collect::<Vec<_>>().join(" ");
    match flat.char_indices().nth(SNIPPET_CHARS) {
        None => flat,
        Some((i, _)) => format!("{}…", &flat[..i]),
    }
}

/// 글을 문단(빈 줄로 갈린 덩어리)별 토막으로 — 자리(anchor)는 문단 첫 줄의 줄 번호(0부터, `first_line` 만큼 더함)다.
/// 덩이가 문단 경계에서 끊기게 하고, 뜻으로 찾은 덩이가 어느 줄인지 알리는 데 쓴다(노트 찾기·앱 안 찾기).
pub fn paragraph_units(text: &str, first_line: usize) -> Vec<Unit> {
    let mut out: Vec<Unit> = vec![];
    let mut cur: Option<(usize, String)> = None;
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            if let Some((at, t)) = cur.take() {
                out.push(Unit { anchor: Some((first_line + at).to_string()), text: t });
            }
            continue;
        }
        match cur.as_mut() {
            Some((_, t)) => {
                t.push('\n');
                t.push_str(line);
            }
            None => cur = Some((i, line.to_string())),
        }
    }
    if let Some((at, t)) = cur {
        out.push(Unit { anchor: Some((first_line + at).to_string()), text: t });
    }
    out
}

/// 문단들을 이웃과 이어 `CHUNK_CHARS` 가까이 채운 묶음들(R0747 결함 1) — 묶음마다 문단(자리=줄 번호) 목록. 문단마다 덩이가 끊기면
/// 짧은 문단 노트는 덩이 상한(200)에 닿아 뒷부분이 색인에서 빠졌다.
pub fn pack_paragraphs(text: &str, first_line: usize) -> Vec<Vec<Unit>> {
    let mut out: Vec<(Vec<Unit>, usize)> = vec![];
    for u in paragraph_units(text, first_line) {
        let n = u.text.chars().count();
        match out.last_mut() {
            Some((last, len)) if *len + 1 + n <= CHUNK_CHARS => {
                last.push(u);
                *len += 1 + n;
            }
            _ => out.push((vec![u], n)),
        }
    }
    out.into_iter().map(|(p, _)| p).collect()
}

/// 색인용 문단 토막: [`pack_paragraphs`] 의 묶음마다 한 토막(글은 문단을 줄바꿈으로 이은 것). 색인의 자리는 묶음 첫 문단의 줄 번호다 —
/// 어느 문단이 맞았는지는 찾을 때 [`best_paragraph_in_pack`] 이 묶음 안에서 다시 가른다.
pub fn packed_paragraph_units(text: &str, first_line: usize) -> Vec<Unit> {
    pack_paragraphs(text, first_line)
        .into_iter()
        .map(|p| Unit { anchor: p[0].anchor.clone(), text: p.iter().map(|u| u.text.as_str()).collect::<Vec<_>>().join("\n") })
        .collect()
}

/// 색인이 알려 준 묶음 자리(`anchor`)의 묶음 안에서 질문과 가장 가까운 문단 — 묶음 첫 줄이 아니라 맞은 문단 자리로 열게 한다(R0747 2회차 1).
/// 묶음이 문단 하나이거나 자리가 없으면(글이 바뀐 뒤) None — 부르는 쪽이 색인 값을 그대로 쓴다. 문턱 없이 가장 큰 코사인을 고른다(묶음이 이미 맞았다).
pub fn best_paragraph_in_pack(enc: &dyn Encoder, q: &str, text: &str, first_line: usize, anchor: &str) -> Option<Unit> {
    let pack = pack_paragraphs(text, first_line).into_iter().find(|p| p[0].anchor.as_deref() == Some(anchor))?;
    if pack.len() < 2 {
        return None;
    }
    let mut qv = enc.encode(&[q.trim().to_string()]).into_iter().next()?;
    if !normalize(&mut qv) {
        return None;
    }
    let texts: Vec<String> = pack.iter().map(|u| u.text.clone()).collect();
    let mut best: Option<(usize, f32)> = None;
    for (i, mut v) in enc.encode(&texts).into_iter().enumerate() {
        if normalize(&mut v) {
            let cos: f32 = v.iter().zip(&qv).map(|(a, b)| a * b).sum();
            if best.is_none_or(|(_, c)| cos > c) {
                best = Some((i, cos));
            }
        }
    }
    best.map(|(i, _)| pack[i].clone())
}

/// 글 덩이들 중 질문과 코사인 [`MIN_COS`] 이상인 것의 (덩이 번호, 코사인) — 코사인이 큰 순, 최대 `limit` 개.
/// 색인 없이 그 자리에서 벡터를 만든다(문서 하나 분량이라 몇 ms). 모델이 질문을 못 만들면 빈 목록.
pub fn rank_pieces(enc: &dyn Encoder, q: &str, pieces: &[Piece], limit: usize) -> Vec<(usize, f32)> {
    let q = q.trim();
    if q.is_empty() || pieces.is_empty() || limit == 0 {
        return vec![];
    }
    let Some(mut qv) = enc.encode(&[q.to_string()]).into_iter().next() else { return vec![] };
    if !normalize(&mut qv) {
        return vec![];
    }
    let texts: Vec<String> = pieces.iter().map(|p| p.text.clone()).collect();
    let mut out: Vec<(usize, f32)> = vec![];
    for (i, mut v) in enc.encode(&texts).into_iter().enumerate() {
        if normalize(&mut v) {
            let cos: f32 = v.iter().zip(&qv).map(|(a, b)| a * b).sum();
            if cos >= MIN_COS {
                out.push((i, cos));
            }
        }
    }
    out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    out.truncate(limit);
    out
}

// ---- 글감(공급자) -------------------------------------------------------------------------------

/// 목록의 한 줄 — 서명(`stamp`)이 같으면 글이 같다고 본다
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stub {
    pub id: String,
    pub stamp: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loaded {
    pub title: String,
    pub when: String,
    pub units: Vec<Unit>,
}

#[derive(Debug, Default)]
pub struct Listing {
    pub stubs: Vec<Stub>,
    /// 그 앱에서 본 문서 수(패드처럼 글이 아직 다 안 만들어졌으면 `stubs.len()` 보다 크다)
    pub total: usize,
    /// 문서가 너무 많아 이 수까지만 봤다(노트 2만 개 등) — 화면이 '일부만' 이라고 알린다
    pub limited: Option<usize>,
}

pub trait Source {
    fn app(&self) -> &'static str;
    /// 목록. 오류(자리를 안 정함 등)면 그 앱 색인은 비운다.
    fn list(&mut self) -> Result<Listing, String>;
    /// 목록에서 서명이 바뀐 문서의 글
    fn load(&mut self, id: &str) -> Option<Loaded>;
    /// 결과를 내기 전의 값싼 확인(stat) — 색인은 최대 30초 묵은 목록을 쓰므로 그 사이 지워진 파일이 '뜻' 줄로 남지 않게 거른다. 파일이 아닌 자료(허브)는 늘 true.
    fn exists(&self, _id: &str) -> bool {
        true
    }
}

/// FNV-1a 64 — 서명 만들기용(보안이 아니라 바뀜 표지)
pub fn fnv64(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for b in *p {
            h = (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        h = (h ^ 0xff).wrapping_mul(0x0000_0100_0000_01b3); // 조각 경계
    }
    h
}

// ---- 색인 ---------------------------------------------------------------------------------------

struct ChunkRec {
    anchor: Option<String>,
    snippet: String,
    vec: Vec<f32>,
}

struct DocRec {
    stamp: u64,
    title: String,
    when: String,
    chunks: Vec<ChunkRec>,
}

type Key = (&'static str, String);

#[derive(Default)]
struct Index {
    docs: HashMap<Key, DocRec>,
    chunks: usize,
}

/// 찾기 한 번이 끝났을 때의 색인 상태
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    /// 본 문서 수와 그 가운데 색인에 든 수
    pub files: usize,
    pub indexed: usize,
    /// 다른 갈래가 색인을 만드는 중이라 이번 호출은 만들지 않았다
    pub busy: bool,
    /// 덩이 상한에 걸려 멈췄다
    pub capped: bool,
    /// 앱별 목록 오류(자리를 안 정함 등) — 그 앱 글은 색인에 없다
    pub errors: Vec<(&'static str, String)>,
    /// 읽지 못한 문서 수 — 서명(수정 시각)이 바뀔 때까지 다시 읽지 않는다
    pub unreadable: usize,
    /// 문서가 너무 많아 일부만 본 앱과 그 상한
    pub limited: Vec<(&'static str, usize)>,
    /// 목록을 한 번이라도 맞춰 봤다 — 처음(미리 만들기가 도는 중 등)에는 false 라 '다 됐다'로 읽지 않는다
    pub listed: bool,
}

impl Progress {
    /// 본 문서를 다 처리했다(색인에 넣었거나 읽지 못해 접었다). 목록을 한 번도 못 봤으면 아직이다.
    pub fn complete(&self) -> bool {
        self.listed && self.indexed + self.unreadable >= self.files && !self.capped
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub app: &'static str,
    pub id: String,
    pub anchor: Option<String>,
    pub title: String,
    pub snippet: String,
    pub when: String,
    pub cos: f32,
}

#[derive(Default)]
pub struct Embedder {
    index: Mutex<Index>,
    /// 색인 만들기는 한 번에 하나(찾기와 탭 열기 때 미리 만들기가 겹치면 뒤에 온 쪽은 만들지 않고 지금 것으로 찾는다)
    build: Mutex<()>,
    last: Mutex<Progress>,
    /// 읽지 못한 문서와 그때의 서명·시각 — 서명이 같아도 [`RETRY_BAD_AFTER`] 가 지나면 한 번 다시 읽어 본다(잠깐 잠겼던 파일 대비)
    bad: Mutex<HashMap<Key, (u64, Instant)>>,
    /// 마지막으로 목록을 맞추고 다 끝난 때 — [`RELIST_AFTER`] 안이면 목록을 다시 훑지 않는다
    settled: Mutex<Option<Instant>>,
}

/// 바뀐 것을 다시 훑는 간격(찾기 탭이 보일 때는 [`Embedder::refresh`] 가 바로 훑는다)
pub const RELIST_AFTER: Duration = Duration::from_secs(30);
/// 읽지 못한 문서를 서명이 같아도 다시 읽어 보는 간격 — 그동안은 안 읽는다(찾을 때마다 같은 파일을 여닫지 않게). shortcut: 5분 고정, 자주 잠기는 자료가 보이면 늘려 가며 올린다
pub const RETRY_BAD_AFTER: Duration = Duration::from_secs(300);

fn normalize(v: &mut [f32]) -> bool {
    let n: f32 = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !n.is_finite() || n <= 0.0 {
        return false;
    }
    for x in v.iter_mut() {
        *x /= n;
    }
    true
}

fn embed_text(title: &str, body: &str) -> String {
    match (title.trim().is_empty(), body.is_empty()) {
        (true, _) => body.to_string(),
        (false, true) => title.trim().to_string(),
        (false, false) => format!("{}\n{body}", title.trim()),
    }
}

impl Embedder {
    pub fn new() -> Embedder {
        Embedder::default()
    }

    pub fn progress(&self) -> Progress {
        self.last.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// 글감 목록과 색인을 맞춘다: 없어진 문서는 빼고, 새·바뀐 문서를 `budget` 안에서 만든다(넘으면 거기서 멈춤 — 단, 한 번에 최소 [`MIN_DOCS_PER_CALL`] 개는 만든다).
    /// 이미 다른 호출이 만드는 중이면 아무것도 안 하고 `busy` 로 돌려준다.
    pub fn refresh(&self, enc: &dyn Encoder, sources: &mut [Box<dyn Source + '_>], budget: Duration) -> Progress {
        self.refresh_with(enc, sources, budget, true)
    }

    /// 질문 때 쓰는 꼴: 지난번에 다 맞췄고 [`RELIST_AFTER`] 가 안 지났으면 목록을 다시 훑지 않고 지금 색인 그대로(바뀐 것은 30초 안에 반영되거나 찾기 탭이 보일 때 [`Self::refresh`] 가 바로 반영).
    pub fn refresh_if_stale(&self, enc: &dyn Encoder, sources: &mut [Box<dyn Source + '_>], budget: Duration) -> Progress {
        self.refresh_with(enc, sources, budget, false)
    }

    fn refresh_with(&self, enc: &dyn Encoder, sources: &mut [Box<dyn Source + '_>], budget: Duration, relist: bool) -> Progress {
        let _one = match self.build.try_lock() {
            Ok(g) => g,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => return Progress { busy: true, ..self.progress() },
        };
        if !relist {
            let fresh = self.settled.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < RELIST_AFTER);
            if fresh {
                return self.progress();
            }
        }
        let deadline = Instant::now() + budget;
        let mut prog = Progress { listed: true, ..Progress::default() };
        // 1) 목록 — 글감 목록은 색인 잠금 밖에서 모은다(느린 폴더 훑기가 찾기를 막지 않게). 사라진 문서는 색인에서 뺀다
        let lists: Vec<(usize, &'static str, Result<Listing, String>)> = sources.iter_mut().enumerate().map(|(si, s)| (si, s.app(), s.list())).collect();
        let mut todo: Vec<(usize, Stub)> = vec![];
        let mut alive: HashSet<Key> = HashSet::new();
        let mut stamps: HashMap<Key, u64> = HashMap::new();
        {
            let mut idx = self.index.lock().unwrap_or_else(|e| e.into_inner());
            let bad = self.bad.lock().unwrap_or_else(|e| e.into_inner());
            for (si, app, listed) in lists {
                match listed {
                    Err(e) => prog.errors.push((app, e)),
                    Ok(l) => {
                        prog.files += l.total.max(l.stubs.len());
                        if let Some(cap) = l.limited {
                            prog.limited.push((app, cap));
                        }
                        for st in l.stubs {
                            let key = (app, st.id.clone());
                            alive.insert(key.clone());
                            stamps.insert(key.clone(), st.stamp);
                            if bad.get(&key).is_some_and(|(stamp, at)| *stamp == st.stamp && at.elapsed() < RETRY_BAD_AFTER) {
                                continue; // 읽지 못한 그대로(서명이 안 바뀜·5분이 안 지남) — 다시 읽지 않는다
                            }
                            if idx.docs.get(&key).is_none_or(|d| d.stamp != st.stamp) {
                                todo.push((si, st));
                            }
                        }
                    }
                }
            }
            let gone: Vec<Key> = idx.docs.keys().filter(|k| !alive.contains(*k)).cloned().collect();
            for k in gone {
                if let Some(d) = idx.docs.remove(&k) {
                    idx.chunks -= d.chunks.len();
                }
            }
        }
        // 읽지 못했던 문서 가운데 없어졌거나 서명이 바뀐 것은 기록에서 뺀다(바뀐 것은 위에서 todo 에 들었다)
        self.bad.lock().unwrap_or_else(|e| e.into_inner()).retain(|k, (st, _)| stamps.get(k) == Some(st));
        // 2) 새·바뀐 문서를 만든다 — 글을 읽어 덩이로 나누고 모아서 벡터로(256덩이씩)
        struct Pending {
            key: Key,
            stamp: u64,
            title: String,
            when: String,
            pieces: Vec<Piece>,
        }
        let mut batch: Vec<Pending> = vec![];
        let mut batch_chunks = 0usize;
        let mut made = 0usize;
        let flush = |batch: &mut Vec<Pending>, batch_chunks: &mut usize| {
            if batch.is_empty() {
                return;
            }
            let texts: Vec<String> = batch.iter().flat_map(|p| p.pieces.iter().map(|c| embed_text(&p.title, &c.text))).collect();
            let vecs = if texts.is_empty() { vec![] } else { enc.encode(&texts) };
            let mut vi = vecs.into_iter();
            let mut idx = self.index.lock().unwrap_or_else(|e| e.into_inner());
            for p in batch.drain(..) {
                let mut chunks = vec![];
                for c in p.pieces {
                    let Some(mut v) = vi.next() else { break };
                    if normalize(&mut v) {
                        chunks.push(ChunkRec { anchor: c.anchor, snippet: snippet_of(&c.text), vec: v });
                    }
                }
                idx.chunks += chunks.len();
                if let Some(old) = idx.docs.insert(p.key, DocRec { stamp: p.stamp, title: p.title, when: p.when, chunks }) {
                    idx.chunks -= old.chunks.len();
                }
            }
            *batch_chunks = 0;
        };
        let total_now = |s: &Self| s.index.lock().unwrap_or_else(|e| e.into_inner()).chunks;
        for (si, st) in todo {
            if Instant::now() >= deadline && made >= MIN_DOCS_PER_CALL {
                break;
            }
            if total_now(self) + batch_chunks >= MAX_CHUNKS {
                prog.capped = true;
                break;
            }
            let src = &mut sources[si];
            let app = src.app();
            let Some(l) = src.load(&st.id) else {
                // 읽지 못했다(잠김·권한·그 사이 지워짐) — 서명이 바뀔 때까지 다시 읽지 않는다(안 그러면 찾을 때마다 같은 파일을 다시 열고 '읽는 중' 이 안 끝난다)
                self.bad.lock().unwrap_or_else(|e| e.into_inner()).insert((app, st.id), (st.stamp, Instant::now()));
                continue;
            };
            let mut pieces = chunk(&l.units);
            if pieces.is_empty() && !l.title.trim().is_empty() {
                pieces.push(Piece { anchor: None, text: String::new() }); // 제목만으로 하나
            }
            batch_chunks += pieces.len();
            batch.push(Pending { key: (app, st.id), stamp: st.stamp, title: l.title, when: l.when, pieces });
            made += 1;
            if batch_chunks >= 256 {
                flush(&mut batch, &mut batch_chunks);
            }
        }
        flush(&mut batch, &mut batch_chunks);
        // 3) 상태 — 본 문서 가운데 색인에 든 수·읽지 못해 접은 수
        {
            let idx = self.index.lock().unwrap_or_else(|e| e.into_inner());
            let bad = self.bad.lock().unwrap_or_else(|e| e.into_inner());
            prog.indexed = alive.iter().filter(|k| idx.docs.contains_key(*k)).count();
            prog.unreadable = alive.iter().filter(|k| !idx.docs.contains_key(*k) && bad.contains_key(*k)).count();
        }
        prog.files = prog.files.max(prog.indexed + prog.unreadable);
        *self.settled.lock().unwrap_or_else(|e| e.into_inner()) = if prog.complete() { Some(Instant::now()) } else { None };
        *self.last.lock().unwrap_or_else(|e| e.into_inner()) = prog.clone();
        prog
    }

    /// 질문과 가까운 문서 상위 `k` — 문서마다 가장 가까운 덩이 하나. 코사인(둘 다 길이 1)이 큰 순.
    pub fn query(&self, enc: &dyn Encoder, q: &str, k: usize) -> Vec<Hit> {
        self.query_app(enc, q, k, None)
    }

    /// [`Embedder::query`] 를 한 앱의 문서로만 좁힌다(`app` 이 None 이면 전부) — 노트 찾기가 패드·허브 문서에 자리를 뺏기지 않게
    pub fn query_app(&self, enc: &dyn Encoder, q: &str, k: usize, app: Option<&str>) -> Vec<Hit> {
        let q = q.trim();
        if q.is_empty() || k == 0 {
            return vec![];
        }
        let Some(mut qv) = enc.encode(&[q.to_string()]).into_iter().next() else { return vec![] };
        if !normalize(&mut qv) {
            return vec![];
        }
        let idx = self.index.lock().unwrap_or_else(|e| e.into_inner());
        let mut best: Vec<(f32, &Key, usize)> = Vec::with_capacity(idx.docs.len());
        for (key, d) in idx.docs.iter().filter(|(k, _)| app.is_none_or(|a| k.0 == a)) {
            let mut top: Option<(f32, usize)> = None;
            for (ci, c) in d.chunks.iter().enumerate() {
                let s: f32 = c.vec.iter().zip(&qv).map(|(a, b)| a * b).sum();
                if top.is_none_or(|(t, _)| s > t) {
                    top = Some((s, ci));
                }
            }
            if let Some((s, ci)) = top {
                best.push((s, key, ci));
            }
        }
        best.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(b.1)));
        best.into_iter()
            .take(k)
            .map(|(cos, key, ci)| {
                let d = &idx.docs[key];
                let c = &d.chunks[ci];
                Hit { app: key.0, id: key.1.clone(), anchor: c.anchor.clone(), title: d.title.clone(), snippet: c.snippet.clone(), when: d.when.clone(), cos }
            })
            .collect()
    }
}

/// 한 번에 최소로 만드는 문서 수(목록 읽기가 예산을 다 먹어도 색인이 찾을 때마다 자라게)
pub const MIN_DOCS_PER_CALL: usize = 20;

// ---- 글자 찾기와 섞기 ---------------------------------------------------------------------------

/// 섞기 시작값(report §6-7) — 실자료로 다시 잰다
pub const W_SENSE: f32 = 0.7;
pub const W_TEXT: f32 = 0.3;
/// 뜻만으로 올라오는 항목의 코사인 문턱(blink 기준: 무관한 글 99분위 0.31, 정답 중앙값 0.45)
pub const MIN_COS: f32 = 0.30;
/// 두 쪽에서 섞기에 들이는 상위 수
pub const POOL: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// 글자가 맞았다
    Text,
    /// 뜻만 가깝다
    Sense,
    /// 글자도 맞고 뜻도 가깝다
    Both,
}

impl Via {
    pub fn as_str(self) -> &'static str {
        match self {
            Via::Text => "text",
            Via::Sense => "sense",
            Via::Both => "both",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mixed {
    /// `text_docs` 안 자리(글자 쪽 줄이 있으면)
    pub text: Option<usize>,
    /// `sense` 안 자리(뜻 쪽 줄이 있으면)
    pub sense: Option<usize>,
    pub score: f32,
    pub via: Via,
}

/// 글자 쪽 순위 점수: 1위 1.0 → 꼴찌 0.0 (줄 하나면 1.0)
pub fn rank_score(i: usize, n: usize) -> f32 {
    if n <= 1 {
        1.0
    } else {
        1.0 - i as f32 / (n - 1) as f32
    }
}

/// 글자 찾기 줄(`text` — (문서 키, 글자 점수 0~1), 같은 문서가 여러 번 나올 수 있다)과 뜻 찾기 줄(`sense` — (문서 키, 코사인), 큰 순)을 섞는다.
/// 점수 = `W_SENSE`·뜻(상위 [`POOL`] 안에서 min-max) + `W_TEXT`·글자. 글자 줄에 없는 뜻 항목은 코사인이 [`MIN_COS`] 이상일 때만 넣는다.
/// 같은 문서가 글자 줄에 여럿이면 뜻 점수는 처음 나온 줄에만 붙는다. 결과는 점수 큰 순(같으면 글자 쪽 자리·뜻 쪽 자리 순).
pub fn mix(text: &[(String, f32)], sense: &[(String, f32)]) -> Vec<Mixed> {
    let sense = &sense[..sense.len().min(POOL)];
    let (lo, hi) = sense.iter().fold((f32::MAX, f32::MIN), |(lo, hi), (_, c)| (lo.min(*c), hi.max(*c)));
    let sem_norm = |c: f32| if hi > lo { (c - lo) / (hi - lo) } else { 1.0 };
    let by_doc: HashMap<&str, usize> = sense.iter().enumerate().rev().map(|(i, (d, _))| (d.as_str(), i)).collect();
    let text_keys: HashSet<&str> = text.iter().map(|(d, _)| d.as_str()).collect();
    let mut claimed: HashSet<usize> = HashSet::new();
    let mut out: Vec<Mixed> = vec![];
    for (i, (d, lex)) in text.iter().enumerate() {
        let si = by_doc.get(d.as_str()).copied().filter(|si| claimed.insert(*si));
        let (sem, via) = match si {
            Some(si) => (sem_norm(sense[si].1), if sense[si].1 >= MIN_COS { Via::Both } else { Via::Text }),
            None => (0.0, Via::Text),
        };
        out.push(Mixed { text: Some(i), sense: si, score: W_SENSE * sem + W_TEXT * lex, via });
    }
    for (si, (d, c)) in sense.iter().enumerate() {
        // 글자 줄에 같은 문서가 있으면(뜻 점수는 그 줄이 가져갔다) 뜻만으로 또 넣지 않는다
        if text_keys.contains(d.as_str()) || *c < MIN_COS || !c.is_finite() {
            continue;
        }
        out.push(Mixed { text: None, sense: Some(si), score: W_SENSE * sem_norm(*c), via: Via::Sense });
    }
    out.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.text.unwrap_or(usize::MAX).cmp(&b.text.unwrap_or(usize::MAX)))
            .then_with(|| a.sense.unwrap_or(usize::MAX).cmp(&b.sense.unwrap_or(usize::MAX)))
    });
    out
}

// ---- 시험 ---------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// 시험용 가짜 모델: 글자 조각(2글자) 주머니를 64칸에 해시로 흩어 센다 — 낱말이 겹치면 가깝고 아니면 멀다. 부른 횟수를 센다.
    struct Fake {
        calls: AtomicUsize,
        texts: AtomicUsize,
    }
    impl Fake {
        fn new() -> Fake {
            Fake { calls: AtomicUsize::new(0), texts: AtomicUsize::new(0) }
        }
    }
    impl Encoder for Fake {
        fn encode(&self, texts: &[String]) -> Vec<Vec<f32>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            self.texts.fetch_add(texts.len(), Ordering::SeqCst);
            texts
                .iter()
                .map(|t| {
                    let mut v = vec![0.0f32; 64];
                    let cs: Vec<char> = t.chars().filter(|c| !c.is_whitespace()).collect();
                    for w in cs.windows(2) {
                        let h = fnv64(&[w.iter().collect::<String>().as_bytes()]) as usize % 64;
                        v[h] += 1.0;
                    }
                    v
                })
                .collect()
        }
    }

    struct Mem {
        app: &'static str,
        docs: Vec<(String, u64, String, Vec<Unit>)>,
        fail: Option<String>,
        loads: std::rc::Rc<std::cell::Cell<usize>>,
    }
    impl Source for Mem {
        fn app(&self) -> &'static str {
            self.app
        }
        fn list(&mut self) -> Result<Listing, String> {
            if let Some(f) = &self.fail {
                return Err(f.clone());
            }
            Ok(Listing { stubs: self.docs.iter().map(|d| Stub { id: d.0.clone(), stamp: d.1 }).collect(), total: self.docs.len(), limited: None })
        }
        fn load(&mut self, id: &str) -> Option<Loaded> {
            self.loads.set(self.loads.get() + 1);
            self.docs.iter().find(|d| d.0 == id).map(|d| Loaded { title: d.2.clone(), when: "2026-12-01".into(), units: d.3.clone() })
        }
    }

    fn unit(text: &str) -> Unit {
        Unit { anchor: None, text: text.into() }
    }
    fn mem(app: &'static str, docs: &[(&str, u64, &str, &str)]) -> (Mem, std::rc::Rc<std::cell::Cell<usize>>) {
        let loads = std::rc::Rc::new(std::cell::Cell::new(0));
        (Mem { app, docs: docs.iter().map(|d| (d.0.to_string(), d.1, d.2.to_string(), vec![unit(d.3)])).collect(), fail: None, loads: loads.clone() }, loads)
    }

    #[test]
    fn chunks_pack_lines_up_to_the_limit_and_split_long_lines() {
        let line = "가나다라 마바사 아자차카 타파하. ".repeat(10); // 한 줄 ≈ 190자
        let text = format!("{line}\n{line}\n{line}\n{line}");
        let c = chunk(&[unit(&text)]);
        assert!(c.len() >= 2 && c.iter().all(|p| p.text.chars().count() <= CHUNK_CHARS), "{:?}", c.iter().map(|p| p.text.chars().count()).collect::<Vec<_>>());
        // 한 줄이 상한보다 길면 공백·문장부호에서 자른다
        let long = "단어 ".repeat(300);
        let c = chunk(&[unit(&long)]);
        assert!(c.len() >= 3 && c.iter().all(|p| p.text.chars().count() <= CHUNK_CHARS));
        assert!(c.iter().all(|p| !p.text.starts_with(' ') && !p.text.ends_with(' ')));
        // 조각 합이 원문 글자(공백 제외)와 같다 — 잘려 사라지는 글이 없다
        let joined: String = c.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ");
        assert_eq!(joined.split_whitespace().count(), 300);
    }

    #[test]
    fn chunk_keeps_anchors_apart_once_a_chunk_is_big_enough_and_drops_scraps() {
        let big = "베어링 수명 계산에는 하중과 회전수가 필요하다. ".repeat(3);
        let a = Unit { anchor: Some("r1".into()), text: big.clone() };
        let b = Unit { anchor: Some("r2".into()), text: big };
        let c = chunk(&[a, b]);
        assert_eq!(c.iter().map(|p| p.anchor.as_deref()).collect::<Vec<_>>(), [Some("r1"), Some("r2")]);
        // 짧은 앞 토막은 다음 토막과 한 덩이(자리는 앞 토막 것)
        let small = Unit { anchor: Some("s".into()), text: "짧은 제목".into() };
        let next = Unit { anchor: Some("t".into()), text: "다음 영역의 글이다".into() };
        let c = chunk(&[small, next]);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].anchor.as_deref(), Some("s"));
        // 글자·숫자가 4개 미만인 토막은 버린다
        assert!(chunk(&[unit("a+b")]).is_empty());
        assert!(chunk(&[unit("   \n\n  ")]).is_empty());
    }

    /// R0747 결함 1: 짧은 문단 150개 노트도 글자 상한(2만 자) 안에서는 끝까지 덩이가 된다 — 120번째 문단이 색인에 있고 그 질문에 1위로 나온다
    /// R0747 결함 14: 맞지 않는 모델 폴더의 실패는 폴더 지문이 같으면 같은 까닭으로 바로 돌려주고, 폴더가 바뀌면 지문이 달라진다
    #[test]
    fn engine_failure_is_remembered_until_the_model_folder_changes() {
        if ENGINE.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
            return; // 다른 시험이 진짜 모델을 올려 둔 경우
        }
        let t = tempfile::tempdir().unwrap();
        std::fs::write(t.path().join("embed-model.json"), "{}").unwrap();
        let dirs = vec![t.path().to_path_buf()];
        let fp1 = dirs_fingerprint(&dirs);
        let a = engine(&dirs).err().expect("맞지 않는 폴더");
        assert_eq!(FAILED.lock().unwrap().as_ref().map(|f| f.0.clone()), Some(fp1.clone()));
        assert_eq!(engine(&dirs).err(), Some(a), "같은 까닭");
        std::fs::write(t.path().join("model.safetensors"), "x").unwrap();
        assert_ne!(dirs_fingerprint(&dirs), fp1, "파일이 늘면 지문이 달라진다");
    }

    /// R0747 2회차 5: 크기·수정 시각이 같아도(`cp -p`) 앞머리가 다르면 다른 모델로 본다
    #[test]
    fn fingerprint_notices_same_size_same_mtime_but_different_content() {
        let t = tempfile::tempdir().unwrap();
        let f = t.path().join("model.safetensors");
        std::fs::write(&f, "aaaa").unwrap();
        let when = std::fs::metadata(&f).unwrap().modified().unwrap();
        let dirs = vec![t.path().to_path_buf()];
        let fp1 = dirs_fingerprint(&dirs);
        std::fs::write(&f, "bbbb").unwrap();
        std::fs::File::options().write(true).open(&f).unwrap().set_modified(when).unwrap();
        assert_ne!(dirs_fingerprint(&dirs), fp1, "내용이 달라지면 크기·시각이 같아도 지문이 달라진다");
        assert_eq!(dirs_fingerprint(&dirs), dirs_fingerprint(&dirs), "그대로면 같다");
    }

    #[test]
    fn packed_paragraphs_cover_a_long_note_to_the_char_cap() {
        let paras: Vec<String> = (0..150).map(|i| format!("문단{i:03} 고유어{} 내용 {}", i * 7919 % 10007, "가나다라마바사".repeat(8))).collect();
        let text = paras.join("\n\n");
        let total: usize = paras.iter().map(|p| p.chars().count()).sum();
        let pieces = chunk(&packed_paragraph_units(&text, 0));
        let covered: usize = pieces.iter().map(|p| p.text.chars().filter(|c| !c.is_whitespace()).count()).sum();
        let want = paras.iter().map(|p| p.chars().filter(|c| !c.is_whitespace()).count()).sum::<usize>().min(MAX_DOC_CHARS * 8 / 10);
        assert!(total < MAX_DOC_CHARS, "시험 자료가 상한 아래여야 한다: {total}");
        assert!(covered >= want, "덮은 글 {covered} < {want}");
        let hit = pieces.iter().position(|p| p.text.contains("문단119 ")).expect("120번째 문단 덩이");
        assert!(pieces[hit].text.chars().count() <= CHUNK_CHARS);
        // 가짜 모델로 120번째 문단을 그대로 물으면 그 덩이가 1위
        let enc = Fake::new();
        let r = rank_pieces(&enc, &paras[119], &pieces, 3);
        assert_eq!(r.first().map(|x| x.0), Some(hit), "{r:?}");
        // 기준(abda36bd, 통짜 한 토막)보다 덮는 글이 줄지 않는다
        let base = chunk(&[Unit { anchor: None, text }]);
        let base_chars: usize = base.iter().map(|p| p.text.chars().filter(|c| !c.is_whitespace()).count()).sum();
        assert!(covered + 8 >= base_chars, "기준보다 줄었다: {covered} < {base_chars}");
    }

    /// R0747 2회차 1: 짧은 문단 묶음이 맞아도 열 곳은 묶음 첫 줄이 아니라 맞은 문단이다(12·20·40자 문단 200개)
    #[test]
    fn a_hit_pack_opens_at_the_matching_paragraph_not_the_pack_start() {
        let enc = Fake::new();
        for plen in [12usize, 20, 40] {
            let paras: Vec<String> = (0..200).map(|i| format!("{i:03}번 {}", "가나다라마바사".chars().cycle().skip(i % 7).take(plen - 5).collect::<String>())).collect();
            let text = paras.join("\n\n");
            let pieces = chunk(&packed_paragraph_units(&text, 0));
            let (mut worst, mut multi) = (0usize, 0usize);
            for i in (0..200).step_by(3) {
                // 색인이 이 문단이 든 묶음을 맞혔다고 보고(어느 묶음이 1위인지는 모델 몫), 묶음 안에서 문단을 가른다
                let anchor = pieces.iter().find(|p| p.text.contains(&paras[i])).and_then(|p| p.anchor.clone()).expect("문단이 든 덩이");
                let at = match best_paragraph_in_pack(&enc, &paras[i], &text, 0, &anchor) {
                    Some(u) => {
                        multi += 1;
                        assert!(u.text.contains(&paras[i]), "{plen}자 {i}번: {:?}", u.text);
                        u.anchor.unwrap().parse::<usize>().unwrap()
                    }
                    None => anchor.parse::<usize>().unwrap(),
                };
                worst = worst.max(at.abs_diff(2 * i));
            }
            assert!(multi > 10, "{plen}자: 묶음이 여럿 문단이어야 한다 {multi}");
            assert_eq!(worst, 0, "{plen}자: 맞은 문단과 연 줄이 떨어진 최대 {worst}줄");
        }
        // 글이 바뀌어 자리가 없으면 None(부르는 쪽이 색인 값을 쓴다)
        assert!(best_paragraph_in_pack(&enc, "가", "하나\n\n둘", 0, "99").is_none());
    }

    #[test]
    fn chunk_caps_chars_and_chunks_per_document() {
        let huge = "가나다라마바사아자차카타파하 ".repeat(5000); // 7만 자
        let c = chunk(&[unit(&huge)]);
        let chars: usize = c.iter().map(|p| p.text.chars().count()).sum();
        assert!(chars <= MAX_DOC_CHARS && c.len() <= MAX_CHUNKS_PER_DOC, "{chars} {}", c.len());
    }

    #[test]
    fn paragraph_units_anchor_each_paragraph_at_its_first_line_number() {
        let text = "첫 문단 첫 줄\n첫 문단 둘째 줄\n\n\n둘째 문단\n\n셋째 문단\n끝";
        let u = paragraph_units(text, 0);
        assert_eq!(u.iter().map(|x| x.anchor.clone().unwrap()).collect::<Vec<_>>(), ["0", "4", "6"]);
        assert_eq!(u[0].text, "첫 문단 첫 줄\n첫 문단 둘째 줄");
        // 앞머리를 뗀 만큼 더해 파일의 줄 번호가 된다
        assert_eq!(paragraph_units("문단", 3)[0].anchor.as_deref(), Some("3"));
        assert!(paragraph_units("\n  \n", 0).is_empty());
        // 덩이가 되어도 자리는 덩이 첫 문단 줄 — 길이가 찬 뒤에야 문단 경계에서 끊긴다
        let big = "가나다라마바사 아자차카타파하. ".repeat(6);
        let pieces = chunk(&paragraph_units(&format!("{big}\n\n{big}\n\n짧은 토막 글자"), 0));
        assert_eq!(pieces.iter().filter_map(|p| p.anchor.clone()).collect::<Vec<_>>().first().map(String::as_str), Some("0"));
        assert!(pieces.len() >= 2);
    }

    #[test]
    fn rank_pieces_keeps_only_close_pieces_in_cosine_order_up_to_the_limit() {
        let enc = Fake::new();
        let p = |t: &str| Piece { anchor: None, text: t.into() };
        let pieces = vec![p("전혀 다른 이야기 가나다라마바사"), p("베어링 수명 계산 식"), p("베어링 수명"), p("zzzz yyyy xxxx wwww")];
        let r = rank_pieces(&enc, "베어링 수명", &pieces, 10);
        assert_eq!(r.iter().map(|x| x.0).collect::<Vec<_>>(), [2, 1], "문턱 아래는 빠지고 가까운 순");
        assert!(r.iter().all(|x| x.1 >= MIN_COS) && r[0].1 > r[1].1);
        assert_eq!(rank_pieces(&enc, "베어링 수명", &pieces, 1).len(), 1);
        assert!(rank_pieces(&enc, "  ", &pieces, 5).is_empty() && rank_pieces(&enc, "베어링", &[], 5).is_empty());
    }

    #[test]
    fn query_app_looks_only_at_that_apps_documents() {
        let enc = Fake::new();
        let e = Embedder::new();
        let (n, _) = mem("note", &[("a.md", 1, "노트", "베어링 수명 계산 식")]);
        let (pd, _) = mem("pad", &[("b.odpad", 1, "패드", "베어링 수명 계산 식")]);
        let mut s: Vec<Box<dyn Source>> = vec![Box::new(n), Box::new(pd)];
        e.refresh(&enc, &mut s, Duration::from_secs(1));
        assert_eq!(e.query(&enc, "베어링 수명", 10).len(), 2);
        let only = e.query_app(&enc, "베어링 수명", 10, Some("note"));
        assert_eq!(only.iter().map(|h| h.app).collect::<Vec<_>>(), ["note"]);
    }

    #[test]
    fn snippet_takes_the_first_line_without_heading_marks() {
        assert_eq!(snippet_of("## 하중 계산\n본문"), "하중 계산");
        assert_eq!(snippet_of(&"가".repeat(200)).chars().count(), SNIPPET_CHARS + 1);
    }

    #[test]
    fn refresh_builds_once_and_a_second_call_with_the_same_stamps_does_nothing() {
        let enc = Fake::new();
        let e = Embedder::new();
        let (src, loads) = mem("note", &[("a.md", 1, "축 설계", "베어링 수명 계산과 하중 조건"), ("b.md", 1, "발주", "공급사 납기와 단가 확인 메모")]);
        let mut sources: Vec<Box<dyn Source>> = vec![Box::new(src)];
        let p = e.refresh(&enc, &mut sources, Duration::from_secs(5));
        assert_eq!((p.files, p.indexed, p.complete()), (2, 2, true));
        assert_eq!(loads.get(), 2);
        let calls = enc.calls.load(Ordering::SeqCst);
        // 바뀐 것이 없으면 읽지도 벡터를 만들지도 않는다
        let p = e.refresh(&enc, &mut sources, Duration::from_secs(5));
        assert_eq!((p.files, p.indexed), (2, 2));
        assert_eq!(loads.get(), 2, "서명이 같으면 다시 읽지 않는다");
        assert_eq!(enc.calls.load(Ordering::SeqCst), calls, "다시 벡터를 만들지 않는다");
    }

    #[test]
    fn unchanged_stamp_is_not_loaded_again_and_removed_documents_leave_the_index() {
        let enc = Fake::new();
        let e = Embedder::new();
        let (mut src, loads) = mem("note", &[("a.md", 1, "축", "베어링 수명 계산과 하중 조건"), ("b.md", 1, "발주", "공급사 납기와 단가 확인 메모")]);
        {
            let mut s: Vec<Box<dyn Source + '_>> = vec![Box::new(Mem { app: "note", docs: src.docs.clone(), fail: None, loads: loads.clone() })];
            e.refresh(&enc, &mut s, Duration::from_secs(5));
        }
        assert_eq!(loads.get(), 2);
        // a 의 서명만 바꾸고 b 는 지운다
        src.docs[0].1 = 2;
        src.docs[0].3 = vec![unit("풀리 벨트 장력과 토크 전달 검토")];
        src.docs.remove(1);
        let mut s: Vec<Box<dyn Source + '_>> = vec![Box::new(Mem { app: "note", docs: src.docs.clone(), fail: None, loads: loads.clone() })];
        let p = e.refresh(&enc, &mut s, Duration::from_secs(5));
        assert_eq!((p.files, p.indexed), (1, 1));
        assert_eq!(loads.get(), 3, "바뀐 a 만 다시 읽는다");
        let hits = e.query(&enc, "풀리 벨트 장력", 5);
        assert_eq!(hits.len(), 1, "지운 b 는 색인에 없다");
        assert_eq!(hits[0].id, "a.md");
        assert!(hits[0].snippet.contains("풀리"), "바뀐 글이 반영됐다: {:?}", hits[0]);
    }

    #[test]
    fn a_source_error_empties_only_that_app_and_is_reported() {
        let enc = Fake::new();
        let e = Embedder::new();
        let (a, _) = mem("note", &[("a.md", 1, "축", "베어링 수명 계산과 하중 조건")]);
        let (p, _) = mem("pad", &[("p.odpad", 1, "계산서", "기어 모듈과 잇수 선정 계산")]);
        let mut s: Vec<Box<dyn Source>> = vec![Box::new(a), Box::new(p)];
        assert_eq!(e.refresh(&enc, &mut s, Duration::from_secs(5)).indexed, 2);
        let (a, _) = mem("note", &[("a.md", 1, "축", "베어링 수명 계산과 하중 조건")]);
        let (mut p, _) = mem("pad", &[]);
        p.fail = Some("패드 폴더를 정하지 않았어요".into());
        let mut s: Vec<Box<dyn Source>> = vec![Box::new(a), Box::new(p)];
        let pr = e.refresh(&enc, &mut s, Duration::from_secs(5));
        assert_eq!(pr.errors, vec![("pad", "패드 폴더를 정하지 않았어요".to_string())]);
        assert_eq!(pr.indexed, 1);
        assert!(e.query(&enc, "기어 모듈 잇수", 5).iter().all(|h| h.app != "pad"), "오류 난 앱의 옛 색인은 남지 않는다");
    }

    #[test]
    fn the_time_budget_stops_building_but_a_minimum_still_progresses_and_the_next_call_continues() {
        let enc = Fake::new();
        let e = Embedder::new();
        let docs: Vec<(String, u64, String, Vec<Unit>)> = (0..100).map(|i| (format!("n{i:03}.md"), 1, format!("노트 {i}"), vec![unit(&format!("베어링 하중 계산 메모 번호 {i} 내용"))])).collect();
        let loads = std::rc::Rc::new(std::cell::Cell::new(0));
        let mk = || -> Vec<Box<dyn Source>> { vec![Box::new(Mem { app: "note", docs: docs.clone(), fail: None, loads: loads.clone() })] };
        let p = e.refresh(&enc, &mut mk(), Duration::ZERO);
        assert_eq!((p.files, p.indexed), (100, MIN_DOCS_PER_CALL), "예산 0 이어도 한 번에 최소 {MIN_DOCS_PER_CALL}개는 만든다");
        assert!(!p.complete());
        let mut guard = 0;
        while !e.refresh(&enc, &mut mk(), Duration::ZERO).complete() {
            guard += 1;
            assert!(guard < 10);
        }
        assert_eq!(e.progress().indexed, 100);
    }

    /// 시험용: 목록을 부를 때 색인 잠금이 잡혀 있는지 보고, 부른 횟수를 센다. 글을 못 읽는 문서를 가질 수 있다.
    struct Probe<'a> {
        e: &'a Embedder,
        stamp: u64,
        unreadable: bool,
        lists: std::rc::Rc<std::cell::Cell<usize>>,
        loads: std::rc::Rc<std::cell::Cell<usize>>,
        lock_free: std::rc::Rc<std::cell::Cell<bool>>,
    }
    impl Source for Probe<'_> {
        fn app(&self) -> &'static str {
            "note"
        }
        fn list(&mut self) -> Result<Listing, String> {
            self.lists.set(self.lists.get() + 1);
            if self.e.index.try_lock().is_err() {
                self.lock_free.set(false);
            }
            Ok(Listing { stubs: vec![Stub { id: "a.md".into(), stamp: self.stamp }], total: 1, limited: None })
        }
        fn load(&mut self, _id: &str) -> Option<Loaded> {
            self.loads.set(self.loads.get() + 1);
            (!self.unreadable).then(|| Loaded { title: "축".into(), when: String::new(), units: vec![unit("베어링 수명 계산과 하중 조건")] })
        }
    }
    type Counters = (std::rc::Rc<std::cell::Cell<usize>>, std::rc::Rc<std::cell::Cell<usize>>, std::rc::Rc<std::cell::Cell<bool>>);
    fn probe<'a>(e: &'a Embedder, stamp: u64, unreadable: bool, c: &Counters) -> Vec<Box<dyn Source + 'a>> {
        vec![Box::new(Probe { e, stamp, unreadable, lists: c.0.clone(), loads: c.1.clone(), lock_free: c.2.clone() })]
    }
    fn counters() -> Counters {
        (Default::default(), Default::default(), std::rc::Rc::new(std::cell::Cell::new(true)))
    }

    /// 결함 찾기 2: 글감 목록(느린 폴더 훑기)을 부르는 동안 색인 잠금을 쥐지 않는다 — 쥐면 같은 때의 질문(`query`)이 목록이 끝날 때까지 막힌다
    #[test]
    fn listing_runs_without_holding_the_index_lock() {
        let (enc, e, c) = (Fake::new(), Embedder::new(), counters());
        e.refresh(&enc, &mut probe(&e, 1, false, &c), Duration::from_secs(1));
        assert_eq!(c.0.get(), 1);
        assert!(c.2.get(), "list() 가 불릴 때 색인 잠금이 잡혀 있었다");
    }

    /// 결함 찾기 5: 아직 한 번도 목록을 못 맞춘 색인(처음 미리 만들기가 도는 중)은 '다 됐다' 가 아니다
    #[test]
    fn a_fresh_embedder_is_not_complete_even_while_busy() {
        let (enc, e) = (Fake::new(), Embedder::new());
        assert!(!e.progress().complete(), "기본 Progress 는 다 됐다고 읽히면 안 된다");
        let g = e.build.lock().unwrap();
        let p = e.refresh_if_stale(&enc, &mut [], Duration::from_secs(1));
        assert!(p.busy && !p.complete());
        drop(g);
        assert!(e.refresh(&enc, &mut [], Duration::from_secs(1)).complete(), "목록을 맞췄고 읽을 게 없으면 다 된 것");
    }

    /// 결함 찾기 6: 읽지 못한 문서는 서명이 바뀔 때까지 다시 안 읽고, 그래도 '다 읽었다' 로 끝난다(읽는 중에 머물지 않는다)
    #[test]
    fn an_unreadable_document_is_not_retried_until_its_stamp_changes_and_does_not_hold_the_progress_open() {
        let (enc, e, c) = (Fake::new(), Embedder::new(), counters());
        let p = e.refresh(&enc, &mut probe(&e, 1, true, &c), Duration::from_secs(1));
        assert_eq!((c.1.get(), p.indexed, p.unreadable, p.complete()), (1, 0, 1, true));
        let p = e.refresh(&enc, &mut probe(&e, 1, true, &c), Duration::from_secs(1));
        assert_eq!((c.1.get(), p.unreadable, p.complete()), (1, 1, true), "서명이 같으면 다시 읽지 않는다");
        let p = e.refresh(&enc, &mut probe(&e, 2, true, &c), Duration::from_secs(1));
        assert_eq!((c.1.get(), p.unreadable), (2, 1), "서명이 바뀌면 한 번 더 읽어 본다");
        let p = e.refresh(&enc, &mut probe(&e, 3, false, &c), Duration::from_secs(1));
        assert_eq!((c.1.get(), p.indexed, p.unreadable), (3, 1, 0), "읽히게 되면 색인에 들고 접은 기록은 사라진다");
    }

    /// 결함 찾기 2회차 4: 서명이 같아도 5분이 지나면 한 번 다시 읽어 본다(잠깐 잠겼던 파일이 영영 안 읽히지 않게)
    #[test]
    fn an_unreadable_document_is_tried_again_after_the_retry_interval_even_with_the_same_stamp() {
        let (enc, e, c) = (Fake::new(), Embedder::new(), counters());
        e.refresh(&enc, &mut probe(&e, 1, true, &c), Duration::from_secs(1));
        e.refresh(&enc, &mut probe(&e, 1, true, &c), Duration::from_secs(1));
        assert_eq!(c.1.get(), 1, "5분 안에는 안 읽는다");
        for v in e.bad.lock().unwrap().values_mut() {
            v.1 = Instant::now().checked_sub(RETRY_BAD_AFTER + Duration::from_secs(1)).unwrap();
        }
        let p = e.refresh(&enc, &mut probe(&e, 1, true, &c), Duration::from_secs(1));
        assert_eq!((c.1.get(), p.unreadable, p.complete()), (2, 1, true), "5분이 지나면 한 번 더 읽어 본다(그래도 안 읽히면 다시 5분 접힌다)");
        e.refresh(&enc, &mut probe(&e, 1, true, &c), Duration::from_secs(1));
        assert_eq!(c.1.get(), 2);
        for v in e.bad.lock().unwrap().values_mut() {
            v.1 = Instant::now().checked_sub(RETRY_BAD_AFTER + Duration::from_secs(1)).unwrap();
        }
        let p = e.refresh(&enc, &mut probe(&e, 1, false, &c), Duration::from_secs(1));
        assert_eq!((p.indexed, p.unreadable), (1, 0), "이제 읽히면 색인에 든다");
    }

    /// 결함 찾기 9: 질문 때는 다 맞춘 뒤 30초 동안 목록을 다시 훑지 않는다 — 찾기 탭이 보일 때(`refresh`)나 30초 뒤에는 훑는다
    #[test]
    fn a_settled_index_is_not_listed_again_within_the_interval_unless_forced() {
        let (enc, e, c) = (Fake::new(), Embedder::new(), counters());
        e.refresh_if_stale(&enc, &mut probe(&e, 1, false, &c), Duration::from_secs(1));
        assert_eq!(c.0.get(), 1);
        for _ in 0..3 {
            e.refresh_if_stale(&enc, &mut probe(&e, 1, false, &c), Duration::from_secs(1));
        }
        assert_eq!(c.0.get(), 1, "30초 안에는 캐시");
        e.refresh(&enc, &mut probe(&e, 1, false, &c), Duration::from_secs(1));
        assert_eq!(c.0.get(), 2, "탭이 보일 때는 바로 훑는다");
        *e.settled.lock().unwrap() = Instant::now().checked_sub(RELIST_AFTER + Duration::from_secs(1));
        let p = e.refresh_if_stale(&enc, &mut probe(&e, 5, false, &c), Duration::from_secs(1));
        assert_eq!((c.0.get(), p.indexed), (3, 1), "30초가 지나면 훑는다");
        assert_eq!(c.1.get(), 2, "바뀐 서명은 다시 읽는다");
        // 다 못 맞춘 상태는 캐시하지 않는다(이어서 만들어야 하니)
        let (e2, c2) = (Embedder::new(), counters());
        let docs: Vec<(String, u64, String, Vec<Unit>)> = (0..100).map(|i| (format!("n{i:03}.md"), 1, "노트".to_string(), vec![unit(&format!("메모 번호 {i} 내용"))])).collect();
        let loads = std::rc::Rc::new(std::cell::Cell::new(0));
        let mk = || -> Vec<Box<dyn Source>> { vec![Box::new(Mem { app: "note", docs: docs.clone(), fail: None, loads: loads.clone() })] };
        assert!(!e2.refresh_if_stale(&enc, &mut mk(), Duration::ZERO).complete());
        assert!(e2.refresh_if_stale(&enc, &mut mk(), Duration::ZERO).indexed > MIN_DOCS_PER_CALL, "덜 만든 색인은 질문마다 이어서 만든다");
        let _ = c2;
    }

    #[test]
    fn only_one_build_runs_at_a_time_and_the_other_reports_busy() {
        let enc = Fake::new();
        let e = Embedder::new();
        let g = e.build.lock().unwrap();
        let mut s: Vec<Box<dyn Source>> = vec![];
        assert!(e.refresh(&enc, &mut s, Duration::from_secs(1)).busy);
        drop(g);
        assert!(!e.refresh(&enc, &mut s, Duration::from_secs(1)).busy);
    }

    #[test]
    fn query_returns_the_best_chunk_per_document_in_cosine_order() {
        let enc = Fake::new();
        let e = Embedder::new();
        let (src, _) = mem("note", &[("a.md", 1, "", "스프링 압축 하중 계산"), ("b.md", 1, "", "볼트 체결 토크 표"), ("c.md", 1, "", "스프링 상수와 처짐")]);
        let mut s: Vec<Box<dyn Source>> = vec![Box::new(src)];
        e.refresh(&enc, &mut s, Duration::from_secs(1));
        let h = e.query(&enc, "스프링 상수 처짐", 2);
        assert_eq!(h.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["c.md", "a.md"]);
        assert!(h[0].cos > h[1].cos && h[0].cos <= 1.0001);
        assert_eq!(e.query(&enc, "  ", 5), vec![]);
    }

    #[test]
    fn the_whole_index_stops_at_the_chunk_cap() {
        let enc = Fake::new();
        let e = Embedder::new();
        e.index.lock().unwrap().chunks = MAX_CHUNKS; // 상한까지 찬 것으로
        let (src, _) = mem("note", &[("a.md", 1, "축", "베어링 수명 계산과 하중 조건")]);
        let mut s: Vec<Box<dyn Source>> = vec![Box::new(src)];
        let p = e.refresh(&enc, &mut s, Duration::from_secs(1));
        assert!(p.capped && !p.complete());
    }

    fn docs(v: &[&str]) -> Vec<(String, f32)> {
        v.iter().enumerate().map(|(i, s)| (s.to_string(), rank_score(i, v.len()))).collect()
    }
    fn sense(v: &[(&str, f32)]) -> Vec<(String, f32)> {
        v.iter().map(|(d, c)| (d.to_string(), *c)).collect()
    }

    #[test]
    fn mix_scores_text_and_sense_and_marks_where_each_came_from() {
        // 글자: a(1위)·b(2위)·c(3위). 뜻: b 0.60·d 0.50·a 0.20·e 0.10(문턱 아래)
        let m = mix(&docs(&["a", "b", "c"]), &sense(&[("b", 0.60), ("d", 0.50), ("a", 0.20), ("e", 0.10)]));
        let name = |x: &Mixed| match (x.text, x.sense) {
            (Some(t), _) => ["a", "b", "c"][t],
            (None, Some(s)) => ["b", "d", "a", "e"][s],
            _ => "?",
        };
        let order: Vec<(&str, Via)> = m.iter().map(|x| (name(x), x.via)).collect();
        // b: 0.7·1.0 + 0.3·0.5 = 0.85 · d: 0.7·0.8 = 0.56 · a: 0.7·0.2 + 0.3·1.0 = 0.44(뜻 0.20 은 문턱 아래라 글자로만 표시) · c: 0
        assert_eq!(order, [("b", Via::Both), ("d", Via::Sense), ("a", Via::Text), ("c", Via::Text)]);
        assert!((m[0].score - 0.85).abs() < 1e-6 && (m[1].score - 0.56).abs() < 1e-6 && (m[2].score - 0.44).abs() < 1e-6, "{:?}", m.iter().map(|x| x.score).collect::<Vec<_>>());
        // 문턱 아래 뜻-only(e 0.10)는 안 나온다
        assert!(m.iter().all(|x| name(x) != "e"));
    }

    #[test]
    fn mix_threshold_and_degenerate_cases() {
        // 글자 줄이 없으면 문턱 이상인 뜻 항목만
        let m = mix(&[], &sense(&[("x", 0.45), ("y", 0.30), ("z", 0.29)]));
        assert_eq!(m.len(), 2);
        assert!(m.iter().all(|x| x.via == Via::Sense && x.text.is_none()));
        // 뜻 줄이 없으면 글자 줄 그대로(순위 순)
        let m = mix(&docs(&["a", "b"]), &[]);
        assert_eq!(m.iter().map(|x| x.text.unwrap()).collect::<Vec<_>>(), [0, 1]);
        assert!(m.iter().all(|x| x.via == Via::Text));
        // 글자 한 줄 · 뜻 한 줄(max == min)이면 뜻은 1.0
        let m = mix(&docs(&["a"]), &sense(&[("a", 0.5)]));
        assert!((m[0].score - 1.0).abs() < 1e-6 && m[0].via == Via::Both);
        // 같은 문서가 글자 줄에 둘이면 뜻 점수는 처음 줄에만, 뜻-only 로도 다시 안 나온다
        let m = mix(&docs(&["a", "a"]), &sense(&[("a", 0.6), ("b", 0.4)]));
        assert_eq!(m.iter().filter(|x| x.sense == Some(0)).count(), 1);
        assert_eq!(m.len(), 3);
        // 뜻 쪽은 상위 POOL 만 본다
        let many: Vec<(String, f32)> = (0..80).map(|i| (format!("d{i}"), 0.9 - i as f32 * 0.005)).collect();
        assert_eq!(mix(&[], &many).len(), POOL);
    }

    #[test]
    fn model_candidates_prefer_env_then_install_sibling_then_exe_dir_then_state() {
        let exe = Path::new("/inst/designer/ergo-designer.exe");
        let state = Path::new("/state/ErgoDesigner");
        let c = model_candidates(Some(exe), state);
        let tail: Vec<&Path> = c.iter().rev().take(3).map(PathBuf::as_path).collect();
        assert_eq!(tail[0], Path::new("/state/ErgoDesigner/models/blink-v1"));
        assert_eq!(tail[1], Path::new("/inst/designer/models/blink-v1"));
        assert_eq!(tail[2], Path::new("/inst/models/blink-v1"));
    }

    /// 시험용 모델 자산: 작은 가짜 파일 셋을 zip 으로 묶고 풀어 낸 파일의 크기·sha256 명세와 zip 이름을 돌려준다.
    /// `tamper` = 큰 파일 한 바이트를 바꿔 넣는다(zip 은 멀쩡 — 풀어 낸 파일 해시가 잡아야 한다), `skip` = 그 이름의 파일을 zip 에서 뺀다
    fn fake_asset(dir: &Path, tamper: bool, skip: Option<&str>) -> (Vec<FileSpec>, String) {
        use std::io::Write;
        let files: Vec<(&str, Vec<u8>)> = vec![("config.json", b"{}".to_vec()), ("model.safetensors", vec![7u8; 5000]), ("tokenizer.json", b"[1,2,3]".to_vec())];
        let specs: Vec<FileSpec> = files.iter().map(|(n, b)| FileSpec { name: (*n).into(), bytes: b.len() as u64, sha256: sha256_hex(b) }).collect();
        let mut z = zip::ZipWriter::new(std::fs::File::create(dir.join("ergo-model-blink-v1.zip")).unwrap());
        for (n, b) in &files {
            if skip == Some(*n) {
                continue;
            }
            z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap();
            let mut b = b.clone();
            if tamper && *n == "model.safetensors" {
                b[0] ^= 1;
            }
            z.write_all(&b).unwrap();
        }
        z.finish().unwrap();
        (specs, "ergo-model-blink-v1.zip".into())
    }

    /// 시험용 설치: `<t>/Ergo/designer`(앱 폴더)·`<t>/updates`(업데이트 zip 이 있는 곳). `mark` = 설치기 표지(`files.lst`)를 둔다
    fn fake_install(t: &Path, mark: bool) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        let (updates, install) = (t.join("updates"), t.join("Ergo").join("designer"));
        std::fs::create_dir_all(&updates).unwrap();
        std::fs::create_dir_all(&install).unwrap();
        if mark {
            std::fs::write(t.join("Ergo").join(INSTALL_MARK), "x").unwrap();
        }
        (updates.join("ErgoDesigner-9.9.9.zip"), install, updates, t.join("Ergo").join("models").join("blink-v1"))
    }

    /// 결함 찾기 3: 업데이트만 받은 설치 — 업데이트 zip 옆 모델 자산을 검증해 `models\blink-v1` 에 놓는다. 이미 맞게 있으면 건드리지 않는다.
    #[test]
    fn update_places_the_model_asset_only_when_missing_or_wrong_and_only_after_verifying() {
        let t = tempfile::tempdir().unwrap();
        let (zip_path, install, updates, target) = fake_install(t.path(), true);
        let (specs, name) = fake_asset(&updates, false, None);
        // 자산이 없으면 아무것도 안 한다
        let nothing = tempfile::tempdir().unwrap();
        assert_eq!(ensure_model_with(&nothing.path().join("x.zip"), &install, &specs, &name), Ok(ModelFetch::NoAsset));
        assert!(!target.exists());
        // 없으면 놓는다 — 놓은 폴더는 명세와 맞다
        assert_eq!(ensure_model_with(&zip_path, &install, &specs, &name), Ok(ModelFetch::Placed));
        assert!(read_verified_with(&target, specs.clone()).is_ok());
        assert!(!target.parent().unwrap().join(".blink-v1.part").exists() && !target.parent().unwrap().join(".blink-v1.old").exists(), "임시 폴더가 남지 않는다");
        // 맞게 있으면 그대로(자산을 지워도 된다)
        let mtime = std::fs::metadata(target.join("config.json")).unwrap().modified().unwrap();
        assert_eq!(ensure_model_with(&zip_path, &install, &specs, &name), Ok(ModelFetch::Present));
        assert_eq!(std::fs::metadata(target.join("config.json")).unwrap().modified().unwrap(), mtime);
        // 해시가 다른(깨진) 폴더면 바꾼다
        std::fs::write(target.join("model.safetensors"), b"broken").unwrap();
        assert_eq!(ensure_model_with(&zip_path, &install, &specs, &name), Ok(ModelFetch::Placed));
        assert!(read_verified_with(&target, specs.clone()).is_ok());
    }

    /// 결함 찾기 2회차 7: 설치기 표지(`files.lst`)가 없는 곳(업데이트 zip 을 아무 데나 푼 경우)에는 모델을 놓지 않는다
    #[test]
    fn the_model_is_not_placed_where_the_installer_left_no_mark() {
        let t = tempfile::tempdir().unwrap();
        let (zip_path, install, updates, target) = fake_install(t.path(), false);
        let (specs, name) = fake_asset(&updates, false, None);
        assert_eq!(ensure_model_with(&zip_path, &install, &specs, &name), Ok(ModelFetch::NotInstalled));
        assert!(!target.exists() && !target.parent().unwrap().exists(), "models 폴더도 만들지 않는다");
    }

    /// GitHub 길: 모델이 없거나 틀릴 때만 받으러 가고, 받은 것이 명세와 다르면 버린다. 릴리스에 없으면 조용히 NoAsset
    #[test]
    fn edge_the_model_is_fetched_only_when_missing_or_wrong() {
        let t = tempfile::tempdir().unwrap();
        let (_, install, updates, target) = fake_install(t.path(), true);
        let (specs, name) = fake_asset(&updates, true, None);
        let zip = updates.join(&name);
        assert_eq!(place_model(&install, &specs, &name, || Ok(None)), Ok(ModelFetch::NoAsset));
        assert_eq!(place_model(&install, &specs, &name, || Err("끊김".into())), Err("끊김".into()));
        assert!(place_model(&install, &specs, &name, || Ok(Some(zip.clone()))).unwrap_err().contains("sha256"));
        assert!(!target.exists());
        fake_asset(&updates, false, None);
        assert_eq!(place_model(&install, &specs, &name, || Ok(Some(zip.clone()))), Ok(ModelFetch::Placed));
        assert_eq!(place_model(&install, &specs, &name, || panic!("맞는 모델이 있는데 받으러 갔다")), Ok(ModelFetch::Present));
        std::fs::write(target.join("config.json"), b"broken").unwrap();
        assert_eq!(place_model(&install, &specs, &name, || Ok(Some(zip.clone()))), Ok(ModelFetch::Placed));
        let bare = tempfile::tempdir().unwrap();
        let (_, install, _, _) = fake_install(bare.path(), false);
        assert_eq!(place_model(&install, &specs, &name, || panic!("설치기가 깐 곳이 아닌데 받으러 갔다")), Ok(ModelFetch::NotInstalled));
    }

    #[test]
    fn a_bad_model_asset_changes_nothing_and_leaves_no_temp_folder() {
        let t = tempfile::tempdir().unwrap();
        let (zip_path, install, updates, target) = fake_install(t.path(), true);
        let part = target.parent().unwrap().join(".blink-v1.part");
        // 1) 풀어 낸 파일 하나가 바뀌었다(zip 은 멀쩡) — 풀어 낸 파일 검증이 잡는다. 옛 폴더는 그대로.
        let (specs, name) = fake_asset(&updates, true, None);
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("config.json"), b"old").unwrap();
        let err = ensure_model_with(&zip_path, &install, &specs, &name).unwrap_err();
        assert!(err.contains("sha256"), "{err}");
        assert_eq!(std::fs::read(target.join("config.json")).unwrap(), b"old", "실패하면 있던 것을 건드리지 않는다");
        assert!(!part.exists(), "실패한 임시 폴더는 치운다");
        // 2) zip 에 파일 하나가 없다(풀다 멈춤)
        let (specs, name) = fake_asset(&updates, false, Some("tokenizer.json"));
        let err = ensure_model_with(&zip_path, &install, &specs, &name).unwrap_err();
        assert!(err.contains("tokenizer.json"), "{err}");
        assert!(!part.exists(), "풀다 멈춰도 임시 폴더는 치운다");
        // 3) 엉뚱하게 큰 파일은 읽지 않는다
        std::fs::write(updates.join("ergo-model-blink-v1.zip"), vec![0u8; 5 * 1024 * 1024]).unwrap();
        assert!(ensure_model_with(&zip_path, &install, &specs, &name).unwrap_err().contains("너무 커요"));
        // 4) zip 이 아니다
        std::fs::write(updates.join("ergo-model-blink-v1.zip"), b"not a zip").unwrap();
        assert!(ensure_model_with(&zip_path, &install, &specs, &name).is_err());
        assert_eq!(std::fs::read(target.join("config.json")).unwrap(), b"old");
        assert!(!part.exists());
    }

    #[test]
    fn the_manifest_names_the_release_asset_without_pinning_its_zip_bytes_and_it_is_not_in_the_update_zip() {
        assert_eq!(manifest_asset_name().as_deref(), Some("ergo-model-blink-v1.zip"));
        let v: Value = serde_json::from_str(MANIFEST).unwrap();
        assert!(v["asset"].get("sha256").is_none() && v["asset"].get("bytes").is_none(), "zip 바이트는 zlib 판에 묶이므로 고정하지 않는다 — 풀어 낸 파일(files)만 고정한다");
        let pack = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../test/pack_update.py")).unwrap();
        assert!(!pack.contains("models/blink") && !pack.contains("ergo-model"), "업데이트 zip 에는 모델을 싣지 않는다");
    }

    #[test]
    fn the_manifest_lists_the_three_model_files_with_sha256() {
        let f = manifest_files();
        assert_eq!(f.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), ["config.json", "model.safetensors", "tokenizer.json"]);
        assert!(f.iter().all(|x| x.sha256.len() == 64 && x.sha256.chars().all(|c| c.is_ascii_hexdigit()) && x.bytes > 0));
    }

    #[test]
    fn a_missing_or_tampered_model_folder_is_refused_with_a_reason() {
        let t = tempfile::tempdir().unwrap();
        let err = load_model(&[t.path().join("없음")]).err().unwrap();
        assert_eq!(err, "뜻으로 찾기 모델이 없어요 — 앱을 켤 때나 업데이트할 때 받아요");
        // 파일이 있어도 크기·해시가 다르면 올리지 않는다
        for f in manifest_files() {
            std::fs::write(t.path().join(&f.name), b"x").unwrap();
        }
        let err = load_model(&[t.path().to_path_buf()]).err().unwrap();
        assert!(err.contains("맞지 않아요") && !err.contains(t.path().to_str().unwrap()), "화면 문구에 사용자 폴더 경로가 안 보인다: {err}");
    }

    // ---- 진짜 모델 시험(모델 폴더가 있어야 한다 — `ERGO_EMBED_MODEL=<폴더> cargo test embed::tests::real -- --ignored --nocapture`) ----

    const QUALITY: &str = include_str!("../testdata/embed-quality.json");

    fn real() -> Arc<dyn Encoder> {
        load_model(&model_candidates(None, Path::new("/없음"))).expect("ERGO_EMBED_MODEL 폴더가 필요해요")
    }

    struct Eval {
        notes: Vec<String>,
        queries: Vec<(String, Vec<usize>, String)>,
    }

    fn eval_set() -> Eval {
        let v: Value = serde_json::from_str(QUALITY).unwrap();
        Eval {
            notes: v["notes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_string()).collect(),
            queries: v["queries"].as_array().unwrap().iter().map(|q| (q["q"].as_str().unwrap().to_string(), q["rel"].as_array().unwrap().iter().map(|x| x.as_u64().unwrap() as usize).collect(), q["kind"].as_str().unwrap().to_string())).collect(),
        }
    }

    /// (R@5, MRR) — 정답 노트가 상위 5 안에 든 비율, 정답 순위의 역수 평균
    fn score(ranks: &[Option<usize>]) -> (f32, f32) {
        let n = ranks.len() as f32;
        (ranks.iter().filter(|r| r.is_some_and(|r| r < 5)).count() as f32 / n, ranks.iter().map(|r| r.map_or(0.0, |r| 1.0 / (r + 1) as f32)).sum::<f32>() / n)
    }

    /// 지어낸 한국어 노트 46개·질의 42개(report 의 data/quality.json) — 뜻 질의는 글자가 다르고 뜻만 같다. 진짜 자료는 열지 않는다.
    #[test]
    #[ignore = "모델 폴더 필요"]
    fn real_model_quality_on_invented_korean_notes() {
        let enc = real();
        let ev = eval_set();
        let e = Embedder::new();
        let docs: Vec<(String, u64, String, Vec<Unit>)> = ev.notes.iter().enumerate().map(|(i, n)| (format!("n{i:02}"), 1, String::new(), vec![unit(n)])).collect();
        let loads = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut s: Vec<Box<dyn Source>> = vec![Box::new(Mem { app: "note", docs, fail: None, loads })];
        e.refresh(&*enc, &mut s, Duration::from_secs(30));
        let id = |i: usize| format!("n{i:02}");
        let mut sense_ranks = vec![];
        let mut gated_ranks = vec![]; // 뜻만 + 같은 코사인 문턱(섞기와 같은 조건 — 문턱 아래는 안 보인다)
        let mut mixed_ranks = vec![];
        let kinds: Vec<&str> = vec!["sem", "kw", "id"];
        type Ranks = Vec<Option<usize>>;
        let mut by_kind: HashMap<&str, (Ranks, Ranks)> = HashMap::new();
        for (q, rel, kind) in &ev.queries {
            let hits = e.query(&*enc, q, POOL);
            let sense: Vec<(String, f32)> = hits.iter().map(|h| (h.id.clone(), h.cos)).collect();
            let r = hits.iter().position(|h| rel.iter().any(|r| h.id == id(*r)));
            // 글자 찾기 흉내: 낱말(공백 기준)이 모두 든 노트(공급자와 같은 규칙), 들어 있는 순서
            let terms: Vec<String> = q.split_whitespace().map(|t| t.to_lowercase()).collect();
            let lex: Vec<String> = ev.notes.iter().enumerate().filter(|(_, n)| terms.iter().all(|t| n.to_lowercase().contains(t))).map(|(i, _)| id(i)).collect();
            let text: Vec<(String, f32)> = lex.iter().enumerate().map(|(i, d)| (d.clone(), rank_score(i, lex.len()))).collect();
            let m = mix(&text, &sense);
            let key = |x: &Mixed| x.text.map(|t| text[t].0.clone()).or_else(|| x.sense.map(|s| sense[s].0.clone())).unwrap();
            let mr = m.iter().position(|x| rel.iter().any(|r| key(x) == id(*r)));
            sense_ranks.push(r);
            gated_ranks.push(hits.iter().filter(|h| h.cos >= MIN_COS).position(|h| rel.iter().any(|r| h.id == id(*r))));
            mixed_ranks.push(mr);
            let k = by_kind.entry(kinds.iter().find(|k| **k == kind).unwrap()).or_default();
            k.0.push(r);
            k.1.push(mr);
        }
        let (r5, mrr) = score(&sense_ranks);
        let (mr5, mmrr) = score(&mixed_ranks);
        let (g5, gmrr) = score(&gated_ranks);
        println!("전체 42 — 뜻만 R@5 {r5:.2} MRR {mrr:.2} · 뜻만+문턱 {MIN_COS} R@5 {g5:.2} MRR {gmrr:.2} · 글자와 섞기 R@5 {mr5:.2} MRR {mmrr:.2}");
        for k in &kinds {
            let (a, b) = &by_kind[k];
            let (s5, sm) = score(a);
            let (m5, mm) = score(b);
            println!("  {k:<3} {:>2}개 — 뜻만 R@5 {s5:.2} MRR {sm:.2} · 섞기 R@5 {m5:.2} MRR {mm:.2}", a.len());
        }
        let (sem5, _) = score(&by_kind["sem"].0);
        assert!(r5 >= 0.80 && mrr >= 0.75, "report 의 blink 값(R@5 0.88·MRR 0.88)에서 크게 떨어졌다: {r5} {mrr}");
        assert!(sem5 >= 0.70, "뜻 질의 R@5 {sem5}");
        // 문턱 아래 정답은 일부러 안 보이므로(문턱은 무관한 글을 거르는 값) 섞기는 '뜻만+문턱'과 견준다 — 글자 줄을 섞어도 그보다 나빠지면 안 된다
        assert!(mr5 >= g5 - 0.02 && mmrr >= gmrr - 0.02, "섞기가 뜻만+문턱보다 나빠졌다: {mr5} {mmrr} < {g5} {gmrr}");
    }

    /// R0747: 노트를 문단 토막(`paragraph_units`)으로 색인해도 뜻 찾기 품질이 떨어지지 않는다 — 통짜 한 토막과 같은 질의 42개로 견준다
    #[test]
    #[ignore = "모델 폴더 필요"]
    fn real_model_quality_with_paragraph_units_matches_one_unit_per_note() {
        let enc = real();
        let ev = eval_set();
        let r5 = |paras: bool| {
            let e = Embedder::new();
            let docs: Vec<(String, u64, String, Vec<Unit>)> = ev.notes.iter().enumerate().map(|(i, n)| (format!("n{i:02}"), 1, String::new(), if paras { packed_paragraph_units(n, 0) } else { vec![unit(n)] })).collect();
            let loads = std::rc::Rc::new(std::cell::Cell::new(0));
            let mut s: Vec<Box<dyn Source>> = vec![Box::new(Mem { app: "note", docs, fail: None, loads })];
            e.refresh(&*enc, &mut s, Duration::from_secs(30));
            let ranks: Vec<Option<usize>> = ev.queries.iter().map(|(q, rel, _)| e.query(&*enc, q, POOL).iter().position(|h| rel.iter().any(|r| h.id == format!("n{r:02}")))).collect();
            score(&ranks)
        };
        let (one, para) = (r5(false), r5(true));
        println!("통짜 R@5 {:.2} MRR {:.2} · 문단 토막 R@5 {:.2} MRR {:.2}", one.0, one.1, para.0, para.1);
        assert!(para.0 >= one.0 - 0.03 && para.1 >= one.1 - 0.03, "문단 토막이 통짜보다 나빠졌다: {para:?} < {one:?}");
    }

    /// 속도·메모리: 합성 노트 볼트(파일 N 개)를 NoteSource 로 읽어 색인하고 찾는다
    #[test]
    #[ignore = "모델 폴더 필요"]
    fn real_model_speed_on_a_synthetic_vault() {
        let enc_t = Instant::now();
        let enc = real();
        println!("모델 적재 {:?}", enc_t.elapsed());
        let ev = eval_set();
        let t = tempfile::tempdir().unwrap();
        let n_files: usize = std::env::var("ERGO_EMBED_FILES").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
        for i in 0..n_files {
            let body: String = (0..5).map(|j| ev.notes[(i * 7 + j * 13) % ev.notes.len()].clone()).collect::<Vec<_>>().join("\n\n");
            let dir = t.path().join(format!("폴더{:02}", i % 40));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(format!("노트 {i:05}.md")), format!("# 노트 {i}\n\n{body}\n")).unwrap();
        }
        let e = Embedder::new();
        let rss0 = rss_kb();
        let t0 = Instant::now();
        let mut s: Vec<Box<dyn Source>> = vec![Box::new(crate::embed_src::NoteSource::new(Some(t.path().to_path_buf())))];
        let p = e.refresh(&*enc, &mut s, Duration::from_secs(600));
        let first = t0.elapsed();
        let rss1 = rss_kb();
        let t1 = Instant::now();
        let p2 = e.refresh(&*enc, &mut s, Duration::from_secs(600));
        let again = t1.elapsed();
        let mut qs = vec![];
        for (q, _, _) in ev.queries.iter().take(20) {
            let t = Instant::now();
            let h = e.query(&*enc, q, POOL);
            qs.push((t.elapsed(), h.len()));
        }
        qs.sort();
        let chunks = e.index.lock().unwrap().chunks;
        println!("파일 {n_files} → 문서 {}·덩이 {chunks} · 처음 색인 {first:?} · 바뀐 것 없을 때 다시 {again:?} · 질의 중앙값 {:?}·최대 {:?} · RSS 적재 전 {rss0} KB → 색인 뒤 {rss1} KB", p.indexed, qs[qs.len() / 2].0, qs[qs.len() - 1].0);
        assert!(p.complete() && p2.complete());
    }

    fn rss_kb() -> u64 {
        std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok())).unwrap_or(0)
    }

    /// 문턱 조정용 관찰(값을 찍기만 한다): 정답의 코사인·순위와, 노트와 무관한 질의의 1위 코사인
    #[test]
    #[ignore = "모델 폴더 필요"]
    fn real_model_cosine_distribution() {
        let enc = real();
        let ev = eval_set();
        let e = Embedder::new();
        let docs: Vec<(String, u64, String, Vec<Unit>)> = ev.notes.iter().enumerate().map(|(i, n)| (format!("n{i:02}"), 1, String::new(), vec![unit(n)])).collect();
        let loads = std::rc::Rc::new(std::cell::Cell::new(0));
        let mut s: Vec<Box<dyn Source>> = vec![Box::new(Mem { app: "note", docs, fail: None, loads })];
        e.refresh(&*enc, &mut s, Duration::from_secs(30));
        let mut ans: Vec<(f32, usize, String)> = vec![];
        for (q, rel, kind) in &ev.queries {
            let hits = e.query(&*enc, q, 46);
            let (rank, cos) = hits.iter().enumerate().find(|(_, h)| rel.iter().any(|r| h.id == format!("n{r:02}"))).map(|(i, h)| (i, h.cos)).unwrap();
            ans.push((cos, rank, kind.clone()));
        }
        ans.sort_by(|a, b| a.0.total_cmp(&b.0));
        for t in [0.15f32, 0.20, 0.25, 0.30, 0.35] {
            let sem: Vec<_> = ans.iter().filter(|a| a.2 == "sem").collect();
            let kept_top5 = sem.iter().filter(|a| a.0 >= t && a.1 < 5).count();
            let top5 = sem.iter().filter(|a| a.1 < 5).count();
            println!("문턱 {t:.2}: 뜻 질의 {}개 중 정답이 상위5 안이고 문턱 이상 {kept_top5} (문턱 없이 상위5 {top5})", sem.len());
        }
        println!("정답 코사인 하위 8: {:?}", ans.iter().take(8).map(|a| (format!("{:.2}", a.0), a.1, a.2.as_str())).collect::<Vec<_>>());
        let off = ["오늘 저녁 메뉴로 김치찌개 끓이는 법", "주말에 제주도 여행 갈 때 렌터카 예약", "프로야구 시즌 개막전 선발 투수", "새로 나온 스마트폰 카메라 비교", "기타 코드 잡는 법과 연습 순서", "강아지 산책 시간과 사료 양", "다음 달 연말 모임 장소 정하기", "영어 회화 공부 앱 추천"];
        let mut top: Vec<f32> = off.iter().map(|q| e.query(&*enc, q, 1)[0].cos).collect();
        top.sort_by(|a, b| a.total_cmp(b));
        println!("무관 질의 8개의 1위 코사인(작은 순): {:?}", top.iter().map(|c| format!("{c:.2}")).collect::<Vec<_>>());
    }
}
