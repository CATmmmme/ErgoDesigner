//! 뜻으로 찾기의 글감 셋(R0740, `embed.rs` 의 [`Source`]) — 노트·패드·허브.
//! - **노트**: 폴더 볼트의 `<볼트>/**/*.md` 를 Rust 가 직접 읽는다(노트 탭 웹의 색인은 Rust 가 못 본다). 노트 앱이 색인에서 빼는 폴더(`.git`·`node_modules`·`.ergo`·`.trash`·`.odyssey`)와 숨은 폴더·심볼릭 링크는 안 본다.
//!   서명 = (수정 시각, 크기). shortcut: 수정 시각을 되돌려 같은 크기로 바꾼 파일은 놓친다(패드 찾기는 ctime 도 본다) — 노트는 편집기가 늘 시각을 올린다.
//! - **패드**: 글자 찾기와 같은 캐시(`ergo_pad_plugin::search::texts`)의 영역별 글. 링크 자리 = 영역 id.
//! - **허브**: 글자 찾기와 같은 범위(`ergo_hub_plugin::link::items` — 지우지 않은 할 일·메모·회의·일정, 도면 색인 제외). 서명 = 내용 해시.
use crate::embed::{fnv64, packed_paragraph_units, Listing, Loaded, Source, Stub, Unit};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

/// 노트 앱이 색인에서 빼는 폴더 이름(`apps/note/web/js/vault-tauri.js`·`ui/ergosearch.js`)
const NOTE_SKIP_DIRS: [&str; 5] = [".git", "node_modules", ".ergo", ".trash", ".odyssey"];
const NOTE_MAX_DEPTH: usize = 16;
const NOTE_MAX_FILES: usize = 20_000;
/// 한 파일에서 읽는 바이트 상한(그 너머는 읽지 않는다) — 글자 상한은 `embed::MAX_DOC_CHARS`
const NOTE_MAX_BYTES: u64 = 1024 * 1024;

fn mtime_ns(t: SystemTime) -> u128 {
    t.duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
}

/// 패드 폴더를 정하지 않았거나 없을 때의 안내 글 — 글자 찾기(`links`)와 뜻 찾기(여기)가 같은 글을 쓴다
pub const PAD_FOLDER_UNSET: &str = "패드 폴더 설정 뒤에 쓸 수 있어요";
pub const PAD_FOLDER_MISSING: &str = "패드 폴더를 찾을 수 없어요(설정에서 다시 고르세요)";

