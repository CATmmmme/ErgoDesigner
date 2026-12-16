//! 파일 열기 길(R0714, 사용자 2026-12-01): `ergo-designer --open <경로>` — 파일 연결(`"<ergo-designer.exe>" --open "%1"`)이 첫 실행으로도, 이미 켜진 창에 넘기는 두 번째 실행으로도 부른다.
//! 확장자로 탭을 가른다(대소문자 무시): `.odpad`·`.odboard`·`.mdproj` → 패드 탭 · `.md`·`.markdown` → 노트 탭 · 그 밖은 열지 않고 알린다.
//! 열기는 각 탭이 이미 가진 길을 쓴다 — 패드는 단독판 둘째 실행과 같은 열기 대기열(`ergo_pad_plugin::open_file`),
//! 노트는 단독판과 같은 줄(`OpenQueue`)에 세우고 웹의 `window.__ergoOpenFiles()` 를 부른다(볼트 안이면 그 노트만·밖이면 그 폴더를 볼트로 열기 전에 한 번 묻기 — ErgoNote `ui/openfiles.js`).
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

/// 파일이 갈 탭
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dest {
    Pad,
    Note,
}

impl Dest {
    /// 탭 id(tabs.json)
    pub fn tab(self) -> &'static str {
        match self {
            Dest::Pad => "pad",
            Dest::Note => "note",
        }
    }
}

/// 확장자로 갈 탭을 정한다. 모르는 확장자·확장자 없음은 None.
pub fn dest_of(p: &Path) -> Option<Dest> {
    let ext = p.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "odpad" | "odboard" | "mdproj" => Some(Dest::Pad),
        "md" | "markdown" => Some(Dest::Note),
        _ => None,
    }
}

/// 실행 인자에서 `--open <값>`·`--open=<값>` 의 비어 있지 않은 값들(여러 번 줄 수 있다). 실행 파일(첫 값)은 건너뛰지 않는다 — `--open` 뒤 값만 본다.
fn open_values(args: &[String]) -> Vec<&str> {
    let mut out = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let v = if a == "--open" { it.next().map(String::as_str) } else { a.strip_prefix("--open=") };
        out.extend(v.filter(|v| !v.is_empty()));
    }
    out
}

/// `--open <경로>` 의 파일 경로들. 상대 경로는 `cwd` 기준으로 절대화한다. `ergo://` 링크는 파일이 아니라서 뺀다(`link_args`).
pub fn open_args(args: &[String], cwd: &Path) -> Vec<PathBuf> {
    open_values(args).into_iter().filter(|v| !crate::links::is_link(v)).map(|v| cwd.join(v)).collect() // 절대 경로면 그대로
}

/// `--open ergo://…` 의 링크들(R0726 — 프로토콜 등록은 `"<ergo-designer.exe>" --open "%1"`)
pub fn link_args(args: &[String]) -> Vec<String> {
    open_values(args).into_iter().filter(|v| crate::links::is_link(v)).map(str::to_owned).collect()
}

/// 파일들을 탭별로 묶는다(탭이 처음 나온 순서, 탭 안에서는 받은 순서) + 열 수 없는 것들.
pub fn group(files: &[PathBuf]) -> (Vec<(Dest, Vec<PathBuf>)>, Vec<PathBuf>) {
    let mut groups: Vec<(Dest, Vec<PathBuf>)> = Vec::new();
    let mut skipped = Vec::new();
    for f in files {
        match dest_of(f) {
            Some(d) => match groups.iter_mut().find(|(g, _)| *g == d) {
                Some((_, v)) => v.push(f.clone()),
                None => groups.push((d, vec![f.clone()])),
            },
            None => skipped.push(f.clone()),
        }
    }
    (groups, skipped)
}

/// 첫 실행에서 처음 보일 탭 — `--open` 이 있고 `--first`·`--tab` 이 없을 때(마지막 탭이 잠깐 비치지 않게). 열 파일이 없으면 None.
pub fn first_tab(files: &[PathBuf]) -> Option<&'static str> {
    group(files).0.first().map(|(d, _)| d.tab())
}

/// 파일들을 확장자별 탭으로 보낸다. 마지막으로 보낸 탭이 아니라 **처음 나온 탭**을 보인다(받은 순서의 첫 파일). 열 수 없는 것은 알린다. 탭 만들기를 부르니 주 스레드·이벤트 처리기 밖에서 부른다.
pub fn dispatch(app: &AppHandle, files: Vec<PathBuf>) {
    if files.is_empty() {
        return;
    }
    let (groups, skipped) = group(&files);
    // 보이는 탭은 맨 뒤에 한 번 — 중간에 탭을 오가면 깜박인다
    let mut show: Option<&'static str> = None;
    for (dest, paths) in groups {
        show.get_or_insert(dest.tab());
        if let Err(e) = send(app, dest, paths) {
            notify(app, &format!("{} 탭으로 열지 못했습니다 — {e}", dest.tab_title()));
        }
    }
    if let Some(id) = show {
        if let Err(e) = crate::tabs::open_or_show(app, id) {
            eprintln!("--open: {id}: {e}");
        }
    }
    if !skipped.is_empty() {
        let names: Vec<String> = skipped.iter().map(|p| p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())).collect();
        notify(app, &format!("ErgoDesigner 가 열 수 없는 파일입니다 — 패드 문서(.odpad·.odboard)·노트(.md)만 열어요.\n\n{}", names.join("\n")));
    }
}

impl Dest {
    fn tab_title(self) -> &'static str {
        match self {
            Dest::Pad => "패드",
            Dest::Note => "노트",
        }
    }
}

