// 머리 없는 Edge 를 띄워 CDP(크롬 디버깅 프로토콜)로 잇는 화면 시험 공통 틀 — screen·theme_screen·mobile_screen·graph_live_screen 이 쓴다.
// launchEdge(edge, 옵션) → { proc, profile, events, edgeLog(), send, page, ev, waitFor, shot, cleanup, connect }.
// 앱·CSP 는 건드리지 않는다. 사용자 볼트는 쓰지 않는다(빈 프로필만).
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, existsSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

/** opts: profilePrefix(임시 프로필 폴더 앞붙임) · outDir(캡처 폴더) · logMax(Edge 로그 남길 글자 수) · timeout(CDP 한 번 응답 기다림 ms) · shotDelay(캡처 전 기다림 ms) */
export function launchEdge(edge, { profilePrefix, outDir, logMax = 6000, timeout = 20000, shotDelay = 0 }) {
  const profile = mkdtempSync(join(tmpdir(), profilePrefix));
  // 시험 실행 환경에서 필요한 Edge 옵션만 전달(앱·CSP 는 그대로)
  const extraArgs = JSON.parse(process.env.ERGO_EDGE_ARGS || "[]");
  const proc = spawn(edge, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--password-store=basic", "--no-default-browser-check",
    "--disable-extensions", "--disable-sync", "--disable-features=Translate", "--disable-background-networking", "--disable-component-update", "--window-size=1440,900", ...extraArgs, "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
  let browserLog = "";
  proc.stderr.on("data", (b) => { browserLog = (browserLog + b.toString()).slice(-logMax); });

  let ws = null, seq = 0, session = null;
  const pending = new Map(), events = [];

  async function cleanup() {
    try { if (ws && ws.readyState === 1) { send("Browser.close").catch(() => {}); await sleep(500); } } catch { /* 닫기 실패는 아래에서 */ }
    try { if (proc.exitCode === null) proc.kill(); } catch { /* 이미 닫힘 */ }
    for (let i = 0; i < 20 && proc.exitCode === null; i++) await sleep(100);
    for (let i = 0; i < 5; i++) { try { rmSync(profile, { recursive: true, force: true }); break; } catch { await sleep(300); } }
  }
  function send(method, params = {}, sessionId) {
    if (ws?.readyState !== 1) return Promise.reject(new Error("Edge 디버깅 연결이 열려 있지 않아요"));
    const id = ++seq;
    ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        pending.delete(id);
        const modal = events.findLast((e) => e.method === "Page.javascriptDialogOpening");
        reject(new Error(`CDP 시간 초과: ${method} · ${(params.expression || "").slice(0, 160)} · 대화상자 ${modal?.params?.type || "없음"}`));
      }, timeout);
      timer.unref();
      pending.set(id, { resolve: (value) => { clearTimeout(timer); resolve(value); }, reject: (e) => { clearTimeout(timer); reject(e); } });
    });
  }
  const page = (method, params) => send(method, params, session);
  async function ev(expr) {
    const r = await page("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error("evaluate: " + (r.exceptionDetails.exception?.description || r.exceptionDetails.text));
    return r.result.value;
  }
  async function waitFor(expr, ms = 8000) {
    const t0 = Date.now();
    // 조건이 약속(Promise)을 돌려줘도 그 값으로 판정한다 — 그냥 !!(약속) 은 늘 참이라 기다리지 않는다
    while (Date.now() - t0 < ms) { try { if (await ev(`(async () => !!(await (${expr})))()`)) return true; } catch { /* 아직 */ } await sleep(100); }
    return false;
  }
  async function shot(name) {
    if (shotDelay) await sleep(shotDelay);
    const r = await page("Page.captureScreenshot", { format: "png" });
    const p = join(outDir, name);
    writeFileSync(p, Buffer.from(r.data, "base64"));
    console.log("캡처: " + p);
  }
  /** Edge 가 연 디버그 포트를 찾아 잇고 빈 탭 하나에 붙는다(그 뒤 Runtime·Page 켜기는 시험이 한다) */
  async function connect() {
    const portFile = join(profile, "DevToolsActivePort");
    let port = null;
    for (let i = 0; i < 150 && !port; i++) { if (existsSync(portFile)) port = Number(readFileSync(portFile, "utf8").split(/\r?\n/)[0]) || null; if (!port) await sleep(100); }
    if (!port) throw new Error("Edge 디버그 포트를 찾지 못했어요");
    const ver = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
    ws = new WebSocket(ver.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("CDP 연결 실패")); });
    ws.onmessage = (m) => {
      const msg = JSON.parse(m.data);
      if (msg.id && pending.has(msg.id)) {
        const p = pending.get(msg.id); pending.delete(msg.id);
        if (msg.error) p.reject(new Error(msg.error.message)); else p.resolve(msg.result);
      } else if (msg.method) events.push(msg);
    };
    ws.onclose = (e) => {
      for (const p of pending.values()) p.reject(new Error(`Edge 디버깅 연결 종료(${e.code}): ${e.reason || ""}; 최근 사건 ${JSON.stringify(events.slice(-5))}`));
      pending.clear();
    };
    const { targetId } = await send("Target.createTarget", { url: "about:blank" });
    ({ sessionId: session } = await send("Target.attachToTarget", { targetId, flatten: true }));
  }
  return { proc, profile, events, edgeLog: () => browserLog, send, page, ev, waitFor, shot, cleanup, connect };
}
