// `.md` 파일 열기 요청(R0672, 사용자 2026-11-24 "노트가 MD파일들을 관리하는데 이게 무슨 일이지?"):
// 런처가 파일마다 `ergo-note.exe <경로>` 로 띄운다. 첫 실행의 명령줄 인자와 둘째 실행(단일 인스턴스 콜백)의 인자에서 `.md`·`.markdown` 파일 경로를 뽑아
// 줄에 세워 두고, 웹이 준비되면 가져간다(준비 전에 온 것을 잃지 않게). R0714: 이 파일은 플러그인 crate 로 옮겼다 — 단독판(src-tauri)과 ErgoDesigner 노트 탭이 같은 줄을 쓴다.
// 출처: ErgoPad crates/pad-app/src/lib.rs `open_arg`·`queue_args`·`take_pending` 의 방식(같은 저작권자 MIT) — 확장자가 둘이고 여러 개를 받는 쪽으로 바꿨다.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

fn is_md(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md") || e.eq_ignore_ascii_case("markdown"))
}

/// 명령줄 인자(첫 값은 실행 파일)에서 열 노트 파일 경로를 차례로 뽑는다.
/// 옵션 꼴(`-` 로 시작)·`.md`/`.markdown` 이 아닌 것·없는 파일·폴더는 건너뛴다. 상대 경로는 `cwd` 기준. 같은 경로는 한 번만.
pub fn open_md_args(args: &[String], cwd: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for arg in args.iter().skip(1) {
        let p = Path::new(arg);
        if arg.starts_with('-') || !is_md(p) {
            continue;
        }
        let full = cwd.join(p); // 절대 경로면 그대로
        if full.is_file() && !out.contains(&full) {
            out.push(full);
        }
    }
    out
}

#[derive(Default)]
struct State {
    /// 웹이 아직 못 가져간 경로(오래된 순)
    pending: Vec<String>,
    /// 지금까지 이 줄로 내보낸 경로 — 폴더 범위 허용은 이 파일의 윗 폴더에만 해 준다
    issued: HashSet<String>,
}

#[derive(Default)]
pub struct OpenQueue(Mutex<State>);

impl OpenQueue {
    /// 인자에서 열 파일을 뽑아 줄에 세운다. 세웠으면 true.
    pub fn push_args(&self, args: &[String], cwd: &Path) -> bool {
        let found = open_md_args(args, cwd);
        let Ok(mut st) = self.0.lock() else { return false };
        for p in &found {
            let s = p.to_string_lossy().to_string();
            st.issued.insert(s.clone());
            st.pending.push(s);
        }
        !found.is_empty()
    }

    /// 이미 경로로 받은 파일(ErgoDesigner 껍데기의 `--open`)을 줄에 세운다 — `open_md_args` 와 같은 검사(노트 확장자·있는 파일, 같은 경로는 한 번). 세웠으면 true.
    pub fn push_files(&self, files: &[PathBuf]) -> bool {
        let mut found: Vec<PathBuf> = Vec::new();
        for f in files {
            if is_md(f) && f.is_file() && !found.contains(f) {
                found.push(f.clone());
            }
        }
        let Ok(mut st) = self.0.lock() else { return false };
        for p in &found {
            let s = p.to_string_lossy().to_string();
            st.issued.insert(s.clone());
            st.pending.push(s);
        }
        !found.is_empty()
    }

    /// 웹이 아직 못 가져간 경로를 모두 꺼낸다(오래된 순).
    pub fn take(&self) -> Vec<String> {
        self.0.lock().map(|mut st| std::mem::take(&mut st.pending)).unwrap_or_default()
    }

