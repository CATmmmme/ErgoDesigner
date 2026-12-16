//! JSON Lines 보조 프로세스 전송 — pad-sel `Client` 와 같은 구조(쓰기·읽기를 별도 스레드, 제한 시간·취소는 수신 쪽에서).
//!
//! pad-sel `Client::request` 는 `init/calc/once` 만 받아(`sym` 은 `protocol_error`) 그대로 쓸 수 없다. 이 파일은 그 전송을
//! `init/sym` 용으로 옮긴 것이다 — pad-sel 의 Windows Job Object 는 crate 비공개라 쓰지 못해, 트리 종료는 `taskkill /T` 로 한다.
//! shortcut: 파이썬 직계 자식 트리만 끈다(Job 이 아니라서 부모가 먼저 죽으면 손자가 남음), pad-sel 이 `sym` 을 받게 되면 이 파일을 지운다.
//! 유닉스, 사용자 함수 보조만(`own_group`): 보조를 자기 프로세스 그룹으로 띄워(`process_group(0)`) 그룹째 `kill -KILL -<pgid>` 로 끈다 — 사용자 함수가 갈라낸(fork) 자식이 응답 파이프를 쥐고 남아 읽기 스레드가 안 끝나는 일을 막는다.
//! 기호 보조는 사용자 코드를 돌리지 않으므로 그룹을 나누지 않는다(터미널 Ctrl+C 가 그대로 닿는다). 그룹을 나눈 보조는 부모가 죽으면 스스로 끝난다(`py/userfunc_sidecar.py` `_die_with_parent`).
//! 그룹을 빠져나간 자식(`setsid`)이 파이프를 쥐면 읽기 스레드를 기다리는 시간에 상한([`READER_JOIN_LIMIT`])을 둬 스레드를 버리고 돌아온다(스레드·파이프는 그 자식이 끝날 때 정리된다).
use crate::Error;
use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// 보조를 끈 뒤 읽기 스레드가 끝나길 기다리는 시간 상한 `[AI 제안]` — 정상이면 파이프가 닫혀 곧 끝난다(수 ms). 2 s 면 느린 PC 에도 넉넉하고 호출자를 오래 붙잡지 않는다.
const READER_JOIN_LIMIT: Duration = Duration::from_secs(2);

pub(crate) struct Link {
    child: Child,
    requests: Option<mpsc::Sender<Vec<u8>>>,
    responses: mpsc::Receiver<Result<Value, Error>>,
    worker: Option<JoinHandle<()>>,
    closed: bool,
    #[cfg_attr(not(unix), allow(dead_code))]
    own_group: bool,
}

