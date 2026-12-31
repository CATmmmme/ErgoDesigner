//! 도구 목록·핀 단위·입력 계약을 팩에서 읽어 pad-core 의 [`SelectorEngine`] 경계에 맞춘다(design-plan 5.1) — 앱(pad-app)과 콘솔(pad-cli)이 같이 쓴다.
//! 기본 빌드의 [`PackCatalog`](M8-S8)는 설치된 정상 팩(`pack.json` + `data/tools/*/tool.json`)만 읽는다 — 계산은 `wasm::WasmRouted` 가 팩의 wasm 으로 한다.
//! 기능 `py-oracle` 의 [`BoundSelector`]는 옛 파이썬 엔진 폴더(manifest.json)까지 더해 읽는 정답지 전용 어댑터다.
//! 입력 핀의 단위는 `tool.json` 의 `inputs[].unit` 에서 읽는다. 읽기에 실패하면 모든 도구가 '없음'(= `unsupported`)이다.
use crate::listed::Listed;
use crate::pack::{LoadedPack, PackState};
use pad_core::{SelectorEngine, ToolInfo};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};
#[cfg(feature = "py-oracle")]
use crate::pack::PackStore;
#[cfg(feature = "py-oracle")]
use crate::{Cancellation, Manifest, Outcome, Selector};
#[cfg(feature = "py-oracle")]
use std::{sync::{Arc, OnceLock}, time::Duration};

/// 계산 한 번의 제한 시간 `[사용자 2026-11-08]` — 보조가 못 끝내면 세션을 버리고 오류 값이 된다(다음 계산이 새로 띄움).
#[cfg(feature = "py-oracle")]
const CALC_TIMEOUT: Duration = Duration::from_secs(30);

struct Bundle {
    version: String,
    tools: BTreeMap<String, ToolInfo>,
    /// 도구 id → 든 팩 이름: 엔진 manifest `pack_of`(엔진에 없는 도구의 팩 안내)에 설치된 정상 팩의 도구를 더한 것.
    pack_of: BTreeMap<String, String>,
    /// 팩 소개를 읽지 못한 설치 팩의 폴더 이름([`unreadable_names`]).
    unreadable: Vec<String>,
    /// 팩에 든 도구의 판(`SelectorEngine::tool_version`). 엔진 도구는 없고 `version` 을 쓴다.
    tool_versions: BTreeMap<String, String>,
    /// 화면용 도구 목록(`SelectorEngine::tool_list`): 입력 명세(`tool.json` `inputs`)가 있는 도구만, manifest 순서.
    list: Vec<Value>,
    /// `tool.json` 에 `workbench` 절(넓은 작업대, R0716 ②-B)이 있는 도구. 영역의 작업대 상태는 이 도구에만 엔진으로 간다.
    workbench: BTreeSet<String>,
    /// 읽는 시점 대조(M8-R1 A1)에서 서명된 `files` 와 달라진 팩이 있어 못 읽은 도구 → 이유. 그 도구는 `tools`·`list` 에 없다.
    damaged: BTreeMap<String, String>,
}

/// 내 선정기 도구: 화면이 따로 있어(`pad-app` `mysel.rs`) 계산만 하고 화면용 도구 목록에는 내지 않는다.
pub const MYSEL_TOOL: &str = "mysel";
/// 그 도구를 담는 팩 이름(`scripts/bundle_selector.py` 의 `MYSEL_PACK`).
pub const MYSEL_PACK: &str = "MYSEL";

/// 도구 명세 `tool.json` 하나의 크기 상한(서명된 `files` 의 크기가 이보다 크면 읽지 않는다).
const MAX_TOOL_JSON_BYTES: u64 = 16 << 20;

/// 옛 파이썬 엔진 어댑터(정답지 전용).
#[cfg(feature = "py-oracle")]
pub struct BoundSelector {
    selector: Arc<Selector>,
    dir: PathBuf,
    /// 팩 폴더. 있으면 정상 팩(서명·files 를 대조한 것)의 도구를 더한다 — `Selector::set_packs` 에 준 것과 같은 폴더.
    packs: Option<PackStore>,
    bundle: OnceLock<Result<Bundle, String>>,
}

#[cfg(feature = "py-oracle")]
impl BoundSelector {
    /// `dir` 은 `Selector::configure` 에 준 것과 같은 엔진 폴더. 팩은 보지 않는다.
    pub fn new(selector: Arc<Selector>, dir: PathBuf) -> Self {
        Self { selector, dir, packs: None, bundle: OnceLock::new() }
    }

    /// 엔진 폴더에 팩 폴더(`Selector::set_packs` 에 준 것)를 더한다. 팩을 새로 넣거나 지우면 새로 만들어 문서에 다시 건다.
    pub fn with_packs(selector: Arc<Selector>, dir: PathBuf, packs: PackStore) -> Self {
        Self { selector, dir, packs: Some(packs), bundle: OnceLock::new() }
    }

    fn bundle(&self) -> Option<&Bundle> {
        self.bundle.get_or_init(|| load(&self.dir, self.packs.as_ref())).as_ref().ok()
    }
}