/// 유닉스 초 → YYYY-MM-DD (그레고리력, 1970 이후). 찾기(`search`)가 쓴다.
pub fn day(unix: i64) -> String {
    if unix <= 0 {
        return String::new();
    }
    let z = unix / 86_400 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let (y, doy) = (yoe + era * 400, doe - (365 * yoe + yoe / 4 - yoe / 100));
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

// ---- 노트 ---------------------------------------------------------------------------------------

pub struct NoteSource {
    root: Option<PathBuf>,
    /// 목록에서 본 수정 시각(글감 날짜용): id → 유닉스 초
    when: HashMap<String, i64>,
}

impl NoteSource {
    /// `root` = 현재 볼트 폴더(없으면 목록이 오류 — 노트 색인이 비워진다)
    pub fn new(root: Option<PathBuf>) -> NoteSource {
        NoteSource { root, when: HashMap::new() }
    }
}

/// 볼트 안 `.md` 파일 목록: (볼트 기준 경로 `/` 구분, 서명, 수정 유닉스 초). 이름순.
/// 둘째 값은 [`NOTE_MAX_FILES`] 에 걸려 더 보지 않았는지.
pub fn walk_notes(root: &Path) -> (Vec<(String, u64, i64)>, bool) {
    walk_limited(root, NOTE_MAX_FILES)
}

fn walk_limited(root: &Path, max_files: usize) -> (Vec<(String, u64, i64)>, bool) {
    let mut out = vec![];
    let mut stack = vec![(root.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.filter_map(Result::ok) {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if ft.is_dir() {
                if depth < NOTE_MAX_DEPTH && !name.starts_with('.') && !NOTE_SKIP_DIRS.contains(&name.as_str()) {
                    stack.push((e.path(), depth + 1));
                }
            } else if ft.is_file() && !name.starts_with('.') && Path::new(&name).extension().is_some_and(|x| x.eq_ignore_ascii_case("md")) {
                let Ok(md) = e.metadata() else { continue };
                let Ok(rel) = e.path().strip_prefix(root).map(Path::to_path_buf) else { continue };
                let id = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
                let ns = md.modified().map(mtime_ns).unwrap_or(0);
                out.push((id, fnv64(&[&ns.to_le_bytes(), &md.len().to_le_bytes()]), (ns / 1_000_000_000) as i64));
                if out.len() >= max_files {
                    out.sort();
                    return (out, true);
                }
            }
        }
    }
    out.sort();
    (out, false)
}

/// 첫 줄이 `---` 인 앞머리(YAML front matter)를 뗀다. 닫는 `---` 가 없으면 그대로.
fn strip_front_matter(s: &str) -> &str {
    let Some(rest) = s.strip_prefix("---\n").or_else(|| s.strip_prefix("---\r\n")) else { return s };
    let mut off = 0;
    for line in rest.split_inclusive('\n') {
        off += line.len();
        if line.trim_end() == "---" {
            return &rest[off..];
        }
    }
    s
}

/// 노트 파일 하나의 글(앞머리 뗌). 한 번에 `NOTE_MAX_BYTES` 까지만 읽고 UTF-8 이 깨져도 읽는다.
#[cfg(test)] // 앱은 `read_note_at` 만 부른다
pub fn read_note(path: &Path) -> Option<String> {
    read_note_at(path).map(|(t, _)| t)
}

/// [`read_note`] 와 함께 떼어 낸 앞머리의 줄 수를 돌려준다 — 문단 자리가 파일의 줄 번호(편집기의 줄)와 맞게
pub fn read_note_at(path: &Path) -> Option<(String, usize)> {
    use std::io::Read;
    let mut buf = vec![];
    fs::File::open(path).ok()?.take(NOTE_MAX_BYTES).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    let all = text.trim_start_matches('\u{feff}');
    let body = strip_front_matter(all);
    let skipped = all[..all.len() - body.len()].matches('\n').count();
    Some((body.to_string(), skipped))
}

impl Source for NoteSource {
    fn app(&self) -> &'static str {
        "note"
    }
    fn list(&mut self) -> Result<Listing, String> {
        let root = self.root.as_ref().filter(|r| r.is_dir()).ok_or("노트 볼트 폴더를 정하지 않았어요")?;
        let (files, limited) = walk_notes(root);
        self.when = files.iter().map(|(id, _, w)| (id.clone(), *w)).collect();
        Ok(Listing { total: files.len(), stubs: files.into_iter().map(|(id, stamp, _)| Stub { id, stamp }).collect(), limited: limited.then_some(NOTE_MAX_FILES) })
    }
    fn load(&mut self, id: &str) -> Option<Loaded> {
        let (text, skipped) = read_note_at(&self.root.as_ref()?.join(id))?;
        let title = Path::new(id).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        // 문단마다 한 토막 — 자리는 문단 첫 줄의 줄 번호(뜻으로 찾은 덩이를 그 줄로 연다, R0747)
        Some(Loaded { title, when: day(self.when.get(id).copied().unwrap_or(0)), units: packed_paragraph_units(&text, skipped) })
    }
    fn exists(&self, id: &str) -> bool {
        self.root.as_ref().is_some_and(|r| r.join(id).is_file())
    }
}

// ---- 패드 ---------------------------------------------------------------------------------------

pub struct PadSource {
    folder: Option<PathBuf>,
    budget: Duration,
    docs: HashMap<String, ergo_pad_plugin::search::TextDoc>,
}

impl PadSource {
    /// `folder` = 패드 폴더(못 정했으면 목록이 오류), `budget` = 패드 쪽 '찾을 글' 만들기에 쓸 시간
    pub fn new(folder: Option<PathBuf>, budget: Duration) -> PadSource {
        PadSource { folder, budget, docs: HashMap::new() }
    }
}

impl Source for PadSource {
    fn app(&self) -> &'static str {
        "pad"
    }
    fn list(&mut self) -> Result<Listing, String> {
        let Some(folder) = self.folder.as_ref() else { return Err(PAD_FOLDER_UNSET.into()) };
        if !folder.is_dir() {
            return Err(PAD_FOLDER_MISSING.into());
        }
        let t = ergo_pad_plugin::search::texts(folder, self.budget);
        let stubs = t.docs.iter().map(|d| Stub { id: d.path.clone(), stamp: d.stamp }).collect();
        self.docs = t.docs.into_iter().map(|d| (d.path.clone(), d)).collect();
        Ok(Listing { stubs, total: t.files, limited: None })
    }
    fn load(&mut self, id: &str) -> Option<Loaded> {
        let d = self.docs.get(id)?;
        Some(Loaded { title: d.title().to_string(), when: day(d.when), units: d.units().map(|(r, t)| Unit { anchor: r.map(str::to_owned), text: t.to_string() }).collect() })
    }
    fn exists(&self, id: &str) -> bool {
        self.folder.as_ref().is_some_and(|f| f.join(id).is_file())   // id 가 절대 경로면 join 은 그 경로 그대로다
    }
}

