//! 암호문 저장소 — `sync_server.py` 의 `SyncStore` 와 같은 일을 같은 디스크 모양으로 한다.
//!
//! 파일 id(경로 HMAC)마다 버전·묘비·이전 판을 두고, 평문을 다루지 않는다. 항목은 파이썬 dict 처럼 키 순서를 지키는 JSON 지도(`Obj`)로 들고 있어
//! 파이썬 서버가 쓴 `state.json` 을 그대로 읽고, 같은 순서로 같은 바이트를 쓴다(자료 폴더를 두 서버가 번갈아 열어도 된다).

use crate::format::*;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub type Clock = Arc<dyn Fn() -> f64 + Send + Sync>;
/// 이 경로가 놓인 디스크의 남은 바이트(일반 사용자 몫)
pub type FreeFn = Arc<dyn Fn(&Path) -> io::Result<i128> + Send + Sync>;

pub fn system_clock() -> Clock {
    Arc::new(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0))
}

#[derive(Debug)]
pub enum StoreError {
    /// 파이썬 ValueError — 400
    Value(String),
    /// FileNotFoundError — 404
    NotFound,
    /// UploadOffset — 조각 시작 위치가 서버가 받은 길이와 다름(have)
    Offset(i128),
    /// DiskFull — 507
    DiskFull(String),
    /// 파이썬에서 잡히지 않은 OSError — 응답 없이 연결이 닫힌다
    Io(io::Error),
    /// 자료 폴더(경로)를 다른 서버가 쥐고 있다 — 저장소를 열 때만
    Locked(PathBuf),
}

impl From<io::Error> for StoreError {
    fn from(e: io::Error) -> Self {
        StoreError::Io(e)
    }
}

pub type SResult<T> = Result<T, StoreError>;

fn vexc<T>(msg: &str) -> SResult<T> {
    Err(StoreError::Value(msg.to_string()))
}

pub fn check_id(file_id: &str) -> SResult<()> {
    if id_ok(file_id) {
        Ok(())
    } else {
        vexc("파일 id 가 올바르지 않습니다")
    }
}

fn check_b64_e(text: &str, limit: usize) -> SResult<()> {
    check_b64(text, limit).map_err(|m| StoreError::Value(m.to_string()))
}

// ---------- 항목(JSON 지도) 읽기 도우미 ----------
fn gi(e: &Obj, k: &str) -> Option<i64> {
    e.get(k).and_then(Value::as_i64)
}
fn version_of(e: &Obj) -> i64 {
    gi(e, "version").unwrap_or(0)
}
fn is_deleted(e: &Obj) -> bool {
    matches!(e.get("deleted"), Some(Value::Bool(true)))
}
fn hmac_of(e: &Obj) -> Option<&str> {
    e.get("hmac").and_then(Value::as_str)
}
fn size_of(e: &Obj) -> i64 {
    gi(e, "size").unwrap_or(0)
}
fn hist_of(e: &Obj) -> Vec<Value> {
    e.get("history").and_then(Value::as_array).cloned().unwrap_or_default()
}
fn time_f(h: &Value) -> f64 {
    h.get("time").and_then(Value::as_f64).unwrap_or(0.0)
}

fn public(file_id: &str, e: &Obj) -> Value {
    let mut m = Obj::new();
    m.insert("id".into(), file_id.into());
    m.insert("version".into(), e.get("version").cloned().unwrap_or(Value::Null));
    m.insert("deleted".into(), e.get("deleted").cloned().unwrap_or(Value::Null));
    m.insert("hmac".into(), e.get("hmac").cloned().unwrap_or(Value::Null));
    m.insert("size".into(), e.get("size").cloned().unwrap_or(json!(0)));
    m.insert("time".into(), e.get("time").cloned().unwrap_or(json!(0)));
    m.insert("meta".into(), e.get("meta").cloned().unwrap_or(Value::Null));
    Value::Object(m)
}

fn status_entry(status: &str, key: &str, v: Value) -> Value {
    let mut m = Obj::new();
    m.insert("status".into(), status.into());
    m.insert(key.into(), v);
    Value::Object(m)
}

/// 내려받을 판의 머리글에 쓰는 정보
pub struct BlobInfo {
    pub version: i64,
    pub hmac: Option<String>,
}

struct Inner {
    seq: i64,
    files: Obj,
    devices: Obj,
    vault: Option<Obj>,
}

/// 저장소를 열 때 할 일 — 파이썬 `SyncStore(lock_dir=, maintain=, create=)`
#[derive(Clone, Copy)]
pub struct OpenMode {
    /// 자료 폴더 잠금(`server.lock`)을 쥔다 — 상태를 읽기 전에 쥔다(못 쥐면 `StoreError::Locked`)
    pub lock: bool,
    /// 열 때 이전 판·끊긴 올리기를 정리한다
    pub maintain: bool,
    /// 폴더가 없으면 만든다
    pub create: bool,
}

