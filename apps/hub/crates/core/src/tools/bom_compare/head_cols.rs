//! 품목표 머리글 이름 → 필드 키. 앱에는 일반 이름([`HEAD_COL_MAP`])만 있고, 회사 ERP 의 열 이름은 사용자 설정 폴더
//! `bomcheck\ERP열.json` 의 `{"열 이름": "필드 키", …}` 에서 읽는다. BOM 비교·BOM 검사가 표 하나를 읽을 때 한 번 만들어 쓴다.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{alias_norm, Aliases, HEAD_COL_MAP};
use crate::paths;

/// 파일에 적을 수 있는 필드 키
pub const FIELD_KEYS: [&str; 11] = ["seq", "pn", "name", "desc", "asset", "material", "qty", "qty_denominator", "unit", "maker", "remark"];

/// 머리글 이름표. `default()` 는 일반 이름만 글자 그대로 견준다.
#[derive(Debug, Clone, PartialEq)]
pub struct HeadCols {
    /// 글자 그대로의 이름 → 필드 키
    exact: HashMap<String, String>,
    /// 별칭을 받은 쪽(BOM 검사)이 NFKC·공백 제거·대문자로 견주는 이름 → 필드 키
    loose: Option<HashMap<String, String>>,
    /// 머리줄을 못 찾았다는 글 뒤에 붙일 안내
    pub(crate) hint: String,
    /// 열 이름 파일이 없을 때만 그 자리 — 알아보지 못한 열을 경고한다
    pub(super) missing: Option<PathBuf>,
}

impl Default for HeadCols {
    fn default() -> HeadCols {
        HeadCols::new(&[], None)
    }
}

impl HeadCols {
    /// 같은 이름이면 파일에 적은 것이 별칭·일반 이름을 이긴다.
    pub(super) fn new(erp: &[(String, String)], aliases: Aliases) -> HeadCols {
        let owned = |list: &[(&str, &str)]| list.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        let mut exact: HashMap<String, String> = owned(&HEAD_COL_MAP).into_iter().collect();
        exact.extend(erp.iter().cloned());
        let loose = aliases.map(|a| owned(&HEAD_COL_MAP).into_iter().chain(owned(a)).chain(erp.iter().cloned()).map(|(k, v)| (alias_norm(&k), v)).collect());
        HeadCols { exact, loose, hint: String::new(), missing: None }
    }

    /// 사용자 설정 폴더의 파일까지 읽는다. 파일이 없으면 일반 이름만, 있는데 틀리면 어느 파일의 무엇이 틀렸는지 담은 오류.
    pub fn load(aliases: Aliases) -> Result<HeadCols, String> {
        HeadCols::load_from(&erp_cols_path().map_err(|e| e.to_string())?, aliases)
    }

    pub fn load_from(path: &Path, aliases: Aliases) -> Result<HeadCols, String> {
        let fail = |e: String| format!("ERP 열 이름 파일을 읽지 못했습니다: {} — {e}", path.display());
        let (erp, missing) = match fs::read(path) {
            Ok(bytes) => (parse_erp_cols(&bytes).map_err(fail)?, None),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (vec![], Some(path.to_path_buf())),
            Err(e) => return Err(fail(e.to_string())),
        };
        let hint = format!(
            " 회사 ERP 의 열 이름이 다르면 {} 에 적으세요. 순서 열(seq)은 꼭 있어야 합니다(예: {{\"순서 열의 이름\": \"seq\", \"품번 열의 이름\": \"pn\", \"수량 열의 이름\": \"qty\", \"수량 분모 열의 이름\": \"qty_denominator\"}}).",
            path.display()
        );
        Ok(HeadCols { hint, missing, ..HeadCols::new(&erp, aliases) })
    }

    /// 머리글 칸 → 필드 키(별칭을 받았으면 느슨하게 견준다)
    pub(super) fn key(&self, cell: &str) -> Option<&String> {
        match &self.loose {
            Some(m) => m.get(&alias_norm(cell)),
            None => self.exact.get(cell),
        }
    }

    /// 글자 그대로 같은 머리글만
    pub(super) fn exact_key(&self, cell: &str) -> Option<&str> {
        self.exact.get(cell).map(String::as_str)
    }
}

/// `사용자 설정 폴더\bomcheck\ERP열.json`. 만들지 않는다.
pub fn erp_cols_path() -> io::Result<PathBuf> {
    Ok(paths::user_root()?.join("bomcheck").join("ERP열.json"))
}

fn parse_erp_cols(bytes: &[u8]) -> Result<Vec<(String, String)>, String> {
    let data: Value = serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes)).map_err(|e| format!("JSON 이 아닙니다({e})"))?;
    let map = data.as_object().ok_or("{\"열 이름\": \"필드 키\"} 모양이어야 합니다")?;
    map.iter()
        .map(|(name, key)| match key.as_str() {
            _ if name.trim().is_empty() => Err("빈 열 이름이 있습니다".to_string()),
            Some(k) if FIELD_KEYS.contains(&k) => Ok((name.trim().to_string(), k.to_string())),
            _ => Err(format!("'{name}' 의 필드 키 {key} 를 모릅니다(쓸 수 있는 키: {})", FIELD_KEYS.join(", "))),
        })
        .collect()
}
