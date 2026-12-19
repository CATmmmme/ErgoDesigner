//! 패드 탭에 끌어 놓은 팩(`.odpack` 파일·그것이 든 폴더)을 한 번에 넣는다 — 단독판 창의 끌어 놓기(`pad-desktop`)와 같은 길(`ergo_pad_plugin::import_dropped_packs`).
//! 탭은 주 창의 자식 웹뷰라 놓기 신호가 창이 아니라 웹뷰 사건(`WebviewEvent::DragDrop`)으로 온다. 보이는 탭만 놓기를 받으므로 패드 탭 웹뷰의 놓기만 가려 받는다.
use std::path::PathBuf;
use tauri::{DragDropEvent, Webview, WebviewEvent};

/// 패드 탭 웹뷰에 파일이 놓였으면 그 경로들.
fn dropped_on_pad<'a>(label: &str, event: &'a WebviewEvent) -> Option<&'a [PathBuf]> {
    match event {
        WebviewEvent::DragDrop(DragDropEvent::Drop { paths, .. }) if label == crate::tabs::tab_label("pad") => Some(paths),
        _ => None,
    }
}

/// `Builder::on_webview_event` 에 건다. 팩이 아닌 것만 놓였으면 아무 일도 하지 않는다(문서 끌어 열기는 이 탭에 없다).
pub fn on_webview_event(webview: &Webview, event: &WebviewEvent) {
    if let Some(paths) = dropped_on_pad(webview.label(), event) {
        ergo_pad_plugin::import_dropped_packs(&webview.window(), paths);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::PhysicalPosition;

    fn drop_of(paths: &[&str]) -> WebviewEvent {
        WebviewEvent::DragDrop(DragDropEvent::Drop { paths: paths.iter().map(PathBuf::from).collect(), position: PhysicalPosition::new(1.0, 2.0) })
    }

    #[test]
    fn only_a_drop_on_the_pad_tab_is_taken() {
        let ev = drop_of(&["a.odpack", "b.odpack"]);
        assert_eq!(dropped_on_pad("tab-pad", &ev).map(<[PathBuf]>::len), Some(2));
        for other in ["tab-note", "tab-hub", "bar", "tab-settings"] {
            assert!(dropped_on_pad(other, &ev).is_none(), "{other}");
        }
    }

    #[test]
    fn dragging_over_or_leaving_the_pad_tab_is_not_a_drop() {
        let over = WebviewEvent::DragDrop(DragDropEvent::Over { position: PhysicalPosition::new(1.0, 2.0) });
        let leave = WebviewEvent::DragDrop(DragDropEvent::Leave);
        let enter = WebviewEvent::DragDrop(DragDropEvent::Enter { paths: vec![PathBuf::from("a.odpack")], position: PhysicalPosition::new(1.0, 2.0) });
        for ev in [over, leave, enter] {
            assert!(dropped_on_pad("tab-pad", &ev).is_none());
        }
    }
}
