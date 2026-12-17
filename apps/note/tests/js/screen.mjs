// 머리 없는 Edge 화면 시험 — 앱을 실제로 띄워 배치(아이콘 띠·양쪽 칸·탭·상태)와 글 화면을 검사하고 캡처한다.
// 사용: node screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>
// 브라우저 안 새 볼트(빈 프로필)만 쓴다 — 사용자 볼트·서버 동기화는 건드리지 않는다.
import { writeFileSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { launchEdge } from "./cdp.mjs";
import { runPdfHighlights } from "./pdfhl-screen.mjs";
import { PRINT_NOTE_BODY, printAuditExpr, printVerdict, printTable, exportRows } from "./print-audit.mjs";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>"); process.exit(2); }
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
  await page("Page.addScriptToEvaluateOnNewDocument", { source: `try { localStorage.setItem("odyssey.theme", "light"); } catch {}` }); // 딥 하나(R0645) // R0620: 옛 저장값(밝게)이 있어도 어둡게로 뜬다
  await page("Page.navigate", { url });

  // 2) 시작 화면 → 브라우저 안 새 볼트
  check("시작 화면이 뜬다", await waitFor(`document.querySelector(".start")`));
  check("시작 화면은 어두운 판만(옛 저장값 odyssey.theme=light 가 있어도 어둡게, 값은 걷음)", (await ev(`document.documentElement.dataset.theme`)) === "dark" && (await ev(`localStorage.getItem("odyssey.theme")`)) === null && (await count('.ribbon .ib[data-act="theme"], .start-head .ib')) === 0);
  await shot("start-dark.png");
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  check("새 볼트 이름 창", await waitFor(`document.querySelector(".dialog .btn.primary")`));
  await click(".dialog .btn.primary");
  check("볼트가 열리고 환영 노트가 열린다", await waitFor(`document.querySelector(".shell .doc-title") && document.querySelector(".doc-title").value === "환영해요"`));
  check("웹 볼트에는 복구 알림·창 없음", (await count(".recovery-notice, .dialog.recovery")) === 0);
  await sleep(500);

  // 합성 서버 통로 설정만 끼운다. 서버·사용자 볼트는 부르지 않는다(기기 목록 요청은 실패 안내로 끝난다).
  {
    await ev(`(async () => {
      const O = window.__odyssey, S = O.S, K = await import("./js/storage.js");
      window.__syncScreenKeep = { sync: S.sync, side: S.ws.side, conf: await K.kvGet("sync", S.meta.id + ":conf") };
      S.sync = { api: { deletedFiles: async () => [] }, state: { files: {} } };
      S.ws.side = "sync";
      await K.kvSet("sync", S.meta.id + ":conf", { server: "http://sync.test", deviceKey: "합성키", deviceName: "합성 PC", auto: false });
      await O.renderSync();
    })()`);
    await ev(`(async () => { const S = window.__odyssey.S; S.sync.deletedFiles = async () => []; S.sync.log = [{ time: 1, action: "받음", path: "합성.md", device: "B" }]; await window.__odyssey.renderSync(); })()`);
    check("동기화 기록·지운 파일 단추", await ev(`["동기화 기록", "지운 파일"].every((s) => [...document.querySelectorAll(".side-body button")].some((b) => b.textContent === s))`));
    await ev(`[...document.querySelectorAll(".side-body button")].find((b) => b.textContent === "동기화 기록").click()`);
    check("동기화 기록 대화상자·경로 검색·올린 기기", await waitFor(`document.querySelector('.dialog input[aria-label="동기화 기록 경로"]') && document.querySelector(".dialog .version-row")?.textContent.includes("합성.mdB")`)); await click(".dialog .btn");
    await ev(`[...document.querySelectorAll(".side-body button")].find((b) => b.textContent === "지운 파일").click()`);
    check("지운 파일 대화상자·빈 목록 안내", await waitFor(`document.querySelector(".dialog")?.textContent.includes("지운 파일이 없어요. 지운 뒤 판 보존 기간이 지나면 사라져요.")`)); await click(".dialog .btn");
    await ev(`(() => { document.querySelector('.side-body input[placeholder="볼트 안 폴더 경로"]').value = "없는 폴더 F4";
      [...document.querySelectorAll(".side-body button")].find((b) => b.textContent === "폴더 제외").click(); })()`);
    check("F4 동기화 설정: 없는 폴더는 오류 안내·제외 목록과 저장 설정에 안 들어감",
      await waitFor(`document.querySelector(".otoast-root").textContent.includes("볼트에 그 폴더가 없어요. 대소문자까지 같게 넣어 주세요.") && !document.querySelector(".side-body .list").textContent.includes("없는 폴더 F4")`) &&
      await ev(`(async () => { const S = window.__odyssey.S, K = await import("./js/storage.js");
        const conf = await K.kvGet("sync", S.meta.id + ":conf"); return !(conf.filter?.folders || []).includes("없는 폴더 F4"); })()`));
    await ev(`(async () => { const O = window.__odyssey, S = O.S, K = await import("./js/storage.js"), old = window.__syncScreenKeep;
      S.sync = old.sync; S.ws.side = old.side;
      if (old.conf) await K.kvSet("sync", S.meta.id + ":conf", old.conf); else await K.kvDel("sync", S.meta.id + ":conf"); O.renderFiles(); })()`);
  }

  if (process.env.ERGO_SYNC_SCREEN_ONLY === "1") {
    const errs = events.filter((e) => e.method === "Runtime.exceptionThrown" || (e.method === "Log.entryAdded" && e.params.entry.level === "error"));
    check("동기화 설정: 화면 오류·CSP 위반 0", errs.length === 0, JSON.stringify(errs));
    await cleanup(); console.log(`PASS ${pass} FAIL ${fail}`); process.exit(fail ? 1 : 0);
  }
  if (!process.env.ERGO_PDFHL_ONLY) {


  // 3) 배치 검사
  check("왼쪽 아이콘 띠(단추 7개 이상)", (await count(".ribbon .ib")) >= 7);
  const ribbonW = await ev(`document.querySelector(".ribbon").getBoundingClientRect().width`);
  check("아이콘 띠 폭 약 40px", ribbonW >= 36 && ribbonW <= 48, String(ribbonW));
  check("왼쪽 칸 탭 셋(탐색기·찾기·책갈피)", (await count(".side-tabs .ib[data-view]")) === 3);
  check("탐색기 도구 줄 여섯(새 노트·새 폴더·정렬·보기·찾아 보이기·접기)", (await count(".side-body > .tool-row .ib")) === 6);
  check("탐색기에 환영 노트", await ev(`[...document.querySelectorAll(".tree-item .name")].some((n) => n.textContent === "환영해요")`));
  const rowH = await ev(`document.querySelector(".tree-item").getBoundingClientRect().height`);
  check("칸 항목 높이 약 32px", rowH >= 30 && rowH <= 34, String(rowH));
  check("왼쪽 칸 아래 볼트 전환·도움말·설정", (await count(".side-foot .vault-switch")) === 1 && (await count(".side-foot .ib")) === 2);
  check("탭 줄: 탭·새 탭·탭 목록·오른쪽 칸 접기", (await count(".tabbar .tab")) >= 1 && (await count(".tabbar > .ib")) === 3);
  check("고른 탭 이름", (await ev(`document.querySelector(".tab[aria-selected=true] .label").textContent`)) === "환영해요");
  check("탭 아래 줄: 뒤로·앞으로·제목·⋮", (await count(".navbar > .ib")) === 2 && (await ev(`document.querySelector(".navbar .crumb .cur").textContent`)) === "환영해요" && (await count(".navbar .nav-acts .ib")) >= 2);
  check("오른쪽 칸 아이콘 탭 다섯(도우미 칸은 걷음, R0657)", (await count(".right-tabs .ib[data-view]")) === 5);
  check("ErgoBot 단추는 없다(R0737 로 걷음)", (await count('[data-act="ergobot"]')) === 0);
  check("링크된 언급·링크되지 않은 언급", await ev(`(() => { const t = [...document.querySelectorAll(".right .section-head")].map((x) => x.textContent); return t.some((x) => x.startsWith("링크된 언급")) && t.some((x) => x.startsWith("링크되지 않은 언급")); })()`));
  check("오른쪽 칸 도구 줄", (await count(".right .tool-row .ib")) >= 3);
  check("오른쪽 아래 상태(동기화 아이콘·글자 수)", (await count(".status .st-sync svg.icon")) === 1 && /글자 \d/.test(await ev(`document.querySelector(".status").textContent`)));
  check("끌어서 폭 바꾸는 손잡이 둘", (await count(".resizer.left, .resizer.right")) === 2);
  check("웹 판: 설치형 창 단추(제목 줄) 없음·끌기 표시 없음", (await count(".wincontrols, .wc-btn, [data-tauri-drag-region]")) === 0 && (await ev(`document.documentElement.dataset.frame`)) === undefined);
  check("아이콘은 Lucide(svg, 이름 표시)", (await count("svg.icon[data-icon]")) >= 30 && (await count("svg.icon:empty")) === 0);

  // 4) 글 화면(문서 편집기 모양)
  check("제목 30px 굵게(페이지 제목은 가늘게 안 함 — 사용자 2026-11-21)", (await css(".doc-title", "font-size")) === "30px" && Number(await css(".doc-title", "font-weight")) >= 600);
  check("본문 15px·줄높이 1.5", (await css(".cm-content", "font-size")) === "15px" && Math.abs(parseFloat(await css(".cm-scroller", "line-height")) - 22.5) < 0.2);
  check("본문 최대 폭 960px(+양옆 24)", (await css(".page", "max-width")) === "1008px");
  check("딥 바탕(#0c0d11, 판은 불투명)", (await ev(`getComputedStyle(document.documentElement).getPropertyValue("--bg").trim()`)) === "#0c0d11" && (await css(".view-host", "background-color")) === "rgba(0, 0, 0, 0)");
  check("편집기는 바깥 스크롤 하나", (await css(".doc-scroll", "overflow-y")) === "auto" && (await css(".cm-editor", "height")) !== null);
  await ev(`document.querySelector(".page-head").dispatchEvent(new MouseEvent("mouseover", { bubbles: true }))`);
  check("아이콘 추가·표지 추가 흐린 단추", (await count(".page-controls .ghost-btn")) === 2);
  await shot("note-dark.png");

  // 읽기 모드: 제목 단계·콜아웃·체크박스 (3차 A: Ctrl+E 는 원문 보기 — 읽기 화면은 ⋮ '잠금'으로 연다)
  await ev(`window.__odyssey.setMode("preview")`);
  check("읽기 모드로 바뀐다", await waitFor(`document.querySelector(".preview h1")`));
  check("읽기 제목 h1 30px", (await css(".preview h1", "font-size")) === "30px");
  check("콜아웃 회색 바탕", (await count(".preview .callout")) === 1 && (await css(".preview .callout", "background-color")) !== "rgba(0, 0, 0, 0)");
  check("체크박스 목록", (await count(".preview .task-box")) >= 1);
  await shot("note-preview-dark.png");
  await ev(`window.__odyssey.setMode("source")`);
  await waitFor(`document.querySelector(".cm-editor")`);

  // 5) 오른쪽 칸 바꾸기·접기, 왼쪽 칸 접기
  await click('.right-tabs .ib[data-view="outline"]');
  check("개요 칸", await waitFor(`document.querySelector(".outline-item")`));
  await click('.right-tabs .ib[data-view="tags"]');
  check("태그 칸", await waitFor(`[...document.querySelectorAll(".tag-row")].some((x) => x.textContent.includes("#태그"))`));
  await click('.right-tabs .ib[data-view="backlinks"]');
  await click('.tabbar > .ib[aria-label^="오른쪽 칸"]');
  await sleep(350); // 접을 때는 내용이 먼저 나간 뒤(R0721) 줄 폭이 바뀐다
  check("오른쪽 칸 접기", (await ev(`document.querySelector(".shell").classList.contains("no-right")`)) && (await css(".right-wrap", "display")) === "none");
  await click('.tabbar > .ib[aria-label^="오른쪽 칸"]');
  check("오른쪽 칸 펴기", !(await ev(`document.querySelector(".shell").classList.contains("no-right")`)));
  await click('.ribbon-top .ib');
  await sleep(350);
  check("왼쪽 칸 접기", (await css(".side", "display")) === "none");
  await click('.ribbon-top .ib');
  check("왼쪽 칸 펴기", (await css(".side", "display")) === "flex");

  // 6) 빈 새 탭(알약 단추 넷)
  await click('.tabbar > .ib[aria-label^="새 탭"]');
  check("새 탭이 열린다", await waitFor(`document.querySelectorAll(".new-tab .pill").length === 4`));
  check("알약: 새 노트·새 베이스·새 캔버스·파일로 이동하기", (await ev(`[...document.querySelectorAll(".new-tab .pill")].map((p) => p.textContent.replace(/Ctrl.*$/, "").trim()).join("|")`)) === "새 노트|새 베이스|새 캔버스|파일로 이동하기");
  check("탭이 둘", (await count(".tabbar .tab")) === 2);
  check("새 탭 상태 줄에 빈 값 글자 없음", !/null|undefined/.test(await ev(`document.querySelector(".status").textContent`)));
  check("안 고른 탭도 이름이 다 보인다", await ev(`(() => { const l = document.querySelector(".tab:not([aria-selected=true]) .label"); return l.scrollWidth <= l.clientWidth; })()`));
  await shot("newtab-dark.png");

  // 7) 첫 탭으로 돌아와 노트 화면 캡처(어둡게)
  await ev(`document.querySelectorAll(".tabbar .tab")[0].click()`);
  check("첫 탭으로 돌아온다", await waitFor(`document.querySelector(".doc-title") && document.querySelector(".doc-title").value === "환영해요"`));
  await shot("note-dark.png");

  // 8) 새 노트(Ctrl+N)·뒤로/앞으로(Alt+←/→)·탭 닫기
  await key("n", { ctrl: true });
  check("Ctrl+N 새 노트(빈 제목, 흐린 '제목 없음')", await waitFor(`document.querySelector(".doc-title") && document.querySelector(".doc-title").value === "" && document.querySelector(".doc-title").placeholder === "제목 없음"`));
  await ev(`document.activeElement && document.activeElement.blur()`);
  await key("ArrowLeft", { alt: true });
  check("Alt+← 뒤로", await waitFor(`document.querySelector(".doc-title") && document.querySelector(".doc-title").value === "환영해요"`));
  await key("ArrowRight", { alt: true });
  check("Alt+→ 앞으로", await waitFor(`document.querySelector(".doc-title") && document.querySelector(".doc-title").value === "" && /제목 없음/.test(window.__odyssey.S.view.path)`));
  const before = await count(".tabbar .tab");
  await key("t", { ctrl: true });
  check("Ctrl+T 새 탭", await waitFor(`document.querySelectorAll(".tabbar .tab").length === ${before + 1}`));
  await key("w", { ctrl: true });
  check("Ctrl+W 탭 닫기", await waitFor(`document.querySelectorAll(".tabbar .tab").length === ${before}`));

  // 9) 좁은 화면: 양쪽 칸을 겹쳐 띄운다
  await page("Emulation.setDeviceMetricsOverride", { width: 700, height: 900, deviceScaleFactor: 1, mobile: false });
  await sleep(300);
  check("좁은 화면에서 왼쪽 칸 숨김", (await css(".side", "display")) === "none");
  await click('.ribbon-top .ib');
  check("좁은 화면에서 왼쪽 칸 겹쳐 띄우기", (await css(".side", "display")) === "flex" && (await css(".scrim", "display")) === "block");
  await sleep(350); // 옆에서 들어오는 움직임(R0721)이 끝난 뒤 자리를 잰다
  {
    const r = await ev(`(() => { const b = document.querySelector(".side").getBoundingClientRect(), g = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--loop-gap")), rb = document.querySelector(".ribbon").getBoundingClientRect(); return { top: b.top, left: b.left, bottom: innerHeight - b.bottom, gap: g, ribbonRight: rb.right }; })()`);
    check("좁은 화면: 펼친 왼쪽 칸이 위·아래·띠 오른쪽에서 틈만큼 떨어짐", r.gap > 0 && Math.abs(r.top - r.gap) < 1 && Math.abs(r.bottom - r.gap) < 1 && Math.abs(r.left - (r.ribbonRight + r.gap)) < 1, JSON.stringify(r));
  }
  await click(".scrim");
  check("바깥을 누르면 닫힘", (await css(".side", "display")) === "none");
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });

  // 10) 다른 보기들이 새 틀에서 열린다(기능 유지)
  await click('.ribbon .ib[aria-label^="그래프"]');
  check("그래프 탭", await waitFor(`document.querySelector(".view .graph-wrap canvas")`));
  // 층 보기(사용자 2026-11-12): 실제 화면의 목록·숨김 단추·2D 복귀.
  await ev(`(() => { const g = window.__odyssey.S.view.graph; g.togglePanel(true); return true; })()`);
  await click('.view .graph-panel input[aria-label="층 쌓아 보기"]');
  await sleep(200);
  check("그래프 층: 켜면 폴더·루트·태그별 목록과 캔버스 그림", await ev(`(() => {
    const g = window.__odyssey.S.view.graph, c = g.canvas;
    const keys = new Set(g.sim.nodes.map((n) => n.kind === "tag" ? "#태그" : ((n.kind === "unresolved" ? n.label : n.id).includes("/") ? (n.kind === "unresolved" ? n.label : n.id).split("/")[0] : "")));
    return g.s.layers3d && keys.size > 0 && document.querySelectorAll(".view .gp-layer").length === keys.size &&
      c.getContext("2d").getImageData(0, 0, c.width, c.height).data.some((v, i) => i % 4 === 3 && v > 0);
  })()`));
  await click('.view .gp-layer button');
  check("그래프 층: 눈 단추로 숨기면 aria-pressed와 대상 갱신", await ev(`(() => {
    const g = window.__odyssey.S.view.graph, button = document.querySelector(".view .gp-layer button");
    return button.getAttribute("aria-pressed") === "false" && g.s.hiddenLayers.length === 1 && g.layerScene().planes.length === g.layers.length - 1;
  })()`));
  await click('.view .graph-panel input[aria-label="층 쌓아 보기"]');
  check("그래프 층: 끄면 2D·층 조작 숨김", await ev(`(() => {
    const g = window.__odyssey.S.view.graph;
    return !g.s.layers3d && document.querySelector(".view .gp-layer-controls").hidden && !document.querySelector(".view .graph-legend-layers");
  })()`));
  // 뒤 시험에 숨김·패널 상태를 남기지 않는다.
  await ev(`(() => { const g = window.__odyssey.S.view.graph; g.s.hiddenLayers = []; g.changed("layers"); g.togglePanel(false); return true; })()`);
  await click('.ribbon .ib[aria-label="새 캔버스"]');
  check("새 캔버스", await waitFor(`document.querySelector(".view .cv")`));
  await click('.right-tabs .ib[data-view="local"]');
  check("오른쪽 지역 그래프", await waitFor(`document.querySelector(".right .graph-host canvas")`));
  check("오른쪽 칸 탭에 옛 도우미가 없다(R0657)", (await count('.right-tabs .ib[data-view="agent"]')) === 0);
  await click('.right-tabs .ib[data-view="outgoing"]');
  await click('.side-tabs .ib[data-view="search"]');
  await ev(`(() => { const i = document.querySelector(".search-input"); i.value = "단축키"; i.dispatchEvent(new Event("input")); })()`);
  check("찾기 칸", await waitFor(`/1개 노트/.test(document.querySelector(".result-count")?.textContent || "")`));
  await click('.side-tabs .ib[data-view="bookmarks"]');
  check("책갈피 칸", await waitFor(`document.querySelector(".side-body .tool-label")?.textContent.startsWith("책갈피")`));
  await click('.ribbon .ib[aria-label="동기화"]');
  check("동기화 칸", await waitFor(`document.querySelector(".side-body .pane-title h2")?.textContent === "동기화"`));
  await click('.side-tabs .ib[data-view="files"]');
  await key("p", { ctrl: true });
  check("명령 창(Ctrl+P)", await waitFor(`document.querySelector(".dialog.palette .palette-item")`));
  await ev(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
  check("Esc 로 닫힘", await waitFor(`!document.querySelector(".overlay")`));

  // 12) 2차 A — 블록 편집 손맛(실시간 미리보기·/ 메뉴·@멘션·⋮⋮ 손잡이·토글·열). 새 노트 하나에서만.
  {
    const KEYS = { ArrowDown: 40, ArrowUp: 38, Enter: 13, Escape: 27 };
    const press = async (k) => {
      await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code: k, windowsVirtualKeyCode: KEYS[k], nativeVirtualKeyCode: KEYS[k] });
      await page("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k, windowsVirtualKeyCode: KEYS[k], nativeVirtualKeyCode: KEYS[k] });
      await sleep(80);
    };
    const typeText = async (t) => { await page("Input.insertText", { text: t }); await sleep(120); };
    const mouse = (type, x, y, buttons = 0) => page("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" && !buttons ? "none" : "left", buttons, clickCount: type === "mouseMoved" ? 0 : 1 });
    const ED = "window.__odyssey.S.view.editor.view";
    const setDoc = (t, anchor) => ev(`(() => { const v = ${ED}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(t)} }, selection: { anchor: ${Number(anchor)} } }); v.focus(); return true; })()`);
    const docText = () => ev(`${ED}.state.doc.toString()`);
    const lineRect = (txt) => ev(`(() => { const l = [...document.querySelectorAll(".cm-content .cm-line")].find((x) => x.textContent.includes(${JSON.stringify(txt)})); if (!l) return null; const r = l.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height }; })()`);
    const menuOpen = () => waitFor(`document.querySelector(".cm-tooltip.cm-slash-menu li")`, 3000);

    await key("n", { ctrl: true });
    check("2차A: 새 노트 편집기", await waitFor(`window.__odyssey.S.view && window.__odyssey.S.view.editor && document.querySelector(".cm-editor")`));
    check("2차A: 실시간 미리보기 기본 켬", (await count(".cm-editor.cm-lp-on")) === 1);

    // 실시간 미리보기 — 커서가 맨 끝 줄('끝')에 있을 때
    const LP = "# 큰 제목\n**굵게** 와 [[환영해요|별칭]]\n- [ ] 할 일\n> [!note]- 접힌 토글\n> 속 글\n\n```columns\n왼쪽 열\n---col---\n오른쪽 열\n```\n끝";
    await ev(`document.activeElement && document.activeElement.blur()`);
    await setDoc(LP, LP.length);
    await sleep(300);
    check("실시간 미리보기: 제목 # 숨김·크게", (await ev(`document.querySelector(".cm-line.cm-lp-h1")?.textContent`)) === "큰 제목" && (await css(".cm-line.cm-lp-h1", "font-size")) === "30px");
    check("실시간 미리보기: ** 숨기고 굵게", (await ev(`document.querySelector(".cm-lp-strong")?.textContent`)) === "굵게" && !(await ev(`[...document.querySelectorAll(".cm-line")].some((l) => l.textContent.includes("**"))`)));
    check("실시간 미리보기: [[링크|별칭]] → 별칭만", (await ev(`[...document.querySelectorAll(".cm-line")].some((l) => l.textContent === "굵게 와 별칭")`)));
    check("실시간 미리보기: 할 일 상자", (await count(".cm-lp-check")) === 1);
    check("실시간 미리보기: 접힌 토글은 속 글 숨김", (await count(".cm-lp-fold.is-folded")) === 1 && !(await lineRect("속 글")));
    check("실시간 미리보기: 열 둘 나란히", (await count(".cm-lp-columns .cm-lp-col")) === 2 && (await ev(`(() => { const c = document.querySelectorAll(".cm-lp-col"); return c[0].getBoundingClientRect().top === c[1].getBoundingClientRect().top && c[0].getBoundingClientRect().left < c[1].getBoundingClientRect().left; })()`)));
    await shot("p2a-live-preview.png");
    await ev(`(() => { const v = ${ED}; v.dispatch({ selection: { anchor: 2 } }); return true; })()`);
    await sleep(150);
    check("실시간 미리보기: 커서 줄은 원문", (await ev(`document.querySelector(".cm-line.cm-lp-h1")?.textContent`)) === "# 큰 제목");
    await click(".cm-lp-check");
    check("할 일 상자 누르면 - [x] 저장", (await docText()).includes("- [x] 할 일"));
    await click(".cm-lp-fold");
    await sleep(150);
    check("토글 ▸ 누르면 - → + 로 바꿔 저장·펼침", (await docText()).includes("> [!note]+ 접힌 토글") && !!(await lineRect("속 글")));
    await click(".cm-lp-fold");
    check("토글 다시 누르면 + → -", (await docText()).includes("> [!note]- 접힌 토글"));
    await ev(`window.__odyssey.S.view.editor.setLivePreview(false)`);
    check("실시간 미리보기 끔: 원문 그대로", (await count(".cm-editor.cm-lp-on")) === 0 && (await count(".cm-lp-check")) === 0);
    await ev(`window.__odyssey.S.view.editor.setLivePreview(true)`);
    await click('.side-foot .ib[aria-label="설정"]');
    check("설정에 실시간 미리보기 칸(기본 켬)", await waitFor(`document.querySelector(".dialog .set-live-preview") && document.querySelector(".dialog .set-live-preview").checked`));
    await ev(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
    await waitFor(`!document.querySelector(".overlay")`);

    // / 메뉴
    await setDoc("", 0);
    await typeText("/");
    check("/ 메뉴가 뜬다(블록 37가지 — 2차 15 + 3차 B 13(c9bba65 계산식 더함), 도식 짧은 문법 포함 + 카드 2 + 속성 + 홈 블록 5)", (await menuOpen()) && (await count(".cm-tooltip.cm-slash-menu li")) === 37);
    check("/ 메뉴 첫 줄 '본문'·영문 이름", (await ev(`document.querySelector(".cm-slash-menu li .cm-completionLabel")?.textContent`)) === "본문" && (await ev(`document.querySelector(".cm-slash-menu li .cm-completionDetail")?.textContent`)) === "Text");
    await shot("p2a-slash-menu.png");
    await typeText("제목");
    await sleep(200);
    check("/ 메뉴 한글 검색", (await ev(`document.querySelector(".cm-slash-menu li .cm-completionLabel")?.textContent`)) === "제목 1");
    await press("ArrowDown");
    await press("Enter");
    check("방향키·Enter 로 고르면 ## 넣음", (await docText()) === "## " && (await count(".cm-tooltip.cm-slash-menu")) === 0);
    await setDoc("", 0);
    await typeText("/todo");
    await menuOpen();
    check("/ 메뉴 영문 검색", (await ev(`document.querySelector(".cm-slash-menu li .cm-completionLabel")?.textContent`)) === "할 일 목록");
    await sleep(150); // 자동 완성은 뜬 뒤 75ms 안의 Enter 는 받지 않는다(CM interactionDelay)
    await press("Enter");
    check("할 일 넣음", (await docText()) === "- [ ] ");
    await setDoc("", 0);
    await typeText("/");
    await menuOpen();
    await press("Escape");
    check("Esc 로 / 메뉴 닫힘(글은 그대로)", (await count(".cm-tooltip.cm-slash-menu")) === 0 && (await docText()) === "/");

    // @멘션
    await setDoc("회의 ", 3);
    await typeText("@오");
    check("@ 멘션 창(오늘)", (await menuOpen()) && (await ev(`document.querySelector(".cm-mention-menu li .cm-completionLabel")?.textContent`)) === "오늘");
    await sleep(150);
    await press("Enter");
    const today = await ev(`(() => { const d = new Date(); return d.getFullYear() + "-" + String(d.getMonth() + 1).padStart(2, "0") + "-" + String(d.getDate()).padStart(2, "0"); })()`);
    check("@오늘 → [[YYYY-MM-DD]]", (await docText()) === `회의 [[${today}]]`);
    await setDoc("", 0);
    await typeText("@환영");
    await menuOpen();
    check("@ 노트 고르기", await ev(`[...document.querySelectorAll(".cm-mention-menu li .cm-completionLabel")].some((l) => l.textContent === "환영해요")`));
    await ev(`(() => { const li = [...document.querySelectorAll(".cm-mention-menu li")].find((l) => l.querySelector(".cm-completionLabel").textContent === "환영해요"); li.dispatchEvent(new MouseEvent("mousedown", { bubbles: true })); li.click(); return true; })()`);
    await sleep(150);
    check("@노트 → [[노트]]", (await docText()) === "[[환영해요]]");

    // ⋮⋮ 손잡이
    await setDoc("첫째 문단\n\n둘째 문단\n\n셋째 문단", 0);
    await ev(`document.activeElement && document.activeElement.blur()`);
    await sleep(200);
    let r = await lineRect("첫째 문단");
    await mouse("mouseMoved", r.x + 30, r.y + r.h / 2);
    check("손잡이: 블록에 올리면 보임", await waitFor(`document.querySelector(".cm-block-handle.is-on")?.dataset.line === "0"`, 2000));
    const hr = await ev(`(() => { const r = document.querySelector(".cm-block-handle").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, right: r.right }; })()`);
    check("손잡이: 블록 왼쪽", hr.right <= r.x + 1, JSON.stringify(hr) + " " + JSON.stringify(r));
    await mouse("mouseMoved", hr.x, hr.y);
    await mouse("mousePressed", hr.x, hr.y, 1);
    await mouse("mouseReleased", hr.x, hr.y);
    check("손잡이 누르면 메뉴(바꾸기·복제·위로·아래로·삭제)", await waitFor(`(() => { const m = document.querySelector(".menu"); if (!m) return false; const t = m.textContent; return t.includes("다른 블록으로 바꾸기") && t.includes("복제") && t.includes("위로") && t.includes("아래로") && t.includes("삭제"); })()`, 2000));
    await shot("p2a-block-menu.png");
    await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.startsWith("아래로")).click()`);
    check("메뉴 아래로 → md 이동", (await docText()) === "둘째 문단\n\n첫째 문단\n\n셋째 문단");
    r = await lineRect("둘째 문단");
    await mouse("mouseMoved", r.x + 30, r.y + r.h / 2);
    await waitFor(`document.querySelector(".cm-block-handle.is-on")?.dataset.line === "0"`, 2000);
    let h2 = await ev(`(() => { const r = document.querySelector(".cm-block-handle").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
    await mouse("mouseMoved", h2.x, h2.y);
    await mouse("mousePressed", h2.x, h2.y, 1);
    await mouse("mouseReleased", h2.x, h2.y);
    await waitFor(`document.querySelector(".menu")`, 2000);
    await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.startsWith("제목 2")).click()`);
    check("메뉴 바꾸기 → 접두어만(## )", (await docText()) === "## 둘째 문단\n\n첫째 문단\n\n셋째 문단");
    // 끌어서 맨 아래로
    r = await lineRect("둘째 문단");
    await mouse("mouseMoved", r.x + 30, r.y + r.h / 2);
    await waitFor(`document.querySelector(".cm-block-handle.is-on")?.dataset.line === "0"`, 2000);
    h2 = await ev(`(() => { const r = document.querySelector(".cm-block-handle").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
    const last = await lineRect("셋째 문단");
    await mouse("mouseMoved", h2.x, h2.y);
    await mouse("mousePressed", h2.x, h2.y, 1);
    await mouse("mouseMoved", h2.x + 20, h2.y + 20, 1);
    await mouse("mouseMoved", last.x + 40, last.y + last.h - 3, 1);
    check("끌면 놓을 자리 줄이 보임", (await count(".cm-block-drop.is-on")) === 1);
    await mouse("mouseReleased", last.x + 40, last.y + last.h - 3);
    check("끌어 놓으면 md 이동", (await docText()) === "첫째 문단\n\n셋째 문단\n\n## 둘째 문단", JSON.stringify(await docText()));
    check("손잡이 끈 뒤 메뉴 안 뜸", (await count(".menu")) === 0);
  }

  // 13) 2차 B — DB 보기(표·보드·달력)·칸 고치기 저장·새 베이스·블록 참조·템플릿 단추·즐겨찾기·최근·내보내기
  {
    const S = "window.__odyssey.S";
    const ED = `${S}.view.editor.view`;
    const setDoc = (t, anchor = 0) => ev(`(() => { const v = ${ED}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(t)} }, selection: { anchor: ${Number(anchor)} } }); return true; })()`);
    const docText = () => ev(`${ED}.state.doc.toString()`);
    const fileText = (p) => ev(`${S}.vault.readText(${JSON.stringify(p)}).catch(() => null)`);
    const curPath = () => ev(`${S}.view && ${S}.view.path`);
    const mode = (m) => ev(`(() => { const t = ${S}.ws.tabs[${S}.ws.active]; return t && t.mode; })()`).then(async (cur) => { if (cur !== m) { await ev(`window.__odyssey.setMode(${JSON.stringify(m)})`); await waitFor(m === "preview" ? `document.querySelector(".preview")` : `document.querySelector(".cm-editor")`); } });
    const newNamed = async (name, text) => {
      await ev(`document.activeElement && document.activeElement.blur()`);
      const prev = await curPath(); // 앞 노트도 '제목 없음'일 수 있어 새 노트로 바뀐 것까지 본다
      await key("n", { ctrl: true });
      await waitFor(`document.querySelector(".doc-title") && document.querySelector(".doc-title").value === "" && /제목 없음/.test(${S}.view.path) && ${S}.view.path !== ${JSON.stringify(prev)} && ${S}.view.editor`);
      await ev(`(() => { const t = document.querySelector(".doc-title"); t.focus(); t.value = ${JSON.stringify(name)}; t.blur(); return true; })()`);
      await waitFor(`${S}.view && ${S}.view.path === ${JSON.stringify(name + ".md")} && ${S}.view.editor`);
      await setDoc(text, 0);
      await sleep(900); // 0.7초 뒤 저장
      return name + ".md";
    };
    const pad = (n) => String(n).padStart(2, "0");
    const now = new Date();
    const ym = `${now.getFullYear()}-${pad(now.getMonth() + 1)}`;

    check("2차B: 리본 '새 베이스' 켜짐", (await ev(`(() => { const b = document.querySelector('.ribbon .ib[aria-label^="새 베이스"]'); return !!b && !b.disabled; })()`)));
    // 데이터 노트 셋(머리말 status·due)
    const rows = [["일감 가", "할 일", `${ym}-05`], ["일감 나", "하는 중", `${ym}-12`], ["일감 다", "끝", `${ym}-20`]];
    for (const [n, st, due] of rows) await newNamed(n, `---\nstatus: ${st}\ndue: ${due}\n---\n${n} 본문`);
    check("2차B: 데이터 노트 셋 저장", (await fileText("일감 가.md"))?.includes("status: 할 일"));

    // 새 베이스 → 읽기에서 표
    await click('.ribbon .ib[aria-label^="새 베이스"]');
    check("2차B: 새 베이스 노트가 읽기로 열리고 표가 보인다", await waitFor(`${S}.view && /^새 베이스/.test(${S}.view.path.split("/").pop()) && document.querySelector(".preview .odb-table")`));
    const basePath = await curPath();
    check("2차B: 새 베이스 파일은 odb 뼈대 그대로(md)", (await fileText(basePath)) === "```odb\nsource: ''\nview: table\ncolumns: ['@name']\n```\n");

    // 보기 모음: 표·보드·달력 세 펜스
    const VIEWS = "보기 모음\n\n```odb\nsource: ''\nview: table\ncolumns: ['@name', status, due]\nfilter: [{prop: status, op: not-empty}]\nsort: [{prop: due, dir: asc}]\n```\n\n```odb\nsource: ''\nview: board\ngroup: status\ncolumns: ['@name', due]\nfilter: [{prop: status, op: not-empty}]\n```\n\n```odb\nsource: ''\nview: calendar\ndate: due\ncolumns: ['@name', status]\nfilter: [{prop: status, op: not-empty}]\n```\n";
    await mode("source");
    await setDoc(VIEWS, 0);
    await sleep(300);
    check("2차B: 편집기에서 커서가 펜스 밖이면 DB 보기 위젯", (await count(".cm-editor .odb-editor-widget")) === 3 && (await count(".cm-editor .odb-editor-widget .odb-table")) === 1);
    await ev(`(() => { ${S}.view.editor.setEditing(true); const v = ${ED}; v.dispatch({ selection: { anchor: v.state.doc.toString().indexOf("view: board") } }); return true; })()`); // 편집 상태에서 프로그램이 커서를 펜스 안에 두면(찾기 등) 원문
    await sleep(200);
    check("2차B: 커서가 펜스 안이면 원문", (await count(".cm-editor .odb-editor-widget")) === 2);
    await mode("preview");
    check("2차B: 읽기 화면에 표·보드·달력", (await waitFor(`document.querySelector(".preview .odb-table") && document.querySelector(".preview .odb-board") && document.querySelector(".preview .odb-month")`)));
    check("2차B: 표에 행 셋(필터)", (await count(".preview .odb-table tbody tr")) === 3);
    check("2차B: 보드에 열 셋", (await count(".preview .odb-board .odb-column")) >= 3);
    check("2차B: 달력에 일감 셋", (await count(".preview .odb-month .odb-event")) === 3);
    check("2차B: 표 글자 크기는 테마 --fs-ui(14px)", (await css(".preview .odb-table", "font-size")) === "14px");
    const scrollTo = (sel) => ev(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); el.scrollIntoView({ block: "start" }); return true; })()`);
    await scrollTo(".preview .odb-table"); await shot("p2b-table.png");
    await scrollTo(".preview .odb-board"); await shot("p2b-board.png");
    await scrollTo(".preview .odb-calendar"); await shot("p2b-calendar.png");

    // 칸 고치기 → 그 노트 머리말에 저장(볼트 저장소 경유: 파일·색인·스냅샷)
    await ev(`document.querySelector('.preview .odb-table [data-path="일감 가.md"][data-prop="status"]').click()`);
    check("2차B: 칸을 누르면 입력칸", await waitFor(`document.querySelector(".preview .odb-table .odb-input")`));
    await ev(`(() => { const i = document.querySelector(".preview .odb-table .odb-input"); i.value = "검토"; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); return true; })()`);
    check("2차B: 칸 고치기가 파일 머리말에 저장", await waitFor(`${S}.vault.readText("일감 가.md").then((t) => /status: "?검토"?/.test(t) && t.includes("일감 가 본문"))`, 5000), await fileText("일감 가.md"));
    check("2차B: 색인도 바뀜(다른 보기 새로 그림)", await waitFor(`[...document.querySelectorAll(".preview .odb-board .odb-column h3")].some((h) => h.textContent.startsWith("검토"))`, 3000));
    // 보드 열 옮기기(선택 상자 = 끌기와 같은 저장)
    await ev(`(() => { const s = document.querySelector('.preview .odb-board select[data-path="일감 나.md"]'); const o = [...s.options].find((x) => x.textContent === "끝"); s.value = o.value; s.dispatchEvent(new Event("change")); return true; })()`);
    check("2차B: 보드 열 옮기기 저장", await waitFor(`${S}.vault.readText("일감 나.md").then((t) => /status: "?끝"?/.test(t))`, 5000), await fileText("일감 나.md"));

    // 블록 참조·끼워 보기
    await newNamed("블록원본", "회의는 금요일 ^meet\n\n둘째 블록");
    await newNamed("끼움", "![[블록원본#^meet]]\n\n[[블록원본#^meet|원본으로]]");
    await mode("preview");
    check("2차B: ![[노트#^id]] 끼워 보기", await waitFor(`document.querySelector(".preview .embed-note.embed-block .embed-body")?.textContent.trim() === "회의는 금요일"`));
    await ev(`[...document.querySelectorAll(".preview a.internal-link")].find((a) => a.textContent === "원본으로").click()`);
    check("2차B: [[노트#^id]] 링크로 그 노트 열기", await waitFor(`${S}.view && ${S}.view.path === "블록원본.md"`));
    await mode("source");
    await setDoc("회의는 월요일 ^meet\n\n둘째 블록", 0);
    await sleep(900);
    await ev(`(() => { const v = ${ED}; v.dispatch({ selection: { anchor: v.state.doc.length - 2 } }); return true; })()`);
    await click('.navbar .nav-acts .ib[aria-label="더 보기"]');
    await waitFor(`[...document.querySelectorAll(".menu button")].some((b) => b.textContent.includes("블록 링크 복사"))`, 2000);
    check("2차B: ⋮ 메뉴에 블록 링크 복사·HTML로 내보내기·PDF로 인쇄", await ev(`(() => { const t = [...document.querySelectorAll(".menu button")].map((b) => b.textContent).join("|"); return t.includes("블록 링크 복사") && t.includes("HTML로 내보내기") && t.includes("PDF로 인쇄"); })()`));
    await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.includes("블록 링크 복사")).click()`);
    check("2차B: 블록 링크 복사 → 줄 끝에 ^id", await waitFor(`/^둘째 블록 \\^[a-z0-9]{6}$/m.test(${ED}.state.doc.toString())`, 3000), await docText());
    await ev(`document.activeElement && document.activeElement.blur()`);
    await key("ArrowLeft", { alt: true });
    await waitFor(`${S}.view && ${S}.view.path === "끼움.md"`, 3000);
    await mode("preview");
    check("2차B: 원본을 한 번 고치면 끼운 곳도 바뀜", await waitFor(`${S}.view && ${S}.view.path === "끼움.md" && document.querySelector(".preview .embed-body")?.textContent.trim() === "회의는 월요일"`, 5000), await curPath());
    // 괄호 자동 닫기로 생긴 ![] · ![[]] 안에 [[링크]] 를 붙여도 ![[…]] 하나가 된다(사용자 2026-10-24 실사용에서 발견)
    await newNamed("붙이기", "");
    const pasteAt = (t, at, clip) => ev(`(async () => { const v = ${ED}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(t)} }, selection: { anchor: ${at} } }); const dt = new DataTransfer(); dt.setData("text/plain", ${JSON.stringify(clip)}); v.contentDOM.dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true })); return v.state.doc.toString(); })()`);
    const pasted = [await pasteAt("![]", 2, "[[블록원본#^meet]]"), await pasteAt("![[]]", 3, "[[블록원본#^meet]]"), await pasteAt("[]", 1, "[[블록원본#^meet]]")];
    check("2차B: ![] · ![[]] · [] 안에 붙인 링크의 겹친 괄호 걷기", JSON.stringify(pasted) === JSON.stringify(["![[블록원본#^meet]]", "![[블록원본#^meet]]", "[[블록원본#^meet]]"]), JSON.stringify(pasted));

    // 템플릿 단추
    await newNamed("틀", "# {{title}}\n날짜 {{date}}");
    await newNamed("단추", "```odyssey-button\nlabel: 회의록 만들기\ntemplate: 틀\n```\n");
    await mode("preview");
    check("2차B: 단추가 보인다(이름은 글로)", await waitFor(`document.querySelector(".preview .note-button")?.textContent === "회의록 만들기"`));
    await click(".preview .note-button");
    const ymd = `${ym}-${pad(now.getDate())}`;
    check("2차B: 단추 → 템플릿으로 새 노트", await waitFor(`${S}.view && ${S}.view.path === "틀 ${ymd}.md"`, 5000), await curPath());
    check("2차B: 템플릿 {{title}}·{{date}} 채움", await waitFor(`${S}.vault.readText("틀 ${ymd}.md").then((t) => t === "# 틀 ${ymd}\\n날짜 ${ymd}")`, 3000), await fileText(`틀 ${ymd}.md`));

    // 즐겨찾기·최근
    await click('.navbar .nav-acts .ib[aria-label="더 보기"]');
    await waitFor(`document.querySelector(".menu")`, 2000);
    await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.includes("책갈피에 넣기")).click()`);
    await click('.side-tabs .ib[data-view="bookmarks"]');
    check("2차B: 왼쪽 칸에 즐겨찾기·최근 두 구역", await waitFor(`document.querySelectorAll(".side-body .side-section-title").length === 2`));
    check("2차B: 즐겨찾기 = 책갈피(app.json)", await waitFor(`document.querySelectorAll('.side-body .tree-item[data-list="favorites"]').length === 1`) && await waitFor(`${S}.vault.readText(".odyssey/app.json").then((t) => JSON.parse(t).bookmarks.includes("틀 ${ymd}.md"))`));
    check("2차B: 최근(이 기기 workspace.json) 5개 이상", (await count('.side-body .tree-item[data-list="recent"]')) >= 5);
    check("2차B: 최근은 workspace.json 에 저장", await waitFor(`${S}.vault.readText(".odyssey/workspace.json").then((t) => (JSON.parse(t).recent || []).includes("틀 ${ymd}.md"))`, 3000));
    await shot("p2b-favorites.png");
    await click('.side-tabs .ib[data-view="files"]');

    // 내보내기·인쇄
    // 표·보드·달력을 넣은 '새 베이스' 노트로 빠른 이동(Ctrl+O)
    const baseName = basePath.replace(/\.md$/, "");
    await key("o", { ctrl: true });
    await waitFor(`document.querySelector(".dialog.palette input")`, 2000);
    await ev(`(() => { const i = document.querySelector(".dialog.palette input"); i.value = ${JSON.stringify(baseName)}; i.dispatchEvent(new Event("input")); return true; })()`);
    await sleep(200);
    await ev(`(() => { const i = [...document.querySelectorAll(".palette-item")].find((x) => x.querySelector("span")?.textContent === ${JSON.stringify(baseName)}); i && i.dispatchEvent(new MouseEvent("mousedown", { bubbles: true })); return !!i; })()`);
    check("2차B: 빠른 이동으로 베이스 노트", await waitFor(`${S}.view && ${S}.view.path === ${JSON.stringify(basePath)}`, 3000), await curPath());
    await click('.navbar .nav-acts .ib[aria-label="더 보기"]');
    await waitFor(`document.querySelector(".menu")`, 2000);
    await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.includes("HTML로 내보내기")).click()`);
    check("2차B: HTML로 내보내기(한 파일·스크립트 없음·DB 표 포함)", await waitFor(`${S}.lastExport && !/<script/i.test(${S}.lastExport.html) && ${S}.lastExport.html.includes("odb-table") && ${S}.lastExport.html.includes("default-src 'none'")`, 5000), JSON.stringify(await ev(`[${S}.view && ${S}.view.path, !!${S}.lastExport, ${S}.lastExport ? ${S}.lastExport.html.slice(-600) : null, [...document.querySelectorAll(".toast")].map((t) => t.textContent)]`)));
    // 설치형 창 둥글게(loop.css)는 화면에만 — 인쇄에서 쪽마다 가장자리 선(body::after)이 찍히지 않아야 한다
    await ev(`document.documentElement.dataset.frame = "tauri"`);
    await page("Emulation.setEmulatedMedia", { media: "print" });
    check("인쇄: 설치형이어도 body::after 가장자리 선·둥근 잘라냄 없음", (await ev(`getComputedStyle(document.body, "::after").content`)) === "none" && (await css("body", "clip-path")) === "none");
    await page("Emulation.setEmulatedMedia", { media: "" });
    await ev(`delete document.documentElement.dataset.frame`);
    await page("Emulation.setEmulatedMedia", { media: "print" });
    check("2차B: PDF 인쇄 화면은 글만(띠·칸·탭 숨김)", (await css(".ribbon", "display")) === "none" && (await css(".side", "display")) === "none" && (await css(".tabbar", "display")) === "none");
    await page("Emulation.setEmulatedMedia", { media: "" });
    // 인쇄(PDF) 종이 색(R0620): 밝은 테마를 뺀 뒤에도 인쇄는 흰 종이 색 — 앱 인쇄 길(printNote)로 <html data-print> 가 붙은 동안 본문 요소 색을 잰다
    {
      const printOut = process.env.ERGO_PRINT_OUT || join(outDir, "print");
      mkdirSync(printOut, { recursive: true });
      await newNamed("인쇄 색 시험", PRINT_NOTE_BODY);
      await mode("preview");
      await waitFor(`document.querySelector(".preview .dg-svg text") && document.querySelector(".preview .callout") && document.querySelector(".preview pre code")`, 5000);
      await ev(`document.activeElement && document.activeElement.blur()`);
      await ev(`(() => { window.__printSnap = null; window.print = () => { window.__printSnap = ${printAuditExpr()}; }; return true; })()`);
      await click('.navbar .nav-acts .ib[aria-label="더 보기"]');
      await waitFor(`document.querySelector(".menu")`, 2000);
      await page("Emulation.setEmulatedMedia", { media: "print" });
      await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.includes("PDF로 인쇄")).click()`);
      const gotSnap = await waitFor(`window.__printSnap`, 3000);
      const snap = gotSnap ? JSON.parse(await ev(`window.__printSnap`)) : null;
      check("인쇄 색: 앱 인쇄 길이 인쇄 동안 <html data-print> 를 붙인다", !!snap && snap.print === "1", JSON.stringify(snap && snap.print));
      const verdict = snap ? printVerdict(snap) : "측정 못 함";
      check("인쇄 색: 종이 흰색·본문 요소 명암비 4.5 이상·어두운 판 바탕 없음", verdict === "", verdict);
      if (snap) { console.log("인쇄 색 잰 값(종이 " + snap.paper + ")\n| 요소 | 글자색 | 바탕색 | 명암비 |\n|---|---|---|---|\n" + printTable(snap)); writeFileSync(join(printOut, "print-colors.json"), JSON.stringify(snap, null, 1)); }
      check("인쇄 색: 인쇄가 끝나면 data-print 가 풀리고 어두운 판으로 돌아온다", await waitFor(`!document.documentElement.dataset.print && document.documentElement.dataset.theme === "dark"`, 2000));
      await page("Emulation.setEmulatedMedia", { media: "" });
      // PDF 한 장 — 인쇄 동안과 같은 상태(data-print)로 뽑아 종이 색을 눈으로도 본다
      await ev(`(document.documentElement.dataset.print = "1", true)`);
      const pdf = await page("Page.printToPDF", { printBackground: true, preferCSSPageSize: false });
      await ev(`(delete document.documentElement.dataset.print, true)`);
      writeFileSync(join(printOut, "print-note.pdf"), Buffer.from(pdf.data, "base64"));
      check("인쇄 색: PDF 한 장을 남긴다", Buffer.from(pdf.data, "base64").length > 1000);
      // 참고(판정 아님): 브라우저 Ctrl+P 는 printNote 를 안 거쳐 data-print 가 없다 — 그때 본문이 어떤 색인지 기록만 한다
      await page("Emulation.setEmulatedMedia", { media: "print" });
      const plain = JSON.parse(await ev(printAuditExpr()));
      await page("Emulation.setEmulatedMedia", { media: "" });
      writeFileSync(join(printOut, "print-colors-ctrlp.json"), JSON.stringify(plain, null, 1));
    }
    // HTML 내보내기 용지 색(사용자 2026-11-21): 흰 종이(기본)는 인쇄와 같은 식으로 잰다 — 종이 흰색·명암비 4.5·어두운 판 바탕 없음. 어두운 판은 앱 화면 색 그대로. 고른 값은 기억.
    {
      const expOut = process.env.ERGO_EXPORT_OUT || join(outDir, "export-paper");
      mkdirSync(expOut, { recursive: true });
      const norm = (v) => ev(`(() => { const e = document.createElement("i"); e.style.color = ${JSON.stringify(v)}; document.body.append(e); const c = getComputedStyle(e).color; e.remove(); return c; })()`);
      const menuTexts = async () => { await click('.navbar .nav-acts .ib[aria-label="더 보기"]'); await waitFor(`document.querySelector(".menu")`, 2000); return JSON.parse(await ev(`JSON.stringify([...document.querySelectorAll(".menu button")].map((b) => [b.textContent, b.classList.contains("checked")]))`)); };
      const exportVia = async (label) => {
        await ev(`(${S}.lastExport = null, true)`);
        await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.includes(${JSON.stringify(label)})).click()`);
        await waitFor(`${S}.lastExport`, 8000);
        return ev(`${S}.lastExport && ${S}.lastExport.html`);
      };
      // 내보낸 파일을 디스크에 쓰고 새 탭(file://)으로 열어 같은 식으로 잰다 — 파일 안 CSP 그대로(앱 CSP 를 물려받는 iframe 은 안 씀). 같은 탭에서 PNG 도 남긴다.
      const measure = async (name, html) => {
        const file = join(expOut, name + ".html");
        writeFileSync(file, html);
        const { targetId: tid } = await send("Target.createTarget", { url: "file://" + file });
        const { sessionId: sid } = await send("Target.attachToTarget", { targetId: tid, flatten: true });
        const run = async (expression) => { const r = await send("Runtime.evaluate", { expression, returnByValue: true }, sid); if (r.exceptionDetails) throw new Error("내보낸 파일 측정: " + (r.exceptionDetails.exception?.description || r.exceptionDetails.text)); return r.result.value; };
        try {
          await send("Emulation.setDeviceMetricsOverride", { width: 900, height: 1100, deviceScaleFactor: 1, mobile: false }, sid);
          let ready = false;
          for (let i = 0; i < 40 && !ready; i++) { try { ready = await run(`!!document.querySelector(".export-page h1")`); } catch { /* 아직 */ } if (!ready) await sleep(100); }
          const snap = JSON.parse(await run(printAuditExpr(exportRows(), ".export-page")));
          const body = await run(`getComputedStyle(document.body).backgroundColor + "|" + getComputedStyle(document.body).color`);
          const png = await send("Page.captureScreenshot", { format: "png" }, sid);
          writeFileSync(join(expOut, name + ".png"), Buffer.from(png.data, "base64"));
          return { snap, body };
        } finally { await send("Target.closeTarget", { targetId: tid }).catch(() => {}); }
      };
      await ev(`localStorage.removeItem("odyssey.exportPaper")`);
      const appBg = await norm(await ev(`getComputedStyle(document.documentElement).getPropertyValue("--bg").trim()`));
      const appBgRaw = await ev(`getComputedStyle(document.documentElement).getPropertyValue("--bg").trim()`), appTextRaw = await ev(`getComputedStyle(document.documentElement).getPropertyValue("--text").trim()`);
      const appText = await norm(await ev(`getComputedStyle(document.documentElement).getPropertyValue("--text").trim()`));
      let items = await menuTexts();
      const wi = items.find(([t]) => t.includes("HTML로 내보내기 · 흰 종이")), di = items.find(([t]) => t.includes("HTML로 내보내기 · 어두운 판"));
      check("내보내기 용지: 더 보기 메뉴에 흰 종이·어두운 판 두 줄, 처음엔 아무 값도 안 골라 흰 종이가 기본(체크)", !!wi && !!di && wi[1] === true && di[1] === false, JSON.stringify(items.filter(([t]) => t.includes("HTML"))));
      const whiteHtml = await exportVia("HTML로 내보내기 · 흰 종이");
      check("내보내기 용지: 흰 종이 파일은 혼자 열리는 한 장(스크립트 없음·바깥 주소 없음·CSP)", !!whiteHtml && !/<script/i.test(whiteHtml) && /default-src 'none'/.test(whiteHtml) && !/(src|href)="https?:/i.test(whiteHtml), String(whiteHtml).slice(0, 80));
      const { snap: ws } = await measure("sample-white", whiteHtml);
      const wv = printVerdict(ws);
      check("내보내기 용지: 흰 종이 — 본문 바탕 흰색·글자 명암비 4.5 이상·어두운 판 바탕 없음(코드·표·수식·그림·콜아웃 포함, 인쇄 검사와 같은 식)", wv === "", wv);
      check("내보내기 용지: 흰 종이 — 어두운 판 색이 파일에 남지 않는다(--bg·--text 가 앱 화면 값과 다르다)", !whiteHtml.includes(`--bg: ${appBgRaw};`) && !whiteHtml.includes(`--text: ${appTextRaw};`) && ws.paper !== "#" + appBgRaw.replace("#", ""), `paper=${ws.paper} 앱 --bg=${appBgRaw}`);
      check("내보내기 용지: 내보낸 뒤 앱 화면에 data-print 가 남지 않고 어두운 판 그대로", await ev(`!document.documentElement.dataset.print && getComputedStyle(document.documentElement).getPropertyValue("--bg").trim() !== ""`) && (await norm(await ev(`getComputedStyle(document.documentElement).getPropertyValue("--bg").trim()`))) === appBg);
      check("내보내기 용지: 고른 값(흰 종이)을 기억", (await ev(`localStorage.getItem("odyssey.exportPaper")`)) === "white");
      items = await menuTexts();
      const darkHtml = await exportVia("HTML로 내보내기 · 어두운 판");
      check("내보내기 용지: 어두운 판을 고르면 기억한다", (await ev(`localStorage.getItem("odyssey.exportPaper")`)) === "dark" && !!darkHtml);
      const { snap: ds, body: dBodyBg } = await measure("sample-dark", darkHtml);
      check("내보내기 용지: 어두운 판 — 본문 바탕·글자색이 앱 화면(--bg·--text)과 같다(지금 모양 그대로)", dBodyBg === `${appBg}|${appText}`, `${dBodyBg} / 앱 ${appBg}|${appText}`);
      check("내보내기 용지: 어두운 판 파일은 흰 종이 파일과 :root 색이 다르다", whiteHtml !== darkHtml && ws.paper !== ds.paper, `${ws.paper} / ${ds.paper}`);
      items = await menuTexts();
      check("내보내기 용지: 메뉴 체크가 마지막에 고른 어두운 판으로 옮겨 감", items.find(([t]) => t.includes("· 어두운 판"))?.[1] === true && items.find(([t]) => t.includes("· 흰 종이"))?.[1] === false, JSON.stringify(items.filter(([t]) => t.includes("HTML"))));
      await ev(`document.querySelector(".menu")?.remove(); true`);
      writeFileSync(join(expOut, "colors-white.json"), JSON.stringify(ws, null, 1));
      writeFileSync(join(expOut, "colors-dark.json"), JSON.stringify(ds, null, 1));
      await ev(`localStorage.removeItem("odyssey.exportPaper")`);
    }
    if (process.env.ERGO_PRINT_ONLY === "1") { await cleanup(); console.log(`PASS ${pass} FAIL ${fail}`); process.exit(fail ? 1 : 0); }
  }

  // ── 3차 A — 노션식 페이지: 빈 제목·틀·하위 페이지 나무·페이지 스타일·원문 보기·Ctrl+P 찾기·홈
  {
    const S3 = "window.__odyssey.S";
    const menuClick = (label) => ev(`(() => { const b = [...document.querySelectorAll(".menu button")].find((x) => x.querySelector(".grow")?.textContent === ${JSON.stringify(label)}); if (!b) return false; b.click(); return true; })()`);
    const openMore = () => click('.navbar .nav-acts .ib[aria-label="더 보기"]');
    const typeTitle = (name) => ev(`(() => { const t = document.querySelector(".doc-title"); t.focus(); t.value = ${JSON.stringify(name)}; t.blur(); return true; })()`);
    const fileText3 = (p) => ev(`${S3}.vault.readText(${JSON.stringify(p)}).catch(() => null)`);
    await ev(`document.activeElement && document.activeElement.blur()`);
    await click('.side-tabs .ib[data-view="files"]');

    // 3) 빈 제목 + 19) 틀 목록
    await key("n", { ctrl: true });
    check("3차A: 새 페이지는 빈 제목·흐린 '제목 없음'·틀 목록(기본 셋)", await waitFor(`document.querySelector(".doc-title")?.value === "" && document.querySelector(".doc-title").placeholder === "제목 없음" && document.querySelectorAll(".page-templates .tpl-btn").length >= 3`));
    await shot("p3a-templates.png");
    await typeTitle("상위 페이지");
    check("3차A: 처음 친 제목이 파일 이름", await waitFor(`${S3}.view && ${S3}.view.path === "상위 페이지.md" && ${S3}.view.editor`));
    await waitFor(`document.querySelector('.page-templates .tpl-btn[data-tpl="builtin:meeting"]')`);
    await click('.page-templates .tpl-btn[data-tpl="builtin:meeting"]');
    check("3차A: 회의록 틀을 고르면 글에 들어가고 틀 목록은 숨는다", await waitFor(`${S3}.view.editor && ${S3}.view.editor.view.state.doc.toString().includes("## 참석") && !document.querySelector(".page-templates:not([hidden])")`));
    check("3차A: 틀 아이콘 머리말이 파일에 저장", await waitFor(`${S3}.vault.readText("상위 페이지.md").then((t) => t.includes("icon:") && t.includes("## 안건"))`, 4000));

    // 1·2) 하위 페이지 = 폴더, 노션식 나무
    check("3차A: 나무 줄에 + 하위 페이지·⋯ 단추", (await count('.page-row[data-path="상위 페이지.md"] .row-act')) === 2);
    await ev(`document.querySelector('.page-row[data-path="상위 페이지.md"] .row-act[aria-label="하위 페이지 추가"]').click()`);
    check("3차A: 하위 페이지는 '상위 페이지/' 폴더 안에", await waitFor(`${S3}.view && ${S3}.view.path.startsWith("상위 페이지/") && ${S3}.view.editor`));
    await typeTitle("하위 하나");
    check("3차A: 하위 페이지 이름", await waitFor(`${S3}.view && ${S3}.view.path === "상위 페이지/하위 하나.md"`));
    check("3차A: 나무에서 폴더는 따로 안 보이고 페이지 밑에 하위가 보인다", await waitFor(`document.querySelector('.page-row[data-path="상위 페이지/하위 하나.md"]') && !document.querySelector('.page-row[data-kind="folder"][data-path="상위 페이지"]') && document.querySelector('.page-row[data-path="상위 페이지.md"] .twist.has-kids')`));
    check("3차A: 빵부스러기에 상위 페이지 단추", (await count(".navbar .crumb .crumb-page")) === 1);
    const rowH3 = await ev(`document.querySelector('.page-row[data-path="상위 페이지.md"]').getBoundingClientRect().height`);
    check("3차A: 나무 줄 높이 약 32px", rowH3 >= 30 && rowH3 <= 34, String(rowH3));
    await click(".navbar .crumb .crumb-page");
    check("3차A: 상위 페이지 아래 하위 페이지 목록(페이지 속 페이지)", await waitFor(`${S3}.view.path === "상위 페이지.md" && [...document.querySelectorAll(".subpages .subpage-link")].some((b) => b.textContent.includes("하위 하나"))`));
    await ev(`document.querySelector('.page-row[data-path="상위 페이지.md"]').dispatchEvent(new MouseEvent("mouseover", { bubbles: true }))`);
    await shot("p3a-tree.png");

    // 17) 페이지 스타일(⋮ 메뉴 → 머리말 font·small·full)
    await openMore();
    check("3차A: ⋮ 메뉴에 원문 보기·글꼴 셋·작은 글자·전체 폭", await waitFor(`(() => { const t = [...document.querySelectorAll(".menu button .grow")].map((x) => x.textContent); return ["원문 보기", "글꼴 기본", "글꼴 세리프", "글꼴 고정폭", "작은 글자", "전체 폭", "하위 페이지 추가"].every((l) => t.includes(l)); })()`));
    await menuClick("글꼴 세리프");
    check("3차A: 세리프 글꼴(머리말 font: serif)", await waitFor(`document.querySelector(".page.font-serif") && /serif/i.test(getComputedStyle(document.querySelector(".page.font-serif .cm-scroller")).fontFamily)`) && /font: serif/.test(await fileText3("상위 페이지.md")));
    await openMore(); await waitFor(`document.querySelector(".menu")`); await menuClick("작은 글자");
    check("3차A: 작은 글자", await waitFor(`document.querySelector(".page.small") && parseFloat(getComputedStyle(document.querySelector(".page.small .cm-editor")).fontSize) < 17`));
    await openMore(); await waitFor(`document.querySelector(".menu")`); await menuClick("전체 폭");
    check("3차A: 전체 폭(머리말 full: true)", await waitFor(`document.querySelector(".page.wide.small.font-serif")`) && /full: true/.test(await fileText3("상위 페이지.md")));
    await shot("p3a-style.png");
    await openMore(); await waitFor(`document.querySelector(".menu")`); await menuClick("글꼴 기본");
    check("3차A: 글꼴 기본은 머리말 키를 뺀다", await waitFor(`!document.querySelector(".page.font-serif")`) && !/font:/.test(await fileText3("상위 페이지.md")));
    // Geist(동봉 woff2, @font-face "Geist Notes") — 고르면 본문이 실제로 그 글꼴로 그려진다
    await openMore(); await waitFor(`document.querySelector(".menu")`); await menuClick("글꼴 Geist");
    check("Geist: 고르면 본문 글꼴이 Geist 로 그려짐(document.fonts 로드·머리말 font: geist)",
      await waitFor(`document.querySelector(".page.font-geist") && /Geist Notes/.test(getComputedStyle(document.querySelector(".page.font-geist .cm-scroller")).fontFamily)`)
      && await ev(`document.fonts.load('400 17px "Geist Notes"', "Ag").then((f) => f.length > 0 && document.fonts.check('400 17px "Geist Notes"', "Ag") && [...document.fonts].some((x) => x.family.replace(/"/g, "") === "Geist Notes" && x.weight === "400" && x.status === "loaded"))`)
      && /font: geist/.test(await fileText3("상위 페이지.md")));
    await shot("geist-page.png");
    await openMore(); await waitFor(`document.querySelector(".menu")`); await menuClick("글꼴 기본");
    check("Geist: 글꼴 기본으로 되돌리면 키를 뺀다", await waitFor(`!document.querySelector(".page.font-geist")`) && !/font:/.test(await fileText3("상위 페이지.md")));

    // 4) 한 화면 — 원문 보기는 Ctrl+E·⋮ 에만, 탭 줄에 원문/읽기 단추 없음
    check("3차A: 탭 줄에 원문↔읽기 단추 없음", (await count('.navbar .ib[aria-label^="읽기"], .navbar .ib[aria-label^="원문"]')) === 0);
    await key("e", { ctrl: true });
    check("3차A: Ctrl+E 원문 보기(실시간 미리보기 끔·표시)", await waitFor(`document.querySelector(".page.raw") && !document.querySelector(".cm-editor.cm-lp-on") && document.querySelector(".navbar .mode-chip")`));
    await key("e", { ctrl: true });
    check("3차A: Ctrl+E 다시 누르면 실시간 미리보기", await waitFor(`!document.querySelector(".page.raw") && document.querySelector(".cm-editor.cm-lp-on") && !document.querySelector(".navbar .mode-chip")`));

    // 17) 옛 넓게 보기(workspace wide): 머리말 full 이 없으면 읽기만 하고 노트 파일은 안 고친다
    await ev(`(() => { ${S3}.ws.wide["상위 페이지/하위 하나.md"] = true; return true; })()`);
    await ev(`document.querySelector('.page-row[data-path="상위 페이지/하위 하나.md"]').click()`);
    check("3차A: 옛 넓게 보기 값으로 전체 폭, 노트 파일은 그대로", await waitFor(`${S3}.view && ${S3}.view.path === "상위 페이지/하위 하나.md" && document.querySelector(".page.wide")`) && !/full:/.test(await fileText3("상위 페이지/하위 하나.md")));
    await openMore(); await waitFor(`document.querySelector(".menu")`); await menuClick("전체 폭");
    check("3차A: ⋯ 에서 전체 폭을 끄면 옛 값 지우고 좁아짐", await waitFor(`!document.querySelector(".page.wide")`) && !(await ev(`!!${S3}.ws.wide["상위 페이지/하위 하나.md"]`)));
    await click(".navbar .crumb .crumb-page");
    await waitFor(`${S3}.view && ${S3}.view.path === "상위 페이지.md"`);

    // 2) 폴더 DB(묶음 C '<폴더>/_db.json'): 나무에서 설정 파일은 숨기고 폴더는 DB 아이콘, 누르면 C 의 openFolderDb 로 연다
    await ev(`(async () => { const v = ${S3}.vault; if (!(await v.exists("DB시험"))) await v.mkdir("DB시험"); await v.writeText("DB시험/_db.json", "{}\\n"); await v.writeText("DB시험/행 하나.md", "---\\nstatus: 할 일\\n---\\n행 본문\\n"); await window.__odyssey.refreshFiles(); return true; })()`);
    check("3차A: 폴더 DB — 나무에 _db.json 없음·폴더는 DB 아이콘", await waitFor(`document.querySelector('.page-row.is-db[data-path="DB시험"] .page-ico svg.icon')?.dataset.icon === "base" &&![...document.querySelectorAll(".page-tree .tree-item")].some((r) => (r.dataset.path || "").endsWith("_db.json"))`));
    await click('.page-row.is-db[data-path="DB시험"]');
    check("3차A: DB 폴더를 누르면 폴더 DB 페이지(C openFolderDb)", await waitFor(`(() => { const t = ${S3}.ws.tabs[${S3}.ws.active]; return t && t.path === "::db:DB시험"; })()`));
    await key("p", { ctrl: true });
    await ev(`(() => { const i = document.querySelector(".finder-input"); i.value = "_db"; i.dispatchEvent(new Event("input", { bubbles: true })); })()`);
    await sleep(300);
    check("3차A: Ctrl+P 찾기에 _db.json 없음", await waitFor(`document.querySelector(".dialog.finder") && ![...document.querySelectorAll(".finder-item")].some((x) => /_db\\.json/.test(x.textContent))`));
    await ev(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
    await waitFor(`!document.querySelector(".overlay")`);
    await ev(`document.querySelector('.page-row[data-path="상위 페이지.md"]').click()`);
    await waitFor(`${S3}.view && ${S3}.view.path === "상위 페이지.md"`);

    // 21) Ctrl+P 찾기(최근 + 본문 미리보기)
    await ev(`document.activeElement && document.activeElement.blur()`);
    await key("p", { ctrl: true });
    check("3차A: Ctrl+P 찾기 — 최근 목록과 미리보기", await waitFor(`document.querySelector(".dialog.finder .finder-group")?.textContent === "최근" && document.querySelector(".dialog.finder .finder-preview .finder-pv-title")`));
    await ev(`(() => { const i = document.querySelector(".finder-input"); i.value = "안건"; i.dispatchEvent(new Event("input", { bubbles: true })); })()`);
    check("3차A: 본문 찾기와 고른 페이지 본문 미리보기", await waitFor(`[...document.querySelectorAll(".finder-group")].some((g) => g.textContent === "본문") && document.querySelector(".finder-pv-body")?.textContent.includes("참석")`));
    await shot("p3a-finder.png");
    await ev(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
    await waitFor(`!document.querySelector(".overlay")`);
    await key("p", { ctrl: true, shift: true });
    check("3차A: Ctrl+Shift+P 명령 창", await waitFor(`document.querySelector(".dialog.palette:not(.finder) .palette-item")`));
    await ev(`document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
    await waitFor(`!document.querySelector(".overlay")`);

    // 21) 홈 — 최근 카드·즐겨찾기·오늘 페이지
    await click('.ribbon .ib[data-act="home"]');
    check("3차A: 홈 — 최근 페이지 카드·오늘 페이지 단추", await waitFor(`document.querySelector(".home-view .home-card") && document.querySelector(".home-view .home-today") && [...document.querySelectorAll(".home-card-title")].some((x) => x.textContent === "상위 페이지")`));
    await shot("p3a-home.png");
    await click(".home-view .home-today");
    check("3차A: 오늘 페이지(YYYY-MM-DD)", await waitFor(`${S3}.view && /^(.*\\/)?\\d{4}-\\d{2}-\\d{2}\\.md$/.test(${S3}.view.path)`));
    await waitFor(`${S3}.vault.readText(".odyssey/workspace.json").then((x) => { const w = JSON.parse(x); return w.tabs[w.active].path === ${S3}.view.path; })`, 4000); // 배치가 적힌 뒤에 새로 고친다(전에는 저장보다 빠를 때만 홈이 떠 시험이 흔들렸다)
    await page("Page.reload");
    const back3 = await waitFor(`document.querySelector(".shell") || document.querySelector(".start")`, 10000);
    if (back3 && (await count(".shell"))) check("3차A: 다시 열면 지난번 보던 탭(R0714), 홈 탭은 맨 앞에", await waitFor(`${S3}.view && /\\d{4}-\\d{2}-\\d{2}\\.md$/.test(${S3}.view.path) && ${S3}.ws.tabs[0].path === "::home"`));
    else console.log("참고: 새로 고침 뒤 브라우저 안 볼트가 자동으로 다시 열리지 않아 '다시 열면 홈' 은 건너뜀");
  }

  // ── 3차 C — 폴더 DB: 새 DB·보기 탭·거르기 도구·속성 종류·옆 창·관계·수식·1만 행 첫 그림
  {
    const SC = "window.__odyssey.S", DC = "window.__odysseyDb";
    if (!(await count(".shell"))) { // 앞 절이 새로 고침으로 시작 화면에 남았으면 새 볼트를 다시 연다
      await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
      await waitFor(`document.querySelector(".dialog .btn.primary")`);
      await click(".dialog .btn.primary");
      await waitFor(`document.querySelector(".shell")`, 10000);
    }
    await waitFor(`window.__odysseyDb`);
    const fileTextC = (p) => ev(`${SC}.vault.readText(${JSON.stringify(p)}).catch(() => null)`);
    const putNotes = (list) => ev(`(async () => { for (const [p, t] of ${JSON.stringify(list)}) { await ${SC}.vault.writeText(p, t); ${SC}.index.addFile({ path: p, kind: "file", mtime: Date.now(), size: t.length }); ${SC}.index.setNote(p, t); } ${DC}.refreshDbViews(); return true; })()`);
    const btnText = (root, text) => ev(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(root + " button")})].find((x) => x.textContent === ${JSON.stringify(text)}); if (!b) return false; b.click(); return true; })()`);
    const setField = (sel, value, evt = "change") => ev(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return false; el.value = ${JSON.stringify(value)}; el.dispatchEvent(new Event(${JSON.stringify(evt)}, { bubbles: true })); return true; })()`);
    const summary = () => ev(`document.querySelector(".odb-page .odb-page-view .odb-summary")?.textContent || ""`);
    await ev(`document.activeElement && document.activeElement.blur()`);

    // 13) 명령 창 '새 DB' → 이름 → 폴더 + _db.json, 전체 페이지 탭
    await key("p", { ctrl: true, shift: true });
    await waitFor(`document.querySelector(".dialog.palette:not(.finder) input")`, 3000);
    await setField(".dialog.palette:not(.finder) input", "새 DB", "input");
    await sleep(200);
    await ev(`(() => { const i = [...document.querySelectorAll(".palette-item")].find((x) => x.textContent.includes("새 DB(폴더")); i && i.dispatchEvent(new MouseEvent("mousedown", { bubbles: true })); i && i.click(); return !!i; })()`);
    check("3차C: 새 DB 이름 묻기", await waitFor(`document.querySelector(".dialog:not([data-state=leaving]) input.input")`, 3000));
    await setField(".dialog:not([data-state=leaving]) input.input", "과제", "input");
    await click(".dialog .btn.primary");
    check("3차C: 폴더 DB 전체 페이지 탭이 열린다", await waitFor(`document.querySelector(".odb-page .odb-page-title")?.textContent === "과제" && document.querySelector(".tab[aria-selected=true] .label")?.textContent === "과제"`, 5000));
    const cfg0 = await fileTextC("과제/_db.json");
    check("3차C: 설정 파일 과제/_db.json(JSON, 보기 표·보드, 속성 상태·날짜·태그)", !!cfg0 && (() => { const c = JSON.parse(cfg0); return c.version === 1 && c.views.map((v) => v.type).join() === "table,board" && c.properties.map((p) => p.type).join() === "status,date,multi"; })(), cfg0 && cfg0.slice(0, 200));
    await ev(`${DC}.newFolderDb("", "사람")`);
    await waitFor(`document.querySelector(".odb-page .odb-page-title")?.textContent === "사람"`, 5000);
    await putNotes([["사람/철수.md", "---\n역할: 개발\n---\n"], ["사람/영희.md", "---\n역할: 디자인\n---\n"]]);
    await ev(`${DC}.openFolderDb("과제")`);
    await waitFor(`document.querySelector(".odb-page .odb-page-title")?.textContent === "과제"`, 5000);
    await putNotes([
      ["과제/로고 만들기.md", "---\n상태: 진행 중\n날짜: 2026-10-24/2026-10-27\n태그: [디자인, 급함]\n점수: 3\n---\n로고 초안을 그린다.\n"],
      ["과제/첫 화면.md", "---\n상태: 시작 전\n날짜: 2026-10-28\n태그: [개발]\n점수: 5\n---\n"],
      ["과제/회의 정리.md", "---\n상태: 완료\n날짜: 2026-10-22\n태그: [기록]\n점수: 1\n---\n"],
    ]);
    check("3차C: 표에 세 행, 상태·태그는 색 꼬리표", await waitFor(`document.querySelectorAll(".odb-page .odb-table tbody tr").length === 3 && document.querySelectorAll(".odb-page .odb-tag").length >= 6`, 5000));
    const tagColors = await ev(`[...new Set([...document.querySelectorAll(".odb-page .odb-tag")].map((t) => t.className.split(" ").find((c) => c.startsWith("odb-c-"))))]`);
    check("3차C: 꼬리표 색 이름(노션 10색 중)", tagColors.length >= 2, JSON.stringify(tagColors));
    check("3차C: 날짜 범위는 시작 → 끝", await ev(`document.querySelector(".odb-page .odb-table").textContent.includes("2026-10-24 → 2026-10-27")`));

    // 14) 속성 더하기(+): 숫자·관계·수식
    const addProp = async (name, type) => {
      await click(".odb-page .odb-th-add");
      await waitFor(`document.querySelector(".odb-page .odb-pop input[aria-label='새 속성 이름']")`, 2000);
      await setField(".odb-page .odb-pop input[aria-label='새 속성 이름']", name, "input");
      await setField(".odb-page .odb-pop select[aria-label='새 속성 종류']", type);
      await btnText(".odb-page .odb-pop", "더하기");
      return waitFor(`[...document.querySelectorAll(".odb-page .odb-table th")].some((t) => t.textContent.startsWith(${JSON.stringify(name)}))`, 3000);
    };
    check("3차C: 숫자 속성 '점수' 더하기", await addProp("점수", "number"));
    check("3차C: 관계 속성 '담당' 더하기", await addProp("담당", "relation"));
    const openPropMenu = (name) => ev(`(() => { const b = [...document.querySelectorAll(".odb-page th .odb-th-name")].find((x) => x.textContent === ${JSON.stringify(name)}); if (!b) return false; b.click(); return true; })()`);
    await openPropMenu("담당");
    await waitFor(`document.querySelector(".odb-page .odb-prop-menu select[aria-label='관계 대상 폴더(DB)']")`, 2000);
    await setField(".odb-page .odb-prop-menu select[aria-label='관계 대상 폴더(DB)']", "사람");
    await btnText(".odb-page .odb-prop-menu", "저장");
    check("3차C: 관계 대상 = 사람 DB(설정 파일)", await waitFor(`${SC}.vault.readText("과제/_db.json").then((t) => JSON.parse(t).properties.some((p) => p.name === "담당" && p.type === "relation" && p.folder === "사람"))`, 3000));
    check("3차C: 수식 속성 '점수×2' 더하기", await addProp("점수×2", "formula"));
    await openPropMenu("점수×2");
    await waitFor(`document.querySelector(".odb-page .odb-prop-menu textarea.odb-formula")`, 2000);
    await setField(".odb-page .odb-prop-menu textarea.odb-formula", 'if(prop("상태") == "완료", "끝", concat(prop("점수") * 2, "점"))', "input");
    check("3차C: 수식 칸 즉시 확인(✓)", (await ev(`document.querySelector(".odb-page .odb-formula-msg").textContent`)).startsWith("✓"));
    await shot("p3c-formula-edit.png");
    await btnText(".odb-page .odb-prop-menu", "저장");
    check("3차C: 수식 값이 칸에 보인다(6점·10점·끝)", await waitFor(`(() => { const t = document.querySelector(".odb-page .odb-table").textContent; return t.includes("6점") && t.includes("10점") && t.includes("끝"); })()`, 3000));
    await shot("p3c-formula.png");

    // 14) 관계 고르기 → 머리말에 [[링크]] 목록
    await ev(`(() => { const row = [...document.querySelectorAll(".odb-page .odb-table tbody tr")].find((r) => r.textContent.includes("로고 만들기")); const b = [...row.querySelectorAll("button")].find((x) => x.textContent === "+ 연결"); b.click(); return true; })()`);
    await waitFor(`document.querySelector(".odb-page .odb-t-relation .odb-pop")`, 2000);
    await ev(`[...document.querySelectorAll(".odb-page .odb-t-relation .odb-pop .odb-pop-item")].find((b) => b.textContent.includes("영희")).click()`);
    await shot("p3c-relation-pick.png");
    await btnText(".odb-page .odb-t-relation .odb-pop", "적용");
    check("3차C: 관계 값은 머리말 [[링크]] 목록(Obsidian 이 읽는 YAML)", await waitFor(`${SC}.vault.readText("과제/로고 만들기.md").then((t) => /담당: \\["\\[\\[영희\\]\\]"\\]|담당:\\n\\s+- "\\[\\[영희\\]\\]"/.test(t))`, 3000), await fileTextC("과제/로고 만들기.md"));
    check("3차C: 관계 칩(영희)", await waitFor(`[...document.querySelectorAll(".odb-page .odb-link")].some((b) => b.textContent === "영희")`, 3000));
    await shot("p3c-relation.png");

    // 16) 거르기 도구: 상태 = 완료 → 1행, 끄면 3행
    await btnText(".odb-page .odb-tools", "거르기");
    await btnText(".odb-page .odb-tools-pop", "+ 조건 더하기");
    await setField(".odb-page .odb-tools-pop select[aria-label='조건 1 속성']", "상태");
    await setField(".odb-page .odb-tools-pop select[aria-label='조건 1 방식']", "=");
    await setField(".odb-page .odb-tools-pop select[aria-label='조건 1 값']", "완료");
    check("3차C: 거르기 창은 열린 채 표가 1행으로", await waitFor(`document.querySelector(".odb-page .odb-tools-pop") && document.querySelectorAll(".odb-page .odb-table tbody tr").length === 1`, 3000), await summary());
    await shot("p3c-filter.png");
    await btnText(".odb-page .odb-tools-pop", "✕");
    await btnText(".odb-page .odb-tools-pop", "닫기");
    check("3차C: 조건을 지우면 다시 3행", await waitFor(`document.querySelectorAll(".odb-page .odb-table tbody tr").length === 3`, 3000));
    await setField(".odb-page .odb-find", "로고", "input");
    check("3차C: 찾기 칸", await waitFor(`document.querySelectorAll(".odb-page .odb-table tbody tr").length === 1`, 3000));
    await setField(".odb-page .odb-find", "", "input");
    await waitFor(`document.querySelectorAll(".odb-page .odb-table tbody tr").length === 3`, 3000);
    await shot("p3c-props.png");

    // 16) 보기 탭: 보드 → + 보기(달력·갤러리)
    await ev(`[...document.querySelectorAll(".odb-page .odb-tab")].find((t) => t.textContent === "보드").click()`);
    check("3차C: 보드 탭 — 상태 옵션 순서 열(시작 전·진행 중·완료)", await waitFor(`(() => { const h = [...document.querySelectorAll(".odb-page .odb-board .odb-column h3")].map((x) => x.textContent); return h.length === 3 && h[0].startsWith("시작 전") && h[2].startsWith("완료"); })()`, 3000));
    await btnText(".odb-page .odb-tabs", "+ 보기");
    await btnText(".odb-page .odb-pop", "달력");
    check("3차C: 달력 보기 탭이 더해진다(날짜 범위는 시작 날)", await waitFor(`document.querySelector(".odb-page .odb-month") && document.querySelectorAll(".odb-page .odb-tab[role=tab]").length === 3`, 3000));
    await ev(`(() => { const t = [...document.querySelectorAll(".odb-page .odb-tab")].find((x) => x.textContent === "달력"); t.dispatchEvent(new MouseEvent("dblclick", { bubbles: true })); return true; })()`);
    await setField(".odb-page .odb-pop input[aria-label='보기 이름']", "일정", "input");
    await btnText(".odb-page .odb-pop", "바꾸기");
    check("3차C: 탭 이름 바꾸기(일정)", await waitFor(`[...document.querySelectorAll(".odb-page .odb-tab")].some((t) => t.textContent === "일정")`, 3000) && await waitFor(`${SC}.vault.readText("과제/_db.json").then((t) => JSON.parse(t).views.some((v) => v.name === "일정" && v.type === "calendar"))`, 3000));
    await shot("p3c-tabs.png");
    await ev(`[...document.querySelectorAll(".odb-page .odb-tab")].find((t) => t.textContent === "표").click()`);
    await waitFor(`document.querySelector(".odb-page .odb-table")`, 3000);

    // 15) 행 누르기 → 옆 창(위 속성, 아래 본문 편집기) → 가운데 창
    await ev(`[...document.querySelectorAll(".odb-page .odb-table tbody button")].find((b) => b.textContent === "로고 만들기").click()`);
    check("3차C: 옆 창 — 속성 표 + 본문 편집기", await waitFor(`document.querySelector(".odb-page aside.odb-peek-side:not([hidden]) .odb-record") && document.querySelector(".odb-page .odb-peek-body .cm-editor")`, 4000));
    const peekBox = await ev(`(() => { const a = document.querySelector(".odb-page aside.odb-peek"), v = document.querySelector(".odb-page .odb-page-view"); const r = a.getBoundingClientRect(), q = v.getBoundingClientRect(); return [Math.round(q.right), Math.round(r.left), Math.round(r.width)]; })()`);
    check("3차C: 옆 창은 보기 오른쪽", peekBox[1] >= peekBox[0] && peekBox[2] > 300, JSON.stringify(peekBox));
    await shot("p3c-peek-side.png");
    await btnText(".odb-page .odb-peek-bar", "가운데");
    check("3차C: 가운데 창", await waitFor(`document.querySelector(".odb-page aside.odb-peek-center:not([hidden]) .odb-peek-body .cm-editor")`, 3000));
    await shot("p3c-peek-center.png");
    await btnText(".odb-page .odb-peek-bar", "옆 창");
    await btnText(".odb-page .odb-peek-bar", "닫기");

    // 19) 새로 ▾ 틀 고르기
    await btnText(".odb-page .odb-tools", "▾");
    check("3차C: '새로 ▾' 에 틀 목록(빈 노트 + 기본 틀)", await waitFor(`document.querySelectorAll(".odb-page .odb-tools-pop .odb-pop-item").length >= 4`, 3000));
    await shot("p3c-new-template.png");
    await ev(`[...document.querySelectorAll(".odb-page .odb-tools-pop .odb-pop-item")].find((b) => b.textContent.startsWith("할 일") || b.textContent.includes("할 일")).click()`);
    check("3차C: 틀로 새 행 → 옆 창", await waitFor(`document.querySelector(".odb-page aside.odb-peek-side:not([hidden])") && document.querySelectorAll(".odb-page .odb-table tbody tr").length === 4`, 5000));
    check("3차C: 새 행 파일(만든 때 + 틀 본문)", await waitFor(`${SC}.vault.readText("과제/제목 없음.md").then((t) => /created:/.test(t) && t.split("\\n").length > 4)`, 4000), await fileTextC("과제/제목 없음.md"));
    await btnText(".odb-page .odb-peek-bar", "닫기");

    // 1만 행 첫 그림(설정 있음, 속성 4개 중 수식 1개)
    const big = await ev(`(async () => {
      const S = ${SC};
      await S.vault.mkdir("대량");
      const cfg = { version: 1, title: "대량", properties: [{ name: "상태", type: "status" }, { name: "점수", type: "number" }, { name: "날짜", type: "date" }, { name: "두배", type: "formula", formula: 'prop("점수") * 2' }],
        views: [{ id: "t", name: "표", type: "table", columns: ["@name", "상태", "점수", "날짜", "두배"] }] };
      await S.vault.writeText("대량/_db.json", JSON.stringify(cfg));
      S.index.addFile({ path: "대량/_db.json", kind: "file", mtime: Date.now(), size: 10 });
      const st = ["시작 전", "진행 중", "완료"];
      const t0 = performance.now();
      for (let i = 0; i < 10000; i++) {
        const p = "대량/노트 " + String(i).padStart(5, "0") + ".md";
        const t = "---\\n상태: " + st[i % 3] + "\\n점수: " + (i % 97) + "\\n날짜: 2026-10-" + String(1 + i % 28).padStart(2, "0") + "\\n---\\n본문 " + i + "\\n";
        S.index.files.set(p, { path: p, kind: "file", mtime: Date.now(), size: t.length });
        S.index.setNote(p, t);
      }
      S.index._refreshResolver && S.index._refreshResolver();
      const inject = performance.now() - t0;
      const t1 = performance.now();
      await window.__odysseyDb.openFolderDb("대량");
      await new Promise((r) => { const f = () => (document.querySelectorAll(".odb-page .odb-table tbody tr").length >= 100 ? r() : requestAnimationFrame(f)); f(); });
      const first = performance.now() - t1;
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const painted = performance.now() - t1;
      const t2 = performance.now();
      window.__odysseyDb.refreshDbViews();
      const refresh = performance.now() - t2;
      return { inject: Math.round(inject), first: Math.round(first), painted: Math.round(painted), refresh: Math.round(refresh), rows: document.querySelectorAll(".odb-page .odb-table tbody tr").length, summary: document.querySelector(".odb-page .odb-summary").textContent };
    })()`);
    console.log("3차C 1만 행 측정: " + JSON.stringify(big));
    check("3차C: 1만 노트 폴더 DB 첫 그림(100행씩) — " + big.first + "ms", big.rows === 100 && /10000개/.test(big.summary), JSON.stringify(big));
    await shot("p3c-10k.png");
    await ev(`(() => { for (const p of [...${SC}.index.notes.keys()]) if (p.startsWith("대량/")) { ${SC}.index.notes.delete(p); ${SC}.index.files.delete(p); } return true; })()`);
    await ev(`${DC}.openFolderDb("과제")`);
    await waitFor(`document.querySelector(".odb-page .odb-page-title")?.textContent === "과제"`, 5000);
    await shot("p3c-folder-db.png");
  }

  // ── DB 행 우클릭 메뉴·끌어 옮기기·Alt+↑/↓(사용자 2026-10-24 "DB 표에도 행 우클릭 메뉴랑 끌어 옮기기") — 폴더 DB '행순서' + 인라인 ```odb
  {
    const SR = "window.__odyssey.S", DR = "window.__odysseyDb", F = "행순서";
    const fileR = (p) => ev(`${SR}.vault.readText(${JSON.stringify(p)}).catch(() => null)`);
    const existsR = (p) => ev(`${SR}.vault.exists(${JSON.stringify(p)})`);
    const putR = (list) => ev(`(async () => { for (const [p, t] of ${JSON.stringify(list)}) { await ${SR}.vault.writeText(p, t); ${SR}.index.addFile({ path: p, kind: "file", mtime: Date.now(), size: t.length }); ${SR}.index.setNote(p, t); } ${DR}.refreshDbViews(); return true; })()`);
    const scope = (root) => ({
      names: () => ev(`[...document.querySelectorAll(${JSON.stringify(root + " .odb-table tbody tr[data-path]")})].map((r) => r.dataset.path.split("/").pop().replace(/[.]md$/, "")).join(",")`),
      row: (n) => `${root} .odb-table tbody tr[data-path="${F}/${n}.md"]`,
    });
    const P = scope(".odb-page");
    const waitNames = (sc, want, ms = 5000) => waitFor(`[...document.querySelectorAll(${JSON.stringify(sc.row("").replace(/\[data-path=.*$/, "[data-path]"))})].map((r) => r.dataset.path.split("/").pop().replace(/[.]md$/, "")).join(",") === ${JSON.stringify(want)}`, ms);
    const cfgView = async (id) => { const t = await fileR(`${F}/_db.json`); try { const c = JSON.parse(t); return c.views.find((v) => v.id === (id || c.active)) || null; } catch { return null; } };
    const waitP = (expr, ms = 3000) => waitFor(expr, ms); // 별칭 — waitFor 가 약속(Promise)도 기다린다
    const rightClick = (sel) => ev(`(() => { const tr = document.querySelector(${JSON.stringify(sel)}); if (!tr) return false; const td = tr.children[2] || tr; const r = td.getBoundingClientRect(); td.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + 20, clientY: r.top + r.height / 2, button: 2 })); return true; })()`);
    const menuLabels = () => ev(`[...document.querySelectorAll(".menu button .grow, .menu .menu-head")].map((x) => x.textContent)`);
    const menuClick = (label) => ev(`(() => { const b = [...document.querySelectorAll(".menu button")].find((x) => x.querySelector(".grow")?.textContent === ${JSON.stringify(label)}); if (!b) return false; b.click(); return true; })()`);
    const dragRow = (sc, from, to, after) => ev(`(() => {
      const g = document.querySelector(${JSON.stringify(sc.row(from) + " .odb-row-grip")}), tr = document.querySelector(${JSON.stringify(sc.row(to))});
      if (!g || !tr) return false;
      const dt = new DataTransfer();
      g.dispatchEvent(new DragEvent("dragstart", { bubbles: true, cancelable: true, dataTransfer: dt }));
      const r = tr.getBoundingClientRect(), o = { bubbles: true, cancelable: true, dataTransfer: dt, clientX: r.left + 60, clientY: ${after ? "r.bottom - 2" : "r.top + 2"} };
      tr.dispatchEvent(new DragEvent("dragover", o));
      const mark = tr.classList.contains(${after ? '"odb-drop-after"' : '"odb-drop-before"'});
      tr.dispatchEvent(new DragEvent("drop", o));
      g.dispatchEvent(new DragEvent("dragend", { bubbles: true, dataTransfer: dt }));
      return mark;
    })()`);
    const altKey = (sel, k) => ev(`(() => { const g = document.activeElement?.closest?.("tr[data-path]") ? document.activeElement : document.querySelector(${JSON.stringify(sel)}); if (!g) return false; g.focus(); g.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(k)}, altKey: true, bubbles: true, cancelable: true })); return true; })()`);

    await ev(`${DR}.newFolderDb("", ${JSON.stringify(F)})`);
    await waitFor(`document.querySelector(".odb-page .odb-page-title")?.textContent === ${JSON.stringify(F)}`, 5000);
    await putR([[`${F}/가.md`, "---\n상태: 시작 전\n---\n"], [`${F}/나.md`, "---\n상태: 진행 중\n---\n본문 나\n"], [`${F}/다.md`, "---\n상태: 시작 전\n---\n"]]);
    check("DB행: 표 왼쪽에 ⋮⋮ 손잡이·고르기 칸", await waitNames(P, "가,나,다") && (await count(".odb-page .odb-table tbody .odb-row-grip")) === 3 && (await count(".odb-page .odb-table thead .odb-row-all")) === 1, await P.names());

    // 우클릭 메뉴
    await rightClick(P.row("가"));
    await waitFor(`document.querySelector(".menu")`, 2000);
    const labels = await menuLabels();
    check("DB행: 우클릭 메뉴(열기·옆 창·새 탭·위/아래 새 행·복제·상태 바꾸기·휴지통)", ["열기", "옆 창에서 열기", "새 탭에서 열기", "위에 새 행", "아래에 새 행", "복제", "휴지통으로", "진행 중"].every((x) => labels.includes(x)), JSON.stringify(labels));
    await shot("dbrow-menu.png");
    await menuClick("아래에 새 행");
    check("DB행: 메뉴 '아래에 새 행' = 새 노트가 그 행 아래", await waitNames(P, "가,제목 없음,나,다") && (await existsR(`${F}/제목 없음.md`)), await P.names());
    check("DB행: 직접 순서는 _db.json 보기의 order", await waitP(`${SR}.vault.readText("${F}/_db.json").then((t) => { const c = JSON.parse(t); return c.version === 1 && (c.views.find((v) => v.id === c.active).order || []).join() === "가,제목 없음,나,다"; })`, 3000), JSON.stringify(await cfgView()));
    await rightClick(P.row("나"));
    await waitFor(`document.querySelector(".menu")`, 2000);
    await menuClick("복제");
    check("DB행: 메뉴 '복제' = 노트 파일 복사(이름 뒤 복사본), 바로 아래", await waitNames(P, "가,제목 없음,나,나 복사본,다") && (await fileR(`${F}/나 복사본.md`)) === "---\n상태: 진행 중\n---\n본문 나\n", await P.names());
    // 체크로 둘 고르고 → 메뉴 '휴지통으로 (2개)' → 확인 창(Enter 기본값 없음)
    await ev(`(() => { for (const n of ["제목 없음", "나 복사본"]) document.querySelector('.odb-page .odb-table tbody tr[data-path="${F}/' + n + '.md"] .odb-row-one').click(); return true; })()`);
    check("DB행: 고른 행은 강조", (await count(".odb-page .odb-table tbody tr.odb-row-selected")) === 2);
    await rightClick(P.row("나 복사본"));
    await waitFor(`document.querySelector(".menu")`, 2000);
    const multi = await menuLabels();
    check("DB행: 여러 행을 고르면 메뉴가 함께(2개 고름·휴지통으로 (2개))", multi.includes("2개 고름") && multi.includes("휴지통으로 (2개)") && multi.includes("옆 창에서 열기 (2개)"), JSON.stringify(multi));
    await menuClick("휴지통으로 (2개)");
    check("DB행: 삭제는 확인 창", await waitFor(`document.querySelector(".dialog .btn.danger")`, 3000));
    await shot("dbrow-delete-confirm.png");
    await key("Enter");
    await sleep(300);
    check("DB행: 확인 창에서 Enter 는 지우지 않는다", (await count(".dialog .btn.danger")) === 1 && (await existsR(`${F}/나 복사본.md`)));
    await click(".dialog .btn.danger");
    check("DB행: 휴지통(.trash)으로 옮긴다", await waitP(`${SR}.vault.exists("${F}/나 복사본.md").then(async (a) => !a && !(await ${SR}.vault.exists("${F}/제목 없음.md")) && await ${SR}.vault.exists(".trash/나 복사본.md"))`, 5000));
    await waitFor(`document.querySelector(".odb-page .odb-table")`, 5000);
    check("DB행: 지운 뒤 표 가·나·다", await waitNames(P, "가,나,다"), await P.names());
    // Delete 키(사용자 2026-10-24 'delete로 지우기'): 체크한 행 → 행 메뉴와 같은 확인 창(Enter 기본값 없음) → 휴지통
    await putR([[`${F}/라.md`, "---\n상태: 시작 전\n---\n"]]);
    await waitNames(P, "가,나,다,라");
    await ev(`(() => { const b = document.querySelector(${JSON.stringify(P.row("라") + " .odb-row-one")}); b.click(); b.focus(); b.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true })); return true; })()`);
    check("DB행 Delete: 체크한 행에서 Delete = 확인 창", await waitFor(`document.querySelector(".dialog .btn.danger") && document.querySelector(".dialog-body").textContent.includes("라")`, 3000));
    await key("Enter");
    await sleep(300);
    check("DB행 Delete: 확인 창에서 Enter 는 지우지 않는다", (await count(".dialog .btn.danger")) === 1 && (await existsR(`${F}/라.md`)));
    await click(".dialog .btn.danger");
    check("DB행 Delete: 휴지통(.trash)으로 옮긴다", await waitP(`${SR}.vault.exists("${F}/라.md").then(async (a) => !a && await ${SR}.vault.exists(".trash/라.md"))`, 5000));
    check("DB행 Delete: 지운 뒤 표 가·나·다", await waitNames(P, "가,나,다"), await P.names());

    // 끌어 옮기기
    const mark = await dragRow(P, "다", "가", false);
    check("DB행: 손잡이로 끌어 '가' 위에 놓기(놓을 자리 표시)", mark && await waitNames(P, "다,가,나"), await P.names());
    await shot("dbrow-drag.png");
    // Alt+↓ 두 번(옮긴 뒤에도 초점이 그 행에 남는다)
    await waitFor(`document.querySelector(${JSON.stringify(P.row("다") + " .odb-row-grip")})`, 3000);
    await ev(`document.querySelector(${JSON.stringify(P.row("다") + " .odb-row-grip")}).focus()`);
    await altKey(P.row("다") + " .odb-row-grip", "ArrowDown");
    const step1 = await waitNames(P, "가,다,나");
    await waitFor(`document.activeElement?.dataset?.row === "${F}/다.md"`, 2000);
    await altKey(P.row("다") + " .odb-row-grip", "ArrowDown");
    check("DB행: Alt+↓ 두 번 = 한 칸씩 아래로(초점 유지)", step1 && await waitNames(P, "가,나,다"), await P.names());
    await altKey(P.row("다") + " .odb-row-grip", "ArrowUp");
    check("DB행: Alt+↑ = 한 칸 위로", await waitNames(P, "가,다,나"), await P.names());
    // Shift+F10 = 메뉴
    await ev(`(() => { const g = document.querySelector(${JSON.stringify(P.row("가") + " .odb-row-grip")}); g.focus(); g.dispatchEvent(new KeyboardEvent("keydown", { key: "F10", shiftKey: true, bubbles: true, cancelable: true })); return true; })()`);
    check("DB행: Shift+F10 = 행 메뉴", await waitFor(`document.querySelector(".menu") && [...document.querySelectorAll(".menu .grow")].some((x) => x.textContent === "위에 새 행")`, 2000));
    await key("Escape");

    // 정렬이 걸려 있으면 '정렬을 풀고 직접 순서로' 안내
    await ev(`[...document.querySelectorAll(".odb-page th .odb-th-name")].find((b) => b.textContent === "노트").click()`);
    await waitFor(`document.querySelector(".odb-page .odb-prop-menu")`, 2000);
    await ev(`[...document.querySelectorAll(".odb-page .odb-prop-menu button")].find((b) => b.textContent.startsWith("↓ 내림차순")).click()`);
    await waitNames(P, "다,나,가");
    await dragRow(P, "가", "다", false);
    check("DB행: 정렬 중 끌면 '정렬 풀기' 확인 창", await waitFor(`document.querySelector(".dialog .btn.primary")?.textContent === "정렬 풀기"`, 3000));
    await shot("dbrow-unsort.png");
    await click(".dialog .btn.primary");
    check("DB행: 정렬을 풀고 직접 순서로(가,다,나)", await waitNames(P, "가,다,나") && await waitP(`${SR}.vault.readText("${F}/_db.json").then((t) => { const v = JSON.parse(t).views[0]; return v.sort.length === 0 && v.order.join() === "가,다,나"; })`, 3000), JSON.stringify(await cfgView()));

    // 다시 열어도 순서 유지
    const other = await ev(`[...${SR}.index.files.keys()].find((p) => p.endsWith(".md") && !p.startsWith(".") && !p.startsWith("${F}/"))`);
    await ev(`window.__odyssey.openFile(${JSON.stringify(other)}).then(() => true)`);
    await waitFor(`!document.querySelector(".odb-page")`, 3000);
    await ev(`${DR}.openFolderDb(${JSON.stringify(F)})`);
    check("DB행: 다시 열어도 순서 유지", await waitFor(`document.querySelector(".odb-page .odb-page-title")?.textContent === ${JSON.stringify(F)}`, 5000) && await waitNames(P, "가,다,나"), JSON.stringify({ n: await P.names(), pages: await count(".odb-page"), v: await cfgView() }));

    // 보드: 카드 위에 놓으면 그 자리(같은 order), 다른 열이면 상태도 바뀜
    await ev(`[...document.querySelectorAll(".odb-page .odb-tab")].find((t) => t.textContent === "보드").click()`);
    await waitFor(`document.querySelector(".odb-page .odb-board .odb-card")`, 3000);
    const cardDrop = await ev(`(() => {
      const card = (n) => [...document.querySelectorAll(".odb-page .odb-board .odb-card")].find((c) => c.querySelector("button")?.textContent === n);
      const src = card("나"), dst = card("가"); if (!src || !dst) return false;
      const dt = new DataTransfer();
      src.dispatchEvent(new DragEvent("dragstart", { bubbles: true, cancelable: true, dataTransfer: dt }));
      const r = dst.getBoundingClientRect(), o = { bubbles: true, cancelable: true, dataTransfer: dt, clientX: r.left + 20, clientY: r.top + 2 };
      dst.dispatchEvent(new DragEvent("dragover", o)); dst.dispatchEvent(new DragEvent("drop", o));
      src.dispatchEvent(new DragEvent("dragend", { bubbles: true, dataTransfer: dt }));
      return true;
    })()`);
    check("DB행: 보드 카드를 다른 열 카드 위에 놓기 = 상태 바뀜 + 순서 저장", cardDrop && await waitP(`${SR}.vault.readText("${F}/나.md").then((t) => /상태: ?"?시작 전/.test(t))`, 4000) && await waitP(`${SR}.vault.readText("${F}/_db.json").then((t) => { const c = JSON.parse(t); const v = c.views.find((x) => x.type === "board"); return (v.order || []).indexOf("나") === (v.order || []).indexOf("가") - 1; })`, 3000), JSON.stringify(await cfgView()));
    check("DB행: 보드 '시작 전' 열에 나·가 순서", await waitFor(`(() => { const col = [...document.querySelectorAll(".odb-page .odb-board .odb-column")].find((c) => c.querySelector("h3").textContent.startsWith("시작 전")); const t = [...col.querySelectorAll(".odb-card")].map((c) => c.querySelector("button").textContent); return t.indexOf("나") === t.indexOf("가") - 1; })()`, 3000));
    await ev(`[...document.querySelectorAll(".odb-page .odb-tab")].find((t) => t.textContent === "표").click()`);

    // 인라인 ```odb: 끌어 옮기면 펜스 안 order 로 저장
    const IN = "행순서 인라인.md";
    await putR([[IN, "인라인\n\n```odb\nsource: " + F + "\nview: table\ncolumns: ['@name', 상태]\n```\n"]]);
    await ev(`window.__odyssey.openFile(${JSON.stringify(IN)}).then(() => true)`);
    const I = scope(".odb-inline");
    check("DB행: 인라인 DB 표에도 손잡이", await waitFor(`document.querySelectorAll(".odb-inline .odb-table tbody .odb-row-grip").length === 3`, 5000), await I.names());
    const before = (await I.names()).split(",");
    await dragRow(I, before[2], before[0], false);
    const want = [before[2], before[0], before[1]].join(",");
    check("DB행: 인라인 끌어 옮기기 → 펜스 안 order", await waitNames(I, want) && await waitP(`(async () => { const ed = ${SR}.view && ${SR}.view.editor && ${SR}.view.editor.view; const t = ed ? ed.state.doc.toString() : await ${SR}.vault.readText(${JSON.stringify(IN)}); return t.includes("order: [" + ${JSON.stringify(want.split(",").join(", "))} + "]"); })()`, 4000), await I.names());
    await shot("dbrow-inline.png");
    await rightClick(I.row(before[1]));
    check("DB행: 인라인 표 우클릭 메뉴", await waitFor(`[...document.querySelectorAll(".menu .grow")].some((x) => x.textContent === "아래에 새 행")`, 2000));
    await key("Escape");
  }

  // ── 3차 B — 노션식 블록: + 단추·바꾸기 메뉴·색·여러 블록 고르기·서식 도구·토글 제목·콜아웃 아이콘·새 블록·AI 메뉴·끼움·속성 칸·XSS
  {
    const SB = "window.__odyssey.S";
    const EB = `${SB}.view.editor.view`;
    const KC = { ArrowDown: [40, "ArrowDown"], ArrowUp: [38, "ArrowUp"], Enter: [13, "Enter"], Escape: [27, "Escape"], "/": [191, "Slash"], d: [68, "KeyD"], h: [72, "KeyH"], 1: [49, "Digit1"], 8: [56, "Digit8"] };
    const pressB = async (k, mods = {}) => {
      const m = (mods.alt ? 1 : 0) | (mods.ctrl ? 2 : 0) | (mods.shift ? 8 : 0);
      const [vk, code] = KC[k];
      await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: m });
      await page("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: m });
      await sleep(120);
    };
    const mouseB = (type, x, y) => page("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" ? "none" : "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: type === "mouseMoved" ? 0 : 1 });
    const setB = (t, anchor, head) => ev(`(() => { const v = ${EB}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(t)} }, selection: { anchor: ${Math.min(Number(anchor), t.length)}, head: ${Math.min(Number(head ?? anchor), t.length)} } }); v.focus(); return true; })()`);
    const textB = () => ev(`${EB}.state.doc.toString()`);
    const lineB = (txt) => ev(`(() => { const l = [...document.querySelectorAll(".cm-content .cm-line")].find((x) => x.textContent.includes(${JSON.stringify(txt)})); if (!l) return null; const r = l.getBoundingClientRect(); return { x: r.left, y: r.top, w: r.width, h: r.height }; })()`);
    const closePop = () => ev(`document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); ${EB}.focus(); true`);
    await ev(`document.activeElement && document.activeElement.blur()`);
    await key("n", { ctrl: true });
    await waitFor(`${SB}.view && ${SB}.view.editor && document.querySelector(".cm-editor.cm-lp-on")`);
    await ev(`(() => { const t = document.querySelector(".doc-title"); if (t && !t.value) { t.focus(); t.value = "블록 시험"; t.blur(); } return true; })()`);
    await waitFor(`${SB}.view && ${SB}.view.path === "블록 시험.md" && ${SB}.view.editor`, 5000);

    // 5) + 단추 → 아래에 새 블록 + / 메뉴
    await ev(`(window.__ed0 = ${EB}, window.__p0 = ${SB}.view.path, true)`); // 흔들림 단서(R0464): 아래 줄을 못 찾고 멈추면 끝 catch 가 이 편집기와 지금 편집기를 비교해 찍음
    await setB("첫 문단\n\n둘째 문단", 0);
    const r1b = await lineB("첫 문단");
    await mouseB("mouseMoved", r1b.x + 30, r1b.y + r1b.h / 2);
    check("3차B: 줄에 올리면 + 와 ⋮⋮", await waitFor(`document.querySelector(".cm-block-plus.is-on") && document.querySelector(".cm-block-handle.is-on")`, 3000));
    await shot("p3b-plus.png");
    await click(".cm-block-plus");
    check("3차B: + 는 아래에 새 블록을 넣고 / 메뉴를 연다", await waitFor(`document.querySelector(".cm-tooltip.cm-slash-menu li")`, 3000) && (await textB()) === "첫 문단\n\n/\n\n둘째 문단");
    await closePop();

    // 6) Ctrl+/ 바꾸기 메뉴, Ctrl+Alt+숫자
    await setB("바꿀 문단", 0);
    await pressB("/", { ctrl: true });
    check("3차B: Ctrl+/ 바꾸기 메뉴(코드·토글 제목·페이지 포함)", await waitFor(`(() => { const t = [...document.querySelectorAll(".menu button")].map((b) => b.textContent); return ["코드", "토글 제목 1", "페이지(카드 링크)", "콜아웃"].every((x) => t.some((y) => y.includes(x))); })()`, 3000));
    await shot("p3b-turn-menu.png");
    await closePop();
    await pressB("1", { ctrl: true, alt: true });
    check("3차B: Ctrl+Alt+1 → 제목 1", (await textB()) === "# 바꿀 문단");
    await pressB("8", { ctrl: true, alt: true });
    check("3차B: Ctrl+Alt+8 → 코드 블록", (await textB()) === "```\n바꿀 문단\n```");

    // 7) 색: 팔레트·숨은 표시·Ctrl+Shift+H
    await setB("빨간 문단\n\n다음", 0);
    await ev(`(() => { const r = document.querySelector(".cm-line"); return true; })()`);
    const r7 = await lineB("빨간 문단");
    await mouseB("mouseMoved", r7.x + 30, r7.y + r7.h / 2);
    await waitFor(`document.querySelector(".cm-block-handle.is-on")`, 3000);
    const hc = await ev(`(() => { const r = document.querySelector(".cm-block-handle").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
    await mouseB("mouseMoved", hc.x, hc.y);
    await mouseB("mousePressed", hc.x, hc.y);
    await mouseB("mouseReleased", hc.x, hc.y);
    await waitFor(`document.querySelector(".menu button")`, 2000);
    await ev(`(() => { const b = [...document.querySelectorAll(".menu button")].find((x) => x.textContent.includes("색")); if (!b) return false; b.click(); return true; })()`);
    check("3차B: 색 팔레트(글자 10·배경 10)", await waitFor(`document.querySelectorAll(".nb-color-pop .nb-swatch-fg").length === 10 && document.querySelectorAll(".nb-color-pop .nb-swatch-bg").length === 10`, 3000));
    await shot("p3b-color-palette.png");
    await click('.nb-color-pop .nb-swatch-fg[data-color="red"]');
    check("3차B: 색은 줄 끝 {.red} 로 저장", (await textB()) === "빨간 문단 {.red}\n\n다음");
    await ev(`(() => { const v = ${EB}; v.dispatch({ selection: { anchor: v.state.doc.length } }); v.focus(); return true; })()`);
    await sleep(200);
    check("3차B: 커서 밖이면 표시는 숨고 색이 칠해진다", await ev(`(() => { const l = document.querySelector(".cm-line.nc-fg-red"); return !!l && !l.textContent.includes("{.red}") && getComputedStyle(l).color !== getComputedStyle(document.querySelector(".cm-content")).color; })()`));
    await pressB("h", { ctrl: true, shift: true });
    check("3차B: Ctrl+Shift+H 마지막 색 다시", (await textB()) === "빨간 문단 {.red}\n\n다음 {.red}");
    await shot("p3b-color.png");

    // 8) 여러 블록: Esc → Shift+↓ → 복제·옮기기·지우기
    await setB("# 가\n\n나 문단\n\n다 문단\n\n라 끝", 6);
    await pressB("Escape");
    check("3차B: Esc 로 지금 블록 고르기", await waitFor(`document.querySelectorAll(".cm-line.cm-block-selected").length === 1`, 2000));
    await pressB("ArrowDown", { shift: true });
    check("3차B: Shift+↓ 로 고르기 넓히기", (await count(".cm-line.cm-block-selected")) === 2);
    await shot("p3b-multi-select.png");
    await pressB("d", { ctrl: true });
    check("3차B: Ctrl+D 고른 블록 복제", (await textB()) === "# 가\n\n나 문단\n\n다 문단\n\n나 문단\n\n다 문단\n\n라 끝");
    await pressB("ArrowUp", { ctrl: true, shift: true });
    check("3차B: Ctrl+Shift+↑ 고른 블록 옮기기", (await textB()) === "# 가\n\n나 문단\n\n나 문단\n\n다 문단\n\n다 문단\n\n라 끝");
    await ev(`(() => { const e = new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true }); ${EB}.contentDOM.dispatchEvent(e); return true; })()`);
    await sleep(150);
    check("3차B: Delete 로 고른 블록 지우기", (await textB()) === "# 가\n\n나 문단\n\n다 문단\n\n라 끝");
    // 여백 끌기 네모
    const ra = await lineB("가"), rb = await lineB("다 문단");
    const contentLeft = await ev(`document.querySelector(".cm-content").getBoundingClientRect().left`);
    if (ra && rb && contentLeft > 40) {
      await mouseB("mousePressed", contentLeft - 20, ra.y + 2);
      await mouseB("mouseMoved", contentLeft + 60, ra.y + 30);
      await mouseB("mouseMoved", contentLeft + 120, rb.y + rb.h - 2);
      await mouseB("mouseReleased", contentLeft + 120, rb.y + rb.h - 2);
      check("3차B: 여백에서 끌면 네모 안 블록이 골라진다", (await count(".cm-line.cm-block-selected")) >= 2);
    } else check("3차B: 여백에서 끌면 네모 안 블록이 골라진다", false, "여백 없음 " + contentLeft);
    await pressB("Escape");
    check("3차B: 고른 블록에서 Esc → 풀고 읽기로", (await count(".cm-line.cm-block-selected")) === 0 && (await count(".cm-editor.cm-reading")) === 1);
    await ev(`${SB}.view.editor.setEditing(true)`);

    // 8-1) 수식 블록 눌러 고르고 Delete(사용자 2026-10-25)
    await setB("앞\n\n$$\nx^2\n$$\n\n뒤", 0);
    await sleep(300);
    await ev(`(() => { const w = document.querySelector(".cm-lp-math"); if (!w) return false; w.dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0 })); return true; })()`);
    check("수식 블록 누르면 고름", await waitFor(`!!document.querySelector(".cm-lp-math.is-picked")`, 2000));
    await ev(`(() => { document.body.focus(); document.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true })); return true; })()`);
    await sleep(150);
    check("고른 수식 블록 Delete 로 지움", !(await textB()).includes("x^2"), JSON.stringify(await textB()));
    // 글 아래 빈 곳 누르기 → 끝에 빈 줄·커서(수식 블록만 있는 노트에서도 이어 쓸 수 있게)
    await setB("$$\ny=1\n$$", 0);
    await sleep(300);
    const tailOk = await ev(`(() => { const v = ${EB}; const y = v.documentTop + v.lineBlockAt(v.state.doc.length).bottom + 30; const area = v.dom.closest(".doc-scroll") || v.scrollDOM; const r = area.getBoundingClientRect(); if (y > r.bottom) return "no-room"; area.dispatchEvent(new MouseEvent("click", { bubbles: true, button: 0, detail: 2, clientX: r.left + r.width / 2, clientY: y })); return true; })()`);
    await sleep(150);
    check("글 아래 빈 곳 누르면 끝에 새 줄", tailOk === true && (await textB()) === "$$\ny=1\n$$\n" && await ev(`${EB}.state.selection.main.head === ${EB}.state.doc.length`), String(tailOk) + " " + JSON.stringify(await textB()));
    // 계산 값 손잡이(사용자 2026-10-25 '인터랙티브하게'): 읽기 상태에서 끌면 원문 수가 바뀌고 결과가 다시 계산, 도구막대는 안 보임
    await setB("```calc\nσ=2\nX=3\nσ*X\n```", 0);
    await ev(`${SB}.view.editor.setEditing(false)`);
    await sleep(300);
    check("읽기 상태: 계산 도구막대 숨김", await ev(`(() => { const t = document.querySelector(".cm-lp-calc .nb-calc-tools"); return !!t && getComputedStyle(t).display === "none"; })()`));
    const knobOk = await ev(`(() => { const k = document.querySelector(".cm-lp-calc .nb-calc-knob"); if (!k) return "no-knob"; const r = k.getBoundingClientRect(), x = r.left + 2, y = r.top + 2; k.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, button: 0, clientX: x, clientY: y })); window.dispatchEvent(new PointerEvent("pointermove", { clientX: x + 13, clientY: y })); window.dispatchEvent(new PointerEvent("pointerup", { clientX: x + 13, clientY: y })); return true; })()`);
    await sleep(200);
    check("값 손잡이 끌면 σ=2 → σ=5, 결과 15", knobOk === true && (await textB()).startsWith("```calc\nσ=5\n") && await ev(`[...document.querySelectorAll(".cm-lp-calc .nb-calc-val")].some((e) => e.textContent === "15")`), String(knobOk) + " " + JSON.stringify(await textB()));
    await ev(`${SB}.view.editor.setEditing(true)`);

    // 8-2) Delete 키(사용자 2026-10-24 'delete로 지우기'): 고른 블록 Backspace·Delete → Ctrl+Z, 여백 끌기 뒤 초점이 밖이어도, 읽기 상태면 안 지움
    Object.assign(KC, { Delete: [46, "Delete"], Backspace: [8, "Backspace"], z: [90, "KeyZ"] });
    const DEL0 = "# 하나\n\n둘 문단\n\n셋 문단\n\n넷 끝";
    await setB(DEL0, 0);
    await sleep(600); // 편집 기록이 앞 바꿈과 묶이지 않게
    await pressB("Escape");
    await pressB("ArrowDown", { shift: true });
    await pressB("Backspace");
    const delA = await textB();
    check("Delete 키: 고른 블록 둘을 Backspace 로 지우기", delA === "셋 문단\n\n넷 끝", JSON.stringify(delA));
    await pressB("z", { ctrl: true });
    check("Delete 키: Ctrl+Z 로 지운 블록 되살리기", (await textB()) === DEL0, JSON.stringify(await textB()));
    const marquee = async (from, to) => {
      const a = await lineB(from), b = await lineB(to);
      const left = await ev(`document.querySelector(".cm-content").getBoundingClientRect().left`);
      if (!a || !b || left <= 40) return false;
      await mouseB("mousePressed", left - 20, a.y + 2);
      await mouseB("mouseMoved", left + 60, a.y + 20);
      await mouseB("mouseMoved", left + 120, b.y + b.h - 2);
      await mouseB("mouseReleased", left + 120, b.y + b.h - 2);
      return (await count(".cm-line.cm-block-selected")) >= 2;
    };
    await sleep(600);
    const mq = await marquee("둘 문단", "셋 문단");
    await ev(`document.activeElement && document.activeElement.blur && document.activeElement.blur(); true`);
    await key("Delete");
    await sleep(150);
    check("Delete 키: 여백 끌기로 고른 뒤 초점이 편집기 밖이어도 Delete 로 지움", mq && (await textB()) === "# 하나\n\n넷 끝", JSON.stringify(await textB()));
    await setB(DEL0, 0);
    await ev(`${SB}.view.editor.setEditing(false)`);
    await sleep(200);
    const mq2 = await marquee("둘 문단", "셋 문단");
    await key("Delete");
    await sleep(200);
    check("Delete 키: 읽기 상태면 지우지 않고 안내만(편집으로 바꾸지 않음)", mq2 && (await textB()) === DEL0 && (await count(".cm-editor.cm-reading")) === 1 && await ev(`[...document.querySelectorAll(".otoast")].some((t) => t.textContent.includes("읽기 상태"))`), JSON.stringify({ mq2, t: await textB() }));
    await ev(`${SB}.view.editor.setEditing(true)`);

    // 9) 서식 도구 막대
    await setB("가 나다 라", 2, 4);
    check("3차B: 글을 고르면 서식 도구(바꾸기·B·I·U·S·코드·링크·색)", await waitFor(`document.querySelector(".nb-formatbar.is-on") && document.querySelectorAll(".nb-formatbar .nb-fb-btn").length === 8`, 3000));
    await shot("p3b-format-toolbar.png");
    await click(".nb-formatbar .nb-fb-b");
    check("3차B: B → **굵게**", (await textB()) === "가 **나다** 라");
    await click(".nb-formatbar .nb-fb-u");
    check("3차B: U → <u>밑줄</u>", (await textB()) === "가 **<u>나다</u>** 라");

    // 10) 토글 제목·콜아웃 아이콘
    await setB("> [!toggle-h2]+ 접는 제목\n> 속 글\n\n> [!tip] 팁\n> 내용\n\n끝", 999);
    await sleep(200);
    check("3차B: 토글 제목은 제목 크기·▾", await ev(`(() => { const l = document.querySelector(".cm-line.cm-lp-th2"); return !!l && getComputedStyle(l).fontSize === getComputedStyle(document.querySelector(".cm-lp-on .cm-line.cm-lp-th2") || l).fontSize && !!l.querySelector(".cm-lp-fold"); })()`) && (await css(".cm-line.cm-lp-th2", "font-size")) === "22px");
    await shot("p3b-toggle-heading.png");
    await ev(`(() => { const b = [...document.querySelectorAll(".cm-lp-callout-icon")].pop(); b.click(); return true; })()`);
    check("3차B: 콜아웃 아이콘 고르기 창", await waitFor(`document.querySelectorAll(".nb-emoji-pop .nb-emoji").length >= 50`, 3000));
    await shot("p3b-callout-icon.png");
    await ev(`document.querySelector('.nb-emoji-pop .nb-emoji[title]').click()`);
    check("3차B: 고른 아이콘은 > [!tip|아이콘] 로 저장", /> \[!tip\|[^\]]+\] 팁/.test(await textB()));

    // 11) 새 블록: 목차·도식·수식·진행도·페이지·북마크·파일·그림
    const NEWB = "# 첫 제목\n\n```toc\n```\n\n## 둘째 제목\n\n```mermaid\ngraph LR\n  A[시작] -->|예| B{판단}\n  B --> C((끝))\n```\n\n$$\n\\frac{a}{b} + \\sqrt{x^2}\n$$\n\n- [x] 한 일\n- [ ] 할 일\n\n```progress\n```\n\n[[환영해요]] {.page}\n\n[예시](https://example.com/docs) {.bookmark}\n\n끝";
    await setB(NEWB, NEWB.length);
    await sleep(400);
    check("3차B: 목차 위젯(제목 둘)", await waitFor(`document.querySelectorAll(".cm-lp-toc .nb-toc-item").length === 2`, 3000));
    check("3차B: Mermaid 도식(SVG, 상자 셋)", await waitFor(`document.querySelectorAll(".cm-lp-diagram svg.dg-svg .dg-n").length === 3`, 3000));
    check("3차B: 수식(MathML 분수·제곱근)", await waitFor(`document.querySelector(".cm-lp-math math mfrac") && document.querySelector(".cm-lp-math math msqrt")`, 3000));
    check("3차B: 할 일 진행도 1/2", await waitFor(`document.querySelector(".cm-lp-progress progress")?.value === 1 && /1\\/2/.test(document.querySelector(".cm-lp-progress").textContent)`, 3000));
    check("3차B: 페이지 카드·북마크 카드", (await count(".cm-lp-card .nb-page-card")) === 1 && (await ev(`document.querySelector(".cm-lp-card .nb-bookmark .nb-bm-url")?.textContent`)) === "example.com/docs");
    await shot("p3b-new-blocks.png");
    await ev(`document.querySelector(".cm-lp-diagram").scrollIntoView({ block: "center" })`);
    await shot("p3b-new-blocks-2.png");
    await ev(`(() => { const s = document.querySelector(".doc-scroll"); if (s) s.scrollTop = 0; return true; })()`);
    await waitFor(`[...document.querySelectorAll(".cm-lp-toc .nb-toc-item")].pop()`, 3000);
    await ev(`[...document.querySelectorAll(".cm-lp-toc .nb-toc-item")].pop().click()`);
    check("3차B: 목차 누르면 그 제목으로", await waitFor(`(() => { const l = [...document.querySelectorAll(".cm-line")].find((x) => x.textContent.includes("둘째 제목")); if (!l) return false; const r = l.getBoundingClientRect(); return r.top >= 0 && r.top < innerHeight; })()`, 2000));

    // ── 도식(diagram-design 규칙, MIT): 종류마다 ```diagram 을 실시간 미리보기로 그려 밝게·어둡게 캡처, 내보내기 글에도 같은 SVG
    {
      const dgOut = process.env.ERGO_DIAGRAM_OUT || join(outDir, "diagram");
      mkdirSync(dgOut, { recursive: true });
      const DG = {
        flow: "흐름도\ntitle 이걸 스킬로 만들까?\n시작(새 일) --> 한번[한 번 손으로 해 보기]\n한번 --> 반복{세 번 넘게 되풀이?}\n반복 -- 아니오 --> 일회(한 번으로 끝 | 손으로 유지)\n반복 -- 예 --> 재사용{다른 일에도 쓰나?}\n재사용 -- 아니오 --> 메모(프로젝트 메모 | 이 일에만)\n재사용 ==>|예| 스킬(스킬로 쓰기 | 재사용 + 자료)!",
        sequence: "sequenceDiagram\n  participant U as 사용자\n  participant S as 서버\n  participant D as 저장소\n  U->>S: 로그인 요청\n  S->>D: 사용자 찾기\n  D-->>S: 결과\n  alt 비밀번호 맞음\n    S-->>U: 토큰 !\n  else 틀림\n    S-->>U: 오류\n  end\n  Note over U,S: 토큰은 1시간",
        state: "상태도\ntitle 주문 상태\n[*] --> 대기\n대기 --> 결제 : 주문\n결제 --> 배송 : 결제 완료\n결제 --> 취소 : 실패\n배송 --> 완료 : 도착 !\n완료 --> [*]\n취소 --> [*]",
        timeline: "타임라인\ntitle 출시 계획\n2026-01 : 기획 | 요구 정리\n2026-02 : 시안\n2026-04 : 베타 | 사내 시험\n2026-06 : 출시 ! | 1.0\n2026-09 : 2.0",
        tree: "조직도\ntitle 팀 구성\n대표 | 결정 !\n  개발\n    앱\n    서버\n  디자인\n    화면\n  영업",
        layers: "레이어\ntitle 노트 앱 층\nup 추상\nL4 | 화면 | 읽기·편집\nL3 | 블록 | 도식·표·카드 !\nL2 | 저장 | md 파일\nL1 | 동기화 | 서버",
        quadrant: "사분면\ntitle 할 일 고르기\nx-axis 쉬움 --> 어려움\ny-axis 효과 작음 --> 효과 큼\nquadrant-1 큰 일\nquadrant-2 바로 하기\nquadrant-3 미루기\nquadrant-4 빼기\n붙여넣기 : [0.2, 0.85] !\n표 편집 : [0.6, 0.7]\n아이콘 : [0.3, 0.2]",
        swimlane: "스윔레인\ntitle 결재 흐름\n사용자 : 요청 > 확인\n오디세이 : 기록 > 전달 !\n리더 : 실행 > 보고\n요청 -> 기록\n전달 => 실행\n보고 -> 확인",
        er: "erDiagram\n  USER {\n    int id PK\n    string name\n  }\n  ORDER {\n    int id PK\n    int user_id FK\n    date created\n  }\n  USER ||--o{ ORDER : places",
        pie: "pie title 시간 쓰임\n  \"편집\" : 45\n  \"읽기\" : 30\n  \"찾기\" : 15 !\n  \"설정\" : 10",
        bar: "막대\ntitle 월별 노트 수\n1월 : 12\n2월 : 18\n3월 : 9\n4월 : 24 !\n5월 : 20",
      };
      const shotEl = async (file, sel) => {
        await ev(`document.querySelector(${JSON.stringify(sel)})?.scrollIntoView({ block: "center" })`);
        await sleep(300);
        const r = await ev(`(() => { const b = document.querySelector(${JSON.stringify(sel)})?.getBoundingClientRect(); return b ? { x: Math.max(0, b.x - 8), y: Math.max(0, b.y - 8), width: Math.min(innerWidth, b.width + 16), height: Math.min(innerHeight, b.height + 16) } : null; })()`);
        if (!r) return false;
        const c = await page("Page.captureScreenshot", { format: "png", clip: { ...r, scale: 1 } });
        writeFileSync(join(dgOut, file), Buffer.from(c.data, "base64"));
        return true;
      };
      const theme0 = await ev(`document.documentElement.dataset.theme`);
      let drawn = 0, shots = 0;
      for (const [k, src] of Object.entries(DG)) {
        const doc = "```diagram\n" + src + "\n```\n\n끝";
        await setB(doc, doc.length);
        const type = k;
        const ok = await waitFor(`document.querySelector(".cm-lp-diagram svg.dg-svg.dg-k-${type}")`, 3000);
        if (ok) drawn++;
        for (const th of ["dark"]) {
          await ev(`(document.documentElement.dataset.theme = ${JSON.stringify(th)}, true)`);
          if (await shotEl(`${k}-${th}.png`, ".cm-lp-diagram")) shots++;
        }
        await ev(`(document.documentElement.dataset.theme = ${JSON.stringify(theme0)}, true)`);
      }
      check("도식: 열한 종류 모두 실시간 미리보기에 SVG(```diagram)", drawn === Object.keys(DG).length, `${drawn}/${Object.keys(DG).length}`);
      check("도식: 종류별 어둡게 캡처", shots === Object.keys(DG).length, `${shots} → ${dgOut}`);
      console.log("도식 캡처: " + dgOut);
      // 인쇄 판(흰 종이)은 어두운 판과 색이 다른가(바탕 rect, <html data-print>)
      await ev(`(document.documentElement.dataset.print = "1", true)`);
      const bgL = await css(".cm-lp-diagram .dg-bg", "fill");
      await ev(`(delete document.documentElement.dataset.print, true)`);
      const bgD = await css(".cm-lp-diagram .dg-bg", "fill");
      check("도식: 인쇄 판 바탕색이 어두운 판과 다르다(theme.css --dg-paper)", !!bgL && !!bgD && bgL !== bgD, `${bgL} / ${bgD}`);
      // 내보내기: 같은 SVG 가 허용 목록으로 나가고 원문 줄은 빠진다(읽기 화면 DOM 모양으로 확인)
      const ex = await ev(`(async () => {
        const N = await import(new URL("js/exportnote.js", location.href).href);
        const P = await import(new URL("js/blocks/preview3.js", location.href).href);
        const root = document.createElement("div");
        const w = document.createElement("div"); w.className = "nb-widget"; w.dataset.nb = "diagram";
        const pre = document.createElement("pre"); pre.className = "nb-src"; pre.textContent = ${JSON.stringify(DG.flow)};
        w.append(pre); root.append(w);
        P.enhancePreview(root, {});
        const s = N.serializeSafe(root);
        return { svg: /<svg xmlns="http:\\/\\/www\\.w3\\.org\\/2000\\/svg"[^>]*class="dg-svg dg-k-flow"/.test(s), src: s.includes("재사용 ==>"), on: /\\son[a-z]+=|style=/.test(s) };
      })()`);
      check("도식: 읽기 화면 → 내보내기에 같은 SVG(원문 줄 없음, on*·style 없음)", ex && ex.svg && !ex.src && !ex.on, JSON.stringify(ex));
    }

    // ── 도식 고치기 창(GUI, 사용자 2026-10-24 "gui 인터페이스로 그걸 쓸 수 있게"): / 도식 → 종류 고르기 → 노드 더하기·연결·이름·지우기 → 펜스 글
    //    ```mermaid 는 그대로(사용자 2026-10-24 "머메이드는 냅두고")
    {
      const dgeOut = process.env.ERGO_DGEDIT_OUT || join(tmpdir(), "odyssey-notes-dgedit");
      mkdirSync(dgeOut, { recursive: true });
      const theme0 = await ev(`document.documentElement.dataset.theme`);
      const shotBoth = async (name) => {
        for (const th of ["dark"]) {
          await ev(`(document.documentElement.dataset.theme = ${JSON.stringify(th)}, true)`);
          await sleep(250);
          const r = await page("Page.captureScreenshot", { format: "png" });
          writeFileSync(join(dgeOut, `${name}-${th}.png`), Buffer.from(r.data, "base64"));
        }
        await ev(`(document.documentElement.dataset.theme = ${JSON.stringify(theme0)}, true)`);
      };
      const cen = (sel) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return null; const b = e.getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.top + b.height / 2 }; })()`);
      const tap = async (sel) => { const p = await cen(sel); if (!p) return false; await mouseB("mouseMoved", p.x, p.y); await mouseB("mousePressed", p.x, p.y); await mouseB("mouseReleased", p.x, p.y); await sleep(150); return true; };
      const rawKey = async (k, code, vk, mods = 0) => {
        await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: mods });
        await page("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: mods });
        await sleep(150);
      };
      const N = (id) => `.dge-canvas [data-nid="${id}"]`;
      const nodeCount = () => count(".dge-canvas svg [data-nid]");
      const edgeCount = () => count(".dge-canvas svg path[data-ei]:not(.dge-hit)");
      const fence = async () => { const t = await textB(); const m = /```diagram\n([^]*?)\n```/.exec(t); return m ? m[1] : null; };

      // 1) / 도식 → 종류 고르기 판(열한 가지 썸네일)
      await setB("", 0);
      await page("Input.insertText", { text: "/도식" });
      await waitFor(`(() => { const l = [...document.querySelectorAll(".cm-slash-menu li .cm-completionLabel")].map((x) => x.textContent); return l.length > 0 && l.length < 10 && l.includes("도식"); })()`, 3000);
      await sleep(200);
      const at = await ev(`[...document.querySelectorAll(".cm-slash-menu li .cm-completionLabel")].map((x) => x.textContent).indexOf("도식")`);
      check("도식 고치기: / 메뉴에 '도식' 항목", at >= 0, String(at));
      for (let i = 0; i < at; i++) await pressB("ArrowDown");
      await pressB("Enter");
      check("도식 고치기: 종류 고르기 판 — 썸네일 열한 가지(실제 그림)", await waitFor(`document.querySelectorAll(".dge-picker .dge-kind-card svg.dg-svg").length === 11`, 4000), String(await count(".dge-picker .dge-kind-card")));
      await shotBoth("1-picker");
      await click('.dge-kind-card[data-kind="flow"]');
      check("도식 고치기: 고르면 예시 든 ```diagram 펜스 + 바로 고치기 창", await waitFor(`document.querySelector(".dge .dge-canvas svg.dg-svg.dg-k-flow")`, 4000) && /^흐름도\n시작\(시작\)/.test((await fence()) || ""), await textB());
      check("도식 고치기: 오른쪽 판 — 노드 표·연결 표", (await count('.dge-panel .dge-table[data-table="nodes"] .dge-tr[data-i]')) === 4 && (await count('.dge-panel .dge-table[data-table="edges"] .dge-tr[data-i]')) === 4);

      // 2) 노드 고르기 → + 로 이어진 새 노드
      await tap(N("일"));
      check("도식 고치기: 노드 누르면 고름(+·연결 점·도구 막대)", (await count(".dge-canvas .is-sel")) >= 1 && (await count(".dge-canvas .dge-add")) === 1 && (await count(".dge-canvas .dge-port")) === 4);
      await tap(".dge-canvas .dge-add");
      check("도식 고치기: + → 이어진 새 노드", (await nodeCount()) === 5 && (await edgeCount()) === 5, `${await nodeCount()} / ${await edgeCount()}`);
      // 3) 더블클릭 → 이름 고치기
      await ev(`document.querySelector(${JSON.stringify(N("새_노드"))}).dispatchEvent(new MouseEvent("dblclick", { bubbles: true }))`);
      check("도식 고치기: 더블클릭 → 이름 칸", await waitFor(`document.querySelector(".dge-canvas .dge-rename")`, 2000));
      await ev(`(() => { const i = document.querySelector(".dge-canvas .dge-rename"); i.value = "검토"; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })); return true; })()`);
      await sleep(150);
      check("도식 고치기: 이름이 그림에 바로", (await ev(`document.querySelector(${JSON.stringify(N("새_노드"))})?.textContent`)) === "검토");
      // 4) 가장자리 점을 끌어 다른 노드에 놓기 → 연결
      await tap(N("시작"));
      const p0 = await cen(".dge-canvas .dge-port-e");
      const p1 = await cen(N("끝"));
      await mouseB("mouseMoved", p0.x, p0.y);
      await page("Input.dispatchMouseEvent", { type: "mousePressed", x: p0.x, y: p0.y, button: "left", buttons: 1, clickCount: 1 });
      for (let k = 1; k <= 6; k++) await page("Input.dispatchMouseEvent", { type: "mouseMoved", x: p0.x + ((p1.x - p0.x) * k) / 6, y: p0.y + ((p1.y - p0.y) * k) / 6, button: "left", buttons: 1 });
      await page("Input.dispatchMouseEvent", { type: "mouseReleased", x: p1.x, y: p1.y, button: "left", buttons: 0, clickCount: 1 });
      await sleep(200);
      check("도식 고치기: 점 끌어 놓기 → 연결 하나 더(고른 연결선 막대)", (await edgeCount()) === 6 && (await count(".dge-canvas .dge-edgebar")) === 1, String(await edgeCount()));
      await shotBoth("2-editor");
      // 5) 연결선 고르기 → Delete, 노드 고르기 → Backspace(사용자 2026-10-24 'delete로 지우기')
      await ev(`document.querySelector('.dge-canvas path.dge-hit[data-ei="3"]').dispatchEvent(new MouseEvent("click", { bubbles: true }))`);
      check("도식 고치기: 연결선 누르면 고름", (await count(".dge-canvas .dge-edgebar")) === 1 && (await count(".dge-panel .dge-tr.is-sel")) === 1);
      await rawKey("Delete", "Delete", 46);
      check("도식 고치기: Delete → 고른 연결선 지움", (await edgeCount()) === 5, String(await edgeCount()));
      await tap(N("판단"));
      await rawKey("Backspace", "Backspace", 8);
      check("도식 고치기: Backspace → 고른 노드와 그 연결 지움", (await nodeCount()) === 4 && !(await count(N("판단"))) && (await edgeCount()) === 3, `${await nodeCount()} / ${await edgeCount()}`);
      // 6) Ctrl+Z / Ctrl+Y(창 안 되돌리기)
      await rawKey("z", "KeyZ", 90, 2);
      const undone = (await count(N("판단"))) === 1;
      await rawKey("y", "KeyY", 89, 2);
      check("도식 고치기: Ctrl+Z 되살림 · Ctrl+Y 다시 지움", undone && !(await count(N("판단"))), String(undone));
      check("도식 고치기: 닫기 전에는 펜스 글 그대로(예시)", /\n판단\{끝났나\?\}/.test((await fence()) || ""));
      // 7) 닫기 → 같은 짧은 문법 글로 저장
      await tap(".dge .dge-close");
      const f1 = (await fence()) || "";
      check("도식 고치기: 닫으면 창 닫힘", !(await count(".dge-overlay")));
      check("도식 고치기: 펜스 글 = 짧은 문법(새 노드·이름·연결 반영, 지운 것 없음)",
        /\n새_노드\[검토\]\n/.test(f1) && /\n일 --> 새_노드\n/.test("\n" + f1 + "\n") && /\n시작 --> 끝\n/.test("\n" + f1 + "\n") && !f1.includes("판단") && f1.startsWith("흐름도\n"), f1);
      check("도식 고치기: 위젯이 새 글로 다시 그림", await waitFor(`document.querySelectorAll(".cm-lp-diagram svg.dg-svg .dg-n").length === 4`, 3000), await ev(`[document.querySelectorAll(".cm-lp-diagram").length, document.querySelectorAll(".cm-lp-diagram svg.dg-svg .dg-n").length, document.querySelector(".cm-lp-diagram")?.textContent.slice(0, 80)].join(" | ")`));

      // 8) 위젯 더블클릭 → 창, 바꾼 것 없이 Esc 면 파일 글 그대로
      const t0 = await textB();
      await ev(`document.querySelector(".cm-lp-diagram .nb-diagram-box").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }))`);
      check("도식 고치기: 위젯 더블클릭 → 고치기 창", await waitFor(`document.querySelectorAll('.dge-panel .dge-table[data-table="nodes"] .dge-tr[data-i]').length === 4`, 3000));
      await ev(`document.querySelector(".dge").dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }))`);
      check("도식 고치기: 바꾼 것 없으면 Esc 로 닫아도 글 그대로", !(await count(".dge-overlay")) && (await textB()) === t0);
      // 9) '도식 고치기' 단추 → 제목 칸 → 닫으면 title 줄
      check("도식 고치기: ```diagram 위젯에 '도식 고치기' 단추", (await count(".cm-lp-diagram .cm-lp-dgedit")) === 1);
      await ev(`document.querySelector(".cm-lp-diagram .cm-lp-dgedit").click()`);
      await waitFor(`document.querySelector(".dge .dge-title")`, 3000);
      await ev(`(() => { const i = document.querySelector(".dge .dge-title"); i.value = "새 제목"; i.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
      await click(".dge .dge-close");
      check("도식 고치기: 단추로 열어 제목 바꾸면 title 줄", /^흐름도\ntitle 새 제목\n/.test((await fence()) || ""), await fence());

      // 10) 다른 종류도 열린다(순서도: 참여자·메시지 표, 사분면 점)
      const SQ = "```diagram\n순서도\n나 -> 앱 : 누름\n앱 --> 나 : 결과\n```\n";
      await setB(SQ, SQ.length);
      await waitFor(`document.querySelector(".cm-lp-diagram .cm-lp-dgedit")`, 3000);
      await ev(`document.querySelector(".cm-lp-diagram .cm-lp-dgedit").click()`);
      check("도식 고치기: 순서도 — 참여자 표·메시지 표", await waitFor(`document.querySelectorAll('.dge-panel .dge-table[data-table="parts"] .dge-tr[data-i]').length === 2 && document.querySelectorAll('.dge-panel .dge-table[data-table="steps"] .dge-tr[data-i]').length === 2`, 3000));
      await click('.dge-panel .dge-table[data-table="steps"] .dge-addrow');
      await click(".dge .dge-close");
      check("도식 고치기: 순서도 메시지 더하기 → 글 한 줄 더", ((await fence()) || "").split("\n").filter((l) => / : /.test(l)).length === 3, await fence());

      // 11) ```mermaid 는 그대로: '도식 고치기' 단추 없음, 더블클릭해도 창 없음, 글 그대로
      const MM = "```mermaid\ngraph LR\n  A[시작] --> B[끝]\n```\n";
      await setB(MM, MM.length);
      await waitFor(`document.querySelector(".cm-lp-diagram svg.dg-svg")`, 3000);
      await ev(`document.querySelector(".cm-lp-diagram .nb-diagram-box").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }))`);
      await sleep(300);
      check("mermaid 는 그대로: 단추·더블클릭 창 없음, 원문 단추는 있음, 글 그대로", (await count(".cm-lp-diagram .cm-lp-dgedit")) === 0 && !(await count(".dge-overlay")) && (await count(".cm-lp-diagram .cm-lp-edit")) === 1 && (await textB()) === MM);
      console.log("도식 고치기 캡처: " + dgeOut);
    }

    // 22) 글 안 AI 는 걷었다(R0657): 서식 도구막대에 AI 단추가 없고, 빈 줄 Space 로 AI 메뉴가 뜨지 않는다
    await setB("문단입니다.", 0, 5);
    await waitFor(`document.querySelector(".nb-formatbar.is-on")`, 3000);
    check("3차B: 서식 도구막대에 AI 단추 없음", (await count(".nb-formatbar .nb-fb-ai")) === 0);

    // 실시간 미리보기 끼움(읽기 화면과 같이)
    await setB("앞\n\n![[환영해요]]\n\n뒤", 0);
    check("3차B: 실시간 미리보기 끼움 카드에 노트 본문", await waitFor(`document.querySelector(".cm-lp-card.nb-card-embed .nb-embed-body") && document.querySelector(".cm-lp-card.nb-card-embed .nb-embed-body").textContent.length > 20`, 4000));
    await shot("p3b-live-embed.png");

    // 오디세이 추가: 머리말 → 속성 칸
    const FM = "---\ntitle: 시험 노트\ntags: [가, 나]\ndone: true\nicon: 📄\nfull: true\n---\n본문";
    await setB(FM, FM.length);
    await sleep(200);
    check("3차B: 머리말은 속성 칸(키·값 줄, 페이지 설정 키 숨김)", await waitFor(`document.querySelectorAll(".cm-lp-props .cm-lp-prop").length === 3 && ![...document.querySelectorAll(".cm-lp-prop-key")].some((k) => ["icon", "full"].includes(k.textContent)) && document.querySelectorAll(".cm-lp-props .cm-lp-chip").length === 2`, 3000) && !(await lineB("title: 시험 노트")));
    await shot("p3b-props.png");
    await click(".cm-lp-props-toggle");
    check("3차B: 속성 ▸ 접기", await waitFor(`document.querySelector(".cm-lp-props.is-closed")`, 2000));
    await click(".cm-lp-props-toggle");
    await click(".cm-lp-props-raw");
    check("3차B: '속성 원문 고치기' → 원문 줄이 보인다", await waitFor(`[...document.querySelectorAll(".cm-line")].some((l) => l.textContent === "title: 시험 노트")`, 2000));
    check("3차B: 속성 칸은 파일을 바꾸지 않는다", (await textB()) === FM);

    // XSS: 새 블록·색 표시·Mermaid·콜아웃 아이콘·북마크
    const XB = "> [!note|<img src=x onerror=window.__xss=1>] 아이콘\n> 속\n\n```mermaid\ngraph TD\n  A[\"<img src=x onerror=window.__xss=2>\"] -->|<script>window.__xss=3</script>| B\n  click A \"javascript:window.__xss=4\"\n```\n\n[나쁨](javascript:window.__xss=5) {.bookmark}\n\n[[<img src=x onerror=window.__xss=6>]] {.page}\n\n글 {.red} <img src=x onerror=window.__xss=7>\n\n$$\n\\text{<img src=x onerror=window.__xss=8>}\n$$\n\n끝";
    await setB(XB, XB.length);
    await sleep(500);
    await ev(`(() => { const b = document.querySelector(".cm-lp-card .nb-bookmark"); if (b) b.click(); return true; })()`);
    await sleep(300);
    check("3차B: XSS — 편집기 위젯에서 스크립트가 돌지 않는다", (await ev(`window.__xss === undefined && !document.querySelector(".cm-editor img[onerror], .cm-editor script, .cm-editor foreignObject")`)));
    await sleep(900); // 저장
    await ev(`window.__odyssey.setMode("preview")`);
    check("3차B: 읽기 화면에 도식·카드가 그려진다", await waitFor(`document.querySelector(".preview .nb-diagram-box svg.dg-svg") || document.querySelector(".preview .nb-widget.nb-rendered")`, 4000));
    await sleep(500);
    check("3차B: XSS — 읽기 화면에서도 스크립트가 돌지 않는다", (await ev(`window.__xss === undefined && !document.querySelector(".preview img[onerror], .preview script, .preview foreignObject, .preview a[href^='javascript']")`)));
    await shot("p3b-xss-preview.png");
    await ev(`window.__odyssey.setMode("source")`);
    await waitFor(`document.querySelector(".cm-editor.cm-lp-on")`, 3000);
  }

  // ── 화면 분할·탭 끌기·탭 그룹(web/js/panes, 사용자 2026-10-24): 끌어 나누기·탭 줄 순서·같은 노트 두 칸 동기·가운데 합치기·경계 끌기·그룹 접기·다시 열어 복원·좁은 폭
  {
    const SP = "window.__odyssey.S", PT = "window.__panesT";
    await ev(`import("./js/panes/panes.js").then((m) => { window.__panesT = m.__panes; return true; })`);
    const idle = async () => { await ev(`${PT}.idle().then(() => true)`); await sleep(250); };
    const ids = () => ev(`${PT}.leafIds()`);
    const paneTabs = (id) => ev(`${PT}.tabsOf(${JSON.stringify(id)}).map((t) => t.path)`);
    const rectOf = (sel) => ev(`(() => { const r = document.querySelector(${JSON.stringify(sel)})?.getBoundingClientRect(); return r ? { l: r.left, t: r.top, w: r.width, h: r.height } : null; })()`);
    // 합성 끌어 놓기: srcSel 을 끌어 (x, y) 에 놓는다 → 놓을 자리 표시(class) 를 돌려준다
    const dnd = (srcSel, x, y) => ev(`(() => {
      const src = document.querySelector(${JSON.stringify(srcSel)}); if (!src) return "no-src";
      const dt = new DataTransfer();
      src.dispatchEvent(new DragEvent("dragstart", { bubbles: true, cancelable: true, dataTransfer: dt }));
      const tgt = document.elementFromPoint(${x}, ${y}); if (!tgt) return "no-target";
      const o = { bubbles: true, cancelable: true, dataTransfer: dt, clientX: ${x}, clientY: ${y} };
      tgt.dispatchEvent(new DragEvent("dragover", o));
      const mark = document.querySelector(".pane-drop.on")?.className || (document.querySelector(".tab.drop-before, .tabs.drop-end") ? "bar" : "");
      tgt.dispatchEvent(new DragEvent("drop", o));
      src.dispatchEvent(new DragEvent("dragend", { bubbles: true, dataTransfer: dt }));
      return mark;
    })()`);
    const tabSel = (pane, path) => `.pane-leaf[data-pane="${pane}"] .tab[data-path="${path.replace(/"/g, '\\"')}"]`;

    const notes = await ev(`[...${SP}.index.files.keys()].filter((p) => p.endsWith(".md") && !p.startsWith(".")).sort().slice(0, 3)`);
    for (const p of notes) { await ev(`window.__odyssey.openFile(${JSON.stringify(p)}, { newTab: true }).then(() => true)`); await sleep(200); }
    await idle();
    const [n1, n2, n3] = notes;
    check("분할: 처음엔 칸 하나", notes.length === 3 && (await count(".pane-leaf")) === 1 && (await ids()).length === 1, JSON.stringify(notes));
    const A = (await ids())[0];

    // 1) 탭을 오른쪽 가장자리에 끌어 놓기 → 칸 둘
    const hr = await rectOf(`.pane-leaf[data-pane="${A}"] .view-host`);
    const mark1 = await dnd(tabSel(A, n2), hr.l + hr.w - 8, hr.t + hr.h / 2);
    check("분할: 오른쪽 가장자리 위에서 놓을 자리 표시(오른쪽 반)", /z-right/.test(mark1), mark1);
    check("분할: 끌어 놓으면 오른쪽에 새 칸", await waitFor(`${PT}.leafIds().length === 2 && document.querySelectorAll(".pane-leaf").length === 2 && document.querySelector(".panes.multi .pane-split.is-row")`, 5000));
    await idle();
    const [, B] = await ids();
    check("분할: 옮긴 탭은 새 칸에, 원래 칸에서는 빠짐", (await paneTabs(B)).join() === n2 && !(await paneTabs(A)).includes(n2));
    check("분할: 두 칸 모두 보기가 그려진다(새 칸이 초점)", await waitFor(`[...document.querySelectorAll(".pane-leaf .view-host")].every((h) => h.childElementCount > 0) && document.querySelector(".pane-leaf.focused").dataset.pane === ${JSON.stringify(B)}`, 5000));
    check("분할: 오른쪽 칸 접기 단추는 오른쪽 위 칸에만", (await count(`.pane-leaf[data-pane="${B}"] .tabbar > .ib`)) === 3 && (await count(`.pane-leaf[data-pane="${A}"] .tabbar > .ib`)) === 2);
    check("분할: 좁게 나뉜 칸은 본문 양옆 여백을 줄인다(.slim)", await waitFor(`document.querySelectorAll(".pane-leaf.slim").length === 2 && parseFloat(getComputedStyle(document.querySelector(".pane-leaf.slim .page") || document.body).paddingLeft) < 40`, 3000));
    await shot("panes-split.png");

    // 2) 탭 줄 안에서 끌어 순서 바꾸기(n3 을 n1 앞으로)
    const before = await paneTabs(A);
    await ev(`document.querySelector(${JSON.stringify(tabSel(A, n1))}).scrollIntoView({ block: "nearest", inline: "center" })`);
    const r1 = await rectOf(tabSel(A, n1));
    await dnd(tabSel(A, n3), r1.l + 4, r1.t + r1.h / 2);
    await waitFor(`(() => { const paths = ${PT}.tabsOf(${JSON.stringify(A)}).map((t) => t.path); return paths.indexOf(${JSON.stringify(n3)}) === paths.indexOf(${JSON.stringify(n1)}) - 1; })()`, 5000);
    await idle();
    const after = await paneTabs(A);
    check("탭 줄 안 끌어 순서 바꾸기", after.indexOf(n3) === after.indexOf(n1) - 1 && after.length === before.length && (await ids()).length === 2, after.join(" | "));

    // 3) 같은 노트를 아래 칸에 하나 더(복사) → 한 칸에서 고치면 다른 칸도 같게
    await ev(`${PT}.splitWith(${PT}.tabsOf(${JSON.stringify(B)}), ${JSON.stringify(B)}, "bottom", true).then(() => true)`);
    await idle();
    const C = (await ids()).find((x) => x !== A && x !== B);
    check("나누기(아래): 칸 셋, 같은 노트가 두 칸에", (await ids()).length === 3 && (await paneTabs(B)).join() === n2 && (await paneTabs(C)).join() === n2 && !!(await ev(`document.querySelector(".pane-split.is-col")`)));
    const MARK = "분할 동기 확인 " + Date.now().toString(36);
    await waitFor(`${SP}.view && ${SP}.view.editor && ${SP}.view.path === ${JSON.stringify(n2)}`, 4000);
    await ev(`(() => { const v = ${SP}.view.editor.view; v.dispatch({ changes: { from: v.state.doc.length, insert: "\\n\\n" + ${JSON.stringify(MARK)} } }); return true; })()`);
    check("같은 노트 두 칸: 한쪽에서 고치면 다른 칸 편집기도 같게", await waitFor(`document.querySelector('.pane-leaf[data-pane="${B}"] .view-host').textContent.includes(${JSON.stringify(MARK)})`, 4000));
    await shot("panes-three.png");

    // 4) 아래 칸 탭을 왼쪽 칸 가운데에 놓기 → 합치기, 빈 칸은 닫힘
    const ha = await rectOf(`.pane-leaf[data-pane="${A}"] .view-host`);
    const mark2 = await dnd(tabSel(C, n2), ha.l + ha.w / 2, ha.t + ha.h / 2);
    check("합치기: 가운데 위에서 놓을 자리 표시(칸 전체)", /z-center/.test(mark2), mark2);
    check("합치기: 왼쪽 칸 탭 줄에 합쳐지고 빈 칸은 닫힘", await waitFor(`${PT}.leafIds().length === 2 && document.querySelectorAll(".pane-leaf").length === 2`, 5000) && (await paneTabs(A)).includes(n2));
    await idle();

    // 5) 경계 끌기(실제 마우스) → 칸 크기 바뀜
    const g = await rectOf(".pane-gutter.is-row");
    const grow0 = await ev(`Number(document.querySelector(".pane-split.is-row").children[0].style.flexGrow)`);
    const gx = g.l + g.w / 2, gy = g.t + g.h / 2;
    await page("Input.dispatchMouseEvent", { type: "mousePressed", x: gx, y: gy, button: "left", clickCount: 1 });
    await page("Input.dispatchMouseEvent", { type: "mouseMoved", x: gx - 150, y: gy, button: "left" });
    await page("Input.dispatchMouseEvent", { type: "mouseReleased", x: gx - 150, y: gy, button: "left", clickCount: 1 });
    await sleep(200);
    const grow1 = await ev(`Number(document.querySelector(".pane-split.is-row").children[0].style.flexGrow)`);
    check("경계 끌기: 왼쪽 칸이 좁아진다", grow1 < grow0 - 0.05, `${grow0} → ${grow1}`);

    // 6) 탭 그룹: 새 그룹(이름 창) → 하나 더 넣기 → 이름표 눌러 접기
    await ev(`(() => { ${PT}.newGroup(${PT}.tabsOf(${JSON.stringify(A)}).filter((t) => t.path === ${JSON.stringify(n1)}), ${JSON.stringify(A)}); return true; })()`);
    check("그룹: 이름 창", await waitFor(`document.querySelector(".dialog input")`, 3000));
    await ev(`(() => { const i = document.querySelector(".dialog input"); i.value = "시험 묶음"; i.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
    await click(".dialog .btn.primary");
    check("그룹: 이름표(이름·색)", await waitFor(`[...document.querySelectorAll('.pane-leaf[data-pane="${A}"] .tab-group')].some((x) => x.textContent.includes("시험 묶음") && /grp-\\w+/.test(x.className))`, 3000));
    await ev(`(() => { const t = ${PT}.tabsOf(${JSON.stringify(A)}).find((x) => x.path === ${JSON.stringify(n3)}); const gid = ${PT}.tabsOf(${JSON.stringify(A)}).find((x) => x.path === ${JSON.stringify(n1)}).group; ${PT}.setGroup(t, gid); return true; })()`);
    const gTabs = () => count(`.pane-leaf[data-pane="${A}"] .tab.in-group`);
    check("그룹: 두 탭이 묶여 나란히(색 줄)", (await gTabs()) === 2 && await ev(`(() => { const p = ${PT}.tabsOf(${JSON.stringify(A)}); const k = p.findIndex((t) => t.group); return !!p[k + 1] && p[k + 1].group === p[k].group; })()`));
    await shot("panes-group.png");
    const tabsBefore = await count(`.pane-leaf[data-pane="${A}"] .tab`);
    await click(`.pane-leaf[data-pane="${A}"] .tab-group`);
    await idle();
    check("그룹: 이름표를 누르면 접힘(멤버 탭 숨김·개수 표시)", await waitFor(`document.querySelector('.pane-leaf[data-pane="${A}"] .tab-group[aria-expanded="false"] .grp-count')?.textContent === "2"`, 3000) && (await count(`.pane-leaf[data-pane="${A}"] .tab`)) === tabsBefore - 2 && (await gTabs()) === 0);
    await shot("panes-group-collapsed.png");

    // 7) 다시 열면 칸·탭 자리·그룹 접힘 그대로
    const saved = { ids: await ids(), a: await paneTabs(A), b: await paneTabs(B) };
    await sleep(1500); // 배치 저장(800ms 늦춤)
    await page("Page.reload");
    await waitFor(`document.querySelector(".shell .pane-leaf")`, 10000);
    await sleep(800);
    await ev(`import("./js/panes/panes.js").then((m) => { window.__panesT = m.__panes; return true; })`);
    await idle();
    const ids2 = await ids();
    const a2 = (await paneTabs(A)).filter((p) => !p.startsWith("::"));
    check("다시 열기: 칸 둘·같은 칸 id", ids2.join() === saved.ids.join() && (await count(".pane-leaf")) === 2, ids2.join());
    check("다시 열기: 칸마다 탭 그대로", a2.join() === saved.a.filter((p) => !p.startsWith("::")).join() && (await paneTabs(B)).join() === saved.b.join());
    check("다시 열기: 그룹 이름·접힘 그대로", await waitFor(`[...document.querySelectorAll(".tab-group")].some((x) => x.textContent.includes("시험 묶음") && x.getAttribute("aria-expanded") === "false")`, 3000));
    await shot("panes-reopen.png");

    // 8) 좁은 폭(폰): 초점 칸 하나만
    await page("Emulation.setDeviceMetricsOverride", { width: 700, height: 900, deviceScaleFactor: 1, mobile: false });
    await sleep(400);
    check("좁은 폭: 분할을 접어 칸 하나만 보인다", (await ev(`[...document.querySelectorAll(".pane-leaf")].filter((x) => x.offsetParent !== null).length`)) === 1 && (await ev(`!!document.querySelector(".panes.is-narrow")`)));
    await shot("panes-narrow.png");
    await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
    await sleep(300);

    // 9) 되돌리기: 그룹 펼치고 오른쪽 칸 탭을 모두 왼쪽으로 → 칸 하나
    await click(".tab-group[aria-expanded=false]");
    await idle();
    await ev(`${PT}.moveTo(${PT}.tabsOf(${JSON.stringify(B)}), ${JSON.stringify(A)}, null, null).then(() => true)`);
    await idle();
    check("되돌리기: 칸 하나로(빈 칸 자동 닫힘)", (await ids()).length === 1 && (await count(".pane-leaf")) === 1 && !(await ev(`!!document.querySelector(".panes.multi")`)));

    // 10) Delete 키(사용자 2026-10-24 'delete로 지우기'): 탭 초점 → 탭 닫기(파일 그대로), 칸 머리·빈 칸 초점 → 칸 닫기(탭은 옆 칸으로)
    const delKey = (sel, focus = true) => ev(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return false; if (${focus}) el.focus(); el.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true })); return true; })()`);
    const realA = async () => (await paneTabs(A)).filter((p) => !p.startsWith("::"));
    const ra0 = await realA();
    const xPath = ra0[0];
    const nX = ra0.filter((p) => p === xPath).length;
    await delKey(tabSel(A, xPath));
    await idle();
    check("Delete: 탭에 초점 + Delete = 탭 닫기(파일은 그대로)", (await realA()).filter((p) => p === xPath).length === nX - 1 && await ev(`${SP}.vault.exists(${JSON.stringify(xPath)})`), JSON.stringify(await paneTabs(A)));
    check("Delete: 닫은 뒤 초점은 같은 칸 고른 탭", await ev(`!!document.activeElement?.matches?.('.pane-leaf[data-pane="${A}"] .tab[aria-selected="true"]')`));
    const splitOne = async () => {
      const yPath = (await realA()).slice(-1)[0];
      await ev(`${PT}.splitWith(${PT}.tabsOf(${JSON.stringify(A)}).filter((t) => t.path === ${JSON.stringify(yPath)}).slice(0, 1), ${JSON.stringify(A)}, "right", true).then(() => true)`);
      await idle();
      return { yPath, C: (await ids()).find((x) => x !== A) };
    };
    const s1 = await splitOne();
    const nY = (await realA()).filter((p) => p === s1.yPath).length;
    check("Delete 준비: 칸 둘", (await ids()).length === 2 && !!s1.C);
    await delKey(`.pane-leaf[data-pane="${s1.C}"] .tabbar`);
    await idle();
    check("Delete: 칸 머리에 초점 + Delete = 칸 닫기, 탭은 옆 칸으로 합침", (await ids()).length === 1 && (await realA()).filter((p) => p === s1.yPath).length === nY + 1, JSON.stringify(await paneTabs(A)));
    const s2 = await splitOne();
    await click(`.pane-leaf[data-pane="${s2.C}"] .tabbar .ib[title^="새 탭"]`);
    await idle();
    const blankA = (await paneTabs(A)).filter((p) => p === "::new").length;
    const nY2 = (await realA()).filter((p) => p === s2.yPath).length;
    check("Delete 준비: 새 칸에 빈 탭", (await paneTabs(s2.C)).includes("::new") && await waitFor(`document.querySelector('.pane-leaf[data-pane="${s2.C}"] .view-host')?.childElementCount > 0`, 3000));
    await delKey(`.pane-leaf[data-pane="${s2.C}"] .view-host > *`, false);
    await idle();
    check("Delete: 빈 칸(새 탭 화면)에서 Delete = 칸 닫기, 빈 탭은 버리고 노트 탭만 옆 칸으로", (await ids()).length === 1 && (await realA()).filter((p) => p === s2.yPath).length === nY2 + 1 && (await paneTabs(A)).filter((p) => p === "::new").length === blankA, JSON.stringify(await paneTabs(A)));
  }

  // ── 사용자 2026-10-24: 읽기 기본·더블클릭 편집·위젯은 단추로만 원문·그림 붙여넣기·표·DB 칸·그림·끼움·콜아웃 편집
  {
    const SR = "window.__odyssey.S";
    const ER = `${SR}.view.editor.view`;
    const KR = { ArrowDown: 40, ArrowUp: 38, Escape: 27, Enter: 13 };
    const pressR = async (k) => {
      await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code: k, windowsVirtualKeyCode: KR[k], nativeVirtualKeyCode: KR[k] });
      await page("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k, windowsVirtualKeyCode: KR[k], nativeVirtualKeyCode: KR[k] });
      await sleep(150);
    };
    const mouseR = (type, x, y, n) => page("Input.dispatchMouseEvent", { type, x, y, button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: n });
    const clickAt = async (x, y, times = 1) => { for (let i = 1; i <= times; i++) { await mouseR("mousePressed", x, y, i); await mouseR("mouseReleased", x, y, i); } await sleep(250); };
    const rectR = (expr) => ev(`(() => { const e = ${expr}; if (!e) return null; e.scrollIntoView({ block: "center" }); const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, l: r.left, t: r.top, w: r.width, h: r.height }; })()`);
    const lineEl = (txt) => `[...document.querySelectorAll(".cm-content .cm-line")].find((x) => x.textContent.includes(${JSON.stringify(txt)}))`;
    const textR = () => ev(`${ER}.state.doc.toString()`);
    const fileR = (p) => ev(`${SR}.vault.readText(${JSON.stringify(p)}).catch(() => null)`);
    const putR = (list) => ev(`(async () => { for (const [p, t] of ${JSON.stringify(list)}) { const d = p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : ""; if (d && !(await ${SR}.vault.exists(d))) await ${SR}.vault.mkdir(d); await ${SR}.vault.writeText(p, t); ${SR}.index.addFile({ path: p, kind: "file", mtime: Date.now(), size: t.length }); ${SR}.index.setNote(p, t); } await window.__odyssey.refreshFiles(); return true; })()`);
    const openR = async (p) => { await ev(`window.__odyssey.openFile(${JSON.stringify(p)})`); return waitFor(`${SR}.view && ${SR}.view.path === ${JSON.stringify(p)} && ${SR}.view.editor && document.querySelector(".cm-editor.cm-lp-on")`, 6000); };
    const chip = () => ev(`(document.querySelector(".navbar .edit-chip")?.textContent || "").trim()`);
    const setR = (t, anchor = 0) => ev(`(() => { const v = ${ER}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(t)} }, selection: { anchor: ${Number(anchor)} } }); v.focus(); return true; })()`);
    const editing = (on) => ev(`(() => { ${SR}.view.editor.setEditing(${!!on}); return true; })()`);
    const fire = (expr, type, init = "{}") => ev(`(() => { const e = ${expr}; if (!e) return false; e.dispatchEvent(new MouseEvent(${JSON.stringify(type)}, Object.assign({ bubbles: true, cancelable: true, detail: ${type === "dblclick" ? 2 : 1} }, ${init}))); return true; })()`);

    // A) 읽기 기본 → 한 번 누르면 기호 안 보임, 더블클릭이면 편집·그 줄 # 보임, Esc 읽기, 칩으로 바꾸기
    const READ = "# 읽기 제목\n\n본문 줄입니다\n\n> [!note] 콜아웃\n> 콜아웃 속 글\n\n끝 줄\n";
    await putR([["읽기 시험.md", READ]]);
    check("읽기편집: 있는 노트는 읽기로 열린다", (await openR("읽기 시험.md")) && (await waitFor(`document.querySelector(".cm-editor.cm-reading") && document.querySelector(".cm-content[contenteditable=false]")`, 3000)) && (await chip()) === "읽기", await chip());
    const hR = await rectR(lineEl("읽기 제목"));
    await clickAt(hR.l + 30, hR.y, 1);
    check("읽기편집: 읽기에서 한 번 누르면 기호(#)가 안 보인다", (await ev(`${lineEl("읽기 제목")}?.textContent`)) === "읽기 제목" && (await chip()) === "읽기", await ev(`${lineEl("읽기 제목")}?.textContent`));
    await clickAt(hR.l + 30, hR.y, 2);
    check("읽기편집: 더블클릭하면 편집·그 줄 # 보임", (await waitFor(`document.querySelector(".cm-editor.cm-editing")`, 2000)) && (await chip()) === "편집" && /^# /.test(await ev(`${lineEl("읽기 제목")}?.textContent`)), await ev(`${lineEl("읽기 제목")}?.textContent`));
    await shot("edit-dblclick.png");
    await pressR("Escape"); // 첫 Esc 는 지금 블록 고르기(노션)
    await pressR("Escape");
    check("읽기편집: Esc 면 다시 읽기(블록 고르기 다음 Esc)", (await waitFor(`document.querySelector(".cm-editor.cm-reading")`, 2000)) && (await chip()) === "읽기", JSON.stringify([await chip(), await ev(`document.activeElement && document.activeElement.className`), await ev(`document.querySelector(".cm-editor").className`)]));
    await click(".navbar .edit-chip");
    check("읽기편집: 위 칩 누르면 편집", (await waitFor(`document.querySelector(".cm-editor.cm-editing")`, 2000)) && (await chip()) === "편집");
    await click(".navbar .edit-chip");
    check("읽기편집: 칩 다시 누르면 읽기", (await waitFor(`document.querySelector(".cm-editor.cm-reading")`, 2000)) && (await chip()) === "읽기");
    // 읽기에선 코드 블록 울타리(```) 글이 안 보이고 편집에선 보인다(사용자 2026-11-12 '읽기모드에서도 ''' 같은 편집 첨자가 보일까?')
    await putR([["울타리 읽기.md", "앞 줄\n\n```js\nlet a = 1;\n```\n\n뒤 줄\n"]]);
    const fenceVis = () => ev(`[...document.querySelectorAll(".cm-lp-fence-mark")].map((s) => getComputedStyle(s).visibility).join(",")`);
    await openR("울타리 읽기.md");
    await waitFor(`document.querySelector(".cm-editor.cm-reading .cm-lp-fence-mark")`, 3000);
    check("읽기편집: 읽기에선 코드 블록 울타리 글이 숨는다", (await fenceVis()) === "hidden,hidden", await fenceVis());
    await editing(true);
    check("읽기편집: 편집에선 울타리 글이 보인다", (await waitFor(`document.querySelector(".cm-editor.cm-editing")`, 2000)) && (await fenceVis()) === "visible,visible", await fenceVis());
    await editing(false);
    await openR("읽기 시험.md");
    await waitFor(`document.querySelector(".cm-editor.cm-reading")`, 3000);
    // 콜아웃 속 글: 읽기에서 더블클릭 → 그 자리 편집
    const cR = await rectR(lineEl("콜아웃 속 글"));
    await clickAt(cR.l + Math.min(80, cR.w - 4), cR.y, 2);
    await page("Input.insertText", { text: "더함" });
    await sleep(200);
    check("읽기편집: 콜아웃 속 글을 더블클릭해 그 자리에서 고친다", (await chip()) === "편집" && (await textR()).split("\n").some((l) => l.startsWith("> 콜아웃") && l.includes("더함")), JSON.stringify(await textR()));

    // B-1) DB 표·도식·수식 위젯: 눌러도·화살표로 들어가도 위젯, 원문은 단추로만
    await editing(true);
    const W = "위\n\n```odb\nsource: ''\nview: table\ncolumns: ['@name']\n```\n아래\n\n$$\nx^2 + 1\n$$\n끝";
    await setR(W, W.indexOf("아래"));
    await waitFor(`document.querySelector(".cm-editor .odb-editor-widget .odb-table") && document.querySelector(".cm-editor .cm-lp-math")`, 4000);
    const rawOdb = () => ev(`!!${lineEl("view: table")}`);
    const tb = await rectR(`document.querySelector(".cm-editor .odb-editor-widget .odb-table tbody tr:last-child")`);
    await clickAt(tb.l + 4, tb.t + tb.h - 3, 1);
    check("위젯: DB 표 아래 행을 눌러도 원문이 안 열린다", (await count(".cm-editor .odb-editor-widget")) === 1 && !(await rawOdb()));
    const wb = await rectR(`document.querySelector(".cm-editor .odb-editor-widget")`);
    await clickAt(wb.l + 6, wb.t + wb.h - 2, 1);
    check("위젯: DB 위젯 가장자리를 눌러도 원문이 안 열린다", (await count(".cm-editor .odb-editor-widget")) === 1 && !(await rawOdb()));
    const mb = await rectR(`document.querySelector(".cm-editor .cm-lp-math")`);
    await clickAt(mb.x, mb.y, 1);
    check("위젯: 수식을 눌러도 원문이 안 열린다", (await count(".cm-editor .cm-lp-math")) === 1 && !(await ev(`!!${lineEl("x^2 + 1")}`)));
    await ev(`(() => { const v = ${ER}; v.dispatch({ selection: { anchor: v.state.doc.toString().indexOf("아래") } }); v.focus(); return true; })()`);
    await pressR("ArrowUp");
    await pressR("ArrowUp");
    check("위젯: 화살표로 펜스에 들어가도 위젯 그대로", (await count(".cm-editor .odb-editor-widget")) === 1 && !(await rawOdb()));
    await click(".cm-editor .odb-editor-widget .odb-edit-source");
    check("위젯: '원문 고치기' 단추로는 원문이 열린다", await waitFor(`${lineEl("view: table")}`, 2000));
    await ev(`(() => { const v = ${ER}; v.dispatch({ selection: { anchor: v.state.doc.length } }); v.focus(); return true; })()`);
    check("위젯: 커서가 나가면 다시 위젯", await waitFor(`document.querySelector(".cm-editor .odb-editor-widget") && !(${lineEl("view: table")})`, 2000));
    await click(".cm-editor .cm-lp-math .cm-lp-edit");
    check("위젯: 수식 '원문 고치기' 단추로 원문", await waitFor(`${lineEl("x^2 + 1")}`, 2000));

    // B-2) 그림 붙여넣기·끌어 놓기 → attachments/붙여넣은 그림 …png + ![[…]]
    await setR("그림 앞\n", 5);
    const PNG = `await new Promise((res) => { const c = document.createElement("canvas"); c.width = 80; c.height = 40; const g = c.getContext("2d"); g.fillStyle = "blue"; g.fillRect(0, 0, 80, 40); c.toBlob((b) => res(new File([b], "image.png", { type: "image/png" })), "image/png"); })`;
    await ev(`(async () => { const f = ${PNG}; const dt = new DataTransfer(); dt.items.add(f); document.querySelector(".cm-editor .cm-content").dispatchEvent(new ClipboardEvent("paste", { clipboardData: dt, bubbles: true, cancelable: true })); return true; })()`);
    check("붙여넣기: 그림 붙여넣으면 ![[붙여넣은 그림 …]] 가 들어간다", await waitFor(`${ER}.state.doc.toString().includes("![[붙여넣은 그림 ")`, 5000), JSON.stringify(await textR()));
    const pasted = ((await textR()).match(/!\[\[([^\]|]+)\]\]/) || [])[1] || "";
    const pastedFile = await ev(`(async () => { const n = ${JSON.stringify(pasted)}; const p = n.includes("/") ? n : "attachments/" + n; return (await ${SR}.vault.exists(p)) ? p : null; })()`);
    check("붙여넣기: 노트 옆 attachments 폴더에 png 파일", !!pastedFile && /^attachments\/붙여넣은 그림 \d{14}( \d+)?\.png$/.test(pastedFile), pasted);
    await ev(`(async () => { const f = ${PNG}; const dt = new DataTransfer(); dt.items.add(f); const c = document.querySelector(".cm-editor .cm-content"); const r = c.getBoundingClientRect(); c.dispatchEvent(new DragEvent("drop", { dataTransfer: dt, clientX: r.left + 10, clientY: r.top + 5, bubbles: true, cancelable: true })); return true; })()`);
    check("붙여넣기: 끌어 놓기도 같은 길(그림 둘)", await waitFor(`(${ER}.state.doc.toString().match(/!\\[\\[붙여넣은 그림 /g) || []).length === 2`, 5000), JSON.stringify(await textR()));

    // B-3) 그림: 모서리 끌어 크기 → |N, 정렬 단추 → {.center}, 캡션 더블클릭 → |캡션|N
    const imgName = pasted.split("/").pop();
    await setR(`그림 시험\n\n![[${imgName}]]\n\n끝`, 0);
    check("그림: 실시간 미리보기 그림 카드에 크기 손잡이·정렬 단추", await waitFor(`document.querySelector(".cm-lp-card .nb-img-resize") && document.querySelectorAll(".cm-lp-card .nb-img-align").length === 3`, 4000));
    await ev(`(() => { const g = document.querySelector(".cm-lp-card .nb-img-resize"); const r = g.getBoundingClientRect(); const o = (t, x) => g.dispatchEvent(new PointerEvent(t, { clientX: x, clientY: r.top, pointerId: 7, bubbles: true, cancelable: true })); o("pointerdown", r.left); o("pointermove", r.left + 60); o("pointerup", r.left + 60); return true; })()`);
    check("그림: 모서리를 끌면 ![[그림|너비]] 로 저장", await waitFor(`/!\\[\\[[^\\]]+\\|\\d+\\]\\]/.test(${ER}.state.doc.toString())`, 3000), JSON.stringify(await textR()));
    await waitFor(`document.querySelector('.cm-lp-card .nb-img-align[data-align="center"]')`, 3000);
    await click('.cm-lp-card .nb-img-align[data-align="center"]');
    check("그림: 가운데 정렬 단추 → {.center}", await waitFor(`/\\]\\] \\{\\.center\\}/.test(${ER}.state.doc.toString())`, 3000), JSON.stringify(await textR()));
    await waitFor(`document.querySelector(".cm-lp-card .nb-caption")`, 3000);
    await fire(`document.querySelector(".cm-lp-card .nb-caption")`, "dblclick");
    check("그림: 캡션 더블클릭 → 입력칸", await waitFor(`document.querySelector(".cm-lp-card .nb-caption-input")`, 2000));
    await ev(`(() => { const i = document.querySelector(".cm-lp-card .nb-caption-input"); i.value = "파란 네모"; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true, cancelable: true })); return true; })()`);
    check("그림: 캡션은 ![[그림|캡션|너비]]", await waitFor(`/\\|파란 네모\\|\\d+\\]\\] \\{\\.center\\}/.test(${ER}.state.doc.toString())`, 3000), JSON.stringify(await textR()));
    check("그림: 캡션이 보인다", await waitFor(`document.querySelector(".cm-lp-card .nb-caption")?.textContent === "파란 네모"`, 3000));
    await shot("edit-image.png");
    // 그림 Delete(사용자 2026-10-24 'delete로 지우기'): 그림을 눌러 고르고 Delete → 그림 줄만 지움(파일 그대로) → Ctrl+Z 되돌림
    const imgBefore = await textR();
    await sleep(600); // 편집 기록이 캡션 바꿈과 묶이지 않게
    const ic = await ev(`(() => { const i = document.querySelector(".cm-lp-card.nb-card-image .nb-image-body img"); if (!i) return null; const r = i.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
    if (ic) {
      for (const type of ["mousePressed", "mouseReleased"]) await page("Input.dispatchMouseEvent", { type, x: ic.x, y: ic.y, button: "left", buttons: type === "mousePressed" ? 1 : 0, clickCount: 1 });
    }
    check("그림 Delete: 그림을 누르면 카드가 골라진다", !!ic && await waitFor(`document.querySelector(".cm-lp-card.nb-card-image.is-picked") === document.activeElement`, 2000));
    await shot("edit-image-picked.png");
    const rawKey = async (k, code, vk, m = 0) => {
      await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: m });
      await page("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: m });
      await sleep(200);
    };
    await rawKey("Delete", "Delete", 46);
    check("그림 Delete: Delete = 그림 줄만 지움", (await textR()) === "그림 시험\n\n\n끝", JSON.stringify(await textR()));
    check("그림 Delete: 그림 파일은 그대로", !!pastedFile && await ev(`${SR}.vault.exists(${JSON.stringify(pastedFile || "")})`));
    await rawKey("z", "KeyZ", 90, 2);
    check("그림 Delete: Ctrl+Z 로 그림 줄 되살리기", (await textR()) === imgBefore, JSON.stringify(await textR()));

    // B-4) 마크다운 표: 칸 더블클릭 고치기·Tab 다음 칸·+ 행/열·오른쪽 메뉴 복제·행 끌어 옮기기·원문 단추
    const TB = "표 앞\n\n| 이름 | 값 |\n| --- | --- |\n| 가 | 1 |\n| 나 | 2 |\n\n표 뒤";
    await setR(TB, 0);
    check("표: | 표 | 는 표 위젯으로 보인다", await waitFor(`document.querySelector(".cm-lp-table table.nb-table") && document.querySelectorAll(".cm-lp-table tbody tr").length === 2`, 3000));
    await editing(false);
    const c01 = await rectR(`document.querySelector('.cm-lp-table td[data-r="0"][data-c="1"]')`);
    await clickAt(c01.x, c01.y, 1);
    check("표: 읽기에서 한 번 누르면 칸 입력 안 열림·원문 안 열림", (await count(".cm-lp-table .nb-table-input")) === 0 && (await count(".cm-lp-table")) === 1);
    await clickAt(c01.x, c01.y, 2);
    check("표: 칸 더블클릭 → 칸 입력", await waitFor(`document.querySelector(".cm-lp-table .nb-table-input")`, 2000));
    await ev(`(() => { const i = document.querySelector(".cm-lp-table .nb-table-input"); i.value = "10"; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true })); return true; })()`);
    check("표: Tab → 저장하고 다음 칸(다음 행 첫 칸)", (await waitFor(`${ER}.state.doc.toString().includes("| 가 | 10 |")`, 2000)) && (await waitFor(`/2행 1열/.test(document.querySelector(".cm-lp-table .nb-table-input")?.getAttribute("aria-label") || "")`, 2000)), JSON.stringify(await textR()));
    await ev(`(() => { const i = document.querySelector(".cm-lp-table .nb-table-input"); if (i) i.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); return true; })()`);
    await sleep(150);
    await click(".cm-lp-table .nb-table-add-row");
    check("표: 아래 + → 행 더하기", await waitFor(`${ER}.state.doc.toString().split("\\n").filter((l) => l.startsWith("|")).length === 5`, 2000), JSON.stringify(await textR()));
    await ev(`(() => { const i = document.querySelector(".cm-lp-table .nb-table-input"); if (i) i.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); return true; })()`);
    await sleep(150);
    await click(".cm-lp-table .nb-table-add-col");
    check("표: 오른쪽 + → 열 더하기", await waitFor(`/^\\| 이름 \\| 값 \\|.*\\|$/.test(${ER}.state.doc.toString().split("\\n")[2]) && ${ER}.state.doc.toString().split("\\n")[2].split("|").length === 5`, 2000), JSON.stringify(await textR()));
    await ev(`(() => { const i = document.querySelector(".cm-lp-table .nb-table-input"); if (i) i.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true })); return true; })()`);
    await sleep(150);
    const r0 = await rectR(`document.querySelector(".cm-lp-table tbody tr")`);
    await fire(`document.querySelector(".cm-lp-table tbody tr")`, "contextmenu", `{ clientX: ${Math.round(r0.x)}, clientY: ${Math.round(r0.y)}, button: 2 }`);
    check("표: 행 오른쪽 메뉴(위·아래 넣기·복제·지우기)", await waitFor(`(() => { const t = [...document.querySelectorAll(".menu button")].map((b) => b.textContent); return ["위에 행 넣기", "아래에 행 넣기", "행 복제", "행 지우기"].every((x) => t.some((y) => y.includes(x))); })()`, 2000));
    await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.includes("행 복제")).click()`);
    check("표: 행 복제", await waitFor(`${ER}.state.doc.toString().split("\\n").filter((l) => l.startsWith("| 가 |")).length === 2`, 2000), JSON.stringify(await textR()));
    const order = () => ev(`${ER}.state.doc.toString().split("\\n").filter((l) => l.startsWith("|")).slice(2).map((l) => l.split("|")[1].trim()).join(",")`);
    const before = await order();
    await ev(`(() => { const dt = new DataTransfer(); const rows = () => document.querySelectorAll(".cm-lp-table tbody tr"); rows()[2].querySelector(".nb-row-grip").dispatchEvent(new DragEvent("dragstart", { dataTransfer: dt, bubbles: true })); rows()[0].dispatchEvent(new DragEvent("dragover", { dataTransfer: dt, bubbles: true, cancelable: true })); rows()[0].dispatchEvent(new DragEvent("drop", { dataTransfer: dt, bubbles: true, cancelable: true })); return true; })()`);
    check("표: 행 손잡이 끌어 옮기기", await waitFor(`(${ER}.state.doc.toString().split("\\n").filter((l) => l.startsWith("|")).slice(2).map((l) => l.split("|")[1].trim()).join(",")) === ${JSON.stringify(before.split(",").length > 2 ? [before.split(",")[2], before.split(",")[0], before.split(",")[1], ...before.split(",").slice(3)].join(",") : "")}`, 2000), `${before} → ${await order()}`);
    await shot("edit-table.png");
    await editing(true);
    await click(".cm-lp-table .cm-lp-edit");
    check("표: '표 원문 고치기' 단추로 원문", await waitFor(`${lineEl("| --- |")}`, 2000));

    // B-5) DB 칸: Tab 으로 옆 칸 이어 고치기(실시간 미리보기 DB 표)
    await putR([["탭시험/행 하나.md", "---\n가: 하나\n나: 둘\n---\n본문\n"], ["탭시험/_db.json", "{}\n"]]);
    await setR("```odb\nsource: '탭시험'\nview: table\ncolumns: ['@name', 가, 나]\n```\n끝", 0);
    await ev(`(() => { const v = ${ER}; v.dispatch({ selection: { anchor: v.state.doc.length } }); return true; })()`);
    await waitFor(`document.querySelector('.cm-editor .odb-table button[data-path][data-prop="가"]')`, 4000);
    const naIdx = await ev(`document.querySelector('.cm-editor .odb-table button[data-path][data-prop="나"]').closest("td").cellIndex`);
    await ev(`document.querySelector('.cm-editor .odb-table button[data-path][data-prop="가"]').click()`);
    await waitFor(`document.querySelector(".cm-editor .odb-table .odb-input")`, 2000);
    await ev(`(() => { const i = document.querySelector(".cm-editor .odb-table .odb-input"); i.value = "하나둘"; i.dispatchEvent(new KeyboardEvent("keydown", { key: "Tab", bubbles: true, cancelable: true })); return true; })()`);
    check("DB 칸: Tab → 저장하고 옆 칸 입력", (await waitFor(`${SR}.vault.readText("탭시험/행 하나.md").then((t) => /가: "?하나둘"?/.test(t))`, 4000)) && (await waitFor(`document.querySelector(".cm-editor .odb-table .odb-input")?.closest("td")?.cellIndex === ${Number(naIdx)}`, 3000)), await fileR("탭시험/행 하나.md"));
    await ev(`(() => { const i = document.querySelector(".cm-editor .odb-table .odb-input"); if (i) i.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); return true; })()`);

    // B-6) 끼운 블록 ![[노트#^id]] 더블클릭 → 그 자리 고치기 → 원본 파일에 저장(고쳤을 때만)
    await putR([["끼움원본.md", "원본 문단 ^abc123\n\n다른 문단\n"]]);
    await setR("앞\n\n![[끼움원본#^abc123]]\n\n뒤", 0);
    check("끼움: 블록 카드", await waitFor(`document.querySelector(".cm-lp-card.nb-card-embed .nb-embed-body")?.textContent.includes("원본 문단")`, 4000));
    await fire(`document.querySelector(".cm-lp-card.nb-card-embed .nb-embed-body")`, "dblclick");
    check("끼움: 더블클릭 → 그 자리 입력칸", await waitFor(`document.querySelector(".nb-embed-input")?.value === "원본 문단"`, 3000));
    await click(".nb-embed-cancel");
    await sleep(200);
    check("끼움: 안 고치고 닫으면 원본 그대로", (await fileR("끼움원본.md")) === "원본 문단 ^abc123\n\n다른 문단\n");
    await fire(`document.querySelector(".cm-lp-card.nb-card-embed .nb-embed-body")`, "dblclick");
    await waitFor(`document.querySelector(".nb-embed-input")`, 3000);
    await ev(`(() => { const t = document.querySelector(".nb-embed-input"); t.value = "고친 문단"; t.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
    await click(".nb-embed-save");
    check("끼움: 저장하면 원본 파일 블록이 바뀌고 ^id 유지", await waitFor(`${SR}.vault.readText("끼움원본.md").then((t) => t === "고친 문단 ^abc123\\n\\n다른 문단\\n")`, 4000), await fileR("끼움원본.md"));
    check("끼움: 지금 노트는 그대로", (await textR()) === "앞\n\n![[끼움원본#^abc123]]\n\n뒤");
  }

  // ── 사용자 2026-10-24: 페이지 나무를 파일 탐색기처럼 — Ctrl·Shift 누르기, 사각형 고르기, 키보드, 여러 개 끌어 넣기·복사·Esc, 잘라 붙이기, Ctrl+Z, Delete
  {
    const ST = "window.__odyssey.S";
    const row = (p) => `.page-list .page-row[data-path="${p}"]`;
    const D = "나무시험";
    const P = (n) => `${D}/${n}.md`;
    const put = async (list) => ev(`(async () => { const v = ${ST}.vault; for (const [p, t] of ${JSON.stringify(list)}) { const d = p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : ""; if (d && !(await v.exists(d))) await v.mkdir(d); await v.writeText(p, t); } return true; })()`);
    await put([[P("가"), "가 본문\n"], [P("나"), "나 본문\n"], [P("다"), "다 본문\n"], [P("라"), "라 본문\n"], [P("받는곳"), "받는 곳\n"], [`${D}/폴더/안.md`, "안\n"], ["나무링크.md", `[[${D}/가]] 와 [[${D}/나|나]]\n`]]);
    await ev(`(async () => { ${ST}.ws.open = { ${JSON.stringify(D)}: true }; ${ST}.ws.sort = "name"; await window.__odyssey.refreshFiles(); return true; })()`);
    await click('.side-tabs .ib[data-view="files"]');
    check("나무: 시험 페이지가 보인다", await waitFor(`document.querySelector('${row(P("받는곳"))}') && document.querySelector('${row(D + "/폴더")}')`, 4000));
    await ev(`document.querySelector('${row(P("가"))}').scrollIntoView({ block: "center" })`);
    await sleep(200);
    const rect = (p) => ev(`(() => { const r = document.querySelector('${row(p)}').getBoundingClientRect(); return { l: r.left, t: r.top, w: r.width, h: r.height }; })()`);
    const MOD = { ctrl: 2, shift: 8 };
    const mclick = async (p, mods = []) => {
      const r = await rect(p);
      const x = r.l + 40, y = r.t + r.h / 2, modifiers = mods.reduce((a, m) => a | MOD[m], 0);
      await page("Input.dispatchMouseEvent", { type: "mouseMoved", x, y, modifiers });
      await page("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", buttons: 1, clickCount: 1, modifiers });
      await page("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", buttons: 0, clickCount: 1, modifiers });
      await sleep(150);
    };
    const selected = () => ev(`[...document.querySelectorAll(".page-list .page-row.selected")].map((r) => r.dataset.path).sort().join("|")`);
    const want = (...names) => names.map((n) => (n.includes("/") ? n : P(n))).sort().join("|");
    const exists = (p) => ev(`${ST}.vault.exists(${JSON.stringify(p)})`);
    const waitV = async (expr, ms = 5000) => { // 약속(Promise)을 기다려 참이 될 때까지
      const t0 = Date.now();
      while (Date.now() - t0 < ms) { try { if (await ev(`Promise.resolve(${expr}).then(Boolean)`)) return true; } catch { /* 아직 */ } await sleep(100); }
      return false;
    };
    const tkey = (k, m = {}) => ev(`(() => { const a = document.activeElement; const el = (a && a.closest && a.closest(".page-list .page-row")) || document.querySelector(".page-list .page-row.selected"); if (!el) return false; el.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(k)}, ctrlKey: ${!!m.ctrl}, shiftKey: ${!!m.shift}, bubbles: true, cancelable: true })); return true; })()`);
    // 되돌리기 기록(TS.undo)은 이동·이름 바꾸기가 디스크를 다 고친 '뒤'에 쌓여서, 디스크만 보고 곧바로 Ctrl+Z 를 누르면 부하가 큰 때 기록이 아직 없다('되돌릴 일이 없어요').
    // 빈 기록이면 아무것도 안 되돌리므로 그 안내가 뜨는 동안만 다시 누른다.
    const treeZ = async () => {
      for (let k = 0; k < 30; k++) {
        await ev(`(async()=>{(await import("/toast.js")).toastClear();return true})()`);
        await tkey("z", { ctrl: true });
        await sleep(150);
        if (!(await ev(`[...document.querySelectorAll(".otoast")].some((t) => t.textContent.includes("되돌릴 일이 없어요"))`))) return;
        await sleep(250);
      }
    };
    const focusRow = (p) => ev(`(() => { const r = document.querySelector('${row(p)}'); r && r.focus(); return !!r; })()`);

    // 1) 누르기: 하나(열기 유지) · Ctrl 더하기(열지 않음) · Shift 범위 · Ctrl+Shift 범위 더하기 · 빈 곳 풀기
    await mclick(P("가"));
    check("나무: 그냥 누르면 하나 고르고 연다", (await waitFor(`${ST}.view && ${ST}.view.path === ${JSON.stringify(P("가"))}`, 4000)) && (await selected()) === want("가"), await selected());
    await mclick(P("다"), ["ctrl"]);
    check("나무: Ctrl+누르기 = 더하기, 열지 않음, 개수 표시", (await selected()) === want("가", "다") && (await ev(`${ST}.view.path`)) === P("가") && (await ev(`document.querySelector(".page-tree .tree-count").textContent`)) === "2개 고름", await selected());
    await mclick(P("가"), ["ctrl"]);
    check("나무: Ctrl+누르기 다시 = 빼기", (await selected()) === want("다"));
    await mclick(P("나"));
    await mclick(P("라"), ["shift"]);
    check("나무: Shift+누르기 = 기준(나)부터 범위", (await selected()) === want("나", "다", "라"), await selected());
    await mclick(P("가"));
    await mclick(P("다"), ["ctrl"]);
    await mclick(P("받는곳"), ["ctrl", "shift"]);
    check("나무: Ctrl+Shift+누르기 = 범위 더하기(가 유지 + 다~받는곳)", (await selected()) === want("가", "다", "라", "받는곳"), await selected());
    await shot("tree-multi-select.png");
    const bodyR = await ev(`(() => { const r = document.querySelector(".tree-body").getBoundingClientRect(); return { l: r.left, t: r.top, w: r.width, h: r.height }; })()`);
    const ga = await rect(P("가")), da = await rect(P("다")), bat = await rect(P("받는곳"));
    const lx = bodyR.l + 3;
    await page("Input.dispatchMouseEvent", { type: "mousePressed", x: lx, y: ga.t + 4, button: "left", buttons: 1, clickCount: 1 });
    await page("Input.dispatchMouseEvent", { type: "mouseReleased", x: lx, y: ga.t + 4, button: "left", buttons: 0, clickCount: 1 });
    await sleep(150);
    check("나무: 빈 곳 누르기 = 고름 풀기", (await selected()) === "" && (await ev(`document.querySelector(".page-tree .tree-count").textContent`)) === "");

    // 2) 사각형(올가미) 고르기, Ctrl 이면 더하기
    const lasso = async (y1, y2, mods = []) => {
      const modifiers = mods.reduce((a, m) => a | MOD[m], 0);
      await page("Input.dispatchMouseEvent", { type: "mousePressed", x: lx, y: y1, button: "left", buttons: 1, clickCount: 1, modifiers });
      for (let i = 1; i <= 4; i++) await page("Input.dispatchMouseEvent", { type: "mouseMoved", x: lx + i * 25, y: y1 + ((y2 - y1) * i) / 4, button: "left", buttons: 1, modifiers });
      const shown = await ev(`!!document.querySelector(".tree-body .tree-marquee")`);
      await page("Input.dispatchMouseEvent", { type: "mouseReleased", x: lx + 100, y: y2, button: "left", buttons: 0, clickCount: 1, modifiers });
      await sleep(150);
      return shown;
    };
    const boxShown = await lasso(ga.t + 4, da.t + da.h / 2);
    check("나무: 빈 곳에서 끌면 사각형으로 고른다(가·나·다)", boxShown && (await selected()) === want("가", "나", "다") && !(await ev(`!!document.querySelector(".tree-marquee")`)), await selected());
    await lasso(bat.t + 4, bat.t + bat.h - 4, ["ctrl"]);
    check("나무: Ctrl+사각형 = 더하기", (await selected()) === want("가", "나", "다", "받는곳"), await selected());

    // 3) 키보드: Shift+아래 범위 · Ctrl+아래 초점만 · Ctrl+Space · Home/End · Ctrl+A · 글자 찾기 · 왼쪽 접기
    await mclick(P("가"));
    await focusRow(P("가"));
    await tkey("ArrowDown", { shift: true }); await tkey("ArrowDown", { shift: true });
    check("나무: Shift+아래 = 범위", (await selected()) === want("가", "나", "다"), await selected());
    await tkey("ArrowDown", { ctrl: true });
    const focusedPath = () => ev(`document.activeElement && document.activeElement.dataset ? document.activeElement.dataset.path : null`);
    check("나무: Ctrl+아래 = 초점만 옮김", (await focusedPath()) === P("라") && (await selected()) === want("가", "나", "다"));
    await tkey(" ", { ctrl: true });
    check("나무: Ctrl+Space = 초점 줄 더하기", (await selected()) === want("가", "나", "다", "라"));
    await tkey("ArrowUp");
    check("나무: 그냥 위 = 하나만", (await selected()) === want("다") && (await focusedPath()) === P("다"));
    await tkey("받");
    check("나무: 글자를 치면 그 글자로 시작하는 줄로", (await focusedPath()) === P("받는곳") && (await selected()) === want("받는곳"), String(await focusedPath()));
    await tkey("a", { ctrl: true });
    const visible = await ev(`document.querySelectorAll(".page-list .page-row").length`);
    check("나무: Ctrl+A = 보이는 줄 모두", (await ev(`document.querySelectorAll(".page-list .page-row.selected").length`)) === visible && visible >= 7);
    await tkey("Home");
    check("나무: Home = 맨 위 하나", (await ev(`document.querySelectorAll(".page-list .page-row.selected").length`)) === 1 && (await focusedPath()) === (await ev(`document.querySelector(".page-list .page-row").dataset.path`)));
    await focusRow(D + "/폴더");
    await tkey("ArrowRight");
    check("나무: 오른쪽 = 펴기", await waitFor(`document.querySelector('${row(D + "/폴더/안.md")}')`, 3000));
    await focusRow(D + "/폴더/안.md");
    await tkey("ArrowLeft");
    check("나무: 왼쪽(하위에서) = 위 폴더로", (await focusedPath()) === D + "/폴더");
    await tkey("ArrowLeft");
    check("나무: 왼쪽(펼친 폴더) = 접기", await waitFor(`!document.querySelector('${row(D + "/폴더/안.md")}')`, 3000));

    // 4) 여러 개 끌어 넣기 — Esc(끌기 취소) 먼저, 그다음 놓기
    await mclick(P("가")); await mclick(P("나"), ["ctrl"]);
    const drag = (src, tgt, { drop = true, ctrl = false } = {}) => ev(`(() => {
      const s = document.querySelector('${row("SRC")}'.replace("SRC", ${JSON.stringify(src)})), t = document.querySelector('${row("TGT")}'.replace("TGT", ${JSON.stringify(tgt)}));
      if (!s || !t) return "no-el";
      const dt = new DataTransfer();
      s.dispatchEvent(new DragEvent("dragstart", { bubbles: true, cancelable: true, dataTransfer: dt }));
      const r = t.getBoundingClientRect();
      const o = { bubbles: true, cancelable: true, dataTransfer: dt, clientX: r.left + 40, clientY: r.top + r.height / 2, ctrlKey: ${ctrl} };
      t.dispatchEvent(new DragEvent("dragover", o));
      const mark = t.classList.contains("drop") ? "inside" : "";
      if (${drop}) t.dispatchEvent(new DragEvent("drop", o));
      s.dispatchEvent(new DragEvent("dragend", { bubbles: true, dataTransfer: dt }));
      return mark + (document.querySelector(".tree-body .drop, .tree-body .drop-before, .tree-body .drop-after") ? "+left" : "");
    })()`);
    const canceled = await drag(P("가"), P("받는곳"), { drop: false });
    check("나무: 끌 때 놓을 자리 표시, Esc(끌기 취소) 하면 표시가 지워지고 그대로", canceled === "inside" && (await exists(P("가"))) && (await exists(P("나"))), canceled);
    const mark = await drag(P("가"), P("받는곳"));
    check("나무: 고른 둘을 끌어 다른 페이지 안에 넣는다", mark === "inside" && (await waitV(`${ST}.vault.exists(${JSON.stringify(D + "/받는곳/가.md")}).then(async (a) => a && await ${ST}.vault.exists(${JSON.stringify(D + "/받는곳/나.md")}))`, 6000)) && !(await exists(P("가"))) && !(await exists(P("나"))), mark);
    const linkText = () => ev(`${ST}.vault.readText("나무링크.md")`);
    check("나무: 옮기면 [[링크]] 도 고친다", (await linkText()).includes(`${D}/받는곳/가]]`) && (await linkText()).includes(`${D}/받는곳/나|나]]`), await linkText());
    check("나무: 옮긴 둘이 고른 채로 보인다", await waitFor(`[...document.querySelectorAll(".page-list .page-row.selected")].map((r) => r.dataset.path).sort().join("|") === ${JSON.stringify([D + "/받는곳/가.md", D + "/받는곳/나.md"].sort().join("|"))}`, 3000), await selected());
    await shot("tree-drag-into.png");
    await mclick(P("다"));
    await drag(P("다"), P("받는곳"), { ctrl: true });
    check("나무: Ctrl 누르고 끌면 복사", (await waitV(`${ST}.vault.exists(${JSON.stringify(D + "/받는곳/다.md")})`, 6000)) && (await exists(P("다"))));

    // 5) Ctrl+Z: 복사 되돌리기 → 옮기기 되돌리기(링크도 원래대로)
    await focusRow(P("다"));
    await treeZ();
    check("나무: Ctrl+Z = 복사 되돌리기(만든 것은 휴지통으로)", await waitV(`${ST}.vault.exists(${JSON.stringify(D + "/받는곳/다.md")}).then((a) => !a)`, 6000));
    await focusRow(P("다"));
    await treeZ();
    check("나무: Ctrl+Z = 옮기기 되돌리기", (await waitV(`${ST}.vault.exists(${JSON.stringify(P("가"))}).then(async (a) => a && await ${ST}.vault.exists(${JSON.stringify(P("나"))}))`, 6000)) && !(await exists(D + "/받는곳/가.md")));
    check("나무: 되돌리면 링크도 원래대로", (await linkText()) === `[[${D}/가]] 와 [[${D}/나|나]]\n`, await linkText());

    // 6) Delete: 확인 창(Enter 로는 안 지움) → 휴지통 → Ctrl+Z 로 되살리기
    await waitFor(`document.querySelector('${row(P("가"))}')`, 3000);
    await mclick(P("가")); await mclick(P("나"), ["ctrl"]);
    await focusRow(P("나"));
    await tkey("Delete");
    check("나무: Delete = 확인 창(고른 2개)", await waitFor(`document.querySelector(".dialog .btn.danger") && document.querySelector(".dialog-body").textContent.includes("2개")`, 3000));
    await key("Enter");
    await sleep(200);
    check("나무: 지우기 확인은 Enter 기본값이 없다", (await ev(`!!document.querySelector(".dialog .btn.danger")`)) && (await exists(P("가"))));
    await click(".dialog .btn.danger");
    check("나무: 휴지통(.trash)으로 옮긴다", (await waitV(`${ST}.vault.exists(${JSON.stringify(P("가"))}).then((a) => !a)`, 5000)) && (await exists(".trash/가.md")) && (await exists(".trash/나.md")));
    await focusRow(P("다"));
    await treeZ();
    check("나무: Ctrl+Z = 휴지통에서 되살리기", await waitV(`${ST}.vault.exists(${JSON.stringify(P("가"))}).then(async (a) => a && await ${ST}.vault.exists(${JSON.stringify(P("나"))}))`, 5000));

    // 7) Ctrl+X → 폴더 고르고 Ctrl+V = 옮기기, F2 이름 바꾸기 → Ctrl+Z
    await waitFor(`document.querySelector('${row(P("라"))}')`, 3000);
    await mclick(P("라"));
    await focusRow(P("라"));
    await tkey("x", { ctrl: true });
    check("나무: Ctrl+X = 잘라 둔 줄은 흐리게", await ev(`document.querySelector('${row(P("라"))}').classList.contains("cut")`));
    await ev(`(() => { ${ST}.ws.open[${JSON.stringify(D + "/폴더")}] = false; return true; })()`);
    await mclick(D + "/폴더");
    await focusRow(D + "/폴더");
    await tkey("v", { ctrl: true });
    check("나무: Ctrl+V = 고른 폴더 안으로 옮기기", await waitV(`${ST}.vault.exists(${JSON.stringify(D + "/폴더/라.md")})`, 5000));
    await waitFor(`document.querySelector('${row(P("다"))}')`, 3000);
    await mclick(P("다"));
    await focusRow(P("다"));
    await tkey("F2");
    check("나무: F2 = 이름 바꾸기 창", await waitFor(`document.querySelector(".dialog input")`, 3000));
    await ev(`(() => { const i = document.querySelector(".dialog input"); i.value = "다다"; return true; })()`);
    await click(".dialog .btn.primary");
    check("나무: 이름이 바뀐다", await waitV(`${ST}.vault.exists(${JSON.stringify(P("다다"))})`, 5000));
    await waitFor(`document.querySelector('${row(P("다다"))}')`, 3000);
    await focusRow(P("다다"));
    await treeZ();
    check("나무: Ctrl+Z = 이름 바꾸기 되돌리기", await waitV(`${ST}.vault.exists(${JSON.stringify(P("다"))})`, 5000));

    // 8) 우클릭 메뉴가 고른 여러 개에 함께
    await waitFor(`document.querySelector('${row(P("가"))}')`, 3000);
    await mclick(P("가")); await mclick(P("나"), ["ctrl"]);
    const nr = await rect(P("나"));
    await page("Input.dispatchMouseEvent", { type: "mousePressed", x: nr.l + 40, y: nr.t + nr.h / 2, button: "right", buttons: 2, clickCount: 1 });
    await page("Input.dispatchMouseEvent", { type: "mouseReleased", x: nr.l + 40, y: nr.t + nr.h / 2, button: "right", buttons: 0, clickCount: 1 });
    const menuText = () => ev(`document.querySelector(".menu") ? document.querySelector(".menu").textContent : ""`);
    check("나무: 우클릭 = 고른 2개 메뉴(옆 칸에 열기·복제·옮기기·휴지통)", await waitFor(`document.querySelector(".menu .menu-head")?.textContent === "2개 고름"`, 3000) && /옆 칸에 열기 \(2개\)/.test(await menuText()) && /복제/.test(await menuText()) && /옮기기…/.test(await menuText()) && /휴지통으로 \(2개\)/.test(await menuText()), await menuText());
    await shot("tree-context-multi.png");
    await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.startsWith("복제"))?.click()`);
    check("나무: 메뉴 '복제' = 고른 둘을 같은 자리에 하나씩 더", await waitV(`${ST}.vault.exists(${JSON.stringify(P("가 1"))}).then(async (a) => a && await ${ST}.vault.exists(${JSON.stringify(P("나 1"))}))`, 5000));
  }

  // ── 사용자 2026-10-24: 페이지 목록 직접 순서 — 정렬 메뉴·줄 사이 놓기(안내 창)·여러 개·다른 폴더에서·Alt+↑↓·Ctrl+Z·새 페이지 자리·이름 바꿔도 유지·다시 열어 유지
  {
    const ST = "window.__odyssey.S";
    const D = "순서시험";
    const row = (p) => `.page-list .page-row[data-path="${p}"]`;
    const P = (n) => `${D}/${n}.md`;
    await ev(`(async () => { const v = ${ST}.vault; if (!(await v.exists(${JSON.stringify(D)}))) await v.mkdir(${JSON.stringify(D)}); if (!(await v.exists(${JSON.stringify(D + "/다른")}))) await v.mkdir(${JSON.stringify(D + "/다른")});
      for (const n of ["가", "나", "다", "라"]) await v.writeText(${JSON.stringify(D)} + "/" + n + ".md", n + " 본문\\n");
      await v.writeText(${JSON.stringify(D + "/다른/안.md")}, "안\\n");
      ${ST}.ws.open = { ${JSON.stringify(D)}: true, ${JSON.stringify(D + "/다른")}: true }; ${ST}.ws.sort = "name"; await window.__odyssey.refreshFiles(); return true; })()`);
    await click('.side-tabs .ib[data-view="files"]');
    await waitFor(`document.querySelector('${row(P("라"))}')`, 4000);
    await ev(`document.querySelector('${row(P("가"))}').scrollIntoView({ block: "center" })`);
    const seq = () => ev(`[...document.querySelectorAll(".page-list .page-row")].map((r) => r.dataset.path).filter((p) => p.startsWith(${JSON.stringify(D + "/")}) && p.split("/").length === 2).map((p) => p.slice(${D.length + 1}).replace(/\\.md$/, "")).join(",")`);
    const dragAt = (src, tgt, frac, { ctrl = false } = {}) => ev(`(() => {
      const s = document.querySelector(${JSON.stringify(row(src))}), t = document.querySelector(${JSON.stringify(row(tgt))});
      if (!s || !t) return "no-el";
      const dt = new DataTransfer();
      s.dispatchEvent(new DragEvent("dragstart", { bubbles: true, cancelable: true, dataTransfer: dt }));
      const r = t.getBoundingClientRect();
      const o = { bubbles: true, cancelable: true, dataTransfer: dt, clientX: r.left + 40, clientY: r.top + r.height * ${frac}, ctrlKey: ${ctrl} };
      t.dispatchEvent(new DragEvent("dragover", o));
      const mark = t.classList.contains("drop-before") ? "before" : t.classList.contains("drop-after") ? "after" : t.classList.contains("drop") ? "inside" : "";
      t.dispatchEvent(new DragEvent("drop", o));
      s.dispatchEvent(new DragEvent("dragend", { bubbles: true, dataTransfer: dt }));
      return mark;
    })()`);
    const okey = (p, k, m = {}) => ev(`(() => { const el = document.querySelector(${JSON.stringify(row(p))}); if (!el) return false; el.focus(); el.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(k)}, altKey: ${!!m.alt}, ctrlKey: ${!!m.ctrl}, shiftKey: ${!!m.shift}, bubbles: true, cancelable: true })); return true; })()`);
    const pick = (p, ctrl = false) => ev(`(() => { const el = document.querySelector(${JSON.stringify(row(p))}); if (!el) return false; el.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, ctrlKey: ${ctrl} })); return true; })()`);
    const seqIs = async (want) => { for (let i = 0; i < 50; i++) { if ((await seq()) === want) return true; await sleep(100); } return false; };
    const orderJson = () => ev(`${ST}.vault.readText(".odyssey/order.json").then((t) => JSON.parse(t).folders[${JSON.stringify(D)}] || null).catch(() => null)`);

    check("순서: 처음은 이름순(폴더 먼저)", (await seq()) === "다른,가,나,다,라", await seq());
    // 1) 이름순에서 줄 사이에 놓으면 안내 창 — 취소하면 그대로
    const m0 = await dragAt(P("라"), P("가"), 0.1);
    check("순서: 이름순에서 줄 위 ¼ 에 놓으면 '직접 순서로 바꾸기' 안내 창", m0 === "before" && (await waitFor(`document.querySelector(".dialog") && document.querySelector(".dialog").textContent.includes("직접 순서로")`, 3000)), m0);
    await shot("order-ask.png");
    await ev(`[...document.querySelectorAll(".dialog .btn")].find((b) => b.textContent.trim() === "취소")?.click()`);
    await sleep(300);
    check("순서: 안내 창 취소 = 그대로(이름순)", (await seq()) === "다른,가,나,다,라" && (await ev(`${ST}.ws.sort`)) === "name", await seq());
    // 2) 다시 놓고 '직접 순서로' → 라 가 가 앞에
    await dragAt(P("라"), P("가"), 0.1);
    await waitFor(`document.querySelector(".dialog .btn.primary")`, 3000);
    await click(".dialog .btn.primary");
    check("순서: '직접 순서로' 고르면 정렬이 바뀌고 놓은 자리에", (await waitFor(`${ST}.ws.sort === "manual"`, 3000)) && (await seqIs("다른,라,가,나,다")), await seq());
    check("순서: .odyssey/order.json 에 폴더별 목록으로 저장(노트 파일은 그대로)", JSON.stringify(await orderJson()) === JSON.stringify(["다른", "라.md", "가.md", "나.md", "다.md"]) && (await ev(`${ST}.vault.readText(${JSON.stringify(P("가"))})`)) === "가 본문\n", JSON.stringify(await orderJson()));
    // 정렬 메뉴에 '직접 순서' 가 골라져 있다
    await click('.side-body > .tool-row .ib[aria-label="정렬"]');
    check("순서: 정렬 메뉴에 '직접 순서' (골라짐)", await waitFor(`[...document.querySelectorAll(".menu button")].some((b) => b.textContent.includes("직접 순서") && b.classList.contains("checked"))`, 2000));
    await shot("order-sort-menu.png");
    await key("Escape");
    // 3) 직접 순서에서는 묻지 않고 바로: 줄 아래 ¼ = 뒤
    const m1 = await dragAt(P("가"), P("다"), 0.9);
    check("순서: 줄 아래 ¼ 에 놓으면 그 뒤로(안내 창 없음)", m1 === "after" && (await seqIs("다른,라,나,다,가")) && !(await ev(`!!document.querySelector(".dialog")`)), `${m1} ${await seq()}`);
    // 4) 여러 개 끌기(보이는 순서 그대로)
    await pick(P("나")); await pick(P("다"), true);
    await dragAt(P("나"), P("라"), 0.1);
    check("순서: 고른 둘을 한꺼번에 라 앞으로", await seqIs("다른,나,다,라,가"), await seq());
    // 5) 다른 폴더에서 끌어 줄 사이 = 옮기고 그 자리에
    await pick(D + "/다른/안.md");
    await dragAt(D + "/다른/안.md", P("가"), 0.1);
    check("순서: 다른 폴더의 페이지를 줄 사이에 놓으면 옮기고 그 자리에", await seqIs("다른,나,다,라,안,가") && (await ev(`${ST}.vault.exists(${JSON.stringify(P("안"))})`)), await seq());
    // 6) Alt+↑ 한 칸, Ctrl+Z 되돌리기
    await pick(P("가"));
    await okey(P("가"), "ArrowUp", { alt: true });
    check("순서: Alt+↑ = 한 칸 위", await seqIs("다른,나,다,라,가,안"), await seq());
    await okey(P("가"), "ArrowDown", { alt: true });
    check("순서: Alt+↓ = 한 칸 아래", await seqIs("다른,나,다,라,안,가"), await seq());
    await okey(P("가"), "z", { ctrl: true });
    check("순서: Ctrl+Z = 순서 바꾸기 되돌리기", await seqIs("다른,나,다,라,가,안"), await seq());
    // 7) 이름 바꿔도 자리 유지(F2)
    await pick(P("라"));
    await okey(P("라"), "F2");
    await waitFor(`document.querySelector(".dialog input")`, 3000);
    await ev(`(() => { const i = document.querySelector(".dialog input"); i.value = "라라"; return true; })()`);
    await click(".dialog .btn.primary");
    check("순서: 이름을 바꿔도 그 자리 그대로", await seqIs("다른,나,다,라라,가,안"), await seq());
    // 8) Ctrl+N 은 지금 폴더가 아니라 볼트 맨 위(사용자 2026-12-17), 우클릭 '새 노트'는 누른 페이지 바로 아래
    await ev(`window.__odyssey.openFile(${JSON.stringify(P("나"))})`);
    await waitFor(`${ST}.view && ${ST}.view.path === ${JSON.stringify(P("나"))}`, 3000);
    await key("n", { ctrl: true });
    check("순서: Ctrl+N 새 노트는 볼트 맨 위, 폴더 순서는 그대로", await waitFor(`/^제목 없음[^/]*$/.test(${ST}.view.path)`, 3000) && await seqIs("다른,나,다,라라,가,안"), `${await ev(`${ST}.view.path`)} ${await seq()}`);
    await ev(`(() => { const r = document.querySelector('${row(P("나"))}'); const b = r.getBoundingClientRect(); r.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: b.left + 10, clientY: b.top + 5 })); [...document.querySelectorAll(".menu button")].find((x) => x.textContent.trim() === "새 노트").click(); })()`);
    check("순서: 우클릭 '새 노트'는 누른 페이지 바로 아래", await seqIs("다른,나,제목 없음,다,라라,가,안"), await seq());
    await shot("order-manual.png");
    // 9) 다시 열어도 유지(새로 고침 → 같은 볼트)
    const keep = await seq();
    await sleep(1200); // 배치(workspace.json) 저장 대기
    await page("Page.reload", { ignoreCache: true });
    await waitFor(`window.__odyssey && window.__odyssey.S && window.__odyssey.S.vault && document.querySelector(".shell")`, 10000);
    await sleep(500);
    await click('.side-tabs .ib[data-view="files"]');
    await waitFor(`document.querySelector('${row(P("가"))}')`, 5000);
    check("순서: 다시 열어도 직접 순서 그대로", (await ev(`${ST}.ws.sort`)) === "manual" && (await seq()) === keep, `${await ev(`${ST}.ws.sort`)} ${await seq()}`);
    await ev(`document.querySelector('${row(P("가"))}').scrollIntoView({ block: "center" })`);
    await shot("order-reopened.png");
  }

  // ── 노트 속성 칸·속성 표 열(web/js/props, 사용자 2026-10-24 "노트 속성도 간편하게 추가" · "얘도 원문 고치기로 들어가면 쓰기가 어려우니까")
  {
    const SQ = "window.__odyssey.S", DQ = "속성시험";
    const PN = `${DQ}/속성 노트.md`, PE = `${DQ}/빈 노트.md`, PO = `${DQ}/다른 노트.md`, PL = `${DQ}/링크 대상.md`;
    const putQ = (list) => ev(`(async () => { const v = ${SQ}.vault; for (const [p, t] of ${JSON.stringify(list)}) { const d = p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : ""; if (d && !(await v.exists(d))) await v.mkdir(d); await v.writeText(p, t); ${SQ}.index.addFile({ path: p, kind: "file", mtime: Date.now(), size: t.length }); ${SQ}.index.setNote(p, t); } await window.__odyssey.refreshFiles(); return true; })()`);
    const fileQ = (p) => ev(`${SQ}.vault.readText(${JSON.stringify(p)}).catch(() => null)`);
    const docQ = () => ev(`${SQ}.docs.get(${SQ}.view.path).text`);
    const waitDoc = (cond, ms = 3000) => waitFor(`((t) => ${cond})(${SQ}.docs.get(${SQ}.view.path).text)`, ms);
    const openQ = async (p) => { await ev(`window.__odyssey.openFile(${JSON.stringify(p)}).then(() => true)`); return waitFor(`${SQ}.view && ${SQ}.view.path === ${JSON.stringify(p)} && document.querySelector(".page.has-props .props")`, 5000); };
    const row = (k) => `.props .props-row[data-key="${k}"]`;
    // 입력 칸에 글 넣기(초점 → 값 → input 이벤트)
    const typeIn = (sel, v) => ev(`(() => { const i = document.querySelector(${JSON.stringify(sel)}); if (!i) return false; i.focus(); i.value = ${JSON.stringify(v)}; i.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
    const keyAt = (sel, k, mods = {}) => ev(`(() => { const i = ${sel.startsWith("document") ? sel : `document.querySelector(${JSON.stringify(sel)})`}; if (!i) return false; i.dispatchEvent(new KeyboardEvent("keydown", { key: ${JSON.stringify(k)}, ctrlKey: ${!!mods.ctrl}, altKey: ${!!mods.alt}, shiftKey: ${!!mods.shift}, bubbles: true, cancelable: true })); return true; })()`);
    const menuPick = (re) => ev(`(() => { const b = [...document.querySelectorAll(".menu button")].find((x) => ${re}.test(x.textContent)); if (!b) return false; b.click(); return true; })()`);
    const N0 = "---\n# 주석은 그대로\ntitle: '처음 제목'\ntags:\n  - 가\n상태: 진행\n점수: 3\n---\n본문 한 줄\n";
    await putQ([[PN, N0], [PE, "그냥 본문\n"], [PO, "---\n마감: 2026-10-30\n완료: false\n분류: [일, 집]\n---\n다른 노트\n"], [PL, "링크 대상 본문\n"]]);
    check("속성: .odyssey/types.json 은 처음엔 없음", !(await ev(`${SQ}.vault.exists(".odyssey/types.json")`)));
    check("속성: 노트 맨 위 속성 칸(줄 넷, 이름·종류·값)", await openQ(PN) && await waitFor(`document.querySelectorAll(".props .props-row").length === 4 && document.querySelector('${row("tags")}').dataset.type === "tags" && document.querySelector('${row("점수")}').dataset.type === "number"`, 3000), String(await count(".props .props-row")));
    check("속성: 편집기 안 옛 속성 위젯은 숨김(원문 보기는 그대로)", (await css(".cm-lp-props", "display")) === "none" || (await count(".cm-lp-props")) === 0);
    await sleep(900);
    check("속성: 노트를 여는 것만으로 파일·종류 기록을 바꾸지 않음", (await fileQ(PN)) === N0 && !(await ev(`${SQ}.vault.exists(".odyssey/types.json")`)));
    await shot("props-note-dark.png");

    // 1) '+ 속성 추가' → 볼트 이름 자동 완성(마감 = 날짜) → Enter 로 바로 추가, 날짜 고르기
    await click(".props .props-add");
    check("속성: '+ 속성 추가' → 이름 칸", await waitFor(`document.activeElement && document.activeElement.matches(".props-add-name")`, 2000));
    await typeIn(".props-add-name", "마");
    check("속성: 이름 자동 완성(볼트에서 쓰는 이름·종류)", await waitFor(`[...document.querySelectorAll(".props-suggest .props-suggest-item")].some((x) => x.textContent.includes("마감") && x.textContent.includes("날짜"))`, 2000));
    await shot("props-add-suggest-dark.png");
    await keyAt("document.activeElement", "Enter");
    check("속성: 고른 이름은 그 종류(날짜)로 바로 추가 + 값 칸에 초점", await waitFor(`document.querySelector('${row("마감")}')?.dataset.type === "date" && document.activeElement?.matches?.('${row("마감")} .pv-date')`, 3000) && await waitDoc(`t.includes("점수: 3\\n마감:\\n---")`), JSON.stringify(await docQ()) + " | " + await ev(`[...document.querySelectorAll(".props .props-row")].map((r) => r.dataset.key + ":" + r.dataset.type).join(",") + " act=" + (document.activeElement && document.activeElement.className) + " add=" + !!document.querySelector(".props-add-row")`));
    await ev(`(() => { const d = document.querySelector('${row("마감")} .pv-date'); d.value = "2026-11-01"; d.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
    check("속성: 날짜 고르기 → 머리말에 날짜", await waitDoc(`t.includes("마감: 2026-11-01\\n")`), JSON.stringify(await docQ()) + " " + await ev(`(() => { const d = document.querySelector('${row("마감")} .pv-date'); return d ? d.type + "=" + d.value : "없음"; })()`));

    // 2) Ctrl+; → 새 이름 + 종류(체크) → 체크 상자
    await ev(`document.activeElement && document.activeElement.blur()`);
    await key(";", { ctrl: true });
    check("속성: Ctrl+; 로 추가 줄", await waitFor(`document.activeElement?.matches?.(".props-add-name")`, 2000));
    await typeIn(".props-add-name", "중요");
    await keyAt(".props-add-name", "Enter");
    check("속성: 처음 보는 이름은 종류 고르기로", await waitFor(`document.activeElement?.matches?.(".props-add-type")`, 2000));
    await ev(`(() => { const s = document.querySelector(".props-add-type"); s.value = "checkbox"; s.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
    await keyAt(".props-add-type", "Enter");
    check("속성: 체크 종류 추가 → '중요: false' + 종류 기록(.odyssey/types.json)", await waitFor(`document.querySelector('${row("중요")} .pv-check')`, 3000) && await waitDoc(`t.includes("중요: false\\n")`) && await waitFor(`${SQ}.vault.readText(".odyssey/types.json").then((t) => JSON.parse(t).types["중요"] === "checkbox")`, 3000));
    await click(`${row("중요")} .pv-check`);
    check("속성: 체크 상자 → true", await waitDoc(`t.includes("중요: true\\n")`));

    // 3) 태그 칩: Enter 로 더하기, × 로 빼기(주석·다른 줄 그대로)
    await typeIn(`${row("tags")} .pv-chip-input`, "나");
    await keyAt(`${row("tags")} .pv-chip-input`, "Enter");
    check("속성: 태그 칩 Enter 더하기(블록 목록 모양 유지)", await waitDoc(`t.includes("tags:\\n  - 가\\n  - 나\\n상태")`) && await waitFor(`document.querySelectorAll('${row("tags")} .pv-chip').length === 2`, 2000));
    await click(`${row("tags")} .pv-chip-x`);
    check("속성: 칩 × 빼기", await waitDoc(`t.includes("tags:\\n  - 나\\n상태")`));

    // 4) 링크: [[ 자동 완성
    await key(";", { ctrl: true });
    await waitFor(`document.activeElement?.matches?.(".props-add-name")`, 2000);
    await typeIn(".props-add-name", "관련");
    await keyAt(".props-add-name", "Enter");
    await waitFor(`document.activeElement?.matches?.(".props-add-type")`, 2000);
    await ev(`(() => { const s = document.querySelector(".props-add-type"); s.value = "link"; s.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
    await keyAt(".props-add-type", "Enter");
    await waitFor(`document.querySelector('${row("관련")} .pv-input')`, 3000);
    await typeIn(`${row("관련")} .pv-input`, "[[링크");
    check("속성: 링크 칸 [[ 노트 자동 완성", await waitFor(`[...document.querySelectorAll(".props-suggest .props-suggest-item")].some((x) => x.textContent.includes("링크 대상"))`, 2000));
    await keyAt(`${row("관련")} .pv-input`, "Enter"); // 자동 완성 고르기
    await keyAt(`${row("관련")} .pv-input`, "Enter"); // 저장
    check("속성: 링크 값 저장(따옴표로 감쌈)", await waitDoc(`/관련: "\\[\\[링크 대상\\]\\]"/.test(t)`), await docQ());

    // 5) 이름 바꾸기·종류 바꾸기(메뉴)·지우기·되돌리기
    await click(`${row("상태")} .props-name`);
    await waitFor(`document.querySelector(".props-name-input")`, 2000);
    await ev(`(() => { const i = document.querySelector(".props-name-input"); i.value = "진행 상태"; return true; })()`);
    await keyAt(".props-name-input", "Enter");
    check("속성: 이름 바꾸기(값·자리 그대로)", await waitDoc(`t.includes("  - 나\\n진행 상태: 진행\\n점수: 3")`), await docQ());
    await click(`${row("점수")} .props-type`);
    check("속성: 종류 메뉴(8종)", await waitFor(`document.querySelectorAll(".menu button").length >= 8`, 2000));
    await shot("props-type-menu-dark.png");
    await menuPick("/텍스트/");
    check("속성: 종류 바꾸기 → 볼트 기록만(노트 값 그대로) + 경고 표시", await waitFor(`document.querySelector('${row("점수")}')?.dataset.type === "text"`, 3000) && await waitFor(`${SQ}.vault.readText(".odyssey/types.json").then((t) => JSON.parse(t).types["점수"] === "text")`, 3000) && (await sleep(500), await waitDoc(`t.includes("점수: 3\\n") && !t.includes('"3"')`)) && await waitFor(`!!document.querySelector('${row("점수")} .pv.is-mismatch .pv-warn')`, 2000), await docQ());
    await shot("props-type-warn-dark.png");
    const beforeDel = await docQ();
    await ev(`(() => { const r = document.querySelector('${row("진행 상태")}'); const b = r.getBoundingClientRect(); r.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: b.left + 10, clientY: b.top + 5 })); return true; })()`);
    check("속성: 줄 우클릭 메뉴(이름 바꾸기·종류·지우기)", await waitFor(`(() => { const t = document.querySelector(".menu")?.textContent || ""; return t.includes("이름 바꾸기") && t.includes("날짜") && t.includes("지우기"); })()`, 2000));
    await shot("props-row-menu-dark.png");
    await menuPick("/^지우기/");
    check("속성: 메뉴 '지우기' → 그 줄만 빠짐", await waitDoc(`!t.includes("진행 상태") && t.includes("점수:")`));
    await click(".props .props-undo");
    check("속성: 되돌리기 단추 → 다시 그대로", await waitDoc(`t === ${JSON.stringify(beforeDel)}`), await docQ());
    await ev(`document.querySelector('${row("관련")}').focus()`);
    await keyAt(`${row("관련")}`, "Delete");
    check("속성: 고른 줄 Delete", await waitDoc(`!t.includes("관련:")`));
    await keyAt(".props", "z", { ctrl: true });
    check("속성: 속성 칸 Ctrl+Z 되돌리기", await waitDoc(`t === ${JSON.stringify(beforeDel)}`));

    // 6) 끌어 순서 바꾸기(줄 덩어리 그대로)
    await ev(`(() => { const dt = new DataTransfer(); const src = document.querySelector('${row("마감")} .props-grip'); const dst = document.querySelector('${row("title")}'); const r = dst.getBoundingClientRect(); src.dispatchEvent(new DragEvent("dragstart", { dataTransfer: dt, bubbles: true })); const o = { dataTransfer: dt, bubbles: true, cancelable: true, clientX: r.left + 20, clientY: r.top + 2 }; dst.dispatchEvent(new DragEvent("dragover", o)); dst.dispatchEvent(new DragEvent("drop", o)); src.dispatchEvent(new DragEvent("dragend", { bubbles: true, dataTransfer: dt })); return true; })()`);
    check("속성: 끌어 순서 바꾸기", await waitDoc(`t.startsWith("---\\n# 주석은 그대로\\n마감: 2026-11-01\\ntitle: '처음 제목'\\n")`), await docQ());
    check("속성: 주석·따옴표·본문은 그대로", (await docQ()).includes("# 주석은 그대로\n") && (await docQ()).endsWith("---\n본문 한 줄\n"));
    check("속성: 저장(파일도 같은 글)", await waitFor(`${SQ}.vault.readText(${JSON.stringify(PN)}).then((t) => t === ${SQ}.docs.get(${JSON.stringify(PN)}).text)`, 4000));

    // 7) 읽기 화면에서도 같은 칸(옛 표는 숨김) + 값 고치기
    await ev(`window.__odyssey.setMode("preview")`);
    check("속성: 읽기 화면에도 속성 칸(옛 머리말 표 숨김)", await waitFor(`document.querySelector(".preview") && document.querySelectorAll(".props .props-row").length >= 6`, 4000) && ((await css(".preview .frontmatter", "display")) === "none" || (await count(".preview .frontmatter")) === 0));
    await typeIn(`${row("title")} .pv-input`, "읽기에서 고친 제목");
    await keyAt(`${row("title")} .pv-input`, "Enter");
    check("속성: 읽기 화면에서 고친 값이 저장", await waitFor(`${SQ}.vault.readText(${JSON.stringify(PN)}).then((t) => t.includes("title: '읽기에서 고친 제목'\\n"))`, 4000), await fileQ(PN));
    await ev(`window.__odyssey.setMode("source")`);
    await waitFor(`document.querySelector(".cm-editor")`, 3000);

    // 8) 속성 없는 노트: 옅은 '+ 속성 추가' 한 줄(읽기 상태에서 눌러 바로) · / 메뉴 '속성' · 명령 '속성 추가'
    check("속성: 속성 없는 노트는 옅은 '+ 속성 추가' 한 줄", await openQ(PE) && await waitFor(`document.querySelector(".props.is-empty .props-empty")`, 3000) && !(await ev(`${SQ}.view.editor.editing`)));
    await shot("props-empty-dark.png");
    await click(".props-empty");
    await waitFor(`document.activeElement?.matches?.(".props-add-name")`, 2000);
    await typeIn(".props-add-name", "분류");
    await keyAt(".props-add-name", "Enter");
    check("속성: 빈 노트에 목록 속성 → 머리말을 새로 만듦", await waitDoc(`t === "---\\n분류: []\\n---\\n그냥 본문\\n"`), await docQ());
    await typeIn(`${row("분류")} .pv-chip-input`, "일");
    await keyAt(`${row("분류")} .pv-chip-input`, "Enter");
    check("속성: 빈 목록에 칩 → 블록 목록", await waitDoc(`t === "---\\n분류:\\n  - 일\\n---\\n그냥 본문\\n"`), await docQ());
    check("속성: / 메뉴에 '속성'", await ev(`import(new URL("js/blocks/slashmenu.js", location.href).href).then((m) => m.SLASH_ITEMS.some((x) => x.id === "props" && x.ko === "속성"))`));
    await ev(`import(new URL("js/props/command.js", location.href).href).then((m) => m.runPropsCommand())`);
    check("속성: '속성 추가' 명령 → 추가 줄", await waitFor(`document.activeElement?.matches?.(".props-add-name")`, 2000));
    await keyAt(".props-add-name", "Escape");

    // 9) 노트 속성 표(인라인 odb): '+' 열 · 칸 편집 · 보이는 속성 · 열 메뉴(종류·지우기) · 새 행 기본 키
    const TQ = "속성표", TV = "속성표 보기.md";
    await putQ([[`${TQ}/가.md`, "---\n상태: 할 일\n---\n가 본문\n"], [`${TQ}/나.md`, "나 본문\n"], [TV, "표\n\n```odb\nsource: '속성표'\nview: table\ncolumns: ['@name']\n```\n"]]);
    await ev(`window.__odyssey.openFile(${JSON.stringify(TV)}).then(() => true)`);
    check("속성표: 머리 줄 끝 '+' 열 단추", await waitFor(`document.querySelectorAll(".odb-inline .odb-table tbody tr").length === 2 && document.querySelector(".odb-inline .props-addcol")`, 5000));
    await click(".odb-inline .props-addcol");
    check("속성표: '+' → 속성 이름·종류 + 보이는 속성 목록", await waitFor(`document.querySelector(".odb-inline .props-colpop .props-add-name") && [...document.querySelectorAll(".props-colpop .props-vis-item")].some((x) => x.textContent.includes("상태"))`, 3000));
    await shot("props-odb-colpop-dark.png");
    await typeIn(".props-colpop .props-add-name", "점검");
    await keyAt(".props-colpop .props-add-name", "Enter");
    await waitFor(`document.activeElement?.matches?.(".props-colpop .props-add-type")`, 2000);
    await ev(`(() => { const s = document.querySelector(".props-colpop .props-add-type"); s.value = "checkbox"; s.dispatchEvent(new Event("change", { bubbles: true })); return true; })()`);
    await keyAt(".props-colpop .props-add-type", "Enter");
    const viewText = () => ev(`(async () => { const ed = ${SQ}.view && ${SQ}.view.editor && ${SQ}.view.editor.view; return ed ? ed.state.doc.toString() : await ${SQ}.vault.readText(${JSON.stringify(TV)}); })()`);
    check("속성표: 새 열 → 펜스 columns 에 저장, 노트 머리말은 그대로", await waitFor(`document.querySelector('.odb-inline th[data-prop="점검"]')`, 4000) && /columns: \[.*점검/.test(await viewText()) && (await fileQ(`${TQ}/나.md`)) === "나 본문\n", await viewText());
    await ev(`document.querySelector('.odb-inline .props-cell[data-path="${TQ}/가.md"][data-prop="점검"] .pv-check').click()`);
    check("속성표: 칸 체크 상자 → 그 노트 머리말에 저장", await waitFor(`${SQ}.vault.readText("${TQ}/가.md").then((t) => t === "---\\n상태: 할 일\\n점검: true\\n---\\n가 본문\\n")`, 4000), await fileQ(`${TQ}/가.md`));
    // 보이는 속성: 상태 켜기
    await click(".odb-inline .props-addcol");
    await waitFor(`document.querySelector(".props-colpop .props-vis-item")`, 2000);
    await ev(`(() => { const l = [...document.querySelectorAll(".props-colpop .props-vis-item")].find((x) => x.textContent.includes("상태")); l.querySelector("input").click(); [...document.querySelectorAll(".props-colpop button")].find((b) => b.textContent === "적용").click(); return true; })()`);
    check("속성표: 보이는 속성 체크 → 열 보임", await waitFor(`document.querySelector('.odb-inline th[data-prop="상태"]') && document.querySelector('.odb-inline th[data-prop="점검"]')`, 4000));
    const emptyCell = `.odb-inline .props-cell[data-path="${TQ}/나.md"][data-prop="상태"] .pv-input`;
    await waitFor(`document.querySelector('${emptyCell}')`, 3000);
    await typeIn(emptyCell, "완료");
    await keyAt(emptyCell, "Enter");
    check("속성표: 빈 글 칸에 바로 쓰기 → 머리말 새로 만듦", await waitFor(`${SQ}.vault.readText("${TQ}/나.md").then((t) => /^---\\n상태: "?완료"?\\n---\\n나 본문\\n$/.test(t))`, 4000), await fileQ(`${TQ}/나.md`));
    // 열 머리 메뉴: 이름 바꾸기·종류·보이는 속성·지우기
    await ev(`document.querySelector('.odb-inline th[data-prop="점검"] .odb-th-name').click()`);
    check("속성표: 열 머리 메뉴(이름 바꾸기·종류·보이는 속성·속성 지우기)", await waitFor(`(() => { const t = document.querySelector(".odb-inline .odb-prop-menu")?.textContent || ""; return t.includes("이름 바꾸기") && t.includes("체크") && t.includes("보이는 속성") && t.includes("속성 지우기"); })()`, 2000));
    await shot("props-odb-headmenu-dark.png");
    await ev(`(() => { const m = document.querySelector(".odb-inline .odb-prop-menu"); if (m) m.remove(); return true; })()`);
    // 새 행: 보이는 열 키를 빈 값으로
    await ev(`[...document.querySelectorAll(".odb-inline .odb-button")].find((b) => b.textContent === "새로").click()`);
    check("속성표: 새 행(새 노트)에 열 키", await waitFor(`${SQ}.vault.readText("${TQ}/제목 없음.md").then((t) => /\\n상태:\\n/.test(t) && /\\n점검: false\\n/.test(t)).catch(() => false)`, 5000), await fileQ(`${TQ}/제목 없음.md`));
    await ev(`window.__odyssey.openFile(${JSON.stringify(TV)}).then(() => true)`);
    await waitFor(`document.querySelector('.odb-inline th[data-prop="점검"]')`, 5000);
    await shot("props-odb-dark.png");
    // 속성 지우기(확인 창) — 새 행 뒤 색인 갱신으로 표가 다시 그려지는 사이면 머리 칸이 잠깐 없다(가끔 null.click 흔들림) → 다시 생길 때까지 기다림
    // (10-25) 다시 그려지는 사이 메뉴가 닫히기도 해 — 머리 누르기·메뉴 열림을 세 번까지 다시
    // 메뉴 열기와 항목 선택을 같은 실행 안에서 처리해 CDP 왕복 사이 재그리기를 피한다.
    let delDlg = false;
    for (let k = 0; k < 3 && !delDlg; k++) {
      await waitFor(`document.querySelector('.odb-inline th[data-prop="점검"] .odb-th-name')`, 5000);
      if (await ev(`(() => { const n = document.querySelector('.odb-inline th[data-prop="점검"] .odb-th-name'); if (!n) return false; n.click(); const b = [...document.querySelectorAll(".odb-inline .odb-prop-menu button")].find((x) => x.textContent.includes("속성 지우기")); if (b) b.click(); return !!b; })()`)) {
        delDlg = await waitFor(`document.querySelector(".dialog")`, 2000);
      }
      if (!delDlg) await sleep(400);
    }
    check("속성표: 속성 지우기는 확인 창", delDlg);
    await click(".dialog .btn.primary");
    check("속성표: 확인 → 노트들에서 키 빠지고 열도 빠짐", await waitFor(`${SQ}.vault.readText("${TQ}/가.md").then((t) => !t.includes("점검"))`, 4000) && await waitFor(`!document.querySelector('.odb-inline th[data-prop="점검"]')`, 4000), await fileQ(`${TQ}/가.md`));
    // 감시 증분(10-26): 바뀐 경로만 — 전체 목록(list) 안 읽고 새 노트 색인·지운 노트 빠짐
    const watchOk = await ev(`(async () => { const S = ${SQ}, O = window.__odyssey, p = "감시 증분.md"; await O.refreshFiles(); let lists = 0; const L = S.vault.list; S.vault.list = function () { lists++; return L.apply(this, arguments); };
      try { await S.vault.writeText(p, "감시 본문"); await O.refreshWatched([p]); const added = S.index.notes.get(p)?.text === "감시 본문";
        await S.vault.remove(p); await O.refreshWatched([p]); return added && !S.index.files.has(p) && lists === 0; } finally { S.vault.list = L; } })()`);
    check("감시 증분: 바뀐 경로만 다시 봄(전체 목록 안 읽음)", watchOk);
  }

  // 11-9) 노트 안 카드·끌어 양옆 배치(사용자 2026-10-24): 글 카드·페이지 카드(/ 메뉴·명령 창), 옆에 끌어 놓기(세로 막대)·폭 끌기·새 열·끌어내기·Ctrl+Z
  {
    const SC = "window.__odyssey.S";
    const EC = `${SC}.view.editor.view`;
    const textC = () => ev(`${EC}.state.doc.toString()`);
    // 본문 교체 뒤 CodeMirror 측정과 DOM 배치가 끝난 다음 끌기 좌표를 읽는다.
    const setC = (t, anchor = 0) => ev(`(async () => { const v = ${EC}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(t)} }, selection: { anchor: ${Number(anchor)} } }); v.focus(); await new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r))); return true; })()`);
    const putC = (p, t) => ev(`(async () => { await ${SC}.vault.writeText(${JSON.stringify(p)}, ${JSON.stringify(t)}); ${SC}.index.addFile({ path: ${JSON.stringify(p)}, kind: "file", mtime: Date.now(), size: ${t.length} }); ${SC}.index.setNote(${JSON.stringify(p)}, ${JSON.stringify(t)}); await window.__odyssey.refreshFiles(); return true; })()`);
    const openC = async (p) => { await ev(`window.__odyssey.openFile(${JSON.stringify(p)})`); return waitFor(`${SC}.view && ${SC}.view.path === ${JSON.stringify(p)} && ${SC}.view.editor && document.querySelector(".cm-editor.cm-lp-on")`, 6000); };
    const editingC = (on) => ev(`(() => { ${SC}.view.editor.setEditing(${!!on}); return true; })()`);
    const typeC = async (t) => { await page("Input.insertText", { text: t }); await sleep(150); };
    const KC = { ArrowDown: 40, Enter: 13, z: 90 };
    const pressC = async (k, ctrl = false) => {
      await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code: k === "z" ? "KeyZ" : k, windowsVirtualKeyCode: KC[k], nativeVirtualKeyCode: KC[k], modifiers: ctrl ? 2 : 0 });
      await page("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k === "z" ? "KeyZ" : k, windowsVirtualKeyCode: KC[k], nativeVirtualKeyCode: KC[k], modifiers: ctrl ? 2 : 0 });
      await sleep(150);
    };
    const mouseC = (type, x, y, held = false) => page("Input.dispatchMouseEvent", { type, x, y, button: type === "mouseMoved" && !held ? "none" : "left", buttons: held || type === "mousePressed" ? 1 : 0, clickCount: type === "mouseMoved" ? 0 : 1 });
    const rectC = (expr) => ev(`(() => { const e = ${expr}; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, l: r.left, t: r.top, r: r.right, b: r.bottom, w: r.width, h: r.height }; })()`);
    const lineC = (txt) => `[...document.querySelectorAll(".cm-content .cm-line")].find((x) => x.textContent.includes(${JSON.stringify(txt)}))`;
    /** 자동 완성 창에서 이름이 label 인 줄까지 ↓ 후 Enter */
    const pickC = async (label) => {
      for (let i = 0; i < 40; i++) {
        const cur = await ev(`document.querySelector(".cm-tooltip-autocomplete li[aria-selected] .cm-completionLabel")?.textContent || ""`);
        if (cur === label) { await pressC("Enter"); return true; }
        await pressC("ArrowDown");
      }
      return false;
    };
    /** 손잡이를 잡아 (x, y) 로 끌기 — 놓기 전 막대 상태를 돌려준다 */
    const dragC = async (from, x, y) => {
      await mouseC("mouseMoved", from.x, from.y);
      await mouseC("mousePressed", from.x, from.y);
      await mouseC("mouseMoved", from.x + 8, from.y + 8, true);
      await mouseC("mouseMoved", x, y, true);
      await sleep(120);
      const bar = await ev(`(() => { const d = document.querySelector(".cm-block-drop.is-on"); return d ? { vert: d.classList.contains("is-vert"), kind: d.dataset.drop || "" } : null; })()`);
      return bar;
    };
    const handleFor = async (txt) => {
      const r = await rectC(lineC(txt));
      if (!r) return null;
      const line = await ev(`${EC}.state.doc.lineAt(${EC}.posAtDOM(${lineC(txt)})).number - 1`);
      await mouseC("mouseMoved", r.l + 30, r.y);
      const selector = `.cm-block-handle.is-on[data-line="${line}"]`;
      if (!await waitFor(`document.querySelector(${JSON.stringify(selector)})`, 2000)) throw new Error("끌기 손잡이의 대상 줄이 맞지 않아요: " + txt);
      return rectC(`document.querySelector(${JSON.stringify(selector)})`);
    };

    // A) 읽기 화면: 글 카드 판·페이지 카드(제목·첫 줄·위치), 배경 켬이면 반투명
    const CARD = "# 카드 시험\n\n> [!card|🗂] 할 일 카드\n> 카드 본문 **굵게**\n\n> [!card-page] [[읽기 시험]]\n\n끝 문단\n";
    await putC("카드 시험.md", CARD);
    check("카드: 노트가 읽기로 열린다", await openC("카드 시험.md"));
    check("카드: 글 카드는 통째 위젯(원문 수정 끔, 사용자 10-25 — 읽기 화면 카드 판)", await waitFor(`document.querySelectorAll(".cm-lp-cardwidget").length === 1 && !!document.querySelector('.cm-lp-cardwidget .callout[data-callout="card"]') && !document.querySelector(".cm-line.cm-lp-cardbox")`, 3000), String(await count(".cm-lp-cardwidget")));
    check("카드: 페이지 카드 = 홈 카드 모양(제목·첫 줄·위치)", await waitFor(`(() => { const c = document.querySelector(".cm-lp-pagecard .nb-pagecard"); return c && c.querySelector(".nb-pc-title")?.textContent === "읽기 시험" && (c.querySelector(".nb-pc-snip")?.textContent || "").length > 0 && c.querySelector(".nb-pc-meta")?.textContent === "맨 위"; })()`, 3000), await ev(`document.querySelector(".cm-lp-pagecard")?.textContent || ""`));
    const alphaOf = (c) => { const m = /\/\s*([\d.]+)\)$|,\s*([\d.]+)\)$/.exec(c || ""); return m ? Number(m[1] ?? m[2]) : 1; };
    const cardBg = await css('.cm-lp-cardwidget .callout[data-callout="card"]', "background-color");
    check("카드: 카드 판은 카드 바탕 진하기(--bgimg-raised)로 반투명", alphaOf(cardBg) < 1, cardBg);
    check("카드: 열기만으로 노트가 바뀌지 않는다", (await textC()) === CARD);
    await shot("cards-read-dark.png");
    await ev(`(document.querySelector(".cm-lp-pagecard .nb-pagecard").click(), true)`);
    check("카드: 페이지 카드를 누르면 그 노트가 열린다", await waitFor(`${SC}.view && ${SC}.view.path === "읽기 시험.md"`, 3000));
    await openC("카드 시험.md");

    // B) / 메뉴: 카드 → 제자리 제목 입력, 페이지 카드 → 노트 고르기 자동 완성
    await editingC(true);
    await setC(CARD, CARD.length);
    await typeC("\n/카드");
    check("카드: / 메뉴에 '카드'·'페이지 카드'", await waitFor(`(() => { const l = [...document.querySelectorAll(".cm-tooltip.cm-slash-menu li .cm-completionLabel")].map((x) => x.textContent); return l.includes("카드") && l.includes("페이지 카드"); })()`, 3000));
    await pickC("카드");
    await typeC("새 카드 제목");
    check("카드: 고르면 > [!card] 줄이 생기고 제자리에서 제목 입력", (await textC()).endsWith("> [!card] 새 카드 제목\n> "), JSON.stringify((await textC()).slice(-40)));
    await ev(`(() => { const v = ${EC}; v.dispatch({ selection: { anchor: v.state.doc.length } }); return true; })()`);
    await typeC("본문 한 줄");
    check("카드: 아래 줄이 카드 본문", (await textC()).endsWith("> [!card] 새 카드 제목\n> 본문 한 줄"));
    await setC((await textC()) + "\n\n", (await textC()).length + 2);
    await typeC("/페이지");
    await waitFor(`document.querySelector(".cm-tooltip.cm-slash-menu li")`, 3000);
    await pickC("페이지 카드");
    check("카드: 페이지 카드는 넣자마자 노트 고르기 창", await waitFor(`document.querySelector(".cm-tooltip-autocomplete li .cm-completionLabel")`, 3000) && /> \[!card-page\] $/.test(await textC()), JSON.stringify((await textC()).slice(-30)));
    await typeC("읽기");
    await waitFor(`[...document.querySelectorAll(".cm-tooltip-autocomplete li .cm-completionLabel")].some((x) => x.textContent === "읽기 시험")`, 3000);
    await pickC("읽기 시험");
    check("카드: 고르면 [[노트]] 로 저장되고 카드 모양", /> \[!card-page\] \[\[읽기 시험\]\]\n\n$/.test(await textC()) && await waitFor(`document.querySelectorAll(".cm-lp-pagecard").length === 2`, 3000), JSON.stringify((await textC()).slice(-40)));
    await shot("cards-edit-dark.png");

    // C) 명령 창: '카드 넣기'·'페이지 카드 넣기'
    await setC("명령 시험\n", 6);
    await key("p", { ctrl: true, shift: true });
    await waitFor(`document.querySelector(".dialog.palette:not(.finder) input")`, 2000);
    await ev(`(() => { const i = document.querySelector(".dialog.palette input"); i.value = "카드 넣기"; i.dispatchEvent(new Event("input")); return true; })()`);
    check("카드: 명령 창에 '카드 넣기'·'페이지 카드 넣기'", await waitFor(`(() => { const t = [...document.querySelectorAll(".palette-item")].map((x) => x.querySelector("span")?.textContent); return t.includes("카드 넣기") && t.includes("페이지 카드 넣기"); })()`, 2000));
    await ev(`(() => { const i = [...document.querySelectorAll(".palette-item")].find((x) => x.querySelector("span")?.textContent === "카드 넣기"); i && i.dispatchEvent(new MouseEvent("mousedown", { bubbles: true })); return !!i; })()`);
    check("카드: 명령 '카드 넣기' → 커서 자리에 > [!card]", await waitFor(`${EC}.state.doc.toString() === "명령 시험\\n\\n> [!card] \\n> "`, 3000), JSON.stringify(await textC()));
    await waitFor(`!document.querySelector(".overlay")`, 2000);

    // D) 끌어 옆에: 오른쪽 끝 띠에 세로 막대 → 놓으면 columns, Ctrl+Z 한 번에 되돌림
    const SIDE = "왼쪽 문단\n\n오른쪽 문단\n\n끝";
    await setC(SIDE, SIDE.length);
    let hC = await handleFor("오른쪽 문단");
    let lt = await rectC(lineC("왼쪽 문단"));
    const content = await rectC(`document.querySelector(".cm-content")`);
    let bar = await dragC(hC, content.r - 12, lt.y);
    check("양옆: 다른 블록 오른쪽 끝에 끌면 세로 막대", !!bar && bar.vert && bar.kind === "side", JSON.stringify(bar));
    await shot("columns-drop-bar.png");
    await mouseC("mouseReleased", content.r - 12, lt.y);
    await sleep(200);
    const SIDE_COLS = "```columns\n왼쪽 문단\n---col---\n오른쪽 문단\n```\n\n끝";
    check("양옆: 놓으면 ```columns 로 저장", (await textC()) === SIDE_COLS, JSON.stringify(await textC()));
    check("양옆: 열 둘 나란히·블록마다 ⋮⋮", await waitFor(`document.querySelectorAll(".cm-lp-columns .cm-lp-col").length === 2 && document.querySelectorAll(".cm-lp-colgrip").length === 2`, 3000));
    await ev(`${EC}.focus()`);
    await pressC("z", true);
    check("양옆: Ctrl+Z 한 번에 되돌림", (await textC()) === SIDE, JSON.stringify(await textC()));
    // 왼쪽 끝 띠 → 끈 블록이 앞 열
    hC = await handleFor("오른쪽 문단");
    lt = await rectC(lineC("왼쪽 문단"));
    const textLeft = await ev(`(() => { const v = ${EC}; return v.coordsAtPos(0).left; })()`);
    bar = await dragC(hC, textLeft + 6, lt.y);
    check("양옆: 왼쪽 끝 띠도 세로 막대", !!bar && bar.vert, JSON.stringify(bar));
    await mouseC("mouseReleased", textLeft + 6, lt.y);
    await sleep(200);
    check("양옆: 왼쪽에 놓으면 끈 블록이 앞 열", (await textC()) === "```columns\n오른쪽 문단\n---col---\n왼쪽 문단\n```\n\n끝", JSON.stringify(await textC()));

    // E) 열 경계 끌기 → 폭 기억(w=…)
    await setC(SIDE_COLS, SIDE_COLS.length);
    await waitFor(`document.querySelector(".cm-lp-colsize")`, 3000);
    const sz = await rectC(`document.querySelector(".cm-lp-colsize")`);
    await mouseC("mouseMoved", sz.x, sz.y);
    await mouseC("mousePressed", sz.x, sz.y);
    await mouseC("mouseMoved", sz.x + 60, sz.y, true);
    await mouseC("mouseMoved", sz.x + 120, sz.y, true);
    await mouseC("mouseReleased", sz.x + 120, sz.y);
    await sleep(200);
    const wLine = (await textC()).split("\n")[0];
    const wm = /^```columns w=(\d+),(\d+)$/.exec(wLine);
    check("폭: 경계를 끌면 여는 줄에 w=…(왼쪽이 넓게)", !!wm && Number(wm[1]) > Number(wm[2]) && Number(wm[1]) + Number(wm[2]) === 100, wLine);
    check("폭: 다시 그려도 폭 그대로", await waitFor(`(() => { const c = document.querySelectorAll(".cm-lp-columns .cm-lp-col"); return c.length === 2 && c[0].getBoundingClientRect().width > c[1].getBoundingClientRect().width * 1.2; })()`, 3000));

    // F) 3열: 마지막 열 오른쪽 가장자리에 '끝' 블록 → 새 열
    hC = await handleFor("끝");
    let lastCol = await rectC(`[...document.querySelectorAll(".cm-lp-columns .cm-lp-col")].pop()`);
    bar = await dragC(hC, lastCol.r - 6, lastCol.y);
    check("3열: 열 가장자리에 끌면 세로 막대(새 열)", !!bar && bar.vert && bar.kind === "newcol", JSON.stringify(bar));
    await mouseC("mouseReleased", lastCol.r - 6, lastCol.y);
    await sleep(200);
    check("3열: 놓으면 열이 셋", ((await textC()).match(/^---col---$/gm) || []).length === 2 && !(await textC()).endsWith("끝\n") && await waitFor(`document.querySelectorAll(".cm-lp-columns .cm-lp-col").length === 3`, 3000), JSON.stringify(await textC()));
    await shot("columns-three-dark.png");

    // G) 열 안 블록 ⋮⋮ 를 열 밖으로 → 풀림, 마지막 하나 남으면 펜스도 풂, Ctrl+Z 한 번
    const gripOf = async (k) => {
      const it = await rectC(`document.querySelectorAll(".cm-lp-colitem")[${k}]`);
      await mouseC("mouseMoved", it.x, it.y);
      return rectC(`document.querySelectorAll(".cm-lp-colgrip")[${k}]`);
    };
    let wrapR = await rectC(`document.querySelector(".cm-lp-columns")`);
    let g = await gripOf(2);
    bar = await dragC(g, wrapR.x, wrapR.b + 40);
    check("끌어내기: 열 아래로 끌면 가로 막대(블록 사이)", !!bar && !bar.vert && bar.kind === "flow", JSON.stringify(bar));
    await mouseC("mouseReleased", wrapR.x, wrapR.b + 40);
    await sleep(200);
    check("끌어내기: 열이 둘로 줄고 블록은 아래에", ((await textC()).match(/^---col---$/gm) || []).length === 1 && (await textC()).endsWith("```\n\n끝"), JSON.stringify(await textC()));
    const beforeLast = await textC();
    wrapR = await rectC(`document.querySelector(".cm-lp-columns")`);
    g = await gripOf(1);
    await dragC(g, wrapR.x, wrapR.t + 2);
    await mouseC("mouseReleased", wrapR.x, wrapR.t + 2);
    await sleep(200);
    check("끌어내기: 하나만 남으면 ```columns 를 푼다", !(await textC()).includes("```columns") && /오른쪽 문단/.test(await textC()) && /왼쪽 문단/.test(await textC()), JSON.stringify(await textC()));
    await ev(`${EC}.focus()`);
    await pressC("z", true);
    check("끌어내기: Ctrl+Z 한 번에 되돌림", (await textC()) === beforeLast, JSON.stringify(await textC()));

    // H) 카드·도식·수식이 든 열 — 읽기 화면 캡처(어둡게·밝게)
    const MIX = ["> [!card|🗂] 카드 제목", "> 카드 본문", "", "````columns w=40,60", "> [!card] 열 안 카드", "> 열 안 본문", "---col---", "$$", "E=mc^2", "$$", "", "```diagram", "흐름도", "가 --> 나", "```", "````", "", "끝"].join("\n");
    await setC(MIX, MIX.length);
    await editingC(false);
    check("섞기: 열 안에 카드·수식·도식이 그려진다", await waitFor(`document.querySelectorAll(".cm-lp-colbody").length === 3 && document.querySelector('.cm-lp-colbody .callout[data-callout="card"]') && document.querySelector(".cm-lp-colbody svg")`, 5000), String(await count(".cm-lp-colbody")));
    await shot("cards-columns-read-dark.png");
    await editingC(true);
  }

  // 11-10) 우클릭 메뉴(사용자 2026-10-25 "마우스 우클릭으로도 이것저것 가능하게 해줘(노션처럼)")
  {
    const SC = "window.__odyssey.S";
    const EC = `${SC}.view.editor.view`;
    const textR = () => ev(`${EC}.state.doc.toString()`);
    const putR = (p, t) => ev(`(async () => { await ${SC}.vault.writeText(${JSON.stringify(p)}, ${JSON.stringify(t)}); ${SC}.index.addFile({ path: ${JSON.stringify(p)}, kind: "file", mtime: Date.now(), size: ${t.length} }); ${SC}.index.setNote(${JSON.stringify(p)}, ${JSON.stringify(t)}); await window.__odyssey.refreshFiles(); return true; })()`);
    const openR = async (p) => { await ev(`window.__odyssey.openFile(${JSON.stringify(p)})`); return waitFor(`${SC}.view && ${SC}.view.path === ${JSON.stringify(p)} && ${SC}.view.editor && document.querySelector(".cm-editor.cm-lp-on")`, 6000); };
    const menuLabels = () => ev(`[...document.querySelectorAll(".menu button")].map((b) => b.querySelector(".grow")?.textContent || "")`);
    const menuOn = () => ev(`!!document.querySelector(".menu")`);
    const pickR = (label) => ev(`(() => { const b = [...document.querySelectorAll(".menu button")].find((x) => x.querySelector(".grow")?.textContent === ${JSON.stringify(label)}); if (!b) return false; b.click(); return true; })()`);
    const escR = async () => { await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 27 }); await page("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 27 }); await sleep(120); };
    const keyR = async (k, code) => { await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code: k, windowsVirtualKeyCode: code, nativeVirtualKeyCode: code }); await page("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k, windowsVirtualKeyCode: code, nativeVirtualKeyCode: code }); await sleep(100); };
    /** 요소(식) 위에서 우클릭(contextmenu). at: 화면 좌표를 직접 줄 때. 돌려줌: {prevented} */
    const rclick = (expr, { shift = false, at = null } = {}) => ev(`(() => { const el = ${expr}; if (!el) return null; const r = el.getBoundingClientRect();
      const x = ${at ? at.x : "r.left + Math.min(r.width / 2, 30)"}, y = ${at ? at.y : "r.top + r.height / 2"};
      const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 2, buttons: 2, shiftKey: ${shift}, view: window });
      return { prevented: !el.dispatchEvent(e) }; })()`);
    /** 문서 위치 pos 의 글자 위에서 우클릭 */
    const rclickPos = (pos) => ev(`(() => { const v = ${EC}; const c = v.coordsAtPos(${pos}); if (!c) return null; const x = c.left + 2, y = (c.top + c.bottom) / 2; const el = document.elementFromPoint(x, y); if (!el) return null;
      el.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 2, view: window })); return true; })()`);
    const lineR = (txt) => `[...document.querySelectorAll(".cm-content .cm-line")].find((x) => x.textContent.includes(${JSON.stringify(txt)}))`;

    const NOTE = "# 우클릭 시험\n\n첫 문단 [[환영해요]] 링크\n\n둘째 문단\n\n$$\nE=mc^2\n$$\n\n끝 문단\n";
    await putR("우클릭 시험.md", NOTE);
    check("우클릭: 노트가 열린다", await openR("우클릭 시험.md"));
    // A) 본문 글 위: 잘라내기·복사(고른 글 없으면 끔)·붙여넣기 + 블록 메뉴, 불투명·화면 안
    const r1 = await rclick(lineR("둘째 문단"));
    check("우클릭: 본문 위 → 앱 메뉴(기본 메뉴 막음)", !!r1 && r1.prevented && (await menuOn()), JSON.stringify(r1));
    const l1 = await menuLabels();
    check("우클릭: 본문 메뉴 = 잘라내기·복사·붙여넣기·블록 넣기·바꾸기·색·복제·위로·아래로·삭제", ["잘라내기", "복사", "붙여넣기", "아래에 블록 넣기 (/)", "위에 블록 넣기", "다른 블록으로 바꾸기 ▸", "색 ▸", "복제", "위로", "아래로", "삭제"].every((k) => l1.includes(k)), JSON.stringify(l1));
    check("우클릭: 고른 글 없으면 잘라내기·복사 끔", await ev(`[...document.querySelectorAll(".menu button")].filter((b) => ["잘라내기", "복사"].includes(b.querySelector(".grow").textContent)).every((b) => b.disabled)`));
    const mbg = await css(".menu", "background-color");
    // 뜨는 창은 뒤 내용이 비치지 않는다(R0633·R0645) — 불투명 판색, 창 뒤 흐림 없음
    check("우클릭: 메뉴는 불투명 판 바탕(뒤 내용이 안 비침)·창 뒤 흐림 없음", !/0\.\d+\)$/.test(mbg) && /linear-gradient/.test(await css(".menu", "background-image")) && (await css(".menu", "backdrop-filter")) === "none", `${mbg} img=${(await css(".menu", "background-image")).slice(0, 120)}`);
    await shot("ctx-editor-dark.png");
    // 키보드: 첫 항목(끈 것 건너뜀)에 초점 → ↓ 다음 → End 마지막(삭제) → Esc 닫기
    const fA = await ev(`document.activeElement?.querySelector?.(".grow")?.textContent || ""`);
    await keyR("ArrowDown", 40);
    const fB = await ev(`document.activeElement?.querySelector?.(".grow")?.textContent || ""`);
    await keyR("End", 35);
    const fC = await ev(`document.activeElement?.querySelector?.(".grow")?.textContent || ""`);
    check("우클릭: 키보드 — 첫 초점은 켠 항목, ↓ 다음, End 마지막", fA === "붙여넣기" && fB === "아래에 블록 넣기 (/)" && fC === "삭제", `${fA} → ${fB} → ${fC}`);
    await escR();
    check("우클릭: Esc 로 닫힘", !(await menuOn()));
    // 복제(손잡이 메뉴와 같은 일)
    await rclick(lineR("둘째 문단"));
    await pickR("복제");
    check("우클릭: 복제 → 그 블록이 하나 더", await waitFor(`${EC}.state.doc.toString().split("둘째 문단").length === 3`, 2000), JSON.stringify(await textR()));
    await ev(`(() => { const v = ${EC}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(NOTE)} } }); return true; })()`);

    // B) 고른 글 위: 서식(굵게)
    await ev(`(() => { const v = ${EC}; v.dispatch({ effects: [] }); window.__odyssey.S.view.editor.setEditing(true); const at = v.state.doc.toString().indexOf("둘째"); v.dispatch({ selection: { anchor: at, head: at + 2 } }); v.focus(); return true; })()`);
    await sleep(100);
    await rclickPos(NOTE.indexOf("둘째") + 1);
    const l2 = await menuLabels();
    check("우클릭: 고른 글 위 → 서식(굵게·기울임·취소선·코드·링크)·잘라내기 켬", ["굵게", "기울임", "취소선", "코드", "링크"].every((k) => l2.includes(k)) && await ev(`![...document.querySelectorAll(".menu button")].find((b) => b.querySelector(".grow").textContent === "잘라내기").disabled`), JSON.stringify(l2));
    await pickR("굵게");
    check("우클릭: 굵게 → **둘째**", await waitFor(`${EC}.state.doc.toString().includes("**둘째** 문단")`, 2000), JSON.stringify(await textR()));
    await ev(`(() => { const v = ${EC}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(NOTE)} }, selection: { anchor: 0 } }); window.__odyssey.S.view.editor.setEditing(false); return true; })()`);
    await sleep(200);

    // C) 링크 위: 링크 열기·새 탭·링크 복사 → 새 탭에서 열기
    const tabs0 = await count(".tabbar .tab");
    await rclickPos(NOTE.indexOf("환영해요") + 2);
    const l3 = await menuLabels();
    check("우클릭: 링크 위 → 링크 열기·새 탭에서 열기·링크 복사가 맨 위", l3[0] === "링크 열기" && l3[1] === "새 탭에서 열기" && l3[2] === "링크 복사", JSON.stringify(l3.slice(0, 4)));
    await pickR("새 탭에서 열기");
    check("우클릭: 새 탭에서 열기 → 탭 하나 더·그 노트", await waitFor(`document.querySelectorAll(".tabbar .tab").length === ${tabs0 + 1} && ${SC}.view.path === "환영해요.md"`, 4000));
    await openR("우클릭 시험.md");

    // D) 위젯(수식) 위: 그 위젯 단추·원문 복사·삭제
    await waitFor(`document.querySelector(".cm-lp-math")`, 3000);
    await rclick(`document.querySelector(".cm-lp-math")`);
    const l4 = await menuLabels();
    check("우클릭: 수식 위 → 머리 '수식'·수식 원문 고치기·원문 복사·복제·삭제", (await ev(`document.querySelector(".menu .menu-head")?.textContent`)) === "수식" && ["수식 원문 고치기", "원문 복사", "복제", "삭제"].every((k) => l4.includes(k)) && !l4.includes("잘라내기"), JSON.stringify(l4));
    await shot("ctx-widget-dark.png");
    await pickR("삭제");
    check("우클릭: 수식 삭제 → 수식 블록만 빠짐", await waitFor(`!${EC}.state.doc.toString().includes("E=mc^2") && ${EC}.state.doc.toString().includes("끝 문단")`, 2000), JSON.stringify(await textR()));
    await ev(`(() => { const v = ${EC}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(NOTE)} } }); return true; })()`);

    // E) Shift+우클릭 = 기본 메뉴(앱 메뉴 안 염·막지 않음)
    const r5 = await rclick(lineR("둘째 문단"), { shift: true });
    check("우클릭: Shift+우클릭은 브라우저 기본 메뉴(앱 메뉴 없음·막지 않음)", !!r5 && !r5.prevented && !(await menuOn()), JSON.stringify(r5));

    // F) 파일 목록 항목: 열기·링크 복사·경로 복사·휴지통, 화면 끝에서도 메뉴는 화면 안
    await ev(`document.querySelector('.side-tabs .ib[data-view="files"]')?.click()`);
    await waitFor(`document.querySelector('.tree-item[data-path="우클릭 시험.md"]')`, 3000);
    await rclick(`document.querySelector('.tree-item[data-path="우클릭 시험.md"]')`, { at: { x: "innerWidth - 4", y: "innerHeight - 4" } });
    const l6 = await menuLabels();
    check("우클릭: 파일 목록 → 열기·새 탭·이름 바꾸기·복제·링크 복사·경로 복사·책갈피·휴지통", ["열기", "새 탭에서 열기", "이름 바꾸기", "복제", "링크 복사", "경로 복사", "책갈피에 넣기", "휴지통으로"].every((k) => l6.includes(k)), JSON.stringify(l6));
    const mr = await ev(`(() => { const r = document.querySelector(".menu").getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom, W: innerWidth, H: innerHeight }; })()`);
    check("우클릭: 화면 오른쪽 아래 끝에서 열어도 메뉴는 화면 안", mr.l >= 0 && mr.t >= 0 && mr.r <= mr.W && mr.b <= mr.H, JSON.stringify(mr));
    await escR();

    // G) 탭: 닫기·다른 탭 닫기·오른쪽 탭 닫기·경로 복사
    await rclick(`document.querySelector(".tabbar .tab")`);
    const l7 = await menuLabels();
    check("우클릭: 탭 → 닫기·다른 탭 닫기·오른쪽 탭 닫기", ["닫기", "다른 탭 닫기", "오른쪽 탭 닫기"].every((k) => l7.includes(k)), JSON.stringify(l7));
    await escR();

    // H) 홈 '최근 본 페이지' 카드: 열기·새 탭·옆 칸·즐겨찾기·이름·복제·링크·경로·탐색기·휴지통
    await ev(`(window.__odyssey.openHome(), true)`);
    await waitFor(`document.querySelector(".home-view .home-card")`, 4000);
    await rclick(`document.querySelector(".home-view .home-card")`);
    const l8 = await menuLabels();
    check("우클릭: 홈 카드 → 열기·새 탭·옆 칸·이름 바꾸기·경로 복사·휴지통", ["열기", "새 탭에서 열기", "옆 칸에 열기", "이름 바꾸기", "경로 복사", "휴지통으로"].every((k) => l8.includes(k)), JSON.stringify(l8));
    await shot("ctx-home-dark.png");
    await escR();

    // I) 캔버스: 카드 위 = 글 고치기·색·지우기, 빈 곳 = 여기에 글 카드
    const CV = JSON.stringify({ nodes: [{ id: "a1", type: "text", text: "캔버스 글", x: 0, y: 0, width: 240, height: 120 }], edges: [] });
    await putR("우클릭.canvas", CV);
    await ev(`window.__odyssey.openFile("우클릭.canvas")`);
    await waitFor(`document.querySelector(".view .cv .cv-node")`, 4000);
    await sleep(200);
    await rclick(`document.querySelector(".view .cv .cv-node")`);
    const l9 = await menuLabels();
    check("우클릭: 캔버스 카드 → 글 고치기·색·지우기", l9[0] === "글 고치기" && l9.includes("색 1") && l9.includes("지우기"), JSON.stringify(l9));
    await escR();
    await rclick(`document.querySelector(".view .cv")`, { at: { x: "r.right - 40", y: "r.bottom - 40" } });
    const l10 = await menuLabels();
    check("우클릭: 캔버스 빈 곳 → 여기에 글 카드·노트 카드 넣기·전체 보기", JSON.stringify(l10) === JSON.stringify(["여기에 글 카드", "노트 카드 넣기", "전체 보기"]), JSON.stringify(l10));
    await pickR("여기에 글 카드");
    check("우클릭: 여기에 글 카드 → 카드 둘", await waitFor(`${SC}.view.canvas && ${SC}.view.canvas.doc.nodes.length === 2`, 2000));
    await escR();
    await openR("우클릭 시험.md");
  }

  // 11-11) 사용자 2026-10-25 세 가지: 탭 고정(우클릭·명령·닫기 제외·저장), 양옆 배치 한 번에 풀기(우클릭·손잡이·Ctrl+Z 한 번)
  {
    const SC = "window.__odyssey.S";
    const EC = `${SC}.view.editor.view`;
    const textP = () => ev(`${EC}.state.doc.toString()`);
    const putP = (p, t) => ev(`(async () => { await ${SC}.vault.writeText(${JSON.stringify(p)}, ${JSON.stringify(t)}); ${SC}.index.addFile({ path: ${JSON.stringify(p)}, kind: "file", mtime: Date.now(), size: ${t.length} }); ${SC}.index.setNote(${JSON.stringify(p)}, ${JSON.stringify(t)}); await window.__odyssey.refreshFiles(); return true; })()`);
    const openP = async (p, newTab = false) => { await ev(`window.__odyssey.openFile(${JSON.stringify(p)}, { newTab: ${newTab} })`); return waitFor(`${SC}.view && ${SC}.view.path === ${JSON.stringify(p)} && ${SC}.view.editor && document.querySelector(".cm-editor.cm-lp-on")`, 6000); };
    const menuP = () => ev(`[...document.querySelectorAll(".menu button")].map((b) => b.querySelector(".grow")?.textContent || "")`);
    const pickP = (label) => ev(`(() => { const b = [...document.querySelectorAll(".menu button")].find((x) => x.querySelector(".grow")?.textContent === ${JSON.stringify(label)}); if (!b) return false; b.click(); return true; })()`);
    const escP = async () => { await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 27 }); await page("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 27 }); await sleep(120); };
    const rclickP = (expr) => ev(`(() => { const el = ${expr}; if (!el) return null; const r = el.getBoundingClientRect();
      const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + Math.min(r.width / 2, 30), clientY: r.top + r.height / 2, button: 2, buttons: 2, view: window });
      return { prevented: !el.dispatchEvent(e) }; })()`);
    const tabQ = (p) => `[...document.querySelectorAll(".tabbar .tab")].find((x) => x.dataset.path === ${JSON.stringify(p)})`;

    // A) 탭 고정
    await putP("고정 시험.md", "# 고정 시험\n\n본문\n");
    await openP("고정 시험.md", true);
    await openP("우클릭 시험.md", true);
    await openP("환영해요.md", true);
    await sleep(200);
    await rclickP(tabQ("고정 시험.md"));
    const lp = await menuP();
    check("고정: 탭 우클릭 맨 위 '탭 고정'", lp[0] === "탭 고정", JSON.stringify(lp));
    await pickP("탭 고정");
    check("고정: 고정 탭은 칸 맨 왼쪽·아이콘만(닫기 단추·이름 없음)", await waitFor(`(() => { const t = document.querySelector(".tabbar .tabs .tab"); return t && t.dataset.path === "고정 시험.md" && t.classList.contains("pinned") && !t.querySelector(".close") && !t.querySelector(".label") && !!t.querySelector(".pin-ico svg"); })()`, 3000));
    const wPin = await ev(`${tabQ("고정 시험.md")}.getBoundingClientRect().width`);
    const wOne = await ev(`${tabQ("환영해요.md")}.getBoundingClientRect().width`);
    check("고정: 고정 탭은 작다(보통 탭 폭의 절반 아래)", wPin > 0 && wPin < wOne / 2, `${wPin} / ${wOne}`);
    check("고정: 이름은 aria-label·title 로", (await ev(`${tabQ("고정 시험.md")}.getAttribute("aria-label")`)) === "고정 시험 (고정)");
    await sleep(900); // 배치 저장(debounce)
    check("고정: workspace.json 탭에 pinned 저장", await waitFor(`(async () => { const w = JSON.parse(await ${SC}.vault.readText(".odyssey/workspace.json")); return w.tabs.some((t) => t.path === "고정 시험.md" && t.pinned === true); })()`, 4000));
    await shot("pin-tab.png");
    await rclickP(tabQ("고정 시험.md"));
    const lq = await menuP();
    check("고정: 고정 탭 메뉴 = '고정 풀기', '닫기' 없음", lq[0] === "고정 풀기" && !lq.includes("닫기"), JSON.stringify(lq));
    await escP();
    // 가운데 누르기로도 닫히지 않는다
    await ev(`(${tabQ("고정 시험.md")}.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, button: 1 })), true)`);
    await sleep(200);
    check("고정: 가운데 누르기로 닫히지 않음", !!(await ev(`!!${tabQ("고정 시험.md")}`)));
    // 다른 탭 닫기 → 고정 탭은 남는다
    await rclickP(tabQ("환영해요.md"));
    await pickP("다른 탭 닫기");
    check("고정: '다른 탭 닫기' 뒤에도 고정 탭은 남는다", await waitFor(`(() => { const t = [...document.querySelectorAll(".tabbar .tab")].map((x) => x.dataset.path); return t.length === 2 && t[0] === "고정 시험.md" && t[1] === "환영해요.md"; })()`, 4000), await ev(`[...document.querySelectorAll(".tabbar .tab")].map((x) => x.dataset.path).join(",")`));
    await openP("우클릭 시험.md", true);
    await rclickP(tabQ("고정 시험.md"));
    await pickP("오른쪽 탭 닫기");
    check("고정: 고정 탭의 '오른쪽 탭 닫기'는 고정 아닌 탭만", await waitFor(`(() => { const t = [...document.querySelectorAll(".tabbar .tab")].map((x) => x.dataset.path); return t.length === 1 && t[0] === "고정 시험.md"; })()`, 4000), await ev(`[...document.querySelectorAll(".tabbar .tab")].map((x) => x.dataset.path).join(",")`));
    // 명령 팔레트: 지금 탭 고정·고정 풀기
    await openP("환영해요.md", true);
    await key("p", { ctrl: true, shift: true });
    await waitFor(`document.querySelector(".dialog.palette:not(.finder) input")`, 2000);
    await ev(`(() => { const i = document.querySelector(".dialog.palette input"); i.value = "탭 고정"; i.dispatchEvent(new Event("input")); return true; })()`);
    check("고정: 명령 창에 '지금 탭 고정·고정 풀기'", await waitFor(`[...document.querySelectorAll(".palette-item")].some((x) => x.querySelector("span")?.textContent === "지금 탭 고정·고정 풀기")`, 2000));
    await ev(`(() => { const i = [...document.querySelectorAll(".palette-item")].find((x) => x.querySelector("span")?.textContent === "지금 탭 고정·고정 풀기"); i && i.dispatchEvent(new MouseEvent("mousedown", { bubbles: true })); return !!i; })()`);
    check("고정: 명령으로 지금 탭(환영해요) 고정 → 고정 탭 둘", await waitFor(`document.querySelectorAll(".tabbar .tab.pinned").length === 2 && ${SC}.ws.tabs.find((t) => t.path === "환영해요.md").pinned === true`, 3000));
    await shot("pin-tab-two.png");
    // 풀기: 둘 다 풀면 pinned 필드가 없어진다
    for (const p of ["환영해요.md", "고정 시험.md"]) { await rclickP(tabQ(p)); await pickP("고정 풀기"); await sleep(150); }
    check("고정: 풀면 보통 탭(닫기 단추)·pinned 필드 없음", await waitFor(`document.querySelectorAll(".tabbar .tab.pinned").length === 0 && document.querySelectorAll(".tabbar .tab .close").length === document.querySelectorAll(".tabbar .tab").length && !${SC}.ws.tabs.some((t) => "pinned" in t)`, 3000));

    // B) 양옆 배치 한 번에 풀기
    const COLS = "# 풀기 시험\n\n앞 문단\n\n```columns\n왼쪽 하나\n\n왼쪽 둘\n---col---\n오른쪽 글\n---col---\n셋째 열\n```\n\n끝 문단\n";
    const FLAT = "# 풀기 시험\n\n앞 문단\n\n왼쪽 하나\n\n왼쪽 둘\n\n오른쪽 글\n\n셋째 열\n\n끝 문단\n";
    await putP("풀기 시험.md", COLS);
    check("풀기: 열 셋 노트가 열린다", (await openP("풀기 시험.md")) && await waitFor(`document.querySelectorAll(".cm-lp-columns .cm-lp-col").length === 3`, 3000));
    await shot("unfold-before.png");
    await rclickP(`document.querySelector(".cm-lp-colitem")`);
    const lu = await menuP();
    check("풀기: 열 안 블록 우클릭에 '양옆 배치 풀기'", lu.includes("양옆 배치 풀기") && lu.includes("열 밖으로 꺼내기"), JSON.stringify(lu));
    await pickP("양옆 배치 풀기");
    check("풀기: 왼쪽 열부터 위→아래로 펼쳐 원래 자리에", await waitFor(`${EC}.state.doc.toString() === ${JSON.stringify(FLAT)}`, 3000), JSON.stringify(await textP()));
    check("풀기: 열 위젯이 없어짐", await waitFor(`!document.querySelector(".cm-lp-columns")`, 3000));
    await shot("unfold-after.png");
    await ev(`(${SC}.view.editor.setEditing(true), ${EC}.focus(), true)`); // 편집 상태에서 Ctrl+Z(읽기 상태 키 처리는 기존 그대로)
    await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "z", code: "KeyZ", windowsVirtualKeyCode: 90, nativeVirtualKeyCode: 90, modifiers: 2 });
    await page("Input.dispatchKeyEvent", { type: "keyUp", key: "z", code: "KeyZ", windowsVirtualKeyCode: 90, nativeVirtualKeyCode: 90, modifiers: 2 });
    check("풀기: Ctrl+Z 한 번에 원래 열로", await waitFor(`${EC}.state.doc.toString() === ${JSON.stringify(COLS)}`, 3000), JSON.stringify(await textP()));
    // 열 위젯 자체(열 밖 자리) 우클릭 → 머리 '양옆 배치'·풀기
    await waitFor(`document.querySelector(".cm-lp-columns")`, 3000);
    await ev(`(() => { const w = document.querySelector(".cm-lp-columns"); if (!w) return false; const r = w.getBoundingClientRect(); w.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + 2, clientY: r.top + 2, button: 2, view: window })); return true; })()`);
    const lw = await menuP();
    check("풀기: 열 위젯 우클릭 → 머리 '양옆 배치'·'양옆 배치 풀기'·복제·삭제", (await ev(`document.querySelector(".menu .menu-head")?.textContent`)) === "양옆 배치" && lw.includes("양옆 배치 풀기") && lw.includes("삭제"), JSON.stringify(lw));
    await escP();
    // 블록 손잡이 메뉴
    const wr = await ev(`(() => { const w = document.querySelector(".cm-lp-columns"); if (!w) return null; const r = w.getBoundingClientRect(); return { x: r.left + 20, y: r.top + 10 }; })()`);
    if (wr) await page("Input.dispatchMouseEvent", { type: "mouseMoved", x: wr.x, y: wr.y, button: "none", buttons: 0, clickCount: 0 });
    const hOn = !!wr && await waitFor(`document.querySelector(".cm-block-handle.is-on")`, 2000);
    let lh = [];
    if (hOn) {
      const hr = await ev(`(() => { const r = document.querySelector(".cm-block-handle.is-on").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
      await page("Input.dispatchMouseEvent", { type: "mouseMoved", x: hr.x, y: hr.y, button: "none", buttons: 0, clickCount: 0 });
      await page("Input.dispatchMouseEvent", { type: "mousePressed", x: hr.x, y: hr.y, button: "left", buttons: 1, clickCount: 1 });
      await page("Input.dispatchMouseEvent", { type: "mouseReleased", x: hr.x, y: hr.y, button: "left", buttons: 0, clickCount: 1 });
      await waitFor(`document.querySelector(".menu")`, 2000);
      lh = await menuP();
    }
    check("풀기: 블록 손잡이 메뉴에도 '양옆 배치 풀기'", lh.includes("양옆 배치 풀기"), `${hOn} ${JSON.stringify(lh)}`);
    if (lh.includes("양옆 배치 풀기")) {
      await pickP("양옆 배치 풀기");
      check("풀기: 손잡이 메뉴로도 같은 결과", await waitFor(`${EC}.state.doc.toString() === ${JSON.stringify(FLAT)}`, 3000), JSON.stringify(await textP()));
    } else await escP();

    // C) 목록에서 숨기기·숨긴 페이지만 따로 보기(사용자 2026-10-25)
    await putP("숨김 시험.md", "# 숨김 시험\n\n본문\n");
    await ev(`(document.querySelector('.side-tabs .ib[data-view="files"]').click(), true)`);
    const rowH = `document.querySelector('.page-list .tree-item[data-path="숨김 시험.md"]')`;
    check("숨기기: 처음엔 목록에 보인다", await waitFor(`!!${rowH}`, 3000));
    await rclickP(rowH);
    const lh2 = await menuP();
    check("숨기기: 페이지 목록 우클릭에 '목록에서 숨기기'", lh2.includes("목록에서 숨기기"), JSON.stringify(lh2));
    await pickP("목록에서 숨기기");
    check("숨기기: 목록에서 빠지고 '숨긴 항목 1개' 표시", await waitFor(`!${rowH} && document.querySelector(".tree-hidden-link")?.textContent === "숨긴 항목 1개"`, 3000), await ev(`document.querySelector(".tree-hidden-link")?.textContent || "(없음)"`));
    check("숨기기: 파일은 그대로·app.json hiddenPages 에 저장", (await ev(`${SC}.index.files.has("숨김 시험.md")`)) && await waitFor(`${SC}.vault.readText(".odyssey/app.json").then((t) => JSON.parse(t).hiddenPages.includes("숨김 시험.md"))`, 3000));
    check("숨기기: 찾기 색인에는 그대로", await ev(`(() => { const r = ${SC}.index.search("숨김 시험", 20); return JSON.stringify(r).includes("숨김 시험.md"); })()`));
    await shot("hide-list.png");
    await ev(`(document.querySelector(".tree-hidden-link").click(), true)`);
    const rowV = `document.querySelector('.hidden-pages .tree-item[data-path="숨김 시험.md"]')`;
    check("숨기기: 숨긴 페이지 보기 = 숨긴 것만", await waitFor(`!!${rowV} && document.querySelectorAll(".hidden-pages .tree-item").length === 1`, 3000));
    await shot("hide-view.png");
    await ev(`(${rowV}.click(), true)`);
    check("숨기기: 숨긴 페이지 보기에서 열기", await waitFor(`${SC}.view && ${SC}.view.path === "숨김 시험.md"`, 4000));
    await ev(`(document.querySelector('.hidden-pages .tree-item[data-path="숨김 시험.md"] .hidden-unhide').click(), true)`);
    check("숨기기: 숨기기 풀기 → 숨긴 페이지 0개·app.json 에서 빠짐", await waitFor(`document.querySelectorAll(".hidden-pages .tree-item").length === 0`, 3000) && await waitFor(`${SC}.vault.readText(".odyssey/app.json").then((t) => !JSON.parse(t).hiddenPages.includes("숨김 시험.md"))`, 3000));
    await ev(`(document.querySelector('.side-tabs .ib[data-view="files"]').click(), true)`);
    check("숨기기: 풀면 목록에 다시·표시 없음", await waitFor(`!!${rowH} && !document.querySelector(".tree-hidden-link")`, 3000));
    await key("p", { ctrl: true, shift: true });
    await waitFor(`document.querySelector(".dialog.palette:not(.finder) input")`, 2000);
    await ev(`(() => { const i = document.querySelector(".dialog.palette input"); i.value = "숨긴 페이지"; i.dispatchEvent(new Event("input")); return true; })()`);
    check("숨기기: 명령 창에 '숨긴 페이지 보기'", await waitFor(`[...document.querySelectorAll(".palette-item")].some((x) => x.querySelector("span")?.textContent === "숨긴 페이지 보기")`, 2000));
    await escP();
    await ev(`window.__odyssey.openFile("환영해요.md").then(() => true)`);
  }

  // 11-12) 사용자 2026-10-25 마무리: 고정 탭은 어떤 닫기로도 안 닫힘 · 글 카드 위젯(원문은 단추·우클릭·Enter 로만) · 숨긴 줄 끝 속성(커서 줄에서도 숨김·안 깨짐)
  //        · 원문 수정 켜기(설정·명령) · 발췌 글 속성 빼기 · 숨긴 페이지 경로 따라가기·그래프·홈 · 캔버스 카드 = --bg-card(어둡게·밝게 캡처)
  {
    const SC = "window.__odyssey.S";
    const EC = `${SC}.view.editor.view`;
    const OD = "window.__odyssey";
    const textF = () => ev(`${EC}.state.doc.toString()`);
    const headF = () => ev(`${EC}.state.selection.main.head`);
    const putF = (p, t) => ev(`(async () => { await ${SC}.vault.writeText(${JSON.stringify(p)}, ${JSON.stringify(t)}); ${SC}.index.addFile({ path: ${JSON.stringify(p)}, kind: "file", mtime: Date.now(), size: ${t.length} }); ${SC}.index.setNote(${JSON.stringify(p)}, ${JSON.stringify(t)}); await ${OD}.refreshFiles(); return true; })()`);
    const openF = async (p, newTab = false) => { await ev(`${OD}.openFile(${JSON.stringify(p)}, { newTab: ${newTab} })`); return waitFor(`${SC}.view && ${SC}.view.path === ${JSON.stringify(p)} && ${SC}.view.editor && document.querySelector(".cm-editor.cm-lp-on")`, 6000); };
    const editF = () => ev(`(() => { ${SC}.view.editor.setEditing(true); ${EC}.focus(); return true; })()`);
    const selF = (pos) => ev(`(() => { const v = ${EC}; v.dispatch({ selection: { anchor: ${Number(pos)} }, userEvent: "select" }); v.focus(); return true; })()`);
    const KV = { End: 35, Home: 36, ArrowLeft: 37, ArrowUp: 38, ArrowRight: 39, ArrowDown: 40, Enter: 13, Backspace: 8, Delete: 46, z: 90 };
    const pressF = async (k, ctrl = false) => {
      const code = k === "z" ? "KeyZ" : k;
      await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code, windowsVirtualKeyCode: KV[k], nativeVirtualKeyCode: KV[k], modifiers: ctrl ? 2 : 0 });
      await page("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: KV[k], nativeVirtualKeyCode: KV[k], modifiers: ctrl ? 2 : 0 });
      await sleep(150);
    };
    const typeF = async (t) => { await page("Input.insertText", { text: t }); await sleep(150); };
    const rectF = (expr) => ev(`(() => { const e = ${expr}; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
    const clickAt = async (r, n = 1) => {
      for (let i = 1; i <= n; i++) {
        await page("Input.dispatchMouseEvent", { type: "mousePressed", x: r.x, y: r.y, button: "left", buttons: 1, clickCount: i });
        await page("Input.dispatchMouseEvent", { type: "mouseReleased", x: r.x, y: r.y, button: "left", buttons: 0, clickCount: i });
      }
      await sleep(200);
    };
    const menuF = () => ev(`[...document.querySelectorAll(".menu button")].map((b) => b.querySelector(".grow")?.textContent || "")`);
    const pickF = (label) => ev(`(() => { const b = [...document.querySelectorAll(".menu button")].find((x) => x.querySelector(".grow")?.textContent === ${JSON.stringify(label)}); if (!b) return false; b.click(); return true; })()`);
    const escF = async () => { await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 27 }); await page("Input.dispatchKeyEvent", { type: "keyUp", key: "Escape", code: "Escape", windowsVirtualKeyCode: 27, nativeVirtualKeyCode: 27 }); await sleep(120); };
    const rclickF = (expr) => ev(`(() => { const el = ${expr}; if (!el) return null; const r = el.getBoundingClientRect();
      const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + Math.min(r.width / 2, 30), clientY: r.top + Math.min(r.height / 2, 20), button: 2, buttons: 2, view: window });
      return { prevented: !el.dispatchEvent(e) }; })()`);
    const tabF = (p) => `[...document.querySelectorAll(".tabbar .tab")].find((x) => x.dataset.path === ${JSON.stringify(p)})`;
    const PIN_MSG = "고정된 탭이에요. 먼저 고정을 풀어 주세요";
    const toastSeen = () => ev(`[...document.querySelectorAll(".otoast-text")].some((x) => x.textContent === ${JSON.stringify(PIN_MSG)})`);
    const clearToasts = () => ev(`(async()=>{(await import("/toast.js")).toastClear();return true})()`);
    const lineF = (txt) => `[...document.querySelectorAll(".cm-content .cm-line")].find((x) => x.textContent.includes(${JSON.stringify(txt)}))`;
    const palette = async (label) => {
      await key("p", { ctrl: true, shift: true });
      await waitFor(`document.querySelector(".dialog.palette:not(.finder) input")`, 2000);
      await ev(`(() => { const i = document.querySelector(".dialog.palette input"); i.value = ${JSON.stringify(label)}; i.dispatchEvent(new Event("input")); return true; })()`);
      const ok = await waitFor(`[...document.querySelectorAll(".palette-item")].some((x) => x.querySelector("span")?.textContent === ${JSON.stringify(label)})`, 2000);
      if (ok) await ev(`(() => { const i = [...document.querySelectorAll(".palette-item")].find((x) => x.querySelector("span")?.textContent === ${JSON.stringify(label)}); i.dispatchEvent(new MouseEvent("mousedown", { bubbles: true })); return true; })()`);
      else await escF();
      await sleep(200);
      return ok;
    };

    // A) 고정 탭: Ctrl+W·가운데 누르기·Delete 모두 안 닫히고 알림
    await putF("고정 닫기.md", "# 고정 닫기\n\n본문\n");
    await openF("고정 닫기.md", true);
    await openF("환영해요.md", true);
    await openF("고정 닫기.md");
    await rclickF(tabF("고정 닫기.md"));
    await pickF("탭 고정");
    check("고정 닫기: 탭 고정됨", await waitFor(`${SC}.ws.tabs.some((t) => t.path === "고정 닫기.md" && t.pinned)`, 3000));
    const nTabs = await count(".tabbar .tab");
    await clearToasts();
    await ev(`document.activeElement && document.activeElement.blur()`);
    await key("w", { ctrl: true });
    await sleep(300);
    check("고정 닫기: Ctrl+W 로 안 닫힘 + 알림", (await count(".tabbar .tab")) === nTabs && !!(await ev(`!!${tabF("고정 닫기.md")}`)) && (await toastSeen()), `${await count(".tabbar .tab")}/${nTabs}`);
    await shot("pin-close-toast.png");
    await clearToasts();
    await ev(`(${tabF("고정 닫기.md")}.dispatchEvent(new MouseEvent("auxclick", { bubbles: true, button: 1 })), true)`);
    await sleep(300);
    check("고정 닫기: 가운데 누르기로 안 닫힘 + 알림", (await count(".tabbar .tab")) === nTabs && (await toastSeen()));
    await clearToasts();
    await ev(`(() => { const t = ${tabF("고정 닫기.md")}; t.focus(); t.dispatchEvent(new KeyboardEvent("keydown", { key: "Delete", bubbles: true, cancelable: true })); return true; })()`);
    await sleep(300);
    check("고정 닫기: 탭 Delete 로 안 닫힘 + 알림", (await count(".tabbar .tab")) === nTabs && (await toastSeen()));
    await clearToasts();
    await palette("지금 탭 닫기");
    check("고정 닫기: 명령 '지금 탭 닫기'도 안 닫힘", (await count(".tabbar .tab")) === nTabs && (await toastSeen()));
    await rclickF(tabF("고정 닫기.md"));
    await pickF("고정 풀기");
    await sleep(200);
    await openF("고정 닫기.md");
    await ev(`document.activeElement && document.activeElement.blur()`);
    await key("w", { ctrl: true });
    check("고정 닫기: 풀면 Ctrl+W 로 닫힌다", await waitFor(`!${tabF("고정 닫기.md")}`, 3000));
    await clearToasts();

    // B) 글 카드 위젯: 누르기·두 번 누르기·화살표로 안 열리고, 단추·우클릭·Enter 로만
    const CARDW = "# 카드 위젯\n\n앞 문단\n\n> [!card|🗂] 카드 제목\n> 카드 본문 [[읽기 시험]] 글\n\n뒤 문단\n";
    await putF("카드 위젯.md", CARDW);
    check("카드 위젯: 노트가 열린다", await openF("카드 위젯.md"));
    await editF();
    const isWidget = () => ev(`!!document.querySelector(".cm-lp-cardwidget") && ![...document.querySelectorAll(".cm-content .cm-line")].some((x) => x.textContent.includes("[!card"))`);
    check("카드 위젯: 편집 상태에서도 통째 위젯(원문 줄 안 보임)·'원문 고치기' 단추·링크", await waitFor(`!!document.querySelector(".cm-lp-cardwidget .cm-lp-edit") && !!document.querySelector('.cm-lp-cardwidget .callout[data-callout="card"]') && !!document.querySelector(".cm-lp-cardwidget a")`, 3000) && (await isWidget()));
    const bodyR = await rectF(`document.querySelector(".cm-lp-cardwidget .callout-body")`);
    if (bodyR) await clickAt(bodyR, 1);
    check("카드 위젯: 누르기로 안 열림", await isWidget());
    if (bodyR) await clickAt(bodyR, 2);
    check("카드 위젯: 두 번 누르기로 안 열림", await isWidget());
    check("카드 위젯: 누르기·두 번 누르기로 노트가 안 바뀜", (await textF()) === CARDW);
    await shot("card-widget.png");
    const before = CARDW.indexOf("앞 문단");
    await selF(before);
    let passOk = true;
    for (let i = 0; i < 4; i++) { await pressF("ArrowDown"); if (!(await isWidget())) passOk = false; }
    check("카드 위젯: 화살표로 지나가도 안 열림", passOk, String(await headF()));
    const cardFrom = CARDW.indexOf("> [!card");
    await selF(cardFrom);
    await pressF("Enter");
    check("카드 위젯: 카드 앞에서 Enter → 원문 열림(줄 바꿈 아님)", await waitFor(`!document.querySelector(".cm-lp-cardwidget")`, 2000) && (await textF()) === CARDW, JSON.stringify((await textF()).slice(0, 60)));
    await shot("card-widget-raw.png");
    await selF(CARDW.length);
    check("카드 위젯: 커서가 나가면 다시 위젯", await waitFor(`!!document.querySelector(".cm-lp-cardwidget")`, 3000));
    await ev(`(document.querySelector(".cm-lp-cardwidget .cm-lp-edit").click(), true)`);
    check("카드 위젯: '원문 고치기' 단추 → 원문", await waitFor(`!document.querySelector(".cm-lp-cardwidget")`, 2000));
    await selF(CARDW.length);
    await waitFor(`!!document.querySelector(".cm-lp-cardwidget")`, 3000);
    await rclickF(`document.querySelector(".cm-lp-cardwidget .callout-body")`);
    const lcw = await menuF();
    check("카드 위젯: 우클릭 메뉴에 '원문 고치기'", lcw.includes("원문 고치기"), JSON.stringify(lcw));
    if (lcw.includes("원문 고치기")) {
      await pickF("원문 고치기");
      check("카드 위젯: 우클릭 '원문 고치기' → 원문", await waitFor(`!document.querySelector(".cm-lp-cardwidget")`, 2000));
    } else await escF();

    // C) 줄 끝 속성: 커서 줄에서도 숨김 + 커서·입력·지우기로 안 깨짐
    const MK = "빨간 문단 {.red}\n다음 줄\n끝 {.pink .bg-pink}\n";
    await putF("속성 숨김.md", MK);
    check("속성: 노트가 열린다", await openF("속성 숨김.md"));
    await editF();
    await selF(2);
    check("속성: 커서 줄에서도 {.red} 숨김·색은 보임", await waitFor(`(() => { const l = ${lineF("빨간 문단")}; return !!l && !l.textContent.includes("{.red}"); })()`, 2000), await ev(`${lineF("빨간 문단")}?.textContent || ""`));
    await shot("mark-hidden-cursor.png");
    await pressF("End");
    check("속성: End → 속성 앞에 선다", (await headF()) === 5, String(await headF()));
    await typeF("가");
    check("속성: 줄 끝에 친 글은 속성 앞에(속성은 줄 끝 그대로)", (await textF()).split("\n")[0] === "빨간 문단가 {.red}", JSON.stringify((await textF()).split("\n")[0]));
    await pressF("ArrowRight");
    check("속성: → 로 속성을 건너 다음 줄 처음", (await headF()) === "빨간 문단가 {.red}\n".length, String(await headF()));
    await pressF("Backspace");
    check("속성: 다음 줄 처음 Backspace → 줄 잇고 속성은 이은 줄 끝", (await textF()).split("\n")[0] === "빨간 문단가다음 줄 {.red}", JSON.stringify((await textF()).split("\n")[0]));
    await pressF("z", true);
    await pressF("z", true);
    await sleep(200);
    check("속성: Ctrl+Z 로 원래대로", (await textF()) === MK, JSON.stringify(await textF()));
    await ev(`(() => { const v = ${EC}; v.dispatch({ changes: { from: 0, to: v.state.doc.length, insert: ${JSON.stringify(MK)} } }); return true; })()`);
    await selF(5);
    await pressF("Delete");
    check("속성: 속성 앞 Delete → 속성 안 깨지고 다음 줄과 이음", (await textF()).split("\n")[0] === "빨간 문단다음 줄 {.red}", JSON.stringify((await textF()).split("\n")[0]));
    await pressF("z", true);
    await sleep(200);
    // 원문 수정 켜기(명령 창) → 예전처럼 커서 줄에서 보임, 끄면 다시 숨김
    check("원문 수정: 명령 창 '원문 수정 켜기'", await palette("원문 수정 켜기"));
    await selF(2);
    check("원문 수정: 켜면 커서 줄 속성 원문이 보인다", await waitFor(`(() => { const l = ${lineF("빨간 문단")}; return !!l && l.textContent.includes("{.red}"); })()`, 2000) && (await ev(`localStorage.getItem("odyssey.rawEdit")`)) === "1");
    await shot("mark-raw-on.png");
    check("원문 수정: 명령 창 '원문 수정 끄기'", await palette("원문 수정 끄기"));
    await selF(3);
    check("원문 수정: 끄면 다시 숨김", await waitFor(`(() => { const l = ${lineF("빨간 문단")}; return !!l && !l.textContent.includes("{.red}"); })()`, 2000) && (await ev(`localStorage.getItem("odyssey.rawEdit")`)) === "0");
    // 설정 창: 편집기 쪽 '원문 수정' 상자(기본 끔) → 켜고 저장하면 켜짐
    await click('.side-foot .ib[aria-label="설정"]');
    check("원문 수정: 설정 창에 '원문 수정' 상자(지금 끔)", await waitFor(`document.querySelector(".dialog .set-raw-edit") && !document.querySelector(".dialog .set-raw-edit").checked`, 3000));
    await shot("settings-raw-edit.png");
    await ev(`(document.querySelector(".dialog .set-raw-edit").click(), true)`);
    await ev(`[...document.querySelectorAll(".dialog .btn")].find((b) => b.textContent === "저장").click()`);
    await waitFor(`!document.querySelector(".dialog")`, 3000);
    check("원문 수정: 설정에서 켜고 저장 → 켜짐", (await ev(`localStorage.getItem("odyssey.rawEdit")`)) === "1" && (await ev(`${SC}.view.editor.rawEdit`)) === true);
    await ev(`(${OD}.setRawEditPref(false), true)`);
    // 색 바꾸기(블록 우클릭 '색')는 숨긴 속성 그대로 쓸 수 있다
    await rclickF(lineF("빨간 문단"));
    const lcol = await menuF();
    check("속성: 우클릭 메뉴에 '색'(숨긴 속성 바꾸기·빼기)", lcol.some((x) => x.startsWith("색")), JSON.stringify(lcol));
    await escF();

    // D) 발췌: 홈 최근 카드에 속성 글이 안 보임
    await ev(`(${OD}.openHome(), true)`);
    await waitFor(`document.querySelector('.home-view .home-card[data-path="속성 숨김.md"]')`, 4000);
    const snip = await ev(`document.querySelector('.home-view .home-card[data-path="속성 숨김.md"] .home-card-snip')?.textContent ?? null`);
    check("발췌: 홈 카드 첫 줄에 {.red} 없이 글만", snip === "빨간 문단", JSON.stringify(snip));

    // E) 숨긴 페이지: 그래프·홈에서 빠지고, 이름 바꾸기·휴지통·되살리기를 따라간다
    await putF("숨김 대상.md", "# 숨김 대상\n\n본문\n");
    await putF("숨김 링크원.md", "# 숨김 링크원\n\n[[숨김 대상]] 으로\n");
    await openF("숨김 대상.md");
    await ev(`(async () => { const b = ${SC}.settings.bookmarks || (${SC}.settings.bookmarks = []); if (!b.includes("숨김 대상.md")) b.push("숨김 대상.md"); return true; })()`);
    await ev(`${OD}.hidePages(["숨김 대상.md"], true).then(() => true)`);
    await clearToasts();
    check("숨김: app.json 에 저장", await waitFor(`${SC}.vault.readText(".odyssey/app.json").then((t) => JSON.parse(t).hiddenPages.includes("숨김 대상.md"))`, 3000));
    await ev(`(${OD}.openHome(), true)`);
    await waitFor(`document.querySelector(".home-view .home-card")`, 4000);
    check("숨김: 홈 최근·즐겨찾기에 안 보임", (await count('.home-view .home-card[data-path="숨김 대상.md"]')) === 0 && (await count('.home-view .home-fav[data-path="숨김 대상.md"]')) === 0 && (await count('.home-view .home-card[data-path="속성 숨김.md"]')) === 1);
    await shot("home-hidden.png");
    await click('.ribbon .ib[aria-label^="그래프"]');
    await waitFor(`${SC}.view && ${SC}.view.graph && ${SC}.view.graph.graph`, 4000);
    await sleep(300);
    const gIds = () => ev(`${SC}.view.graph.graph.nodes.map((n) => n.id)`);
    let ids = await gIds();
    check("숨김: 전체 그래프에서 숨긴 노드 빠짐(링크원은 있음)", !ids.includes("숨김 대상.md") && ids.includes("숨김 링크원.md"), String(ids.length));
    check("숨김: 그래프 설정 패널 스위치 '숨긴 페이지'(기본 끔)", (await ev(`(() => { const c = document.querySelector('.view .graph-panel input.switch[aria-label="숨긴 페이지"]'); return c ? String(c.checked) : null; })()`)) === "false");
    await ev(`(document.querySelector('.view .graph-panel input.switch[aria-label="숨긴 페이지"]').click(), true)`);
    await sleep(300);
    ids = await gIds();
    check("숨김: 칩을 켜면 숨긴 노드도 보임", ids.includes("숨김 대상.md"));
    await shot("graph-hidden-on.png");
    await ev(`(document.querySelector('.view .graph-panel input.switch[aria-label="숨긴 페이지"]').click(), true)`);
    await sleep(300);
    ids = await gIds();
    check("숨김: 칩을 끄면 다시 빠짐", !ids.includes("숨김 대상.md"));
    await ev(`${OD}.hidePages(["숨김 대상.md"], false).then(() => true)`);
    await sleep(300);
    check("숨김: 숨기기를 풀면 그래프에 바로 다시 그림", (await gIds()).includes("숨김 대상.md"));
    await ev(`${OD}.hidePages(["숨김 대상.md"], true).then(() => true)`);
    await sleep(300);
    check("숨김: 다시 숨기면 바로 빠짐", !(await gIds()).includes("숨김 대상.md"));
    await shot("graph-hidden-off.png");
    await clearToasts();
    // 이름 바꾸기
    await ev(`${OD}.movePath("숨김 대상.md", "숨김 새이름.md").then(() => true)`);
    check("숨김 따라가기: 이름을 바꾸면 app.json 도 새 이름", await waitFor(`${SC}.vault.readText(".odyssey/app.json").then((t) => { const h = JSON.parse(t).hiddenPages; return h.includes("숨김 새이름.md") && !h.includes("숨김 대상.md"); })`, 4000));
    // 휴지통 → 빠짐, 되살리기 → 다시
    await ev(`(${OD}.trashPaths(["숨김 새이름.md"]), true)`);
    await waitFor(`document.querySelector(".dialog .btn.danger")`, 3000);
    await click(".dialog .btn.danger");
    check("숨김 따라가기: 휴지통으로 보내면 목록에서 빠짐", await waitFor(`${SC}.vault.readText(".odyssey/app.json").then((t) => !JSON.parse(t).hiddenPages.includes("숨김 새이름.md"))`, 4000));
    await ev(`${OD}.treeUndo().then(() => true)`);
    check("숨김 따라가기: 되살리면 다시 숨김", await waitFor(`${SC}.vault.readText(".odyssey/app.json").then((t) => JSON.parse(t).hiddenPages.includes("숨김 새이름.md"))`, 4000) && await waitFor(`${SC}.vault.exists("숨김 새이름.md")`, 3000));
    await ev(`${OD}.hidePages(["숨김 새이름.md"], false).then(() => true)`);
    await clearToasts();

    // F) 캔버스 카드 바탕 = --bgimg-raised(카드 바탕 진하기) · 내보내기 값(--bg-card)
    await putF("카드색.canvas", JSON.stringify({ nodes: [{ id: "c1", type: "text", text: "캔버스 카드 글", x: 0, y: 0, width: 260, height: 120 }, { id: "c2", type: "text", text: "둘째 카드", x: 320, y: 0, width: 220, height: 120 }], edges: [] }));
    await ev(`${OD}.openFile("카드색.canvas")`);
    check("캔버스 카드: 열린다", await waitFor(`document.querySelector(".view .cv .cv-node")`, 4000));
    await sleep(300);
    const cardVar = () => ev(`(() => { const e = document.createElement("span"); e.style.background = "var(--bg-card)"; document.body.append(e); const c = getComputedStyle(e).backgroundColor; e.remove(); return c; })()`);
    const cvBg = () => css(".view .cv .cv-node", "background-color");
    const darkBg = await cvBg();
    check("캔버스 카드: 바탕 = --bgimg-raised(카드 바탕 진하기, 반투명)", /0\.\d+\)$/.test(darkBg), darkBg);
    console.log(`캔버스 카드 바탕(어둡게): ${darkBg}`);
    await shot("canvas-card-dark.png");
    const expDark = await ev(`getComputedStyle(document.documentElement).getPropertyValue("--bg-card").trim()`);
    check("내보내기: --bg-card 값이 색으로 읽힌다(어둡게)", /^(#|rgb)/.test(expDark), expDark);
    await ev(`${OD}.openFile("환영해요.md").then(() => true)`);
    await waitFor(`document.querySelector(".doc-title") && document.querySelector(".doc-title").value === "환영해요"`, 4000);
  }

  // 12) 딥 하나(R0645, 사용자 2026-11-22 "딥만 남기고 배경 번짐도 빼줘"): 번짐·테마 고르기 잔재 없음·판 불투명·떠 있는 창 불투명·설정 '카드 바탕' 한 줄·옛 키 그대로·글자 대비
  {

    const BGQ = "document.documentElement";
    let bgProbeN = 0;
    // 새 화면이 뜰 때까지 — 표시가 없으면 아직 안 넘어간 옛 화면을 보고 지나가 다음 누르기가 사라진다
    const reloaded = async () => { await ev(`window.__before = true`); await page("Page.reload", {}); return waitFor(`!window.__before && document.querySelector(".shell .doc-title, .start")`, 8000); };
    const openSet = async () => { await click('.side-foot .ib[aria-label="설정"]'); return waitFor(`document.querySelector(".dialog .set-card")`, 3000); };
    const closeSet = async (save) => {
      if (save) await ev(`[...document.querySelectorAll(".dialog .btn")].find((b) => b.textContent === "저장").click()`);
      else await ev(`[...document.querySelectorAll(".dialog .btn")].find((b) => b.textContent === "취소").click()`);
      return waitFor(`!document.querySelector(".dialog")`, 3000);
    };
    const setRange = (_id, v) => ev(`(() => { const r = document.querySelector(".dialog .set-card"); r.value = "${v}"; r.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`);
    const prop = (p) => ev(`getComputedStyle(${BGQ}).getPropertyValue("${p}").trim()`);
    // 글자를 숨긴 채 그 자리 바탕을 찍어, 바탕 점마다 글자색과의 대비를 잰다(가장 나쁜 점·1% 점)
    const contrast = async (areaSel, textSel, colorVar = "") => {
      const info = await ev(`(() => { const a = document.querySelector(${JSON.stringify(areaSel)}); const t = document.querySelector(${JSON.stringify(textSel)}); if (!a || !t) return null;
        const r = a.getBoundingClientRect(); return { x: Math.max(0, r.x), y: Math.max(0, r.y), w: Math.min(innerWidth, r.right) - Math.max(0, r.x), h: Math.min(innerHeight, r.bottom) - Math.max(0, r.y), color: ${colorVar ? `(() => { const e = document.createElement("span"); e.style.color = "var(${colorVar})"; document.body.append(e); const c = getComputedStyle(e).color; e.remove(); return c; })()` : "getComputedStyle(t).color"} }; })()`);
      if (!info || info.w < 10 || info.h < 10) return null;
      await ev(`(() => { const s = new CSSStyleSheet(); s.replaceSync(".bg-probe *, .bg-probe *::placeholder { color: transparent !important; -webkit-text-fill-color: transparent !important; caret-color: transparent !important; text-decoration-color: transparent !important; } .bg-probe svg, .bg-probe img, .bg-probe input, .bg-probe .cm-cursor, .bg-probe hr { visibility: hidden !important; } .bg-probe * { border-color: transparent !important; outline-color: transparent !important; }"); window.__bgProbe = s; document.adoptedStyleSheets = [...document.adoptedStyleSheets, s]; ${BGQ}.classList.add("bg-probe"); return true; })()`);
      await sleep(300);
      const shotR = await page("Page.captureScreenshot", { format: "png", clip: { x: info.x, y: info.y, width: info.w, height: info.h, scale: 1 } });
      writeFileSync(join(outDir, `bg-probe-${++bgProbeN}.png`), Buffer.from(shotR.data, "base64")); // 글자를 숨긴 바탕(대비 잰 그림)
      await ev(`(() => { ${BGQ}.classList.remove("bg-probe"); document.adoptedStyleSheets = document.adoptedStyleSheets.filter((x) => x !== window.__bgProbe); return true; })()`);
      return ev(`(async () => {
        const b = atob(${JSON.stringify(shotR.data)}); const u = new Uint8Array(b.length); for (let i = 0; i < b.length; i++) u[i] = b.charCodeAt(i);
        const bmp = await createImageBitmap(new Blob([u], { type: "image/png" }));
        const c = new OffscreenCanvas(bmp.width, bmp.height); const g = c.getContext("2d"); g.drawImage(bmp, 0, 0);
        const d = g.getImageData(0, 0, bmp.width, bmp.height).data;
        const lin = (v) => { v /= 255; return v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4; };
        const L = (r, g2, b2) => 0.2126 * lin(r) + 0.7152 * lin(g2) + 0.0722 * lin(b2);
        const m = ${JSON.stringify(info.color)}.match(/[\\d.]+/g).map(Number); const Lt = L(m[0], m[1], m[2]);
        const cr = []; let worst = 1e9, at = 0; for (let i = 0; i < d.length; i += 16) { const Lb = L(d[i], d[i + 1], d[i + 2]); const v = (Math.max(Lt, Lb) + 0.05) / (Math.min(Lt, Lb) + 0.05); cr.push(v); if (v < worst) { worst = v; at = i / 4; } }
        cr.sort((a, b2) => a - b2);
        return { min: +cr[0].toFixed(2), p1: +cr[Math.floor(cr.length * 0.01)].toFixed(2), median: +cr[Math.floor(cr.length / 2)].toFixed(2), n: cr.length, at: [at % bmp.width, Math.floor(at / bmp.width)], text: ${JSON.stringify(info.color)} };
      })()`);
    };


    const homeCards = async (name, mode) => {
      await ev(`(window.__odyssey.openHome(), true)`);
      await waitFor(`document.querySelector(".home-view .home-card")`, 4000);
      await sleep(300);
      const bgc = await css(".home-view .home-card", "background-color");
      console.log(`홈 카드 바탕(${mode}): ${bgc} · 왼쪽 칸 ${await css(".side", "background-color")}`);
      await shot(name);
      const c = await contrast(".home-view .home-card", ".home-view .home-card-title");
      console.log(`대비(${mode}, 홈 카드 제목): ` + JSON.stringify(c));
      check(`홈 카드(${mode}): 제목 대비 4.5:1 이상`, !!c && c.min >= 4.5, JSON.stringify(c));
      return bgc;
    };
    const putBg = (pth, t) => ev(`(async () => { const S = window.__odyssey.S; await S.vault.writeText(${JSON.stringify(pth)}, ${JSON.stringify(t)}); S.index.addFile({ path: ${JSON.stringify(pth)}, kind: "file", mtime: Date.now(), size: ${t.length} }); S.index.setNote(${JSON.stringify(pth)}, ${JSON.stringify(t)}); await window.__odyssey.refreshFiles(); return true; })()`);
    const CARDBG = "# 투명 카드\n\n> [!card|🗂] 카드 제목 글\n> 카드 본문 글이 여기에 있어요 가나다라마바사\n> 둘째 줄 본문 글 0123456789\n\n끝\n";
    const noteCardCheck = async (mode) => {
      await ev(`window.__odyssey.openFile("투명 카드.md").then(() => true)`);
      await waitFor(`window.__odyssey.S.view && window.__odyssey.S.view.path === "투명 카드.md" && document.querySelector('.cm-lp-cardwidget .callout[data-callout="card"] .callout-body p')`, 5000);
      await sleep(300);
      const bgc = await css('.cm-lp-cardwidget .callout[data-callout="card"]', "background-color");
      console.log(`노트 카드 바탕(${mode}): ${bgc}`);
      check(`배경: ${mode} 노트 카드 바탕 반투명(칸 뒤 그림이 비침)`, /0\.\d+\)$/.test(bgc), bgc);
      await shot("bg-dark-notecard.png");
      const c = await contrast('.cm-lp-cardwidget .callout[data-callout="card"] .callout-body p', '.cm-lp-cardwidget .callout[data-callout="card"] .callout-body p');
      console.log(`대비(${mode}, 노트 카드 글): ` + JSON.stringify(c));
      check(`배경: ${mode} 노트 카드 글 대비 4.5:1 이상`, !!c && c.min >= 4.5, JSON.stringify(c));
    };
    await putBg("투명 카드.md", CARDBG);

    await ev(`window.__odyssey.openFile("환영해요.md").then(() => true)`);
    await waitFor(`document.querySelector(".doc-title") && document.querySelector(".doc-title").value === "환영해요"`, 4000);
    await sleep(300);
    // 잔재 없음: 번짐 층·canvas·테마 속성·창 뒤 흐림이 없다
    check("딥: 번짐 층(.app-bg)·canvas·data-bg·data-skin 없음", (await count(".app-bg")) === 0 && (await count("canvas.app-bg-img")) === 0 && (await ev(`${BGQ}.dataset.bg`)) === undefined && (await ev(`${BGQ}.dataset.skin`)) === undefined);
    check("딥: 창 바탕 #0c0d11 한 가지·번짐 색·칸 불투명 토큰 없음", (await prop("--bg")) === "#0c0d11" && (await prop("--aur-1")) === "" && (await prop("--bgimg-panel")) === "");
    // 판은 불투명: 맨 바깥 칸 그림은 그라데이션 하나·알파 없음, 칸 뒤 흐림 없음
    for (const q of [".ribbon", ".side", ".main", ".right-wrap"]) {
      const img = await css(q, "background-image");
      check(`딥: ${q} 판은 불투명 그라데이션(알파·반투명 없음)`, /linear-gradient/.test(img) && !/rgba|\/ 0\./.test(img.replace(/url\([^)]*\)/g, "")), img.slice(0, 160));
    }
    check("딥: 칸 뒤 흐림 없음·바탕은 판 두 끝(#23262f → #0d0e12)", (await css(".view-host", "backdrop-filter")) === "none" && /rgb\(35, 38, 47\)/.test(await css(".side", "background-image")) && /rgb\(13, 14, 18\)/.test(await css(".side", "background-image")));
    await shot("bg-dark-default.png");
    const cBody = await contrast(".view-host .page", ".cm-content");
    console.log("대비(딥, 본문): " + JSON.stringify(cBody));
    check("배경: 딥 본문 대비 4.5:1 이상(가장 나쁜 점)", !!cBody && cBody.min >= 4.5, JSON.stringify(cBody));
    const cSide = await contrast(".side .side-body", ".tree-item");
    console.log("대비(딥, 왼쪽 칸 항목): " + JSON.stringify(cSide));
    check("배경: 딥 왼쪽 칸 항목 대비 4.5:1 이상", !!cSide && cSide.min >= 4.5, JSON.stringify(cSide));
    // 홈 카드(판 위 카드·상자)는 카드 바탕 진하기(기본 15%)
    await ev(`(window.__odyssey.openHome(), true)`);
    await waitFor(`document.querySelector(".home-view .home-card")`, 4000);
    const hc = await css(".home-view .home-card", "background-color");
    check("배경: 홈 카드는 카드 바탕 15% 반투명", /0\.15\)$/.test(hc), hc);
    await shot("bg-dark-home.png");
    await shot("home-cards-dark-on.png");
    const cCard = await contrast(".home-view .home-card", ".home-view .home-card-title");
    console.log("대비(딥, 홈 카드 제목): " + JSON.stringify(cCard));
    check("배경: 딥 홈 카드 제목 대비 4.5:1 이상", !!cCard && cCard.min >= 4.5, JSON.stringify(cCard));
    await noteCardCheck("딥");
    await ev(`window.__odyssey.openFile("환영해요.md").then(() => true)`);
    await waitFor(`document.querySelector(".doc-title") && document.querySelector(".doc-title").value === "환영해요"`, 4000);

    // 설정 '모양': 한 줄 '카드 바탕'(미닫이 0~60·숫자 칸·기본값)뿐, 번짐·테마·칸 불투명·스위치·색은 없다
    const setNum = (v) => ev(`(() => { const r = document.querySelector(".dialog .set-card-n"); r.focus(); r.value = "${v}"; r.dispatchEvent(new Event("input", { bubbles: true })); r.dispatchEvent(new Event("change", { bubbles: true })); return r.value; })()`);
    check("설정 모양: 열린다·미닫이 하나(0~60·1 단위)·숫자 칸 하나·기본 15", (await openSet()) && (await count(".dialog .bg-knob .bg-range")) === 1 && (await count(".dialog .bg-knob .bg-num")) === 1 && (await ev(`(() => { const r = document.querySelector(".dialog .set-card"), n = document.querySelector(".dialog .set-card-n"); return [r.min, r.max, r.step, r.value, n.value].join(",") === "0,60,1,15,15"; })()`)));
    check("설정 모양: 테마 고르기·스위치·색 입력·번짐 글이 없다", (await count('.dialog select[aria-label="테마"]')) === 0 && (await count(".dialog .bg-settings input[type=color], .dialog .bg-switch, .dialog .bg-skin, .dialog .bg-corner")) === 0 && !/번짐|테마|칸 불투명|세기|퍼짐|블랙홀|별빛|밝/.test(await ev(`document.querySelector(".dialog .bg-settings").textContent`)));
    check("설정 모양: 판이 넘치거나 겹치지 않는다(가로 넘침 없음·항목 겹침 없음)", await ev(`(() => { const d = document.querySelector(".dialog .bg-settings"), c = d.closest(".set-content") || d; if (c.scrollWidth > c.clientWidth + 1) return false; const r = [...d.querySelectorAll(".bg-knob, .bg-foot")].map((e) => e.getBoundingClientRect()); for (let i = 1; i < r.length; i++) if (r[i].top < r[i - 1].bottom - 1) return false; return true; })()`));
    await shot("bg-settings-blur-only.png");
    // 떠 있는 창: 불투명 판(그라데이션 + 창 바탕), 테두리·그늘, 뒤 흐림 없음
    const dg = await css(".dialog", "background-image"), dc = await css(".dialog", "background-color");
    check("떠 있는 창(설정): 불투명 판색·테두리·그늘·뒤 흐림 없음", /linear-gradient/.test(dg) && !/rgba/.test(dg) && !/0\.\d+\)$/.test(dc) && (await css(".dialog", "backdrop-filter")) === "none" && (await css(".dialog", "box-shadow")) !== "none", `${dc} / ${dg.slice(0, 100)}`);
    check("떠 있는 창(설정): 뒤에 흰 줄을 깔아도 창 안 화소가 안 바뀐다(불투명)", await ev(`(() => { const d = document.querySelector(".dialog"); return getComputedStyle(d).opacity === "1"; })()`));
    // 설정을 끌면 바로 바뀌고, 취소하면 되돌리고, 저장하면 이 기기에 한 숫자로 기억
    await setRange("card", 40);
    check("설정 모양: 미닫이를 끌면 숫자 칸·화면이 바로 바뀐다", (await ev(`document.querySelector(".dialog .set-card-n").value`)) === "40" && (await prop("--bgimg-card")) === "40%");
    check("설정 모양: 숫자 칸에 직접 입력 → 미닫이 따라옴, 범위 밖은 잘라 맞춤(999 → 60)", (await setNum(17)) === "17" && (await ev(`document.querySelector(".dialog .set-card").value`)) === "17" && (await setNum(999)) === "60");
    check("설정 모양: 숫자 칸 화살표 키 1 단위(stepUp)", await ev(`(() => { const n = document.querySelector(".dialog .set-card-n"); n.value = "20"; n.stepUp(); return n.value === "21"; })()`));
    await shot("bg-settings-wide.png");
    // 좁은 폭(폰 360px)·낮은 높이(360px)에서도 항목이 넘치거나 겹치지 않는다
    for (const [w, hh, name] of [[360, 740, "bg-settings-phone.png"], [360, 360, "bg-settings-phone-short.png"], [820, 700, "bg-settings-tablet.png"]]) {
      await page("Emulation.setDeviceMetricsOverride", { width: w, height: hh, deviceScaleFactor: 1, mobile: false });
      await sleep(300);
      await ev(`(() => { const d = document.querySelector(".dialog .bg-settings"); d.scrollIntoView({ block: "start" }); return true; })()`);
      await shot(name);
      check(`설정 모양: ${w}×${hh} 에서 가로 넘침·항목 겹침 없음`, await ev(`(() => { const d = document.querySelector(".dialog"), b = document.querySelector(".dialog .bg-settings"), c = b.closest(".set-content") || b; if (d.scrollWidth > d.clientWidth + 1 || c.scrollWidth > c.clientWidth + 1) return false; const r = [...b.querySelectorAll(".bg-knob, .bg-foot")].map((e) => e.getBoundingClientRect()); for (let i = 1; i < r.length; i++) if (r[i].top < r[i - 1].bottom - 1) return false; return true; })()`));
    }
    await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
    await sleep(300);
    check("설정 모양: 취소하면 되돌림(덧씌운 값 없음·키 없음)", (await closeSet(false)) && (await ev(`${BGQ}.style.getPropertyValue("--bgimg-card")`)) === "" && (await ev(`localStorage.getItem("odyssey.card")`)) === null);
    await openSet(); await setRange("card", 33);
    check("설정 모양: 저장하면 이 기기에 한 숫자로 기억(odyssey.card)", (await closeSet(true)) && (await ev(`localStorage.getItem("odyssey.card")`)) === "33");
    await openSet();
    check("설정 모양: 다시 열면 저장한 값(숫자 칸도)", (await ev(`document.querySelector(".dialog .set-card").value + "," + document.querySelector(".dialog .set-card-n").value`)) === "33,33");
    await ev(`document.querySelector(".dialog .set-card-reset").click()`);
    check("설정 모양: 기본값 단추 = 15", (await ev(`document.querySelector(".dialog .set-card-n").value`)) === "15");
    await closeSet(true);
    check("설정 모양: 기본값으로 저장하면 키가 비어 있다", (await ev(`localStorage.getItem("odyssey.card")`)) === null);

    // 카드 바탕 막대: 0 = 바탕 투명(테두리만) · 기본 15% · 최대 60%
    await ev(`(window.__odyssey.openHome(), true)`);
    await waitFor(`document.querySelector(".home-view .home-card")`, 4000);
    const cardAt = async (v, name) => {
      await openSet(); await setRange("card", v); await closeSet(true); await sleep(250);
      const c = await css(".home-view .home-card", "background-color");
      console.log(`홈 카드 바탕(카드 바탕 ${v}%): ${c}`);
      await shot(name);
      return c;
    };
    const c0 = await cardAt(0, "bg-card-0.png");
    check("카드 바탕: 0 이면 카드 바탕 투명·테두리는 그대로", /,\s*0\)$|\/\s*0\)$/.test(c0) && (await css(".home-view .home-card", "border-top-width")) !== "0px", c0);
    const c60 = await cardAt(60, "bg-card-60.png");
    check("카드 바탕: 60 이면 0.6", /0\.6\)$/.test(c60), c60);
    check("카드 바탕: 저장하면 이 기기에 기억(odyssey.card = 60)", (await ev(`localStorage.getItem("odyssey.card")`)) === "60");
    const c15 = await cardAt(15, "bg-card-15-default.png");
    check("카드 바탕: 15(기본) 이면 0.15", /0\.15\)$/.test(c15), c15);
    await cardAt(30, "bg-card-30.png");
    await ev(`window.__odyssey.openFile("환영해요.md").then(() => true)`);
    await waitFor(`document.querySelector(".doc-title") && document.querySelector(".doc-title").value === "환영해요"`, 4000);

    // 인쇄(PDF)에는 판 그림·큰 아이콘이 없다(화면 전용)
    await page("Emulation.setEmulatedMedia", { media: "print" });
    check("딥: 인쇄에는 판 그라데이션·큰 아이콘 없음", (await css(".main", "background-image")) === "none");
    await page("Emulation.setEmulatedMedia", { media: "" });

    // 새로 고침 뒤에도 카드 바탕 기억, 옛 키(odyssey.bg·odyssey.skin)는 읽지도 지우지도 않는다
    const OLD_BG = JSON.stringify({ v: 3, s1: 50, s2: 7, on: false, card: 5 });
    await ev(`(localStorage.setItem("odyssey.bg", ${JSON.stringify(OLD_BG)}), localStorage.setItem("odyssey.skin", "base"), true)`);
    await reloaded();
    await sleep(500);
    check("딥: 새로 고침 뒤에도 카드 바탕 30% 기억", (await prop("--bgimg-card")) === "30%", await prop("--bgimg-card"));
    check("딥: 옛 키(odyssey.bg·odyssey.skin)가 있어도 번짐·기본 테마·옛 카드 값(5)을 안 쓴다·지우지도 않는다", (await count(".app-bg")) === 0 && (await ev(`${BGQ}.dataset.skin`)) === undefined && (await prop("--bg")) === "#0c0d11" && (await ev(`localStorage.getItem("odyssey.bg")`)) === OLD_BG && (await ev(`localStorage.getItem("odyssey.skin")`)) === "base");
    await openSet(); await setRange("card", 22); await closeSet(true);
    check("딥: 설정을 저장해도 옛 키는 그대로", (await ev(`localStorage.getItem("odyssey.bg")`)) === OLD_BG && (await ev(`localStorage.getItem("odyssey.skin")`)) === "base" && (await ev(`localStorage.getItem("odyssey.card")`)) === "22");
    await ev(`(localStorage.removeItem("odyssey.card"), localStorage.removeItem("odyssey.bg"), localStorage.removeItem("odyssey.skin"), true)`);
    await reloaded();
    await sleep(300);


    // 12-1) 꾸미는 홈·표지 색(사용자 2026-10-25): 열기만으로 홈 노트 안 만듦 · '홈 꾸미기'에서만 .odyssey/home.md · / 메뉴 홈 블록 · 다 됨 · 우클릭 표지 색 · 노트 표지 같은 색 · 되돌리기
    {
      const OD = "window.__odyssey", SC = `${OD}.S`, HP = ".odyssey/home.md";
      const KV2 = { ArrowDown: 40, Enter: 13, Backspace: 8 };
      const press2 = async (k) => {
        await page("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code: k, windowsVirtualKeyCode: KV2[k], nativeVirtualKeyCode: KV2[k] });
        await page("Input.dispatchKeyEvent", { type: "keyUp", key: k, code: k, windowsVirtualKeyCode: KV2[k], nativeVirtualKeyCode: KV2[k] });
        await sleep(150);
      };
      const homeExists = () => ev(`${SC}.vault.exists(${JSON.stringify(HP)})`);
      await putBg("표지 시험.md", "---\ncover: pink\n---\n# 표지 시험\n\n분홍 표지가 카드 위 칸에 보여요.\n");
      await putBg("파랑 될 노트.md", "# 파랑 될 노트\n\n우클릭으로 표지 색을 고를 노트예요.\n");
      for (const p of ["파랑 될 노트.md", "표지 시험.md"]) { await ev(`${OD}.openFile(${JSON.stringify(p)}).then(() => true)`); await waitFor(`${SC}.view && ${SC}.view.path === ${JSON.stringify(p)}`, 4000); }
      check("표지 색: 노트 화면 표지도 같은 색(cover: pink)", await waitFor(`document.querySelector(".page-cover.cover-color.cover-pink")`, 3000));
      check("표지 색: 색 표지면 '표지 추가' 단추 없음", (await count(".page-add-cover")) === 0);

      await ev(`(${OD}.openHome(), true)`);
      await waitFor(`document.querySelector(".home-view .home-card")`, 4000);
      check("꾸미는 홈: 홈을 열기만 하면 홈 노트를 만들지 않음", (await homeExists()) === false && (await count(".home-edit-toggle")) === 1);
      check("표지 색: 홈 카드 위 칸 = 표지 색(분홍)", await waitFor(`document.querySelector('.home-view .home-card[data-path="표지 시험.md"] .home-card-top.cover-color.cover-pink')`, 3000));
      const topBg = await css('.home-view .home-card[data-path="표지 시험.md"] .home-card-top', "background-color");
      console.log("홈 카드 표지 칸(딥): " + topBg);
      check("표지 색: 표지 칸은 불투명 표지 색 그대로(딥 판 위)", /^rgb\(/.test(topBg), topBg);
      const cBg = await contrast('.home-view .home-card[data-path="표지 시험.md"] .home-card-top', '.home-view .home-card[data-path="표지 시험.md"] .home-card-ico', "--cover-ink");
      console.log("대비(배경 켬, 표지 칸 아이콘색): " + JSON.stringify(cBg));
      check("표지 색: 배경 켬 표지 칸 위 아이콘 대비 3:1 이상(그림 아이콘 기준)", !!cBg && cBg.p1 >= 3, JSON.stringify(cBg));

      // 홈 꾸미기 → 홈 노트를 기본 모양으로 만들고 편집기
      await click(".home-edit-toggle");
      check("꾸미는 홈: '홈 꾸미기'를 누르면 .odyssey/home.md 생성(기본 모양)", await waitFor(`${SC}.vault.exists(${JSON.stringify(HP)})`, 4000) && /```home-recent/.test(await ev(`${SC}.vault.readText(${JSON.stringify(HP)})`)));
      check("꾸미는 홈: 편집기 + 살아 있는 블록 셋(오늘·최근·즐겨찾기)", await waitFor(`${SC}.view && ${SC}.view.kind === "home" && ${SC}.view.editor && document.querySelectorAll(".home-note-view .cm-lp-home").length === 3`, 5000), String(await count(".cm-lp-home")));
      check("꾸미는 홈: 편집기 안 최근 카드에 표지 색", await waitFor(`document.querySelector('.cm-lp-home .home-card[data-path="표지 시험.md"] .home-card-top.cover-pink')`, 3000));
      check("꾸미는 홈: 블록마다 '홈 블록 원문 고치기' 단추(원문은 단추로만)", (await count('.cm-lp-home .cm-lp-edit[aria-label="홈 블록 원문 고치기"]')) === 3);
      check("꾸미는 홈: 홈 노트는 빠른 이동·찾기에 안 잡힘", (await ev(`${SC}.index.suggest("home", 20).filter((s) => s.path === ${JSON.stringify(HP)}).length`)) === 0 && !(await ev(`${SC}.index.notes.has(${JSON.stringify(HP)})`)));
      await ev(`(() => { const v = ${SC}.view.editor.view; v.dispatch({ selection: { anchor: v.state.doc.length } }); v.focus(); return true; })()`);
      await page("Input.insertText", { text: "\n/최근" });
      const labels = async () => ev(`[...document.querySelectorAll(".cm-slash-menu li .cm-completionLabel")].map((x) => x.textContent)`);
      check("꾸미는 홈: / 메뉴에 홈 블록('최근 본 페이지'·'최근 바뀐 페이지')", await waitFor(`(() => { const l = [...document.querySelectorAll(".cm-slash-menu li .cm-completionLabel")].map((x) => x.textContent); return l.includes("최근 본 페이지") && l.includes("최근 바뀐 페이지"); })()`, 3000), JSON.stringify(await labels()));
      // 더 좁혀 쳐서 '최근 바뀐 페이지'만 남긴 뒤 Enter(키 순서 셈에 기대지 않음)
      await press2("Backspace"); await press2("Backspace");
      await page("Input.insertText", { text: "바뀐" });
      await waitFor(`(() => { const l = [...document.querySelectorAll(".cm-slash-menu li .cm-completionLabel")].map((x) => x.textContent); return l[0] === "최근 바뀐 페이지"; })()`, 3000);
      console.log("/ 메뉴(좁힌 뒤): " + JSON.stringify(await labels()));
      await press2("Enter");
      check("꾸미는 홈: 고르면 ```home-changed 펜스 → 블록 넷", await waitFor(`document.querySelectorAll(".home-note-view .cm-lp-home").length === 4 && document.querySelector(".cm-lp-home .home-block-changed")`, 4000), String(await count(".cm-lp-home")));
      await sleep(300);
      await shot("home-edit-editing-dark-bg.png");

      // 다 됨 → 읽기 화면(저장됨)
      await click(".home-edit-toggle");
      check("꾸미는 홈: '다 됨' → 읽기 화면에 블록 넷, 파일에 저장", await waitFor(`!${SC}.view.editor && document.querySelectorAll(".home-note-view .preview .home-block").length === 4`, 5000) && /```home-changed/.test(await ev(`${SC}.vault.readText(${JSON.stringify(HP)})`)), String(await count(".home-note-view .preview .home-block")));
      check("꾸미는 홈: 읽기 화면에 원문 코드가 안 보임", (await count(".home-note-view .preview .home-block pre")) === 0);
      { const hs = await css(".home-note-view .preview h2", "font-size"), ns = await ev(`getComputedStyle(document.documentElement).getPropertyValue("--fs-h2").trim()`);
        check("꾸미는 홈: ## 은 보통 노트 제목 크기(--fs-h2)·보통 글자색", hs === ns && (await css(".home-note-view .preview h2", "color")) === (await css(".home-note-view .preview p, .home-note-view .preview", "color")), `${hs} / ${ns}`); }
      await shot("home-edit-dark-bg.png");

      // 우클릭 → '표지 색…' → 파랑
      const pathB = "파랑 될 노트.md";
      const cardSel = `.home-note-view .home-block-recent .home-card[data-path="${pathB}"]`;
      check("표지 색: 우클릭 전에는 회색 칸(파일에 cover 없음)", (await count(cardSel)) >= 1 && !/cover:/.test(await ev(`${SC}.vault.readText(${JSON.stringify(pathB)})`)));
      await ev(`(() => { const c = document.querySelector(${JSON.stringify(cardSel)}); const r = c.getBoundingClientRect(); c.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: r.left + 20, clientY: r.top + 20 })); return true; })()`);
      check("표지 색: 카드 우클릭 메뉴에 '표지 색…'", await waitFor(`[...document.querySelectorAll(".menu button")].some((b) => b.textContent.includes("표지 색"))`, 2000));
      await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.includes("표지 색")).click()`);
      check("표지 색: 고르기 칸 9색", await waitFor(`document.querySelectorAll(".cover-pop .cover-swatch").length === 9`, 2000));
      await shot("home-edit-cover-palette-dark-bg.png");
      await click('.cover-pop .cover-swatch[data-color="blue"]');
      check("표지 색: 고르면 머리말 cover: blue 만 씀", await waitFor(`${SC}.vault.readText(${JSON.stringify(pathB)}).then((t) => /^---\\ncover: blue\\n---\\n# 파랑 될 노트/.test(t))`, 4000), JSON.stringify(await ev(`${SC}.vault.readText(${JSON.stringify(pathB)})`)));
      check("표지 색: 홈 카드가 바로 파랑", await waitFor(`document.querySelector(${JSON.stringify(cardSel + " .home-card-top.cover-blue")})`, 4000));

      // 딥 판 위 캡처 + 대비
      await ev(`(${OD}.openHome(), true)`);
      await waitFor(`document.querySelector(".home-note-view .home-block .home-card")`, 4000);
      await shot("home-edit-dark.png");
      const cD = await contrast('.home-note-view .home-card[data-path="표지 시험.md"] .home-card-top', '.home-note-view .home-card[data-path="표지 시험.md"] .home-card-ico', "--cover-ink");
      console.log("대비(어둡게, 표지 칸 아이콘색): " + JSON.stringify(cD));
      check("표지 색: 어둡게 표지 칸 아이콘 대비 4.5:1 이상", !!cD && cD.min >= 4.5, JSON.stringify(cD));
      await ev(`${OD}.openFile(${JSON.stringify(pathB)}).then(() => true)`);
      check("표지 색: 노트 화면 표지도 파랑", await waitFor(`document.querySelector(".page-cover.cover-color.cover-blue")`, 3000));
      await shot("home-edit-note-cover-dark.png");

      // 기본 홈으로 되돌리기(휴지통으로)
      await ev(`(${OD}.openHome(), true)`);
      await waitFor(`document.querySelector(".home-more")`, 4000);
      await click(".home-more");
      await waitFor(`[...document.querySelectorAll(".menu button")].some((b) => b.textContent.includes("기본 홈으로 되돌리기"))`, 2000);
      await ev(`[...document.querySelectorAll(".menu button")].find((b) => b.textContent.includes("기본 홈으로 되돌리기")).click()`);
      await waitFor(`document.querySelector(".dialog .btn.primary")`, 2000);
      await click(".dialog .btn.primary");
      check("꾸미는 홈: 되돌리면 홈 노트는 휴지통, 기본 홈", await waitFor(`!document.querySelector(".home-note-view") && document.querySelector(".home-view .home-greet")`, 4000) && (await homeExists()) === false && (await ev(`${SC}.vault.exists(".trash/home.md")`)));
    }
  }

  // 10-26 큰 폴더 나무: 앞 300줄만 그리고 스크롤·끝으로(End)에 이어 그림, 다시 그려도 스크롤 자리 그대로(5,000줄 전에는 0.7~1.2 s)
  {
    // 5,000개 쓰기는 CDP 호출 하나의 20 s 제한을 넘을 수 있어 500개씩 나눠 부른다(쓰기 시간은 이 시험이 재는 것이 아님)
    // 나무 그리기만 보는 시험이라 IndexedDB 저장(쓰기마다 약 4 ms, 5,000개에 20 s)은 건너뛰고 메모리에만 둔다 — 끝나면 원래대로
    await ev(`(async () => { const v = window.__odyssey.S.vault; await v.mkdir("큰폴더"); v._persist = async () => {}; })()`);
    const writeMs = [];
    for (let k = 0; k < 5000; k += 500) writeMs.push(await ev(`(async () => { const a = performance.now(); for (let i = ${k}; i < ${k + 500}; i++) await window.__odyssey.S.vault.writeText("큰폴더/노트 " + i + ".md", "본문 " + i); return Math.round(performance.now() - a); })()`));
    await ev(`delete window.__odyssey.S.vault._persist`);
    console.log("큰 폴더 노트 쓰기 500개마다(ms):", writeMs.join(", "));
    const big = JSON.parse(await ev(`(async () => { const S = window.__odyssey.S, O = window.__odyssey, d = "큰폴더";
      await O.refreshFiles(); S.ws.side = "files"; S.ws.open[d] = true;
      const rowsIn = () => document.querySelectorAll('.tree-body .page-row[data-path^="큰폴더/"]').length;
      const frame = () => new Promise((r) => requestAnimationFrame(() => r()));
      const t = []; for (let k = 0; k < 3; k++) { const a = performance.now(); O.renderFiles(); document.body.offsetHeight; await frame(); t.push(Math.round(performance.now() - a)); }
      const first = rowsIn(), body = document.querySelector(".tree-body");
      body.scrollTop = body.scrollHeight; for (let k = 0; k < 40 && rowsIn() <= first; k++) await new Promise((r) => setTimeout(r, 50));
      const scrolled = rowsIn();
      body.scrollTop = 500; O.renderFiles(); const keep = document.querySelector(".tree-body").scrollTop;
      document.querySelector('.tree-body .page-row[data-path^="큰폴더/"]').dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
      const all = rowsIn();
      S.ws.open[d] = false; await S.vault.remove(d); await O.refreshFiles();
      return JSON.stringify({ t, first, scrolled, keep, all }); })()`));
    console.log("큰 폴더 나무 그리기(ms):", big.t.join(", "));
    check("큰 폴더 나무: 처음엔 300줄, 스크롤하면 더, End 면 5,000줄 다", big.first === 300 && big.scrolled > 300 && big.all === 5000, JSON.stringify(big));
    check("나무: 다시 그려도 스크롤 자리 그대로", big.keep === 500, JSON.stringify(big));
  }

  // 10-26 나무 보기(R0457 3): 목록·자세히·큰 아이콘 — 열 자리·실제 그림 미리보기·되돌리기
  {
    const tv = JSON.parse(await ev(`(async () => { const S = window.__odyssey.S, O = window.__odyssey, d = "보기시험";
      await S.vault.mkdir(d); await S.vault.writeText(d + "/글.md", "본문");
      const upTo = (p, ms, what) => Promise.race([p, new Promise((_, no) => setTimeout(() => no(new Error("시간 넘김: " + what)), ms))]);
      const c = document.createElement("canvas"); c.width = c.height = 8; c.getContext("2d").fillRect(0, 0, 8, 8);
      const png = await upTo(new Promise((r) => c.toBlob(r, "image/png")), 3000, "toBlob");
      await upTo(S.vault.write(d + "/그림.png", new Uint8Array(await png.arrayBuffer())), 3000, "그림 쓰기");
      await O.refreshFiles(); S.ws.side = "files"; S.ws.open[d] = true; const keep = S.ws.view;
      const row = (p) => document.querySelector('.tree-body .page-row[data-path="' + p + '"]');
      const body = () => document.querySelector(".tree-body");
      const btn = !!document.querySelector('[title^="보기 (목록"]');
      S.ws.view = "details"; O.renderFiles();
      const r = row(d + "/글.md"), mt = r.querySelector(".col-mtime"), sz = r.querySelector(".col-size");
      const det = { mtime: mt.textContent, size: sz.textContent, overlap: r.querySelector(".name").getBoundingClientRect().right > mt.getBoundingClientRect().left + 1,
        sizeShown: getComputedStyle(sz).display !== "none", sideW: Math.round(body().clientWidth), scrollX: body().scrollWidth - body().clientWidth };
      S.ws.view = "icons"; O.renderFiles();
      let img = null;
      for (let k = 0; k < 40 && !(img = row(d + "/그림.png").querySelector(".page-ico.thumb img")); k++) await new Promise((res) => setTimeout(res, 50));
      if (img) img.scrollIntoView({ block: "nearest" }); // loading=lazy 라 화면 밖 줄은 읽지 않음
      if (img && !img.complete) await upTo(new Promise((res) => { img.onload = img.onerror = res; }), 3000, "미리보기 읽기");
      const icons = { thumb: !!img, natural: img ? img.naturalWidth : 0, icoW: Math.round(row(d + "/글.md").querySelector(".page-ico").getBoundingClientRect().width),
        rowH: Math.round(row(d + "/글.md").getBoundingClientRect().height), drag: row(d + "/그림.png").draggable, scrollX: body().scrollWidth - body().clientWidth };
      S.ws.view = "list"; O.renderFiles();
      const back = !document.querySelector(".tree-body .col-mtime") && !document.querySelector(".page-tree.view-icons");
      S.ws.view = keep; S.ws.open[d] = false; await S.vault.remove(d); await O.refreshFiles();
      return JSON.stringify({ btn, det, icons, back }); })()`));
    check("나무 보기: 도구줄에 '보기' 단추", tv.btn);
    check("나무 보기 자세히: 고친 시각·크기 열, 이름과 안 겹침, 가로 스크롤 없음", /^\d{4}-\d\d-\d\d \d\d:\d\d$/.test(tv.det.mtime) && / B$/.test(tv.det.size) && !tv.det.overlap && tv.det.scrollX <= 0, JSON.stringify(tv.det));
    check("나무 보기 큰 아이콘: 그림은 실제 미리보기, 아이콘 두 배(32px)·줄 1.5배, 끌기 그대로, 가로 스크롤 없음", tv.icons.thumb && tv.icons.natural === 8 && tv.icons.icoW === 32 && tv.icons.rowH >= 48 && tv.icons.drag && tv.icons.scrollX <= 0, JSON.stringify(tv.icons));
    check("나무 보기: 목록으로 되돌리면 열·큰 아이콘 없음", tv.back);
  }

  // 10-26 동기화 1단계: 나무 줄 점(올릴 것·충돌 사본, 맞음은 안 그림) — 가짜 동기화 상태를 잠깐 끼워 그린다
  {
    const marks = JSON.parse(await ev(`(async () => { const S = window.__odyssey.S, O = window.__odyssey;
      await S.vault.writeText("표시맞음.md", "1"); await S.vault.writeText("표시새것.md", "2"); await S.vault.writeText("표시 (충돌 B기기 2026-10-24 13-05).md", "3");
      await O.refreshFiles(); S.ws.side = "files";
      const f = S.index.files.get("표시맞음.md"), keep = S.sync;
      S.sync = { state: { files: { "표시맞음.md": { mtime: f.mtime, size: f.size } } }, api: { bigFiles: false } };
      O.renderFiles();
      const m = (p) => { const r = document.querySelector('.tree-body .page-row[data-path="' + p + '"] .sync-mark'); return r ? r.className.replace("sync-mark ", "") : "-"; };
      const out = { ok: m("표시맞음.md"), push: m("표시새것.md"), conflict: m("표시 (충돌 B기기 2026-10-24 13-05).md") };
      S.sync = keep; O.renderFiles();
      out.off = document.querySelectorAll(".tree-body .sync-mark").length;
      for (const p of ["표시맞음.md", "표시새것.md", "표시 (충돌 B기기 2026-10-24 13-05).md"]) await S.vault.remove(p);
      await O.refreshFiles();
      return JSON.stringify(out); })()`));
    check("동기화 표시: 올릴 것·충돌 사본만 점, 맞음·동기화 꺼짐은 점 없음", marks.ok === "-" && marks.push === "sm-push" && marks.conflict === "sm-conflict" && marks.off === 0, JSON.stringify(marks));
  }

  }
  await runPdfHighlights({ ev, waitFor, click, page, check, shot });

  // 10b) 딥 테마(R0644): 편집 화면·설정 창이 뜨고 겹치지 않는다 — 앞 시험은 기본 테마로 돌았다
  {
    await page("Page.reload");
    check("딥: 다시 열면 볼트·노트가 뜬다", await waitFor(`document.querySelector(".shell")`, 15000));
    await waitFor(`window.__odyssey && window.__odyssey.S && window.__odyssey.S.vault`, 10000);
    await ev(`window.__odyssey.openFile("환영해요.md").then(() => true)`);
    check("딥: 환영해요 노트가 열린다", await waitFor(`document.querySelector(".doc-title")?.value === "환영해요"`, 5000));
    await sleep(800);
    check("딥: 테마 고르기·번짐 층 없음·창 바탕 #0c0d11", (await ev(`document.documentElement.dataset.skin`)) === undefined && (await count(".app-bg")) === 0 && (await ev(`getComputedStyle(document.documentElement).getPropertyValue("--bg").trim()`)) === "#0c0d11");
    check("딥: 편집 칸(.main) 오른쪽 아래에 큰 아이콘 도형(배경 한 겹, 글자 아래)·창 폭 26%", await ev(`(() => { const m = document.querySelector(".main"), cs = getComputedStyle(m); return cs.backgroundImage.includes("data:image/svg") && Math.abs(parseFloat(cs.backgroundSize.split(",")[0]) - innerWidth * 0.26) < 1.5; })()`));
    check("딥: 판 안에서 글·단추가 잘리지 않는다(가로 넘침 없음)", await ev(`document.documentElement.scrollWidth <= innerWidth && [".ribbon", ".side", ".main", ".right-wrap", ".status"].every((q) => { const r = document.querySelector(q)?.getBoundingClientRect(); return r && r.width > 0 && r.left >= 0 && r.right <= innerWidth + 1 && r.bottom <= innerHeight + 1; })`));
    await shot("deep-edit.png");
    check("딥: 설정 창이 열린다", await click('.side-foot .ib[aria-label="설정"]') && await waitFor(`document.querySelector(".dialog .set-card")`, 3000));
    check("딥: 설정 창 카드 바탕 한 줄이 겹치지 않고 넘치지 않는다", await ev(`(() => { const d = document.querySelector(".dialog .bg-settings"), c = d.closest(".set-content") || d; return c.scrollWidth <= c.clientWidth + 1 && d.querySelectorAll(".bg-knob").length === 1; })()`));
    await shot("deep-settings.png");
    await ev(`[...document.querySelectorAll(".dialog .btn")].find((b) => b.textContent === "취소").click()`);
  }

  // 11) 오류 0
  const errs =events.filter((e) => e.method === "Runtime.exceptionThrown" || (e.method === "Log.entryAdded" && e.params.entry.level === "error") || (e.method === "Runtime.consoleAPICalled" && e.params.type === "error"));
  check("화면 오류·CSP 위반 0", errs.length === 0, errs.slice(0, 3).map((e) => JSON.stringify(e.params).slice(0, 300)).join(" | "));
} catch (e) {
  console.error("화면 시험 중단:", e.stack || e);
  const snap = await ev(`(() => { const S = window.__odyssey?.S, v = S?.view?.editor?.view; return JSON.stringify({ p0: window.__p0, path: S?.view?.path, sameEd: window.__ed0 ? window.__ed0 === v : null, ed0Connected: window.__ed0?.dom?.isConnected, ed0Text: window.__ed0?.state.doc.toString().slice(0, 40), curText: v?.state.doc.toString().slice(0, 40), editors: document.querySelectorAll(".cm-editor").length, lines: [...document.querySelectorAll(".cm-content .cm-line")].slice(0, 6).map((l) => l.textContent.slice(0, 20)), title: document.querySelector(".doc-title")?.value }); })()`).catch((x) => "snap 실패 " + x.message);
  check("시험이 끝까지 돈다", false, e.stack + " · 상태 " + snap + " · Edge 종료=" + proc.exitCode + " · Edge 로그=" + cdp.edgeLog()); // CDP 연결이 끊기면 브라우저 원인도 남긴다
} finally {
  await cleanup();
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
