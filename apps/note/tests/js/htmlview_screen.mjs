// .html 그려 보기 화면 시험(R0690) — 앱이 쓰는 그 Rust 응답 만들기(crates/ergo-note-plugin/src/html_serve.rs)를 작은 서버로 돌려 실제 Chrome(WebView2 와 같은 엔진)에서 본다.
// 사용: node htmlview_screen.mjs <Chrome/Edge> <캡처 폴더> <html_serve_http 실행 파일>
// 앱 쪽은 Tauri 판처럼 http://ergohtml.localhost 주소를 받게 --host-resolver-rules 로 작은 서버에 잇고, 앱 화면은 헤더 없는(메타 CSP 만) 정적 서버로 연다 —
// 설치형은 CSP 가 Tauri 가 주는 헤더와 메타 둘이 같은 값이므로 메타만으로도 같은 판정이다. 브라우저 안 새 볼트(빈 프로필)만 쓰고 사용자 볼트는 건드리지 않는다.
import { spawn } from "node:child_process";
import http from "node:http";
import net from "node:net";
import { mkdtempSync, mkdirSync, readFileSync, existsSync, rmSync, writeFileSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname, extname } from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";
import { fixtures, DOC, BIG, PLAIN } from "./htmlview_fixtures.mjs";

const [edge, outDir, serveBin] = process.argv.slice(2);
if (!edge || !outDir || !serveBin) { console.log("사용: node htmlview_screen.mjs <Chrome/Edge> <캡처 폴더> <html_serve_http>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });
const WEB = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "web");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
const t0 = Date.now();
function check(name, ok, detail = "") {
  if (ok) { pass++; console.log(`ok - ${name} [${((Date.now() - t0) / 1000).toFixed(1)}s]`); }
  else { fail++; console.log(`not ok - ${name}${detail ? " — " + detail : ""}`); }
}
const freePort = () => new Promise((res) => { const s = net.createServer(); s.listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => res(p)); }); });

// ---- 표본 볼트(디스크: 전용 주소 서버용 / 앱 안 볼트: 목록·원문용) ----
const webPort = await freePort();
const tmp = mkdtempSync(join(tmpdir(), "ergo-htmlview-"));
const vaultDir = join(tmp, "vault"), profile = join(tmp, "profile");
const fx = fixtures(webPort);
const EXTRA = process.env.ERGO_HV_EXTRA; // 선택: 교재 같은 단계별 대화형 html 한 장(바닥·슬라이더 시험, 사용자 볼트 아님)
const EXTRA_PATH = "교재 사본.html";
if (EXTRA) fx.files.push({ path: EXTRA_PATH, bytes: readFileSync(EXTRA) });
for (const f of fx.files) { mkdirSync(dirname(join(vaultDir, f.path)), { recursive: true }); writeFileSync(join(vaultDir, f.path), f.bytes); }
writeFileSync(join(tmp, fx.outside.path), fx.outside.bytes);

// ---- 앱 화면용 정적 서버(web/, CSP 헤더 없음 — 메타 CSP 만) ----
const MIME = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css", ".svg": "image/svg+xml", ".png": "image/png", ".webp": "image/webp",
  ".woff2": "font/woff2", ".woff": "font/woff", ".json": "application/json", ".wasm": "application/wasm", ".ico": "image/x-icon", ".txt": "text/plain" };
const hits = []; // 앱 정적 서버에 닿은 요청 경로 — 문서가 바깥(여기선 앱 출처)으로 새려 한 흔적
const webSrv = http.createServer((req, res) => {
  hits.push(req.url);
  const p = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const file = join(WEB, p === "/" ? "index.html" : p);
  if (!file.startsWith(WEB) || !existsSync(file) || !statSync(file).isFile()) { res.writeHead(404); res.end("없음"); return; }
  res.writeHead(200, { "Content-Type": MIME[extname(file)] || "application/octet-stream", "Cache-Control": "no-store" });
  res.end(readFileSync(file));
});
webSrv.on("upgrade", (req, sock) => { hits.push("UPGRADE " + req.url); sock.destroy(); });
await new Promise((r) => webSrv.listen(webPort, "127.0.0.1", r));

// ---- 전용 주소 서버(앱 Rust 와 같은 html_serve.rs) ----
const servePort = await freePort();
const serve = spawn(serveBin, [vaultDir, String(servePort)], { stdio: ["ignore", "pipe", "inherit"] });
await new Promise((res, rej) => { serve.stdout.once("data", res); serve.once("exit", () => rej(new Error("html_serve_http 가 바로 끝났어요"))); setTimeout(() => rej(new Error("html_serve_http 시작 시간 초과")), 10000); });

const extraArgs = JSON.parse(process.env.ERGO_EDGE_ARGS || "[]");
const proc = spawn(edge, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--password-store=basic", "--no-default-browser-check",
  "--disable-extensions", "--disable-sync", "--disable-features=Translate", "--disable-background-networking", "--disable-component-update", "--window-size=1440,900",
  `--host-resolver-rules=MAP ergohtml.localhost 127.0.0.1:${servePort}`, ...extraArgs, "about:blank"], { stdio: ["ignore", "ignore", "pipe"], windowsHide: true });
let browserLog = "";
proc.stderr.on("data", (b) => { browserLog = (browserLog + b.toString()).slice(-4000); });