impl Link {
    /// `max_reply`: 응답 한 줄(줄바꿈 포함)의 바이트 상한(넘으면 `Protocol` 오류로 세션을 끝낸다). 기호 보조는 `u64::MAX`(상한 없음).
    /// `own_group`(유닉스만 뜻이 있다): 보조를 자기 프로세스 그룹으로 띄워 끌 때 그룹째 끈다. 사용자 코드를 돌리는 보조에만 켠다 — 그룹을 나누면 터미널 Ctrl+C 가 보조에 안 닿는다(보조가 부모 죽음을 스스로 본다).
    pub(crate) fn spawn(python: &Path, script: &Path, max_reply: u64, own_group: bool) -> Result<Self, Error> {
        let mut command = Command::new(python);
        command
            .args(["-B", "-u"])
            .arg(script)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            if own_group {
                command.process_group(0); // 자기 그룹 — 끌 때 그룹째(사용자 함수가 갈라낸 자식까지) 끈다
            }
        }
        #[cfg(not(unix))]
        let _ = own_group;
        let mut child = command.spawn()?;
        let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Io("보조 프로세스 pipe 없음".into()));
        };
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let (reply_tx, reply_rx) = mpsc::channel();
        let worker = thread::spawn(move || {
            let mut reader = BufReader::new(output);
            for line in rx {
                let result = (|| -> Result<Value, Error> {
                    input.write_all(&line)?;
                    input.flush()?;
                    let mut response = Vec::new();
                    if reader.by_ref().take(max_reply.saturating_add(1)).read_until(b'\n', &mut response)? == 0 {
                        return Err(Error::Closed);
                    }
                    if !response.ends_with(b"\n") {
                        let over = response.len() as u64 > max_reply;
                        return Err(Error::Protocol(if over { format!("응답이 상한 {max_reply} 바이트를 넘음") } else { "끊긴 JSON 줄".into() }));
                    }
                    serde_json::from_slice(&response).map_err(|e| Error::Protocol(e.to_string()))
                })();
                let failed = result.is_err();
                if reply_tx.send(result).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self { child, requests: Some(tx), responses: reply_rx, worker: Some(worker), closed: false, own_group })
    }

    pub(crate) fn pid(&self) -> u32 {
        self.child.id()
    }

    /// 요청 한 줄을 보내고 응답 한 줄을 받는다. `Protocol` 오류(파이썬이 줄 단위로 거절)는 세션을 살리고, 나머지 오류는 세션을 끝낸다.
    /// `expect` = 기대하는 응답 `type`.
    pub(crate) fn request(&mut self, request: &Value, expect: &str, timeout: Duration, cancel: &AtomicBool) -> Result<Value, Error> {
        if self.closed {
            return Err(Error::Closed);
        }
        let request_id = request["request_id"].as_u64().ok_or_else(|| Error::Protocol("request_id u64 필요".into()))?;
        if cancel.load(Ordering::SeqCst) {
            self.terminate();
            return Err(Error::Cancelled);
        }
        let start = Instant::now();
        let mut line = serde_json::to_vec(request).map_err(|e| Error::Protocol(e.to_string()))?;
        line.push(b'\n');
        if self.requests.as_ref().is_none_or(|tx| tx.send(line).is_err()) {
            self.terminate();
            return Err(Error::Closed);
        }
        let result = loop {
            if cancel.load(Ordering::SeqCst) {
                break Err(Error::Cancelled);
            }
            let remaining = timeout.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                break Err(Error::Timeout);
            }
            match self.responses.recv_timeout(remaining.min(Duration::from_millis(2))) {
                Ok(result) => break result,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err(Error::Closed),
            }
        };
        let result = result.and_then(|reply| {
            if reply["request_id"].as_u64() != Some(request_id) {
                return Err(Error::Protocol("request_id 불일치".into()));
            }
            if reply["type"] == "protocol_error" {
                return Err(Error::Rejected(reply["message"].as_str().unwrap_or("protocol_error").to_string()));
            }
            if reply["type"] != expect || (expect != "ready" && reply["id"] != request["id"]) {
                return Err(Error::Protocol("응답 type/id 불일치".into()));
            }
            Ok(reply)
        });
        if matches!(&result, Err(e) if !matches!(e, Error::Rejected(_))) {
            self.terminate();
        }
        result
    }

    /// 프로세스 트리를 끄고 회수한다. Drop 에서도 같은 경로.
    pub(crate) fn terminate(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.requests.take();
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            let _ = Command::new("taskkill")
                .args(["/PID", &self.child.id().to_string(), "/T", "/F"])
                .creation_flags(0x0800_0000)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
        #[cfg(unix)]
        {
            if self.own_group {
                // 자식은 아직 회수 전이라 pid(= 그룹 번호)가 다른 프로세스로 재사용되지 않는다.
                let _ = Command::new("kill").args(["-KILL", "--", &format!("-{}", self.child.id())]).stdout(Stdio::null()).stderr(Stdio::null()).status();
            }
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(worker) = self.worker.take() {
            let deadline = Instant::now() + READER_JOIN_LIMIT;
            while !worker.is_finished() && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(2));
            }
            if worker.is_finished() {
                let _ = worker.join();
            } // 아니면 핸들을 버려 스레드를 떼어 낸다
        }
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.terminate();
    }
}

/// 취소 깃발 한 벌.
pub(crate) fn flag() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}
