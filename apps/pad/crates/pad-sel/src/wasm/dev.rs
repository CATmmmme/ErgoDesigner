//! 개발용 팩 읽기와 팩 하나(`WasmPack`).
//!
//! 환경 변수 `PAD_WASM_PACKS_DIR` 가 가리키는 폴더의 `wasm-packs.json` 만 읽는다 — `.odpack` 안에 wasm 을 싣는 형식·서명·`pack_api` 는 아직 없다(설계도).
//! ```json
//! {"packs": [{"name": "nsk", "wasm": "pack_nsk.wasm", "catalog_dir": "/…/mdesign/catalog/NSK",
//!             "catalogs": ["BEARING_selection", "DGBB_models", "TRB_models", "SRB_models"], "tools": ["bearing", "bearing:candidates"]}]}
//! ```
//! `wasm`·`catalog_dir` 는 이 폴더 기준 상대 경로(절대 경로도 된다). 카탈로그는 `<catalog_dir>/<이름>.json` 을 있는 자리에서 읽는다(복사하지 않는다).
//! `tools` 는 팩이 맡는 요청 이름(후보 진입점은 `<도구>:candidates`) — 팩이 시작 때 `pack_info` 로 같은 도구를 내놓는지 대조한다.
//! M8-S2 에서 더한 칸(모두 선택): `data_root` + `data_globs`(팩이 읽는 자료 파일을 저장소 상대 글로브로 — BOOK·MISUMI·THK 가 이 길을 쓴다, 이름은 글로브 폴더를 붙인 상대 경로 그대로 팩에 넘어간다),
//! `limits`(팩별 한도 덧칸)·`call_stack_mib`(호출을 큰 스택 스레드에서). 모양은 [`crate::wasm_decl`] 이 정한다 — `.odpack` 의 pack.json `wasm` 절과 같은 글자다.
use super::host::{Fail, Pool, PoolStats, info_text};
use super::{Backend, Limits};
use crate::listed::Listed;
use crate::wasm_decl::{self, WasmLimits};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// 개발용 팩 폴더를 가리키는 환경 변수.
pub const ENV_DIR: &str = "PAD_WASM_PACKS_DIR";
/// 실행기 고르기(`wasmi`·`wasmtime`). 없으면 [`Backend::preferred`].
pub const ENV_BACKEND: &str = "PAD_WASM_BACKEND";
/// 팩 폴더 안 설정 파일 이름.
pub const DEV_CONFIG_FILE: &str = "wasm-packs.json";

/// 파일 크기 상한 — 개발용이라도 엉뚱한 큰 파일을 통째로 읽지 않게 한다(실측: 팩 441,890 바이트·NSK 카탈로그 네 파일 합 약 0.9 MB).
const MAX_CONFIG_BYTES: u64 = 1 << 20;
const MAX_WASM_BYTES: u64 = 32 << 20;
const MAX_CATALOG_BYTES: u64 = 64 << 20;
const MAX_PACKS: usize = 16;
/// 글로브가 펼친 자료 파일 수 상한(실측: THK 약 100·BOOK 약 100개) — 엉뚱한 폴더를 가리켜도 끝없이 읽지 않게.
const MAX_DATA_FILES: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackSpec {
    pub name: String,
    pub wasm: PathBuf,
    pub catalog_dir: PathBuf,
    pub catalogs: Vec<String>,
    pub tools: BTreeSet<String>,
    /// 자료 글로브를 펼칠 뿌리 폴더(`.odpack` 으로 설치된 팩은 `<팩 폴더>/app`). `data_globs` 가 비면 안 쓴다.
    pub data_root: PathBuf,
    /// 팩이 읽는 자료 파일(뿌리 기준 상대 경로, 마지막 조각만 `*.확장자` 가능) — 이름순으로 펼쳐 넘긴다. 팩 소개의 `data_globs` 를 모두 덮어야 한다.
    pub data_globs: Vec<String>,
    /// 팩별 한도 덧칸(없는 칸은 실행기 기본).
    pub limits: WasmLimits,
    /// 요청 이름 → 그 요청만의 연료 한도(pack.json `wasm.tool_limits`). 개발 설정은 없다.
    pub tool_fuel: std::collections::BTreeMap<String, u64>,
    /// 호출을 돌릴 호스트 스레드의 스택(바이트). 없으면 값 스택 + 호스트 여유([`wasm_decl::HOST_STACK_MARGIN_KIB`])만큼의 스레드에서 돈다 — 부른 스레드에서는 돌지 않는다.
    pub call_stack: Option<usize>,
    /// 설치된 팩이 서명한 `wasm.sha256` — 읽은 wasm 이 이 값과 다르면 시작하지 않는다(설치 대조 뒤 파일이 바뀐 경우). 개발 설정은 없다.
    pub expect_wasm_sha256: Option<String>,
    /// 설치된 팩이면 서명된 `files` 표(M8-R1 A1): wasm·카탈로그·글로브 자료를 모두 읽는 시점에 이 표와 대조하고, 표에 없는 파일은 읽지 않는다(글로브도 표 위에서 펼친다). 개발 설정은 없다.
    pub listed: Option<Listed>,
}

