// 도면 수정 화면 시험 — 헤드리스 크롬 + 모의 명령(mock_dwg_edit.js)으로 실제 마우스·키 입력을 눌러 본다.
// 사용: node tests/web/dwg_edit_check.mjs <크롬 경로> <캡처 폴더>
import { launch, fixture, NOTICE, NOTICE_LEVEL } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/dwg_edit_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: ["mock_dwg_edit.js"] });
const { A, check, audit, sleep } = T;
const { ev, click, clickText, shot, size, texts, visible, drag, center } = A;
const ROOT = ".t-dwg-edit";
const RULES = ".t-dwg-rules";
const status = () => ev(NOTICE);
const statusCls = () => ev(NOTICE_LEVEL);
const clip = (t) => ev(`window.__clip = ${JSON.stringify(t)}, true`);
const dlg = (p) => ev(`window.__dialogResult = ${JSON.stringify(p)}, true`);
const press = (label) => clickText(`${ROOT} .btn`, label);
const pressR = (label) => clickText(`${RULES} .btn`, label);
const rowsText = () => ev(`[...document.querySelectorAll('${ROOT} .bk-row')].map((r) => [...r.children].map((c) => c.textContent))`);
const summary = () => ev(`document.querySelector('${ROOT} > .bk-bar .bk-sum')?.hidden ? '' : (document.querySelector('${ROOT} > .bk-bar .bk-sum')?.textContent || '')`);
const dis = (sel, nth = 0) => ev(`document.querySelectorAll(${JSON.stringify(sel)})[${nth}].disabled`);
const btnDisabled = (label) => ev(`[...document.querySelectorAll('${ROOT} .btn')].find((b) => b.textContent.trim() === ${JSON.stringify(label)}).disabled`);
const esc = async () => { await ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`); await sleep(150); };
const setSel = async (sel, v) => { await ev(`(() => { const s = document.querySelector(${JSON.stringify(sel)}); s.value = ${JSON.stringify(v)}; s.dispatchEvent(new Event('change', { bubbles: true })); })()`); await sleep(200); };
const KIND = `${ROOT} .bk-menu .bk-sel`;
const FILTER = `${ROOT} > .bk-bar .bk-sel`;
const pickKind = (v) => setSel(KIND, v);
const pickFilter = (v) => setSel(FILTER, v);
const typeIn = (sel, nth, v) => ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${nth}]; e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event('input', { bubbles: true })); })()`);
const dropAt = async (sel, nth, paths) => { const c = await center(sel, nth); await ev(`window.__emit('tauri://drag-drop', { paths: ${JSON.stringify(paths)}, position: { x: ${c.x}, y: ${c.y} } }), true`); await sleep(250); };
const pathVal = (nth) => ev(`document.querySelectorAll('${ROOT} .bk-path')[${nth}].value`);
// 규칙 창
const rcells = () => ev(`(() => { const g = document.querySelector('${RULES} .dr-grid'); const cs = [...g.querySelectorAll('.dr-c')]; const n = [...g.querySelectorAll('.dr-h')].length - 1; const out = []; for (let i = 0; i < cs.length; i += n) out.push(cs.slice(i, i + n).map((c) => c.value)); return out; })()`);
const rmsg = () => ev(`(() => { const m = document.querySelector('${RULES} .dr-msg'); return m.hidden ? '' : m.textContent; })()`);
const rmsgCls = () => ev(`document.querySelector('${RULES} .dr-msg').className`);
const setCell = (row, col, v) => ev(`(() => { const g = document.querySelector('${RULES} .dr-grid'); const n = [...g.querySelectorAll('.dr-h')].length - 1; const e = g.querySelectorAll('.dr-c')[${row} * n + ${col}]; e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event('input', { bubbles: true })); })()`);
const rulesAudit = async (name) => {
  const o = await ev(`(() => {
    const out = []; const D = document.querySelector('${RULES}'); if (!D) return ['규칙 창 없음'];
    const dr = D.getBoundingClientRect();
    if (dr.left < -0.5 || dr.top < -0.5 || dr.right > innerWidth + 0.5 || dr.bottom > innerHeight + 0.5) out.push('규칙 창이 화면 밖으로 나감');
    if (D.scrollWidth > D.clientWidth + 1) out.push('규칙 창 가로 넘침');
    const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && !e.closest('[hidden]'); };
    const nm = (e) => ((e.textContent || e.getAttribute('aria-label') || e.className) + '').trim().slice(0, 20);
    const sc = D.querySelector('.dr-table').getBoundingClientRect();
    const ctl = [...D.querySelectorAll('.btn, input, select')].filter(vis);
    for (let i = 0; i < ctl.length; i++) for (let j = i + 1; j < ctl.length; j++) { const a = ctl[i].getBoundingClientRect(), b = ctl[j].getBoundingClientRect(); if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) out.push('겹침: ' + nm(ctl[i]) + ' / ' + nm(ctl[j])); }
    for (const e of D.querySelectorAll('.btn')) if (vis(e) && e.scrollWidth > e.clientWidth + 1) out.push('글이 잘림: ' + nm(e));
    for (const e of D.querySelectorAll('.dr-c')) { if (!vis(e)) continue; const r = e.getBoundingClientRect(); if (r.right > sc.right + 0.5 || r.left < sc.left - 0.5) out.push('칸이 표 밖: ' + nm(e)); }
    for (const e of D.querySelectorAll('.df .btn, .dr-bar .btn')) { if (!vis(e)) continue; const r = e.getBoundingClientRect(); if (r.right > dr.right + 0.5 || r.left < dr.left - 0.5) out.push('단추가 창 밖: ' + nm(e)); }
    return out; })()`);
  check(`규칙 창 겹침·넘침 없음 — ${name}`, o.length === 0, o.join("; "));
};