/// 한 탭에 파일을 건넨다(그 탭을 만들고 건넨다 — 보이기는 `dispatch` 가 한다)
fn send(app: &AppHandle, dest: Dest, paths: Vec<PathBuf>) -> Result<(), String> {
    match dest {
        Dest::Pad => {
            crate::tabs::preload(app, "pad")?;
            let queued = paths.iter().filter(|p| ergo_pad_plugin::open_file(app, p)).count();
            if queued == 0 { Err("열 수 있는 문서 파일이 없습니다(파일이 없거나 형식이 다릅니다)".into()) } else { Ok(()) }
        }
        Dest::Note => {
            crate::tabs::preload(app, "note")?;
            if !app.state::<ergo_note_plugin::open_args::OpenQueue>().push_files(&paths) {
                return Err("열 수 있는 노트 파일이 없습니다(파일이 없습니다)".into());
            }
            // 화면이 이미 떠 있으면 줄을 가져가게 한다 — 이제 만든 화면은 시작할 때 스스로 가져간다(줄을 먼저 세웠으니 놓치지 않는다)
            if let Some(wv) = app.get_webview(&crate::tabs::tab_label("note")) {
                let _ = wv.eval("window.__ergoOpenFiles && window.__ergoOpenFiles()");
            }
            Ok(())
        }
    }
}

/// 사용자에게 알린다(껍데기에는 알림 창구가 없어 짧은 대화상자 — 눌러야 하는 것이 없는 안내).
pub(crate) fn notify(app: &AppHandle, text: &str) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
    eprintln!("[ErgoDesigner] {text}");
    let mut d = app.dialog().message(text).title("ErgoDesigner").kind(MessageDialogKind::Info);
    if let Some(w) = app.get_window(crate::tabs::MAIN) {
        d = d.parent(&w);
    }
    d.show(|_| {});
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(items: &[&str]) -> Vec<String> {
        items.iter().map(|a| (*a).to_string()).collect()
    }

    #[test]
    fn extension_picks_the_tab_in_any_case() {
        for (name, want) in [
            ("계산.odpad", Some(Dest::Pad)),
            ("P.MDPROJ", Some(Dest::Pad)),
            ("프로젝트.odboard", Some(Dest::Pad)),
            ("B.ODBOARD", Some(Dest::Pad)),
            ("n.md", Some(Dest::Note)),
            ("n.Markdown", Some(Dest::Note)),
            ("a.dwg", None),
            ("B.DXF", None),
            ("a.pdf", None),
            ("noext", None),
            ("a.odpad.bak", None),
            ("a.odboard.journal", None),
        ] {
            assert_eq!(dest_of(Path::new(name)), want, "{name}");
        }
    }

    #[test]
    fn open_args_take_both_forms_repeatably_and_absolutize_with_cwd() {
        let cwd = Path::new("/work");
        let got = open_args(&s(&["ergo-designer", "--tab", "pad", "--open", "a.odpad", "--open=/abs/b.odpad", "--profile", "/p", "--open", ""]), cwd);
        assert_eq!(got, vec![PathBuf::from("/work/a.odpad"), PathBuf::from("/abs/b.odpad")]);
        assert!(open_args(&s(&["ergo-designer", "--open"]), cwd).is_empty(), "값 없는 --open 은 무시");
        assert!(open_args(&s(&["ergo-designer", "a.odpad"]), cwd).is_empty(), "--open 없이 온 경로는 열지 않는다");
    }

    /// R0726: `--open ergo://…` 는 파일 경로로 풀리지 않고(cwd 를 붙이지 않는다) 링크 줄로 간다
    #[test]
    fn open_args_keep_ergo_links_apart_from_files() {
        let cwd = Path::new("/work");
        let a = s(&["ergo-designer", "--open", "ergo://note/a.md#h", "--open", "b.odpad", "--open=ergo://hub/task/x", "--open="]);
        assert_eq!(open_args(&a, cwd), vec![PathBuf::from("/work/b.odpad")]);
        assert_eq!(link_args(&a), vec!["ergo://note/a.md#h".to_string(), "ergo://hub/task/x".to_string()]);
        assert!(link_args(&s(&["ergo-designer", "--open", "a.odpad"])).is_empty());
    }

    #[test]
    fn group_keeps_first_seen_tab_order_and_collects_the_rest() {
        let files: Vec<PathBuf> = ["a.odpad", "b.dwg", "c.md", "d.odpad", "e.zip", "f.DXF"].iter().map(PathBuf::from).collect();
        let (groups, skipped) = group(&files);
        let tabs: Vec<_> = groups.iter().map(|(d, _)| d.tab()).collect();
        assert_eq!(tabs, ["pad", "note"]);
        assert_eq!(groups[0].1, vec![PathBuf::from("a.odpad"), PathBuf::from("d.odpad")]);
        assert_eq!(groups[1].1, vec![PathBuf::from("c.md")]);
        assert_eq!(skipped, vec![PathBuf::from("b.dwg"), PathBuf::from("e.zip"), PathBuf::from("f.DXF")]);
        assert_eq!(first_tab(&files), Some("pad"));
        assert_eq!(first_tab(&[PathBuf::from("x.zip")]), None);
        assert_eq!(first_tab(&[]), None);
    }

    /// 도착 탭 id 는 tabs.json 에 있는 탭이어야 한다(탭 이름을 바꾸면 여기서 걸린다)
    #[test]
    fn destinations_are_tabs_of_tabs_json() {
        let cfg: serde_json::Value = serde_json::from_str(include_str!("../tabs.json")).unwrap();
        let ids: Vec<&str> = cfg["tabs"].as_array().unwrap().iter().map(|t| t["id"].as_str().unwrap()).collect();
        for d in [Dest::Pad, Dest::Note] {
            assert!(ids.contains(&d.tab()), "{}", d.tab());
        }
    }
}
