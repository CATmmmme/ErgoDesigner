// 할 일 탭 안 시계 화면 시험(R0707) — 헤드리스 크롬 + 가짜 Tauri + 진짜 규칙 서버(todo_serve, 시각은 2026-11-18 09:30:00 고정).
// ① 위치 여섯(tr·tl·br·bl·free·float)의 자리·겹침 0·보임(어둡게·밝게) ② [위치] 메뉴에 '준비 중' 없음 ③ free 끌기(끄는 동안 저장 0번·놓은 뒤 1번)·다시 열기·다른 탭 시계는 그대로
// ④ 위치 고정 ⑤ 앱 안 떠 있는 창(float): 반투명 바탕·끌기·다른 탭에서도 보임 ⑥ 바탕화면 자리: set_on 인자·[NN%] 글자·되돌리기·탭을 다시 만들 때 켜기·바탕 시계 [위치] 요청
// ⑦ 화면 나누기에서 포커스 없는 칸의 시계도 도는지 ⑧ 좁은 칸(560 data-narrow·240 data-tight)에서 줄어듦·잘림 없음·도구 단추와 겹침 넓이 0 ⑨ 옛·틀린 설정 값으로 열기, 모르는 키 보존.
// 사용: node tests/web/tab_clock_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { launch, NOTICE, NOTICE_LEVEL } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/tab_clock_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }

const todo = startTodoServe(serveBin, "drawbom-tabclock-data-");
const T = await launch(chrome, outDir, { only: true, route: todo.route, profilePrefix: "drawbom-tabclock-", mocks: ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "todo", "tags", "float"].map((k) => `mock_${k}.js`) });
const { A, check } = T;
const { send, ev, shot, size, mouse, click, clickText, waitFor } = A;
const BOOT_THEME = `(() => { const t = new URLSearchParams(location.search).get("theme"); if (!t) return; const set = () => document.documentElement && document.documentElement.setAttribute("data-theme", t); set(); new MutationObserver(set).observe(document, { childList: true }); })()`;
await send("Page.addScriptToEvaluateOnNewDocument", { source: BOOT_THEME });

/** 새로 열기 — 창 크기·테마·`todo` 섹션 설정을 정해 놓고 할 일 탭을 연다(시계가 한 번 그려질 때까지 기다림) */
async function boot({ theme = "dark", seed = {}, w = 1360, h = 860 } = {}) {
  await size(w, h);
  await send("Page.navigate", { url: T.base + (theme === "light" ? "?theme=light" : "") });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  await ev(`(() => { window.__settings.todo = ${JSON.stringify(seed)};
    window.__sv = []; const o = window.__TAURI__.core.invoke; window.__TAURI__.core.invoke = (c, a) => { if (c === "settings_save" || c === "plugin:hub|settings_save") window.__sv.push({ section: a.section, keys: Object.keys(a.values) }); return o(c, a); }; })()`);
  await T.openTool("할 일 관리");
  await waitFor("!!document.querySelector('.t-todo .td-cols')", 8000);
  await sleep(1400);
  await ev("window.__sv.length = 0");   // 시작할 때 저장(메뉴 접힘 값 등)은 세지 않는다
}
const shown = { clock_controls_moved: true, clock_controls_hidden: false };   // 단추 줄을 보이게 — 가장 넓은 모습으로 겹침을 잰다
const savedTodo = () => ev("JSON.stringify(window.__settings.todo || {})").then(JSON.parse);
const svCount = () => ev("window.__sv.filter((s) => s.section === 'todo').length");
const lastStatus = () => ev(NOTICE);

