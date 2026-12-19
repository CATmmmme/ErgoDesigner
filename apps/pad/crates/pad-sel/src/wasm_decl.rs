//! 팩이 밝히는 wasm 선언 — pack.json 의 `wasm` 절과 개발 설정(`wasm-packs.json`)의 한 팩이 같은 글자를 쓴다(M8-S2·S3, R0647).
//! 실행기(`wasm` 기능)가 없는 빌드도 팩을 읽을 수 있어야 하므로(옛 팩 안내·새 팩 모양 검사) 이 모듈은 기능과 무관하게 들어간다.
//!
//! ```json
//! "wasm": {"abi": 1, "sha256": "<app/pack.wasm 의 sha256>", "calls": ["thk_tool", "thk_tool:candidates"],
//!          "data_globs": ["mdesign/catalog/THK/*.json"],
//!          "limits": {"max_fuel": 60000000000, "max_call_depth": 8000, "max_stack_kib": 1024}, "call_stack_kib": 16384}
//! ```
//! - `calls` 팩이 맡는 요청 이름(`<도구>`·`<도구>:candidates`) — 길은 이 이름 단위로 정해진다.
//! - `catalog_dir`·`catalogs` 카탈로그를 이름으로 올리는 팩(NSK 꼴): `app/<catalog_dir>/<이름>.json` 을 이름(확장자 없이) 순서대로 `pack_load_catalog` 에 넘긴다. `files` 에 그 파일들이 있어야 한다.
//! - `data_globs` 팩이 읽는 자료 파일(`app/` 기준 상대 경로, 마지막 조각만 `*.확장자` 가능). 팩 소개(`pack_info`)의 `data_globs` 와 같아야 한다.
//! - `tool_limits` 요청 이름 하나만 연료 한도를 따로 올리거나 내릴 때(`{"link_synth": {"max_fuel": 300000000000}}`) — 그 요청에만 팩 한도 대신 이 값이 쓰이고 다른 요청은 팩 한도 그대로다. 상한 [`MAX_TOOL_FUEL`], 키는 `calls` 안의 이름만.
//! - `limits` 기본 한도(연료·메모리·호출 깊이·값 스택)를 이 팩만 넓힐 때. 서명한 글이라도 상한을 둔다. `call_stack_kib` 는 호출을 돌릴 호스트 스레드의 스택(큰 재귀를 도는 팩).
use serde_json::Value;

/// wasm 팩 형식의 `pack_api` — 이 번호 이상의 팩은 `wasm` 절과 `app/pack.wasm` 이 있어야 하고, 아래 번호(파이썬 팩, 3)는 이 호스트가 돌리지 않는다.
pub const WASM_PACK_API: u64 = 4;
/// 팩 안 wasm 파일 경로(`files` 행).
pub const PACK_WASM_PATH: &str = "app/pack.wasm";
/// 이 호스트가 받는 팩 ABI 판(셀렉터 `pack-core` `ABI_VERSION`). `wasm::host` 가 같은 값을 쓴다.
pub const PACK_ABI: u32 = 1;
/// 팩별 한도 덧칸의 상한. 연료 2×10^11(wasmi 기본 2×10^10 의 10배) · 메모리 256 MiB · 호출 깊이 20,000 · 값 스택 1 MiB —
/// wasmtime 은 값 스택 설정이 호스트 스레드 스택(여기서는 2 MiB 대) 안이어야 하고 4 MiB 를 거부한다(셀렉터 설계도 M7 ④).
pub const MAX_FUEL: u64 = 200_000_000_000;
/// 요청 하나의 연료 한도 덧칸(`tool_limits`)의 상한 5×10^11 — 팩 전체 상한([`MAX_FUEL`])의 2.5배. 오래 도는 도구 하나(링크 설계)가 쓰는 값이고, 호출 하나의 벽시계 상한(30초)이 마지막 상한으로 남는다.
pub const MAX_TOOL_FUEL: u64 = 500_000_000_000;
pub const MAX_MEMORY_MIB: u64 = 256;
pub const MAX_CALL_DEPTH: u64 = 20_000;
pub const MAX_STACK_KIB: u64 = 1024;
/// 호출 스레드 스택 상한 64 MiB(계산 풀이 쓰는 값과 같다).
pub const MAX_CALL_STACK_KIB: u64 = 64 << 10;
/// 값 스택 기본 256 KiB(`limits.max_stack_kib` 가 없을 때 — `wasm::Limits` 의 기본과 같다).
pub const DEFAULT_MAX_STACK_KIB: u64 = 256;
/// 호출 스레드 스택이 wasm 값 스택 위에 더 가져야 하는 호스트 여유(KiB). wasmtime 은 값 스택 한도가 호출 스레드 스택 안이라고 믿는다 — 스레드가 더 작으면 한도에 닿기 전에
/// 가드 페이지에서 **프로세스가 끝난다**. 실측(2026-11-22, x86_64 리눅스·디버그 빌드·wasmtime 51, 끝없는 재귀가 값 스택 256 KiB·1024 KiB 를 다 채울 때):
/// 호출 하나가 값 스택 위에 더 쓰는 곳은 16 KiB 가 최소(14 KiB 에서 중단, 두 값 스택 크기에서 같음), 인스턴스를 새로 만드는 길(트랩 뒤 다시 찍기)은 호출 스레드 총 약 33 KiB 가 최소.
/// 그 둘의 4배·약 2배로 64 KiB 를 둔다(릴리스는 프레임이 더 작고, 윈도 스레드 시작 비용·예외 처리 여유를 같이 본다). 시험 `wasm_stack.rs` 의 `probe_*` 가 다시 잰다.
pub const HOST_STACK_MARGIN_KIB: u64 = 64;
const MAX_CALLS: usize = 256;
const MAX_GLOBS: usize = 64;

