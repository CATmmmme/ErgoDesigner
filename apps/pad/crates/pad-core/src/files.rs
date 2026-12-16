//! 파일 읽기·쓰기 함수(`readcsv`·`writecsv` …, W7-6 P5-IO2)의 호스트 통로. pad-core 는 파일을 열지 않는다 —
//! 엔진이 '이 문서가 읽으려는/쓰려는 경로'를 식에서 정적으로 뽑아 내놓고(`Engine::file_requests`),
//! 호스트(pad-app)가 경로 검사·읽기·해독을 해서 [`LoadedFile`] 로 넣는다(`Engine::set_files`). include 의 `set_include` 와 같은 꼴이다.
//! 쓰기는 평가가 [`PendingWrite`] 를 남기기만 하고, 호스트가 쓰기 승인을 확인해 파일을 쓴 뒤 `Engine::mark_written` 으로 알린다.
//! 영역 서명에는 읽은 내용의 지문과 쓴 내용의 지문이 든다 — 파일이 바뀌거나 쓰기가 끝나면 그 영역만 다시 계산된다.
use pad_parse::{Expr, Rhs, Source, Stmt};
use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::{Arc, Mutex},
};

/// 식 한 문서가 가리킬 수 있는 서로 다른 파일 수 상한 `[AI 제안]`.
pub const MAX_FILES: usize = 64;
/// 읽는 파일 바이트 상한 `[AI 제안]`(include 와 같은 32 MiB).
pub const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
/// 읽는 `.wasm` 바이트 상한 `[AI 제안]` — 숫자 계산 플러그인은 수십 KiB, Rust 로 만든 큰 것도 1 MiB 안쪽이라 32 MiB 를 다 받지 않는다(검증·번역 시간을 줄인다).
pub const MAX_WASM_BYTES: usize = 1024 * 1024;

/// Python 사용자 함수 파일(`.py`) 바이트 상한 `[AI 제안]` — 소스 글이 요청 한 줄에 실려 보조에 간다(1 MiB 면 손으로 쓴 함수 파일에 넉넉하다).
pub const MAX_PY_BYTES: usize = 1024 * 1024;

/// 파일 함수가 가리키는 파일 갈래.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileKind {
    Csv,
    Text,
    Json,
    Wav,
    /// 로컬 라이브러리 폴더의 표 csv(`lib`, W7-9 LB1). 읽기 전용이고 `path` 는 확장자 없는 표 이름이다.
    Table,
    /// `wasm_call` 의 `.wasm` 바이너리(W9-3 UF2).
    Wasm,
    /// Python 사용자 함수 파일(`py_call`, W9-2 UF1). 값은 소스 글(`FileValue::Text`) — 호스트가 검사한 핸들에서 한 번 읽은 바이트 그대로 보조에 보낸다.
    Py,
}

/// 이름이 파일 함수(`readcsv`·`writetext`·`lib` 등)인가.
pub fn is_file_function(name: &str) -> bool {
    FileKind::of_function(name).is_some()
}

impl FileKind {
    /// 파일 함수 이름 → (갈래, 쓰기인가).
    fn of_function(name: &str) -> Option<(Self, bool)> {
        Some(match name {
            "readcsv" => (Self::Csv, false),
            "readtext" => (Self::Text, false),
            "readjson" => (Self::Json, false),
            "readwav" => (Self::Wav, false),
            "lib" => (Self::Table, false),
            "wasm_call" => (Self::Wasm, false),
            "py_call" => (Self::Py, false),
            "writecsv" => (Self::Csv, true),
            "writetext" => (Self::Text, true),
            _ => return None,
        })
    }
}

/// 읽을 파일 하나: 갈래와 문서 폴더 기준 상대 경로(글 상수).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FileKey {
    pub kind: FileKind,
    pub path: String,
}

/// 엔진이 호스트에 내놓는 요청.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FileRequest {
    Read(FileKey),
    Write(FileKey),
}

/// 해독된 파일 내용(호스트가 만든다) 또는 쓸 내용(평가가 만든다). 행렬은 행 우선 실수.
#[derive(Clone, Debug, PartialEq)]
pub enum FileValue {
    Matrix { rows: usize, cols: usize, data: Vec<f64> },
    Text(String),
    Json(serde_json::Value),
    /// 표본은 `rows × channels` 행 우선, 16비트 PCM 을 32768 로 나눈 값.
    Wav { rate: u32, channels: usize, bits: u16, rows: usize, data: Vec<f64> },
    /// 라이브러리 표: 호스트가 `csvio::table_of` 로 해독한 그대로(1행 이름·단위 줄·1열 행 이름).
    Table(crate::regions::table::Spec),
    /// 해독하지 않은 바이트(`.wasm`) — 검증·번역은 `wasm_call` 이 한다.
    Bytes(Vec<u8>),
}