/** 보이는 첫 시계 */
const INFO = `(() => {
  const e = [...document.querySelectorAll('.td-ck')].find((x) => x.getClientRects().length && getComputedStyle(x).visibility !== 'hidden');
  if (!e) return null;
  const r = e.getBoundingClientRect(), cs = getComputedStyle(e), body = e.closest('.td-body') || document.querySelector('.td-body'), br = body.getBoundingClientRect();
  const q = (s) => e.querySelector(s), vis = (x) => !!x && x.getClientRects().length > 0;
  const hd = document.querySelector('.t-todo .td-head')?.getBoundingClientRect();
  return { pos: e.dataset.pos, parent: e.parentElement.className, inBody: e.parentElement === document.body, vis: cs.visibility, z: cs.zIndex, r: { l: r.left, t: r.top, r: r.right, b: r.bottom, w: r.width, h: r.height }, body: { l: br.left, t: br.top, r: br.right, b: br.bottom },
    time: q('.ck-time')?.textContent, timePx: parseFloat(getComputedStyle(q('.ck-time')).fontSize), btns: vis(q('.td-ck-btns')), face: vis(q('.td-ck-face')), grip: vis(q('.td-ck-grip')), pct: q('.ck-pct')?.textContent,
    posBtn: [...e.querySelectorAll('.td-ck-btns > .btn')].map((b) => b.textContent).find((t) => t.startsWith('위치')), wrap: e.classList.contains('wrap'), head: hd ? { l: hd.left, r: hd.right } : null };
})()`;
const info = () => ev(INFO);

/** 겹침·잘림 — 시계 안(자식끼리·판 밖) · 자리별 경계(본문 안·창 안·머리 안) · 도구 단추·탭 줄·상태 줄과 겹침 넓이 */
const AUDIT = `(() => {
  const out = [];
  const vis = (e) => { const r = e.getBoundingClientRect(), c = getComputedStyle(e); return r.width > 0 && r.height > 0 && c.visibility !== 'hidden' && c.display !== 'none' && !e.closest('[hidden]'); };
  const cks = [...document.querySelectorAll('.td-ck')].filter(vis);
  if (!cks.length) return ['시계가 안 보임'];
  const area = (a, b) => Math.max(0, Math.min(a.right, b.right) - Math.max(a.left, b.left)) * Math.max(0, Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top));
  const nm = (e) => ((e.getAttribute('aria-label') || e.textContent || e.className) + '').trim().replace(/\\s+/g, ' ').slice(0, 18);
  for (const ck of cks) {
    const r = ck.getBoundingClientRect();
    for (const box of [ck, ck.querySelector('.td-ck-row'), ck.querySelector('.td-ck-btns'), ck.querySelector('.td-ck-digital')]) {
      if (!box || !vis(box)) continue;
      const br = box.getBoundingClientRect(), kids = [...box.children].filter(vis);
      for (const k of kids) { const kr = k.getBoundingClientRect(); if (kr.left < br.left - 1 || kr.right > br.right + 1 || kr.top < br.top - 1 || kr.bottom > br.bottom + 1) out.push('판 밖: ' + nm(k) + ' (' + box.className + ')'); }
      for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) if (area(kids[i].getBoundingClientRect(), kids[j].getBoundingClientRect()) > 1) out.push('안쪽 겹침: ' + nm(kids[i]) + ' / ' + nm(kids[j]));
    }
    const pos = ck.dataset.pos;
    if (pos === 'float') { if (r.left < -1 || r.top < -1 || r.right > innerWidth + 1 || r.bottom > innerHeight + 1) out.push('float 이 창 밖'); }
    else if (['tl', 'br', 'bl', 'free'].includes(pos)) { const b = ck.closest('.td-body').getBoundingClientRect(); if (r.left < b.left - 1 || r.top < b.top - 1 || r.right > b.right + 1 || r.bottom > b.bottom + 1) out.push('겹침 판이 본문 밖'); }
    else {
      const hd = ck.parentElement.getBoundingClientRect();
      if (r.left < hd.left - 1 || r.right > hd.right + 1) out.push('머리 줄 밖 ' + Math.round(r.left) + '~' + Math.round(r.right) + ' / ' + Math.round(hd.left) + '~' + Math.round(hd.right));
      for (const s of ck.parentElement.children) if (s !== ck && vis(s) && !s.matches('.td-grow') && area(r, s.getBoundingClientRect()) > 1) out.push('머리 줄 형제와 겹침: ' + nm(s));
    }
    const chrome = [...document.querySelectorAll('.head button, .tabbar button, .tabbar .tab, .status, .t-todo .td-head .btn')].filter(vis).filter((e) => !ck.contains(e));
    for (const e of chrome) { const a = area(r, e.getBoundingClientRect()); if (a > 1) out.push('시계가 ' + nm(e) + ' 와 겹침 ' + Math.round(a) + 'px²'); }
  }
  const de = document.documentElement; if (de.scrollWidth > innerWidth + 1) out.push('문서가 창보다 넓음');
  return out;
})()`;
const audit = (name) => ev(AUDIT).then((o) => check(`겹침·잘림 0 — ${name}`, o.length === 0, [...new Set(o)].join("; ")));