impl OpenMode {
    /// 서버: 잠금 + 정리
    pub const SERVE: OpenMode = OpenMode { lock: true, maintain: true, create: true };
    /// 기기 해제·한 번 정리: 잠금, 정리는 하지 않음(`--prune` 은 정리 수를 직접 세려고 따로 부른다)
    pub const EDIT: OpenMode = OpenMode { lock: true, maintain: false, create: true };
    /// 읽기만(`--list-devices`): 잠금도 정리도 폴더 만들기도 하지 않는다 — 서버가 도는 중에도 된다
    pub const READ: OpenMode = OpenMode { lock: false, maintain: false, create: false };
}

/// 자료 폴더 잠금 — 열린 파일이 닫히면(프로세스가 죽어도) 풀린다. 파이썬 판도 같은 파일에 flock(윈도는 첫 1바이트 잠금)을 걸어 두 판이 서로 막는다
fn lock_data_dir(root: &Path) -> SResult<fs::File> {
    let f = fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).open(root.join(LOCK_NAME))?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(fs::TryLockError::WouldBlock) => Err(StoreError::Locked(root.to_path_buf())),
        Err(fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

pub struct SyncStore {
    pub root: PathBuf,
    /// 자료 폴더 잠금을 쥔 파일(닫히면 풀림)
    _dir_lock: Option<fs::File>,
    blobs: PathBuf,
    uploads: PathBuf,
    state_file: PathBuf,
    devices_file: PathBuf,
    vault_file: PathBuf,
    pub history_days: f64,
    clock: Clock,
    free: FreeFn,
    inner: Mutex<Inner>,
    /// 올리기 번호별 잠금(파이썬 `_ulocks`). 저장소 잠금과 따로 둬 저장소 잠금 안에서 세션을 지워도 되게 한다
    ulocks: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    /// 시험용: 다음 state.json 쓰기를 한 번 실패시킨다(저장 실패 뒤 재시도 시험)
    fail_state_once: AtomicBool,
}

fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn disk_free(path: &Path) -> io::Result<i128> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(path.as_os_str().as_bytes()).map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
        let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: c 는 NUL 로 끝나는 유효한 경로, st 는 0 으로 채운 statvfs
        if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(st.f_bavail as i128 * st.f_frsize as i128)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let w: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut avail: u64 = 0;
        // SAFETY: w 는 NUL 로 끝나는 UTF-16 경로, avail 은 쓸 수 있는 u64
        let ok = unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, std::ptr::null_mut(), std::ptr::null_mut()) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(avail as i128)
    }
}

impl SyncStore {
    /// 열고(자료 폴더 읽기) 보관 기간 지난 판·끊긴 올리기를 정리한다 — 파이썬 `SyncStore.__init__`
    pub fn open(data_dir: &Path, history_days: f64, clock: Clock, free: FreeFn) -> SResult<SyncStore> {
        Self::open_with(data_dir, history_days, clock, free, OpenMode { lock: false, maintain: true, create: true })
    }

    pub fn open_with(data_dir: &Path, history_days: f64, clock: Clock, free: FreeFn, mode: OpenMode) -> SResult<SyncStore> {
        if mode.create {
            fs::create_dir_all(data_dir)?;
        }
        let root = if data_dir.exists() { fs::canonicalize(data_dir)? } else { data_dir.to_path_buf() };
        let dir_lock = if mode.lock { Some(lock_data_dir(&root)?) } else { None };
        let mut inner = Inner { seq: 0, files: Obj::new(), devices: Obj::new(), vault: None };
        let state_file = root.join("state.json");
        let devices_file = root.join("devices.json");
        let vault_file = root.join("vault.json");
        let bad = |what: &str, e: &dyn std::fmt::Display| StoreError::Io(io::Error::new(io::ErrorKind::InvalidData, format!("{what} 을 읽지 못했어요: {e}")));
        if state_file.exists() {
            let st: Value = serde_json::from_str(&fs::read_to_string(&state_file)?).map_err(|e| bad("state.json", &e))?;
            inner.seq = st.get("seq").and_then(Value::as_i64).unwrap_or(0);
            if let Some(f) = st.get("files").and_then(Value::as_object) {
                inner.files = f.clone();
            }
        }
        if devices_file.exists() {
            if let Value::Object(m) = serde_json::from_str(&fs::read_to_string(&devices_file)?).map_err(|e| bad("devices.json", &e))? {
                inner.devices = m;
            }
        }
        if vault_file.exists() {
            if let Value::Object(m) = serde_json::from_str(&fs::read_to_string(&vault_file)?).map_err(|e| bad("vault.json", &e))? {
                inner.vault = Some(m);
            }
        }
        let s = SyncStore {
            _dir_lock: dir_lock,
            blobs: root.join("blobs"),
            uploads: root.join("uploads"),
            state_file,
            devices_file,
            vault_file,
            root,
            history_days,
            clock,
            free,
            inner: Mutex::new(inner),
            ulocks: Mutex::new(HashMap::new()),
            fail_state_once: AtomicBool::new(false),
        };
        if mode.maintain {
            s.prune()?;
            s.clean_uploads();
        }
        Ok(s)
    }

    pub fn now(&self) -> f64 {
        (self.clock)()
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        guard(&self.inner)
    }

    /// 시험용: 다음 state.json 쓰기 한 번을 실패시킨다
    pub fn fail_next_state_write(&self) {
        self.fail_state_once.store(true, Ordering::SeqCst);
    }

