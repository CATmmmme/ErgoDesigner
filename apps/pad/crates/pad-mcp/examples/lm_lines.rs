//! **1단계 대조 전용** — 앱의 답과 견주려고 표준 입출력 한 줄씩으로 [`pad_mcp::LmTools`] 를 부른다. 제품 통신 방식(MCP, `ergo-lm`)이 아니다.
//! `lm_lines --packs <팩 폴더>` → `{"ready":true}` 뒤, 입력 `{"id":n,"cmd":"lm_select","args":{…}}` 마다 `{"id":n,"ok":…}` 나 `{"id":n,"err":"…"}`.
use pad_mcp::LmTools;
use serde_json::{Value, json};
use std::io::{BufRead, Write};
use std::path::PathBuf;

const USAGE: &str = "쓰는 법: lm_lines --packs <팩 폴더>";

fn main() -> Result<(), String> {
    let mut argv = std::env::args_os().skip(1);
    let (Some(flag), Some(dir), None) = (argv.next(), argv.next().map(PathBuf::from), argv.next()) else {
        return Err(USAGE.into());
    };
    if flag != "--packs" {
        return Err(USAGE.into());
    }
    let tools = LmTools::open(&dir)?;
    let mut out = std::io::stdout().lock();
    let mut say = |line: Value| writeln!(out, "{line}").and_then(|()| out.flush()).map_err(|e| e.to_string());
    say(json!({ "ready": true }))?;
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let request: Result<Value, String> = serde_json::from_str(&line).map_err(|e| format!("JSON 이 아닙니다: {e}"));
        let id = request.as_ref().map_or(Value::Null, |r| r["id"].clone());
        say(match request.and_then(|r| tools.call_tool(r["cmd"].as_str().unwrap_or_default(), &r["args"])) {
            Ok(ok) => json!({ "id": id, "ok": ok }),
            Err(err) => json!({ "id": id, "err": err }),
        })?;
    }
    Ok(())
}
