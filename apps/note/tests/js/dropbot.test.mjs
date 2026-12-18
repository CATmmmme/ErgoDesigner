// ErgoBot 걷음(R0737, 사용자 2026-12-09 "에르고봇도 삭제해줘 — 에르고봇 역할을 각 자리의 에이전트가 할 수 있잖아"): 노트에서 봇 단추·팔레트 항목·askBot·host 봇 함수·아이콘·Rust 명령이 없다.
// 남긴 것: 옛 저장 배치 right:"agent" → 백링크(사용자 배치 자료), 글 안 AI 부재. (필기 단추가 초점을 옮기지 않는 시험은 필기 칸 단추와 함께 R0752 로 걷음.)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const read = (p) => readFileSync(new URL("../../" + p, import.meta.url), "utf8");

test("ErgoBot 흔적이 노트 화면·호스트 어댑터·Rust 껍데기·아이콘표에 없다", () => {
  const app = read("web/js/app.js");
  for (const gone of ["askBot", "botSend", "botAvailable", "botRequest", "botHandover", "collectBotFiles", "ergobot", "ErgoBot 에게 묻기"]) assert.ok(!app.includes(gone), "app.js 에 " + gone);
  const panes = read("web/js/panes/panes.js");
  for (const gone of ["botBtn", "askBot", '"bot"', "ergobot"]) assert.ok(!panes.includes(gone), "panes.js 에 " + gone);
  const host = read("web/js/host.js");
  for (const gone of ["botSend", "botAvailable", "ergobot"]) assert.ok(!host.includes(gone), "host.js 에 " + gone);
  assert.doesNotMatch(read("web/js/ui.js"), /\bbot:|ergobot/);
  assert.doesNotMatch(read("web/vendor/lucide/icons.js"), /ergobot/);
  const lib = read("src-tauri/src/lib.rs");
  assert.doesNotMatch(lib, /ergobot|purge_old_agent_dir/);
  assert.doesNotMatch(read("src-tauri/src/suite_tray_client.rs"), /bot_request_json|send_bot_request|BotAttach|COPYDATA/);
});

test("옛 저장 배치 right:'agent' 는 배치를 읽은 직후 기본 칸(백링크)으로 옮긴다, 오른쪽 칸 탭·팔레트·설정에 도우미가 없다", () => {
  const app = read("web/js/app.js");
  assert.match(app, /if \(S\.ws\.right === "agent"\) S\.ws\.right = "backlinks"/);
  const tabs = app.match(/const RIGHT_TABS = \[[^\n]*\];/)[0];
  assert.doesNotMatch(tabs, /agent|도우미/);
  for (const gone of ["agentHooks", "AgentPanel", "LocalAgentApi", "askAi", "S.agent", 'id: "agent"', "도우미 열기", '"/api/agent']) assert.ok(!app.includes(gone), gone + " 가 남아 있음");
});

test("글 안 AI 는 걷었다: blocks 쪽에 AI 메뉴·부탁 글·host.askAi 가 없다", () => {
  for (const f of ["web/js/blocks/notion.js", "web/js/blocks/notionui.js", "web/js/blocks/host.js"]) {
    const s = read(f);
    for (const gone of ["AI_ACTIONS", "aiPrompt", "openAiMenu", "aiContext", "askAi", "nb-fb-ai"]) assert.ok(!s.includes(gone), `${f}: ${gone}`);
  }
  assert.doesNotMatch(read("web/css/blocks.css"), /\.nb-ai|\.nb-fb-ai/);
});

test("남겨야 하는 것: 라이선스 창이 쓰는 .msg 기본 규칙과 .chip, diff.js 의 recovery 용 함수", async () => {
  const css = read("web/css/app.css");
  assert.match(css, /^\.msg \{/m);
  assert.match(css, /\.chip/);
  assert.doesNotMatch(css, /\.agent\b|\.proposal\b|\.msg\.(me|thinking|tool|err|status)/);
  const D = await import(web("diff.js"));
  assert.equal(typeof D.diffLines, "function");
  assert.equal(typeof D.splitLines, "function");
});

await run();