    pub fn seq(&self) -> i64 {
        self.lock().seq
    }

    /// 시험·진단용: 항목 한 개의 사본
    pub fn file_entry(&self, id: &str) -> Option<Obj> {
        self.lock().files.get(id).and_then(Value::as_object).cloned()
    }

    pub fn ulock_keys(&self) -> Vec<String> {
        guard(&self.ulocks).keys().cloned().collect()
    }

    // ---------- 저장 ----------
    pub fn atomic_write(&self, target: &Path, data: &[u8]) -> io::Result<()> {
        if target == self.state_file && self.fail_state_once.swap(false, Ordering::SeqCst) {
            return Err(io::Error::other("디스크 가득(모의)"));
        }
        atomic_write(target, data)
    }

    fn save(&self, g: &Inner) -> io::Result<()> {
        let mut s = String::new();
        write_state(&mut s, g.seq, &g.files, None);
        self.atomic_write(&self.state_file, s.as_bytes())
    }

    /// 새 판(사본)을 먼저 원자 저장하고 성공한 뒤에만 메모리에 반영 — 저장 실패 뒤 재시도가 저장 없이 same·ok 가 되지 않게
    fn commit(&self, g: &mut Inner, file_id: &str, e: Obj, seq: i64) -> io::Result<()> {
        let mut s = String::new();
        write_state(&mut s, seq, &g.files, Some((file_id, &e)));
        self.atomic_write(&self.state_file, s.as_bytes())?;
        g.seq = seq;
        g.files.insert(file_id.to_string(), Value::Object(e));
        Ok(())
    }

    fn save_devices(&self, g: &Inner) -> io::Result<()> {
        let s = dumps(&Value::Object(g.devices.clone()), Style::DEVICES);
        self.atomic_write(&self.devices_file, s.as_bytes())
    }

    fn blob(&self, file_id: &str, version: i64) -> PathBuf {
        let head: String = file_id.chars().take(2).collect();
        self.blobs.join(head).join(file_id).join(format!("{version}.bin"))
    }

    // ---------- 볼트 머리(소금·검증 블록) ----------
    pub fn get_vault(&self) -> Option<Value> {
        self.lock().vault.as_ref().filter(|m| !m.is_empty()).map(|m| Value::Object(m.clone()))
    }

    pub fn init_vault(&self, salt: &Value, check: &Value, kdf: &Value) -> SResult<bool> {
        let text = |v: &Value, limit: usize| -> SResult<()> {
            match v.as_str() {
                Some(s) => check_b64_e(s, limit),
                None => vexc(MSG_B64),
            }
        };
        text(salt, 256)?;
        text(check, 1024)?;
        let ok = match kdf {
            Value::Object(m) => m.keys().all(|k| matches!(k.as_str(), "name" | "N" | "r" | "p")),
            _ => false,
        };
        if !ok {
            return vexc("kdf 값이 올바르지 않습니다");
        }
        let mut g = self.lock();
        if g.vault.as_ref().is_some_and(|m| !m.is_empty()) {
            return Ok(false);
        }
        let mut v = Obj::new();
        v.insert("salt".into(), salt.clone());
        v.insert("check".into(), check.clone());
        v.insert("kdf".into(), kdf.clone());
        v.insert("created".into(), now_text(self.now()).into());
        self.atomic_write(&self.vault_file, dumps(&Value::Object(v.clone()), Style::DEFAULT).as_bytes())?;
        g.vault = Some(v); // 저장이 성공한 뒤에만 공개 — 실패하면 미초기화로 남아 다시 시도할 수 있게
        Ok(true)
    }

    // ---------- 동기화 ----------
    /// big=false(능력 표시가 없는 옛 앱): 큰 파일 항목은 감춘다 — 옛 앱은 그 암호문을 풀지 못하고 통째로 받다가 멈출 수 있다
    pub fn changes(&self, since: i128, big: bool) -> Value {
        let g = self.lock();
        let mut rows: Vec<(i64, Value)> = g
            .files
            .iter()
            .filter_map(|(i, e)| {
                let e = e.as_object()?;
                let v = version_of(e);
                (v as i128 > since && (big || size_of(e) <= BIG_MIN)).then(|| (v, public(i, e)))
            })
            .collect();
        rows.sort_by_key(|r| r.0);
        let mut m = Obj::new();
        m.insert("cursor".into(), g.seq.into());
        m.insert("entries".into(), Value::Array(rows.into_iter().map(|r| r.1).collect()));
        Value::Object(m)
    }

    pub fn entry(&self, file_id: &str) -> SResult<Option<Value>> {
        check_id(file_id)?;
        let g = self.lock();
        Ok(g.files.get(file_id).and_then(Value::as_object).map(|e| public(file_id, e)))
    }

