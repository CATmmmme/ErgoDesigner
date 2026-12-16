//! 그림 자산(design-plan 2.2). 자산을 먼저 fsync 한 뒤 문서를 원자 저장한다.
//! `save` 는 호출자가 문서·자산 폴더를 배타적으로 소유하는 동안만 호출한다.
//! 기존 `crate::write` 는 검증 hook 만 거친다. 앱의 저장/열기 경로 연결은 호스트 몫이다.
use crate::{Error, Result};
use pad_core::regions::image;
use pad_core::{Document, RegionBody, Section};
use std::{
    collections::BTreeSet,
    fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
};

fn invalid(why: impl Into<String>) -> Error {
    Error::Invalid {
        at: "assets".into(),
        why: why.into(),
    }
}

/// 문서 옆 자산 폴더: `<이름>.odpad` → `<이름>.assets`, 프로젝트 보드 `<이름>.odboard` → `<이름>.odboard.assets`(같은 이름의 계산서와 폴더를 나누어 쓰지 않는다 — 한쪽 저장의 자산 정리가 다른 쪽 그림을 지우지 않게).
pub fn dir_of(odpad: &Path) -> PathBuf {
    if odpad.extension().is_some_and(|e| e.eq_ignore_ascii_case("odboard")) {
        let mut name = odpad.as_os_str().to_owned();
        name.push(".assets");
        return PathBuf::from(name);
    }
    odpad.with_extension("assets")
}

/// 문서가 참조하는 자산 id(image 영역의 `asset_id` 문자열 값).
pub fn referenced(doc: &Document) -> BTreeSet<String> {
    fn walk(sections: &[Section], out: &mut BTreeSet<String>) {
        for section in sections {
            for region in &section.regions {
                let RegionBody::Image(spec) = &region.body else {
                    continue;
                };
                if let Some(Ok(serde_json::Value::String(id))) =
                    spec.get("asset_id").map(serde_json::from_str)
                {
                    out.insert(id);
                }
            }
            walk(&section.children, out);
        }
    }
    let mut out = BTreeSet::new();
    walk(&doc.sections, &mut out);
    out
}

/// SHA-256: NIST FIPS 180-4 §4.2.2·5.1.1·5.3.3·6.2.
/// https://csrc.nist.gov/pubs/fips/180-4/upd1/final (상수는 표준값).
pub fn id_of(bytes: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h = [
        0x6a09e667u32,
        0xbb67ae85,
        0x3c6ef372,
        0xa54ff53a,
        0x510e527f,
        0x9b05688c,
        0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut padded = bytes.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&(bytes.len() as u64).wrapping_mul(8).to_be_bytes());
    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for i in 16..64 {
            let x = w[i - 15];
            let y = w[i - 2];
            w[i] = w[i - 16]
                .wrapping_add(x.rotate_right(7) ^ x.rotate_right(18) ^ (x >> 3))
                .wrapping_add(w[i - 7])
                .wrapping_add(y.rotate_right(17) ^ y.rotate_right(19) ^ (y >> 10));
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let t = hh
                .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let u = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
                .wrapping_add((a & b) ^ (a & c) ^ (b & c));
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t);
            d = c;
            c = b;
            b = a;
            a = t.wrapping_add(u);
        }
        for (v, x) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *v = v.wrapping_add(x);
        }
    }
    h.iter().map(|v| format!("{v:08x}")).collect()
}

fn plain(path: &Path, directory: bool) -> Result<()> {
    let m = fs::symlink_metadata(path)?;
    #[cfg(windows)]
    let linked = {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    };
    #[cfg(not(windows))]
    let linked = m.file_type().is_symlink();
    if linked || (directory && !m.is_dir()) || (!directory && !m.is_file()) {
        return Err(invalid(
            "자산의 링크·정션·일반 파일 아닌 항목은 허용하지 않습니다",
        ));
    }
    Ok(())
}

fn asset_path(odpad: &Path, id: &str) -> Result<PathBuf> {
    if !image::is_asset_id(id) {
        return Err(invalid("자산 id 는 소문자 sha256 이어야 합니다"));
    }
    let dir = dir_of(odpad);
    plain(&dir, true)?;
    Ok(dir.join(id))
}

/// 참조를 읽을 때도 내용 해시를 검사한다. 문서에서 온 경로는 받지 않는다.
pub fn read(odpad: &Path, id: &str) -> Result<Vec<u8>> {
    read_max(odpad, id, u64::MAX)
}

