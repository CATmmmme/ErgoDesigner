//! BOM 검사 규칙 파일 — 원본 `bomcheck/__init__.py`(`DEFAULT_RULES`·`rules_path`·`_read_rules`·`load_rules`·`prepare_rules_folder`).
//!
//! 앱 기본 규칙(`규칙.yaml`, 부품 종류 짝은 비어 있다)을 실행 파일에 넣고, 사용자 설정 폴더 `bomcheck\규칙.yaml` 에 적은
//! 최상위 칸만 덮어쓴다(종류는 말마다 덮고 목록은 통째로 바꿈) [사용자 2026-11-12 "고친 칸만 덮음"].
//!
//! 원본과 다른 점: YAML 읽기는 `serde_yaml_ng`(YAML 1.2)다. PyYAML(1.1)과 달리 `yes`·`no`·`on`·`off` 를 참거짓으로 읽지 않고 글자로
//! 읽는다 — 규칙 칸이 모두 글자라서 원본에서 오류이던 `[no]` 같은 글이 여기서는 글자 "no" 로 받아들여진다. 같은 키가 두 번 있으면 원본은
//! 뒤의 것을 쓰고 여기는 읽기 오류로 기본 규칙에 되돌린다.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_yaml_ng::Value;

use super::check::norm;
use crate::{migrate::split, paths};

/// 앱 기본 규칙 원문(`규칙.yaml`).
pub const DEFAULT_RULES_TEXT: &str = include_str!("규칙.yaml");

/// 검사 규칙. 원본 dict `{검사영역_레이어, 종류, 비교_안_하는_분류, 비교_안_하는_단위}` — `종류` 는 적은 순서가 짝짓기 순서다.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    #[serde(rename = "검사영역_레이어")]
    pub layer: String,
    #[serde(rename = "종류")]
    pub kinds: Vec<(String, Vec<String>)>,
    #[serde(rename = "비교_안_하는_분류")]
    pub skip_kinds: Vec<String>,
    #[serde(rename = "비교_안_하는_단위")]
    pub skip_units: Vec<String>,
    /// DrawBOM 자료를 복사해 온 자리인데 `기본규칙.yaml` 이 없다 — 검사가 경고한다
    #[serde(skip)]
    pub base_missing: bool,
}

impl Default for Rules {
    /// 원본 `rules.get("검사영역_레이어", "검사영역")` 의 바탕값 — 종류·건너뛰기 목록은 빔.
    fn default() -> Rules {
        Rules { layer: "검사영역".to_string(), kinds: vec![], skip_kinds: vec![], skip_units: vec![], base_missing: false }
    }
}

/// 규칙 파일에서 적힌 칸만(없는 칸은 None).
#[derive(Debug, Default, PartialEq)]
pub struct RawRules {
    pub layer: Option<String>,
    pub kinds: Option<Vec<(String, Vec<String>)>>,
    pub skip_kinds: Option<Vec<String>>,
    pub skip_units: Option<Vec<String>>,
}

fn strings(v: &Value) -> Option<Vec<String>> {
    v.as_sequence()?.iter().map(|x| x.as_str().map(str::to_string)).collect()
}

/// 규칙 글을 읽고 모양을 검사한다. 원본 `_read_rules`(오류는 `ValueError` 대응 `Err(문구)`).
pub fn parse_rules(text: &str) -> Result<RawRules, String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let data: Value = serde_yaml_ng::from_str(text).map_err(|e| e.to_string())?;
    let map = match &data {
        Value::Null if text.lines().all(|l| l.trim().is_empty() || l.trim_start().starts_with('#')) => return Ok(RawRules::default()),
        Value::Mapping(m) => m,
        _ => return Err("규칙은 항목과 값으로 적어야 합니다".to_string()),
    };
    let get = |k: &str| map.get(Value::String(k.to_string()));
    let mut out = RawRules::default();
    if let Some(v) = get("검사영역_레이어") {
        out.layer = Some(v.as_str().ok_or("검사영역_레이어는 글자여야 합니다")?.to_string());
    }
    if let Some(v) = get("종류") {
        let bad = "종류는 이름별 품명 목록이어야 합니다";
        let m = v.as_mapping().ok_or(bad)?;
        let mut kinds = Vec::new();
        for (k, names) in m {
            kinds.push((k.as_str().ok_or(bad)?.to_string(), strings(names).ok_or(bad)?));
        }
        out.kinds = Some(kinds);
    }
    for (key, slot) in [("비교_안_하는_분류", &mut out.skip_kinds), ("비교_안_하는_단위", &mut out.skip_units)] {
        if let Some(v) = get(key) {
            *slot = Some(strings(v).ok_or(format!("{key}는 글자 목록이어야 합니다"))?);
        }
    }
    Ok(out)
}

fn from_default(raw: RawRules) -> Rules {
    let d = Rules::default();
    Rules { layer: raw.layer.unwrap_or(d.layer), kinds: raw.kinds.unwrap_or_default(), skip_kinds: raw.skip_kinds.unwrap_or_default(), skip_units: raw.skip_units.unwrap_or_default(), ..d }
}