    /// 판 고르기(머리 판 또는 이력의 지운 것 아닌 판)와 열린 파일 — 부르는 쪽이 읽는다(통째로 읽지 않으려고)
    pub fn open_blob(&self, file_id: &str, version: Option<i128>) -> SResult<(fs::File, u64, BlobInfo)> {
        check_id(file_id)?;
        let g = self.lock();
        let e = g.files.get(file_id).and_then(Value::as_object).ok_or(StoreError::NotFound)?;
        let info = if version.is_none() || version == Some(version_of(e) as i128) {
            if is_deleted(e) {
                return Err(StoreError::NotFound);
            }
            BlobInfo { version: version_of(e), hmac: hmac_of(e).map(str::to_string) }
        } else {
            let v = version.unwrap_or(0);
            let h = hist_of(e).into_iter().find_map(|h| {
                let ho = h.as_object()?;
                (version_of(ho) as i128 == v && !is_deleted(ho)).then(|| BlobInfo { version: version_of(ho), hmac: hmac_of(ho).map(str::to_string) })
            });
            h.ok_or(StoreError::NotFound)?
        };
        let fh = fs::File::open(self.blob(file_id, info.version)).map_err(|e| if e.kind() == io::ErrorKind::NotFound { StoreError::NotFound } else { e.into() })?;
        let size = fh.metadata()?.len();
        Ok((fh, size, info))
    }

    /// 시험용: 판 하나를 통째로 읽는다
    pub fn read(&self, file_id: &str, version: Option<i128>) -> SResult<(Vec<u8>, BlobInfo)> {
        let (mut fh, size, info) = self.open_blob(file_id, version)?;
        let mut v = Vec::with_capacity(size as usize);
        fh.read_to_end(&mut v)?;
        Ok((v, info))
    }

    /// 새 판 먼저. meta = 그 판을 올릴 때 기기가 암호화해 보낸 값, 이 기능 전 판은 없음(None).
    /// big=false: 큰 판의 내용 표식을 감춰 옛 앱이 '되돌릴 수 없음'으로 보게 한다
    pub fn history(&self, file_id: &str, big: bool) -> SResult<Vec<Value>> {
        check_id(file_id)?;
        let g = self.lock();
        let Some(e) = g.files.get(file_id).and_then(Value::as_object) else { return Ok(vec![]) };
        let mut head = Obj::new();
        for k in HIST_KEYS {
            head.insert(k.into(), e.get(k).cloned().unwrap_or(Value::Null));
        }
        let mut rows = vec![head];
        for h in hist_of(e).into_iter().rev() {
            if let Value::Object(m) = h {
                rows.push(m);
            }
        }
        for r in rows.iter_mut() {
            if !r.contains_key("meta") {
                r.insert("meta".into(), Value::Null);
            }
            if !big && gi(r, "size").unwrap_or(0) > BIG_MIN {
                r.insert("hmac".into(), Value::Null);
            }
        }
        Ok(rows.into_iter().map(Value::Object).collect())
    }

    /// 지운 파일(묘비 머리) 중 되살릴 내용 판이 남은 것 — version 은 그 마지막 내용 판. 새로 지운 것 먼저
    pub fn deleted_files(&self) -> Vec<Value> {
        let g = self.lock();
        let mut out: Vec<(f64, Value)> = Vec::new();
        for (i, e) in g.files.iter() {
            let Some(e) = e.as_object() else { continue };
            if !is_deleted(e) {
                continue;
            }
            let last = hist_of(e).into_iter().rev().find(|h| h.as_object().is_some_and(|ho| !is_deleted(ho)));
            if let Some(last) = last {
                let mut m = Obj::new();
                m.insert("id".into(), i.clone().into());
                m.insert("meta".into(), e.get("meta").cloned().unwrap_or(Value::Null));
                m.insert("time".into(), e.get("time").cloned().unwrap_or(json!(0)));
                m.insert("version".into(), last.get("version").cloned().unwrap_or(Value::Null));
                out.push((e.get("time").and_then(Value::as_f64).unwrap_or(0.0), Value::Object(m)));
            }
        }
        out.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        out.into_iter().map(|r| r.1).collect()
    }

    fn push_history(e: &mut Obj) {
        let mut snap = Obj::new();
        for k in HIST_KEYS {
            snap.insert(k.into(), e.get(k).cloned().unwrap_or(Value::Null));
        }
        if !matches!(e.get("history"), Some(Value::Array(_))) {
            e.insert("history".into(), Value::Array(vec![]));
        }
        if let Some(Value::Array(a)) = e.get_mut("history") {
            a.push(Value::Object(snap));
        }
    }

    fn next_entry(cur: &Option<Obj>) -> Obj {
        match cur {
            Some(c) => {
                let mut n = c.clone();
                n.insert("history".into(), Value::Array(hist_of(c)));
                Self::push_history(&mut n);
                n
            }
            None => Obj::new(),
        }
    }

    fn cur_of(g: &Inner, file_id: &str) -> Option<Obj> {
        g.files.get(file_id).and_then(Value::as_object).cloned()
    }

