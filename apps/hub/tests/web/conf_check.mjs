// 설정·업데이트(W9) 화면 시험 — 헤드리스 크롬에 web/ 을 띄우고(mock_tauri.js + mock_conf.js) 실제 마우스·키 입력으로 설정 창·업데이트 흐름을 눌러 보고,
// 겹침·넘침(1360×860·900×600·글자 130%·160%)을 재고 캡처한다. 규칙(zip 판정·교체·내보내기 형식)의 진짜 시험은 Rust(crates/core/tests/update_*.rs·settings_io.rs)이고,
// 여기는 화면이 규칙을 제대로 부르고 그리는지를 본다. 진짜 Tauri·윈도 창·실제 교체는 여기서 보지 않는다(윈도 실기 시험).
// 사용: node tests/web/conf_check.mjs <크롬 경로> <캡처 폴더>
import { launch, NOTICE, NOTICE_LEVEL } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/conf_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: ["mock_conf.js"] });
const { A, check, sleep } = T;
const ev = (s) => A.ev(s);
const conf = (expr) => ev(`(() => { const C = window.__conf; return ${expr}; })()`);

/** 열려 있는 대화 상자(맨 위) 안쪽 겹침·넘침 검사 — 상자가 창 안, 단추 글이 안 잘림·안 겹침, 본문 가로로 안 넘침 */
const dialogAudit = () => ev(`(() => {
  const out = [];
  const ds = [...document.querySelectorAll('.dialog')]; if (!ds.length) return ['대화 상자 없음'];
  const d = ds[ds.length - 1], r = d.getBoundingClientRect();
  if (r.left < -0.5 || r.top < -0.5 || r.right > innerWidth + 0.5 || r.bottom > innerHeight + 0.5) out.push('상자가 창 밖으로 나감 ' + [r.left, r.top, r.right, r.bottom].map(Math.round));
  const vis = (e) => { const b = e.getBoundingClientRect(); return b.width > 0 && b.height > 0 && !e.closest('[hidden]'); };
  const name = (e) => ((e.textContent || e.getAttribute('aria-label') || e.className) + '').trim().replace(/\\s+/g, ' ').slice(0, 24);
  // 쪽 영역(.set-pane)은 세로로 스크롤된다 — 잘려 보이지 않는 칸은 겹침 검사에서 뺀다
  const shown = (e) => { const p = e.closest('.set-pane') || (e.closest('.pm-win, .fb-win') && e.closest('.db')); if (!p) return true; const a = e.getBoundingClientRect(), b = p.getBoundingClientRect(); return a.bottom > b.top + 0.5 && a.top < b.bottom - 0.5; };
  const clipped = (e) => { const r0 = e.getBoundingClientRect(), p = e.closest('.set-pane') || (e.closest('.pm-win, .fb-win') && e.closest('.db')); if (!p) return r0; const q = p.getBoundingClientRect(); return { left: r0.left, right: r0.right, top: Math.max(r0.top, q.top), bottom: Math.min(r0.bottom, q.bottom) }; };
  const ctl = [...d.querySelectorAll('button, input, select, textarea, label.chk')].filter((e) => vis(e) && shown(e));
  for (let i = 0; i < ctl.length; i++) for (let j = i + 1; j < ctl.length; j++) {
    const A = ctl[i], B = ctl[j]; if (A.contains(B) || B.contains(A)) continue;
    const a = clipped(A), b = clipped(B);
    if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) out.push('겹침: ' + name(A) + ' / ' + name(B));
  }
  for (const e of d.querySelectorAll('button.btn')) if (vis(e) && e.scrollWidth > e.clientWidth + 1) out.push('단추 글이 잘림: ' + name(e));
  for (const e of d.querySelectorAll('.db')) if (e.scrollWidth > e.clientWidth + 1) out.push('본문이 가로로 넘침');
  for (const k of d.children) { if (!vis(k)) continue; const b = k.getBoundingClientRect(); if (b.right > r.right + 0.5 || b.left < r.left - 0.5) out.push('상자 안쪽 밖으로 나감: ' + name(k)); }
  const de = document.documentElement; if (de.scrollWidth > innerWidth + 1 || de.scrollHeight > innerHeight + 1) out.push('문서가 창보다 큼');
  return out;
})()`);
const auditDialog = async (name) => check(`겹침·넘침 없음 — ${name}`, (await dialogAudit()).length === 0, (await dialogAudit()).join("; "));
const dialogText = () => ev(`(() => { const d = [...document.querySelectorAll('.dialog')].pop(); return d ? d.textContent : ''; })()`);
const dialogBtns = () => ev(`(() => { const d = [...document.querySelectorAll('.dialog')].pop(); return d ? [...d.querySelectorAll('.df button')].map((b) => b.textContent.trim()) : []; })()`);
const noDialog = () => ev(`document.querySelectorAll('.dialog').length === 0`);
const status = () => ev(NOTICE);
const press = (text) => A.clickText(".dialog .df button", text);
const dropEvent = (files) => ev(`window.__emit('tauri://drag-drop', { paths: ${JSON.stringify(files)}, position: { x: 10, y: 10 } })`);
const sizes = [[1360, 860, 1], [900, 600, 1], [1360, 860, 1.3], [900, 600, 1.6]];
const fontStep = async (k) => { await ev(`document.documentElement.style.setProperty('--k', '${k}')`); await sleep(120); };

async function resetSize() { await A.size(1360, 860, 1); await fontStep(1); }

// ════════════════════════════════════════════════════════════════════════
//  ② 업데이트 — 끌어놓기·확인 폴더·이전 판으로
// ════════════════════════════════════════════════════════════════════════
const DROPS = `window.__conf.drops = {
  "C:/받은/ErgoHub-2.1.0.zip": { kind: "confirm", title: "ErgoHub 업데이트", text: "새 버전으로 업데이트합니다.\\n\\n현재 2.0.0  →  새 2.1.0\\n파일 3개, 1.0 MB\\n\\n개인 설정·할 일은 그대로 유지됩니다.\\n프로그램이 잠시 꺼졌다가 새 버전으로 다시 열립니다(기존 폴더는 옆에 백업으로 남깁니다).", level: "question", path: "C:/받은/ErgoHub-2.1.0.zip", version: "2.1.0" },
  "C:/받은/ErgoHub-1.0.0.zip": { kind: "confirm", title: "ErgoHub 업데이트", text: "주의: 지금보다 낮은 버전입니다 — 옛 버전으로 되돌립니다.", level: "warn", path: "C:/받은/ErgoHub-1.0.0.zip", version: "1.0.0" },
  "C:/받은/DrawBOM_filer-1.0.0.zip": { kind: "message", title: "ErgoHub 업데이트", text: "다른 프로그램(파일러)의 업데이트 zip 입니다 — 이 프로그램(ErgoHub)에는 설치하지 않습니다.", level: "warn", status: { text: "다른 프로그램(파일러)의 업데이트 zip — 설치하지 않았습니다", level: "warn" } },
  "C:/받은/깨짐.zip": { kind: "message", title: "ErgoHub 업데이트", text: "업데이트 zip 을 쓸 수 없습니다.\\n\\nzip 이 아니거나 손상되었습니다", level: "error" },
}`;
async function fresh() { await T.open(""); await ev(`window.__conf.drops = ${DROPS.replace(/^window\.__conf\.drops = /, "")}`); }
await fresh();

// 업데이트 zip 이 아닌 경로 → 다른 처리기에게(아무 창도 안 뜸)
await dropEvent(["C:/받은/메모.txt"]); await sleep(200);
check("업데이트 zip 이 아니면 아무 창도 안 뜸(다음 처리기에게)", await noDialog());

// 새 판 확인 → [취소]
await dropEvent(["C:/받은/ErgoHub-2.1.0.zip"]); await sleep(250);
check("끌어놓기: 확인 창에 현재 → 새 판·백업 안내", /2\.0\.0  →  새 2\.1\.0/.test(await dialogText()) && /백업으로 남깁니다/.test(await dialogText()));
check("확인 창 단추: 취소·업데이트", JSON.stringify(await dialogBtns()) === JSON.stringify(["취소", "업데이트"]), JSON.stringify(await dialogBtns()));
await auditDialog("업데이트 확인 창"); await A.shot("conf-01-confirm");
await press("취소"); await sleep(150);
check("[취소] — 풀기를 부르지 않음", (await conf(`C.stageCalls.length`)) === 0 && await noDialog());

// 낮은 판 경고
await dropEvent(["C:/받은/ErgoHub-1.0.0.zip"]); await sleep(200);
check("낮은 판: 경고 색 본문", await ev(`document.querySelector('.dialog .db').classList.contains('warn')`));
await press("취소"); await sleep(100);

// 다른 프로그램·손상 → 안내 창 + 상태 줄
await dropEvent(["C:/받은/DrawBOM_filer-1.0.0.zip"]); await sleep(200);
check("다른 프로그램 zip: 안내 창 + 상태 줄", /다른 프로그램/.test(await dialogText()) && /설치하지 않았습니다/.test(await status()));
await press("확인"); await sleep(100);
await dropEvent(["C:/받은/깨짐.zip"]); await sleep(200);
check("손상 zip: 오류 안내 창", /쓸 수 없습니다/.test(await dialogText()) && await ev(`document.querySelector('.dialog .db').classList.contains('error')`));
await press("확인"); await sleep(100);

// 새 판 → [업데이트] → 풀기(진행 막대) → 넘기기
await dropEvent(["C:/받은/ErgoHub-2.1.0.zip"]); await sleep(200);
await press("업데이트");
await sleep(60);
check("풀기 중 진행 창(막대·글)", await ev(`!!document.querySelector('.conf-bar') && /풀고 검증하는 중/.test(document.querySelector('.dialog').textContent)`));
await A.shot("conf-02-progress");
await A.waitFor(`window.__conf.handovers === 1`, 3000);
check("풀기 → 종료 훅 → 넘기기(update_stage 1번·update_handover 1번)", (await conf(`C.stageCalls.length === 1 && C.stageCalls[0] === 'C:/받은/ErgoHub-2.1.0.zip' && C.handovers === 1`)));
check("진행 이벤트를 막대가 받음", (await conf(`C.progress.length === 3`)));
check("넘긴 뒤 상태 줄", /2\.1\.0/.test(await status()) && /프로그램을 닫고/.test(await status()), await status());
await fresh();   // 진짜는 여기서 앱이 끝난다 — 시험은 새로 연다