impl FileValue {
    /// 쓸 내용의 지문(같은 내용이면 같다).
    pub fn digest(&self) -> u64 {
        let mut h = DefaultHasher::new();
        match self {
            Self::Matrix { rows, cols, data } => {
                (rows, cols).hash(&mut h);
                data.iter().for_each(|v| v.to_bits().hash(&mut h));
            }
            Self::Text(s) => s.hash(&mut h),
            Self::Json(v) => v.to_string().hash(&mut h),
            Self::Table(s) => format!("{s:?}").hash(&mut h),
            Self::Bytes(b) => b.hash(&mut h),
            Self::Wav { rate, channels, bits, rows, data } => {
                (rate, channels, bits, rows).hash(&mut h);
                data.iter().for_each(|v| v.to_bits().hash(&mut h));
            }
        }
        h.finish()
    }
}

/// 호스트가 읽어 넣은 파일. `fingerprint` 는 파일 바이트의 지문 — 영역 서명에 들어간다. 읽기·해독 실패도 이 모양이다(`value` 가 오류 글).
#[derive(Clone, Debug, PartialEq)]
pub struct LoadedFile {
    pub value: Result<FileValue, String>,
    pub fingerprint: u64,
}

/// 파일 바이트의 지문.
pub fn fingerprint(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    h.finish()
}

/// 평가가 남긴 '쓸 것'. 호스트가 쓰기 승인을 확인한 뒤에만 파일로 쓴다.
#[derive(Clone, Debug, PartialEq)]
pub struct PendingWrite {
    pub region: String,
    pub key: FileKey,
    pub data: FileValue,
    pub digest: u64,
}

/// 엔진이 쥐는 파일 상태(문서에 저장되지 않는 창 상태). 복제는 싸다(내용은 `Arc`).
#[derive(Clone, Debug, Default)]
pub struct FileSet {
    loaded: BTreeMap<FileKey, Arc<LoadedFile>>,
    /// 경로 → (호스트가 쓴 내용의 지문, 쓴 파일 바이트의 지문). 같은 내용 지문의 쓰기는 이미 끝난 것이다(승인 한 번 = 쓰기 한 번).
    /// 바이트 지문은 '지금 디스크의 파일이 우리가 마지막에 쓴 것인가'를 가리는 데 쓴다.
    written: BTreeMap<String, (u64, u64)>,
    /// 영역마다 마지막 평가가 실제로 `file_write` 를 부른 것만(삽입 순서 — 같은 경로면 나중 것이 이긴다).
    pending: Arc<Mutex<Vec<PendingWrite>>>,
}

impl FileSet {
    pub(crate) fn get(&self, kind: FileKind, path: &str) -> Option<Arc<LoadedFile>> {
        self.loaded.get(&FileKey { kind, path: path.to_owned() }).cloned()
    }

    pub(crate) fn set_loaded(&mut self, loaded: BTreeMap<FileKey, LoadedFile>) -> bool {
        let same = loaded.len() == self.loaded.len() && loaded.iter().all(|(k, v)| self.loaded.get(k).is_some_and(|old| **old == *v));
        if !same {
            self.loaded = loaded.into_iter().map(|(k, v)| (k, Arc::new(v))).collect();
        }
        !same
    }

    pub(crate) fn mark_written(&mut self, path: &str, digest: u64, file_fingerprint: u64) -> bool {
        self.written.insert(path.to_owned(), (digest, file_fingerprint)) != Some((digest, file_fingerprint))
    }

    /// 쓰기를 호스트가 이미 한 경로인가.
    pub fn was_written(&self, path: &str) -> bool {
        self.written.contains_key(path)
    }

    /// 호스트가 `path` 에 마지막으로 쓴 파일 바이트의 지문. 쓴 적 없으면 None.
    pub fn written_fingerprint(&self, path: &str) -> Option<u64> {
        self.written.get(path).map(|w| w.1)
    }

