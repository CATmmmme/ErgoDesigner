//! 허브 부가 기능(R0748, 사용자 2026-12-10 "허브 부가는 디자이너로 옮겨 살림") — 알람 울림·바탕화면 시계·회의 창·트레이를 허브 단독판 대신 이 껍데기가 띄우고 맡는다.
//! 도구 모음 새 창·탭 새 창도 같은 `float` 코드가 띄운다 — 허브 탭의 [새 창] 단추·탭 우클릭 [새 창으로 열기]가 부르고(`capabilities/tab-hub.json` 의 `float_toolbox_open`·`float_tab_*`), 주인 잠금을 쥔 프로세스만 연다(`docs/연동.md` §22.1).
//! 코드는 허브 플러그인의 `float` 한 벌이다(`apps/hub/crates/hub-plugin/src/float.rs`) — 여기는 그 창이 껍데기에서 쓰는 것(화면 주소·자료 폴더·허브 탭 앞으로 내기)을 정하고, 시작 때 단독판과 겹치지 않게 비켜 달라고 청한 뒤 켠다.
//!
//! 언제 도나(단독판과 같다): 허브 탭이 열려 있든 아니든 껍데기가 켜져 있는 동안 알람이 울리고, 설정에 켜 둔 시계·회의 창은 껍데기를 켤 때 되살아난다. 허브 탭을 한 번도 안 열었어도 같다.
//! 트레이는 껍데기 것 하나(`tray.rs`)뿐이다 — 단독판 트레이와 겹치지 않는다.
//! 단독판이 이미 떠 있을 때(겹침): 껍데기는 시작할 때 단독판에 `--tab yield-to-designer` 를 보내 끝나 달라고 청하고(단독판은 화면의 종료 처리를 거쳐 끝난다 — 저장 안 된 것이 있으면 단독판 창이 보이고 그 처리를 기다린다),
//! 단독판이 사라질 때까지 알람·시계·회의 창을 켜지 않고 기다린다(2초마다 본다). 청을 못 알아듣는 옛 단독판이면 그 단독판이 끝날 때까지 기다리므로 알람이 둘이 울리지 않는다.
//! 환경변수 `ERGO_ALLOW_STANDALONE` 이 있으면 청하지도 기다리지도 않고 바로 켠다(두 앱을 나란히 재는 시험용) — 알람·시계·회의 창의 주인은 기기 로컬 고정 자리의 파일 잠금(`float_owner.lock` — 윈도 `%LOCALAPPDATA%\ErgoHub`, 그 밖 `$XDG_STATE_HOME/ErgoHub`, 상대·공백 값은 무시하고 모두 없으면 임시 폴더 아래 `ErgoHub-float-lock`; 볼트·`location.json`·`%APPDATA%` 자료 자리와 상관없다)으로 한 프로세스만 되고, 트레이만 둘이 된다.
use std::time::Duration;

use ergo_hub_plugin::FloatHost;
use tauri::{AppHandle, Manager};

use crate::tabs;

/// 옛 허브 단독판 식별자(코드는 R0748 로 걷었다 — 사용자 PC 에 설치본이 남아 있을 수 있어 청하기는 남긴다) — 단일 실행 확인·넘기기 길
const STANDALONE_ID: &str = "app.odyssey.drawbom";
/// 옛 단독판에 보내는 `--tab` 값(옛 단독판 `YIELD_TO_DESIGNER` 와 같다)
const YIELD_TO_DESIGNER: &str = "yield-to-designer";
/// 단독판이 사라졌나 보는 간격
const WAIT_STEP: Duration = Duration::from_secs(2);

/// 허브 화면을 앞으로 낸다(알람 [열기]·시계 더블클릭·[설정…]) — 주 창을 보이고 허브 탭을 연다. 탭을 만드는 일(`add_child`)은 메뉴·이벤트 스레드(메인)에서 하면 윈도가 멈추니 따로 돌린다.
pub fn show_hub(app: &AppHandle) {
    tabs::raise_main(app);
    let h = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = tabs::open_or_show(&h, "hub") {
            eprintln!("[ErgoDesigner] 허브 탭을 열지 못했습니다: {e}");
        }
    });
}

/// 떠 있는 창이 껍데기에서 쓰는 것 — 화면은 껍데기 전용 출처의 `hub/…`, 웹 자료 폴더·추가 인자는 모든 탭과 같다(WebView2 규칙)
pub fn host() -> FloatHost {
    FloatHost {
        url: |p| tabs::float_url(p),
        show_hub,
        web_data_dir: |app| app.state::<tabs::Shell>().data_dir(app),
        browser_args: Some(tabs::WEBVIEW_ARGS),
    }
}

fn standalone_up() -> bool {
    ergo_common::designer::running_as(STANDALONE_ID)
}

/// 시작 스레드에서 한 번 — 단독판에 비켜 달라고 청하고, 비워질 때까지 기다린 뒤 알람·시계·회의 창을 켠다(기다리는 동안에도 트레이·탭은 그대로 산다)
pub fn start(app: &AppHandle) {
    let h = app.clone();
    std::thread::spawn(move || {
        if std::env::var_os("ERGO_ALLOW_STANDALONE").is_none() && standalone_up() {
            let ok = ergo_common::designer::forward_to(STANDALONE_ID, YIELD_TO_DESIGNER);
            eprintln!("[ErgoDesigner] 허브 단독판이 떠 있어 알람·시계·회의 창은 그것이 끝난 뒤에 켭니다(넘기기 {})", if ok { "성공" } else { "실패" });
            while standalone_up() {
                std::thread::sleep(WAIT_STEP);
            }
        }
        ergo_hub_plugin::float::start(&h);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 옛 허브 단독판(R0748 로 코드를 걷었다)이 사용자 PC 에 설치본으로 남아 있을 수 있다 — 그 설치본의 식별자와 '비켜 달라' 값은 바꾸지 않는다.
    /// (걷기 전에는 `apps/hub/src-tauri` 의 `tauri.conf.json`·`YIELD_TO_DESIGNER` 와 대조했다. 코드가 없어졌으니 값만 못 박는다.)
    #[test]
    fn standalone_identifier_and_yield_value_stay_what_the_old_hub_exe_understands() {
        assert_eq!(STANDALONE_ID, "app.odyssey.drawbom");
        assert_eq!(YIELD_TO_DESIGNER, "yield-to-designer");
    }
}
