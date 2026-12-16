//! 파이썬 보조 한 세션(기능 `py-oracle`): init 응답을 manifest 와 대조하고, 목록에 없는 도구는 `Unsupported` 로 돌려준다.
use crate::{Cancellation, Client, Error, Manifest};
use serde_json::{Value, json};
use std::fs::File;
use std::path::Path;
use std::time::Duration;

/// `calc` 의 결과. `Unsupported` 는 목록에 없는 도구(보조는 띄우지 않았다).
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    Unsupported,
    Result {
        request_id: u64,
        json: String,
        ms: f64,
    },
}

/// init 대조를 통과한 보조 프로세스 하나. 오류가 나면 세션이 끝나므로(`is_closed`) 새로 시작해야 한다.
pub struct Session {
    client: Client,
    manifest: Manifest,
    next_id: u64,
}

impl Session {
    /// 띄우고 `init` 을 보내 manifest 와 대조한다. 다르면 세션을 끝내고 `Mismatch`, `cancel` 이 서면 보조를 바로 끄고 `Cancelled`.
    /// `pack_dirs` 의 폴더마다 보조에 `--pack <폴더>` 를 넘긴다(그때 manifest 는 `with_packs` 로 합친 것).
    pub fn start(
        python: &Path,
        script: &Path,
        pack_dirs: &[&Path],
        manifest: Manifest,
        stderr: File,
        init_timeout: Duration,
        cancel: &Cancellation,
    ) -> Result<Self, Error> {
        let pack_args: Vec<String> = pack_dirs
            .iter()
            .flat_map(|d| ["--pack".to_string(), d.to_string_lossy().into_owned()])
            .collect();
        let pack_args: Vec<&str> = pack_args.iter().map(String::as_str).collect();
        Self::attach(
            Client::spawn(python, script, &pack_args, stderr)?,
            manifest,
            init_timeout,
            cancel,
        )
    }

    /// 이미 띄운 보조에 `init` 을 보내 대조한다(전송 시험이 가짜 보조를 붙일 때도 쓴다).
    pub fn attach(
        client: Client,
        manifest: Manifest,
        init_timeout: Duration,
        cancel: &Cancellation,
    ) -> Result<Self, Error> {
        let mut session = Self {
            client,
            manifest,
            next_id: 0,
        };
        let request_id = session.take_id();
        let ready = session.client.request(
            json!({"type": "init", "request_id": request_id}),
            init_timeout,
            cancel,
        )?;
        if let Err(e) = session.manifest.check_init(&ready) {
            session.client.terminate()?;
            return Err(e);
        }
        Ok(session)
    }

    fn take_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub fn is_closed(&self) -> bool {
        self.client.is_closed()
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    /// 한 계산. 응답의 `json` 은 셀렉터 bridge.run_json 글자 그대로다.
    pub fn calc(
        &mut self,
        tool: &str,
        input: Value,
        timeout: Duration,
        cancel: &Cancellation,
    ) -> Result<Outcome, Error> {
        if !self.manifest.supports(tool) {
            return Ok(Outcome::Unsupported);
        }
        let request_id = self.take_id();
        let request = json!({"type": "calc", "request_id": request_id, "id": request_id, "tool": tool, "input": input});
        let reply = self.client.request(request, timeout, cancel)?;
        match (reply["json"].as_str(), reply["ms"].as_f64()) {
            (Some(json), Some(ms)) => Ok(Outcome::Result {
                request_id,
                json: json.to_string(),
                ms,
            }),
            _ => {
                self.client.terminate()?;
                Err(Error::Protocol(
                    "result 에 json 문자열·ms 숫자가 없음".into(),
                ))
            }
        }
    }

    pub fn terminate(&mut self) -> Result<(), Error> {
        self.client.terminate()
    }
}