    pub fn put(&self, file_id: &str, data: &[u8], meta: &str, hmac_hex: &str, base: i128, device: &str) -> SResult<Value> {
        check_id(file_id)?;
        check_b64_e(meta, MAX_META)?;
        if !id_ok(hmac_hex) {
            return vexc("내용 표식이 올바르지 않습니다");
        }
        let mut g = self.lock();
        let cur = Self::cur_of(&g, file_id);
        if let Some(c) = &cur {
            if !is_deleted(c) && hmac_of(c) == Some(hmac_hex) {
                return Ok(status_entry("same", "entry", public(file_id, c)));
            }
            // 기준 판이 지금 판과 다르면 덮지 않는다. 묘비 위에 쓰는 것은 되살리기로 받는다(내용을 잃지 않게).
            if base != version_of(c) as i128 && !is_deleted(c) {
                return Ok(status_entry("conflict", "current", public(file_id, c)));
            }
        }
        let version = g.seq + 1;
        self.atomic_write(&self.blob(file_id, version), data)?; // 저장 실패 뒤 재시도는 같은 판 번호라 이 blob 을 덮어쓴다
        let mut new = Self::next_entry(&cur);
        new.insert("version".into(), version.into());
        new.insert("deleted".into(), false.into());
        new.insert("hmac".into(), hmac_hex.into());
        new.insert("size".into(), data.len().into());
        new.insert("time".into(), ((self.now() * 1000.0) as i64).into());
        new.insert("meta".into(), meta.into());
        new.insert("device".into(), device.into());
        let gone = self.expire(&mut new);
        self.commit(&mut g, file_id, new.clone(), version)?;
        self.unlink(file_id, &gone); // 옛 blob 정리는 저장 성공 뒤
        Ok(status_entry("ok", "entry", public(file_id, &new)))
    }

    /// meta: 지우는 기기가 암호화해 보낸 값 — 묘비에 적어 '지운 파일'이 지운 기기를 보이게(없거나 틀리면 앞 판의 것을 그대로)
    pub fn delete(&self, file_id: &str, base: i128, device: &str, meta: Option<&str>) -> SResult<Value> {
        check_id(file_id)?;
        let meta = meta.filter(|m| !m.is_empty() && check_b64(m, MAX_META).is_ok());
        let mut g = self.lock();
        let cur = Self::cur_of(&g, file_id);
        let Some(c) = &cur else {
            return Ok(status_entry("ok", "entry", Value::Null));
        };
        if is_deleted(c) {
            return Ok(status_entry("ok", "entry", public(file_id, c)));
        }
        if base != version_of(c) as i128 {
            return Ok(status_entry("conflict", "current", public(file_id, c)));
        }
        let seq = g.seq + 1;
        let mut new = Self::next_entry(&cur);
        new.insert("version".into(), seq.into());
        new.insert("deleted".into(), true.into());
        new.insert("hmac".into(), Value::Null);
        new.insert("size".into(), 0.into());
        new.insert("time".into(), ((self.now() * 1000.0) as i64).into());
        new.insert("device".into(), device.into());
        if let Some(m) = meta {
            new.insert("meta".into(), m.into());
        }
        self.commit(&mut g, file_id, new.clone(), seq)?;
        Ok(status_entry("ok", "entry", public(file_id, &new)))
    }

    // ---------- 큰 파일 올리기(조각을 임시 파일에 이어 씀) ----------
    fn session_paths(&self, uid: &str) -> (PathBuf, PathBuf) {
        (self.uploads.join(format!("{uid}.json")), self.uploads.join(format!("{uid}.part")))
    }

    /// 올리기 번호별 잠금 안에서 f 를 돈다. dev_id 를 주면(조각·끝내기·취소) 번호 꼴·세션 존재·소유 기기를 확인한 뒤에야 잠금을 만든다(틀린 번호가 잠금을 쌓지 않게).
    /// 세션이 끝나면 drop_session 이 표에서 뺀다 — 기다리던 쪽이 낡은 잠금을 쥐고 깨면 다시 잡는다
    fn with_ulock<R>(&self, uid: &str, dev_id: Option<&str>, f: impl FnOnce() -> SResult<R>) -> SResult<R> {
        if let Some(d) = dev_id {
            self.session(uid, d)?;
        }
        loop {
            let lk = guard(&self.ulocks).entry(uid.to_string()).or_insert_with(|| Arc::new(Mutex::new(()))).clone();
            let held = guard(&lk);
            let current = guard(&self.ulocks).get(uid).is_some_and(|x| Arc::ptr_eq(x, &lk));
            if current {
                return f();
            }
            drop(held);
        }
    }

    fn session(&self, uid: &str, dev_id: &str) -> SResult<Obj> {
        if !upload_id_ok(uid) {
            return vexc("올리기 번호가 올바르지 않습니다");
        }
        let (meta_file, part) = self.session_paths(uid);
        let s: Obj = match fs::read_to_string(&meta_file) {
            Ok(t) => match serde_json::from_str::<Value>(&t) {
                Ok(Value::Object(m)) => m,
                _ => return Err(StoreError::NotFound),
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(StoreError::NotFound),
            Err(e) => return Err(e.into()),
        };
        if s.get("dev").and_then(Value::as_str) != Some(dev_id) || !part.exists() {
            return Err(StoreError::NotFound);
        }
        Ok(s)
    }

    /// release=false: 같은 잠금 안에서 곧 새 세션을 만들 때(upload_start)
    fn drop_session(&self, uid: &str, release: bool) {
        let (a, b) = self.session_paths(uid);
        let _ = fs::remove_file(a);
        let _ = fs::remove_file(b);
        if release {
            guard(&self.ulocks).remove(uid);
        }
    }

    /// 진행 중인 올리기가 앞으로 쓸 바이트(선언한 크기 - 이미 받은 길이)의 합 — 여유 공간에서 미리 뺀다
    fn reserved(&self) -> i128 {
        let mut total = 0i128;
        let Ok(rd) = fs::read_dir(&self.uploads) else { return 0 };
        for ent in rd.flatten() {
            let p = ent.path();
            if p.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let size = fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.get("size").and_then(Value::as_i64));
            let have = fs::metadata(p.with_extension("part")).map(|m| m.len() as i128);
            if let (Some(size), Ok(have)) = (size, have) {
                total += (size as i128 - have).max(0);
            }
        }
        total
    }