    /// 영역 서명용 지문: 읽기는 읽은 내용·오류 여부, 쓰기는 호스트가 끝낸 쓰기의 지문. 안 읽었으면 0.
    pub(crate) fn state_of(&self, request: &FileRequest) -> u64 {
        match request {
            FileRequest::Read(key) => self.loaded.get(key).map_or(0, |l| l.fingerprint << 1 | u64::from(l.value.is_ok())),
            FileRequest::Write(key) => self.written.get(&key.path).map_or(0, |w| w.0),
        }
    }

    /// 평가가 부른다: 쓸 것을 남기고, 이 내용이 이미 쓰였으면 Ok, 아니면 승인 필요 오류 글.
    pub(crate) fn write(&self, region: &str, key: FileKey, data: FileValue) -> Result<(), String> {
        let digest = data.digest();
        let done = self.written.get(&key.path).is_some_and(|w| w.0 == digest);
        let path = key.path.clone();
        if let Ok(mut pending) = self.pending.lock() {
            pending.retain(|p| !(p.region == region && p.key.path == path));
            pending.push(PendingWrite { region: region.to_owned(), key, data, digest });
        }
        if done { Ok(()) } else { Err(format!("쓰기 승인 필요: '{path}' — 저장 대화상자로 이 파일을 승인하면 한 번 씁니다")) }
    }

    /// 영역을 다시 평가하기 시작할 때: 그 영역이 지난 평가에서 남긴 쓸 것을 지운다(이번 평가가 실제로 부르는 것만 남게).
    pub(crate) fn clear_region(&self, region: &str) {
        if let Ok(mut pending) = self.pending.lock() {
            pending.retain(|p| p.region != region);
        }
    }

    /// 쓸 것 목록. 같은 경로는 나중에 남긴 것 하나만.
    pub(crate) fn pending(&self) -> Vec<PendingWrite> {
        let all = self.pending.lock().map(|p| p.clone()).unwrap_or_default();
        all.iter().enumerate().filter(|(i, p)| !all[i + 1..].iter().any(|q| q.key.path == p.key.path)).map(|(_, p)| p.clone()).collect()
    }
}

/// 식 문장에서 파일 함수 호출의 경로(글 상수 첫 인자)를 모은다. 경로가 글 상수가 아닌 호출은 요청에 넣지 않는다 — 읽어 주지 않으므로 평가가 오류 값을 낸다.
pub(crate) fn requests_of(source: &Source) -> Vec<FileRequest> {
    let mut out = Vec::new();
    match source {
        Source::Fragment(e) => scan(e, &mut out),
        Source::Statement(stmt) => match stmt {
            Stmt::Def { rhs, .. } | Stmt::Global { rhs, .. } => match rhs {
                Rhs::Expr(e) => scan(e, &mut out),
                Rhs::Range { start, next, end } => [Some(start), next.as_ref(), Some(end)].into_iter().flatten().for_each(|e| scan(e, &mut out)),
            },
            Stmt::Eval { expr, .. } => scan(expr, &mut out),
            Stmt::Symbolic { expr, args, .. } => std::iter::once(expr).chain(args).for_each(|e| scan(e, &mut out)),
            Stmt::UnitDef { .. } | Stmt::Clear(_) => {}
        },
    }
    out.sort();
    out.dedup();
    out
}

fn scan(e: &Expr, out: &mut Vec<FileRequest>) {
    match e {
        Expr::Call(callee, args) => {
            if let Expr::Ident(name) = &**callee
                && let Some((kind, write)) = FileKind::of_function(&name.to_string())
                && let Some(Expr::Str(path)) = args.first()
            {
                let key = FileKey { kind, path: path.clone() };
                out.push(if write { FileRequest::Write(key) } else { FileRequest::Read(key) });
            }
            scan(callee, out);
            args.iter().for_each(|a| scan(a, out));
        }
        Expr::Paren(a) | Expr::Unary(_, a) | Expr::Field(a, _) | Expr::Fact(a) | Expr::Conv(a, _) => scan(a, out),
        Expr::Binary(_, a, b) => {
            scan(a, out);
            scan(b, out);
        }
        Expr::Index(a, rest) => std::iter::once(&**a).chain(rest).for_each(|x| scan(x, out)),
        Expr::Matrix(rows) => rows.iter().flatten().for_each(|x| scan(x, out)),
        Expr::Binder(_, args) => args.iter().for_each(|x| scan(x, out)),
        Expr::Num(_) | Expr::Imag(..) | Expr::Str(_) | Expr::Ident(_) | Expr::Special(_) | Expr::Inf => {}
    }
}
