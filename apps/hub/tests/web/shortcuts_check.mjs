// 바로가기(W2) 화면 시험 — 헤드리스 크롬에 web/ 을 띄우고(mock_tauri.js + mock_shortcuts.js) 실제 마우스·키보드 입력으로 주요 흐름을 눌러 보고,
// 겹침·넘침을 재고 캡처한다. 규칙(저장 형식·편집·배치)의 진짜 시험은 Rust(crates/core/src/tools/shortcuts/tests.rs)이고, 여기는 화면이 그 규칙을 제대로 부르고 그리는지를 본다.
// 값 칸(select)은 실제 목록 창을 못 띄우므로 값을 바꾸고 change 이벤트를 보낸다(그 외 눌림·끌기·쓰기는 모두 CDP 입력 이벤트).
// 사용: node tests/web/shortcuts_check.mjs <크롬 경로> <캡처 폴더>
import { readFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { launch, NOTICE, NOTICE_LEVEL } from "./harness.mjs";
import { sleep } from "./cdp.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/shortcuts_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }

// 모두 지어낸 값 — 실제 경로·회사 자료 아님
const it = (id, name, kind, target, extra = {}) => ({ name, kind, target, args: "", workdir: "", badge: "", id, ...extra });
const SEED = {
  version: 1, columns: "자동", size: "보통", memo_unknown: { keep: [1, 2] },
  categories: [
    { name: "업무", items: [
      it("s00000001", "도면 폴더", "folder", "D:\\자료\\도면"),
      it("s00000002", "계산기 앱", "file", "C:\\프로그램\\계산기.exe", { label: "red", note: "자주 씀" }),
      it("s00000003", "사내 포털", "url", "intranet.example.com"),
      it("s00000004", "빌드 명령", "cmd", "tool.exe --옵션"),
      it("s00000005", "끊긴 폴더", "folder", "Z:\\없는\\폴더"),
      it("s00000006", "확인 파일", "file", "경고 파일.txt"),
    ] },
    { name: "참고", items: [it("s00000007", "매뉴얼", "file", "매뉴얼.pdf"), it("s00000008", "표준 목록", "file", "목록.xlsx")] },
    { name: "비어 있음", items: [] },
  ],
};

// 바로가기 모의만 싣는다(only) — 시험 자료 SEED 는 모의 앞 prelude 로 넣는다
const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, mocks: ["mock_shortcuts.js"], prelude: `window.__scSeed=${JSON.stringify(SEED)};`, profilePrefix: "drawbom-sc-" });
const { send, ev, shot, size, mouse, clickAt, click, clickText, center, centerText, drag, waitFor, visible, texts, calls, consoleErrors } = A;

