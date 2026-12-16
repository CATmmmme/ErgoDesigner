// 밝게 테마 첫 마디(R0662)·대표색 1회차 허브 몫(R0660 W7) 화면 시험 — 헤드리스 크롬 + 가짜 Tauri.
// ① W7: 설정 줄을 연 채·바로가기 화면을 연 채 밖에서 대표색이 바뀌어도 견본 눌림·고르개 값·글머리 대체색이 따라간다.
// ② 값 표: 어둡게는 밝게 값이 새지 않고(--acc-ink 없음·color-scheme 그대로), 밝게는 핵심 값이 정해진 대로 선다.
// ③ 밝게 화면: 주 화면·도구·설정·대화 상자·메뉴·떠 있는 창마다 문서 뿌리에 `data-theme="light"` 를 붙여(테마를 붙이는 앱 쪽 길은 둘째 마디)
//    글자와 바탕의 명암비(글자 4.5:1, 큰 글자·그림 3:1)를 계산된 색으로 재고, 어두운 값이 남은 자리(밝은 판 위 어두운 조각)를 찾는다.
//    DrawBOM 에서 온 사용자의 색(어둡게·밝게·CAD·직접 고른 색 — tests/fixtures/drawbom_look.json, 실제 계산과 같은지는 drawbom-theme 시험이 본다)도 같은 화면·같은 잣대로 잰다.
// ④ 캡처: 어둡게·밝게 같은 화면을 `<테마>-<화면>.png` 로 낸다(표본 자료만).
// 사용: node tests/web/theme_check.mjs <크롬 경로> <캡처 폴더> [<todo_serve 경로>]   — 셋째를 주면 할 일 화면도 규칙 서버로 본다
import { readFileSync } from "node:fs";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { launch, fixture } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/theme_check.mjs <크롬 경로> <캡처 폴더> [<todo_serve 경로>]"); process.exit(2); }

/** 뿌리에 테마를 붙이는 시작 글 — 주소의 theme=light 를 읽는다(어둡게는 안 붙임 = 없음) */
const BOOT_THEME = `(() => { const t = new URLSearchParams(location.search).get("theme"); if (!t) return; const set = () => document.documentElement && document.documentElement.setAttribute("data-theme", t); set(); new MutationObserver(set).observe(document, { childList: true }); })()`;

