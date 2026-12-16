//! 셀렉터 도구의 3D 도식 장면 자료(`mdscene/1` JSON) 읽기(P2-L2). 장면 파일은 묶기(`scripts/bundle_selector.py`)가 도구의 주인(엔진 또는 팩) `data/scene/…` 에 싣는다.
//! 웹이 넘긴 `(도구, 장면 경로)` 중 그 도구의 tool.json 이 가리킨 경로(글 값 `^scene/.*\.json$`)만 읽는다 — 임의 경로·`..`·절대경로·다른 도구 경로는 거절.
//! 팩은 서명·files 를 다시 대조해 정상인 것만 쓰고, 읽은 파일은 files 행의 크기와 대조한다. 크기 상한 8 MiB.
//! 연결은 `lib.rs` 의 `pub mod scenes;`·`pad-plugin` 의 `selector_scene` 명령.
//! 계산 도구의 구조 그림(`data/tools/<도구>/figure.json`, R-toolfigs)도 같은 검사(`read_listed`)로 읽는다: `SceneReader::figure` → `pad-plugin` 의 `selector_figure` 명령.
//! 같은 방식으로 BOOK 팩의 기구 설명·출처도 읽는다(`SceneReader::mech_info` → `pad-plugin` 의 `selector_mech_info` 명령): 정상 팩의 files 행에 있는 `app/mdesign/tools/mechbook/content/*.json` 만.
use pad_sel::{Manifest, pack::{LoadedPack, PackStore}};
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

/// 장면 파일 크기 상한 `[AI 제안 — 지금 가장 큰 장면 0.2 MB 대]` — 이 앱이 돌려주는 글의 상한이다(팩 검사 `PackStore::scan` 의 지문 읽기는 별개).
pub const MAX_SCENE_BYTES: u64 = 8 * 1024 * 1024;

/// 계산 도구 구조 그림 `figure.json` 크기 상한 `[AI 제안 — 묶기가 svg 를 40 KB 로 막고(JSON 으로 감싸면 따옴표가 늘어 약 +30 %), 지금 가장 큰 파일 41262 바이트]` — 묶기(`scripts/bundle_selector.py` `MAX_FIGURE_JSON_BYTES`)가 같은 값으로 먼저 막으니 한쪽을 바꾸면 다른 쪽도 바꾼다.
pub const MAX_FIGURE_BYTES: u64 = 96 * 1024;

/// BOOK 팩 안 기구 설명 폴더(팩 루트 기준)와 상한 `[AI 제안 — 지금 12개·파일당 수 KB]` — 상한을 넘는 파일·개수는 건너뛴다.
pub const MECH_CONTENT_DIR: &str = "app/mdesign/tools/mechbook/content";
pub const MAX_MECH_FILE_BYTES: u64 = 64 * 1024;
pub const MAX_MECH_FILES: usize = 64;
/// 쪽 확인이 안 된 근거(`refs[].checked` 가 false)에 붙이는 표시 — 선정기 webapp/py/tools/mechbook.py 의 근거 항목 `note` 와 같은 말.
pub const UNCHECKED_MARK: &str = "쪽 확인 전";