try {
  await size(1360, 860);
  await T.open();
  await T.openTool("도면 수정");

  // ───────── 처음 모양
  const bars = async (i) => ev(`[...document.querySelectorAll('${ROOT} > .bk-bar')][${i}] ? [...document.querySelectorAll('${ROOT} > .bk-bar')][${i}].querySelectorAll('.btn').length : -1`);
  check("작업 칸 항목 셋", (await ev(`[...document.querySelectorAll('${KIND} option')].map((o) => o.value).join()`)) === "저장 형식 바꾸기,레이어 정리,글자 찾아 바꾸기");
  check("뜨는 메뉴: 작업·[규칙 편집…]·안내문 — 폴더를 안 골랐으니 처음부터 떠 있음", (await texts(`${ROOT} .bk-menu > .bk-bar .btn`)).join("|") === "규칙 편집…" && (await texts(`${ROOT} .de-note`))[0] === "도면 폴더는 읽기만 합니다 — 원본은 고치지 않습니다");
  check("경로 줄 둘: ① 도면 폴더 · ② 결과 폴더, 끌어놓기 안내", (await texts(`${ROOT} .bk-pl`)).join() === "① 도면 폴더,② 결과 폴더" && (await ev(`document.querySelector('${ROOT} .bk-path').placeholder`)) === "찾아보기 또는 여기에 폴더를 끌어놓기");
  check("단추 줄: [미리 보기]·[실행]·[중지]·[폴더 ▾]", (await ev(`[...document.querySelectorAll('${ROOT} > .bk-bar')][0].textContent`)).includes("미리 보기실행중지") && (await texts(`${ROOT} > .bk-bar .btn`)).slice(0, 4).join("|") === "미리 보기|실행|중지|폴더 ▾");
  check("거르기 항목: 전체·통과·수정됨·사람 확인 필요·오류", (await ev(`[...document.querySelectorAll('${FILTER} option')].map((o) => o.value).join()`)) === "전체,통과,수정됨,사람 확인 필요,오류");
  check("표 열 머리: 결과·도면·원래 형식·이유", (await texts(`${ROOT} .bk-h`)).join() === "결과,도면,원래 형식,이유");
  check("[결과 폴더 열기]·[결과 엑셀 열기] 가 맨 아래", (await texts(`${ROOT} > .bk-bar:nth-last-child(2) .btn`)).join("|") === "결과 폴더 열기|결과 엑셀 열기");
  check("처음 잠금: [규칙 편집…]·[중지]·열기 둘 꺼짐, [미리 보기]·[실행] 켜짐", (await btnDisabled("규칙 편집…")) && (await btnDisabled("중지")) && (await btnDisabled("결과 폴더 열기")) && (await btnDisabled("결과 엑셀 열기")) && !(await btnDisabled("미리 보기")) && !(await btnDisabled("실행")));
  check("처음엔 요약 줄 없음 · 표 비어 있음", (await summary()) === "" && (await rowsText()).length === 0);
  await audit("처음 1360×860", ROOT);

  // ───────── 메시지
  await press("미리 보기");
  check("도면 폴더 없이 [미리 보기] → 경고", (await status()) === "① 도면 폴더를 고르세요." && (await statusCls()).includes("warn"));
  await press("실행");
  check("폴더 없이 [실행] → 경고", (await status()) === "① 도면 폴더와 ② 결과 폴더를 고르세요." && (await statusCls()).includes("warn"));
  await dlg("/work/도면");
  await click(`${ROOT} .bk-pathrow .btn`, 0); await sleep(200);
  check("[찾아보기] → 도면 폴더 칸에 경로", (await pathVal(0)) === "/work/도면", await pathVal(0));
  await press("실행");
  check("결과 폴더 없이 [실행] → 경고", (await status()) === "① 도면 폴더와 ② 결과 폴더를 고르세요.");
  await typeIn(`${ROOT} .bk-path`, 1, "/work/결과");
  check("결과 폴더 칸에 직접 입력", (await pathVal(1)) === "/work/결과");

  // ───────── 미리 보기
  await press("미리 보기"); await sleep(400);
  let rows = await rowsText();
  check("미리 보기 → 표 4줄(결과 = 바꿀 것)", rows.length === 4 && rows[0][0] === "바꿈" && rows[2][0] === "그대로" && rows[3][0] === "오류", JSON.stringify(rows));
  check("칸: 도면·원래 형식·이유", rows[0][1] === "A동/배관.dwg" && rows[0][2] === "R2018" && rows[0][3] === "R2018 → R2000", JSON.stringify(rows[0]));
  check("요약 줄 = '미리 보기 · … · 도면 폴더: 이름' · 상태 줄도 같은 글(ok)", (await summary()) === "미리 보기 · 바꿈 2 · 그대로 1 · 오류 1 · 도면 폴더: 도면" && (await status()) === (await summary()) && (await statusCls()).includes("ok"), await summary());
  check("거르기 항목이 미리 보기용으로 바뀜", (await ev(`[...document.querySelectorAll('${FILTER} option')].map((o) => o.value).join()`)) === "전체,바꿈,그대로,새 형식,오류");
  check("걸린 줄(오류)만 경고색, 그 밖은 흐림", await ev(`(() => { const rs = document.querySelectorAll('${ROOT} .bk-row'); return rs[3].classList.contains('tone-bad') && rs[0].classList.contains('tone-dim'); })()`));
  check("미리 보기엔 결과가 없어 열기 둘 꺼짐", (await btnDisabled("결과 폴더 열기")) && (await btnDisabled("결과 엑셀 열기")));
  check("작업을 시작할 때 폴더 둘 저장", (await ev("window.__settings.dwg_edit.src_dir")) === "/work/도면" && (await ev("window.__settings.dwg_edit.out_dir")) === "/work/결과");
  check("명령에 탭 id·도면 폴더·작업 이름", await ev(`(() => { const c = window.__dwg.find((x) => x.kind === 'preview'); return c.tab === 'dwg_edit' && c.src === '/work/도면' && c.work === '저장 형식 바꾸기'; })()`));
  await shot("dw-01-preview");
  await pickFilter("오류");
  check("거르기 '오류' → 1줄", (await rowsText()).length === 1 && (await rowsText())[0][0] === "오류");
  await pickFilter("바꿈");
  check("거르기 '바꿈' → 2줄", (await rowsText()).length === 2);
  await pickFilter("전체");

  await typeIn(`${ROOT} .bk-path`, 0, "/work/빈폴더");
  await press("미리 보기"); await sleep(300);
  check("도면이 없으면 '도면 폴더에 DWG 파일이 없습니다'(경고) · 요약 'DWG 0'", (await status()) === "도면 폴더에 DWG 파일이 없습니다" && (await statusCls()).includes("warn") && (await summary()) === "미리 보기 · DWG 0 · 도면 폴더: 빈폴더" && (await rowsText()).length === 0, `${await status()} / ${await summary()}`);
  await typeIn(`${ROOT} .bk-path`, 0, "/work/없는폴더");
  await press("미리 보기"); await sleep(300);
  check("폴더 오류 → 상태 줄 오류만(대화 상자 없음)", (await status()).startsWith("도면 폴더가 없습니다") && (await statusCls()).includes("error") && !(await visible(".dialog")), await status());
  await typeIn(`${ROOT} .bk-path`, 0, "/work/도면");

  // ───────── 작업 고르기·규칙 편집
  await pickKind("레이어 정리");
  check("규칙이 있는 작업이면 [규칙 편집…] 켜짐", !(await btnDisabled("규칙 편집…")));
  await ev("window.__rules_unreadable = true, true");
  await press("규칙 편집…"); await sleep(250);
  check("규칙 파일을 못 읽으면 창을 열지 않고 상태 줄 오류", !(await visible(RULES)) && (await status()).startsWith("규칙 파일을 읽지 못했습니다") && (await statusCls()).includes("error"), await status());
  await press("미리 보기"); await sleep(300);
  check("규칙 파일을 못 읽으면 미리 보기도 오류만", (await status()).startsWith("규칙 파일을 읽지 못했습니다") && !(await visible(".dialog")));
  await ev("window.__rules_unreadable = false, true");
  await press("규칙 편집…"); await sleep(250);
  check("규칙 창: 제목 '레이어 정리 규칙' · 안내 둘 · 머리 넷 + ×", (await texts(`${RULES} h2`))[0] === "레이어 정리 규칙" && (await texts(`${RULES} .dr-info`)).length === 2 && (await texts(`${RULES} .dr-h`)).join() === "레이어 이름,새 이름,색 번호,선 종류,");
  check("규칙 창: 기존 줄 · 첫 칸에 초점", JSON.stringify(await rcells()) === JSON.stringify([["OLD-A", "NEW-A", "3", "Continuous"]]) && (await ev("document.activeElement.className.includes('dr-c')")));
  check("규칙 창 단추: 줄 추가·붙여넣기·저장·취소", (await texts(`${RULES} .btn`)).join("|") === "×|줄 추가|붙여넣기|저장|취소");
  check("규칙 창이 뜨면 [규칙 편집…] 다시 눌러도 하나만", await (async () => { await ev(`document.querySelector('${ROOT} .btn').click(), true`); return (await ev(`document.querySelectorAll('${RULES}').length`)) === 1; })());
  await rulesAudit("레이어 처음");
  await pressR("줄 추가"); await sleep(150);
  check("[줄 추가] → 빈 줄이 늘고 그 줄 첫 칸에 초점", (await rcells()).length === 2 && (await ev(`document.activeElement === document.querySelectorAll('${RULES} .dr-c')[4]`)));
  await setCell(1, 0, "OLD-B"); await setCell(1, 2, "abc");
  await pressR("저장"); await sleep(250);
  check("저장 실패 → 창에 오류 글(경고색)·창 그대로·표 유지", (await visible(RULES)) && (await rmsg()).startsWith("레이어 규칙 2번째 줄") && (await rmsgCls()).includes("warn") && (await rcells()).length === 2);
  await shot("dw-03-rules-error");
  await setCell(1, 2, "7");
  await pressR("줄 추가"); await sleep(120);
  check("저장 전 값이 줄 추가 뒤에도 남음", JSON.stringify((await rcells())[1]) === JSON.stringify(["OLD-B", "", "7", ""]), JSON.stringify(await rcells()));
  await clip(fixture("dwg_edit", "paste_layer.txt"));
  await pressR("붙여넣기"); await sleep(200);
  check("[붙여넣기] → 표 끝에 줄을 더하고 안내", (await rcells()).length === 5 && (await rcells())[3][0] === "LAY-X" && (await rmsg()) === "2줄을 더했습니다 — [저장]해야 적용" && !(await rmsgCls()).includes("warn"), `${(await rcells()).length} ${await rmsg()}`);
  await clip("");
  await pressR("붙여넣기"); await sleep(200);
  check("클립보드가 비면 경고", (await rmsg()) === "클립보드에 붙여넣을 글이 없습니다" && (await rmsgCls()).includes("warn"));
  await click(`${RULES} .dr-x`, 1); await sleep(150);
  check("[×] → 그 줄 지움(툴팁 '이 줄 지우기')", (await rcells()).length === 4 && (await rcells())[1][0] === "" && (await ev(`document.querySelector('${RULES} .dr-x').title`)) === "이 줄 지우기", JSON.stringify(await rcells()));
  await rulesAudit("레이어 줄 여럿");
  await pressR("저장"); await sleep(250);
  check("저장 → 창 닫힘 · 빈 줄은 뺌 · 상태 줄 '규칙 3줄 저장'(ok)", !(await visible(RULES)) && (await status()) === "규칙 3줄 저장" && (await statusCls()).includes("ok") && (await ev("window.__rules.레이어.length")) === 3, `${await status()} ${await ev("JSON.stringify(window.__rules.레이어)")}`);
  check("저장된 내용", (await ev("JSON.stringify(window.__rules.레이어)")) === JSON.stringify([["OLD-A", "NEW-A", "3", "Continuous"], ["LAY-X", "LAY-Y", "5", "DASHED"], ["LAY-Z", "", "", ""]]), await ev("JSON.stringify(window.__rules.레이어)"));
  check("닫은 뒤 초점이 [규칙 편집…] 으로", await ev(`document.activeElement.textContent.trim() === '규칙 편집…'`), await ev("document.activeElement.textContent"));

  await pickKind("글자 찾아 바꾸기");
  await press("규칙 편집…"); await sleep(250);
  check("글자 규칙: 제목·머리(찾을 글자·바꿀 글자·일치)", (await texts(`${RULES} h2`))[0] === "글자 찾아 바꾸기 규칙" && (await texts(`${RULES} .dr-h`)).join() === "찾을 글자,바꿀 글자,일치,");
  check("일치 칸은 고르기 칸(완전·부분) — 기존 값 그대로", (await ev(`[...document.querySelectorAll('${RULES} select.dr-c')].map((s) => s.value).join()`)) === "완전,부분" && (await ev(`[...document.querySelectorAll('${RULES} select.dr-c')][0].options.length`)) === 2);
  await pressR("줄 추가"); await sleep(120);
  check("새 줄의 일치 칸 기본 '완전'", JSON.stringify((await rcells())[2]) === JSON.stringify(["", "", "완전"]));
  await clip(fixture("dwg_edit", "paste_text.txt"));
  await pressR("붙여넣기"); await sleep(200);
  check("붙여넣기: 빈 일치 칸은 완전, 빈 줄은 버림 → 2줄 더함", (await rcells()).length === 5 && (await rcells())[3][2] === "부분" && (await rcells())[4][2] === "완전" && (await rmsg()).startsWith("2줄을"), JSON.stringify(await rcells()));
  await rulesAudit("글자 1360×860");
  await shot("dw-04-rules-text");
  await esc();
  check("Esc → 저장 없이 닫힘", !(await visible(RULES)) && (await ev("window.__rules.글자.length")) === 2);
  await press("규칙 편집…"); await sleep(250);
  await pressR("취소"); await sleep(150);
  check("[취소] → 닫힘", !(await visible(RULES)));
  await press("규칙 편집…"); await sleep(250);
  await setCell(0, 0, "가가"); await setCell(0, 2, "부분");
  await pressR("저장"); await sleep(250);
  check("글자 규칙 저장 → 값 반영", (await ev("JSON.stringify(window.__rules.글자[0])")) === JSON.stringify(["가가", "나", "부분"]) && (await status()) === "규칙 2줄 저장");
  await pickKind("저장 형식 바꾸기");
  check("규칙이 없는 작업이면 [규칙 편집…] 꺼짐", await btnDisabled("규칙 편집…"));

  // ───────── 실행
  await ev("window.__dwg.length = 0, true");
  await press("실행"); await sleep(400);
  rows = await rowsText();
  check("실행 → 표 4줄(결과 순서대로)", rows.length === 4 && rows.map((r) => r[0]).join() === "수정됨,통과,오류,사람 확인 필요", JSON.stringify(rows.map((r) => r[0])));
  check("요약 줄 · 상태 줄(걸림이 있어 경고)", (await summary()) === "통과 1 · 수정됨 1 · 사람 확인 필요 1 · 오류 1 · 결과 폴더: 결과" && (await status()) === "통과 1 · 수정됨 1 · 사람 확인 필요 1 · 오류 1" && (await statusCls()).includes("warn"), `${await summary()} / ${await status()}`);
  check("거르기 항목이 실행용으로 돌아옴", (await ev(`[...document.querySelectorAll('${FILTER} option')].map((o) => o.value).join()`)) === "전체,통과,수정됨,사람 확인 필요,오류");
  check("오류·사람 확인 필요 줄은 경고색", await ev(`(() => { const rs = document.querySelectorAll('${ROOT} .bk-row'); return rs[2].classList.contains('tone-bad') && rs[3].classList.contains('tone-bad') && rs[1].classList.contains('tone-dim'); })()`));
  check("실행 뒤 열기 둘 켜짐", !(await btnDisabled("결과 폴더 열기")) && !(await btnDisabled("결과 엑셀 열기")));
  await shot("dw-02-run");
  await press("결과 폴더 열기"); await sleep(150);
  check("[결과 폴더 열기] → 결과 폴더", (await ev("window.__opened.at(-1)")) === "/work/결과");
  await typeIn(`${ROOT} .bk-path`, 1, "/work/다른곳");
  await press("결과 폴더 열기"); await sleep(150);
  check("칸을 바꿔도 [결과 폴더 열기] 는 실행한 폴더", (await ev("window.__opened.at(-1)")) === "/work/결과");
  await press("결과 엑셀 열기"); await sleep(150);
  check("[결과 엑셀 열기] → 결과 엑셀", (await ev("window.__opened.at(-1)")) === "/work/결과/결과.xlsx");
  await typeIn(`${ROOT} .bk-path`, 1, "/work/결과");
  await ev("window.__no_excel = true, true");
  await press("실행"); await sleep(300);
  check("결과 엑셀을 못 만들면 경고 · [결과 엑셀 열기] 꺼짐", (await status()).startsWith("결과 엑셀을 만들지 못했습니다") && (await statusCls()).includes("warn") && (await btnDisabled("결과 엑셀 열기")) && !(await btnDisabled("결과 폴더 열기")));
  await ev("window.__no_excel = false, window.__acad = false, true");
  await press("실행"); await sleep(300);
  check("AutoCAD 가 없으면 상태 줄 오류만(대화 상자 없음)", (await status()).startsWith("AutoCAD 를 찾지 못했습니다") && (await statusCls()).includes("error") && !(await visible(".dialog")));
  await ev("window.__acad = true, true");
  await typeIn(`${ROOT} .bk-path`, 1, "/work/도면/안쪽");
  await press("실행"); await sleep(300);
  check("결과 폴더가 도면 폴더 안이면 상태 줄 오류", (await status()).startsWith("결과 폴더가 도면 폴더와 같거나 그 안에 있습니다") && (await statusCls()).includes("error"));
  await typeIn(`${ROOT} .bk-path`, 1, "/work/결과");

  // ───────── 도는 동안 잠금·진행·중지
  await A.reveal(`${ROOT} .bk-path`); await click(`${ROOT} .pop [aria-label="메뉴 고정"]`);   // 잠긴 줄을 보며 시험하도록 메뉴를 고정해 둔다
  await ev("window.__delay = 900, window.__dwg.length = 0, true");
  await press("실행"); await sleep(250);
  check("1초가 안 되는 일엔 진행 막대 없음(R0721)", !(await visible(`${ROOT} .bk-pulse`)));
  check("도는 동안 [중지]만 켜짐 · 작업 칸·경로 줄·[찾아보기]·[규칙 편집…] 잠김", !(await btnDisabled("중지")) && (await btnDisabled("미리 보기")) && (await btnDisabled("실행")) && (await dis(KIND)) && (await ev(`[...document.querySelectorAll('${ROOT} .bk-path, ${ROOT} .bk-pathrow .btn')].every((e) => e.disabled)`)) && (await btnDisabled("규칙 편집…")));
  await press("실행");
  check("도는 중 [실행] 또 눌러도 한 번만", (await ev("window.__dwg.filter((x) => x.kind === 'run').length")) === 1);
  await dropAt(`${ROOT} .bk-pathrow`, 0, ["/work/새폴더"]);
  check("도는 중에는 폴더를 끌어놓아도 받지 않음", (await pathVal(0)) === "/work/도면" && (await status()).includes("쓸 수 없습니다"), `${await pathVal(0)} / ${await status()}`);
  await press("중지"); await sleep(100);
  check("[중지] → 명령 · '하던 도면까지 끝내고 멈춥니다'", (await ev("window.__dwg.filter((x) => x.kind === 'stop' && x.tab === 'dwg_edit').length")) === 1 && (await status()) === "하던 도면까지 끝내고 멈춥니다", `${await ev("JSON.stringify(window.__dwg)")} / ${await status()}`);
  await sleep(900);
  check("중지해도 하던 데까지의 결과를 보임(2줄) · 남은 도면 안내 · 경고", (await rowsText()).length === 2 && (await summary()).includes("남은 도면 2 — 다시 [실행]하면 이어서") && (await statusCls()).includes("warn"), `${(await rowsText()).length} ${await summary()}`);
  check("끝나면 잠금이 풀리고 진행 막대가 숨음", !(await btnDisabled("미리 보기")) && !(await btnDisabled("실행")) && (await btnDisabled("중지")) && !(await dis(KIND)) && !(await visible(`${ROOT} .bk-pulse`)));
  await ev("window.__dwg.length = 0, true");
  await press("미리 보기"); await sleep(250);
  await press("중지"); await sleep(1000);
  check("미리 보기를 중지하면 '미리 보기 — 멈췄습니다'(경고) · 표는 그대로", (await status()) === "미리 보기 — 멈췄습니다" && (await statusCls()).includes("warn") && (await rowsText()).length === 2);
  // 1초를 넘기는 일은 진행 막대(글자 포함)가 보이고 끝나면 숨는다
  await ev("window.__delay = 3000, true");
  await press("미리 보기"); await sleep(1250);
  check("도는 지 1초가 넘으면 진행 막대(글자 포함)", (await visible(`${ROOT} .bk-pulse`)) && (await texts(`${ROOT} .bk-pt`))[0].startsWith("도면 "), JSON.stringify(await texts(`${ROOT} .bk-pt`)));
  await press("중지"); await sleep(2300);
  check("멈추면 진행 막대가 숨음", !(await visible(`${ROOT} .bk-pulse`)));
  await ev("window.__delay = 0, true");
  await click(`${ROOT} .pop [aria-label="메뉴 고정"]`);

  // ───────── 끌어놓기(폴더 줄)
  await dropAt(`${ROOT} .bk-pathrow`, 0, ["/work/끌어온 폴더"]);
  check("폴더 하나를 도면 폴더 줄에 끌어놓기", (await pathVal(0)) === "/work/끌어온 폴더" && (await pathVal(1)) === "/work/결과", await pathVal(0));
  await dropAt(`${ROOT} .bk-pathrow`, 1, ["/work/끌어온 결과"]);
  check("결과 폴더 줄에도", (await pathVal(1)) === "/work/끌어온 결과");
  await dropAt(`${ROOT} .bk-pathrow`, 0, ["/work/가", "/work/나"]);
  check("여럿을 끌어놓으면 받지 않고 알림", (await pathVal(0)) === "/work/끌어온 폴더" && (await status()) === "끌어놓은 가 외 1개 을(를) [도면 수정] 화면에서 쓸 수 없습니다", await status());
  await dropAt(`${ROOT} .bk-pathrow`, 0, ["/work/도면.dwg"]);
  check("파일을 끌어놓으면 받지 않고 알림", (await pathVal(0)) === "/work/끌어온 폴더" && (await status()) === "끌어놓은 도면.dwg 을(를) [도면 수정] 화면에서 쓸 수 없습니다", await status());
  await dropAt(`${ROOT} .bk-table`, 0, ["/work/표위"]);
  check("줄이 아닌 자리에 놓으면 받지 않음", (await pathVal(0)) === "/work/끌어온 폴더" && (await status()).includes("쓸 수 없습니다"));
  const c0 = await center(`${ROOT} .bk-pathrow`, 0);
  await ev(`window.__emit('tauri://drag-over', { position: { x: ${c0.x}, y: ${c0.y} } }), true`); await sleep(100);
  check("끌고 있는 동안 그 줄에 끌어놓기 표시", await ev(`document.querySelectorAll('${ROOT} .bk-pathrow')[0].classList.contains('drop-hot')`));
  await ev(`window.__emit('tauri://drag-leave', {}), true`); await sleep(100);
  check("벗어나면 표시가 꺼짐", !(await ev(`document.querySelector('${ROOT} .drop-hot')`)));
  await dropAt(`${ROOT} .bk-pathrow`, 0, ["/work/도면"]);

  // ───────── 접기·도움말·열 너비·되돌리기 없음
  await T.hot("h", { ctrl: true }); await sleep(200);
  check("Ctrl+H → 사라짐(한 줄은 남음)", !(await visible(`${ROOT} .bk-menu`)) && (await visible(`${ROOT} .bk-top`)));
  check("한 줄에 작업·도면 폴더 → 결과 폴더", /^.+ · 도면 → 끌어온 결과$/.test((await texts(`${ROOT} .de-names`))[0]), (await texts(`${ROOT} .de-names`))[0]);
  await ev(`window.__emit('tauri://drag-enter', { paths: ["/work/x"], position: { x: 400, y: 400 } }), true`); await sleep(150);
  check("폴더를 끌고 들어오면 놓을 줄이 보이게 저절로 뜸", await visible(`${ROOT} .bk-menu`));
  await ev(`window.__emit('tauri://drag-leave', {}), true`); await T.hot("h", { ctrl: true }); await sleep(150);
  await audit("메뉴 없음 1360×860", ROOT);
  await click(`${ROOT} .pop-btn`); await sleep(150);
  await audit("메뉴 띄움 1360×860", ROOT); await shot("dw-04b-pop");
  check("[폴더 ▾] → 뜸", await visible(`${ROOT} .bk-menu`));
  await press("?"); await sleep(150);
  check("[?] 도움말 대화 상자", (await texts(".dialog h2"))[0] === "도면 수정 사용법");
  await esc();
  const g = await center(`${ROOT} .bk-grip`, 1);
  await drag(g.x, g.y, g.x + 60, g.y);
  check("열 너비 끌기 → 기억", Array.isArray(await ev("window.__ui.columns['dwg_edit.result']")) && (await ev("window.__ui.columns['dwg_edit.result'][1]")) > 100, JSON.stringify(await ev("window.__ui.columns")));

  // ───────── 좁은 폭·글자 크기
  await press("미리 보기"); await sleep(400);
  await size(900, 600);
  await audit("900×600", ROOT);
  await shot("dw-05-narrow");
  await size(1360, 860);
  await T.fontScale(130);
  await audit("글자 130%", ROOT);
  await T.fontScale(160);
  await audit("글자 160%", ROOT);
  await size(900, 600);
  await audit("900×600 글자 160%", ROOT);
  await shot("dw-06-narrow-160");
  await pickKind("레이어 정리");
  await press("규칙 편집…"); await sleep(250);
  await pressR("줄 추가"); await pressR("줄 추가");
  await rulesAudit("900×600 글자 160% 레이어");
  await esc();
  await pickKind("글자 찾아 바꾸기");
  await press("규칙 편집…"); await sleep(250);
  await rulesAudit("900×600 글자 160% 글자");
  await esc();
  await T.hot("h", { ctrl: true }); await sleep(150);
  await audit("900×600 글자 160% 접힘", ROOT);
} catch (e) {
  check("시험 중 예외 없음", false, e.stack || e);
}
await T.finish();
