// ErgoHub 화면 시험 — 헤드리스 크롬에 web/ 을 띄우고(가짜 Tauri: mock_tauri.js) 실제 마우스 입력으로 탭·칸·도구 모음·메뉴·대화 상자를 눌러 보고,
// 겹침·넘침(머리 줄·탭 줄·상태 줄)을 재고 캡처한다. 진짜 Tauri·윈도 창은 여기서 보지 않는다(윈도 실기 시험이 본다).
// 사용: node tests/web/ui_check.mjs <크롬 경로> <캡처 폴더>
import { readFileSync } from "node:fs";
import { launch, NOTICE, NOTICE_LEVEL } from "./harness.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/ui_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }

// 틀 모의 + 도구별 모의(`mock_<도구 키>.js`, 있으면 — 도구 일이 자기 명령만 더한다. 설계도 5절)
const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, profilePrefix: "drawbom-ui-", mocks: ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "todo", "float"].map((k) => `mock_${k}.js`) });
const { send, ev, shot, size, mouse, clickAt, click, clickText, center, centerText, drag, waitFor, visible, texts, tabs, calls, consoleErrors } = A;
async function open(query = "") { await send("Page.navigate", { url: base + query }); await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300); }
const audit = (name) => A.audit().then((o) => check(`겹침·넘침 없음 — ${name}`, o.length === 0, o.join("; ")));

