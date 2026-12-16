// 폰 판 화면 시험(R0688) — 폭 360×780(배율 2, 터치)에서 주소에 ?mobile 을 붙여 앱을 띄우고(안드로이드 앱과 같은 표식 data-mobile),
// 시작 화면·새 볼트·오늘 페이지·탐색기 덮개·편집·설정 동기화·밝게 테마를 캡처하며 겹침·넘침·폰에 안 맞는 문구를 센다.
// 데스크톱(1440×900, 표식 없음)에서는 같은 화면에 폰 규칙이 하나도 안 걸리는지도 본다.
// 사용: node mobile_screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>
// 브라우저 안 새 볼트(빈 프로필)와 표본 노트만 쓴다 — 사용자 볼트·서버는 건드리지 않는다. 안전 영역(상태 표시줄·키보드)은 앱 몫이라 브라우저에서는 못 본다.
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { launchEdge } from "./cdp.mjs";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node mobile_screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) { pass++; console.log("ok - " + name); }
  else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); }
}

const cdp = launchEdge(edge, { profilePrefix: "ergo-mobile-profile-", outDir, logMax: 6000, timeout: 20000, shotDelay: 450 });
const { proc, events, send, page, ev, waitFor, shot, cleanup, connect } = cdp;
const click = (sel) => ev(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return false; el.click(); return true; })()`);

/** 화면 안 점검: 가로 넘침, 화면 밖으로 나간 보이는 요소, 겹친 단추(서로 다른 단추의 상자가 20% 넘게 겹침) */
const AUDIT = `(() => {
  const vw = innerWidth;
  // 보이는 자리: 자기 상자를 조상의 잘림(overflow 가 보이기가 아닌 것)으로 자른 것. 없으면(0) null
  const shown = (e) => {
    let r = e.getBoundingClientRect(); let l = r.left, t = r.top, rr = r.right, b = r.bottom;
    for (let p = e; p && p.nodeType === 1; p = p.parentElement) {
      const cs = getComputedStyle(p);
      if (cs.display === "none" || cs.visibility === "hidden" || parseFloat(cs.opacity) < 0.05) return null;
      if (p !== e && (cs.overflowX !== "visible" || cs.overflowY !== "visible")) { const q = p.getBoundingClientRect(); l = Math.max(l, q.left); t = Math.max(t, q.top); rr = Math.min(rr, q.right); b = Math.min(b, q.bottom); }
    }
    return rr - l > 0 && b - t > 0 ? { left: l, top: t, right: rr, bottom: b } : null;
  };
  // 맨 위 층만 본다: 열린 창·메뉴·덮개가 있으면 그 안, 없으면 화면 전체
  const top = document.querySelector(".dialog, .palette, .menu") || document.querySelector(".shell.show-side .side, .shell.show-right .right-wrap") || document.body;
  const out = { scrollW: document.documentElement.scrollWidth, vw, off: [], overlap: [] };
  const els = [...top.querySelectorAll("button, .ib, .btn, input, .pill, .tab, a, .vault-row")].map((e) => [e, shown(e)]).filter((x) => x[1]);
  for (const [e, r] of els) if (r.right > vw + 1 || r.left < -1) out.off.push((e.getAttribute("aria-label") || e.className || e.tagName) + ":" + Math.round(r.left) + "-" + Math.round(r.right));
  const area = (r) => (r.right - r.left) * (r.bottom - r.top);
  const name = (e, r) => (e.getAttribute("aria-label") || e.className || e.tagName) + " [" + [r.left, r.top, r.right, r.bottom].map(Math.round) + "]";
  for (let i = 0; i < els.length; i++) for (let j = i + 1; j < els.length; j++) {
    const [a, x] = els[i], [b, y] = els[j];
    if (a.contains(b) || b.contains(a)) continue;
    const w = Math.min(x.right, y.right) - Math.max(x.left, y.left), h = Math.min(x.bottom, y.bottom) - Math.max(x.top, y.top);
    if (w > 0 && h > 0 && w * h > 0.2 * Math.min(area(x), area(y))) out.overlap.push(name(a, x) + " × " + name(b, y));
  }
  return JSON.stringify(out);
})()`;
async function audit(label) {
  const r = JSON.parse(await ev(AUDIT));
  check(`${label}: 가로 넘침 없음(scrollWidth ${r.scrollW} ≤ ${r.vw})`, r.scrollW <= r.vw);
  check(`${label}: 화면 밖으로 나간 단추 0`, r.off.length === 0, r.off.slice(0, 5).join(" | "));
  check(`${label}: 겹친 단추 0`, r.overlap.length === 0, r.overlap.slice(0, 5).join(" | "));
}
/** 눌러야 하는 것이 손가락 크기(가로·세로 모두 32px 이상)인가 — 보이는 것만 */
const smallTargets = (sel) => ev(`JSON.stringify([...document.querySelectorAll(${JSON.stringify(sel)})].filter((e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && (r.width < 32 || r.height < 32); }).map((e) => (e.getAttribute("aria-label") || e.className || e.tagName) + " " + Math.round(e.getBoundingClientRect().width) + "x" + Math.round(e.getBoundingClientRect().height)))`).then(JSON.parse);

try {
  await connect();
  await page("Runtime.enable");
  await page("Page.enable");
  const phone = async () => {
    await page("Emulation.setDeviceMetricsOverride", { width: 360, height: 780, deviceScaleFactor: 2, mobile: true });
    await page("Emulation.setTouchEmulationEnabled", { enabled: true, maxTouchPoints: 5 });
  };

  // ── 1) 데스크톱(표식 없음): 폰 규칙이 안 걸린다
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await page("Page.navigate", { url });
  check("데스크톱 시작 화면", await waitFor(`document.querySelector(".start .btn")`));
  check("데스크톱: data-mobile 표식 없음", (await ev(`document.documentElement.dataset.mobile`)) === undefined || (await ev(`document.documentElement.dataset.mobile`)) === null);
  check("데스크톱: 단축키 줄·PC 문구 그대로", await ev(`!!([...document.querySelectorAll(".start p")].find((p) => p.textContent.startsWith("단축키:"))) && document.querySelector(".start .lead").textContent.includes("내 PC")`));

  // ── 2) 폰: 시작 화면 — 안드로이드 앱처럼 보이게 흉내(Tauri 전역 + 사용자 에이전트 Android). 앱 안에서는 PC 폴더 단추 대신 앱 폴더 단추가 나온다
  await phone();
  await page("Emulation.setUserAgentOverride", { userAgent: "Mozilla/5.0 (Linux; Android 16; Pixel 6) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/157.0.0.0 Mobile Safari/537.36" });
  const mock = await page("Page.addScriptToEvaluateOnNewDocument", { source: `window.__TAURI__ = { fs: {}, dialog: {}, core: { invoke: async (c) => { throw "mock:" + c; } } };` });
  await page("Page.navigate", { url });
  check("폰(앱 흉내) 시작 화면", await waitFor(`document.querySelector(".start .btn")`));
  check("폰: Android 앱이면 ?mobile 없이도 data-mobile=1", (await ev(`document.documentElement.dataset.mobile`)) === "1");
  check("폰 시작 화면에 'Ctrl' 글자 없음", await ev(`!document.querySelector(".start").textContent.includes("Ctrl")`));
  check("폰 시작 화면에 'PC' 글자 없음", await ev(`!document.querySelector(".start").textContent.includes("PC")`));
  check("폰 시작 화면: 앱 폴더 볼트 단추", await ev(`[...document.querySelectorAll(".start .btn")].some((b) => b.textContent.includes("앱 폴더에 볼트 열기"))`));
  await audit("시작 화면");
  await shot("01-start.png");
  await page("Page.removeScriptToEvaluateOnNewDocument", { identifier: mock.identifier });
  await page("Emulation.setUserAgentOverride", { userAgent: "" });
  await page("Page.navigate", { url: url + "?mobile" });
  check("폰(?mobile) 시작 화면", await waitFor(`document.querySelector(".start .btn")`));
  check("?mobile 이면 data-mobile=1", (await ev(`document.documentElement.dataset.mobile`)) === "1");

  // ── 3) 새 볼트
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  check("새 볼트 이름 창", await waitFor(`document.querySelector(".dialog .input")`));
  await ev(`(() => { const i = document.querySelector(".dialog .input"); i.value = "폰 시험"; i.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
  await click(".dialog .btn.primary");
  check("볼트가 열림(.shell)", await waitFor(`document.querySelector(".shell")`, 15000));
  await sleep(800);
  check("기본 화면에서 탐색기·오른쪽 칸은 닫혀 있다(본문만)", await ev(`["side", "right-wrap"].every((c) => getComputedStyle(document.querySelector("." + c)).display === "none")`));
  check("본문이 화면 폭의 70% 이상", await ev(`document.querySelector(".main").getBoundingClientRect().width >= innerWidth * 0.7`));
  await audit("오늘 화면");
  await shot("02-today.png");

  // ── 3-2) 홈: 오늘 페이지 단추가 있고 단축키 표시는 없다
  await click('.ribbon .ib[data-act="home"]');
  check("홈이 열린다", await waitFor(`document.querySelector(".home-greet")`, 8000) || await waitFor(`document.querySelector(".pill")`, 3000));
  check("홈에 'Ctrl' 글자 없음", await ev(`!document.querySelector(".view-host").innerText.includes("Ctrl")`));
  await ev(`[...document.querySelectorAll(".pill")].find((b) => b.textContent.includes("오늘 페이지"))?.click()`);
  check("오늘 페이지가 열린다(편집 칸)", await waitFor(`document.querySelector(".cm-editor")`, 10000));
  await sleep(500);
  check("오늘 페이지: 본문이 화면 폭의 90% 이상", await ev(`document.querySelector(".view-host").getBoundingClientRect().width >= innerWidth * 0.9`));
  await shot("02c-today-page.png");
  await click('.ribbon .ib[data-act="home"]');
  await sleep(500);
  await audit("홈");
  await shot("02b-home.png");

  // ── 4) 탐색기 덮개: 아래 띠의 첫 단추로 열고, 화면 폭 안에서 본문 일부는 가리지 않고 남는다
  const smallRibbon = await smallTargets(".ribbon .ib");
  check("아래 띠 단추는 모두 손가락 크기(32px 이상)", smallRibbon.length === 0, smallRibbon.join(" | "));
  await click(".ribbon-top .ib");
  check("탐색기 덮개가 열린다", await waitFor(`document.querySelector(".shell.show-side") && getComputedStyle(document.querySelector(".side")).display === "flex"`));
  await sleep(300);
  check("덮개는 화면 폭 안(왼쪽 8px 띄움, 오른쪽에 본문·닫는 자리 남음)", await ev(`(() => { const r = document.querySelector(".side").getBoundingClientRect(); return r.left >= 4 && r.right <= innerWidth - 24; })()`));
  check("덮개 밖(가림막)을 누를 자리가 있다", await ev(`(() => { const sc = document.querySelector(".scrim"); return getComputedStyle(sc).display === "block"; })()`));
  await audit("탐색기 덮개");
  await shot("03-drawer.png");
  // 새 노트 만들기(탐색기 도구줄의 새 노트 단추) → 덮개가 닫히고 편집 칸이 열린다
  await click('.side .ib[aria-label^="새 노트"]');
  check("새 노트가 열리고 덮개가 닫힌다", await waitFor(`document.querySelector(".cm-editor") && !document.querySelector(".shell.show-side")`, 10000));
  await sleep(600);

  // ── 5) 편집: 편집기에 손가락 입력(가짜 터치 대신 실제 입력 이벤트)
  check("편집기에 초점이 간다", await waitFor(`document.querySelector(".cm-content")`));
  await ev(`document.querySelector(".cm-content").focus()`);
  await page("Input.insertText", { text: "폰에서 쓴 글입니다. 두 번째 줄도 씁니다." });
  check("입력한 글이 문서에 들어간다", await waitFor(`window.__odyssey && window.__odyssey.S.docs && [...window.__odyssey.S.docs.values()].some((d) => String(d.text).includes("폰에서 쓴 글입니다"))`, 6000));
  await audit("편집");
  await shot("04-edit.png");

  // ── 6) 찾기(볼트에서 찾기 덮개)
  await click('.ribbon .ib[aria-label^="빠른 이동"]');
  check("빠른 이동 창이 열린다", await waitFor(`document.querySelector(".palette")`));
  await audit("빠른 이동");
  await shot("05-quick.png");
  await ev(`document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
  await sleep(300);

  // ── 7) 설정(동기화 칸·설정 창)
  await click('.ribbon .ib[aria-label="동기화"]');
  check("동기화 칸이 덮개로 열린다", await waitFor(`document.querySelector(".shell.show-side") && document.querySelector(".side .field .input")`));
  await sleep(300);
  check("동기화 칸 설명 글에 'PC' 문구 없음", await ev(`![...document.querySelectorAll(".side .pane-body p")].some((p) => p.textContent.includes("PC"))`));
  await audit("동기화 칸");
  await shot("06-sync.png");
  const syncSmall = await smallTargets(".side .btn, .side .input");
  check("동기화 칸의 단추·입력칸은 손가락 크기", syncSmall.length === 0, syncSmall.join(" | "));
  // 7b) 첫 연결(R0688): 서버 흉내(가짜 fetch)로 기기 등록 → 볼트 암호 단계에서 '이 기기에 받을 것'을 고르고 열면 첫 동기화의 filter 로 들어간다
  await ev(`(() => { window.__calls = []; const real = window.fetch; window.fetch = async (u, o = {}) => {
    const path = new URL(u).pathname, m = o.method || "GET"; window.__calls.push(m + " " + path);
    const j = (b, status = 200) => new Response(JSON.stringify(b), { status, headers: { "Content-Type": "application/json" } });
    if (path === "/api/pair") return j({ device_key: "k", device_id: "d", name: "내 폰" });
    if (path === "/api/vault") return m === "GET" ? j({ error: "없음" }, 404) : j({});
    if (new URL(u).hostname === "sync.test") return j({ error: "시험 서버" }, 500);
    return real(u, o); }; return true; })()`);
  await ev(`(() => { const set = (el, v) => { el.value = v; el.dispatchEvent(new Event("input", { bubbles: true })); }; const f = document.querySelectorAll(".side .field .input"); set(f[0], "http://sync.test"); set(f[2], "123456"); return true; })()`);
  await click(".side .btn.primary");
  check("기기 등록 뒤 볼트 암호 단계가 나온다", await waitFor(`document.querySelector(".side input[type=password]")`));
  check("폰: '이 기기에 받을 것' 구역에 종류 다섯이 모두 켜져 있다", await ev(`(() => { const b = [...document.querySelectorAll(".side .first-types ~ label.row input[data-type]")]; return b.length === 5 && b.every((x) => x.checked); })()`));
  await ev(`(() => { const set = (el, v) => { el.value = v; el.dispatchEvent(new Event("input", { bubbles: true })); }; const p = document.querySelectorAll(".side input[type=password]"); set(p[0], "시험암호1234"); set(p[1], "시험암호1234"); return true; })()`);
  await ev(`document.querySelector('.side label.row input[type=checkbox]:not([data-type])').click(); true`); // 기억하기 끔 — 아래 데스크톱 확인에서 다시 암호 단계가 나오게
  await ev(`document.querySelector('.side input[data-type="video"]').click(); document.querySelector('.side input[data-type="pdf"]').click(); true`);
  await audit("동기화 칸(볼트 암호 단계)");
  await ev(`(() => { const s = document.querySelector(".side .pane-body"); s.scrollTop = 0; return true; })()`);
  await shot("06b-first-sync.png");
  const reach = JSON.parse(await ev(`(() => { const b = document.querySelector(".side .btn.primary"); b.scrollIntoView({ block: "end" }); const r = b.getBoundingClientRect(), a = document.querySelector(".side").getBoundingClientRect(); return JSON.stringify([r.top >= a.top, r.bottom <= a.bottom + 1, r.bottom, a.bottom]); })()`));
  check("스크롤하면 열기 단추가 칸 안에 닿는다", reach[0] && reach[1], JSON.stringify(reach));
  await shot("06c-first-sync-bottom.png");
  await ev(`document.documentElement.dataset.theme = "light"; true`);
  await shot("06d-first-sync-light.png");
  await ev(`document.documentElement.dataset.theme = "dark"; true`);
  // 화상 키보드가 올라온 높이(약 300px 남음)에서도 스크롤로 단추에 닿는다 — 가로 넘침·겹침 없이
  await page("Emulation.setDeviceMetricsOverride", { width: 360, height: 300, deviceScaleFactor: 2, mobile: true });
  await sleep(300);
  const kb = JSON.parse(await ev(`(() => { const b = document.querySelector(".side .btn.primary"); b.scrollIntoView({ block: "end" }); const r = b.getBoundingClientRect(), a = document.querySelector(".side").getBoundingClientRect(); return JSON.stringify([r.top >= a.top, r.bottom <= a.bottom + 1, document.documentElement.scrollWidth <= innerWidth]); })()`));
  check("키보드가 올라온 높이(360×300)에서도 스크롤하면 열기 단추에 닿는다", kb.every(Boolean), JSON.stringify(kb));
  await shot("06e-first-sync-keyboard.png");
  await phone();
  const small0 = await smallTargets(".side .first-types ~ label.row");
  check("새 구역 체크 상자 줄은 손가락 크기", small0.length === 0, small0.join(" | "));
  await click(".side .btn.primary");
  check("고른 종류(영상·PDF 끔)가 첫 동기화의 filter 로 들어간다", await waitFor(`window.__odyssey.S.sync && JSON.stringify(window.__odyssey.S.sync.filter) === JSON.stringify({ folders: [], types: { video: false, pdf: false } })`, 20000), await ev(`JSON.stringify(window.__odyssey.S.sync && window.__odyssey.S.sync.filter)`));
  await click(".side-foot .ib[aria-label=\"설정\"]");
  check("설정 창이 열린다", await waitFor(`document.querySelector(".dialog .set-layout")`));
  await sleep(300);
  await audit("설정");
  await shot("07-settings.png");
  const dlg = await ev(`(() => { const r = document.querySelector(".dialog").getBoundingClientRect(); return JSON.stringify([r.left, r.right, r.top, r.bottom, innerWidth, innerHeight]); })()`);
  const [dl, dr, dt, db, iw, ih] = JSON.parse(dlg);
  check("설정 창이 화면 안에 다 들어온다", dl >= 0 && dr <= iw && dt >= 0 && db <= ih, dlg);
  await ev(`document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
  await sleep(300);

  // ── 8) 밝게 테마(문서 뿌리 data-theme="light") — 앱 막대 색 다리(window.ErgoAndroid)가 있으면 바탕색·어두운 여부를 받는다
  await page("Page.addScriptToEvaluateOnNewDocument", { source: `window.__bars = []; window.ErgoAndroid = { setTheme: (hex, dark) => window.__bars.push([hex, dark]) };` });
  await page("Page.navigate", { url: url + "?mobile" }); // 다리가 있는 채 다시 시작 → initMobile 이 처음 값을 보낸다. 마지막 볼트가 저절로 열린다
  check("다시 시작해도 마지막 볼트가 열린다", await waitFor(`document.querySelector(".shell")`, 15000));
  await sleep(500);
  const first = JSON.parse(await ev(`JSON.stringify(window.__bars)`));
  check("처음 어둡게 값(#0c0d11, 어두움)을 앱에 알린다", first.some((b) => b[0] === "#0c0d11" && b[1] === true), JSON.stringify(first));
  await ev(`(() => { document.documentElement.dataset.theme = "light"; return true; })()`);
  await sleep(400);
  const bars = JSON.parse(await ev(`JSON.stringify(window.__bars)`));
  check("밝게로 바꾸면 밝은 바탕(#d8dbe1, 어둡지 않음)을 알린다", bars.some((b) => b[0] === "#d8dbe1" && b[1] === false), JSON.stringify(bars));
  await audit("밝게");
  await shot("08-light.png");

  // ── 9) 데스크톱(표식 없음): 같은 볼트의 동기화 칸 암호 단계에 '이 기기에 받을 것' 구역이 없다
  await page("Emulation.setUserAgentOverride", { userAgent: "" });
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await page("Emulation.setTouchEmulationEnabled", { enabled: false });
  await page("Page.navigate", { url });
  check("데스크톱으로 다시 열면 마지막 볼트가 열린다", await waitFor(`document.querySelector(".shell")`, 15000));
  check("데스크톱: data-mobile 표식 없음(동기화 확인)", (await ev(`document.documentElement.dataset.mobile`)) == null);
  await ev(`(() => { const real = window.fetch; window.fetch = async (u, o = {}) => new URL(u).pathname === "/api/vault" ? new Response("{}", { status: 404, headers: { "Content-Type": "application/json" } }) : real(u, o); return true; })()`);
  await ev(`window.__odyssey.setMode ? (document.querySelector('.ribbon .ib[aria-label="동기화"]') || document.querySelector('[aria-label="동기화"]')).click() : 0`);
  check("데스크톱: 볼트 암호 단계가 나온다", await waitFor(`document.querySelector(".side input[type=password]")`));
  check("데스크톱: '이 기기에 받을 것' 구역·종류 체크 상자가 없다", await ev(`!document.querySelector(".first-types") && !document.querySelector("input[data-type]") && !document.body.textContent.includes("이 기기에 받을 것")`));

  await page("Page.navigate", { url: "about:blank" });
  console.log("# 끝");
} catch (e) {
  fail++;
  console.log("not ok - 시험 중 오류: " + (e && e.message || e));
} finally {
  await cleanup();
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