/// `read` 인데 `max` 바이트를 넘는 파일은 열지 않고(메타데이터 크기) 읽는 중에도 `max` 까지만 읽는다 — 큰 자산이 메모리·해시를 먹지 않게.
pub fn read_max(odpad: &Path, id: &str, max: u64) -> Result<Vec<u8>> {
    use io::Read;
    let path = asset_path(odpad, id)?;
    plain(&path, false)?;
    if fs::metadata(&path)?.len() > max {
        return Err(invalid("자산이 읽기 상한보다 큽니다"));
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(max.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > max {
        return Err(invalid("자산이 읽기 상한보다 큽니다"));
    }
    if id_of(&bytes) != id {
        return Err(invalid("자산 내용과 sha256 파일명이 다릅니다"));
    }
    Ok(bytes)
}

/// 자산 쓰기·정리를 한 번에 하나만 돌린다. 쓰기와 `PENDING` 등록이 정리의 폴더 훑기와 섞이지 않게 한다.
static SAVING: Mutex<()> = Mutex::new(());

/// `put` 했지만 아직 저장된 문서가 참조한 적 없는 자산(고른 직후 op 가 적용되기 전). 정리가 지우지 않는다.
/// 문서가 참조한 채 저장되면 빠진다. 이 프로세스 안에서만 보호한다(다음 실행의 정리가 거둔다).
static PENDING: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());

/// 바이트를 불변 자산으로 먼저 원자 저장·fsync 한다. 문서 op 는 성공 뒤 호출자가 적용한다.
pub fn put(odpad: &Path, bytes: &[u8]) -> Result<String> {
    let _guard = SAVING.lock().map_err(|_| invalid("자산 저장 잠금 실패"))?;
    let id = put_locked(odpad, bytes)?;
    PENDING
        .lock()
        .map_err(|_| invalid("자산 보호 목록 잠금 실패"))?
        .insert(dir_of(odpad).join(&id));
    Ok(id)
}

/// `SAVING` 을 쥔 채(또는 정리와 겹칠 수 없는 자리에서) 부른다.
fn put_locked(odpad: &Path, bytes: &[u8]) -> Result<String> {
    let dir = dir_of(odpad);
    match fs::create_dir(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.into()),
    }
    plain(&dir, true)?;
    let id = id_of(bytes);
    let path = dir.join(&id);
    if fs::symlink_metadata(&path).is_ok() {
        plain(&path, false)?;
    }
    // 없거나 내용이 파일명 해시와 다른 손상 파일이면 같은 그림을 다시 넣을 때 원자 덮어쓰기로 고친다.
    if read(odpad, &id).is_err() {
        crate::write_atomic(&path, bytes)?;
    }
    // 새 파일뿐 아니라 기존 자산도 문서보다 먼저 flush 한다.
    fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(path)?
        .sync_all()?;
    #[cfg(unix)]
    {
        fs::File::open(&dir)?.sync_all()?;
        if let Some(parent) = dir.parent() {
            // 상대 경로(`a.odpad`)의 부모는 빈 경로라 열 수 없다 — 현재 폴더다(CLI 가 상대 경로로 부른다).
            let parent = if parent.as_os_str().is_empty() { Path::new(".") } else { parent };
            fs::File::open(parent)?.sync_all()?;
        }
    }
    Ok(id)
}

/// 호스트 대화상자가 인정한 정확한 실제 경로만 읽는다. 승인 목록은 웹 인자에서 받으면 안 된다.
pub fn import_picked(odpad: &Path, picked: &Path, approved: &[PathBuf]) -> Result<String> {
    if !picked.is_absolute() {
        return Err(invalid("그림 경로는 절대 경로여야 합니다"));
    }
    let path = fs::canonicalize(picked)?;
    if !approved.iter().any(|p| p == &path) {
        return Err(invalid("대화상자가 인정하지 않은 그림 경로입니다"));
    }
    plain(&path, false)?;
    let bytes = fs::read(&path)?;
    if mime(&bytes).is_none() {
        return Err(invalid("지원하지 않는 그림 형식입니다"));
    }
    put(odpad, &bytes)
}

/// 브라우저에 실행 가능한 SVG/HTML 을 전달하지 않는다. 실제 디코딩은 화면에서 한다.
pub fn mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("image/jpeg")
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        Some("image/webp")
    } else {
        None
    }
}

