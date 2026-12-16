//! 문서 실행 신뢰(P2-X12a). 경로 열기 인정과 실행 승인은 별개다.
//! 저장된 실제 경로를 매번 다시 풀어 비교하므로 링크·정션 재지정은 신뢰를 옮기지 않는다.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::Mutex,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

pub const BLOCKED: &str = "신뢰하지 않은 문서의 코드 영역은 실행하지 않습니다";

/// 방금 바뀐 파일(이 시간 안)의 해시는 캐시하지 않는다 — 수정 시각의 눈금보다 짧은 사이에 또 바뀌었을 수 있다
const SETTLE: Duration = Duration::from_secs(2);

/// 파일 신뢰는 경로 **와 내용**에 묶인다(R0739 4d 결함 찾기 B3) — 동기화·다른 프로그램이 같은 경로의 내용을 바꾸면 승인 때의 내용이 아니라서 다시 묻는다.
/// `document_hashes`(승인 때 내용의 sha256)가 없는 옛 기록은 한 번 더 묻는다. 폴더 신뢰는 경로만 본다 — 폴더를 동기화하면 다른 기기가 올린 내용도 신뢰된다(신뢰 창에 적는다).
#[derive(Default)]
pub(crate) struct Trust {
    file: Option<PathBuf>,
    folders: Vec<PathBuf>,
    documents: Vec<PathBuf>,
    /// 파일 신뢰를 승인했을 때(또는 앱이 직접 저장했을 때) 내용의 sha256(소문자 16진)
    hashes: BTreeMap<PathBuf, String>,
    /// 지금 내용의 해시 캐시 — (길이, 수정 시각 ns, 해시). 문서를 실행할 때마다 큰 파일을 다시 읽지 않게
    seen: Mutex<BTreeMap<PathBuf, (u64, u128, String)>>,
}

/// 파일 내용의 sha256(소문자 16진) — 스트림으로 읽는다
fn hash_of(path: &Path) -> Option<String> {
    let mut f = fs::File::open(path).ok()?;
    let (mut h, mut buf) = (Sha256::new(), vec![0u8; 1 << 16]);
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            return Some(format!("{:x}", h.finalize()));
        }
        h.update(&buf[..n]);
    }
}

fn canonical(path: &Path) -> Option<PathBuf> {
    path.is_absolute().then(|| fs::canonicalize(path).ok()).flatten()
}

fn same(a: &Path, b: &Path) -> bool {
    // OS 가 돌려준 정규 이름끼리 비교한다. 직접 대소문자를 접으면 Windows 의 대소문자 구분 폴더에서 다른 파일까지 신뢰하게 된다.
    a == b
}

fn below(path: &Path, folder: &Path) -> bool {
    let mut parts = path.components();
    folder.components().all(|p| parts.next().is_some_and(|q| same(p.as_ref(), q.as_ref())))
}

/// 드라이브·공유 루트(부모가 없는 경로)는 폴더 신뢰로 둘 수 없다 — 그 아래 모든 문서가 신뢰되기 때문이다.
fn trustable_folder(dir: &Path) -> bool {
    dir.parent().is_some()
}

/// 읽을 수 없거나 판(version)이 1 이 아닌 기존 `trusted.json` 은 덮어쓰기 전에 `.bak` 으로 옮겨 둔다(이미 있는 .bak 은 덮는다).
fn backup_foreign(file: &Path) -> Result<(), String> {
    let Ok(bytes) = fs::read(file) else { return Ok(()) };
    if serde_json::from_slice::<Value>(&bytes).is_ok_and(|v| v["version"] == 1) {
        return Ok(());
    }
    let (tmp, bak) = (file.with_extension("json.bak.tmp"), file.with_extension("json.bak"));
    fs::write(&tmp, bytes).and_then(|()| fs::rename(&tmp, &bak)).map_err(|e| format!("기존 신뢰 목록 백업 실패: {e}"))
}

