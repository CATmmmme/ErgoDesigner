// 도면 복사 화면 시험 — 헤드리스 크롬에 web/ 을 띄우고(가짜 Tauri: mock_tauri.js + mock_drawing_path.js + mock_drawing_index.js) 실제 마우스·키보드 입력으로 눌러 본다.
// 겹침·넘침은 1360×860 · 900×600 · 글자 130% · 160% 에서 잰다. 진짜 Tauri·윈도 창·진짜 엑셀은 여기서 보지 않는다(규칙은 Rust 시험, 윈도 실기 시험이 따로 본다).
// 사용: node tests/web/drawing_path_check.mjs <크롬 경로> <캡처 폴더>
// 도면 검색 시험(drawing_index_check.mjs)이 `setup`·`toolAudit` 를 가져다 쓴다.
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { launch, NOTICE, NOTICE_LEVEL } from "./harness.mjs";
import { sleep } from "./cdp.mjs";

/** 도구 화면 겹침·넘침 — 줄(.dp-flow 따위)의 자식끼리 겹침·화면 밖으로 나감·잘린 글(단추·라벨)·가로 넘침·바닥 줄이 창 밖 */
export const toolAudit = (rootSel = ".t-drawing-path") => `(() => {
  const out = [];
  const R = [...document.querySelectorAll(${JSON.stringify(rootSel)})].find((e) => e.getBoundingClientRect().width > 0);
  if (!R) return ['도구 화면이 안 보임'];
  const vis = (e) => { const r = e.getBoundingClientRect(); return r.width > 0 && r.height > 0 && getComputedStyle(e).visibility !== 'hidden'; };
  const name = (e) => ((e.getAttribute('aria-label') || e.textContent || e.className) + '').trim().slice(0, 18);
  const rr = R.getBoundingClientRect();
  for (const s of R.querySelectorAll('.dp-scroll')) if (s.scrollWidth > s.clientWidth + 1) out.push('가로 넘침 ' + s.scrollWidth + ' > ' + s.clientWidth);
  const ROWS = '.dp-flow, .dp-actions, .dp-pathrow, .dp-prog, .dp-listed, .dp-clsrow, .dp-inline, .dp-head, .dp-fold-head, .dp-foot, .di-bar, .di-opts, .di-chips, .di-top, .di-foot';
  for (const row of R.querySelectorAll(ROWS)) {
    if (!vis(row)) continue;
    const kids = [...row.children].filter(vis);
    for (const k of kids) { const r = k.getBoundingClientRect(); if (r.right > rr.right + 0.5 || r.left < rr.left - 0.5) out.push('화면 밖으로 나감: ' + name(k)); }
    for (let i = 0; i < kids.length; i++) for (let j = i + 1; j < kids.length; j++) {
      const a = kids[i].getBoundingClientRect(), b = kids[j].getBoundingClientRect();
      if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) out.push('겹침: ' + name(kids[i]) + ' / ' + name(kids[j]));
    }
  }
  for (const e of R.querySelectorAll('.btn, .dp-lab, .dp-check, .dp-fold-head, .dp-barlab, .dp-sec b')) if (vis(e) && e.scrollWidth > e.clientWidth + 1) out.push('글이 잘림: ' + name(e));
  for (const e of R.querySelectorAll('.input, select')) if (vis(e)) { const r = e.getBoundingClientRect(); if (r.right > rr.right + 0.5) out.push('입력칸이 밖으로 나감: ' + name(e)); }
  const foot = R.querySelector('.dp-foot, .di-foot'); if (foot && vis(foot)) { const r = foot.getBoundingClientRect(); if (r.bottom > innerHeight + 0.5) out.push('바닥 줄이 창 밖'); }
  const sc = R.querySelector('.dp-scroll'); if (sc && sc.clientHeight < 60) out.push('본문 높이가 너무 작음 ' + sc.clientHeight);
  if (rr.bottom > innerHeight + 0.5) out.push('도구 화면이 창 밖');
  const de = document.documentElement; if (de.scrollWidth > innerWidth + 1 || de.scrollHeight > innerHeight + 1) out.push('문서가 창보다 큼');
  return out;
})()`;

