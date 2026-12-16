//! JSON Lines 보조 프로세스(스파이크 spikes/pysel 이식). 시간 제한·취소·손상된 응답 뒤에는 새 세션이 필요하다.
use crate::{Cancellation, Error};
use serde_json::Value;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub struct Client {
    child: Child,
    #[cfg(windows)]
    job: Option<crate::windows::Job>,
    requests: Option<mpsc::Sender<Vec<u8>>>,
    responses: mpsc::Receiver<Result<Value, Error>>,
    worker: Option<JoinHandle<()>>,
    closed: bool,
}

impl Client {
    /// `python script args…` 를 띄운다. 패드 종료·세션 종료 때 Job Object 가 실행기와 실제 Python 을 함께 끝낸다.
    pub fn spawn(python: &Path, script: &Path, args: &[&str], stderr: File) -> Result<Self, Error> {
        let mut command = Command::new(python);
        command
            .args(["-B", "-u"])
            .arg(script)
            .args(args)
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(stderr));
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000 | 0x00000004); // CREATE_NO_WINDOW | CREATE_SUSPENDED
        }
        let mut child = command.spawn()?;
        #[cfg(windows)]
        let job = match crate::windows::Job::attach_and_resume(&child) {
            Ok(job) => job,
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.into());
            }
        };
        let Some(mut input) = child.stdin.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Io("stdin pipe 없음".into()));
        };
        let Some(output) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(Error::Io("stdout pipe 없음".into()));
        };
        let (tx, rx) = mpsc::channel::<Vec<u8>>();
        let (reply_tx, reply_rx) = mpsc::channel();
        // 쓰기와 읽기를 모두 별도 스레드에서 수행: 막힌 pipe 쓰기도 제한 시간에 포함한다.
        let worker = thread::spawn(move || {
            let mut reader = BufReader::new(output);
            for line in rx {
                let result = (|| -> Result<Value, Error> {
                    input.write_all(&line)?;
                    input.flush()?;
                    let mut response = Vec::new();
                    if reader.read_until(b'\n', &mut response)? == 0 {
                        return Err(Error::Closed);
                    }
                    if !response.ends_with(b"\n") {
                        return Err(Error::Protocol("끊긴 JSON 줄".into()));
                    }
                    serde_json::from_slice(&response).map_err(|e| Error::Protocol(e.to_string()))
                })();
                let failed = result.is_err();
                if reply_tx.send(result).is_err() || failed {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            #[cfg(windows)]
            job: Some(job),
            requests: Some(tx),
            responses: reply_rx,
            worker: Some(worker),
            closed: false,
        })
    }

    #[cfg(windows)]
    pub fn memory(&self) -> Result<Vec<(u32, u64)>, Error> {
        self.job
            .as_ref()
            .ok_or(Error::Closed)?
            .memory()
            .map_err(Error::from)
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// 요청 한 줄을 보내고 응답 한 줄을 받는다. 어떤 오류든 세션을 끝낸다(다음 요청은 `Closed`).
    pub fn request(
        &mut self,
        request: Value,
        timeout: Duration,
        cancel: &Cancellation,
    ) -> Result<Value, Error> {
        if self.closed {
            return Err(Error::Closed);
        }
        let request_id = request["request_id"]
            .as_u64()
            .ok_or_else(|| Error::Protocol("request_id u64 필요".into()))?;
        let expected = match request["type"].as_str() {
            Some("init") => "ready",
            Some("calc") => "result",
            Some("once") => "once_result",
            _ => return Err(Error::Protocol("init/calc/once만 허용".into())),
        };
        if cancel.cancelled() {
            self.terminate()?;
            return Err(Error::Cancelled);
        }
        let start = Instant::now();
        let mut line = serde_json::to_vec(&request).map_err(|e| Error::Protocol(e.to_string()))?;
        line.push(b'\n');
        if self
            .requests
            .as_ref()
            .ok_or(Error::Closed)?
            .send(line)
            .is_err()
        {
            self.terminate()?;
            return Err(Error::Closed);
        }
        let result = loop {
            if cancel.cancelled() {
                break Err(Error::Cancelled);
            }
            let remaining = timeout.saturating_sub(start.elapsed());
            if remaining.is_zero() {
                break Err(Error::Timeout);
            }
            match self
                .responses
                .recv_timeout(remaining.min(Duration::from_millis(2)))
            {
                Ok(result) => break result,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break Err(Error::Closed),
            }
        };
        let result = result.and_then(|reply| {
            if reply["request_id"].as_u64() != Some(request_id) {
                return Err(Error::Protocol("request_id 불일치".into()));
            }
            if reply["type"] == "protocol_error" {
                return Err(Error::Protocol(reply.to_string()));
            }
            if reply["type"] != expected || (expected != "ready" && reply["id"] != request["id"]) {
                return Err(Error::Protocol("응답 type/id 불일치".into()));
            }
            Ok(reply)
        });
        if result.is_err() {
            self.terminate()?;
        }
        result
    }

    /// 이 Client가 띄운 Child만 종료하고 wait하여 회수한다. Drop에서도 같은 경로를 쓴다.
    pub fn terminate(&mut self) -> Result<(), Error> {
        if self.closed {
            return Ok(());
        }
        self.requests.take();
        #[cfg(windows)]
        self.job.take(); // 이 세션의 실행기와 실제 Python만 종료
        if self.child.try_wait()?.is_none() {
            self.child.kill()?;
        }
        self.child.wait()?;
        if let Some(worker) = self.worker.take() {
            worker
                .join()
                .map_err(|_| Error::Io("pipe 스레드 panic".into()))?;
        }
        self.closed = true;
        Ok(())
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}
