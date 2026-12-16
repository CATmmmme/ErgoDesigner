// 마지막 상태 기억 시험(R0714) — 상태를 바꾸고 → (끝내기 신호 없이) 다시 켜서 → 같은 상태인지 본다.
// 모의 `?persist`(tests/web/mock_tauri.js)가 끄고 켬을 흉내 낸다: 진짜 저장은 Rust(settings.json)가 하고, 여기서 보는 것은 화면이 무엇을 저장하고 되살리는가.
// ErgoDesigner 허브 탭은 종료 때 이 화면을 기다려 주지 않으므로(beforeunload 만 보냄) '입력이 멎으면 저장'(web/js/autosave.js)도 같이 본다.
// 사용: node tests/web/restore_check.mjs <크롬 경로> <캡처 폴더>
import { launch } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/restore_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: ["mock_dwg_edit.js"] });
const { A, check, sleep, open, openTool } = T;
const { ev, clickText } = A;
const typeIn = (sel, nth, v) => ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${nth}]; e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
const setSel = (sel, v) => ev(`(() => { const s = document.querySelector(${JSON.stringify(sel)}); s.value = ${JSON.stringify(v)}; s.dispatchEvent(new Event('change', { bubbles: true })); return true; })()`);
const activeTab = () => ev(`(() => { const t = document.querySelector('.pane.left .tab[aria-selected="true"] .tx'); return t ? t.textContent : null; })()`);
const saved = (section) => ev(`JSON.parse(localStorage.getItem("mock.hub.persist") || "{}").settings?.[${JSON.stringify(section)}] || {}`);

try {
  // ── 1. 처음 켬: 도구 셋을 열고 입력한다(끝내기 신호는 보내지 않는다)
  await open("?persist");
  await openTool("도면 수정");
  await typeIn(".t-dwg-edit .bk-path", 0, "D:\\시험\\도면");
  await typeIn(".t-dwg-edit .bk-path", 1, "D:\\시험\\결과");
  await setSel(".t-dwg-edit .bk-menu .bk-sel", "글자 찾아 바꾸기");
  await openTool("도면 검색");
  await ev(`(() => { const i = document.querySelectorAll('.t-drawing-index input[type=text], .t-drawing-index input:not([type])'); return i.length; })()`);
  const nIdx = await ev(`document.querySelectorAll('.tool-host:not([hidden]) input.input').length`);
  check("도면 검색 입력칸이 있다(시험 준비)", nIdx > 0, String(nIdx));
  await openTool("BOM 검사");
  await ev(`window.__dialogResult = "D:\\\\시험\\\\BOM\\\\품목.xlsx"; window.__mock.handlers.dialog_open_file = ({ opts }) => { (window.__openOpts ||= []).push(opts); return window.__dialogResult; }; true`);
  await clickText(".t-bom-check .btn", "엑셀 고르기");
  await sleep(400);
  await clickText(".pane.left .tab", "도면 수정"); // 마지막으로 보던 탭
  await sleep(2400); // 자동 저장(1.5초) — 앱 끝내기 신호는 안 보냄
  const sDwg = await saved("dwg_edit");
  check("자동 저장: 도면 수정 폴더 둘·작업이 설정에 적혔다", sDwg.src_dir === "D:\\시험\\도면" && sDwg.out_dir === "D:\\시험\\결과" && sDwg.kind === "글자 찾아 바꾸기", JSON.stringify(sDwg));
  const sChk = await saved("bom_check");
  check("자동 저장: BOM 검사가 마지막 엑셀 경로를 적었다", sChk.last_excel === "D:\\시험\\BOM\\품목.xlsx", JSON.stringify(sChk));
  const before = { active: await activeTab() };
  check("마지막으로 보던 탭은 도면 수정", before.active === "도면 수정", before.active);

  // ── 2. 다시 켜기(같은 저장소) → 같은 상태
  await open("?persist");
  check("다시 켜면 마지막으로 보던 탭(도면 수정)이 앞에 온다", (await activeTab()) === "도면 수정", await activeTab());
  const tabsNow = await A.tabs("left");
  check("열어 둔 탭이 그대로다(바로가기·도면 수정·도면 검색·BOM 검사)", ["바로가기", "도면 수정", "도면 검색", "BOM 검사"].every((n) => tabsNow.some((t) => t.startsWith(n))), tabsNow.join());
  await sleep(500);
  const back = await ev(`({ src: document.querySelectorAll('.t-dwg-edit .bk-path')[0].value, out: document.querySelectorAll('.t-dwg-edit .bk-path')[1].value, kind: document.querySelector('.t-dwg-edit .bk-menu .bk-sel').value })`);
  check("도면 수정: 도면 폴더·결과 폴더가 그대로", back.src === "D:\\시험\\도면" && back.out === "D:\\시험\\결과", JSON.stringify(back));
  check("도면 수정: 마지막으로 고른 작업이 그대로", back.kind === "글자 찾아 바꾸기", back.kind);
  await clickText(".pane.left .tab", "BOM 검사");
  await ev(`window.__mock.handlers.dialog_open_file = ({ opts }) => { window.__openOpts = [opts]; return null; }; true`);
  await clickText(".t-bom-check .btn", "엑셀 고르기");
  await sleep(300);
  const o = await ev(`window.__openOpts && window.__openOpts[0]`);
  check("BOM 검사: 엑셀 고르기 창이 마지막 엑셀 자리에서 열린다", o && o.initial === "D:\\시험\\BOM\\품목.xlsx", JSON.stringify(o));

  // ── 3. 없는 도구 이름·옛 저장값(작업 이름이 바뀐 경우)은 조용히 기본으로
  await ev(`(async () => { window.__mock.handlers.settings_save = () => ({}); window.__settings.dwg_edit.kind = "없어진 작업"; await window.__TAURI__.core.invoke("ui_set", { key: "x", value: 1 }); return true; })()`); // 떠나는 순간의 저장이 이 값을 덮지 않게 저장 모의를 막고, 저장소에는 모의가 적는다
  await open("?persist");
  await clickText(".pane.left .tab", "도면 수정");
  await sleep(400);
  check("모르는 작업 이름이면 첫 작업으로(오류 없이)", (await ev(`document.querySelector('.t-dwg-edit .bk-menu .bk-sel').value`)) === "저장 형식 바꾸기");
  await A.shot("restore-hub");
} catch (e) {
  check("시험 중 예외 없음", false, e.stack || e);
}
await T.finish();