/// 사용자 규칙 파일 자리 `사용자 설정 폴더\bomcheck\규칙.yaml`. 만들지 않는다. 원본 `rules_path`.
pub fn rules_path() -> io::Result<PathBuf> {
    Ok(paths::user_root()?.join("bomcheck").join("규칙.yaml"))
}

/// 기본 규칙 위에 사용자 규칙을 얹는다. 원본 `load_rules` 의 앞쪽 — 파일 자리·기본 글을 인자로 받아 시험할 수 있게 갈랐다.
pub fn load_rules_from(default_text: &str, user_file: Option<&Path>) -> Result<(Rules, String), String> {
    let rules = from_default(parse_rules(default_text)?);
    let Some(path) = user_file.filter(|p| p.is_file()) else { return Ok((rules, String::new())) };
    let merged = (|| -> Result<Rules, String> {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let text = String::from_utf8(bytes).map_err(|e| e.to_string())?;
        let over = parse_rules(&text)?;
        let mut out = rules.clone();
        // 같은 말(띄어쓰기·대소문자 무시)은 사용자 값으로
        let user_kinds = over.kinds.unwrap_or_default();
        let mine: Vec<String> = user_kinds.iter().map(|(k, _)| norm(k)).collect();
        let mut kinds: Vec<(String, Vec<String>)> = out.kinds.iter().filter(|(k, _)| !mine.contains(&norm(k))).cloned().collect();
        for (k, v) in user_kinds {
            // dict `|` 연산 — 같은 이름이 이미 있으면 그 자리 값만 바뀐다
            match kinds.iter_mut().find(|(n, _)| *n == k) {
                Some(slot) => slot.1 = v,
                None => kinds.push((k, v)),
            }
        }
        out.kinds = kinds;
        if let Some(l) = over.layer {
            out.layer = l;
        }
        if let Some(v) = over.skip_kinds {
            out.skip_kinds = v;
        }
        if let Some(v) = over.skip_units {
            out.skip_units = v;
        }
        Ok(out)
    })();
    match merged {
        Ok(r) => Ok((r, String::new())),
        Err(e) => {
            Ok((rules, format!("규칙 파일을 읽지 못해 기본 규칙을 씁니다: {e}")))
        }
    }
}

/// 바탕이 되는 규칙 글 — `기본규칙.yaml` 이 있으면 그것, 없으면 앱 기본 규칙. 있는데 못 읽거나 모양이 틀리면 오류(짝 없이 검사하지 않는다).
fn base_rules_text(path: &Path) -> Result<String, String> {
    let read = match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(DEFAULT_RULES_TEXT.to_string()),
        r => r.map_err(|e| e.to_string()).and_then(|b| String::from_utf8(b).map_err(|e| e.to_string())),
    };
    read.and_then(|t| parse_rules(&t).map(|_| t)).map_err(|e| format!("기본 규칙 파일을 읽지 못했습니다: {} — {e}", path.display()))
}

/// 기본 규칙 + 사용자 규칙 파일. 두 번째 값은 사용자 파일을 못 읽어 기본 규칙만 썼다는 경고("" 이면 정상). 원본 `load_rules`.
pub fn load_rules() -> Result<(Rules, String), String> {
    load_rules_in(rules_path().map_err(|e| e.to_string())?.parent().unwrap_or(Path::new("")))
}

/// [`load_rules`] 인데 `bomcheck` 폴더를 받는다. DrawBOM 에서 복사해 온 표식은 그 위 폴더에서 본다.
pub fn load_rules_in(folder: &Path) -> Result<(Rules, String), String> {
    let base = folder.join("기본규칙.yaml");
    let (mut rules, warn) = load_rules_from(&base_rules_text(&base)?, Some(&folder.join("규칙.yaml")))?;
    rules.base_missing = !base.exists() && folder.with_file_name(split::MARKER_FILE).is_file();
    Ok((rules, warn))
}

const EXAMPLE: &str = "# 사용자 규칙: 적은 최상위 칸만 앱 기본 규칙에 덮어씁니다.\n\
# 종류는 말마다 덮고, 목록은 통째로 바꿉니다. 적용하려면 앞의 # 을 지우세요.\n\
# 검사영역_레이어: 검사영역\n\
# 종류:\n\
#   가볼트: [가나사볼트]\n\
# 비교_안_하는_분류: []\n\
# 비교_안_하는_단위: []\n";

/// 규칙 폴더를 만들고(없으면 주석만 든 예시 파일도) 그 폴더를 돌려준다. 원본 `prepare_rules_folder`.
pub fn prepare_rules_folder_at(path: &Path) -> io::Result<PathBuf> {
    let folder = path.parent().map(Path::to_path_buf).unwrap_or_default();
    fs::create_dir_all(&folder)?;
    if !path.exists() {
        // 주석만 든 예시 파일 — 덮는 칸이 없어 기본 규칙 그대로 [사용자 2026-11-12 "고친 칸만 덮음"]
        fs::write(path, EXAMPLE)?;
    }
    Ok(folder)
}

pub fn prepare_rules_folder() -> io::Result<PathBuf> {
    prepare_rules_folder_at(&rules_path()?)
}