/** 정적 서버 + 헤드리스 크롬을 띄우고 시험 도우미를 돌려준다 */
export async function setup(chrome, outDir, { tool }) {
  const { A, base, check, results, close } = await launch(chrome, outDir, { only: true, profilePrefix: "drawbom-dr-", mocks: ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "todo"].map((k) => `mock_${k}.js`) });
  const { send, ev, waitFor, visible, texts } = A;
  const click = (...a) => T.click(...a), clickText = (...a) => T.clickText(...a);

  // 본문이 스크롤되는 화면이라 누르기 전에 그 칸을 보이는 자리로 스크롤한다(사용자가 스크롤해서 누르는 것과 같다)
  const rectJs = `(e) => { e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, w: r.width, h: r.height, l: r.left, t: r.top, r: r.right, b: r.bottom }; }`;
  const center = (sel, nth = 0) => ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${nth}]; return e ? (${rectJs})(e) : null; })()`);
  const centerText = (sel, text) => ev(`(() => { const e = [...document.querySelectorAll(${JSON.stringify(sel)})].find((x) => x.textContent.trim().includes(${JSON.stringify(text)}) && x.getBoundingClientRect().width > 0); return e ? (${rectJs})(e) : null; })()`);
  const T = {
    ...A, check, base, tool, center, centerText,
    async click(sel, nth = 0, button = "left") { const c = await center(sel, nth); if (!c) throw new Error("없음: " + sel); await A.clickAt(c.x, c.y, button); },
    async clickText(sel, text, button = "left") { const c = await centerText(sel, text); if (!c) throw new Error("없음: " + sel + " '" + text + "'"); await A.clickAt(c.x, c.y, button); },
    results,
    /** 앱을 열고 도구 탭 하나를 띄운다. before 는 페이지가 뜨기 전(설정 기본값 바꾸기)이 아니라 뜬 직후·도구 열기 전에 부른다 */
    async open(before) {
      await send("Page.navigate", { url: base });
      await waitFor("window.__calls && window.__calls.includes('app_started')", 8000);
      await sleep(250);
      if (before) await ev(before);
      await click(".head button[data-opener]");
      await click(`.toolbox [data-tool=${tool.key}]`);
      const ok = await waitFor(`!!document.querySelector('${tool.ready}')`, 6000);
      await sleep(250);
      return ok;
    },
    /** 칸에 글자를 넣는다(전체 선택 뒤 실제 입력 이벤트로) */
    async type(sel, text, nth = 0) {
      await ev(`(() => { const e = document.querySelectorAll(${JSON.stringify(sel)})[${nth}]; e.focus(); e.select(); })()`);
      if (text === "") await key("Backspace", "Backspace", 8); else await send("Input.insertText", { text });
      await sleep(60);
    },
    key: (...a) => key(...a),
    async audit(name) { const o = await ev(toolAudit(tool.root)); check(`겹침·넘침 없음 — ${name}`, o.length === 0, o.join("; ")); },
    async font(k) { await ev(`document.documentElement.style.setProperty('--k', '${k}')`); await sleep(200); },
    /** 대화 상자 단추 누르기(떠 있는 것 중 마지막) */
    async dlgBtn(text) {
      const c = await A.ev(`(() => { const b = [...document.querySelectorAll('.scrim .df button')].filter((x) => x.textContent.trim() === ${JSON.stringify(text)}); const e = b[b.length - 1]; if (!e) return null; const r = e.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()`);
      if (!c) throw new Error("대화 상자 단추 없음: " + text);
      await A.clickAt(c.x, c.y); await sleep(120);
    },
    dlgOpen: () => ev("!!document.querySelector('.scrim')"),
    dlgTitle: () => ev("[...document.querySelectorAll('.scrim .dialog h2')].map((e) => e.textContent).pop() || ''"),
    dlgText: () => ev("[...document.querySelectorAll('.scrim .dialog')].map((e) => e.textContent).pop() || ''"),
    async finish() { close(); const { pass, fail } = results(); console.log(`\n${pass} 통과, ${fail} 실패`); return fail === 0; },
  };
  async function key(k, code, vk, mod = 0) {
    await send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code, windowsVirtualKeyCode: vk, modifiers: mod });
    await send("Input.dispatchKeyEvent", { type: "keyUp", key: k, code, windowsVirtualKeyCode: vk, modifiers: mod });
    await sleep(80);
  }
  return T;
}

const TOOL = { key: "drawing_path", ready: ".t-drawing-path .dp-title", root: ".t-drawing-path" };
const SIZES = [[1360, 860, 1, "1360×860"], [900, 600, 1, "900×600"], [1360, 860, 1.3, "1360×860 글자 130%"], [900, 600, 1.6, "900×600 글자 160%"]];

async function main() {
  const [chrome, outDir] = process.argv.slice(2);
  if (!chrome || !outDir) { console.log("사용: node tests/web/drawing_path_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
  const T = await setup(chrome, outDir, { tool: TOOL });
  const { check, ev, center, shot, texts, visible, waitFor, size, calls } = T;
  const click = (...a) => T.click(...a), clickText = (...a) => T.clickText(...a);
  const dp = (expr) => ev(`(${expr})`);
  const val = (sel, nth = 0) => ev(`document.querySelectorAll(${JSON.stringify(sel)})[${nth}]?.value ?? null`);
  const rowsOf = (sel) => ev(`[...document.querySelectorAll(${JSON.stringify(sel)} + ' .dp-tr, ' + ${JSON.stringify(sel)} + ' .dp-tb .dp-tr')].map((r) => [...r.children].map((c) => c.textContent).join(' | '))`);
  const dirRows = () => ev("[...document.querySelectorAll('[data-key=dirs] .dp-tr')].map((r) => r.children[r.children.length - 1].textContent)");
  const settingsOf = (sec = "drawing_path") => ev(`JSON.parse(JSON.stringify(window.__settings[${JSON.stringify(sec)}] || {}))`);
  const lastSection = () => ev("window.__dp.runs.filter((r) => r.kind === 'process').pop()?.section ?? null");
  const logText = () => ev("[...document.querySelectorAll('.dp-log')].map((l) => l.textContent).join('\\n')");
  const barLabels = () => ev("[...document.querySelectorAll('.dp-barlab')].map((e) => e.textContent).reverse()");   // [0] = 아래 고정 줄(1단계), [1] = 분류 구역
  const pressCtrl = async (k, code, vk) => { await T.key(k, code, vk, 2); };

  try {
    await size(1360, 860);
    check("도구 열기 → 화면이 뜸", await T.open(), "도면 복사 탭이 안 열림");
    check("제목·단추 줄: 실 행·중지·결과 폴더·설정 저장·분류 배포", (await texts(".dp-foot .btn")).join("|") === "실 행|중지|결과 폴더|설정 저장|분류 배포", (await texts(".dp-foot .btn")).join("|"));
    check("옵션 구역은 접혀 있음", !(await visible(".dp-fold-body")) || (await ev("[...document.querySelectorAll('.dp-fold-body')].every((e) => e.hidden)")));
    await clickText(".dp-fold-head", "엑셀 열");
    check("펼치면 도면번호 열 E · 경로 열 K · 머리글 · 확장자", (await val("[data-key=source_col]")) === "E" && (await val("[data-key=write_col]")) === "K" && (await val("[data-key=header_text]")) === "도면번호" && (await val("[data-key=exts]")) === ".pdf, .dwg");
    check("대체 문구 안내 글이 보임", (await ev("document.querySelector('.dp-substlabel').textContent")).includes("O000=O00"));
    check("펼침 상태가 저장됨(options_open)", (await settingsOf()).options_open === true);
    await T.audit("처음 + 옵션 펼침");

    // 검색 폴더·엑셀
    await ev("window.__dialogResult = 'C:\\\\모의\\\\도면A'");
    await click("[data-key=dirs] [data-act=add]");
    await ev("window.__dialogResult = 'C:\\\\모의\\\\도면B'");
    await click("[data-key=dirs] [data-act=add]");
    check("검색 폴더 두 개 추가, 순위 칸", (await dirRows()).join() === "C:\\모의\\도면A,C:\\모의\\도면B" && (await ev("document.querySelector('[data-key=dirs] .dp-tr').children[0].textContent")) === "1");
    await click("[data-key=dirs] [data-act=add]");  // 같은 폴더(B) 한 번 더
    check("같은 폴더를 또 넣으면 늘지 않음", (await dirRows()).length === 2);
    await click("[data-key=dirs] .dp-tr", 1); await click("[data-key=dirs] [data-act=up]");
    check("▲ 로 순위 바꿈", (await dirRows()).join() === "C:\\모의\\도면B,C:\\모의\\도면A");
    await click("[data-key=dirs] [data-act=del]");
    check("선택 삭제", (await dirRows()).length === 1);
    await ev("window.__dialogResult = 'C:\\\\모의\\\\도면A'"); await click("[data-key=dirs] [data-act=add]");
    await ev("window.__dialogResult = 'D:\\\\모의\\\\BOM.xlsx'");
    await clickText(".dp-pathrow .btn", "찾아보기");
    check("엑셀 [찾아보기] 가 경로를 채움", (await val("[data-key=excel]")) === "D:\\모의\\BOM.xlsx");

    // 되돌리기 — 입력값 바꾸고 칸 밖을 눌러 포커스를 뺀 뒤 Ctrl+Z
    await T.type("[data-key=exts]", ".pdf"); await click(".dp-head"); await sleep(450);
    check("확장자를 바꿈", (await val("[data-key=exts]")) === ".pdf");
    await pressCtrl("z", "KeyZ", 90); await sleep(200);
    check("Ctrl+Z 로 확장자가 되돌아감", (await val("[data-key=exts]")) === ".pdf, .dwg", await val("[data-key=exts]"));
    await pressCtrl("y", "KeyY", 89); await sleep(200);
    check("Ctrl+Y 로 다시 함", (await val("[data-key=exts]")) === ".pdf");
    await T.type("[data-key=exts]", ".pdf, .dwg"); await click(".dp-head"); await sleep(300);

    // 실행 — 필수 칸
    await ev("(() => { const e = document.querySelector('[data-key=excel]'); e.value = ''; e.dispatchEvent(new Event('input')); })()");
    await click("[data-act=run]");
    check("엑셀 없이 [실 행] → 안내 상자", (await T.dlgTitle()) === "도면 복사" && (await T.dlgText()).includes("엑셀 파일을 선택하세요"));
    await T.dlgBtn("확인");
    await ev("window.__dialogResult = 'D:\\\\모의\\\\BOM.xlsx'"); await clickText(".dp-pathrow .btn", "찾아보기");
    await ev("(() => { const e = document.querySelector('[data-key=write_col]'); e.value = '1K'; })()");
    await click("[data-act=run]");
    check("열 글자가 틀리면 막고 안내", (await T.dlgText()).includes("경로 열은 엑셀 열 글자로 적으세요"), await T.dlgText());
    await T.dlgBtn("확인");
    await T.type("[data-key=write_col]", "K");

    // 실행 — 성공
    await click("[data-act=run]");
    await waitFor("document.querySelector('.scrim')", 4000);
    const sec = await lastSection();
    check("process 에 화면 값이 넘어감(dirs·source_col·excel·path_type)", sec && sec.dirs.join() === "C:\\모의\\도면A" && sec.source_col === "E" && sec.excel === "D:\\모의\\BOM.xlsx" && sec.path_type === "file" && sec.write_col === "K", JSON.stringify(sec));
    check("완료 상자에 결과 파일", (await T.dlgTitle()) === "완료" && (await T.dlgText()).includes("BOM_경로추가.xlsx"));
    await T.dlgBtn("확인");
    check("로그에 진행·결과 줄, 막대 글 '완료'", (await logText()).includes("ABC-001") && (await logText()).includes("찾음 6건") && (await barLabels())[0] === "완료", (await barLabels()).join());
    check("결과 폴더 단추가 켜짐 · 실행·중지 상태 복귀", !(await ev("document.querySelector('[data-act=open-out]').disabled")) && (await ev("document.querySelector('[data-act=stop]').disabled")) && !(await ev("document.querySelector('[data-act=run]').disabled")));
    check("분류 배포 엑셀에 결과 파일이 자동 등록됨(원본 register_result_excel)", (await val("[data-key=cls_excel]")) === "D:\\모의\\BOM_경로추가.xlsx", await val("[data-key=cls_excel]"));
    check("설정이 저장됨(실행 전 saveSettings)", (await settingsOf()).dirs.join() === "C:\\모의\\도면A" && (await settingsOf()).excel === "D:\\모의\\BOM.xlsx");
    await click("[data-act=open-out]");
    check("결과 폴더 열기 → shell_open 호출", (await calls()).includes("shell_open"));
    await shot("01-done");

    // 중지
    await ev("window.__dp.hold = true");
    await click("[data-act=run]");
    await waitFor("document.querySelector('[data-act=stop]') && !document.querySelector('[data-act=stop]').disabled", 3000);
    check("실행 중엔 [실 행] 이 꺼지고 [중지] 가 켜짐", (await ev("document.querySelector('[data-act=run]').disabled")) && !(await ev("document.querySelector('[data-act=stop]').disabled")));
    await click("[data-act=stop]");
    await waitFor("document.querySelector('.scrim')", 4000);
    check("[중지] → cancel 호출 · 막대 글 '중지됨'", (await ev("window.__dp.cancelled.length")) === 1 && (await barLabels())[0] === "중지됨", (await barLabels()).join());
    await T.dlgBtn("확인");
    await ev("window.__dp.hold = false");

    // 찾은 도면 0개 — '완료' 대신 '확인 필요' 와 까닭
    await ev("window.__dp.warn = true");
    await click("[data-act=run]");
    await waitFor("document.querySelector('.scrim')", 4000);
    check("찾은 도면 0개 → 상자 제목 '확인 필요' + 까닭 · 막대 글 '확인 필요'", (await T.dlgTitle()) === "확인 필요" && (await T.dlgText()).includes("찾은 도면이 0개") && (await barLabels())[0] === "확인 필요", (await T.dlgTitle()) + " / " + (await barLabels()).join());
    await T.dlgBtn("확인");

    // 오류 — 검색된 파일이 없음 → 옵션 구역을 펼친다
    await clickText(".dp-fold-head", "엑셀 열"); // 접기
    await ev("window.__dp.fail = '검색된 파일이 없습니다. 검색 폴더·확장자를 확인하세요.'");
    await click("[data-act=run]");
    await waitFor("document.querySelector('.scrim')", 4000);
    check("오류 상자 + 로그 [오류] + 옵션 구역이 펼쳐짐", (await T.dlgTitle()) === "오류" && (await logText()).includes("[오류]") && (await ev("document.querySelector('.dp-fold-head[aria-expanded=true]') !== null")));
    await T.dlgBtn("확인");

    // 대체 문구 창
    await click("[data-act=subst]");
    check("대체 문구 창이 뜸 + 기본 규칙 한 줄", (await T.dlgTitle()) === "대체 문구" && (await ev("document.querySelectorAll('.dp-subst .dp-tr').length")) === 1);
    await T.type(".dp-subst input[aria-label='찾을 문구 A']", "AB1"); await T.type(".dp-subst input[aria-label='대체 B']", "AB2");
    await T.key("Enter", "Enter", 13);
    check("Enter 로 규칙 추가(두 줄)", (await ev("document.querySelectorAll('.dp-subst .dp-tr').length")) === 2);
    await T.type(".dp-subst input[aria-label='찾을 문구 A']", "AB2"); await T.type(".dp-subst input[aria-label='대체 B']", "AB2"); await T.key("Enter", "Enter", 13);
    check("A=B 는 거절 문구", (await ev("document.querySelector('.dp-submsg').textContent")).includes("같습니다"));
    await T.dlgBtn("저장");
    check("저장 → 설정에 두 줄 · 안내 글에 AB1=AB2", (await settingsOf()).subst.length === 2 && (await ev("document.querySelector('.dp-substlabel').textContent")).includes("AB1=AB2") && !(await T.dlgOpen()));

    // 제외 폴더 창
    await clickText(".dp-fold-head", "파일 복사");
    await click("[data-act=excl]");
    check("제외 폴더 창: 정확히 일치·단어 포함 두 목록", (await T.dlgTitle()) === "제외 폴더 규칙" && (await ev("document.querySelectorAll('.dp-rulebox').length")) === 2, `${await T.dlgTitle()} / 규칙 상자 ${await ev("document.querySelectorAll('.dp-rulebox').length")} / ${(await T.consoleErrors).join(" ; ")} / ${JSON.stringify(await center("[data-act=excl]"))}`);
    await T.type(".dp-rulebox[data-key=excl_contains] input", "폐기, 임시|OLD"); await T.key("Enter", "Enter", 13);
    check("단어 포함은 쉼표·| 로 나눠 세 줄", (await ev("document.querySelectorAll('.dp-rulebox[data-key=excl_contains] .dp-tr').length")) === 3);
    await T.dlgBtn("저장");
    check("저장 → excl_contains 세 줄 · 단추 글 갱신", (await settingsOf()).excl_contains.length === 3 && (await ev("document.querySelector('[data-act=excl]').textContent")).includes("포함 3"));

    // 끌어놓기(틀이 보내는 drawbom:drop)
    await ev("window.dispatchEvent(new CustomEvent('drawbom:drop', { detail: { paths: ['E:\\\\모의\\\\다른BOM.xlsx', 'E:\\\\모의\\\\폴더C', 'E:\\\\모의\\\\메모.txt'], x: 10, y: 10 } }))");
    await sleep(200);
    check("끌어놓기: 엑셀·폴더 추가, 건너뜀 안내", (await val("[data-key=excel]")) === "E:\\모의\\다른BOM.xlsx" && (await dirRows()).includes("E:\\모의\\폴더C") && (await ev(NOTICE)).includes("건너뜀"));

    // 분류 배포
    await click("[data-act=classify]");
    check("[분류 배포] 가 아래 구역을 펼침", await ev("document.querySelector('.dp-cls').classList.contains('open')"));
    await click("[data-act=read]");
    await waitFor("document.querySelectorAll('.dp-cls-table .dp-tr').length === 4", 3000);
    check("분류명칭 읽기 → 네 줄, 폴더 미지정 표시", (await ev("document.querySelectorAll('.dp-cls-table .dp-tr').length")) === 4 && (await ev("document.querySelector('.dp-cls-table .dp-tr').textContent")).includes("미지정"));
    await T.type("[aria-label='배포 제외 분류명칭']", "사급");
    await sleep(200);
    check("제외 단어에 걸린 분류는 흐리게", (await ev("[...document.querySelectorAll('.dp-cls-table .dp-tr')].filter((r) => r.classList.contains('st-흐림')).map((r) => r.children[0].textContent).join()")) === "사급");
    await ev("window.__dialogResult = 'C:\\\\모의\\\\가공품폴더'");
    { const c = await center(".dp-cls-table .dp-tr", 0); await T.clickAt(c.x, c.y); await T.send("Input.dispatchMouseEvent", { type: "mousePressed", x: c.x, y: c.y, button: "left", buttons: 1, clickCount: 1 }); await T.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: c.x, y: c.y, button: "left", buttons: 0, clickCount: 1 }); await T.send("Input.dispatchMouseEvent", { type: "mousePressed", x: c.x, y: c.y, button: "left", buttons: 1, clickCount: 2 }); await T.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: c.x, y: c.y, button: "left", buttons: 0, clickCount: 2 }); await sleep(250); }
    check("행 더블클릭 → 폴더 지정", (await ev("document.querySelector('.dp-cls-table .dp-tr').children[2].textContent")) === "C:\\모의\\가공품폴더", await ev("document.querySelector('.dp-cls-table .dp-tr').children[2].textContent"));
    await click("[data-act=cls-run]");
    check("지정 안 한 분류가 있으면 확인 상자", (await T.dlgTitle()) === "폴더 미지정" && (await T.dlgText()).includes("2개"), await T.dlgText());
    await T.dlgBtn("취소");
    check("취소하면 실행하지 않음", (await ev("window.__dp.runs.filter((r) => r.kind === 'distribute').length")) === 0);
    await click("[data-act=cls-run]"); await T.dlgBtn("계속");
    await waitFor("document.querySelector('.scrim')", 4000);
    const dist = await ev("window.__dp.runs.filter((r) => r.kind === 'distribute').pop()?.args");
    check("distribute 인자: 엑셀·작업 폴더·분류 폴더 지정", dist && dist.classify.class_map["가공품"] === "C:\\모의\\가공품폴더" && dist.excel === "D:\\모의\\BOM_경로추가.xlsx" && dist.classify.work_dir === "E:\\모의\\도면파일" && dist.date_dir === "1122", JSON.stringify(dist));
    check("배포 완료 상자", (await T.dlgTitle()) === "완료" && (await T.dlgText()).includes("19건"));
    await T.dlgBtn("확인");
    check("배포 기록이 저장되고 [배포 폴더 다시 열기] 가 켜짐", (await settingsOf()).last_distribute?.dirs?.length === 2 && !(await ev("document.querySelector('[data-act=reopen]').disabled")) && (await ev("document.querySelector('.dp-reopenlab').textContent")).includes("폴더 2개"));
    await click("[data-act=reopen]");
    check("다시 열기 → 폴더 2곳을 엶", (await ev("window.__dp.opened.length")) === 2);
    await ev("window.__dp.warn = true");
    await click("[data-act=cls-run]"); await T.dlgBtn("계속"); await waitFor("document.querySelector('.scrim')", 4000);
    check("분류 배포 0건 → 상자 제목 '확인 필요' + 까닭 · 저장된 배포 기록은 그대로", (await T.dlgTitle()) === "확인 필요" && (await T.dlgText()).includes("복사된 파일이 0개") && (await settingsOf()).last_distribute?.dirs?.length === 2, await T.dlgTitle());
    await T.dlgBtn("확인");
    await ev("window.__dp.dirs = 12"); await ev("window.__dp.opened.length = 0");
    await click("[data-act=cls-run]"); await T.dlgBtn("계속"); await waitFor("document.querySelector('.scrim')", 3000); await T.dlgBtn("확인");
    await sleep(300);
    check("폴더가 많으면 목록 창(열두 줄)", (await T.dlgTitle()).includes("12곳") && (await ev("document.querySelectorAll('.dp-folderlist .dp-tr').length")) === 12);
    await sleep(200);
    check("목록 창: 파일 수가 채워짐", (await ev("document.querySelector('.dp-folderlist .dp-tr').children[1].textContent")).includes("파일"));
    await T.audit("목록 창 열림(배경 포함)");
    await shot("02-folderlist");
    await T.dlgBtn("모두 열기"); await sleep(200);
    check("[모두 열기] → open_all", (await calls()).includes("drawing_path_open_all"));
    await T.dlgBtn("닫기");
    check("저장된 분류별 폴더 지정(classify 섹션)", (await settingsOf("classify")).class_map["가공품"] === "C:\\모의\\가공품폴더");
    await T.audit("분류 구역 펼침");
    await shot("03-classify");

    // 크기별 겹침·넘침
    for (const [w, h, k, name] of SIZES) {
      await size(w, h); await T.font(k); await sleep(150);
      await T.audit(name + " (분류 구역 펼침)");
    }
    await size(900, 600); await T.font(1.6); await sleep(200);
    await shot("04-narrow-160");
    // 접었을 때
    await size(1360, 860); await T.font(1); await sleep(150);
    await clickText(".dp-fold-head", "분류명칭별 배포");
    await T.audit("분류 구역 접음 1360×860");

    // 설정 저장 단추
    await click("[data-act=save]");
    check("[설정 저장] → 저장 안내", (await T.dlgTitle()) === "저장"); await T.dlgBtn("확인");
    check("콘솔 오류 없음", (await T.consoleErrors).length === 0, (await T.consoleErrors).join(" / "));
  } catch (e) {
    check("시험 도중 예외 없음", false, String(e.stack || e));
    try { await T.shot("zz-fail"); } catch { /* 무시 */ }
  }
  process.exit((await T.finish()) ? 0 : 1);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await main();