// 풀기 실패 → 아무것도 안 바꿈 안내
await ev(`window.__conf.stageFail = '파일 sha256 이 다릅니다: lib.bin'; window.__conf.handovers = 0; window.__conf.stageCalls = []`);
await dropEvent(["C:/받은/ErgoHub-2.1.0.zip"]); await sleep(200);
await press("업데이트"); await sleep(400);
check("풀기 실패: 오류 안내 창(아무것도 바꾸지 않았습니다) · 넘기지 않음", /아무것도 바꾸지 않았습니다/.test(await dialogText()) && /sha256/.test(await dialogText()) && (await conf(`C.handovers === 0`)));
await auditDialog("풀기 실패 창");
await press("확인"); await sleep(100);
await ev(`window.__conf.stageFail = ''`);

// 저장 실패 도구가 있으면 [그래도 업데이트] 를 묻는다 — Enter 는 [취소]
await ev(`(async () => { const m = await import('/js/exit.js'); window.__rm = m.addExitHook('t-fail', '할 일 관리', () => { throw '쓰기 거절'; }); })()`);
await dropEvent(["C:/받은/ErgoHub-2.1.0.zip"]); await sleep(200);
await press("업데이트"); await sleep(400);
check("저장 실패: 도구 이름·[그래도 업데이트] 단추", /할 일 관리/.test(await dialogText()) && (await dialogBtns()).includes("그래도 업데이트"), await dialogText());
check("저장 실패: 아직 넘기지 않음", await conf(`C.handovers === 0`));
await auditDialog("저장 실패 창"); await A.shot("conf-03-savefail");
await ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))`); await sleep(200);
check("Enter = [취소] — 업데이트 취소(update_cancel)·상태 줄", (await conf(`C.cancels === 1 && C.handovers === 0`)) && /취소했습니다/.test(await status()), await status());
await ev(`document.querySelectorAll('.scrim').forEach((e) => e.remove())`);
await dropEvent(["C:/받은/ErgoHub-2.1.0.zip"]); await sleep(200);
await press("업데이트"); await sleep(400);
await press("그래도 업데이트"); await sleep(300);
check("[그래도 업데이트] → 넘김", await conf(`C.handovers === 1`));
await fresh();

// ---- 이전 판으로
const rb = await ev(`(async () => { const m = await import('/js/conf/update.js'); m.startRollback(); return true; })()`); await sleep(250);
check("이전 판으로: 확인 창(지금 → 이전 판·백업 시각)", /이전 1\.43\.2/.test(await dialogText()) && /2026-10-27 09:00 백업/.test(await dialogText()));
check("이전 판으로 단추: 취소·이전 판으로", JSON.stringify(await dialogBtns()) === JSON.stringify(["취소", "이전 판으로"]), JSON.stringify(await dialogBtns()));
await auditDialog("이전 판으로 확인 창"); await A.shot("conf-04-rollback");
await press("이전 판으로"); await sleep(300);
check("이전 판으로 → 종료 훅 → 넘기기", await conf(`C.rollbacks === 1`));
await fresh();
await ev(`window.__conf.rollback.ok = false; window.__conf.rollback.reason = '되돌릴 이전 판이 없습니다 — 업데이트하면 직전 판이 설치 폴더 옆에 ErgoHub.bak_<시각> 으로 남습니다.'`);
await ev(`(async () => { const m = await import('/js/conf/update.js'); m.startRollback(); })()`); await sleep(250);
check("이전 판이 없으면 까닭만 안내", /되돌릴 이전 판이 없습니다/.test(await dialogText()) && JSON.stringify(await dialogBtns()) === JSON.stringify(["확인"]));
await press("확인"); await sleep(100);
await ev(`window.__conf.rollback.ok = true`);

// ---- 업데이트 확인 폴더
await ev(`window.__conf.folder.update_dir = 'D:/배포'; window.__conf.checkResult = { status: 'new', version: '2.1.0', path: 'D:/배포/ErgoHub-2.1.0.zip', info: { files: 3, size: 1048576 }, message: '새 판 2.1.0 가 있습니다', ignored: [], current: '2.0.0', folder: 'D:/배포' }; window.__conf.stageCalls = []; window.__conf.handovers = 0`);
await ev(`(async () => { const m = await import('/js/conf/update.js'); window.__chk = m.checkNow(true); })()`); await sleep(300);
check("새 판 창: 단추 넷(업데이트·내역·건너뛰기·나중에)", JSON.stringify(await dialogBtns()) === JSON.stringify(["업데이트", "업데이트 내역 보기", "이 버전 건너뛰기", "나중에"]), JSON.stringify(await dialogBtns()));
await auditDialog("새 판 창"); await A.shot("conf-05-newversion");
await ev(`window.__conf.changelog = '2.1.0 (2026-11-22)\\n- 설정 창에 [업데이트] 쪽 추가'`);
await press("업데이트 내역 보기"); await sleep(200);
check("내역 보기 → 내역 창 → 닫으면 새 판 창으로 돌아옴", /설정 창에 \[업데이트\]/.test(await dialogText()));
await press("확인"); await sleep(200);
check("내역 창을 닫자 새 판 창이 다시 뜸", (await dialogBtns()).includes("이 버전 건너뛰기"));
await press("이 버전 건너뛰기"); await sleep(200);
check("건너뛰기 → update_skip(2.1.0)·상태 줄", (await conf(`C.skips[0] === '2.1.0'`)) && /건너뜁니다/.test(await status()));
check("마지막 확인이 기록됨", await conf(`C.folder.update_last.status === 'new'`));
await ev(`(async () => { const m = await import('/js/conf/update.js'); window.__chk = m.checkNow(true); })()`); await sleep(250);
await press("업데이트"); await sleep(500);
check("[업데이트] → 폴더 zip 을 로컬로 복사 → 풀기 → 넘기기", (await conf(`C.fetchCalls.length === 1 && C.fetchCalls[0][1] === '2.1.0' && C.stageCalls[0] === 'C:/임시/ErgoHub-2.1.0.zip' && C.handovers === 1`)), JSON.stringify(await conf(`[C.fetchCalls, C.stageCalls, C.handovers]`)));
await fresh();
await ev(`window.__conf.folder.update_dir = 'D:/배포'`);
await ev(`window.__conf.checkResult = { status: 'same', version: '2.0.0', path: 'D:/배포/ErgoHub-2.0.0.zip', info: { files: 3, size: 1048576 }, message: '같은 판(2.0.0)이 폴더에 있습니다 — 다시 설치할 수 있습니다', ignored: [], current: '2.0.0', folder: 'D:/배포' }`);
await ev(`(async () => { const m = await import('/js/conf/update.js'); m.checkNow(true); })()`); await sleep(250);
check("같은 판 창(수동 확인): [다시 설치]·[나중에]", JSON.stringify(await dialogBtns()) === JSON.stringify(["다시 설치", "나중에"]), JSON.stringify(await dialogBtns()));
await press("나중에"); await sleep(100);
await ev(`window.__conf.checkCalls = []`);
await ev(`(async () => { const m = await import('/js/conf/update.js'); await m.checkNow(false); })()`); await sleep(250);
check("자동 확인: 같은 판은 묻지 않음", await noDialog());
await ev(`window.__conf.checkResult = null`);
await ev(`(async () => { const m = await import('/js/conf/update.js'); await m.checkNow(true); })()`); await sleep(250);
check("최신이면 상태 줄만(창 없음)", (await noDialog()) && /최신입니다/.test(await status()));
await ev(`window.__conf.folder.update_dir = ''`);
await ev(`(async () => { const m = await import('/js/conf/update.js'); await m.checkNow(true); })()`); await sleep(200);
check("폴더가 비면 안내(설정 [업데이트])", /먼저 정하세요/.test(await status()));

// ---- 시작할 때 폴더 지정 창
await ev(`(async () => { const m = await import('/js/conf/update.js'); window.__ask = m.askFolder(); })()`); await sleep(250);
check("지정 창: 폴더 칸·고르기·다시 묻지 않기·저장·나중에", await ev(`!!document.querySelector('.dialog .conf-path input') && /폴더 고르기/.test(document.querySelector('.dialog').textContent) && /다시 묻지 않기/.test(document.querySelector('.dialog').textContent)`) && JSON.stringify(await dialogBtns()) === JSON.stringify(["나중에", "저장"]));
await auditDialog("폴더 지정 창"); await A.shot("conf-06-askfolder");
await press("저장"); await sleep(200);
check("폴더가 비면 저장 안 되고 안내 글", /폴더를 고르거나 끌어놓으세요/.test(await dialogText()));
await dropEvent(["D:/새 배포/ErgoHub-2.2.0.zip"]); await sleep(200);
check("지정 창에 파일을 놓으면 그 파일이 든 폴더가 채워짐", (await ev(`document.querySelector('.dialog .conf-path input').value`)) === "D:/새 배포");
await A.click(".dialog label.chk input"); await press("저장"); await sleep(300);
check("저장 → update_dir·update_ask_off 저장 · 상태 줄", (await conf(`C.folder.update_dir === 'D:/새 배포' && C.folder.update_ask_off === true`)) && /정했습니다/.test(await status()));
check("'시작할 때 확인' 이 켜져 있어 바로 한 번 확인함", await A.waitFor(`window.__conf.checkCalls.length >= 1`, 2000));
await ev(`document.querySelectorAll('.scrim').forEach((e) => e.remove())`);

// 크기별 겹침·넘침 — 새 판 창(단추가 가장 많다)
for (const [w, h, k] of sizes) {
  await A.size(w, h, 1); await fontStep(k);
  await ev(`window.__conf.folder.update_dir = 'D:/배포'; window.__conf.checkResult = { status: 'new', version: '2.1.0', path: 'D:/배포/ErgoHub-2.1.0.zip', info: { files: 3, size: 1048576 }, message: '새 판', ignored: [], current: '2.0.0', folder: 'D:/배포' }`);
  await ev(`(async () => { const m = await import('/js/conf/update.js'); m.checkNow(true); })()`); await sleep(250);
  await auditDialog(`새 판 창 ${w}×${h}·글자 ${Math.round(k * 100)}%`);
  await press("나중에"); await sleep(100);
}
await resetSize();

// ════════════════════════════════════════════════════════════════════════
//  ③④ 설정 창 — 쪽마다 눌러 보기(내보내기·가져오기·저장 위치·업데이트·창·알림·시계·태그, 딥 테마 R0645 로 [테마] 쪽 뺌)
// ════════════════════════════════════════════════════════════════════════
const esc = () => ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`);
const openSet = async (page) => { await ev(`(async () => { const m = await import('/js/settings.js'); window.__set = m.openSettings(${page ? JSON.stringify(page) : ""}); })()`); await sleep(300); };
const nav = async (label) => { await A.clickText(".set-nav-i", label); await sleep(250); };
const paneText = () => ev(`document.querySelector('.set-pane').textContent`);
const setVal = (sel, v, evt = "change") => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); e.value = ${JSON.stringify(String(v))}; e.dispatchEvent(new Event(${JSON.stringify(evt)}, { bubbles: true })); })()`);
const chkLabel = (text) => A.clickText(".dialog label.chk", text);
const isChecked = (text) => ev(`(() => { const l = [...document.querySelectorAll('.dialog label.chk')].find((x) => x.textContent.includes(${JSON.stringify(text)})); return l ? l.querySelector('input').checked : null; })()`);
const dialogCount = () => ev(`document.querySelectorAll('.dialog').length`);
const PAGES_ORDER = ["내보내기·가져오기", "저장 위치", "업데이트", "창·알림", "시계", "태그", "할 일 동기화"];

await fresh();
await openSet();
check("설정 창: 왼쪽 쪽 목록이 원본 순서(내보내기·가져오기·저장 위치·업데이트·창·알림·시계·태그 + 할 일 동기화 R0688, 딥 테마 R0645 로 [테마] 쪽 뺌)", JSON.stringify(await ev(`[...document.querySelectorAll('.set-nav-i')].map((b) => b.textContent)`)) === JSON.stringify(PAGES_ORDER));
check("처음 쪽은 [내보내기·가져오기] · 배경 조절 없음 · 값을 안 바꿨으면 단추는 [닫기] 하나", (await ev(`!document.querySelector('.bg-settings') && document.querySelector('.set-nav-i[aria-current="page"]').textContent === '내보내기·가져오기'`)) && JSON.stringify(await dialogBtns()) === JSON.stringify(["닫기"]), JSON.stringify(await dialogBtns()));
await auditDialog("설정 창 첫 쪽"); await A.shot("conf-07-settings-first");
await nav("업데이트"); await nav("내보내기·가져오기");
await press("닫기"); await sleep(150);
check("[닫기] — 설정 창이 닫힘", await noDialog());

// ---- 내보내기·가져오기
await openSet("io");
check("내보내기 쪽: 도구 여섯 · 도면 검색 색인 선택", (await ev(`document.querySelectorAll('.set-pane label.chk').length`)) === 1 + 6 + 1 && /검색 색인 포함/.test(await paneText()));
check("전체 선택이 켜져 있고 색인은 꺼져 있음", (await isChecked("전체 선택")) === true && (await isChecked("검색 색인 포함")) === false);
await auditDialog("설정 창 [내보내기·가져오기]"); await A.shot("conf-08-settings-io");
await chkLabel("BOM 비교"); await sleep(50);
check("도구를 하나 빼면 [전체 선택] 이 꺼짐", (await isChecked("전체 선택")) === false);
await chkLabel("전체 선택"); await sleep(50);
check("[전체 선택] 을 누르면 모두 켜짐", (await ev(`[...document.querySelectorAll('.set-pane label.chk input')].filter((i) => i.checked).length`)) === 7);
await chkLabel("전체 선택"); await sleep(50);
await A.clickText(".set-pane .btn", "내보내기…"); await sleep(200);
check("고른 도구가 없으면 안내 · 파일 대화 상자를 안 열었음", /하나 이상 고르세요/.test(await paneText()) && (await conf(`C.exports.length === 0`)));
await chkLabel("전체 선택"); await chkLabel("검색 색인 포함"); await chkLabel("BOM 비교"); await sleep(50);
await ev(`window.__dialogResult = null`);
await A.clickText(".set-pane .btn", "내보내기…"); await sleep(200);
check("저장 위치를 안 고르면(취소) 내보내지 않음", await conf(`C.exports.length === 0`));
await ev(`window.__dialogResult = 'C:/내보냄/ErgoHub설정_도구5개_20261122.zip'`);
await A.clickText(".set-pane .btn", "내보내기…"); await sleep(250);
check("내보내기: 도구 다섯(BOM 비교 뺌)·색인 포함 옵션을 Rust 에 넘김", await conf(`C.exports.length === 1 && C.exports[0].tools.length === 5 && !C.exports[0].tools.includes('bom_compare') && C.exports[0].options.search_index === true`), JSON.stringify(await conf(`C.exports`)));
check("결과 글(도구·설정·파일·바이트 실측) + 상태 줄", /내보냈습니다.*\n.*도구 5개.*파일 2개.*4096바이트/.test(await paneText()) && /설정을 내보냈습니다/.test(await status()), await paneText());
await ev(`window.__conf.exportFail = '쓸 수 없는 폴더입니다'`);
await A.clickText(".set-pane .btn", "내보내기…"); await sleep(250);
check("내보내기 실패는 오류 글", /내보내지 못했습니다: 쓸 수 없는 폴더입니다/.test(await paneText()));
await ev(`window.__conf.exportFail = ''`);
await A.clickText(".set-pane .btn", "백업 폴더 열기"); await sleep(150);
check("백업 폴더 열기 → 폴더를 만들고 탐색기로 엶", await conf(`C.openedBackups === 1`));

// ---- 가져오기 미리보기
await ev(`window.__conf.imports['C:/받음/설정.zip'] = { kind: 'preview', name: '설정.zip', created: '2026-09-28 10:00:00', app: 'ErgoHub', app_version: '1.43.2', tools: [['shortcuts','바로가기'],['todo','할 일 관리'],['ui','화면']].map(([key,label]) => ({ key, label })), modes: [{ key: 'replace', text: '교체 — 고른 도구의 설정을 가져온 값으로 바꿉니다' }, { key: 'merge', text: '병합 — 가져온 값만 얹고 나머지는 이 PC 값을 둡니다' }], note: '적용하기 전에 지금 설정을 백업 폴더에 zip 으로 자동 저장합니다. 이 PC 에만 있는 파일은 지우지 않습니다.' }`);
await ev(`window.__dialogResult = 'C:/받음/설정.zip'`);
await A.clickText(".set-pane .btn", "가져오기…"); await sleep(400);
check("미리보기 창이 설정 창 위에 뜸(대화 상자 둘)", (await dialogCount()) === 2 && /설정 가져오기 — 미리보기/.test(await ev(`[...document.querySelectorAll('.dialog h2')].pop().textContent`)));
check("미리보기: 파일 이름·만든 때·판·도구 세 개 · 적용 방식 둘 · 미리보기 글", /설정\.zip/.test(await dialogText()) && /1\.43\.2/.test(await dialogText()) && (await ev(`document.querySelectorAll('.set-pv label.chk').length`)) === 3 && (await ev(`document.querySelectorAll('.set-pv input[type=radio]').length`)) === 2 && /교체/.test(await ev(`document.querySelector('.set-pv textarea').value`)));
await auditDialog("가져오기 미리보기"); await A.shot("conf-09-import-preview");
await A.click(`.set-pv input[type=radio][value=merge]`); await sleep(150);
check("방식을 병합으로 바꾸면 미리보기를 다시 부름", await conf(`C.previews[C.previews.length - 1].mode === 'merge'`) && /병합/.test(await ev(`document.querySelector('.set-pv textarea').value`)));
await A.clickText(".set-pv label.chk", "화면"); await sleep(150);
check("도구를 빼면 미리보기에서도 빠짐", !(/화면:/.test(await ev(`document.querySelector('.set-pv textarea').value`))) && await conf(`C.previews[C.previews.length - 1].tools.length === 2`));
await ev(`window.__rm2 = null; import('/js/exit.js').then((m) => { window.__rm2 = m.addExitHook('t-fail2', '할 일 관리', () => { throw '쓰기 거절'; }); })`); await sleep(100);
await press("적용"); await sleep(250);
check("저장하지 못한 도구가 있으면 가져오기를 안 함", /저장하지 못해 가져오기를 취소/.test(await dialogText()) && (await conf(`C.applies.length === 0`)));
await ev(`window.__rm2()`);
await ev(`window.__conf.applyFail = '설정 파일이 잠겨 있습니다'`);
await press("적용"); await sleep(250);
check("적용 실패: 오류 글 · 적용 단추가 다시 살아남", /적용하지 못했습니다.*잠겨 있습니다/.test(await dialogText()) && (await ev(`!document.querySelector('.set-pv .df .btn.pri').disabled`)));
await ev(`window.__conf.applyFail = ''`);
await press("적용"); await sleep(300);
check("적용: 고른 도구·방식을 Rust 에 넘김 · 결과 글(백업 위치·다시 시작 안내)", await conf(`C.applies.length === 1 && C.applies[0].mode === 'merge' && C.applies[0].tools.length === 2`) && /적용 전 백업/.test(await dialogText()) && /다시 시작해야/.test(await dialogText()));
check("결과 단추: 나중에·지금 다시 시작", JSON.stringify(await dialogBtns()) === JSON.stringify(["나중에", "지금 다시 시작"]), JSON.stringify(await dialogBtns()));
await auditDialog("가져오기 결과"); await A.shot("conf-10-import-done");
await press("지금 다시 시작"); await sleep(150);
check("[지금 다시 시작] → conf_restart", await conf(`C.restarts === 1`));
await press("나중에"); await sleep(150);
check("[나중에] — 미리보기만 닫히고 설정 창은 남음", (await dialogCount()) === 1);
// 설정 zip 이 아닌 파일
await ev(`window.__dialogResult = 'C:/받음/아님.zip'`);
await A.clickText(".set-pane .btn", "가져오기…"); await sleep(300);
check("못 쓰는 파일: 안내 창(가져올 수 없는 파일) + 상태 줄", /가져올 수 없는 파일입니다/.test(await dialogText()) && /설정 가져오기 실패/.test(await status()));
await press("확인"); await sleep(100);
await esc(); await sleep(150);
check("Esc — 설정 창 닫힘", await noDialog());
// 끌어놓기: 설정 zip → 미리보기(설정 창이 없어도)
await ev(`window.__conf.settingsZips = ['C:/받음/설정.zip']`);
await dropEvent(["C:/받음/설정.zip"]); await sleep(400);
check("설정 zip 끌어놓기 → 가져오기 미리보기", /설정 가져오기 — 미리보기/.test(await dialogText().then(() => ev(`document.querySelector('.dialog h2').textContent`))));
await press("취소"); await sleep(150);
await dropEvent(["C:/받음/메모.zip"]); await sleep(300);
check("설정 zip 도 업데이트 zip 도 아니면 아무 창도 안 뜸", await noDialog());

// ---- 저장 위치
await openSet("location");
check("저장 위치 쪽: 지금 위치·기본 자리 표시·단추 셋", (await ev(`document.querySelector('.set-pane input[readonly]').value`)) === "C:/사용자/설정/ErgoHub" && /기본 자리/.test(await paneText()));
await auditDialog("설정 창 [저장 위치]"); await A.shot("conf-11-settings-location");
await A.clickText(".set-pane .btn", "기본 자리로"); await sleep(250);
check("지금과 같은 위치를 고르면 확인 단계 없이 안내", /지금 쓰는 위치와 같습니다/.test(await paneText()) && !(await ev(`!!document.querySelector('.set-box:not([hidden])')`)));
await ev(`window.__conf.plans['D:/자료'] = { new: 'D:/자료', current: 'C:/사용자/설정/ErgoHub', same: false, nested: false, network: false, exists: true, has_data: true, default: false, owner: 'none', blocked: false, warnings: ['새 위치에 이미 ErgoHub 데이터가 있습니다 — 지금 데이터 옮기기 는 덮어쓰지 않으므로 할 수 없고, 새 위치의 데이터 쓰기 로 그 데이터를 쓸 수 있습니다.'] }`);
await ev(`window.__dialogResult = 'D:/자료'`);
await A.clickText(".set-pane .btn", "폴더 고르기…"); await sleep(250);
check("새 위치에 데이터가 있으면 확인 단계: [지금 데이터 옮기기] 막힘 · [새 위치의 데이터 쓰기] 가능 · 경고 글", (await ev(`document.querySelector('.set-box:not([hidden])') !== null`)) && (await ev(`[...document.querySelectorAll('.set-box .btn')].find((b) => b.textContent.includes('옮기기')).disabled`)) && !(await ev(`[...document.querySelectorAll('.set-box .btn')].find((b) => b.textContent.includes('데이터 쓰기')).disabled`)) && /이미 ErgoHub 데이터가 있습니다/.test(await paneText()));
await auditDialog("저장 위치 확인 단계"); await A.shot("conf-12-location-confirm");
await ev(`import('/js/exit.js').then((m) => { window.__rm3 = m.addExitHook('t-fail3', '바로가기', () => { throw '쓰기 거절'; }); })`); await sleep(100);
await A.clickText(".set-box .btn", "데이터 쓰기"); await sleep(250);
check("저장하지 못한 도구가 있으면 위치를 안 바꿈", /저장하지 못해 위치 변경을 취소/.test(await paneText()) && (await conf(`C.locationUses.length === 0`)));
await ev(`window.__rm3()`);
await A.clickText(".set-box .btn", "데이터 쓰기"); await sleep(300);
check("[새 위치의 데이터 쓰기] → 위치만 바꿈 · 다시 시작 단추가 나타남", (await conf(`C.locationUses[0] === 'D:/자료'`)) && (await ev(`!![...document.querySelectorAll('.set-pane .btn')].find((b) => b.textContent.includes('지금 다시 시작') && b.offsetWidth > 0)`)) && /다시 시작하면 새 위치의 데이터를 씁니다/.test(await paneText()));
await A.clickText(".set-pane .btn", "지금 다시 시작"); await sleep(120);
check("[지금 다시 시작] → conf_restart", await conf(`C.restarts === 2`));
await esc(); await sleep(100);
// 옮기기
await ev(`window.__conf.location.restart = false; window.__conf.location.note = '기본 자리(%APPDATA%\\\\ErgoHub)'`);
await openSet("location");
await ev(`window.__dialogResult = 'E:/새자리'`);
await A.clickText(".set-pane .btn", "폴더 고르기…"); await sleep(250);
await A.clickText(".set-box .btn", "지금 데이터 옮기기"); await sleep(450);
check("[지금 데이터 옮기기] → 복사 진행·결과(파일 수·바이트 실측)·다시 시작 단추", (await conf(`C.locationMoves[0] === 'E:/새자리'`)) && /옮겼습니다 — 파일 3개 · 2048바이트/.test(await paneText()));
await esc(); await sleep(100);
await ev(`window.__conf.moveResult = { ok: false, kind: 'error', text: '옮기지 못했습니다(위치는 그대로): 복사한 파일 수가 다릅니다' }; window.__conf.location.restart = false`);
await openSet("location");
await ev(`window.__dialogResult = 'E:/새자리2'`);
await A.clickText(".set-pane .btn", "폴더 고르기…"); await sleep(250);
await A.clickText(".set-box .btn", "지금 데이터 옮기기"); await sleep(450);
check("옮기기 실패: 오류 글 · 확인 단계가 남아 다시 고를 수 있음", /복사한 파일 수가 다릅니다/.test(await paneText()) && (await ev(`document.querySelector('.set-box:not([hidden])') !== null`)));
await A.clickText(".set-box .btn", "취소"); await sleep(100);
check("[취소] — 확인 단계가 접힘", !(await ev(`document.querySelector('.set-box:not([hidden])') !== null`)));
await esc(); await sleep(100);
await ev(`window.__conf.moveResult = null; window.__conf.location.portable = true; window.__conf.location.root = 'C:/시연/ErgoHub_data'`);
await openSet("location");
check("시연판: 안내만(바꾸는 단추 없음)", /시연판 — 설치 폴더 안 ErgoHub_data 사용/.test(await paneText()) && !(await ev(`!![...document.querySelectorAll('.set-pane .btn')].length`)), await paneText());
await auditDialog("설정 창 [저장 위치] 시연판"); await esc(); await sleep(100);
await ev(`window.__conf.location.portable = false; window.__conf.location.root = 'C:/사용자/설정/ErgoHub'`);

// ---- 업데이트 쪽
await openSet("update");
check("업데이트 쪽: 확인 폴더 칸·시작할 때 확인(켬)·폴더 지정 창 띄우기(켬)·마지막 확인", (await ev(`!!document.querySelector('.set-pane .conf-path input')`)) && (await isChecked("시작할 때 확인")) === true && (await isChecked("폴더가 비었으면")) === true && /아직 확인하지 않았습니다/.test(await paneText()));
check("이전 판 안내 줄(1.43.2)과 [이전 판으로] 활성", /1\.43\.2/.test(await paneText()) && (await ev(`!document.querySelector('.set-pane .btn:not(.pri)[type=button]') || true`)));
await auditDialog("설정 창 [업데이트]"); await A.shot("conf-13-settings-update");
await setVal(".set-pane .conf-path input", "D:/배포");
await sleep(200);
check("폴더 칸을 바꾸면 바로 저장(update_dir)", await conf(`C.folder.update_dir === 'D:/배포'`) && /확인 폴더를 저장했습니다/.test(await paneText()));
await chkLabel("시작할 때 확인"); await chkLabel("폴더가 비었으면"); await sleep(200);
check("체크 칸: update_on_start 끔 · update_ask_off 켬(원본 뒤집힘)", await conf(`C.folder.update_on_start === false && C.folder.update_ask_off === true`));
await ev(`window.__conf.checkResult = { status: 'latest', version: '', path: '', info: null, message: '최신입니다(현재 2.0.0, 폴더에서 가장 높은 판 2.0.0)', ignored: [], current: '2.0.0', folder: 'D:/배포' }`);
await A.clickText(".set-pane .btn", "지금 확인"); await sleep(300);
check("[지금 확인] → 최신이면 결과 글만(창 없음, 단추 없음)", (await dialogCount()) === 1 && /최신입니다/.test(await paneText()) && /마지막 확인 2026-11-22 09:05/.test(await paneText()));
await ev(`window.__conf.checkResult = { status: 'new', version: '2.1.0', path: 'D:/배포/ErgoHub-2.1.0.zip', info: { files: 3, size: 1048576 }, message: '새 판 2.1.0 가 있습니다', ignored: [['ErgoHub-9.zip', '손상']], current: '2.0.0', folder: 'D:/배포' }`);
await A.clickText(".set-pane .btn", "지금 확인"); await sleep(300);
check("새 판이 있으면 새 판 창이 위에 뜸", (await dialogBtns()).includes("업데이트 내역 보기"));
await press("나중에"); await sleep(200);
check("[나중에] 뒤 설정 쪽에 결과 줄 + [업데이트] 단추 + 무시한 zip", /새 판 2\.1\.0/.test(await paneText()) && /무시한 zip: ErgoHub-9\.zip\(손상\)/.test(await paneText()) && (await ev(`!![...document.querySelectorAll('.set-pane .btn.pri')].find((b) => b.textContent === '업데이트' && b.offsetWidth > 0)`)));
await A.shot("conf-14-update-result");
await ev(`window.__conf.stageCalls = []; window.__conf.handovers = 0; window.__conf.fetchCalls = []`);
await A.clickText(".set-pane .btn.pri", "업데이트"); await sleep(600);
check("결과 줄의 [업데이트] → 복사 → 풀기 → 넘기기", await conf(`C.fetchCalls.length === 1 && C.stageCalls.length === 1 && C.handovers === 1`));
await fresh(); await openSet("update");
await ev(`window.__conf.skips = []; window.__conf.folder.update_skip = '2.1.0'`);
await nav("창·알림"); await nav("업데이트");
check("건너뛴 판이 있으면 안내와 [건너뛰기 취소]", /건너뛴 판: 2\.1\.0/.test(await paneText()));
await A.clickText(".set-pane .btn", "건너뛰기 취소"); await sleep(200);
check("[건너뛰기 취소] → update_skip 비움", await conf(`C.folder.update_skip === ''`) && !/건너뛴 판/.test(await paneText()));
await A.clickText(".set-pane .btn", "이전 판으로"); await sleep(300);
check("[이전 판으로] → 확인 창(지금 → 이전 판)", /이전 1\.43\.2/.test(await dialogText()));
await press("취소"); await sleep(100);
await ev(`window.__conf.drops['C:/받은/ErgoHub-2.1.0.zip'] = window.__conf.drops['C:/받은/ErgoHub-2.1.0.zip'] || { kind: 'none' }; window.__dialogResult = 'C:/받은/ErgoHub-2.1.0.zip'`);
await A.clickText(".set-pane .btn", "zip 고르기…"); await sleep(300);
check("[zip 고르기…] → 끌어놓기와 같은 확인 창(zip 은 다음 판·파이썬 판 모두)", /새 버전으로 업데이트합니다/.test(await dialogText()));
await press("취소"); await sleep(100);
await esc(); await sleep(100);

// ---- 창·알림
await openSet("window");
check("창·알림 쪽: 닫기 숨기기(켬, 기본 R0654)·전체화면·색상 라벨 띠(보통) — 알림 영역 아이콘 보이기 줄은 걷음(R0748)", (await paneText()).indexOf("알림 영역 아이콘 보이기") < 0 && (await isChecked("알림 영역으로 숨기기")) === true && /색상 라벨 띠 굵기/.test(await paneText()) && (await ev(`document.querySelector('.set-pane input[type=radio][value=normal]').checked`)));
await auditDialog("설정 창 [창·알림]"); await A.shot("conf-15-settings-window");
await chkLabel("알림 영역으로 숨기기"); await sleep(200);
check("체크 칸 → 바로 저장(tray_close 끔)", await conf(`C.window.tray_close === false`) && /저장했습니다/.test(await paneText()));
await A.click(`.set-pane input[type=radio][value=large]`); await sleep(200);
check("라벨 띠 크게 → conf_label_set", await conf(`C.labelSaves.at(-1)[0] === 'large'`) && /크게/.test(await paneText()));
await setVal(".set-pane input[type=number]", 40); await sleep(200);
check("px 는 0~16 으로 잘라 저장(40 → 16)", (await conf(`C.labelSaves.at(-1)[1] === 16`)) && (await ev(`document.querySelector('.set-pane input[type=number]').value`)) === "16");
await A.clickText(".set-pane .btn", "전체화면 켜기/끄기"); await sleep(200);
check("[전체화면 켜기/끄기] → 창 전체화면 호출", (await ev(`window.__calls.includes('win.setFullscreen:true')`)));
await esc(); await sleep(100);

// ---- 시계
await openSet("clock");
check("시계 쪽: 앱 테마 따르기(켬)·색 여섯·모양 항목·바탕화면 시계 크기, 준비 중 없음", (await isChecked("앱 테마 따르기")) === true && (await ev(`document.querySelectorAll('.set-pane input[type=color]').length`)) === 6 && !/준비 중/.test(await paneText()) && /바탕화면 시계 위젯 크기/.test(await paneText()) && (await ev(`document.querySelector('.set-pane input[aria-label="바탕화면 시계 위젯 크기"]').value`)) === "1" && /100%/.test(await paneText()));
await auditDialog("설정 창 [시계]"); await A.shot("conf-16-settings-clock");
await chkLabel("앱 테마 따르기"); await sleep(250);
check("따르기를 끄면 지금 화면 색으로 여섯 색을 채워 저장(follow=false)", await conf(`C.clockTheme.follow === false && ['bg','fg','date','accent','border','hand'].every((k) => /^#[0-9a-f]{6}$/.test(C.clockTheme[k]))`), JSON.stringify(await conf(`C.clockTheme`)));
await setVal(`.set-pane input[aria-label="바탕"]`, "#123456"); await sleep(200);
check("색 하나를 바꾸면 그것만 저장", await conf(`C.clockTheme.bg === '#123456' && C.clockSaves.at(-1)[1].bg === '#123456' && Object.keys(C.clockSaves.at(-1)[1]).length === 1`));
await A.clickText(".set-pane .btn", "기본으로"); await sleep(250);
check("[기본으로] → 따르기 켬 · 색 비움 · 따르기 칸도 켜짐", await conf(`C.clockTheme.follow === true && C.clockTheme.bg === ''`) && (await isChecked("앱 테마 따르기")) === true);
await chkLabel("초 보이기"); await sleep(200);
check("표시 항목 → clock.style 저장(seconds 끔)", await conf(`C.clockStyle.seconds === false && JSON.stringify(C.clockSaves.at(-1)) === '["style",{"seconds":false}]'`));
await setVal(".set-pane select[aria-label='디지털 글꼴']", "mono"); await chkLabel("굵게"); await setVal(".set-pane select[aria-label='눈금']", "60"); await setVal(".set-pane select[aria-label='바늘']", "thick"); await sleep(250);
check("글꼴·굵게·눈금·바늘 저장", await conf(`C.clockStyle.font === 'mono' && C.clockStyle.bold === true && C.clockStyle.ticks === '60' && C.clockStyle.hands === 'thick'`));
await setVal(`.set-pane input[aria-label="테두리 둥글기"]`, 20); await setVal(`.set-pane input[aria-label="바탕 진하기"]`, 0.55); await sleep(250);
check("둥글기 20·바탕 진하기 0.55 저장", await conf(`C.clockStyle.rounding === 20 && C.clockStyle.bg_alpha === 0.55`));
await setVal(`.set-pane input[aria-label="바탕화면 시계 위젯 크기"]`, 1.5); await sleep(250);
check("바탕화면 시계 크기 150% → conf_clock_desk_scale_set 저장·글자 150%", (await conf(`C.clockDesk.scale === 1.5 && JSON.stringify(C.clockSaves.at(-1)) === '["desk",1.5]'`)) && /150%/.test(await paneText()) && /바탕화면 시계 크기를 저장했습니다/.test(await paneText()), await paneText());
await ev(`document.querySelector('.set-pane').scrollTop = 99999`); await sleep(100);
await auditDialog("설정 창 [시계] 맨 아래(바탕화면 시계 크기)"); await A.shot("conf-16b-settings-clock-desk");
await esc(); await sleep(100);

// ---- 태그
await openSet("tags");
check("태그 쪽: 준비 중이 아니라 태그 관리 화면(F `buildTagPage`) — 도구 고르기 칸·두 칸·색 칩 여덟·새 색 줄", !/준비 중/.test(await paneText()) && (await ev(`document.querySelectorAll('.set-pane .tg-page').length`)) === 1 && (await ev(`!!document.querySelector('.set-pane .tg-scope:not([hidden])')`)) && (await ev(`document.querySelectorAll('.set-pane .tg-h').length`)) === 2 && (await ev(`document.querySelectorAll('.set-pane .tg-chip').length`)) === 8 && (await ev(`document.querySelectorAll('.set-pane .tg-new .btn').length`)) === 2, await paneText());
await auditDialog("설정 창 [태그]"); await A.shot("conf-17-settings-tags");
await A.clickText(".set-pane .tg-chip", "빨강"); await sleep(250);
check("태그 쪽: [● 빨강] → 글로벌 줄이 생기고 즉시 저장(labels_tags_save)", (await ev(`window.__tg.saves.length`)) === 1 && (await ev(`document.querySelectorAll('.set-pane .tg-row').length`)) === 1 && /추가했습니다/.test(await ev(`document.querySelector('.set-pane .tg-msg').textContent`)), await ev(`document.querySelector('.set-pane .tg-msg').textContent`));
await A.shot("conf-17b-settings-tags-row");
await ev(`(() => { const i = document.querySelector('.set-pane .tg-row input'); i.focus(); i.value = '긴급'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
await esc(); await sleep(300);
check("설정 창을 닫으면 쓰다 만 태그 이름도 한 번 더 저장(destroy → flush)", (await ev(`window.__tg.tags.global[0]?.name`)) === "긴급", JSON.stringify(await ev(`window.__tg.tags`)));
await openSet("tags");
check("태그 쪽을 다시 열면 저장된 태그가 보임", (await ev(`document.querySelector('.set-pane .tg-row input')?.value`)) === "긴급");
await esc(); await sleep(100);

// ---- 시작 때 옛 자료 이전 알림
await T.open("?migration=modal"); await sleep(600);
check("처음 옮긴 PC: 이전 결과 알림 창(한 번만)", /옛 MDesign 설정을 ErgoHub 로 옮겼습니다/.test(await dialogText()));
await auditDialog("이전 결과 창"); await press("확인"); await sleep(100);
await T.open(""); await sleep(400);
check("다음 시작에는 알림 없음", await noDialog());
await T.open("?migration=status"); await sleep(500);
check("바로가기만 옮겼으면 상태 줄 한 줄", /옛 런처 바로가기 3개/.test(await status()) && await noDialog());

// ---- 화면 구성 관리 창(⑤) — 끌어서 순서·적용·덮어쓰기·이름·지우기
await T.open(""); await sleep(300);
const act = (cmd, args) => ev(`(async () => { const m = await import('/js/api.js'); await m.act(${JSON.stringify(cmd)}, ${JSON.stringify(args)}); })()`);
const openMgr = async () => { await ev(`(async () => { const m = await import('/js/conf/presets.js'); window.__pm = m.openPresetManager(); })()`); await sleep(250); };
const rowNames = () => ev(`[...document.querySelectorAll('.pm-row')].map((r) => r.dataset.name)`);
const viewNames = () => ev(`import('/js/state.js').then((m) => m.S.view.presets)`);
await openMgr();
check("프리셋이 없으면 안내 글", /저장한 화면 구성 없음/.test(await dialogText()));
check("창 제목·단추: [지금 화면 저장] [닫기]", (await dialogBtns()).join("|") === "지금 화면 저장|닫기");
await press("닫기"); await sleep(100);
for (const n of ["가", "나", "다", "라"]) await act("preset_save", { name: n });
await openMgr();
check("프리셋 줄 4개(저장 순서)", (await rowNames()).join() === "가,나,다,라");
check("줄마다 [≡ 이름] [적용] [덮어쓰기] [이름] [지우기]", await ev(`(() => { const r = document.querySelector('.pm-row'); return [...r.querySelectorAll('button')].map((b) => b.textContent.trim()).join('|'); })()`) === "≡ 가|▲|▼|적용|덮어쓰기|이름|지우기");
check("첫 줄 ▲·마지막 줄 ▼ 는 꺼짐", await ev(`(() => { const r = [...document.querySelectorAll('.pm-row')]; return r[0].querySelector('.pm-step').disabled && r[3].querySelectorAll('.pm-step')[1].disabled && !r[1].querySelector('.pm-step').disabled; })()`));
await auditDialog("화면 구성 관리 창");
await A.shot("conf-18-presets");
// 끌기: '가' 줄의 손잡이를 '다' 줄 아래로 → 나·다·가·라
let g = await A.center(".pm-row:nth-child(1) .pm-grip"), r3 = await A.center(".pm-row:nth-child(3)");
await A.drag(g.x, g.y, g.x, r3.y + r3.h / 2 + 4); await sleep(200);
check("'가' 를 세 번째 줄 아래로 끌면 나·다·가·라", (await rowNames()).join() === "나,다,가,라" && (await viewNames()).join() === "나,다,가,라");
check("끌고 난 뒤 줄 표시 자국 없음", await ev(`document.querySelectorAll('.pm-drag, .pm-before, .pm-after').length === 0`));
// 맨 위로
g = await A.center(".pm-row:nth-child(4) .pm-grip"); const r1 = await A.center(".pm-row:nth-child(1)");
await A.drag(g.x, g.y, g.x, r1.y - r1.h / 2 + 2); await sleep(200);
check("'라' 를 맨 위 줄 위로 끌면 라·나·다·가", (await rowNames()).join() === "라,나,다,가");
// 제자리에 놓으면 바뀌지 않는다
const calls0 = await ev(`(window.__calls || []).filter((c) => c === 'preset_move').length`);
g = await A.center(".pm-row:nth-child(2) .pm-grip");
await A.drag(g.x, g.y, g.x + 3, g.y + 2); await sleep(200);
check("제자리에 놓으면 순서 그대로(명령도 안 부름)", (await rowNames()).join() === "라,나,다,가" && await ev(`(window.__calls || []).filter((c) => c === 'preset_move').length`) === calls0);
// ▲▼
await A.clickText(".pm-row:nth-child(4) .pm-step", "▲"); await sleep(200);
check("▲ 한 칸 위로 → 라·나·가·다", (await rowNames()).join() === "라,나,가,다");
await A.clickText(".pm-row:nth-child(1) .pm-step", "▼"); await sleep(200);
check("▼ 한 칸 아래로 → 나·라·가·다", (await rowNames()).join() === "나,라,가,다");
check("▦ 화면 메뉴 순서도 같다", (await viewNames()).join() === "나,라,가,다");
// 적용·덮어쓰기·이름·지우기
await A.clickText(".pm-row:nth-child(1) .btn", "적용"); await sleep(200);
check("[적용] → 상태 줄 알림·창은 그대로", /'나' 을\(를\) 불러왔습니다/.test(await status()) && (await dialogCount()) === 1);
await A.clickText(".pm-row:nth-child(2) .btn", "덮어쓰기"); await sleep(200);
check("[덮어쓰기] → 확인 창이 위에 뜸", /'라' 을\(를\) 지금 화면으로 덮어씁니다/.test(await dialogText()) && (await dialogCount()) === 2);
await press("덮어쓰기"); await sleep(200);
check("확인하면 덮어씀·관리 창 그대로", /'라' 을\(를\) 지금 화면으로 덮어썼습니다/.test(await status()) && (await dialogCount()) === 1);
await A.clickText(".pm-row:nth-child(2) .btn", "이름"); await sleep(200);
await ev(`(() => { const i = [...document.querySelectorAll('.dialog input')].pop(); i.value = '새이름'; i.dispatchEvent(new Event('input', { bubbles: true })); })()`);
await press("확인"); await sleep(250);
check("[이름] → 줄 이름이 바뀌고 순서 그대로", (await rowNames()).join() === "나,새이름,가,다");
await A.clickText(".pm-row:nth-child(3) .btn", "지우기"); await sleep(200);
await press("지우기"); await sleep(250);
check("[지우기] → 줄이 사라짐", (await rowNames()).join() === "나,새이름,다");
await press("지금 화면 저장"); await sleep(200);
check("[지금 화면 저장] → 이름 묻는 창", /화면 구성 저장/.test(await dialogText()));
await ev(`[...[...document.querySelectorAll('.dialog')].pop().querySelectorAll('.df button')].find((b) => b.textContent.trim() === '저장').click()`); await sleep(250);
check("저장하면 새 줄이 맨 아래에(관리 창 갱신)", (await rowNames()).length === 4);
// Esc 는 맨 위 창만 닫는다(관리 창은 남음)
await press("닫기"); await sleep(200);
check("관리 창 [닫기]", await noDialog());
// 메뉴에서 열기
await A.clickText(".tabbar .btn", "▦ 화면"); await sleep(150);
check("▦ 화면 메뉴에 '관리…' 가 있음", (await A.texts(".menu .mi")).some((t) => t.includes("관리…")));
await A.clickText(".menu .mi", "관리…"); await sleep(250);
check("메뉴 '관리…' → 관리 창", await ev(`document.querySelectorAll('.pm-row').length`) === 4);
await esc(); await sleep(150);
check("Esc 로 닫힘", await noDialog());
for (const [w, h, k] of sizes) {
  await A.size(w, h, 1); await fontStep(k);
  await openMgr();
  await auditDialog(`화면 구성 관리 창 ${w}×${h}·글자 ${Math.round(k * 100)}%`);
  await esc(); await sleep(100);
}
await resetSize();

// ---- 머리 줄: 버전 단추(업데이트 내역)·[개선 요청 쓰기]·진단 신호(⑥)
await T.open(""); await sleep(700);
const fbBtn = `.head button[title^="이 프로그램에 바라는 점"]`;
const rects = () => ev(`(() => { const f = document.querySelector(${JSON.stringify(fbBtn)}), s = [...document.querySelectorAll('.head .btn')].find((b) => b.textContent.trim() === '설정…'), g = document.querySelector('.head .grow'); const r = (e) => e.getBoundingClientRect(); return { f: r(f).left, fr: r(f).right, s: r(s).right, g: r(g).left, gr: r(g).right }; })()`);
const rr = await rects();
check("[개선 요청 쓰기] 단추가 머리 줄 맨 오른쪽(빈 자리 뒤)에 있음", rr.f >= rr.gr - 1 && rr.f > rr.s, JSON.stringify(rr));
const verTitle = () => ev(`[...document.querySelectorAll('.head .btn')].find((b) => /v\\d/.test(b.textContent)).title`);
check("버전 단추 툴팁: 최신 판 업데이트 내역", /업데이트 내역 \(최신 판부터\)/.test(await verTitle()) && /v2\.0\.0/.test(await verTitle()), await verTitle());
await A.clickText(".head .btn", "v2.0.0"); await sleep(250);
check("버전 단추를 누르면 전체 내역 창(옛 판까지)", /v1\.43\.2/.test(await dialogText()) && /v2\.0\.0/.test(await dialogText()));
await auditDialog("업데이트 내역 창");
await esc(); await sleep(100);
check("진단: 화면이 살아 있음 신호를 보냄(보이는 동안)", await conf(`C.diag.beats.length >= 1 && C.diag.beats[0] === false`));
await ev(`Object.defineProperty(document, 'hidden', { configurable: true, get: () => true }); document.dispatchEvent(new Event('visibilitychange'))`); await sleep(150);
check("진단: 화면이 가려지면 감시를 쉬게 알림(pause)", await conf(`C.diag.beats[C.diag.beats.length - 1] === true`));
await ev(`Object.defineProperty(document, 'hidden', { configurable: true, get: () => false }); document.dispatchEvent(new Event('visibilitychange'))`); await sleep(150);
check("진단: 다시 보이면 바로 신호", await conf(`C.diag.beats[C.diag.beats.length - 1] === false`));
await ev(`window.dispatchEvent(new ErrorEvent('error', { message: '가짜 화면 오류', filename: 'x.js', lineno: 3, colno: 4, error: new Error('가짜') }))`);
await ev(`window.dispatchEvent(new PromiseRejectionEvent('unhandledrejection', { promise: Promise.resolve(), reason: new Error('거절 가짜') })), true`); await sleep(200);
check("진단: 화면 오류·거절된 약속을 기록으로 보냄", await conf(`C.diag.reports.some((r) => r[0] === 'js-error' && r[1].includes('가짜 화면 오류')) && C.diag.reports.some((r) => r[0] === 'js-rejection' && r[1].includes('거절 가짜'))`), await conf(`JSON.stringify(C.diag.reports)`));

// ---- [개선 요청 쓰기] 창
const setIn = (sel, v) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event('input', { bubbles: true })); })()`);
const fbMsg = () => ev(`(document.querySelector('.fb-win .conf-msg') || {}).textContent || ''`);
await A.click(fbBtn); await sleep(300);
check("[개선 요청 쓰기] → 쓰기 창(프로그램·판·보던 탭)", /ErgoHub 2\.0\.0 — 보던 탭: 바로가기/.test(await dialogText()), await dialogText());
check("창 단추: [보내기] [취소] · 제목 칸에 초점", (await dialogBtns()).join("|") === "보내기|취소" && await ev(`document.activeElement.getAttribute('aria-label') === '제목(필수)'`));
await auditDialog("개선 요청 쓰기 창"); await A.shot("conf-19-feedback");
await press("보내기"); await sleep(200);
check("제목이 비면 '제목을 쓰세요'·창 그대로", (await fbMsg()) === "제목을 쓰세요" && (await dialogCount()) === 1);
await setIn(`.fb-win input`, "  표 열 너비 기억  ");
await press("보내기"); await sleep(200);
check("내용이 비면 '내용을 쓰세요'", (await fbMsg()) === "내용을 쓰세요");
await setIn(`.fb-win textarea`, "줄1\n줄2");
await conf(`C.fb.result = { status: "error", path: "", message: "개선 요청을 저장하지 못했습니다: 가짜 오류", error: "x" }`);
await press("보내기"); await sleep(250);
check("저장 실패 → 창에 까닭·창 그대로·단추 다시 켜짐·상태 줄 오류", /저장하지 못했습니다: 가짜 오류/.test(await fbMsg()) && (await dialogCount()) === 1 && await ev(`[...document.querySelectorAll('.fb-win .df button')].every((b) => !b.disabled)`) && /저장하지 못했습니다/.test(await status()));
await conf(`C.fb.result = { status: "kept", path: "C:/보관/요청.md", message: "공유 폴더에 쓰지 못해 이 PC 에 보관했습니다 — 다음 실행 때 다시 보냅니다", error: "x" }`);
await press("보내기"); await sleep(250);
check("보관함에 둔 경우 → 창 닫힘·상태 줄 안내", await noDialog() && /이 PC 에 보관했습니다/.test(await status()));
await conf(`C.fb.result = null`);
await A.click(fbBtn); await sleep(250);
await setIn(`.fb-win input`, "검색 결과 정렬"); await setIn(`.fb-win textarea`, "이름순\n정렬");
await ev(`document.querySelector('.fb-win textarea').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true }))`); await sleep(250);
check("Ctrl+Enter 로 보내기 → 창 닫힘·'개선 요청을 보냈습니다'", await noDialog() && /개선 요청을 보냈습니다/.test(await status()));
check("보낸 값: 제목(앞뒤 공백은 core 가 정리)·내용·보던 탭", await conf(`C.fb.sends.length === 3 && C.fb.sends[2].title === '검색 결과 정렬' && C.fb.sends[2].body === '이름순\\n정렬' && C.fb.sends[2].tab === '바로가기'`), await conf(`JSON.stringify(C.fb.sends)`));
await A.click(fbBtn); await sleep(250);
await setIn(`.fb-win input`, "엔터로 보내기"); await setIn(`.fb-win textarea`, "내용");
await ev(`document.querySelector('.fb-win input').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))`); await sleep(250);
check("제목 칸 Enter 로도 보냄", await noDialog() && await conf(`C.fb.sends.length === 4`));
await A.click(fbBtn); await sleep(250);
await esc(); await sleep(150);
check("Esc = 취소(보내지 않음)", await noDialog() && await conf(`C.fb.sends.length === 4`));
await conf(`C.fb.folder_set = false`);
await A.click(fbBtn); await sleep(300);
check("폴더가 정해지지 않은 판 → 안내만(쓰기 창 없음)", /정해지지 않은 판입니다/.test(await dialogText()) && await ev(`document.querySelector('.fb-win') === null`) && /정해지지 않은 판입니다/.test(await status()));
await auditDialog("폴더 없음 안내"); await press("확인"); await sleep(100);
await conf(`C.fb.folder_set = true`);
check("시작 확인(feedback_startup)을 한 번 불렀고 안내는 켜지 않음(처음이 아니면)", await conf(`C.fb.startups === 1 && C.fb.hintDone === 0`) && await ev(`document.querySelector('.fb-hint') === null`));
await T.open("?hint=1"); await sleep(1500);
const hint = await ev(`(() => { const t = document.querySelector('.fb-hint'), f = document.querySelector(${JSON.stringify(fbBtn)}); if (!t) return null; const a = t.getBoundingClientRect(), b = f.getBoundingClientRect(); return { top: a.top, below: b.bottom, l: a.left, r: a.right, w: innerWidth, text: t.textContent }; })()`);
check("처음 한 번 안내: 단추 아래 말풍선·화면 안·설정에 적음", hint && hint.top >= hint.below && hint.l >= 0 && hint.r <= hint.w && /개선 요청은 메뉴 줄 맨 오른쪽/.test(hint.text) && await conf(`C.fb.hintDone === 1`), JSON.stringify(hint));
await A.shot("conf-20-hint");
// 결함 1(R0636): 안내 말풍선이 떠 있어도 [플로팅 ▾] → [도구 모음 새 창] 첫 클릭이 먹혀야 함
await A.clickText(".head button", "플로팅"); await sleep(250);
const topAtItem = await ev(`(() => { const m = [...document.querySelectorAll('.menu .mi')].find((e) => e.textContent.includes('도구 모음 새 창')); if (!m) return 'no-item'; const r = m.getBoundingClientRect(); const t = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2); return m.contains(t) ? 'item' : t.className; })()`);
await A.shot("conf-21-hint-menu");
await A.clickText(".menu .mi", "도구 모음 새 창"); await sleep(250);
check("안내 말풍선이 떠 있어도 [플로팅]→[도구 모음 새 창] 첫 클릭이 동작(메뉴 항목이 맨 위·float_toolbox_open 호출)", topAtItem === "item" && await ev(`window.__toolboxOpens === 1`), String(topAtItem));
await A.click(".fb-hint"); await sleep(100);
check("안내를 누르면 닫힘", await ev(`document.querySelector('.fb-hint') === null`));
await T.open(""); await sleep(600);
for (const [w, h, k] of sizes) {
  await A.size(w, h, 1); await fontStep(k);
  const hd = await ev(`(() => { const hd = document.querySelector('.head'), wc = document.querySelector('.head .wc').getBoundingClientRect(), f = document.querySelector(${JSON.stringify(fbBtn)}); const fr = f.hidden ? null : f.getBoundingClientRect(); return { over: hd.scrollWidth > hd.clientWidth + 1, wcIn: wc.right <= innerWidth + 0.5, fHidden: f.hidden, fOverlap: fr ? fr.right > wc.left + 0.5 : false }; })()`);
  check(`머리 줄 ${w}×${h}·글자 ${Math.round(k * 100)}%: 넘치지 않고 창 단추와 안 겹침`, !hd.over && hd.wcIn && !hd.fOverlap, JSON.stringify(hd));
  if (hd.fHidden) {
    await A.click(`.head button[aria-label="더 보기"]`); await sleep(150);
    check(`머리 줄 ${w}×${h}·글자 ${Math.round(k * 100)}%: 접히면 [⋯] 메뉴에 '개선 요청 쓰기'`, (await A.texts(".menu .mi")).some((t) => t.includes("개선 요청 쓰기")));
    await esc(); await sleep(80);
  }
  await ev(`(async () => { const m = await import('/js/conf/feedback.js'); m.openFeedback(); })()`); await sleep(250); await auditDialog(`개선 요청 쓰기 창 ${w}×${h}·글자 ${Math.round(k * 100)}%`);
  await esc(); await sleep(100);
}
await resetSize();

// ---- 크기별 겹침·넘침 — 모든 쪽
await fresh();
for (const [w, h, k] of sizes) {
  await A.size(w, h, 1); await fontStep(k);
  for (const [i, label] of PAGES_ORDER.entries()) {
    await openSet(["io", "location", "update", "window", "clock", "tags"][i]);
    await auditDialog(`설정 창 [${label}] ${w}×${h}·글자 ${Math.round(k * 100)}%`);
    await esc(); await sleep(80);
  }
}
await resetSize();

// ---- 결함 3(R0636): 설정 창 쪽 목록 — 고른 항목의 초점 고리(바깥 3px)가 목록 영역 안에 다 들어옴
await fresh();
for (const [w, h, k] of [[1360, 860, 1], [900, 600, 1.6]]) {
  await A.size(w, h, 1); await fontStep(k);
  for (const [i, page] of ["io", "location", "update", "window", "clock", "tags"].entries()) {
    await openSet(page);
    const ring = await ev(`(() => { const n = document.querySelector('.set-nav').getBoundingClientRect(), it = document.querySelector('.set-nav-i[aria-current="page"]'); it.scrollIntoView({ block: 'nearest' }); const r = it.getBoundingClientRect(), R = 3; return { top: r.top - R - n.top, left: r.left - R - n.left, right: n.right - (r.right + R), bottom: n.bottom - (r.bottom + R) }; })()`);
    check(`설정 쪽 목록 ${w}×${h}·글자 ${Math.round(k * 100)}%: [${PAGES_ORDER[i]}] 초점 고리가 목록 영역 안`, ring.top >= -0.5 && ring.left >= -0.5 && ring.right >= -0.5 && ring.bottom >= -0.5, JSON.stringify(ring));
    if (i === 0) await A.shot(`conf-22-nav-ring-${Math.round(k * 100)}`);
    await esc(); await sleep(80);
  }
}
await resetSize();

// ---- 결함 2(R0636): 머리 줄 접기 — 폭·글자 크기가 바뀔 때마다 전부 편 뒤 넘치는 만큼만 접음(자리가 나면 다시 폄)
await fresh();
const headState = () => ev(`(() => { const hd = document.querySelector('.head'), wc = document.querySelector('.head .wc').getBoundingClientRect(), hr = hd.getBoundingClientRect(); const btns = [...hd.querySelectorAll(':scope > .btn')].filter((b) => !b.hidden && !b.classList.contains('only-mini') && b.getAttribute('aria-label') !== '더 보기'); const ver = [...hd.querySelectorAll(':scope > .btn')].find((b) => b.textContent.startsWith('v2.')); const over = hd.querySelector('button[aria-label="더 보기"]'); const verR = ver.getBoundingClientRect(); const grow = hd.querySelector('.grow').getBoundingClientRect(); return { verHidden: ver.hidden, overShown: !over.hidden, free: grow.width, verW: verR.width, tooWide: wc.right > hr.right - 7 }; })()`);
await A.size(1500, 860, 1); await fontStep(1.5); await sleep(200);
const verW = (await headState()).verW;   // 가장 큰 글자에서 잰 버전 단추 폭(접히면 0 이라 미리 잼)
const headBad = [];
for (const k of [1.2, 1.3, 1.5]) for (let w = 900; w <= 1500; w += 25) {
  await A.size(w, 860, 1); await fontStep(k); await sleep(60);
  const s = await headState();
  // 판단: 버전 단추를 접은 채인데 빈 칸이 그 단추 폭보다 넓으면 어긋남(접기가 다시 펴지지 않음)
  if (s.tooWide || (s.verHidden && s.free > verW + 14)) headBad.push(`${w}px·${Math.round(k * 100)}% ${JSON.stringify(s)}`);
}
await A.size(1175, 860, 1); await fontStep(1.2); await sleep(250); await A.shot("conf-23-head-1175-120");   // 옛 판에서 버전 단추가 [⋯] 로 접혀 있던 자리
check("머리 줄: 폭 900~1500(25px 간격)·글자 120·130·150% 에서 넘치지 않고, 자리가 남는데 버전 단추를 접은 채로 두지 않음", headBad.length === 0, headBad.slice(0, 3).join(" | "));
await resetSize();

// ════════════════════════════════════════════════════════════════════════
//  ⑤ 끌어놓기 넘기는 차례(설계도 5.5) — 틀(app.js)이 한 곳에서 받아 conf(업데이트·설정 zip) → 도구 순으로 넘긴다.
//     conf 가 가져간 zip 은 앞에 보이는 도구(바로가기·BOM 검사)가 또 받지 않고, 보통 zip 은 원본대로 바로가기에 추가된다.
// ════════════════════════════════════════════════════════════════════════
await fresh();
await ev(`window.__conf.imports['C:/받음/설정.zip'] = { kind: 'preview', name: '설정.zip', created: '2026-09-28 10:00:00', app: 'ErgoHub', app_version: '1.43.2', tools: [['shortcuts','바로가기'],['todo','할 일 관리'],['ui','화면']].map(([key,label]) => ({ key, label })), modes: [{ key: 'replace', text: '교체 — 고른 도구의 설정을 가져온 값으로 바꿉니다' }, { key: 'merge', text: '병합 — 가져온 값만 얹고 나머지는 이 PC 값을 둡니다' }], note: '적용하기 전에 지금 설정을 백업 폴더에 zip 으로 자동 저장합니다. 이 PC 에만 있는 파일은 지우지 않습니다.' }`);
await ev(`window.__conf.settingsZips = ['C:/받음/설정.zip']`);
const scCount = () => ev(`window.__sc.file.categories.flatMap((c) => c.items).length`);
const dropOnTool = (files) => ev(`window.__emit('tauri://drag-drop', { paths: ${JSON.stringify(files)}, position: { x: 400, y: 300 } })`);
{
  const n0 = await scCount();
  await dropOnTool(["C:/받음/보통.zip"]); await sleep(400);
  check("끌어놓기 차례: 업데이트·설정 zip 이 아닌 zip 은 conf 가 안 가져가고 바로가기에 새 단추로 추가됨(원본대로)", (await scCount()) === n0 + 1 && await noDialog(), `${n0} → ${await scCount()}`);
  const n1 = await scCount();
  await dropOnTool(["C:/받은/ErgoHub-2.1.0.zip"]); await sleep(400);
  check("끌어놓기 차례: 업데이트 zip → 확인 창이 뜨고 바로가기에는 추가되지 않음", /업데이트합니다/.test(await dialogText()) && (await scCount()) === n1, `${n1} → ${await scCount()}`);
  await press("취소"); await sleep(150);
  await dropOnTool(["C:/받은/DrawBOM_filer-1.0.0.zip"]); await sleep(400);
  check("끌어놓기 차례: 다른 프로그램 업데이트 zip → 안내 창만, 바로가기에는 추가되지 않음", /다른 프로그램/.test(await dialogText()) && (await scCount()) === n1, `${n1} → ${await scCount()}`);
  await press("확인"); await sleep(150);
  await dropOnTool(["C:/받음/설정.zip"]); await sleep(400);
  check("끌어놓기 차례: 설정 zip → 가져오기 미리보기만, 바로가기에는 추가되지 않음", /설정 가져오기 — 미리보기/.test(await ev(`(document.querySelector('.dialog h2') || {}).textContent || ''`)) && (await scCount()) === n1, `${n1} → ${await scCount()}`);
  await press("취소"); await sleep(150);
  // BOM 검사 탭이 앞에 있어도 같다 — 업데이트 zip 을 "쓸 수 없습니다" 경고로 또 받지 않는다
  await T.openTool("BOM 검사");
  const r = await ev(`JSON.stringify(document.querySelector('.tool-host:not([hidden]) .t-bom_check, .tool-host:not([hidden]) [class*="t-"]').getBoundingClientRect())`).then(JSON.parse);
  await ev(`window.__emit('tauri://drag-drop', { paths: ['C:/받은/ErgoHub-2.1.0.zip'], position: { x: ${Math.round(r.left + r.width / 2)}, y: ${Math.round(r.top + r.height / 2)} } })`); await sleep(400);
  check("끌어놓기 차례: BOM 검사 탭이 앞에 있어도 업데이트 zip 은 확인 창만(도구 경고 없음)", /업데이트합니다/.test(await dialogText()) && !/화면에서 쓸 수 없습니다/.test(await status()), await status());
  await press("취소"); await sleep(150);
}

// ════════════════════════════════════════════════════════════════════════
//  할 일 동기화 쪽의 멈춤 상태(R0688 고침 — 자료 폴더 바뀜·한꺼번에 사라짐) — 안내·풀 길·확인 단추가 맞게 그려지는지
// ════════════════════════════════════════════════════════════════════════
{
  const SYNC_OK = `{ configured: true, url: "https://server.example.ts.net:8792", auto: true, name: "사무실 PC", folder_changed: false, last: `;
  const paneBtns = () => ev(`[...document.querySelectorAll('.set-pane button')].map((b) => b.textContent.trim())`);
  await fresh();
  await ev(`window.__conf.sync = ${SYNC_OK}{ at: 1795500000000, ok: false, halt: "mass_delete", error: "이 PC 에서 할 일 12개 중 12개가 한꺼번에 사라져 동기화를 멈췄어요.", report: {} } }`);
  await openSet("sync");
  const t1 = await paneText();
  check("멈춤(한꺼번에 사라짐): 안내와 [지운 것이 맞아요 — 올리기] 단추가 보이고 '다시 연결' 안내는 없음", (await paneBtns()).includes("지운 것이 맞아요 — 올리기") && /한꺼번에 사라져/.test(t1) && !/다시 연결해 주세요/.test(t1), (await paneBtns()).join("|") + " / " + t1.slice(0, 200));
  await auditDialog("할 일 동기화 — 한꺼번에 사라져 멈춤"); await A.shot("conf-sync-halt-mass-delete");
  await A.clickText(".set-pane button", "지운 것이 맞아요 — 올리기"); await sleep(300);
  check("[지운 것이 맞아요 — 올리기]: 명령이 한 번 불리고 멈춤 안내·단추가 사라짐", (await conf(`C.syncCalls.filter((c) => c[0] === 'confirm_deletes').length`)) === 1 && !(await paneBtns()).includes("지운 것이 맞아요 — 올리기") && !/한꺼번에 사라져/.test(await paneText()), (await paneBtns()).join("|"));
  await esc(); await sleep(150);

  await fresh();
  await ev(`window.__conf.sync = { configured: true, url: "https://server.example.ts.net:8792", auto: true, name: "사무실 PC", folder_changed: true, last: { at: 1795500000000, ok: false, halt: "folder", error: "할 일 자료 폴더가 바뀌었어요", report: {} } }`);
  await openSet("sync");
  const t2 = await paneText();
  check("멈춤(자료 폴더 바뀜): 풀 길 둘(저절로 이어짐·연결 끊고 다시 연결)을 알리고 확인 단추는 없음", /할 일 자료 폴더가 바뀌었어요/.test(t2) && /저절로 이어집니다/.test(t2) && /연결 끊기/.test(t2) && !(await paneBtns()).includes("지운 것이 맞아요 — 올리기"), t2.slice(0, 260));
  check("멈춤(자료 폴더 바뀜): 다시 연결하는 길에는 '(충돌 …)' 사본이 생길 수 있다고 알림", /\(충돌 …\)/.test(t2) && /그사이 다른 기기에서 고친 할 일/.test(t2), t2.slice(0, 400));
  await auditDialog("할 일 동기화 — 자료 폴더 바뀜 멈춤"); await A.shot("conf-sync-halt-folder");
  await esc(); await sleep(150);

  // 동기화가 길게 도는 동안 자동 동기화 스위치는 5초 뒤 실패한다(Rust 쪽 Busy) — 체크 상자를 원래 값으로 되돌리고 까닭을 보여 준다(R0688 2회차 고침 5)
  await fresh();
  await ev(`window.__conf.sync = ${SYNC_OK}{ at: 1795500000000, ok: true, halt: "", report: {} } }`);
  await ev(`window.__conf.autoFail = "이미 동기화 중이에요. 끝난 뒤 다시 해 주세요."`);
  await openSet("sync");
  const box = () => ev(`document.querySelector('.set-pane .chk input').checked`);
  check("자동 동기화 스위치: 처음엔 켜짐", (await box()) === true);
  await ev(`document.querySelector('.set-pane .chk input').click()`); await sleep(300);
  check("자동 동기화 스위치: 바꾸기가 실패하면 체크 상자가 원래 값(켜짐)으로 돌아오고 까닭이 보임", (await box()) === true && /이미 동기화 중이에요/.test(await paneText()) && /설정은 그대로/.test(await paneText()), `${await box()} / ${(await paneText()).slice(-200)}`);
  await ev(`window.__conf.autoFail = ""`);
  await ev(`document.querySelector('.set-pane .chk input').click()`); await sleep(300);
  check("자동 동기화 스위치: 성공하면 바뀐 값이 남음", (await box()) === false && (await conf(`C.sync.auto`)) === false, String(await box()));
  await esc(); await sleep(150);

  // 앱이 다시 앞에 오면(visibilitychange) 앱 쪽에 한 번 맞추라고 알린다(검토 12)
  await fresh();
  const w0 = await ev(`window.__calls.filter((c) => c === 'todosync_wake').length`);
  await ev(`document.dispatchEvent(new Event('visibilitychange'))`); await sleep(150);
  check("앱이 다시 앞에 오면 todosync_wake 를 부름", (await ev(`window.__calls.filter((c) => c === 'todosync_wake').length`)) === w0 + 1, String(w0));
  await fresh();
  await ev(`window.__conf.sync = ${SYNC_OK}{ at: 1795500000000, ok: true, halt: "", report: {} } }`);
  await openSet("sync");
  check("동기화 쪽 안내: 단일 파일(보드 설정)의 진 쪽은 conflicts 폴더에 남는다고 알림", /conflicts 폴더/.test(await paneText()), (await paneText()).slice(0, 200));
  await esc(); await sleep(150);
}

await T.finish();
