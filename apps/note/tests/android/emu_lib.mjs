// 에뮬레이터 안 ErgoNote 구동 도우미(S펜 필기 칸 시험용, 2026-12-01). adb -e + WebView 디버깅(CDP). 지어낸 앱 폴더 볼트만 쓴다.
import { execFileSync } from "node:child_process";
import { writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";

export const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
export const adb = (...a) => execFileSync("adb", ["-e", ...a], { encoding: "utf8", maxBuffer: 64 << 20 });
export const sh = (c) => adb("shell", c).replace(/\r/g, "");

export function makeReport() {
  let pass = 0, fail = 0;
  const check = (n, ok, d = "") => { if (ok) { pass++; console.log("ok - " + n); } else { fail++; console.log("not ok - " + n + (d ? " — " + d : "")); } };
  return { check, done: () => { console.log(`PASS ${pass} FAIL ${fail}`); return fail; } };
}

export function shot(out, name) {
  mkdirSync(out, { recursive: true });
  const buf = execFileSync("adb", ["-e", "exec-out", "screencap", "-p"], { maxBuffer: 64 << 20 });
  const f = join(out, name);
  writeFileSync(f, buf);
  console.log("캡처: " + f);
  return f;
}

/** 앱을 (지우고) 띄워 WebView 디버깅에 붙는다 → { cdp, ev, waitFor, click, errs, close } */
export async function launch(pkg, { clear = true } = {}) {
  if (clear) adb("shell", "pm", "clear", pkg);
  adb("shell", "am", "start", "-W", "-n", `${pkg}/.MainActivity`);
  await sleep(4000);
  let pid = ""; for (let i = 0; i < 30 && !pid; i++) { pid = sh(`pidof ${pkg}`).trim(); if (!pid) await sleep(1000); }
  if (!pid) throw new Error("앱 프로세스가 안 떴다");
  adb("forward", "tcp:19377", `localabstract:webview_devtools_remote_${pid}`);
  let tgt;
  for (let i = 0; i < 30 && !tgt; i++) { try { tgt = (await (await fetch("http://127.0.0.1:19377/json")).json()).find((t) => t.type === "page"); } catch { /* 아직 */ } if (!tgt) await sleep(1000); }
  if (!tgt) throw new Error("WebView 디버깅 연결 실패");
  const ws = new WebSocket(tgt.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("CDP 연결 실패")); });
  let seq = 0; const pend = new Map(); const errs = [];
  ws.onmessage = (m) => {
    const o = JSON.parse(m.data);
    if (o.id && pend.has(o.id)) { const p = pend.get(o.id); pend.delete(o.id); o.error ? p.rej(new Error(o.error.message)) : p.res(o.result); }
    else if (o.method === "Runtime.exceptionThrown") errs.push(o.params.exceptionDetails?.exception?.description || o.params.exceptionDetails?.text || "예외");
  };
  const cdp = (method, params = {}) => new Promise((res, rej) => { const id = ++seq; pend.set(id, { res, rej }); ws.send(JSON.stringify({ id, method, params })); setTimeout(() => { if (pend.has(id)) { pend.delete(id); rej(new Error("CDP 시간 초과: " + method)); } }, 30000); });
  await cdp("Runtime.enable");
  const ev = async (expr) => { const r = await cdp("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true }); if (r.exceptionDetails) throw new Error("evaluate: " + (r.exceptionDetails.exception?.description || r.exceptionDetails.text)); return r.result.value; };
  const waitFor = async (expr, ms = 20000) => { const t0 = Date.now(); while (Date.now() - t0 < ms) { try { if (await ev(`(async () => !!(await (${expr})))()`)) return true; } catch { /* 아직 */ } await sleep(300); } return false; };
  const click = (sel) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return false; e.click(); return true; })()`);
  const clickText = (sel, text) => ev(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((b) => b.textContent.includes(${JSON.stringify(text)})); if (!e) return false; e.click(); return true; })()`);
  return { cdp, ev, waitFor, click, clickText, errs, close: () => { try { ws.close(); } catch { /* 무시 */ } } };
}

/** WebView 창 범위(화면 픽셀) — uiautomator */
export function webviewBounds() {
  for (let i = 0; i < 4; i++) { // uiautomator dump 는 가끔 실패한다
    try {
      sh("uiautomator dump /sdcard/ui.xml >/dev/null 2>&1");
      const m = /class="android.webkit.WebView"[^>]*bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"/.exec(sh("cat /sdcard/ui.xml"));
      if (m) return m.slice(1).map(Number);
    } catch { /* 다시 */ }
  }
  return null;
}
