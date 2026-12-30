// 틀 보완 화면 시험(묶음 F) — OS 파일 끌어놓기 전달(`tauri://drag-drop` → `drawbom:drop`)과 뜨는 메뉴(탭 우클릭 [메뉴 띄우기/닫기]·Ctrl+H)를 헤드리스 크롬 + 모의 명령으로 실제 입력을 보내 본다.
// 진짜 창의 끌어놓기(WebView2 가 HTML5 drop 을 삼키고 Tauri 이벤트만 주는 것)는 여기서 볼 수 없다 — 윈도 실기에서만 확인한다(docs/stage3/frame.md).
// 사용: node tests/web/frame_check.mjs <크롬 경로> <캡처 폴더>
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { launch, NOTICE, NOTICE_LEVEL } from "./harness.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/frame_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: [] });
const { A, check, sleep } = T;
const { ev, click, clickText, shot, size, texts, visible, send } = A;
const status = () => ev(NOTICE);
const items = () => texts(".menu .mi");
const ctrlH = async () => { const o = { key: "h", code: "KeyH", windowsVirtualKeyCode: 72, modifiers: 2 }; await send("Input.dispatchKeyEvent", { type: "rawKeyDown", ...o }); await send("Input.dispatchKeyEvent", { type: "keyUp", ...o }); await sleep(250); };
const tabMenu = async (nth = 0) => { await click(".pane.left .tab", nth, "right"); await sleep(250); };
const esc = async () => { await ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))"); await sleep(150); };
const walkAll = (d) => readdirSync(d).flatMap((f) => { const p = join(d, f); return statSync(p).isDirectory() ? walkAll(p) : p.endsWith(".rs") ? [p] : []; });
const walk = (d) => readdirSync(d).flatMap((f) => { const p = join(d, f); return statSync(p).isDirectory() ? walk(p) : p.endsWith(".js") ? [p] : []; });

