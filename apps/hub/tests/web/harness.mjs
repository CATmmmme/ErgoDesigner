// 헤드리스 화면 시험(`*_check.mjs`)이 같이 쓰는 뼈대 — 정적 서버 + 헤드리스 크롬 + 가짜 Tauri(mock_tauri.js + 도구 모의)를 띄우고,
// 도구 탭 하나를 열어 주며, 도구 안쪽의 겹침·넘침을 잰다. 시험 본문은 각 `<이름>_check.mjs`.
// 진짜 Tauri·윈도 창은 여기서 보지 않는다(윈도 실기 시험이 본다).
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, readFileSync, mkdirSync, existsSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, dirname, extname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { connect, sleep } from "./cdp.mjs";

const here = dirname(fileURLToPath(import.meta.url));
export const WEB = resolve(here, "../../web");
export const FIX = resolve(here, "../fixtures");
export const fixture = (...p) => readFileSync(join(FIX, ...p), "utf8");
export { NOTICE, NOTICE_LEVEL } from "./cdp.mjs";

const MIME = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".png": "image/png", ".svg": "image/svg+xml" };

/** 도구 안쪽 겹침·넘침 검사(브라우저에서 돈다) — root: 도구 뿌리 선택자 */
const toolAuditJs = (root) => `(() => {
  const out = [];
  const R = document.querySelector(${JSON.stringify(root)});
  if (!R) return ['도구 뿌리 없음'];
  const vis = (e) => { const r = e.getBoundingClientRect(); const cs = getComputedStyle(e); return r.width > 0 && r.height > 0 && cs.visibility !== 'hidden' && cs.display !== 'none' && !e.closest('[hidden]'); };
  const name = (e) => ((e.textContent || e.getAttribute('aria-label') || e.className || e.tagName) + '').trim().replace(/\\s+/g, ' ').slice(0, 24);
  const rr = R.getBoundingClientRect();
  // 1) 도구 뿌리 가로로 안 넘침 · 뿌리의 보이는 직계 자식이 뿌리 안
  if (R.scrollWidth > R.clientWidth + 1) out.push('뿌리 가로 넘침 ' + R.scrollWidth + ' > ' + R.clientWidth);
  for (const k of R.children) { if (!vis(k) || k.matches('.pop')) continue; const r = k.getBoundingClientRect(); if (r.right > rr.right + 0.5 || r.left < rr.left - 0.5) out.push('뿌리 밖으로 나감: ' + name(k)); }
  // 2) 조작 요소(단추·고르기·입력·경계) 서로 겹치지 않음
  const ctl = [...R.querySelectorAll('.btn, select, input, .bk-gutter, .bk-pulse, .bk-lbl, .bk-pl')].filter(vis);
  for (let i = 0; i < ctl.length; i++) for (let j = i + 1; j < ctl.length; j++) {
    const A = ctl[i], B = ctl[j]; if (A.contains(B) || B.contains(A)) continue;
    if (A.closest('.pop') !== B.closest('.pop')) continue;   // 뜨는 메뉴는 본문 위에 겹쳐 뜬다
    const a = A.getBoundingClientRect(), b = B.getBoundingClientRect();
    if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) out.push('겹침: ' + name(A) + ' / ' + name(B));
  }
  // 3) 단추·라벨의 글이 잘리지 않음
  for (const e of R.querySelectorAll('.btn, .bk-lbl, .bk-pl, .bk-title b')) if (vis(e) && e.scrollWidth > e.clientWidth + 1) out.push('글이 잘림: ' + name(e));
  // 4) 줄(막대·파일 줄·경로 줄)의 자식이 줄 밖으로 안 나감
  for (const row of R.querySelectorAll('.bk-bar, .pop > header, .bc-file, .bk-pathrow, .bk-title')) {
    if (!vis(row)) continue; const r = row.getBoundingClientRect();
    for (const k of row.children) { if (!vis(k)) continue; const c = k.getBoundingClientRect(); if (c.right > r.right + 0.5 || c.left < r.left - 0.5) out.push('줄 밖으로 나감: ' + name(k)); }
  }
  // 5) 표·상세·경계가 뿌리 안에서 서로 안 겹침(보이는 직계 자식끼리, 세로로 쌓임)
  const kids = [...R.children].filter((k) => vis(k) && !k.matches('.pop'));
  for (let i = 0; i < kids.length - 1; i++) { const a = kids[i].getBoundingClientRect(), b = kids[i + 1].getBoundingClientRect(); if (a.bottom > b.top + 0.5 && R.scrollHeight <= R.clientHeight + 1) out.push('칸이 겹침: ' + name(kids[i]) + ' / ' + name(kids[i + 1])); }
  // 6) 표 머리와 본문 열이 같은 자리
  for (const t of R.querySelectorAll('.bk-table')) { if (!vis(t)) continue; const hs = [...t.querySelectorAll('.bk-h')], cs = [...(t.querySelector('.bk-row')?.children || [])]; hs.forEach((h, i) => { if (cs[i] && Math.abs(h.getBoundingClientRect().left - cs[i].getBoundingClientRect().left) > 1) out.push('표 열 어긋남: ' + name(h)); }); }
  // 7) 뜨는 메뉴 — 창과 도구 칸 밖으로 안 나가고, 단추 바로 아래
  for (const p of R.querySelectorAll('.pop')) { if (!vis(p)) continue; const r = p.getBoundingClientRect(), b = R.querySelector('.pop-btn').getBoundingClientRect(); if (r.left < rr.left - 0.5 || r.right > rr.right + 0.5 || r.bottom > innerHeight + 0.5) out.push('뜨는 메뉴가 밖으로 나감'); if (r.top < b.bottom) out.push('뜨는 메뉴가 단추를 가림'); if (p.scrollWidth > p.clientWidth + 1) out.push('뜨는 메뉴 가로 넘침'); }
  // 8) 문서가 창보다 크지 않음
  const de = document.documentElement; if (de.scrollWidth > innerWidth + 1 || de.scrollHeight > innerHeight + 1) out.push('문서가 창보다 큼');
  return out;
})()`;

