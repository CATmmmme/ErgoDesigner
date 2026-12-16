// 태그 관리 화면 시험(web/js/tags.js) — 헤드리스 크롬 + 모의 명령(mock_tags.js)으로 실제 마우스·키 입력을 눌러 본다.
// 규칙(정리·저장·쓰는 곳 세기·지우기)의 옳음은 Rust 시험(cargo test -p drawbom-core labeltags·tools::todo::labels)이 본다 — 여기는 화면이 그 명령을 맞게 부르고 보여 주는지 본다.
// 사용: node tests/web/tags_check.mjs <크롬 경로> <캡처 폴더>
import { launch } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/tags_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: ["mock_tags.js"] });
const { A, check, sleep } = T;
const { ev, click, clickText, shot, size, texts, visible, center, send } = A;
const D = ".tg-dialog";
const tg = () => ev("JSON.parse(JSON.stringify(window.__tg.tags))");
const saves = () => ev("window.__tg.saves.length");
const msg = () => ev("document.querySelector('.tg-msg').textContent");
const rowKeys = (sec) => ev(`[...document.querySelectorAll('${D} .tg-box > *')].reduce((a, e) => { if (e.matches('.tg-h')) a.push({ h: e.textContent, keys: [] }); else if (e.matches('.tg-row')) a[a.length - 1].keys.push(e.dataset.key); return a; }, [])`);
const names = () => ev(`[...document.querySelectorAll('${D} .tg-row')].map((r) => r.dataset.key + ':' + r.querySelectorAll('input')[0].value)`);
const key = async (k) => { const code = k === "Enter" ? { code: "Enter", windowsVirtualKeyCode: 13, text: "\r", unmodifiedText: "\r" } : { code: "Escape", windowsVirtualKeyCode: 27 }; await send("Input.dispatchKeyEvent", { type: "keyDown", key: k, ...code }); await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, ...code }); await sleep(250); };
const typeIn = async (sel, nth, text) => { await click(sel, nth); await ev(`document.querySelectorAll(${JSON.stringify(sel)})[${nth}].select()`); await send("Input.insertText", { text }); };
const rowBtn = (rowKey, label) => ev(`(() => { const r = document.querySelector('${D} .tg-row[data-key="${rowKey}"]'); const b = [...r.querySelectorAll('button')].find((x) => x.textContent.trim() === ${JSON.stringify(label)}); const c = b.getBoundingClientRect(); return { x: c.left + c.width / 2, y: c.top + c.height / 2, off: b.disabled }; })()`);
const pressRow = async (rowKey, label) => { const c = await rowBtn(rowKey, label); await A.clickAt(c.x, c.y); await sleep(200); };
const openFromTab = async () => { await click(".pane.left .tab", 0, "right"); await sleep(250); await clickText(".menu .mi", "태그 관리…"); await sleep(400); };
const close = async () => { await clickText(`${D} .btn`, "닫기"); await sleep(300); };
/** 겹침·넘침 — 대화 상자 안: 줄 자식 서로 안 겹침·줄 밖으로 안 나감·가로 넘침 없음·창 안 */
const auditDialog = (name) => ev(`(() => {
  const out = [], d = document.querySelector('${D}'); if (!d) return ['창 없음'];
  const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && !e.closest('[hidden]'); };
  const nm = (e) => ((e.textContent || e.getAttribute('aria-label') || e.className) + '').trim().slice(0, 18);
  const dr = d.getBoundingClientRect();
  if (dr.left < -0.5 || dr.top < -0.5 || dr.right > innerWidth + 0.5 || dr.bottom > innerHeight + 0.5) out.push('창이 화면 밖');
  const body = d.querySelector('.tg-body'); if (body.scrollWidth > body.clientWidth + 1) out.push('본문 가로 넘침 ' + body.scrollWidth + ' > ' + body.clientWidth);
  const groups = [...d.querySelectorAll('.tg-row, .tg-new, .tg-free, .tg-scope, .tg-confirm-b, .df')].filter(vis);
  for (const g of groups) {
    const gr = g.getBoundingClientRect(), kids = [...g.children].filter(vis);
    for (const k of kids) { const r = k.getBoundingClientRect(); if (r.right > gr.right + 0.5 || r.left < gr.left - 0.5) out.push('줄 밖으로 나감: ' + nm(k)); if (k.matches('button') && k.scrollWidth > k.clientWidth + 1) out.push('글이 잘림: ' + nm(k)); }
    const flat = kids.flatMap((k) => (k.matches('.tg-act') ? [...k.children] : [k]));
    for (let i = 0; i < flat.length; i++) for (let j = i + 1; j < flat.length; j++) { const a = flat[i].getBoundingClientRect(), b = flat[j].getBoundingClientRect(); if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) out.push('겹침: ' + nm(flat[i]) + ' / ' + nm(flat[j])); }
  }
  return out;
})()`).then((o) => check(`겹침·넘침 없음 — ${name}`, o.length === 0, o.join("; ")));

