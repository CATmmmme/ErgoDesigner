// 교재 판 화면 시험·캡처(교재 팩 설계서 S2, docs/교재-팩.md 2-1~2-6·4-2): 실제 패드 웹(index.html·app.js)을 앱의 CSP 그대로 http 로 내고,
// 교재 틀(iframe)은 앱 Rust 그대로(`PackStore` 설치·`Books`·`book_serve::respond`, crates/pad-plugin/examples/book_http.rs)가 내주는 `http://ergobook.localhost:<포트>/…` 에서 실제 Chrome 으로 본다.
// 본보기: ErgoNote tests/js/htmlview_screen.mjs(R0690) — 전용 주소를 --host-resolver-rules 로 잇고, 틀 안은 따로 떨어진 프로세스(사이트 격리)면 붙은 세션으로·같은 프로세스면 실행 맥락으로 들여다본다.
// 실행: BOOK_HTTP=<book_http 실행 파일> EDGE_PATH=<Chrome/Edge> BOOK_SHOTS=<캡처 폴더> [SMOKE_NO_SANDBOX=1] node crates/pad-app/tests/books_screen.mjs
//   (BOOK_HTTP 가 없으면 건너뜀. 빌드: cargo build -p ergo-pad-plugin --example book_http)
// 시험 키 팩 BOOKT(지어낸 쪽 둘)를 진짜 서명 확인으로 설치하고 판을 연다. 점검: 어둡게·밝게 × 창 높이 800·1200(열어 둔 채 크기 바꾸기·열린 채 테마 바꾸기 포함)에서 틀 안 순백 화소 1% 미만·틀 아래 빈틈 8px 이하,
// 격리(틀 안에 Tauri 전역·IPC 통로 없음·부모·저장소·바깥 요청 막힘)·메시지 경계·시작 신호 5초 감시·열다 멈춤 되풀이 끊기·스크립트 스위치·BOOK 팩 없을 때 안내·단축키·Esc.
// 자료 격리: 크롬 프로필·HOME·XDG_*·교재 진도 폴더는 모두 새 임시 폴더라 진짜 패드 자료(app.odyssey.pad)를 열지 않는다. 시험 교재는 지어낸 것뿐이다.
import { spawn } from "node:child_process";
import http from "node:http";
import net from "node:net";
import dgram from "node:dgram";
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync, existsSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname, extname } from "node:path";
import { fileURLToPath } from "node:url";
import zlib from "node:zlib";
import { screenPack } from "./books_screen_fixtures.mjs";
import { startBridge } from "./common/wb_real.mjs";

const HERE = dirname(fileURLToPath(import.meta.url));
const WEB = join(HERE, "..", "web");
const PACKS = join(HERE, "..", "..", "pad-sel", "tests", "fixtures", "packs");
const BOOK_HTTP = process.env.BOOK_HTTP;
// 인용 끝에서 끝(S4)은 실제 문서 엔진이 필요하다: WB_BRIDGE(= cargo build -p pad-app --example wb_bridge 의 실행 파일)가 있으면 book_* 말고 모든 명령을 그 다리(실제 Rust)로 넘긴다. 없으면 인용 구간은 건너뛴다.
const WB_BRIDGE = process.env.WB_BRIDGE && existsSync(process.env.WB_BRIDGE) ? process.env.WB_BRIDGE : null;
// CITE_REAL_DIR: 실제 교재 출력(hertz.html·hertz.cite.json)을 복사해 둔 폴더 — 있으면 같은 인용 흐름을 그 장으로도 돌려 캡처한다(복사본은 커밋하지 않는다).
const CITE_REAL_DIR = process.env.CITE_REAL_DIR && existsSync(join(process.env.CITE_REAL_DIR, "hertz.html")) ? process.env.CITE_REAL_DIR : null;
const EDGE = process.env.EDGE_PATH;
const OUT = process.env.BOOK_SHOTS ?? join(tmpdir(), `pad-books-shots-${process.pid}`);
if (!BOOK_HTTP || !existsSync(BOOK_HTTP) || !EDGE || !existsSync(EDGE)) {
  console.log(`건너뜀: book_http(${BOOK_HTTP ?? "BOOK_HTTP 없음"}) 또는 Chrome/Edge(${EDGE ?? "EDGE_PATH 없음"})를 찾지 못함`);
  process.exit(0);
}
mkdirSync(OUT, { recursive: true });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0;
let fail = 0;
const t0 = Date.now();
const summary = { shots: [], notes: [] };
function check(name, ok, detail = "") {
  if (ok) { pass++; console.log(`ok - ${name} [${((Date.now() - t0) / 1000).toFixed(1)}s]`); } else { fail++; console.log(`not ok - ${name}${detail ? ` — ${detail}` : ""}`); }
}

// ---- 임시 자료(진짜 자료 폴더와 따로) ----
const tmp = mkdtempSync(join(tmpdir(), "ergo-books-screen-"));
const home = join(tmp, "home");
const profile = join(tmp, "profile");
for (const d of [home, join(home, ".config"), join(home, ".cache"), join(home, ".local", "share"), join(home, ".local", "state")]) mkdirSync(d, { recursive: true });
const isolatedEnv = { ...process.env, HOME: home, XDG_CONFIG_HOME: join(home, ".config"), XDG_CACHE_HOME: join(home, ".cache"), XDG_DATA_HOME: join(home, ".local", "share"), XDG_STATE_HOME: join(home, ".local", "state") };
const freePort = () => new Promise((res) => { const s = net.createServer(); s.listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => res(p)); }); });

// ---- 앱 화면 정적 서버: 응답 머리에 tauri.conf.json 의 CSP 그대로(틀 주소 한 항목에만 시험 포트를 붙인다 — CSP 출처 식은 포트 없는 주소를 기본 포트로만 읽는다) ----
const webPort = await freePort();
const webOrigin = `http://127.0.0.1:${webPort}`;
const conf = JSON.parse(readFileSync(join(HERE, "..", "..", "pad-desktop", "tauri.conf.json"), "utf8"));
const CSP_REAL = conf.app.security.csp;
let bookTarget = null; // /invoke 를 넘길 book_http 포트
let bridge = null; // 실제 문서 엔진 다리(WB_BRIDGE)
const hits = [];
const MIME = { ".html": "text/html; charset=utf-8", ".js": "text/javascript", ".mjs": "text/javascript", ".css": "text/css", ".json": "application/json", ".woff2": "font/woff2", ".svg": "image/svg+xml", ".png": "image/png", ".webp": "image/webp", ".wasm": "application/wasm" };
let CSP_TEST = CSP_REAL;
const webSrv = http.createServer(async (req, res) => {
  hits.push(req.url);
  const u = new URL(req.url, "http://x");
  if (req.method === "POST" && u.pathname === "/invoke") {
    let body = "";
    for await (const c of req) body += c;
    try {
      const parsed = JSON.parse(body);
      if (bridge && !String(parsed.cmd).startsWith("book_")) {
        let reply;
        try { reply = { ok: await bridge.call(parsed.cmd, parsed.args ?? {}) }; } catch (e) { reply = { err: String(e.message ?? e) }; }
        return void res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify(reply));
      }
      const r = await fetch(`http://127.0.0.1:${bookTarget}/invoke`, { method: "POST", body });
      res.writeHead(200, { "content-type": "application/json" }).end(await r.text());
    } catch (e) { res.writeHead(200, { "content-type": "application/json" }).end(JSON.stringify({ err: String(e) })); }
    return;
  }
  const p = decodeURIComponent(u.pathname);
  const file = join(WEB, p === "/" ? "index.html" : p);
  if (p === "/favicon.ico") return void res.writeHead(204).end();
  if (!file.startsWith(WEB) || !existsSync(file) || !statSync(file).isFile()) return void res.writeHead(404).end("없음");
  res.writeHead(200, { "Content-Type": MIME[extname(file)] ?? "application/octet-stream", "Content-Security-Policy": CSP_TEST, "Cache-Control": "no-store" }).end(readFileSync(file));
});
webSrv.on("upgrade", (req, sock) => { hits.push(`UPGRADE ${req.url}`); sock.destroy(); });
await new Promise((r) => webSrv.listen(webPort, "127.0.0.1", r));