/// 선택지 값이 모두 수인 chips·select 입력(물리역학 책의 단계 `view` 1~8 등). 수치로 보내므로 무차원 핀이다.
fn numeric_choice(i: &Value) -> bool {
    matches!(i["kind"].as_str(), Some("chips" | "select"))
        && i["options"].as_array().is_some_and(|o| !o.is_empty() && o.iter().all(|x| x["value"].is_number()))
}

/// 도구 명세(tool.json)의 숫자 입력 핀 → 단위 글. 단위 칸이 없는 숫자 입력은 무차원(빈 글)이다.
/// 선택지가 모두 수인 chips·select 도 무차원 핀이다(R0716 ②-C 수정). 글·그 밖 고르기 입력은 핀 표에 넣지 않는다(수치를 보내면 `unknown_pin`).
fn pin_units(spec: &Value) -> BTreeMap<String, String> {
    spec["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["kind"] == "number" || numeric_choice(i))
        .filter_map(|i| Some((i["key"].as_str()?.to_owned(), i["unit"].as_str().unwrap_or_default().to_owned())))
        .collect()
}

/// 화면용 한 도구: 제목·제조사·검증 상태와 입력 핀 이름표·기본값(`tool.json` 글자 그대로).
/// `input_keys`(manifest, 계산 계약의 키)를 알면 거기 든 키만 편집칸으로 낸다 — 볼나사 `advanced`·너트 `scene_kind` 같은 화면 전용 키는
/// 보내면 엔진이 `unknown_key` 로 거절한다. 모르는 옛 묶음은 `tool.json` 의 모든 입력을 그대로 낸다.
fn listing(name: &str, spec: &Value, input_keys: Option<&[String]>) -> Option<Value> {
    let inputs: Vec<Value> = spec["inputs"]
        .as_array()?
        .iter()
        .filter(|i| input_keys.is_none_or(|keys| i["key"].as_str().is_some_and(|k| keys.iter().any(|x| x == k))))
        .filter_map(|i| {
            let mut out = json!({ "key": i["key"].as_str()?, "kind": i["kind"], "label": i["label"], "unit": i["unit"], "value": i["value"] });
            // 선택지가 있는 입력은 화면이 콤보박스로 그린다(값·한국어 라벨). 없으면 키를 싣지 않아 옛 응답 모양 그대로.
            if let Some(opts) = i["options"].as_array().filter(|o| !o.is_empty()) {
                out["options"] = opts.iter().map(|o| json!({ "value": o["value"], "label": o["label"] })).collect();
            }
            // 장(章)마다 입력이 다른 도구(물리역학 책, tool.json 입력의 `chapters`)는 화면이 그 장의 칸만 그리도록 그대로 싣는다.
            if let Some(ch) = i["chapters"].as_array().filter(|c| !c.is_empty()) {
                out["chapters"] = json!(ch);
            }
            // 다른 입력의 값에 따라 보이는 칸(tool.json 입력의 `show_when`: {다른 입력 키: 값 또는 값 목록}) — 작업대(state.js inputVisible)가 가린다. 객체일 때만 싣는다.
            if let Some(sw) = i["show_when"].as_object().filter(|m| !m.is_empty()) {
                out["show_when"] = json!(sw);
            }
            // 칸 안내(문서 영역·판 카드 칸, app.js selPlaceholder·selTip): 설명(`desc`)·빈 칸 뜻(`empty_text`)·안내글(`placeholder`)은 비지 않은 글일 때,
            // 범위(`min`·`max`)는 수일 때만 싣는다 — 없으면 키가 없어 옛 응답 모양 그대로.
            for key in ["desc", "empty_text", "placeholder"] {
                if let Some(t) = i[key].as_str().filter(|t| !t.trim().is_empty()) {
                    out[key] = json!(t);
                }
            }
            for key in ["min", "max"] {
                if i[key].is_number() {
                    out[key] = i[key].clone();
                }
            }
            // 반복 칸 표(`table`: {id, title?, row, col}) — 같은 id 의 입력을 화면이 행×열 격자로 묶는다. id·row·col 이 모두 비지 않은 글일 때만 싣는다.
            let tbl = &i["table"];
            if ["id", "row", "col"].iter().all(|k| tbl[*k].as_str().is_some_and(|t| !t.trim().is_empty())) {
                let mut t = json!({ "id": tbl["id"], "row": tbl["row"], "col": tbl["col"] });
                if let Some(title) = tbl["title"].as_str().filter(|t| !t.trim().is_empty()) {
                    t["title"] = json!(title);
                }
                out["table"] = t;
            }
            Some(out)
        })
        .collect();
    let mut out = json!({ "id": name, "title": spec["title"], "maker": spec["maker"], "status": spec["status"], "inputs": inputs });
    // 후보 사용률 그래프를 그리는 도구(tool.json `cand_graph.y.field == "graph"` — 셀렉터 화면이 같은 선언으로 그래프를 그린다). 아니면 키를 싣지 않는다.
    if spec["cand_graph"]["y"]["field"] == "graph" {
        out["cand_graph"] = json!(true);
    }
    // 넓은 작업대 절(`kind`·`family`·`facets`·`groups`·`checks`…, 설계안 3.2)은 글자 그대로 싣는다. 없으면 키가 없어 옛 응답 모양 그대로.
    if spec["workbench"].is_object() {
        out["workbench"] = spec["workbench"].clone();
    }
    // 일부 조건만 넣은 후보 목록(`partial`)을 받는 도구. 화면이 읽는 참/거짓 표지뿐이다(없으면 키도 없다).
    if spec["partial"].is_object() {
        out["partial"] = json!(true);
    }
    if spec["scene"].is_object() {
        out["scene"] = spec["scene"].clone();
        out["scene_inputs"] = scene_inputs(spec);
    }
    Some(out)
}

/// 3D 도식이 읽는 입력(거르기 전 `tool.json` 의 전부 중): 장면 키에 값을 넣는 입력(`bind: "scene"`)과 장면 고르기가 보는 입력
/// (`scene.by_input` 배열의 키·`by_input.key`·`path_by` 의 키). 모듈 `selector3d.js` 의 `tool.inputs` 가 된다.
fn scene_inputs(spec: &Value) -> Value {
    let scene = &spec["scene"];
    let mut picked: Vec<&str> = scene["path_by"].as_object().into_iter().flat_map(|m| m.keys().map(String::as_str)).collect();
    match &scene["by_input"] {
        Value::Array(keys) => picked.extend(keys.iter().filter_map(Value::as_str)),
        Value::Object(by) => picked.extend(by.get("key").and_then(Value::as_str)),
        _ => {}
    }
    let list: Vec<Value> = spec["inputs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|i| i["bind"] == "scene" || i["key"].as_str().is_some_and(|k| picked.contains(&k)))
        .filter_map(|i| {
            let options: Vec<Value> = i["options"].as_array().into_iter().flatten().map(|o| json!({ "value": o["value"], "scene": o["scene"] })).collect();
            Some(json!({
                "key": i["key"].as_str()?, "kind": i["kind"], "bind": i["bind"], "options": options,
                "min": i["min"], "max": i["max"], "preserve_scene_limits": i["preserve_scene_limits"],
            }))
        })
        .collect();
    Value::Array(list)
}

/// 엔진 폴더의 JSON 파일(없거나 깨졌으면 null).
pub fn read_json(path: &Path) -> Value {
    fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null)
}

/// 엔진 manifest `pack_of`(도구 → 팩 이름). 옛 전체 엔진에는 없어 빈 표.
#[cfg(feature = "py-oracle")]
pub fn engine_pack_of(manifest_json: &Value) -> BTreeMap<String, String> {
    manifest_json["pack_of"].as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect()
}

/// 도구를 낸 쪽 하나(엔진 또는 팩): 도구 이름·카탈로그 지문·도구 명세 폴더·입력 계약(`input_keys`).
struct Source {
    tools: Vec<String>,
    catalogs: BTreeMap<String, String>,
    root: PathBuf,
    input_keys: Value,
    /// 팩이면 핀에 쓰는 판 `<version>#<serial>`.
    pack_version: Option<String>,
    /// 명세 폴더를 못 읽으면 전체가 실패하는 쪽(옛 엔진 폴더). 팩은 계산만 되고 목록에 안 나온다.
    required: bool,
    /// 팩이면 서명된 `files` 표 — `tool.json` 을 폴더에서 나열하지 않고 이 표 위에서, 읽을 때마다 크기·sha256 을 대조해 읽는다.
    listed: Option<Listed>,
    /// 팩 이름(오류 글용).
    pack_name: String,
}

impl Source {
    /// 정상 팩 하나. 깨진 팩의 도구는 '없음'이라 영역이 지원 안 함으로 남는다(호출자가 정상 팩만 준다).
    fn of_pack(p: &LoadedPack) -> Option<Source> {
        let meta = p.meta.as_ref()?;
        Some(Source {
            tools: meta.tools.clone(),
            catalogs: meta.catalogs.clone(),
            root: p.dir.join("data").join("tools"),
            input_keys: meta.input_keys.clone(),
            // serial 까지 핀: 코드만 바뀐 재발행도 낡음. 옛 문서의 `<version>` 꼴 핀은 낡음으로 보고 다시 계산된다(데이터는 그대로).
            pack_version: Some(format!("{}#{}", meta.version, meta.serial)),
            required: false,
            listed: Some(Listed::new(p.dir.clone(), &meta.files)),
            pack_name: meta.name.clone(),
        })
    }

    /// 도구 명세들(`tool.json` 의 JSON). 팩은 서명된 목록 위에서 읽고 대조가 어긋나면 `Err(이유)`, 엔진 폴더는 폴더를 나열한다(못 읽는 파일은 건너뜀, 폴더가 없으면 `required` 일 때만 `Err`).
    fn tool_specs(&self) -> Result<Vec<Value>, String> {
        if let Some(listed) = &self.listed {
            let paths: Vec<String> = listed.paths().filter(|p| p.strip_prefix("data/tools/").and_then(|r| r.split_once('/')).is_some_and(|(folder, file)| !folder.is_empty() && file == "tool.json")).map(str::to_owned).collect();
            let mut specs = Vec::new();
            for rel in paths {
                let bytes = listed.read(&rel, MAX_TOOL_JSON_BYTES).map_err(|e| format!("{}: {e}", self.pack_name))?;
                if let Ok(spec) = serde_json::from_slice::<Value>(&bytes) {
                    specs.push(spec);
                }
            }
            return Ok(specs);
        }
        match fs::read_dir(&self.root) {
            Ok(entries) => Ok(entries.flatten().filter_map(|e| fs::read_to_string(e.path().join("tool.json")).ok()).filter_map(|t| serde_json::from_str::<Value>(&t).ok()).collect()),
            Err(e) if self.required => Err(format!("{}: {e}", self.root.display())),
            Err(_) => Ok(Vec::new()), // 도구 명세 폴더가 없는 팩은 계산만 되고 목록에는 안 나온다
        }
    }
}

/// 도구를 낸 쪽들에서 도구 정보·핀 단위·화면 목록을 모은다. `pack_of` 는 호출자가 채운 표(도구 → 든 팩 이름)를 그대로 싣는다.
fn load_sources(sources: Vec<Source>, version: String, pack_of: BTreeMap<String, String>) -> Result<Bundle, String> {
    let (mut tools, mut list, mut tool_versions, mut damaged) = (BTreeMap::new(), Vec::new(), BTreeMap::new(), BTreeMap::new());
    let mut workbench = BTreeSet::new();
    for source in sources {
        let contract = |name: &str| -> Option<Vec<String>> {
            source.input_keys[name].as_array().map(|a| a.iter().filter_map(|k| k.as_str().map(str::to_owned)).collect())
        };
        // 읽는 시점 대조가 어긋난 팩의 도구는 목록에도 계산에도 안 낸다(안 믿는 글로 핀 표·편집칸을 만들지 않는다).
        let specs = match source.tool_specs() {
            Ok(specs) => specs,
            Err(why) if source.listed.is_some() => {
                damaged.extend(source.tools.iter().map(|t| (t.clone(), why.clone())));
                continue;
            }
            Err(why) => return Err(why),
        };
        // 엔진이 부르는 이름은 tool.json 의 web_id(없으면 id) — 폴더 이름과 다를 수 있다.
        let mut pins: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
        let mut listings: BTreeMap<String, Value> = BTreeMap::new();
        for spec in &specs {
            if let Some(name) = spec["web_id"].as_str().or_else(|| spec["id"].as_str()) {
                pins.insert(name.to_owned(), pin_units(spec));
                if let Some(l) = listing(name, spec, contract(name).as_deref()) {
                    listings.insert(name.to_owned(), l);
                }
            }
        }
        for name in &source.tools {
            let info = ToolInfo {
                pins: pins.remove(name).unwrap_or_default(),
                catalog_sha256: source.catalogs.get(name).cloned(),
                input_keys: contract(name).map(|v| v.into_iter().collect()),
            };
            tools.insert(name.clone(), info);
            if let Some(version) = &source.pack_version {
                tool_versions.insert(name.clone(), version.clone());
            }
            if let Some(l) = listings.remove(name) {
                if l.get("workbench").is_some() {
                    workbench.insert(name.clone());
                }
                if name != MYSEL_TOOL {
                    list.push(l);
                }
            }
        }
    }
    Ok(Bundle { version, tools, pack_of, unreadable: Vec::new(), tool_versions, list, workbench, damaged })
}

#[cfg(feature = "py-oracle")]
fn load(dir: &Path, packs: Option<&PackStore>) -> Result<Bundle, String> {
    let manifest = Manifest::load(&dir.join("manifest.json")).map_err(|e| e.to_string())?;
    let manifest_json = read_json(&dir.join("manifest.json"));
    // 도구 입력 계약의 키(묶을 때 도구 모듈 WEB_KEYS 에서 뽑아 manifest `input_keys` 에 적음). 옛 묶음에는 없고, 그러면 selection 키를 보내지 않고 편집칸도 거르지 않는다.
    let mut sources = vec![Source {
        tools: manifest.tools.iter().cloned().collect(),
        catalogs: manifest.catalogs.clone(),
        root: dir.join("data").join("tools"),
        input_keys: manifest_json["input_keys"].clone(),
        pack_version: None,
        required: true,
        listed: None,
        pack_name: String::new(),
    }];
    // 정상 팩만(서명·files 를 다시 대조한 결과). 깨진 팩의 도구는 '없음'이라 영역이 지원 안 함으로 남는다.
    let mut scanned: Vec<LoadedPack> = packs.map(|s| s.scan(&manifest)).into_iter().flatten().collect();
    let unreadable = unreadable_names(&scanned);
    scanned.retain(LoadedPack::is_ok);
    sources.extend(scanned.iter().filter_map(Source::of_pack));
    let mut pack_of = engine_pack_of(&manifest_json);
    pack_of.extend(pack_names(&scanned));
    let bundle = load_sources(sources, manifest.tag.unwrap_or(manifest.commit), pack_of)?;
    Ok(Bundle { unreadable, ..bundle })
}

/// 도구 id → 든 팩 이름(`pack.json` 을 읽은 팩 전부 — 상태가 정상이 아니어도 "어느 팩이 필요한지"는 안다).
pub fn pack_names(packs: &[LoadedPack]) -> BTreeMap<String, String> {
    // 대신당한 옛 팩(`Replaced`)은 뺀다 — 같은 도구를 새 팩이 맡는다(R0716 ①-B).
    packs.iter().filter(|p| !matches!(p.state, PackState::Replaced(_))).filter_map(|p| p.meta.as_ref()).flat_map(|m| m.tools.iter().map(|t| (t.clone(), m.name.clone()))).collect()
}

/// `pack.json` 을 읽지 못해 어떤 도구가 들었는지 모르는 팩의 폴더 이름.
fn unreadable_names(packs: &[LoadedPack]) -> Vec<String> {
    packs.iter().filter(|p| p.meta.is_none()).map(|p| p.name.clone()).collect()
}

/// 묶음기(`scripts/bundle_selector.py`)가 만든 도구 id → 팩 이름 표(M8-S9b). 팩을 안 가져온 도구가 어느 팩에 든 도구인지 알리는 안내용이다 —
/// 도구 id 와 팩 이름만 든다(카탈로그 값 없음). 지금 내놓는 팩만 적는다(걷은 옛 도구는 pad-core `data/retired_tools.json`) — 묶음기가 이 표와 묶음이 어긋나면 멈춘다(R0768).
const KNOWN_TOOL_PACKS: &str = include_str!("../data/tool_packs.json");

/// 안에 든 안내 표. 읽을 수 없는 표는 빈 표(안내가 없어질 뿐 계산은 그대로 — 모양은 시험이 지킨다).
pub fn known_tool_packs() -> &'static BTreeMap<String, String> {
    static TABLE: std::sync::OnceLock<BTreeMap<String, String>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| serde_json::from_str(KNOWN_TOOL_PACKS).unwrap_or_default())
}

