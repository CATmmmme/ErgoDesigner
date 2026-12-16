// 밝게 테마 화면 시험(R0662) — 앱을 실제로 띄워 주 화면·판·대화 상자마다 어둡게·밝게로 캡처하고,
// 밝게(<html data-theme="light">)에서 ① 글자·아이콘과 그 바탕의 명암비(글자 4.5:1, 큰 글자·아이콘 3:1) ② 어둡게 값이 남은 어두운 조각을 잰다.
// 또 밝게 화면에서도 인쇄·흰 종이·어두운 판 내보내기가 어둡게 화면과 같은 결과인지 비교한다.
// 사용: node theme_screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>
// 브라우저 안 새 볼트(빈 프로필)와 표본 노트만 쓴다 — 사용자 볼트·서버 동기화는 건드리지 않는다. 로그에는 문서 내용·제목을 찍지 않는다(선택자·색·수만).
import { writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { launchEdge } from "./cdp.mjs";
import { PRINT_NOTE_BODY, printAuditExpr } from "./print-audit.mjs";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node theme_screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
const t0 = Date.now();
const at = () => ` [${((Date.now() - t0) / 1000).toFixed(1)}s]`; // 항목마다 시작 뒤 경과 시간 — 느려지는 구간을 숫자로 찾는다
function check(name, ok, detail = "") {
  if (ok) { pass++; console.log("ok - " + name + at()); }
  else { fail++; console.log("not ok - " + name + at() + (detail ? " — " + detail : "")); }
}

const cdp = launchEdge(edge, { profilePrefix: "odyssey-screen-profile-", outDir, logMax: 6000, timeout: 20000, shotDelay: 400 });
const { proc, events, send, page, ev, waitFor, shot, cleanup, connect } = cdp;
const click = (sel) => ev(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return false; el.click(); return true; })()`);
const css = (sel, prop) => ev(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); return el ? getComputedStyle(el).getPropertyValue(${JSON.stringify(prop)}) : null; })()`);
const count = (sel) => ev(`document.querySelectorAll(${JSON.stringify(sel)}).length`);
const key = (k, mods = {}) => ev(`document.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(k)}, ctrlKey: ${!!mods.ctrl}, altKey: ${!!mods.alt}, shiftKey: ${!!mods.shift}, bubbles: true }))`);