// ---- 교재 서버 둘: A = 진짜 시험 키 팩 BOOKT + 가짜 화면 시험 교재, B = 팩 없음(안내 화면) ----
function startBook(name, args) {
  return new Promise((resolve, reject) => {
    const p = spawn(BOOK_HTTP, ["--packs", PACKS, "--key", join(PACKS, "test.pub"), "--work", join(tmp, name), ...args], { stdio: ["ignore", "pipe", "inherit"], env: isolatedEnv });
    p.stdout.once("data", (d) => { const m = /listening (\d+)/.exec(String(d)); m ? resolve({ proc: p, port: Number(m[1]) }) : reject(new Error(`book_http 시작 글 이상: ${d}`)); });
    p.once("exit", () => reject(new Error("book_http 가 바로 끝났어요")));
    setTimeout(() => reject(new Error("book_http 시작 시간 초과")), 20000);
  });
}
// STUN 탐침: 틀 안 스크립트가 RTCPeerConnection 으로 이 UDP 소켓에 패킷을 보내면 바깥으로 UDP 가 샌다는 뜻(앱 창의 WebView2 인자 --force-webrtc-ip-handling-policy 가 막는다)
const stunPackets = [];
const stunSock = dgram.createSocket("udp4");
stunSock.on("message", (m) => stunPackets.push(m.length));
await new Promise((r) => stunSock.bind(0, "127.0.0.1", r));
const stunPort = stunSock.address().port;
const extraRoot = join(tmp, "extra");
const realFiles = CITE_REAL_DIR ? { html: readFileSync(join(CITE_REAL_DIR, "hertz.html"), "utf8"), cite: readFileSync(join(CITE_REAL_DIR, "hertz.cite.json"), "utf8") } : null;
if (WB_BRIDGE) { const data = join(tmp, "bridge-data"); mkdirSync(data, { recursive: true }); bridge = await startBridge(WB_BRIDGE, data); }
for (const [rel, text] of Object.entries(screenPack(webOrigin, stunPort, realFiles))) { mkdirSync(dirname(join(extraRoot, rel)), { recursive: true }); writeFileSync(join(extraRoot, rel), text); }
const A = await startBook("a", ["--install", "BOOKT-s1.odpack", "--extra", extraRoot, "--extra-name", "SCREEN"]);
const B = await startBook("b", []);
bookTarget = A.port;
CSP_TEST = CSP_REAL.replace("http://ergobook.localhost", `http://ergobook.localhost:${A.port}`);
check("시험 CSP 는 진짜 CSP 에서 틀 주소 항목의 포트만 다르다", CSP_REAL.includes("frame-src 'self' ergobook: http://ergobook.localhost;") && CSP_TEST.replace(`:${A.port}`, "") === CSP_REAL);

// ---- Chrome ----
const noSandbox = process.env.SMOKE_NO_SANDBOX ? ["--no-sandbox"] : [];
// 앱 창(tauri.conf.json)이 WebView2 에 주는 추가 인자를 그대로 Chrome 에 준다 — WebRTC 비프록시 UDP 차단이 실제로 듣는지 본다.
const appArgs = String(conf.app.windows[0].additionalBrowserArgs ?? "").split(/\s+/).filter(Boolean);
check("앱 창 인자에 WebRTC 비프록시 UDP 차단이 있다", appArgs.includes("--webrtc-ip-handling-policy=disable_non_proxied_udp") && appArgs.includes("--force-webrtc-ip-handling-policy=disable_non_proxied_udp"), JSON.stringify(appArgs));
const proc = spawn(EDGE, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--password-store=basic", "--no-default-browser-check", "--disable-extensions", "--disable-sync", "--disable-gpu",
  "--disable-features=Translate", "--disable-background-networking", "--disable-component-update", "--hide-scrollbars", ...noSandbox, ...appArgs,
  `--host-resolver-rules=MAP ergobook.localhost 127.0.0.1`, "about:blank"], { stdio: ["ignore", "ignore", "pipe"], env: isolatedEnv });
let browserLog = "";
proc.stderr.on("data", (b) => { browserLog = (browserLog + b.toString()).slice(-4000); });

let ws = null;
let seq = 0;
let session = null;
const pending = new Map();
const events = [];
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
  if (r.exceptionDetails) throw new Error(`evaluate: ${r.exceptionDetails.exception?.description || r.exceptionDetails.text}`);
  return r.result.value;
}
async function waitFor(expr, ms = 10000, f = ev) {
  const s = Date.now();
  while (Date.now() - s < ms) { try { if (await f(`(async () => !!(await (${expr})))()`)) return true; } catch { /* 아직 */ } await sleep(100); }
  return false;
}

// 캡처 PNG(8비트 RGB·RGBA, 끼움 없음) → 화소. 출처: ErgoNote htmlview_screen.mjs decodePng(R0690) 복사.
function decodePng(buf) {
  let off = 8; let w = 0; let h = 0; let bpp = 4; const idat = [];
  while (off < buf.length) {
    const len = buf.readUInt32BE(off); const type = buf.toString("latin1", off + 4, off + 8); const d = buf.subarray(off + 8, off + 8 + len);
    if (type === "IHDR") { w = d.readUInt32BE(0); h = d.readUInt32BE(4); bpp = d[9] === 6 ? 4 : 3; } else if (type === "IDAT") idat.push(d);
    off += 12 + len;
  }
  const raw = zlib.inflateSync(Buffer.concat(idat)); const stride = w * bpp; const px = Buffer.alloc(h * stride);
  for (let y = 0; y < h; y++) {
    const f = raw[y * (stride + 1)]; const row = raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1));
    for (let i = 0; i < stride; i++) {
      const a = i >= bpp ? px[y * stride + i - bpp] : 0; const b = y ? px[(y - 1) * stride + i] : 0; const c = i >= bpp && y ? px[(y - 1) * stride + i - bpp] : 0;
      const pr = f === 0 ? 0 : f === 1 ? a : f === 2 ? b : f === 3 ? (a + b) >> 1 : (() => { const p = a + b - c; const pa = Math.abs(p - a); const pb = Math.abs(p - b); const pc = Math.abs(p - c); return pa <= pb && pa <= pc ? a : pb <= pc ? b : c; })();
      px[y * stride + i] = (row[i] + pr) & 255;
    }
  }
  return { w, h, at: (x, y) => [px[y * stride + x * bpp], px[y * stride + x * bpp + 1], px[y * stride + x * bpp + 2]] };
}

// ---- 틀 안 들여다보기(따로 떨어진 프로세스면 붙은 세션, 아니면 실행 맥락) ----
const ctxByFrame = new Map();
const frameSessions = new Map();
async function frameEval(expr) {
  const body = { expression: expr, awaitPromise: true, returnByValue: true };
  let r;
  const fs = [...frameSessions.values()].filter((x) => x.url.includes("ergobook.localhost")).at(-1)?.id;
  if (fs) r = await send("Runtime.evaluate", body, fs);
  else {
    const tree = await page("Page.getFrameTree");
    const child = tree.frameTree.childFrames?.[0]?.frame;
    const cid = child && ctxByFrame.get(child.id);
    if (!cid) throw new Error("iframe 없음");
    r = await page("Runtime.evaluate", { ...body, contextId: cid });
  }
  if (r.exceptionDetails) throw new Error(`틀 evaluate: ${r.exceptionDetails.exception?.description || r.exceptionDetails.text}`);
  return r.result.value;
}
// 막 붙은 틀 세션의 첫 evaluate 가 가끔 응답이 늦어 3초 안에 안 오면 버리고 다시 묻는다(전체 시한은 ms)
const fwait = (expr, ms = 10000) => waitFor(expr, ms, (e) => Promise.race([frameEval(e), sleep(3000).then(() => { throw new Error("틀 응답 없음"); })]));

const MOCK = `(() => {
  window.__REAL = false; // 인용 구간만 true — 그 뒤 명령은 실제 문서 엔진 다리로 간다
  const calls = (window.__calls = []);
  window.__csp = [];
  document.addEventListener('securitypolicyviolation', (e) => window.__csp.push(e.violatedDirective + ' ' + e.blockedURI));
  // 부모(앱 화면)에는 Tauri 통로 흉내를 일부러 다 둔다 — 틀 안에서 이것들이 안 보이는지가 격리 시험이다.
  window.__TAURI_INTERNALS__ = { invoke: () => {} };
  window.ipc = { postMessage: () => {} };
  const bridge = async (cmd, args) => {
    const r = await (await fetch('/invoke', { method: 'POST', body: JSON.stringify({ cmd, args: args ?? {} }) })).json();
    if ('err' in r) throw r.err;
    return r.ok;
  };
  window.__TAURI__ = {
    core: { invoke: async (rawCmd, args) => {
      const cmd = rawCmd.startsWith('plugin:pad|') ? rawCmd.slice(11) : rawCmd;
      calls.push({ cmd, args: args === undefined ? args : JSON.parse(JSON.stringify(args)) });
      if (cmd.startsWith('book_')) return bridge(cmd, args);
      if (cmd === 'doc_take_pending') return [];
      if (cmd === 'app_colors' || cmd === 'app_color_set' || cmd === 'app_theme_set' || cmd === 'doc_print_ready' || cmd.startsWith('dialog_')) return null;
      if (window.__REAL) return bridge(cmd, args); // 실제 문서 엔진(WB_BRIDGE) — 인용 끝에서 끝
      if (cmd === 'pack_list' || cmd === 'selector_tools') return [];
      if (cmd === 'perf_enabled') return false;
      return null;
    } },
    event: { listen: async () => () => {} },
    window: { getCurrentWindow: () => ({ setTitle: async () => {}, destroy: async () => {}, hide: async () => {}, show: async () => {}, onCloseRequested: async () => () => {}, close: async () => {}, minimize: async () => {},
      isMaximized: async () => false, toggleMaximize: async () => {}, onResized: async () => () => {} }) },
  };
})();`;

