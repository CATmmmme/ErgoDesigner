// 폰 껍데기(shell/web/phone.html)를 360dp 폭 헤드리스 크롬에 띄워 설정 화면과 안드로이드 뒤로 가기를 재는 시험(R0748 폰 2단계).
// 실행: node test/phone_web_check.mjs <chrome> <출력 폴더> [웹 폴더(기본 shell/web)]   (Chrome for Testing — apps/hub/tests/web 과 같다)
// 가짜: Tauri(`__TAURI__`·`__TAURI_INTERNALS__`)는 모든 프레임에 가짜로 세우고(실제 Rust 대신 phone_look·phone_settings_report·phone_setting_check·ergo-theme-set 을 흉내), 노트·패드·허브 화면은 시험이 만든 작은 가짜 쪽(설정 줄·안쪽 뒤로·대화상자)이다.
// 진짜: phone.html·phone.js·phone-ipc-shim.js·phone-settings.*·ui/*·theme.css 는 shell/web 의 것 그대로 — 그래서 웹 폴더 인자로 옛 판(807ead92)을 주면 같은 시험이 어디서 깨지는지 본다.
// 본다: ① 설정 화면 가로 넘침 없음·눌리는 곳 모두 44px 이상(갈래마다) ② 테마 고르면 phone_theme_set → 껍데기·설정 화면이 따라 바뀜 ③ 앱이 알린 줄이 그려지고 값이 앱의 __ergoSetSetting 까지(phone_setting_check 를 거쳐), 거절은 알림
// ④ 허브 시계·창 줄은 빠지고 까닭 한 줄 ⑤ 안 열린 앱은 보이지 않게 열려 줄을 불러오고(크기 유지) 그 탭을 누르면 보임 ⑥ 앱 안 [설정](settings_open)이 그 앱 갈래로 ⑦ 뒤로 가기 순서(안쪽 뒤로·대화상자→앞 탭→종료 안내→종료)
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { mkdtempSync, mkdirSync, readFileSync, existsSync } from "node:fs";
import { join, resolve, extname } from "node:path";
const [CHROME, OUT, WEBARG] = process.argv.slice(2);
if (!CHROME || !OUT) { console.error("쓰는 법: node test/phone_web_check.mjs <chrome> <출력 폴더> [웹 폴더]"); process.exit(2); }
mkdirSync(OUT + "/home", { recursive: true });
const ROOT = resolve(new URL("..", import.meta.url).pathname);
const { connect, sleep } = await import(ROOT + "/apps/hub/tests/web/cdp.mjs");
const WEB = resolve(WEBARG || join(ROOT, "shell/web"));
const MIME = { ".html": "text/html; charset=utf-8", ".js": "text/javascript; charset=utf-8", ".css": "text/css; charset=utf-8", ".svg": "image/svg+xml" };

