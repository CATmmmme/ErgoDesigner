// 머리 없는 Edge/Chrome: WASM 핵심을 못 올리는 상황(파일 없음·차단)에서도 앱이 뜨고 알림이 한 번 보이는지 — R0625 결함 찾기 B.
// CDP `Network.setBlockedURLs` 로 wasm(또는 붙임 JS)을 막은 채 앱을 연다. 앱·CSP·서버 설정은 바꾸지 않는다.
// 사용: node tests/js/core_fail_screen.mjs <앱 주소> <Edge/Chrome 실행 파일>
import { spawn } from "node:child_process";
import * as fs from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve, sep } from "node:path";

const [url, edge] = process.argv.slice(2);
const root = await fs.mkdtemp(join(tmpdir(), "odyssey-corefail-"));
const extraArgs = JSON.parse(process.env.ERGO_EDGE_ARGS || "[]");
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
const check = (name, ok) => { console.log((ok ? "ok - " : "not ok - ") + name); ok ? pass++ : fail++; };

async function scenario(label, blocked) {
  const profile = join(root, "profile-" + Math.random().toString(36).slice(2));
  const proc = spawn(edge, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--password-store=basic", "--no-default-browser-check", "--disable-extensions", "--disable-sync", "--disable-features=Translate", "--window-size=1280,900", ...extraArgs, "about:blank"], { stdio: ["ignore", "ignore", "pipe"], windowsHide: true });
  let ws, seq = 0, session;
  const pending = new Map();
  const send = (method, params = {}, sessionId) => new Promise((res, rej) => {
    const id = ++seq;
    const timer = setTimeout(() => { pending.delete(id); rej(new Error("CDP 시간 초과: " + method)); }, 15000);
    pending.set(id, { resolve: (r) => { clearTimeout(timer); res(r); }, reject: (e) => { clearTimeout(timer); rej(e); } });
    ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
  });
  const page = (method, params) => send(method, params, session);
  const ev = async (expression) => {
    const r = await page("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
    return r.result.value;
  };
  const waitFor = async (expr) => { for (let i = 0; i < 100; i++) { if (await ev(`!!(${expr})`)) return true; await sleep(100); } return false; };
  try {
    let port;
    for (let i = 0; i < 150; i++) { try { port = Number((await fs.readFile(join(profile, "DevToolsActivePort"), "utf8")).split(/\r?\n/)[0]); } catch { /* 시작 중 */ } if (port) break; await sleep(100); }
    if (!port) throw new Error("헤드리스 브라우저 포트 없음");
    const version = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
    ws = new WebSocket(version.webSocketDebuggerUrl);
    await new Promise((res, rej) => { ws.onopen = res; ws.onerror = rej; });
    ws.onmessage = (event) => {
      const m = JSON.parse(event.data);
      if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(m.error.message)) : p.resolve(m.result); }
    };
    const { targetId } = await send("Target.createTarget", { url: "about:blank" });
    ({ sessionId: session } = await send("Target.attachToTarget", { targetId, flatten: true }));
    await page("Runtime.enable"); await page("Page.enable"); await page("Network.enable");
    if (blocked.length) await page("Network.setBlockedURLs", { urls: blocked });
    await page("Emulation.setDeviceMetricsOverride", { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
    await page("Page.navigate", { url });
    check(`${label}: 시작 화면이 뜬다(여는 중에 머물지 않는다)`, await waitFor("document.querySelector('.start')"));
    const toasts = await waitFor("document.querySelector('.otoast-error')") ? await ev("[...document.querySelectorAll('.otoast-error')].map((t) => t.textContent)") : [];
    if (blocked.length) {
      check(`${label}: 실패 알림이 한 번, 한국어로`, toasts.length === 1 && /WASM/.test(toasts[0]) && /[가-힣]/.test(toasts[0]));
      check(`${label}: 알림이 가리키는 기능(병합·scrypt)이 앱 안에서 한국어 오류로 실패`, await ev(`(async () => { const m = await import("/js/merge3.js"); const s = await import("/js/scrypt.js"); let a = "", b = ""; try { m.merge3("a\\n", "b\\n", "c\\n"); } catch (e) { a = e.message; } try { await s.scrypt(new Uint8Array(1), new Uint8Array(1), 16, 1, 1, 16); } catch (e) { b = e.message; } return /[가-힣]/.test(a) && /[가-힣]/.test(b); })()`));
    } else {
      check(`${label}: 알림 없음`, toasts.length === 0);
    }
  } catch (e) {
    check(`${label}: 시험 끝까지 실행: ${e.stack}`, false);
  } finally {
    try { if (ws?.readyState === 1) { await send("Browser.close"); await sleep(300); } } catch { /* 종료 중 */ }
    if (proc.exitCode === null) proc.kill(); // 이 시험이 만든 PID만
    ws?.close();
  }
}

await scenario("정상", []);
await scenario("wasm 파일 막힘", ["*ergo_note_wasm_bg.wasm*"]);
await scenario("붙임 JS·wasm 둘 다 막힘", ["*ergo_note_wasm_bg.wasm*", "*core/ergo_note_wasm.js*"]);

const cleanupRoot = resolve(root);
if (!cleanupRoot.startsWith(resolve(tmpdir()) + sep + "odyssey-corefail-")) throw new Error("합성 시험 폴더 밖 정리 금지");
for (let i = 0; i < 10; i++) { try { await fs.rm(cleanupRoot, { recursive: true, force: true }); break; } catch { await sleep(200); } }
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