const keyPress = async (key, code, vk, modifiers = 0) => {
  await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers });
  await page("Input.dispatchKeyEvent", { type: "keyUp", key, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers });
};
const MOD_CTRL_ALT = 2 | 1;
const setSize = (h) => page("Emulation.setDeviceMetricsOverride", { width: 1440, height: h, deviceScaleFactor: 1, mobile: false });
const setTheme = (t) => ev(t === "light" ? `document.documentElement.setAttribute("data-theme","light"); 1` : `document.documentElement.removeAttribute("data-theme"); 1`);
const stats = () => ev(`window.padBooks.current()?.stats() ?? null`);
const panelOpen = () => ev(`!!document.querySelector(".wb-ebook")`);
const closePanel = async () => { await ev(`window.padBooks.current()?.panel.close("close"); 1`); await waitFor(`!document.querySelector(".wb-ebook")`, 5000); await sleep(150); };
const openByMenu = async () => {
  await ev(`document.getElementById("add-open").click(); 1`); await sleep(150);
  await ev(`document.getElementById("books-open").click(); 1`);
  return waitFor(`document.querySelector(".wb-ebook")`, 8000);
};
const chooseChapter = async (key) => {
  await waitFor(`document.querySelector('[data-fk="chapter:${key}"]')`, 8000);
  const ok = await ev(`(() => { const b = document.querySelector('[data-fk="chapter:${key}"]'); if (!b) return false; b.click(); return true; })()`);
  if (!ok) { console.log(`  (장 단추 없음: ${key} · 있는 것 ${await ev(`[...document.querySelectorAll("[data-fk]")].map((b) => b.dataset.fk).join(" ")`)})`); return false; }
  const got = await waitFor(`window.padBooks.current()?.stats().key === ${JSON.stringify(key)}`, 8000);
  if (!got) console.log(`  (장 안 열림: ${JSON.stringify(await stats())})`);
  return got;
};
const readyWait = (ms = 12000) => waitFor(`window.padBooks.current()?.stats().ready === true`, ms);
async function geometry() {
  return ev(`(() => { const f = document.querySelector(".eb-frame"), s = document.querySelector(".eb-stage"); if (!f || !s) return null; const r = f.getBoundingClientRect(), q = s.getBoundingClientRect(); return { x: r.x, y: r.y, w: r.width, h: r.height, gap: Math.round((q.bottom - r.bottom) * 100) / 100, stage: q.height, vh: innerHeight }; })()`);
}
/** 캡처하고 틀 안 순백 화소(r·g·b 모두 250 이상) 비율과 틀 아래 빈틈을 잰다 */
async function shotAndMeasure(name) {
  await sleep(700);
  const g = await geometry();
  const r = await page("Page.captureScreenshot", { format: "png" });
  const buf = Buffer.from(r.data, "base64");
  writeFileSync(join(OUT, name), buf);
  const png = decodePng(buf);
  let white = 0; let total = 0;
  for (let y = Math.max(0, Math.floor(g.y)); y < Math.min(png.h, Math.floor(g.y + g.h)); y++) {
    for (let x = Math.max(0, Math.floor(g.x)); x < Math.min(png.w, Math.floor(g.x + g.w)); x++) { const [R, G, Bl] = png.at(x, y); total++; if (R >= 250 && G >= 250 && Bl >= 250) white++; }
  }
  const pct = total ? (100 * white) / total : 100;
  summary.shots.push({ name, frame: { w: g.w, h: g.h }, gapPx: g.gap, whitePct: Math.round(pct * 1000) / 1000 });
  console.log(`캡처: ${join(OUT, name)} (틀 ${g.w}x${g.h}, 순백 ${pct.toFixed(3)}%, 아래 빈틈 ${g.gap}px)`);
  return { pct, gap: g.gap, g };
}

/** 인자 없는 Chrome 을 따로 띄워 STUN 탐침을 돌리고, 소켓이 받은 패킷 수를 돌려준다 */
async function stunControl() {
  const dir = mkdtempSync(join(tmp, "ctl-"));
  const before = stunPackets.length;
  const p = spawn(EDGE, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${dir}`, "--no-first-run", "--disable-gpu", "--disable-extensions", ...noSandbox, "about:blank"], { stdio: "ignore", env: isolatedEnv });
  try {
    let cport = null;
    for (let i = 0; i < 150 && !cport; i++) { if (existsSync(join(dir, "DevToolsActivePort"))) cport = Number(readFileSync(join(dir, "DevToolsActivePort"), "utf8").split(/\r?\n/)[0]) || null; if (!cport) await sleep(100); }
    const list = await (await fetch(`http://127.0.0.1:${cport}/json/list`)).json();
    const w = new WebSocket(list.find((t) => t.type === "page").webSocketDebuggerUrl);
    await new Promise((r) => { w.onopen = r; });
    const expr = `(async () => { const pc = new RTCPeerConnection({ iceServers: [{ urls: "stun:127.0.0.1:${stunPort}" }] }); pc.createDataChannel("x"); await pc.setLocalDescription(await pc.createOffer()); await new Promise((r) => setTimeout(r, 2500)); return 1; })()`;
    await new Promise((resolve) => { w.onmessage = (m) => { if (JSON.parse(m.data).id === 1) resolve(); }; w.send(JSON.stringify({ id: 1, method: "Runtime.evaluate", params: { expression: expr, awaitPromise: true, returnByValue: true } })); });
    w.close();
  } finally { p.kill(); }
  return stunPackets.length - before;
}

async function cleanup() {
  try { if (ws && ws.readyState === 1) { send("Browser.close").catch(() => {}); await sleep(500); } } catch { /* 닫기 실패는 아래에서 */ }
  try { if (proc.exitCode === null) proc.kill(); } catch { /* 이미 닫힘 */ }
  for (const s of [A, B]) try { s.proc.kill(); } catch { /* 이미 닫힘 */ }
  webSrv.close();
  stunSock.close();
  for (let i = 0; i < 20 && proc.exitCode === null; i++) await sleep(100);
}