    /// `folder` 를 볼트 폴더로 열 수 있게 plugin-fs 범위에 더해도 되는가: 이 줄로 나온 `file` 의 윗 폴더(자기 자신 포함)여야 한다. 돌려주는 값 = 더할 폴더.
    pub fn folder_to_allow(&self, file: &str, folder: &str) -> Result<PathBuf, String> {
        if !self.0.lock().is_ok_and(|st| st.issued.contains(file)) {
            return Err("열기 요청으로 온 파일이 아니에요".into());
        }
        let real_file = std::fs::canonicalize(file).map_err(|e| format!("파일을 찾지 못했어요: {e}"))?;
        let real_folder = std::fs::canonicalize(folder).map_err(|e| format!("폴더를 열지 못했어요: {e}"))?;
        if !real_folder.is_dir() || !real_file.starts_with(&real_folder) {
            return Err("파일이 든 폴더가 아니에요".into());
        }
        Ok(PathBuf::from(folder))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 시험용 임시 폴더(프로세스·이름별) — 끝나면 지운다
    struct Tmp(PathBuf);
    impl Tmp {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("ergonote-openargs-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Tmp(p)
        }
        fn file(&self, rel: &str) -> PathBuf {
            let p = self.0.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, b"x").unwrap();
            p
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn argv(items: &[&str]) -> Vec<String> {
        std::iter::once("ergo-note").chain(items.iter().copied()).map(String::from).collect()
    }

    #[test]
    fn extension_is_case_insensitive_and_only_md_or_markdown() {
        let t = Tmp::new("ext");
        let a = t.file("A.MD");
        let b = t.file("b.Markdown");
        t.file("c.txt");
        t.file("d.mdx");
        t.file("noext");
        let args = argv(&[a.to_str().unwrap(), b.to_str().unwrap(), t.0.join("c.txt").to_str().unwrap(), t.0.join("d.mdx").to_str().unwrap(), t.0.join("noext").to_str().unwrap()]);
        assert_eq!(open_md_args(&args, &t.0), vec![a, b]);
    }

    #[test]
    fn relative_path_is_resolved_against_cwd() {
        let t = Tmp::new("rel");
        let f = t.file("sub/n.md");
        assert_eq!(open_md_args(&argv(&["sub/n.md"]), &t.0), vec![f]);
    }

    #[test]
    fn the_executable_option_like_missing_and_folder_arguments_are_ignored() {
        let t = Tmp::new("skip");
        let ok = t.file("ok.md");
        t.file("-opt.md");
        std::fs::create_dir_all(t.0.join("dir.md")).unwrap();
        // 첫 값은 실행 파일 이름 — 확장자가 .md 여도 열 파일이 아니다
        let mut args = vec![t.0.join("first.md").to_string_lossy().to_string()];
        t.file("first.md");
        args.extend(["--flag=1".into(), "-opt.md".into(), "missing.md".into(), "dir.md".into(), ok.to_string_lossy().to_string()]);
        assert_eq!(open_md_args(&args, &t.0), vec![ok]);
    }

    #[test]
    fn push_files_keeps_only_existing_note_files_once() {
        let t = Tmp::new("pushfiles");
        let a = t.file("a.md");
        let b = t.file("B.Markdown");
        t.file("c.txt");
        let q = OpenQueue::default();
        assert!(q.push_files(&[a.clone(), t.0.join("c.txt"), t.0.join("none.md"), a.clone(), b.clone()]));
        assert_eq!(q.take(), vec![a.to_string_lossy().to_string(), b.to_string_lossy().to_string()]);
        assert!(!q.push_files(&[t.0.join("c.txt")]), "노트 파일이 아니면 세우지 않는다");
        assert!(q.take().is_empty());
        // 줄로 나온 파일의 윗 폴더만 범위에 더할 수 있다
        q.push_files(&[a.clone()]);
        assert!(q.folder_to_allow(a.to_str().unwrap(), t.0.to_str().unwrap()).is_ok());
    }

    #[test]
    fn several_files_keep_order_and_repeats_collapse() {
        let t = Tmp::new("many");
        let a = t.file("a.md");
        let b = t.file("b.md");
        let args = argv(&[b.to_str().unwrap(), a.to_str().unwrap(), b.to_str().unwrap()]);
        assert_eq!(open_md_args(&args, &t.0), vec![b, a]);
    }

    #[test]
    fn paths_pushed_before_the_web_is_ready_wait_in_line_and_are_handed_over_once() {
        let t = Tmp::new("queue");
        let a = t.file("a.md");
        let b = t.file("b.md");
        let q = OpenQueue::default();
        assert!(!q.push_args(&argv(&["--x", "none.txt"]), &t.0)); // 열 것이 없으면 줄에 안 선다
        assert!(q.push_args(&argv(&[a.to_str().unwrap()]), &t.0)); // 첫 실행
        assert!(q.push_args(&argv(&[b.to_str().unwrap()]), &t.0)); // 웹이 아직인데 둘째 실행
        assert_eq!(q.take(), vec![a.to_string_lossy().to_string(), b.to_string_lossy().to_string()]);
        assert!(q.take().is_empty()); // 이미 넘김
        assert!(q.push_args(&argv(&[a.to_str().unwrap()]), &t.0));
        assert_eq!(q.take(), vec![a.to_string_lossy().to_string()]); // 같은 파일을 또 열라고 하면 다시 온다
    }

    #[test]
    fn folder_scope_is_given_only_to_ancestors_of_a_file_that_came_through_the_line() {
        let t = Tmp::new("scope");
        let f = t.file("deep/er/n.md");
        let other = t.file("other/o.md");
        let q = OpenQueue::default();
        q.push_args(&argv(&[f.to_str().unwrap()]), &t.0);
        let fs = f.to_string_lossy().to_string();
        let parent = f.parent().unwrap();
        assert_eq!(q.folder_to_allow(&fs, parent.to_str().unwrap()), Ok(parent.to_path_buf())); // 바로 윗 폴더
        assert_eq!(q.folder_to_allow(&fs, t.0.to_str().unwrap()), Ok(t.0.clone())); // 더 위 폴더(알고 있던 볼트)
        assert!(q.folder_to_allow(&fs, other.parent().unwrap().to_str().unwrap()).is_err()); // 파일을 품지 않는 폴더
        assert!(q.folder_to_allow(&other.to_string_lossy(), other.parent().unwrap().to_str().unwrap()).is_err()); // 줄로 나온 적 없는 파일
        assert!(q.folder_to_allow(&fs, &fs).is_err()); // 폴더가 아님
        assert!(q.folder_to_allow(&fs, t.0.join("nope").to_str().unwrap()).is_err()); // 없는 폴더
    }
}
