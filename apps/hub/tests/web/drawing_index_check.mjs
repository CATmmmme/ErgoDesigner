// 도면 검색 화면 시험 — 헤드리스 크롬 + 모의 명령(mock_drawing_index.js)으로 실제 마우스·키보드를 눌러 본다. 겹침·넘침은 1360×860 · 900×600 · 글자 130% · 160% + 칸을 나눈 좁은 폭.
// 진짜 색인 파일·진짜 DWG 미리보기·탐색기 열기는 여기서 보지 않는다(Rust 시험·윈도 실기 시험이 본다).
// 사용: node tests/web/drawing_index_check.mjs <크롬 경로> <캡처 폴더>
import { setup } from "./drawing_path_check.mjs";
import { sleep } from "./cdp.mjs";
import { NOTICE } from "./harness.mjs";

const TOOL = { key: "drawing_index", ready: ".t-drawing-path .di-top", root: ".t-drawing-path.di-root" };
const SIZES = [[1360, 860, 1, "1360×860"], [900, 600, 1, "900×600"], [1360, 860, 1.3, "1360×860 글자 130%"], [900, 600, 1.6, "900×600 글자 160%"]];

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/drawing_index_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await setup(chrome, outDir, { tool: TOOL });
const { check, ev, shot, size, waitFor, calls, texts } = T;
const click = (...a) => T.click(...a), clickText = (...a) => T.clickText(...a);
const rowsText = () => ev("[...document.querySelectorAll('.di-table .dp-tb .dp-tr')].map((r) => r.children[0].textContent)");
const count = () => ev("document.querySelector('.di-count').textContent");
const say = () => ev(NOTICE);
const drawerOpen = () => ev("!document.querySelector('.di-drawer').hidden");
const lastSearch = () => ev("window.__di.searches[window.__di.searches.length - 1]");
const press = (k, code, vk, mod = 0) => T.key(k, code, vk, mod);
const typeQuery = async (t) => { await T.type(".di-query", t); await sleep(400); };

