// BOM 비교 화면 시험 — 헤드리스 크롬 + 모의 명령(mock_bom_compare.js)으로 실제 마우스·키 입력을 눌러 본다.
// 사용: node tests/web/bom_compare_check.mjs <크롬 경로> <캡처 폴더>
import { launch, fixture, NOTICE, NOTICE_LEVEL } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/bom_compare_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: ["mock_bom_compare.js"] });
const { A, check, audit, sleep } = T;
const { ev, click, clickText, shot, size, texts, visible, drag, center, waitFor } = A;
const ROOT = ".t-bom-compare";
const status = () => ev(NOTICE);
const clip = (t) => ev(`window.__clip = ${JSON.stringify(t)}, true`);
const rowsText = () => ev(`[...document.querySelectorAll('${ROOT} .bk-row')].map((r) => [...r.children].map((c) => c.textContent))`);
const infos = () => ev(`[...document.querySelectorAll('${ROOT} .bc-info')].map((e) => e.textContent)`);
const unfold = async () => { if (!(await visible(`${ROOT} .bk-menu`))) await click(`${ROOT} .pop-btn`); await sleep(120); };
const press = (label) => clickText(`${ROOT} .btn`, label);

try {
  await size(1360, 860);
  await T.open();
  await T.openTool("BOM 비교");

  // ───────── 처음 모양
  check("첫 줄이 곧 도구 줄(탭 이름을 제목으로 되풀이하지 않음), 매칭 기준은 [파일 ▾] 안에", (await ev(`document.querySelector('${ROOT}').firstElementChild.matches('.bk-top')`)) && (await ev(`document.querySelector('${ROOT} .bk-menu').textContent`)).includes("리비전 뗀 P/N 으로 매칭"));
  check("단추: A/B 붙여넣기·바꾸기·비교·엑셀·도움말·고정·닫기", (await texts(`${ROOT} .btn`)).join("|").replace(/\s/g, "") === "비교|머리·비고보기|파일▾|?|||A붙여넣기|B붙여넣기|A↔B바꾸기|엑셀로내보내기".replace(/\s/g, ""), (await texts(`${ROOT} .btn`)).join("|"));
  check("안내 글: BOM 표를 복사한 뒤 붙여넣으세요 · 아직 비교하지 않았습니다", (await texts(`${ROOT} .bc-info`)).join() === "BOM 표를 복사한 뒤 붙여넣으세요,BOM 표를 복사한 뒤 붙여넣으세요" && (await texts(`${ROOT} .bk-sum`))[0] === "아직 비교하지 않았습니다.");
  check("[자세히] 는 경고가 있을 때만 — 처음엔 숨김", !(await visible(`${ROOT} .bc-file .btn.sm`)));
  check("표 열 머리: 상태·A순서·B순서·P/N·Rev·Part Name·규격·소요량·바뀐 항목(규격은 Part Name 바로 뒤, 1.46.0)", (await texts(`${ROOT} .bk-h`)).join() === "상태,A순서,B순서,P/N,Rev,Part Name,규격,소요량,바뀐 항목");
  check("상태 필터 항목: 전체·차이만·추가·삭제·변경", (await ev(`[...document.querySelectorAll('${ROOT} .bk-sel option')].map((o) => o.value).join()`)) === "전체,차이만,추가,삭제,변경");
  check("상세란 안내(왼쪽 표)", (await texts(`${ROOT} .bc-detail`))[0].includes("왼쪽 표에서 행을 선택하면"));
  await audit("처음 1360×860", ROOT);

  // ───────── 붙여넣기
  await clip("");
  await press("A 붙여넣기");
  check("빈 클립보드 → 경고 글", (await status()) === "클립보드가 비어 있습니다. BOM 표를 복사하세요.");
  await clip(fixture("bom_compare", "bad.txt"));
  await press("A 붙여넣기");
  check("읽을 품목 없음 → 대화 상자(경고)", (await visible(".dialog")) && (await texts(".dialog .db"))[0].startsWith("읽을 품목이 없습니다. 머리글을 포함한 BOM 표를 복사하세요."), (await texts(".dialog .db")).join());
  await A.ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`); await sleep(150);
  check("대화 상자 Esc 로 닫힘", !(await visible(".dialog")));
  await clip("열이름파일오류");
  await press("A 붙여넣기"); await sleep(150);
  check("열 이름 파일이 틀림 → 대화 상자에 파일 경로와 까닭", (await visible(".dialog")) && (await texts(".dialog .db"))[0].includes("ERP열.json — JSON"));
  await A.ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`); await sleep(150);
  await clip(fixture("bom_compare", "a.txt"));
  await press("A 붙여넣기");
  check("A 붙여넣기 → 4품목 읽음 · 상태 줄", (await texts(`${ROOT} .bc-info`))[0] === "4품목 읽음" && (await status()) === "A: 4품목 읽음");
  check("B 가 비어 있으면 비교하지 않음(표 비어 있음)", (await rowsText()).length === 0);
  await clip(fixture("bom_compare", "warn.txt"));
  await press("B 붙여넣기"); await sleep(200);
  check("경고 있는 B → 바로 비교·경고 줄", (await status()).startsWith("비교 완료") && (await texts(`${ROOT} .bk-warn`))[0].startsWith("경고 1건 — B: 시험용 경고"), await status());
  await unfold();
  check("[자세히] 보임·경고색", (await visible(`${ROOT} .bc-file:nth-child(2) .btn.sm`)) && (await ev(`document.querySelector('${ROOT} .bc-file:nth-child(2) .bc-info').classList.contains('warn')`)), (await status()));
  await click(`${ROOT} .bc-file:nth-child(2) .btn.sm`); await sleep(150);
  check("[자세히] → B 붙여넣기 경고 글", (await texts(".dialog .db"))[0].includes("B 붙여넣기") && (await texts(".dialog .db"))[0].includes("시험용 경고"));
  await A.ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`); await sleep(150);

  await clip(fixture("bom_compare", "b.txt"));
  await press("B 붙여넣기"); await sleep(200);
  const sum = (await texts(`${ROOT} .bk-sum`))[0];
  check("둘 다 있으면 바로 비교 — 요약 글", sum === "추가 1 · 삭제 1 · 변경 2 · 동일 1  |  머리정보 차이: 품명  |  꼬리 비고 다름", sum);
  check("상태 줄: 비교 완료 — 요약", (await status()) === `비교 완료 — ${sum}`);
  check("비교가 끝나면 메뉴가 사라짐 · 한 줄에 A/B 품목 수", !(await visible(`${ROOT} .bk-menu`)) && (await texts(`${ROOT} .bk-top`))[0].includes("A: 4품목") && (await texts(`${ROOT} .bk-top`))[0].includes("B: 4품목"), (await texts(`${ROOT} .bk-top`)).join());
  check("띄우고 지우는 것은 저장하지 않음", !("menu_pinned" in (await ev("window.__settings.bom_compare || {}"))));
  const rows = await rowsText();
  check("표 5줄(B 순서 뼈대 + 삭제 한 줄)", rows.length === 5 && rows[0][0] === "변경" && rows[4][0] === "삭제", JSON.stringify(rows));
  check("표 값: Rev '01 → 02' · 소요량 '8 → 10' · 바뀐 항목", rows[0][4] === "01 → 02" && rows[1][7] === "8 → 10" && rows[1][8] === "소요량" && rows[0][8] === "Rev" && rows[0][6] === "", JSON.stringify(rows.slice(0, 2)));
  check("행 글자색: 변경=경고색·추가=초록·삭제=빨강·동일=흐림", await ev(`(() => { const c = (i) => getComputedStyle(document.querySelectorAll('${ROOT} .bk-row')[i]).color; const v = (n) => getComputedStyle(document.documentElement).getPropertyValue(n).trim(); const s = document.createElement('i'); const rgb = (n) => { s.style.color = v(n); document.body.append(s); const r = getComputedStyle(s).color; s.remove(); return r; }; return c(0) === rgb('--warn-ink') && c(2) === rgb('--ok-ink') && c(4) === rgb('--error-ink') && c(3) === rgb('--text-faint'); })()`));
  check("문서 정보가 상세란에(머리·비고)", (await texts(`${ROOT} .bc-detail h3`))[0] === "문서 정보" && (await texts(`${ROOT} .bc-detail h4`)).join() === "꼬리 비고 — A,꼬리 비고 — B");
  check("문서 정보: 바뀐 품명만 굵게(규격은 그대로)", (await ev(`[...document.querySelectorAll('${ROOT} .bc-ab .hi')].map((e) => e.textContent).join()`)) === "시험 조립품,시험 조립품(개정)");
  await audit("비교 직후 1360×860", ROOT);
  await shot("bc-01-compared");

  // ───────── 행 고르기·상세
  await click(`${ROOT} .bk-row`, 0); await sleep(150);
  check("행 → 상세: 품번·상태·원본 행·항목 표", (await texts(`${ROOT} .bc-detail h3`))[0] === "AAA-001" && (await texts(`${ROOT} .bc-st`))[0] === "상태: 변경" && (await texts(`${ROOT} .bc-detail p`)).join("|").includes("A 원본 행: 6      B 원본 행: 6"), (await texts(`${ROOT} .bc-detail p`)).join("|"));
  check("상세 항목 9줄(Rev·Part Name·…·비고) + 바뀐 Rev 만 굵게", (await ev(`document.querySelectorAll('${ROOT} .bc-ab .k').length`)) === 9 && (await ev(`[...document.querySelectorAll('${ROOT} .bc-ab .hi')].map((e) => e.textContent).join()`)) === "01,02");
  check("선택 줄 표시", (await ev(`document.querySelectorAll('${ROOT} .bk-row.sel').length`)) === 1);
  await ev(`document.querySelector('${ROOT} .bk-scroll').focus(), true`);
  await A.send("Input.dispatchKeyEvent", { type: "keyDown", key: "ArrowDown", code: "ArrowDown", windowsVirtualKeyCode: 40 }); await A.send("Input.dispatchKeyEvent", { type: "keyUp", key: "ArrowDown", code: "ArrowDown", windowsVirtualKeyCode: 40 }); await sleep(150);
  check("↓ 키로 다음 줄", (await texts(`${ROOT} .bc-detail h3`))[0] === "AAA-002");
  await click(`${ROOT} .bk-row`, 4); await sleep(150);
  check("삭제 줄 상세: B 값은 '-'", (await texts(`${ROOT} .bc-st`))[0] === "상태: 삭제" && (await ev(`document.querySelectorAll('${ROOT} .bc-ab > div')[4].textContent`)) === "02" && (await ev(`document.querySelectorAll('${ROOT} .bc-ab > div')[5].textContent`)) === "-");
  await press("머리·비고 보기"); await sleep(120);
  check("[머리·비고 보기] → 문서 정보로 돌아가고 선택 풀림", (await texts(`${ROOT} .bc-detail h3`))[0] === "문서 정보" && (await ev(`document.querySelectorAll('${ROOT} .bk-row.sel').length`)) === 0);

  // ───────── 거르기
  const pick = async (v) => { await ev(`(() => { const s = document.querySelector('${ROOT} .bk-sel'); s.value = ${JSON.stringify(v)}; s.dispatchEvent(new Event('change', { bubbles: true })); })()`); await sleep(200); };
  await pick("변경");
  check("거르기 '변경' → 2줄 · 저장", (await rowsText()).length === 2 && (await ev("window.__settings.bom_compare.status_filter")) === "변경");
  await pick("차이만");
  check("거르기 '차이만' → 4줄", (await rowsText()).length === 4);
  await pick("추가");
  check("거르기 '추가' → 1줄", (await rowsText()).length === 1 && (await rowsText())[0][3] === "AAA-004");
  await pick("전체");

  // ───────── 바꾸기·되돌리기
  const splitTop = () => ev(`document.querySelector('${ROOT} .bk-split').getBoundingClientRect().top`);
  const top0 = await splitTop();
  await click(`${ROOT} .pop-btn`); await sleep(150);
  check("[파일 ▾] → 메뉴가 뜨고 표는 밀리지 않음", (await visible(`${ROOT} .bk-menu`)) && (await splitTop()) === top0);
  await audit("메뉴 띄움 1360×860", ROOT);
  await press("A ↔ B 바꾸기"); await sleep(250);
  const sum2 = (await texts(`${ROOT} .bk-sum`))[0];
  check("A↔B 바꾸기 → 추가·삭제가 서로 바뀌어 다시 비교", sum2.startsWith("추가 1 · 삭제 1 · 변경 2 · 동일 1") && (await rowsText())[0][3] === "AAA-001" && (await rowsText()).some((r) => r[0] === "추가" && r[3] === "AAA-003"), JSON.stringify(await rowsText()));
  await T.hot("z", { ctrl: true }); await sleep(300);
  check("Ctrl+Z → 바꾸기 되돌림(AAA-004 가 다시 추가)", (await rowsText()).some((r) => r[3] === "AAA-004" && r[0] === "추가"), JSON.stringify(await rowsText()));
  check("되돌림 알림", (await status()).startsWith("되돌렸습니다"), await status());
  await T.hot("y", { ctrl: true }); await sleep(300);
  check("Ctrl+Y → 다시 함", (await status()) === "다시 했습니다" && (await rowsText()).some((r) => r[3] === "AAA-003" && r[0] === "추가"), await status());
  // 되돌리기 기록: B 붙여넣기 · 거르기 네 번 · 바꾸기 — 여섯 번 되돌리면 경고 B 시점
  for (let i = 0; i < 6; i++) { await T.hot("z", { ctrl: true }); await sleep(260); }
  check("Ctrl+Z 여섯 번 → B 붙여넣기(b.txt)까지 되돌려 경고 B(1품목)로", (await infos())[1] === "1품목 읽음  [경고 1건]" && (await infos())[0] === "4품목 읽음", (await infos()).join("|"));
  for (let i = 0; i < 6; i++) { await T.hot("y", { ctrl: true }); await sleep(260); }
  check("Ctrl+Y 여섯 번 → 바꾼 상태로 돌아옴", (await infos()).join("|") === "4품목 읽음|4품목 읽음" && (await rowsText()).some((r) => r[3] === "AAA-003" && r[0] === "추가"), (await infos()).join("|"));

  // ───────── 내보내기
  await ev(`window.__dialogResult = null, window.__exports.length = 0, true`);
  await unfold();
  await press("엑셀로 내보내기"); await sleep(150);
  check("저장 취소 → 내보내지 않음", (await ev("window.__exports.length")) === 0);
  await ev(`window.__dialogResult = "/work/out/BOM비교.xlsx", true`);
  await press("엑셀로 내보내기"); await sleep(250);
  check("내보내기 → 명령 호출·상태 줄·폴더 기억", (await ev("window.__exports.length")) === 1 && (await status()) === "저장했습니다: /work/out/BOM비교.xlsx" && (await ev("window.__settings.bom_compare.last_export_dir")) === "/work/out", await status());
  await ev(`window.__dialogResult = "/work/읽기전용/BOM비교.xlsx", true`);
  await press("엑셀로 내보내기"); await sleep(250);
  check("저장 실패 → 오류 대화 상자 · 상태 줄", (await visible(".dialog")) && (await texts(".dialog .db"))[0].startsWith("저장하지 못했습니다.") && (await status()) === "내보내기 실패");
  await A.ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`); await sleep(150);

  // ───────── 열 너비·경계 기억
  const g = await center(`${ROOT} .bk-grip`, 3);
  await drag(g.x, g.y, g.x + 60, g.y);
  check("열 너비 끌기 → 기억(`columns` 키 <탭 id>.result)", Array.isArray(await ev("window.__ui.columns['bom_compare.result']")) && (await ev("window.__ui.columns['bom_compare.result'][3]")) > 100, JSON.stringify(await ev("window.__ui.columns")));
  const gut = await center(`${ROOT} .bk-gutter`);
  await drag(gut.x, gut.y, gut.x - 150, gut.y);
  const r1 = await ev("window.__ui.splits['bom_compare.table_detail']");
  check("경계 끌기 → 비율 기억(표 몫이 줄어듦)", typeof r1 === "number" && r1 < 0.68 && r1 > 0.3, r1);
  const gut2 = await center(`${ROOT} .bk-gutter`);
  await A.mouse("mouseMoved", gut2.x, gut2.y); await A.mouse("mousePressed", gut2.x, gut2.y, "left", 1); await A.mouse("mouseReleased", gut2.x, gut2.y, "left", 1); await A.mouse("mousePressed", gut2.x, gut2.y, "left", 2); await A.mouse("mouseReleased", gut2.x, gut2.y, "left", 2); await sleep(200);
  check("경계 두 번 누르기 → 기본 비율", (await ev("window.__ui.splits['bom_compare.table_detail']")) === 0.68, await ev("window.__ui.splits['bom_compare.table_detail']"));

  // ───────── 접기 기억·Ctrl+H
  await click(`${ROOT} .bk-top > .grow`); await sleep(150);
  check("바깥을 누르면 사라짐", !(await visible(`${ROOT} .bk-menu`)));
  await T.hot("h", { ctrl: true }); await sleep(200);
  check("Ctrl+H → 띄움", await visible(`${ROOT} .bk-menu`));
  await T.hot("h", { ctrl: true }); await sleep(200);
  check("Ctrl+H 다시 → 사라짐", !(await visible(`${ROOT} .bk-menu`)));
  await click(`${ROOT} .pop-btn`); await click(`${ROOT} .pop [aria-label="메뉴 고정"]`); await press("비교"); await sleep(250);
  check("[고정] → 비교해도 남고 저장됨", (await visible(`${ROOT} .bk-menu`)) && (await ev("window.__settings.bom_compare.menu_pinned")) === true);
  await click(`${ROOT} .pop [aria-label="메뉴 고정"]`);
  await press("?"); await sleep(150);
  check("[?] 도움말 대화 상자(여섯 항목)", (await texts(".dialog h2"))[0] === "BOM 비교 사용법" && (await texts(".dialog .db"))[0].split("\n").length === 6);
  await A.ev(`document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))`); await sleep(150);

  // ───────── 규격 칸(1.46.0) — 원본 test_drawbom_v1460_spec_col: 같은 줄 = 규격 그대로 · 바뀐 줄 '앞 → 뒤' · 규격 없는 줄은 빈칸
  await unfold();
  await clip(fixture("bom_compare", "spec_a.txt")); await press("A 붙여넣기"); await sleep(150); await unfold();   // 앞서 B 가 있어 A 를 붙이는 순간 비교되며 메뉴가 접힌다
  await clip(fixture("bom_compare", "spec_b.txt")); await press("B 붙여넣기"); await sleep(250);
  const sp = await rowsText();
  const spec = (pn) => (sp.find((r) => r[3] === pn) || [])[6];
  check("규격 칸: 같은 줄은 규격 그대로(가링 P10)", spec("SPC-002") === "P10", JSON.stringify(sp));
  check("규격 칸: 바뀐 줄은 '앞 → 뒤'(M4x10 → M4x12) · 바뀐 항목에 Description", spec("SPC-001") === "M4x10 → M4x12" && sp.find((r) => r[3] === "SPC-001")[8].includes("Description"), JSON.stringify(sp.find((r) => r[3] === "SPC-001")));
  check("규격 칸: 빈 쪽에서 채운 줄은 '- → M4' · 새 줄은 규격 그대로 · 지운 줄은 A 규격", spec("SPC-003") === "- → M4" && spec("SPC-005") === "D3" && spec("SPC-004") === "M4", JSON.stringify(sp));
  check("규격 칸: 소요량 칸은 한 칸 뒤 그대로('-' 포함 자리 유지)", sp.every((r) => r.length === 9) && sp.find((r) => r[3] === "SPC-005")[7] === "1");
  await audit("규격 칸 1360×860", ROOT);
  await shot("bc-05-spec");
  // 잘려 보이는 칸은 올려 둘 때 전체 글을 말풍선(title)으로 — 폭이 넉넉하면 말풍선 없음
  const tip = (pn, narrow) => ev(`(() => {
    const row = [...document.querySelectorAll('${ROOT} .bk-row')].find((r) => r.children[3].textContent === ${JSON.stringify(pn)});
    const c = row.children[6]; c.style.width = ${narrow ? "'28px'" : "''"};
    c.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }));
    const t = c.title; c.style.width = ''; return t;
  })()`);
  check("규격 칸: 잘리면 올려 둘 때 '앞 → 뒤' 전체가 말풍선으로", (await tip("SPC-001", true)) === "M4x10 → M4x12", await tip("SPC-001", true));
  check("규격 칸: 안 잘리는 칸(P10)은 말풍선 없음", (await tip("SPC-002", false)) === "");
  check("규격 칸: 1360 폭에서 실제로 잘리는 '앞 → 뒤'(131px > 121px)도 말풍선으로 전체가 보임", (await tip("SPC-001", false)) === "M4x10 → M4x12");
  await unfold();   // 비교하면 메뉴가 사라진다 — 아래 좁은 폭 시험은 띄운 채 시작

  // ───────── 좁은 폭·글자 크기
  await T.hot("h", { ctrl: true }); await sleep(150);
  await size(900, 600);
  await click(`${ROOT} .bk-row`, 1); await sleep(200);
  check("좁은 폭(900): 위아래로 쌓임 · 안내 글 '위 표'", (await ev(`document.querySelector('${ROOT} .bk-split').classList.contains('stacked')`)));
  await audit("900×600 접힘", ROOT);
  await shot("bc-02-narrow");
  await unfold();
  await audit("900×600 띄움", ROOT);
  await shot("bc-02b-narrow-pop");
  await T.hot("h", { ctrl: true }); await sleep(150);
  await size(1360, 860);
  await T.fontScale(130);
  await audit("글자 130% 접힘", ROOT);
  await unfold();
  await audit("글자 130% 띄움", ROOT);
  await shot("bc-03-font130");
  await T.fontScale(160);
  await audit("글자 160% 펼침", ROOT);
  await size(900, 600);
  await audit("900×600 글자 160% 펼침", ROOT);
  await T.hot("h", { ctrl: true }); await sleep(150);
  await audit("900×600 글자 160% 접힘", ROOT);
  await shot("bc-04-narrow-160");

  // ───────── 옛 판(8열)이 기억한 열 너비 — 규격 칸만 처음 폭으로 끼워 넣고 나머지는 살린다(1.46.0, 검토 9)
  await size(1360, 860); await T.fontScale(100);
  await ev(`window.__ui.columns['bom_compare#2.result'] = [61, 52, 53, 104, 91, 151, 71, 201], true`);
  await T.openTool("BOM 비교"); await sleep(300);
  const cols = await ev(`[...document.querySelectorAll('${ROOT} .bk-inner')].map((e) => e.style.getPropertyValue('--bk-cols'))`);
  const mine = cols.find((c) => c.includes("61px")) || "";
  const want = ["61", "52", "53", "104", "91", "151"].map((w) => `calc(${w}px * var(--k))`).join(" ") + " minmax(calc(80px * var(--k)), 1fr) " + ["71", "201"].map((w) => `calc(${w}px * var(--k))`).join(" ");
  check("8열 저장값: 규격 칸만 기본 폭(늘어남)으로 끼우고 나머지 폭은 그대로(상태 61·…·바뀐 항목 201)", mine === want, JSON.stringify(cols));
  check("열 수가 안 맞는 저장값(7열)은 버리고 기본 폭", await (async () => { await ev(`window.__ui.columns['bom_compare#3.result'] = [61, 52, 53, 104, 91, 151, 71], true`); await T.openTool("BOM 비교"); await sleep(300); const c = await ev(`[...document.querySelectorAll('${ROOT} .bk-inner')].map((e) => e.style.getPropertyValue('--bk-cols'))`); return !c.slice(-1)[0].includes("61px"); })());
} catch (e) {
  check("시험 중 예외 없음", false, e.stack || e);
}
await T.finish();