try {
  // ───────── 1. 처음 화면 1360×860
  await size(1360, 860);
  await open();
  check("첫 화면: 창 보이기·시작 표식 호출", (await calls()).includes("app_show") && (await calls()).includes("app_started"));
  check("[hidden] 규칙: 분할 꺼짐이면 오른쪽 칸·경계 안 보임", !(await visible(".pane.right")) && !(await visible(".gutter")));
  check("[hidden] 규칙: 숨긴 도구 본체 없음(바로가기 하나만 보임)", (await ev("[...document.querySelectorAll('.tool-host')].filter((e) => e.getBoundingClientRect().width > 0).length")) === 1);
  check("머리 줄 단추: 제목·버전·글자 크기·도구 모음·화면 분할·전체화면·설정·플로팅·창 단추", JSON.stringify(await texts(".head > *")).includes("ErgoHub") && (await texts(".head button")).join("|").includes("글자 크기") && (await texts(".head button")).join("|").includes("화면 분할") && (await visible(".wc")));
  check("탭 줄: ▦ 화면 · 탭 · +", (await texts(".pane.left .tabbar > *")).join("|").includes("▦ 화면") && (await tabs("left")).join() === "바로가기*");
  check("도구 본체가 보임", (await ev("!!document.querySelector('.tool-host:not([hidden])')?.firstElementChild")));  // 도구가 옮겨지면 자리표시(준비 중)가 아니므로 본체가 있는지만 본다
  check("글꼴 배율", (await ev("getComputedStyle(document.documentElement).getPropertyValue('--k').trim()")) === "1");
  check("딥 테마: 번짐 캔버스·data-bg 없음, 창 바탕 #0c0d11, 칸은 불투명 그라데이션(왼위 → 오른아래)·뒤 흐림 없음", await ev(`(() => {
    const cs = getComputedStyle(document.querySelector('.pane.left')), b = getComputedStyle(document.body);
    return cs.backgroundImage.includes('svg') && !document.querySelector('canvas') && !document.documentElement.hasAttribute('data-bg') && getComputedStyle(document.querySelector('#app')).backgroundColor === 'rgb(12, 13, 17)'
      && /(to right bottom|to bottom right)/.test(cs.backgroundImage) && cs.backdropFilter === 'none' && (!b.backdropFilter || b.backdropFilter === 'none'); })()`));
  await audit("처음 1360×860");
  await shot("01-first");

  // ───────── 2. 도구 모음 열기·도구 열기
  await click(".head button[data-opener]");
  check("도구 모음: 떠서 도구 일곱이 보임", (await visible(".toolbox")) && (await ev("document.querySelectorAll('.toolbox .tool-it').length")) === 7);
  check("도구 모음: 제목 줄 아래 '탭으로 열기'(분할 꺼짐)", (await texts(".toolbox .sub"))[0] === "탭으로 열기");
  const tbBg = await ev("getComputedStyle(document.querySelector('.toolbox')).backgroundImage.includes('linear-gradient')");
  check("도구 모음 바탕은 불투명(칸 판 그라데이션)", tbBg);
  const CATS = [["기본", "shortcuts", "todo"], ["도면", "drawing_index", "drawing_path", "dwg_edit"], ["BOM", "bom_compare", "bom_check"]];
  const tl = await A.toolList();
  check("golden_도구 모음: 도구 일곱이 분류 순서대로 한 번씩", JSON.stringify(tl.secs) === JSON.stringify(CATS), JSON.stringify(tl.secs));
  const cmds = await ev("window.__ergoCommands().map((c) => c.id).filter((i) => i.startsWith('tool:')).map((i) => i.slice(5))");
  check("golden_명령 찾기에 내는 도구도 같은 순서", cmds.join() === CATS.flatMap((c) => c.slice(1)).join(), cmds.join());
  const rust = [...readFileSync(new URL("../../crates/core/src/workspace.rs", import.meta.url), "utf8").matchAll(/Tool \{ key: "(\w+)", cat: "([^"]+)", name: "([^"]+)"/g)].map((m) => m.slice(1).join());
  const mock = await ev("import('/js/state.js').then((m) => m.S.info.tools.map((t) => [t.key, t.cat, t.name].join()))");
  check("golden_가짜 Tauri 의 도구 목록이 Rust TOOLS 와 같음", rust.length === 7 && rust.join("|") === mock.join("|"), rust.join("|"));
  const added = await ev("Promise.all([import('/js/tool_icons.js'), import('/js/state.js')]).then(([t, { S }]) => t.toolRows([...S.info.tools, { key: 'calc', cat: '설계 계산', name: '견본', desc: '', icon: '계' }], S.view.ws, () => {}).filter((e) => e.matches('.tool-cat')).map((e) => e.textContent))");
  check("edge_도구 없는 분류(설계 계산)는 제목이 없고, 도구가 생기면 맨 끝에 나옴", !tl.secs.some((c) => c[0] === "설계 계산") && added.join() === "기본,도면,BOM,설계 계산", added.join());
  await shot("02-toolbox");
  await click(".toolbox [data-tool=drawing_index]");
  check("도구 열기 → 새 탭이 고른 탭, 도구 모음은 닫힘", (await tabs("left")).join() === "바로가기,도면 검색*" && !(await visible(".toolbox")), (await tabs("left")).join());
  check("같은 도구 한 번 더 → '(번호)' 붙음", await (async () => { await click(".head button[data-opener]"); await click(".toolbox [data-tool=drawing_index]"); return (await tabs("left")).join() === "바로가기,도면 검색 (1),도면 검색 (2)*"; })(), (await tabs("left")).join());
  await click(".head button[data-opener]"); await click(".toolbox [data-tool=todo]"); await click(".head button[data-opener]"); await click(".toolbox [data-tool=bom_check]");
  await audit("탭 다섯 개");
  // 탭 ✕ 로 닫기
  await click(".pane.left .tab:nth-child(3) .tc");
  check("탭 ✕ 로 닫기", !(await tabs("left")).join().includes("도면 검색 (2)") && (await tabs("left")).length === 4, (await tabs("left")).join());
  // 탭 고르기
  await click(".pane.left .tab:nth-child(1)");
  check("탭 누르면 고름(본체 바뀜)", (await tabs("left"))[0] === "바로가기*" && (await ev("!!document.querySelector('.tool-host:not([hidden])')?.firstElementChild")));
  // 가운데 단추로 닫기
  { const c = await center(".pane.left .tab:nth-child(4)"); await send("Input.dispatchMouseEvent", { type: "mousePressed", x: c.x, y: c.y, button: "middle", buttons: 4, clickCount: 1 }); await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: c.x, y: c.y, button: "middle", buttons: 0, clickCount: 1 }); await sleep(150); }
  check("탭 가운데 단추로 닫기", (await tabs("left")).length === 3, (await tabs("left")).join());

  // ───────── 3. 화면 분할·경계 끌기
  await clickText(".head button", "화면 분할");
  check("화면 분할: 오른쪽 칸·경계가 나타남", (await visible(".pane.right")) && (await visible(".gutter")) && (await ev("document.querySelector('.head button.on')?.textContent")) === "화면 분할");
  check("분할하면 탭 하나가 오른쪽 칸으로", (await tabs("right")).length === 1 && (await tabs("left")).length === 2, (await tabs("left")).join() + " | " + (await tabs("right")).join());
  check("분할해도 아이콘 도형은 하나: 왼쪽 칸에 없고 오른쪽 칸에만, 크기는 나누기 전과 같음", await ev(`(() => {
    const l = getComputedStyle(document.querySelector('.pane.left')), r = getComputedStyle(document.querySelector('.pane.right'));
    const want = (innerWidth - 2 * parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--gap'))) * 0.26;
    return !l.backgroundImage.includes('svg') && /(to right bottom|to bottom right)/.test(l.backgroundImage) && r.backgroundImage.includes('svg') && Math.abs(parseFloat(r.backgroundSize) - want) < 1; })()`));
  await audit("분할 켬");
  await shot("03-split");
  const g = await center(".gutter"), pr = await center(".panes");
  await drag(g.x, g.y, g.x + 160, g.y);
  const ratioCall = await ev("window.__calls.filter((c) => c === 'ws_set_ratio').length");
  const lw = (await center(".pane.left")).w, total = pr.w - 8;
  const saved = await ev("document.querySelector('.panes').style.getPropertyValue('--ratio')");
  check("경계 끌기: 비율 저장 호출 · 왼쪽 칸이 넓어짐", ratioCall === 1 && Math.abs(lw / total - Number(saved)) < 0.01 && Number(saved) > 0.55, `calls=${ratioCall} lw/total=${(lw / total).toFixed(3)} saved=${saved}`);
  await drag((await center(".gutter")).x, g.y, -50, g.y);
  { // R0705: 한계는 비율 0.2 가 아니라 칸의 최소 폭(112px × 글자 배율) — 맨 끝까지 끌면 왼쪽 칸이 그 폭에서 멈춘다
    const k = await ev("parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--k'))"), w = (await center(".pane.left")).w;
    check("경계 끌기: 왼쪽 한계 = 최소 폭 112px 에서 멈춤", Math.abs(w - 112 * k) < 1.5 && Number(await ev("document.querySelector('.panes').style.getPropertyValue('--ratio')")) < 0.2, w);
  }
  await drag((await center(".gutter")).x, g.y, g.x + 10, g.y); // 0.5 근처로 복귀
  await shot("04-split-ratio");

  // ───────── 4. 탭 끌기 — 칸 사이 · 같은 칸 순서
  const t0 = await center(".pane.left .tab", 0), rbar = await center(".pane.right .tabbar");
  await drag(t0.x, t0.y, rbar.x + 120, rbar.y);
  check("탭을 끌어 오른쪽 칸으로 옮김", (await tabs("right")).length === 2 && (await tabs("left")).length === 1, (await tabs("left")).join() + " | " + (await tabs("right")).join());
  const before = (await tabs("right")).map((x) => x.replace("*", ""));
  const a = await center(".pane.right .tab", 0), b = await center(".pane.right .tab", 1);
  await drag(a.x, a.y, b.r - 4, b.y);
  const after = (await tabs("right")).map((x) => x.replace("*", ""));
  check("같은 칸 안 순서 바꾸기", after.join() === [before[1], before[0]].join(), before.join() + " → " + after.join());
  check("끌고 난 뒤 표시 정리(drag·표식 없음)", (await ev("!document.querySelector('.tab.drag, .drop-mark') && !document.body.classList.contains('dragging-tab')")));

  // ───────── 5. 탭 우클릭 메뉴 — 고정·이름·색상·옮기기
  await click(".pane.left .tab", 0, "right");
  check("탭 우클릭 메뉴가 뜸", (await visible(".menu")) && (await texts(".menu .mi")).some((t) => t.includes("이름 바꾸기")) && (await texts(".menu .mi")).some((t) => t.includes("고정")));
  await shot("05-tab-menu");
  await clickText(".menu .mi", "고정");
  check("고정하면 ✕ 대신 핀", (await ev("document.querySelector('.pane.left .tab .tc svg') !== null")));
  await click(".pane.left .tab .tc");
  check("핀을 누르면 고정 풀림", (await ev("document.querySelector('.pane.left .tab .tc svg') === null")));
  await click(".pane.left .tab", 0, "right"); await clickText(".menu .mi", "고정");
  await click(".pane.left .tab", 0, "right"); await clickText(".menu .mi", "닫기");
  check("고정 탭은 못 닫고 상태 줄에 알림", (await tabs("left")).length === 1 && (await ev(NOTICE)).includes("고정된 탭"), (await ev(NOTICE)));
  await click(".pane.left .tab", 0, "right"); await clickText(".menu .mi", "초록");
  check("색상 라벨: 초록 점이 생김", (await ev("getComputedStyle(document.querySelector('.pane.left .tab .dot')).backgroundColor")) === "rgb(34, 197, 94)");
  await click(".pane.left .tab", 0, "right"); await clickText(".menu .mi", "이름 바꾸기");
  check("이름 바꾸기 대화 상자", (await visible(".dialog")) && (await texts(".dialog h2"))[0] === "탭 이름 바꾸기");
  await shot("06-rename");
  await ev("(() => { const i = document.querySelector('.dialog input[type=text]'); i.value = '기준 도면'; })()");
  await clickText(".dialog .btn", "확인");
  check("탭 이름이 바뀜", (await tabs("left"))[0].includes("(기준 도면)"), (await tabs("left")).join());
  await click(".pane.left .tab", 0, "right"); await clickText(".menu .mi", "고정 풀기");
  await click(".pane.right .tab", 0, "right"); await clickText(".menu .mi", "왼쪽 칸으로");
  check("메뉴로 다른 칸 옮기기", (await tabs("left")).length === 2 && (await tabs("right")).length === 1, (await tabs("left")).join() + " | " + (await tabs("right")).join());

  // ───────── 6. 화면 구성(▦) 프리셋
  await clickText(".tabbar .btn", "▦ 화면");
  check("▦ 화면 메뉴: 저장·탭 순서 처음대로", (await texts(".menu .mi")).some((t) => t.includes("지금 화면 저장")) && (await texts(".menu .mi")).some((t) => t.includes("탭 순서를 처음대로")));
  await shot("07-layout-menu");
  await clickText(".menu .mi", "지금 화면 저장");
  check("프리셋 저장 대화 상자: 기본 이름 '화면 1'", (await ev("document.querySelector('.dialog input[type=text]').value")) === "화면 1");
  await clickText(".dialog .btn", "저장");
  await clickText(".tabbar .btn", "▦ 화면");
  check("저장한 프리셋이 목록에 보임", (await texts(".menu .mi")).includes("화면 1"));
  await clickText(".menu .mi", "탭 순서를 처음대로");
  check("탭 순서 처음대로 호출", (await calls()).includes("ws_reset_order"));

  // ───────── 7. 분할 끄기 · 도구 모음 고정 · 맨 위 고정
  await clickText(".head button", "화면 분할");
  check("분할 끄면 오른쪽 칸 사라짐·탭이 왼쪽에 모임", !(await visible(".pane.right")) && (await tabs("left")).length === 3, (await tabs("left")).join());
  await click(".head button[data-opener]");
  await click(".toolbox header button", 0); // 핀
  await click(".toolbox .tool-it", 0);
  check("도구 모음 고정: 도구를 눌러도 창이 남음", (await visible(".toolbox")) && (await tabs("left")).length === 4);
  check("고정 상태 저장(ui_set toolbox_pinned)", (await ev("window.__ui.toolbox_pinned")) === true);
  await click(".toolbox header button", 1);
  check("맨 위 고정 호출", (await calls()).includes("win.setAlwaysOnTop:true"));
  await click(".toolbox header button", 0);
  check("핀을 풀면 도구 모음이 닫힘", !(await visible(".toolbox")));
  await click(".head button[data-opener]"); await click(".toolbox [data-tool=drawing_path]");
  await click(".head button[data-opener]");
  await clickAt(700, 700);
  check("바깥을 누르면 도구 모음 닫힘", !(await visible(".toolbox")));

  // ───────── 8. 머리 줄 메뉴·설정·전체화면·창 단추
  await clickText(".head button", "글자 크기");
  check("글자 크기 메뉴: 80~160%", (await texts(".menu .mi")).length === 9);
  await clickText(".menu .mi", "130%");
  check("글자 크기 130%: 배율 적용·저장", (await ev("getComputedStyle(document.documentElement).getPropertyValue('--k').trim()")) === "1.3" && (await ev("window.__ui.font_scale")) === 1.3);
  await audit("글자 크기 130%");
  await shot("08-font-130");
  await clickText(".head button", "글자 크기"); await clickText(".menu .mi", "100%");
  await clickText(".head button", "플로팅");
  check("플로팅 메뉴: 도구 모음 새 창·시계·플로팅 모두 끄기·다시 띄우기(W8)", JSON.stringify(await ev("[...document.querySelectorAll('.menu .mi')].map((b) => b.children[1].textContent)")) === JSON.stringify(["도구 모음 새 창", "시계", "플로팅 모두 끄기", "플로팅 다시 띄우기"]));
  await ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))"); await sleep(100);
  await clickText(".head button", "설정…");
  check("설정 대화 상자: 첫 쪽은 [내보내기·가져오기] · [테마] 쪽 없음 · 떠 있는 창은 불투명 판 + 그늘", (await visible(".dialog.set-win")) && (await texts(".set-nav-i"))[0] === "내보내기·가져오기" && !(await texts(".set-nav-i")).includes("테마") && !(await visible(".bg-settings")) && await ev(`(() => { const d = getComputedStyle(document.querySelector('.dialog')); return /(to right bottom|to bottom right)/.test(d.backgroundImage) && d.boxShadow.includes('rgba(0, 0, 0, 0.55)') && d.backdropFilter === 'none'; })()`));
  await shot("09-settings");
  await clickText(".dialog .btn", "닫기");
  await clickText(".head button", "전체화면");
  check("전체화면 호출·둥근 틀 해제", (await calls()).includes("win.setFullscreen:true") && (await ev("document.documentElement.hasAttribute('data-maximized')")));
  await clickText(".head button", "전체화면");
  // F11 = 머리 줄 [전체화면] 과 같은 동작(원본 ui/app.py F11 키 처리기 — 조건 없음). 꾹 눌러 반복되는 키는 한 번만
  const fsLog = async () => (await calls()).filter((c) => c.startsWith("win.setFullscreen")).join();
  const fsBefore = (await fsLog()).split(",").filter(Boolean).length;
  const f11 = (extra = "") => ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'F11', bubbles: true, cancelable: true${extra} }))`);
  check("F11 → 키의 기본 동작은 막고 전체화면 켬(단추와 같은 setFullscreen 호출)·안내 글", (await f11()) === false && (await fsLog()).split(",").filter(Boolean).length === fsBefore + 1 && (await fsLog()).endsWith("win.setFullscreen:true") && (await ev("document.documentElement.hasAttribute('data-maximized')")) && (await ev(NOTICE)) === "전체화면 — F11 로 끝내기", (await fsLog()) + " | " + (await ev(NOTICE)));
  await f11(", repeat: true"); await sleep(150);
  check("F11 을 꾹 눌러 반복되는 키는 무시", (await fsLog()).split(",").filter(Boolean).length === fsBefore + 1);
  await ev("(() => { const i = document.createElement('input'); i.id = 'zz-in'; document.body.append(i); i.focus(); })()");
  await f11(); await sleep(150);
  check("F11 → 입력 칸에 커서가 있어도 같은 동작(원본에 조건 없음) — 전체화면 끔·안내 글", (await fsLog()).endsWith("win.setFullscreen:false") && !(await ev("document.documentElement.hasAttribute('data-maximized')")) && (await ev(NOTICE)) === "전체화면을 끝냈습니다", (await fsLog()) + " | " + (await ev(NOTICE)));
  await ev("document.getElementById('zz-in').remove()");
  await click(".wc .wc-max");
  check("최대화 단추 호출·단추 모양 바뀜", (await calls()).includes("win.toggleMaximize") && (await visible(".wc .wc-restore")) && !(await visible(".wc .wc-max")));
  await click(".wc .wc-restore");

  // ───────── 10. 좁은 창 900×600 · 글자 160%
  await size(900, 600);
  await sleep(300);
  await audit("900×600");
  check("좁은 폭: 접힌 단추는 [⋯] 로 모임", await (async () => { const folded = await ev("[...document.querySelectorAll('.head > .btn')].filter((b) => b.hidden).length"); const over = await visible(".head button[aria-label='더 보기']"); return folded === 0 ? !over : over; })());
  await clickText(".head button", "화면 분할");
  await audit("900×600 분할");
  await shot("11-narrow-split");
  await clickText(".head button", "글자 크기"); await clickText(".menu .mi", "160%");
  await sleep(300);
  await audit("900×600 글자 160%");
  check("글자 160% 좁은 폭: [⋯] 메뉴에 접힌 단추", await (async () => { if (!(await visible(".head button[aria-label='더 보기']"))) return false; await click(".head button[aria-label='더 보기']"); const t = await texts(".menu .mi"); await ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))"); return t.length > 0; })());
  await shot("12-narrow-160");
  await clickText(".head button", "글자 크기").catch(async () => { await click(".head button[aria-label='더 보기']"); await clickText(".menu .mi", "글자 크기"); });
  await clickText(".menu .mi", "100%");

  // ───────── 10a. 도구 모음 — 낮은 창·큰 글자에서도 겹침·넘침 없이 끝 도구까지 닿음
  for (const [w, hh, k] of [[1360, 860, 1], [900, 600, 1.6], [640, 400, 1], [640, 400, 1.6]]) {
    await size(w, hh); await ev(`document.documentElement.style.setProperty('--k', '${k}')`);
    await ev("import('/js/toolbox.js').then((m) => m.openToolbox(document.querySelector('.pane.left [data-opener]'), 'left'))"); await sleep(250);
    const { bad } = await A.toolList();
    check(`edge_도구 모음 ${w}×${hh} 글자 ${k * 100}%: 겹침·넘침 없음`, bad.length === 0, bad.join("; "));
    await shot(`13-toolbox-${w}x${hh}-${k * 100}`);
    await ev("import('/js/toolbox.js').then((m) => m.closeToolbox())"); await sleep(250);
  }
  await size(1360, 860);
  await open("?mobile");
  await ev("import('/js/toolbox.js').then((m) => m.openToolbox(document.body, 'left'))"); await sleep(250);
  const phone = (await A.toolList()).secs;
  check("edge_폰(할 일만): 분류는 '기본' 하나", JSON.stringify(phone) === '[["기본","todo"]]', JSON.stringify(phone));

  // ───────── 10b. 공통 함수·ctx·종료·이벤트 (도구 일곱이 함께 쓰는 틀 — 설계도 5절)
  await open("?teal");
  check("시작하자마자 저장된 색 라벨 점이 그려짐(labels_get 을 첫 그림 전에 읽음)", (await ev("getComputedStyle(document.querySelector('.pane.left .tab .dot')).backgroundColor")) === "rgb(20, 184, 166)");
  await open();
  const J = (expr) => ev(`(async () => { const api = await import("/js/api.js"); const { makeCtx } = await import("/js/tools/ctx.js"); const { addExitHook } = await import("/js/exit.js"); const { S } = await import("/js/state.js"); return (${expr}); })()`);
  check("공통 설정: 섹션 저장은 합침, 바꾸기는 통째로, 읽기는 사본", await J(`(async () => {
    await api.settingsSave("todo", { a: { x: 1 } }); await api.settingsSave("todo", { a: { y: 2 } });
    const m = await api.settingsGet("todo"); await api.settingsReplace("todo", { a: { z: 3 } }); const r = await api.settingsGet("todo");
    return JSON.stringify(m.a) === '{"x":1,"y":2}' && JSON.stringify(r.a) === '{"z":3}'; })()`));
  check("공통 설정: ui 섹션은 도구가 쓰지 못함(틀이 관리)", await J(`api.settingsSave("ui", { font_scale: 2 }).then(() => false, (e) => String(e).includes("틀이 관리"))`));
  check("ctx: 섹션 이름 1번 `todo`·2번 `todo#2`, 기억 키 `<탭 id>.<이름>`", await J(`(() => { const t = { key: "todo", name: "할 일 관리", icon: "할" }; const a = makeCtx("todo", t, 1), b = makeCtx("todo#2", t, 2); const ok = a.sectionName() === "todo" && b.sectionName() === "todo#2" && b.uiKey("board") === "todo#2.board"; a.dispose(); b.dispose(); return ok; })()`));
  check("ctx: 경계·열 너비 기억 저장(ui.splits·ui.columns)과 읽기", await J(`(async () => { const t = { key: "todo", name: "할 일 관리", icon: "할" }; const c = makeCtx("todo", t, 1);
    const ok = await c.mem.set("splits", "board", 0.42) && await c.mem.set("columns", "grid", [80, 120]) && c.mem.get("splits", "board") === 0.42 && c.mem.get("columns", "grid").join() === "80,120" && c.mem.get("splits", "없음", 7) === 7;
    const bad = await c.mem.set("틀린종류", "x", 1); c.dispose(); return ok && bad === false; })()`));
  const mem = await ev("JSON.stringify([window.__ui.splits, window.__ui.columns])");
  check("ui_mem_set 이 앱까지 감", mem === '[{"todo.board":0.42},{"todo.grid":[80,120]}]', mem);
  check("공통 클립보드·열기·파일 고르기", await J(`(async () => {
    const c = await api.copyText("가나다"); window.__dialogResult = "C:\\\\견본\\\\a.xlsx"; const f = await api.pickFile({ title: "고르기", filters: [["엑셀", "*.xlsx"]] }); window.__dialogResult = null;
    const none = await api.pickFolder({}); const op = await api.shellOpen("C:\\\\견본"); return c && window.__clip === "가나다" && f === "C:\\\\견본\\\\a.xlsx" && none === null && op === true; })()`));
  await J(`api.shellOpen("C:\\\\없는 폴더", "열기 실패")`).catch(() => {});
  check("열기 실패는 알림 상자(제목 '열기 실패')", await waitFor("document.querySelector('.dialog h2')?.textContent === '열기 실패'", 2000));
  await clickText(".dialog .btn", "확인");
  check("색상 라벨 목록: 앱이 준 목록으로 점 색을 그림(`labels_get`)", await J(`(async () => { const { loadLabels, labelHex } = await import("/js/labels.js"); const l = await loadLabels("tabs"); return l.choices.length === 8 && labelHex("teal", "tabs") === "#14b8a6" && labelHex("#ABCDEF", "tabs") === "#abcdef" && labelHex("없는색", "tabs") === null; })()`));
  // 이벤트: 앱의 상태 줄 알림
  await ev("window.__emit('status', { text: '일꾼이 알림', level: 'ok' })");
  check("앱 이벤트 `status` → 상태 줄", (await ev(NOTICE)) === "일꾼이 알림");
  // 종료: 닫기 요청 → 훅(저장) → app_exit. 훅이 실패하면 [그래도 종료] 확인
  await ev("window.__calls.length = 0");
  await J(`(addExitHook("t1", "견본 도구", async () => { window.__saved = (window.__saved || 0) + 1; }), 0)`);
  await ev("window.__emit('app:close-request')");
  check("닫기 요청 → 훅 실행 → app_exit", await waitFor("window.__saved === 1 && window.__calls.includes('app_exit')", 3000));
  await J(`(addExitHook("t2", "고장난 도구", async () => { throw "디스크가 가득 참"; }), 0)`);
  await ev("window.__calls.length = 0; window.__closeLog = []; window.__emit('app:close-request')");
  check("훅이 실패하면 이름과 함께 [그래도 종료] 확인을 묻고 종료하지 않음", (await waitFor("document.querySelector('.dialog h2')?.textContent === '저장하지 못한 것이 있습니다'", 3000)) && (await texts(".dialog .db"))[0].includes("고장난 도구") && !(await calls()).includes("app_exit"));
  check("[그래도 종료] 확인을 묻는 동안 앱에 `asking` 을 알림(20초 강제 종료가 사용자를 자르지 않게)", await J(`window.__closeState === "asking"`));
  check("질문이 떠 있는 동안 `asking` 을 주기적으로 다시 알림(살아 있음 표시 — 화면이 죽으면 끊겨 앱이 강제 종료를 다시 건다)", await waitFor("window.__closeLog.filter((s) => s === 'asking').length >= 3", 6000));
  await shot("14-exit-confirm");
  await clickText(".dialog .btn", "취소");
  await sleep(200);
  check("취소하면 종료하지 않고 알림", !(await calls()).includes("app_exit") && (await ev(NOTICE)).includes("종료를 취소"));
  check("취소하면 앱에 `idle` 을 알림(요청 20초 뒤 앱이 끝나지 않게)", await J(`window.__closeState === "idle"`));
  const afterCancel = await J(`window.__closeLog.length`);
  await sleep(2600);
  check("취소한 뒤에는 알림을 멈춤(마지막이 `idle`, 더 늘지 않음)", await J(`window.__closeLog.at(-1) === "idle" && window.__closeLog.length === ${afterCancel}`));
  // 질문 상자가 오류를 내도 `asking` 이 앱에 굳지 않는다(finally 에서 idle) — 상자를 붙이는 순간만 한 번 던지게 한다
  await ev("window.__closeLog = []; window.__calls.length = 0; { const a = document.body.append; document.body.append = function () { document.body.append = a; throw new Error('상자 오류'); }; } window.__emit('app:close-request')");
  check("질문 상자가 오류를 내면 `idle` 로 정리하고 알리며 종료하지 않음", await waitFor("window.__closeLog.at(-1) === 'idle'", 3000) && await waitFor(NOTICE.replace("m.toastHistory().at(-1)?.text ?? ''", "m.toastHistory().some((x) => x.text.includes('종료 처리 중 오류'))"), 3000) && !(await calls()).includes("app_exit"));
  await ev("window.__emit('app:close-request')");
  await waitFor("document.querySelector('.dialog')", 2000);
  await clickText(".dialog .btn", "그래도 종료");
  check("[그래도 종료] 를 누르면 종료", await waitFor("window.__calls.includes('app_exit')", 2000));
  // 탭 알림: 뒤에 있는 탭의 알림은 기억해 두었다가 앞에 오면 보임
  await open();
  check("탭 알림: 뒤에 있는 탭(앞이 아닌 id)의 알림은 안 내고 기억했다가 앞에 오면 한 번 냄(토스트)", await J(`(async () => {
    const { showStatusOf } = await import("/js/tools/ctx.js"); const { toastHistory } = await import("/vendor/toast.js"); const t = { key: "todo", name: "할 일 관리", icon: "할" }; const c = makeCtx("뒤탭", t, 1);
    const n = () => toastHistory().filter((x) => x.text === "뒤에서 한 말").length; c.say("뒤에서 한 말", "warn");
    const unchanged = n() === 0; showStatusOf("뒤탭"); showStatusOf("뒤탭");
    const shown = n() === 1 && toastHistory().at(-1).level === "warn"; c.dispose(); return unchanged && shown; })()`));
  check("탭 닫으면 ctx 정리(종료 훅 해제)", await J(`(async () => { const t = { key: "todo", name: "할 일 관리", icon: "할" }; const c = makeCtx("zz", t, 1); let n = 0; c.addExit("x", () => { n++; }); const { runExitHooks } = await import("/js/exit.js"); c.dispose(); await runExitHooks(); return n === 0; })()`));
  check("화면 오류 없음(공통 함수 시험)", consoleErrors.length === 0, consoleErrors.slice(0, 3).join(" | "));

  // ───────── 11. 시연판·알림
  await open("?portable&notice");
  check("시연판 표시(상태 줄)와 알림 대화 상자", (await texts(".status em"))[0]?.includes("시연판") && (await texts(".dialog .db"))[0]?.includes("새 판 2.0.0"));
  await shot("13-notice");
  check("화면 오류 없음(콘솔·예외)", consoleErrors.length === 0, consoleErrors.slice(0, 3).join(" | "));
} catch (e) {
  check("시험 진행 중 예외 없음", false, String(e.stack || e));
  try { await shot("zz-error"); } catch { /* 캡처 실패는 무시 */ }
} finally {
  const { pass, fail } = results();
  console.log(`\n${pass} 통과, ${fail} 실패`);
  try { await send("Browser.close"); } catch { /* 이미 닫힘 */ }
  await sleep(300);
  close();
  process.exit(fail ? 1 : 0);
}
