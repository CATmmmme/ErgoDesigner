//! 지어낸 single-instance 상대(examples/fake_peer)를 다른 프로세스로 띄워 `running`·`forward` 를 시험한다. 리눅스(세션 D-Bus 가 있을 때)만 — 윈도는 같은 예제를 가상 머신에서 돌린다.
#![cfg(target_os = "linux")]
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use ergo_common::designer::{forward_to, running_as};

fn example(name: &str) -> std::path::PathBuf {
    // 시험 실행 파일에서 위로 올라가며 `examples/<이름>` 을 찾는다(cargo 의 빌드 폴더 배치가 판마다 달라서).
    let exe = std::env::current_exe().unwrap();
    exe.ancestors().map(|a| a.join("examples").join(name)).find(|p| p.exists()).expect("예제가 빌드돼 있어야 한다(cargo test 가 만든다)")
}

fn bus_present() -> bool {
    std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() || std::path::Path::new(&format!("/run/user/{}/bus", std::fs::metadata("/proc/self").map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(0))).exists()
}

#[test]
fn running_and_forward_against_a_fake_peer() {
    if !bus_present() {
        eprintln!("세션 D-Bus 가 없어 건너뜀");
        return;
    }
    let id = format!("app.ergo.designer.t{}", std::process::id());
    let out = std::env::temp_dir().join(format!("ergo-common-peer-{}.txt", std::process::id()));
    let _ = std::fs::remove_file(&out);
    assert!(!running_as(&id), "상대 전에는 꺼짐");
    assert!(!forward_to(&id, "note"), "없는 상대에게는 넘기기 실패");
    assert!(!forward_to(&id, ""), "빈 탭 이름은 거절");

    let mut peer = Command::new(example("fake_peer")).args([&id, out.to_str().unwrap()]).stdout(Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(peer.stdout.as_mut().unwrap()).read_line(&mut line).unwrap();
    assert_eq!(line.trim(), "READY");

    assert!(running_as(&id), "상대가 이름을 쥐고 있으면 켜짐");
    assert!(forward_to(&id, "pad"), "넘기기는 상대의 콜백이 끝난 뒤 참");
    let got = std::fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = got.lines().collect();
    assert_eq!(lines.len(), 4, "cwd + 인자 셋: {got:?}");
    assert_eq!(lines[0], std::env::current_dir().unwrap().to_string_lossy());
    assert_eq!(&lines[2..], ["--tab", "pad"]);
    assert!(!lines[1].is_empty(), "첫 인자는 exe 경로");

    peer.wait().unwrap();
    assert!(!running_as(&id), "상대가 끝나면 다시 꺼짐");
    let _ = std::fs::remove_file(&out);
}