// ---- 가짜 앱 화면(노트·패드·허브) — 설정 줄·안쪽 뒤로·대화상자만 흉내 ---------------------------------------
const sw = ["#5b8def", "#e5a13b", "#4fb286"];
const ROWS = {
  note: [
    { id: "wrap", group: "글자", name: "줄 바꿈", type: "switch", value: true },
    { id: "accent", group: "색", name: "대표색", type: "color", swatches: sw, value: sw[0], reset: true },
    { id: "sort", group: "목록", name: "정렬", type: "choice", options: [{ value: "a", label: "이름" }, { value: "b", label: "날짜" }], value: "a" },
    { id: "syncpane", group: "동기화", name: "노트 동기화", type: "action", label: "동기화 칸 열기" },
  ],
  pad: [
    { id: "title", group: "문서", name: "기본 제목", type: "text", value: "새 문서" },
    { id: "unit", group: "문서", name: "단위", type: "choice", options: ["mm", "cm", "m", "in"].map((v) => ({ value: v, label: v })), value: "mm" },
  ],
  hub: [
    { id: "accent", group: "색", name: "대표색", type: "color", swatches: sw, value: sw[1], reset: true },
    { id: "alarm_sound", group: "알람", name: "알람 소리", type: "switch", value: true },
    { id: "act_fullscreen", group: "창·알림", name: "전체화면", type: "action", label: "전환" },
    { id: "clock_color", group: "시계 색", name: "시계 글자색", type: "color", swatches: sw, value: sw[2] },
    { id: "clock_shape", group: "시계 모양·표시", name: "시계 모양", type: "choice", options: [{ value: "d", label: "디지털" }, { value: "a", label: "아날로그" }], value: "d" },
    { id: "desk_scale", group: "바탕화면 시계", name: "시계 크기", type: "number", min: 0.5, max: 2, step: 0.1, mul: 100, unit: "%", value: 1 },
    { id: "act_io", group: "자료", name: "내보내기·가져오기", type: "action", label: "열기" },
  ],
};
const stub = (app) => `<!doctype html><meta charset="utf-8"><title>${app}</title><body style="margin:0;background:#202327;color:#ddd;font:15px sans-serif"><h1>${app} 가짜 화면</h1><button id="b">단추</button>
<script>
window.__esc = 0; window.__set = []; window.__inner = 0; window.__throwBack = false;
document.addEventListener("keydown", (e) => { if (e.key === "Escape") { window.__esc++; const d = document.getElementById("dlg"); if (d) { d.remove(); e.preventDefault(); } } });
window.__openDialog = () => { const d = document.createElement("div"); d.id = "dlg"; d.setAttribute("role", "dialog"); d.style.cssText = "position:fixed;inset:40px;background:#444"; d.textContent = "대화상자"; document.body.append(d); };
window.__ergoSettings = () => ({ ready: true, why: "", notice: null, rows: ${JSON.stringify(ROWS[app])}.map((r) => (window.__vals && r.id in window.__vals ? { ...r, value: window.__vals[r.id] } : r)) });
window.__ergoSetSetting = (id, v) => { window.__set.push([id, v]); (window.__vals ||= {})[id] = v; window.__ergoSettingsChanged && window.__ergoSettingsChanged(); };
${app === "note" ? 'window.__massStop = false; window.__showSync = 0; window.__ergoNoteSyncState = () => ({ on: true, massStop: window.__massStop, syncing: false, last: 0 }); window.__ergoShowSyncPane = () => { window.__showSync++; };' : ""}
${app === "note" ? 'window.__ergoBack = () => { if (window.__throwBack) throw new Error("x"); if (window.__inner > 0) { window.__inner--; return true; } return window.__ergoDefaultBack ? false : false; };' : ""}
${app === "hub" ? 'window.__ergoBack = () => { throw new Error("앱이 던짐"); }; setTimeout(() => { const d = document.createElement("div"); d.id = "ask"; d.setAttribute("role", "dialog"); d.style.cssText = "position:fixed;inset:80px 20px;background:#555"; const i = document.createElement("input"); i.id = "askin"; d.append("복구 질문", i); document.body.append(d); i.focus(); }, 250);' : ""}
${app === "pad" ? 'document.addEventListener("keydown", (e) => { if (e.key === "Escape" && document.getElementById("pdlg")) { document.getElementById("pdlg").remove(); } }); window.__openLooseDialog = () => { const d = document.createElement("div"); d.id = "pdlg"; d.setAttribute("role", "dialog"); d.style.cssText = "position:fixed;inset:40px;background:#444"; document.body.append(d); };' : ""}
</script>`;
const server = createServer((req, res) => {
  const p = decodeURIComponent(new URL(req.url, "http://x").pathname);
  const m = /^\/(note|pad|hub)\/index\.html$/.exec(p);
  if (m) { res.writeHead(200, { "content-type": MIME[".html"] }); res.end(stub(m[1])); return; }
  if (p.startsWith("/hubreal/")) { // 진짜 허브 화면 코드(apps/hub/web) — 허브 안 설정 창의 쪽 목록만 본다
    const hf = resolve(ROOT, "apps/hub/web", "." + p.slice("/hubreal".length));
    if (!hf.startsWith(resolve(ROOT, "apps/hub/web")) || !existsSync(hf)) { res.writeHead(404); res.end("없음"); return; }
    res.writeHead(200, { "content-type": MIME[extname(hf)] || "application/octet-stream" }); res.end(readFileSync(hf)); return;
  }
  const f = resolve(WEB, "." + p);
  if (!f.startsWith(WEB) || !existsSync(f) || p.startsWith("/note/") || p.startsWith("/pad/") || p.startsWith("/hub/")) { res.writeHead(404); res.end("없음"); return; }
  res.writeHead(200, { "content-type": MIME[extname(f)] || "application/octet-stream" }); res.end(readFileSync(f));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}/`;
const profile = mkdtempSync(join(OUT, "prof-"));
const proc = spawn(CHROME, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--no-sandbox", "--disable-gpu", "about:blank"], { env: { ...process.env, HOME: OUT + "/home", XDG_CONFIG_HOME: OUT + "/home/.config", XDG_DATA_HOME: OUT + "/home/.local/share", XDG_CACHE_HOME: OUT + "/home/.cache" } });
const port = await new Promise((res) => { let b = ""; proc.stderr.on("data", (d) => { b += d; const m = b.match(/127\.0\.0\.1:(\d+)\//); if (m) res(m[1]); }); });
const targets = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
const A = await connect(targets.find((t) => t.type === "page").webSocketDebuggerUrl, OUT);

// 가짜 Tauri — 모든 프레임에 같은 것을 세우고 실제 호출은 맨 위 문서의 `__mock` 이 받는다
const MOCK = `(() => {
  const top = window.top;
  window.__TAURI_INTERNALS__ = { invoke: (c, a) => top.__mock(c, a) };
  if (window !== top) return;
  const L = {}; top.__calls = []; top.__theme = "dark"; top.__reject = null; top.__sync = { configured: false };
  top.__mock = (c, a) => {
    top.__calls.push([c, a]);
    switch (c) {
      case "phone_look": return Promise.resolve({ theme: top.__theme, vars: {} });
      case "phone_settings_report": return Promise.resolve({ ready: !!a.data.ready, why: a.data.why || "", notice: a.data.notice || null, rows: a.data.rows || [] });
      case "sync_state": return Promise.resolve(top.__sync);
      case "sync_connect": top.__sync = { configured: true, url: a.url, name: a.name, areas: { hub_todo: true, hub_settings: false, note: true, pad_docs: true, pad_lib: false, settings: true }, auto: true, last: null, pad: { docs: "/v/패드", docs_ok: true, lib_ok: true } }; return Promise.resolve({ ...top.__sync, old_sync_result: "none", first_sync_error: null });
      case "sync_set": top.__sync = { ...top.__sync, areas: { ...top.__sync.areas, ...a.values } }; return Promise.resolve(top.__sync);
      case "sync_link": return Promise.resolve({ linked: false, reason: "not_connected" });
      case "phone_setting_check": return top.__reject === a.id ? Promise.reject("그 값은 받을 수 없어요") : Promise.resolve(a.value);
      default: return Promise.resolve(null);
    }
  };
  window.__TAURI__ = {
    core: { invoke: (c, a) => top.__mock(c, a) },
    event: {
      listen: (n, f) => { (L[n] ||= []).push(f); return Promise.resolve(() => {}); },
      emit: (n, p) => { top.__calls.push(["emit:" + n, p]); if (n === "ergo-theme-set") { top.__theme = p.theme; for (const f of L["phone-look"] || []) f({ payload: { look: { theme: p.theme, vars: {} }, failed: [], note: null } }); } return Promise.resolve(); },
    },
  };
})();`;
const results = [];
const step = async (name, fn) => { try { await fn(); results.push([name, true]); console.log("ok", name); } catch (e) { results.push([name, false, String(e.message || e).split("\n")[0]]); console.log("실패", name, "—", String(e.message || e).split("\n")[0]); } };
const eq = (a, b, m) => { if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${m}: ${JSON.stringify(a)} ≠ ${JSON.stringify(b)}`); };
const yes = (v, m) => { if (!v) throw new Error(m); };
const F = (id) => `document.getElementById('frame-${id}')`;
const SD = `${F("settings")}.contentDocument`;
const calls = () => A.ev("window.__calls.slice()");