    fn check_space(&self, need: i128) -> SResult<()> {
        let free = (self.free)(&self.uploads)?;
        if free - self.reserved() < need + MIN_FREE {
            return Err(StoreError::DiskFull("서버 저장 공간이 모자라요".into()));
        }
        Ok(())
    }

    /// 큰 파일 올리기 시작. 이미 같은 내용이면 same, 기준 판이 다르면 conflict(작은 파일과 같은 규칙), 아니면 upload 번호.
    /// 같은 기기·같은 파일의 앞선 올리기는 버리고 처음부터 다시(끊긴 올리기를 이어 쓰지 않음)
    pub fn upload_start(&self, file_id: &str, data_len: i128, meta: &str, hmac_hex: &str, base: i128, dev_id: &str) -> SResult<Value> {
        check_id(file_id)?;
        check_b64_e(meta, MAX_META)?;
        if !id_ok(hmac_hex) {
            return vexc("내용 표식이 올바르지 않습니다");
        }
        if !(BIG_MIN as i128 <= data_len && data_len <= MAX_BIG) || big_plain_size(data_len) <= 0 {
            return vexc("큰 파일 암호문 크기가 올바르지 않습니다");
        }
        {
            let g = self.lock();
            if let Some(c) = Self::cur_of(&g, file_id) {
                if !is_deleted(&c) && hmac_of(&c) == Some(hmac_hex) {
                    return Ok(status_entry("same", "entry", public(file_id, &c)));
                }
                if base != version_of(&c) as i128 && !is_deleted(&c) {
                    return Ok(status_entry("conflict", "current", public(file_id, &c)));
                }
            }
        }
        self.clean_uploads();
        let uid: String = sha256_hex(format!("{dev_id}|{file_id}").as_bytes()).chars().take(32).collect();
        self.with_ulock(&uid, None, || {
            let (meta_file, part) = self.session_paths(&uid);
            self.drop_session(&uid, false);
            fs::create_dir_all(&self.uploads)?;
            let _g = self.lock(); // 다른 올리기와 동시에 재도 서로의 몫을 겹쳐 세지 않게, 여유 재기부터 예약(세션 쓰기)까지 한 덩이로
            if let Err(e) = self.check_space(data_len) {
                self.drop_session(&uid, true);
                return Err(e);
            }
            fs::OpenOptions::new().create(true).append(true).open(&part)?;
            let sess = json!({"dev": dev_id, "id": file_id, "meta": meta, "hmac": hmac_hex, "size": data_len as i64, "base": base as i64});
            self.atomic_write(&meta_file, dumps(&sess, Style::DEFAULT).as_bytes())?;
            Ok(())
        })?;
        Ok(json!({"status": "upload", "upload": uid, "offset": 0}))
    }

    /// 조각 하나를 임시 파일 끝에 잇는다. read 는 요청 본문. 돌려주는 값 = 지금까지 받은 길이
    pub fn upload_append(&self, uid: &str, dev_id: &str, offset: i128, read: &mut dyn Read, length: i128) -> SResult<i128> {
        self.with_ulock(uid, Some(dev_id), || {
            let s = self.session(uid, dev_id)?;
            let part = self.session_paths(uid).1;
            let have = fs::metadata(&part)?.len() as i128;
            if offset != have {
                return Err(StoreError::Offset(have));
            }
            let size = s.get("size").and_then(Value::as_i64).unwrap_or(0) as i128;
            if length <= 0 || have + length > size {
                return vexc("조각 크기가 올바르지 않습니다");
            }
            if let Err(e) = self.check_space(0) {
                // 이 세션의 남은 몫도 예약에 들어 있어, 여유가 예약 + 보존 공간 밑이면 더 쓰지 않는다
                self.drop_session(uid, true);
                return Err(e);
            }
            let mut left = length as usize;
            let res: SResult<()> = (|| {
                let mut fh = fs::OpenOptions::new().append(true).open(&part)?;
                let mut buf = vec![0u8; STREAM_PIECE.min(left)];
                while left > 0 {
                    let n = STREAM_PIECE.min(left);
                    if read.read_exact(&mut buf[..n]).is_err() {
                        return vexc("조각이 도중에 끊겼어요");
                    }
                    fh.write_all(&buf[..n])?;
                    left -= n;
                }
                Ok(())
            })();
            if let Err(e) = res {
                // 반쯤 쓴 조각은 버려 다시 같은 위치에서 받게 한다
                if let Ok(f) = fs::OpenOptions::new().write(true).open(&part) {
                    let _ = f.set_len(have as u64);
                }
                return Err(e);
            }
            Ok(have + length)
        })
    }