try {
  // ───────── 1. 설정·정적 점검
  // 단독판 창 설정(src-tauri/tauri.conf.json)은 걷었다(R0748) — 지금 창은 껍데기가 만든다: 설정 파일이 창을 안 만들고(windows 비어 있음) 코드가 끌어놓기 처리기를 끄지 않아야 Tauri 기본(켜짐)이다
  const conf = JSON.parse(readFileSync(resolve(here, "../../../../shell/tauri.conf.json"), "utf8"));
  const shellSrc = walkAll(resolve(here, "../../../../shell/src")).map((f) => readFileSync(f, "utf8")).join("\n");
  check("껍데기: 끌어놓기 처리기를 끄지 않음(Tauri 기본 켜짐) — tauri.conf.json 에 dragDropEnabled:false 도, 코드에 disable_drag_drop_handler 도 없음", !/dragDropEnabled["\s:]*false/.test(JSON.stringify(conf)) && !/disable_drag_drop_handler/.test(shellSrc), JSON.stringify(conf.app.windows));
  const bad = walk(resolve(here, "../../web/js")).filter((f) => /addEventListener\(\s*["'](dragover|drop|dragenter)["']|\bondrop\b/.test(readFileSync(f, "utf8")));
  check("웹 쪽에 HTML5 파일 drop 처리기가 남아 있지 않음(앱이 가로채므로 오지 않는다)", bad.length === 0, bad.join());

  // ───────── 2. 끌어놓기 전달 — 물리 px → CSS px
  await size(1360, 860, 2);
  await T.open();
  await ev("window.__drops = []; window.addEventListener('drawbom:drop', (e) => window.__drops.push(e.detail)); window.devicePixelRatio");
  check("배율 2 로 열림(전달 좌표 환산 시험용)", (await ev("window.devicePixelRatio")) === 2);
  await ev("window.__emit('tauri://drag-drop', { paths: ['E:\\\\모의\\\\가.xlsx', 'E:\\\\모의\\\\폴더'], position: { x: 600, y: 300 } }), true");
  await ev("window.__emit('tauri://drag-drop', { paths: [], position: { x: 1, y: 1 } }), true");
  const drops = await ev("window.__drops");
  check("drag-drop → drawbom:drop {paths, x, y}: 물리 px 600×300 이 CSS px 300×150 으로", drops.length === 1 && drops[0].x === 300 && drops[0].y === 150 && drops[0].paths.join("|") === "E:\\모의\\가.xlsx|E:\\모의\\폴더", JSON.stringify(drops));
  check("빈 경로 목록은 전달하지 않음", drops.length === 1);
  await size(1360, 860, 1);

  // ───────── 3. 앞에 보이는 도구가 받는다 — 도면 검색(폴더 끌어놓기)
  await T.openTool("도면 검색");
  await ev("window.__emit('tauri://drag-drop', { paths: ['H:\\\\모의\\\\새폴더'], position: { x: 400, y: 300 } }), true");
  await sleep(400);
  check("도면 검색: 폴더를 끌어놓으면 틀을 거쳐 대상 폴더에 추가", (await status()).includes("대상 폴더 1개 추가") && (await ev("window.__di.roots.includes('H:\\\\모의\\\\새폴더')")), await status());
  await T.openTool("바로가기");
  await ev("window.__emit('tauri://drag-drop', { paths: ['H:\\\\모의\\\\또폴더'], position: { x: 400, y: 300 } }), true");
  await sleep(400);
  check("뒤에 가려진 도구(도면 검색)는 받지 않음 — 폴더가 하나만", (await ev("window.__di.roots.filter((r) => r.includes('또폴더')).length")) === 0);

  // ───────── 4. 탭 우클릭 [메뉴 띄우기/닫기] — 바로가기는 뜨는 메뉴를 등록함
  await T.open();
  await tabMenu();
  const m1 = await items();
  check("탭 메뉴: 도구가 뜨는 메뉴를 등록했으면 [메뉴 띄우기](Ctrl+H) 가 닫기 위에 있음", m1.indexOf("메뉴 띄우기Ctrl+H") > 0 && m1.indexOf("메뉴 띄우기Ctrl+H") < m1.indexOf("닫기"), m1.join("|"));
  check("탭 메뉴: [태그 관리…] 가 색상 라벨 줄 끝에 있음", m1.join("|").includes("색 없음|태그 관리…"));
  await shot("fr-01-tab-menu");
  const bodyTop = () => ev("document.querySelector('.t-shortcuts .sc-body').getBoundingClientRect().top");
  const top0 = await bodyTop();
  await clickText(".menu .mi", "메뉴 띄우기");
  await sleep(300);
  check("[메뉴 띄우기] → 본문 위에 뜨고 본문은 밀리지 않음 · 한 줄은 그대로", (await visible(".t-shortcuts .pop")) && (await visible(".t-shortcuts .sc-bar")) && (await bodyTop()) === top0);
  await click(".t-shortcuts .pop [aria-label='메뉴 고정']"); await sleep(150);
  check("[고정] → 설정 menu_pinned 저장", (await ev("window.__settings.shortcuts?.menu_pinned ?? window.__mock?.settings?.shortcuts?.menu_pinned")) === true);
  await tabMenu();
  check("고정한 창은 바깥(탭)을 눌러도 남고 탭 메뉴가 [메뉴 닫기]", (await visible(".t-shortcuts .pop")) && (await items()).join("|").includes("메뉴 닫기Ctrl+H"));
  await clickText(".menu .mi", "메뉴 닫기"); await sleep(300);
  check("[메뉴 닫기] → 사라짐", !(await visible(".t-shortcuts .pop")));
  await click(".t-shortcuts .pop-btn"); await click(".t-shortcuts .pop [aria-label='메뉴 고정']"); await sleep(150);
  await click(".t-shortcuts .sc-title"); await sleep(150);
  check("고정을 풀면 바깥을 눌러 사라짐", !(await visible(".t-shortcuts .pop")));

  // ───────── 5. Ctrl+H (실제 키 입력)
  await ctrlH();
  check("Ctrl+H → 뜸", await visible(".t-shortcuts .pop"));
  await ctrlH();
  check("Ctrl+H 다시 → 사라짐", !(await visible(".t-shortcuts .pop")));
  await ctrlH(); await esc(); await sleep(150);
  check("Esc → 사라짐", !(await visible(".t-shortcuts .pop")));
  await ev("import('/js/tags.js').then((m) => m.openTagManager('shortcuts'))"); await sleep(400);
  await ctrlH();
  check("대화 상자(.scrim)가 떠 있으면 Ctrl+H 를 건드리지 않음", !(await visible(".t-shortcuts .pop")));
  await esc();
  await ev("document.querySelector('.tg-scrim') && document.querySelector('.tg-scrim').remove(), true");

  // ───────── 6. 뜨는 메뉴를 등록하지 않은 도구(도면 검색)는 항목도 Ctrl+H 도 없음
  await T.openTool("도면 검색");
  await tabMenu(1);
  check("뜨는 메뉴를 등록하지 않은 도구의 탭 메뉴에는 [메뉴 띄우기] 가 없음", !(await items()).join("|").includes("메뉴 띄우기") && !(await items()).join("|").includes("메뉴 닫기"), (await items()).join("|"));
  await esc();
  const prevented = await ev("(() => { const e = new KeyboardEvent('keydown', { key: 'h', ctrlKey: true, bubbles: true, cancelable: true }); document.dispatchEvent(e); return e.defaultPrevented; })()");
  check("그 탭이 앞이면 Ctrl+H 는 처리하지 않음(브라우저 몫 그대로)", prevented === false);

  // ───────── 7. BOM 검사: 고를 파일이 없으니 처음부터 떠 있고, 틀 메뉴·Ctrl+H 가 같은 상태를 따름
  await T.openTool("BOM 검사");
  check("BOM 검사: 파일을 고르기 전이라 처음부터 떠 있음", await visible(".t-bom-check .bk-menu"));
  await ctrlH();
  check("BOM 검사: Ctrl+H → 사라짐", !(await visible(".t-bom-check .bk-menu")));
  await tabMenu(2);
  check("BOM 검사: 탭 메뉴가 [메뉴 띄우기]", (await items()).join("|").includes("메뉴 띄우기"), (await items()).join("|"));
  await clickText(".menu .mi", "메뉴 띄우기"); await sleep(300);
  check("BOM 검사: [메뉴 띄우기] → 뜸", await visible(".t-bom-check .bk-menu"));
  await shot("fr-02-bom-check");

  // ───────── 8. 할 일: 같은 길(머리 줄은 늘 남음)
  await T.openTool("할 일 관리");
  check("할 일: 처음엔 머리 줄만", (await visible(".t-todo .td-head")) && !(await visible(".t-todo .pop")));
  await ctrlH();
  check("할 일: Ctrl+H → 뜨는 메뉴 · 머리 줄은 그대로", (await visible(".t-todo .td-head")) && (await visible(".t-todo .pop")));
  await shot("fr-03-todo-pop");
  await tabMenu(3);
  check("할 일: 탭을 누르면(바깥) 사라지고 탭 메뉴가 [메뉴 띄우기]", !(await visible(".t-todo .pop")) && (await items()).join("|").includes("메뉴 띄우기Ctrl+H"), (await items()).join("|"));
  await clickText(".menu .mi", "메뉴 띄우기"); await sleep(300);
  check("할 일: [메뉴 띄우기] → 뜸", await visible(".t-todo .pop"));
} catch (e) {
  check("시험 중 예외 없음", false, e.stack || e);
  try { await shot("fr-error"); } catch { /* 무시 */ }
}
await T.finish();
