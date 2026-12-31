//! `ergo-lm --packs <팩 폴더>` — AI(Claude Code)가 부르는 MCP stdio 서버. 도구 셋은 [`pad_mcp::LmTools`] 를 그대로 부른다.
//! stdout 에는 MCP 글만 나간다. 파일을 쓰지 않고, 통신하지 않고, 명령을 실행하지 않는다.
#[path = "../mcp_spec.rs"]
mod spec;

use pad_mcp::LmTools;
use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, ListToolsResult, PaginatedRequestParams, ServerCapabilities,
    ServerConfig,
};
use rmcp::service::{RequestContext, RoleServer};
use rmcp::{ErrorData, ServerHandler, ServiceExt};
use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "쓰는 법: ergo-lm --packs <팩 폴더>";

struct Server(LmTools);

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("ergo-lm", env!("CARGO_PKG_VERSION")))
            .with_instructions(spec::INSTRUCTIONS)
    }

    async fn list_tools(&self, _: Option<PaginatedRequestParams>, _: RequestContext<RoleServer>) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(spec::tools()))
    }

    async fn call_tool(&self, request: CallToolRequestParams, _: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        let args = request.arguments.unwrap_or_default().into();
        let result = match self.0.call_tool(&request.name, &args) {
            Ok(answer) => CallToolResult::success(vec![ContentBlock::text(answer.to_string())]),
            Err(why) => CallToolResult::error(vec![ContentBlock::text(why)]),
        };
        Ok(result.into())
    }
}

fn run() -> Result<(), String> {
    let mut argv = std::env::args_os().skip(1);
    let (Some(flag), Some(dir), None) = (argv.next(), argv.next().map(PathBuf::from), argv.next()) else {
        return Err(USAGE.into());
    };
    if flag != "--packs" {
        return Err(USAGE.into());
    }
    let server = Server(LmTools::open(&dir)?);
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().map_err(|e| e.to_string())?;
    runtime.block_on(async {
        let running = server.serve(rmcp::transport::stdio()).await.map_err(|e| format!("MCP 연결을 시작하지 못했습니다: {e}"))?;
        running.waiting().await.map_err(|e| format!("MCP 연결이 끊겼습니다: {e}"))?;
        Ok(())
    })
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}