/** 시각·날짜 글자의 명암비(4.5:1) — 시계 판 뒤의 칠을 위로 쌓아 합성 */
const CONTRAST = `(() => {
  const g = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
  const rgba = (s) => { g.clearRect(0, 0, 1, 1); g.fillStyle = '#000'; g.fillStyle = s; g.fillRect(0, 0, 1, 1); const d = g.getImageData(0, 0, 1, 1).data; return [d[0], d[1], d[2], d[3] / 255]; };
  const lum = (c) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }; return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]); };
  const ck = [...document.querySelectorAll('.td-ck')].find((x) => x.getClientRects().length); if (!ck) return ['시계 없음'];
  const stack = []; for (let p = ck; p; p = p.parentElement) {
    const cs = getComputedStyle(p), c = rgba(cs.backgroundColor); if (c[3] > 0) stack.push(c);
    const cols = (cs.backgroundImage.match(/rgba?\\([^)]*\\)|color\\(srgb[^)]*\\)/g) || []).map(rgba);   // 판의 그림 줄(--plate)은 두 끝 색의 평균으로
    if (/gradient/.test(cs.backgroundImage) && cols.length) stack.push([0, 1, 2].map((i) => cols.reduce((a, x) => a + x[i], 0) / cols.length).concat(cols.reduce((a, x) => a + x[3], 0) / cols.length));
  }
  let bg = [255, 255, 255]; for (const c of stack.reverse()) bg = [0, 1, 2].map((i) => c[i] * c[3] + bg[i] * (1 - c[3]));
  const out = [];
  for (const s of ['.ck-time', '.ck-date']) { const e = ck.querySelector(s); if (!e || !e.getClientRects().length) continue; const f = rgba(getComputedStyle(e).color); const fg = [0, 1, 2].map((i) => f[i] * f[3] + bg[i] * (1 - f[3])); const a = lum(fg), b = lum(bg), r = (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05); if (r < 4.5) out.push(s + ' 명암비 ' + r.toFixed(2)); }
  return out;
})()`;
const contrast = (name) => ev(CONTRAST).then((o) => check(`명암비 4.5:1 이상 — ${name}`, o.length === 0, o.join("; ")));

const menuTexts = () => ev("[...document.querySelectorAll('.menu .mi')].map((b) => b.textContent.replace(/^✓/, '').trim())");
const rightClickClock = async () => {
  const i = await info();
  await ev(`document.querySelector('.td-ck:not([hidden]) .td-ck-row').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: ${i.r.l + 6}, clientY: ${i.r.t + 6} }))`);
  await sleep(250);
};
const closeMenus = () => ev("document.querySelector('.menu')?.remove(), document.querySelector('.scrim')?.remove()");
const openPosMenu = async () => { await clickText(".td-ck-btns .btn", "위치"); await sleep(250); };
const calls = (name) => ev(`window.__calls.filter((c) => c === ${JSON.stringify(name)}).length`);
const near = (a, b, d = 1.5) => Math.abs(a - b) <= d;
const drag = async (from, to, steps = 8) => {
  await mouse("mouseMoved", from.x, from.y); await mouse("mousePressed", from.x, from.y);
  for (let k = 1; k <= steps; k++) { await mouse("mouseMoved", from.x + ((to.x - from.x) * k) / steps, from.y + ((to.y - from.y) * k) / steps); await sleep(20); }
};
const release = async (at) => { await mouse("mouseReleased", at.x, at.y); await sleep(500); };

