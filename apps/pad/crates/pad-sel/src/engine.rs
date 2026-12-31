//! 엔진 목록(manifest) — 팩 설치·대조(`pack.rs`)가 호스트 목록으로 쓴다([`Manifest::wasm_host`]). 파이썬 보조의 init 대조(`check_init`)·묶음 파일 대조(`verify_files`)는 옛 엔진 묶음용이다.
use crate::Error;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::path::Path;

/// 팩 호스트(파이썬 엔진 없이 wasm 팩을 도는 패드)의 판 글자 — [`Manifest::wasm_host`] 의 `commit`·엔진 없는 도구 목록의 `version`.
pub const WASM_HOST_VERSION: &str = "wasm-host";

#[cfg(feature = "py-oracle")]
/// 엔진 코드 폴더(묶음 폴더 기준).
const APP_DIR: &str = "runtime/app";

/// `scripts/bundle_selector.py` 가 쓰는 manifest.json 에서 런타임이 대조하는 부분.
#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub commit: String,
    pub tag: Option<String>,
    pub tools: BTreeSet<String>,
    /// 도구 이름 → 카탈로그 지문(sha256 16진). 카탈로그 JSON 이 없는 도구는 키가 없다.
    pub catalogs: BTreeMap<String, String>,
    /// 묶음 폴더 안 모든 엔진 파일(runtime/ 전체 + data/)의 크기·sha256. 시작 전에 실제 파일과 대조한다.
    pub files: Vec<FileRow>,
    /// 원본 PDF 목록 파일(묶음 폴더 기준 경로)과 지문(줄끝 CRLF→LF 뒤 sha256 — 카탈로그 지문과 같은 규칙).
    pub pdf_manifest: FileFingerprint,
    /// 팩 규약 번호(`pack_api`, 팩 설계서 정한 것·note-0366). 키가 없는 옛 전체 엔진은 `None` — 팩을 받지 않는다.
    pub pack_api: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileRow {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FileFingerprint {
    pub path: String,
    pub sha256: String,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, Error> {
        let bad = |what: &str| Error::Manifest(format!("manifest {what}"));
        let v: Value = serde_json::from_str(text).map_err(|e| Error::Manifest(e.to_string()))?;
        let commit = v["selector"]["commit"]
            .as_str()
            .ok_or_else(|| bad("selector.commit 없음"))?
            .to_string();
        let tag = v["selector"]["tag"].as_str().map(str::to_string);
        let tools = strings(&v["tools"]).ok_or_else(|| bad("tools 가 문자열 배열이 아님"))?;
        let catalogs: BTreeMap<String, String> = v["catalogs"]
            .as_object()
            .and_then(|o| {
                o.iter()
                    .map(|(k, s)| Some((k.clone(), s.as_str()?.to_string())))
                    .collect()
            })
            .ok_or_else(|| bad("catalogs 가 문자열 객체가 아님"))?;
        let files = v["files"]
            .as_array()
            .and_then(|rows| {
                rows.iter()
                    .map(|r| {
                        Some(FileRow {
                            path: r["path"].as_str()?.to_string(),
                            bytes: r["bytes"].as_u64()?,
                            sha256: r["sha256"].as_str()?.to_string(),
                        })
                    })
                    .collect()
            })
            .ok_or_else(|| bad("files 가 {path, bytes, sha256} 배열이 아님"))?;
        let pdf_manifest = (|| {
            Some(FileFingerprint {
                path: v["pdf_manifest"]["path"].as_str()?.to_string(),
                sha256: v["pdf_manifest"]["sha256"].as_str()?.to_string(),
            })
        })()
        .ok_or_else(|| bad("pdf_manifest 에 path·sha256 없음"))?;
        let pack_api = match v.get("pack_api") {
            None | Some(Value::Null) => None,
            Some(n) => Some(n.as_u64().ok_or_else(|| bad("pack_api 가 정수가 아님"))?),
        };
        Ok(Self {
            commit,
            tag,
            tools,
            catalogs,
            files,
            pdf_manifest,
            pack_api,
        })
    }

    #[cfg(feature = "py-oracle")]
    /// 묶음 폴더의 실제 파일을 manifest 와 대조한다(누락·크기·내용·PDF 목록 지문). 어긋난 파일을 모두 이름으로 적어 `Mismatch` 로 낸다.
    /// 파일 전체를 읽으므로 비싸다 — 호출자는 엔진 폴더마다 한 번만 부른다.
    pub fn verify_files(&self, dir: &Path) -> Result<(), Error> {
        let mut diffs = verify_rows(dir, &self.files);
        let pdf = &self.pdf_manifest;
        match std::fs::read(dir.join(&pdf.path)) {
            Err(_) => diffs.push(format!("pdf_manifest: 없음 {}", pdf.path)),
            Ok(bytes) => {
                if sha256_hex(&lf(&bytes)) != pdf.sha256 {
                    diffs.push(format!("pdf_manifest: 지문 다름 {}", pdf.path));
                }
            }
        }
        // 업그레이드 설치가 옛 판 도구 .py 를 남기면 엔진 등록표(app/tools)가 폴더째 읽어 목록에 없는 도구를 낸다 — 코드 폴더의 여분을 미리 잡는다.
        // 범위는 runtime/app/ 만(runtime/ 의 파이썬 본체·data/ 는 보지 않음). __pycache__ 는 파이썬이 만드는 부산물이고 소스 없이는 읽히지 않아 뺀다.
        let mut present = Vec::new();
        match crate::pack::walk(&dir.join(APP_DIR), &format!("{APP_DIR}/"), &mut present) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {} // 폴더째 없으면 위 files 줄이 이미 "없음" 으로 적었다
            Err(e) => diffs.push(format!("files: {APP_DIR} 를 못 읽음 ({e})")),
            Ok(()) => {
                let listed: BTreeSet<&str> = self.files.iter().map(|r| r.path.as_str()).collect();
                diffs.extend(
                    present
                        .iter()
                        .filter(|f| !listed.contains(f.as_str()) && !f.contains("/__pycache__/"))
                        .map(|f| format!("files: 여분 {f}")),
                );
            }
        }
        if diffs.is_empty() {
            Ok(())
        } else {
            Err(Error::Mismatch(diffs))
        }
    }

    pub fn load(path: &Path) -> Result<Self, Error> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| Error::Manifest(format!("{}: {e}", path.display())))?;
        Self::parse(&text)
    }

    #[cfg(feature = "py-oracle")]
    /// 엔진 목록에 정상 팩의 도구·카탈로그 지문을 더한 목록(init 대조와 `supports` 용). 파일 목록은 엔진 것 그대로.
    pub fn with_packs(&self, packs: &[&crate::pack::PackMeta]) -> Self {
        let mut merged = self.clone();
        for p in packs {
            merged.tools.extend(p.tools.iter().cloned());
            merged.catalogs.extend(p.catalogs.clone());
        }
        merged
    }

    /// 이 팩 규약 번호를 받는가. wasm 호스트는 번호 하나가 아니라 받는 번호 목록([`crate::wasm_decl::HOST_PACK_APIS`])으로 견준다(R0768).
    pub fn accepts(&self, pack_api: u64) -> bool {
        self.pack_api == Some(pack_api) || (self.pack_api == Some(crate::wasm_decl::WASM_PACK_API) && crate::wasm_decl::HOST_PACK_APIS.contains(&pack_api))
    }

    /// wasm 호스트가 팩 설치·대조에 내놓는 목록(M8-S3): 파이썬 엔진 폴더가 없어 파일·카탈로그는 비고, 이름을 내줄 수 없는 도구(`nodeflow` — 호스트 내장)와
    /// 팩 규약 번호 [`crate::wasm_decl::WASM_PACK_API`] 만 가진다. 팩은 이 목록으로 `PackStore::scan` 한다.
    pub fn wasm_host() -> Self {
        Self {
            commit: WASM_HOST_VERSION.into(),
            tag: None,
            tools: ["nodeflow".to_owned()].into(),
            catalogs: BTreeMap::new(),
            files: Vec::new(),
            pdf_manifest: FileFingerprint { path: String::new(), sha256: String::new() },
            pack_api: Some(crate::wasm_decl::WASM_PACK_API),
        }
    }

    #[cfg(feature = "py-oracle")]
    /// 도구가 목록에 있는가. 후보 진입점 이름 `<도구>:candidates`(엔진 bridge.CANDIDATES)는 그 도구가 목록에 있으면 지원이다 —
    /// 진입점이 실제로 있는지는 엔진이 답한다(없으면 `ok:false`·`unknown_tool`).
    pub fn supports(&self, tool: &str) -> bool {
        self.tools.contains(tool.strip_suffix(":candidates").unwrap_or(tool))
    }

    #[cfg(feature = "py-oracle")]
    /// init 응답의 `tools`·`catalogs` 가 manifest 와 같은지 본다. 다르면 어느 키가 다른지 모두 적어 `Mismatch` 로 낸다.
    pub fn check_init(&self, ready: &Value) -> Result<(), Error> {
        let mut diffs = Vec::new();
        match strings(&ready["tools"]) {
            None => diffs.push("tools: init 응답에 문자열 배열이 없음".to_string()),
            Some(tools) => {
                for t in tools.difference(&self.tools) {
                    diffs.push(format!("tools: 엔진에만 있음 {t}"));
                }
                for t in self.tools.difference(&tools) {
                    diffs.push(format!("tools: manifest 에만 있음 {t}"));
                }
            }
        }
        match ready["catalogs"].as_object() {
            None => diffs.push("catalogs: init 응답에 객체가 없음".to_string()),
            Some(live) => {
                let names: BTreeSet<&String> = live.keys().chain(self.catalogs.keys()).collect();
                for name in names {
                    match (
                        live.get(name).and_then(Value::as_str),
                        self.catalogs.get(name),
                    ) {
                        (Some(a), Some(b)) if a == b => {}
                        (Some(a), Some(b)) => {
                            diffs.push(format!("catalogs[{name}]: 엔진 {a} ≠ manifest {b}"))
                        }
                        (Some(_), None) => diffs.push(format!("catalogs[{name}]: 엔진에만 있음")),
                        (None, Some(_)) => {
                            diffs.push(format!("catalogs[{name}]: manifest 에만 있음"))
                        }
                        (None, None) => {
                            diffs.push(format!("catalogs[{name}]: 지문이 문자열이 아님"))
                        }
                    }
                }
            }
        }
        if diffs.is_empty() {
            Ok(())
        } else {
            Err(Error::Mismatch(diffs))
        }
    }
}