let ws = null, seq = 0, session = null;
const pending = new Map(), events = [];
function send(method, params = {}, sessionId) {
  if (ws?.readyState !== 1) return Promise.reject(new Error("디버깅 연결이 닫혀 있어요"));
  const id = ++seq;
  ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => { pending.delete(id); reject(new Error(`CDP 시간 초과: ${method} · ${(params.expression || "").slice(0, 120)}`)); }, 30000);
    timer.unref();
    pending.set(id, { resolve: (v) => { clearTimeout(timer); resolve(v); }, reject: (e) => { clearTimeout(timer); reject(e); } });
  });
}
const page = (m, p) => send(m, p, session);
async function ev(expr) {
  const r = await page("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error("evaluate: " + (r.exceptionDetails.exception?.description || r.exceptionDetails.text));
  return r.result.value;
}
async function waitFor(expr, ms = 10000, f = ev) {
  const s = Date.now();
  while (Date.now() - s < ms) { try { if (await f(`(async () => !!(await (${expr})))()`)) return true; } catch { /* 아직 */ } await sleep(100); }
  return false;
}

// 캡처 PNG(8비트 RGB·RGBA, 끼움 없음) → {w, h, at(x, y)=[r,g,b]} — 흰 바닥을 화소로 재려고
function decodePng(buf) {
  let off = 8, w = 0, h = 0, bpp = 4; const idat = [];
  while (off < buf.length) { const len = buf.readUInt32BE(off), type = buf.toString("latin1", off + 4, off + 8), d = buf.subarray(off + 8, off + 8 + len);
    if (type === "IHDR") { w = d.readUInt32BE(0); h = d.readUInt32BE(4); bpp = d[9] === 6 ? 4 : 3; } else if (type === "IDAT") idat.push(d); off += 12 + len; }
  const raw = zlib.inflateSync(Buffer.concat(idat)), stride = w * bpp, px = Buffer.alloc(h * stride);
  for (let y = 0; y < h; y++) { const f = raw[y * (stride + 1)], row = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let i = 0; i < stride; i++) { const a = i >= bpp ? px[y * stride + i - bpp] : 0, b = y ? px[(y - 1) * stride + i] : 0, c = i >= bpp && y ? px[(y - 1) * stride + i - bpp] : 0;
      const pr = f === 0 ? 0 : f === 1 ? a : f === 2 ? b : f === 3 ? (a + b) >> 1 : (() => { const p = a + b - c, pa = Math.abs(p - a), pb = Math.abs(p - b), pc = Math.abs(p - c); return pa <= pb && pa <= pc ? a : pb <= pc ? b : c; })();
      px[y * stride + i] = (row[i] + pr) & 255; } }
  return { w, h, at: (x, y) => [px[y * stride + x * bpp], px[y * stride + x * bpp + 1], px[y * stride + x * bpp + 2]] };
}
async function shot(name) {
  await sleep(500);
  const r = await page("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(outDir, name), Buffer.from(r.data, "base64"));
  console.log("캡처: " + join(outDir, name));
  return Buffer.from(r.data, "base64");
}

// ---- 틀 안 문서 들여다보기: 같은 프로세스면 실행 맥락, 따로 떨어진 프로세스면 붙은 세션으로 ----
const ctxByFrame = new Map(), frameSessions = new Map();
async function frameEval(expr) {
  const body = { expression: expr, awaitPromise: true, returnByValue: true };
  let r;
  const fs = [...frameSessions.values()].at(-1); // 따로 떨어진 프로세스(사이트 격리)의 틀: 마지막으로 붙은 것이 지금 틀
  if (fs) r = await send("Runtime.evaluate", body, fs);
  else {
    const tree = await page("Page.getFrameTree");
    const child = tree.frameTree.childFrames?.[0]?.frame;
    const cid = child && ctxByFrame.get(child.id);
    if (!cid) throw new Error("iframe 없음");
    r = await page("Runtime.evaluate", { ...body, contextId: cid });
  }
  if (r.exceptionDetails) throw new Error("틀 evaluate: " + (r.exceptionDetails.exception?.description || r.exceptionDetails.text));
  return r.result.value;
}
const fwait = (expr, ms = 10000) => waitFor(expr, ms, frameEval);
const click = (sel) => ev(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return false; el.click(); return true; })()`);

async function cleanup() {
  try { if (ws && ws.readyState === 1) { send("Browser.close").catch(() => {}); await sleep(500); } } catch { /* 닫기 실패는 아래에서 */ }
  try { if (proc.exitCode === null) proc.kill(); } catch { /* 이미 닫힘 */ }
  try { serve.kill(); } catch { /* 이미 닫힘 */ }
  webSrv.close();
  for (let i = 0; i < 20 && proc.exitCode === null; i++) await sleep(100);
  for (let i = 0; i < 5; i++) { try { rmSync(tmp, { recursive: true, force: true }); break; } catch { await sleep(300); } }
}

try {
  const portFile = join(profile, "DevToolsActivePort");
  let port = null;
  for (let i = 0; i < 150 && !port; i++) { if (existsSync(portFile)) port = Number(readFileSync(portFile, "utf8").split(/\r?\n/)[0]) || null; if (!port) await sleep(100); }
  if (!port) throw new Error("디버그 포트를 찾지 못했어요: " + browserLog);
  const ver = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
  ws = new WebSocket(ver.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("CDP 연결 실패")); });
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && pending.has(msg.id)) { const p = pending.get(msg.id); pending.delete(msg.id); if (msg.error) p.reject(new Error(msg.error.message)); else p.resolve(msg.result); }
    else if (msg.method) {
      events.push(msg);
      if (msg.method === "Runtime.executionContextCreated" && msg.params.context.auxData?.isDefault && msg.params.context.auxData.frameId) ctxByFrame.set(msg.params.context.auxData.frameId, msg.params.context.id);
      if (msg.method === "Runtime.executionContextDestroyed") for (const [f, c] of ctxByFrame) if (c === msg.params.executionContextId) ctxByFrame.delete(f);
      if (msg.method === "Runtime.executionContextsCleared" && msg.sessionId === session) ctxByFrame.clear();
      if (msg.method === "Target.attachedToTarget" && msg.params.targetInfo.type === "iframe") { frameSessions.set(msg.params.targetInfo.targetId, msg.params.sessionId); }
      if (msg.method === "Target.detachedFromTarget") for (const [f, s] of frameSessions) if (s === msg.params.sessionId) frameSessions.delete(f);
    }
  };
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  ({ sessionId: session } = await send("Target.attachToTarget", { targetId, flatten: true }));
  await page("Runtime.enable"); await page("Log.enable"); await page("Page.enable"); await page("Network.enable");
  await page("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: false, flatten: true });
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await page("Page.navigate", { url: `http://127.0.0.1:${webPort}/` });

  // 새 볼트 열고 표본을 앱 안 볼트에 넣는다(목록·원문 보기용). 그려 보기 주소는 설치형 TauriVault.htmlUrl 과 같은 꼴로 끼운다.
  check("시작 화면", await waitFor(`document.querySelector(".start")`));
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await waitFor(`document.querySelector(".dialog .btn.primary")`); await click(".dialog .btn.primary");
  check("볼트가 열린다", await waitFor(`document.querySelector(".shell .doc-title")`));
  for (const f of fx.files) await ev(`(async () => { const b = Uint8Array.from(atob(${JSON.stringify(f.bytes.toString("base64"))}), (c) => c.charCodeAt(0)); await window.__odyssey.S.vault.write(${JSON.stringify(f.path)}, b); })()`);
  await ev(`(async () => { const O = window.__odyssey; await O.refreshFiles(); })()`);
  const installHtmlUrl = () => ev(`(() => { const S = window.__odyssey.S; S.vault.htmlUrl = async (p, { scripts = false } = {}) =>
    "http://ergohtml.localhost/t0/" + p.split("/").map(encodeURIComponent).join("/") + "?d=1" + (scripts ? "&s=1" : ""); return true; })()`);
  await installHtmlUrl();
  const meta = await ev(`document.querySelector('meta[http-equiv="Content-Security-Policy"]').content`);
  check("본체 CSP: style-src 'self' 그대로·frame-src 만 ergohtml 한 항목 더함", /style-src 'self';/.test(meta) && /frame-src blob: http:\/\/asset\.localhost ergohtml: http:\/\/ergohtml\.localhost;/.test(meta) && !/unsafe/.test(meta.replace("'wasm-unsafe-eval'", "")), meta);

  // ---- 1) 열면 그려진 모습 ----
  await ev(`window.__odyssey.openFile(${JSON.stringify(DOC)})`);
  check("html 을 열면 기본이 '보기' — sandbox iframe(allow-scripts 만 — 스크립트 기본 켜짐, allow-same-origin 없음)", await waitFor(`document.querySelector("iframe.fv-html")`) && await ev(`document.querySelector("iframe.fv-html").getAttribute("sandbox") === "allow-scripts"`));
  check("머리에 '보기 / 원문' 전환(보기 눌림)", await ev(`(() => { const b = [...document.querySelectorAll(".navbar .html-seg button")]; return b.length === 2 && b[0].textContent === "보기" && b[0].getAttribute("aria-pressed") === "true" && b[1].textContent === "원문" && b[1].getAttribute("aria-pressed") === "false"; })()`));
  check("틀 안 문서가 불러와졌다", await fwait(`document.getElementById("h")`));
  const state = JSON.parse(await frameEval(`JSON.stringify((() => { const cs = (id, p) => getComputedStyle(document.getElementById(id))[p]; const img = (id) => document.getElementById(id).naturalWidth;
    return { h1: cs("h", "color"), inl: cs("inl", "color"), box: cs("box", "borderTopColor"), ext: cs("ext", "color"), bodyBg: getComputedStyle(document.body).backgroundColor, rect: getComputedStyle(document.getElementById("rect")).fill,
      data: img("dataimg"), rel: img("relimg"), up: img("upimg"), out: img("outimg"), net: img("netimg"), probe: document.getElementById("probe").textContent, ctx: String(window.__TAURI__ || window.__TAURI_INTERNALS__ || "") }; })())`));
  check("인라인 <style> 이 먹는다(본체는 style-src 'self')", state.h1 === "rgb(1, 2, 3)" && state.box === "rgb(4, 5, 6)" && state.bodyBg === "rgb(255, 251, 230)", JSON.stringify(state));
  check("style 속성이 먹는다", state.inl === "rgb(10, 20, 30)", JSON.stringify(state));
  check("인라인 svg 가 그려진다", state.rect === "rgb(120, 60, 200)", JSON.stringify(state));
  check("data: 그림이 보인다", state.data === 20, JSON.stringify(state));
  check("볼트 안 상대 경로 그림·css 가 풀린다(img/ok.png, ../위.png, 외부.css)", state.rel === 40 && state.up === 20 && state.ext === "rgb(11, 12, 13)", JSON.stringify(state));
  check("볼트 밖 ../ 경로(../../밖.png)와 바깥 주소 그림은 안 열린다", state.out === 0 && state.net === 0, JSON.stringify(state));
  check("스크립트는 기본으로 돈다(문서 안 스크립트가 결과를 쓰기 시작함)", /^(\{|스크립트 실행됨)/.test(state.probe), state.probe);
  const docResp = events.findLast((e) => e.method === "Network.responseReceived" && e.params.type === "Document" && e.params.response.url.includes("/t0/") && e.params.response.url.includes(encodeURIComponent("표본")));
  const hdr = docResp?.params.response.headers || {};
  const csp = hdr["Content-Security-Policy"] || hdr["content-security-policy"] || "";
  check("문서 응답 머리에 전용 CSP(default-src 'none'·script-src 인라인만·sandbox allow-scripts)가 실렸다", /default-src 'none'/.test(csp) && /script-src 'unsafe-inline'/.test(csp) && /sandbox allow-scripts$/.test(csp) && !/unsafe-eval/.test(csp) && !/https?:\/\/(?!ergohtml\.localhost)/.test(csp), csp);
  check("문서 응답이 같은 출처가 아닌 전용 주소에서 왔다", docResp?.params.response.url.startsWith("http://ergohtml.localhost/t0/"), docResp?.params.response.url);
  await shot("html-view-dark-1440.png");

  // ---- 2) 링크: # 이동은 되고, 바깥 주소·다른 파일은 안 열린다 ----
  const rectOf = async (sel) => { const r = JSON.parse(await frameEval(`JSON.stringify((() => { const b = document.querySelector(${JSON.stringify(sel)}).getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 }; })())`));
    const f = await ev(`(() => { const b = document.querySelector("iframe.fv-html").getBoundingClientRect(); return { x: b.x + 1, y: b.y + 1 }; })()`); return { x: f.x + r.x, y: f.y + r.y }; };
  const mouse = async (sel) => { const p = await rectOf(sel); for (const type of ["mousePressed", "mouseReleased"]) await page("Input.dispatchMouseEvent", { type, ...p, button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: 1 }); };
  const scrollY = () => frameEval(`Math.round(window.scrollY)`);
  check("처음엔 맨 위", (await scrollY()) === 0);
  await mouse("#a-anchor"); await sleep(600);
  check("같은 문서 # 링크는 이동한다(스크롤됨·문서 그대로)", (await scrollY()) > 500 && await frameEval(`document.getElementById("h") !== null`));
  const toasts = () => ev(`[...document.querySelectorAll(".otoast-text")].map((e) => e.textContent).join("|")`);
  await ev(`document.querySelector("iframe.fv-html").dataset.mark = "1"`);
  await frameEval(`window.scrollTo(0, 0)`);
  await mouse("#a-out"); await sleep(1500);
  const afterOut = { toast: await toasts(), same: await ev(`document.querySelector("iframe.fv-html")?.dataset.mark || ""`), doc: await frameEval(`document.getElementById("h") !== null`).catch(() => false) };
  check("바깥 주소 링크: 열리지 않고 문서가 그대로(되돌려 그림)·알림", afterOut.doc && /이동하지 않아요/.test(afterOut.toast), JSON.stringify(afterOut));
  await ev(`document.querySelector(".otoast-x")?.click()`); await sleep(400); // 공용 토스트는 한 번에 하나 — 닫아야 다음이 선다
  await mouse("#a-file"); await sleep(1500);
  const afterFile = { toast: await toasts(), doc: await frameEval(`document.getElementById("h") !== null && !document.getElementById("other")`).catch(() => false) };
  check("다른 파일 링크: 열리지 않고 문서가 그대로·알림", afterFile.doc && /이동하지 않아요/.test(afterFile.toast), JSON.stringify(afterFile));

  // ---- 3) 원문 전환 ----
  await ev(`[...document.querySelectorAll(".navbar .html-seg button")][1].click()`);
  check("'원문' = 지금의 코드 편집기(iframe 없음, <!doctype 원문)", await waitFor(`!document.querySelector("iframe.fv-html") && document.querySelector(".cm-editor") && document.querySelector(".cm-content").textContent.startsWith("<!doctype html>")`));
  check("원문일 때 '원문' 눌림", await ev(`[...document.querySelectorAll(".navbar .html-seg button")][1].getAttribute("aria-pressed") === "true"`));
  await shot("html-raw-dark-1440.png");
  await ev(`[...document.querySelectorAll(".navbar .html-seg button")][0].click()`);
  check("'보기'로 돌아오면 다시 그려진다", await waitFor(`document.querySelector("iframe.fv-html")`) && await fwait(`document.getElementById("h")`));

  // ---- 4) 스크립트: 기본 켜짐·막대 군더더기 없음·격리 확인·끄기 ----
  const msgs = []; // 틀이 부모에게 보낸 결과(참고용)
  check("스크립트 스위치는 기본 켜짐 — 경고 배지·파일 이름·긴 안내 글이 막대에 없다(안내는 title, 켜면 움직여요 는 끈 때만)", await ev(`document.querySelector(".fv-html-wrap .switch").checked && !document.querySelector(".fv-html-warn") && !document.querySelector(".fv-html-wrap .fv-title") && document.querySelector(".fv-html-wrap .fv-hint").hidden && /바깥 주소/.test(document.querySelector(".fv-html-wrap .fv-bar").title) && /바깥 주소/.test(document.querySelector(".fv-html-wrap .switch").title)`));
  check("기본 sandbox=allow-scripts(allow-same-origin 없음)", await waitFor(`document.querySelector("iframe.fv-html")?.getAttribute("sandbox") === "allow-scripts"`));
  check("스크립트가 돌고 결과를 남긴다", await fwait(`document.getElementById("probe").textContent.startsWith("{")`, 15000));
  const probe = JSON.parse(await frameEval(`document.getElementById("probe").textContent`));
  check("격리: 문서 출처가 불투명(null)·부모 DOM·저장소·쿠키·팝업·최상위 이동 모두 막힘", probe.origin === "null" && probe.parentDom === "blocked" && probe.parentTauri === "blocked" && probe.storage === "blocked" && probe.cookie === "blocked" && probe.popup === "null" && probe.topNav === "blocked", JSON.stringify(probe));
  check("격리: Tauri 전역·IPC 통로가 틀 안에 없다", probe.tauri === "undefined" && probe.internals === "undefined" && probe.ipc === "undefined" && probe.webkit === "undefined", JSON.stringify(probe));
  check("격리: 바깥 주소·같은 볼트 주소·IPC 주소로 fetch·XHR 모두 막힘", probe.fetch.every((x) => x.endsWith("막힘")) && probe.fetch.length === 5 && probe.xhr === "막힘", JSON.stringify(probe));
  await sleep(800); // 늦게 가는 시도(이미지·sendBeacon·WebSocket·틀)까지
  await ev(`new Image().src = location.origin + "/probe-control"`); await sleep(300); // 대조: 막히지 않는 본체 쪽 요청은 서버 기록에 잡힌다(기록 장치가 눈먼 게 아님)
  check("대조: 본체의 같은 출처 요청은 서버 기록에 잡힌다", hits.includes("/probe-control"));
  check("격리: 앱 출처로 fetch·이미지·sendBeacon·WebSocket·css·틀 시도가 하나도 닿지 않았다(서버 기록 0)", !hits.some((u) => /probe-(fetch|img|beacon|css|frame|ws)|UPGRADE/.test(u)), JSON.stringify(hits.filter((u) => /probe-|UPGRADE/.test(u))));
  check("격리: eval·new Function 막힘(인라인 스크립트만 허용)", probe.eval === "blocked" && probe.fnCtor === "blocked", JSON.stringify(probe));
  check("스크립트를 켜도 문서 응답 CSP 는 인라인 스크립트만(unsafe-eval·바깥 출처 없음)", await (async () => { const r = events.findLast((e) => e.method === "Network.responseReceived" && e.params.type === "Document" && e.params.response.url.includes("s=1")); const c = r?.params.response.headers["Content-Security-Policy"] || r?.params.response.headers["content-security-policy"] || "";
    return /script-src 'unsafe-inline'/.test(c) && /sandbox allow-scripts$/.test(c) && !/unsafe-eval/.test(c) && /connect-src|default-src 'none'/.test(c); })());
  await shot("html-script-on-dark-1440.png");
  // 스크립트가 켜진 틀에서 링크도 같은 규칙
  // 끄기: 스위치를 끄면 sandbox="" + 스크립트 없음으로 다시 그린다
  await ev(`document.querySelector(".fv-html-wrap .switch").click()`);
  check("스위치로 끄면 sandbox=\"\"·문서 스크립트가 돌지 않는다", await waitFor(`document.querySelector("iframe.fv-html")?.getAttribute("sandbox") === ""`) && await fwait(`document.getElementById("probe").textContent === "스크립트가 돌지 않았어요."`));
  check("끄면 문서 응답 CSP 는 script-src 'none'·sandbox 만", (() => { const r = events.findLast((e) => e.method === "Network.responseReceived" && e.params.type === "Document" && e.params.response.url.includes("/t0/") && !e.params.response.url.includes("s=1")); const c = r?.params.response.headers["Content-Security-Policy"] || r?.params.response.headers["content-security-policy"] || "";
    return /script-src 'none'/.test(c) && /sandbox$/.test(c); })());
  await shot("html-script-off-dark-1440.png");
  await ev(`document.querySelector(".fv-html-wrap .switch").click()`);
  check("다시 켜면 스크립트가 돈다", await waitFor(`document.querySelector("iframe.fv-html")?.getAttribute("sandbox") === "allow-scripts"`) && await fwait(`document.getElementById("probe").textContent.startsWith("{")`, 15000));
  await ev(`document.querySelector(".otoast-x")?.click()`); await sleep(400); // 공용 토스트는 한 번에 하나 — 닫아야 다음이 선다
  await mouse("#a-out"); await sleep(1500);
  check("스크립트 켠 채 바깥 주소 링크도 안 열린다", /이동하지 않아요/.test(await toasts()) && await frameEval(`document.getElementById("h") !== null`).catch(() => false));
  // 끈 선택은 그 경로 기준으로 기억된다(세션 메모리) — 다른 문서로 갔다 와도·보기를 새로 만들어도(원문↔보기) 끈 채. 앱을 켤 때 지난 탭 다시 열기로 열린 것도 끈 채.
  const H = "window.__odyssey.HTML_SCRIPTS", offNow = `document.querySelector("iframe.fv-html")?.getAttribute("sandbox") === "" && !document.querySelector(".fv-html-wrap .switch").checked && !document.querySelector(".fv-html-wrap .fv-hint").hidden`;
  const onNow = `document.querySelector("iframe.fv-html")?.getAttribute("sandbox") === "allow-scripts" && document.querySelector(".fv-html-wrap .switch").checked && document.querySelector(".fv-html-wrap .fv-hint").hidden`;
  await ev(`document.querySelector(".fv-html-wrap .switch").click()`); await waitFor(`document.querySelector("iframe.fv-html")?.getAttribute("sandbox") === ""`); // 끈 채로 닫는다
  check("끄면 막대에 '켜면 움직여요' 안내가 뜬다", await ev(`document.querySelector(".fv-html-wrap .fv-hint").textContent === "켜면 움직여요" && !document.querySelector(".fv-html-wrap .fv-hint").hidden`));
  await ev(`window.__odyssey.openFile("환영해요.md")`); await sleep(300);
  await ev(`window.__odyssey.openFile(${JSON.stringify(DOC)})`);
  check("끈 채 보기를 닫았다 다시 열어도 꺼진 채다(경로 기준 기억)", await waitFor(offNow) && await fwait(`document.getElementById("probe").textContent === "스크립트가 돌지 않았어요."`));
  await ev(`[...document.querySelectorAll(".navbar .html-seg button")][1].click()`); await waitFor(`document.querySelector(".cm-content")`);
  await ev(`[...document.querySelectorAll(".navbar .html-seg button")][0].click()`);
  check("원문 ↔ 보기로 보기를 새로 만들어도 꺼진 채다", await waitFor(offNow));
  const DOC2 = DOC.replace("표본", "표본 옮김");
  await ev(`window.__odyssey.movePath(${JSON.stringify(DOC)}, ${JSON.stringify(DOC2)}, { quiet: true })`);
  check("이름을 바꿔도 꺼진 기억이 새 경로로 따라간다", await ev(`${H}.isOn(${JSON.stringify(DOC2)}) === false && ${H}.isOn(${JSON.stringify(DOC)}) === true`));
  await ev(`window.__odyssey.openFile(${JSON.stringify(DOC2)})`); await waitFor(offNow);
  await ev(`window.__odyssey.movePath(${JSON.stringify(DOC2)}, ${JSON.stringify(DOC)}, { quiet: true })`);
  await ev(`window.__odyssey.openFile(${JSON.stringify(DOC)})`);
  check("스위치를 켜면 기억이 풀려 다시 열어도 켜진 채다", await waitFor(offNow) && await ev(`(document.querySelector(".fv-html-wrap .switch").click(), true)`) && await waitFor(onNow) && await ev(`${H}.isOn(${JSON.stringify(DOC)})`));
  await ev(`window.__odyssey.openFile(${JSON.stringify(DOC)})`); await waitFor(onNow);
  await ev(`${H}.restore([${JSON.stringify(DOC)}])`); // 앱을 켤 때 지난 탭 다시 열기가 하는 일(그 탭은 살아 있다)
  await ev(`window.__odyssey.openFile("환영해요.md", { newTab: true })`); await sleep(300);
  await ev(`window.__odyssey.openFile(${JSON.stringify(DOC)})`); // 이미 열린 탭으로 돌아옴 — 직접 새로 연 것이 아니다
  check("지난 탭 다시 열기로 열린 .html 은 스크립트가 꺼진 채·'켜면 움직여요'(그 탭이 살아 있는 동안)", await waitFor(offNow) && await fwait(`document.getElementById("probe").textContent === "스크립트가 돌지 않았어요."`) && await ev(`${H}.why(${JSON.stringify(DOC)}) === "restore"`));
  await ev(`document.querySelector(".fv-html-wrap .switch").click()`);
  check("그때 켜면 스크립트가 돈다(그 세션만 — 기억이 풀림)", await waitFor(onNow) && await fwait(`document.getElementById("probe").textContent.startsWith("{")`, 15000) && await ev(`${H}.isOn(${JSON.stringify(DOC)})`));
  await ev(`${H}.restore([${JSON.stringify(DOC)}])`);
  await ev(`window.__odyssey.openFile(${JSON.stringify(PLAIN)})`); await sleep(300); // 이 탭이 다른 문서로 가서 복원 탭은 없어졌다
  await ev(`window.__odyssey.openFile(${JSON.stringify(DOC)})`); // 사용자가 직접 다시 열음
  check("복원 표시는 직접 다시 열면 풀려 켠 채로 열린다", await waitFor(onNow) && await ev(`${H}.why(${JSON.stringify(DOC)}) === null`));

  // ---- 5) 큰 파일 ----
  const tBig = Date.now();
  await ev(`window.__odyssey.openFile(${JSON.stringify(BIG)})`);
  check("수 MB(≈7 MB) 문서도 열린다", await fwait(`document.getElementById("probe")?.textContent === "끝" && document.getElementById("dataimg").naturalWidth === 20`, 20000));
  const bigMs = Date.now() - tBig;
  const respMs = Date.now(); await ev(`1 + 1`); const idle = Date.now() - respMs;
  check(`큰 문서 열기 5초 안·열린 뒤 앱 응답 지연 작음(열기 ${bigMs}ms, 응답 ${idle}ms)`, bigMs < 5000 && idle < 500);
  const longTask = await ev(`(async () => { const t = performance.now(); await new Promise((r) => requestAnimationFrame(() => r())); return Math.round(performance.now() - t); })()`);
  check(`큰 문서를 연 뒤 화면 한 프레임 ${longTask}ms(멈춤 없음 기준 250ms)`, longTask < 250);

  // ---- 6) 바탕 없는 문서·테마 ----
  await ev(`window.__odyssey.openFile(${JSON.stringify(PLAIN)})`);
  check("바탕 없는 문서 열림", await fwait(`document.getElementById("h")`));
  const plainBg = await frameEval(`getComputedStyle(document.body).backgroundColor + "|" + getComputedStyle(document.documentElement).backgroundColor`);
  // 틀 자신은 바탕을 깔지 않는다(투명). 어둡게에서 바탕 없는 문서는 브라우저가 검은 글자가 읽히게 흰 종이를 깐다(밝게는 아래서 앱 바탕이 비치는지 잼)
  check("틀 자신은 흰 바탕을 깔지 않는다(투명)", await ev(`getComputedStyle(document.querySelector("iframe.fv-html")).backgroundColor === "rgba(0, 0, 0, 0)"`), plainBg);
  const probePx = async (png) => { const f = JSON.parse(await ev(`JSON.stringify((() => { const b = document.querySelector("iframe.fv-html").getBoundingClientRect(); return { x: Math.round(b.x), y: Math.round(b.y) }; })())`)); return png.at(f.x + 500, f.y + 450); };
  const [pr, pg, pb] = await probePx(decodePng(await shot("html-plain-dark-1440.png")));
  check("어둡게: 바탕 없는 문서는 글자가 읽히는 밝은 바탕(검은 글자 보호)", pr > 240 && pg > 240 && pb > 240, `${pr},${pg},${pb}`);
  await ev(`import("./js/ui/appcolor.js").then((m) => m.setTheme("light"))`); await sleep(500);
  check("밝게 테마로 바꿔도 틀이 그대로 있다", await ev(`document.documentElement.dataset.theme === "light" && !!document.querySelector("iframe.fv-html")`));
  const lp = await probePx(decodePng(await shot("html-plain-light-1440.png")));
  const boxBg = (await ev(`getComputedStyle(document.querySelector(".fv-html-box")).backgroundColor`)).match(/\d+/g).map(Number);
  check("밝게: 바탕 없는 문서에는 앱 테마 바탕(상자 바탕)이 비친다", lp.every((v, k) => Math.abs(v - boxBg[k]) <= 2), `${lp} vs ${boxBg.slice(0, 3)}`);
  await ev(`window.__odyssey.openFile(${JSON.stringify(DOC)})`);
  await fwait(`document.getElementById("h")`); await shot("html-view-light-1440.png");
  await ev(`[...document.querySelectorAll(".navbar .html-seg button")][1].click()`); await waitFor(`document.querySelector(".cm-content")`); await shot("html-raw-light-1440.png");
  await ev(`[...document.querySelectorAll(".navbar .html-seg button")][0].click()`); await waitFor(`document.querySelector("iframe.fv-html")`);
  await fwait(`document.getElementById("probe").textContent.startsWith("{")`, 15000); await shot("html-script-on-light-1440.png");
  await ev(`import("./js/ui/appcolor.js").then((m) => m.setTheme("dark"))`);
  // 폰 폭
  await page("Emulation.setDeviceMetricsOverride", { width: 390, height: 800, deviceScaleFactor: 2, mobile: true });
  await sleep(600); await shot("html-view-dark-390.png");
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });


  // ---- 6-2) 교재(선택, ERGO_HV_EXTRA): 문서 영역이 보기 상자 아래 끝까지 차고 흰 바닥이 없다·슬라이더가 바로 움직인다 ----
  if (EXTRA) for (const theme of ["dark", "light"]) for (const height of [800, 1200]) {
    await page("Emulation.setDeviceMetricsOverride", { width: 1440, height, deviceScaleFactor: 1, mobile: false });
    await ev(`import("./js/ui/appcolor.js").then((m) => m.setTheme(${JSON.stringify(theme)}))`);
    await ev(`window.__odyssey.openFile("환영해요.md")`); await sleep(200);
    await ev(`window.__odyssey.openFile(${JSON.stringify(EXTRA_PATH)})`);
    await waitFor(`document.querySelector("iframe.fv-html")`);
    if (await ev(`!document.querySelector(".fv-html-wrap .switch").checked`)) { await ev(`document.querySelector(".fv-html-wrap .switch").click()`); await sleep(300); } // 옛 기본(꺼짐)에서도 같은 시험이 돌게
    await fwait(`document.getElementById("f1")`, 15000);
    const name = `html-textbook-${theme}-${height}.png`;
    const png = decodePng(await shot(name));
    const g = JSON.parse(await ev(`JSON.stringify((() => { const r = (s) => { const b = document.querySelector(s).getBoundingClientRect(); return { x: Math.round(b.x), y: Math.round(b.y), w: Math.round(b.width), h: Math.round(b.height) }; };
      return { box: r(".fv-html-box"), frame: r("iframe.fv-html"), wrap: r(".fv-html-wrap"), win: innerHeight, sandbox: document.querySelector("iframe.fv-html").getAttribute("sandbox"), sw: document.querySelector(".fv-html-wrap .switch").checked }; })())`));
    // 틀 안쪽에서 순백(≥250, 문서 글자색 #f4f5f6 은 제외) 화소가 차지하는 비율
    const white = (x0, x1) => { let n = 0, t = 0; for (let y = g.frame.y + 4; y < g.frame.y + g.frame.h - 4; y++) for (let x = x0; x < x1; x += 7) { const [r, gg, b] = png.at(x, y); t++; if (r >= 250 && gg >= 250 && b >= 250) n++; } return t ? n / t : 1; };
    const frac = white(g.frame.x + 6, g.frame.x + g.frame.w - 22); // 오른쪽 22px 는 틀 스크롤 막대(문서 색 모양이라 밝다)를 뺀다
    const gap = g.box.y + g.box.h - (g.frame.y + g.frame.h); // 상자 아래 끝과 틀 사이
    console.log(`  [${theme} ${height}] ${JSON.stringify(g)} 흰 화소 ${(frac * 100).toFixed(1)}% 틀아래빈틈 ${gap}px`);
    check(`교재 ${theme} ${height}: 틀이 보기 상자 아래 끝까지 차 있다(빈틈 안쪽 여백 이내)`, gap <= 16, JSON.stringify(g));
    check(`교재 ${theme} ${height}: 틀 안에 흰 바닥이 없다(순백(≥250) 화소 1% 미만${theme === "light" ? " — 밝게는 문서 판이 어둡다면 그 밖은 앱 바탕" : ""})`, frac < 0.01 || theme === "light" && frac < 0.5, `${(frac * 100).toFixed(1)}%`);
    await frameEval(`document.querySelector("#next")?.click(); window.scrollTo(0, 1e6)`); await sleep(300);
    const png2 = decodePng(await shot(`html-textbook-${theme}-${height}-bottom.png`));
    let n2 = 0, t2 = 0; for (let y = g.frame.y + 4; y < g.frame.y + g.frame.h - 4; y++) for (let x = g.frame.x + 6; x < g.frame.x + g.frame.w - 22; x += 7) { const [r, gg, b] = png2.at(x, y); t2++; if (r >= 250 && gg >= 250 && b >= 250) n2++; }
    check(`교재 ${theme} ${height}: 맨 아래까지 내려도 흰 바닥이 없다`, n2 / t2 < 0.01 || theme === "light" && n2 / t2 < 0.5, `${(n2 / t2 * 100).toFixed(1)}%`);
    check(`교재 ${theme} ${height}: 스크립트가 기본 켜져 슬라이더가 바로 움직인다`, g.sandbox === "allow-scripts" && await frameEval(`(() => { const f = document.getElementById("f1"), v = document.getElementById("f1v"); const a = v.textContent; f.value = 700; f.dispatchEvent(new Event("input")); return v.textContent !== a && v.textContent !== ""; })()`));
  }
  // 열린 채로 창 높이를 키웠다 줄였다(최대화·복원) — 틀이 새 크기로 다시 그려지고 흰 바닥이 안 남는다
  if (EXTRA) for (const theme of ["dark", "light"]) {
    await ev(`import("./js/ui/appcolor.js").then((m) => m.setTheme(${JSON.stringify(theme)}))`);
    await page("Emulation.setDeviceMetricsOverride", { width: 1000, height: 600, deviceScaleFactor: 1, mobile: false });
    await ev(`window.__odyssey.openFile("환영해요.md")`); await sleep(200);
    await ev(`window.__odyssey.openFile(${JSON.stringify(EXTRA_PATH)})`);
    await waitFor(`document.querySelector("iframe.fv-html")`); await fwait(`document.getElementById("f1")`, 15000); await sleep(300);
    for (const [w, height] of [[1600, 1100], [1000, 600]]) {
      await page("Emulation.setDeviceMetricsOverride", { width: w, height, deviceScaleFactor: 1, mobile: false }); await sleep(600);
      const png = decodePng(await shot(`html-textbook-${theme}-resize-${w}x${height}.png`));
      const fr = JSON.parse(await ev(`JSON.stringify((() => { const b = document.querySelector("iframe.fv-html").getBoundingClientRect(); return { x: Math.round(b.x), y: Math.round(b.y), w: Math.round(b.width), h: Math.round(b.height) }; })())`));
      let n = 0, t = 0; for (let y = fr.y + 4; y < fr.y + fr.h - 4; y++) for (let x = fr.x + 6; x < fr.x + fr.w - 22; x += 7) { const [r, gg, b] = png.at(x, y); t++; if (r >= 250 && gg >= 250 && b >= 250) n++; }
      check(`교재 ${theme}: 창을 ${w}×${height} 로 바꿔도 틀 안 흰 바닥 없음`, n / t < 0.01, `${(n / t * 100).toFixed(1)}% ${JSON.stringify(fr)}`);
    }
  }
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await ev(`import("./js/ui/appcolor.js").then((m) => m.setTheme("dark"))`);

  // 웹판(설치형이 아님: 그려 보기 주소 없음) — 원문 편집기로 열리고 안내만 보인다. 서버 CSP 가 frame-src 'none' 이라 틀을 못 쓴다.
  await ev(`(() => { const S = window.__odyssey.S; delete S.vault.htmlUrl; return true; })()`);
  await ev(`window.__odyssey.openFile(${JSON.stringify(PLAIN)})`);
  check("웹판: 틀 없이 원문 편집기 + '그려 보기는 설치형만' 안내", await waitFor(`!document.querySelector("iframe.fv-html") && document.querySelector(".cm-content") && /설치형/.test(document.querySelector(".navbar")?.textContent || "")`));
  await installHtmlUrl();

  const eventsBeforeProbe = events.length; // 아래 7) 은 일부러 CSP 위반을 만든다 — 본체 위반 검사는 그 앞 기록만
  // ---- 7) 버린 길의 증거: blob·srcdoc 문서는 본체 CSP 를 물려받아 <style> 이 막힌다 ----
  const inherited = await ev(`(async () => {
    const html = '<!doctype html><style>h1{color:rgb(1,2,3)}</style><h1 id="h" style="margin:0">x</h1>';
    const run = (make) => new Promise((res) => { const f = document.createElement("iframe"); f.className = "probe-inherit"; make(f); f.onload = () => { try { const c = getComputedStyle(f.contentDocument.getElementById("h")).color; f.remove(); res(c); } catch (e) { f.remove(); res("읽기 막힘:" + e.name); } }; document.body.append(f); });
    return { blob: await run((f) => { f.src = URL.createObjectURL(new Blob([html], { type: "text/html" })); }), srcdoc: await run((f) => { f.srcdoc = html; }) };
  })()`);
  check("blob·srcdoc 틀은 본체 style-src 'self' 를 물려받아 <style> 이 막힌다(그래서 전용 주소 길을 골랐다)", inherited.blob !== "rgb(1, 2, 3)" && inherited.srcdoc !== "rgb(1, 2, 3)", JSON.stringify(inherited));

  // ---- 8) 본체는 CSP 위반 없이 ----
  const bad = events.slice(0, eventsBeforeProbe).filter((e) => e.method === "Runtime.exceptionThrown" && e.sessionId === session);
  check("본체 화면 오류 0", bad.length === 0, JSON.stringify(bad.map((e) => e.params.exceptionDetails.text + " " + (e.params.exceptionDetails.exception?.description || "")).slice(0, 3)));
  const csV = events.slice(0, eventsBeforeProbe).filter((e) => e.method === "Log.entryAdded" && e.sessionId === session && /Content Security Policy/i.test(e.params.entry.text) && !/example\.invalid|ergohtml|ipc/.test(e.params.entry.text + (e.params.entry.url || "")));
  check("본체 CSP 위반 기록 0(문서 안의 막힘은 제외)", csV.length === 0, JSON.stringify(csV.map((e) => e.params.entry.text.slice(0, 160)).slice(0, 3)));
} catch (e) {
  fail++; console.log("not ok - 예외: " + (e && e.stack || e));
  console.log(browserLog.slice(-800));
  if (process.env.ERGO_DEBUG) for (const e of events) if (/Log.entryAdded|loadingFailed|responseReceived|attachedToTarget/.test(e.method)) console.log("  [사건]", e.method, JSON.stringify(e.params).slice(0, 400));
} finally {
  await cleanup();
  console.log(`PASS ${pass} FAIL ${fail}`);
  process.exit(fail ? 1 : 0);
}