    /// 다 받았는지·조각 형식 머리인지 보고, 기준 판을 다시 확인한 뒤에야 판으로 올린다(그 전에는 changes·history 에 안 보임)
    pub fn upload_finish(&self, uid: &str, dev_id: &str) -> SResult<Value> {
        self.with_ulock(uid, Some(dev_id), || {
            let s = self.session(uid, dev_id)?;
            let (_meta_file, part) = self.session_paths(uid);
            let size = s.get("size").and_then(Value::as_i64).unwrap_or(0);
            if fs::metadata(&part)?.len() as i64 != size {
                return vexc("아직 다 올리지 않았어요");
            }
            let mut first = [0u8; 1];
            let n = fs::File::open(&part)?.read(&mut first)?;
            if n != 1 || first[0] != BIG_FORMAT {
                self.drop_session(uid, true);
                return vexc("큰 파일 암호문 모양이 맞지 않아요");
            }
            let file_id = s.get("id").and_then(Value::as_str).unwrap_or("").to_string();
            let hmac_hex = s.get("hmac").and_then(Value::as_str).unwrap_or("").to_string();
            let mut g = self.lock();
            let cur = Self::cur_of(&g, &file_id);
            if let Some(c) = &cur {
                if !is_deleted(c) && hmac_of(c) == Some(hmac_hex.as_str()) {
                    self.drop_session(uid, true);
                    return Ok(status_entry("same", "entry", public(&file_id, c)));
                }
                if s.get("base").and_then(Value::as_i64).unwrap_or(0) != version_of(c) && !is_deleted(c) {
                    self.drop_session(uid, true);
                    return Ok(status_entry("conflict", "current", public(&file_id, c)));
                }
            }
            let version = g.seq + 1;
            let target = self.blob(&file_id, version);
            if let Some(p) = target.parent() {
                fs::create_dir_all(p)?;
            }
            fs::rename(&part, &target)?;
            let mut new = Self::next_entry(&cur);
            new.insert("version".into(), version.into());
            new.insert("deleted".into(), false.into());
            new.insert("hmac".into(), hmac_hex.clone().into());
            new.insert("size".into(), s.get("size").cloned().unwrap_or(Value::Null));
            new.insert("time".into(), ((self.now() * 1000.0) as i64).into());
            new.insert("meta".into(), s.get("meta").cloned().unwrap_or(Value::Null));
            let dev_name = g.devices.get(dev_id).and_then(|d| d.get("name")).and_then(Value::as_str).unwrap_or("").to_string();
            new.insert("device".into(), dev_name.into());
            let gone = self.expire(&mut new);
            self.commit(&mut g, &file_id, new.clone(), version)?;
            self.unlink(&file_id, &gone);
            self.drop_session(uid, true);
            Ok(status_entry("ok", "entry", public(&file_id, &new)))
        })
    }

    pub fn upload_abort(&self, uid: &str, dev_id: &str) -> SResult<()> {
        self.with_ulock(uid, Some(dev_id), || {
            self.session(uid, dev_id)?;
            self.drop_session(uid, true);
            Ok(())
        })
    }

    /// UPLOAD_TTL 보다 오래 안 만진 임시 파일을 정리한다(올리다 끊겨 쌓이지 않게) — 서버 시작·새 올리기 때.
    /// 세션(.json)과 조각 파일(.part)은 한 쌍으로 보고 둘 중 나중에 만진 시각으로 잰다(오래 올리는 중인 세션을 지우지 않게)
    pub fn clean_uploads(&self) -> usize {
        if !self.uploads.is_dir() {
            return 0;
        }
        let limit = self.now() - UPLOAD_TTL;
        let mut groups: Vec<(String, Vec<(PathBuf, f64)>)> = Vec::new();
        let Ok(rd) = fs::read_dir(&self.uploads) else { return 0 };
        for ent in rd.flatten() {
            let p = ent.path();
            let Ok(md) = fs::metadata(&p) else { continue };
            if !md.is_file() {
                continue;
            }
            let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            // 쓰다 만 임시(.이름.tmp)는 각자
            let key = if name.starts_with('.') { name.clone() } else { p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default() };
            let mt = md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            match groups.iter_mut().find(|g| g.0 == key) {
                Some(g) => g.1.push((p, mt)),
                None => groups.push((key, vec![(p, mt)])),
            }
        }
        let mut n = 0;
        for (key, files) in groups {
            if files.iter().map(|f| f.1).fold(f64::MIN, f64::max) >= limit {
                continue;
            }
            for (p, _) in files {
                if fs::remove_file(p).is_ok() {
                    n += 1;
                }
            }
            guard(&self.ulocks).remove(&key);
        }
        n
    }

    // ---------- 이전 판 정리 ----------
    /// 보관 기간이 지난 이전 판을 e 의 이력에서 빼고 그 판 번호들을 돌려준다(blob 은 안 지움)
    fn expire(&self, e: &mut Obj) -> Vec<i64> {
        let limit = (self.now() - self.history_days * 86400.0) * 1000.0;
        let hist = hist_of(e);
        let keep: Vec<Value> = hist.iter().filter(|h| time_f(h) >= limit).cloned().collect();
        let gone: Vec<i64> = hist.iter().filter(|h| time_f(h) < limit).map(|h| h.get("version").and_then(Value::as_i64).unwrap_or(0)).collect();
        e.insert("history".into(), Value::Array(keep));
        gone
    }