/// 도구 id → 팩 이름, 화면·문서 경고의 안내용: 설치된 팩(`pack.json` 을 읽은 것)의 정보가 먼저고, 그 팩들이 모르는 도구만 안내 표로 채운다.
/// 읽은 팩과 같은 이름의 표 줄은 버린다 — 그 팩이 들어 있는데도 모르는 도구는 표가 아니라 팩이 맞다(다른 판에서 옮겨 간 도구). 표가 모르는 도구는 여기에 없다.
pub fn pack_names_with_known(packs: &[LoadedPack]) -> BTreeMap<String, String> {
    let installed = pack_names(packs);
    let read: Vec<&str> = packs.iter().filter_map(|p| p.meta.as_ref()).map(|m| m.name.as_str()).collect();
    let mut out: BTreeMap<String, String> = known_tool_packs().iter().filter(|(_, pack)| !read.contains(&pack.as_str())).map(|(t, p)| (t.clone(), p.clone())).collect();
    out.extend(installed);
    out
}

/// 엔진 없는 도구 목록(M8-S8): 설치된 정상 팩의 도구·핀 단위·입력 계약·화면 목록. 계산은 하지 않는다 — `wasm::WasmRouted` 가 팩의 wasm 으로 하고,
/// 팩이 맡지 않는 도구는 여기서 '없음' 오류가 된다. 판(`version`)은 호스트 상수이고 팩 도구의 판은 `<판>#<일련>` 이다.
pub struct PackCatalog {
    bundle: Bundle,
}

