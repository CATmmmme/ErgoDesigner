//! 같은 코드로 도는 프로그램 두 개 — DrawBOM(업무 종합 도구)과 DrawBOM_filer(도면 검색만). 원본: drawbom/core/appinfo.py
//!
//! 프로그램마다 다른 것([`AppProfile`]):
//! - `name`: 내부 이름 — 뮤텍스·설정 섹션·AUMID·update.json 의 app·옛 자료 판별(기존 자료·설치와 묶여 그대로, R0656)
//! - `pack`: 배포 zip 이름(`<pack>-<판>.zip`)과 그 최상위 폴더(R0656 — 옛 `name` 과 같았다)
//! - `exe_stem`: 실행 파일 이름(`<exe_stem>.exe`, R0656 — 옛 `name` 과 같았다)
//! - `module`: 파이썬 판의 개발 실행 명령(`python -m <module>`) — 자료 호환을 위해 값만 둔다
//! - `ui_section`: 창 크기·마지막 탭·글자 크기·경계·열 너비를 두는 설정 섹션(DrawBOM `ui`, filer `ui_filer`)
//! - `local_dir`: `%LOCALAPPDATA%\<local_dir>` — 업데이트 풀기·결과·아이콘 캐시(프로그램마다 따로)
//! - `tabs`: 탭 목록(None 이면 앱의 전체 탭), `split`: 화면 분할 가능 여부
//! - `migration`: 옛 MDesign 이전 범위 — "full"(전부) / "drawing_index"(도면 검색 규칙·옛 목록만) / "none"
//! - `settings_tools`: 설정 내보내기·가져오기에 보일 도구(None 이면 전부)
//! - `window`: 새 창 모드면 그 탭 인스턴스 id, 아니면 None
//! - `title`: 뷰포트 창 제목(빈 값이면 `display`)
//! - `display`: 화면에 보이는 이름(DrawBOM 은 파이썬 판에서 "런처"(사용자 결정 2026-09-30), 이 Rust 판에서 "오디세이허브"(R0636, 사용자 2026-11-22)
//!   → "ErgoHub"(R0656, 사용자 2026-11-23), filer 는 "DrawBOM_filer"). `name` 은 내부
//!   이름(뮤텍스·설정 섹션·AUMID·update.json 판별)이라 그대로 둔다. 빈 값이면 `name`([`AppProfile::label`]).
//!
//! **같이 쓰는 것**: 사용자 자리 `%APPDATA%\ErgoHub`(`paths::user_root`) — 설정 파일과 도면 검색 색인. DrawBOM 과는 R0688 부터 같은 자리를 쓰지 않는다(`paths`·`migrate::split`).

use std::sync::Mutex;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppProfile {
    pub name: String,
    pub pack: String,
    pub exe_stem: String,
    pub module: String,
    pub ui_section: String,
    pub aumid: String,
    pub subtitle: String,
    pub local_dir: String,
    pub description: String,
    /// `(탭 키, 탭 이름)` 목록. None 이면 앱의 전체 탭.
    pub tabs: Option<Vec<(String, String)>>,
    pub split: bool,
    pub migration: String,
    pub settings_tools: Option<Vec<String>>,
    pub window: Option<String>,
    pub title: String,
    pub display: String,
    /// [개선 요청 쓰기] — FILER 는 없음(사용자 결정 2026-10-02).
    pub feedback: bool,
}

impl AppProfile {
    pub fn exe_name(&self) -> String {
        format!("{}.exe", self.exe_stem)
    }

    /// 화면에 보이는 이름(`display`, 없으면 `name`).
    pub fn label(&self) -> &str {
        if self.display.is_empty() { &self.name } else { &self.display }
    }
}

fn s(v: &str) -> String {
    v.to_string()
}

/// DrawBOM — 업무 종합 도구(화면 이름 "ErgoHub" — 파이썬 판 원본은 "런처"). 내부 이름 `DrawBOM` 은 자료·표지라 그대로.
pub fn drawbom() -> AppProfile {
    AppProfile {
        name: s("DrawBOM"), // 옛 이름 — 기존 자료 호환(R0656)
        pack: s("ErgoHub"),
        exe_stem: s("ergo-hub"),
        module: s("drawbom"),
        ui_section: s("ui"),
        aumid: s("DrawBOM.App"),
        subtitle: s("업무 종합 도구"),
        local_dir: s("ErgoHub"), // R0688 — 옛 "DrawBOM"(DrawBOM 과 갈라섬)
        description: s("ErgoHub — 업무 종합 도구"),
        tabs: None,
        split: true,
        migration: s("full"),
        settings_tools: None,
        window: None,
        title: String::new(),
        display: s("ErgoHub"),
        feedback: true,
    }
}

/// DrawBOM_filer — 도면 검색만.
pub fn filer() -> AppProfile {
    AppProfile {
        name: s("DrawBOM_filer"),
        pack: s("DrawBOM_filer"),
        exe_stem: s("DrawBOM_filer"),
        module: s("drawbom.filer"),
        ui_section: s("ui_filer"),
        aumid: s("DrawBOM.Filer"),
        subtitle: s("도면 검색"),
        local_dir: s("DrawBOM_filer"),
        description: s("DrawBOM_filer — 도면 검색"),
        tabs: Some(vec![(s("drawing_index"), s("도면 검색"))]),
        split: false,
        migration: s("drawing_index"),
        settings_tools: Some(vec![s("drawing_index")]),
        window: None,
        title: String::new(),
        display: s("DrawBOM_filer"),
        feedback: false,
    }
}