try {
  const portFile = join(profile, "DevToolsActivePort");
  let port = null;
  for (let i = 0; i < 150 && !port; i++) { if (existsSync(portFile)) port = Number(readFileSync(portFile, "utf8").split(/\r?\n/)[0]) || null; if (!port) await sleep(100); }
  if (!port) throw new Error(`디버그 포트를 찾지 못했어요: ${browserLog}`);
  const ver = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
  ws = new WebSocket(ver.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("CDP 연결 실패")); });
  ws.onmessage = (m) => {
    const msg = JSON.parse(m.data);
    if (msg.id && pending.has(msg.id)) { const p = pending.get(msg.id); pending.delete(msg.id); if (msg.error) p.reject(new Error(msg.error.message)); else p.resolve(msg.result); } else if (msg.method) {
      events.push(msg);
      if (msg.method === "Runtime.executionContextCreated" && msg.params.context.auxData?.isDefault && msg.params.context.auxData.frameId) ctxByFrame.set(msg.params.context.auxData.frameId, msg.params.context.id);
      if (msg.method === "Runtime.executionContextDestroyed") for (const [f, c] of ctxByFrame) if (c === msg.params.executionContextId) ctxByFrame.delete(f);
      if (msg.method === "Runtime.executionContextsCleared" && msg.sessionId === session) ctxByFrame.clear();
      if (msg.method === "Target.attachedToTarget" && msg.params.targetInfo.type === "iframe") frameSessions.set(msg.params.targetInfo.targetId, { id: msg.params.sessionId, url: msg.params.targetInfo.url });
      if (msg.method === "Target.targetInfoChanged" && frameSessions.has(msg.params.targetInfo.targetId)) frameSessions.get(msg.params.targetInfo.targetId).url = msg.params.targetInfo.url;
      if (msg.method === "Target.detachedFromTarget") for (const [f, x] of frameSessions) if (x.id === msg.params.sessionId) frameSessions.delete(f);
    }
  };
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  ({ sessionId: session } = await send("Target.attachToTarget", { targetId, flatten: true }));
  await page("Runtime.enable"); await page("Log.enable"); await page("Page.enable");
  await page("Target.setAutoAttach", { autoAttach: true, waitForDebuggerOnStart: false, flatten: true });
  await page("Page.addScriptToEvaluateOnNewDocument", { source: MOCK });
  await setSize(800);
  await page("Page.navigate", { url: `${webOrigin}/` });

  // ---- 0) 앱이 뜨고 ＋ 메뉴에 '교재 열기…' 줄이 있다 ----
  check("앱 화면이 뜬다(app.js·교재 판 모듈)", await waitFor(`document.getElementById("add-open") && window.padBooks && window.padBookState`, 20000));
  await sleep(400);
  const item = await ev(`(() => { const b = document.getElementById("books-open"); return b && { text: b.textContent.trim(), keys: b.getAttribute("aria-keyshortcuts"), role: b.getAttribute("role"), after: b.previousElementSibling?.id }; })()`);
  check("＋ 메뉴에 '교재 열기…'(Control+Alt+J) 한 줄이 설계북 열기 바로 뒤에 있다", item && item.text === "교재 열기…" && item.keys === "Control+Alt+J" && item.role === "menuitem" && item.after === "book-open", JSON.stringify(item));

  // ---- H1) 글 영역에 초점이 있을 때: 글 스타일 키(Ctrl+Alt+K)는 글 영역이 쓰고, 교재 판 키(Ctrl+Alt+J)만 판을 연다 ----
  await ev(`(() => { const f = window.padText.field(window.padText.canon(null)); f.id = "tf"; document.body.append(f); f.focus(); return 1; })()`);
  await keyPress("k", "KeyK", 75, MOD_CTRL_ALT);
  check("글 영역 초점에서 Ctrl+Alt+K 는 글 스타일 고르기가 뜨고 교재 판은 안 열린다", await waitFor(`document.body.textContent.includes("글 스타일")`, 3000) && !(await panelOpen()), `판 ${await panelOpen()}`);
  await ev(`[...document.querySelectorAll("button")].filter((b) => b.textContent === "닫기").at(-1)?.click(); document.getElementById("tf").focus(); 1`);
  await waitFor(`!document.body.textContent.includes("글 스타일")`, 3000);
  await keyPress("j", "KeyJ", 74, MOD_CTRL_ALT);
  check("같은 초점에서 Ctrl+Alt+J 는 교재 판을 연다", await waitFor(`document.querySelector(".wb-ebook")`, 5000));
  check("단축키로 연 판을 Esc 로 닫으면 초점이 열기 전 글 영역으로 돌아온다", await (async () => { await keyPress("Escape", "Escape", 27); await waitFor(`!document.querySelector(".wb-ebook")`, 4000); return waitFor(`document.activeElement?.id === "tf"`, 2000); })(), await ev(`document.activeElement?.tagName + "#" + document.activeElement?.id`));
  await ev(`document.getElementById("tf").remove(); 1`);

  // (H2 '같은 출처 틀(nodeflow)이 frame-src 에 막히지 않는다' 는 5단계에서 노드 편집기와 함께 뺐다 — 첫 쪽 틀을 쓰는 곳이 없다.)

  // ---- 1) 메뉴로 열기: 목차에 진짜 팩(BOOKT)의 두 장 + 화면 시험 교재 ----
  check("메뉴로 교재 판이 열린다", await openByMenu());
  check("목차에 시험 책 두 장과 화면 시험 교재 여덟(인용 장 둘 포함, 실제 복사본이 있으면 하나 더)이 있다", await waitFor(`document.querySelectorAll(".eb-toc .wb-entry").length === ${CITE_REAL_DIR ? 11 : 10}`, 8000), String(await ev(`document.querySelector(".eb-toc")?.textContent ?? ""`)));
  const first = await stats();
  check("처음 여는 판은 첫 장(hertz)을 연다", first?.key === "BOOKT/physbook/hertz", JSON.stringify(first));
  check("틀이 시작 신호(ready)를 보낸다", await readyWait());
  check("열린 장 목차 칸에 '지난번 열다 멈춤' 이 뜨지 않는다(방금 연 장은 멈춘 게 아님)", !(await ev(`document.querySelector(".eb-toc .wb-entry.on")?.textContent ?? ""`)).includes("열다 멈춤"));
  const attrs = await ev(`(() => { const f = document.querySelector(".eb-frame"); return { sandbox: f.getAttribute("sandbox"), src: f.getAttribute("src"), ref: f.getAttribute("referrerpolicy"), scheme: f.style.colorScheme }; })()`);
  check("기본 sandbox=allow-scripts(allow-same-origin 없음)·주소는 d=1·s=1·테마 값", attrs.sandbox === "allow-scripts" && attrs.src.includes(".html?d=1&t=dark&s=1") && attrs.ref === "no-referrer" && attrs.scheme === "dark", JSON.stringify(attrs));
  check("CSP 위반 기록에 frame-src 가 없다(틀 주소 한 항목으로 통과)", !(await ev(`window.__csp`)).some((x) => /frame-src/.test(x)), JSON.stringify(await ev(`window.__csp`)));
  check("Esc 로 닫힌다", await (async () => { await keyPress("Escape", "Escape", 27); return waitFor(`!document.querySelector(".wb-ebook")`, 4000); })());
  check("Ctrl+Alt+J 로 다시 열린다(마지막 연 장으로)", await (async () => { await keyPress("j", "KeyJ", 74, MOD_CTRL_ALT); return waitFor(`window.padBooks.current()?.stats().key === "BOOKT/physbook/hertz"`, 8000); })());
  await readyWait();

  // ---- 2) 캡처: 두 장 × 어둡게·밝게 × 창 높이 800·1200(열어 둔 채 크기 바꾸기 포함) ----
  const WHITE_LIMIT = 1;
  const GAP_LIMIT = 8;
  for (const theme of ["dark", "light"]) {
    for (const ch of ["hertz", "beam"]) {
      await closePanel();
      await setSize(800); await setTheme(theme); await sleep(200);
      await openByMenu();
      check(`열기 ${ch} ${theme}`, await chooseChapter(`BOOKT/physbook/${ch}`) && await readyWait());
      let m = await shotAndMeasure(`books-${ch}-${theme}-800.png`);
      check(`${ch} ${theme} 800: 틀 안 순백 화소 ${WHITE_LIMIT}% 미만·틀 아래 빈틈 ${GAP_LIMIT}px 이하`, m.pct < WHITE_LIMIT && m.gap <= GAP_LIMIT, `순백 ${m.pct.toFixed(3)}% · 빈틈 ${m.gap}px`);
      await setSize(1200); await sleep(500); // 열어 둔 채 창 크기를 키운다
      m = await shotAndMeasure(`books-${ch}-${theme}-800to1200-resized.png`);
      check(`${ch} ${theme} 800→1200 열어 둔 채: 순백 ${WHITE_LIMIT}% 미만·빈틈 ${GAP_LIMIT}px 이하`, m.pct < WHITE_LIMIT && m.gap <= GAP_LIMIT && m.g.h > 700, `순백 ${m.pct.toFixed(3)}% · 빈틈 ${m.gap}px · 틀 높이 ${m.g.h}`);
      await closePanel();
      await openByMenu(); await chooseChapter(`BOOKT/physbook/${ch}`); await readyWait();
      m = await shotAndMeasure(`books-${ch}-${theme}-1200.png`);
      check(`${ch} ${theme} 1200: 순백 ${WHITE_LIMIT}% 미만·빈틈 ${GAP_LIMIT}px 이하`, m.pct < WHITE_LIMIT && m.gap <= GAP_LIMIT, `순백 ${m.pct.toFixed(3)}% · 빈틈 ${m.gap}px`);
      await setSize(800); await sleep(400);
      m = await shotAndMeasure(`books-${ch}-${theme}-1200to800-resized.png`); // 열어 둔 채 줄이기
      check(`${ch} ${theme} 1200→800 열어 둔 채: 순백 ${WHITE_LIMIT}% 미만·빈틈 ${GAP_LIMIT}px 이하`, m.pct < WHITE_LIMIT && m.gap <= GAP_LIMIT, `순백 ${m.pct.toFixed(3)}% · 빈틈 ${m.gap}px`);
    }
  }
  const themeSeen = await frameEval(`getComputedStyle(document.documentElement).getPropertyValue("--background").trim() + "|" + document.querySelector('meta[name="color-scheme"]')?.content`);
  check("밝게로 열린 장의 테마 변수가 처리기가 끼운 값이다(밝은 바탕 #f6f7f9)", themeSeen === "#f6f7f9|light", themeSeen);

  // ---- 3) 열린 채 테마 바꾸기: 다시 열지 않고(위젯 상태 유지) 색만 바뀐다 ----
  await closePanel(); await setTheme("dark"); await setSize(800);
  await openByMenu(); await chooseChapter("BOOKT/physbook/hertz"); await readyWait();
  await frameEval(`window.__marker = 42; 1`);
  await setTheme("light");
  check("테마를 밝게로 바꾸면 틀이 theme 메시지로 따라온다(틀을 다시 열지 않는다)", await fwait(`getComputedStyle(document.documentElement).getPropertyValue("--background").trim() === "#f6f7f9" && window.__marker === 42`, 6000), String(await frameEval(`getComputedStyle(document.documentElement).getPropertyValue("--background")`)));
  let m = await shotAndMeasure("books-hertz-live-switch-to-light.png");
  check("열린 채 밝게로 바꾼 뒤 순백 1% 미만·빈틈 8px 이하", m.pct < WHITE_LIMIT && m.gap <= GAP_LIMIT, `순백 ${m.pct.toFixed(3)}% · 빈틈 ${m.gap}px`);
  await setTheme("dark");
  check("다시 어둡게로 바꾸면 따라온다", await fwait(`getComputedStyle(document.documentElement).getPropertyValue("--background").trim() === "#0c0d11" && window.__marker === 42`, 6000));

  // ---- 4) 스크립트 스위치·이전/다음 장 ----
  await ev(`document.querySelector('[data-fk="eb-script"]').click(); 1`);
  check("스크립트 끄면 sandbox 가 빈 값(스크립트 없음)으로 다시 그려진다", await waitFor(`document.querySelector(".eb-frame").getAttribute("sandbox") === "" && window.padBooks.current().stats().scripts === false && !document.querySelector(".eb-frame").getAttribute("src").includes("s=1")`, 6000));
  check("끈 선택은 세션 메모리에 남는다(sessionScripts false)", await ev(`window.padBooks.sessionScripts() === false`));
  await ev(`document.querySelector('[data-fk="eb-script"]').click(); 1`);
  check("다시 켜면 allow-scripts 로 돌아온다", await waitFor(`document.querySelector(".eb-frame").getAttribute("sandbox") === "allow-scripts" && window.padBooks.current().stats().scripts === true`, 6000) && await readyWait());
  await ev(`document.querySelector(".eb-next").click(); 1`);
  check("다음 장 단추로 둘째 장이 열린다", await waitFor(`window.padBooks.current().stats().key === "BOOKT/physbook/beam"`, 6000) && await readyWait());
  check("책 끝에서는 다음 장 단추가 꺼진다·이전 장은 켜진다", await ev(`document.querySelector(".eb-next").disabled === true && document.querySelector(".eb-prev").disabled === false`));
  const st = await ev(`invoke_state()`.replace("invoke_state()", `window.__TAURI__.core.invoke("book_state_get")`));
  check("진도 파일에 마지막 연 장과 연 장이 기록된다(열다 멈춤 표시: 떠난 장은 지워지고 지금 연 장은 정상 이탈 때까지 남는다 — ready 로는 안 지운다)", st.last === "BOOKT/physbook/beam" && st.items["BOOKT/physbook/hertz"]?.seen === true && st.items["BOOKT/physbook/hertz"]?.opening === false && st.items["BOOKT/physbook/beam"]?.opening === true, JSON.stringify(st));

  // ---- 5) 격리: 틀 안에서 Tauri 통로·부모·저장소·바깥 요청이 막힌다 ----
  await closePanel(); await setTheme("dark");
  await openByMenu();
  const hitsBefore = hits.length;
  check("격리 점검 교재가 열린다", await chooseChapter("SCREEN/screen/probe") && await fwait(`document.getElementById("probe").textContent.startsWith("{")`, 15000));
  const probe = JSON.parse(await frameEval(`document.getElementById("probe").textContent`));
  check("격리: 틀 안에 __TAURI__·__TAURI_INTERNALS__·window.ipc·webkit 통로가 없다", probe.tauri === "undefined" && probe.internals === "undefined" && probe.ipc === "undefined" && probe.webkit === "undefined", JSON.stringify(probe));
  check("격리: 출처가 불투명(null)·부모 DOM·부모의 __TAURI__·__TAURI_INTERNALS__·ipc·최상위의 __TAURI__ 에 닿지 못한다", probe.origin === "null" && probe.parentDom === "blocked" && probe.parentTauri === "blocked" && probe.parentInternals === "blocked" && probe.parentIpc === "blocked" && probe.topTauri === "blocked", JSON.stringify(probe));
  check("격리: 저장소·쿠키·팝업·최상위 이동·eval·Function 모두 막힘", probe.storage === "blocked" && probe.cookie === "blocked" && probe.popup === "null" && probe.topNav === "blocked" && probe.eval === "blocked" && probe.fnCtor === "blocked", JSON.stringify(probe));
  check("격리: 바깥 주소·앱 출처·같은 교재 주소·IPC 주소로 fetch·XHR 모두 막힘", probe.fetch.length === 5 && probe.fetch.every((x) => x.endsWith("막힘")) && probe.xhr === "막힘", JSON.stringify(probe.fetch));
  await sleep(1000);
  await ev(`new Image().src = location.origin + "/probe-control"; 1`); await sleep(300);
  check("대조: 본체의 같은 출처 요청은 서버 기록에 잡힌다(기록 장치가 눈먼 게 아님)", hits.includes("/probe-control"));
  check("격리: 앱 출처로 fetch·이미지·sendBeacon·WebSocket·css·틀 시도가 하나도 닿지 않았다(서버 기록 0)", !hits.slice(hitsBefore).some((u) => /probe-(fetch|img|beacon|css|frame|ws)|UPGRADE/.test(u)), JSON.stringify(hits.filter((u) => /probe-|UPGRADE/.test(u))));
  const unexpected = (await ev(`window.__csp`)).filter((x) => !/example\.invalid|127\.0\.0\.1|ipc/.test(x));
  check("격리: 부모 화면 쪽 CSP 위반이 없다", unexpected.length === 0, JSON.stringify(unexpected));
  check("격리: 틀 안 RTCPeerConnection+STUN 으로 로컬 UDP 소켓에 패킷이 하나도 안 닿는다(앱 창 인자 적용)", probe.rtc === "시도" && stunPackets.length === 0, `rtc=${probe.rtc} 받은 패킷 ${stunPackets.length}`);
  // 대조: 같은 탐침을 인자 없는 Chrome 에서 돌리면 패킷이 닿는다(소켓·탐침이 눈먼 게 아님)
  const control = await stunControl();
  check("대조: 인자 없는 Chrome 은 같은 STUN 탐침 패킷이 소켓에 닿는다", control > 0, `받은 패킷 ${control}`);
  const sbox = await ev(`document.querySelector(".eb-frame").getAttribute("sandbox")`);
  check("틀 속성에 allow-same-origin·allow-top-navigation·allow-popups·allow-forms 가 없다", sbox === "allow-scripts", sbox);

  // ---- 6) 메시지 경계: 틀 밖에서 온 것·상한 넘는 것·모양 틀린 것은 버려진다 ----
  const before = await stats();
  await ev(`window.postMessage(JSON.stringify({ ns: "ergo-book/1", t: "pos", step: "hijack" }), "*"); 1`);
  await ev(`(() => { const f = document.createElement("iframe"); f.setAttribute("sandbox", "allow-scripts"); f.srcdoc = '<script>parent.postMessage(JSON.stringify({ns:"ergo-book/1",t:"pos",step:"other"}),"*")<\\/script>'; f.id = "forger"; document.body.append(f); return 1; })()`);
  await sleep(700);
  const after = await stats();
  check("부모 자신·다른 틀에서 온 pos 는 받지 않는다(e.source 검사)", before.step === after.step && after.step !== "hijack" && after.step !== "other", JSON.stringify({ before: before.step, after: after.step }));
  check("글이 아니거나 틀린 규약의 메시지를 보내도 판은 멀쩡하다", await panelOpen());
  await ev(`document.getElementById("forger")?.remove(); 1`);
  check("쏟아 붓는 교재: 초당 20개 상한·96 KiB 상한·모양 검사로 대부분 버려지고 판 위에 한 줄이 뜬다", await (async () => {
    await closePanel(); await openByMenu();
    if (!(await chooseChapter("SCREEN/screen/flood"))) return false;
    if (!(await fwait(`document.getElementById("log").textContent.startsWith("sent")`, 8000))) { console.log(`  (flood 로그 없음: 틀 세션 ${JSON.stringify([...frameSessions.values()])}, log=${await frameEval(`document.getElementById("log")?.textContent`).catch((e) => String(e).slice(0, 80))})`); return false; }
    await sleep(600);
    const s = await stats();
    const notice = await ev(`document.querySelector(".eb-notice")?.textContent ?? ""`);
    summary.notes.push({ flood: s, notice });
    return s.flooded === true && s.dropped >= 250 && /^s[0-6]$/.test(s.step ?? "s0") && notice.includes("너무 많이");
  })(), JSON.stringify(await stats()));
  check("쏟아 붓는 중에도 판은 열려 있고 틀 안에는 패드 통로가 없다", await panelOpen());

  // ---- 7) 시작 신호 5초 감시·열다 멈춤 되풀이 끊기 ----
  await closePanel();
  await openByMenu();
  check("조용한 교재를 연다", await chooseChapter("SCREEN/screen/silent"));
  check("5초 안에 ready 가 없으면 '응답이 없어요 — [스크립트 끄고 보기] [다시 열기]' 가 뜬다", await waitFor(`document.querySelector(".eb-notice")?.textContent.includes("응답이 없어요")`, 9000));
  const btns = await ev(`[...document.querySelectorAll(".eb-notice button")].map((b) => b.textContent)`);
  check("안내에 두 단추가 있다", JSON.stringify(btns) === JSON.stringify(["스크립트 끄고 보기", "다시 열기"]), JSON.stringify(btns));
  const stOpening = await ev(`window.__TAURI__.core.invoke("book_state_get")`);
  check("응답이 없는 동안 상태 파일에 열다 멈춤 표시(opening)가 남아 있다", stOpening.items["SCREEN/screen/silent"]?.opening === true, JSON.stringify(stOpening.items["SCREEN/screen/silent"]));
  await shotAndMeasure("books-silent-watchdog-dark-800.png");
  await closePanel(); // 사용자가 고르지 않고 닫음 = 멈춘 채 떠남 → 표시는 남는다
  const stLeft = await ev(`window.__TAURI__.core.invoke("book_state_get")`);
  check("멈춘 채 판을 닫으면 표시가 남는다(앱을 다시 켜도 알 수 있게)", stLeft.items["SCREEN/screen/silent"]?.opening === true);
  await ev(`window.padBooks.resetSession(); 1`); // 앱을 다시 켠 것과 같다(세션 메모리 비움)
  await openByMenu();
  check("다시 열면 마지막 장(조용한 교재)이 '지난번 열다 멈춤'으로 표시되고 스크립트를 끈 채 열린다", await waitFor(`window.padBooks.current()?.stats().key === "SCREEN/screen/silent" && document.querySelector(".eb-frame")?.getAttribute("sandbox") === ""`, 8000)
    && await ev(`document.querySelector(".eb-notice")?.textContent.includes("지난번에 이 장을 열다 멈춰서")`));
  const stAfter = await ev(`window.__TAURI__.core.invoke("book_state_get")`);
  check("그 한 번으로 표시가 지워져 되풀이가 끊긴다", stAfter.items["SCREEN/screen/silent"]?.opening === false);
  await shotAndMeasure("books-silent-stalled-notice-dark-800.png");
  await ev(`[...document.querySelectorAll(".eb-notice button")].find((b) => b.textContent === "스크립트 켜서 열기")?.click(); 1`);
  check("[스크립트 켜서 열기] 는 스크립트를 켜고 다시 연다", await waitFor(`document.querySelector(".eb-frame")?.getAttribute("sandbox") === "allow-scripts"`, 6000));
  await closePanel();

  // ---- L5) 장을 고른 뒤 초점은 같은 장 단추에 남는다 ----
  await closePanel();
  await openByMenu();
  check("장 단추를 눌러 열면 목차를 다시 그려도 초점이 같은 장 단추에 남는다", await (async () => {
    await waitFor(`document.querySelector('[data-fk="chapter:SCREEN/screen/esc"]')`, 8000);
    await ev(`(() => { const b = document.querySelector('[data-fk="chapter:SCREEN/screen/esc"]'); b.focus(); b.click(); return 1; })()`);
    if (!(await readyWait())) return false;
    await sleep(300);
    return (await ev(`document.activeElement?.dataset?.fk ?? ""`)) === "chapter:SCREEN/screen/esc";
  })(), await ev(`document.activeElement?.tagName + " " + (document.activeElement?.dataset?.fk ?? "")`));

  // ---- L6) 틀 안 Esc 는 ergo-book/1 esc 메시지로 판을 닫는다 ----
  check("틀 안에서 Esc 를 누르면 판이 닫힌다(esc 메시지)", await (async () => {
    await fwait(`document.getElementById("b") !== null`, 5000);
    await frameEval(`document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); 1`);
    return waitFor(`!document.querySelector(".wb-ebook")`, 4000);
  })());

  // ---- L7) 틀이 스스로 다른 주소로 가면(load 두 번째) 메시지를 버리고 다시 연다 ----
  await openByMenu();
  check("스스로 옮겨 가는 교재를 연다", await chooseChapter("SCREEN/screen/nav"));
  check("두 번째 load 부터는 틀을 다시 열고 안내를 낸다(스스로 옮겨 감)", await waitFor(`document.querySelector(".eb-notice")?.textContent.includes("옮겨 가서")`, 9000), await ev(`document.querySelector(".eb-notice")?.textContent ?? ""`));
  check("되풀이되면 스크립트를 끄고 연다(판은 열린 채)", await waitFor(`document.querySelector(".eb-frame")?.getAttribute("sandbox") === ""`, 9000) && await panelOpen());
  await closePanel();

  // ---- L4) 5초 뒤 팩에서 장이 사라졌으면 '응답 없음' 이 아니라 그 사실을 말하고 표시를 지운다 ----
  await openByMenu();
  await waitFor(`document.querySelector('[data-fk="chapter:SCREEN/screen/esc"]')`, 8000);
  await ev(`window.__TAURI__.core.invoke("book_test_hide", { key: "SCREEN/screen/esc" })`);
  await ev(`document.querySelector('[data-fk="chapter:SCREEN/screen/esc"]').click(); 1`);
  check("장이 팩에서 사라졌으면 5초 뒤 '찾지 못했어요' 안내가 뜬다(응답 없음 아님)", await waitFor(`document.querySelector(".eb-notice")?.textContent.includes("팩에서 찾지 못했어요")`, 12000), await ev(`document.querySelector(".eb-notice")?.textContent ?? ""`));
  const st404 = await ev(`window.__TAURI__.core.invoke("book_state_get")`);
  check("그 장의 열다 멈춤 표시는 지워진다", st404.items["SCREEN/screen/esc"]?.opening !== true, JSON.stringify(st404.items["SCREEN/screen/esc"]));
  await closePanel();

  // ---- 2회차 1·2·3) 열다 멈춤 표시: ready 뒤 부모 타이머(약 3초)가 지운다 — 앱이 판을 안 닫고 끝나도 정상 교재는 다음에 멀쩡히 열린다 ----
  const openingOf = async (k) => (await ev(`window.__TAURI__.core.invoke("book_state_get")`)).items[k]?.opening;
  await openByMenu();
  check("ready 를 보낸 정상 교재: 직후에는 표시가 남고(ready 뒤 멈춘 교재 보호) 약 3초 뒤 판이 열린 채 지워진다", await (async () => {
    if (!(await chooseChapter("BOOKT/physbook/hertz")) || !(await readyWait())) return false;
    const early = await openingOf("BOOKT/physbook/hertz");
    const late = await waitFor(`window.__TAURI__.core.invoke("book_state_get").then((s) => s.items["BOOKT/physbook/hertz"]?.opening === false)`, 6000);
    return early === true && late && (await panelOpen());
  })());
  check("같은 장을 판을 닫지 않고 다시 열어도 저장 순서가 뒤바뀌지 않는다(두 번째 연 직후 표시 true, 약 3초 뒤 false)", await (async () => {
    await ev(`document.querySelector('[data-fk="chapter:BOOKT/physbook/hertz"]').click(); 1`); // 같은 장을 판을 닫지 않고 다시 연다
    await sleep(1200);
    if (!(await readyWait())) return false;
    const early = await openingOf("BOOKT/physbook/hertz");
    const late = await waitFor(`window.__TAURI__.core.invoke("book_state_get").then((s) => s.items["BOOKT/physbook/hertz"]?.opening === false)`, 6000);
    return early === true && late;
  })());
  check("ready 뒤 3초가 되기 전에 정상으로 떠나면 떠날 때 표시가 지워진다", await (async () => {
    await ev(`document.querySelector('[data-fk="chapter:BOOKT/physbook/hertz"]').click(); 1`);
    await sleep(1200);
    if (!(await readyWait())) return false;
    await closePanel();
    return (await openingOf("BOOKT/physbook/hertz")) === false;
  })());
  await openByMenu();
  check("5초 넘어 ready 가 온 느린 교재: 응답 없음 안내가 뜬 뒤 ready 가 오면 안내가 걷힌다", await (async () => {
    if (!(await chooseChapter("SCREEN/screen/slow"))) return false;
    if (!(await waitFor(`document.querySelector(".eb-notice")?.textContent.includes("응답이 없어요")`, 9000))) return false;
    return waitFor(`window.padBooks.current()?.stats().ready === true && !document.querySelector(".eb-notice")`, 6000);
  })());
  check("늦은 ready 뒤에도 약 3초 뒤 표시가 지워진다(정상으로 떠난 장이 '지난번 열다 멈춤'으로 남지 않는다)", await waitFor(`window.__TAURI__.core.invoke("book_state_get").then((s) => s.items["SCREEN/screen/slow"]?.opening === false)`, 6000));
  await closePanel();


  // ---- S4) 인용 끝에서 끝: 실제 문서 엔진(WB_BRIDGE)에 새 문서를 열고, 지어낸 장에서 [인용] → 값·그림 → cite 영역 → 활용 고침 → [교재에서 열기] ----
  if (!WB_BRIDGE) console.log("건너뜀: 인용 끝에서 끝(WB_BRIDGE 없음)");
  else {
    const shot = async (name) => { await sleep(500); const r = await page("Page.captureScreenshot", { format: "png" }); writeFileSync(join(OUT, name), Buffer.from(r.data, "base64")); console.log(`캡처: ${join(OUT, name)}`); };
    const frameStep = () => fwait(`document.body.getAttribute("data-step") !== null`).then(() => frameEval(`document.body.getAttribute("data-step")`));
    const insertOps = () => ev(`window.__calls.filter((c) => c.cmd === "doc_apply" && c.args.op.op === "insert_region").map((c) => c.args.op)`);
    await ev(`window.__REAL = true; 1`);
    await setTheme("dark"); await setSize(900);
    await ev(`document.getElementById("new").click(); 1`);
    check("S4: 실제 엔진에 새 문서가 열린다", await waitFor(`document.querySelector("#tabs")?.children.length > 0 && !!document.querySelector("#regions")`, 15000));
    await sleep(500);

    // -- 진도 복원: 둘째 단계로 가 두고 닫았다 열면 goto 로 돌아온다(하네스 대역이 step 앵커만 따른다) --
    check("S4: 판을 열어 인용 시험 장을 고른다", await openByMenu() && await chooseChapter("SCREEN/screen/cite") && await readyWait());
    check("S4: 문서가 열려 있고 인용 자료가 있으니 [인용] 이 켜져 있다", await waitFor(`!document.querySelector(".eb-cite").disabled`, 5000));
    await sleep(400); // 로드 때 보낸 첫 pos 와 0.2초 간격 상한(부모 gate)을 넘긴 뒤에 둘째 단계로
    await fwait(`window.__open("step2")`);
    check("S4: 틀의 pos 가 마지막 단계로 기록된다", await waitFor(`window.padBooks.current()?.stats().step === "step2"`, 4000), JSON.stringify(await stats()));
    await closePanel();
    check("S4: 닫을 때 마지막 단계(step2)가 진도 파일에 남는다", await waitFor(`window.__TAURI__.core.invoke("book_state_get").then((s) => s.items["SCREEN/screen/cite"]?.step === "step2")`, 6000));
    await openByMenu();
    await readyWait();
    check("S4: 다시 열면 ready 뒤 goto 가 가서 틀이 step2 로 돌아온다", await waitFor(`1`, 100) && await fwait(`window.__log.includes("goto:step2") && document.body.getAttribute("data-step") === "step2"`, 8000), JSON.stringify(await fwait(`window.__log`).catch(() => null)));
    // goto 는 앵커 모양만 가고, 틀은 step 앵커가 아니면 조용히 무시한다(별칭 step-old → step2 는 book_status alias 로 풀린다)
    const aliasSt = await ev(`window.__TAURI__.core.invoke("book_status", { pack: "SCREEN", book: "screen", chapter: "cite", anchors: ["step-old", "step1", "nope"] })`);
    check("S4: book_status 가 별칭·있음·없음을 가른다", JSON.stringify(aliasSt.anchors?.alias) === JSON.stringify({ "step-old": "step2" }) && aliasSt.anchors.present.includes("step1") && aliasSt.anchors.missing.includes("nope"), JSON.stringify(aliasSt.anchors));

    // -- [인용] 대화상자 --
    await sleep(400);
    await fwait(`window.__open("step1")`);
    await fwait(`(() => { const w = document.getElementById("w"); w.value = "60"; w.dispatchEvent(new Event("input")); return true; })()`);
    await waitFor(`window.padBooks.current()?.stats().step === "step1"`, 4000);
    await ev(`document.querySelector(".eb-cite").click(); 1`);
    check("S4: [인용] 이 판 안에 겹침 대화상자를 연다(새 판 아님)", await waitFor(`document.querySelector(".wb-ebook .cd-box")`, 6000) && (await ev(`document.querySelectorAll(".wb-panel").length`)) === 1);
    const dlg = await ev(`(() => ({ checked: [...document.querySelectorAll(".cd-box input[data-anchor]")].filter((c) => c.checked).map((c) => c.dataset.anchor), all: [...document.querySelectorAll(".cd-box input[data-anchor]")].map((c) => c.dataset.anchor), preview: document.querySelector(".cd-preview").textContent }))()`);
    check("S4: 기본 선택은 마지막 pos 앵커(step1) 하나 · 목록은 앵커 넷 · 미리 보기에 값 3개·출처 2건(원문 미확인)", JSON.stringify(dlg.checked) === '["step1"]' && dlg.all.length === 4 && dlg.preview.includes("값 3개") && dlg.preview.includes("출처 2건") && dlg.preview.includes("원문 미확인"), JSON.stringify(dlg));
    await shot("cite-dialog-dark.png");
    // Esc: 대화상자만 닫히고 판은 남는다
    await keyPress("Escape", "Escape", 27);
    check("S4: Esc 는 대화상자만 닫고 교재 판은 그대로다", await waitFor(`!document.querySelector(".cd-box")`, 3000) && await panelOpen());
    await ev(`document.querySelector(".eb-cite").click(); 1`);
    await waitFor(`document.querySelector(".cd-box")`, 5000);
    await ev(`(() => { const i = document.querySelector(".cd-use input"); i.value = "접촉 넓이 확인에 사용(시험)"; i.dispatchEvent(new Event("input")); document.querySelector(".cd-go").click(); return 1; })()`);
    check("S4: [넣기] 로 문서에 인용 영역이 들어가고 대화상자가 닫힌다", await waitFor(`!document.querySelector(".cd-box") && /인용을 문서에 넣었어요/.test(document.querySelector(".eb-notice")?.textContent ?? "")`, 10000));
    const ops = await insertOps();
    const op = ops.at(-1);
    const sp = op?.spec;
    check("S4: insert_region 한 번(되돌리기 한 번) — kind=cite·평평한 키 순서·활용·교재 핀", ops.length === 1 && op.kind === "cite" && JSON.stringify(Object.keys(sp)) === '["v","use","book","items","values","refs","cited_at"]' && sp.use === "접촉 넓이 확인에 사용(시험)" && sp.book.pack === "SCREEN" && sp.book.chapter === "cite" && /^[0-9a-f]{64}$/.test(sp.book.chapter_sha256), JSON.stringify(op).slice(0, 400));
    check("S4: 그때 값(W=60 mm·A=1500 mm²) 입력·결과 구분, 수 없는 값(N)은 뺐다", JSON.stringify(sp.values.map((v) => [v.id, v.value, v.shown, v.role])) === JSON.stringify([["W", 60, "60 mm", "in"], ["A", 1500, "1500 mm²", "out"]]), JSON.stringify(sp.values));
    check("S4: 단계 안 식 하나·그림(정화한 SVG)·출처 둘(미확인 하나)", sp.items.length === 1 && sp.items[0].eqs.length === 1 && /<rect/.test(sp.items[0].figure_svg ?? "") && sp.refs.length === 2 && sp.refs.filter((r) => !r.checked).length === 1, JSON.stringify(sp.items[0]).slice(0, 300));
    await closePanel();
    check("S4: 문서에 cite 영역이 그려진다 — 칩 줄·활용·값 칩 둘·접힘", await waitFor(`document.querySelector("#regions .region .cite")`, 8000) && (await ev(`(() => { const c = document.querySelector("#regions .cite"); return { chips: c.querySelectorAll(".cite-ctx").length, use: c.querySelector(".cite-use input").value, vals: [...c.querySelectorAll(".cite-chip")].map((x) => x.className.replace("cite-chip ", "")), fold: !!c.querySelector("details:not([open])") }; })()`).then((r) => r.chips >= 3 && r.use === "접촉 넓이 확인에 사용(시험)" && JSON.stringify(r.vals) === '["direct","result"]' && r.fold)));
    await shot("cite-region-dark-collapsed.png");
    await ev(`document.querySelector("#regions .cite summary").click(); 1`);
    check("S4: 접힘을 펼치면 글·식·그림(img data:)·출처와 '원문 미확인'이 보인다", await waitFor(`document.querySelector("#regions .cite img.cite-fig")?.src.startsWith("data:image/svg+xml") && document.querySelector("#regions .cite").textContent.includes("원문 미확인") && document.querySelector("#regions .cite").textContent.includes("지어낸 식")`, 5000), await ev(`document.querySelector("#regions .cite")?.innerHTML.slice(0, 300) ?? ""`));
    await shot("cite-region-dark-open.png");
    await setTheme("light"); await shot("cite-region-light-open.png");
    await page("Emulation.setDeviceMetricsOverride", { width: 360, height: 800, deviceScaleFactor: 1, mobile: false });
    await sleep(300); await shot("cite-region-light-360.png");
    check("S4: 360px 폭에서 영역이 가로로 넘치지 않는다", await ev(`(() => { const c = document.querySelector("#regions .cite"); return c.scrollWidth <= c.clientWidth + 1 && document.documentElement.scrollWidth <= window.innerWidth + 1; })()`));
    await setSize(900); await setTheme("dark");

    // -- 활용 한 줄을 고치면 kind op 한 개가 실제 엔진을 통과한다 --
    await ev(`(() => { const i = document.querySelector("#regions .cite-use input"); i.focus(); i.value = "고친 활용"; i.dispatchEvent(new Event("input")); i.blur(); return 1; })()`);
    const kindOp = async () => (await ev(`window.__calls.filter((c) => c.cmd === "doc_apply" && c.args.op.op === "kind").map((c) => c.args.op)`)).at(-1);
    check("S4: 활용 고치기는 kind op(전체 spec, use 만 다름)이고 엔진이 받는다", await waitFor(`window.__calls.some((c) => c.cmd === "doc_apply" && c.args.op.op === "kind")`, 6000) && await (async () => { const k = await kindOp(); return k.kind === "cite" && k.spec.use === "고친 활용" && JSON.stringify(k.spec.items) === JSON.stringify(sp.items) && JSON.stringify(k.spec.refs) === JSON.stringify(sp.refs); })());
    check("S4: 고친 활용이 화면에 남는다(엔진 응답 뒤에도)", await waitFor(`document.querySelector("#regions .cite-use input").value === "고친 활용"`, 4000));

    // -- [교재에서 열기]: 같은 판이면 칩 없음, 눌러 그 장·앵커(goto)로 --
    check("S4: 같은 판이면 상태 칩이 없고 [교재에서 열기] 가 켜져 있다", await waitFor(`document.querySelector("#regions .cite-open") && !document.querySelector("#regions .cite-open").disabled`, 5000) && !(await ev(`!!document.querySelector("#regions .cite-state")`)));
    await ev(`document.querySelector("#regions .cite-open").click(); 1`);
    check("S4: [교재에서 열기] 가 그 장을 열고 틀이 인용한 단계(step1)로 간다", await waitFor(`window.padBooks.current()?.stats().key === "SCREEN/screen/cite"`, 8000) && await readyWait() && await fwait(`window.__log.includes("goto:step1") && document.body.getAttribute("data-step") === "step1"`, 8000));
    await closePanel();

    // -- 시간 초과: 답 안 하는 교재 → 2초 뒤 '값 없이 넣을까요' --
    await openByMenu(); await chooseChapter("SCREEN/screen/cite"); await readyWait();
    await fwait(`(window.__silent = true)`);
    await ev(`document.querySelector(".eb-cite").click(); 1`);
    await waitFor(`document.querySelector(".cd-box")`, 5000);
    await ev(`document.querySelector(".cd-go").click(); 1`);
    check("S4: 2초 안에 답이 없으면 '값 없이 넣을까요' 를 묻는다(바로 넣지 않는다)", await waitFor(`!document.querySelector(".cd-novalue").hidden && /돌려주지 않았어요/.test(document.querySelector(".cd-note").textContent)`, 6000) && (await insertOps()).length === 1);
    await ev(`document.querySelector(".cd-novalue").click(); 1`);
    check("S4: [값 없이 넣기] 로 글만 들어간다(values 빔)", await waitFor(`!document.querySelector(".cd-box")`, 8000) && (await insertOps()).at(-1).spec.values.length === 0 && (await insertOps()).length === 2);
    await closePanel();

    // -- 적대 장: 틀이 거짓 값·위험한 그림을 보내도 걸러진다 --
    await openByMenu(); await chooseChapter("SCREEN/screen/citeevil"); await readyWait();
    await ev(`document.querySelector(".eb-cite").click(); 1`);
    await waitFor(`document.querySelector(".cd-box")`, 5000);
    await ev(`document.querySelector(".cd-go").click(); 1`);
    check("S4: 적대 장 답이 걸러진 채 들어간다", await waitFor(`!document.querySelector(".cd-box")`, 10000) && (await insertOps()).length === 3, `${(await insertOps()).length}건 · ${await ev(`document.querySelector(".cd-note")?.textContent ?? ""`)} · ${await ev(`document.getElementById("msg")?.textContent ?? document.body.innerText.slice(-200)`)}`);
    const evil = (await insertOps()).at(-1).spec;
    const svg = evil.items[0].figure_svg ?? "";
    check("S4: 범위 밖 값(1e20)·40자 넘는 글·요청 안 한 값은 버려졌다", evil.values.length === 0, JSON.stringify(evil.values));
    check("S4: 그림은 허용 목록만 남았다 — script·foreignObject·a·image·on*·style(url)·href 없음, rect·circle·text 는 있음", svg.length > 0 && !/script|foreignObject|<a[ >]|<image|onload|onclick|onmouseover|style=|href|javascript/i.test(svg) && /<rect/.test(svg) && /<circle/.test(svg) && /<text/.test(svg), svg);
    check("S4: 그림 스크립트는 안 돌았다(window.__pwn 없음)", (await ev(`window.__pwn === undefined`)) && (await fwait(`window.__pwn === undefined`)));
    // 같은 표본 묶음(Rust svg_check 도 읽는 pad-core/tests/svg_samples.json)을 진짜 DOMParser 로 — node 시험의 대역 읽개와 크롬이 같은 판정인지
    {
      const samples = JSON.parse(readFileSync(join(HERE, "..", "..", "pad-core", "tests", "svg_samples.json"), "utf8"));
      const got = await ev(`(${JSON.stringify(samples)}).map((s) => { const j = window.padBookState.svgJudge(s.svg); return [s.name, j.out !== null && j.dropped === 0]; })`);
      const wrong = got.filter(([n, ok], k) => ok !== samples[k].ok).map(([n]) => n);
      check(`S4: 그림 표본 ${samples.length}개 — 진짜 DOMParser 판정이 Rust 와 같은 정답(어긋남 ${wrong.length}: ${wrong.join(",")})`, wrong.length === 0);
    }
    await closePanel();

    // -- 팩 없음: 교재 서버가 팩이 없는 쪽이면 칩 '팩 없음'·열기 꺼짐(문서 글은 그대로) --
    bookTarget = B.port;
    await ev(`(() => { const i = document.querySelector("#regions .cite-use input"); i.focus(); i.value = "팩 없음 확인"; i.dispatchEvent(new Event("input")); i.blur(); return 1; })()`);
    check("S4: 팩이 없으면 칩 '팩 없음' + [교재에서 열기] 꺼짐, 인용 글은 그대로", await waitFor(`document.querySelector("#regions .cite-state")?.textContent === "팩 없음" && document.querySelector("#regions .cite-open").disabled`, 8000) && (await ev(`document.querySelector("#regions .cite").textContent.includes("접촉 넓이") || document.querySelector("#regions .cite").textContent.includes("① 지어낸 넓이")`)));
    await shot("cite-region-nopack-dark.png");
    bookTarget = A.port;

    // -- 실제 교재 출력(복사본)으로 같은 흐름 --
    if (CITE_REAL_DIR) {
      await setSize(1100);
      await openByMenu();
      check("S4(실제 헤르츠): 장을 열고 ready", await chooseChapter("SCREEN/screen/hertzreal") && await readyWait(20000));
      await fwait(`!!window.ergoBook`, 15000).catch(() => {});
      await ev(`1`);
      await frameEval(`window.ergoBook.pos("step4")`);
      await waitFor(`window.padBooks.current()?.stats().step === "step4"`, 5000);
      await ev(`document.querySelector(".eb-cite").click(); 1`);
      check("S4(실제 헤르츠): 대화상자 기본 선택 step4", await waitFor(`document.querySelector(".cd-box")`, 8000) && (await ev(`[...document.querySelectorAll(".cd-box input[data-anchor]:checked")].map((c) => c.dataset.anchor).join()`)) === "step4");
      await shot("real-hertz-dialog-dark.png");
      const bgBefore = await frameEval(`getComputedStyle(document.documentElement).getPropertyValue("--background").trim()`);
      await ev(`(() => { const i = document.querySelector(".cd-use input"); i.value = "접촉 응력 확인에 헤르츠 점접촉식 사용"; i.dispatchEvent(new Event("input")); document.querySelector(".cd-go").click(); return 1; })()`);
      check("S4(실제 헤르츠): 넣기 성공", await waitFor(`!document.querySelector(".cd-box")`, 15000));
      const rop = (await insertOps()).at(-1).spec;
      console.log(`  (실제 헤르츠 인용: 항목 ${rop.items.length} · 식 ${rop.items[0].eqs.length} · 값 ${rop.values.length} · 그림 ${rop.items.some((i) => i.figure_svg) ? "있음" : "없음"} · 출처 ${rop.refs.length} · 미확인 ${rop.refs.filter((r) => !r.checked).length})`);
      const figSvg = (rop.items.find((i) => i.figure_svg) || {}).figure_svg || "";
      check("S4 F1(실제 헤르츠): 어둡게에서 잡은 그림이 흰 바탕에서 읽힌다 — 밝은 글자색(#f4f5f6·rgb(244)이 없고 밝게용 짙은 색(#1e2124)이 있다", figSvg.length > 0 && !/#f4f5f6|rgb\(244, 245, 246\)/i.test(figSvg) && /#1e2124|rgb\(30, 33, 36\)/i.test(figSvg), figSvg.slice(0, 200));
      await sleep(400);
      check("S4 F1: 그림을 잡은 뒤 틀 테마와 보임이 원래대로(어둡게 변수·visibility 복원)", (await frameEval(`getComputedStyle(document.documentElement).getPropertyValue("--background").trim()`)) === bgBefore && (await ev(`document.querySelector(".eb-frame").style.visibility === ""`)));
      console.log(`  (F1: 그림 요청 사이 테마 바꿔 둔 시간 ${await ev(`window.padBooks.current().stats().swapMs`)} ms)`);
      check("S4(실제 헤르츠): 식·출처가 실렸다", rop.items[0].eqs.length > 0 && rop.refs.length > 0 && rop.values.length >= 1, JSON.stringify(rop.values));
      await closePanel();
      await waitFor(`document.querySelectorAll("#regions .cite").length >= 1`, 8000);
      await ev(`(() => { const all = [...document.querySelectorAll("#regions .cite")]; const c = all.at(-1); c.scrollIntoView(); c.querySelector("summary").click(); return 1; })()`);
      await sleep(600);
      await shot("real-hertz-region-dark-open.png");
      await setTheme("light"); await shot("real-hertz-region-light-open.png"); await setTheme("dark");
    }
    await ev(`window.__REAL = false; 1`);
  }

  // ---- 8) BOOK 팩이 없을 때 안내 ----
  bookTarget = B.port;
  for (const theme of ["dark", "light"]) {
    await setTheme(theme); await setSize(800);
    await keyPress("j", "KeyJ", 74, MOD_CTRL_ALT);
    check(`팩 없음 안내가 뜬다(${theme})`, await waitFor(`document.querySelector(".eb-empty")?.textContent.includes("교재는 설계북(BOOK) 팩에 들어 있어요")`, 8000));
    const empty = await ev(`[...document.querySelectorAll(".eb-empty button")].map((b) => b.textContent)`);
    check(`안내 글은 팩이 제공되지 않는다고 알림(${theme})`, await ev(`!/팩을 가져오면/.test(document.body.innerText) && /교재\\(BOOK\\) 팩이 제공되지 않아/.test(document.body.innerText)`));
    check(`안내에 팩 가져오기·팩 목록·다시 확인 단추(${theme})`, JSON.stringify(empty) === JSON.stringify(["팩 가져오기", "팩 목록", "다시 확인"]), JSON.stringify(empty));
    await sleep(300);
    const r = await page("Page.captureScreenshot", { format: "png" });
    writeFileSync(join(OUT, `books-empty-${theme}-800.png`), Buffer.from(r.data, "base64"));
    console.log(`캡처: ${join(OUT, `books-empty-${theme}-800.png`)}`);
    if (theme === "dark") {
      await ev(`[...document.querySelectorAll(".eb-empty button")].find((b) => b.textContent === "팩 목록").click(); 1`);
      check("[팩 목록] 이 팩 목록 판으로 간다(교재 판은 닫힘)", await waitFor(`!document.querySelector(".wb-ebook") && document.querySelector(".wb-panel")`, 6000));
      await ev(`window.padPanel.closeAll("close"); 1`); await sleep(200);
    } else await closePanel();
  }
  bookTarget = A.port;
  check("교재 판 때문에 화면 시험 내내 앱 화면에 오류 로그가 없다", !events.some((e) => e.method === "Runtime.exceptionThrown" && e.sessionId === session), JSON.stringify(events.filter((e) => e.method === "Runtime.exceptionThrown").map((e) => e.params.exceptionDetails?.exception?.description?.slice(0, 200))));
} catch (e) {
  fail++;
  console.log(`not ok - 시험 중단 — ${e.stack ?? e}`);
  console.log(browserLog);
} finally {
  writeFileSync(join(OUT, "summary.json"), JSON.stringify(summary, null, 1));
  await cleanup();
}
console.log(`\n${pass} 통과 · ${fail} 실패 · 임시 자료 ${tmp} · 캡처 ${OUT}`);
process.exit(fail ? 1 : 0);