/** 화면 안에서 도는 검사 — 글자·그림의 명암비, 밝은 판 위 어두운 조각. 계산된 색만 쓴다(색 식은 쓰지 않는다) */
function auditPage(opts) {
  const parse = (s) => {
    let m = /^rgba?\(([^)]+)\)/.exec(s);
    if (m) { const p = m[1].split(/[ ,/]+/).filter(Boolean).map(Number); return [p[0], p[1], p[2], p.length > 3 ? p[3] : 1]; }
    m = /^color\(srgb ([^)]+)\)/.exec(s);
    if (m) { const p = m[1].split(/[ /]+/).filter(Boolean).map(Number); return [p[0] * 255, p[1] * 255, p[2] * 255, p.length > 3 ? p[3] : 1]; }
    return null;
  };
  const over = (top, bot) => [0, 1, 2].map((i) => top[i] * top[3] + bot[i] * (1 - top[3]));
  const lum = (c) => { const f = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); }; return 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]); };
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  /** 요소 한 겹의 바탕(그림 줄은 색 끝들의 평균, url 은 뺀다) → [r,g,b,a] 목록(위 → 아래) */
  const layers = (cs) => {
    const out = [];
    const img = (cs.backgroundImage || "").replace(/url\((?:[^()]|\([^)]*\))*\)/g, "");
    const cols = img.match(/rgba?\([^)]*\)|color\(srgb[^)]*\)/g);
    if (cols && /gradient/.test(img)) { const ps = cols.map(parse).filter(Boolean); if (ps.length) out.push([0, 1, 2, 3].map((i) => ps.reduce((a, p) => a + p[i], 0) / ps.length)); }
    const bg = parse(cs.backgroundColor); if (bg && bg[3] > 0) out.push(bg);
    return out;
  };
  /** 요소 뒤의 바탕색(조상을 거슬러 불투명 한 겹을 만날 때까지 쌓아 아래부터 합성) */
  const behind = (el) => {
    const stack = [];
    for (let e = el; e; e = e.parentElement) {
      const ls = layers(getComputedStyle(e));
      for (const l of ls) { stack.push(l); if (l[3] >= 0.99) { e = null; break; } }
      if (!e) break;
    }
    const app = document.querySelector("#app"), win = app && parse(getComputedStyle(app).backgroundColor);   // #app 밖에 떠 있는 것(크기 손잡이)도 창 바탕 위에 그려진다
    let base = win && win[3] > 0 ? win : [255, 255, 255];
    for (let i = stack.length - 1; i >= 0; i--) base = over(stack[i], base);
    return base;
  };
  const opacityOf = (el) => { let o = 1; for (let e = el; e; e = e.parentElement) o *= parseFloat(getComputedStyle(e).opacity); return o; };
  const shown = (el) => {
    const r = el.getBoundingClientRect(); if (r.width <= 0 || r.height <= 0) return false;
    if (r.right < 0 || r.bottom < 0 || r.left > innerWidth || r.top > innerHeight) return false;
    for (let e = el; e; e = e.parentElement) { const cs = getComputedStyle(e); if (cs.visibility === "hidden" || cs.display === "none") return false; }
    return !(opacityOf(el) < 0.05);
  };
  const tag = (el) => (el.tagName.toLowerCase() + (el.classList.length ? "." + [...el.classList].slice(0, 2).join(".") : "")) + (el.closest("[class]") && el.closest("[class]") !== el ? " < " + [...el.closest("[class]").classList].slice(0, 1).join(".") : "");
  const fails = [], dark = [];
  let checked = 0, icons = 0;
  const skip = (el) => el.closest(opts.exempt || "x-none");

  // 글자
  const all = [...document.querySelectorAll("body *")];
  for (const el of all) {
    if (["SCRIPT", "STYLE", "SVG", "PATH", "CANVAS"].includes(el.tagName.toUpperCase()) || el.closest("svg")) continue;
    const cs = getComputedStyle(el);
    const field = ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName);
    const own = [...el.childNodes].some((n) => n.nodeType === 3 && n.textContent.trim());
    if (!own && !field) continue;
    if (field && el.type === "checkbox" || el.type === "radio" || el.type === "color" || el.type === "range" || el.type === "file") continue;
    if (!shown(el) || el.closest(":disabled") || skip(el)) continue;
    const bg = behind(el);
    const fs = parseFloat(cs.fontSize), bold = parseInt(cs.fontWeight, 10) >= 700;
    const need = fs >= 24 || (fs >= 18.66 && bold) ? 3 : el.closest(opts.sel || "x-none") ? 3.5 : 4.5;
    const test = (colorStr, what) => {
      const c = parse(colorStr); if (!c) return;
      const a = c[3] * opacityOf(el);
      const fg = over([c[0], c[1], c[2], a], bg);
      const r = ratio(fg, bg); checked++;
      if (r < need) fails.push({ what, el: tag(el), text: (el.value || el.textContent || "").trim().slice(0, 14), ratio: +r.toFixed(2), need, fg: fg.map(Math.round).join(","), bg: bg.map(Math.round).join(",") });
    };
    if (field) {
      if ((el.value || el.tagName === "SELECT")) test(cs.color, "입력 글자");
      if (el.placeholder && !el.value) test(getComputedStyle(el, "::placeholder").color, "안내 글자");
    } else test(cs.color, "글자");
  }
  // 그림(선·채움이 currentColor 인 도형) 3:1
  for (const el of document.querySelectorAll("svg path, svg circle, svg rect, svg line, svg polyline, svg polygon")) {
    if (!shown(el) || el.closest(":disabled") || skip(el)) continue;
    const cs = getComputedStyle(el);
    const col = cs.stroke !== "none" && parseFloat(cs.strokeWidth) > 0 ? cs.stroke : cs.fill !== "none" ? cs.fill : null;
    const c = col && parse(col); if (!c) continue;
    const root = el.closest("svg");
    const bg = behind(root);
    const fg = over([c[0], c[1], c[2], c[3] * opacityOf(el)], bg);
    const r = ratio(fg, bg); icons++;
    if (r < 3) fails.push({ what: "그림", el: tag(root), text: "", ratio: +r.toFixed(2), need: 3, fg: fg.map(Math.round).join(","), bg: bg.map(Math.round).join(",") });
  }
  // 어두운 조각 — 자기 바탕이 있는 칸의 합성 색이 어둡고 무채색(채움 색·뜻 있는 색은 제외), 6×6 이상
  for (const el of all) {
    if (el.closest("svg") || !shown(el) || skip(el)) continue;
    const r = el.getBoundingClientRect(); if (r.width < 6 || r.height < 6) continue;
    const cs = getComputedStyle(el);
    const own = layers(cs).filter((l) => l[3] >= 0.3);
    if (!own.length) continue;
    const eff = behind(el);
    const spread = Math.max(eff[0], eff[1], eff[2]) - Math.min(eff[0], eff[1], eff[2]);
    if (lum(eff) < 0.12 && spread < 48) dark.push({ el: tag(el), eff: eff.map(Math.round).join(","), size: Math.round(r.width) + "x" + Math.round(r.height) });
  }
  return { checked, icons, fails, dark };
}