impl PackCatalog {
    /// 도구·핀·목록은 `packs` 중 정상(`is_ok`)인 것만 읽는다. `pack_of` 는 `pack.json` 을 읽은 팩 전부(맞지 않거나 깨진 팩이 든 도구도 "그 팩이 필요하다"고 안내하려고)에 안내 표(`pack_names_with_known`)를 더한 것.
    pub fn from_packs(packs: &[LoadedPack]) -> Self {
        let sources = packs.iter().filter(|p| p.is_ok()).filter_map(Source::of_pack).collect();
        // 필수 쪽이 없어(`required` 아님) 실패하지 않는다.
        let bundle = load_sources(sources, crate::engine::WASM_HOST_VERSION.to_owned(), pack_names_with_known(packs))
            .unwrap_or_else(|_| Bundle { version: crate::engine::WASM_HOST_VERSION.to_owned(), tools: BTreeMap::new(), pack_of: BTreeMap::new(), tool_versions: BTreeMap::new(), list: Vec::new(), workbench: BTreeSet::new(), damaged: BTreeMap::new(), unreadable: Vec::new() });
        Self { bundle: Bundle { unreadable: unreadable_names(packs), ..bundle } }
    }

    fn missing(&self, tool_id: &str) -> String {
        if let Some(why) = self.bundle.damaged.get(tool_id) {
            return format!("도구 '{tool_id}' 를 쓸 수 없습니다 — 팩 파일이 서명된 목록과 다릅니다({why}). 팩을 다시 가져오세요");
        }
        pad_core::missing_tool_text(self, tool_id, true)
    }
}