try {
  // 1) Edge 가 연 디버그 포트 찾기
  await connect();
  await page("Runtime.enable");
  await page("Log.enable");
  await page("Page.enable");
  await send("Browser.setDownloadBehavior", { behavior: "deny" }).catch(() => {}); // 내보내기 시험이 내려받기 폴더에 파일을 남기지 않게
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  // 흔들림 단서(R0463): 페이지마다 처음부터 테마·배경 켬끔이 바뀐 시각을 남긴다(배경 webp 받은 시각과 맞춰 봄)
  // 이 스크립트가 도는 때는 아직 <html> 이 없을 수 있어(observe(null) 예외 — R0464 에서 '화면 오류 0' 을 깨뜨림) document 를 통째로 본다
  await page("Page.addScriptToEvaluateOnNewDocument", { source: `window.__attrLog = []; new MutationObserver((ms) => { for (const m of ms) if (m.target === document.documentElement) window.__attrLog.push([Math.round(performance.now()), m.attributeName, m.target.getAttribute(m.attributeName)]); }).observe(document, { attributes: true, subtree: true, attributeFilter: ["data-theme", "data-bg"] });` });
  await page("Page.navigate", { url });

  // ── 브라우저 안에서 도는 측정 함수(글로 넘긴다) ──
  // 글자·아이콘마다: 계산된 글자색을 뒤쪽 바탕들 위에 겹쳐 명암비를 잰다(그라디언트 바탕은 끝 색 모두 — 최악값).
  // 어두운 조각: 거의 불투명한데 밝기가 낮은 칸(채움·PDF 쪽·동영상·강조 영역은 뺀다).
  function auditPage(opts) {
    const cv = document.createElement("canvas"); cv.width = cv.height = 1;
    const cx = cv.getContext("2d", { willReadFrequently: true });
    const rgba = (c) => { cx.clearRect(0, 0, 1, 1); cx.fillStyle = "#000"; cx.fillStyle = c; cx.fillRect(0, 0, 1, 1); const d = cx.getImageData(0, 0, 1, 1).data; return [d[0], d[1], d[2], d[3] / 255]; };
    const lin = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); };
    const lum = (c) => 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
    const over = (f, b, k = 1) => { const a = f[3] * k; return [f[0] * a + b[0] * (1 - a), f[1] * a + b[1] * (1 - a), f[2] * a + b[2] * (1 - a), 1]; };
    const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
    const rootBg = rgba(getComputedStyle(document.documentElement).backgroundColor);
    const base = rootBg[3] > 0.99 ? rootBg : (getComputedStyle(document.documentElement).colorScheme.includes("light") ? [255, 255, 255, 1] : [0, 0, 0, 1]);
    const key = (c) => c.slice(0, 3).map(Math.round).join(",");
    const dedupe = (list) => { const m = new Map(); for (const c of list) m.set(key(c), c); return [...m.values()].slice(0, 24); };
    // .nb-table-add: 표 옆 더하기 단추 — 쉬는 때 opacity .4, 표에 올리면 1(어둡게도 같은 값이라 안 바꾼다)
    const SKIP = ".fv-pdf-page, .fv-video, .fv-crop, .fv-highlight, .fv-highlight-tools, canvas, svg, .cm-lp-diagram, .nb-table-add";
    // el 뒤쪽 바탕 후보들(맨 위 칸 바로 아래까지)
    const backs = (el, includeSelf) => {
      const layers = [];
      for (let e = includeSelf ? el : el.parentElement; e && e.nodeType === 1; e = e.parentElement) {
        const cs = getComputedStyle(e);
        const bc = rgba(cs.backgroundColor);
        const bi = cs.backgroundImage;
        const gr = bi.includes("gradient") ? (bi.match(/rgba?\([^)]*\)/g) || []).map(rgba) : null;
        if (bc[3] > 0 || gr) layers.push({ bc, gr });
        if (gr ? gr.every((c) => c[3] > 0.99) : bc[3] > 0.99) break;
      }
      let alts = [base];
      for (const L of layers.reverse()) {
        const next = [];
        for (const b of alts) {
          const under = L.bc[3] > 0 ? over(L.bc, b) : b;
          if (L.gr) for (const g of L.gr) next.push(over(g, under)); else next.push(under);
        }
        alts = dedupe(next);
      }
      return alts;
    };
    const effOpacity = (el) => { let o = 1; for (let e = el; e && e.nodeType === 1; e = e.parentElement) o *= parseFloat(getComputedStyle(e).opacity); return o; };
    const desc = (e) => e.tagName.toLowerCase() + [...e.classList].slice(0, 2).map((c) => "." + c).join("") + (e.getAttribute("data-act") ? "[" + e.getAttribute("data-act") + "]" : "");
    const hexOf = (c) => "#" + c.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
    const shown = (el, rect) => {
      if (rect.width <= 0 || rect.height <= 0 || rect.right < 0 || rect.bottom < 0 || rect.left > innerWidth || rect.top > innerHeight) return false;
      const cs = getComputedStyle(el);
      if (cs.visibility === "hidden" || cs.display === "none" || effOpacity(el) < 0.05) return false;
      const x = Math.min(Math.max(rect.left + rect.width / 2, 1), innerWidth - 1), y = Math.min(Math.max(rect.top + rect.height / 2, 1), innerHeight - 1);
      const t = document.elementFromPoint(x, y);
      return !!t && (el.contains(t) || t.contains(el));
    };
    const out = { n: 0, icons: 0, fails: {}, dark: {} };
    const add = (bucket, k, v) => { const o = bucket[k] || (bucket[k] = { n: 0, ...v }); o.n++; if (v.ratio !== undefined && v.ratio < o.ratio) Object.assign(o, v, { n: o.n }); };
    const disabled = (el) => el.closest(":disabled, [aria-disabled='true'], [disabled]");
    for (const el of document.querySelectorAll("body *")) {
      // 1) 글자
      // 쓸 수 없는 단추·칸의 글자도 읽혀야 한다(R0662 C3 — 옛 시험은 건너뛰어 씻겨 안 읽히는 것을 못 잡았다)
      if (!el.closest(SKIP) && !(el.tagName === "SCRIPT" || el.tagName === "STYLE")) {
        let tn = null;
        for (const n of el.childNodes) if (n.nodeType === 3 && n.nodeValue.trim()) { tn = n; break; }
        if (tn) {
          const rg = document.createRange(); rg.selectNodeContents(tn);
          const rc = rg.getClientRects()[0];
          if (rc && shown(el, rc)) {
            const cs = getComputedStyle(el);
            const fs = parseFloat(cs.fontSize), fw = parseInt(cs.fontWeight, 10) || 400;
            const big = fs >= 24 || (fs >= 18.66 && fw >= 700);
            const need = big ? 3 : 4.5;
            const fg = rgba(cs.color);
            const k = effOpacity(el);
            let worst = Infinity, wbg = null;
            for (const b of backs(el, true)) { const r = ratio(over(fg, b, k), b); if (r < worst) { worst = r; wbg = b; } }
            out.n++;
            if (worst < need) add(out.fails, desc(el) + " 글자", { ratio: Math.round(worst * 100) / 100, need, fg: hexOf(fg), bg: hexOf(wbg) });
          }
        }
      }
      // 1-2) 입력칸 자리 표시 글자
      if ((el.tagName === "INPUT" || el.tagName === "TEXTAREA") && el.placeholder && !el.value && !disabled(el) && !el.closest(SKIP)) {
        const rc = el.getBoundingClientRect();
        if (shown(el, rc)) {
          const fg = rgba(getComputedStyle(el, "::placeholder").color);
          let worst = Infinity, wbg = null;
          for (const b of backs(el, true)) { const r = ratio(over(fg, b), b); if (r < worst) { worst = r; wbg = b; } }
          out.n++;
          if (worst < 4.5) add(out.fails, desc(el) + " 자리 표시", { ratio: Math.round(worst * 100) / 100, need: 4.5, fg: hexOf(fg), bg: hexOf(wbg) });
        }
      }
      // 2) 글자 없는 아이콘(단추 안 svg)
      if (el instanceof SVGSVGElement && el.closest("button, .ib, [role=button], summary")) {
        const rc = el.getBoundingClientRect();
        if (shown(el, rc)) {
          const cs = getComputedStyle(el);
          const col = cs.stroke !== "none" ? cs.stroke : cs.fill;
          if (col && col !== "none") {
            const fg = rgba(col);
            const k = effOpacity(el);
            let worst = Infinity, wbg = null;
            for (const b of backs(el, false)) { const r = ratio(over(fg, b, k), b); if (r < worst) { worst = r; wbg = b; } }
            out.icons++;
            if (worst < 3) add(out.fails, desc(el.closest("button, .ib, [role=button], summary")) + " 아이콘", { ratio: Math.round(worst * 100) / 100, need: 3, fg: hexOf(fg), bg: hexOf(wbg) });
          }
        }
      }
      // 3) 어두운 조각
      if (!el.closest(SKIP) && !(el instanceof SVGElement)) {
        const cs = getComputedStyle(el);
        const bc = rgba(cs.backgroundColor);
        if (bc[3] >= 0.9) {
          const rc = el.getBoundingClientRect();
          if (rc.width * rc.height >= 100 && shown(el, rc) && !el.closest(opts.fills)) {
            const own = over(bc, backs(el, false)[0]);
            if (lum(own) < 0.18) add(out.dark, desc(el), { bg: hexOf(own), area: Math.round(rc.width * rc.height) });
          }
        }
      }
    }
    return JSON.stringify(out);
  }
  // 어두운 칸이 두 테마에서 같은 것(채움·끈 스위치 점·진행 막대 등) — 이유는 목록 옆에
  const FILLS = [
    ".btn.primary", // 대표색 채움 — 두 테마 같음(--acc-hi/mid/lo, on-primary)
    ".cv-colors button", // 캔버스 카드 색 견본 — 고르는 색 그 자체
    ".cv-handle", // 캔버스 카드 연결 점 — 대표색 글자·선색(--acc-ink) 점이라 두 테마 모두 짙은 쪽
  ].join(", ");
  const AUDIT = `(${auditPage.toString()})(${JSON.stringify({ fills: FILLS })})`;

  const THEMES = (process.env.ERGO_THEMES || "dark,light").split(","); // 어둡게만 찍어 기준 커밋의 같은 캡처와 한 픽셀씩 맞춰 볼 때 ERGO_THEMES=dark
  // 테마를 바꾸는 길은 앱이 쓰는 그 길(js/ui/appcolor.js applyColors — 명령 답이 오면 부르는 한 곳)이다. data-theme 만 직접 붙이면 열린 그래프 같은 '다시 그리기' 가 빠진 채 찍힌다(R0662 C1)
  const DEF_COLORS = { acc_hi: "#59baff", b: "#2f86ff", acc_lo: "#3660eb", is_default: true, ink: "#184380", ghost_svg: "<svg xmlns='http://www.w3.org/2000/svg'/>" };
  const PINK_COLORS = { acc_hi: "#ff91b0", b: "#ff5c8a", acc_lo: "#d14b71", is_default: false, ink: "#802e45", ghost_svg: "<svg xmlns='http://www.w3.org/2000/svg'/>" };
  const setTheme = (th, accent = null) => ev(`(async () => { const m = await import("./js/ui/appcolor.js"); m.applyColors(${JSON.stringify({ ...DEF_COLORS, ...(accent || {}), theme: th })}); return true; })()`);
  const lightRows = [];
  // 어둡게 화면의 계산된 색을 요소마다 덤프(ERGO_STYLE_DUMP=<폴더>) — 기준 커밋과 같은 시험을 돌려 두 덤프를 비교하면 시간·알림 같은 상태 흔들림 없이 '어둡게가 안 바뀌었다'를 잴 수 있다
  const dumpStyles = () => ev(`(() => {
    const P = ["color", "background-color", "background-image", "border-top-color", "border-right-color", "border-bottom-color", "border-left-color", "box-shadow", "outline-color", "fill", "stroke", "caret-color", "opacity", "text-decoration-color", "accent-color"];
    const out = {};
    const walk = (el, key) => {
      const cs = getComputedStyle(el);
      out[key] = P.map((p) => cs.getPropertyValue(p)).join("|");
      const seen = {};
      for (const c of el.children) { const t = c.tagName.toLowerCase() + [...c.classList].join("."); seen[t] = (seen[t] || 0) + 1; walk(c, key + ">" + t + ":" + seen[t]); }
    };
    walk(document.documentElement, "html");
    return JSON.stringify(out);
  })()`);
  // 한 화면을 어둡게·밝게로 캡처하고 밝게에서 잰다
  const scene = async (name, { audit = true } = {}) => {
    for (const th of THEMES) {
      await setTheme(th);
      await sleep(250);
      await shot(`${th}-${name}.png`);
      if (th === "dark" && process.env.ERGO_STYLE_DUMP) { mkdirSync(process.env.ERGO_STYLE_DUMP, { recursive: true }); writeFileSync(join(process.env.ERGO_STYLE_DUMP, `${name}.json`), await dumpStyles()); }
      if (th === "light" && audit) {
        const r = JSON.parse(await ev(AUDIT));
        const fails = Object.entries(r.fails), dark = Object.entries(r.dark);
        lightRows.push({ name, n: r.n, icons: r.icons, fails: fails.length, dark: dark.length });
        const det = [...fails.map(([k, v]) => `${k} ${v.ratio}<${v.need} ${v.fg}/${v.bg} ×${v.n}`), ...dark.map(([k, v]) => `어두운 조각 ${k} ${v.bg} ×${v.n}`)].slice(0, 8).join(" | ");
        check(`밝게 ${name}: 글자 ${r.n}·아이콘 ${r.icons} 명암비 미달 0·어두운 조각 0`, fails.length === 0 && dark.length === 0, det);
      }
    }
    await setTheme("dark");
  };

  // 1) 시작 화면 → 새 볼트 이름 창 → 볼트
  check("시작 화면이 뜬다", await waitFor(`document.querySelector(".start")`));
  check("처음에는 어둡게(없는 값 = 어둡게)", (await ev(`document.documentElement.dataset.theme`)) === "dark");
  await scene("start");
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  check("새 볼트 이름 창", await waitFor(`document.querySelector(".dialog .btn.primary")`));
  await scene("vault-dialog");
  await click(".dialog .btn.primary");
  check("볼트가 열리고 환영 노트가 열린다", await waitFor(`document.querySelector(".shell .doc-title") && document.querySelector(".doc-title").value === "환영해요"`));
  await sleep(500);

  const SC = "window.__odyssey.S";
  const ED = `${SC}.view.editor.view`;
  const setDoc = (t, anchor = 0) => ev(`(() => { const v = ${ED}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(t)} }, selection: { anchor: ${Number(anchor)} } }); return true; })()`);
  const mode = async (m) => { await ev(`window.__odyssey.setMode(${JSON.stringify(m)})`); await waitFor(m === "preview" ? `document.querySelector(".preview")` : `document.querySelector(".cm-editor")`, 4000); await sleep(300); };
  const esc = async () => { await ev(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`); await waitFor(`!document.querySelector(".overlay")`, 2000); };
  const newNamed = async (name, text) => {
    await ev(`document.activeElement && document.activeElement.blur()`);
    const prev = await ev(`${SC}.view && ${SC}.view.path`);
    await key("n", { ctrl: true });
    await waitFor(`document.querySelector(".doc-title") && document.querySelector(".doc-title").value === "" && /제목 없음/.test(${SC}.view.path) && ${SC}.view.path !== ${JSON.stringify(prev)} && ${SC}.view.editor`);
    await ev(`(() => { const t = document.querySelector(".doc-title"); t.focus(); t.value = ${JSON.stringify(name)}; t.blur(); return true; })()`);
    await waitFor(`${SC}.view && ${SC}.view.path === ${JSON.stringify(name + ".md")} && ${SC}.view.editor`);
    await setDoc(text, 0);
    await sleep(900); // 0.7초 뒤 저장
    return name + ".md";
  };

  // 2) 주 화면(편집)·왼쪽 칸 탭들·오른쪽 칸·읽기
  await scene("main");
  for (const [v, n] of [["search", "side-search"], ["bookmarks", "side-bookmarks"]]) {
    await click(`.side-tabs .ib[data-view="${v}"]`);
    await sleep(300);
    await scene(n);
  }
  await click('.side-tabs .ib[data-view="files"]');
  for (const [v, n] of [["outline", "right-outline"], ["tags", "right-tags"], ["backlinks", "right-backlinks"]]) {
    await click(`.right-tabs .ib[data-view="${v}"]`);
    await sleep(300);
    await scene(n);
  }
  await mode("preview");
  await scene("read");
  await mode("source");

  // 3) 설정·도움말·찾기·명령 창·더 보기 메뉴
  await click('.side-foot .ib[aria-label="설정"]');
  check("설정 대화 상자", await waitFor(`document.querySelector(".dialog .set-live-preview")`));
  await scene("settings");
  // 정보 갈래의 저작권 표시 한 줄(R0670) — 글자 그대로·한 줄 안에 들어옴(설정 창 폭 안에서 잘리지 않음), 어둡게·밝게 둘 다 캡처·명암비 측정
  await click("#set-tab-about");
  check("설정 정보 갈래의 저작권 표시 글(R0670)", await waitFor(`[...document.querySelectorAll(".dialog .set-panel:not(.hidden) .set-desc")].some((e) => e.textContent === "\u00a9 2026 Moon. 무상 사용 허락, 보증 없음.")`));
  check("저작권 표시 글이 창 폭 안에 다 보인다", await ev(`(() => { const e = [...document.querySelectorAll(".dialog .set-desc")].find((x) => x.textContent.startsWith("\u00a9 2026")); const p = e.closest(".set-content").getBoundingClientRect(), r = e.getBoundingClientRect(); return r.left >= p.left - 1 && r.right <= p.right + 1 && e.scrollWidth <= e.clientWidth + 1; })()`));
  await scene("settings-about");
  await click("#set-tab-look");
  await esc();
  // 3-2) 설정 '테마' 줄(R0662 둘째 마디) — 설치형(명령이 있는 곳)에서만 보인다. 흉내 낸 Tauri 명령(색 파일 대신 페이지 변수)으로 줄을 진짜 눌러 본다
  await ev(`(() => {
    const st = { theme: "dark" };
    const out = () => ({ a: "#6fd6ff", b: "#2f86ff", c: "#3a4be0", hi: "#bfe6ff", dk: "#1a2590", acc_hi: "#59baff", acc_lo: "#3660eb", is_default: true, theme: st.theme, ink: "#184380",
      swatches: ["#2f86ff", "#ff8f2e", "#1fbfa6", "#9b5cff", "#a7b0bd", "#ff5c8a", "#f2c230", "#5ad15a"], ghost_svg: "<svg xmlns='http://www.w3.org/2000/svg'/>" });
    globalThis.__fakeCalls = [];
    globalThis.__TAURI__ = { core: { invoke: async (cmd0, args) => { const cmd = cmd0.replace("plugin:note|", ""); globalThis.__fakeCalls.push([cmd, args]); if (cmd === "app_theme_set") { if (args.theme !== "dark" && args.theme !== "light") throw "모르는 테마예요."; st.theme = args.theme; } return out(); } } };
    return true;
  })()`);
  await click('.side-foot .ib[aria-label="설정"]');
  check("설정 대화 상자(설치형 흉내)", await waitFor(`document.querySelector(".dialog .set-app-theme")`));
  const rowNames = JSON.parse(await ev(`JSON.stringify([...document.querySelectorAll(".dialog .set-panel:not([hidden]) .set-row .set-name")].map((e) => e.firstChild.textContent))`));
  check("'테마' 줄이 '대표색' 줄 바로 위", rowNames.indexOf("테마") >= 0 && rowNames[rowNames.indexOf("테마") + 1] === "대표색", rowNames.join(","));
  check("테마 줄: 어둡게·밝게 두 칸, 지금(어둡게)이 눌림", (await ev(`[...document.querySelectorAll(".set-app-theme")].map((b) => b.textContent + b.getAttribute("aria-pressed")).join(",")`)) === "어둡게true,밝게false");
  await ev(`[...document.querySelectorAll(".set-app-theme")][1].click()`);
  check("밝게를 누르면 바로 바뀐다(app_theme_set·문서 뿌리·눌림)", await waitFor(`document.documentElement.dataset.theme === "light" && document.querySelectorAll(".set-app-theme")[1].getAttribute("aria-pressed") === "true"`));
  check("명령은 app_theme_set(light) 한 번", (await ev(`JSON.stringify(globalThis.__fakeCalls.filter((c) => c[0] === "app_theme_set"))`)) === '[["app_theme_set",{"theme":"light"}]]');
  await sleep(300);
  await shot("light-settings-theme.png");
  {
    const r = JSON.parse(await ev(AUDIT));
    lightRows.push({ name: "settings-theme", n: r.n, icons: r.icons, fails: Object.keys(r.fails).length, dark: Object.keys(r.dark).length });
    check(`밝게 settings-theme: 글자 ${r.n}·아이콘 ${r.icons} 명암비 미달 0·어두운 조각 0`, Object.keys(r.fails).length === 0 && Object.keys(r.dark).length === 0, JSON.stringify(r).slice(0, 300));
  }
  await ev(`[...document.querySelectorAll(".set-app-theme")][0].click()`);
  check("어둡게를 누르면 돌아온다", await waitFor(`document.documentElement.dataset.theme === "dark" && document.querySelectorAll(".set-app-theme")[0].getAttribute("aria-pressed") === "true"`));
  await sleep(300);
  await shot("dark-settings-theme.png"); // 밝게를 한 번 누른 뒤라 Rust 의 값(견본 목록)을 받은 실제 모양
  await ev(`delete globalThis.__TAURI__`);
  await esc();
  await click('.side-foot .ib[aria-label^="도움말"]');
  check("도움말 대화 상자", await waitFor(`document.querySelector(".dialog")`));
  await scene("help");
  await esc();
  await ev(`document.activeElement && document.activeElement.blur()`);
  await key("p", { ctrl: true });
  check("찾기 창(Ctrl+P)", await waitFor(`document.querySelector(".dialog.finder, .dialog.palette")`));
  await scene("finder");
  await esc();
  await key("p", { ctrl: true, shift: true });
  check("명령 창(Ctrl+Shift+P)", await waitFor(`document.querySelector(".dialog.palette")`));
  await scene("palette");
  await esc();
  await click('.navbar .nav-acts .ib[aria-label="더 보기"]');
  check("더 보기 메뉴", await waitFor(`document.querySelector(".menu")`));
  await scene("more-menu");
  await ev(`document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
  await ev(`document.body.click()`);
  await waitFor(`!document.querySelector(".menu")`, 1500);

  // 4) 알림(성공·경고·오류)
  await ev(`(async () => { const U = await import("./js/ui.js"); U.toast("저장했어요.", "ok", 60000); U.toast("주의가 필요해요.", "warn", 60000); U.toast("실패했어요.", "err", 60000); U.toast("안내 알림이에요.", "info", 60000); return true; })()`);
  check("알림은 공용 토스트 한 번에 하나(나머지 셋은 줄 서기)", await waitFor(`document.querySelectorAll(".otoast").length === 1 && !!document.querySelector(".otoast-ok")`));
  await scene("toasts");
  await ev(`(async()=>{(await import("/toast.js")).toastClear();return true})()`);

  // 5) 블록이 많은 표본 노트 — 편집(실시간 미리보기)·읽기·속성 칸
  const BLOCKS = [
    "---", "title: 표본 노트", "tags: [가, 나]", "done: true", "---",
    "# 첫 제목", "", "본문 글 [[환영해요]] 링크와 #표본태그 태그 그리고 ==강조== 글, **굵게** 와 `인라인 코드`.", "",
    "```toc", "```", "", "## 둘째 제목", "",
    "| 이름 | 값 |", "|---|---|", "| 가 | 1 |", "| 나 | 2 |", "",
    "```js", "const a = \"문자\"; // 주석", "function f() { return 42; }", "```", "",
    "> 인용 글", "", "> [!note] 콜아웃 제목", "> 콜아웃 속 글", "", "> [!warning] 경고 콜아웃", "> 속 글", "",
    "- [x] 한 일", "- [ ] 할 일", "", "```progress", "```", "",
    "수식 $x^2 + y^2 = z^2$ 과 블록 수식", "", "$$", "\\frac{a}{b} + \\sqrt{x^2}", "$$", "",
    "```mermaid", "graph LR", "  A[시작] -->|예| B{판단}", "  B --> C((끝))", "```", "",
    "```diagram", "흐름도", "시작(시작)", "일(일하기)", "끝(끝)", "시작 -> 일", "일 -> 끝", "```", "",
    "빨간 글 {.red}", "", "파란 바탕 {.bg-blue}", "", "초록 글 {.green}", "", "노란 바탕 {.bg-yellow}", "", "회색 글 {.gray}", "",
    "[[환영해요]] {.page}", "", "[예시](https://example.com/docs) {.bookmark}", "", "끝",
  ].join("\n");
  await newNamed("표본 노트", BLOCKS);
  await ev(`(() => { const v = ${ED}; v.dispatch({ selection: { anchor: v.state.doc.length } }); return true; })()`);
  await sleep(500);
  await scene("blocks-edit");
  await ev(`(() => { const s = document.querySelector(".doc-scroll"); if (s) s.scrollTop = 520; return true; })()`);
  await sleep(300);
  await scene("blocks-edit-2");
  await ev(`(() => { const s = document.querySelector(".doc-scroll"); if (s) s.scrollTop = 1200; return true; })()`);
  await sleep(300);
  await scene("blocks-edit-3");
  await mode("preview");
  await waitFor(`document.querySelector(".preview .dg-svg text") && document.querySelector(".preview .callout")`, 5000);
  await scene("blocks-read");
  await ev(`(() => { const s = document.querySelector(".doc-scroll, .preview"); if (s) s.scrollTop = 700; return true; })()`);
  await sleep(300);
  await scene("blocks-read-2");
  await ev(`(() => { const s = document.querySelector(".doc-scroll, .preview"); if (s) s.scrollTop = 1500; return true; })()`);
  await sleep(300);
  await scene("blocks-read-3");
  await mode("source");
  // 슬래시 메뉴
  await setDoc("", 0);
  await ev(`(${SC}.view.editor.setEditing(true), ${ED}.focus(), true)`);
  await sleep(200);
  await page("Input.insertText", { text: "/" });
  check("/ 메뉴", await waitFor(`document.querySelector(".cm-tooltip.cm-slash-menu li")`, 3000));
  await scene("slash-menu");
  await esc();
  // 6) 베이스(DB) 표·보드·달력
  const pad = (n) => String(n).padStart(2, "0");
  const now = new Date();
  const ym = `${now.getFullYear()}-${pad(now.getMonth() + 1)}`;
  for (const [n, st, due] of [["일감 가", "할 일", `${ym}-05`], ["일감 나", "하는 중", `${ym}-12`], ["일감 다", "끝", `${ym}-20`]]) await newNamed(n, `---\nstatus: ${st}\ndue: ${due}\n---\n${n} 본문`);
  const VIEWS = "보기 모음\n\n```odb\nsource: ''\nview: table\ncolumns: ['@name', status, due]\nfilter: [{prop: status, op: not-empty}]\nsort: [{prop: due, dir: asc}]\n```\n\n```odb\nsource: ''\nview: board\ngroup: status\ncolumns: ['@name', due]\nfilter: [{prop: status, op: not-empty}]\n```\n\n```odb\nsource: ''\nview: calendar\ndate: due\ncolumns: ['@name', status]\nfilter: [{prop: status, op: not-empty}]\n```\n";
  await newNamed("보기 모음", VIEWS);
  await mode("preview");
  check("읽기 화면에 표·보드·달력", await waitFor(`document.querySelector(".preview .odb-table") && document.querySelector(".preview .odb-board") && document.querySelector(".preview .odb-month")`, 5000));
  const scrollTo = (sel) => ev(`(() => { document.querySelector(${JSON.stringify(sel)}).scrollIntoView({ block: "start" }); return true; })()`);
  await scrollTo(".preview .odb-table"); await scene("db-table");
  await scrollTo(".preview .odb-board"); await scene("db-board");
  await scrollTo(".preview .odb-calendar"); await scene("db-calendar");
  await mode("source");
  await ev(`(${SC}.view.editor.setEditing(true), true)`);
  await scene("db-edit");

  // 7) 그래프·캔버스·홈·새 탭
  await click('.ribbon .ib[aria-label^="그래프"]');
  check("그래프 탭", await waitFor(`document.querySelector(".view .graph-wrap canvas")`));
  await sleep(900);
  await ev(`(() => { ${SC}.view.graph.togglePanel(true); return true; })()`);
  await sleep(500);
  await scene("graph");
  // 그림판(캔버스) 바탕이 밝은지 — JS 가 칠하는 자리는 CSS 변수를 읽어 칠한다
  const gpx = async () => ev(`(() => { const c = document.querySelector(".view .graph-wrap canvas"); const d = c.getContext("2d").getImageData(2, 2, 1, 1).data; return [d[0], d[1], d[2], d[3]]; })()`);
  await setTheme("light"); await sleep(400);
  const gl = await gpx();
  await setTheme("dark"); await sleep(400);
  const gd = await gpx();
  check("그래프 캔버스 바탕: 밝게는 밝고 어둡게는 어둡다(JS 가 칠하는 자리도 테마를 따른다)", gl[3] === 0 || (gl[0] + gl[1] + gl[2]) / 3 > 170 && (gd[3] === 0 || (gd[0] + gd[1] + gd[2]) / 3 < 100), JSON.stringify({ light: gl, dark: gd }));
  // 그래프가 열린 채 테마를 바꾸면(실제 길 applyColors) 다음 그림이 새 색이어야 한다(N2·C1) — 캔버스에 칠하는 색을 그리는 순간 가로채 읽는다
  await click('.right-tabs .ib[data-view="local"]');
  check("오른쪽 칸에 지역 그래프", await waitFor(`document.querySelector(".right-wrap canvas")`));
  await ev(`(() => { const P = CanvasRenderingContext2D.prototype; if (!P.__spied) { P.__spied = true; window.__gdraw = []; const ft = P.fillText, fl = P.fill;
    P.fillText = function (...a) { window.__gdraw.push(["text", String(this.fillStyle).toLowerCase(), this.canvas.getAttribute("aria-label")]); return ft.apply(this, a); };
    P.fill = function (...a) { window.__gdraw.push(["fill", String(this.fillStyle).toLowerCase(), this.canvas.getAttribute("aria-label")]); return fl.apply(this, a); }; } window.__gdraw.length = 0; return true; })()`);
  const rootVar = (v) => ev(`getComputedStyle(document.documentElement).getPropertyValue(${JSON.stringify(v)}).trim().toLowerCase()`);
  const drawn = async (th) => {
    // 기록 비우기와 테마 바꾸기를 같은 틱에 한다 — 따로 부르면 그 사이(모듈 import·CDP 왕복)에 그래프가 옛 색으로 한 장 더 그려 부하 때 흔들린다(2026-11-26)
    await ev(`(async () => { const m = await import("./js/ui/appcolor.js"); window.__gdraw.length = 0; m.applyColors(${JSON.stringify({ ...DEF_COLORS, theme: th })}); return true; })()`);
    await sleep(300);
    return JSON.parse(await ev(`JSON.stringify(window.__gdraw)`));
  };
  // 이름표 글자색과 그래프 바탕의 명암비(바탕은 뒤쪽 칸들을 겹쳐 쌓고, 그라디언트는 끝 색 모두의 최악값)
  const labelRatio = (fg) => ev(`(() => {
    const cv = document.createElement("canvas"); cv.width = cv.height = 1; const cx = cv.getContext("2d", { willReadFrequently: true });
    const rgba = (c) => { cx.clearRect(0, 0, 1, 1); cx.fillStyle = "#000"; cx.fillStyle = c; cx.fillRect(0, 0, 1, 1); const d = cx.getImageData(0, 0, 1, 1).data; return [d[0], d[1], d[2], d[3] / 255]; };
    const lin = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); };
    const lum = (c) => 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
    const over = (f, b) => [0, 1, 2].map((i) => f[i] * f[3] + b[i] * (1 - f[3])).concat([1]);
    const layers = [];
    for (let e = document.querySelector(".view .graph-wrap"); e && e.nodeType === 1; e = e.parentElement) {
      const cs = getComputedStyle(e), bc = rgba(cs.backgroundColor), bi = cs.backgroundImage;
      const gr = bi.includes("gradient") ? (bi.match(/rgba?\\([^)]*\\)/g) || []).map(rgba) : null;
      if (bc[3] > 0 || gr) layers.push({ bc, gr });
      if (gr ? gr.every((c) => c[3] > 0.99) : bc[3] > 0.99) break;
    }
    let alts = [[255, 255, 255, 1]];
    for (const L of layers.reverse()) { const next = []; for (const b of alts) { const u = L.bc[3] > 0 ? over(L.bc, b) : b; if (L.gr) for (const g of L.gr) next.push(over(g, u)); else next.push(u); } alts = next; }
    const f = rgba(${JSON.stringify(fg)});
    return Math.min(...alts.map((b) => { const x = lum(f), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); }));
  })()`);
  const lightDraw = await drawn("light");
  const textL = await rootVar("--text"), noteL = await rootVar("--g-note"), muteL = await rootVar("--text-2");
  const lab = lightDraw.filter((d) => d[0] === "text" && d[2] === "전체 그래프").map((d) => d[1]);
  check("그래프가 열린 채 밝게로 바꾸면 다시 그린다 — 이름표가 밝게 글자색(--text)", lab.length > 0 && lab.every((c) => c === textL), `${lab.length}개 ${[...new Set(lab)]} / 기대 ${textL}`);
  check("그래프가 열린 채 밝게로 바꾸면 노드가 밝게 색(--g-note)", lightDraw.some((d) => d[0] === "fill" && d[1] === noteL && d[2] === "전체 그래프"), JSON.stringify([...new Set(lightDraw.filter((d) => d[0] === "fill").map((d) => d[1]))]));
  const loc = lightDraw.filter((d) => d[0] === "text" && d[2] === "지역 그래프").map((d) => d[1]);
  check("오른쪽 지역 그래프도 같이 다시 그린다(밝게 --text-2)", loc.length > 0 && loc.every((c) => c === muteL), `${loc.length}개 ${[...new Set(loc)]} / 기대 ${muteL}`);
  const rl = await labelRatio(textL);
  check("밝게 그래프 이름표와 바탕의 명암비 4.5:1 이상", rl >= 4.5, String(rl));
  const darkDraw = await drawn("dark");
  const textD = await rootVar("--text");
  check("어둡게로 되돌려도 다시 그린다(이름표가 어둡게 글자색)", darkDraw.some((d) => d[0] === "text" && d[2] === "전체 그래프") && darkDraw.filter((d) => d[0] === "text" && d[2] === "전체 그래프").every((d) => d[1] === textD), String(textD));
  // 범례 글자(HTML) — 밝게 값 표의 글자 변수를 따르고 판 위 4.5:1
  await setTheme("light"); await sleep(250);
  const lgc = await ev(`getComputedStyle(document.querySelector(".view .graph-legend span")).color`);
  const lgr = await labelRatio(lgc);
  check("밝게 그래프 범례 글자와 바탕의 명암비 4.5:1 이상", lgr >= 4.5, `${lgc} ${lgr}`);
  await setTheme("dark");
  await click('.right-tabs .ib[data-view="backlinks"]'); // 오른쪽 칸을 원래 갈래로(뒤 장면 캡처가 달라지지 않게)
  await ev(`(() => { ${SC}.view.graph.togglePanel(false); return true; })()`);
  await click('.ribbon .ib[aria-label="새 캔버스"]');
  check("새 캔버스", await waitFor(`document.querySelector(".view .cv")`));
  await sleep(500);
  // 글 카드 셋(색 없음·색 2·색 4)을 더해 카드 바탕·글자색도 잰다
  for (const sw of [null, ".cv-colors .sw2", ".cv-colors .sw4"]) {
    await ev(`[...document.querySelectorAll(".cv-toolbar .btn")].find((b) => b.textContent.includes("글 카드"))?.click()`);
    await sleep(250);
    if (sw) { await click(sw); await sleep(150); }
  }
  check("캔버스 카드 셋", (await count(".cv-node")) >= 3, String(await count(".cv-node")));
  await scene("canvas");
  await click('.ribbon .ib[data-act="home"]');
  check("홈", await waitFor(`document.querySelector(".home-view .home-card")`));
  await scene("home");
  await key("t", { ctrl: true });
  check("새 탭", await waitFor(`document.querySelector(".new-tab .pill")`));
  await scene("newtab");
  await key("w", { ctrl: true });

  // 8) 도식 고치기 창
  await newNamed("도식 표본", "");
  await ev(`(${SC}.view.editor.setEditing(true), ${ED}.focus(), true)`);
  await sleep(200);
  await page("Input.insertText", { text: "/도식" });
  await waitFor(`(() => { const l = [...document.querySelectorAll(".cm-slash-menu li .cm-completionLabel")].map((x) => x.textContent); return l.length > 0 && l.length < 10 && l.includes("도식"); })()`, 3000);
  await sleep(200);
  {
    const at = await ev(`[...document.querySelectorAll(".cm-slash-menu li .cm-completionLabel")].map((x) => x.textContent).indexOf("도식")`);
    const KEYS = { ArrowDown: 40, Enter: 13 };
    const press = async (k) => {
      await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code: k, windowsVirtualKeyCode: KEYS[k], nativeVirtualKeyCode: KEYS[k] });
      await page("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k, windowsVirtualKeyCode: KEYS[k], nativeVirtualKeyCode: KEYS[k] });
      await sleep(80);
    };
    for (let i = 0; i < at; i++) await press("ArrowDown");
    await press("Enter");
  }
  check("도식 고르기 판", await waitFor(`document.querySelectorAll(".dge-picker .dge-kind-card svg.dg-svg").length === 11`, 4000), await ev(`JSON.stringify({ at: ${SC}.view && ${SC}.view.path, menu: [...document.querySelectorAll(".cm-slash-menu li .cm-completionLabel")].length, cards: document.querySelectorAll(".dge-kind-card").length, dge: !!document.querySelector(".dge, .dge-picker") })`));
  await scene("diagram-picker");
  await click('.dge-kind-card[data-kind="flow"]');
  check("도식 고치기 창", await waitFor(`document.querySelector(".dge .dge-canvas svg.dg-svg.dg-k-flow")`, 4000));
  await ev(`(() => { const n = document.querySelector('.dge-canvas [data-nid]'); n && n.dispatchEvent(new MouseEvent("click", { bubbles: true })); return true; })()`);
  await sleep(300);
  await scene("diagram-edit");
  await esc();

  // 9) 동기화 칸(합성 서버 통로 — 서버·사용자 볼트는 부르지 않는다)
  await ev(`(async () => {
    const O = window.__odyssey, S = O.S, K = await import("./js/storage.js");
    S.sync = { api: { deletedFiles: async () => [] }, state: { files: {} }, log: [{ time: 1, action: "받음", path: "합성.md", device: "B" }], deletedFiles: async () => [] };
    S.ws.side = "sync";
    await K.kvSet("sync", S.meta.id + ":conf", { server: "http://sync.test", deviceKey: "합성키", deviceName: "합성 PC", auto: false });
    await O.renderSync();
  })()`);
  await click('.ribbon .ib[aria-label="동기화"]');
  check("동기화 칸", await waitFor(`document.querySelector(".side-body .pane-title h2")?.textContent === "동기화"`));
  await scene("side-sync");

  // 10) 인쇄·흰 종이·어두운 판 내보내기는 화면 테마와 무관 — 어둡게와 밝게 화면에서 같은 결과
  {
    await click('.side-tabs .ib[data-view="files"]');
    await newNamed("인쇄 색 시험", PRINT_NOTE_BODY);
    await mode("preview");
    await waitFor(`document.querySelector(".preview .dg-svg text") && document.querySelector(".preview .callout") && document.querySelector(".preview pre code")`, 5000);
    await ev(`document.activeElement && document.activeElement.blur()`);
    // 인쇄가 일어나는 순간(window.print 를 부르는 때)의 문서 뿌리 변수 전부와 읽기 화면 요소마다 계산된 색 — 대표색·ink 가 실리면 여기서 어긋난다(N1)
    const DEEP = `(() => {
      const root = document.documentElement, cs = getComputedStyle(root), names = new Set(["--acc-hi", "--acc-mid", "--acc-lo", "--acc-ink", "--ghost-img"]);
      for (const sh of document.styleSheets) { let rules; try { rules = sh.cssRules; } catch { continue; } const walk = (rs) => { for (const r of rs) { if (r.style) for (const n of r.style) if (n.startsWith("--")) names.add(n); if (r.cssRules) walk(r.cssRules); } }; walk(rules); }
      const vars = {}; for (const n of [...names].sort()) vars[n] = cs.getPropertyValue(n).trim();
      const els = []; for (const el of document.querySelectorAll(".preview, .preview *")) { const c = getComputedStyle(el); els.push([c.color, c.backgroundColor, c.borderTopColor, c.outlineColor, c.fill, c.stroke, c.textDecorationColor, c.boxShadow].join("|")); }
      return JSON.stringify({ print: root.dataset.print || null, vars, els });
    })()`;
    let deepOf = null;
    const printRun = async () => {
      await ev(`(() => { window.__printSnap = null; window.__printDeep = null; window.print = () => { window.__printSnap = ${printAuditExpr()}; window.__printDeep = ${DEEP}; }; return true; })()`);
      await click('.navbar .nav-acts .ib[aria-label="더 보기"]');
      await waitFor(`document.querySelector(".menu")`, 2000);
      await page("Emulation.setEmulatedMedia", { media: "print" });
      await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.includes("PDF로 인쇄")).click()`);
      await waitFor(`window.__printSnap`, 3000);
      const snap = await ev(`window.__printSnap`);
      deepOf = await ev(`window.__printDeep`);
      await waitFor(`!document.documentElement.dataset.print`, 2000);
      await page("Emulation.setEmulatedMedia", { media: "" });
      return snap;
    };
    const exportVia = async (label) => {
      await ev(`(${SC}.lastExport = null, true)`);
      await click('.navbar .nav-acts .ib[aria-label="더 보기"]');
      await waitFor(`document.querySelector(".menu")`, 2000);
      await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.includes(${JSON.stringify(label)})).click()`);
      await waitFor(`${SC}.lastExport`, 8000);
      return ev(`${SC}.lastExport && ${SC}.lastExport.html`);
    };
    const printVars = () => ev(`(() => {
      const root = document.documentElement, had = root.dataset.print; root.dataset.print = "1";
      const names = new Set();
      for (const sh of document.styleSheets) { let rules; try { rules = sh.cssRules; } catch { continue; } const walk = (rs) => { for (const r of rs) { if (r.style) for (const n of r.style) if (n.startsWith("--")) names.add(n); if (r.cssRules) walk(r.cssRules); } }; walk(rules); }
      const cs = getComputedStyle(root), o = {};
      for (const n of [...names].sort()) o[n] = cs.getPropertyValue(n).trim();
      if (had === undefined) delete root.dataset.print; else root.dataset.print = had;
      return JSON.stringify(o);
    })()`);
    const results = {};
    for (const th of THEMES) {
      await setTheme(th);
      await sleep(200);
      results[th] = { print: await printRun(), deep: deepOf, white: await exportVia("HTML로 내보내기 · 흰 종이"), dark: await exportVia("HTML로 내보내기 · 어두운 판"), vars: await printVars() };
    }
    await setTheme("dark");
    // 도식 그림 번호(dg7-…)는 그릴 때마다 올라가는 세는 값, 인쇄 결과의 theme 칸은 재던 화면 테마 — 둘은 값이 달라도 결과가 같다
    const norm = (t) => String(t).replace(/dg\d+-/g, "dgN-").replace(/"theme":"(dark|light)"/, '"theme":"-"');
    for (const th of THEMES) for (const k of ["print", "white", "dark"]) results[th][k] = norm(results[th][k]);
    for (const th of THEMES) for (const k of ["print", "white", "dark", "vars"]) writeFileSync(join(outDir, `compare-${th}-${k}.${k === "white" || k === "dark" ? "html" : "json"}`), String(results[th][k]));
    check("밝게 화면에서도 인쇄(PDF) 길의 색 측정이 어둡게 화면과 같다", !!results.light.print && results.light.print === results.dark.print);
    check("밝게 화면에서도 흰 종이 내보내기가 어둡게 화면과 같다(글자 단위)", !!results.light.white && results.light.white === results.dark.white);
    check("밝게 화면에서도 어두운 판 내보내기가 어둡게 화면과 같다(글자 단위)", !!results.light.dark && results.light.dark === results.dark.dark);
    const nv = Object.keys(JSON.parse(results.dark.vars)).length;
    check(`인쇄(data-print) 동안 모든 테마 변수(${nv}개)가 밝게 화면에서도 어둡게 화면과 같다`, nv > 100 && results.light.vars === results.dark.vars);
    // N1: 바꾼 대표색(ink 까지 붙은 상태)에서 인쇄해도, 인쇄가 도는 동안의 계산된 색은 어둡게·기본색에서 인쇄한 것과 같고, 끝나면 화면 값이 그대로 돌아온다
    for (const th of THEMES) {
      await setTheme(th, PINK_COLORS);
      await sleep(200);
      const before = await ev(`JSON.stringify({ theme: document.documentElement.dataset.theme, ink: document.documentElement.style.getPropertyValue("--acc-ink"), mid: document.documentElement.style.getPropertyValue("--acc-mid") })`);
      await printRun();
      const after = await ev(`JSON.stringify({ theme: document.documentElement.dataset.theme, ink: document.documentElement.style.getPropertyValue("--acc-ink"), mid: document.documentElement.style.getPropertyValue("--acc-mid") })`);
      const got = JSON.parse(deepOf), want = JSON.parse(results.dark.deep);
      const diffVars = Object.keys(want.vars).filter((k) => got.vars[k] !== want.vars[k]);
      const diffEls = want.els.length === got.els.length ? want.els.filter((x, i) => x !== got.els[i]).length : -1;
      check(`바꾼 대표색(${th}) + 인쇄(PDF): 인쇄 중 변수 ${Object.keys(want.vars).length}개·읽기 화면 요소 ${want.els.length}개의 계산된 색이 어둡게·기본색 인쇄와 같다`, diffVars.length === 0 && diffEls === 0, `다른 변수 ${diffVars.length}(${diffVars.slice(0, 5).join(",")}) 다른 요소 ${diffEls}`);
      check(`바꾼 대표색(${th}) + 인쇄(PDF) 뒤에는 화면의 테마·대표색·ink 가 그대로 돌아온다`, after === before && JSON.parse(after).ink === (th === "light" ? "#802e45" : ""), `${before} → ${after}`);
    }
    await setTheme("dark");
    check("어두운 판 내보내기에 밝게 값이 새지 않는다(밝게 판 바탕 #d8dbe1·밝게 글자 #1e2124·밝게 대표색 글자 #184380 없음)", !/#d8dbe1|#1e2124|#184380/i.test(results.light.dark));
    // 밝게 화면에서 대표색(앱이 문서 뿌리에 박는 --acc-hi/mid/lo)을 바꿔도 어두운 판 내보내기는 앱 기본 대표색(W2). 바꾼 값이 정말 화면에 먹는지도 본다
    await setTheme("light");
    await ev(`(() => { const st = document.documentElement.style; st.setProperty("--acc-hi", "#ff4fa8"); st.setProperty("--acc-mid", "#d4147a"); st.setProperty("--acc-lo", "#7a0a46"); return true; })()`);
    const live = await ev(`getComputedStyle(document.documentElement).getPropertyValue("--accent").trim()`);
    const custom = await exportVia("HTML로 내보내기 · 어두운 판");
    await ev(`(() => { const st = document.documentElement.style; for (const v of ["--acc-hi", "--acc-mid", "--acc-lo"]) st.removeProperty(v); return true; })()`);
    await setTheme("dark");
    check("바꾼 대표색(#d4147a)이 화면의 --accent 에는 먹는다", live.toLowerCase() === "#d4147a", live);
    check("화면 대표색을 바꿔도(밝게 화면) 어두운 판 내보내기는 기본 대표색 그대로(W2)", norm(custom) === results.dark.dark);
  }

  // 11) 밝게 줄 요약(수만 — 문서 내용 없음)
  console.log("밝게 측정 요약(화면: 글자수/아이콘수/미달/어두운조각)\n" + lightRows.map((r) => `${r.name}: ${r.n}/${r.icons}/${r.fails}/${r.dark}`).join("\n"));
  // 기준 커밋(main)에서도 같은 예외가 난다 — 캔버스 새 글 카드의 입력칸이 blur 때 이미 빠진 노드를 지움(canvasview.js). 이번 일 밖이라 이 한 가지만 뺀다
  const KNOWN = /The node to be removed is no longer a child of this node/;
  const errs = events.filter((e) => (e.method === "Runtime.exceptionThrown" && !KNOWN.test(e.params.exceptionDetails?.exception?.description || "")) || (e.method === "Log.entryAdded" && e.params.entry.level === "error"));
  check("화면 오류·CSP 위반 0", errs.length === 0, errs.slice(0, 3).map((e) => String(e.params.exceptionDetails?.exception?.description || e.params.entry?.text || JSON.stringify(e.params)).slice(0, 400)).join(" | "));
} catch (e) {
  console.error("밝게 화면 시험 중단:", e.stack || e);
  check("시험이 끝까지 돈다", false, e.stack + " · Edge 종료=" + proc.exitCode + " · Edge 로그=" + cdp.edgeLog());
} finally {
  await cleanup();
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