let injected = false;
async function load() {
  if (!injected) { injected = true; for (const src of [MOCK, readFileSync(join(WEB, "phone-ipc-shim.js"), "utf8")]) await A.send("Page.addScriptToEvaluateOnNewDocument", { source: src }); }
  await A.size(360, 740);
  await A.send("Page.navigate", { url: base + "phone.html" });
  yes(await A.waitFor(`!!window.__phone && window.__phone.frames.has('note') && !!${F("note")}.contentDocument && !!${F("note")}.contentWindow.__ergoSettings`, 8000), "껍데기·노트 가짜 화면이 안 뜸");
  await sleep(300);
}
const tab = (id) => A.ev(`document.querySelector('#bar [data-id=${id}]').click()`).then(() => sleep(250));
const cat = (id) => A.ev(`${SD}.querySelector('#set-cats [data-cat=${id}]').click()`).then(() => sleep(200));
/** 지금 보이는 조작 요소의 눌리는 크기(라디오·스위치는 바깥 여백까지) 가운데 44 미만 */
const small = () => A.ev(`(() => {
  const d = ${SD}, out = [];
  for (const e of d.querySelectorAll('button, input, select, textarea')) {
    if (e.type === 'hidden' || !e.getClientRects().length) continue;
    const s = d.defaultView.getComputedStyle(e); if (s.visibility === 'hidden') continue;
    const r = e.getBoundingClientRect(); const mg = (k) => parseFloat(s['margin' + k]) || 0;
    const rounded = e.type === 'radio' || e.type === 'checkbox';
    const w = r.width + (rounded ? mg('Left') + mg('Right') : 0), h = r.height + (rounded ? mg('Top') + mg('Bottom') : 0);
    if (Math.min(w, h) < 43.9) out.push((e.id || e.className || e.tagName) + ' ' + e.type + ' ' + w.toFixed(1) + 'x' + h.toFixed(1));
  }
  return out;
})()`);
const overflow = () => A.ev(`(() => { const d = ${SD}, m = d.querySelector('main'); return { doc: d.documentElement.scrollWidth, win: d.defaultView.innerWidth, main: m.scrollWidth, mainClient: m.clientWidth }; })()`);

