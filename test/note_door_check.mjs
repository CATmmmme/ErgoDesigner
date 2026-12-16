// 껍데기 설정 문 시험(R0746 결함 찾기 2회차 1) — 노트 탭이 볼트를 여는 도중(S.vault 직후 __ergoCommandsChanged) 껍데기가 기다리던 설정 문(__ergoRun('settings'))을 실행하면
// 설정 창이 볼트 app.json 을 읽기 전 기본값으로 뜨는지, 저장하면 볼트 값을 덮는지. 껍데기 eval 왕복은 setTimeout 3ms 로 흉내.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, mkdirSync, readFileSync, existsSync } from "node:fs";
import { join, resolve, extname } from "node:path";
// 실행: node test/note_door_check.mjs <chrome> <출력 폴더>
import assert from "node:assert/strict";
const WT = resolve(new URL("..", import.meta.url).pathname), [CHROME, OUT] = process.argv.slice(2);
if (!CHROME || !OUT) { console.error("쓰는 법: node test/note_door_check.mjs <chrome> <출력 폴더>"); process.exit(2); }
mkdirSync(OUT + "/home", { recursive: true });
const { connect, sleep } = await import(WT + "/apps/hub/tests/web/cdp.mjs");
const WEB = resolve(WT, "apps/note/web");
const MIME = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".mjs": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".svg": "image/svg+xml", ".json": "application/json", ".wasm": "application/wasm", ".woff2": "font/woff2" };
const server = createServer((req, res) => { let p = decodeURIComponent(new URL(req.url, "http://x").pathname); if (p.endsWith("/")) p += "index.html"; const f = resolve(WEB, "." + p); if (!f.startsWith(WEB) || !existsSync(f)) { res.writeHead(404); res.end(); return; } res.writeHead(200, { "content-type": MIME[extname(f)] || "application/octet-stream" }); res.end(readFileSync(f)); });
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}/`;
const profile = mkdtempSync(join(OUT, "prof-"));
const proc = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--no-sandbox", "--disable-gpu", "about:blank"], { env: { ...process.env, HOME: OUT + "/home" } });
const port = await new Promise((res) => { let b = ""; proc.stderr.on("data", (d) => { b += d; const m = b.match(/127\.0\.0\.1:(\d+)\//); if (m) res(m[1]); }); });
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const A = await connect(targets.find((t) => t.type === "page").webSocketDebuggerUrl, OUT);
const out = {};
try {
  await A.size(1400, 900);
  await A.send("Page.navigate", { url: base });
  out.start = await A.waitFor(`document.querySelector(".start")`, 15000);
  await A.ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await A.waitFor(`document.querySelector(".dialog .btn.primary")`, 5000);
  await A.ev(`document.querySelector(".dialog .btn.primary").click()`);
  out.opened = await A.waitFor(`document.querySelector(".shell .doc-title")`, 15000);
  // 볼트 설정: 새 노트 폴더·숨긴 폴더 보이기를 기본과 다르게
  await A.ev(`(async () => { const S = window.__odyssey.S; await S.vault.writeText(".odyssey/app.json", JSON.stringify({ defaultMode: "source", newNoteFolder: "받은함", showHidden: true, bookmarks: [] })); return 1; })()`);
  // 껍데기 흉내: 설정 명령이 알려지는 순간 기다리던 문을 한 번 실행(eval 왕복 3ms)
  await A.send("Page.addScriptToEvaluateOnNewDocument", { source: `window.__ergoCommandsChanged = () => { try { const l = (window.__ergoCommands && window.__ergoCommands()) || []; if (l.some((c) => c.id === 'settings') && !window.__ran) { const v = window.__odyssey.S.vault; window.__hook = { folder: window.__odyssey.S.settings.newNoteFolder, stack: new Error().stack.split(String.fromCharCode(10)).slice(1,5).join(' | '), keys: Object.getOwnPropertyNames(Object.getPrototypeOf(v)).join(',') }; window.__wrapped = []; for (const k of ['list', 'read', 'readText', 'readTexts', 'readRange', 'stat']) { if (typeof v[k] !== 'function') continue; const f = v[k].bind(v); window.__wrapped.push(k); v[k] = async (...a) => { await new Promise((r) => setTimeout(r, 5)); return f(...a); }; } window.__ran = performance.now(); setTimeout(() => { window.__atRun = { folder: window.__odyssey && window.__odyssey.S.settings.newNoteFolder, t: performance.now() }; window.__ergoRun("settings"); }, 3); } } catch (e) { window.__err = String(e); } };` });
  await A.send("Page.navigate", { url: base });
  out.dialog = await A.waitFor(`document.querySelector(".dialog.settings")`, 15000);
  out.loaded = await A.waitFor(`window.__odyssey && window.__odyssey.S.settings.newNoteFolder === "받은함"`, 8000);
  out.dialogFolder = await A.ev(`(() => { const i = [...document.querySelectorAll(".dialog.settings input")].find((x) => x.placeholder === "비우면 볼트 맨 위"); return i ? i.value : null; })()`);
  out.dialogHidden = await A.ev(`document.querySelector(".dialog.settings .set-show-hidden")?.checked ?? null`);
  // 다른 칸 하나만 바꾸고 저장
  await A.ev(`(() => { const s = document.querySelector(".dialog.settings .set-live-preview"); s.click(); return 1; })()`);
  await sleep(200);
  await A.ev(`document.querySelector(".dialog.settings .dialog-foot .btn.primary").click()`);
  await sleep(800);
  out.saved = await A.ev(`(async () => JSON.parse(await window.__odyssey.S.vault.readText(".odyssey/app.json")))()`);
  assert.equal(out.dialog, true, "설정 문이 설정 창을 연다");
  assert.equal(out.dialogFolder, "받은함", "창에 볼트 값(새 노트 폴더)이 보인다 — 읽기 전에 기본값으로 뜨지 않는다");
  assert.equal(out.dialogHidden, true, "숨긴 폴더 보이기도 볼트 값");
  assert.equal(out.saved.defaultMode, "source", "저장해도 볼트의 다른 값이 그대로다");
  assert.equal(out.saved.newNoteFolder, "받은함");
  assert.equal(out.saved.showHidden, true);
  // 시작 화면(볼트 없음)에서 문을 누르면 조용히 기다리지 않고 안내한다
  await A.ev(`localStorage.removeItem("odyssey.lastVault")`);
  await A.send("Page.navigate", { url: base });
  assert.ok(await A.waitFor(`document.querySelector(".start") && typeof window.__ergoCommands === "function"`, 15000), "시작 화면");
  assert.deepEqual(await A.ev(`window.__ergoCommands().map((c) => c.id)`), ["settings"], "시작 화면은 설정 문만 알린다");
  await A.ev(`window.__ergoRun("settings")`); await sleep(300);
  assert.ok((await A.ev(`document.body.innerText`)).includes("먼저 볼트를 여세요"), "안내가 뜬다");
  // R0746 나2 2단계: 껍데기 설정 탭에 값을 알리고 받는 손잡이 — 시작 화면(볼트 없음)에서는 줄이 없고 값도 안 받는다 · 볼트가 열리면 줄이 생기고 바로 저장한다 · 보류(hold)면 두 칸이 꺼지고 거절한다
  await A.send("Page.addScriptToEvaluateOnNewDocument", { source: `window.__ergo = { id: 'tab-note', invoke: async () => null, report(k) { (window.__reports ||= []).push(k); } };` });
  await A.send("Page.navigate", { url: base });
  assert.ok(await A.waitFor(`document.querySelector(".start") && typeof window.__ergoSettings === "function"`, 15000), "껍데기 안 시작 화면");
  const idle = await A.ev(`window.__ergoSettings()`);
  assert.equal(idle.ready, false, "볼트 없는 시작 화면은 준비 전"); assert.equal((idle.rows || []).length, 0);
  await A.ev(`window.__ergoSetSetting("live", false)`); await sleep(200);
  assert.equal(await A.ev(`window.__ergoSettings().notice?.level`), "error", "준비 전 값은 거절하고 알린다");
  await A.ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await A.waitFor(`document.querySelector(".dialog .btn.primary")`, 5000);
  await A.ev(`document.querySelector(".dialog .btn.primary").click()`);
  await A.waitFor(`document.querySelector(".shell .doc-title")`, 15000);
  await sleep(500);
  const ready = await A.ev(`(() => { const s = window.__ergoSettings(); return { ready: s.ready, ids: (s.rows || []).map((r) => r.id), card: s.rows?.find((r) => r.id === "card")?.disabled || false }; })()`);
  assert.equal(ready.ready, true); assert.ok(ready.ids.includes("card") && ready.ids.includes("rawEdit"));
  assert.ok(ready.ids.includes("live") && ready.ids.includes("tpl") && ready.ids.includes("graph"));
  await A.ev(`window.__ergoSetSetting("live", false)`); await sleep(500);
  const live = await A.ev(`(async () => ({ mem: window.__odyssey.S.settings.livePreview, disk: JSON.parse(await window.__odyssey.S.vault.readText(".odyssey/app.json")).livePreview, row: window.__ergoSettings().rows.find((r) => r.id === "live").value }))()`);
  assert.deepEqual(live, { mem: false, disk: false, row: false }, "바꾼 값이 메모리·볼트 파일·다시 알린 줄에 모두 반영");
  await A.ev(`window.__ergoSetSetting("card", 33)`); await sleep(300);
  assert.equal(await A.ev(`localStorage.getItem("odyssey.card")`), "33", "카드 바탕은 같은 열쇠(odyssey.card)에 저장");
  // 결함 찾기 1회차 3: 앱 안 어디서 바꿔도(팔레트 '원문 수정 켜기' 도 setRawEditPref 를 부른다) 설정 탭에 알린다
  await A.ev(`window.__pushed = 0; window.__ergoSettingsChanged = () => { window.__pushed += 1; }; window.__odyssey.setRawEditPref(true)`); await sleep(100);
  assert.deepEqual(await A.ev(`[window.__pushed, localStorage.getItem("odyssey.rawEdit"), window.__ergoSettings().rows.find((r) => r.id === "rawEdit").value]`), [1, "1", true], "원문 수정을 앱 안에서 바꾸면 설정 탭에 알리고 줄 값이 따라온다");
  await A.ev(`window.__odyssey.setRawEditPref(false); localStorage.removeItem("odyssey.rawEdit")`);
  await A.ev(`window.__ergoSettingsMode = "hold"; localStorage.setItem("odyssey.card", "44")`);
  assert.equal(await A.ev(`window.__ergoSettings().rows.find((r) => r.id === "card").disabled`), true, "hold 에서는 카드 바탕 줄이 꺼진다");
  await A.ev(`window.__ergoSetSetting("card", 5); window.__ergoSetSetting("rawEdit", true)`); await sleep(300);
  assert.deepEqual(await A.ev(`[localStorage.getItem("odyssey.card"), localStorage.getItem("odyssey.rawEdit")]`), ["44", null], "hold 에서는 두 칸에 아무것도 안 쓴다");
  // 설정 문(설정 탭 안): 이 앱 안 창이 아니라 설정 탭을 연다
  await A.ev(`window.__reports = []; window.__ergoRun("settings")`); await sleep(300);
  assert.deepEqual(await A.ev(`[window.__reports.includes("settings_open"), !!document.querySelector(".dialog.settings")]`), [true, false], "탭 안 설정 문은 settings_open 보고, 노트 안 창은 안 뜸");
  console.log("note_door_check: 통과");
} catch (e) { console.error(JSON.stringify(out)); console.error(e.message); process.exitCode = 1; }
finally { A.close(); proc.kill(); server.close(); setTimeout(() => process.exit(process.exitCode || 0), 100); }
