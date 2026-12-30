// BOM 검사 화면 시험 — 헤드리스 크롬 + 모의 명령(mock_bom_check.js)으로 실제 마우스·키 입력을 눌러 본다.
// 사용: node tests/web/bom_check_check.mjs <크롬 경로> <캡처 폴더>
import { launch, fixture, NOTICE, NOTICE_LEVEL } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/bom_check_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: ["mock_bom_check.js"] });
const { A, check, audit, sleep } = T;
const { ev, click, clickText, shot, size, texts, visible, drag, center } = A;
const ROOT = ".t-bom-check";
const status = () => ev(NOTICE);
const statusCls = () => ev(NOTICE_LEVEL);
const clip = (t) => ev(`window.__clip = ${JSON.stringify(t)}, true`);
const dlg = (p) => ev(`window.__dialogResult = ${JSON.stringify(p)}, true`);
const press = (label) => clickText(`${ROOT} .btn`, label);
const rowsText = () => ev(`[...document.querySelectorAll('${ROOT} .bk-row')].map((r) => [...r.children].map((c) => c.textContent))`);
const input = () => ev(`document.querySelector('${ROOT} .bch-input').textContent`);
const esc = async () => { await ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`); await sleep(150); };
const drop = async (paths, where = ".bk-table") => { const c = await center(`${ROOT} ${where}`); await ev(`window.__emit('tauri://drag-drop', { paths: ${JSON.stringify(paths)}, position: { x: ${c.x}, y: ${c.y} } }), true`); await sleep(250); };

try {
  await size(1360, 860);
  await T.open();
  await T.openTool("BOM 검사");

  // ───────── 처음 모양
  check("뜨는 메뉴: DWG·붙여넣기·엑셀·규칙 폴더 — 처음부터 떠 있음", (await texts(`${ROOT} .bk-menu .btn`)).join("|") === "DWG 고르기|BOM 붙여넣기|엑셀 고르기|규칙 폴더 열기", (await texts(`${ROOT} .bk-menu .btn`)).join("|"));
  check("검사 줄: [검사]·[엑셀 내보내기]·거르기 칸", (await texts(`${ROOT} > .bk-bar .btn`)).join("|") === "검사|엑셀 내보내기|파일 ▾" && (await visible(`${ROOT} .bk-sel`)));
  check("거르기 항목: 전체·걸림만·판정 일곱", (await ev(`[...document.querySelectorAll('${ROOT} .bk-sel option')].map((o) => o.value).join()`)) === "전체,걸림만,맞음,수량 다름,도면에 없음,ERP 에 없음,수량 읽기 실패,경고,비교 안 함");
  check("표 열 머리: 판정·품번·품명·규격·ERP 수량·도면 수량·비고", (await texts(`${ROOT} .bk-h`)).join() === "판정,품번,품명,규격,ERP 수량,도면 수량,비고");
  check("입력 줄(처음): 도면 · 출처 · ERP 0품목", (await input()) === " ·  · ERP 0품목", await input());
  check("처음엔 요약 줄 없음 · 표 비어 있음", !(await visible(`${ROOT} > .bk-sum`)) && (await rowsText()).length === 0);
  await audit("처음 1360×860", ROOT);

  // ───────── 메시지
  await press("검사");
  check("입력 없이 [검사] → 경고", (await status()) === "DWG와 BOM을 넣은 뒤 검사하세요." && (await statusCls()).includes("warn"));
  await press("엑셀 내보내기");
  check("검사 전 [엑셀 내보내기] → 경고", (await status()) === "먼저 검사하세요.");
  await clip("");
  await press("BOM 붙여넣기");
  check("빈 클립보드 → 경고", (await status()) === "클립보드에 글이 없습니다");
  await clip("실패시험");
  await press("BOM 붙여넣기"); await sleep(150);
  check("읽지 못하는 BOM → 오류 대화 상자 · 상태 줄", (await visible(".dialog")) && (await texts(".dialog .db"))[0].startsWith("BOM 머리글") && (await statusCls()).includes("error"));
  await esc();

  // ───────── 입력
  await dlg("/work/dwg/시험도면.dwg");
  await press("DWG 고르기"); await sleep(200);
  check("DWG 고르기 → 입력 줄에 도면 경로", (await input()).startsWith("/work/dwg/시험도면.dwg · "), await input());
  await clip(fixture("bom_check", "erp.txt"));
  await press("BOM 붙여넣기"); await sleep(200);
  check("BOM 붙여넣기 → '붙여넣기 BOM · ERP 4품목'", (await input()) === "/work/dwg/시험도면.dwg · 붙여넣기 BOM · ERP 4품목", await input());
  await clip(fixture("bom_check", "erp.txt") + "경고시험\n");
  await press("BOM 붙여넣기"); await sleep(200);
  check("머리정보 경고 → 상태 줄 경고(첫 줄)", (await status()).startsWith("시험용 경고") && (await statusCls()).includes("warn"), await status());
  await dlg("/work/bom/망가진.xlsx");
  await press("엑셀 고르기"); await sleep(200);
  check("엑셀을 못 읽으면 오류 대화 상자", (await visible(".dialog")) && (await texts(".dialog .db"))[0].startsWith("엑셀을 읽지 못했습니다"));
  await esc();
  await dlg("/work/bom/품목.xlsx");
  await press("엑셀 고르기"); await sleep(200);
  check("엑셀 고르기 → 출처가 경로", (await input()).includes("· /work/bom/품목.xlsx · ERP 1품목"), await input());
  await clip(fixture("bom_check", "erp.txt"));
  await press("BOM 붙여넣기"); await sleep(200);
  await press("규칙 폴더 열기"); await sleep(150);
  check("[규칙 폴더 열기] → 규칙 폴더 만들기 명령 뒤 열기", (await ev("window.__calls.includes('bom_check_rules_folder') && window.__calls.includes('shell_open')")));

  // ───────── 검사·거르기
  await ev("window.__checks.length = 0, true");
  await press("검사"); await sleep(300);
  const rows = await rowsText();
  check("검사 → 표 5줄", rows.length === 5 && rows[1][0] === "수량 다름" && rows[4][0] === "ERP 에 없음", JSON.stringify(rows));
  check("수량 칸 값(ERP 4.0 · 도면 4)", rows[0][4] === "4.0" && rows[0][5] === "4", JSON.stringify(rows[0]));
  check("요약 줄 · 상태 줄(검사함 · …)", (await texts(`${ROOT} > .bk-sum`))[0].startsWith("검사함 · 맞음 2 · 수량 다름 1") && (await status()).startsWith("검사함 · 맞음 2") && (await statusCls()).includes("ok"), await status());
  check("걸린 줄은 경고색, 그 밖은 흐림", await ev(`(() => { const rs = document.querySelectorAll('${ROOT} .bk-row'); return rs[1].classList.contains('tone-bad') && rs[0].classList.contains('tone-dim') && rs[4].classList.contains('tone-bad'); })()`));
  await audit("검사 후 1360×860", ROOT);
  await shot("bk-01-checked");
  const pick = async (v) => { await ev(`(() => { const s = document.querySelector('${ROOT} .bk-sel'); s.value = ${JSON.stringify(v)}; s.dispatchEvent(new Event('change', { bubbles: true })); })()`); await sleep(200); };
  await pick("걸림만");
  check("거르기 '걸림만' → 3줄 · 저장", (await rowsText()).length === 3 && (await ev("window.__settings.bom_check.status_filter")) === "걸림만");
  await pick("맞음");
  check("거르기 '맞음' → 2줄", (await rowsText()).length === 2);
  await pick("전체");

  // ───────── 내보내기
  await dlg(null);
  await press("엑셀 내보내기"); await sleep(200);
  check("저장 취소 → 내보내지 않음", (await ev("window.__checks.filter((c) => c.kind === 'export').length")) === 0);
  await dlg("/work/out/BOM검사_시험도면.xlsx");
  await press("엑셀 내보내기"); await sleep(250);
  check("내보내기 → 명령·상태 줄·폴더 기억", (await ev("window.__checks.filter((c) => c.kind === 'export').length")) === 1 && (await status()) === "저장했습니다: /work/out/BOM검사_시험도면.xlsx" && (await ev("window.__settings.bom_check.last_export_dir")) === "/work/out", await status());
  await dlg("/work/읽기전용/x.xlsx");
  await press("엑셀 내보내기"); await sleep(250);
  check("저장 실패 → 오류 대화 상자 · 상태 줄", (await visible(".dialog")) && (await statusCls()).includes("error"));
  await esc();

  // ───────── 되돌리기
  await T.hot("z", { ctrl: true }); await sleep(250);
  check("Ctrl+Z(거르기 전 '전체'로 되돌림 — 표 유지)", (await rowsText()).length === 5 || (await rowsText()).length === 2 || (await rowsText()).length === 3, String((await rowsText()).length));
  for (let i = 0; i < 6; i++) { await T.hot("z", { ctrl: true }); await sleep(200); }
  check("Ctrl+Z 여러 번 → 검사 결과가 사라지고 입력이 이전으로", (await rowsText()).length === 0, `${(await rowsText()).length} ${await input()}`);
  check("되돌림 알림", (await status()).startsWith("되돌렸습니다") || (await status()).startsWith("되돌릴 것이 없습니다"), await status());
  for (let i = 0; i < 12; i++) await T.hot("y", { ctrl: true }), await sleep(120);
  check("Ctrl+Y 끝까지 → 검사 결과가 돌아옴", (await rowsText()).length === 5 && (await input()).includes("붙여넣기 BOM"), `${(await rowsText()).length} ${await input()}`);

  // ───────── 입력이 바뀌면 도는 검사는 버림
  await ev("window.__check_delay = 500, true");
  await clip(fixture("bom_check", "erp.txt"));
  await press("BOM 붙여넣기"); await sleep(150);
  check("입력이 바뀌면 이전 결과는 비움", (await rowsText()).length === 0);
  await press("검사"); await sleep(100);
  check("검사 중이어도 1초 안엔 진행 막대 없음(1초 미만 기다림은 표시 없음, R0721)", !(await visible(`${ROOT} .bk-pulse`)));
  await press("검사"); await sleep(50);
  check("검사 중 다시 누르면 '검사 중입니다'", (await status()) === "검사 중입니다");
  await clip(fixture("bom_check", "erp.txt") + "경고시험\n");
  await ev(`document.querySelector('${ROOT} .bk-menu .btn:nth-child(2)').click(), true`); await sleep(120);   // 검사가 도는 0.5초 안에 들어가야 해서 메뉴를 띄우지 않고 바로
  check("검사 중 입력 변경 → 버린다는 알림", (await status()).startsWith("입력이 바뀌어"), await status());
  await sleep(700);
  check("늦게 온 검사 결과는 표에 안 들어옴", (await rowsText()).length === 0 && !(await visible(`${ROOT} .bk-pulse`)), String((await rowsText()).length));
  await ev("window.__check_delay = 1600, true");   // 1초가 지나야 진행 막대가 보인다
  await press("검사"); await sleep(1250);
  check("검사가 1초를 넘기면 진행 막대", await visible(`${ROOT} .bk-pulse`));
  await sleep(700);
  check("검사가 끝나면 진행 막대가 숨음", !(await visible(`${ROOT} .bk-pulse`)));
  await ev("window.__check_delay = 0, window.__rules_warning = '규칙 파일을 읽지 못해 기본 규칙을 썼습니다', true");
  await press("검사"); await sleep(300);
  check("규칙 파일 경고 → 상태 줄 경고색", (await status()).startsWith("규칙 파일을 읽지 못해") && (await statusCls()).includes("warn"));
  await ev("window.__rules_warning = '', true");

  // ───────── 끌어놓기
  await ev(`window.__emit('tauri://drag-over', { position: { x: ${(await center(`${ROOT} .bk-table`)).x}, y: ${(await center(`${ROOT} .bk-table`)).y} } }), true`); await sleep(100);
  check("끌고 있는 동안 탭에 끌어놓기 표시", await ev(`document.querySelector('${ROOT}').classList.contains('drop-hot')`));
  await ev(`window.__emit('tauri://drag-leave', {}), true`); await sleep(100);
  check("끌기를 벗어나면 표시가 꺼짐", !(await ev(`document.querySelector('${ROOT}').classList.contains('drop-hot')`)));
  await drop(["C:\\work\\새도면.dwg", "C:\\work\\새BOM.xlsx"]);
  check("DWG·엑셀을 함께 끌어놓기 → 도면·ERP 둘 다", (await input()) === "C:\\work\\새도면.dwg · C:\\work\\새BOM.xlsx · ERP 1품목", await input());
  await drop(["C:\\work\\메모.txt"]);
  check("받지 않는 형식 → '[BOM 검사] 화면에서 쓸 수 없습니다'", (await status()) === "끌어놓은 메모.txt 을(를) [BOM 검사] 화면에서 쓸 수 없습니다", await status());
  await drop(["C:\\a.dxf"]);
  check("DXF 도 도면으로", (await input()).startsWith("C:\\a.dxf · "), await input());

  // ───────── 접기·도움말·열 너비
  if (!(await visible(`${ROOT} .bk-menu`))) await click(`${ROOT} .pop-btn`);
  await T.hot("h", { ctrl: true }); await sleep(200);
  check("Ctrl+H → 사라짐 · 한 줄은 그대로", !(await visible(`${ROOT} .bk-menu`)) && (await visible(`${ROOT} .bk-top`)));
  await click(`${ROOT} .pop-btn`); await sleep(150);
  check("[파일 ▾] → 뜸", await visible(`${ROOT} .bk-menu`));
  await press("?"); await sleep(150);
  check("[?] 도움말 대화 상자", (await texts(".dialog h2"))[0] === "BOM 검사 사용법");
  await esc();
  const g = await center(`${ROOT} .bk-grip`, 1);
  await drag(g.x, g.y, g.x + 70, g.y);
  check("열 너비 끌기 → 기억", Array.isArray(await ev("window.__ui.columns['bom_check.result']")) && (await ev("window.__ui.columns['bom_check.result'][1]")) > 100, JSON.stringify(await ev("window.__ui.columns")));

  // ───────── 좁은 폭·글자 크기
  await size(900, 600);
  await audit("900×600", ROOT);
  await shot("bk-02-narrow");
  await size(1360, 860);
  await T.fontScale(130);
  await audit("글자 130%", ROOT);
  await shot("bk-03-font130");
  await T.fontScale(160);
  await audit("글자 160%", ROOT);
  await size(900, 600);
  await audit("900×600 글자 160%", ROOT);
  await shot("bk-04-narrow-160");
  await T.hot("h", { ctrl: true }); await sleep(150);
  await audit("900×600 글자 160% 접힘", ROOT);
} catch (e) {
  check("시험 중 예외 없음", false, e.stack || e);
}
await T.finish();