impl PackSpec {
    /// 카탈로그 폴더 방식(NSK 꼴)의 명세. 자료 글로브·한도 덧칸·호출 스택은 비어 있다.
    pub fn new(name: &str, wasm: PathBuf, catalog_dir: PathBuf, catalogs: Vec<String>, tools: BTreeSet<String>) -> PackSpec {
        PackSpec { name: name.to_owned(), wasm, catalog_dir, catalogs, tools, data_root: PathBuf::new(), data_globs: Vec::new(), limits: WasmLimits::default(), tool_fuel: Default::default(), call_stack: None, expect_wasm_sha256: None, listed: None }
    }

    /// 이 팩에 적용할 한도: `base`(실행기 기본 또는 호출자가 정한 값)에 덧칸을 얹는다.
    pub fn effective_limits(&self, base: Limits) -> Limits {
        let l = &self.limits;
        Limits {
            max_fuel: l.max_fuel.unwrap_or(base.max_fuel),
            max_memory: l.max_memory_mib.map_or(base.max_memory, |m| (m as usize) << 20),
            max_call_depth: l.max_call_depth.map_or(base.max_call_depth, |d| d as usize),
            max_stack_bytes: l.max_stack_kib.map_or(base.max_stack_bytes, |k| (k as usize) << 10),
            ..base
        }
    }
}

fn plain_name(name: &str) -> bool {
    wasm_decl::plain_catalog_name(name)
}

fn strings(v: &Value, what: &str) -> Result<Vec<String>, String> {
    v.as_array()
        .ok_or_else(|| format!("{what} 가 문자열 배열이 아님"))?
        .iter()
        .map(|s| s.as_str().map(str::to_owned).ok_or_else(|| format!("{what} 에 문자열이 아닌 항목")))
        .collect()
}

/// 폴더의 `wasm-packs.json` 을 읽어 팩 명세를 만든다(파일은 아직 읽지 않는다).
pub fn read_dev_config(dir: &Path) -> Result<Vec<PackSpec>, String> {
    // 오류 글에는 파일 이름만 넣는다(문서에 실릴 수 있다 — 전체 경로는 호출한 쪽이 표준 오류에 적는다).
    let file = dir.join(DEV_CONFIG_FILE);
    let text = String::from_utf8(read_capped(&file, MAX_CONFIG_BYTES)?).map_err(|e| format!("{DEV_CONFIG_FILE}: {e}"))?;
    let root: Value = serde_json::from_str(&text).map_err(|e| format!("{DEV_CONFIG_FILE}: {e}"))?;
    let packs = root["packs"].as_array().ok_or("packs 가 배열이 아님")?;
    if packs.is_empty() || packs.len() > MAX_PACKS {
        return Err(format!("packs 는 1~{MAX_PACKS} 개여야 합니다"));
    }
    let at = |p: &str| -> PathBuf { if Path::new(p).is_absolute() { PathBuf::from(p) } else { dir.join(p) } };
    let mut seen = BTreeSet::new();
    // 요청 이름 → 그것을 맡은 팩. 두 팩이 같은 이름을 맡으면 먼저 적힌 쪽이 조용히 이기므로 설정 오류로 받는다.
    let mut claimed: BTreeMap<String, String> = BTreeMap::new();
    packs
        .iter()
        .map(|p| {
            let name = p["name"].as_str().filter(|n| plain_name(n)).ok_or("name 이 없거나 이름으로 쓸 수 없는 글")?.to_owned();
            if !seen.insert(name.clone()) {
                return Err(format!("팩 이름 '{name}' 이 겹침"));
            }
            let wasm = p["wasm"].as_str().ok_or_else(|| format!("{name}: wasm 경로가 없음"))?;
            let data_globs = wasm_decl::data_globs(&p["data_globs"]).map_err(|e| format!("{name}: {e}"))?;
            // 카탈로그 폴더는 카탈로그 이름이 있을 때만 필요하고, 자료 뿌리는 글로브가 있을 때만 필요하다.
            let catalog_dir = match p["catalog_dir"].as_str() {
                Some(d) => d,
                None if p.get("catalogs").is_none_or(|c| c.as_array().is_some_and(Vec::is_empty)) => "",
                None => return Err(format!("{name}: catalog_dir 가 없음")),
            };
            let data_root = match p["data_root"].as_str() {
                Some(d) => at(d),
                None if data_globs.is_empty() => PathBuf::new(),
                None => return Err(format!("{name}: data_globs 가 있는데 data_root 가 없음")),
            };
            // 이 설정은 사람이 손으로 쓴다 — 팩(wasm_decl)과 달리 오타를 막아 줄 묶음기가 없어 모르는 키를 거절한다.
            if let Some(k) = p["limits"].as_object().and_then(|o| o.keys().find(|k| !["max_fuel", "max_memory_mib", "max_call_depth", "max_stack_kib"].contains(&k.as_str()))) {
                return Err(format!("{name}: limits 에 모르는 키 '{k}'"));
            }
            let limits = WasmLimits::parse(&p["limits"]).map_err(|e| format!("{name}: {e}"))?;
            let call_stack = match &p["call_stack_mib"] {
                Value::Null => None,
                n => match n.as_u64() {
                    Some(m) if (1..=wasm_decl::MAX_CALL_STACK_KIB >> 10).contains(&m) => Some((m as usize) << 20),
                    _ => return Err(format!("{name}: call_stack_mib 는 1~{} 의 정수여야 합니다", wasm_decl::MAX_CALL_STACK_KIB >> 10)),
                },
            };
            wasm_decl::check_call_stack(call_stack.map(|c| (c >> 10) as u64), limits.max_stack_kib).map_err(|e| format!("{name}: {e}"))?;
            let catalogs = if p.get("catalogs").is_none() { Vec::new() } else { strings(&p["catalogs"], &format!("{name}: catalogs"))? };
            if let Some(bad) = catalogs.iter().find(|c| !plain_name(c)) {
                return Err(format!("{name}: 카탈로그 이름 '{bad}' 은 파일 이름으로 쓸 수 없음"));
            }
            let tools: BTreeSet<String> = strings(&p["tools"], &format!("{name}: tools"))?.into_iter().collect();
            if tools.is_empty() {
                return Err(format!("{name}: tools 가 비었음"));
            }
            for tool in &tools {
                if let Some(first) = claimed.insert(tool.clone(), name.clone()) {
                    return Err(format!("도구 '{tool}' 가 겹침 — 팩 '{first}' 와 '{name}' 이 둘 다 맡음(한 도구는 한 팩만)"));
                }
            }
            Ok(PackSpec { name, wasm: at(wasm), catalog_dir: at(catalog_dir), catalogs, tools, data_root, data_globs, limits, tool_fuel: Default::default(), call_stack, expect_wasm_sha256: None, listed: None })
        })
        .collect()
}