try {
  await size(1360, 860);
  await T.open();

  // ───────── 1. 탭 우클릭 → [태그 관리…]
  await click(".pane.left .tab", 0, "right"); await sleep(250);
  check("탭 우클릭 메뉴에 [태그 관리…] 가 색상 라벨 아래에 있음", (await texts(".menu .mi")).join("|").includes("색 없음|태그 관리…"), (await texts(".menu .mi")).join("|"));
  await clickText(".menu .mi", "태그 관리…"); await sleep(400);
  check("창이 뜨고 제목에 도구 이름(탭)", (await visible(D)) && (await texts(`${D} h2`))[0] === "태그 관리 — 탭", (await texts(`${D} h2`)).join());
  check("두 칸: 이 도구(탭) — 로컬 → 글로벌, 둘 다 (없음)", JSON.stringify(await rowKeys()) === JSON.stringify([{ h: "이 도구(탭) — 로컬", keys: [] }, { h: "글로벌 — 모든 도구", keys: [] }]) && (await texts(`${D} .tg-none`)).join() === "(없음),(없음)");
  check("태그 없는 색 여덟 칩 + 새 색 줄 + 닫기", (await texts(`${D} .tg-chip`)).join() === "● 빨강,● 주황,● 노랑,● 초록,● 청록,● 파랑,● 보라,● 분홍" && (await visible(`${D} .tg-color`)) && (await texts(`${D} .tg-new .btn`)).join() === "글로벌에 추가,이 도구에 추가");
  check("도구 고르기 칸은 없음(도구가 정해져 있다)", !(await visible(`${D} .tg-scope`)));
  await audit1("처음");
  await shot("tg-01-empty");

  // ───────── 2. 기본 색 눌러 글로벌 태그 줄 만들기 → 이름 적고 Enter
  await clickText(`${D} .tg-chip`, "빨강");
  check("[● 빨강] → 글로벌에 빨강 줄이 생기고 칩에서 빠짐·즉시 저장", JSON.stringify((await tg()).global) === JSON.stringify([{ key: "red", name: "", desc: "", hex: "#ef4444" }]).replace(',"hex":"#ef4444"', "") && (await saves()) === 1 && (await msg()) === "추가했습니다: 빨강" && (await texts(`${D} .tg-chip`)).length === 7, JSON.stringify(await tg()));
  await typeIn(`${D} .tg-row .tg-in`, 0, "긴급");
  await key("Enter");
  check("이름 칸 Enter → 저장되고 창은 닫히지 않음", (await tg()).global[0].name === "긴급" && (await visible(D)) && (await saves()) === 2, JSON.stringify((await tg()).global));
  await typeIn(`${D} .tg-row .tg-in`, 1, "오늘 안에");
  await clickText(`${D} .btn`, "닫기");
  check("설명 칸은 Enter 없이 [닫기] 만 눌러도 저장(칸을 떠날 때 저장)", (await tg()).global[0].desc === "오늘 안에" && !(await visible(D)), JSON.stringify((await tg()).global));

  // ───────── 3. 열린 목록에 이름이 반영(탭 우클릭 메뉴의 라벨 이름)
  await click(".pane.left .tab", 0, "right"); await sleep(250);
  check("저장한 태그 이름이 탭 색상 라벨 메뉴에 바로 보임(긴급)", (await texts(".menu .mi")).includes("긴급"), (await texts(".menu .mi")).join("|"));
  await clickText(".menu .mi", "태그 관리…"); await sleep(400);
  check("다시 열면 저장한 줄이 그대로(빨강 = 긴급)", (await names()).join() === "red:긴급");
  // 4b(R0739): 동기화가 설정을 바꿨다는 알림(`hub:settings-changed`) — 열려 있는 목록이 새 값으로 바뀌어야 다음 저장이 옛 목록을 되쓰지 않는다
  await ev("(() => { window.__tg.tags.global[0].name = '다른PC'; document.dispatchEvent(new CustomEvent('hub:settings-changed')); })()"); await sleep(300);
  check("동기화가 태그를 바꾸면 열린 창의 목록도 새 값(빨강 = 다른PC)", (await names()).join() === "red:다른PC", (await names()).join());
  await ev("(() => { window.__tg.tags.global[0].name = '긴급'; document.dispatchEvent(new CustomEvent('hub:settings-changed')); })()"); await sleep(300);
  check("다시 바뀌면 다시 따라간다(빨강 = 긴급)", (await names()).join() === "red:긴급", (await names()).join());

  // ───────── 4. 새 색 — 색 고르는 칸 + 이름
  await ev("(() => { const c = document.querySelector('.tg-color'); c.value = '#123456'; })()");
  await typeIn(`${D} .tg-new-name`, 0, "협력사");
  await clickText(`${D} .tg-new .btn`, "글로벌에 추가");
  const t4 = await tg();
  check("새 색 #123456·협력사 → 글로벌 둘째 줄, 이름 칸 비움", t4.global[1]?.key === "#123456" && t4.global[1]?.name === "협력사" && (await ev("document.querySelector('.tg-new-name').value")) === "", JSON.stringify(t4.global));
  await clickText(`${D} .tg-new .btn`, "글로벌에 추가");
  check("같은 색을 또 더하면 '이미 있는 색입니다' 이고 저장 안 함", (await msg()) === "이미 있는 색입니다" && (await ev("document.querySelector('.tg-msg').classList.contains('warn')")) && (await tg()).global.length === 2);
  await typeIn(`${D} .tg-new-name`, 0, "이 도구용");
  await ev("document.querySelector('.tg-color').value = '#abcdef'");
  await clickText(`${D} .tg-new .btn`, "이 도구에 추가");
  check("[이 도구에 추가] → 로컬(탭) 칸에 들어감", (await tg()).local.tabs.map((e) => e.key + ":" + e.name).join() === "#abcdef:이 도구용" && (await rowKeys())[0].keys.join() === "#abcdef", JSON.stringify((await tg()).local));
  await audit1("줄 넷");
  await shot("tg-02-rows");

  // ───────── 5. ↑↓·옮기기
  await pressRow("#123456", "↑");
  check("↑ → 협력사가 맨 위, 빨강이 둘째", (await tg()).global.map((e) => e.key).join() === "#123456,red", JSON.stringify((await tg()).global.map((e) => e.key)));
  check("맨 위 줄의 ↑·맨 아래 줄의 ↓ 는 꺼져 있음", (await rowBtn("#123456", "↑")).off && (await rowBtn("red", "↓")).off && !(await rowBtn("red", "↑")).off);
  await pressRow("#123456", "→이 도구");
  check("[→이 도구] → 글로벌에서 로컬로 옮겨짐(이름 그대로)", (await tg()).global.map((e) => e.key).join() === "red" && (await tg()).local.tabs.map((e) => e.key).join() === "#abcdef,#123456" && (await msg()) === "옮겼습니다: 협력사", `${await msg()} ${JSON.stringify(await tg())}`);
  await pressRow("#abcdef", "→글로벌");
  check("[→글로벌] → 로컬에서 글로벌로", (await tg()).global.map((e) => e.key).join() === "red,#abcdef" && (await tg()).local.tabs.map((e) => e.key).join() === "#123456");

  // ───────── 6. 지우기 — 기본 색·다른 쪽에도 있는 색은 바로, 사용자 색은 쓰는 곳을 보이고 확인
  await pressRow("red", "✕");
  check("기본 색 ✕ → 확인 없이 태그 줄만 지움(색·항목 라벨은 그대로)", (await tg()).global.map((e) => e.key).join() === "#abcdef" && (await msg()) === "태그를 지웠습니다(색·항목 라벨은 그대로)" && !(await visible(".tg-confirm")));
  await ev("window.__tg.use({ '#abcdef': { todo: 3, shortcuts: 2, tabs: 1 } }), true");
  await ev("window.__TAURI__.core.invoke('ws_update_meta', { id: 'shortcuts', patch: { color: '#abcdef' } })");
  await pressRow("#abcdef", "✕");
  check("사용자 색 ✕ → 쓰는 곳 수 안내(할 일 3 · 바로가기 2 · 탭 1)와 [지우기 — 라벨 없음으로]·[취소]", (await visible(".tg-confirm")) && (await texts(".tg-warn"))[0] === "사용자 색 #abcdef 를 지웁니다 — 쓰는 곳 6개(할 일 3 · 바로가기 2 · 탭 1)는 라벨 없음이 됩니다." && (await texts(".tg-confirm-b .btn")).join() === "지우기 — 라벨 없음으로,취소", (await texts(".tg-warn")).join());
  await audit1("지우기 확인 줄");
  await shot("tg-03-confirm");
  await clickText(".tg-confirm-b .btn", "취소");
  check("[취소] → 확인 줄이 닫히고 아무것도 안 지움", !(await visible(".tg-confirm")) && (await tg()).global.length === 1 && (await ev("window.__tg.cleared.length")) === 0);
  await pressRow("#abcdef", "✕");
  await clickText(".tg-confirm-b .btn", "지우기");
  check("[지우기] → 쓰는 곳을 비우고(clear_usage) 줄을 뺌·탭 색도 비움", (await ev("window.__tg.cleared.join()")) === "#abcdef" && (await tg()).global.length === 0 && (await msg()) === "지웠습니다 — 라벨 없음으로 바꾼 곳 6개" && !(await visible(".tg-confirm")), `${await msg()}`);
  check("열린 탭의 색이 바로 사라짐(작업 공간 모양을 받아 그림)", (await ev("window.__TAURI__.core.invoke('app_info').then((v) => v.view.ws.instances.shortcuts.color)")) === null);

  // ───────── 7. 저장 실패·Esc·한 번에 하나
  await ev("window.__tg.failSave = true");
  await clickText(`${D} .tg-chip`, "파랑");
  check("저장 실패 → '저장하지 못했습니다' (경고 색)", (await msg()).startsWith("저장하지 못했습니다") && (await ev("document.querySelector('.tg-msg').classList.contains('warn')")), await msg());
  await ev("window.__tg.failSave = false");
  await key("Escape");
  check("Esc → 창이 닫힘", !(await visible(D)) && !(await visible(".scrim")));
  await openFromTab();
  await ev("import('/js/tags.js').then((m) => m.openTagManager('tabs'))");
  check("창이 이미 떠 있으면 또 열지 않음", (await ev("document.querySelectorAll('.tg-dialog').length")) === 1);
  await key("Escape");

  // ───────── 8. 바로가기 도구: 라벨 거르기 → 태그 관리…, 저장하면 목록이 따라 바뀜
  check("바로가기 라벨 거르기 칸 맨 끝이 [태그 관리…]", (await ev("[...document.querySelector('[aria-label=\"라벨 거르기\"]').options].at(-1).textContent")) === "태그 관리…");
  await ev("(() => { const s = document.querySelector('[aria-label=\"라벨 거르기\"]'); s.value = '__manage__'; s.dispatchEvent(new Event('change', { bubbles: true })); })()");
  await sleep(500);
  check("고르면 창이 뜸 — 제목 '태그 관리 — 바로가기'", (await visible(D)) && (await texts(`${D} h2`))[0] === "태그 관리 — 바로가기", (await texts(`${D} h2`)).join());
  await clickText(`${D} .tg-chip`, "초록");
  await typeIn(`${D} .tg-row .tg-in`, 0, "합격");
  await key("Enter");
  await close();
  check("저장하면 바로가기의 라벨 거르기 목록에 '● 합격' 이 생김", (await ev("[...document.querySelector('[aria-label=\"라벨 거르기\"]').options].map((o) => o.textContent).join('|')")).includes("● 합격"), await ev("[...document.querySelector('[aria-label=\"라벨 거르기\"]').options].map((o) => o.textContent).join('|')"));
  check("라벨 거르기 선택이 [태그 관리…] 에서 원래 값으로 돌아와 있음", (await ev("document.querySelector('[aria-label=\"라벨 거르기\"]').value")) === "");

  // ───────── 9. 할 일 라벨 메뉴 맨 아래 [태그 관리…]
  await ev("import('/js/tools/todo/util.js').then((m) => m.labelMenu({ x: 300, y: 200 }, null, () => {}, '메모 색상 라벨'))");
  await sleep(500);
  check("할 일 라벨 메뉴: 로컬(없음) → 글로벌(초록=합격) → 기본 색 … → 없음 → 태그 관리…", (await texts(".menu .mi")).slice(-2).join("|").replace("✓", "") === "없음|태그 관리…" && (await texts(".menu .mi")).includes("합격"), (await texts(".menu .mi")).join("|"));
  await clickText(".menu .mi", "태그 관리…"); await sleep(400);
  check("누르면 제목 '태그 관리 — 할 일 관리' 로컬 칸이 할 일 것", (await texts(`${D} h2`))[0] === "태그 관리 — 할 일 관리" && (await rowKeys())[0].h === "이 도구(할 일 관리) — 로컬", (await texts(`${D} h2`)).join());
  await key("Escape");

  // ───────── 10. 도구 고르는 칸(설정 창의 [태그] 칸이 쓰는 꼴) — buildTagPage
  await ev("import('/js/tags.js').then((m) => { const host = document.createElement('div'); host.id = 'tg-host'; host.className = 'dialog'; document.body.append(host); window.__page = m.buildTagPage(host, { scope: 'todo', scopePick: true }); return window.__page.ready; })");
  await sleep(400);
  check("scopePick: 도구 고르기 칸이 보이고 셋(탭·바로가기·할 일 관리)", (await visible("#tg-host .tg-scope")) && (await ev("[...document.querySelectorAll('#tg-host .tg-scope-sel option')].map((o) => o.textContent).join()")) === "탭,바로가기,할 일 관리");
  await ev("(() => { const s = document.querySelector('#tg-host .tg-scope-sel'); s.value = 'tabs'; s.dispatchEvent(new Event('change', { bubbles: true })); })()");
  await sleep(200);
  check("도구를 바꾸면 로컬 칸 제목이 바뀜", (await ev("document.querySelector('#tg-host .tg-h').textContent")) === "이 도구(탭) — 로컬");
  await ev("document.querySelector('#tg-host').remove()");

  // ───────── 11. 크기별 겹침·넘침 — 줄이 가장 많은 상태로
  await openFromTab();
  for (const k of ["주황", "노랑", "청록"]) await clickText(`${D} .tg-chip`, k);
  await ev("document.querySelector('.tg-color').value = '#654321'");
  await typeIn(`${D} .tg-new-name`, 0, "아주 아주 긴 태그 이름 서른 글자까지 들어갑니다 정말로");
  await clickText(`${D} .tg-new .btn`, "이 도구에 추가");
  await typeIn(`${D} .tg-row .tg-in`, 1, "설명 칸에는 이백 글자까지 적을 수 있어서 이렇게 길게 적어도 줄 안에서 잘 보이고 겹치지 않아야 합니다");
  await key("Enter");
  await ev("window.__tg.use({ '#654321': { todo: 1 } }), true");
  await pressRow("#654321", "✕");
  for (const [w, h, k, name] of [[1360, 860, 1, "1360×860"], [900, 600, 1, "900×600"], [1360, 860, 1.3, "글자 130%"], [1360, 860, 1.6, "글자 160%"], [900, 600, 1.6, "900×600·글자 160%"], [700, 520, 1, "700×520"]]) {
    await size(w, h);
    await ev(`document.documentElement.style.setProperty('--k', ${JSON.stringify(String(k))})`);
    await sleep(400);
    await auditDialog(name);
    if (name === "1360×860") await shot("tg-04-full");
    if (name === "900×600·글자 160%") await shot("tg-05-900-160");
  }
  await ev("document.documentElement.style.setProperty('--k', '1')");
  await size(1360, 860);
  await key("Escape");
} catch (e) {
  check("시험 중 예외 없음", false, e.stack || e);
  try { await shot("tg-error"); } catch { /* 무시 */ }
}
await T.finish();

function audit1(name) { return auditDialog(name); }
