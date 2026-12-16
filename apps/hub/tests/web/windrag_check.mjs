// 창 끌기 시험(R0664) — 허브 자체 끌기 모듈(web/js/windrag.js)을 헤드리스 크롬 + 모의 `win_drag`·`win_toggle_max` 로 본다.
// 본 창(머리 줄·탭 줄·아래 줄)과 떠 있는 창(머리 줄·시계 [✥]·회의 [≡])에서 실제 마우스 눌림(CDP)을 넣고 어떤 명령이 몇 번 불렸는지 센다.
// 진짜 끌기(윈도 `WM_NCLBUTTONDOWN`)·전체화면 상태는 윈도 실기가 본다(docs/설계도.md 끌기 절).
// 사용: node tests/web/windrag_check.mjs <크롬 경로> <캡처 폴더>
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { launch } from "./harness.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/windrag_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: [] });
const { A, check, sleep } = T;
const { ev, send, center, mouse, waitFor } = A;
const clock = JSON.parse(readFileSync(join(here, "../fixtures/float/clock_digital.json"), "utf8"));
await send("Page.addScriptToEvaluateOnNewDocument", { source: `window.__FIXTURES = ${JSON.stringify({ clock_digital: clock })};` });

const count = (name) => ev(`window.__calls.filter((c) => c === ${JSON.stringify(name)}).length`);
const reset = () => ev("window.__calls.length = 0, true");
/** 누름 하나 — 올림까지(clickCount 가 detail 이 된다). 단추는 left/right/middle */
async function press(x, y, clickCount = 1, button = "left") {
  await mouse("mouseMoved", x, y);
  await mouse("mousePressed", x, y, button, clickCount);
  await mouse("mouseReleased", x, y, button, clickCount);
  await sleep(60);
}
/** 선택자에 맞는 요소의 왼쪽 위 안쪽(자식에 안 가리는 자리)을 누른다 */
async function pressOn(sel, clickCount = 1, button = "left", nth = 0) {
  const c = await center(sel, nth);
  if (!c) throw new Error("없음: " + sel);
  await press(c.x, c.y, clickCount, button);
}
const both = async () => ({ drag: await count("win_drag"), max: await count("win_toggle_max") });
const is = (r, drag, max) => r.drag === drag && r.max === max;
const j = (r) => `win_drag ${r.drag} · win_toggle_max ${r.max}`;
/** 선택자의 자리를 한 번 눌러 (끌기, 최대화) 횟수 */
async function once(sel, label, drag, max, clickCount = 1, button = "left") {
  await reset();
  await pressOn(sel, clickCount, button);
  const r = await both();
  check(`${label}: win_drag ${drag} · win_toggle_max ${max}`, is(r, drag, max), j(r));
}