/// C1 의 비해시 id 는 옛 불투명 값으로 보존한다. 읽히는 sha256 자산은 문서보다 먼저 fsync 하고,
/// 없거나 손상된 자산은 건너뛴다(문서 참조는 그대로). 그 일로 저장 전체를 거부하면 편집을 잃는다.
/// 건너뛴 id 를 돌려준다.
pub(crate) fn before_write(odpad: &Path, doc: &Document) -> Result<Vec<String>> {
    let mut missing = Vec::new();
    for id in referenced(doc).into_iter().filter(|id| image::is_asset_id(id)) {
        match read(odpad, &id) {
            Ok(bytes) => {
                put_locked(odpad, &bytes)?;
            }
            Err(_) => missing.push(id),
        }
    }
    Ok(missing)
}

fn opaque(doc: &Document) -> bool {
    fn walk(sections: &[Section]) -> bool {
        sections.iter().any(|s| {
            s.regions.iter().any(|r| match &r.body {
                RegionBody::Unknown(_) => true,
                RegionBody::Image(spec) => {
                    image::check(spec).is_err()
                        || image::string(spec, "select")
                            .ok()
                            .flatten()
                            .is_some_and(|s| !s.trim().is_empty())
                        || image::string(spec, "asset_id")
                            .ok()
                            .flatten()
                            .is_some_and(|id| !id.is_empty() && !image::is_asset_id(&id))
                        || !r.extra.is_empty()
                }
                _ => !r.extra.is_empty(),
            }) || !s.extra.is_empty()
                || walk(&s.children)
        })
    }
    doc.meta.format_version > crate::WORKBENCH_FORMAT_VERSION
        || !doc.meta.extra.is_empty()
        || walk(&doc.sections)
}

/// 어느 자산을 가리킬지 알 수 없는 영역의 id(`opaque` 중 영역 몫): 모르는 종류, 선택식·옛 id·깨진 모양의 그림.
/// 배포용 저장은 이런 영역이 있고 원본에 자산이 있으면 거절한다(미참조 자산을 통째로 복사하지 않으므로 잃거나 새므로).
pub(crate) fn undecidable(doc: &Document) -> Vec<String> {
    fn walk(sections: &[Section], out: &mut Vec<String>) {
        for s in sections {
            for r in &s.regions {
                let unsure = match &r.body {
                    RegionBody::Unknown(_) => true,
                    RegionBody::Image(spec) => {
                        image::check(spec).is_err()
                            || image::string(spec, "select").ok().flatten().is_some_and(|s| !s.trim().is_empty())
                            || image::string(spec, "asset_id").ok().flatten().is_some_and(|id| !id.is_empty() && !image::is_asset_id(&id))
                    }
                    _ => false,
                };
                if unsure {
                    out.push(r.id.clone());
                }
            }
            walk(&s.children, out);
        }
    }
    let mut out = Vec::new();
    walk(&doc.sections, &mut out);
    out
}