const AUDIT = `(${auditPage.toString()})`;
// 할 일 화면용 규칙 서버(셋째 인자를 줬을 때만) — 같은 정적 서버의 `/__rpc` 를 route 로 이 서버에 잇는다
const todo = serveBin ? startTodoServe(serveBin, "drawbom-theme-todo-") : null;
const LOOKS = JSON.parse(fixture("drawbom_look.json"));
const T = await launch(chrome, outDir, { mocks: ["mock_accent.js"], prelude: `window.__looks = ${JSON.stringify(LOOKS)};`, route: todo?.route });
const { A, check, sleep } = T;
const { ev, click, clickText, size, waitFor, texts } = A;
if (todo) {
  const rpc = todo.rpc;
  const seed = JSON.parse(readFileSync(resolve(here, "../fixtures/todo/seed.json"), "utf8"));
  const st = await rpc("state"); const cols = st.board.columns.map((c) => c.id);
  for (const t of seed.tasks) await rpc("save_form", { form: { title: t.title, cid: cols[t.col], priority: t.priority, start: t.start, due: t.due, note: t.note, label: t.label } });
  for (const s of seed.schedules) await rpc("sched_save", { form: s });
  for (const m of seed.meetings) await rpc("meeting_new", m);
  const ids = []; for (const m of seed.memos) ids.push((await rpc("memo_new", m)).id);
  await rpc("memo_link", { source: ids[0], target: ids[1] });
}
const FLOAT_FIX = Object.fromEntries(["clock_digital", "clock_analog", "clock_analog_large", "clock_digital_max"].map((n) => [n, JSON.parse(readFileSync(join(here, "../fixtures/float", n + ".json"), "utf8"))]));

/** 표본 바로가기 — 종류·색 라벨·글자 배지·분류 둘 */
const SC_SEED = { version: 1, columns: "자동", size: "보통", categories: [
  { name: "표본 도구", items: [
    { name: "표본 폴더", kind: "folder", target: "C:/표본/폴더", args: "", workdir: "", badge: "", id: "s00000001", label: "red", note: "메모 한 줄" },
    { name: "표본 프로그램", kind: "file", target: "C:/표본/앱.exe", args: "", workdir: "", badge: "", id: "s00000002", label: "blue", icon: { kind: "badge", text: "표", color: "green" } },
    { name: "표본 웹", kind: "url", target: "https://example.com", args: "", workdir: "", badge: "웹", id: "s00000003", label: "" },
    { name: "표본 명령", kind: "cmd", target: "echo", args: "1", workdir: "", badge: "", id: "s00000004", label: "orange" },
    { name: "기본 대표색 글머리", kind: "file", target: "표본.exe", args: "", workdir: "", badge: "", id: "s00000005", label: "", icon: { kind: "badge", text: "기", color: "없어진태그" } } ] },
  { name: "둘째 분류", items: [{ name: "분류 둘의 항목", kind: "folder", target: "C:/표본/둘", args: "", workdir: "", badge: "", id: "s00000006", label: "purple" }] },
] };