try {
  await A.size(1360, 860);
  await T.open();

  // ───────── 1. 본 창 — 속성 정리
  check("본 창 DOM 어디에도 data-tauri-drag-region 이 없음", (await ev("document.querySelectorAll('[data-tauri-drag-region]').length")) === 0);
  check("끌기 자리는 허브 속성 data-drag(머리 줄·제목·빈 자리·탭 줄·아래 줄)", (await ev("document.querySelectorAll('.head[data-drag], .head h1[data-drag], .head .grow[data-drag], .tabbar[data-drag], .tabbar .grow[data-drag], .status[data-drag], .status .grow[data-drag]').length")) >= 7);

  // ───────── 2. 머리 줄
  await once(".head .grow", "머리 줄 빈 곳 왼쪽 누름", 1, 0);
  await once(".head h1", "머리 줄 제목 누름", 1, 0);
  await once(".head .grow", "머리 줄 빈 곳 오른쪽 누름", 0, 0, 1, "right");
  await once(".head .grow", "머리 줄 빈 곳 가운데 누름", 0, 0, 1, "middle");
  await once(".head .wc-min", "머리 줄 자식 단추(최소화) 누름", 0, 0);

  // 두 번 누름 = 첫 누름 끌기 한 번 + 둘째 누름 최대화 한 번(끌기는 한 번뿐)
  await reset();
  const g = await center(".head .grow");
  await press(g.x, g.y, 1); await press(g.x, g.y, 2);
  const dbl = await both();
  check("머리 줄 두 번 누름: 끌기 한 번(첫 누름) · 최대화 토글 한 번(둘째 누름)", is(dbl, 1, 1), j(dbl));
  await reset();
  await press(g.x, g.y, 3);
  const trip = await both();
  check("세 번째 누름(detail 3)은 아무것도 안 함", is(trip, 0, 0), j(trip));

  // ───────── 3. 탭 줄·아래 줄
  await once(".pane.left .tabbar .grow", "탭 줄 빈 곳 누름", 1, 0);
  await once(".pane.left .tab", "탭 줄 자식(탭) 누름", 0, 0);
  await once(".status", "아래 줄 누름", 1, 0);
  await once(".status .grow", "아래 줄 빈 곳 누름", 1, 0);
  await reset();
  const tg = await center(".pane.left .tabbar .grow");
  await press(tg.x, tg.y, 1); await press(tg.x, tg.y, 2);
  const tdbl = await both();
  check("탭 줄 두 번 누름: 끌기 한 번 · 최대화 한 번", is(tdbl, 1, 1), j(tdbl));

  // ───────── 4. 전체화면(F11) 중에는 끌기·최대화 모두 무시
  await T.hot("F11");
  await sleep(300);
  check("전체화면 켜짐(모의) · 문서에 전체화면 표식", (await ev("window.__calls.includes('win.setFullscreen:true')")) && (await ev("document.documentElement.hasAttribute('data-fullscreen')")));
  await reset();
  const fg = await center(".head .grow");
  await press(fg.x, fg.y, 1); await press(fg.x, fg.y, 2);
  await pressOn(".pane.left .tabbar .grow"); await pressOn(".status .grow");
  const full = await both();
  check("전체화면 중 머리 줄·탭 줄·아래 줄 누름·두 번 누름: 끌기 0 · 최대화 0", is(full, 0, 0), j(full));
  await A.shot("windrag-fullscreen");
  await T.hot("F11");
  await sleep(300);
  check("전체화면 끝남 · 표식 사라짐", (await ev("window.__calls.includes('win.setFullscreen:false')")) && !(await ev("document.documentElement.hasAttribute('data-fullscreen')")));
  await once(".head .grow", "전체화면 끝낸 뒤 머리 줄 누름", 1, 0);

  // ───────── 5. 떠 있는 창 — 머리 줄(도구 모음 창)·시계 [✥]·회의 [≡]
  const openFloat = async (page, query) => {
    await send("Page.navigate", { url: T.base + "float/" + page + ".html" + query });
    await waitFor("window.__calls && window.__calls.includes('float_ready')", 8000);
    await sleep(350);
  };
  await openFloat("toolbox", "?kind=toolbox&side=left");
  check("도구 모음 창 DOM 어디에도 data-tauri-drag-region 이 없음", (await ev("document.querySelectorAll('[data-tauri-drag-region]').length")) === 0);
  await once(".fl-head .grow", "도구 모음 창 머리 줄 빈 곳 누름", 1, 0);
  await once(".fl-head h1", "도구 모음 창 제목 누름", 1, 0);
  await once(".fl-head .wc-min", "도구 모음 창 자식 단추 누름", 0, 0);
  await reset();
  const fh = await center(".fl-head .grow");
  await press(fh.x, fh.y, 1); await press(fh.x, fh.y, 2);
  const fdbl = await both();
  check("떠 있는 창 머리 줄 두 번 누름: 끌기 한 번 · 최대화 한 번", is(fdbl, 1, 1), j(fdbl));

  await openFloat("meeting", "?kind=meeting&key=m1&payload=" + encodeURIComponent(JSON.stringify({ ontop: false })));
  check("회의 창 DOM 어디에도 data-tauri-drag-region 이 없음", (await ev("document.querySelectorAll('[data-tauri-drag-region]').length")) === 0);
  await once(".fl-handle", "회의 창 [≡] 손잡이 누름", 1, 0);

  await openFloat("clock", "?kind=clock&fixture=clock_digital");
  await ev("window.__clockState.menu_hidden = false, window.__clockState.locked = false, true");
  await sleep(1300);
  check("시계 창 DOM 어디에도 data-tauri-drag-region 이 없음", (await ev("document.querySelectorAll('[data-tauri-drag-region]').length")) === 0);
  await once(".ck-grip", "시계 [✥] 누름", 1, 0);
  await ev("window.__clockState.locked = true, true");
  await sleep(1300);
  check("시계 위치 고정이면 [✥] 에 끌기 표식 없음", await ev("(() => { const g = document.querySelector('.ck-grip'); return g.disabled && !g.hasAttribute('data-drag'); })()"));
  await once(".ck-grip", "시계 위치 고정 중 [✥] 누름", 0, 0);
  await ev("window.__clockState.locked = false, true");
  await sleep(1300);
  await once(".ck-grip", "시계 위치 고정을 풀면 [✥] 다시 끌림", 1, 0);
} catch (e) {
  check("시험 중 예외 없음", false, e.stack || e);
  try { await A.shot("windrag-error"); } catch { /* 무시 */ }
}
await T.finish();