impl Trust {
    pub(crate) fn load(dir: &Path) -> Self {
        let file = dir.join("trusted.json");
        let saved = fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let paths = |key: &str| {
            saved
                .as_ref()
                .filter(|v| v["version"] == 1)
                .and_then(|v| v[key].as_array())
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .collect()
        };
        let hashes = saved
            .as_ref()
            .filter(|v| v["version"] == 1)
            .and_then(|v| v["document_hashes"].as_object())
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((PathBuf::from(k), v.as_str()?.to_owned())))
            .filter(|(k, h)| k.is_absolute() && h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .collect();
        Self {
            folders: paths("folders"),
            documents: paths("documents"),
            hashes,
            file: Some(file),
            seen: Mutex::default(),
        }
    }

    /// 지금 파일 내용의 해시(캐시) — 읽을 수 없으면 None
    fn current_hash(&self, real: &Path) -> Option<String> {
        let m = fs::metadata(real).ok()?;
        let at = m.modified().ok();
        let key = at.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_nanos());
        let settled = at.and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|age| age >= SETTLE);
        let cache = key.filter(|_| settled);
        if let Some(k) = cache {
            if let Some((len, ns, h)) = self.seen.lock().unwrap_or_else(|e| e.into_inner()).get(real) {
                if *len == m.len() && *ns == k {
                    return Some(h.clone());
                }
            }
        }
        let h = hash_of(real)?;
        if let Some(k) = cache {
            self.seen.lock().unwrap_or_else(|e| e.into_inner()).insert(real.to_path_buf(), (m.len(), k, h.clone()));
        }
        Some(h)
    }

    /// 승인된 문서(파일 신뢰) 목록에 이 경로가 있고 내용이 승인 때와 같은가 — 폴더 신뢰는 보지 않는다
    pub(crate) fn doc_trusted(&self, path: &Path) -> bool {
        let Some(real) = canonical(path).filter(|p| p.is_file()) else { return false };
        let unchanged = |p: &Path| canonical(p).is_some_and(|now| same(p, &now));
        self.documents.iter().any(|p| unchanged(p) && same(&real, p) && self.hashes.get(p).is_some_and(|h| self.current_hash(&real).as_deref() == Some(h.as_str())))
    }

    /// 앱이 이 문서를 직접 저장했다 — 승인된 문서였으면 새 내용을 승인한 것으로 잇는다(앱의 저장이 신뢰를 잃게 하지 않게). 호출한 쪽이 저장 **전에** `doc_trusted` 였던 경우만 부른다
    pub(crate) fn rehash(&mut self, path: &Path) -> Result<(), String> {
        let real = canonical(path).filter(|p| p.is_file()).ok_or("저장한 문서의 실제 경로를 확인할 수 없습니다")?;
        if !self.documents.iter().any(|p| same(p, &real)) {
            return Ok(());
        }
        let hash = hash_of(&real).ok_or("저장한 문서를 읽을 수 없습니다")?;
        let mut hashes = self.hashes.clone();
        hashes.insert(real, hash);
        self.persist(&self.folders, &self.documents, &hashes)?;
        self.hashes = hashes;
        Ok(())
    }

    fn persist(&self, folders: &[PathBuf], documents: &[PathBuf], hashes: &BTreeMap<PathBuf, String>) -> Result<(), String> {
        let file = self.file.as_ref().ok_or("신뢰 목록을 둘 앱 데이터 폴더가 없습니다")?;
        let dir = file.parent().ok_or("앱 데이터 폴더가 없습니다")?;
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        backup_foreign(file)?;
        let tmp = file.with_extension("json.tmp");
        let saved = json!({"version": 1, "folders": folders, "documents": documents, "document_hashes": hashes});
        let mut out = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        out.write_all(saved.to_string().as_bytes())
            .and_then(|()| out.sync_all())
            .map_err(|e| e.to_string())?;
        drop(out);
        fs::rename(&tmp, file).map_err(|e| format!("신뢰 목록 저장 실패: {e}"))?;
        Ok(())
    }

    pub(crate) fn contains(&self, path: &Path) -> bool {
        let Some(real) = canonical(path).filter(|p| p.is_file()) else { return false };
        let unchanged = |p: &Path| canonical(p).is_some_and(|now| same(p, &now));
        // 파일 신뢰는 내용까지 승인 때와 같아야 한다(해시가 없는 옛 기록은 아니다 — 한 번 더 승인하면 해시가 적힌다)
        self.documents.iter().any(|p| unchanged(p) && same(&real, p) && self.hashes.get(p).is_some_and(|h| self.current_hash(&real).as_deref() == Some(h.as_str())))
            || self.folders.iter().any(|p| trustable_folder(p) && unchanged(p) && p.is_dir() && below(&real, p))
    }

    /// 승인된 열린 문서 경로만 호출자가 넘긴다. 파일 승인으로 이웃 파일까지 넓히지 않는다.
    pub(crate) fn approve(&mut self, path: &Path, folder: bool) -> Result<(), String> {
        let real = canonical(path).filter(|p| p.is_file()).ok_or("신뢰할 문서의 실제 경로를 확인할 수 없습니다")?;
        let approved = if folder {
            real.parent().filter(|p| trustable_folder(p)).ok_or("드라이브·공유 루트는 폴더로 신뢰할 수 없습니다. 문서 하나만 신뢰하세요")?.to_path_buf()
        } else {
            real
        };
        let mut folders = self.folders.clone();
        let mut documents = self.documents.clone();
        let mut hashes = self.hashes.clone();
        let list = if folder { &mut folders } else { &mut documents };
        if !list.iter().any(|p| same(p, &approved)) {
            list.push(approved.clone());
        }
        if !folder {
            // 승인하는 내용의 해시를 함께 적는다 — 같은 경로의 내용이 나중에 바뀌면 다시 묻는다
            hashes.insert(approved.clone(), hash_of(&approved).ok_or("신뢰할 문서를 읽을 수 없습니다")?);
        }
        self.persist(&folders, &documents, &hashes)?;
        self.folders = folders;
        self.documents = documents;
        self.hashes = hashes;
        Ok(())
    }
}