/** 한 화면을 보이고(setup) 다음을 한다: 밝게면 명암비·어두운 조각 검사, 둘 다 캡처 */
/** 두 테마가 같은 모양이라 밝게 때문이 아닌 것 — 바로가기 색 라벨 칩·글자 배지(런타임 contrastText 가 고른 글자색), 시계 눈금 테두리(눈금·바늘이 눈금판을 나타냄) */
const EXEMPT = ".sc-chip, .sc-ico.badge, .ck-ring";
const LABEL = { light: "밝게" };
const REPORT = { dark: [], fails: 0, checked: 0, icons: 0, shots: [] };
async function look(mode, name, theme) {
  await sleep(250);
  await A.shot(`${mode}-${name}`);
  REPORT.shots.push(`${mode}-${name}`);
  if (mode === "dark") return;
  // DrawBOM 색의 고른 줄·할 일 카드의 상태 글자는 원본과 같은 바탕·글자색이라 4.5:1 보다 낮다(가장 낮은 곳 3.61) — 3.5 아래로 내려가는 것만 막는다
  const r = await ev(`${AUDIT}(${JSON.stringify({ exempt: EXEMPT, sel: mode === theme ? "" : ".bk-row.sel, .dp-tr.sel, .td-card" })})`);
  REPORT.checked += r.checked; REPORT.icons += r.icons; REPORT.fails += r.fails.length;
  check(`${LABEL[mode] || mode} ${name}: 글자 ${r.checked}곳 4.5:1(큰 글자 3:1)·그림 ${r.icons}곳 3:1 이상`, r.fails.length === 0, JSON.stringify(r.fails.slice(0, 6)));
  if (theme === "light") check(`${LABEL[mode] || mode} ${name}: 밝은 판 위 어두운 무채색 조각 0`, r.dark.length === 0, JSON.stringify(r.dark.slice(0, 6)));
}
const esc = async () => { await ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`); await sleep(150); };

async function inject() {
  await A.send("Page.addScriptToEvaluateOnNewDocument", { source: BOOT_THEME });
  await A.send("Page.addScriptToEvaluateOnNewDocument", { source: `window.__FIXTURES = ${JSON.stringify(FLOAT_FIX)};` });
  await A.send("Page.addScriptToEvaluateOnNewDocument", { source: NORM });
}
/** 계산된 색 글을 #rrggbb 로 맞춘다 — 크롬이 color-mix 를 `color(srgb …)` 로 돌려주므로 캔버스에 칠해 읽는다 */
const NORM = `window.__norm = (s) => { const c = document.createElement("canvas"); c.width = c.height = 1; const g = c.getContext("2d", { willReadFrequently: true }); g.fillStyle = "#000"; g.fillStyle = s; g.fillRect(0, 0, 1, 1); const [r, gg, b, a] = g.getImageData(0, 0, 1, 1).data; return a === 255 ? "#" + [r, gg, b].map((x) => x.toString(16).padStart(2, "0")).join("") : "rgba(" + r + "," + gg + "," + b + "," + (a / 255).toFixed(3) + ")"; }`;

try {
  await size(1360, 860);
  await inject();

  // ───────── W7. 밖에서 대표색이 바뀌면 열려 있는 설정 줄이 따라간다
  {
    await T.open();
    await ev("import('/js/settings.js').then((m) => m.openSettings('window')), true");
    await waitFor("document.querySelector('.set-sw')", 4000);
    check("W7 준비: 보라 견본이 눌려 있고 고르개가 보라", (await ev("document.querySelector('.set-sw[title$=\"#9b5cff\"]').getAttribute('aria-pressed')")) === "true" && (await ev("document.querySelector('.set-win input.set-color').value")) === "#9b5cff");
    await ev("window.__emit('appcolor:changed', window.__accPink), true");   // 런처·다른 창이 바꿨다(이 줄은 열린 채)
    await sleep(150);
    check("W7: 밖에서 분홍으로 바뀌면 분홍 견본이 눌리고 보라는 풀림", (await ev("document.querySelector('.set-sw[title$=\"#ff5c8a\"]').getAttribute('aria-pressed')")) === "true" && (await ev("document.querySelector('.set-sw[title$=\"#9b5cff\"]').getAttribute('aria-pressed')")) === "false");
    check("W7: 밖에서 바뀌면 자유 색 고르개 값도 분홍", (await ev("document.querySelector('.set-win input.set-color').value")) === "#ff5c8a");
    await ev("window.__emit('appcolor:changed', Object.assign({}, window.__accPink, { is_default: true, b: '#9b5cff' })), true");
    await sleep(150);
    check("W7: 기본색으로 돌아오면 다시 보라 견본·고르개", (await ev("document.querySelector('.set-sw[title$=\"#9b5cff\"]').getAttribute('aria-pressed')")) === "true" && (await ev("document.querySelector('.set-win input.set-color').value")) === "#9b5cff");
  }
  // 바로가기 글머리(색 이름이 사라진 글자 배지)의 대체색은 지금 대표색 — 화면을 연 채 바뀌어도 다시 그려진다
  {
    await T.open();
    await ev(`window.__sc.external({ version: 1, columns: "자동", size: "보통", categories: [{ name: "표본", items: [{ name: "표본 앱", kind: "file", target: "표본.exe", args: "", workdir: "", badge: "", id: "s00000001", icon: { kind: "badge", text: "표", color: "없어진태그" } }] }] }), true`);
    await waitFor("document.querySelector('.sc-ico.badge')", 7000);
    const bg = () => ev("window.__norm(getComputedStyle(document.querySelector('.sc-ico.badge')).backgroundColor)");
    check("W7 준비: 색 이름이 사라진 글자 배지가 기본 보라(#9b5cff)", (await bg()) === "#9b5cff", await bg());
    await ev("window.__emit('appcolor:changed', window.__accPink), true");
    await sleep(500);
    check("W7: 대표색이 밖에서 분홍으로 바뀌면 열려 있는 바로가기 글머리도 분홍(#ff5c8a)", (await bg()) === "#ff5c8a", await bg());
  }

  // ───────── 값 표 — 어둡게는 새지 않고 밝게는 정해진 값
  const vars = (names) => ev(`(() => { const cs = getComputedStyle(document.documentElement); return ${JSON.stringify(names)}.map((n) => cs.getPropertyValue(n).trim()); })()`);
  const NAMES = ["--bg", "--text", "--text-muted", "--text-faint", "--primary", "--primary-ink", "--acc-ink", "--acc-mid", "--on-primary", "--ok-ink", "--warn-ink", "--error-ink", "--sat-ink", "--scheme"];
  await T.open();
  {
    const v = await vars(NAMES);
    check("어둡게: 값 표가 지금 값 그대로(--bg #0c0d11·--text-faint #a8a8a8·--primary 보라·--acc-ink 없음·--scheme 없음)", v[0] === "#0c0d11" && v[3] === "#a8a8a8" && v[4] === "#9b5cff" && v[6] === "" && v[13] === "", v.join(" "));
    check("어둡게: 문서 뿌리 color-scheme 은 그대로(normal)", (await ev("getComputedStyle(document.documentElement).colorScheme")) === "normal");
    check("어둡게: 포인트 채움은 어둡게와 같은 보라·채움 위 글자 #0d0e12", v[7] === "#9b5cff" && v[8] === "#0d0e12", v.join(" "));
  }
  await T.open("?theme=light");
  {
    const v = await vars(NAMES);
    check("밝게: 뿌리 data-theme=light 와 color-scheme light", (await ev("document.documentElement.dataset.theme")) === "light" && (await ev("getComputedStyle(document.documentElement).colorScheme")) === "light");
    check("밝게: 값 표 핵심(--bg #d8dbe1·--text #1e2124·--text-muted #464c53·--text-faint #596068)", v[0] === "#d8dbe1" && v[1] === "#1e2124" && v[2] === "#464c53" && v[3] === "#596068", v.join(" "));
    check("밝게: --acc-ink #4e2e80 · --primary·--primary-ink 가 그것을 가리킴", v[6] === "#4e2e80" && v[4] === "#4e2e80" && v[5] === "#4e2e80", v.join(" "));
    check("밝게: 뜻 있는 색은 글자용 -ink(ok #2c6b46·warn #7a5514·error #a33c36·토요일 #245fca)", v[9] === "#2c6b46" && v[10] === "#7a5514" && v[11] === "#a33c36" && v[12] === "#245fca", v.join(" "));
    check("밝게: 채움 위 글자 #0d0e12·포인트 채움 보라는 어둡게와 같음", v[8] === "#0d0e12" && v[7] === "#9b5cff", v.join(" "));
    const g = await ev("getComputedStyle(document.querySelector('.pane')).backgroundImage");
    check("밝게: 큰 아이콘 도형(배경 아이콘) 불투명도 .18", decodeURIComponent(g).includes(".18"), g.slice(0, 160));
  }
  await T.open();
  {
    const g = decodeURIComponent(await ev("getComputedStyle(document.querySelector('.pane')).backgroundImage"));
    check("어둡게: 큰 아이콘 도형 불투명도는 지금 값(.24)", g.includes(".24"), g.slice(0, 160));
  }

  // ───────── 화면 한 바퀴 — 어둡게·밝게·DrawBOM 색 넷
  for (const [mode, theme, Q] of [["dark", "dark", "t=1"], ["light", "light", "theme=light"], ...Object.entries(LOOKS).map(([k, l]) => [`drawbom-${k}`, l.theme, `look=${k}`])]) {
    const own = mode === theme; // 허브 자기 모양(DrawBOM 색이 아님)
    const open = () => T.open("?" + Q);
    await size(1360, 860);

    // 바로가기(표본 자료)
    await open();
    await ev(`window.__sc.external(${JSON.stringify(SC_SEED)}), true`);
    await waitFor("document.querySelectorAll('.sc-ico').length >= 5", 7000);
    await look(mode, "main-shortcuts", theme);

    // 도구 모음(머리 줄 [+] 단추로 연 판)
    await click(".head button[data-opener]"); await sleep(250);
    await look(mode, "toolbox-open", theme);
    await esc(); await sleep(150);

    // 머리 줄 글자 크기 메뉴
    await clickText(".head button", "글자 크기"); await sleep(200);
    await look(mode, "menu-fontsize", theme);
    await esc(); await sleep(100);

    // 상태 줄 단계(경고·오류)
    await ev(`import('/js/status.js').then((m) => m.say("표본 경고 글 — 상태 줄", "warn")), true`); await sleep(150);
    await look(mode, "status-warn", theme);
    await ev(`import('/js/status.js').then((m) => m.say("표본 오류 글 — 상태 줄", "error")), true`); await sleep(150);
    await look(mode, "status-error", theme);
    await ev(`import('/js/status.js').then((m) => m.say("표본 알림 글 — 상태 줄", "ok")), true`); await sleep(150);

    // 도구
    await open();
    await T.openTool("도면 복사");
    await look(mode, "tool-drawing-path", theme);
    await open();
    await T.openTool("도면 검색");
    await waitFor("document.querySelector('.di-count') && document.querySelector('.di-count').textContent !== '색인 읽는 중…'", 5000);
    await ev(`(() => { const q = document.querySelector('.di-query'); q.value = "제품001"; q.dispatchEvent(new Event('input', { bubbles: true })); })()`); await sleep(500);
    if ((await ev("document.querySelectorAll('.di-table .dp-tr').length")) > 0) { await click(".di-table .dp-tr", 0); await sleep(150); await ev(`(() => { const t = document.querySelector('.di-table .dp-tr'); t.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); })()`); await sleep(300); }
    await look(mode, "tool-drawing-index", theme);
    await open();
    await T.openTool("BOM 비교");
    await ev(`window.__clip = ${JSON.stringify(fixture("bom_compare", "a.txt"))}, true`);
    await clickText(".t-bom-compare .btn", "A 붙여넣기"); await sleep(200);
    await ev(`window.__clip = ${JSON.stringify(fixture("bom_compare", "warn.txt"))}, true`);
    await clickText(".t-bom-compare .btn", "B 붙여넣기"); await sleep(300);
    if (await A.visible(".t-bom-compare .bk-fold")) { await clickText(".t-bom-compare .btn", "≡ 메뉴"); await sleep(200); }
    await clickText(".t-bom-compare .btn", "비교").catch(() => {}); await sleep(200);
    await look(mode, "tool-bom-compare-warn", theme);
    await ev(`window.__clip = ${JSON.stringify(fixture("bom_compare", "b.txt"))}, true`);
    await clickText(".t-bom-compare .btn", "B 붙여넣기").catch(() => {}); await sleep(300);
    const rowsN = await ev("document.querySelectorAll('.t-bom-compare .bk-row').length");
    check(`${mode} 준비: BOM 비교 결과 줄이 있음(색 뜻 확인용)`, rowsN > 0, String(rowsN));
    if (rowsN > 0) { await click(".t-bom-compare .bk-row", 0); await sleep(150); }
    await look(mode, "tool-bom-compare-result", theme);
    if (rowsN > 1) { await click(".t-bom-compare .bk-row", 1); await sleep(150); } // 삭제 줄을 고르면 — 고른 줄 바탕 위의 빨강
    await look(mode, "tool-bom-compare-removed", theme);
    await open();
    await T.openTool("BOM 검사");
    await look(mode, "tool-bom-check", theme);
    await open();
    await T.openTool("도면 수정");
    await look(mode, "tool-dwg-edit", theme);
    await ev(`(() => { const s = document.querySelector(".t-dwg-edit .bk-menu .bk-sel"); s.value = "레이어 정리"; s.dispatchEvent(new Event("change", { bubbles: true })); })()`); await sleep(250);
    await clickText(".t-dwg-edit .btn", "규칙 편집…"); await sleep(500);
    check(`${mode} 준비: 도면 수정 규칙 창이 뜸`, await ev("!!document.querySelector('.t-dwg-rules')"));
    await look(mode, "dialog-dwg-rules", theme);
    await esc();

    // 설정 창 — 쪽마다
    await open();
    await ev("import('/js/settings.js').then((m) => m.openSettings('io')), true");
    await waitFor("document.querySelector('.set-win')", 4000); await sleep(400);
    for (const [key, label] of [["io", "내보내기·가져오기"], ["location", "저장 위치"], ["update", "업데이트"], ["window", "창·알림"], ["clock", "시계"], ["tags", "태그"], ["sync", "할 일 동기화"]]) {
      await clickText(".set-nav-i", label); await sleep(500);
      await look(mode, `settings-${key}`, theme);
    }
    await esc(); await sleep(150);

    // 대화 상자
    await open();
    await ev(`import('/js/dialog.js').then((m) => { m.info("표본 안내", "안내 글입니다. 두 번째 줄은 조금 더 깁니다.\\n세 번째 줄.", ""); }), true`); await sleep(250);
    await look(mode, "dialog-info", theme); await esc();
    await ev(`import('/js/dialog.js').then((m) => { m.info("표본 경고", "경고 글입니다 — 조심하세요.", "warn"); }), true`); await sleep(250);
    await look(mode, "dialog-warn", theme); await esc();
    await ev(`import('/js/dialog.js').then((m) => { m.info("표본 오류", "오류 글입니다 — 되지 않았습니다.", "error"); }), true`); await sleep(250);
    await look(mode, "dialog-error", theme); await esc();
    await ev(`import('/js/dialog.js').then((m) => { m.confirmBox("표본 확인", "이 항목을 지울까요?", "지우기"); }), true`); await sleep(250);
    await look(mode, "dialog-confirm", theme); await esc();
    await ev(`import('/js/dialog.js').then((m) => { m.promptBox("표본 이름", "이름", "표본 이름"); }), true`); await sleep(250);
    await look(mode, "dialog-prompt", theme); await esc();

    // 태그 관리
    await ev("import('/js/tags.js').then((m) => m.openTagManager('tabs')), true"); await sleep(500);
    await look(mode, "dialog-tag-manager", theme); await esc(); await esc();

    // 할 일 관리(규칙 서버가 있을 때)
    if (todo) {
      await open();
      await T.openTool("할 일 관리");
      await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000); await sleep(500);
      await look(mode, "tool-todo", theme);
      {   // C10: 밝게에서 칸반 카드는 열(검정 알파)보다 밝은 판 쪽(--card)으로 — 검정 알파가 두 번 겹쳐 열보다 짙어지지 않는다. 어둡게는 지금 값(흰 알파)
        const c = await ev(`(() => { const cs = getComputedStyle(document.querySelector('.t-todo .td-card')); const v = (n) => window.__norm(getComputedStyle(document.documentElement).getPropertyValue(n).trim()); return [window.__norm(cs.backgroundColor), v('--card'), v('--btn')]; })()`);
        if (theme === "light") check("C10 밝게 카드: 바탕이 열 위에서 더 밝은 판 쪽(--card)", c[0] === c[1], c.join(" vs "));
        else if (own) check("C10 어둡게 카드: 지금처럼 흰 알파 바탕(--btn)", c[0] === c[2] && c[0].startsWith("rgba(255,255,255"), c.join(" vs "));
      }
      await ev(`(() => { const c = document.querySelector('.t-todo .td-card'); c.dispatchEvent(new MouseEvent('dblclick', { bubbles: true })); })()`); await sleep(500);
      if (await ev("!!document.querySelector('.dialog, .td-dlg, .scrim')")) await look(mode, "dialog-todo-task", theme);
      await esc(); await esc();
    }

    // 떠 있는 창
    const F = (page, q) => A.send("Page.navigate", { url: T.base + "float/" + page + ".html" + q + (q.includes("?") ? "&" : "?") + Q }).then(() => waitFor("window.__calls && window.__calls.includes('float_ready')", 8000)).then(() => sleep(400));
    await size(320, 520);
    await F("toolbox", "?kind=toolbox&payload=" + encodeURIComponent(JSON.stringify({ side: "left", ontop: false })));
    await look(mode, "float-toolbox", theme);
    // 떠 있는 창도 알림 하나로 테마를 따라간다(주 창과 같은 길 — accent.js)
    {
      const other = theme === "light" ? "dark" : "light";
      const attr = () => ev("document.documentElement.getAttribute('data-theme')");
      const was = await attr();
      await ev(`window.__accOutside(${JSON.stringify(other)}), true`);
      const moved = await attr();
      await ev(`window.__accOutside(${JSON.stringify(theme)}), true`);
      if (!own) check(`regression_ 떠 있는 창(${mode}): 밖에서 테마가 바뀌어도 DrawBOM 색 그대로`, moved === was && (await ev("document.documentElement.style.getPropertyValue('--bg')")) === LOOKS[Q.slice(5)].vars["--bg"], `${was}/${moved}`);
      else check(`떠 있는 창(${theme}): 밖의 테마 바뀜 알림이 뿌리 속성에 붙고 떼짐`, was === (theme === "light" ? "light" : null) && moved === (other === "light" ? "light" : null) && (await attr()) === was, `${was}/${moved}`);
    }
    await size(560, 420);
    await F("tab", "?kind=tab&key=shortcuts");
    await ev(`window.__sc.external(${JSON.stringify(SC_SEED)}), true`); await waitFor("document.querySelectorAll('.sc-ico').length >= 5", 7000).catch(() => {}); await sleep(300);
    await look(mode, "float-tab", theme);
    {   // C9: 떠 있는 탭 창의 내용 영역 — 밝게는 다른 떠 있는 창(도구 모음·회의·알람)처럼 판 위에 놓이고, 어둡게는 지금처럼 판 없이 창 바탕 위
      const st = await ev(`(() => { const cs = getComputedStyle(document.querySelector('.stage')); return [cs.backgroundImage, cs.backgroundColor, cs.borderTopWidth]; })()`);
      if (theme === "light") check("C9 밝게 떠 있는 탭: 내용 영역(.stage)에 판(그림 바탕)이 깔림", /gradient/.test(st[0]) && st[2] === "1px", st.join(" | "));
      else check("C9 어둡게 떠 있는 탭: 내용 영역은 지금처럼 판 없음(바탕 그림 없음·투명)", st[0] === "none" && st[1] === "rgba(0, 0, 0, 0)" && st[2] === "0px", st.join(" | "));
    }
    for (const fx of ["clock_digital", "clock_analog_large"]) {
      await size(460, 300);
      await A.send("Page.navigate", { url: T.base + "float/clock.html?kind=clock&fixture=" + fx + "&" + Q });
      await waitFor("window.__calls && window.__calls.includes('float_ready')", 8000);
      await ev(`Object.assign(window.__clockState, { on: true }); Object.assign(window.__clockStyle, { show_next: true })`); await sleep(1400);
      await look(mode, `float-${fx.replace("_", "-")}`, theme);
    }
    await size(360, 300);
    await F("meeting", "?kind=meeting&key=m1&payload=" + encodeURIComponent(JSON.stringify({ ontop: false })));
    await sleep(2300);
    await look(mode, "float-meeting", theme);
    await size(460, 420);
    const ROWS = [{ id: "t1", title: "표본 할 일 알람", at: "2026-11-18T09:30:00", text: "11/18 09:30" }, { id: "t2", title: "두 번째 표본 알람", at: "2026-11-18T09:30:00", text: "11/18 09:30" }];
    await F("alarm", "?kind=alarm&payload=" + encodeURIComponent(JSON.stringify({ kind: "missed", note: "앱이 꺼져 있던 사이 지난 알람이 있습니다.", rows: ROWS })));
    await look(mode, "float-alarm", theme);
    await size(460, 260);
    await F("alarm", "?kind=alarm&payload=" + encodeURIComponent(JSON.stringify({ kind: "notice", title: "쉬는 시간 — 점심", text: "점심 시작(12:00~13:00)" })));
    await look(mode, "float-alarm-notice", theme);
  }
} catch (e) { check("시험이 끝까지 돌았다", false, e && e.stack || e); } finally {
  console.log(`\n밝게 검사 합계: 글자 ${REPORT.checked}곳·그림 ${REPORT.icons}곳·미달 ${REPORT.fails}·캡처 ${REPORT.shots.length}장`);
  await T.finish();
}