/// 문서 옆 자산 폴더에 자산 id 파일이 하나라도 있는가. 폴더가 없으면 거짓, 읽을 수 없으면(확신할 수 없으니) 참.
pub(crate) fn has_assets(odpad: &Path) -> bool {
    match fs::read_dir(dir_of(odpad)) {
        Ok(mut it) => it.any(|e| e.is_ok_and(|e| image::is_asset_id(&e.file_name().to_string_lossy()))),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// 문서는 저장됐으나 정리만 실패한 경우를 저장 실패와 구분한다.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct SaveReport {
    pub removed: usize,
    pub cleanup_warning: Option<String>,
    /// 문서가 참조하지만 자산 폴더에 없거나 손상돼 건너뛴 자산 id(문서 참조는 그대로 저장했다).
    pub missing: Vec<String>,
}

/// 복사할 자산을 fsync 하고 문서 원자 저장이 성공한 뒤에만 필요 없는 자산을 정리한다.
/// `protected` 에 undo/redo·저널·미확정 편집의 id 를 모두 넣는다(undo/redo 는 `Engine::history_asset_ids`).
/// 다른 이름 저장(`source`)은 원본 자산 폴더에서 복사하고, 어느 쪽에도 없는 자산은 건너뛴다.
/// 다른 쓰기 주체(기존 crate::write 포함)가 같은 문서를 동시에 쓰지 않도록 호스트가 보장한다.
pub fn save(
    odpad: &Path,
    doc: &Document,
    source: Option<&Path>,
    protected: &BTreeSet<String>,
) -> Result<SaveReport> {
    save_guarded(odpad, doc, source, protected, &|| Ok(()))
}

/// `save` 인데 문서 교체 직전에 `before_rename` 을 부른다(`crate::write_guarded`). 오류면 문서를 쓰지 않는다.
pub fn save_guarded(
    odpad: &Path,
    doc: &Document,
    source: Option<&Path>,
    protected: &BTreeSet<String>,
    before_rename: &dyn Fn() -> std::io::Result<()>,
) -> Result<SaveReport> {
    save_with(odpad, doc, source, protected, before_rename, false, false)
}

/// `save` 인데 문서가 참조하는 자산이 하나라도 대상 폴더에 없으면(원본에서도 못 옮김) **문서를 쓰지 않고** `SaveReport::missing` 에 담아 돌려준다.
/// 이번 호출이 새로 쓴 자산 파일(새로 만든 빈 폴더 포함)은 지운다. 다른 이름 저장처럼 기존 대상 문서를 자산 없이 덮으면 안 되는 호출자용.
pub fn save_strict(odpad: &Path, doc: &Document, source: Option<&Path>, protected: &BTreeSet<String>) -> Result<SaveReport> {
    save_with(odpad, doc, source, protected, &|| Ok(()), false, true)
}

/// 배포용 저장(`protect::export_protected`)의 자산 저장: 원본 폴더 통째 복사(`opaque`) 없이 사본 문서가 실제로 가리키는 자산만 복사한다.
/// 어느 자산을 가리킬지 모르는 영역은 호출자가 미리 거절한다(`undecidable`).
pub(crate) fn save_exact(odpad: &Path, doc: &Document, source: Option<&Path>, before_rename: &dyn Fn() -> std::io::Result<()>) -> Result<SaveReport> {
    save_with(odpad, doc, source, &BTreeSet::new(), before_rename, true, false)
}

fn save_with(
    odpad: &Path,
    doc: &Document,
    source: Option<&Path>,
    protected: &BTreeSet<String>,
    before_rename: &dyn Fn() -> std::io::Result<()>,
    exact: bool,
    strict: bool,
) -> Result<SaveReport> {
    let committed = std::cell::Cell::new(false);
    let removed = std::cell::Cell::new(0);
    let mut missing = Vec::new();
    let result = save_steps(odpad, doc, source, protected, exact, strict, &mut missing, before_rename, |phase| {
        if phase == "document_committed" {
            committed.set(true);
        }
        if phase == "asset_removed" {
            removed.set(removed.get() + 1);
        }
        Ok(())
    });
    match result {
        Ok(n) => Ok(SaveReport {
            removed: n,
            cleanup_warning: None,
            missing,
        }),
        Err(e) if committed.get() => Ok(SaveReport {
            removed: removed.get(),
            cleanup_warning: Some(e.to_string()),
            missing,
        }),
        Err(e) => Err(e),
    }
}

#[allow(clippy::too_many_arguments)] // exact(배포용 저장)·strict 가 늘어 9개 — 이 함수는 저장 한 줄기라 묶음 구조체로 쪼개지 않는다
fn save_steps(
    odpad: &Path,
    doc: &Document,
    source: Option<&Path>,
    protected: &BTreeSet<String>,
    exact: bool,
    strict: bool,
    missing: &mut Vec<String>,
    before_rename: &dyn Fn() -> std::io::Result<()>,
    checkpoint: impl Fn(&str) -> Result<()>,
) -> Result<usize> {
    let _guard = SAVING.lock().map_err(|_| invalid("자산 저장 잠금 실패"))?;
    let expected = crate::to_string(doc)?; // 문서 모양 오류면 자산도 건드리지 않는다.
    let keep = referenced(doc)
        .into_iter()
        .chain(protected.iter().cloned())
        .collect::<BTreeSet<_>>();
    // 이력에만 남은 선택식(protected 의 ANY_ASSET)도 현재 문서의 선택식처럼 어느 자산을 부를지 모른다.
    // 배포용 저장은 가릴 수 없는 영역이 사본에 남으면 대상 폴더 자산을 정리하지 않는다(복사는 참조된 것만).
    let uncertain = if exact { !undecidable(doc).is_empty() } else { opaque(doc) || protected.contains(pad_core::ANY_ASSET) };
    // 문서를 쓰기 전 단계: 쓰지 못하면 이번 호출이 새로 만든 자산 파일(과 새로 만든 빈 폴더)을 지운다. false = strict 인데 자산이 모자라 문서를 쓰지 않았다.
    let dir = dir_of(odpad);
    let dir_existed = fs::symlink_metadata(&dir).is_ok();
    let mut created: Vec<PathBuf> = Vec::new();
    let before_commit = (|| -> Result<bool> {
        if let Some(src) = source {
            let mut copy = keep.clone();
            // 동적 선택식·미래 종류의 잠재 참조를 잃지 않게 다른 이름 저장은 전부 복사한다.
            if uncertain && !exact && dir_of(src).exists() {
                plain(&dir_of(src), true)?;
                for e in fs::read_dir(dir_of(src))? {
                    let name = e?.file_name().to_string_lossy().into_owned();
                    if image::is_asset_id(&name) {
                        copy.insert(name);
                    }
                }
            }
            for id in copy.iter().filter(|id| image::is_asset_id(id)) {
                // 원본에도 없는 id(낡은 protected 등)는 건너뛴다. 참조된 것이면 아래 before_write 가 missing 으로 알린다.
                if read(odpad, id).is_err()
                    && let Ok(bytes) = read(src, id)
                {
                    let path = dir.join(id);
                    let fresh = fs::symlink_metadata(&path).is_err();
                    put_locked(odpad, &bytes)?;
                    if fresh {
                        created.push(path);
                    }
                }
            }
        }
        checkpoint("assets_synced")?;
        *missing = before_write(odpad, doc)?;
        if strict && !missing.is_empty() {
            return Ok(false);
        }
        checkpoint("before_document")?;
        crate::write_guarded(odpad, doc, before_rename)?;
        Ok(true)
    })();
    if !matches!(before_commit, Ok(true)) {
        for path in &created {
            let _ = fs::remove_file(path);
        }
        if !dir_existed {
            let _ = fs::remove_dir(&dir); // 비어 있을 때만 지워진다
        }
        return before_commit.map(|_| 0);
    }
    checkpoint("document_committed")?;
    // 저장된 문서가 참조하게 된 자산은 더 이상 '고른 직후' 보호 대상이 아니다.
    let pending = {
        let mut pending = PENDING.lock().map_err(|_| invalid("자산 보호 목록 잠금 실패"))?;
        for id in referenced(doc) {
            pending.remove(&dir_of(odpad).join(id));
        }
        pending.clone()
    };
    // 성공한 문서 바이트·미해석 참조·복구 저널을 확인하고서만 정리한다.
    let mut journal = odpad.as_os_str().to_owned();
    journal.push(".journal");
    if uncertain
        || Path::new(&journal).exists()
        || fs::read(odpad)? != expected.as_bytes()
        || !dir_of(odpad).exists()
    {
        return Ok(0);
    }
    plain(&dir_of(odpad), true)?;
    let mut remove = Vec::new();
    for e in fs::read_dir(dir_of(odpad))? {
        let e = e?;
        let name = e.file_name().to_string_lossy().into_owned();
        if image::is_asset_id(&name) && !keep.contains(&name) && !pending.contains(&e.path()) {
            plain(&e.path(), false)?;
            read(odpad, &name)?; // 다른 파일·손상 파일은 자동 삭제하지 않는다.
            remove.push(e.path());
        }
    }
    let mut n = 0;
    for path in remove {
        fs::remove_file(path)?;
        n += 1;
        checkpoint("asset_removed")?;
    }
    Ok(n)
}

/// 경로를 글자만으로 정리한 칸 목록: `/`·`\` 를 같게, `.`·빈 칸 제거, `..` 는 앞 칸을 지움, ASCII 대소문자 무시, `\\?\` 접두어 제거. 링크는 풀지 않는다.
pub fn lexical(p: &Path) -> Vec<String> {
    let s = p.to_string_lossy();
    let mut out: Vec<String> = Vec::new();
    for part in s.trim_start_matches(r"\\?\").split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                out.pop();
            }
            _ => out.push(part.to_ascii_lowercase()),
        }
    }
    out
}

