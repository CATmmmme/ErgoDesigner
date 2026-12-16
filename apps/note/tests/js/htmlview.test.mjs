// .html 그려 보기(R0690) 순수 부분: 파일 종류 · 설치형 볼트의 그려 보기 주소 꼴 · CSP(본체는 frame-src 한 항목만 더함) · Rust 쪽 연결·응답 규칙 문구.
// 화면 동작(sandbox 틀·링크 막음·스크립트 격리)은 tests/js/htmlview_screen.mjs(Chrome), 실제 Tauri 창은 scripts/html_probe.sh.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const calls = [];
let windows = false;
globalThis.document ??= { addEventListener() {} };
globalThis.window = { addEventListener() {}, __TAURI__: { core: {
  invoke: async (cmd, a) => { calls.push([cmd, a]); return "tok123"; },
  convertFileSrc: (p, proto) => (windows ? `http://${proto}.localhost/${encodeURIComponent(p)}` : `${proto}://localhost/${encodeURIComponent(p)}`),
}, fs: {}, dialog: {} } };
const F = await import(web("fileview.js"));
const { TauriVault } = await import(web("vault-tauri.js"));
const read = (rel) => readFileSync(new URL("../../" + rel, import.meta.url), "utf8").replace(/\r\n/g, "\n");

test("fileKind: html·htm 은 html 종류(대소문자 무시), 코드 목록에서는 빠짐 · 아이콘은 코드 파일 그대로", () => {
  for (const p of ["a.html", "폴더/b.HTM", "c.Html"]) assert.equal(F.fileKind(p), "html", p);
  assert.equal(F.fileKind("a.xml"), "text");
  assert.equal(F.fileKind("a.htmlx"), "other");
  assert.equal(F.fileIcon("a.html"), "f-code");
  assert.ok(!F.RUNNABLE.has("html") && !F.RUNNABLE.has("htm"), "기본 앱으로 열기는 그대로 허용");
});

test("TauriVault.htmlUrl: 리눅스는 ergohtml://localhost, 윈도는 http://ergohtml.localhost · 조각마다 인코딩 · d=1 · 스크립트판은 s=1 · 토큰은 한 번만 받음", async () => {
  const v = new TauriVault({ id: "v1", path: "/tmp/볼트" });
  windows = false;
  assert.equal(await v.htmlUrl("보고서/a b#1.html"), "ergohtml://localhost/tok123/%EB%B3%B4%EA%B3%A0%EC%84%9C/a%20b%231.html?d=1");
  assert.equal(await v.htmlUrl("a.htm", { scripts: true }), "ergohtml://localhost/tok123/a.htm?d=1&s=1");
  windows = true;
  assert.equal(await v.htmlUrl("a/b.html"), "http://ergohtml.localhost/tok123/a/b.html?d=1");
  assert.deepEqual(calls, [["plugin:note|html_view_token", { root: "/tmp/볼트" }]]);
});

test("CSP: 본체 style-src 'self'·script-src·connect-src 는 그대로, frame-src 에 ergohtml 한 항목만 더함(설정·메타 같은 값)", () => {
  const conf = JSON.parse(read("src-tauri/tauri.conf.json")).app.security.csp;
  const meta = /Content-Security-Policy" content="([^"]+)"/.exec(read("web/index.html"))[1];
  assert.equal(conf, meta);
  assert.match(conf, /style-src 'self';/);
  assert.match(conf, /script-src 'self' 'wasm-unsafe-eval';/);
  assert.match(conf, /connect-src 'self' ipc: http:\/\/ipc\.localhost;/);
  assert.match(conf, /frame-src blob: http:\/\/asset\.localhost ergohtml: http:\/\/ergohtml\.localhost;/);
  assert.doesNotMatch(conf.replace("'wasm-unsafe-eval'", ""), /unsafe|\*/);
  // 웹판 서버는 틀을 계속 막는다(그려 보기는 설치형만)
  assert.match(read("sync_server.py"), /frame-src 'none'/);
  assert.match(read("server/src/format.rs"), /frame-src 'none'/);
});

test("Rust 연결: 전용 주소 등록·토큰 명령 등록·읽기 전용 범위 확인(vault_root)", () => {
  const main = read("crates/ergo-note-plugin/src/lib.rs"), view = read("crates/ergo-note-plugin/src/html_view.rs");
  const serve = read("crates/ergo-note-plugin/src/html_serve.rs").split("#[cfg(test)]")[0]; // 시험 모듈 제외
  assert.match(main, /\nmod html_serve;\nmod html_view;\n/);
  assert.match(main, /\.register_asynchronous_uri_scheme_protocol\(html_view::SCHEME, html_view::handle\)/);
  assert.match(main, /html_view::html_view_token,/);
  assert.match(view, /pub const SCHEME: &str = "ergohtml";/);
  assert.match(view, /crate::vault_cmd::vault_root\(&app, &root\)\?/); // 고른 볼트 폴더(plugin-fs 범위)만 토큰을 받는다
  assert.match(view, /is_forbidden/); // 범위 금지 폴더는 노트의 vault_file 과 같이 거절
  assert.doesNotMatch(view + serve, /\bstd::fs::(write|remove|rename|create)|OpenOptions/); // 읽기만 — 볼트 파일을 쓰지 않는다
  // 문서 CSP: 바탕은 default-src 'none', 스크립트는 문서 요청의 s=1 일 때만 인라인, eval 은 없음
  assert.match(serve, /default-src 'none'/);
  assert.match(serve, /if scripts \{ "'unsafe-inline'" \} else \{ "'none'" \}/);
  assert.doesNotMatch(serve, /unsafe-eval|connect-src|frame-src/);
  // 기본 권한 파일은 이 일로 넓어지지 않는다(응답은 처리기가 만들고 웹은 명령 하나만 부른다)
  assert.doesNotMatch(read("src-tauri/capabilities/default.json"), /ergohtml|html_view/);
});

await run();