/// 팩 하나가 기본 한도에 더하는 값 — 없는 칸은 실행기 기본값을 쓴다.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WasmLimits {
    pub max_fuel: Option<u64>,
    pub max_memory_mib: Option<u64>,
    pub max_call_depth: Option<u64>,
    pub max_stack_kib: Option<u64>,
}

fn capped(v: &Value, key: &str, cap: u64) -> Result<Option<u64>, String> {
    match v.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(n) => match n.as_u64() {
            Some(x) if (1..=cap).contains(&x) => Ok(Some(x)),
            _ => Err(format!("limits.{key} 는 1~{cap} 의 정수여야 합니다")),
        },
    }
}

impl WasmLimits {
    /// `limits` 객체 읽기(없거나 null 이면 모두 기본). 모르는 키는 오타를 숨기지 않게 거절한다.
    pub fn parse(v: &Value) -> Result<Self, String> {
        let obj = match v {
            Value::Null => return Ok(Self::default()),
            Value::Object(o) => o,
            _ => return Err("limits 가 객체가 아님".into()),
        };
        if let Some(k) = obj.keys().find(|k| !["max_fuel", "max_memory_mib", "max_call_depth", "max_stack_kib"].contains(&k.as_str())) {
            return Err(format!("limits 에 모르는 키 '{k}'"));
        }
        Ok(Self {
            max_fuel: capped(v, "max_fuel", MAX_FUEL)?,
            max_memory_mib: capped(v, "max_memory_mib", MAX_MEMORY_MIB)?,
            max_call_depth: capped(v, "max_call_depth", MAX_CALL_DEPTH)?,
            max_stack_kib: capped(v, "max_stack_kib", MAX_STACK_KIB)?,
        })
    }
}

/// 자료 글로브 한 항목의 모양: `/` 로 나눈 조각이 안전한 이름이고(`..`·절대 경로·장치 이름 없음), `*` 는 마지막 조각의 `*.확장자` 꼴로만.
pub fn check_data_glob(glob: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("data_globs '{glob}': {why}"));
    let parts: Vec<&str> = glob.split('/').collect();
    let Some((last, folders)) = parts.split_last() else { return bad("비어 있음") };
    // `*` 는 이름에 못 쓰는 글자라 조각 검사 전에 바꿔 둔다(뒤에서 위치를 따로 본다).
    if parts.iter().any(|c| !crate::pack::safe_component(&c.replace('*', "x"))) {
        return bad("`..`·빈 조각·못 쓰는 글자가 있음");
    }
    if folders.iter().any(|c| c.contains('*')) {
        return bad("`*` 는 마지막 조각에만");
    }
    if last.contains('*') {
        let ext = last.strip_prefix("*.").unwrap_or("");
        if ext.is_empty() || ext.contains('*') || ext.contains('.') {
            return bad("마지막 조각의 `*` 는 `*.확장자` 꼴만");
        }
    }
    Ok(())
}