/// 내보낸 html·md 가 상대 참조하는 그림을 옮긴다: 문서가 쓰는 그림을 원본 옆 `.assets` 에서 내보낸 파일 옆 같은 이름 폴더로 복사한다
/// (같은 폴더·이미 같은 내용이면 건너뜀, 링크는 쓰지 않고 내용이 다른 기존 파일은 덮지 않는다). 옮기지 못한 수를 돌려준다. 앱 `doc_export` 와 콘솔 `export` 가 같이 쓴다.
pub fn copy_assets(src_odpad: &Path, out: &Path, doc: &Document) -> usize {
    let abs = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let (src_odpad, out) = (abs(src_odpad), abs(out));
    let from = dir_of(&src_odpad);
    // 내보낸 글이 가리키는 폴더 이름: 계산서는 `<이름>.assets`, 보드는 `<이름>.odboard.assets`(판 자신의 그림 폴더 이름 — `export::asset_path` 와 같다).
    // 판 곁에 내보내면 그 폴더가 곧 판의 그림 폴더라 복사하지 않고, 다른 폴더로 내보낼 때만 같은 이름으로 옮긴다. 같은 이름 계산서의 `<이름>.assets` 는 건드리지 않는다.
    let Some(stem) = src_odpad.file_stem().map(|s| s.to_string_lossy().into_owned()) else { return 0 };
    let name = if doc.board.is_empty() { format!("{stem}.assets") } else { format!("{stem}.odboard.assets") };
    let Some(to) = out.parent().map(|d| d.join(name)) else { return 0 };
    let ids = referenced(doc);
    if ids.is_empty() || lexical(&from) == lexical(&to) {
        return 0;
    }
    let is_link = |p: &Path| fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
    let copy = |id: &String| -> std::result::Result<(), String> {
        let bytes = read(&src_odpad, id).map_err(|e| e.to_string())?;
        let dest = to.join(id);
        if is_link(&to) || is_link(&dest) {
            return Err("링크는 쓰지 않습니다".into());
        }
        fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        if dest.exists() {
            return if fs::read(&dest).is_ok_and(|b| b == bytes) { Ok(()) } else { Err("같은 이름의 다른 파일이 있어 덮지 않습니다".into()) };
        }
        crate::write_atomic(&dest, &bytes).map_err(|e| e.to_string())
    };
    ids.iter().filter(|id| copy(id).is_err()).count()
}