static CURRENT: Mutex<Option<AppProfile>> = Mutex::new(None);

/// 지금 도는 프로그램(기본 DrawBOM).
pub fn current() -> AppProfile {
    CURRENT.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_else(drawbom)
}

/// 지금 프로그램을 정한다. 이전 값을 돌려준다(시험에서 되돌릴 때). 진입점이 맨 처음 한 번 부른다.
pub fn use_profile(profile: AppProfile) -> AppProfile {
    let mut g = CURRENT.lock().unwrap_or_else(|e| e.into_inner());
    g.replace(profile).unwrap_or_else(drawbom)
}

/// 새 창 모드 — DrawBOM 의 탭 인스턴스 `iid` 하나만 담은 창. 이름·모듈·아이콘·화면 설정 섹션(`ui` — 그 인스턴스의
/// 경계·열 너비 키를 본 창과 같이 쓴다)은 DrawBOM 그대로, 탭 줄·화면 분할 없음, 옛 데이터 이전 없음, 설정 내보내기는 그
/// 도구만. 창 위치·크기는 `ui_window` 섹션.
pub fn window_profile(iid: &str, tool: &str, tool_name: &str, title: &str) -> AppProfile {
    AppProfile {
        tabs: Some(vec![(s(iid), s(tool_name))]),
        split: false,
        migration: s("none"),
        settings_tools: Some(vec![s(tool)]),
        window: Some(s(iid)),
        title: if title.is_empty() { s(tool_name) } else { s(title) },
        ..drawbom()
    }
}

/// 내부 이름으로 프로그램을 찾는다(모르는 이름이면 None).
pub fn by_name(name: &str) -> Option<AppProfile> {
    [drawbom(), filer()].into_iter().find(|p| p.name == name)
}

/// 내부 이름 `name` 프로그램의 화면 이름(모르는 이름이면 그대로). `name` 이 None 이면 지금 프로그램.
pub fn display_name(name: Option<&str>) -> String {
    match name {
        None => current().label().to_string(),
        Some(n) => by_name(n).map(|p| p.label().to_string()).unwrap_or_else(|| n.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 원본: tests/test_drawbom_display_name.py — 화면 이름과 내부 이름
    #[test]
    fn display_and_internal_names() {
        let d = drawbom();
        assert_eq!(d.display, "ErgoHub");
        assert_eq!(d.label(), "ErgoHub");
        assert_eq!(filer().label(), "DrawBOM_filer");
        assert_eq!(d.name, "DrawBOM");
        assert_eq!(d.exe_name(), "ergo-hub.exe");
        assert_eq!(d.pack, "ErgoHub");
        assert_eq!(d.aumid, "DrawBOM.App");
        assert_eq!(d.local_dir, "ErgoHub");
        assert_eq!(by_name("DrawBOM"), Some(drawbom()));
        assert_eq!(by_name("ErgoHub"), None); // 화면 이름으로는 찾지 않는다(내부 이름만)
        assert_eq!(display_name(Some("DrawBOM")), "ErgoHub");
        assert_eq!(display_name(Some("DrawBOM_filer")), "DrawBOM_filer");
        assert_eq!(display_name(Some("모르는앱")), "모르는앱");
        // 지금 프로그램 — 다른 시험과 겹치지 않게 한 시험 안에서 바꾸고 되돌린다
        let prev = use_profile(drawbom());
        assert_eq!(display_name(None), "ErgoHub");
        use_profile(filer());
        assert_eq!(display_name(None), "DrawBOM_filer");
        assert_eq!(current(), filer());
        use_profile(prev);
    }

    // 원본: tests/test_drawbom_filer.py(프로그램 설정) · test_drawbom_v060.py(filer 탭·설정 도구)
    #[test]
    fn filer_profile() {
        let f = filer();
        assert_eq!(f.exe_name(), "DrawBOM_filer.exe");
        assert_eq!(f.ui_section, "ui_filer");
        assert_eq!(f.settings_tools, Some(vec!["drawing_index".to_string()]));
        assert_eq!(f.tabs, Some(vec![("drawing_index".to_string(), "도면 검색".to_string())]));
        assert!(!f.split && !f.feedback);
        assert_eq!(f.migration, "drawing_index");
        assert!(drawbom().feedback && drawbom().split && drawbom().tabs.is_none());
    }

    // 원본: tests/test_drawbom_display_name.py 의 window_profile 줄
    #[test]
    fn window_profile_keeps_drawbom_names() {
        let p = window_profile("todo", "todo", "할 일 관리", "");
        assert_eq!(p.name, "DrawBOM");
        assert_eq!(p.ui_section, "ui");
        assert_eq!(p.window.as_deref(), Some("todo"));
        assert_eq!(p.title, "할 일 관리");
        assert_eq!(p.migration, "none");
        assert!(!p.split);
        assert_eq!(p.settings_tools, Some(vec!["todo".to_string()]));
        assert_eq!(window_profile("todo", "todo", "할 일 관리", "제목").title, "제목");
    }
}
