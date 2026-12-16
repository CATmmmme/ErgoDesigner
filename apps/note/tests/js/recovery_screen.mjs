// 실제 임시 폴더에 만든 합성 볼트만 사용. Tauri IPC 를 CDP binding 으로 대신하고 앱·원자 저장·화면은 그대로 실행한다.
import { spawn } from "node:child_process";
import * as fs from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve, sep } from "node:path";

const [url, edge] = process.argv.slice(2);
const root = await fs.mkdtemp(join(tmpdir(), "odyssey-recovery-"));
const profile = join(root, "profile"), vaultRoot = join(root, "vault");
await fs.mkdir(join(vaultRoot, "하위"), { recursive: true });
const path = "하위/복구시험.md", oldText = "# 복구 시험\n옛 본문\n", newText = "# 복구 시험\n복구된 새 본문\n";
const temp = "하위/.복구시험.md.123e4567-e89b-12d3-a456-426614174000.odtmp";
await fs.writeFile(join(vaultRoot, path), oldText); await fs.writeFile(join(vaultRoot, temp), newText);
// 격리 계정별 실행 옵션은 환경변수로만 받는다. 앱·배포 설정·CSP 는 바꾸지 않는다.
// 옵션 참고(2026-10-27 확인): https://github.com/GoogleChrome/chrome-launcher/blob/main/docs/chrome-flags-for-tools.md
const extraArgs = JSON.parse(process.env.ERGO_EDGE_ARGS || "[]");
const proc = spawn(edge, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--password-store=basic", "--no-default-browser-check", "--disable-extensions", "--disable-sync", "--disable-features=Translate", "--window-size=1280,900", ...extraArgs, "about:blank"], { stdio: ["ignore", "ignore", "pipe"], windowsHide: true });
let edgeLog = "";
proc.stderr.on("data", (b) => { edgeLog = (edgeLog + b).slice(-3000); });
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0, ws, seq = 0, session;
const pending = new Map(), errors = [];
const check = (name, ok) => { console.log((ok ? "ok - " : "not ok - ") + name); ok ? pass++ : fail++; };
function send(method, params = {}, sessionId) {
  const id = ++seq;
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => { pending.delete(id); reject(new Error("CDP 시간 초과: " + method + " · Edge " + proc.exitCode + " · " + edgeLog)); }, 15000);
    pending.set(id, { resolve: (r) => { clearTimeout(timer); resolve(r); }, reject: (e) => { clearTimeout(timer); reject(e); } });
    ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
  });
}
const page = (method, params) => send(method, params, session);
async function ev(expression) {
  const r = await page("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description || r.exceptionDetails.text);
  return r.result.value;
}
async function waitFor(expr) {
  for (let i = 0; i < 100; i++) { if (await ev(`!!(${expr})`)) return true; await sleep(100); }
  return false;
}
function inside(p) {
  const result = resolve(p);
  if (result !== vaultRoot && !result.startsWith(vaultRoot + sep)) throw new Error("합성 볼트 밖 접근 금지");
  return result;
}
async function bridge({ op, args }) {
  const p = inside(args[0]);
  switch (op) {
    case "stat": { const s = await fs.stat(p); return { isDirectory: s.isDirectory(), isFile: s.isFile(), size: s.size, mtime: s.mtime.toISOString() }; }
    case "exists": return fs.access(p).then(() => true, () => false);
    case "readDir": return (await fs.readdir(p, { withFileTypes: true })).map((e) => ({ name: e.name, isDirectory: e.isDirectory(), isFile: e.isFile(), isSymlink: e.isSymbolicLink() }));
    case "readFile": return [...await fs.readFile(p)];
    case "range": { const f = await fs.open(p, "r"); try { const b = Buffer.alloc(args[2]); const { bytesRead } = await f.read(b, 0, b.length, args[1]); return [...b.subarray(0, bytesRead)]; } finally { await f.close(); } }
    case "writeFile": return fs.writeFile(p, Buffer.from(args[1]), { flag: args[2]?.createNew ? "wx" : "w" });
    case "rename": return fs.rename(p, inside(args[1]));
    case "mkdir": return fs.mkdir(p, { recursive: true });
    case "remove": if (!p.endsWith(".odtmp")) throw new Error("임시 파일만 지움"); return fs.unlink(p);
    case "sync": { const f = await fs.open(p, "r+"); try { await f.sync(); } finally { await f.close(); } return; }
    default: throw new Error("지원하지 않는 시험 통로: " + op);
  }
}
const shim = `(() => {
  let seq = 0; const jobs = new Map();
  const rpc = (op, ...args) => new Promise((resolve, reject) => { const id = ++seq; jobs.set(id, {resolve, reject}); window.__recoveryFS(JSON.stringify({id, op, args})); });
  window.__recoveryReply = (id, result, error) => { const j = jobs.get(id); if (!j) return; jobs.delete(id); error ? j.reject(new Error(error)) : j.resolve(result); };
  window.__TAURI__ = { dialog: { open: async () => null }, core: { invoke: async (cmd, a) => { if (cmd === 'plugin:note|vault_sync_file') return rpc('sync', a.root + '/' + a.path); throw new Error('unknown command ' + cmd); } }, fs: {
    stat: (p) => rpc('stat', p), exists: (p) => rpc('exists', p), readDir: (p) => rpc('readDir', p), readFile: async (p) => new Uint8Array(await rpc('readFile', p)),
    writeFile: (p, b, o) => rpc('writeFile', p, [...b], o), mkdir: (p) => rpc('mkdir', p), rename: (a, b) => rpc('rename', a, b), remove: (p) => rpc('remove', p), watch: async () => () => {},
    open: async (p) => { let at = 0; return { seek: async (n) => { at = n; }, read: async (buffer) => { const b = await rpc('range', p, at, buffer.length); buffer.set(b); at += b.length; return b.length; }, close: async () => {} }; }
  } };
})();`;
try {
  let port;
  for (let i = 0; i < 150; i++) {
    try { port = Number((await fs.readFile(join(profile, "DevToolsActivePort"), "utf8")).split(/\r?\n/)[0]); } catch { /* 시작 중 */ }
    if (port) break; await sleep(100);
  }
  if (!port) throw new Error("헤드리스 Edge 포트 없음");
  const version = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
  ws = new WebSocket(version.webSocketDebuggerUrl);
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = reject; });
  ws.onmessage = async (event) => {
    const m = JSON.parse(event.data);
    if (m.id && pending.has(m.id)) { const p = pending.get(m.id); pending.delete(m.id); m.error ? p.reject(new Error(m.error.message)) : p.resolve(m.result); }
    if (m.method === "Runtime.exceptionThrown" || m.method === "Log.entryAdded" && m.params.entry.level === "error") errors.push(m.params);
    if (m.method === "Runtime.bindingCalled" && m.params.name === "__recoveryFS") {
      const request = JSON.parse(m.params.payload);
      let result = null, error = null;
      try { result = await bridge(request) ?? null; } catch (e) { error = e.message; }
      await send("Runtime.evaluate", { expression: `window.__recoveryReply(${request.id}, ${JSON.stringify(result)}, ${JSON.stringify(error)})`, contextId: m.params.executionContextId }, m.sessionId).catch(() => {});
    }
  };
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  ({ sessionId: session } = await send("Target.attachToTarget", { targetId, flatten: true }));
  await page("Runtime.enable"); await page("Log.enable"); await page("Page.enable");
  await page("Runtime.addBinding", { name: "__recoveryFS" });
  await page("Page.addScriptToEvaluateOnNewDocument", { source: shim });
  await page("Emulation.setDeviceMetricsOverride", { width: 1280, height: 900, deviceScaleFactor: 1, mobile: false });
  await page("Page.navigate", { url });
  if (!await waitFor("window.__odyssey && document.querySelector('.start')")) throw new Error("시작 화면 없음");
  await ev(`window.__odyssey.openVault(${JSON.stringify({ id: "synthetic-recovery", kind: "tauri", name: "합성 복구 볼트", path: vaultRoot })})`);
  check("볼트 열기 뒤 알림 한 번", await waitFor("document.querySelectorAll('.recovery-notice').length === 1"));
  check("목록·색인에는 임시본 없음", await ev("[...window.__odyssey.S.index.files.keys()].every(p => !p.endsWith('.odtmp'))"));
  await ev(`window.__odyssey.openFile(${JSON.stringify(path)})`);
  if (!await waitFor("document.querySelector('.cm-content')?.textContent.includes('옛 본문')")) throw new Error("복구 전 본문 없음");
  await ev("document.querySelector('.recovery-notice button').click()");
  check("알림 단추로 복구 후보 화면", await waitFor("document.querySelector('.dialog.recovery')"));
  await ev("document.querySelector('.recovery-actions button').click()");
  check("줄 비교에 옛 본문과 새 본문", await waitFor("document.querySelector('.recovery-line.del')?.textContent.includes('옛 본문') && document.querySelector('.recovery-line.add')?.textContent.includes('복구된 새 본문')"));
  await ev("document.querySelector('.recovery-actions .primary').click()");
  check("복구 단추로 본문 반영", await waitFor("document.querySelector('.cm-content')?.textContent.includes('복구된 새 본문')"));
  check("원래 대상에 새 판 저장", await fs.readFile(join(vaultRoot, path), "utf8") === newText);
  const trash = await fs.readdir(join(vaultRoot, ".trash"));
  check("옛 대상은 실제 .trash에 보존", await fs.readFile(join(vaultRoot, ".trash", "복구시험.md"), "utf8") === oldText);
  check("사용한 임시본도 실제 .trash에 보존", trash.some((p) => p.endsWith(".odtmp")) && await fs.readFile(join(vaultRoot, ".trash", temp.split("/").pop()), "utf8") === newText);
  await ev("document.querySelector('.dialog.recovery .dialog-foot button').click()");
  check("완료 뒤 다시 열어도 복구 알림 없음", await ev(`(async () => { await window.__odyssey.openVault(${JSON.stringify({ id: "synthetic-recovery", kind: "tauri", name: "합성 복구 볼트", path: vaultRoot })}); await new Promise(r => setTimeout(r, 600)); return !document.querySelector('.recovery-notice'); })()`));
  check("화면 오류·CSP 위반 없음", errors.length === 0);
} catch (e) { check("시험 끝까지 실행: " + e.stack, false); }
finally {
  try { if (ws?.readyState === 1) { await send("Browser.close"); await sleep(400); } } catch { /* 종료 중 */ }
  if (proc.exitCode === null) proc.kill(); // 이 시험이 만든 PID만
  ws?.close();
  // 생성한 합성 볼트·프로필만 정리한다.
  const cleanupRoot = resolve(root);
  if (!cleanupRoot.startsWith(resolve(tmpdir()) + sep + "odyssey-recovery-")) throw new Error("합성 시험 폴더 밖 정리 금지");
  for (let i = 0; i < 10; i++) { try { await fs.rm(cleanupRoot, { recursive: true, force: true }); break; } catch { await sleep(200); } }
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