/// 글로브(`폴더/*.확장자`, `*` 가 없으면 파일 하나)를 `root` 아래에서 펼쳐 이름순으로 읽는다 — 셀렉터 `pack-host` 의 `read_globs` 와 같은 규칙(이름 = 글로브 폴더를 붙인 상대 경로).
/// 일반 파일만(링크는 따르지 않는다 — 설치 때 files 대조가 링크를 이미 거절하지만 개발 폴더는 아니다). 합계·파일 수 상한이 있다.
fn expand_globs(root: &Path, globs: &[String], total: &mut u64) -> Result<Vec<(String, Vec<u8>)>, String> {
    let list = |folder: &str| -> Result<Vec<String>, String> {
        std::fs::read_dir(root.join(folder)).map_err(|e| format!("{folder}: {e}")).map(|rd| rd.filter_map(Result::ok).filter_map(|e| e.file_name().into_string().ok()).collect())
    };
    let read = |name: &str| -> Result<Vec<u8>, String> {
        let path = root.join(name);
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(format!("{name}: 링크는 읽지 않습니다"));
        }
        read_capped(&path, MAX_CATALOG_BYTES)
    };
    expand_with(globs, total, &list, &read)
}

/// 설치된 팩의 글로브: 폴더를 다시 나열하지 않고 서명된 `files` 목록 위에서 펼치고, 읽을 때마다 크기·sha256 을 대조한다(M8-R1 A1).
/// `root` 는 글로브의 뿌리(`app/`), 팩 폴더 안이어야 한다.
fn expand_listed(listed: &Listed, root: &Path, globs: &[String], total: &mut u64) -> Result<Vec<(String, Vec<u8>)>, String> {
    let prefix = listed.rel_of(root).ok_or_else(|| format!("{}: 자료 뿌리가 팩 폴더 밖", crate::listed::DAMAGED))?;
    let at = |rel: &str| if prefix.is_empty() { rel.to_owned() } else { format!("{prefix}/{rel}") };
    let list = |folder: &str| listed.names_in(&at(folder)).ok_or_else(|| format!("{folder}: 서명된 목록에 자료가 없음"));
    let read = |name: &str| listed.read(&at(name), MAX_CATALOG_BYTES);
    expand_with(globs, total, &list, &read)
}

/// 글로브 펼치기의 공통 몸통. `list(폴더)` 는 폴더 바로 아래 파일 이름, `read(이름)` 은 글로브 뿌리 기준 상대 이름의 파일 내용.
fn expand_with(globs: &[String], total: &mut u64, list: &dyn Fn(&str) -> Result<Vec<String>, String>, read: &dyn Fn(&str) -> Result<Vec<u8>, String>) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out: Vec<(String, Vec<u8>)> = Vec::new();
    let mut push = |name: String, total: &mut u64| -> Result<(), String> {
        if out.len() >= MAX_DATA_FILES {
            return Err(format!("자료 파일이 {MAX_DATA_FILES}개를 넘습니다"));
        }
        let data = read(&name)?;
        *total += data.len() as u64;
        if *total > 2 * MAX_CATALOG_BYTES {
            return Err("자료 합이 너무 큽니다".into());
        }
        out.push((name, data));
        Ok(())
    };
    for glob in globs {
        let Some((folder, pattern)) = glob.rsplit_once('/').filter(|_| glob.contains('*')) else {
            push(glob.clone(), total)?;
            continue;
        };
        let ext = pattern.strip_prefix("*.").ok_or_else(|| format!("글로브가 이상합니다: {glob}"))?;
        let mut names: Vec<String> = list(folder)?.into_iter().filter(|n| n.rsplit_once('.').is_some_and(|(_, x)| x == ext)).collect();
        names.sort();
        for n in names {
            push(format!("{folder}/{n}"), total)?;
        }
    }
    Ok(out)
}