/// pack.json 의 `wasm` 절.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WasmSection {
    pub abi: u32,
    /// `app/pack.wasm` 의 sha256(files 행과 같아야 한다 — `parse_meta` 가 대조).
    pub sha256: String,
    pub calls: Vec<String>,
    /// 카탈로그 폴더(`app/` 기준 상대 경로)와 올릴 카탈로그 이름. 둘 다 비면 카탈로그 없음.
    pub catalog_dir: Option<String>,
    pub catalogs: Vec<String>,
    pub data_globs: Vec<String>,
    pub limits: WasmLimits,
    /// 요청 이름 → 그 요청만의 연료 한도(`tool_limits`). 없는 요청은 팩 한도.
    pub tool_fuel: std::collections::BTreeMap<String, u64>,
    pub call_stack_kib: Option<u64>,
}

/// `tool_limits` 읽기: `{요청 이름: {"max_fuel": N}}`. 요청 이름은 `calls` 안에 있어야 하고 `max_fuel` 만 받는다(1~[`MAX_TOOL_FUEL`]).
pub fn tool_limits(v: &Value, calls: &[String]) -> Result<std::collections::BTreeMap<String, u64>, String> {
    let obj = match v {
        Value::Null => return Ok(Default::default()),
        Value::Object(o) => o,
        _ => return Err("tool_limits 가 객체가 아님".into()),
    };
    let mut out = std::collections::BTreeMap::new();
    for (name, row) in obj {
        if !calls.contains(name) {
            return Err(format!("tool_limits '{name}' 은 wasm.calls 에 없는 요청"));
        }
        let row_obj = row.as_object().ok_or_else(|| format!("tool_limits.{name} 가 객체가 아님"))?;
        if let Some(k) = row_obj.keys().find(|k| k.as_str() != "max_fuel") {
            return Err(format!("tool_limits.{name} 에 모르는 키 '{k}'"));
        }
        match row["max_fuel"].as_u64() {
            Some(x) if (1..=MAX_TOOL_FUEL).contains(&x) => out.insert(name.clone(), x),
            _ => return Err(format!("tool_limits.{name}.max_fuel 은 1~{MAX_TOOL_FUEL} 의 정수여야 합니다")),
        };
    }
    Ok(out)
}

/// `calls`·`data_globs` 같은 문자열 목록 읽기(개발 설정도 쓴다).
pub fn string_list(v: &Value, what: &str, cap: usize) -> Result<Vec<String>, String> {
    let list: Vec<String> = match v {
        Value::Null => Vec::new(),
        Value::Array(a) => a.iter().map(|s| s.as_str().map(str::to_owned).ok_or_else(|| format!("{what} 에 문자열이 아닌 항목"))).collect::<Result<_, _>>()?,
        _ => return Err(format!("{what} 가 문자열 배열이 아님")),
    };
    if list.len() > cap {
        return Err(format!("{what} 는 {cap} 개까지"));
    }
    let unique: std::collections::HashSet<&String> = list.iter().collect();
    if unique.len() != list.len() {
        return Err(format!("{what} 에 겹치는 항목"));
    }
    Ok(list)
}

/// 카탈로그 이름: 영문·숫자·`_`·`-`·`.` 이고 `..` 없음(개발 설정의 `plain_name` 과 같은 규칙) — `<이름>.json` 으로 읽힌다.
pub fn plain_catalog_name(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) && !name.contains("..")
}

/// `data_globs` 목록(항목 모양까지 검사).
pub fn data_globs(v: &Value) -> Result<Vec<String>, String> {
    let list = string_list(v, "data_globs", MAX_GLOBS)?;
    list.iter().try_for_each(|g| check_data_glob(g))?;
    Ok(list)
}

/// 호출 스레드 스택(KiB)이 값 스택(`max_stack_kib`, 없으면 기본)과 호스트 여유를 합한 것 이상인지 본다. `call_stack` 이 없으면 늘 통과(호스트가 알아서 충분한 스레드를 쓴다).
pub fn check_call_stack(call_stack_kib: Option<u64>, max_stack_kib: Option<u64>) -> Result<(), String> {
    let need = max_stack_kib.unwrap_or(DEFAULT_MAX_STACK_KIB) + HOST_STACK_MARGIN_KIB;
    match call_stack_kib {
        Some(c) if c < need => Err(format!("call_stack_kib {c} 가 값 스택 {} KiB + 호스트 여유 {HOST_STACK_MARGIN_KIB} KiB = {need} 보다 작음", need - HOST_STACK_MARGIN_KIB)),
        _ => Ok(()),
    }
}