const POS = [
  ["tr", { clock_pos: "tr" }], ["tl", { clock_pos: "tl", clock_xy: [0, 0] }], ["br", { clock_pos: "br", clock_xy: [1, 1] }], ["bl", { clock_pos: "bl", clock_xy: [0, 1] }],
  ["free", { clock_pos: "free", clock_xy: [0.5, 0.4] }], ["float", { clock_pos: "float", clock_float: { x: 520, y: 260, bg: "solid" } }],
];

try {
  await todo.rpc("clock_style_set", { values: { seconds: false } });   // 시험 시각 09:30(초 없음)에서 시작 — 초를 켜 보는 시험은 따로 켠다
  // ───────── ① 기본 tr(단추 줄 숨김) ─────────
  await boot({});
  {
    const i = await info();
    check("기본 자리 tr — 탭 줄의 시계 자리(.td-ckline) 안, 시각 09:30", i && i.pos === "tr" && /td-ckline/.test(i.parent) && /9:30/.test(i.time || ""), JSON.stringify(i));
    check("기본은 단추 줄 숨김·시계 얼굴 보임", i && !i.btns && i.face);
    await audit("tr 기본 1360×860");
    await contrast("tr 기본");
  }

  // ───────── ② [위치] 메뉴·우클릭 메뉴에 '준비 중' 없음 ─────────
  await boot({ seed: shown });
  await openPosMenu();
  {
    const t = await menuTexts();
    check("[위치] 단추 메뉴: 일곱 자리 전부", ["탭 안 오른쪽 위", "탭 안 왼쪽 위", "탭 안 오른쪽 아래", "탭 안 왼쪽 아래", "탭 안 끌어 놓은 자리", "앱 안 떠 있는 창", "바탕화면 시계(창 밖)"].every((x) => t.includes(x)), t.join("|"));
    check("[위치] 단추 메뉴에 '준비 중' 없음", !t.some((x) => x.includes("준비 중")), t.join("|"));
    await shot("pos-menu-dark");
  }
  await clickText(".menu .mi", "탭 안 왼쪽 위"); await sleep(500);
  for (const [name, text, expect] of [["tl", "탭 안 왼쪽 위", [0, 0]], ["br", "탭 안 오른쪽 아래", [1, 1]], ["bl", "탭 안 왼쪽 아래", [0, 1]]]) {
    if (name !== "tl") { await openPosMenu(); await clickText(".menu .mi", text); await sleep(500); }
    const i = await info(), s = await savedTodo();
    check(`[위치] → ${name}: 판이 보이고 본문 안`, i && i.pos === name && i.vis === "visible" && i.r.l >= i.body.l - 1 && i.r.t >= i.body.t - 1 && i.r.r <= i.body.r + 1 && i.r.b <= i.body.b + 1, JSON.stringify(i));
    check(`[위치] → ${name}: 저장값 clock_pos·clock_xy`, s.clock_pos === name && JSON.stringify(s.clock_xy) === JSON.stringify(expect), JSON.stringify(s));
    if (name === "br") check("br: 오른쪽·아래 간격 4px", near(i.body.r - i.r.r, 4) && near(i.body.b - i.r.b, 4), `${i.body.r - i.r.r} ${i.body.b - i.r.b}`);
    if (name === "tl") check("tl: 왼쪽·위 간격 4px", near(i.r.l - i.body.l, 4) && near(i.r.t - i.body.t, 4), `${i.r.l - i.body.l} ${i.r.t - i.body.t}`);
    if (name === "bl") check("bl: 왼쪽·아래 간격 4px", near(i.r.l - i.body.l, 4) && near(i.body.b - i.r.b, 4), `${i.r.l - i.body.l} ${i.body.b - i.r.b}`);
  }
  await rightClickClock();
  {
    const t = await menuTexts();
    check("우클릭 메뉴: 위치·위치 고정·표시 항목·모양", t.some((x) => x.startsWith("위치 (지금: 탭 안 왼쪽 아래")) && t.includes("위치 고정") && t.some((x) => x.startsWith("표시 항목")) && t.some((x) => x.startsWith("모양")), t.join("|"));
    await clickText(".menu .mi", "위치 (지금"); await sleep(250);
    const sub = await menuTexts();
    check("우클릭 [위치] 하위 메뉴에 '준비 중' 없음·자리 여섯(끌어 놓은 자리는 free 일 때만)", !sub.some((x) => x.includes("준비 중")) && sub.filter((x) => /^(탭 안|앱 안|바탕)/.test(x)).length === 6, sub.join("|"));
    await closeMenus();
  }

  // ───────── 위치 여섯 × 두 테마 — 자리·겹침·명암비·캡처 ─────────
  for (const theme of ["dark", "light"]) for (const [name, seed] of POS) {
    await boot({ theme, seed: { ...shown, ...seed } });
    const i = await info();
    check(`${theme} ${name}: 자리·보임·시각 09:30·단추 줄`, i && i.pos === name && i.vis === "visible" && /9:30/.test(i.time || "") && i.btns, JSON.stringify(i));
    if (name === "float") check(`${theme} float: document.body 자식·z-index 52`, i.inBody && i.z === "52", JSON.stringify(i));
    await audit(`${theme} ${name}`);
    await contrast(`${theme} ${name}`);
    await shot(`${theme}-${name}`);
  }

  // ───────── ③ free 끌기 → 저장·다시 열기·다른 탭 ─────────
  await boot({ seed: { ...shown, clock_pos: "bl", clock_xy: [0, 1] } });
  {
    const g = await A.center(".td-ck-grip"), before = await info();
    const to = { x: g.x + 320, y: g.y - 240 };
    await drag(g, to);
    const during = await svCount(), mid = await info();
    await release(to);
    const after = await info(), s = await savedTodo();
    check("끄는 동안 settings_save 0번", during === 0, String(during));
    check("끌기 뒤 clock_pos 'free'·clock_xy 가 0~1 사이 소수 4자리 이하", s.clock_pos === "free" && Array.isArray(s.clock_xy) && s.clock_xy.every((v) => v >= 0 && v <= 1 && Math.abs(v * 1e4 - Math.round(v * 1e4)) < 1e-6), JSON.stringify(s));
    check("놓은 뒤 todo 저장 1번", (await svCount()) === 1, String(await svCount()));
    check("시계가 실제로 옮겨 갔다(왼쪽 아래 → 위·오른쪽)", mid.pos === "free" && after.r.l > before.r.l + 100 && after.r.t < before.r.t - 100, `${before.r.l},${before.r.t} → ${after.r.l},${after.r.t}`);
    check("끌기 뒤에도 본문 안", after.r.l >= after.body.l - 1 && after.r.r <= after.body.r + 1 && after.r.t >= after.body.t - 1 && after.r.b <= after.body.b + 1);
    await audit("free 끌기 뒤");
    await boot({ seed: await savedTodo() });
    const re = await info();
    check("다시 열어도 같은 자리(free, ±2px)", re.pos === "free" && near(re.r.l, after.r.l, 2) && near(re.r.t, after.r.t, 2), `${re.r.l},${re.r.t} vs ${after.r.l},${after.r.t}`);
    await T.openTool("할 일 관리"); await waitFor("document.querySelectorAll('.t-todo').length >= 2", 6000); await sleep(1500);
    const poss = await ev("[...document.querySelectorAll('.td-ck')].map((e) => e.dataset.pos).sort().join()");
    const s2 = await ev("JSON.stringify(window.__settings['todo#2'] || {})").then(JSON.parse);
    check("둘째 탭 시계는 tr 그대로·첫째는 free 그대로", poss === "free,tr" && (s2.clock_pos ?? "tr") === "tr" && (await savedTodo()).clock_pos === "free", `${poss} ${JSON.stringify(s2)}`);
  }

  // ───────── ④ 위치 고정 ─────────
  await boot({ seed: { ...shown, clock_pos: "bl", clock_xy: [0, 1] } });
  {
    await rightClickClock(); await clickText(".menu .mi", "위치 고정"); await sleep(400);
    check("상태줄 '시계 위치 고정: 켬'", (await lastStatus()).includes("시계 위치 고정: 켬"), await lastStatus());
    const g = await A.center(".td-ck-grip"), n = await svCount(), to = { x: g.x + 240, y: g.y - 180 };
    await drag(g, to, 6); await release(to);
    const s = await savedTodo();
    check("고정 중엔 끌어도 ('bl',[0,1]) 그대로·저장 늘지 않음", s.clock_pos === "bl" && JSON.stringify(s.clock_xy) === "[0,1]" && s.clock_locked === true && (await svCount()) === n, JSON.stringify(s));
  }

  // ───────── ⑤ float ─────────
  await boot({ seed: { ...shown, clock_pos: "float", clock_float: { x: 520, y: 260, bg: "solid" } } });
  {
    await T.openTool("바로가기"); await sleep(600);
    const i = await info();
    check("다른 탭을 봐도 float 시계는 보임(body 자식·z 52)", i && i.pos === "float" && i.inBody && i.z === "52" && /9:30/.test(i.time || ""), JSON.stringify(i));
    await todo.rpc("clock_style_set", { values: { seconds: true } }); await sleep(1600);
    const t2 = await ev("document.querySelector('.td-ck[data-pos=float] .ck-time')?.textContent");
    check("다른 탭을 보는 중에도 float 시계가 돈다(모양 값이 바뀌면 다시 그림)", /9:30:00/.test(t2 || ""), String(t2));
    await todo.rpc("clock_style_set", { values: { seconds: false } });
    await clickText(".tabbar .tab", "할 일"); await sleep(500);
    await openPosMenu();
    check("float 일 때 [위치] 메뉴에 '반투명 바탕'", (await menuTexts()).includes("반투명 바탕"));
    await clickText(".menu .mi", "반투명 바탕"); await sleep(400);
    check("반투명 바탕 → clock_float.bg 'clear'", (await savedTodo()).clock_float?.bg === "clear", JSON.stringify((await savedTodo()).clock_float));
    await shot("dark-float-clear");
    const p = await info(), n = await svCount(), from = { x: p.r.l + 10, y: p.r.t + 8 }, to = { x: from.x + 150, y: from.y + 90 };
    await drag(from, to, 6); await sleep(1500); await release(to);   // 놓기 전에 멈춤 — 1초 tick 이 끄는 중 판을 저장 자리로 되돌리던 결함(결함 1회차)
    const f = (await savedTodo()).clock_float;
    check("float 끌기 → clock_float.x·y 정수·1번 저장·bg 'clear' 유지", Number.isInteger(f.x) && Number.isInteger(f.y) && f.x > 520 && f.y > 260 && f.bg === "clear" && (await svCount()) === n + 1, JSON.stringify(f));
  }

  // ───────── ⑥ 바탕화면 자리 ─────────
  await boot({ seed: shown });
  {
    await openPosMenu(); await clickText(".menu .mi", "바탕화면 시계(창 밖)"); await sleep(600);
    const a = await ev("window.__last.float_clock_set_on");
    check("바탕화면으로: float_clock_set_on 한 번·{on:true, mode, size}·scale 인자 없음", (await calls("float_clock_set_on")) === 1 && a.on === true && a.mode === "digital" && a.size === "normal" && !("scale" in a), JSON.stringify(a));
    let i = await info();
    check("바탕화면 자리: 시계 얼굴은 숨고 단추 줄은 보임·'위치: 바탕화면'", i && !i.face && i.btns && i.posBtn === "위치: 바탕화면", JSON.stringify(i));
    await audit("바탕화면 자리 단추 줄");
    await shot("dark-desktop");
    await clickText(".td-ck-btns .btn", "+"); await sleep(500);
    i = await info();
    check("바탕화면 자리에서 [+] → [NN%] 가 110%", i.pct === "110%", String(i.pct));
    check("[+] 의 배율이 저장됨(clock_scale 1.1)", (await savedTodo()).clock_scale === 1.1, JSON.stringify(await savedTodo()));
    await openPosMenu(); await clickText(".menu .mi", "탭 안 오른쪽 위"); await sleep(600);
    i = await info();
    check("다시 tr: float_clock_set_on(on:false)·시계 얼굴이 다시 보임", (await ev("window.__last.float_clock_set_on.on")) === false && i.pos === "tr" && i.face, JSON.stringify(i));
  }
  await boot({ seed: { ...shown, clock_pos: "desktop" } });
  {
    const a = await ev("window.__last.float_clock_set_on");
    check("desktop 으로 저장된 탭을 열면 float_clock_set_on(on:true)", a && a.on === true && (await calls("float_clock_set_on")) >= 1, JSON.stringify(a));
    await ev("window.__pushAction({ action: 'clock_pos', pos: 'br' })"); await sleep(900);
    const i = await info();
    check("바탕 시계 [위치] 요청(float:action clock_pos br) → 바탕화면에 둔 탭이 br 로", i && i.pos === "br" && i.vis === "visible", JSON.stringify(i));
    check("그때 바탕화면 시계는 꺼짐(set_on on:false)", (await ev("window.__last.float_clock_set_on.on")) === false);
  }

  // ───────── ⑦ 화면 나누기 — 포커스 없는 칸의 시계도 도는지 ─────────
  await boot({ seed: shown });
  {
    // 첫 할 일 탭이 있는 칸의 반대쪽 칸에 둘째 할 일 탭을 연다 — 두 칸에 하나씩
    await ev("import('/js/api.js').then((m) => m.act('ws_set_split', { on: true })).then(() => import('/js/state.js')).then((st) => { const ws = st.S.view.ws, side = ws.panes.left.some((i) => ws.instances[i].tool === 'todo') ? 'right' : 'left'; return import('/js/api.js').then((m) => m.act('ws_open', { tool: 'todo', side })); })"); await sleep(1800);
    await todo.rpc("clock_style_set", { values: { seconds: true } }); await sleep(1800);
    const ts = await ev("[...document.querySelectorAll('.pane .td-ck .ck-time')].filter((e) => e.getClientRects().length).map((e) => e.textContent)");
    check("두 칸 모두 시계가 보이고 둘 다 갱신(초 표시가 따라옴)", ts.length === 2 && ts.every((x) => /9:30:00/.test(x)), JSON.stringify(ts));
    await todo.rpc("clock_style_set", { values: { seconds: false } });
    await shot("dark-split");
  }

  // ───────── ⑧ 좁은 칸 ─────────
  await boot({ seed: { ...shown, clock_scale: 2.0, clock_pos: "tl" } });
  const full = (await info()).timePx;   // 본문 위에 둔 200% 시계의 글자 크기 — 머리 줄에서는 탭 줄 높이에 맞게 줄어 보인다(bar.js)
  for (const theme of ["dark", "light"]) {
    await boot({ theme, seed: { ...shown, clock_scale: 2.0 } });
    const wide = await info();
    check(`${theme}: 200% 시계가 머리 줄에서는 탭 줄 높이에 맞게 줄어 보임`, wide.timePx < full - 4 && wide.r.h <= 46.5, `${full} → ${wide.timePx}, 높이 ${wide.r.h}`);
    await size(560, 800); await sleep(1800);
    const nar = await info(), sv = await savedTodo();
    check(`${theme} 560px: data-narrow 표지·보이는 글자가 줄어듦·저장 배율은 그대로`, (await ev("document.querySelector('.pane').hasAttribute('data-narrow')")) && nar.timePx < full - 4 && nar.timePx <= wide.timePx && sv.clock_scale === 2, `${full} → ${wide.timePx} → ${nar.timePx} ${JSON.stringify(sv)}`);
    await audit(`${theme} 560px`);
    await contrast(`${theme} 560px`);
    await shot(`${theme}-narrow560`);
    await size(240, 800); await sleep(1800);
    check(`${theme} 240px: data-tight 표지`, await ev("document.querySelector('.pane').hasAttribute('data-tight')"));
    await audit(`${theme} 240px`);
    await shot(`${theme}-tight240`);
    await size(1360, 860); await sleep(2000);
    const back = await info();
    check(`${theme} 다시 넓히면 원래 크기로`, near(back.timePx, wide.timePx, 1), `${wide.timePx} → ${back.timePx}`);
  }
  for (const [name, seed] of POS.slice(1, 5)) {
    await boot({ seed: { ...shown, ...seed }, w: 560, h: 800 });
    await audit(`${name} 560px`);
    await size(240, 800); await sleep(1500);
    await audit(`${name} 240px`);
  }

  // ───────── ⑨ 옛·틀린 설정 값으로 열기, 모르는 키 보존 ─────────
  await boot({ seed: { clock: "analog", clock_size: "large", clock_controls_hidden: false } });   // 옛 판: 3단계 이름만·'보임'은 moved 가 없어 숨김
  {
    const i = await info();
    check("옛 설정(clock_size 'large'·moved 없음): tr·아날로그·단추 줄 숨김", i && i.pos === "tr" && !i.btns && (await ev("!!document.querySelector('.td-ck svg.ck-face')?.getClientRects().length")), JSON.stringify(i));
    await audit("옛 설정 아날로그");
    await shot("dark-legacy-analog");
  }
  await boot({ seed: { clock_pos: "엉뚱", clock_xy: [2, -1], clock_float: { x: true, y: "a" }, clock_locked: 1 } });
  {
    const i = await info();
    check("틀린 설정 값은 기본값으로(tr·시각 보임)", i && i.pos === "tr" && /9:30/.test(i.time || ""), JSON.stringify(i));
  }
  await boot({ seed: { ...shown, my_other_key: 7, page: "kanban" } });
  {
    await rightClickClock(); await clickText(".menu .mi", "크게"); await sleep(500);
    const s = await savedTodo();
    check("우클릭 [크게] → clock_scale 만 바뀌고 다른 todo 키 그대로", s.clock_scale === 1.1 && s.my_other_key === 7 && s.page === "kanban", JSON.stringify(s));
    await rightClickClock(); await clickText(".menu .mi", "표시 항목"); await sleep(250);
    const pick = (await menuTexts()).find((x) => x.includes("초")) || "";
    await clickText(".menu .mi", pick); await sleep(600);
    const s2 = await savedTodo();
    check("표시 항목 바꾸기('" + pick + "') → todo 키는 그대로(모양은 clock.style 로 저장)", pick !== "" && s2.clock_scale === 1.1 && s2.my_other_key === 7, JSON.stringify(s2));
    await todo.rpc("clock_style_set", { values: { seconds: false } });
  }

  // ───────── ⑩ 동기화가 설정을 바꿨다(R0739 4b, `hub:settings-changed`) — 열려 있던 시계는 새 값을 따르고, 다음 [+] 저장이 옛 값을 되쓰지 않는다 ─────────
  {
    await boot({ seed: { ...shown, clock_scale: 1.0 } });
    check("동기화 알림 전: 배율 100%", (await info()).pct === "100%", String((await info()).pct));
    await ev("(() => { window.__settings.todo.clock_scale = 1.5; document.dispatchEvent(new CustomEvent('hub:settings-changed')); })()"); await sleep(900);
    check("알림 뒤: 열린 시계가 받은 배율(150%)로 바뀜", (await info()).pct === "150%", String((await info()).pct));
    await click(".td-ck .btn[aria-label='시계 크게']"); await sleep(600);
    const s = await savedTodo();
    check("그다음 [+] 는 받은 값에서 한 단계(1.6) — 옛 값(1.0 → 1.1)으로 되쓰지 않음", s.clock_scale === 1.6, JSON.stringify(s));
  }
} catch (e) { check("시험 중 예외 없음", false, e.stack); }
await T.finish();