/// 일반 파일을 상한 안에서만 읽는다. 크기만 보고 `fs::read` 하면 이름 있는 파이프·장치(크기 0)와 읽는 사이 커지는 파일이 상한을 지나친다 —
/// 일반 파일인지 보고, 읽기도 `cap + 1` 바이트에서 끊는다.
fn read_capped(path: &Path, cap: u64) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let name = path.file_name().map_or_else(|| "(이름 없음)".into(), |n| n.to_string_lossy());
    let at = |e: std::io::Error| format!("{name}: {e}");
    if !std::fs::metadata(path).map_err(at)?.is_file() {
        return Err(format!("{name}: 일반 파일이 아닙니다"));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path).map_err(at)?.take(cap + 1).read_to_end(&mut bytes).map_err(at)?;
    if bytes.len() as u64 > cap {
        return Err(format!("{name}: 파일이 너무 큽니다(상한 {cap} 바이트)"));
    }
    Ok(bytes)
}

/// 팩이 실제로 쓰는 것의 지문 — 계산 결과의 근거(어느 wasm, 어느 카탈로그)를 가리킨다. 캐시 키·핀이 안쪽(파이썬) 엔진 값이 아니라 이 값을 따른다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// 팩 이름(설정의 `name`).
    pub pack: String,
    /// 팩 wasm 바이트의 sha256(16진 소문자).
    pub wasm_sha256: String,
    /// 올리는 카탈로그 파일들(이름·바이트, 올리는 순서)의 sha256(16진 소문자). 이름과 길이를 같이 먹여 경계가 헷갈리지 않는다.
    pub catalog_sha256: String,
}

impl Identity {
    pub fn of(pack: &str, wasm: &[u8], catalogs: &[(String, Vec<u8>)]) -> Identity {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        for (name, data) in catalogs {
            hasher.update((name.len() as u64).to_le_bytes());
            hasher.update(name.as_bytes());
            hasher.update((data.len() as u64).to_le_bytes());
            hasher.update(data);
        }
        Identity { pack: pack.to_owned(), wasm_sha256: format!("{:x}", Sha256::digest(wasm)), catalog_sha256: format!("{:x}", hasher.finalize()) }
    }
}

/// 읽어 둔 팩 파일들(아직 번역 전). 읽고 지문을 잰 뒤 번역하기 전에 지문을 먼저 알릴 수 있게 둘로 나눴다.
pub struct PackFiles {
    wasm: Vec<u8>,
    catalogs: Vec<(String, Vec<u8>)>,
    identity: Identity,
    read: Duration,
}

impl PackFiles {
    pub fn identity(&self) -> &Identity {
        &self.identity
    }
}

/// 시작 때 걸린 시간(측정·진단).
#[derive(Debug, Clone, Copy, Default)]
pub struct PackTimings {
    /// 파일 읽기.
    pub read: Duration,
    /// 모듈 검증·번역(wasmtime 은 컴파일).
    pub compile: Duration,
    /// 첫 인스턴스 만들기 + 카탈로그 올리기 + `pack_info` 대조.
    pub first_instance: Duration,
}

/// 로드한 팩 하나: 번역한 모듈 + 인스턴스 풀. 어느 스레드에서든 `call` 할 수 있다.
pub struct WasmPack {
    name: String,
    tools: BTreeSet<String>,
    backend: Backend,
    pool: Pool,
    identity: Identity,
    timings: PackTimings,
    /// 호출을 돌릴 스레드의 스택(바이트) 덧칸. 값 스택이 큰 팩(mysel 1 MiB)은 호스트 스레드 스택이 그 위에 있어야 한다 — 실제 스레드는 [`WasmPack::thread_stack`] 이 이 값과 필요한 최소 중 큰 쪽으로 정한다.
    call_stack: Option<usize>,
    /// 이 팩에 적용된 값 스택 한도(바이트). 호출 스레드의 최소 크기를 정한다.
    max_stack: usize,
    /// 첫 인스턴스에서 읽은 `pack_info()` 글(대조를 통과한 것).
    info: String,
}

impl WasmPack {
    /// 명세의 파일을 읽어 번역하고 첫 인스턴스를 만든다(오래 걸릴 수 있다 — 약 0.3 s — 화면 스레드에서 부르지 않는다).
    /// `max_instances` 는 풀 크기(동시에 돌 수 있는 계산 수).
    pub fn load(spec: &PackSpec, backend: Backend, limits: Limits, max_instances: usize) -> Result<WasmPack, String> {
        Self::from_files(spec, Self::read_files(spec)?, backend, limits, max_instances)
    }

    /// 명세의 파일을 읽고 지문을 잰다(빠르다 — 번역 전).
    pub fn read_files(spec: &PackSpec) -> Result<PackFiles, String> {
        let t = Instant::now();
        // 설치된 팩은 읽을 때마다 서명된 files 와 대조한다(`spec.listed`). 개발 설정은 크기 상한만.
        let read = |path: &Path, cap: u64| -> Result<Vec<u8>, String> {
            match &spec.listed {
                Some(listed) => listed.read_abs(path, cap).map_err(|e| format!("{}: {e}", spec.name)),
                None => read_capped(path, cap),
            }
        };
        let wasm = read(&spec.wasm, MAX_WASM_BYTES)?;
        let mut catalogs = Vec::with_capacity(spec.catalogs.len());
        let mut total = 0u64;
        for name in &spec.catalogs {
            let data = read(&spec.catalog_dir.join(format!("{name}.json")), MAX_CATALOG_BYTES)?;
            total += data.len() as u64;
            if total > 2 * MAX_CATALOG_BYTES {
                return Err(format!("{}: 카탈로그 합이 너무 큽니다", spec.name));
            }
            catalogs.push((name.clone(), data));
        }
        let mut total_bytes = total;
        let globbed = match &spec.listed {
            Some(listed) if !spec.data_globs.is_empty() => expand_listed(listed, &spec.data_root, &spec.data_globs, &mut total_bytes),
            Some(_) => Ok(Vec::new()),
            None => expand_globs(&spec.data_root, &spec.data_globs, &mut total_bytes),
        };
        catalogs.extend(globbed.map_err(|e| format!("{}: {e}", spec.name))?);
        let identity = Identity::of(&spec.name, &wasm, &catalogs);
        if let Some(want) = &spec.expect_wasm_sha256
            && *want != identity.wasm_sha256
        {
            return Err(format!("{}: wasm 이 pack.json 의 sha256 과 다름(설치 뒤 바뀜)", spec.name));
        }
        Ok(PackFiles { wasm, catalogs, identity, read: t.elapsed() })
    }