/// 현재와 후속 코드 영역의 공통 분류(design-plan 2.1). 수식 자체는 순수 계산을 계속한다.
pub fn code_kind(kind: &str) -> bool {
    matches!(kind, "selector" | "program" | "include" | "control")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Docs, blank_doc};
    use pad_core::{Region, RegionBody, SelectorEngine, SelectorSpec, ToolInfo};
    use std::{
        collections::BTreeMap,
        error::Error,
        sync::{
            Arc,
            atomic::{AtomicU64, AtomicUsize, Ordering},
        },
    };

    type TestResult = Result<(), Box<dyn Error>>;

    fn dir() -> Result<PathBuf, Box<dyn Error>> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/trust-tests").join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        // Windows 가 PID 를 다시 쓰면 지난 회의 trusted.json 이 남아 승인된 것으로 읽힌다
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path)?;
        Ok(fs::canonicalize(path)?)
    }

    fn file(path: &Path) -> TestResult {
        fs::write(path, "문서")?;
        Ok(())
    }

    #[test]
    fn regression_document_approval_is_persistent_and_does_not_trust_siblings() -> TestResult {
        let root = dir()?;
        let (a, b) = (root.join("a.odpad"), root.join("b.odpad"));
        file(&a)?;
        file(&b)?;
        let mut trust = Trust::load(&root.join("data"));
        assert!(!trust.contains(&a));
        trust.approve(&a, false)?;
        let loaded = Trust::load(&root.join("data"));
        assert!(loaded.contains(&a));
        assert!(!loaded.contains(&b));
        let saved: Value = serde_json::from_slice(&fs::read(root.join("data/trusted.json"))?)?;
        assert_eq!(saved["folders"], json!([]));
        assert_eq!(saved["documents"].as_array().map(Vec::len), Some(1));
        Ok(())
    }

    #[test]
    fn edge_folder_boundary_parent_traversal_missing_and_corrupt_store() -> TestResult {
        let root = dir()?;
        let folder = root.join("safe");
        fs::create_dir_all(folder.join("sub"))?;
        fs::create_dir_all(root.join("safe-other"))?;
        let a = folder.join("a.odpad");
        file(&a)?;
        file(&folder.join("sub/b.odpad"))?;
        file(&root.join("outside.odpad"))?;
        file(&root.join("safe-other/c.odpad"))?;
        let mut trust = Trust::load(&root.join("data"));
        trust.approve(&a, true)?;
        assert!(trust.contains(&folder.join("sub/../a.odpad")));
        assert!(trust.contains(&folder.join("sub/b.odpad")));
        assert!(!trust.contains(&folder.join("../outside.odpad")));
        assert!(!trust.contains(&root.join("safe-other/c.odpad")));
        assert!(!trust.contains(&folder.join("missing.odpad")));
        assert!(!trust.contains(Path::new("safe/a.odpad")));
        #[cfg(windows)]
        assert!(trust.contains(&PathBuf::from(a.to_string_lossy().to_ascii_uppercase())));
        fs::write(root.join("data/trusted.json"), "깨짐")?;
        assert!(!Trust::load(&root.join("data")).contains(&a));
        Ok(())
    }

    #[test]
    fn edge_save_failure_does_not_grant_trust() -> TestResult {
        let root = dir()?;
        let a = root.join("a.odpad");
        file(&a)?;
        file(&root.join("blocker"))?;
        let mut trust = Trust::load(&root.join("blocker/data"));
        assert!(trust.approve(&a, true).is_err());
        assert!(!trust.contains(&a));
        Ok(())
    }

    #[cfg(windows)]
    fn junction(link: &Path, target: &Path) -> TestResult {
        let result = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(target).output()?;
        assert!(result.status.success(), "{}", String::from_utf8_lossy(&result.stderr));
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn edge_junction_cannot_escape_or_retarget_a_stored_folder() -> TestResult {
        let root = dir()?;
        let (safe, outside) = (root.join("safe"), root.join("outside"));
        fs::create_dir_all(&safe)?;
        fs::create_dir_all(&outside)?;
        file(&safe.join("a.odpad"))?;
        file(&outside.join("b.odpad"))?;
        let mut trust = Trust::load(&root.join("data"));
        trust.approve(&safe.join("a.odpad"), true)?;
        junction(&safe.join("escape"), &outside)?;
        junction(&root.join("alias"), &safe)?;
        assert!(!trust.contains(&safe.join("escape/b.odpad")));
        assert!(trust.contains(&root.join("alias/a.odpad")));
        // 삭제 없이 실제 폴더를 옮긴 뒤 같은 이름을 바깥 폴더 정션으로 바꾼다.
        fs::rename(&safe, root.join("old-safe"))?;
        junction(&safe, &outside)?;
        assert!(!trust.contains(&safe.join("b.odpad")));
        Ok(())
    }

    struct Fake(Arc<AtomicUsize>);
    impl SelectorEngine for Fake {
        fn version(&self) -> String {
            "trust-test".into()
        }
        fn tool(&self, _: &str) -> Option<ToolInfo> {
            Some(ToolInfo {
                pins: BTreeMap::new(),
                catalog_sha256: None,
                input_keys: None,
            })
        }
        fn calc(&self, _: &str, _: &str) -> Result<String, String> {
            self.0.fetch_add(1, Ordering::Relaxed);
            Ok(r#"{"ok":true,"complete":true,"verdict":"ok","items":[]}"#.into())
        }
    }

    fn sheet(path: &Path) -> TestResult {
        let mut doc = blank_doc();
        doc.sections[0].regions.push(Region {
            id: "R".into(),
            calc_on: true,
            body: RegionBody::Selector(SelectorSpec {
                tool_id: "test".into(),
                ..SelectorSpec::default()
            }),
            ..Region::default()
        });
        doc.sections[0].regions.push(Region {
            id: "math".into(),
            calc_on: true,
            body: RegionBody::Math { source: "2 + 3 =".into() },
            ..Region::default()
        });
        pad_file::write(path, &doc)?;
        Ok(())
    }

    #[test]
    fn regression_integration_external_open_edit_undo_redo_and_engine_rebind_stay_blocked() -> TestResult {
        let root = dir()?;
        let path = root.join("outside.odpad");
        sheet(&path)?;
        let calls = Arc::new(AtomicUsize::new(0));
        let mut docs = Docs::default();
        docs.set_data_dir(root.join("data"));
        docs.set_selector(Arc::new(Fake(calls.clone())))?;
        // 실행 인자·두 번째 실행은 열기 인정만 부여한다.
        docs.queue_open(&path);
        let pending = docs.take_pending(&[], &root);
        let summary = &pending[0]["opened"];
        let id = summary["id"].as_str().ok_or("id 없음")?.to_owned();
        assert_eq!(summary["trust"]["trusted"], false);
        assert_eq!(summary["regions"][0]["kind"], "untrusted_code");
        assert_eq!(summary["results"]["R"]["selector"]["validity"], "unsupported");
        assert_eq!(summary["results"]["math"]["text"], "5");
        docs.apply(&id, &json!({"op":"insert_region", "after":"R"}))?;
        docs.undo(&id)?;
        docs.redo(&id)?;
        docs.set_selector(Arc::new(Fake(calls.clone())))?;
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        assert!(docs.kind_call(&id, "selector", "run", &json!({})).is_err_and(|e| e.starts_with("unsupported:")));
        let approved = docs.trust_path(&id)?;
        let summary = docs.trust_document(&id, &approved, false)?;
        assert_eq!(summary["regions"][0]["kind"], "selector");
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        docs.close(&id)?; // 정상 종료: 저널을 지워야 다음 실행이 복구 질문 대신 문서를 연다
        let mut restarted = Docs::default();
        restarted.set_data_dir(root.join("data"));
        restarted.set_selector(Arc::new(Fake(calls.clone())))?;
        restarted.queue_open(&path);
        assert_eq!(calls.load(Ordering::Relaxed), 2);
        Ok(())
    }

    #[test]
    fn edge_web_open_and_write_approval_are_separate_and_single_use() -> TestResult {
        let root = dir()?;
        let path = root.join("a.odpad");
        sheet(&path)?;
        let mut docs = Docs::default();
        docs.set_data_dir(root.join("data"));
        docs.approve_picked(Some(path.clone()), "odpad", false)?;
        let summary = docs.open_from_web(path.to_string_lossy().as_ref())?;
        let id = summary["id"].as_str().ok_or("id 없음")?;
        assert!(!docs.is_trusted(id)?);
        let output = root.join("result.csv");
        assert!(docs.approve_code_write(id, Some(output.clone()), &["csv"], 7).is_err(), "신뢰 전에는 코드 쓰기 승인도 받지 않는다");
        assert!(docs.take_write_approval(id, output.to_string_lossy().as_ref(), 7).is_err());
        docs.trust_document(id, &docs.trust_path(id)?, false)?;
        docs.approve_picked(Some(output.clone()), "csv", true)?; // 문서·PDF 저장 대화상자 인정은 코드 쓰기가 아니다
        assert!(docs.take_write_approval(id, output.to_string_lossy().as_ref(), 7).is_err());
        docs.approve_code_write(id, Some(output.clone()), &["csv"], 7)?;
        assert!(docs.take_write_approval(id, root.join("other.csv").to_string_lossy().as_ref(), 7).is_err());
        assert!(docs.take_write_approval(id, output.to_string_lossy().as_ref(), 7).is_ok());
        assert!(docs.take_write_approval(id, output.to_string_lossy().as_ref(), 7).is_err());
        docs.approve_code_write(id, Some(output.clone()), &["csv"], 7)?;
        assert!(docs.take_write_approval(id, output.to_string_lossy().as_ref(), 8).is_err_and(|e| e.contains("다시 승인")), "내용 지문이 다르면 거절하고 승인을 버린다");
        assert!(docs.take_write_approval(id, output.to_string_lossy().as_ref(), 7).is_err(), "버려진 승인은 같은 내용으로도 다시 쓰지 못한다");
        Ok(())
    }

    #[test]
    fn regression_save_as_into_trusted_folder_does_not_trust_and_summary_matches() -> TestResult {
        let root = dir()?;
        let (anchor, outside, target) = (root.join("safe/anchor.odpad"), root.join("dl/evil.odpad"), root.join("safe/evil.odpad"));
        for p in [&anchor, &outside] {
            fs::create_dir_all(p.parent().ok_or("부모 없음")?)?;
            sheet(p)?;
        }
        let calls = Arc::new(AtomicUsize::new(0));
        let mut docs = Docs::default();
        docs.set_data_dir(root.join("data"));
        docs.set_selector(Arc::new(Fake(calls.clone())))?;
        docs.approve_picked(Some(anchor.clone()), "odpad", false)?;
        let a = docs.open_from_web(anchor.to_string_lossy().as_ref())?["id"].as_str().ok_or("id 없음")?.to_owned();
        docs.trust_document(&a, &docs.trust_path(&a)?, true)?; // safe 폴더 신뢰
        let before = calls.load(Ordering::Relaxed);
        docs.approve_picked(Some(outside.clone()), "odpad", false)?;
        let id = docs.open_from_web(outside.to_string_lossy().as_ref())?["id"].as_str().ok_or("id 없음")?.to_owned();
        docs.approve_picked(Some(target.clone()), "odpad", true)?;
        let saved = docs.save_as_from_web(&id, target.to_string_lossy().as_ref())?;
        assert!(!docs.is_trusted(&id)?);
        assert_eq!(saved["trust"]["trusted"], false);
        assert_eq!(saved["regions"][0]["kind"], "untrusted_code");
        assert_eq!(saved["results"]["R"]["selector"]["validity"], "unsupported");
        assert_eq!(calls.load(Ordering::Relaxed), before, "저장만으로 셀렉터를 돌리지 않는다");
        // 사용자가 직접 '신뢰'를 누르면 그때 신뢰된다.
        let summary = docs.trust_document(&id, &docs.trust_path(&id)?, false)?;
        assert_eq!(summary["trust"]["trusted"], true);
        assert_eq!(summary["regions"][0]["kind"], "selector");
        assert!(docs.is_trusted(&id)?);
        Ok(())
    }

    #[test]
    fn edge_drive_or_share_root_cannot_be_a_trusted_folder() -> TestResult {
        #[cfg(windows)]
        for (root, ok) in [
            (r"D:\", false),
            (r"\\?\D:\", false),
            (r"\\srv\share\", false),
            (r"\\?\UNC\srv\share\", false),
            (r"D:\a", true),
            (r"\\?\UNC\srv\share\a", true),
        ] {
            assert_eq!(trustable_folder(Path::new(root)), ok, "{root}");
        }
        // 손으로 고친 trusted.json 의 루트 항목도 무시한다.
        let root = dir()?;
        let a = root.join("a.odpad");
        file(&a)?;
        let drive = root.ancestors().last().ok_or("루트 없음")?;
        fs::create_dir_all(root.join("data"))?;
        fs::write(root.join("data/trusted.json"), json!({"version": 1, "folders": [drive], "documents": []}).to_string())?;
        assert!(!Trust::load(&root.join("data")).contains(&a));
        Ok(())
    }

    #[test]
    fn edge_foreign_trusted_json_is_backed_up_before_overwrite() -> TestResult {
        let root = dir()?;
        let a = root.join("a.odpad");
        file(&a)?;
        let (data, store, bak) = (root.join("data"), root.join("data/trusted.json"), root.join("data/trusted.json.bak"));
        fs::create_dir_all(&data)?;
        let v2 = json!({"version": 2, "folders": [], "documents": []}).to_string();
        fs::write(&store, &v2)?;
        let mut trust = Trust::load(&data);
        trust.approve(&a, false)?;
        assert_eq!(fs::read_to_string(&bak)?, v2);
        assert!(Trust::load(&data).contains(&a));
        // 판 1 파일은 백업하지 않고, 깨진 파일은 이미 있는 .bak 을 덮는다.
        trust.approve(&a, true)?;
        assert_eq!(fs::read_to_string(&bak)?, v2);
        fs::write(&store, "깨짐")?;
        Trust::load(&data).approve(&a, false)?;
        assert_eq!(fs::read_to_string(&bak)?, "깨짐");
        Ok(())
    }

    #[test]
    fn regression_web_trust_band_node_tests() -> TestResult {
        let result = std::process::Command::new("node")
            .arg("--test")
            .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("web/trust.js"))
            .output()?;
        assert!(
            result.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&result.stdout),
            String::from_utf8_lossy(&result.stderr)
        );
        Ok(())
    }

    /// B3: 파일 신뢰는 경로만이 아니라 승인 때의 내용에 묶인다 — 같은 경로의 내용이 바뀌면(동기화·다른 프로그램) 신뢰가 아니고, 다시 승인하면 돌아온다
    #[test]
    fn regression_changed_content_of_a_trusted_file_loses_the_trust_until_reapproved() -> TestResult {
        let root = dir()?;
        let a = root.join("a.odpad");
        file(&a)?;
        let mut trust = Trust::load(&root.join("data"));
        trust.approve(&a, false)?;
        assert!(trust.contains(&a) && Trust::load(&root.join("data")).contains(&a));
        fs::write(&a, "다른 기기가 올린 내용")?;
        assert!(!trust.contains(&a), "내용이 바뀐 파일은 같은 경로여도 신뢰가 아니다");
        assert!(!Trust::load(&root.join("data")).contains(&a));
        trust.approve(&a, false)?;
        assert!(trust.contains(&a), "다시 승인하면 새 내용을 신뢰한다");
        // 폴더 신뢰는 경로만 본다(신뢰 창에 적힌 대로 — 동기화한 폴더면 다른 기기의 내용도 신뢰된다)
        let (folder, b) = (root.join("safe"), root.join("safe/b.odpad"));
        fs::create_dir_all(&folder)?;
        file(&b)?;
        trust.approve(&b, true)?;
        fs::write(&b, "바뀐 내용")?;
        assert!(trust.contains(&b));
        Ok(())
    }

    /// B3: 해시가 없는 옛 기록(`document_hashes` 칸이 없는 trusted.json)의 파일 신뢰는 한 번 더 묻고, 승인하면 해시가 적힌다
    #[test]
    fn regression_an_old_record_without_a_content_hash_asks_once_more() -> TestResult {
        let root = dir()?;
        let a = root.join("a.odpad");
        file(&a)?;
        fs::create_dir_all(root.join("data"))?;
        fs::write(root.join("data/trusted.json"), json!({"version": 1, "folders": [], "documents": [a.clone()]}).to_string())?;
        let mut trust = Trust::load(&root.join("data"));
        assert!(!trust.contains(&a), "해시 없는 옛 기록은 신뢰가 아니다");
        trust.approve(&a, false)?;
        assert!(trust.contains(&a));
        let saved: Value = serde_json::from_slice(&fs::read(root.join("data/trusted.json"))?)?;
        assert_eq!(saved["documents"].as_array().map(Vec::len), Some(1), "같은 경로는 한 번만 적힌다");
        assert_eq!(saved["document_hashes"][a.to_string_lossy().as_ref()].as_str().map(str::len), Some(64));
        Ok(())
    }

    /// B3: 앱이 승인된 문서를 직접 저장하면 새 내용으로 신뢰가 이어지고(저장마다 다시 묻지 않는다), 그 뒤 바깥에서 바뀌면 다시 묻는다. 보류된 문서·저장 안 한 새 이름은 잇지 않는다
    #[test]
    fn regression_the_apps_own_save_keeps_a_trusted_document_trusted_but_an_outside_change_does_not() -> TestResult {
        let root = dir()?;
        let path = root.join("a.odpad");
        sheet(&path)?;
        let calls = Arc::new(AtomicUsize::new(0));
        let mut docs = Docs::default();
        docs.set_data_dir(root.join("data"));
        docs.set_selector(Arc::new(Fake(calls)))?;
        docs.approve_picked(Some(path.clone()), "odpad", false)?;
        let id = docs.open_from_web(path.to_string_lossy().as_ref())?["id"].as_str().ok_or("id 없음")?.to_owned();
        assert!(!docs.is_trusted(&id)?);
        docs.trust_document(&id, &docs.trust_path(&id)?, false)?;
        assert!(docs.is_trusted(&id)?);
        docs.apply(&id, &json!({"op": "insert_region", "after": "R"}))?;
        docs.save_force(&id)?;
        assert!(docs.is_trusted(&id)?, "앱이 저장한 새 내용도 이어서 신뢰한다");
        assert!(Trust::load(&root.join("data")).contains(&path), "다음 실행에도 이어진다");
        // 바깥(동기화·다른 프로그램)이 같은 경로의 내용을 바꾼다
        let (other, _) = pad_file::read(&path)?;
        let mut changed = other;
        changed.sections[0].regions.push(Region { id: "x".into(), calc_on: true, body: RegionBody::Math { source: "9 =".into() }, ..Region::default() });
        pad_file::write(&path, &changed)?;
        assert!(!docs.is_trusted(&id)?, "바깥에서 바뀐 내용은 신뢰가 아니다");
        Ok(())
    }

    #[test]
    fn golden_code_kind_policy_matches_design_plan_2_1() {
        for kind in ["selector", "program", "include", "control"] {
            assert!(code_kind(kind));
        }
        for kind in ["math", "text", "image", "table", "verify", "drawing", "analysis"] {
            assert!(!code_kind(kind));
        }
        assert!(!same(Path::new("a.odpad"), Path::new("A.odpad")), "정규 이름이 다른 파일을 같은 것으로 보지 않는다");
    }

    #[test]
    fn edge_recovered_external_document_does_not_inherit_local_creation_trust() -> TestResult {
        let root = dir()?;
        let path = root.join("a.odpad");
        sheet(&path)?;
        let (doc, _) = pad_file::read(&path)?;
        let journal = root.join("a.odpad.journal");
        drop(pad_file::Journal::start(&journal, &doc)?);
        let calls = Arc::new(AtomicUsize::new(0));
        let mut docs = Docs::default();
        docs.set_data_dir(root.join("data"));
        docs.set_selector(Arc::new(Fake(calls.clone())))?;
        let summary = docs.recover(journal.to_str().ok_or("경로 없음")?)?;
        assert_eq!(summary["trust"]["trusted"], false);
        assert_eq!(summary["regions"][0]["kind"], "untrusted_code");
        assert_eq!(calls.load(Ordering::Relaxed), 0);
        Ok(())
    }
}