/// `call_stack_kib` 읽기.
pub fn call_stack_kib(v: &Value) -> Result<Option<u64>, String> {
    match v {
        Value::Null => Ok(None),
        n => match n.as_u64() {
            Some(x) if (64..=MAX_CALL_STACK_KIB).contains(&x) => Ok(Some(x)),
            _ => Err(format!("call_stack_kib 는 64~{MAX_CALL_STACK_KIB} 의 정수여야 합니다")),
        },
    }
}

impl WasmSection {
    /// `tools` 는 pack.json 의 도구 id — `calls` 의 이름이 모두 그 도구의 것이어야 한다(다른 팩·엔진 도구를 가로채지 못하게).
    pub fn parse(v: &Value, tools: &[String]) -> Result<Self, String> {
        let obj = v.as_object().ok_or("wasm 절이 객체가 아님")?;
        if let Some(k) = obj.keys().find(|k| !["abi", "sha256", "calls", "catalog_dir", "catalogs", "data_globs", "limits", "tool_limits", "call_stack_kib"].contains(&k.as_str())) {
            return Err(format!("wasm 에 모르는 키 '{k}'"));
        }
        if v["abi"].as_u64() != Some(u64::from(PACK_ABI)) {
            return Err(format!("wasm.abi 가 {PACK_ABI} 이 아님(이 앱은 팩 ABI {PACK_ABI} 만 받음)"));
        }
        let sha256 = v["sha256"].as_str().filter(|s| s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))).ok_or("wasm.sha256 이 소문자 16진 64자가 아님")?.to_owned();
        let calls = string_list(&v["calls"], "wasm.calls", MAX_CALLS)?;
        if calls.is_empty() {
            return Err("wasm.calls 가 비었음".into());
        }
        if let Some(c) = calls.iter().find(|c| !tools.iter().any(|t| c.as_str() == t || c.strip_suffix(":candidates") == Some(t))) {
            return Err(format!("wasm.calls '{c}' 은 이 팩의 도구가 아님"));
        }
        let catalogs = string_list(&v["catalogs"], "wasm.catalogs", MAX_GLOBS)?;
        if let Some(bad) = catalogs.iter().find(|c| !plain_catalog_name(c)) {
            return Err(format!("wasm.catalogs '{bad}' 은 파일 이름(확장자 없이)으로 쓸 수 없음"));
        }
        let catalog_dir = match &v["catalog_dir"] {
            Value::Null if catalogs.is_empty() => None,
            Value::Null => return Err("wasm.catalogs 가 있는데 catalog_dir 가 없음".into()),
            d => {
                let dir = d.as_str().filter(|d| d.split('/').all(crate::pack::safe_component)).ok_or("wasm.catalog_dir 가 안전한 상대 경로가 아님")?;
                Some(dir.to_owned())
            }
        };
        let (limits, call_stack_kib) = (WasmLimits::parse(&v["limits"])?, call_stack_kib(&v["call_stack_kib"])?);
        check_call_stack(call_stack_kib, limits.max_stack_kib)?;
        let tool_fuel = tool_limits(&v["tool_limits"], &calls)?;
        Ok(Self { abi: PACK_ABI, sha256, calls, catalog_dir, catalogs, data_globs: data_globs(&v["data_globs"])?, limits, tool_fuel, call_stack_kib })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn globs_allow_a_star_only_in_the_last_component() {
        for ok in ["mdesign/catalog/THK/*.json", "a/b.json", "x/*.svg"] {
            assert_eq!(check_data_glob(ok), Ok(()), "{ok}");
        }
        for bad in ["", "/abs/*.json", "../x/*.json", "a/../b.json", "a//b.json", "a/*/b.json", "a/*", "a/*.*", "a/*.tar.gz", "a/x*.json", "C:/x.json", "a\\b.json", "con/x.json"] {
            assert!(check_data_glob(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn limits_are_capped_and_typos_are_refused() {
        let ok = WasmLimits::parse(&json!({"max_fuel": 60_000_000_000u64, "max_call_depth": 8000, "max_stack_kib": 1024}));
        assert_eq!(ok, Ok(WasmLimits { max_fuel: Some(60_000_000_000), max_memory_mib: None, max_call_depth: Some(8000), max_stack_kib: Some(1024) }));
        assert_eq!(WasmLimits::parse(&Value::Null), Ok(WasmLimits::default()));
        for bad in [json!({"max_fuel": 0}), json!({"max_fuel": MAX_FUEL + 1}), json!({"max_stack_kib": 4096}), json!({"max_memory_mib": 257}), json!({"max_fuel": "1"}), json!({"max_fuels": 1}), json!([1])] {
            assert!(WasmLimits::parse(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn tool_limits_name_a_call_of_the_pack_and_are_capped() {
        let tools = vec!["t".to_owned()];
        let section = |extra: Value| {
            let mut v = json!({"abi": 1, "sha256": "a".repeat(64), "calls": ["t", "t:candidates"]});
            if let Some(o) = v.as_object_mut() {
                o.extend(extra.as_object().cloned().unwrap_or_default());
            }
            WasmSection::parse(&v, &tools)
        };
        let ok = section(json!({"tool_limits": {"t": {"max_fuel": 300_000_000_000u64}}}));
        assert_eq!(ok.map(|s| s.tool_fuel.get("t").copied()), Ok(Some(300_000_000_000)));
        assert!(section(json!({})).is_ok_and(|s| s.tool_fuel.is_empty()), "없으면 팩 한도");
        for bad in [
            json!({"tool_limits": {"other": {"max_fuel": 5}}}),
            json!({"tool_limits": {"t": {"max_fuel": 0}}}),
            json!({"tool_limits": {"t": {"max_fuel": MAX_TOOL_FUEL + 1}}}),
            json!({"tool_limits": {"t": {"max_memory_mib": 5}}}),
            json!({"tool_limits": {"t": {"max_fuel": "9"}}}),
            json!({"tool_limits": {"t": 5}}),
            json!({"tool_limits": [1]}),
        ] {
            assert!(section(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_call_stack_smaller_than_the_value_stack_plus_host_margin_is_refused() {
        let tools = vec!["t".to_owned()];
        let section = |extra: Value| {
            let mut v = json!({"abi": 1, "sha256": "a".repeat(64), "calls": ["t"]});
            if let Some(o) = v.as_object_mut() {
                o.extend(extra.as_object().cloned().unwrap_or_default());
            }
            WasmSection::parse(&v, &tools)
        };
        let margin = HOST_STACK_MARGIN_KIB;
        assert!(section(json!({"call_stack_kib": 64})).is_err_and(|e| e.contains("call_stack_kib")), "기본 값 스택 256 KiB 보다 작은 스레드");
        assert!(section(json!({"call_stack_kib": DEFAULT_MAX_STACK_KIB + margin - 1})).is_err());
        assert!(section(json!({"call_stack_kib": DEFAULT_MAX_STACK_KIB + margin})).is_ok(), "정확히 같으면 받는다");
        assert!(section(json!({"call_stack_kib": 1024, "limits": {"max_stack_kib": 1024}})).is_err(), "큰 값 스택을 올리면서 스레드는 그대로");
        assert!(section(json!({"call_stack_kib": 1024 + margin, "limits": {"max_stack_kib": 1024}})).is_ok());
        assert!(section(json!({"call_stack_kib": 128, "limits": {"max_stack_kib": 64}})).is_ok(), "값 스택을 줄이면 작은 스레드도 된다");
        assert!(section(json!({"limits": {"max_stack_kib": 1024}})).is_ok(), "call_stack_kib 가 없으면 호스트가 충분한 스레드를 쓴다");
    }

    #[test]
    fn section_calls_must_belong_to_the_packs_own_tools() {
        let tools = vec!["thk_tool".to_owned()];
        let sha = "a".repeat(64);
        let ok = json!({"abi": 1, "sha256": sha, "calls": ["thk_tool", "thk_tool:candidates"], "data_globs": ["mdesign/catalog/THK/*.json"]});
        assert!(WasmSection::parse(&ok, &tools).is_ok_and(|s| s.calls.len() == 2 && s.data_globs.len() == 1));
        let mut bad = ok.clone();
        bad["calls"] = json!(["other"]);
        assert!(WasmSection::parse(&bad, &tools).is_err_and(|e| e.contains("도구가 아님")));
        bad = ok.clone();
        bad["abi"] = json!(2);
        assert!(WasmSection::parse(&bad, &tools).is_err());
        bad = ok.clone();
        bad["extra"] = json!(1);
        assert!(WasmSection::parse(&bad, &tools).is_err());
        bad = ok.clone();
        bad["sha256"] = json!("ABC");
        assert!(WasmSection::parse(&bad, &tools).is_err());
        bad = ok;
        bad["calls"] = json!(["thk_tool", "thk_tool"]);
        assert!(WasmSection::parse(&bad, &tools).is_err_and(|e| e.contains("겹치는")));
    }
}