/// tool.json 안 어디에 있든 `scene/….json` 꼴인 글 값 전부(셀렉터 tests/test_webapp_scene_refs.py 와 같은 규칙).
pub fn scene_refs(spec: &Value) -> BTreeSet<String> {
    fn walk(v: &Value, out: &mut BTreeSet<String>) {
        match v {
            Value::String(s) if s.starts_with("scene/") && s.ends_with(".json") => {
                out.insert(s.clone());
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            Value::Object(o) => o.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = BTreeSet::new();
    walk(spec, &mut out);
    out
}

/// `scene/` 아래 상대경로만: 절대경로·`..`·역슬래시·드라이브 표지·빈 칸·제어 문자를 거절한다.
pub fn safe_scene_path(p: &str) -> bool {
    p.starts_with("scene/")
        && p.ends_with(".json")
        && !p.contains(['\\', ':', '\0'])
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != ".." && !c.chars().any(char::is_control))
}

/// 도구를 낸 쪽(엔진 또는 정상 팩) 하나: 폴더와 files 행의 `data/…` 크기.
pub struct Home {
    pub root: PathBuf,
    pub sizes: BTreeMap<String, u64>,
}

/// 도구(`web_id`, 없으면 `id`)의 `data/tools/<폴더>/` 이름과 tool.json.
fn tool_entry(root: &Path, tool: &str) -> Option<(String, Value)> {
    for entry in fs::read_dir(root.join("data").join("tools")).ok()?.flatten() {
        let Some(spec) = fs::read_to_string(entry.path().join("tool.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
        if spec["web_id"].as_str().or_else(|| spec["id"].as_str()) == Some(tool) {
            return Some((entry.file_name().into_string().ok()?, spec));
        }
    }
    None
}

/// files 행에 있고(`rel` = 주인 폴더 기준 `data/…`) 크기가 같고 `dir`(주인 폴더 기준) 안에 실제로 있는 글 파일 하나를 읽는다. `what` 은 오류 글의 이름(장면·그림).
/// 링크·정션으로 `dir` 밖을 가리키면 거절한다: 실제 위치(canonicalize)를 확인하고 그 실제 경로를 읽는다. 장면(`read_in`)과 구조 그림(`figure_in`)이 같이 쓴다.
fn read_listed(home: &Home, rel: &str, dir: &str, cap: u64, what: &str) -> Result<String, String> {
    let want = *home.sizes.get(rel).ok_or_else(|| format!("{what} 파일이 묶음 목록에 없음: {rel}"))?;
    let real = |p: PathBuf| fs::canonicalize(&p).map_err(|e| format!("{what} 파일 {rel}: {e}"));
    let (owner, base, file) = (real(home.root.clone())?, real(home.root.join(dir))?, real(home.root.join(rel))?);
    if !base.starts_with(&owner) || !file.starts_with(&base) {
        return Err(format!("{what} 파일이 {dir}/ 밖을 가리킴(링크?): {rel}"));
    }
    let len = fs::metadata(&file).map_err(|e| format!("{what} 파일 {rel}: {e}"))?.len();
    if len > cap || want > cap {
        return Err(format!("{what} 파일이 너무 큼(상한 {cap} 바이트): {rel}"));
    }
    if len != want {
        return Err(format!("{what} 파일이 묶음 목록과 다름: {rel}"));
    }
    String::from_utf8(fs::read(&file).map_err(|e| format!("{what} 파일 {rel}: {e}"))?).map_err(|_| format!("{what} 파일이 글이 아님: {rel}"))
}

/// 도구의 주인 폴더에서 장면 하나를 읽는다. `Ok(None)` = 그 도구에 장면이 없음.
pub fn read_in(home: &Home, tool: &str, path: &str) -> Result<Option<String>, String> {
    if !safe_scene_path(path) {
        return Err(format!("장면 경로가 안전하지 않음: {path}"));
    }
    let Some((_, spec)) = tool_entry(&home.root, tool) else { return Ok(None) };
    let refs = scene_refs(&spec);
    if refs.is_empty() {
        return Ok(None);
    }
    if !refs.contains(path) {
        return Err(format!("도구 {tool} 의 장면 목록에 없는 경로: {path}"));
    }
    read_listed(home, &format!("data/{path}"), "data/scene", MAX_SCENE_BYTES, "장면").map(Some)
}

/// 도구의 주인 폴더에서 구조 그림(`data/tools/<도구 폴더>/figure.json`, 묶기가 싣는 정적 자료)을 읽는다. `Ok(None)` = 그 도구에 그림이 없음(파일도 files 행도 없다).
/// 파일만 있고 files 행이 없거나 행만 있고 파일이 없으면 묶음이 어긋난 것이라 오류다. 글의 모양(JSON)은 화면이 검사한다.
pub fn figure_in(home: &Home, tool: &str) -> Result<Option<String>, String> {
    let Some((folder, _)) = tool_entry(&home.root, tool) else { return Ok(None) };
    let rel = format!("data/tools/{folder}/figure.json");
    if !home.sizes.contains_key(&rel) && fs::symlink_metadata(home.root.join(&rel)).is_err() {
        return Ok(None);
    }
    read_listed(home, &rel, &format!("data/tools/{folder}"), MAX_FIGURE_BYTES, "그림").map(Some)
}

fn mech_id_ok(id: &str) -> bool {
    (1..=40).contains(&id.len()) && id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// 파일 하나 → `(기구 id, {summary, source})`. id 는 글 안 `id`, 없으면 파일 이름 `NN_<id>.json`. 읽을 글이 없으면 None.
fn mech_entry(file_name: &str, v: &Value) -> Option<(String, Value)> {
    let stem = file_name.strip_suffix(".json")?;
    let by_name = stem.split_once('_').filter(|(n, _)| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit())).map_or(stem, |(_, id)| id);
    let id = v["id"].as_str().unwrap_or(by_name);
    // 출처 한 줄: 책 이름·위치만(주소는 안 넣는다), 여러 건은 " / " 로 잇는다. 선정기 mechbook.py 의 `근거` 항목(`ref_N`)과 같은 틀이고,
    // `checked` 가 false 인 근거는 그 뒤에 선정기와 같은 표시를 붙인다(없거나 true 면 안 붙인다).
    let line = |r: &Value| {
        let l = ["book", "where"].iter().filter_map(|k| r[*k].as_str().map(str::trim).filter(|t| !t.is_empty())).collect::<Vec<_>>().join(" · ");
        if l.is_empty() || r["checked"].as_bool() != Some(false) { l } else { format!("{l} ({UNCHECKED_MARK})") }
    };
    let source = v["refs"].as_array().into_iter().flatten().map(line).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" / ");
    let summary = v["summary"].as_str().map_or("", str::trim);
    (mech_id_ok(id) && !(summary.is_empty() && source.is_empty())).then(|| (id.to_string(), json!({"summary": summary, "source": source})))
}

/// 팩 하나의 기구 설명을 `out`(기구 id → {summary, source})에 더한다. 이미 있는 id 는 건드리지 않는다.
/// 링크로 폴더 밖을 가리키거나, files 행 크기와 다르거나, 상한을 넘거나, 글·JSON 이 아닌 파일은 조용히 건너뛴다(앱을 막지 않는다).
pub fn mech_info_in(home: &Home, out: &mut Map<String, Value>) {
    let prefix = format!("{MECH_CONTENT_DIR}/");
    let (Ok(owner), Ok(dir)) = (fs::canonicalize(&home.root), fs::canonicalize(home.root.join(MECH_CONTENT_DIR))) else { return };
    if !dir.starts_with(&owner) {
        return;
    }
    let rows = home.sizes.iter().filter_map(|(p, &n)| p.strip_prefix(&prefix).filter(|f| f.ends_with(".json") && !f.contains('/')).map(|f| (f, n)));
    for (name, want) in rows.take(MAX_MECH_FILES) {
        let Ok(file) = fs::canonicalize(dir.join(name)) else { continue };
        if want > MAX_MECH_FILE_BYTES || file.parent() != Some(dir.as_path()) {
            continue;
        }
        let mut bytes = Vec::new();
        if !fs::File::open(&file).and_then(|f| f.take(MAX_MECH_FILE_BYTES + 1).read_to_end(&mut bytes)).is_ok_and(|n| n as u64 == want) {
            continue;
        }
        let Some((id, entry)) = serde_json::from_slice::<Value>(&bytes).ok().and_then(|v| mech_entry(name, &v)) else { continue };
        out.entry(id).or_insert(entry);
    }
}

/// 팩 폴더에서 장면을 읽는다(M8-S8 — 엔진 폴더 없음). 호출마다 팩을 다시 대조한다(장면은 계산서를 열 때가 아니라 도식을 펼칠 때만 읽는다).
pub struct SceneReader {
    packs: PackStore,
}

impl SceneReader {
    pub fn new(packs: PackStore) -> Self {
        Self { packs }
    }

    fn home(&self, tool: &str) -> Option<Home> {
        let pack = self.packs.scan(&Manifest::wasm_host()).into_iter().find(|p| p.is_ok() && p.meta.as_ref().is_some_and(|m| m.tools.iter().any(|t| t == tool)))?;
        let sizes = pack.meta?.files.iter().map(|r| (r.path.clone(), r.bytes)).collect();
        Some(Home { root: pack.dir, sizes })
    }

    /// 도구의 구조 그림 글(`{id,title,caption,svg}` JSON). `Ok(None)` = 도구가 없거나 팩이 정상이 아니거나 그림이 없는 도구, `Err` = 묶음이 어긋남·링크·상한.
    pub fn figure(&self, tool: &str) -> Result<Option<String>, String> {
        self.home(tool).map_or(Ok(None), |home| figure_in(&home, tool))
    }

    /// 정상 팩들의 기구 설명 `{기구 id: {summary, source}}`. 팩이 없으면 빈 객체(오류로 만들지 않는다).
    pub fn mech_info(&self) -> Value {
        let mut out = Map::new();
        for pack in self.packs.scan(&Manifest::wasm_host()).into_iter().filter(LoadedPack::is_ok) {
            let Some(meta) = pack.meta else { continue };
            let sizes = meta.files.iter().map(|r| (r.path.clone(), r.bytes)).collect();
            mech_info_in(&Home { root: pack.dir, sizes }, &mut out);
        }
        Value::Object(out)
    }

    /// `Ok(Some(글))` 읽음, `Ok(None)` 없음(도구가 없거나 팩이 정상이 아니거나 장면이 없는 도구), `Err` 거절·읽기 실패.
    pub fn read(&self, tool: &str, path: &str) -> Result<Option<String>, String> {
        if !safe_scene_path(path) {
            return Err(format!("장면 경로가 안전하지 않음: {path}"));
        }
        match self.home(tool) {
            Some(home) => read_in(&home, tool, path),
            None => Ok(None),
        }
    }
}