impl SelectorEngine for PackCatalog {
    fn version(&self) -> String {
        self.bundle.version.clone()
    }

    fn tool_version(&self, tool_id: &str) -> String {
        self.bundle.tool_versions.get(tool_id).cloned().unwrap_or_else(|| self.bundle.version.clone())
    }

    fn pack_of(&self, tool_id: &str) -> Option<String> {
        self.bundle.pack_of.get(tool_id).cloned()
    }

    fn unreadable_packs(&self) -> Vec<String> {
        self.bundle.unreadable.clone()
    }

    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        self.bundle.tools.get(tool_id).cloned()
    }

    fn tool_list(&self) -> Vec<Value> {
        self.bundle.list.clone()
    }

    fn has_workbench(&self, tool_id: &str) -> bool {
        self.bundle.workbench.contains(tool_id)
    }

    fn calc(&self, tool_id: &str, _input: &str) -> Result<String, String> {
        Err(self.missing(tool_id))
    }

    fn candidates(&self, tool_id: &str, _input: &str) -> Result<String, String> {
        Err(self.missing(tool_id))
    }
}

#[cfg(feature = "py-oracle")]
impl SelectorEngine for BoundSelector {
    fn version(&self) -> String {
        self.bundle().map(|b| b.version.clone()).unwrap_or_default()
    }