/// `dir` 아래 `rows` 의 파일을 실제와 대조해 어긋난 것을 한 줄씩 돌려준다(엔진 manifest·팩 pack.json 이 같이 쓴다).
pub(crate) fn verify_rows(dir: &Path, rows: &[FileRow]) -> Vec<String> {
    let mut diffs = Vec::new();
    for row in rows {
        let rel = Path::new(&row.path);
        if rel.is_absolute() || rel.components().any(|c| c.as_os_str() == "..") {
            diffs.push(format!("files: 묶음 폴더 밖 경로 {}", row.path));
            continue;
        }
        let path = dir.join(rel);
        match std::fs::metadata(&path) {
            Err(_) => diffs.push(format!("files: 없음 {}", row.path)),
            Ok(m) if m.len() != row.bytes => diffs.push(format!(
                "files: 크기 다름 {} ({} ≠ manifest {})",
                row.path,
                m.len(),
                row.bytes
            )),
            Ok(_) => match sha256_file(&path) {
                Ok(sha) if sha == row.sha256 => {}
                Ok(_) => diffs.push(format!("files: 내용 다름 {}", row.path)),
                Err(e) => diffs.push(format!("files: 못 읽음 {} ({e})", row.path)),
            },
        }
    }
    diffs
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    std::io::copy(&mut File::open(path)?, &mut hasher)?;
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(feature = "py-oracle")]
/// 줄끝 CRLF→LF (셀렉터 mdesign/nodeflow/project.py fingerprint 와 같은 규칙).
fn lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, b) in bytes.iter().enumerate() {
        if !(*b == b'\r' && bytes.get(i + 1) == Some(&b'\n')) {
            out.push(*b);
        }
    }
    out
}