// ---- 허브 ---------------------------------------------------------------------------------------

#[derive(Default)]
pub struct HubSource {
    items: HashMap<String, Loaded>,
}

impl HubSource {
    pub fn new() -> HubSource {
        HubSource::default()
    }
}

impl Source for HubSource {
    fn app(&self) -> &'static str {
        "hub"
    }
    fn list(&mut self) -> Result<Listing, String> {
        let items = ergo_hub_plugin::link::items()?;
        let mut stubs = Vec::with_capacity(items.len());
        self.items.clear();
        for c in items {
            let id = format!("{}/{}", c.kind, c.id);
            let stamp = fnv64(&[c.title.as_bytes(), c.body.as_bytes(), c.when.as_bytes()]);
            let body = c.body.chars().take(crate::embed::MAX_DOC_CHARS).collect::<String>();
            self.items.insert(id.clone(), Loaded { title: c.title, when: c.when, units: vec![Unit { anchor: None, text: body }] });
            stubs.push(Stub { id, stamp });
        }
        let total = stubs.len();
        Ok(Listing { stubs, total, limited: None })
    }
    fn load(&mut self, id: &str) -> Option<Loaded> {
        self.items.remove(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    /// 결함 찾기 2회차 6: 색인이 묵은 동안 지워진 노트는 결과 직전의 stat 확인에서 걸러진다(허브는 파일이 아니라 늘 있음)
    #[test]
    fn a_note_deleted_after_it_was_indexed_fails_the_exists_check() {
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "설계/축.md", "베어링 수명");
        let mut n = NoteSource::new(Some(t.path().to_path_buf()));
        let l = n.list().unwrap();
        assert!(l.stubs.iter().all(|s| n.exists(&s.id)));
        fs::remove_file(t.path().join("설계/축.md")).unwrap();
        assert!(!n.exists("설계/축.md"), "지운 노트는 없다고 나온다");
        assert!(!NoteSource::new(None).exists("x.md"));
        assert!(HubSource::new().exists("아무거나"), "허브는 파일이 아니라 거르지 않는다");
    }

    #[test]
    fn notes_walk_skips_what_the_note_app_skips_and_strips_front_matter() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path();
        put(r, "설계/축.md", "---\ntags: [a]\n---\n베어링 수명\n");
        put(r, "루트 메모.MD", "대문자 확장자");
        put(r, ".ergo/hub/x.md", "숨김");
        put(r, ".trash/지움.md", "휴지통");
        put(r, ".odyssey/home.md", "앱 홈");
        put(r, ".git/a.md", "깃");
        put(r, "node_modules/p/readme.md", "패키지");
        put(r, ".숨은폴더/b.md", "숨은 폴더");
        put(r, "설계/.숨은파일.md", "숨은 파일");
        put(r, "설계/그림.png", "png");
        let ids: Vec<String> = walk_notes(r).0.into_iter().map(|x| x.0).collect();
        assert_eq!(ids, ["루트 메모.MD", "설계/축.md"]);
        assert_eq!(read_note(&r.join("설계/축.md")).unwrap(), "베어링 수명\n");
        assert_eq!(strip_front_matter("---\nx\n본문"), "---\nx\n본문", "닫는 줄이 없으면 그대로");
        // 깨진 UTF-8 도 읽는다
        fs::write(r.join("깨짐.md"), [0x61, 0xff, 0x62]).unwrap();
        assert!(read_note(&r.join("깨짐.md")).unwrap().starts_with('a'));
    }

    /// R0747: 노트 문단의 자리는 파일의 줄 번호(앞머리 줄 수를 더함)라 편집기 줄과 맞는다
    #[test]
    fn note_paragraphs_are_anchored_at_file_line_numbers_including_the_front_matter() {
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "a.md", "---\ntags: [a]\n---\n첫 문단 베어링 수명 계산 식\n\n둘째 문단 하중 이야기를 길게 적는다\n");
        let mut n = NoteSource::new(Some(t.path().to_path_buf()));
        n.list().unwrap();
        let l = n.load("a.md").unwrap();
        // 짧은 문단은 이웃과 한 토막으로 묶이고(자리는 첫 문단의 줄 번호), 400자 넘게 차면 새 토막(R0747 결함 1)
        assert_eq!(l.units.iter().map(|u| u.anchor.clone().unwrap()).collect::<Vec<_>>(), ["3"]);
        let long = "가나다라마바사 ".repeat(40);
        put(t.path(), "b.md", &format!("\u{feff}앞머리 없음\n\n{long}\n\n{long}"));
        n.list().unwrap();
        assert_eq!(n.load("b.md").unwrap().units[1].anchor.as_deref(), Some("4"));
    }

    #[cfg(unix)]
    #[test]
    fn notes_walk_does_not_follow_symlinks_out_of_the_vault() {
        let t = tempfile::tempdir().unwrap();
        let out = tempfile::tempdir().unwrap();
        put(out.path(), "비밀.md", "밖의 글");
        put(t.path(), "안.md", "안의 글");
        std::os::unix::fs::symlink(out.path(), t.path().join("링크")).unwrap();
        std::os::unix::fs::symlink(out.path().join("비밀.md"), t.path().join("링크.md")).unwrap();
        let ids: Vec<String> = walk_notes(t.path()).0.into_iter().map(|x| x.0).collect();
        assert_eq!(ids, ["안.md"]);
    }

    #[test]
    fn a_changed_note_gets_a_new_stamp_and_an_unset_vault_is_an_error() {
        let t = tempfile::tempdir().unwrap();
        put(t.path(), "a.md", "하나");
        let mut s = NoteSource::new(Some(t.path().to_path_buf()));
        let before = s.list().unwrap().stubs[0].stamp;
        assert_eq!(s.list().unwrap().stubs[0].stamp, before, "그대로면 같은 서명");
        std::thread::sleep(Duration::from_millis(20));
        put(t.path(), "a.md", "하나 더 길게");
        assert_ne!(s.list().unwrap().stubs[0].stamp, before);
        let l = s.load("a.md").unwrap();
        assert_eq!((l.title.as_str(), l.units[0].text.as_str()), ("a", "하나 더 길게"));
        assert!(NoteSource::new(None).list().is_err());
        assert!(NoteSource::new(Some(t.path().join("없는폴더"))).list().is_err());
    }

    /// 결함 찾기 10: 파일이 상한을 넘으면 알린다(상한 이하는 알리지 않는다)
    #[test]
    fn a_vault_over_the_file_cap_says_it_was_cut() {
        let t = tempfile::tempdir().unwrap();
        for i in 0..5 {
            fs::write(t.path().join(format!("n{i}.md")), "글").unwrap();
        }
        let (files, cut) = walk_limited(t.path(), 3);
        assert_eq!((files.len(), cut), (3, true));
        let (files, cut) = walk_limited(t.path(), 6);
        assert_eq!((files.len(), cut), (5, false));
        let mut src = NoteSource::new(Some(t.path().to_path_buf()));
        assert_eq!(src.list().unwrap().limited, None);
    }
}