    /// 읽어 둔 파일을 번역하고 첫 인스턴스를 만든다.
    pub fn from_files(spec: &PackSpec, files: PackFiles, backend: Backend, limits: Limits, max_instances: usize) -> Result<WasmPack, String> {
        let PackFiles { wasm, catalogs, identity, read } = files;
        let limits = spec.effective_limits(limits);
        if let Some(bytes) = spec.call_stack {
            // 설치된 팩은 pack.json 해석(`WasmSection::parse`)에서 이미 걸러진다. 개발 설정·직접 만든 명세도 같은 규칙이다(값 스택은 실행기 기본일 수 있어 여기서 한 번 더 본다).
            wasm_decl::check_call_stack(Some((bytes >> 10) as u64), Some((limits.max_stack_bytes >> 10) as u64)).map_err(|e| format!("{}: {e}", spec.name))?;
        }
        let mut pack = Self::assemble(&spec.name, &spec.tools, &spec.catalogs, Some(&spec.data_globs), &wasm, catalogs, identity, backend, limits, max_instances)?;
        pack.timings.read = read;
        pack.call_stack = spec.call_stack;
        pack.pool.set_tool_fuel(spec.tool_fuel.clone());
        Ok(pack)
    }

    /// 바이트에서 바로 만든다(시험·측정). `tools` 는 이 팩이 맡겠다고 밝힌 요청 이름, `catalog_files` 는 올릴 카탈로그 이름들.
    #[allow(clippy::too_many_arguments)]
    pub fn from_bytes(
        name: &str,
        tools: &BTreeSet<String>,
        catalog_files: &[String],
        wasm: &[u8],
        catalogs: Vec<(String, Vec<u8>)>,
        backend: Backend,
        limits: Limits,
        max_instances: usize,
    ) -> Result<WasmPack, String> {
        let identity = Identity::of(name, wasm, &catalogs);
        Self::assemble(name, tools, catalog_files, None, wasm, catalogs, identity, backend, limits, max_instances)
    }

    #[allow(clippy::too_many_arguments)]
    fn assemble(
        name: &str,
        tools: &BTreeSet<String>,
        catalog_files: &[String],
        data_globs: Option<&[String]>,
        wasm: &[u8],
        catalogs: Vec<(String, Vec<u8>)>,
        identity: Identity,
        backend: Backend,
        limits: Limits,
        max_instances: usize,
    ) -> Result<WasmPack, String> {
        let t = Instant::now();
        let compiled = backend.compile(wasm, limits).map_err(|f| format!("{name}: {}", f.message()))?;
        let compile = t.elapsed();
        let t = Instant::now();
        let pool = Pool::new(compiled, catalogs, max_instances, limits.max_wall);
        let info = pool
            .seed(|machine| {
                let text = info_text(machine)?;
                verify_info(&text, tools, catalog_files, data_globs)?;
                Ok(text)
            })
            .map_err(|f| format!("{name}: {}", f.message()))?;
        let first_instance = t.elapsed();
        let timings = PackTimings { read: Duration::ZERO, compile, first_instance };
        Ok(WasmPack { name: name.to_owned(), tools: tools.clone(), backend, pool, identity, timings, call_stack: None, max_stack: limits.max_stack_bytes, info })
    }

    /// 팩 wasm 이 스스로 밝히는 `pack_info()` 글만 읽는다(자료·도구 대조 없음, 카탈로그를 올리지 않는다) — 묶음기(`scripts/bundle_selector.py`)가 도구·자료 글로브를 손으로 옮겨 적지 않게 쓴다.
    /// 인스턴스 하나를 만들어 `pack_info` 만 부르고 버린다.
    pub fn read_info(wasm: &[u8], backend: Backend) -> Result<String, String> {
        let compiled = backend.compile(wasm, backend.limits()).map_err(|f| f.message())?;
        Pool::new(compiled, Vec::new(), 1, backend.limits().max_wall).seed(info_text).map_err(|f| f.message())
    }

    /// 요청 이름별 연료 한도를 정한다(`wasm.tool_limits`) — 그 요청에는 팩 한도 대신 이 값이 쓰인다. 시험·측정이 바이트에서 올린 팩에도 쓴다.
    #[must_use]
    pub fn with_tool_fuel(mut self, fuel: std::collections::BTreeMap<String, u64>) -> WasmPack {
        self.pool.set_tool_fuel(fuel);
        self
    }

    /// 호출 스레드의 스택 크기(바이트)를 정한다 — 값 스택이 큰 팩을 바이트에서 바로 올릴 때(명세 없이) 쓴다.
    #[must_use]
    pub fn with_call_stack(mut self, bytes: usize) -> WasmPack {
        self.call_stack = Some(bytes);
        self
    }