/**
 * 크롬을 띄워 시험 뼈대를 만든다.
 * opts: mocks = 더 싣을 모의 파일 · only = true 면 기본 모의 목록 없이 mocks 만(+mock_tauri.js) 싣는다 · prelude = 모의 앞에 붙일 글(window.__… 자료)
 *       route(req, res) = 정적 파일 앞에 끼울 처리기(true 를 돌려주면 처리한 것, 아니면 정적 파일로) · profilePrefix = 임시 크롬 폴더 접두
 */
export async function launch(chromePath, outDir, { mocks = [], only = false, prelude = "", route = null, profilePrefix = "drawbom-tool-" } = {}) {
  mkdirSync(outDir, { recursive: true });
  // 기본 화면에 다른 도구 탭(바로가기 등)도 뜨므로 있는 도구 모의는 모두 싣는다 — 안 실으면 그 도구의 명령이 거절돼 콘솔 오류가 난다.
  const ALL = ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "todo", "tags", "float", "conf"].map((k) => `mock_${k}.js`);
  const MOCK = (prelude ? prelude + "\n" : "") + ["mock_tauri.js", ...new Set([...(only ? [] : ALL), ...mocks])].filter((f) => existsSync(join(here, f))).map((f) => readFileSync(join(here, f), "utf8")).join("\n");
  let pass = 0, fail = 0;
  const check = (name, ok, detail = "") => { if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + String(detail).slice(0, 400) : "")); } };
  const server = createServer(async (req, res) => {
    if (route && (await route(req, res))) return;
    const p = decodeURIComponent(new URL(req.url, "http://x").pathname);
    const f = resolve(WEB, "." + (p === "/" ? "/index.html" : p));
    if (!f.startsWith(WEB) || !existsSync(f)) { res.writeHead(404); res.end("없음"); return; }
    res.writeHead(200, { "content-type": MIME[extname(f)] || "application/octet-stream" });
    res.end(readFileSync(f));
  });
  await new Promise((r) => server.listen(0, "127.0.0.1", r));
  const base = `http://127.0.0.1:${server.address().port}/`;
  const profile = mkdtempSync(join(tmpdir(), profilePrefix));
  process.on("exit", () => { try { proc.kill("SIGKILL"); } catch { /* 없거나 이미 끝남 */ } for (let i = 0; i < 10; i++) { try { rmSync(profile, { recursive: true, force: true }); } catch { /* 아래에서 다시 */ } Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 200); if (!existsSync(profile)) break; } spawn("sh", ["-c", `sleep 3; rm -rf "${profile}"`], { detached: true, stdio: "ignore" }).unref(); });   // 시험이 끝나면 임시 폴더를 지운다(R0650 — /tmp 는 메모리). 죽어 가는 크롬이 폴더를 다시 만들 수 있어 없어질 때까지 되풀이하고 3초 뒤 한 번 더 지운다
  const proc = spawn(chromePath, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--no-sandbox", "--disable-extensions", "--disable-sync", "--disable-gpu", "--hide-scrollbars", "--window-size=1360,860", "about:blank"], { stdio: ["ignore", "ignore", "pipe"] });
  const port = await new Promise((res, rej) => {
    let buf = "";
    proc.stderr.on("data", (b) => { buf += b; const m = buf.match(/DevTools listening on ws:\/\/127\.0\.0\.1:(\d+)\//); if (m) res(m[1]); });
    setTimeout(() => rej(new Error("크롬 디버깅 포트를 못 얻음")), 15000);
  });
  const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
  const A = await connect(targets.find((t) => t.type === "page").webSocketDebuggerUrl, outDir);
  await A.send("Page.addScriptToEvaluateOnNewDocument", { source: MOCK });

  async function open(query = "") { await A.send("Page.navigate", { url: base + query }); await A.waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300); }
  /** 도구 탭을 새로 연다(도구 모음에서 이름으로 고른다) */
  async function openTool(toolName) {
    await A.click(".head button[data-opener]");
    await A.clickText(".toolbox .tool-it", toolName);
    await A.waitFor(`document.querySelector('.tool-host:not([hidden]) [class*="t-"]')`, 4000);
    await sleep(350);
  }
  const audit = (name, root) => A.ev(toolAuditJs(root)).then((o) => check(`겹침·넘침 없음 — ${name}`, o.length === 0, o.join("; ")));
  /** 글자 크기(머리 줄 [글자 크기] 메뉴) */
  async function fontScale(pct) { await A.clickText(".head button", "글자 크기"); await A.clickText(".menu .mi", pct + "%"); await sleep(250); }
  const key = (k, mods = {}) => A.send("Input.dispatchKeyEvent", { type: "keyDown", key: k, code: mods.code || "Key" + k.toUpperCase(), windowsVirtualKeyCode: mods.vk || k.toUpperCase().charCodeAt(0), modifiers: (mods.ctrl ? 2 : 0) | (mods.shift ? 8 : 0) | (mods.alt ? 1 : 0), commands: [] }).then(() => A.send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: mods.code || "Key" + k.toUpperCase(), modifiers: (mods.ctrl ? 2 : 0) | (mods.shift ? 8 : 0) }));
  /** 포커스가 입력칸이 아닌 채로 키 이벤트를 문서에 보낸다(Ctrl+Z 같은 단축키) */
  const hot = (k, mods = {}) => A.ev(`document.activeElement && document.activeElement.blur && document.activeElement.blur(), document.dispatchEvent(new KeyboardEvent('keydown', { key: ${JSON.stringify(k)}, ctrlKey: ${!!mods.ctrl}, shiftKey: ${!!mods.shift}, bubbles: true, cancelable: true })), true`);
  async function finish() {
    const errs = A.consoleErrors.filter((e) => !/favicon/.test(e));
    check("콘솔 오류 없음", errs.length === 0, errs.join(" | "));
    A.close(); proc.kill(); server.close();
    console.log(`\n${pass} 통과, ${fail} 실패`);
    process.exit(fail ? 1 : 0);
  }
  /** 끝맺음을 시험이 직접 할 때(결과 글·종료 코드) — 크롬과 서버만 닫는다 */
  const close = () => { A.close(); try { proc.kill(); } catch { /* 이미 닫힘 */ } server.close(); };
  return { A, base, open, openTool, audit, fontScale, key, hot, check, finish, close, sleep, results: () => ({ pass, fail }) };
}