// ---- 도우미
async function open(query = "") {
  await send("Page.navigate", { url: base + query });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000);
  await waitFor("document.querySelectorAll('.t-shortcuts .sc-tile[data-id]').length > 0", 8000);
  await sleep(350);   // 훑기(링크 상태) 뒤 다시 그리기까지
}
const file = () => ev("JSON.parse(JSON.stringify(window.__sc.file))");
const names = async () => (await file()).categories.map((c) => c.items.map((i) => i.name));
const catNames = async () => (await file()).categories.map((c) => c.name);
const status = () => ev(NOTICE);
const shown = () => ev("[...document.querySelectorAll('.t-shortcuts .sc-cat')].map((c) => [...c.querySelectorAll('.sc-tile[data-id] .sc-name, .sc-tile[data-id]')].length)");
const tileNames = () => ev("[...document.querySelectorAll('.sc-tile[data-id]')].map((t) => t.dataset.id)");
const tileByName = (name) => ev(`(() => { const d = window.__sc.file; for (const c of d.categories) for (const i of c.items) if (i.name === ${JSON.stringify(name)}) return i.id; return null; })()`);
async function tileC(name) { const id = await tileByName(name); const c = await center(`.sc-tile[data-id="${id}"]`); if (!c) throw new Error("타일 없음: " + name); return c; }
async function tclick(name, button = "left") { const c = await tileC(name); await clickAt(c.x, c.y, button); }
async function mid(name) { const c = await tileC(name); await mouse("mouseMoved", c.x, c.y); await send("Input.dispatchMouseEvent", { type: "mousePressed", x: c.x, y: c.y, button: "middle", buttons: 4, clickCount: 1 }); await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: c.x, y: c.y, button: "middle", buttons: 0, clickCount: 1 }); await sleep(200); }
async function key(k, { code = "", vk = 0, ctrl = false, shift = false } = {}) {
  const modifiers = (ctrl ? 2 : 0) | (shift ? 8 : 0);
  await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code, windowsVirtualKeyCode: vk, modifiers });
  await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk, modifiers });
  await sleep(220);
}
const ctrlZ = () => key("z", { code: "KeyZ", vk: 90, ctrl: true });
const ctrlShiftZ = () => key("z", { code: "KeyZ", vk: 90, ctrl: true, shift: true });
const ctrlY = () => key("y", { code: "KeyY", vk: 89, ctrl: true });
const esc = () => key("Escape", { code: "Escape", vk: 27 });
const enter = () => key("Enter", { code: "Enter", vk: 13 });
async function fill(label, text) {   // aria-label 로 찾은 칸에 글자를 넣는다(실제 입력 이벤트)
  await ev(`(() => { const e = [...document.querySelectorAll('input,textarea')].filter((x) => x.getBoundingClientRect().width > 0).find((x) => x.getAttribute('aria-label') === ${JSON.stringify(label)}); e.focus(); e.select(); })()`);
  await send("Input.insertText", { text }); await sleep(150);
}
async function setSel(label, value) {   // 목록 값을 바꾸고 change 를 보낸다
  await A.reveal(`select[aria-label="${label}"]`);
  await ev(`(() => { const e = [...document.querySelectorAll('select')].filter((x) => x.getBoundingClientRect().width > 0).find((x) => x.getAttribute('aria-label') === ${JSON.stringify(label)}); e.value = ${JSON.stringify(value)}; e.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  await sleep(250);
}
const btn = (text, scope = ".t-shortcuts") => clickText(`${scope} button`, text);
const dlgBtn = (text) => clickText(".scrim .df button", text);
const aria = (label, nth = 0) => click(`[aria-label="${label}"]`, nth);
const menu = (text) => clickText(".menu .mi", text);
const hasDialog = () => visible(".scrim .dialog");
const dlgText = () => ev("[...document.querySelectorAll('.scrim')].map((s) => s.textContent).join(' | ')");
const msgText = () => ev("[...document.querySelectorAll('.scrim .sc-msg')].map((m) => m.textContent).join(' | ')");
const ids = (arr) => arr.join(",");
const audit = (name) => A.audit().then((o) => check(`겹침·넘침 없음(머리·탭·상태 줄) — ${name}`, o.length === 0, o.join("; ")));

/** 바로가기 본문의 겹침·넘침 — 도구 줄 단추끼리, 타일끼리, 타일 안 글, 본문 가로 넘침 */
const LAYOUT = `(() => {
  const out = [], vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0; };
  const root = document.querySelector('.t-shortcuts.sc-root'); if (!root) return ['바로가기 루트 없음'];
  const rr = root.getBoundingClientRect();
  const body = root.querySelector('.sc-body'), br = body.getBoundingClientRect();
  if (body.scrollWidth > body.clientWidth + 1) out.push('본문 가로 넘침 ' + body.scrollWidth + '>' + body.clientWidth);
  const overlap = (a, b) => a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5;
  const groups = [...root.querySelectorAll('.sc-menu .sc-grp, .sc-menu .sc-row > button')].filter(vis);
  for (const g of groups) { const r = g.getBoundingClientRect(); if (r.right > rr.right + 0.5 || r.left < rr.left - 0.5) out.push('도구 줄 밖으로 나감: ' + (g.textContent || g.className).trim().slice(0, 16)); }
  for (let i = 0; i < groups.length; i++) for (let j = i + 1; j < groups.length; j++) { if (groups[i].contains(groups[j]) || groups[j].contains(groups[i])) continue; if (overlap(groups[i].getBoundingClientRect(), groups[j].getBoundingClientRect())) out.push('도구 줄 겹침: ' + (groups[i].textContent || '').trim().slice(0, 10) + ' / ' + (groups[j].textContent || '').trim().slice(0, 10)); }
  const inner = [...root.querySelectorAll('.sc-menu .sc-grp > *, .sc-menu .sc-row > .btn, .sc-menu .sc-fld > *')].filter(vis);
  for (let i = 0; i < inner.length; i++) for (let j = i + 1; j < inner.length; j++) { if (inner[i].contains(inner[j]) || inner[j].contains(inner[i])) continue; if (overlap(inner[i].getBoundingClientRect(), inner[j].getBoundingClientRect())) out.push('도구 줄 안 겹침: ' + (inner[i].textContent || inner[i].className).trim().slice(0, 10) + ' / ' + (inner[j].textContent || inner[j].className).trim().slice(0, 10)); }
  const tiles = [...root.querySelectorAll('.sc-tile')].filter(vis);
  for (let i = 0; i < tiles.length; i++) {
    const a = tiles[i].getBoundingClientRect();
    if (a.right > br.right + 1 || a.left < br.left - 1) out.push('타일이 본문 밖: ' + tiles[i].textContent.trim().slice(0, 10));
    for (let j = i + 1; j < tiles.length; j++) if (overlap(a, tiles[j].getBoundingClientRect())) out.push('타일 겹침: ' + tiles[i].textContent.trim().slice(0, 8) + ' / ' + tiles[j].textContent.trim().slice(0, 8));
    for (const k of tiles[i].querySelectorAll('.sc-name, .sc-sub, .sc-path, .sc-ico, .sc-chip')) { const r = k.getBoundingClientRect(); if (r.width && (r.right > a.right + 1 || r.bottom > a.bottom + 1 || r.left < a.left - 1 || r.top < a.top - 1)) out.push('타일 안 글 넘침: ' + k.className + ' ' + k.textContent.trim().slice(0, 10)); }
    const n = tiles[i].querySelector('.sc-name'); if (n && n.scrollWidth > n.clientWidth + 1 && getComputedStyle(n).overflow !== 'hidden') out.push('이름 잘림 없이 넘침');
  }
  const heads = [...root.querySelectorAll('.sc-cat-head')].filter(vis);
  for (const hd of heads) { const r = hd.getBoundingClientRect(); for (const k of hd.children) { const q = k.getBoundingClientRect(); if (q.width && q.right > r.right + 1) out.push('카테고리 머리 넘침: ' + k.textContent.trim().slice(0, 10)); } }
  return out;
})()`;
const layout = (name) => ev(LAYOUT).then((o) => check(`바로가기 본문 겹침·넘침 없음 — ${name}`, o.length === 0, o.join("; ")));

try {
  // ───────── 1. 순수 함수(원본 시험 값)
  await size(1360, 860);
  await open();
  const U = (expr) => ev(`import('/js/tools/shortcuts/model.js').then((m) => (${expr}))`);
  check("clampScale: '1.26'→1.3, 9→1.8, 'x'→1.0, 0.1→0.7 (원본 test_drawbom_v040_stage2)", JSON.stringify(await U(`[m.clampScale('1.26'), m.clampScale(9), m.clampScale('x'), m.clampScale(0.1), m.clampScale(null), m.clampScale(1.25), m.clampScale('')]`)) === JSON.stringify([1.3, 1.8, 1, 0.7, 1, 1.2, 1]), JSON.stringify(await U(`[m.clampScale('1.26'), m.clampScale(9), m.clampScale('x'), m.clampScale(0.1)]`)));
  check("elideHead: abc/10→abc, abcdefgh/5→…efgh, /1→… (원본 test_elide_head)", JSON.stringify(await U(`[m.elideHead('abc', 10, (s) => [...s].length), m.elideHead('abcdefgh', 5, (s) => [...s].length), m.elideHead('abcdefgh', 1, (s) => [...s].length)]`)) === JSON.stringify(["abc", "…efgh", "…"]));
  check("elideTail: 줄바꿈 앞만·넘치면 '…'", JSON.stringify(await U(`[m.elideTail('abcdefgh', 5, (s) => [...s].length), m.elideTail('a\\nb', 99, (s) => [...s].length), m.elideTail('abc', 9, (s) => [...s].length)]`)) === JSON.stringify(["abcd…", "a…", "abc"]));
  check("contrastText: 흰 바탕→검정 글자, #101010→흰 글자, 이상한 값→흰 글자 (원본 test_drawbom_v060)", JSON.stringify(await U(`[m.contrastText('#ffffff').slice(0, 3), m.contrastText('#101010').slice(0, 3), m.contrastText('zz').slice(0, 3)]`)) === JSON.stringify([[20, 20, 20], [255, 255, 255], [255, 255, 255]]));
  const sn = await U(`[m.statusNotice({ buttons: 8, categories: 3 }), m.statusNotice({ buttons: 8, categories: 3, bad: 1 }), m.statusNotice({ buttons: 2, categories: 1, msg: '버튼을 지웠습니다' })]`);
  check("statusNotice: 알릴 것 없는 개수 줄은 null(R0746 가9), 끊어진 대상·방금 한 일이 있으면 글", sn[0] === null && sn[1].text === "바로가기 8개, 카테고리 3개. 대상 없음 1개" && sn[1].level === "warn" && sn[2].text === "바로가기 2개, 카테고리 1개. 버튼을 지웠습니다" && sn[2].level === "", JSON.stringify(sn));
  const tl = await U(`m.tooltipLines({ name: '가', kind: 'file', target: '', args: '-a', note: '메모' }, { state: 'bad', text: '파일 없음' })`);
  check("tooltipLines: 이름·대상 비어 있음·인수·메모·휠 클릭·상태 줄 (원본 test_tooltip_lines)", tl[0] === "가" && tl.includes("대상: (비어 있음)") && tl.includes("인수: -a") && tl.includes("메모: 메모") && tl.includes("휠 클릭: 색상 라벨 선택") && tl.at(-1) === "상태: 파일 없음", JSON.stringify(tl));
  check("smallTooltip: 설명 줄·라벨 설명·휠 클릭·상태 (원본 test_drawbom_v060)", JSON.stringify(await U(`m.smallTooltip({ name: '가', target: 'C:/x', label: 'red' }, { state: 'bad', text: '폴더 없음' }, '색상 라벨: 빨강')`)) === JSON.stringify(["가", "C:/x", "색상 라벨: 빨강", "휠 클릭: 색상 라벨 선택", "상태: 폴더 없음"])
    && (await U(`m.smallTooltip({ name: '도구', target: '예제', note: '자주 쓰는 도구' }, null)`)).includes("설명: 자주 쓰는 도구"));
  check("iconSummary: 기본·배지·파일(번호)·png", JSON.stringify(await U(`[m.iconSummary(null), m.iconSummary({ kind: 'badge', text: 'AB', color: 'red' }, () => '빨강'), m.iconSummary({ kind: 'file', path: 'C:\\\\x\\\\a.dll', index: 3 }), m.iconSummary({ kind: 'file', path: 'D:/b.PNG', index: 0 })]`)) === JSON.stringify(["기본(셸 아이콘)", "글자 배지 'AB' (빨강)", "파일 아이콘: a.dll #3", "파일 아이콘: b.PNG"]));
  check("rangeKeys: 보이는 순서에서 anchor~cur(거꾸로도), 없으면 cur 하나", JSON.stringify(await U(`[m.rangeKeys([[0,0],[0,1],[1,0],[1,1]], [0,1], [1,1]), m.rangeKeys([[0,0],[0,1],[1,0]], [1,0], [0,0]), m.rangeKeys([[0,0]], [5,5], [0,0])]`)) === JSON.stringify([[[0, 1], [1, 0], [1, 1]], [[0, 0], [0, 1], [1, 0]], [[0, 0]]]));
  const DT = (expr) => ev(`import('/js/tools/shortcuts/drag.js').then((m) => (${expr}))`);
  const T4 = `[{ci:0,ii:0,id:'A',rect:{l:0,t:0,r:50,b:40}},{ci:0,ii:1,id:'B',rect:{l:60,t:0,r:110,b:40}},{ci:0,ii:2,id:'C',rect:{l:120,t:0,r:170,b:40}},{ci:0,ii:3,id:'D',rect:{l:180,t:0,r:230,b:40}}]`;
  const nextOf = `(ci, ii, ids) => { const L = ['A','B','C','D']; for (let k = ii + 1; k < L.length; k++) if (!ids.includes(L[k])) return L[k]; return null; }`;
  check("dropTarget: C 의 왼쪽 반 → C 앞, 오른쪽 반 → D 앞, 자기 자신 위 → 없음", JSON.stringify(await DT(`[m.dropTarget({x:125,y:10}, ${T4}, [{ci:0,top:0}], 100, ['A'], () => 4, ${nextOf}), m.dropTarget({x:160,y:10}, ${T4}, [{ci:0,top:0}], 100, ['A'], () => 4, ${nextOf}), m.dropTarget({x:20,y:10}, ${T4}, [{ci:0,top:0}], 100, ['A'], () => 4, ${nextOf})]`)) === JSON.stringify([{ kind: "tile", ci: 0, beforeId: "C" }, { kind: "tile", ci: 0, beforeId: "D" }, null]));
  check("dropTarget: 열 1개면 위쪽 반 → 앞, 아래쪽 반 → 뒤 / 빈 곳은 카테고리 끝", JSON.stringify(await DT(`[m.dropTarget({x:125,y:5}, ${T4}, [{ci:0,top:0}], 100, ['A'], () => 1, ${nextOf}).beforeId, m.dropTarget({x:125,y:35}, ${T4}, [{ci:0,top:0}], 100, ['A'], () => 1, ${nextOf}).beforeId, m.dropTarget({x:300,y:80}, ${T4}, [{ci:0,top:0},{ci:1,top:200}], 400, ['A'], () => 4, ${nextOf}), m.catAt(250, [{ci:0,top:0},{ci:1,top:200}], 400), m.catAt(500, [{ci:0,top:0}], 400)]`)) === JSON.stringify(["C", "D", { kind: "cat", ci: 0 }, { kind: "cat", ci: 1 }, null]));

  // ───────── 2. 처음 화면
  await open();
  check("처음: 카테고리 셋·버튼 여덟", (await ev("document.querySelectorAll('.t-shortcuts .sc-cat').length")) === 3 && (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 8);
  check("처음: 카테고리 머리글에 이름·개수", JSON.stringify(await texts(".sc-cat-head")).includes("업무") && JSON.stringify(await texts(".sc-cat-head")).includes("(6)"));
  check("처음: 빈 카테고리에 안내 글", (await texts(".sc-empty"))[0]?.includes("비어 있습니다"));
  check("처음: 상태 줄 '바로가기 8개, 카테고리 3개. 대상 없음 1개'", (await status()).startsWith("바로가기 8개, 카테고리 3개. 대상 없음 1개"), await status());
  check("처음: 개수 글 '버튼 8개'", (await texts(".sc-count"))[0] === "버튼 8개");
  check("처음: 끊어진 버튼만 흐리게", (await ev("[...document.querySelectorAll('.sc-tile.dim')].map((t) => t.dataset.id).join()")) === "s00000005");
  check("처음: 라벨 붉은 띠·칩 '빨강'이 계산기 앱에만", (await ev("[...document.querySelectorAll('.sc-lbar')].length")) === 1 && (await ev("document.querySelector('.sc-chip')?.textContent")) === "빨강");
  check("처음: 셸 아이콘(훑기에서 받은 그림)·종류 그림이 섞여 보임", (await ev("document.querySelectorAll('.sc-ico svg').length")) >= 6);
  const ctl = await ev(`['이름·경로 검색','크기','열','보기','라벨 거르기','버튼 글자 줄이기','버튼 글자 키우기'].map((a) => !!document.querySelector('.t-shortcuts [aria-label="' + a + '"]'))`);
  check("도구 줄: 검색·크기·열·보기·라벨·글자 −/+ 가 모두 있음", ctl.every(Boolean), JSON.stringify(ctl));
  const sizes = await ev("[...document.querySelectorAll('.sc-tile[data-id]')].slice(0, 2).map((t) => [Math.round(t.getBoundingClientRect().width), Math.round(t.getBoundingClientRect().height)])");
  check("보통 크기 버튼 칸 164×92(원본 tile_size 보통 14px)", JSON.stringify(sizes[0]) === "[164,92]", JSON.stringify(sizes));
  await audit("바로가기 처음 1360×860");
  await layout("처음 1360×860");
  await shot("sc-01-first");

  // ───────── 3. 말풍선
  let c = await tileC("끊긴 폴더");
  await mouse("mouseMoved", c.x - 10, c.y - 10); await mouse("mouseMoved", c.x, c.y); await sleep(450);
  const tip = await ev("[...document.querySelectorAll('.sc-tip div')].map((d) => d.textContent)");
  check("말풍선(큰 버튼): 이름·종류·대상·휠 안내·상태 줄 순서", tip[0] === "끊긴 폴더" && tip[1] === "종류: 폴더 열기" && tip[2] === "대상: Z:\\없는\\폴더" && tip.at(-1).startsWith("상태: "), JSON.stringify(tip));
  await mouse("mouseMoved", 5, 5); await sleep(250);
  check("말풍선: 나가면 사라짐", (await ev("document.querySelectorAll('.sc-tip').length")) === 0);

  // ───────── 4. 실행
  await tclick("도면 폴더");
  check("실행: 누르면 파일·폴더·웹·명령 그대로 실행 명령으로 간다", (await ev("window.__sc.launched.length")) === 1 && (await ev("window.__sc.launched[0].target")) === "D:\\자료\\도면");
  check("실행: 상태 줄 '이름 · 열었습니다'", (await status()).includes("도면 폴더  ·  열었습니다"), await status());
  await tclick("사내 포털"); await tclick("빌드 명령"); await tclick("계산기 앱");
  check("실행: 종류별 네 번(폴더·웹·명령·파일) 모두 호출", (await ev("window.__sc.launched.map((x) => x.kind).join()")) === "folder,url,cmd,file");
  // 실패 대화상자는 뒤에서 항목을 만든 뒤 시험(5절)

  // ───────── 5. 편집 모드 — 추가·수정·삭제·복제·순서
  await btn("편집");
  check("편집: 켜면 편집 줄과 '+ 버튼 추가' 칸·카테고리 도구가 나옴", (await visible(".sc-editbar")) && (await ev("document.querySelectorAll('.sc-add').length")) === 3 && (await ev("document.querySelectorAll('.sc-cat-tools').length")) === 3);
  check("편집: 단추 글자가 '편집 끝내기'", (await texts(".t-shortcuts .sc-editbar .btn.on"))[0] === "편집 끝내기");
  await btn("+ 버튼 추가");
  check("추가 창: 열림·기본 종류 '폴더 열기'·안내 줄 예시", (await hasDialog()) && (await ev("[...document.querySelectorAll('.scrim select')].find((s) => s.getAttribute('aria-label') === '종류').value")) === "folder" && (await msgText()).includes("예)  D:\\자료\\도면"));
  await dlgBtn("저장");
  check("추가 창: 대상이 비면 '대상을 입력하세요.' 로 막고 창이 남음", (await hasDialog()) && (await msgText()).includes("대상을 입력하세요."));
  await fill("이름", "실패 앱"); await fill("대상", "C:\\없는\\실패 앱.exe");
  await ev(`(() => { const s = [...document.querySelectorAll('.scrim select')].find((x) => x.getAttribute('aria-label') === '종류'); s.value = 'file'; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  check("추가 창: 종류를 바꾸면 안내 줄이 바뀜", (await msgText()).includes("app.exe"));
  await dlgBtn("저장");
  check("추가 창: 없는 경로면 첫 [저장] 은 경고만(창 유지·아직 저장 안 됨)", (await hasDialog()) && (await msgText()).includes("지금은 이 경로를 찾을 수 없습니다") && (await names())[0].length === 6);
  await dlgBtn("저장");
  check("추가 창: 같은 경로로 [저장] 한 번 더 → 저장·창 닫힘", !(await hasDialog()) && (await names())[0].at(-1) === "실패 앱");
  check("추가: 새 버튼은 id 를 받고 s+8자리 16진수(원본 형식)", /^s[0-9a-f]{8}$/.test((await file()).categories[0].items.at(-1).id));
  check("추가: 상태 줄 '…을(를) 추가했습니다'", (await status()).includes("'실패 앱' 을(를) 추가했습니다"), await status());
  const added = (await file()).categories[0].items.at(-1);
  check("추가: 저장 모양 키 순서 name,kind,target,args,workdir,badge,id", JSON.stringify(Object.keys(added)) === JSON.stringify(["name", "kind", "target", "args", "workdir", "badge", "id"]), JSON.stringify(Object.keys(added)));
  check("저장: 모르는 키(memo_unknown)를 그대로 지님", JSON.stringify((await file()).memo_unknown) === JSON.stringify({ keep: [1, 2] }));
  // 실패 실행 안내
  await btn("편집 끝내기");
  await tclick("실패 앱");
  check("실행 실패: 안내 창에 이름·사유", (await hasDialog()) && (await dlgText()).includes("실패 앱") && (await dlgText()).includes("열지 못했습니다"));
  check("실행 실패: 상태 줄 '실행 실패'", (await status()).includes("실패 앱  ·  실행 실패"), await status());
  await dlgBtn("확인");
  await btn("편집");

  // 수정
  await tclick("매뉴얼", "right");
  check("우클릭 메뉴: 열기·폴더 위치 열기·편집…·아이콘 바꾸기…·색상 라벨·복제·앞으로·뒤로·맨 앞으로·맨 뒤로·다른 카테고리로·삭제", await ev(`['열기','폴더 위치 열기','편집…','아이콘 바꾸기…','색상 라벨','복제','앞으로','뒤로','맨 앞으로','맨 뒤로','다른 카테고리로','삭제'].every((t) => [...document.querySelectorAll('.menu .mi')].some((m) => m.textContent.includes(t)))`));
  check("우클릭 메뉴: 첫 항목이라 '앞으로'·'맨 앞으로' 는 눌 수 없음", await ev(`[...document.querySelectorAll('.menu .mi')].filter((m) => ['앞으로', '맨 앞으로'].includes(m.textContent.replace('✓', '').trim())).every((m) => m.disabled)`));
  await menu("편집…");
  check("편집 창: 제목 '버튼 편집'·이름 채워짐", (await dlgText()).includes("버튼 편집") && (await ev("[...document.querySelectorAll('.scrim input')].find((x) => x.getAttribute('aria-label') === '이름').value")) === "매뉴얼");
  await fill("이름", "사용 설명서"); await fill("메모", "두 줄째\n세 줄째");
  await dlgBtn("저장");
  check("편집: 경로가 있으면 [저장] 한 번으로 닫힘", !(await hasDialog()));
  const edited = (await file()).categories[1].items[0];
  check("편집: 저장 — 이름·메모·id 유지, 키 순서 name,kind,target,args,workdir,badge,note,id", edited.name === "사용 설명서" && edited.note === "두 줄째\n세 줄째" && edited.id === "s00000007" && JSON.stringify(Object.keys(edited)) === JSON.stringify(["name", "kind", "target", "args", "workdir", "badge", "note", "id"]), JSON.stringify(edited));
  // 다른 카테고리로 옮기며 고치기
  await tclick("표준 목록", "right"); await menu("편집…");
  await ev(`(() => { const s = [...document.querySelectorAll('.scrim select')].find((x) => x.getAttribute('aria-label') === '카테고리'); s.value = '2'; s.dispatchEvent(new Event('change', { bubbles: true })); })()`);
  await dlgBtn("저장");
  check("편집: 카테고리 칸을 바꿔 저장하면 그 카테고리 끝으로 이동", JSON.stringify(await names()) === JSON.stringify([["도면 폴더", "계산기 앱", "사내 포털", "빌드 명령", "끊긴 폴더", "확인 파일", "실패 앱"], ["사용 설명서"], ["표준 목록"]]), JSON.stringify(await names()));
  // 시험 실행·취소
  await tclick("사내 포털", "right"); await menu("편집…");
  await dlgBtn("시험 실행");
  check("편집 창: [시험 실행] 은 저장 없이 결과를 안내 줄에 보임(창 유지)", (await hasDialog()) && (await msgText()).includes("열었습니다") && (await ev("window.__sc.launched.at(-1).target")) === "intranet.example.com");
  await esc();
  check("편집 창: Esc 로 취소 — 창이 닫히고 파일은 그대로", !(await hasDialog()));
  // 복제
  await tclick("사내 포털", "right"); await menu("복제");
  check("복제: 바로 뒤에 '사본' 이름으로 생김(새 id)", (await names())[0][3] === "사내 포털 사본" && (await file()).categories[0].items[3].id !== "s00000003");
  // 순서
  await tclick("사내 포털 사본", "right"); await menu("맨 앞으로");
  check("순서: 우클릭 [맨 앞으로]", (await names())[0][0] === "사내 포털 사본");
  await tclick("사내 포털 사본", "right"); await menu("뒤로");
  check("순서: 우클릭 [뒤로]", (await names())[0].slice(0, 2).join() === "도면 폴더,사내 포털 사본");
  await tclick("사내 포털 사본", "right"); await menu("다른 카테고리로");
  check("다른 카테고리로: 하위 목록에 '뒤로'·다른 카테고리만", JSON.stringify(await ev("[...document.querySelectorAll('.menu .mi')].map((m) => m.textContent.trim())")) === JSON.stringify(["◂ 뒤로", "참고", "비어 있음"]), JSON.stringify(await ev("[...document.querySelectorAll('.menu .mi')].map((m) => m.textContent.trim())")));
  await menu("비어 있음");
  check("다른 카테고리로: 옮김, 상태 줄 안내", (await names())[2].at(-1) === "사내 포털 사본" && (await status()).includes("'사내 포털 사본' 을(를) '비어 있음' 로 옮겼습니다"), await status());
  // 삭제
  await tclick("사내 포털 사본", "right"); await menu("삭제");
  check("삭제: 확인 창이 먼저 뜨고 취소하면 그대로", (await hasDialog()) && (await dlgText()).includes("지울까요") && ((await dlgBtn("취소")), (await names())[2].length === 2));
  await tclick("사내 포털 사본", "right"); await menu("삭제"); await dlgBtn("확인");
  check("삭제: 확인하면 파일에서도 지워짐", !(await names())[2].includes("사내 포털 사본"));
  await audit("편집 모드 흐름 뒤");
  await layout("편집 모드 1360×860");
  await shot("sc-02-edit-mode");

  // ───────── 6. 카테고리 — 추가·이름·순서·삭제
  await btn("+ 카테고리");
  await btn("확인", ".scrim");
  check("카테고리 추가: 빈 이름은 '이름을 적으세요' 로 막음", (await hasDialog()) && (await msgText()).includes("이름을 적으세요"));
  await fill("새 카테고리 이름", "새 분류"); await enter();
  check("카테고리 추가: Enter 로 확인 — 맨 끝에 생김·안내", (await catNames()).at(-1) === "새 분류" && (await status()).includes("카테고리 '새 분류' 을(를) 만들었습니다"));
  const nth = async (text, k) => { const c = await ev(`(() => { const bs = [...document.querySelectorAll('.sc-cat-tools')][${k}].querySelectorAll('button'); const b = [...bs].find((x) => x.textContent.trim() === ${JSON.stringify(text)}); const r = b.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, d: b.disabled }; })()`); return c; };
  let p = await nth("이름", 3); await clickAt(p.x, p.y);
  await fill("카테고리 이름", "분류 둘"); await enter();
  check("카테고리 이름 바꾸기", (await catNames())[3] === "분류 둘");
  p = await nth("위로", 3); await clickAt(p.x, p.y);
  check("카테고리 위로", JSON.stringify(await catNames()) === JSON.stringify(["업무", "참고", "분류 둘", "비어 있음"]), JSON.stringify(await catNames()));
  p = await nth("아래로", 2); await clickAt(p.x, p.y);
  check("카테고리 아래로", (await catNames())[3] === "분류 둘");
  p = await nth("위로", 0);
  check("맨 위 카테고리의 [위로] 는 눌 수 없음", p.d === true);
  p = await nth("삭제", 3); await clickAt(p.x, p.y);
  check("빈 카테고리 삭제는 확인 없이 바로", !(await hasDialog()) && (await catNames()).length === 3);
  p = await nth("삭제", 0); await clickAt(p.x, p.y);
  check("버튼이 든 카테고리 삭제는 개수와 함께 확인", (await hasDialog()) && (await dlgText()).includes("안의 버튼 7개도 함께 지워집니다"), await dlgText());
  await dlgBtn("취소");
  check("카테고리 삭제 취소 — 그대로", (await catNames()).length === 3);

  // ───────── 7. 되돌리기·다시 하기(원본 ShortcutsUndoTest) — 새 판으로
  await open();
  await btn("편집");
  const undoBase = JSON.stringify(await names());
  await btn("+ 카테고리"); await fill("새 카테고리 이름", "나"); await enter();
  let q = await ev(`(() => { const t = [...document.querySelectorAll('.sc-cat-tools')].at(-1); const b = [...t.querySelectorAll('button')].find((x) => x.textContent.trim() === '이름'); const r = b.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
  await clickAt(q.x, q.y); await fill("카테고리 이름", "다"); await enter();
  await mid("도면 폴더");
  await menu("빨강");
  await tclick("도면 폴더", "right"); await menu("뒤로");
  await tclick("계산기 앱", "right"); await menu("삭제"); await dlgBtn("확인");
  check("준비: 추가·이름·라벨·순서·삭제 다섯 번 편집", (await catNames()).at(-1) === "다" && !(await names())[0].includes("계산기 앱"), JSON.stringify(await names()));
  await ctrlZ();
  check("Ctrl+Z 1: 삭제 되돌림 — 계산기 앱이 돌아옴·안내 '되돌림: …'", (await names())[0].includes("계산기 앱") && (await status()).startsWith("되돌림: '계산기 앱' 을(를) 지웠습니다 (Ctrl+Y 다시 하기)"), await status());
  await ctrlZ();
  check("Ctrl+Z 2: 순서 되돌림", (await names())[0][0] === "도면 폴더");
  await ctrlZ();
  check("Ctrl+Z 3: 색상 라벨 되돌림 — 라벨 키가 없어짐", !("label" in (await file()).categories[0].items[0]));
  await ctrlZ();
  check("Ctrl+Z 4: 이름 되돌림 — 카테고리 이름 '나'", (await catNames()).at(-1) === "나");
  await ctrlZ();
  check("Ctrl+Z 5: 카테고리 추가 되돌림 — 처음 모양·파일도", JSON.stringify(await names()) === undoBase && (await catNames()).length === 3, JSON.stringify(await names()));
  await ctrlZ();
  check("더 되돌릴 게 없으면 '되돌릴 것이 없습니다'", (await status()) === "되돌릴 것이 없습니다", await status());
  await ctrlShiftZ();
  check("Ctrl+Shift+Z: 다시 하기 — 카테고리가 다시 생김·안내 '다시 함:'", (await catNames()).length === 4 && (await status()).startsWith("다시 함: "), await status());
  await ctrlY();
  check("Ctrl+Y: 다시 하기(이름 '다')", (await catNames()).at(-1) === "다");
  await ctrlZ();
  await tclick("도면 폴더", "right"); await menu("복제");
  await ctrlY();
  check("새 편집을 하면 다시 하기 기록이 지워짐", (await status()) === "다시 할 것이 없습니다", await status());
  // 글자 칸에서는 안 먹는다
  await ev("document.querySelector('.sc-search').focus()");
  const before = JSON.stringify(await names());
  await ctrlZ();
  check("검색 칸에 포커스가 있으면 Ctrl+Z 는 글자 칸이 처리(편집 되돌리기 안 함)", JSON.stringify(await names()) === before);
  await ev("document.activeElement.blur()");

  // ───────── 8. 끌어 옮기기
  await open();
  await btn("편집");
  const order = async () => (await names())[0].join();
  let a = await tileC("도면 폴더"), b = await tileC("사내 포털");
  await drag(a.x, a.y, b.x + b.w / 4, b.y);   // 사내 포털 오른쪽 반 → 그 뒤에 놓임(원본: 오른쪽이면 뒤)
  check("끌기: 타일을 다른 타일 오른쪽 반에 놓으면 그 뒤로", (await order()) === "계산기 앱,사내 포털,도면 폴더,빌드 명령,끊긴 폴더,확인 파일", await order());
  await ctrlZ();
  check("끌기: Ctrl+Z 로 되돌림", (await order()) === "도면 폴더,계산기 앱,사내 포털,빌드 명령,끊긴 폴더,확인 파일", await order());
  a = await tileC("확인 파일"); b = await tileC("도면 폴더");
  await drag(a.x, a.y, b.x - b.w / 4, b.y);
  check("끌기: 타일 왼쪽 반에 놓으면 그 앞으로", (await order()) === "확인 파일,도면 폴더,계산기 앱,사내 포털,빌드 명령,끊긴 폴더", await order());
  await ctrlZ();
  a = await tileC("도면 폴더"); b = await tileC("사내 포털");
  await mouse("mouseMoved", a.x, a.y); await mouse("mousePressed", a.x, a.y);
  for (let i = 1; i <= 8; i++) { await mouse("mouseMoved", a.x + ((b.x - a.x) * i) / 8, a.y); await sleep(15); }
  check("끌기: 끄는 중 그림자·놓을 자리 표시가 보임", (await ev("document.querySelectorAll('.sc-ghost').length")) === 1 && (await ev("document.querySelectorAll('.sc-dropmark').length")) === 1);
  await esc();
  await mouse("mouseReleased", b.x, a.y); await sleep(250);
  check("끌기: Esc 로 취소하면 그림자가 사라지고 순서는 그대로", (await ev("document.querySelectorAll('.sc-ghost, .sc-dropmark').length")) === 0 && (await order()) === "도면 폴더,계산기 앱,사내 포털,빌드 명령,끊긴 폴더,확인 파일", await order());
  check("끌기: 끌고 난 뒤 클릭은 눌림으로 안 침(실행 기록 늘지 않음)", (await ev("window.__sc.launched.length")) === 0);
  // 다른 카테고리 빈 곳
  a = await tileC("계산기 앱");
  const empty = await center('.sc-cat[data-ci="2"] .sc-add');   // 편집 모드의 빈 카테고리 = '+ 버튼 추가' 칸 위(타일이 아니라 카테고리 영역으로 판정)
  await drag(a.x, a.y, empty.x, empty.y);
  check("끌기: 비어 있는 카테고리 영역에 놓으면 그 카테고리 끝으로", (await names())[2].join() === "계산기 앱" && !(await names())[0].includes("계산기 앱"), JSON.stringify(await names()));
  // 여럿 끌기
  const c1 = await tileC("도면 폴더");
  await clickAt(c1.x, c1.y);
  for (const nm of ["사내 포털"]) { const t = await tileC(nm); await mouse("mouseMoved", t.x, t.y); await send("Input.dispatchMouseEvent", { type: "mousePressed", x: t.x, y: t.y, button: "left", buttons: 1, clickCount: 1, modifiers: 2 }); await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: t.x, y: t.y, button: "left", buttons: 0, clickCount: 1, modifiers: 2 }); await sleep(250); }
  check("Ctrl 클릭: 선택이 늘어남 — '고름 2개'", (await texts(".sc-editbar span.faint"))[0] === "고름 2개" && (await ev("document.querySelectorAll('.sc-tile.sel').length")) === 2, JSON.stringify(await texts(".sc-editbar span.faint")));
  const sel1 = await tileC("도면 폴더"), tgt = await center('.sc-cat[data-ci="1"] .sc-tile');
  await drag(sel1.x, sel1.y, tgt.x - tgt.w / 4, tgt.y);
  check("끌기: 고른 둘을 함께 옮김 — 대상 앞에 순서대로", (await names())[1].slice(0, 2).join() === "도면 폴더,사내 포털" && !(await names())[0].includes("도면 폴더") && !(await names())[0].includes("사내 포털"), JSON.stringify(await names()));
  check("끌기: 안내 '버튼 2개를 옮겼습니다'", (await status()).includes("버튼 2개를 옮겼습니다"), await status());
  await shot("sc-03-drag-result");
  // 카테고리 머리글 끌기
  const h0 = await center('.sc-cat[data-ci="0"] .sc-cat-name'), h1 = await center('.sc-cat[data-ci="1"]');
  await drag(h0.x, h0.y, h1.x, h1.y);
  check("끌기: 카테고리 제목을 끌어 순서 바꿈", (await catNames())[0] === "참고" && (await catNames())[1] === "업무", JSON.stringify(await catNames()));

  // ───────── 9. 색상 라벨·고르기
  await open();
  await mid("도면 폴더");
  check("휠 클릭: 색상 라벨 메뉴(없음·여덟 색·태그 관리)", (await ev("[...document.querySelectorAll('.menu .mi')].map((m) => m.textContent.trim()).join('|')")).includes("없음") && (await ev("document.querySelectorAll('.menu .mi').length")) === 10, await ev("[...document.querySelectorAll('.menu .mi')].map((m) => m.textContent.trim()).join('|')"));
  await menu("파랑");
  check("라벨 지정: 파랑 — 파일에 label 저장·안내", (await file()).categories[0].items[0].label === "blue" && (await status()).includes("색상 라벨 파랑 — 1개"), await status());
  check("라벨 지정: 타일에 칩 '파랑'", (await ev("[...document.querySelectorAll('.sc-chip')].map((c) => c.textContent).join()")).includes("파랑"));
  await mid("도면 폴더"); await menu("없음");
  check("라벨 지정: 없음 — label 키 삭제", !("label" in (await file()).categories[0].items[0]));
  await setSel("라벨 거르기", "red");
  check("라벨 거르기: 빨강만 — 버튼 하나·'검색 1건 / 버튼 8개'", (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 1 && (await texts(".sc-count"))[0] === "검색 1건 / 버튼 8개", JSON.stringify(await texts(".sc-count")));
  check("라벨 거르기: 값이 화면 설정에 저장됨", (await ev("window.__mock.settings.shortcuts.label_filter")) === "red");
  await setSel("라벨 거르기", "");
  // 편집 모드 일괄 라벨
  await btn("편집");
  await tclick("도면 폴더"); await tclick("사내 포털", "left");
  const t2 = await tileC("빌드 명령");
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: t2.x, y: t2.y });
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: t2.x, y: t2.y, button: "left", buttons: 1, clickCount: 1, modifiers: 8 });
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: t2.x, y: t2.y, button: "left", buttons: 0, clickCount: 1, modifiers: 8 }); await sleep(250);
  check("Shift 클릭: 앵커(사내 포털)부터 범위 선택 — '고름 2개'", (await ev("document.querySelectorAll('.sc-tile.sel').length")) === 2);
  await setSel("라벨 지정", "green");
  check("편집 줄 [라벨 지정…]: 고른 둘에 초록 — 안내 '2개'", (await file()).categories[0].items.filter((x) => x.label === "green").length === 2 && (await status()).includes("색상 라벨 초록 — 2개"), await status());
  await btn("선택 해제");
  check("[선택 해제]: 고름 0", (await ev("document.querySelectorAll('.sc-tile.sel').length")) === 0);
  await btn("편집 끝내기");

  // ───────── 10. 검색·보기·크기·열·글자
  await open();
  await click(".sc-search");
  await send("Input.insertText", { text: "포털" }); await sleep(350);
  check("검색: 이름 '포털' — 한 건·'검색 1건 / 버튼 8개'·다른 카테고리 숨김", (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 1 && (await ev("document.querySelectorAll('.sc-cat').length")) === 1 && (await texts(".sc-count"))[0] === "검색 1건 / 버튼 8개");
  await send("Input.insertText", { text: "없는검색어" }); await sleep(350);
  check("검색: 맞는 게 없으면 안내 글", (await texts(".sc-empty"))[0]?.includes("에 맞는 버튼이 없습니다"), JSON.stringify(await texts(".sc-empty")));
  await ev("document.querySelector('.sc-search').select()"); await send("Input.insertText", { text: ".xlsx" }); await sleep(350);
  check("검색: 경로(대상)로도 찾음 — '.xlsx'", (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 1);
  await ev("document.querySelector('.sc-search').select()"); await key("Delete", { code: "Delete", vk: 46 }); await sleep(350);
  check("검색: 검색칸을 비우면 전부 다시 보임([지우기] 단추는 없음, 사용자 2026-12-30)", (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 8 && (await ev("document.querySelector('.sc-search').value")) === "" && !(await texts(".sc-bar .btn")).includes("지우기"));
  await setSel("보기", "list");
  const lw = await ev("(() => { const r = document.querySelector('.sc-tile[data-id]').getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)]; })()");
  check("보기 목록: 칸 170×24(원본 view_tile list 보통)", JSON.stringify(lw) === "[170,24]", JSON.stringify(lw));
  await layout("목록 보기");
  await shot("sc-04-view-list");
  await setSel("보기", "icons");
  const iw = await ev("(() => { const r = document.querySelector('.sc-tile[data-id]').getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)]; })()");
  check("보기 아이콘만: 칸 40×40", JSON.stringify(iw) === "[40,40]", JSON.stringify(iw));
  c = await tileC("계산기 앱");
  await mouse("mouseMoved", c.x - 30, c.y); await mouse("mouseMoved", c.x, c.y); await sleep(300);
  check("아이콘만: 올리면 이름이 펼쳐짐(말풍선은 안 뜸)", (await ev("document.querySelector('.sc-expand')?.textContent")) === "계산기 앱" && (await ev("document.querySelectorAll('.sc-tip').length")) === 0);
  await mouse("mouseMoved", 5, 5); await sleep(200);
  await shot("sc-05-view-icons");
  await setSel("보기", "icon_names");
  const nw = await ev("(() => { const r = document.querySelector('.sc-tile[data-id]').getBoundingClientRect(); return [Math.round(r.width), Math.round(r.height)]; })()");
  check("보기 아이콘+이름: 칸 64×66", JSON.stringify(nw) === "[64,66]", JSON.stringify(nw));
  await layout("아이콘+이름 보기");
  check("보기: 고른 값이 화면 설정(view)에 저장", (await ev("window.__mock.settings.shortcuts.view")) === "icon_names");
  // 카테고리별 보기
  await setSel("보기", "buttons");
  await click('.sc-cat[data-ci="1"] .sc-cat-name', 0, "right");
  check("카테고리 우클릭: '이 카테고리 보기' 메뉴(탭 보기 따름·네 보기)", (await ev("document.querySelectorAll('.menu .mi').length")) === 5);
  await menu("목록");
  check("카테고리별 보기: 그 카테고리만 목록 — 머리글 '· 목록 보기'", (await texts(".sc-cat-head"))[1].includes("· 목록 보기") && (await ev("document.querySelector('.sc-cat[data-ci=\"1\"] .sc-tile').getBoundingClientRect().height")) === 24 && (await ev("document.querySelector('.sc-cat[data-ci=\"0\"] .sc-tile').getBoundingClientRect().height")) === 92);
  check("카테고리별 보기: 화면 설정(cat_views)에 이름으로 저장", JSON.stringify(await ev("window.__mock.settings.shortcuts.cat_views")) === JSON.stringify({ "참고": "list" }));
  await click('.sc-cat[data-ci="1"] .sc-cat-name', 0, "right"); await clickText(".menu .mi", "탭 보기 따름");
  check("카테고리별 보기: '탭 보기 따름' 으로 되돌림", JSON.stringify(await ev("window.__mock.settings.shortcuts.cat_views")) === "{}");
  // 크기·열
  await setSel("크기", "크게");
  const bw = await ev("Math.round(document.querySelector('.sc-tile[data-id]').getBoundingClientRect().width)");
  check("크기 크게: 칸 폭 206(원본 SIZES 크게)", bw === 206 && (await file()).size === "크게", String(bw));
  await setSel("열", "2");
  check("열 2: 한 줄에 둘씩(첫 카테고리 6개가 3줄)", (await ev("(() => { const ts = [...document.querySelectorAll('.sc-cat[data-ci=\"0\"] .sc-tile')]; return new Set(ts.map((t) => Math.round(t.getBoundingClientRect().top))).size; })()")) === 3 && (await file()).columns === "2");
  await layout("크게·열 2"); await audit("크게·열 2");
  await setSel("크기", "작게"); await setSel("열", "자동");
  const sw = await ev("Math.round(document.querySelector('.sc-tile[data-id]').getBoundingClientRect().width)");
  check("크기 작게: 칸 폭 132", sw === 132, String(sw));
  await setSel("크기", "보통");
  // 글자 배율
  await aria("버튼 글자 키우기"); await aria("버튼 글자 키우기");
  check("글자 +: 120% — 칸 폭도 커지고 화면 설정에 font_scale 1.2 저장", (await texts(".sc-scale-t"))[0] === "120%" && (await ev("window.__mock.settings.shortcuts.font_scale")) === 1.2 && (await ev("Math.round(document.querySelector('.sc-tile[data-id]').getBoundingClientRect().width)")) === Math.trunc(164 * 1.2), String(await ev("Math.round(document.querySelector('.sc-tile[data-id]').getBoundingClientRect().width)")));
  await layout("글자 120%");
  for (let k = 0; k < 8; k++) await aria("버튼 글자 줄이기");
  check("글자 −: 최소 70%에서 멈춤", (await texts(".sc-scale-t"))[0] === "70%");
  for (let k = 0; k < 12; k++) await aria("버튼 글자 키우기");
  check("글자 +: 최대 180%에서 멈춤", (await texts(".sc-scale-t"))[0] === "180%");
  await layout("글자 180%");
  for (let k = 0; k < 8; k++) await aria("버튼 글자 줄이기");   // 180% → 100%
  check("글자: 100% 로 복귀", (await texts(".sc-scale-t"))[0] === "100%", (await texts(".sc-scale-t"))[0]);

  // ───────── 11. 아이콘 바꾸기
  await open();
  await tclick("도면 폴더", "right"); await menu("아이콘 바꾸기…");
  check("아이콘 창: 라디오 셋·기본 선택", (await ev("document.querySelectorAll('.scrim input[type=radio]').length")) === 3 && (await ev("document.querySelector('.scrim input[type=radio]:checked').value")) === "default");
  await ev("document.querySelectorAll('.scrim input[type=radio]')[1].click()");
  await fill("아이콘 파일 경로", "C:\\Windows\\System32\\shell32.dll"); await enter();
  await waitFor("document.querySelectorAll('.sc-cell').length >= 240", 4000);
  check("아이콘 창: 파일 고르면 번호 격자(300 중 앞 240)·안내", (await ev("document.querySelectorAll('.sc-cell').length")) === 240 && (await msgText()).includes("아이콘 300개") && (await msgText()).includes("앞 240개만"), await msgText());
  await ev("document.querySelectorAll('.sc-cell')[5].scrollIntoView()");
  const cell = await center(".sc-cell", 5); await clickAt(cell.x, cell.y);
  check("아이콘 창: 번호 누르면 선택·안내", (await msgText()).includes("번호 5 을(를) 골랐습니다") && (await ev("document.querySelectorAll('.sc-cell.on').length")) === 1);
  await shot("sc-06-icon-picker");
  await dlgBtn("적용");
  const ic = (await file()).categories[0].items[0].icon;
  check("아이콘 적용: 파일 아이콘 {kind,path,index,copy} 가 저장되고 사본 이름은 id.png", ic?.kind === "file" && ic.index === 5 && ic.path === "C:\\Windows\\System32\\shell32.dll" && ic.copy === "s00000001.png", JSON.stringify(ic));
  check("아이콘 적용: 타일에 사본 그림이 보임", (await ev("document.querySelector('.sc-tile[data-id=\"s00000001\"] .sc-ico img')?.src.startsWith('data:image/png')")) === true);
  await tclick("도면 폴더", "right"); await menu("아이콘 바꾸기…");
  check("아이콘 창: 다시 열면 '다른 파일' 이 골라져 있고 경로가 채워짐", (await ev("document.querySelector('.scrim input[type=radio]:checked').value")) === "file" && (await ev("[...document.querySelectorAll('.scrim input')].find((x) => x.getAttribute('aria-label') === '아이콘 파일 경로').value")) === "C:\\Windows\\System32\\shell32.dll");
  await ev("document.querySelectorAll('.scrim input[type=radio]')[2].click()");
  await fill("배지 글자", "도");
  await dlgBtn("적용");
  const ic2 = (await file()).categories[0].items[0].icon;
  check("아이콘 적용: 글자 배지 {kind,text,color}", ic2?.kind === "badge" && ic2.text === "도" && ic2.color === "blue", JSON.stringify(ic2));
  check("아이콘 적용: 배지가 타일에 그려짐(글자 '도')", (await ev("document.querySelector('.sc-tile[data-id=\"s00000001\"] .sc-ico.badge')?.textContent")) === "도");
  await tclick("도면 폴더", "right"); await menu("아이콘 바꾸기…");
  await dlgBtn("기본으로 되돌리기");
  check("아이콘: [기본으로 되돌리기] — icon 키 삭제·안내", !("icon" in (await file()).categories[0].items[0]) && (await status()).includes("기본으로 되돌렸습니다"), await status());
  await tclick("매뉴얼", "right"); await menu("아이콘 바꾸기…");
  await ev("document.querySelectorAll('.scrim input[type=radio]')[1].click()");
  await fill("아이콘 파일 경로", "C:\\그림\\bad.png"); await enter(); await sleep(200);
  check("아이콘 창: 읽을 수 없는 PNG 는 오류 안내", (await msgText()).includes("읽을 수 없습니다"), await msgText());
  await fill("아이콘 파일 경로", "C:\\그림\\로고.png"); await enter(); await sleep(200);
  check("아이콘 창: PNG 는 크기 안내(격자 없음)", (await msgText()).includes("PNG 48×48") && (await ev("document.querySelectorAll('.sc-cell').length")) === 0, await msgText());
  await esc();
  check("아이콘 창: Esc 는 취소 — 바뀐 것 없음", !(await hasDialog()) && !("icon" in (await file()).categories[1].items[0]));
  // 편집 창 → 아이콘 → 저장 때만 반영
  await tclick("매뉴얼", "right"); await menu("편집…");
  await clickText(".scrim button", "바꾸기…");
  check("편집 창에서 아이콘 창을 열면 편집 창은 숨김", (await ev("[...document.querySelectorAll('.scrim')].filter((s) => !s.hidden).length")) === 1);
  await ev("document.querySelectorAll('.scrim:not([hidden]) input[type=radio]')[2].click()");
  await fill("배지 글자", "설"); await dlgBtn("적용");
  check("편집 창: 아이콘을 고른 직후엔 아직 저장 전", !("icon" in (await file()).categories[1].items[0]) && (await ev("document.querySelector('.sc-icon-sum').textContent")).includes("글자 배지 '설'"), await ev("document.querySelector('.sc-icon-sum').textContent"));
  await esc();

  // ───────── 12. 밖에서 바뀐 파일 다시 읽기
  await open();
  const ext = JSON.parse(JSON.stringify(SEED)); ext.categories[0].items.push(it("s00000009", "밖에서 추가", "folder", "E:\\새 폴더"));
  await ev(`window.__sc.external(${JSON.stringify(ext)})`);
  await waitFor("document.querySelectorAll('.sc-tile[data-id]').length === 9", 5000);
  check("밖에서 파일이 바뀌면 2초 안에 다시 읽어 그림", (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 9 && (await status()).includes("바로가기 파일이 바뀌어 다시 읽었습니다"), await status());
  await ctrlZ();
  check("다시 읽은 뒤에는 되돌리기 기록이 비어 있음", (await status()) === "되돌릴 것이 없습니다");
  // 파이썬 원본이 저장한 파일(tests/fixtures/shortcuts/python_saved.json)이 화면에 그대로 읽힘
  const pyFile = JSON.parse(readFileSync(join(here, "../fixtures/shortcuts/python_saved.json"), "utf8"));
  await ev(`window.__sc.external(${JSON.stringify(pyFile)})`);
  await waitFor("document.querySelectorAll('.sc-tile[data-id]').length === 5", 5000);
  check("원본이 쓴 파일: 카테고리 셋·버튼 다섯·이모지 이름·열 3·크게", (await texts(".sc-cat-name")).join("|") === "업무|참고 자료 🙂|비어 있음" && (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 5 && (await ev("document.querySelector('[aria-label=\"열\"]').value")) === "3" && (await ev("document.querySelector('[aria-label=\"크기\"]').value")) === "크게");
  check("원본이 쓴 파일: 긴 이름은 '…' 로 줄어 칸을 넘치지 않음·글자 배지 '포'·라벨 칩 '빨강'", (await ev("document.querySelector('.sc-tile[data-id=\"s00000050\"] .sc-name').textContent")).endsWith("…") && (await ev("document.querySelector('.sc-tile[data-id=\"s00000030\"] .sc-ico.badge')?.textContent")) === "포" && (await ev("document.querySelector('.sc-tile[data-id=\"s00000020\"] .sc-chip')?.textContent")) === "빨강");
  await layout("원본이 쓴 파일");
  await ev(`window.__sc.external(${JSON.stringify(ext)})`);
  await waitFor("document.querySelectorAll('.sc-tile[data-id]').length === 9", 5000);
  // 모달이 떠 있는 동안에는 다시 읽지 않음
  await btn("편집"); await btn("+ 버튼 추가");
  const ext2 = JSON.parse(JSON.stringify(ext)); ext2.categories[0].items.pop();
  await ev(`window.__sc.external(${JSON.stringify(ext2)})`); await sleep(2600);
  check("창이 떠 있는 동안엔 다시 읽지 않음", (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 9);
  await esc(); await waitFor("document.querySelectorAll('.sc-tile[data-id]').length === 8", 5000);
  check("창을 닫으면 곧 다시 읽음", (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 8);
  await btn("편집 끝내기");

  // ───────── 13. 뜨는 메뉴·Ctrl+F 검색
  await open();
  const popOn = () => visible(".t-shortcuts .pop");
  const bodyTop = () => ev("document.querySelector('.sc-body').getBoundingClientRect().top");
  check("처음: 한 줄만 있고 메뉴는 안 떠 있음", (await visible(".sc-bar")) && !(await popOn()));
  const top0 = await bodyTop();
  await click(".t-shortcuts .pop-btn");
  check("[보기 ▾]: 메뉴가 뜨고 본문은 밀리지 않음", (await popOn()) && (await bodyTop()) === top0);
  await setSel("크기", "크게");
  check("띄운 채 크기를 바꾸면 뒤 화면에 바로 반영 · 메뉴는 남음", (await popOn()) && (await ev("Math.round(document.querySelector('.sc-tile[data-id]').getBoundingClientRect().width)")) > 164);
  await setSel("크기", "보통");
  await setSel("라벨 거르기", "red");
  check("라벨로 거르는 동안 단추에 라벨 이름", (await texts(".t-shortcuts .pop-btn"))[0] === "보기: 빨강 ▾", (await texts(".t-shortcuts .pop-btn"))[0]);
  await setSel("라벨 거르기", "");
  await audit("메뉴 띄움"); await layout("메뉴 띄움");
  await shot("sc-07-pop");
  await click(".t-shortcuts .sc-count");
  check("바깥을 누르면 사라짐", !(await popOn()));
  await key("h", { code: "KeyH", vk: 72, ctrl: true });
  check("Ctrl+H: 띄움", await popOn());
  await esc();
  check("Esc: 사라짐", !(await popOn()));
  await click(".t-shortcuts .pop-btn"); await aria("메뉴 고정"); await click(".t-shortcuts .sc-count");
  check("[고정]: 바깥을 눌러도 남고 화면 설정(menu_pinned)에 저장", (await popOn()) && (await ev("window.__mock.settings.shortcuts.menu_pinned")) === true);
  await click(".t-shortcuts .pop-x");
  check("[×]: 사라지고 저장도 풀림", !(await popOn()) && (await ev("window.__mock.settings.shortcuts.menu_pinned")) === false);
  await key("f", { code: "KeyF", vk: 70, ctrl: true });
  check("Ctrl+F: 검색 칸에 포커스", (await ev("document.activeElement?.getAttribute('aria-label')")) === "이름·경로 검색");
  await send("Input.insertText", { text: "매뉴얼" }); await sleep(350);
  check("Ctrl+F 로 검색: 거르기 동작", (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 1);
  await ev("document.querySelector('.sc-search').select()"); await key("Delete", { code: "Delete", vk: 46 }); await sleep(350);

  // ───────── 14. 파일 끌어놓기(앱이 보내는 tauri://drag-drop 이벤트 흉내)
  await open();
  const cat1 = await center('.sc-cat[data-ci="1"]');
  await ev(`window.__emit('tauri://drag-drop', { paths: ['C:\\\\가짜\\\\새 폴더', 'D:\\\\문서\\\\보고서.docx', 'https://example.com/x'], position: { x: ${cat1.x}, y: ${cat1.y} } })`);
  await sleep(400);
  const dropped = (await file()).categories[1].items.slice(-3);
  check("끌어놓기: 놓은 지점의 카테고리 끝에 버튼 셋 — 폴더·파일·웹주소로 나뉨", dropped.map((x) => x.kind).join() === "folder,file,url" && dropped.slice(0, 2).map((x) => x.name).join() === "새 폴더,보고서.docx", JSON.stringify(dropped.map((x) => [x.kind, x.name])));
  check("끌어놓기: 안내 '3개를 참고 에 추가했습니다'", (await status()).includes("3개를 '참고' 에 추가했습니다"), await status());
  await ev("window.__emit('tauri://drag-drop', { paths: ['C:\\\\x\\\\y'], position: { x: 5, y: 5 } })"); await sleep(300);
  check("끌어놓기: 도구 화면 밖에 놓으면 무시", (await file()).categories.flatMap((c) => c.items).length === 11);
  await ev(`window.__emit('tauri://drag-drop', { paths: ['C:\\\\x\\\\여럿'], position: { x: ${cat1.x}, y: ${cat1.y} } })`); await sleep(300);
  await ctrlZ();
  check("끌어놓기: 되돌리기 가능", (await file()).categories.flatMap((c) => c.items).length === 11);

  // ───────── 15. 저장 실패는 화면 데이터를 그대로 둠 / 복원
  await open();
  await ev("window.__sc.failSave = true");
  await tclick("도면 폴더", "right"); await menu("복제");
  check("저장 실패: 안내 창이 뜨고 화면 버튼 수는 그대로", (await hasDialog()) && (await dlgText()).includes("바로가기를 저장하지 못했습니다") && (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 8, await dlgText());
  await dlgBtn("확인");
  await ev("window.__sc.failSave = false");
  // 화면 값 복원 — 저장돼 있던 화면 설정(원본 restore_state)을 모의가 질의 값으로 받아 심는다
  await open("?scsettings=" + encodeURIComponent(JSON.stringify({ query: "", font_scale: 1.3, view: "list", label_filter: "red", cat_views: { "업무": "icons", "없는 이름": "list", "참고": "엉터리" }, menu_pinned: true })));
  check("복원: 글자 배율 130%·보기 '목록'·라벨 거르기 '빨강'", (await texts(".sc-scale-t"))[0] === "130%" && (await ev("document.querySelector('[aria-label=\"보기\"]').value")) === "list" && (await ev("document.querySelector('[aria-label=\"라벨 거르기\"]').value")) === "red");
  check("복원: 라벨 거르기가 적용돼 계산기 앱 하나만 보임", (await ev("document.querySelectorAll('.sc-tile[data-id]').length")) === 1);
  await setSel("라벨 거르기", "");
  check("복원: 카테고리별 보기 — 업무만 아이콘만(폭 52=40×1.3), 틀린 값 '엉터리'는 무시", (await ev("Math.round(document.querySelector('.sc-cat[data-ci=\"0\"] .sc-tile').getBoundingClientRect().width)")) === 52 && (await ev("Math.round(document.querySelector('.sc-cat[data-ci=\"1\"] .sc-tile').getBoundingClientRect().height)")) === 31, String(await ev("Math.round(document.querySelector('.sc-cat[data-ci=\"1\"] .sc-tile').getBoundingClientRect().height)")));
  await open("?scsettings=" + encodeURIComponent(JSON.stringify({ font_scale: "x", view: "zzz", label_filter: "없는라벨", cat_views: [1, 2] })));
  await A.reveal(".sc-scale-t");
  check("복원: 틀린 값은 기본으로 — 100%·버튼 보기·라벨 전체", (await texts(".sc-scale-t"))[0] === "100%" && (await ev("document.querySelector('[aria-label=\"보기\"]').value")) === "buttons" && (await ev("document.querySelector('[aria-label=\"라벨 거르기\"]').value")) === "");

  // ───────── 16. 크기·글꼴 배율별 겹침·넘침
  const stress = async (w, h, fontScale, name) => {
    await size(w, h);
    await ev(`document.documentElement.style.setProperty('--k', ${JSON.stringify(String(fontScale))})`);   // 머리 줄 [글자 크기] 와 같은 방법
    await sleep(600);
    await audit(name); await layout(name);
  };
  await open();
  await btn("편집");
  await stress(1360, 860, 1, "1360×860 편집 모드");
  await shot("sc-08-1360");
  await stress(900, 600, 1, "900×600 편집 모드");
  await shot("sc-09-900");
  await stress(1360, 860, 1.3, "글자 130%");
  await stress(1360, 860, 1.6, "글자 160%");
  await shot("sc-10-font160");
  await stress(900, 600, 1.6, "900×600·글자 160%");
  await stress(700, 520, 1, "700×520");
  await ev("document.documentElement.style.setProperty('--k', '1')");
  await size(1360, 860);

  const errs = await consoleErrors;
  check("콘솔 오류 없음", errs.length === 0, errs.slice(0, 3).join(" | "));
} catch (e) {
  check("시험 중 예외", false, e && e.stack || e);
  try { await shot("sc-error"); } catch { /* 무시 */ }
} finally {
  close();
}
const { pass, fail } = results();
console.log(`\n통과 ${pass} · 실패 ${fail}`);
process.exit(fail ? 1 : 0);