    fn tool_version(&self, tool_id: &str) -> String {
        let bundle = self.bundle();
        bundle.and_then(|b| b.tool_versions.get(tool_id).cloned()).or_else(|| bundle.map(|b| b.version.clone())).unwrap_or_default()
    }

    fn pack_of(&self, tool_id: &str) -> Option<String> {
        self.bundle()?.pack_of.get(tool_id).cloned()
    }

    fn unreadable_packs(&self) -> Vec<String> {
        self.bundle().map(|b| b.unreadable.clone()).unwrap_or_default()
    }

    fn tool(&self, tool_id: &str) -> Option<ToolInfo> {
        self.bundle()?.tools.get(tool_id).cloned()
    }

    fn tool_list(&self) -> Vec<Value> {
        self.bundle().map(|b| b.list.clone()).unwrap_or_default()
    }

    fn has_workbench(&self, tool_id: &str) -> bool {
        self.bundle().is_some_and(|b| b.workbench.contains(tool_id))
    }

    fn calc(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.send(tool_id, tool_id, input)
    }

    fn candidates(&self, tool_id: &str, input: &str) -> Result<String, String> {
        self.send(&format!("{tool_id}:candidates"), tool_id, input)
    }
}

#[cfg(feature = "py-oracle")]
impl BoundSelector {
    /// 보조에 한 번 보낸다. `wire` 는 보조가 부르는 이름(`<도구>` 또는 `<도구>:candidates`), `tool_id` 는 사람에게 보이는 도구 이름.
    fn send(&self, wire: &str, tool_id: &str, input: &str) -> Result<String, String> {
        let input: Value = serde_json::from_str(input).map_err(|e| e.to_string())?;
        // shortcut: 취소 신호를 문서 평가에 잇지 않았다(design-plan 3.5 취소 — 후속, 화면 설계와 함께).
        match self.selector.calc(wire, input, CALC_TIMEOUT, &Cancellation::default()) {
            Ok(Outcome::Result { json, .. }) => Ok(json),
            Ok(Outcome::Unsupported) => Err(format!("도구 '{tool_id}' 가 없습니다 — 그 도구의 팩을 가져오세요")),
            Err(e) => Err(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec() -> Value {
        json!({"title": "볼스크류", "inputs": [
            {"key": "mass_kg", "kind": "number", "label": "반송 질량", "unit": "kg", "value": 100.0},
            {"key": "advanced", "kind": "choice", "label": "고급 보기", "value": false}]})
    }

    fn keys_of(l: &Value) -> Vec<&str> {
        l["inputs"].as_array().into_iter().flatten().filter_map(|i| i["key"].as_str()).collect()
    }

    /// 내 선정기는 화면이 따로 있다 — 팩이 `tool.json` 을 실어도 도구 목록에는 안 나오고 계산할 도구로는 있다.
    #[test]
    fn regression_mysel_is_a_tool_but_not_in_the_tool_list() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("pad-sel-mysel-list-{}", std::process::id()));
        for id in [MYSEL_TOOL, "other"] {
            fs::create_dir_all(root.join(id))?;
            fs::write(root.join(id).join("tool.json"), json!({"id": id, "title": id, "inputs": []}).to_string())?;
        }
        let source = Source {
            tools: vec![MYSEL_TOOL.into(), "other".into()],
            catalogs: BTreeMap::new(),
            root: root.clone(),
            input_keys: Value::Null,
            pack_version: None,
            required: true,
            listed: None,
            pack_name: "MYSEL".into(),
        };
        let bundle = load_sources(vec![source], String::new(), BTreeMap::new())?;
        fs::remove_dir_all(&root)?;
        assert!(bundle.tools.contains_key(MYSEL_TOOL));
        assert_eq!(bundle.list.iter().map(|l| l["id"].clone()).collect::<Vec<_>>(), [json!("other")]);
        assert!(!crate::Manifest::wasm_host().tools.contains(MYSEL_TOOL), "호스트가 이름을 잡고 있으면 MYSEL 팩이 거절된다");
        Ok(())
    }

    #[test]
    fn listing_flags_tools_that_declare_a_candidate_graph() {
        let mut s = spec();
        assert!(listing("ballscrew", &s, None).is_some_and(|l| l.get("cand_graph").is_none()), "선언이 없으면 키도 없다");
        s["cand_graph"] = json!({"y": {"field": "graph", "limit": 1}, "views": []});
        assert_eq!(listing("ballscrew", &s, None).map(|l| l["cand_graph"].clone()), Some(json!(true)));
        s["cand_graph"] = json!({"y": {"field": "ratio"}});
        assert!(listing("ballscrew", &s, None).is_some_and(|l| l.get("cand_graph").is_none()), "그래프 y 가 graph 가 아니면 없음");
    }

    #[test]
    fn listing_carries_the_chapters_an_input_belongs_to() {
        let s = json!({"title": "책", "inputs": [
            {"key": "chapter", "kind": "chips", "options": [{"value": "a"}, {"value": "b"}]},
            {"key": "a_x", "kind": "number", "chapters": ["a"]},
            {"key": "b_x", "kind": "number", "chapters": ["b"]},
            {"key": "any", "kind": "number", "chapters": []}]});
        let l = listing("physbook", &s, None).unwrap_or_default();
        let ch: Vec<Value> = l["inputs"].as_array().into_iter().flatten().map(|i| i.get("chapters").cloned().unwrap_or(Value::Null)).collect();
        assert_eq!(ch, [Value::Null, json!(["a"]), json!(["b"]), Value::Null], "장이 없거나 빈 입력은 키가 없다");
    }

    #[test]
    fn listing_carries_show_when_only_when_it_is_a_nonempty_object() {
        let s = json!({"title": "계산", "inputs": [
            {"key": "solve", "kind": "segmented", "options": [{"value": "a"}, {"value": "b"}]},
            {"key": "x", "kind": "number", "show_when": {"solve": ["a", "b"], "mode": "direct"}},
            {"key": "y", "kind": "number", "show_when": {}},
            {"key": "z", "kind": "number", "show_when": "solve"},
            {"key": "w", "kind": "number"}]});
        let l = listing("cyl_x", &s, None).unwrap_or_default();
        let sw: Vec<Value> = l["inputs"].as_array().into_iter().flatten().map(|i| i.get("show_when").cloned().unwrap_or(Value::Null)).collect();
        assert_eq!(sw, [Value::Null, json!({"solve": ["a", "b"], "mode": "direct"}), Value::Null, Value::Null, Value::Null], "객체가 아니거나 빈 조건은 키가 없다");
    }

    #[test]
    fn listing_carries_field_hints_and_table_only_when_well_formed() {
        let s = json!({"title": "계산", "inputs": [
            {"key": "a", "kind": "number", "desc": "설명", "empty_text": "자동(표 5 구간 상한)", "placeholder": "예 20", "min": 1.0, "max": 1.5,
             "table": {"id": "ph", "title": "하중 단계", "row": "단계 1", "col": "질량 A"}},
            {"key": "b", "kind": "number", "desc": " ", "empty_text": null, "min": null, "max": "9", "table": {"id": "ph", "row": "단계 1"}},
            {"key": "c", "kind": "number", "table": {"id": "ph", "row": "단계 2", "col": "질량 A", "title": ""}}]});
        let l = listing("x", &s, None).unwrap_or_default();
        let by = |k: &str| l["inputs"].as_array().into_iter().flatten().find(|i| i["key"] == k).cloned().unwrap_or_default();
        let a = by("a");
        assert_eq!((a["desc"].clone(), a["empty_text"].clone(), a["placeholder"].clone()), (json!("설명"), json!("자동(표 5 구간 상한)"), json!("예 20")));
        assert_eq!((a["min"].clone(), a["max"].clone()), (json!(1.0), json!(1.5)));
        assert_eq!(a["table"], json!({"id": "ph", "title": "하중 단계", "row": "단계 1", "col": "질량 A"}));
        let b = by("b");
        for k in ["desc", "empty_text", "placeholder", "min", "max", "table"] {
            assert!(b.get(k).is_none(), "빈 글·null·수 아닌 범위·열 없는 표는 키가 없다: {k}");
        }
        assert_eq!(by("c")["table"], json!({"id": "ph", "row": "단계 2", "col": "질량 A"}), "빈 제목은 뺀다");
    }

    #[test]
    fn pins_include_number_and_all_numeric_choice_inputs_only() {
        let s = json!({"inputs": [
            {"key": "F_N", "kind": "number", "unit": "N"},
            {"key": "n", "kind": "number"},
            {"key": "view", "kind": "chips", "options": [{"value": 1}, {"value": 8}]},
            {"key": "pick", "kind": "select", "options": [{"value": 2.5}]},
            {"key": "contact", "kind": "chips", "options": [{"value": "pt"}, {"value": 2}]},
            {"key": "mode", "kind": "choice", "options": [{"value": 1}]},
            {"key": "empty", "kind": "chips", "options": []},
            {"key": "title", "kind": "text"}]});
        let u = pin_units(&s);
        assert_eq!(u.keys().map(String::as_str).collect::<Vec<_>>(), ["F_N", "n", "pick", "view"], "수치 선택지만 더해진다");
        assert_eq!((u["F_N"].as_str(), u["view"].as_str(), u["n"].as_str()), ("N", "", ""));
    }

    #[test]
    fn edge_listing_offers_only_keys_of_the_calc_contract() {
        let contract = ["mass_kg".to_owned()];
        assert_eq!(keys_of(&listing("ballscrew", &spec(), Some(&contract)).unwrap_or_default()), ["mass_kg"], "화면 전용 키 advanced 는 편집칸이 아니다");
    }


    fn scene_spec() -> Value {
        json!({"title": "너트", "scene": {"path": "scene/a.json", "by_input": ["kind"], "path_by": {"series": {"S": "scene/s.json"}}}, "inputs": [
            {"key": "L", "kind": "number", "bind": "scene", "min": 1.0, "max": 9.0, "preserve_scene_limits": true},
            {"key": "kind", "kind": "choice", "options": [{"value": "a", "label": "에이", "scene": "scene/a.json"}, {"value": "b", "scene": "scene/b.json"}]},
            {"key": "series", "kind": "choice"},
            {"key": "load", "kind": "number", "unit": "N", "value": 1.0}]})
    }


    #[test]
    fn golden_listing_carries_scene_and_only_the_inputs_the_scene_reads() {
        let l = listing("nut", &scene_spec(), None).unwrap_or_default();
        assert_eq!(l["scene"]["path"], "scene/a.json");
        let keys: Vec<&str> = l["scene_inputs"].as_array().into_iter().flatten().filter_map(|i| i["key"].as_str()).collect();
        assert_eq!(keys, ["L", "kind", "series"], "bind=scene·by_input·path_by 의 키만(load 는 장면과 무관)");
        let kind = &l["scene_inputs"][1];
        assert_eq!(kind["options"], json!([{"value": "a", "scene": "scene/a.json"}, {"value": "b", "scene": "scene/b.json"}]));
        let (len, bind) = (&l["scene_inputs"][0], &l["scene_inputs"][0]["bind"]);
        assert_eq!((len["min"].as_f64(), len["max"].as_f64(), len["preserve_scene_limits"].as_bool(), bind.as_str()), (Some(1.0), Some(9.0), Some(true), Some("scene")));
    }

    #[test]
    fn golden_listing_carries_option_labels_only_for_choice_inputs() {
        let l = listing("nut", &scene_spec(), None).unwrap_or_default();
        let by = |k: &str| l["inputs"].as_array().into_iter().flatten().find(|i| i["key"] == k).cloned().unwrap_or_default();
        assert_eq!(by("kind")["options"], json!([{"value": "a", "label": "에이"}, {"value": "b", "label": null}]));
        assert!(by("load").get("options").is_none() && by("series").get("options").is_none());
    }

    #[test]
    fn edge_listing_without_scene_has_neither_key() {
        let l = listing("ballscrew", &spec(), None).unwrap_or_default();
        assert!(l.get("scene").is_none() && l.get("scene_inputs").is_none(), "{l}");
    }

    #[test]
    fn edge_listing_without_contract_keeps_every_input() {
        assert_eq!(keys_of(&listing("ballscrew", &spec(), None).unwrap_or_default()), ["mass_kg", "advanced"], "input_keys 를 모르는 옛 묶음은 거르지 않는다");
    }

    // R0716 ②-B: 도구 명세의 `workbench` 절은 목록 항목에 글자 그대로 실리고, 없으면 키도 없다(옛 응답 모양 그대로).
    #[test]
    fn listing_carries_the_workbench_section_verbatim_and_only_when_declared() {
        assert!(listing("ballscrew", &spec(), None).is_some_and(|l| l.get("workbench").is_none()));
        let mut s = spec();
        s["workbench"] = json!({"kind": "table", "family": "ballscrew", "facets": [{"key": "stroke_mm", "unit": "mm"}], "groups": [], "checks": ["life"], "z": 1.50});
        assert_eq!(listing("ballscrew", &s, None).map(|l| l["workbench"].clone()), Some(s["workbench"].clone()));
        s["workbench"] = json!("글");
        assert!(listing("ballscrew", &s, None).is_some_and(|l| l.get("workbench").is_none()), "객체가 아니면 싣지 않는다");
    }

    // `partial` 선언(객체)이 있는 도구만 목록에 참 표지가 서고, 없거나 객체가 아니면 키가 없다(옛 응답 모양 그대로).
    #[test]
    fn listing_flags_partial_only_when_declared_as_object() {
        assert!(listing("lmguide", &spec(), None).is_some_and(|l| l.get("partial").is_none()));
        let mut s = spec();
        s["partial"] = json!({"sort": "margin_asc"});
        assert_eq!(listing("lmguide", &s, None).map(|l| l["partial"].clone()), Some(json!(true)));
        s["partial"] = json!("글");
        assert!(listing("lmguide", &s, None).is_some_and(|l| l.get("partial").is_none()), "객체가 아니면 싣지 않는다");
    }

    #[test]
    fn edge_catalog_without_packs_has_no_workbench_tool() {
        assert!(!PackCatalog::from_packs(&[]).has_workbench("ballscrew"));
    }
}