try {
  await load();
  await step("설정 탭을 누르면 설정 화면이 뜬다(준비 중 칸이 아니다)", async () => {
    await tab("settings");
    yes(await A.waitFor(`!!${SD}.getElementById('set-cats')?.children.length`, 5000), "설정 화면이 안 뜸");
    eq(await A.ev(`document.getElementById('prep') === null`), true, "준비 중 칸이 남음");
    eq(await A.ev(`[...${SD}.querySelectorAll('#set-cats button')].map((b) => b.textContent)`), ["공통", "동기화", "노트", "패드", "허브"], "갈래");
  });
  await step("공통 갈래: 가로 넘침 없음·눌리는 곳 44px 이상", async () => {
    const o = await overflow(); yes(o.doc <= o.win && o.main <= o.mainClient, "가로 넘침 " + JSON.stringify(o));
    eq(await small(), [], "44px 미만");
  });
  await A.shot("settings-common-dark");

  await step("노트 갈래: 앱이 알린 줄이 그려지고 가로 넘침 없음·44px 이상", async () => {
    await cat("note");
    yes(await A.waitFor(`${SD}.querySelectorAll('#app-note .ar-row').length >= 3`, 6000), "노트 줄이 안 그려짐");
    yes(!(await A.ev(`!![...${SD}.querySelectorAll('#app-note .ar-name')].find((n) => n.textContent === '노트 동기화')`)), "폰에서 뺄 줄(노트 동기화)이 그려져 있다");
    yes((await A.ev(`${SD}.querySelector('#app-note').textContent`)).includes("폰에서 뺀 줄 — 노트 동기화"), "빠진 까닭 글");
    const o = await overflow(); yes(o.doc <= o.win && o.main <= o.mainClient, "가로 넘침 " + JSON.stringify(o));
    eq(await small(), [], "44px 미만");
  });
  await A.shot("settings-note-dark");
  await step("스위치를 바꾸면 phone_setting_check 를 거쳐 앱의 __ergoSetSetting 까지 간다", async () => {
    await A.ev(`(() => { const c = ${SD}.querySelector('#app-note input.ar-switch'); c.checked = false; c.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    yes(await A.waitFor(`${F("note")}.contentWindow.__set.length === 1`, 3000), "앱까지 안 감");
    eq(await A.ev(`${F("note")}.contentWindow.__set`), [["wrap", false]], "앱이 받은 값");
    yes((await calls()).some(([c, a]) => c === "phone_setting_check" && a.tab === "note" && a.id === "wrap" && a.value === false), "phone_setting_check 를 안 거침");
  });
  await step("대표색 견본을 누르면 그 색이, [기본값]은 null 이 간다 · 그리기·갱신만으로는 값을 안 보낸다", async () => {
    const before = await A.ev(`${F("note")}.contentWindow.__set.length`);
    await A.ev(`${SD}.querySelectorAll('#app-note .ar-swatch')[1].click()`); await sleep(250);
    await A.ev(`${SD}.querySelector('#app-note .ar-reset').click()`); await sleep(250);
    const got = await A.ev(`${F("note")}.contentWindow.__set.slice(${before})`);
    eq(got, [["accent", "#e5a13b"], ["accent", null]], "견본 → 색, [기본값] → null");
    const n = await A.ev(`${F("note")}.contentWindow.__set.length`);
    await A.ev(`${F("note")}.contentWindow.__ergoSettingsChanged()`); await sleep(400);
    eq(await A.ev(`${F("note")}.contentWindow.__set.length`), n, "다시 알리기만으로 값이 갔다");
  });
  await step("앱이 거절한 값은 알림이 뜨고 칸이 앱 값으로 돌아간다", async () => {
    await A.ev(`window.__reject = 'wrap'`);
    const n = await A.ev(`${F("note")}.contentWindow.__set.length`);
    await A.ev(`(() => { const c = ${SD}.querySelector('#app-note input.ar-switch'); c.checked = !c.checked; c.dispatchEvent(new Event('change', { bubbles: true })); })()`);
    await sleep(500);
    eq(await A.ev(`${F("note")}.contentWindow.__set.length`), n, "거절됐는데 앱에 감");
    yes(await A.ev(`!!${SD}.querySelector('.toast, [role=alert], [role=status]:not(.muted)') && ${SD}.body.textContent.includes('받을 수 없어요')`), "알림이 안 뜸");
    await A.ev(`window.__reject = null`);
  });

  await step("허브: 안 열렸던 앱이 보이지 않게 열려 줄을 불러오고(크기 유지) 시계·창 줄은 빠지고 까닭 한 줄", async () => {
    eq(await A.ev(`window.__phone.frames.has('hub')`), false, "시작 전 허브 탭이 이미 있음");
    await A.ev(`${SD}.getElementById('set-search').focus()`); // 설정 화면의 칸에 키보드가 있다 — 보이지 않게 열린 허브가 질문을 띄워도(가짜 허브는 250ms 뒤 입력 칸에 초점) 뺏지 못해야 한다
    await cat("hub");
    yes(await A.waitFor(`${SD}.querySelectorAll('#app-hub .ar-row').length >= 1`, 8000), "허브 줄이 안 그려짐");
    await sleep(700);
    eq(await A.ev(`document.activeElement.id`), "frame-settings", "초점이 설정 화면에서 빠져나감(숨은 허브가 가져감)");
    eq(await A.ev(`${SD}.activeElement.id`), "set-search", "설정 화면의 칸에서 초점이 빠짐");
    eq(await A.ev(`${F("hub")}.inert`), true, "보이지 않는 허브가 inert 가 아님");
    eq(await A.ev(`${F("hub")}.contentDocument.getElementById('ask') !== null`), true, "가짜 허브 질문이 안 떴다(시험 준비)");
    const pre = await A.ev(`(() => { const f = ${F("hub")}, r = f.getBoundingClientRect(); return { cls: f.className, vis: getComputedStyle(f).visibility, w: Math.round(r.width), h: Math.round(r.height) }; })()`);
    eq(pre.cls, "pre", "보이지 않는 열기 표시"); eq(pre.vis, "hidden", "보이지 않음");
    yes(pre.w >= 359 && pre.h > 500, "숨은 채 크기가 줄었다 " + JSON.stringify(pre));
    const ids = await A.ev(`[...${SD}.querySelectorAll('#app-hub .ar-row')].map((r) => r.querySelector('[aria-labelledby],[aria-label]')?.getAttribute('aria-label') || r.textContent.slice(0, 12))`);
    const text = await A.ev(`${SD}.querySelector('#app-hub').textContent`);
    for (const gone of ["시계 글자색", "시계 모양", "시계 크기", "알림 영역", "전체화면", "내보내기"]) yes(!text.includes(gone) || text.includes("폰에서 뺀 줄"), "빠져야 할 줄: " + gone);
    yes(!(await A.ev(`!![...${SD}.querySelectorAll('#app-hub .ar-name')].find((n) => /^(시계 글자색|시계 모양|시계 크기|알림 영역 아이콘 보이기|전체화면|내보내기·가져오기)$/.test(n.textContent))`)), "빠져야 할 줄이 그려져 있다");
    yes(await A.ev(`!![...${SD}.querySelectorAll('#app-hub .ar-name')].find((n) => n.textContent === '알람 소리')`), "남아야 할 줄(알람 소리)이 없다");
    eq(await A.ev(`${SD}.querySelectorAll('#app-hub .app-notes p').length`), 3, "까닭 줄 수");
    yes(text.includes("폰에서 뺀 줄 — 시계"), "까닭 글"); void ids;
    const o = await overflow(); yes(o.doc <= o.win && o.main <= o.mainClient, "가로 넘침 " + JSON.stringify(o));
    eq(await small(), [], "44px 미만");
  });
  await A.shot("settings-hub-dark");
  await step("허브 탭을 누르면 숨은 표시가 풀리고 제 크기로 보인다", async () => {
    await tab("hub");
    const r = await A.ev(`(() => { const f = ${F("hub")}, b = f.getBoundingClientRect(); return { cls: f.className, hidden: f.hidden, vis: getComputedStyle(f).visibility, w: Math.round(b.width), h: Math.round(b.height) }; })()`);
    eq([r.cls, r.hidden, r.vis], ["", false, "visible"], "보임 상태"); yes(r.w >= 359 && r.h > 500, "크기 " + JSON.stringify(r));
    eq(await A.ev(`${F("hub")}.inert`), false, "보인 뒤에도 inert");
    await sleep(150);
    const q = await A.ev(`(() => { const d = ${F("hub")}.contentDocument, a = d.getElementById('ask'), b = a.getBoundingClientRect(); return { w: Math.round(b.width), h: Math.round(b.height), act: d.activeElement.id }; })()`);
    yes(q.w > 200 && q.h > 100, "숨었다 나온 질문이 제 크기로 안 보임 " + JSON.stringify(q)); eq(q.act, "askin", "보이면 질문 칸에 초점");
  });
  await step("패드 갈래: 입력·목록 칸도 44px 이상", async () => {
    await tab("settings"); await cat("pad");
    yes(await A.waitFor(`${SD}.querySelectorAll('#app-pad .ar-row').length >= 2`, 8000), "패드 줄이 안 그려짐");
    eq(await small(), [], "44px 미만");
  });

  await step("테마: 밝게를 고르면 phone_theme_set → 껍데기·설정 화면이 밝게 바뀌고 어둡게로 되돌아온다", async () => {
    await cat("common");
    eq(await A.ev(`${SD}.querySelector('#theme-row input[type=radio]:checked')?.value`), "dark", "처음 테마");
    await A.ev(`${SD}.querySelector('#theme-row input[type=radio][value=light]').click()`);
    yes(await A.waitFor(`document.documentElement.dataset.theme === 'light' && ${SD}.documentElement.dataset.theme === 'light'`, 3000), "밝게로 안 바뀜");
    yes((await calls()).some(([c, a]) => c === "emit:ergo-theme-set" && a.theme === "light"), "테마 알림이 안 갔다");
    eq(await A.ev(`${SD}.querySelector('#theme-row input[type=radio]:checked')?.value`), "light", "칸이 따라옴");
    await A.shot("settings-common-light");
    await cat("hub"); await A.shot("settings-hub-light"); await cat("common");
    await A.ev(`${SD}.querySelector('#theme-row input[type=radio][value=dark]').click()`);
    yes(await A.waitFor(`document.documentElement.dataset.theme === 'dark' && ${SD}.documentElement.dataset.theme === 'dark'`, 3000), "어둡게로 안 돌아옴");
  });
  await step("다른 곳에서 테마가 바뀌어도(phone-look) 설정 화면의 칸이 따라온다", async () => {
    await A.ev(`window.__TAURI__.event.emit('ergo-theme-set', { app: 'note', theme: 'light' })`); await sleep(300);
    eq(await A.ev(`${SD}.querySelector('#theme-row input[type=radio]:checked')?.value`), "light", "칸");
    await A.ev(`window.__TAURI__.event.emit('ergo-theme-set', { app: 'note', theme: 'dark' })`); await sleep(300);
  });

  await step("앱 안 [설정](settings_open)은 그 앱 갈래로 간다 — 노트·허브", async () => {
    for (const app of ["note", "hub", "pad"]) {
      await tab(app === "pad" ? "pad" : app);
      await A.ev(`${F(app)}.contentWindow.__ergo.report('settings_open')`); await sleep(400);
      eq(await A.ev(`window.__phone.state().current`), "settings", "설정으로 안 감");
      eq(await A.ev(`${SD}.querySelector('#set-cats [aria-selected=true]')?.dataset.cat`), app, `${app} 갈래`);
    }
  });

  await load(); // 새로 — 허브 탭이 아직 없다
  await step("설정에서 앱 갈래를 보고 바로 떠나도 보이지 않게 열린 앱이 제 크기로 남는다(첫 그림이 0 크기가 아니다)", async () => {
    await tab("settings"); await cat("hub"); await tab("note");
    const r = await A.ev(`(() => { const f = ${F("hub")}, b = f.getBoundingClientRect(); return { cls: f.className, hidden: f.hidden, w: Math.round(b.width), h: Math.round(b.height) }; })()`);
    eq([r.cls, r.hidden], ["pre", false], "아직 안 본 앱은 보이지 않게 열린 채 둔다"); yes(r.w >= 359 && r.h > 500, "숨은 앱이 0 크기가 됨 " + JSON.stringify(r));
  });
  await step("앱 안 [설정]으로 갈 때 마지막으로 보던 갈래(허브)를 다시 열지 않고 가려는 갈래만 연다", async () => {
    await A.ev(`(() => { const c = window.__phone.commands, o = c.app_settings_open; window.__opens = []; c.app_settings_open = (a) => { window.__opens.push(a.tab); return o(a); }; })()`);
    await A.ev(`${F("note")}.contentWindow.__ergo.report('settings_open')`); await sleep(500);
    eq(await A.ev(`window.__opens`), ["note"], "열기를 물은 앱");
    eq(await A.ev(`${SD}.querySelector('#set-cats [aria-selected=true]')?.dataset.cat`), "note", "노트 갈래");
  });

  // ---- 뒤로 가기 ----------------------------------------------------------------------------------------
  const back = () => A.ev(`window.__phoneBack()`);
  const cur = () => A.ev(`window.__phone.state().current`);
  await step("뒤로: ① 열린 대화상자가 먼저(기본 규칙) — 대화상자가 없으면 Esc 를 보내지 않는다", async () => {
    await tab("pad");
    eq(await back(), true, "첫 뒤로는 앞 탭으로 가며 처리됨"); // 설정 → pad 로 왔으니 앞 탭이 있다
    await tab("pad");
    const w = `${F("pad")}.contentWindow`;
    const esc0 = await A.ev(`${w}.__esc`);
    await tab("note"); await tab("pad");
    // 대화상자 없이 뒤로 → 앞 탭(note)으로. Esc 는 안 간다
    eq(await back(), true, "뒤로"); eq(await cur(), "note", "앞서 보던 탭");
    eq(await A.ev(`${w}.__esc`), esc0, "대화상자가 없는데 Esc 를 보냈다");
    await tab("pad"); await A.ev(`${w}.__openDialog()`);
    eq(await back(), true, "대화상자 닫기"); eq(await A.ev(`!${w}.document.getElementById('dlg')`), true, "대화상자가 안 닫힘"); eq(await cur(), "pad", "탭은 그대로");
  });
  await step("뒤로: ①′ Esc 로 닫고 preventDefault 를 안 하는 앱의 대화상자도 처리한 것으로 센다(닫히고 앞 탭으로 또 가지 않는다)", async () => {
    await tab("note"); await tab("pad"); await A.ev(`${F("pad")}.contentWindow.__openLooseDialog()`);
    eq(await back(), true, "대화상자 닫기"); eq(await A.ev(`!${F("pad")}.contentWindow.document.getElementById('pdlg')`), true, "대화상자가 안 닫힘"); eq(await cur(), "pad", "닫는 것과 앞 탭 이동이 한꺼번에 일어남");
  });
  await step("뒤로: ② 앱 안쪽 뒤로(노트 안쪽 기록)가 먼저, 처리되면 거기서 멈춘다", async () => {
    await tab("note"); await A.ev(`${F("note")}.contentWindow.__inner = 2`);
    eq(await back(), true, "1"); eq(await back(), true, "2");
    eq(await A.ev(`${F("note")}.contentWindow.__inner`), 0, "안쪽 기록 소진"); eq(await cur(), "note", "탭은 그대로");
  });
  await load(); // 쌓인 탭 기록 없이 새로 — 순서만 본다
  await step("뒤로: ③ 앞서 보던 탭 → ④ 첫 탭에서 종료 안내 → 한 번 더 누르면 종료(false)", async () => {
    await tab("note"); await tab("pad"); await tab("hub");
    eq(await A.ev(`${F("hub")}.contentWindow.__ergoBack.toString().includes('앱이 던짐')`), true, "허브 가짜 화면이 던지게 돼 있다");
    eq(await back(), true, "허브 → pad(앱이 던져도 뒤로는 막히지 않는다)"); eq(await cur(), "pad", "pad");
    eq(await back(), true, "pad → note"); eq(await cur(), "note", "note");
    eq(await back(), true, "안내"); yes(await A.ev(`!document.getElementById('toast').hidden && document.getElementById('toast').textContent.includes('한 번 더 누르면')`), "종료 안내가 안 뜸");
    eq(await back(), false, "두 번째는 앱을 끝낸다");
    await sleep(2300); // 안내가 지난 뒤에는 다시 안내
    eq(await back(), true, "안내가 지난 뒤");
  });
  await step("뒤로: 설정 화면의 찾는 글은 지우는 것이 먼저 · 찾기 닫기는 앞 탭으로(찾기를 쌓지 않는다)", async () => {
    await tab("pad"); await tab("settings");
    await A.ev(`(() => { const i = ${SD}.getElementById('set-search'); i.value = '대표'; i.dispatchEvent(new Event('input')); })()`);
    eq(await back(), true, "글 지우기"); eq(await A.ev(`${SD}.getElementById('set-search').value`), "", "찾는 글"); eq(await cur(), "settings", "탭은 그대로");
    eq(await back(), true, "앞 탭"); eq(await cur(), "pad", "pad");
    await tab("search"); await A.ev(`window.__phone.commands.ergo_search_back()`); await sleep(200);
    eq(await cur(), "pad", "찾기를 닫으면 찾기 전 탭");
    eq(await A.ev(`window.__phone.state().trail.includes('search')`), false, "찾기가 앞 탭으로 쌓임");
  });
  await step("허브 안 설정 창은 폰에서 내보내기·가져오기·저장 위치 쪽을 빼고 태그만 남긴다(진짜 허브 화면 코드)", async () => {
    await tab("hub");
    const labels = await A.ev(`(async () => {
      const w = ${F("hub")}.contentWindow;
      const st = await w.eval("import('/hubreal/js/state.js')"), win = await w.eval("import('/hubreal/js/conf/win.js')");
      st.S.info = { mobile: false };
      win.openSettingsWindow("io");
      await new Promise((r) => setTimeout(r, 400));
      const out = [...w.document.querySelectorAll('.set-nav .set-nav-i')].map((b) => b.textContent);
      return JSON.stringify({ out, cur: w.document.querySelector('.set-nav [aria-current=page]')?.textContent || null, embedded: !!w.__ergo.phone });
    })()`);
    eq(JSON.parse(labels), { out: ["태그"], cur: "태그", embedded: true }, "폰 허브 안 설정 창 쪽 목록");
  });
  await step("기기 전용 값(글자 크기·분할·열)은 앱이 설정 줄로 알리지 않는다 — 허브·노트 설정 줄 원본에 그 이름의 줄이 없다", async () => {
    for (const f of ["apps/hub/web/js/shellrows.js", "apps/note/web/js/ui/shellsettings.js"]) {
      const src = readFileSync(join(ROOT, f), "utf8");
      yes(!/\bid:\s*["'`](ui\.)?(font_scale|splits|columns)["'`]/.test(src), f + " 에 기기 전용 값의 줄이 있다");
    }
    const sent = await A.ev(`(() => [...document.querySelectorAll('iframe')].map((f) => { try { const r = f.contentWindow.__ergoSettings(); return (r.rows || []).map((x) => x.id); } catch { return []; } }).flat())()`);
    yes(!sent.some((id) => /^(ui\.)?(font_scale|splits|columns)$/.test(id)), "화면이 아는 줄에 기기 전용 값: " + sent);
  });
  // 동기화 갈래(R0739 4e) — 알림은 한 번에 하나씩 줄을 서므로(공용 toast) 다른 알림 시험에 끼지 않게 맨 끝에 둔다. 폰 폭에서 연결 칸·스위치가 넘치지 않고 44px 이상이며, 값이 `sync_connect`·`sync_set` 으로 간다. 프레임별 이름표(shim PER_FRAME): 설정 화면만 `sync_*`, 노트만 `sync_link`
  await step("동기화 갈래: 연결 전 칸이 보이고 가로 넘침 없음·44px 이상", async () => {
    await tab("settings");
    await cat("sync");
    yes(await A.waitFor(`!${SD}.getElementById('sync-off').hidden`, 5000), "연결 칸이 안 보임");
    eq(await A.ev(`${SD}.getElementById('sync-on').hidden`), true, "연결 뒤 칸이 같이 보임");
    const o = await overflow(); yes(o.doc <= o.win && o.main <= o.mainClient, "가로 넘침 " + JSON.stringify(o));
    eq(await small(), [], "44px 미만");
  });
  await A.shot("settings-sync-off");
  await step("동기화 갈래: [연결] 이 칸 값을 sync_connect 로 보내고 연결 뒤 상태·스위치가 보인다", async () => {
    await A.ev(`(() => { const d = ${SD}; d.getElementById('sync-url').value = 'https://s.example'; d.getElementById('sync-code').value = '123456'; d.getElementById('sync-pw').value = 'pw'; d.getElementById('sync-name').value = '내 폰'; d.getElementById('sync-join').click(); })()`);
    yes(await A.waitFor(`!${SD}.getElementById('sync-on').hidden`, 5000), "연결 뒤 화면이 안 뜸");
    const c = (await calls()).find((x) => x[0] === "sync_connect");
    eq(c && c[1], { mode: "join", url: "https://s.example", code: "123456", password: "pw", name: "내 폰" }, "sync_connect 인자");
    eq(await A.ev(`${SD}.getElementById('sync-pw').value`), "", "암호 칸은 비운다");
    eq(await A.ev(`${SD}.getElementById('sync-server').textContent`), "https://s.example", "서버 줄");
    const o = await overflow(); yes(o.doc <= o.win && o.main <= o.mainClient, "가로 넘침 " + JSON.stringify(o));
    eq(await small(), [], "44px 미만");
  });
  await A.shot("settings-sync-on");
  await step("동기화 갈래: 스위치는 그 칸만 sync_set 으로 보낸다", async () => {
    await A.ev(`(() => { const b = ${SD}.getElementById('sync-pad-lib'); b.checked = true; b.dispatchEvent(new Event('change')); })()`);
    yes(await A.waitFor(`window.__calls.some((x) => x[0] === 'sync_set')`, 4000), "sync_set 이 안 불림");
    eq((await calls()).filter((x) => x[0] === "sync_set").pop()[1], { values: { pad_lib: true } }, "sync_set 인자");
  });
  await step("동기화 갈래: 노트 영역이 대량 삭제로 멈추면 이 갈래에 보이고 [열기] 가 노트의 동기화 칸을 연다", async () => {
    eq(await A.ev(`${SD}.getElementById('sync-note-halt').hidden`), true, "멈추지 않았는데 보임");
    await A.ev(`(() => { ${F("note")}.contentWindow.__massStop = true; window.__phoneNoteSyncChanged(); })()`);
    yes(await A.waitFor(`!${SD}.getElementById('sync-note-halt').hidden`, 4000), "노트 멈춤이 갈래에 안 보임");
    const o = await overflow(); yes(o.doc <= o.win && o.main <= o.mainClient, "가로 넘침 " + JSON.stringify(o));
    eq(await small(), [], "44px 미만");
    await A.ev(`${SD}.getElementById('sync-note-open').click()`);
    eq(await A.ev(`${F("note")}.contentWindow.__showSync`), 1, "노트의 동기화 칸 열기가 안 불림");
    eq(await A.ev(`document.getElementById('frame-note').hidden`), false, "노트 화면이 안 보임");
    await tab("settings");
  });
  await step("프레임별 이름표: 노트는 sync_link 만(sync_connect 는 거절), 설정 화면만 sync_*", async () => {
    const r = await A.ev(`(async () => {
      const n = ${F("note")}.contentWindow.__ergo, out = {};
      out.link = await n.invoke("sync_link", { area: "note", vault: "/v" }).then((v) => v.reason, (e) => "거절:" + e);
      out.conn = await n.invoke("sync_connect", {}).then(() => "통과", (e) => "거절");
      out.state = await n.invoke("sync_state").then(() => "통과", (e) => "거절");
      return JSON.stringify(out);
    })()`);
    eq(JSON.parse(r), { link: "not_connected", conn: "거절", state: "거절" }, "노트 프레임 이름표");
  });

} finally {
  const fails = results.filter((r) => !r[1]);
  console.log(JSON.stringify({ pass: fails.length === 0, steps: results.length, failed: fails.map((f) => f[0] + " — " + f[2]) }));
  try { await A.send("Browser.close"); } catch { /* 이미 닫힘 */ }
  proc.kill(); server.close();
  process.exit(fails.length ? 1 : 0);
}
