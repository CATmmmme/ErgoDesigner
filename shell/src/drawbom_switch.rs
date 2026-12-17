//! DrawBOM 에서 넘어온 첫 실행(통합 6단계) — 처음 켠 실행이 DrawBOM 자료를 복사했으면 허브만 켠 채 시작하고(노트·패드는 설정에서 켠다),
//! 복사가 어떻게 됐는지를 DrawBOM 이 읽을 수 있게 `<자리>/drawbom-switch.json` 에 켤 때마다 적는다. 복사와 색은 허브 core 의 `migrate::split` 이 한다.
use crate::{state::Persist, tabs::CAN_OFF, update::VERSION};
use drawbom_core::{
    migrate::{
        import,
        split::{now_text, Skip},
    },
    settings,
};
use serde_json::{json, Value};
use std::path::Path;

const FILE: &str = "drawbom-switch.json";
const DECLINED: &str = "ErgoDesigner 에서 [DrawBOM 자료 없이 시작] 을 골랐습니다(설정의 [DrawBOM 자료 가져오기] 로 합칠 수 있습니다)";

/// 창·탭을 만들기 전에 부른다. `split` 은 이번 실행의 복사 결과(`ergo_hub_plugin::startup_data`). 여기서 못 쓴 것은 적고 넘어간다 — 앱은 켜진다.
/// 이번 실행에 복사했으면 참 — 창이 뜬 뒤 바로 가기도 돌린다(`drawbom_shortcuts`).
pub fn startup(persist: &Persist, state_dir: &Path, split: Result<Result<(), Skip>, String>) -> bool {
    let (status, message) = match split {
        Ok(Ok(())) => ("copied", hub_only(persist).err().unwrap_or_default()),
        Ok(Err(Skip::Already)) => ("already", String::new()),
        Ok(Err(Skip::NoData)) => ("no_data", String::new()),
        Ok(Err(Skip::Elsewhere)) => ("vault", String::new()),
        // DrawBOM 이 '안 옮겨졌다'로 아는 값은 failed 뿐이다 — 나중에 합칠 때까지 켤 때마다 이렇게 적는다
        Ok(Err(Skip::Declined)) => ("failed", DECLINED.to_string()),
        Err(why) => ("failed", why),
    };
    let text = settings::dumps(&json!({ "version": VERSION, "time": now_text(), "status": status, "message": message })) + "\n";
    if let Err(e) = settings::atomic_write_text(&state_dir.join(FILE), &text) {
        eprintln!("[ErgoDesigner] DrawBOM 전환 결과({status})를 쓰지 못했습니다: {e} {message}");
    }
    status == "copied"
}

/// 노트·패드를 끈다 — 이 앱을 켠 적이 있으면(`shell-state.json` 이 있다: 지난 실행의 복사가 실패한 뒤 다시 켬·사용자가 탭을 골라 둠) 그대로 둔다.
/// 첫 실행이 노트로 시작해 열린 탭 기록으로는 노트를 실제로 썼는지 가릴 수 없다.
fn hub_only(persist: &Persist) -> Result<(), String> {
    if persist.file().is_some_and(|f| f.exists()) {
        return Ok(());
    }
    CAN_OFF.iter().try_for_each(|id| persist.set_tab_off(id, true))
}

/// 설정 탭 [DrawBOM 자료 가져오기] 가 그릴 값(허브 core `migrate::import`)
#[tauri::command(async)] // DrawBOM 폴더(네트워크일 수 있다)를 읽는다
pub fn drawbom_import_state() -> Value {
    import::state()
}