    /// 호출을 돌릴 스레드의 스택(바이트): 값 스택 + 호스트 여유가 최소이고, 팩이 더 크게 밝혔으면 그 값. 호출은 늘 이 크기의 스레드에서 돈다(부른 스레드의 스택이 작아도 프로세스가 죽지 않게).
    pub fn thread_stack(&self) -> usize {
        let least = self.max_stack + ((wasm_decl::HOST_STACK_MARGIN_KIB as usize) << 10);
        self.call_stack.unwrap_or(0).max(least)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// 이 팩이 실제로 쓰는 wasm·카탈로그의 지문.
    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    pub fn tools(&self) -> &BTreeSet<String> {
        &self.tools
    }

    /// 팩이 스스로 밝힌 소개(`pack_info()` 글) — 설치 때 `pack.json` 의 wasm 절과 대조한다.
    pub fn info(&self) -> &str {
        &self.info
    }

    pub fn backend(&self) -> Backend {
        self.backend
    }

    pub fn timings(&self) -> PackTimings {
        self.timings
    }

    pub fn stats(&self) -> PoolStats {
        self.pool.stats()
    }

    /// 놀고 있는 인스턴스의 선형 메모리 크기(측정용).
    pub fn memory_bytes(&self) -> usize {
        self.pool.memory_bytes()
    }

    /// 요청 하나(`wire` 는 `<도구>` 또는 `<도구>:candidates`): 응답 글과 쓴 연료. 팩이 맡지 않는 이름은 `Abi` 오류.
    /// 실패(연료·메모리·트랩)면 그 인스턴스는 버려지고 다음 호출이 새 인스턴스에 카탈로그를 다시 올려 이어 간다.
    pub fn call(&self, wire: &str, input: &str) -> Result<(String, u64), Fail> {
        if !self.tools.contains(wire) {
            return Err(Fail::Abi(format!("이 팩이 맡지 않는 도구: {wire}")));
        }
        // 인스턴스 만들기(카탈로그 올리기)와 계산이 모두 이 스레드 스택 위에서 돈다. 스레드는 호출마다 띄운다(수십 µs — 계산 한 번보다 훨씬 짧다).
        std::thread::scope(|scope| {
            match std::thread::Builder::new().name(format!("pad-sel-wasm-call-{}", self.name)).stack_size(self.thread_stack()).spawn_scoped(scope, || self.pool.run(wire, input)) {
                Ok(handle) => handle.join().unwrap_or_else(|_| Err(Fail::Trap("호출 스레드가 패닉했습니다".into()))),
                Err(e) => Err(Fail::Abi(format!("호출 스레드를 띄우지 못했습니다: {e}"))),
            }
        })
    }

    /// `call` 의 응답 글 — 실패는 엔진 오류 꼴 JSON(`{"ok": false, "error": {"code": "pack_…"}}`)으로 돌려준다.
    pub fn run(&self, wire: &str, input: &str) -> String {
        self.call(wire, input).map_or_else(|fail| fail.response(wire), |(text, _)| text)
    }
}

/// `pack_info()` 글 대조: ABI 판 1, 밝힌 도구를 모두 내놓고, 팩이 필요로 하는 카탈로그·자료 글로브(`data_globs`)가 올릴 목록 안에 있다. 글로브 대조는 명세가 있을 때만(`None` = 바이트에서 바로 만든 시험·측정).
fn verify_info(text: &str, tools: &BTreeSet<String>, catalog_files: &[String], data_globs: Option<&[String]>) -> Result<(), Fail> {
    let info: Value = serde_json::from_str(text).map_err(|e| Fail::Abi(format!("pack_info 가 JSON 이 아니다: {e}")))?;
    if info["abi"].as_u64() != Some(u64::from(super::host::ABI_VERSION)) {
        return Err(Fail::Abi(format!("pack_info 의 abi 가 {} 이다", info["abi"])));
    }
    let listed = |key: &str| -> Result<BTreeSet<String>, Fail> {
        info[key]
            .as_array()
            .ok_or_else(|| Fail::Abi(format!("pack_info 에 {key} 가 없다")))?
            .iter()
            .map(|s| s.as_str().map(str::to_owned).ok_or_else(|| Fail::Abi(format!("pack_info {key} 에 문자열이 아닌 항목"))))
            .collect()
    };
    if let Some(missing) = tools.difference(&listed("tools")?).next() {
        return Err(Fail::Abi(format!("설정이 맡긴 도구 '{missing}' 을 팩이 내놓지 않는다")));
    }
    let have: BTreeSet<&String> = catalog_files.iter().collect();
    if let Some(missing) = listed("catalog_files")?.iter().find(|f| !have.contains(f)) {
        return Err(Fail::Abi(format!("팩이 필요로 하는 카탈로그 '{missing}' 이 설정 목록에 없다")));
    }
    if let Some(globs) = data_globs
        && info.get("data_globs").is_some()
    {
        let have: BTreeSet<&String> = globs.iter().collect();
        if let Some(missing) = listed("data_globs")?.iter().find(|g| !have.contains(g)) {
            return Err(Fail::Abi(format!("팩이 필요로 하는 자료 글로브 '{missing}' 이 설정 목록에 없다")));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(items: &[&str]) -> BTreeSet<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn info_must_match_the_declared_tools_and_catalogs() {
        let info = r#"{"abi": 1, "pack": "x", "tools": ["a", "a:candidates"], "catalog_files": ["C1", "C2"]}"#;
        let files = vec!["C1".to_owned(), "C2".to_owned()];
        assert_eq!(verify_info(info, &set(&["a"]), &files, None), Ok(()));
        assert!(matches!(verify_info(info, &set(&["b"]), &files, None), Err(Fail::Abi(m)) if m.contains("'b'")));
        assert!(matches!(verify_info(info, &set(&["a"]), &files[..1], None), Err(Fail::Abi(m)) if m.contains("C2")), "필요한 카탈로그가 목록에 빠짐");
        assert!(matches!(verify_info(&info.replace("\"abi\": 1", "\"abi\": 2"), &set(&["a"]), &files, None), Err(Fail::Abi(_))));
        assert!(matches!(verify_info("not json", &set(&["a"]), &files, None), Err(Fail::Abi(_))));
    }

    #[test]
    fn config_rejects_unsafe_names_and_resolves_relative_paths() {
        let dir = std::env::temp_dir().join(format!("pad-sel-wasm-config-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let write = |body: &str| std::fs::write(dir.join(DEV_CONFIG_FILE), body).map_err(|e| e.to_string());
        let ok = r#"{"packs": [{"name": "nsk", "wasm": "p.wasm", "catalog_dir": "/abs/cat", "catalogs": ["A_1"], "tools": ["t", "t:candidates"]}]}"#;
        assert!(write(ok).is_ok());
        let specs = read_dev_config(&dir).unwrap_or_default();
        assert_eq!(specs.len(), 1);
        assert_eq!((specs[0].wasm.clone(), specs[0].catalog_dir.clone()), (dir.join("p.wasm"), PathBuf::from("/abs/cat")), "상대는 폴더 기준·절대는 그대로");
        for bad in [
            ok.replace("A_1", "../A"),
            ok.replace("A_1", "a/b"),
            ok.replace("\"nsk\"", "\"a b\""),
            ok.replace("[\"t\", \"t:candidates\"]", "[]"),
            r#"{"packs": []}"#.to_owned(),
            r#"{"packs": [1]}"#.to_owned(),
            "{".to_owned(),
        ] {
            assert!(write(&bad).is_ok());
            assert!(read_dev_config(&dir).is_err(), "{bad}");
        }
        let dup = ok.replace("{\"name\"", "{\"name\": \"nsk\", \"wasm\": \"p.wasm\", \"catalog_dir\": \"c\", \"catalogs\": [], \"tools\": [\"t\"]}, {\"name\"");
        assert!(write(&dup).is_ok());
        assert!(read_dev_config(&dir).is_err_and(|e| e.contains("겹침")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pad-sel-wasm-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(std::fs::create_dir_all(&dir).is_ok());
        dir
    }

    #[test]
    fn identity_follows_the_wasm_and_the_catalog_bytes_and_their_boundaries() {
        let cat = |items: &[(&str, &str)]| -> Vec<(String, Vec<u8>)> { items.iter().map(|(n, d)| ((*n).to_owned(), d.as_bytes().to_vec())).collect() };
        let base = Identity::of("p", b"wasm", &cat(&[("A", "x"), ("B", "y")]));
        assert_eq!(base, Identity::of("p", b"wasm", &cat(&[("A", "x"), ("B", "y")])));
        assert_ne!(base.wasm_sha256, Identity::of("p", b"wasn", &cat(&[("A", "x"), ("B", "y")])).wasm_sha256);
        assert_eq!(base.wasm_sha256, Identity::of("p", b"wasm", &[]).wasm_sha256, "wasm 지문은 카탈로그와 무관");
        assert_ne!(base.catalog_sha256, Identity::of("p", b"wasm", &cat(&[("A", "x"), ("B", "z")])).catalog_sha256, "내용");
        assert_ne!(base.catalog_sha256, Identity::of("p", b"wasm", &cat(&[("A", "x"), ("C", "y")])).catalog_sha256, "이름");
        assert_ne!(Identity::of("p", b"w", &cat(&[("ab", "c")])).catalog_sha256, Identity::of("p", b"w", &cat(&[("a", "bc")])).catalog_sha256, "이름과 내용의 경계");
        assert!(base.wasm_sha256.len() == 64 && base.catalog_sha256.len() == 64);
    }

    #[test]
    fn two_packs_must_not_claim_the_same_tool() {
        let dir = temp_dir("dup-tool");
        let pack = |name: &str, tools: &str| format!(r#"{{"name": "{name}", "wasm": "p.wasm", "catalog_dir": "c", "catalogs": [], "tools": {tools}}}"#);
        let config = format!(r#"{{"packs": [{}, {}]}}"#, pack("a", r#"["t", "a:candidates"]"#), pack("b", r#"["t:candidates", "t"]"#));
        assert!(std::fs::write(dir.join(DEV_CONFIG_FILE), &config).is_ok());
        let why = read_dev_config(&dir).err().unwrap_or_default();
        assert!(why.contains("'t'") && why.contains("겹"), "먼저 적힌 팩이 조용히 이기면 안 된다: {why:?}");
        let ok = format!(r#"{{"packs": [{}, {}]}}"#, pack("a", r#"["t", "t:candidates"]"#), pack("b", r#"["u", "u:candidates"]"#));
        assert!(std::fs::write(dir.join(DEV_CONFIG_FILE), ok).is_ok());
        assert!(read_dev_config(&dir).is_ok_and(|s| s.len() == 2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_config_file_over_the_cap_is_refused_before_it_is_parsed() {
        let dir = temp_dir("big-config");
        let padding = " ".repeat(MAX_CONFIG_BYTES as usize + 4096);
        let body = format!(r#"{{"packs": [{{"name": "a", "wasm": "p.wasm", "catalog_dir": "c", "catalogs": [], "tools": ["t"]}}]}}{padding}"#);
        assert!(std::fs::write(dir.join(DEV_CONFIG_FILE), body).is_ok());
        let why = read_dev_config(&dir).err().unwrap_or_default();
        assert!(why.contains("너무 큽니다"), "{why:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_grows_past_the_cap_is_never_read_whole() {
        let dir = temp_dir("capped");
        let big = dir.join("big.bin");
        assert!(std::fs::write(&big, vec![7u8; 5000]).is_ok());
        assert!(read_capped(&big, 1000).is_err_and(|e| e.contains("너무 큽니다")));
        assert!(read_capped(&big, 5000).is_ok_and(|b| b.len() == 5000), "상한과 같은 크기는 받는다");
        // 이름 있는 파이프는 크기가 0 으로 보이지만 끝없이 쓸 수 있다 — 크기만 보고 `fs::read` 하면 상한을 지나쳐 다 읽는다.
        #[cfg(unix)]
        {
            let fifo = dir.join("pipe");
            assert!(std::process::Command::new("mkfifo").arg(&fifo).status().is_ok_and(|s| s.success()), "mkfifo");
            let writer = fifo.clone();
            std::thread::spawn(move || {
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new().write(true).open(writer) {
                    let _ = f.write_all(&[7u8; 5000]);
                }
            });
            assert!(read_capped(&fifo, 1000).is_err(), "파이프·장치는 일반 파일이 아니라 거절하거나 상한에서 멈춘다");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn globs_expand_sorted_with_folder_names_and_refuse_links() {
        let dir = temp_dir("globs");
        assert!(std::fs::create_dir_all(dir.join("cat/sub")).is_ok());
        for (n, d) in [("cat/b.json", "B"), ("cat/a.json", "A"), ("cat/c.txt", "C"), ("one.json", "1")] {
            assert!(std::fs::write(dir.join(n), d).is_ok());
        }
        let mut total = 0u64;
        let got = expand_globs(&dir, &["cat/*.json".to_owned(), "one.json".to_owned()], &mut total).unwrap_or_default();
        let names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["cat/a.json", "cat/b.json", "one.json"], "이름순·글로브 폴더 붙인 이름·확장자가 다른 파일은 뺌");
        assert_eq!(total, 3);
        assert!(expand_globs(&dir, &["nope/*.json".to_owned()], &mut 0).is_err(), "없는 폴더");
        assert!(expand_globs(&dir, &["cat/a*".to_owned()], &mut 0).is_err(), "`*.확장자` 꼴만");
        #[cfg(unix)]
        {
            assert!(std::os::unix::fs::symlink(dir.join("one.json"), dir.join("cat/link.json")).is_ok());
            assert!(expand_globs(&dir, &["cat/*.json".to_owned()], &mut 0).is_err_and(|e| e.contains("링크")));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_reads_data_globs_limits_and_the_call_stack() {
        let dir = temp_dir("config-ext");
        let write = |body: &str| std::fs::write(dir.join(DEV_CONFIG_FILE), body).map_err(|e| e.to_string());
        let ok = r#"{"packs": [{"name": "thk", "wasm": "p.wasm", "data_root": "root", "data_globs": ["mdesign/catalog/THK/*.json"],
            "limits": {"max_fuel": 1000, "max_call_depth": 50, "max_stack_kib": 512}, "call_stack_mib": 16, "tools": ["t", "t:candidates"]}]}"#;
        assert!(write(ok).is_ok());
        let spec = read_dev_config(&dir).ok().and_then(|mut s| s.pop());
        let Some(spec) = spec else { panic!("설정을 못 읽음") };
        assert_eq!(spec.data_root, dir.join("root"));
        assert_eq!(spec.data_globs, ["mdesign/catalog/THK/*.json"]);
        assert_eq!(spec.call_stack, Some(16 << 20));
        let base = Limits { max_fuel: 9, max_memory: 77, max_call_depth: 3, max_stack_bytes: 4, ..Limits::WASMI };
        let eff = spec.effective_limits(base);
        assert_eq!((eff.max_fuel, eff.max_call_depth, eff.max_stack_bytes, eff.max_memory), (1000, 50, 512 << 10, 77), "쓴 칸만 덮고 나머지는 기본");
        assert_eq!(PackSpec::new("x", PathBuf::new(), PathBuf::new(), vec![], set(&["t"])).effective_limits(base), base, "덧칸이 없으면 그대로");
        for bad in [
            ok.replace("\"data_root\": \"root\", ", ""),
            ok.replace("\"call_stack_mib\": 16", "\"call_stack_mib\": 0"),
            ok.replace("\"call_stack_mib\": 16", "\"call_stack_mib\": 1000000"),
            ok.replace("max_fuel", "max_fule"),
            ok.replace("mdesign/catalog/THK/*.json", "../x/*.json"),
        ] {
            assert!(write(&bad).is_ok());
            assert!(read_dev_config(&dir).is_err(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