try {
  await size(1360, 860);
  check("도구 열기 → 화면이 뜸", await T.open("window.__di.flags = {}"), "도면 검색 탭이 안 열림");
  await waitFor("document.querySelector('.di-count').textContent !== '색인 읽는 중…'", 5000);
  check("색인을 읽고 나면 건수 줄·색인 상태 줄", (await count()).startsWith("검색어를 입력하세요. 색인 4") && (await ev("document.querySelector('.di-index').textContent")).includes("대상 폴더 3개 중 2개 훑음"), await count());
  check("대상 폴더 칩 셋(건너뜀 표시 포함)", (await ev("[...document.querySelectorAll('.di-chip')].map((c) => c.textContent).join('|')")) === "도면A|도면B|도면C (건너뜀)");
  check("처음 안내: 상태 줄 '검색어를 입력하세요.'", (await say()) === "검색어를 입력하세요.", await say());
  check("아래 줄 단추 여섯", (await texts(".di-bar .btn")).join("|") === "경로색인|취소|대상 폴더…|규칙 편집…|엑셀로 내보내기|엑셀 열기");
  check("취소·엑셀 열기는 꺼져 있고 내보내기는 켜져 있음", (await ev("document.querySelector('[data-act=cancel]').disabled && document.querySelector('[data-act=xlsx]').disabled && !document.querySelector('[data-act=export]').disabled")));
  await T.audit("처음");

  // 검색
  await typeQuery("제품001");
  check("검색어를 치면 결과 한 줄(제품명 완전 일치는 초록 '완료')", (await rowsText()).join() === "제품001" && (await ev("document.querySelector('.di-table .dp-tr').classList.contains('st-완료')")), (await rowsText()).join());
  check("건수 줄 '1건 중 1건 표시'", (await count()) === "1건 중 1건 표시");
  check("대상 폴더 색 띠(--tint)가 줄에 붙음", (await ev("document.querySelector('.di-table .dp-tr').classList.contains('tinted') && !!document.querySelector('.di-table .dp-tr').style.getPropertyValue('--tint')")));
  check("처음 줄은 골라져 있으나 상세 창은 닫혀 있음", (await ev("document.querySelector('.di-table .dp-tr').classList.contains('sel')")) && !(await drawerOpen()));
  await click(".di-table .dp-tr", 0);
  await waitFor("!document.querySelector('.di-drawer').hidden", 2000);
  await sleep(250);
  check("줄을 누르면 상세 창이 열림 — 제목·단추 넷·이름·경로·미리보기 그림 둘(폴더 줄)", (await drawerOpen()) && (await ev("document.querySelector('.di-dtitle').textContent")) === "제품001" && (await ev("document.querySelectorAll('.di-drawer [data-act^=d-]').length")) === 4 && (await ev("document.querySelectorAll('.di-pimg').length")) === 2 && (await ev("document.querySelector('.di-drawer').textContent")).includes("이름: 제품001"));
  await T.audit("상세 창 열림");
  await shot("01-drawer");
  await click("[data-act=drawer-close]");
  check("상세 창 ✕ 로 닫음", !(await drawerOpen()));
  await T.type(".di-query", "가나"); await sleep(400);
  check("공백·부분 일치: 가나 → 여러 줄", (await rowsText()).length > 5 && (await count()).includes("건 중"));
  await click(".di-table .dp-tr", 0);
  { const c = await T.center(".di-table .dp-tr", 2); await T.send("Input.dispatchMouseEvent", { type: "mousePressed", x: c.x, y: c.y, button: "left", buttons: 1, clickCount: 1, modifiers: 2 }); await T.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: c.x, y: c.y, button: "left", buttons: 0, clickCount: 1, modifiers: 2 }); await sleep(250); }
  check("Ctrl+클릭으로 여러 줄 → 상세 제목 '2개'", (await ev("document.querySelector('.di-dtitle').textContent")) === "2개" && (await ev("document.querySelectorAll('.di-table .dp-tr.sel').length")) === 2);
  await click("[data-act=drawer-close]");

  // 칩으로 거르기
  await click(".di-chip", 0);
  const sa = await lastSearch();
  check("칩을 끄면 그 대상 폴더를 뺀 채 다시 검색", sa.disabled.join() === "D:\\모의\\도면A" && (await rowsText()).every((n) => !n.startsWith("BRACKET")) && (await ev("document.querySelector('.di-chip').getAttribute('aria-pressed')")) === "false", JSON.stringify(sa));
  await click(".di-chip", 0);
  check("다시 켜면 돌아옴", (await lastSearch()).disabled.length === 0);

  // .DWG 검색 · 상세 패널
  await click("[data-key=dwg]");
  await sleep(500);
  check(".DWG 검색: 저장·첫 칸 머리 '파일 이름'·.dwg 줄", (await ev("window.__di.flags.dwg_search")) === true && (await ev("document.querySelector('.di-table .dp-hc span').textContent")) === "파일 이름" && (await rowsText()).every((n) => n.endsWith(".dwg")), (await rowsText()).slice(0, 2).join());
  check(".DWG 검색: 검색창 안내가 바뀜", (await ev("document.querySelector('.di-query').placeholder")).startsWith("DWG 파일 이름"));
  // R0666 결함 찾기: DWG 보기 상세 패널 — 미리보기 그림 하나만 있을 때 자리 채움 null 이 글자 "null" 로 들어가던 결함
  await typeQuery("제품001"); await click(".di-table .dp-tr", 0);
  await waitFor("!document.querySelector('.di-drawer').hidden && document.querySelectorAll('.di-pimg').length > 0", 3000); await sleep(250);
  check("DWG 보기 상세 패널: 미리보기 그림 하나 · 패널 글에 'null' 없음", (await ev("document.querySelectorAll('.di-pimg').length")) === 1 && !(await ev("document.querySelector('.di-drawer').textContent")).includes("null"), await ev("document.querySelector('.di-preview').textContent"));
  await shot("hub-dark-preview");
  await ev("document.documentElement.setAttribute('data-theme', 'light'), true"); await sleep(250);
  await shot("hub-light-preview");
  await ev("document.documentElement.removeAttribute('data-theme'), true");
  await click("[data-act=drawer-close]"); await T.type(".di-query", "제품0"); await sleep(400);
  // 폴더 열기 1.44.0(R0722) — DWG 줄: [열기] = 파일(연결 프로그램 — 탐색기 탭 아님), [폴더 열기] = 든 폴더를 탐색기 탭으로 + 그 파일을 고름
  await ev("window.__di.opened.length = 0; window.__di.shown.length = 0");
  await click(".di-table .dp-tr", 0, "right"); await clickText(".menu .mi", "열기"); await sleep(300);
  check("DWG 줄 [열기] → 파일 열기(is_file)·탐색기 탭 열기 없음", (await ev("window.__di.opened.length")) === 1 && (await ev("window.__di.opened[0].is_file")) === true && (await ev("window.__di.shown.length")) === 0, JSON.stringify(await ev("window.__di.opened")));
  await click(".di-table .dp-tr", 0, "right"); await clickText(".menu .mi", "폴더 열기"); await sleep(300);
  check("DWG 줄 [폴더 열기] → 든 폴더를 탐색기 탭으로 + 그 파일 고르기", JSON.stringify(await ev("window.__di.shown")) === JSON.stringify([{ path: "D:\\모의\\도면A\\가나\\제품001", select: "제품001.dwg" }]), JSON.stringify(await ev("window.__di.shown")));
  await click("[data-key=dwg]"); await sleep(400);
  check("끄면 제품명 머리로 돌아옴", (await ev("document.querySelector('.di-table .dp-hc span').textContent")) === "제품명" && (await ev("window.__di.flags.dwg_search")) === false);
  await click(".di-table .dp-tr", 0); await sleep(200);
  check("상세 패널 체크를 끄면 닫히고 저장됨", await (async () => { await click("[data-key=panel]"); await sleep(250); return !(await drawerOpen()) && (await ev("window.__di.flags.detail_panel")) === false; })());
  await click(".di-table .dp-tr", 1); await sleep(200);
  check("패널이 꺼져 있으면 줄을 골라도 안 열림", !(await drawerOpen()));
  await click("[data-key=panel]"); await sleep(250);
  check("다시 켜면 지금 고른 줄로 열림", await drawerOpen());
  await click("[data-act=drawer-close]");

  // 키보드
  await typeQuery("제품0");
  await click(".di-top .btn:last-child"); await sleep(300);  // 지우기
  check("[지우기] → 검색어·결과 비움", (await ev("document.querySelector('.di-query').value")) === "" && (await rowsText()).length === 0);
  await typeQuery("제품00");
  await ev("document.querySelector('.di-query').blur()");
  await press("f", "KeyF", 70, 2); await sleep(150);
  check("Ctrl+F → 검색창으로", (await ev("document.activeElement === document.querySelector('.di-query')")));
  await press("ArrowDown", "ArrowDown", 40); await sleep(120);
  check("↓ → 선택 줄이 아래로", (await ev("[...document.querySelectorAll('.di-table .dp-tr')].findIndex((r) => r.classList.contains('sel'))")) === 1);
  await ev("window.__di.opened.length = 0; window.__di.shown.length = 0");
  await press("Enter", "Enter", 13); await sleep(250);
  check("Enter → 고른 줄 폴더 열기(open_target → 탐색기 탭으로 show_folder, 고르기 없음)", (await ev("window.__di.opened.length")) === 1 && (await calls()).includes("drawing_index_show_folder") && (await ev("window.__di.shown.length")) === 1 && (await ev("window.__di.shown[0].select")) === null && (await say()).startsWith("여는 중: "), await say());
  check("열면서 최근 검색어에 더함", (await ev("window.__di.recent?.[0] || ''")) === "제품00");
  await press("Escape", "Escape", 27); await sleep(200);
  check("Esc 첫 번 → 상세 창만 닫힘(검색어는 그대로)", !(await drawerOpen()) && (await ev("document.querySelector('.di-query').value")) === "제품00");
  await press("Escape", "Escape", 27); await sleep(200);
  check("Esc 둘째 번 → 검색어 지움", (await ev("document.querySelector('.di-query').value")) === "");
  await click(".di-top .btn:nth-child(2)");
  check("최근 검색어 메뉴", (await texts(".menu .mi")).includes("제품00"), (await texts(".menu .mi")).join());
  await clickText(".menu .mi", "제품00"); await sleep(400);
  check("최근 검색어를 고르면 그 말로 검색", (await ev("document.querySelector('.di-query').value")) === "제품00" && (await rowsText()).length > 0);

  // 없는 폴더 열기 · 우클릭 메뉴 · 복사
  await typeQuery("없는제품");
  { const c = await T.center(".di-table .dp-tr", 0); await T.clickAt(c.x, c.y); await T.send("Input.dispatchMouseEvent", { type: "mousePressed", x: c.x, y: c.y, button: "left", buttons: 1, clickCount: 1 }); await T.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: c.x, y: c.y, button: "left", buttons: 0, clickCount: 1 }); await T.send("Input.dispatchMouseEvent", { type: "mousePressed", x: c.x, y: c.y, button: "left", buttons: 1, clickCount: 2 }); await T.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: c.x, y: c.y, button: "left", buttons: 0, clickCount: 2 }); await sleep(300); }
  check("더블클릭: 폴더가 없으면 '폴더 없음' 안내", (await T.dlgTitle()) === "폴더 없음" && (await T.dlgText()).includes("[경로색인] 을 권합니다"), await T.dlgTitle());
  await T.dlgBtn("확인");
  await typeQuery("제품001");
  await click(".di-table .dp-tr", 0, "right");
  check("우클릭 메뉴: 열기·상위·복사 항목", (await texts(".menu .mi")).join("|").includes("폴더 열기") && (await texts(".menu .mi")).join("|").includes("경로 복사") && (await texts(".menu .mi")).join("|").includes("칸 폭 기본값으로"), (await texts(".menu .mi")).join("|"));
  await shot("02-menu");
  await clickText(".menu .mi", "경로 복사"); await sleep(250);
  check("경로 복사 → 클립보드·안내", (await ev("window.__clip")) === "D:\\모의\\도면A\\다라\\제품001" || (await ev("window.__clip")).includes("제품001"), await ev("window.__clip"));
  await click(".di-table .dp-tr", 0, "right"); await clickText(".menu .mi", "폴더 복사"); await sleep(250);
  check("폴더 복사 → copy_files 호출", (await ev("window.__di.copied.length")) === 1 && (await say()).includes("탐색기에 붙여넣으세요"), await say());
  await click(".di-table .dp-tr", 0); await press("c", "KeyC", 67, 2 | 8); await sleep(200);
  check("Ctrl+Shift+C → 경로 글자 복사", (await say()).startsWith("경로 1개를 복사했습니다"), await say());

  // 폴더 열기 1.44.0(R0722) — 원본 TabOpenTest: [상위 폴더 열기]는 윗 폴더 + 그 항목 고르기, 서버 경로여도 고를 이름 유지, 실패는 '열기 실패'
  await ev("window.__di.shown.length = 0");
  await click(".di-table .dp-tr", 0, "right"); await clickText(".menu .mi", "상위 폴더 열기"); await sleep(300);
  check("[상위 폴더 열기] → 윗 폴더를 열고 그 폴더 이름을 고름", JSON.stringify(await ev("window.__di.shown")) === JSON.stringify([{ path: "D:\\모의\\도면A\\가나", select: "제품001" }]), JSON.stringify(await ev("window.__di.shown")));
  await ev("window.__di.srv = true; window.__di.shown.length = 0");
  await click(".di-table .dp-tr", 0, "right"); await clickText(".menu .mi", "상위 폴더 열기"); await sleep(300);
  check("서버 주소 경로로 바뀌어도 고를 이름은 그대로", JSON.stringify(await ev("window.__di.shown")) === JSON.stringify([{ path: "\\\\모의서버\\공유\\가나", select: "제품001" }]), JSON.stringify(await ev("window.__di.shown")));
  await ev("window.__di.srv = false; window.__di.showFail = '창 못 띄움'");
  await click(".di-table .dp-tr", 0, "right"); await clickText(".menu .mi", "폴더 열기"); await sleep(300);
  check("탐색기 열기가 실패하면 '열기 실패' 안내(경로·까닭)", (await T.dlgTitle()) === "열기 실패" && (await T.dlgText()).includes("창 못 띄움"), await T.dlgTitle());
  await T.dlgBtn("확인");
  await ev("window.__di.showFail = null");

  // 열 폭
  const w0 = await ev("document.querySelector('.di-table .dp-hc').getBoundingClientRect().width");
  { const g = await T.center(".di-table .dp-colgrip", 0); await T.drag(g.x, g.y, g.x + 60, g.y); }
  const w1 = await ev("document.querySelector('.di-table .dp-hc').getBoundingClientRect().width");
  check("제품명 칸 폭을 끌어 늘리고 저장", w1 > w0 + 40 && (await ev("Object.entries(window.__ui.columns).some(([k, v]) => k.endsWith('.result') && Array.isArray(v) && v[0] > 280)")), `${w0} → ${w1}`);
  await click("[data-act=cols]");
  check("[칸 폭 기본값] → 처음 폭", Math.abs((await ev("document.querySelector('.di-table .dp-hc').getBoundingClientRect().width")) - w0) < 2);

  // 경로색인
  await ev("window.__di.hold = true");
  await click("[data-act=scan]");
  await waitFor("document.querySelector('[data-act=scan]').disabled", 2000);
  check("경로색인 중: [경로색인] 꺼짐·[취소] 켜짐·진행 글", (await ev("document.querySelector('[data-act=scan]').disabled && !document.querySelector('[data-act=cancel]').disabled")) && (await ev("document.querySelector('.di-progress').textContent")).includes("훑은 폴더 12"), await ev("document.querySelector('.di-progress').textContent"));
  await typeQuery("제품001");
  check("훑는 동안에도 이전 색인으로 검색됨", (await rowsText()).join() === "제품001");
  await click("[data-act=cancel]"); await sleep(400);
  check("[취소] → '취소됨' 글·상태 줄", (await ev("document.querySelector('.di-progress').textContent")).startsWith("취소됨") && (await say()) === "취소됨" && !(await ev("document.querySelector('[data-act=scan]').disabled")));
  await ev("window.__di.hold = false; window.__di.fail = '대상 폴더가 없어 훑을 수 없습니다.'");
  await click("[data-act=scan]"); await waitFor("document.querySelector('.scrim')", 3000);
  check("오류 → 진행 줄 '오류: …'·안내 상자", (await T.dlgTitle()) === "오류" && (await ev("document.querySelector('.di-progress').textContent")).startsWith("오류: "));
  await T.dlgBtn("확인");
  await click("[data-act=scan]"); await waitFor("document.querySelector('.di-progress').textContent.startsWith('경로색인 완료')", 4000);
  await sleep(500);
  check("경로색인 완료 → 요약·건너뜀 목록·색인 건수 갱신", (await ev("document.querySelector('.di-progress').textContent")).includes("건너뛴 대상 폴더 1개") && (await ev("document.querySelector('.di-index').textContent")).includes("색인 45건") && (await say()).includes("대상 폴더 1개 건너뜀"), await say());
  check("완료 뒤 검색이 새 색인으로 다시 돌고 새 줄이 강조됨", (await rowsText()).join() === "제품001");
  await shot("03-scan-done");

  // 엑셀
  await click("[data-act=export]"); await waitFor("window.__di.exported > 0", 3000); await sleep(300);
  check("엑셀로 내보내기 → 안내·[엑셀 열기] 켜짐", (await say()).startsWith("엑셀로 내보냈습니다(45건)") && !(await ev("document.querySelector('[data-act=xlsx]').disabled")), await say());
  await ev("window.__calls.length = 0");
  await click("[data-act=xlsx]");
  check("[엑셀 열기] → shell_open", (await calls()).includes("shell_open"));

  // 대상 폴더 창
  await click("[data-act=roots]");
  check("대상 폴더 창: 목록 둘·결과 표 셋(경고·오류 줄 색)", (await T.dlgTitle()).startsWith("대상 폴더") && (await ev("document.querySelectorAll('.di-rootsdlg [data-act=add]').length")) === 1 && (await ev("document.querySelectorAll('.di-rootsdlg .dp-listed .dp-tr').length")) === 2 && (await ev("document.querySelectorAll('.di-roots-table .dp-tr').length")) === 3 && (await ev("document.querySelectorAll('.di-roots-table .dp-tr.st-경고, .di-roots-table .dp-tr.st-오류').length")) === 2);
  await T.type(".di-rootsdlg input[aria-label='대상 폴더 경로 입력']", '"D:\\모의\\도면A"'); await T.key("Enter", "Enter", 13);
  check("이미 있는 폴더는 안 늘고 안내", (await ev("document.querySelectorAll('.di-rootsdlg .dp-listed .dp-tr').length")) === 2 && (await say()).startsWith("이미 목록에 있습니다"), await say());
  await T.type(".di-rootsdlg input[aria-label='대상 폴더 경로 입력']", "F:\\모의\\도면D"); await T.key("Enter", "Enter", 13); await sleep(250);
  check("새 폴더는 추가·저장(roots_save)", (await ev("document.querySelectorAll('.di-rootsdlg .dp-listed .dp-tr').length")) === 3 && (await ev("window.__di.roots.length")) === 3 && (await ev("window.__di.lastStatusArgs.roots.length")) === 3);
  await ev("window.__dialogResult = 'G:\\\\모의\\\\도면E'");
  await click(".di-rootsdlg [data-act=add]"); await sleep(250);
  check("[폴더 추가…] → 폴더 고르기로 추가", (await ev("window.__di.roots.length")) === 4);
  await click(".di-rootsdlg .dp-listed .dp-tr", 3); await click(".di-rootsdlg .dp-listed [data-act=del]"); await sleep(200);
  await click(".di-rootsdlg .dp-listed .dp-tr", 2); await click(".di-rootsdlg .dp-listed [data-act=del]"); await sleep(250);
  check("선택 삭제 → 둘로 돌아가고 저장", (await ev("window.__di.roots.join('|')")) === "D:\\모의\\도면A|D:\\모의\\도면B");
  await T.audit("대상 폴더 창 열림(배경)");
  await shot("04-roots");
  await T.dlgBtn("닫기");

  // 규칙 창
  await click("[data-act=rules]");
  check("규칙 창: 정확히 일치·단어 포함 목록 · 검색 설정 · 자동 경로색인 · 서버 주소 링크", (await T.dlgTitle()).startsWith("규칙 편집") && (await ev("document.querySelectorAll('.di-rulesdlg .dp-rulebox').length")) === 2 && (await ev("document.querySelector('.di-rulesdlg [data-key=max_view]').value")) === "500" && (await ev("document.querySelector('.di-rulesdlg [data-key=auto]').checked")) === true && (await ev("document.querySelector('.di-rulesdlg [data-key=server]').checked")) === true);
  await T.type(".di-rulesdlg .dp-rulebox[data-key=exclude_classes] input", "공용"); await T.key("Enter", "Enter", 13);
  await T.type(".di-rulesdlg [data-key=max_view]", "300");
  await click(".di-rulesdlg [data-key=auto]");
  await T.audit("규칙 창 열림(배경)");
  await shot("05-rules");
  await T.dlgBtn("저장"); await sleep(400);
  const sr = await ev("window.__di.savedRules");
  check("규칙 저장 → 값이 넘어가고 상태 줄 '규칙을 저장했습니다.'", sr && sr.exclude_classes.join() === "공용" && sr.exclude_keywords.join() === "폐기" && sr.max_results_view === 300 && sr.auto_index === false && (await say()) === "규칙을 저장했습니다.", JSON.stringify(sr));

  // 다른 창이 바꾼 색인 · 자동 경로색인
  await ev("window.__di.reload = { changed: true, count: 77 }");
  await waitFor(NOTICE.replace("m.toastHistory().at(-1)?.text ?? ''", "m.toastHistory().some((x) => x.text.includes('다른 창에서'))"), 4000);
  check("다른 창의 색인 변경 → 다시 읽고 안내", (await say()).includes("다른 창에서 경로색인한 색인을 불러왔습니다 — 77건"), await say());
  const scans0 = await ev("window.__di.scans.length");
  await ev("window.__di.auto = true");
  await waitFor(`window.__di.scans.length > ${scans0}`, 45000);
  check("자동 경로색인 칸이 되면 자동으로 훑음(auto=true)", (await ev("window.__di.scans[window.__di.scans.length - 1].auto")) === true, String(await ev("window.__di.scans.length")));
  await waitFor("!document.querySelector('[data-act=scan]').disabled", 5000);

  // 끌어놓기
  await ev("window.dispatchEvent(new CustomEvent('drawbom:drop', { detail: { paths: ['H:\\\\모의\\\\새폴더', 'H:\\\\모의\\\\메모.txt'] } }))"); await sleep(300);
  check("폴더를 끌어놓으면 대상 폴더에 추가·건너뜀 안내", (await ev("window.__di.roots.includes('H:\\\\모의\\\\새폴더')")) && (await say()).includes("대상 폴더 1개 추가") && (await say()).includes("건너뜀"), await say());
  await ev("window.dispatchEvent(new CustomEvent('drawbom:drop', { detail: { paths: ['H:\\\\모의\\\\메모.txt'] } }))"); await sleep(250);
  check("파일만 끌어놓으면 폴더를 끌어놓으라는 안내", (await say()).startsWith("도면 검색에는 폴더를 끌어놓으세요"), await say());

  // 되돌리기 — 검색어를 바꾸고 입력칸 밖을 누른 뒤 Ctrl+Z / Ctrl+Y
  await typeQuery("제품0"); await click(".dp-head"); await sleep(500);
  await T.key("z", "KeyZ", 90, 2); await sleep(500);
  const afterUndo = await ev("document.querySelector('.di-query').value");
  check("Ctrl+Z → 검색어가 바로 전 값으로", afterUndo !== "제품0", afterUndo);
  await T.key("y", "KeyY", 89, 2); await sleep(500);
  check("Ctrl+Y → 다시 '제품0'", (await ev("document.querySelector('.di-query').value")) === "제품0");

  // ===== 1.45.0 도면 검색 묶음 — ① 연속 검색(입력칸 밖 글자는 검색어 칸으로) ② 여러 품번 붙여넣기 ③ 표 머리 정렬 =====
  // 진짜 키 입력(글자가 든 keyDown)·진짜 마우스로 누르고, 붙여넣기만 클립보드를 흉내 낸 paste 이벤트로 보낸다(헤드리스 크롬에는 진짜 클립보드가 없다).
  // 윈도 한글 입력기(WebView2)에서 조합 글자가 검색어 칸으로 들어가는 것은 여기서 못 본다 — 입력기 키(229)가 칸에 초점을 주는 데까지만 본다.
  const typeKey = async (ch) => { await T.send("Input.dispatchKeyEvent", { type: "keyDown", key: ch, text: ch, unmodifiedText: ch }); await T.send("Input.dispatchKeyEvent", { type: "keyUp", key: ch }); await sleep(120); };
  const paste = (text) => ev(`(() => { const dt = new DataTransfer(); dt.setData('text/plain', ${JSON.stringify(text)}); const e = new ClipboardEvent('paste', { clipboardData: dt, bubbles: true, cancelable: true }); (document.activeElement || document.body).dispatchEvent(e); return e.defaultPrevented; })()`);
  const qv = () => ev("document.querySelector('.di-query').value");
  const sortOf = () => ev("[...document.querySelectorAll('.di-table .dp-hc')].map((c) => c.getAttribute('aria-sort')).join()");
  const selNames = () => ev("[...document.querySelectorAll('.di-table .dp-tr.sel')].map((r) => r.children[0].textContent)");
  const blurAll = () => ev("(() => { document.activeElement?.blur(); document.body.focus(); })()");
  const hdr = async (i) => { await click(".di-table .dp-hc", i); await sleep(250); };
  const dbl = async (nth) => { const c = await T.center(".di-table .dp-tr", nth); await T.clickAt(c.x, c.y); await T.send("Input.dispatchMouseEvent", { type: "mousePressed", x: c.x, y: c.y, button: "left", buttons: 1, clickCount: 2 }); await T.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: c.x, y: c.y, button: "left", buttons: 0, clickCount: 2 }); await sleep(300); };
  const flat = () => ev("[...document.querySelectorAll('.di-table .dp-tr')].map((r) => [...r.children].map((c) => c.textContent).join('|'))");

  // 최신순·과거본 — 차례와 상태는 앱(Rust 시험)이 정하고, 여기는 수정일 열과 흐린 줄이 그대로 보이는지
  await ev(`(() => { const row = (d, st, t) => ["겹침판-1", "가나", "D:\\\\모의\\\\도면A\\\\" + d + "\\\\겹침판-1", "D:\\\\모의\\\\도면A", st, null, null, t]; window.__di.extra = [row("새", "완료", "2026-12-20 10:00"), row("중간", "흐림", "2026-08-01 09:00"), row("옛", "흐림", "2024-03-05 17:20")]; })()`);
  await T.type(".di-query", "겹침판-1"); await sleep(400);
  { const t = await flat(); check("수정일 열: 최신 수정본이 위", t.length === 3 && t[0].endsWith("|2026-12-20 10:00") && t[2].endsWith("|2024-03-05 17:20"), t.join(" / ")); }
  { const col = await ev("[...document.querySelectorAll('.di-table .dp-tr')].map((r) => getComputedStyle(r.children[0]).color)"); check("과거본 줄은 흐린 글자색, 최신본은 아님", col[1] === col[2] && col[0] !== col[1], col.join(" / ")); }
  await shot("07b-newest-first");
  await hdr(4);
  check("수정일 머리 1번: 오래된 것부터", (await flat())[0].endsWith("|2024-03-05 17:20") && (await sortOf()) === "none,none,none,none,ascending", await sortOf());
  await hdr(4); await hdr(4);
  check("수정일 머리 3번: 원래(최신순)로", (await flat())[0].endsWith("|2026-12-20 10:00") && (await sortOf()) === "none,none,none,none,none");
  await click(".di-table .dp-tr", 1); await sleep(300);
  check("상세 창에 수정일", (await ev("document.querySelector('.di-drows').textContent")).includes("수정일: 2026-08-01 09:00"));
  await click("[data-act=drawer-close]");
  await ev("(() => { window.__di.extra = []; })()");

  // ③ 표 머리 정렬
  await T.type(".di-query", "제품0"); await sleep(400);
  check("머리 다섯이 정렬 단추(처음은 정렬 없음)", (await ev("[...document.querySelectorAll('.di-table .dp-hc.sortable')].length")) === 5 && (await sortOf()) === "none,none,none,none,none", await sortOf());
  await hdr(1);
  check("업체 머리 1번: 오름차순 — 가나 줄이 위(같으면 원래 순서)", (await rowsText()).slice(0, 3).join() === "제품001,제품003,제품005" && (await sortOf()) === "none,ascending,none,none,none" && (await ev("document.querySelectorAll('.di-table .dp-hc')[1].classList.contains('sort-asc')")), (await rowsText()).slice(0, 3).join() + " / " + await sortOf());
  await hdr(1);
  check("2번: 내림차순 — 마바 줄이 위", (await rowsText()).slice(0, 2).join() === "제품025,제품026" && (await sortOf()) === "none,descending,none,none,none", (await rowsText()).slice(0, 2).join());
  await hdr(1);
  check("3번: 원래 순서(제품001 이 위) · 화살표 없음", (await rowsText())[0] === "제품001" && (await rowsText())[1] === "제품002" && (await sortOf()) === "none,none,none,none,none");
  await hdr(0); await hdr(0);
  check("제품명 오름 → 내림: 숫자는 크기 순", (await rowsText())[0] === "제품040" && (await sortOf()) === "descending,none,none,none,none", (await rowsText())[0]);
  await hdr(2);
  await shot("08-sorted-header");
  check("다른 열을 누르면 그 열 오름차순부터(앞 열 화살표는 사라짐)", (await sortOf()) === "none,none,ascending,none,none", await sortOf());
  check("정렬은 앱 명령(sort_order)에 값 열을 보내 받음(보통 검색은 묶음 없음)", (await ev("window.__di.sorts.length")) >= 5 && (await ev("window.__di.sorts.at(-1).groups")) === null);
  await hdr(0); await hdr(0);   // 제품명 오름 → 내림
  await T.type(".di-query", "제품00"); await sleep(450);
  check("정렬은 새 검색에도 그대로(제품명 내림차순)", (await rowsText())[0] === "제품009" && (await sortOf()) === "descending,none,none,none,none", (await rowsText())[0]);
  await click(".di-table .dp-tr", 2); await sleep(300);
  const pickedName = (await selNames())[0];
  check("줄을 골라 상세 창이 열림", pickedName === "제품007" && (await drawerOpen()), pickedName);
  await hdr(0);   // 원래 순서로
  check("정렬을 풀어도 같은 줄(제품007)이 골라진 채 · 상세 창 그대로", (await selNames()).join() === "제품007" && (await drawerOpen()) && (await rowsText())[0] === "제품001", (await selNames()).join());
  await hdr(0);   // 오름
  const opened0 = await ev("window.__di.opened.length");
  await ev("document.querySelectorAll('.di-table .dp-hc')[0].focus()"); await press("Enter", "Enter", 13); await sleep(250);
  check("머리에 초점을 두고 Enter: 오름 → 내림", (await sortOf()) === "descending,none,none,none,none", await sortOf());
  check("머리 Enter 는 정렬만 — 고른 줄 열기는 부르지 않음", (await selNames()).length >= 1 && (await ev("window.__di.opened.length")) === opened0, String((await ev("window.__di.opened.length")) - opened0));
  await press(" ", "Space", 32); await sleep(250);
  check("Space: 내림 → 원래", (await sortOf()) === "none,none,none,none,none", await sortOf());
  check("머리 Space 도 열기를 부르지 않음", (await ev("window.__di.opened.length")) === opened0);
  check("머리 정렬은 칸 폭 끌기 손잡이를 누른 것으로 치지 않음", await (async () => { const g = await T.center(".di-table .dp-colgrip", 0); await T.clickAt(g.x, g.y); await sleep(250); return (await sortOf()) === "none,none,none,none,none"; })(), await sortOf());
  await click("[data-act=drawer-close]");

  // ② 여러 품번 붙여넣기
  await T.type(".di-query", ""); await sleep(300); await blurAll();
  const before = await ev("window.__di.pastes.length");
  const handled = await paste("제품001\r\n제품010\n없는품번A\n제품02\n제품001\n");
  await sleep(500);
  check("여러 줄 붙여넣기는 가로챔(칸 밖) — 검색어 칸 '[여러 품번 4개]'(같은 품번은 하나)", handled === true && (await qv()) === "[여러 품번 4개]" && (await ev("window.__di.pastes.length")) === before + 1, await qv());
  check("앱 명령에 품번 네 개(첫 줄 순서)·경로 포함어·조건이 감", JSON.stringify((await ev("window.__di.manys.at(-1)")).terms) === JSON.stringify(["제품001", "제품010", "없는품번A", "제품02"]), JSON.stringify(await ev("window.__di.manys.at(-1).terms")));
  check("건수 줄: 품번 4개 — 찾음 3 · 못 찾음 1 · 여러 개 1", (await count()) === "품번 4개 — 찾음 3 · 못 찾음 1 · 여러 개 1", await count());
  { const t = await rowsText(); check("표: 품번 순서대로 찾은 줄 + 못 찾은 품번 줄(제품 열에 품번)", t.length === 13 && t[0] === "제품001" && t[1] === "제품010" && t[2] === "없는품번A" && t[3] === "제품020", t.join()); }
  check("못 찾음 줄: 경로 칸 '못 찾음'·오류 색·회색 띠", (await flat())[2] === "없는품번A||못 찾음||" && (await ev("(() => { const r = document.querySelectorAll('.di-table .dp-tr')[2]; return r.classList.contains('st-오류') && r.classList.contains('tinted') && r.style.getPropertyValue('--tint') === '#9ca3af'; })()")), (await flat())[2]);
  check("찾은 줄은 대상 폴더 색 띠(회색 아님) · 처음 고른 줄은 첫 찾은 줄", (await ev("document.querySelectorAll('.di-table .dp-tr')[0].style.getPropertyValue('--tint') !== '#9ca3af'")) && (await selNames()).join() === "제품001", (await selNames()).join());
  check("붙인 뒤 초점은 검색어 칸을 떠남(다음 글자는 새 검색어)", (await ev("document.activeElement === document.querySelector('.di-query')")) === false);
  await click(".di-table .dp-tr", 2); await sleep(300);
  check("못 찾음 줄을 골라도 상세 창은 열리지 않음", !(await drawerOpen()));
  await press("Enter", "Enter", 13); await sleep(300);
  check("못 찾음 줄에서 Enter: 열 것이 없음(열기 호출 없음)", (await ev("window.__di.opened.length")) === 0 || (await ev("window.__di.opened.every((o) => !o.path.includes('없는품번A'))")));
  await click(".di-table .dp-tr", 2, "right"); await sleep(250);
  check("못 찾음 줄 우클릭: 메뉴 없음", !(await ev("!!document.querySelector('.menu')")));
  // 정렬은 품번 묶음 안에서만
  await hdr(0); await hdr(0);
  { const t = await rowsText(); check("여러 품번 + 제품명 내림차순: 묶음 순서는 그대로, 묶음 안만 내림차순", t.slice(0, 3).join() === "제품001,제품010,없는품번A" && t[3] === "제품029" && t[12] === "제품020", t.join()); }
  await shot("09-many-paste");
  check("정렬 요청에 묶음 번호가 같이 감", JSON.stringify(await ev("window.__di.sorts.at(-1).groups")) === JSON.stringify([0, 1, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3]), JSON.stringify(await ev("window.__di.sorts.at(-1).groups")));
  // 엑셀 품번 검색 시트에 보내는 값
  await click("[data-act=export]"); await sleep(400);
  { const f = await ev("window.__di.found"); check("엑셀: 품번 검색 시트 값 — 머리 '검색 품번'+표 머리, 보이는 순서(내림차순) 그대로", f && f.head.join() === "검색 품번,제품명,업체,경로,루트" && f.rows.length === 13 && f.rows[3][0] === "제품02" && f.rows[3][1] === "제품029" && f.rows[2].join("|") === "없는품번A|없는품번A||못 찾음|", JSON.stringify(f && f.rows.slice(2, 4))); }
  await hdr(0);   // 원래 순서
  // 탭 붙임(엑셀에서 복사) — 줄마다 첫 열만
  await paste("제품003\t비고\t1\n제품004\t비고\t2\n"); await sleep(500);
  check("엑셀에서 복사한 여러 열: 첫 열만 품번(2개)", (await qv()) === "[여러 품번 2개]" && (await rowsText()).join() === "제품003,제품004" && (await count()) === "품번 2개 — 찾음 2 · 못 찾음 0 · 여러 개 0", (await rowsText()).join());
  // 품번이 하나도 없음
  await paste("\tx\n\ty\n"); await sleep(300);
  check("첫 열에 품번이 하나도 없으면 알림만(검색 안 바뀜)", (await say()).includes("붙여 넣은 글에 품번이 없습니다") && (await qv()) === "[여러 품번 2개]", await say());
  // 500개 넘음
  await paste(Array.from({ length: 501 }, (_, i) => "품번" + String(i + 1).padStart(4, "0")).join("\n")); await sleep(800);
  check("501개 붙이면 앞 500개만 · 알림", (await qv()) === "[여러 품번 500개]" && (await say()) === "붙여 넣은 품번 501개 중 앞 500개만 찾습니다." && (await ev("window.__di.manys.at(-1).terms.length")) === 500, await say());
  // 찾는 중에는 내보내기 막음
  await ev("window.__di.manyHold = true"); const exp0 = await ev("window.__di.exported");
  await paste("제품001\n제품002\n제품003\n"); await sleep(400);
  check("찾는 동안 건수 줄에 '품번 검색 중 N/3'", /^품번 검색 중 \d\/3$/.test(await count()), await count());
  await click("[data-act=export]"); await sleep(300);
  check("찾는 동안 엑셀 내보내기는 막고 알림", (await say()) === "여러 품번을 찾는 중입니다. 다 찾은 뒤 엑셀로 내보내세요." && (await ev("window.__di.exported")) === exp0, await say());
  await ev("window.__di.manyHold = false"); await waitFor("document.querySelector('.di-count').textContent.startsWith('품번 3개 — 찾음')", 3000);
  check("다 찾으면 결과 · 건수 줄", (await count()) === "품번 3개 — 찾음 3 · 못 찾음 0 · 여러 개 0", await count());
  // 칸 글자를 고치면 보통 검색
  await T.type(".di-query", "제품001"); await sleep(450);
  check("검색어 칸 글자를 고치면 보통 검색(한 줄)", (await rowsText()).join() === "제품001" && (await count()) === "1건 중 1건 표시", (await rowsText()).join());
  await click("[data-act=export]"); await sleep(400);
  check("보통 검색의 엑셀은 품번 검색 시트 없음", (await ev("window.__di.found")) === null);
  // 한 줄 붙여넣기
  await blurAll(); const p0 = await ev("window.__di.pastes.length");
  check("칸 밖 한 줄 붙여넣기: 첫 열(탭 앞)로 검색어를 바꿈(이어 붙이지 않음)", (await paste("제품005\t메모")) === true && (await qv()) === "제품005" && (await ev("document.activeElement === document.querySelector('.di-query')")), await qv());
  await sleep(450);
  check("그 검색이 실행됨", (await rowsText()).join() === "제품005", (await rowsText()).join());
  await ev("(() => { const e = document.querySelector('.di-query'); e.focus(); e.select(); })()");
  const p1 = await ev("window.__di.pastes.length");
  check("검색어 칸 안의 한 줄(탭 없음) 붙여넣기는 칸의 보통 붙여넣기에 맡김", (await paste("제품006")) === false && (await ev("window.__di.pastes.length")) === p1);
  check("검색어 칸 안의 여러 줄은 가로채 여러 품번 검색 · 칸을 떠남", (await paste("제품001\n제품002")) === true && (await qv()) === "[여러 품번 2개]" && (await ev("document.activeElement === document.querySelector('.di-query')")) === false, await qv());
  await ev("document.querySelector('.di-path').focus()");
  check("다른 입력칸(경로 포함어)의 붙여넣기는 건드리지 않음", (await paste("제품001\n제품002")) === false);
  await ev("document.querySelector('.di-path').blur()");
  await ev("document.querySelector('[data-key=panel]').focus()");
  check("체크칸(상세 패널)에 초점이 있어도 칸 밖 붙여넣기로 침 — 입력칸이 아니다", (await paste("제품001\n제품002")) === true && (await qv()) === "[여러 품번 2개]", await qv());
  await ev("document.querySelector('[data-act=cols]').focus()");
  check("단추에 초점이 있어도 칸 밖 붙여넣기로 침", (await paste("제품001\n제품002")) === true && (await qv()) === "[여러 품번 2개]", await qv());
  await blurAll();
  // 되돌리기 — 여러 품번 묶음도 되돌아옴
  await click(".dp-head"); await sleep(500);   // 묶음 상태를 되돌리기 칸에 쌓는다
  await T.type(".di-query", "제품009"); await sleep(450); await click(".dp-head"); await sleep(500);
  await T.key("z", "KeyZ", 90, 2); await sleep(600);
  check("Ctrl+Z: 여러 품번 묶음으로 되돌아옴(그 묶음으로 다시 찾음)", (await qv()) === "[여러 품번 2개]" && (await rowsText()).join() === "제품001,제품002", (await qv()) + " / " + (await rowsText()).join());
  await T.key("y", "KeyY", 89, 2); await sleep(600);
  check("Ctrl+Y: 다시 '제품009'", (await qv()) === "제품009", await qv());

  // ① 연속 검색 — 입력칸 밖에서 친 글자는 검색어 칸으로
  await T.type(".di-query", "제품001"); await sleep(450);
  await dbl(0);
  check("더블클릭으로 열기 호출", (await ev("window.__di.opened.at(-1).path")).endsWith("제품001"));
  await blurAll();
  await typeKey("b");
  check("연 뒤 첫 글자는 새 검색어('b') · 검색어 칸에 초점", (await qv()) === "b" && (await ev("document.activeElement === document.querySelector('.di-query')")), await qv());
  await typeKey("r");
  check("그다음 글자는 칸에 그대로 이어짐('br')", (await qv()) === "br", await qv());
  await sleep(450);
  await T.type(".di-query", "제품0"); await sleep(450);
  await click(".di-table .dp-tr", 3); await sleep(300);
  await typeKey("1");
  check("마우스로 표를 누른 뒤 글자는 앞 검색어에 이어 씀('제품01')", (await qv()) === "제품01" && (await ev("document.activeElement === document.querySelector('.di-query')")), await qv());
  await sleep(450);
  await click(".di-table .dp-tr", 0);
  await T.key("Enter", "Enter", 13); await sleep(300);
  await blurAll(); await typeKey("c");
  check("Enter 로 연 뒤에도 첫 글자는 새 검색어('c')", (await qv()) === "c", await qv());
  await sleep(450);
  // 여러 품번 중 첫 글자도 새 검색어
  await ev("document.activeElement?.blur()"); await paste("제품001\n제품002"); await sleep(500);
  await typeKey("d");
  check("여러 품번 중 첫 글자도 새 검색어('d')", (await qv()) === "d", await qv());
  await sleep(450);
  // 가로채지 않는 때
  await T.type(".di-query", "제품0"); await sleep(450);
  await ev("document.querySelector('.di-path').focus()"); await typeKey("x");
  check("다른 입력칸(경로 포함어)에서 치는 글자는 그 칸이 받음", (await ev("document.querySelector('.di-path').value")) === "x" && (await qv()) === "제품0", await qv());
  await ev("(() => { const e = document.querySelector('.di-path'); e.value = ''; e.dispatchEvent(new Event('input')); e.blur(); })()"); await sleep(450);
  await click(".di-table .dp-tr", 0, "right"); await sleep(250);
  await typeKey("z");
  check("메뉴가 열려 있는 동안은 가로채지 않음", (await qv()) === "제품0" && (await ev("!!document.querySelector('.menu')")), await qv());
  await click(".dp-head"); await sleep(250); await blurAll();   // 메뉴 밖을 눌러 닫는다
  await T.key("a", "KeyA", 65, 2);
  check("Ctrl 조합은 글자가 아님", (await qv()) === "제품0");
  await ev("document.querySelector('[data-act=cols]').focus()"); await typeKey(" ");
  check("단추에 초점이 있을 때 Space 는 단추 몫(검색어 칸으로 안 감)", (await qv()) === "제품0" && (await ev("document.activeElement === document.querySelector('[data-act=cols]')")));
  await blurAll(); await press("Tab", "Tab", 9); await sleep(100);
  check("Tab·화살표 같은 키는 글자가 아님", (await qv()) === "제품0");
  // 앱이 하던 여러 품번 검색을 멈췄다고 답하면(낡은 검색) 찾는 중 표시·내보내기 막음을 풀고 건수 줄을 되돌린다(검토 2)
  await T.type(".di-query", "제품001"); await sleep(450);
  const cnt1 = await count();
  await ev("window.__di.manyCancelOnce = true"); await blurAll();
  await paste("제품001\n제품002\n"); await sleep(600);
  check("멈췄다는 답: 건수 줄이 '품번 검색 중' 에 머물지 않고 앞 글로 돌아옴", (await count()) === cnt1, await count());
  { const e0 = await ev("window.__di.exported"); await click("[data-act=export]"); await sleep(400);
    check("멈췄다는 답: 내보내기 막음이 풀림(알림 없이 내보냄)", (await ev("window.__di.exported")) === e0 + 1 && (await say()) !== "여러 품번을 찾는 중입니다. 다 찾은 뒤 엑셀로 내보내세요.", await say()); }
  { const owners = await ev("[...new Set(window.__di.manys.map((a) => a.owner))]");
    check("여러 품번 검색 요청마다 이 탭의 `owner` 글이 같이 감(탭끼리 서로 멈추지 않게)", owners.length === 1 && typeof owners[0] === "string" && owners[0].length >= 8, JSON.stringify(owners)); }
  // 정렬 답이 늦게 오는 사이 새 검색 결과가 먼저 놓이면 늦은 답은 옛 줄에 쓰지 않고 새 줄에 다시 맞춘다(검토 5)
  await T.type(".di-query", "제품0"); await sleep(450);
  await hdr(0); await sleep(300);                       // 제품명 오름
  await ev("window.__di.sortDelays = [300, 900]");     // 새 검색의 정렬 답 300ms, 곧 누를 머리의 정렬 답 900ms
  await T.type(".di-query", "제품00");                  // 새 검색 시작(9건)
  await sleep(220); await click(".di-table .dp-hc", 0); // 새 결과가 놓이기 전에 머리를 누름(오름 → 내림)
  await sleep(1700);
  check("늦게 온 정렬 답이 새 결과(9건)를 옛 결과(40건)로 덮지 않고, 내림차순으로 다시 맞춤", (await rowsText()).length === 9 && (await rowsText())[0] === "제품009" && (await sortOf()) === "descending,none,none,none,none", (await rowsText()).length + " " + (await rowsText())[0] + " " + await sortOf());
  await hdr(0); await sleep(300);                       // 정렬 풀기(원래)
  check("정렬 머리 상태가 어긋나지 않음", (await sortOf()) === "none,none,none,none,none", await sortOf());

  // 되돌리기·최근 검색어로 검색어가 바뀐 뒤에는 이어 씀(원본 set_query 가 '연 뒤' 표시를 지운다)
  await T.type(".di-query", "제품00"); await sleep(450); await click(".dp-head"); await sleep(500);
  await T.type(".di-query", "제품001"); await sleep(450); await click(".dp-head"); await sleep(500);
  await click(".di-table .dp-tr", 0); await T.key("Enter", "Enter", 13); await sleep(300);
  await blurAll(); await T.key("z", "KeyZ", 90, 2); await sleep(600);
  check("Ctrl+Z 로 검색어가 되돌아옴('제품00')", (await qv()) === "제품00", await qv());
  await blurAll(); await typeKey("9");
  check("되돌린 뒤 칸 밖 글자는 앞 검색어에 이어 씀('제품009')", (await qv()) === "제품009", await qv());
  await sleep(450);
  await T.type(".di-query", "제품001"); await sleep(450); await click(".di-table .dp-tr", 0); await T.key("Enter", "Enter", 13); await sleep(300);
  await click("[data-act=recent]"); await sleep(150);
  const recentFirst = (await texts(".menu .mi"))[0];
  await click(".menu .mi", 0); await sleep(450); await blurAll(); await typeKey("x");
  check("최근 검색어를 고른 뒤 칸 밖 글자도 이어 씀", (await qv()) === recentFirst + "x" && recentFirst.length > 0, await qv() + " / " + recentFirst);
  await sleep(450);
  // '표를 누름' 은 줄을 누를 때만 — 빈 곳·스크롤바는 아니다
  await T.type(".di-query", "제품001"); await sleep(450); await click(".di-table .dp-tr", 0); await T.key("Enter", "Enter", 13); await sleep(300);
  { const r = await ev("(() => { const b = document.querySelector('.di-table .dp-tb').getBoundingClientRect(); return { x: b.left + b.width / 2, y: b.bottom - 12 }; })()"); await T.clickAt(r.x, r.y); }
  await blurAll(); await typeKey("q");
  check("표의 빈 곳을 누른 뒤에도 첫 글자는 새 검색어('q')", (await qv()) === "q", await qv());
  await sleep(450);
  await T.type(".di-query", "제품001"); await sleep(450); await click(".di-table .dp-tr", 0); await T.key("Enter", "Enter", 13); await sleep(300);
  await click(".di-table .dp-tr", 0); await blurAll(); await typeKey("1");
  check("줄을 누르면 이어 씀('제품0011')", (await qv()) === "제품0011", await qv());
  await sleep(450);
  // 입력기(한글 조합 시작) 키 — 칸에 초점만 주고 연 뒤라면 칸을 비움
  await T.type(".di-query", "제품0"); await sleep(450);
  await click(".di-table .dp-tr", 1); await sleep(200); await dbl(1); await blurAll();
  await T.send("Input.dispatchKeyEvent", { type: "rawKeyDown", key: "Process", code: "KeyG", windowsVirtualKeyCode: 229 }); await T.send("Input.dispatchKeyEvent", { type: "keyUp", key: "g", code: "KeyG", windowsVirtualKeyCode: 71 }); await sleep(200);
  check("입력기 키(229)도 검색어 칸으로 — 연 뒤라 칸을 비우고 초점", (await qv()) === "" && (await ev("document.activeElement === document.querySelector('.di-query')")), await qv());
  await shot("10-typing-routed");
  await T.type(".di-query", "제품0"); await sleep(450);

  // 크기별 겹침·넘침(상세 창 열린 채)
  await T.type(".di-query", "제품001"); await sleep(400); await click(".di-table .dp-tr", 0); await sleep(300);
  for (const [w, h, k, name] of SIZES) {
    await size(w, h); await T.font(k); await sleep(250);
    await T.audit(name + " (상세 창 열림)");
  }
  await shot("06-narrow-160");
  await size(1360, 860); await T.font(1); await sleep(200);
  await T.audit("1360×860 복귀");

  // 칸을 나눠 좁은 폭에서는 상세 창이 목록을 대신함
  await size(900, 600); await sleep(200);
  await clickText(".head button", "화면 분할"); await sleep(400);
  { const tb = await ev("(() => { const t = [...document.querySelectorAll('.tab')].find((x) => x.textContent.includes('도면 검색')); const r = t.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; })()"); await T.clickAt(tb.x, tb.y); }
  await sleep(300);
  const bw = await ev("[...document.querySelectorAll('.di-body')].find((e) => e.getBoundingClientRect().width > 0)?.getBoundingClientRect().width || 0");
  check("칸을 나누면 본문이 560 보다 좁아져 narrow", bw > 0 && bw < 560 && (await ev("[...document.querySelectorAll('.di-body')].find((e) => e.getBoundingClientRect().width > 0).classList.contains('narrow')")), String(bw));
  check("narrow: 상세 창이 열린 채면 목록은 숨음", (await ev("(() => { const b = [...document.querySelectorAll('.di-body')].find((e) => e.getBoundingClientRect().width > 0); return getComputedStyle(b.querySelector('.di-table')).display === 'none'; })()")));
  await click("[data-act=drawer-close]"); await sleep(250);
  check("narrow: ✕ 로 닫으면 목록이 돌아옴", !(await ev("(() => { const b = [...document.querySelectorAll('.di-body')].find((e) => e.getBoundingClientRect().width > 0); return getComputedStyle(b.querySelector('.di-table')).display === 'none'; })()")), await ev("[...document.querySelectorAll('.di-body')].map((b) => b.className + ' dr=' + b.querySelector('.di-drawer').hidden + ' w=' + b.getBoundingClientRect().width).join(' || ')"));
  await click(".di-table .dp-tr", 0); await sleep(300);
  check("narrow: 상세 창이 목록을 대신함(목록 숨김·상세 보임)", (await ev("(() => { const b = [...document.querySelectorAll('.di-body')].find((e) => e.getBoundingClientRect().width > 0); return getComputedStyle(b.querySelector('.di-table')).display === 'none' && b.querySelector('.di-drawer').getBoundingClientRect().width > 100; })()")), await ev("(() => { const b = [...document.querySelectorAll('.di-body')].find((e) => e.getBoundingClientRect().width > 0); return b.className + ' tbl=' + getComputedStyle(b.querySelector('.di-table')).display + ' dr=' + b.querySelector('.di-drawer').hidden + ' ' + b.querySelector('.di-drawer').getBoundingClientRect().width + ' rows=' + b.querySelectorAll('.dp-tr').length + ' sel=' + b.querySelectorAll('.dp-tr.sel').length; })()"));
  await T.audit("칸 나눔 좁은 폭 + 상세 창");
  await shot("07-split-narrow");

  // 탭을 닫으면 앱에 알려 하던 여러 품번 검색을 멈추고 이 탭의 번호를 잊게 한다(검토 8)
  const nm = await ev("window.__di.manys.length");
  await ev("[...document.querySelectorAll('.tab')].find((t) => t.textContent.includes('도면 검색')).querySelector('.tc').click()"); await sleep(600);
  { const last = await ev("window.__di.manys.at(-1)");
    check("도면 검색 탭을 닫으면 앱에 이 탭의 검색 정리(release)를 알림", (await ev("window.__di.manys.length")) === nm + 1 && last.release === true && last.owner === (await ev("window.__di.manys[0].owner")), JSON.stringify(last)); }
  check("콘솔 오류 없음", (await T.consoleErrors).length === 0, (await T.consoleErrors).join(" / "));
} catch (e) {
  check("시험 도중 예외 없음", false, String(e.stack || e));
  try { await T.shot("zz-fail"); } catch { /* 무시 */ }
}
process.exit((await T.finish()) ? 0 : 1);