/// 다음에 켤 때 가져오도록 예약한다
#[tauri::command(async)]
pub fn drawbom_import_request() -> Result<Value, String> {
    import::request()?;
    Ok(import::state())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn persist(dir: &Path) -> Persist {
        Persist::with_vault(Some(dir.to_path_buf()), None)
    }

    fn result(dir: &Path) -> Value {
        serde_json::from_str(&fs::read_to_string(dir.join(FILE)).unwrap()).unwrap()
    }

    /// 복사하지 않은 실행(지금 ErgoDesigner 사용자·볼트·복사 실패)은 상태 파일을 만들지도 바꾸지도 않는다 · 다음 실행은 사용자가 켠 탭을 다시 끄지 않는다
    #[test]
    fn regression_runs_without_a_copy_leave_the_tabs_alone() {
        let t = tempfile::tempdir().unwrap();
        let (pc, out) = (t.path().join("pc"), t.path().join("out"));
        for split in [Ok(Err(Skip::Already)), Ok(Err(Skip::NoData)), Ok(Err(Skip::Elsewhere)), Ok(Err(Skip::Declined)), Err("까닭".to_string())] {
            let p = persist(&pc);
            assert!(!startup(&p, &out, split));
            assert!(p.tabs_off().is_empty() && !pc.exists());
        }
        assert!(startup(&persist(&pc), &out, Ok(Ok(()))));
        persist(&pc).set_tab_off("note", false).unwrap();
        let before = fs::read(persist(&pc).file().unwrap()).unwrap();
        let p = persist(&pc);
        startup(&p, &out, Ok(Err(Skip::Already)));
        assert_eq!(p.tabs_off(), ["pad"]);
        assert_eq!(fs::read(p.file().unwrap()).unwrap(), before);
    }

    /// 첫 실행에서 복사가 실패하고 그 실행이 창·탭 상태를 남겼으면, 다음 실행에서 복사해도 탭을 끄지 않는다
    #[test]
    fn regression_a_late_copy_keeps_the_tabs_on() {
        let t = tempfile::tempdir().unwrap();
        let p = persist(t.path());
        startup(&p, t.path(), Err("까닭".to_string()));
        p.flush(); // 켜진 앱이 창·탭을 적는 것과 같은 쓰기
        let p = persist(t.path());
        assert!(startup(&p, t.path(), Ok(Ok(()))));
        assert!(p.tabs_off().is_empty() && persist(t.path()).tabs_off().is_empty());
        assert_eq!(result(t.path())["status"], "copied");
    }

    /// 이미 꺼 둔 탭이 있으면 복사한 실행도 그대로 둔다
    #[test]
    fn edge_a_choice_already_made_is_kept() {
        let t = tempfile::tempdir().unwrap();
        persist(t.path()).set_tab_off("pad", true).unwrap();
        let p = persist(t.path());
        startup(&p, t.path(), Ok(Ok(())));
        assert_eq!(p.tabs_off(), ["pad"]);
        assert_eq!(result(t.path())["status"], "copied");
    }

    /// 탭 상태를 못 쓰면 까닭을 결과에 적고, 결과 파일도 못 쓰면 그냥 넘어간다(폴더 자리에 파일이 있는 경우)
    #[test]
    fn edge_write_failures_do_not_stop_the_start() {
        let t = tempfile::tempdir().unwrap();
        let blocked = t.path().join("파일");
        fs::write(&blocked, "x").unwrap();
        let p = persist(&blocked);
        startup(&p, t.path(), Ok(Ok(())));
        assert!(p.tabs_off().is_empty());
        let r = result(t.path());
        assert!(r["status"] == "copied" && r["message"].as_str().unwrap().contains("저장하지 못했습니다"), "{r}");
        startup(&p, &blocked, Ok(Err(Skip::NoData)));
        assert_eq!(fs::read_to_string(&blocked).unwrap(), "x");
    }

    /// 복사한 실행: 노트·패드가 꺼진 채 저장되고, 결과마다 파일 내용이 정해진 꼴로 바뀐다
    #[test]
    fn golden_a_copy_turns_note_and_pad_off_and_each_result_is_written() {
        let t = tempfile::tempdir().unwrap();
        let p = persist(t.path());
        let cases = [
            (Ok(Ok(())), "copied", ""),
            (Ok(Err(Skip::Already)), "already", ""),
            (Ok(Err(Skip::NoData)), "no_data", ""),
            (Ok(Err(Skip::Elsewhere)), "vault", ""),
            (Ok(Err(Skip::Declined)), "failed", DECLINED),
            (Err("복사하지 못했습니다 — 까닭".to_string()), "failed", "복사하지 못했습니다 — 까닭"),
        ];
        for (split, status, message) in cases {
            startup(&p, t.path(), split);
            let mut r = result(t.path());
            let time = r.as_object_mut().unwrap().remove("time").unwrap();
            assert_eq!(time.as_str().unwrap().len(), 19, "{time}");
            assert_eq!(r, json!({ "version": VERSION, "status": status, "message": message }));
        }
        assert_eq!(p.tabs_off(), CAN_OFF);
        assert_eq!(persist(t.path()).tabs_off(), CAN_OFF);
    }
}