    fn unlink(&self, file_id: &str, versions: &[i64]) {
        for v in versions {
            let _ = fs::remove_file(self.blob(file_id, *v));
        }
    }

    pub fn prune(&self) -> io::Result<usize> {
        let mut g = self.lock();
        let ids: Vec<String> = g.files.keys().cloned().collect();
        let mut gone = 0;
        for id in ids {
            let mut e = match g.files.get(&id).and_then(Value::as_object) {
                Some(e) => e.clone(),
                None => continue,
            };
            let v = self.expire(&mut e);
            self.unlink(&id, &v);
            gone += v.len();
            g.files.insert(id, Value::Object(e));
        }
        if gone > 0 {
            self.save(&g)?;
        }
        Ok(gone)
    }

    // ---------- 기기 ----------
    pub fn add_device(&self, name: &str) -> io::Result<(String, String)> {
        let mut g = self.lock();
        let dev_id = token_hex::<8>();
        let key = token_urlsafe_32();
        let mut d = Obj::new();
        d.insert("name".into(), sanitize_device_name(name).into());
        d.insert("key_hash".into(), sha256_hex(key.as_bytes()).into());
        d.insert("created".into(), now_text(self.now()).into());
        d.insert("last_seen".into(), "".into());
        g.devices.insert(dev_id.clone(), Value::Object(d));
        self.save_devices(&g)?;
        Ok((dev_id, key))
    }

    /// 기기 키 → (기기 id, 이름)
    pub fn device_for_key(&self, key: Option<&str>) -> Option<(String, String)> {
        let key = key.filter(|k| !k.is_empty() && k.chars().count() <= 200)?;
        let h = sha256_hex(key.as_bytes());
        let g = self.lock();
        g.devices.iter().find(|(_, d)| d.get("key_hash").and_then(Value::as_str).is_some_and(|kh| compare_digest(kh.as_bytes(), h.as_bytes()))).map(|(id, d)| (id.clone(), d.get("name").and_then(Value::as_str).unwrap_or("").to_string()))
    }

    pub fn touch_device(&self, dev_id: &str) -> io::Result<()> {
        let mut g = self.lock();
        let stamp = now_text(self.now());
        let changed = match g.devices.get_mut(dev_id).and_then(Value::as_object_mut) {
            Some(d) if d.get("last_seen").and_then(Value::as_str) != Some(stamp.as_str()) => {
                d.insert("last_seen".into(), stamp.into());
                true
            }
            _ => false,
        };
        if changed {
            self.save_devices(&g)?;
        }
        Ok(())
    }

    pub fn list_devices(&self) -> Vec<Value> {
        let g = self.lock();
        g.devices
            .iter()
            .filter_map(|(i, d)| {
                let d = d.as_object()?;
                Some(json!({
                    "id": i,
                    "name": d.get("name").cloned().unwrap_or(Value::Null),
                    "created": d.get("created").cloned().unwrap_or(Value::Null),
                    "last_seen": d.get("last_seen").cloned().unwrap_or(json!(""))
                }))
            })
            .collect()
    }

    pub fn revoke(&self, dev_id: &str) -> io::Result<bool> {
        let mut g = self.lock();
        if g.devices.shift_remove(dev_id).is_none() {
            return Ok(false);
        }
        self.save_devices(&g)?;
        Ok(true)
    }
}

/// state.json 글: `{"seq":N,"files":{...}}`(파이썬 `json.dumps(..., separators=(",", ":"))`). over 가 있으면 그 id 의 항목을 바꿔 쓰고, 없던 id 면 끝에 덧붙인다
fn write_state(out: &mut String, seq: i64, files: &Obj, over: Option<(&str, &Obj)>) {
    use std::fmt::Write as _;
    let st = Style::COMPACT;
    let _ = write!(out, "{{\"seq\":{seq},\"files\":{{");
    let mut first = true;
    let mut sep = |out: &mut String| {
        if !first {
            out.push_str(st.item_sep);
        }
        first = false;
    };
    let mut used = false;
    for (k, v) in files.iter() {
        sep(out);
        write_str(out, k, true);
        out.push_str(st.key_sep);
        match over {
            Some((id, e)) if id == k => {
                used = true;
                write_obj(out, e, st, 0);
            }
            _ => write_value(out, v, st, 0),
        }
    }
    if let (Some((id, e)), false) = (over, used) {
        sep(out);
        write_str(out, id, true);
        out.push_str(st.key_sep);
        write_obj(out, e, st, 0);
    }
    out.push_str("}}");
}

/// 같은 폴더의 임시 파일에 쓰고 이름을 바꿔 덮는다 — 쓰다 끊겨도 옛 파일이 남는다
pub fn atomic_write(target: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(p) = target.parent() {
        fs::create_dir_all(p)?;
    }
    let name = target.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = target.with_file_name(format!(".{name}.{}.tmp", token_hex::<4>()));
    let res = (|| {
        let mut fh = fs::File::create(&tmp)?;
        fh.write_all(data)
    })();
    if let Err(e) = res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, target)
}