fn strings(v: &Value) -> Option<BTreeSet<String>> {
    v.as_array()?
        .iter()
        .map(|s| s.as_str().map(str::to_string))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "py-oracle")]
    use serde_json::json;

    const TEXT: &str = r#"{"selector":{"commit":"abc","tag":"v1"},"tools":["a","b"],"catalogs":{"a":"11"},
        "files":[],"pdf_manifest":{"path":"p.json","sha256":"00"},"pack_api":1}"#;

    fn manifest() -> Manifest {
        Manifest::parse(TEXT).unwrap_or_else(|e| panic!("{e}"))
    }
    #[cfg(feature = "py-oracle")]
    fn mismatches(ready: Value) -> Vec<String> {
        match manifest().check_init(&ready) {
            Err(Error::Mismatch(d)) => d,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn parse_reads_fields_and_rejects_bad_shapes() {
        let m = manifest();
        assert_eq!((m.commit.as_str(), m.tag.as_deref()), ("abc", Some("v1")));
        #[cfg(feature = "py-oracle")]
        {
            assert!(m.supports("a") && !m.supports("c"));
            assert!(m.supports("a:candidates") && !m.supports("c:candidates") && !m.supports(":candidates"), "후보 진입점은 도구가 목록에 있을 때만");
        }
        for bad in [
            "{",
            r#"{"selector":{},"tools":[],"catalogs":{}}"#,
            r#"{"selector":{"commit":"x"},"tools":[1],"catalogs":{}}"#,
            r#"{"selector":{"commit":"x"},"tools":[],"catalogs":{"a":1}}"#,
            r#"{"selector":{"commit":"x"},"tools":[]}"#,
            // files·pdf_manifest 가 없거나 모양이 틀린 manifest 는 검증을 건너뛰게 두지 않고 거절한다.
            r#"{"selector":{"commit":"x"},"tools":[],"catalogs":{},"pdf_manifest":{"path":"p","sha256":"0"}}"#,
            r#"{"selector":{"commit":"x"},"tools":[],"catalogs":{},"files":[{"path":"a","bytes":1}],"pdf_manifest":{"path":"p","sha256":"0"}}"#,
            r#"{"selector":{"commit":"x"},"tools":[],"catalogs":{},"files":[]}"#,
        ] {
            assert!(
                matches!(Manifest::parse(bad), Err(Error::Manifest(_))),
                "{bad}"
            );
        }
    }

    #[test]
    fn pack_api_is_optional_but_must_be_an_integer() {
        assert_eq!(manifest().pack_api, Some(1));
        // 옛 전체 엔진에는 키가 없다 — 팩을 받지 않는 뜻.
        let old = TEXT.replace(r#","pack_api":1"#, "");
        assert!(matches!(Manifest::parse(&old), Ok(m) if m.pack_api.is_none()));
        for bad in [r#""pack_api":"1""#, r#""pack_api":1.5"#, r#""pack_api":-1"#] {
            let text = TEXT.replace(r#""pack_api":1"#, bad);
            assert!(
                matches!(Manifest::parse(&text), Err(Error::Manifest(_))),
                "{bad}"
            );
        }
    }

    #[cfg(feature = "py-oracle")]
    #[test]
    fn with_packs_merges_tools_and_catalogs_only() {
        let meta = crate::pack::PackMeta {
            name: "P".into(),
            title: "P".into(),
            version: "v".into(),
            serial: 1,
            pack_api: 1,
            tools: vec!["c".into()],
            catalogs: BTreeMap::from([("c".to_string(), "99".to_string())]),
            files: vec![],
            input_keys: serde_json::Value::Null,
            wasm: None,
            signer_key: None,
            replaces: Vec::new(),
            screens: Vec::new(),
        };
        let merged = manifest().with_packs(&[&meta]);
        assert!(merged.supports("a") && merged.supports("c"));
        assert!(
            merged
                .check_init(&json!({"tools": ["a", "b", "c"], "catalogs": {"a": "11", "c": "99"}}))
                .is_ok()
        );
        assert_eq!(merged.files, manifest().files);
    }

    #[cfg(feature = "py-oracle")]
    #[test]
    fn check_init_accepts_the_same_tools_and_catalogs() {
        assert!(
            manifest()
                .check_init(&json!({"tools": ["b", "a"], "catalogs": {"a": "11"}}))
                .is_ok()
        );
    }

    #[cfg(feature = "py-oracle")]
    #[test]
    fn check_init_names_every_differing_key() {
        let d = mismatches(json!({"tools": ["a", "c"], "catalogs": {"a": "22", "c": "33"}}));
        assert_eq!(
            d,
            [
                "tools: 엔진에만 있음 c",
                "tools: manifest 에만 있음 b",
                "catalogs[a]: 엔진 22 ≠ manifest 11",
                "catalogs[c]: 엔진에만 있음"
            ]
        );
        let d = mismatches(json!({"tools": ["a", "b"], "catalogs": {}}));
        assert_eq!(d, ["catalogs[a]: manifest 에만 있음"]);
    }

    #[cfg(feature = "py-oracle")]
    #[test]
    fn check_init_rejects_missing_keys() {
        // 옛 엔진처럼 catalogs 가 없는 응답은 통과시키지 않는다.
        let d = mismatches(json!({"tools": ["a", "b"]}));
        assert_eq!(d, ["catalogs: init 응답에 객체가 없음"]);
        let d = mismatches(json!({"catalogs": {"a": "11"}}));
        assert_eq!(d, ["tools: init 응답에 문자열 배열이 없음"]);
    }
}