/// `copy_assets` 가 `failed` > 0 개를 못 옮겼을 때 응답에 싣는 알림 글.
pub fn copy_notice(failed: usize) -> String {
    format!("그림 {failed}개를 옮기지 못했습니다(내보낸 문서의 그림 링크가 깨집니다)")
}

/// 경로·승인 목록은 받지 않는 읽기 전용 명령. 파일 접근에는 호스트의 문서 경로가 별도로 필요하다.
pub fn inspect(
    doc: &Document,
    args: &serde_json::Value,
) -> std::result::Result<serde_json::Value, String> {
    if args
        .as_object()
        .is_none_or(|a| a.keys().any(|k| k != "region"))
    {
        return Err("그림 명령에는 region 만 전달할 수 있습니다".into());
    }
    fn find<'a>(sections: &'a [Section], id: &str) -> Option<&'a image::Spec> {
        for s in sections {
            for r in &s.regions {
                if r.id == id {
                    return match &r.body {
                        RegionBody::Image(spec) => Some(spec),
                        _ => None,
                    };
                }
            }
            if let Some(spec) = find(&s.children, id) {
                return Some(spec);
            }
        }
        None
    }
    let id = args["region"].as_str().ok_or("그림 영역 id 가 없습니다")?;
    let spec = find(&doc.sections, id).ok_or("그림 영역을 찾지 못했습니다")?;
    image::check(spec)?;
    Ok(
        serde_json::json!({"asset_id":image::string(spec,"asset_id")?, "alt":image::string(spec,"alt")?, "select":image::string(spec,"select")?, "reads":image::reads(spec)}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use pad_core::{RawSpec, Region};
    use std::{
        error::Error as StdError,
        sync::atomic::{AtomicU64, Ordering},
    };
    type TestResult = std::result::Result<(), Box<dyn StdError>>;
    fn dir() -> Result<PathBuf> {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../target/image-tests")
            .join(format!(
                "{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|e| invalid(e.to_string()))?
                    .as_nanos(),
                SEQ.fetch_add(1, Ordering::Relaxed)
            ));
        fs::create_dir_all(&p)?;
        Ok(p)
    }
    fn doc(id: &str) -> Document {
        Document {
            id: "image-test".into(),
            sections: vec![Section {
                id: "s".into(),
                regions: vec![Region {
                    id: "i".into(),
                    body: RegionBody::Image(RawSpec {
                        fields: vec![
                            ("asset_id".into(), serde_json::json!(id).to_string()),
                            ("alt".into(), "\"도면\"".into()),
                        ],
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }
    }
    #[test]
    fn golden_sha256_nist_vectors_and_padding() {
        assert_eq!(
            id_of(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            id_of(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            id_of(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            id_of(&vec![b'a'; 1_000_000]),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }
    #[test]
    fn regression_put_deduplicates_and_save_as_copies_before_commit() -> TestResult {
        let d = dir()?;
        let a = d.join("a.odpad");
        let b = d.join("b.odpad");
        let id = put(&a, b"image")?;
        assert_eq!(put(&a, b"image")?, id);
        assert_eq!(fs::read_dir(dir_of(&a))?.count(), 1);
        save(&a, &doc(&id), None, &BTreeSet::new())?;
        save(&b, &doc(&id), Some(&a), &BTreeSet::new())?;
        assert_eq!(read(&b, &id)?, b"image");
        assert_eq!(
            crate::read(&b)?.0.sections[0].regions,
            doc(&id).sections[0].regions
        );
        Ok(())
    }
    /// 엄격 저장: 자산이 모자라면 기존 대상 문서를 바꾸지 않고 `missing` 으로 알리며, 이번 호출이 새로 쓴 자산도 남기지 않는다. 대상에 자산이 이미 있으면 원본 없이도 저장한다.
    #[test]
    fn regression_strict_save_keeps_existing_target_document_when_assets_are_missing() -> TestResult {
        let d = dir()?;
        let (a, b, c) = (d.join("a.odpad"), d.join("b.odpad"), d.join("c.odpad"));
        let (have, lack) = (put(&a, b"have")?, id_of(b"lack"));
        let old = doc(&have);
        save(&b, &old, Some(&a), &BTreeSet::new())?;
        let before = fs::read(&b)?;
        let mut two = doc(&have);
        two.sections[0].regions.push(doc(&lack).sections[0].regions[0].clone());
        two.sections[0].regions[1].id = "j".into();
        let report = save_strict(&b, &two, Some(&a), &BTreeSet::new())?;
        assert_eq!(report.missing, std::slice::from_ref(&lack));
        assert_eq!(fs::read(&b)?, before, "자산이 모자라면 대상 문서는 그대로");
        // 대상에 이미 있는 자산은 원본(없음) 없이도 통과.
        let report = save_strict(&b, &old, None, &BTreeSet::new())?;
        assert!(report.missing.is_empty());
        // 새 대상: 문서도 자산 폴더도 만들지 않는다.
        let report = save_strict(&c, &two, Some(&a), &BTreeSet::new())?;
        assert_eq!(report.missing.len(), 1);
        assert!(!c.exists() && !dir_of(&c).exists(), "새로 쓴 자산·폴더를 지운다");
        Ok(())
    }
    #[test]
    fn regression_interruptions_never_publish_missing_assets_or_delete_old() -> TestResult {
        for stop in ["assets_synced", "before_document", "document_committed"] {
            let d = dir()?;
            let a = d.join("a.odpad");
            let b = d.join("b.odpad");
            let old = put(&a, b"old")?;
            save(&a, &doc(&old), None, &BTreeSet::new())?;
            let fresh = put(&b, b"fresh")?;
            let result = save_steps(&a, &doc(&fresh), Some(&b), &BTreeSet::new(), false, false, &mut Vec::new(), &|| Ok(()), |phase| {
                if phase == stop {
                    Err(invalid("저장 중 끊김"))
                } else {
                    Ok(())
                }
            });
            assert!(result.is_err());
            let saved = crate::read(&a)?.0;
            for id in referenced(&saved) {
                assert!(read(&a, &id).is_ok());
            }
            assert_eq!(read(&a, &old)?, b"old", "정리는 성공 응답 뒤에만");
            assert_eq!(
                referenced(&saved).contains(&fresh),
                stop == "document_committed"
            );
        }
        Ok(())
    }
    #[test]
    fn edge_missing_or_corrupt_asset_does_not_block_save_and_is_reported() -> TestResult {
        let p = dir()?.join("a.odpad");
        let old = put(&p, b"old")?;
        save(&p, &doc(&old), None, &BTreeSet::new())?;
        let gone = id_of(b"missing");
        let report = save(&p, &doc(&gone), None, &BTreeSet::new())?;
        assert_eq!(report.missing, vec![gone.clone()]);
        assert!(referenced(&crate::read(&p)?.0).contains(&gone), "문서 참조는 그대로");
        fs::write(dir_of(&p).join(&old), b"corrupt")?;
        assert_eq!(save(&p, &doc(&old), None, &BTreeSet::new())?.missing, vec![old]);
        Ok(())
    }
    #[test]
    fn regression_collect_only_after_commit_and_keep_undo_and_other_files() -> TestResult {
        let p = dir()?.join("a.odpad");
        let current = put(&p, b"current")?;
        let undo = put(&p, b"undo")?;
        let garbage = id_of(b"garbage"); // put 하지 않고 파일로 둔다 — put 한 자산은 참조되기 전까지 보호된다
        fs::write(dir_of(&p).join(&garbage), b"garbage")?;
        fs::write(dir_of(&p).join("readme.txt"), b"keep")?;
        assert_eq!(
            save(&p, &doc(&current), None, &BTreeSet::from([undo.clone()]))?.removed,
            1
        );
        assert!(read(&p, &undo).is_ok());
        assert!(read(&p, &garbage).is_err());
        assert!(dir_of(&p).join("readme.txt").exists());
        Ok(())
    }
    #[test]
    fn edge_failed_document_commit_does_not_collect() -> TestResult {
        let p = dir()?.join("directory.odpad");
        let id = put(&p, b"old")?;
        fs::create_dir(&p)?;
        assert!(save(&p, &Document::default(), None, &BTreeSet::new()).is_err());
        assert!(read(&p, &id).is_ok());
        Ok(())
    }
    #[test]
    fn edge_dynamic_save_as_copies_all_and_journal_blocks_collection() -> TestResult {
        let d = dir()?;
        let a = d.join("a.odpad");
        let b = d.join("b.odpad");
        let id = put(&a, b"static")?;
        let dynamic = put(&a, b"dynamic")?;
        let mut document = doc(&id);
        if let RegionBody::Image(s) = &mut document.sections[0].regions[0].body {
            s.fields.push(("select".into(), "\"picture\"".into()));
        }
        save(&b, &document, Some(&a), &BTreeSet::new())?;
        assert!(read(&b, &dynamic).is_ok());
        fs::write(d.join("b.odpad.journal"), b"recovery")?;
        assert_eq!(save(&b, &doc(&id), None, &BTreeSet::new())?.removed, 0);
        assert!(read(&b, &dynamic).is_ok());
        Ok(())
    }
    #[test]
    fn edge_paths_and_unapproved_import_are_rejected() -> TestResult {
        let d = dir()?;
        let p = d.join("a.odpad");
        let picked = d.join("picked.png");
        fs::write(&picked, b"\x89PNG\r\n\x1a\nexample")?;
        assert!(import_picked(&p, &picked, &[]).is_err());
        let approved = fs::canonicalize(&picked)?;
        let id = import_picked(&p, &picked, &[approved])?;
        assert!(read(&p, &id).is_ok());
        for id in ["../escape", "C:/secret", "x:ads", &"A".repeat(64)] {
            assert!(read(&p, id).is_err());
        }
        assert!(import_picked(&p, Path::new("picked.png"), &[]).is_err());
        assert!(inspect(&doc(&id), &serde_json::json!({"region":"i", "path":picked})).is_err());
        Ok(())
    }
    #[test]
    fn edge_asset_directory_and_entry_must_be_plain() -> TestResult {
        let p = dir()?.join("a.odpad");
        fs::write(dir_of(&p), b"not a directory")?;
        assert!(put(&p, b"x").is_err());
        let p = dir()?.join("b.odpad");
        let id = put(&p, b"x")?;
        fs::create_dir(dir_of(&p).join(id_of(b"other")))?;
        assert!(
            save(&p, &doc(&id), None, &BTreeSet::new())?
                .cleanup_warning
                .is_some()
        );
        assert!(read(&p, &id).is_ok());
        Ok(())
    }
}
