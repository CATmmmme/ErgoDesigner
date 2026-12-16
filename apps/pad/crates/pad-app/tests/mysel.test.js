// 내 선정기 탭 화면 시험(W7-12 P2-L5b): 목록·오류 줄·빈 상태, 열기→입력 칸→계산 결과, 늦은 응답 버림, 가져오기 충돌 확인 흐름, 내보내기·첨부. Tauri 호출은 대역, DOM 은 이 파일 안의 가짜.
// 실제 창에서 도는 모습은 browser_smoke.mjs 53. 실행: node --test crates/pad-app/tests/mysel.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const { create, nav, pdfText } = require("../web/mysel/mysel.js");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다

class El {
  constructor(tag) {
    Object.assign(this, { tag, className: "", textContent: "", children: [], attrs: {}, value: "", disabled: false });
  }
  append(...x) { this.children.push(...x); }
  replaceChildren(...x) { this.children = x; }
  setAttribute(k, v) { this.attrs[k] = v; }
  focus() { El.focused = this; }
  click() { return this.onclick?.(); }
}
require("./common/readonly_guard.cjs").guardReadonly(El);
const all = (e) => [e, ...e.children.flatMap((c) => (c instanceof El ? all(c) : []))];
const texts = (e) => all(e).map((x) => x.textContent).filter(Boolean);
const find = (e, pred) => all(e).find(pred);
const doc = { createElement: (t) => new El(t) };
const tick = () => new Promise((r) => setImmediate(r));

const ITEMS = { items: [{ id: "a.one", name: "첫째", pdfs: [{ id: "P1", pdf: "x.pdf", present: true }] }, { id: "b.two", name: "둘째", pdfs: [] }], errors: [{ file: "bad.mdsel", error: "JSON 이 아닙니다" }] };
const DEF = { ok: true, problems: [], definition: { id: "a.one", name: "첫째", inputs: [{ key: "x", label: "하중", unit: "N", kind: "number" }, { key: "m", label: "재질", kind: "choice", choices: ["A", "B"] }], calc: [{ key: "y", label: "결과", unit: "mm", scope: "row" }] }, initial: { x: 2, m: "A" } };
const RUN = { ok: true, counts: { 적합: 1, 보류: 0, 제외: 0 }, errors: [], warnings: [], rows: [{ model: "부품1", status: "적합", values: { y: 4.5 }, reasons: [], checks: [{ key: "c", label: "강도", status: "통과", value: 4, op: "<=", limit: 5 }] }] };

// 알림은 공용 토스트(notify.js) — 대역이 낸 것의 마지막이 예전 상태 줄 자리다(R0721).
const toasts = [];
globalThis.padNotify = (text, opts) => toasts.push({ text, level: opts.level });
function setup({ replies = {}, answers = [] } = {}) {
  toasts.length = 0;
  const calls = [];
  const asked = [];
  const invoke = async (cmd, args) => {
    calls.push([cmd, args]);
    const r = replies[cmd];
    const v = typeof r === "function" ? await r(args, calls) : r;
    if (v instanceof Error) throw v;
    return typeof v === "string" || v === undefined ? v ?? null : JSON.parse(JSON.stringify(v));
  };
  const ask = async (t, labels, opts) => (asked.push([t, labels, opts]), answers.shift() ?? labels.at(-1));
  const box = new El("div");
  const v = create({ document: doc, invoke, ask, box, setTimer: (f) => (f(), 0), clearTimer: () => {} });
  return { v, box, calls, asked, status: () => { const t = toasts.at(-1); return { textContent: t ? t.text : "", className: t?.level === "error" ? "err" : "" }; } };
}
const J = JSON.stringify;

test("golden: 목록 — 이름·id·PDF 줄, 읽지 못한 정의는 따로 줄, 키로 이동", async () => {
  const { v, box } = setup({ replies: { mysel_list: ITEMS } });
  await v.refresh();
  const t = texts(box);
  assert.ok(["첫째", "a.one", "PDF 1개", "둘째", "PDF 없음", "읽지 못한 정의 1개", "bad.mdsel: JSON 이 아닙니다"].every((s) => t.includes(s)), t.join("|"));
  const btns = v.items();
  assert.equal(btns.length, 2);
  assert.ok(btns.every((b) => b.title && b.type === "button"));
  btns[0].onkeydown({ key: "ArrowDown", preventDefault() {} });
  assert.equal(El.focused, btns[1]);
  assert.deepEqual(["ArrowUp", "Home", "End", "x"].map((k) => nav(k, 0, 3)), [0, 0, 2, null]);
  assert.equal(nav("ArrowDown", 0, 0), null);
  assert.equal(pdfText([{ present: true }, { present: false }]), "PDF 2개 중 1개 없음");
});

test("빈 상태 글, 목록 읽기 실패는 그 글 그대로(조용히 비우지 않음)", async () => {
  let s = setup({ replies: { mysel_list: { items: [], errors: [] } } });
  await s.v.refresh();
  assert.ok(texts(s.box).some((x) => x.includes("정의가 아직 없습니다")));
  s = setup({ replies: { mysel_list: new Error("폴더를 읽지 못했습니다") } });
  await s.v.refresh();
  assert.ok(texts(s.box).some((x) => x === "목록을 읽지 못했습니다: 폴더를 읽지 못했습니다"));
});

test("golden: 열기 → 입력 칸(숫자·고르기) → 자동 계산 → 결과 표(값·단위·판정)", async () => {
  const { v, box, calls } = setup({ replies: { mysel_list: ITEMS, mysel_open: J(DEF), mysel_run: J(RUN) } });
  await v.refresh();
  await v.openDef("a.one");
  const num = find(box, (e) => e.tag === "input");
  assert.equal(num.value, "2");
  assert.equal(num.attrs.inputmode, "decimal");
  assert.equal(find(box, (e) => e.tag === "select").value, "A");
  assert.deepEqual(calls.at(-1), ["mysel_run", { id: "a.one", values: J({ x: 2, m: "A" }) }]);
  const t = texts(box);
  assert.ok(["적합 1 · 보류 0 · 제외 0", "결과 (mm)", "부품1", "4.5", "강도 통과 (4 <= 5)"].every((s) => t.includes(s)), t.join("|"));
  num.value = "7.5";
  num.oninput();
  await tick();
  assert.deepEqual(calls.at(-1), ["mysel_run", { id: "a.one", values: J({ x: 7.5, m: "A" }) }]);
  num.value = "abc";
  num.oninput();
  await tick();
  assert.equal(JSON.parse(calls.at(-1)[1].values).x, "abc", "숫자 아닌 글은 엔진이 거절하게 그대로 보낸다");
});

test("한글 조합 중 Enter(isComposing·keyCode 229)는 입력 칸에서 바로 계산을 부르지 않는다, 조합 아닌 Enter 는 부른다", async () => {
  const { v, box } = setup({ replies: { mysel_list: ITEMS, mysel_open: J(DEF), mysel_run: J(RUN) } });
  await v.refresh();
  await v.openDef("a.one");
  const num = find(box, (e) => e.tag === "input");
  let prevented = 0;
  const key = (init) => num.onkeydown({ key: "Enter", preventDefault: () => { prevented += 1; }, ...init });
  key({ isComposing: true }); key({ keyCode: 229 });
  assert.equal(prevented, 0, "조합 중 Enter 는 글자 확정이다 — 계산(runNow)으로 새지 않는다");
  key({});
  assert.equal(prevented, 1, "조합 아닌 Enter 는 그대로 계산");
});

test("엔진 오류·엔진 없음은 그 글을 그대로 보인다", async () => {
  let s = setup({ replies: { mysel_list: ITEMS, mysel_open: new Error("엔진 오류 글") } });
  await s.v.refresh();
  await s.v.openDef("a.one");
  assert.ok(texts(s.box).includes("열지 못했습니다: 엔진 오류 글"));
  s = setup({ replies: { mysel_list: ITEMS, mysel_open: J(DEF), mysel_run: J({ ok: false, error: "입력 'x': 숫자여야 합니다" }) } });
  await s.v.refresh();
  await s.v.openDef("a.one");
  assert.ok(texts(s.box).includes("계산 오류: 입력 'x': 숫자여야 합니다"));
  s = setup({ replies: { mysel_list: ITEMS, mysel_open: J({ ...DEF, problems: ["calc.y: 식 오류"] }), mysel_run: new Error("엔진이 죽었습니다") } });
  await s.v.refresh();
  await s.v.openDef("a.one");
  const t = texts(s.box);
  assert.ok(t.includes("calc.y: 식 오류") && t.includes("계산하지 못했습니다: 엔진이 죽었습니다"), t.join("|"));
});

test("edge_계산 팩이 없으면 열기·가져오기·첨부는 안내를 보이고 목록·내보내기는 된다", async () => {
  const why = "내 선정기 계산 팩(MYSEL)이 없거나 손상됐습니다. '팩 가져오기' 단추로 MYSEL 팩(.odpack)을 설치하세요.";
  const no = new Error(why);
  const { v, box, calls, status } = setup({
    replies: { mysel_list: ITEMS, mysel_open: no, mysel_import: no, mysel_attach_pdf: no, dialog_pick: "C:/a.mdsel", mysel_export: { format: "mdsel", pdf_count: 0 } },
    answers: ["정의만(.mdsel)"],
  });
  await v.refresh();
  await v.openDef("a.one");
  assert.ok(texts(box).includes("첫째"), "목록은 그대로");
  assert.ok(texts(box).includes(`열지 못했습니다: ${why}`));
  for (const act of [v.importFile, v.attachPdf]) {
    toasts.length = 0;
    await act();
    assert.ok(status().textContent.includes(why) && status().className === "err", status().textContent);
  }
  await find(box, (e) => e.tag === "button" && e.textContent === "내보내기…").click();
  assert.equal(calls.filter((c) => c[0] === "mysel_export").length, 1);
  assert.equal(status().className, "");
});

test("늦게 온 옛 계산·옛 열기 응답은 버리고 마지막 것만 반영한다", async () => {
  const waits = [];
  const hold = () => new Promise((r) => waits.push(r));
  const { v, box, calls } = setup({ replies: { mysel_list: ITEMS, mysel_open: J(DEF), mysel_run: async () => (waits.length < 2 ? await hold() : J({ ...RUN, rows: [{ ...RUN.rows[0], model: "새 결과" }] })) } });
  await v.refresh();
  const first = v.openDef("a.one"); // 처음 계산이 매달린다
  await tick();
  const num = find(box, (e) => e.tag === "input");
  num.value = "9";
  num.oninput(); // 두 번째 계산도 매달린다
  await tick();
  waits[1](J({ ...RUN, rows: [{ ...RUN.rows[0], model: "마지막 결과" }] }));
  await tick();
  waits[0](J({ ...RUN, rows: [{ ...RUN.rows[0], model: "옛 결과" }] }));
  await first;
  await tick();
  const t = texts(box);
  assert.ok(t.includes("마지막 결과") && !t.includes("옛 결과"), t.join("|"));
  // 다른 정의를 연 뒤에 도착한 옛 열기 응답도 버린다
  let late;
  const s = setup({ replies: { mysel_list: ITEMS, mysel_open: (a) => (a.id === "a.one" ? new Promise((r) => (late = r)) : J({ ...DEF, definition: { ...DEF.definition, name: "둘째 정의" } })), mysel_run: J(RUN) } });
  await s.v.refresh();
  const slow = s.v.openDef("a.one");
  await s.v.openDef("b.two");
  late(J(DEF));
  await slow;
  assert.equal(s.v.st.id, "b.two");
  assert.equal(find(s.box, (e) => e.className === "msel-def").textContent, "둘째 정의");
  assert.equal(calls.length > 0, true);
});

test("golden: 가져오기 — 취소 단추가 기본 초점, 충돌에서 취소하면 replace 호출 없음, 바꾸기면 같은 경로로 replace=true", async () => {
  const conflict = { status: "conflict", id: "a.one", name: "첫째", pdf_count: 0, warnings: [], problems: [] };
  const done = { status: "imported", id: "a.one", name: "첫째", pdf_count: 1, warnings: ["주의 하나"], problems: [] };
  let s = setup({ replies: { dialog_pick: "C:/in.mdsel", mysel_list: ITEMS, mysel_import: conflict }, answers: ["취소"] });
  await s.v.importFile();
  assert.deepEqual(s.asked[0].slice(1), [["바꾸기", "취소"], { focusIndex: 1 }]);
  assert.deepEqual(s.calls.filter((c) => c[0] === "mysel_import").map((c) => c[1]), [{ path: "C:/in.mdsel", replace: false }]);
  assert.match(s.status().textContent, /바꾸지 않았습니다/);
  s = setup({ replies: { dialog_pick: "C:/in.mdsel", mysel_list: ITEMS, mysel_import: (a) => (a.replace ? done : conflict) }, answers: ["바꾸기"] });
  await s.v.importFile();
  assert.deepEqual(s.calls.filter((c) => c[0] === "mysel_import").map((c) => c[1]), [{ path: "C:/in.mdsel", replace: false }, { path: "C:/in.mdsel", replace: true }]);
  assert.match(s.status().textContent, /가져왔습니다\(PDF 1개\) — 주의: 주의 하나/);
  assert.ok(s.calls.some((c) => c[0] === "mysel_list"), "가져온 뒤 목록을 다시 읽는다");
});

test("가져오기: 같음·잘못된 파일·취소·명령 오류를 각각 글로 보인다", async () => {
  const run = async (imp, pick = "C:/x.mdpack") => {
    const s = setup({ replies: { dialog_pick: pick, mysel_list: ITEMS, mysel_import: imp } });
    await s.v.importFile();
    return [s.status().textContent, s.status().className, s.calls.filter((c) => c[0] === "mysel_import").length];
  };
  assert.match((await run({ status: "same", id: "a", name: "A" }))[0], /이미 같은 정의가 있어 바꾼 것이 없습니다/);
  const bad = await run({ status: "invalid", problems: ["zip 이 아닙니다", "id 없음"] });
  assert.equal(bad[0], "가져오지 못했습니다: zip 이 아닙니다 / id 없음");
  assert.match(bad[1], /err/);
  assert.deepEqual((await run({}, null)).slice(2), [0], "대화상자 취소는 명령을 부르지 않는다");
  const fail = await run(new Error("파일이 너무 큽니다"));
  assert.equal(fail[0], "파일이 너무 큽니다");
  assert.match(fail[1], /err/);
});

test("내보내기: PDF 가 있으면 형식을 묻고 확장자·includePdf 가 맞는다, 첨부는 PDF 대화상자 경로로", async () => {
  const reps = { mysel_list: ITEMS, mysel_open: J(DEF), mysel_run: J(RUN), mysel_export: { format: "mdpack", pdf_count: 1 }, mysel_attach_pdf: { id: "a.one", source: { pdf: "x.pdf" }, moved_old: true } };
  const s = setup({ replies: { ...reps, dialog_pick: "C:/out.mdpack" }, answers: ["PDF 포함(.mdpack)"] });
  await s.v.refresh();
  await s.v.openDef("a.one");
  await s.v.exportDef();
  assert.deepEqual(s.calls.find((c) => c[0] === "dialog_pick")[1], { filter: "내 선정기 묶음(.mdpack)", exts: ["mdpack"], saving: true });
  assert.deepEqual(s.calls.find((c) => c[0] === "mysel_export")[1], { id: "a.one", path: "C:/out.mdpack", includePdf: true });
  assert.match(s.status().textContent, /내보냈습니다\(\.mdpack, PDF 1개\)/);
  await s.v.attachPdf();
  assert.deepEqual(s.calls.filter((c) => c[0] === "dialog_pick").at(-1)[1].exts, ["pdf"]);
  assert.match(s.status().textContent, /PDF 를 첨부했습니다\(x\.pdf\).*pdf_replaced/);
  const n = setup({ replies: { ...reps, dialog_pick: "C:/o.mdsel" } });
  await n.v.refresh();
  await n.v.openDef("b.two");
  await n.v.exportDef();
  assert.equal(n.asked.length, 0, "PDF 가 없으면 묻지 않는다");
  assert.equal(n.calls.find((c) => c[0] === "mysel_export")[1].includePdf, false);
});

// 엔진이 실제로 내는 꼴: 기본값 kind "number"·scope "global" 은 정의에서 생략된다(rv1 L5b #1·#2).
const DEF_DEFAULTS = { ok: true, problems: [], definition: { id: "d.one", name: "기본값", inputs: [{ key: "x", label: "하중" }], calc: [{ key: "g", label: "공통", unit: "N" }, { key: "y", scope: "row" }] }, initial: { x: 2 } };

test("kind 를 생략한 입력은 숫자로 보낸다(rv1 #1)", async () => {
  const { v, box, calls } = setup({ replies: { mysel_list: ITEMS, mysel_open: J(DEF_DEFAULTS), mysel_run: J({ ok: true, counts: {}, rows: [] }) } });
  await v.refresh();
  await v.openDef("d.one");
  assert.equal(find(box, (e) => e.tag === "input").attrs.inputmode, "decimal");
  assert.deepEqual(calls.at(-1), ["mysel_run", { id: "d.one", values: J({ x: 2 }) }]);
});

test("scope 를 생략한 계산은 공통 — globals 값을 보이고 후보 행이 없어도 보인다(rv1 #2)", async () => {
  const run = { ok: true, counts: {}, errors: [], warnings: [], globals: { g: 5 }, rows: [] };
  const { v, box } = setup({ replies: { mysel_list: ITEMS, mysel_open: J(DEF_DEFAULTS), mysel_run: J(run) } });
  await v.refresh();
  await v.openDef("d.one");
  const t = texts(box);
  assert.ok(t.includes("공통 (N)") && t.includes("5") && t.includes("후보 행이 없습니다."), t.join("|"));
  const withRows = setup({ replies: { mysel_list: ITEMS, mysel_open: J(DEF_DEFAULTS), mysel_run: J({ ...run, rows: [{ model: "m", status: "적합", values: { y: 1 }, checks: [] }] }) } });
  await withRows.v.refresh();
  await withRows.v.openDef("d.one");
  const t2 = texts(withRows.box);
  assert.ok(t2.includes("5") && t2.includes("1") && !t2.includes("—"), t2.join("|"));
});

test("{code, message} 오류 객체는 message(없으면 code)로 보인다(rv1 #4)", async () => {
  let s = setup({ replies: { mysel_list: ITEMS, mysel_open: J(DEF), mysel_run: J({ ok: false, error: { code: "invalid_values", message: "입력값이 너무 큽니다" } }) } });
  await s.v.refresh();
  await s.v.openDef("a.one");
  assert.ok(texts(s.box).includes("계산 오류: 입력값이 너무 큽니다"), texts(s.box).join("|"));
  const obj = { code: "no_file" };
  s = setup({ replies: { mysel_list: ITEMS, mysel_open: () => { throw obj; } } });
  await s.v.refresh();
  await s.v.openDef("a.one");
  assert.ok(texts(s.box).includes("열지 못했습니다: no_file"), texts(s.box).join("|"));
});

test("stop: 예약한 계산을 취소하고 늦게 온 열기 응답은 버린다(rv1 #3)", async () => {
  const timers = [];
  const calls = [];
  let release;
  const invoke = async (cmd) => {
    calls.push(cmd);
    if (cmd === "mysel_list") return ITEMS;
    if (cmd === "mysel_open") return new Promise((r) => (release = () => r(J(DEF))));
    return J(RUN);
  };
  const box = new El("div");
  const v = create({ document: doc, invoke, ask: async () => "", box, setTimer: (f) => timers.push(f) - 1, clearTimer: (i) => (timers[i] = null) });
  await v.refresh();
  const opening = v.openDef("a.one");
  await tick();
  v.stop();
  release();
  await opening;
  assert.ok(!calls.includes("mysel_run"), "닫은 뒤 열기 응답이 계산을 시작했다");
});

// ---- W8-10 L6 정의 편집 화면. 대역 응답은 뒤쪽 mysel_save 가 내는 꼴(tests/mysel_l6.rs 와 같은 필드). ----
// ORIG = 저장된 원본 글(`text`). 엔진 정규화(`definition`)는 기본값과 같은 키(kind "number"·show true·표 열 from/parse)를 생략한다(schema.py to_dict).
const ORIG = {
  format: "mdesign.selector/1", id: "a.one", name: "첫째", group: "내 그룹", sources: [{ id: "P1", pdf: "x.pdf" }], diagram: { kind: "bar", extra: [1, 2] },
  tables: { T: { kind: "rows", columns: [{ key: "model" }, { key: "len", unit: "mm", from: "L", parse: "number" }], rows: [["M1", 3], ["M2", 4]], key: "model" } },
  inputs: [{ key: "x", label: "하중", unit: "N", kind: "number" }, { key: "m", kind: "choice", choices: ["A", "B"], default: "A" }],
  calc: [{ key: "y", label: "결과", expr: "x*2", scope: "row", show: true }, { key: "g", expr: "x+1" }],
  checks: [],
  select: { mode: "each_row", table: "T" },
};
const FULL = JSON.parse(J(ORIG));
delete FULL.inputs[0].kind;
delete FULL.calc[0].show;
delete FULL.tables.T.columns[1].from;
delete FULL.tables.T.columns[1].parse;
const open2 = (orig, def = orig) => ({ ok: true, problems: [], hash: "h1", definition: def, text: J(orig, null, 2), initial: { x: 2, m: "A" } });
const OPEN2 = open2(ORIG, FULL);
const byLabel = (box, l) => find(box, (e) => e.attrs["aria-label"] === l);
const btn = (box, title) => find(box, (e) => e.tag === "button" && e.title === title);
const SAVE = "엔진 검사를 거쳐 정의를 저장하기";
const typeIn = (el, v) => { el.value = v; el.oninput(); };
async function editing(extra = {}) {
  const s = setup({ replies: { mysel_list: ITEMS, mysel_open: J(OPEN2), mysel_run: J(RUN), ...extra.replies }, answers: extra.answers });
  await s.v.refresh();
  await s.v.openDef("a.one");
  await btn(s.box, "이 정의를 표 형식으로 고치기").click();
  return s;
}
const savedText = (s) => JSON.parse(s.calls.filter((c) => c[0] === "mysel_save").at(-1)[1].text);

test("편집: 안 고치고 저장하면 모르는 키·기본값 생략이 그대로(왕복), 고친 칸만 바뀐다", async () => {
  const s = await editing({ replies: { mysel_save: { status: "saved", id: "a.one", name: "첫째", hash: "h2", created: false, problems: [] } } });
  assert.equal(byLabel(s.box, "입력 1번 줄 종류").value, "number", "kind 생략은 숫자로 보임");
  assert.ok(texts(s.box).some((t) => t.startsWith("표로 고치지 않고 그대로 보존하는 부분: group, sources, diagram, tables, select")));
  await btn(s.box, SAVE).click();
  const [, args] = s.calls.find((c) => c[0] === "mysel_save");
  assert.deepEqual([args.id, args.expected], ["a.one", "h1"]);
  assert.deepEqual(JSON.parse(args.text), ORIG, "안 바꾼 것은 그대로 — 정규화가 뺀 키(kind·show·from·parse)도 남는다");
  const s2 = await editing({ replies: { mysel_save: { status: "invalid", problems: ["calc(g).expr: 식 오류"] } } });
  typeIn(byLabel(s2.box, "입력 1번 줄 이름"), "하중2");
  typeIn(byLabel(s2.box, "후보 표(T) 2번 줄 len"), "9");
  const sel = byLabel(s2.box, "계산 2번 줄 범위");
  sel.value = "summary";
  sel.onchange();
  await btn(s2.box, SAVE).click();
  const want = JSON.parse(J(ORIG));
  want.inputs[0].label = "하중2";
  want.tables.T.rows[1][1] = 9;
  want.calc[1].scope = "summary";
  assert.deepEqual(savedText(s2), want);
});

test("편집: 줄 더하기·빼기·순서 옮기기, 없던 구역은 줄을 더할 때만 붙는다", async () => {
  const lean = open2({ format: "mdesign.selector/1", id: "a.one", name: "첫째", inputs: [{ key: "a" }, { key: "b" }] });
  const s = await editing({ replies: { mysel_open: J(lean), mysel_save: { status: "invalid", problems: [] } } });
  await btn(s.box, "입력 2번 줄 위로").click();
  await btn(s.box, "입력 2번 줄 빼기").click();
  await btn(s.box, "입력 표에 줄 더하기").click();
  typeIn(byLabel(s.box, "입력 2번 줄 키"), "c");
  await btn(s.box, "계산 표에 줄 더하기").click();
  assert.equal(El.focused, byLabel(s.box, "계산 1번 줄 키"), "더한 줄의 첫 칸에 초점");
  await btn(s.box, SAVE).click();
  const t = savedText(s);
  assert.deepEqual([t.inputs, t.calc, "checks" in t], [[{ key: "b" }, { key: "c" }], [{ key: "", expr: "" }], false]);
});

test("편집: status 넷과 문자열 오류를 모두 화면에 보인다", async () => {
  let s = await editing({ replies: { mysel_save: { status: "invalid", problems: ["inputs[1]: 모르는 칸 'zz'", "정의: 형식 오류"] } } });
  await btn(s.box, SAVE).click();
  assert.ok(["inputs[1]: 모르는 칸 'zz'", "정의: 형식 오류"].every((p) => texts(s.box).includes(p)));
  assert.ok(find(s.box, (e) => e.tag === "ul" && e.attrs.role === "alert"));
  const bad = all(s.box).filter((e) => e.tag === "tr" && e.className === "msel-bad");
  assert.equal(bad.length, 1, "줄을 가리키는 문제는 그 줄 표시");
  assert.equal(bad[0].children[0].textContent, "2");
  s = await editing({ replies: { mysel_save: { status: "conflict", id: "x.new", name: "있는 것" } } });
  await btn(s.box, SAVE).click();
  assert.ok(texts(s.box).some((t) => t.includes("같은 id 'x.new'") && t.includes("덮어쓰지 않습니다")));
  s = await editing({ replies: { mysel_save: { status: "stale", id: "a.one", hash: "h9" } }, answers: ["취소"] });
  await btn(s.box, SAVE).click();
  assert.deepEqual(s.asked.at(-1).slice(1), [["편집 버리고 다시 열기", "취소"], { focusIndex: 1 }]);
  assert.ok(texts(s.box).some((t) => t.includes("그 사이 저장된 정의가 바뀌었습니다")));
  assert.ok(byLabel(s.box, "입력 1번 줄 키"), "취소하면 편집 화면 그대로");
  s = await editing({ replies: { mysel_save: { status: "stale", id: "a.one", hash: "h9" } }, answers: ["편집 버리고 다시 열기"] });
  await btn(s.box, SAVE).click();
  assert.equal(s.v.st.edit, null);
  assert.deepEqual(s.calls.slice(-2).map((c) => c[0]), ["mysel_open", "mysel_run"], "다시 열기");
  s = await editing({ replies: { mysel_save: new Error("엔진 오류 글") } });
  await btn(s.box, SAVE).click();
  assert.ok(texts(s.box).includes("저장하지 못했습니다: 엔진 오류 글"));
  assert.equal(btn(s.box, SAVE).disabled, false, "오류 뒤 다시 저장할 수 있다");
  s = await editing({ replies: { mysel_save: { code: "E", message: "객체 오류" } } });
  await btn(s.box, SAVE).click();
  assert.ok(texts(s.box).some((t) => t.startsWith("알 수 없는 저장 결과")));
});

test("편집: saved 면 다시 열어 계산 화면으로, 목록을 새로 읽는다(새로 만들기는 id 없이·글 안 id)", async () => {
  let list = 0;
  const s = setup({ replies: { mysel_list: () => (++list, ITEMS), mysel_open: J(OPEN2), mysel_run: J(RUN), mysel_save: { status: "saved", id: "n.new", name: "새것", hash: "h3", created: true, problems: [] } } });
  await s.v.refresh();
  await btn(s.box, "빈 정의를 표 형식으로 새로 만들기").click();
  assert.ok(!btn(s.box, "이 정의를 표 형식으로 고치기"), "새 정의에는 편집 단추 없음");
  assert.equal(byLabel(s.box, "입력").tag, "table");
  typeIn(find(s.box, (e) => e.id === "msel-ed-id"), "n.new");
  typeIn(find(s.box, (e) => e.id === "msel-ed-이름"), "새것");
  await btn(s.box, SAVE).click();
  const [, a] = s.calls.find((c) => c[0] === "mysel_save");
  assert.deepEqual([a.id, a.expected, JSON.parse(a.text).id], [null, null, "n.new"]);
  assert.equal(list, 2, "저장 뒤 목록 다시 읽기");
  assert.deepEqual(s.calls.slice(-2).map((c) => c[0]), ["mysel_open", "mysel_run"]);
  assert.match(s.status().textContent, /'새것'\(n\.new\) 를 저장했습니다\(새 정의\)/);
  assert.ok(find(s.box, (e) => e.className === "msel-counts"), "계산 화면으로 돌아옴");
  assert.equal(s.v.st.edit, null);
});

test("편집: 고친 것이 있을 때만 확인(기본 초점 취소) — 정의 고르기·취소·탭 닫기", async () => {
  let s = await editing();
  await s.v.openDef("b.two"); // 안 고쳤으면 묻지 않는다
  assert.equal(s.asked.length, 0);
  assert.equal(s.v.st.edit, null);
  s = await editing({ answers: ["취소", "취소", "버리기"] });
  typeIn(byLabel(s.box, "입력 1번 줄 이름"), "고침");
  await s.v.openDef("b.two");
  assert.deepEqual(s.asked[0].slice(1), [["버리기", "취소"], { focusIndex: 1 }]);
  assert.equal(s.v.st.id, "a.one", "취소하면 그대로");
  await btn(s.box, "고치기를 그만두고 계산 화면으로 돌아가기").click();
  assert.equal(s.asked.length, 2);
  assert.ok(s.v.st.edit);
  assert.equal(await s.v.confirmLeave(), true, "버리기를 고르면 나갈 수 있다");
  assert.equal(s.asked.length, 3);
  s = await editing();
  await btn(s.box, "고치기를 그만두고 계산 화면으로 돌아가기").click();
  assert.equal(s.asked.length, 0);
  assert.ok(find(s.box, (e) => e.className === "msel-counts"), "안 고쳤으면 바로 계산 화면");
});

test("편집: 저장 중 두 번 눌러도 호출은 한 번, 탭을 닫으면 진행 중 응답은 버린다", async () => {
  let release;
  const gate = new Promise((r) => (release = r));
  const s = await editing({ replies: { mysel_save: async () => (await gate, { status: "saved", id: "a.one", name: "첫째", hash: "h2", created: false, problems: [] }) } });
  const save = btn(s.box, SAVE);
  const p1 = save.click();
  const p2 = s.v.save();
  await tick();
  assert.equal(save.disabled, true);
  assert.equal(s.calls.filter((c) => c[0] === "mysel_save").length, 1);
  s.v.stop();
  release();
  await p1;
  await p2;
  assert.equal(s.calls.filter((c) => ["mysel_open", "mysel_run"].includes(c[0])).length, 2, "열기·계산은 편집 전 한 번씩뿐 — 닫은 뒤 응답은 반영되지 않음");
  assert.equal(s.status().textContent, "");
});

const ENGINE_BAD = (extra) => ({ status: "invalid", problems: extra });

test("저장 중에는 편집 칸·줄 단추를 막고(고친 것은 유실 없음), 끝나면 푼다(rv1 L6 #1)", async () => {
  let release;
  const gate = new Promise((r) => (release = r));
  const s = await editing({ replies: { mysel_save: async () => (await gate, ENGINE_BAD(["inputs[0](x): 문제"])) } });
  const p = btn(s.box, SAVE).click();
  await tick();
  const name = byLabel(s.box, "입력 1번 줄 이름");
  assert.equal(name.disabled, true);
  assert.equal(btn(s.box, "입력 2번 줄 위로").disabled, true);
  assert.equal(btn(s.box, "입력 표에 줄 더하기").disabled, true);
  assert.equal(find(s.box, (e) => e.id === "msel-ed-이름").disabled, true);
  typeIn(name, "B"); // 막힌 칸에 값이 들어와도 초안은 안 바뀐다
  btn(s.box, "입력 2번 줄 위로").click();
  assert.deepEqual(s.v.st.edit.draft.inputs.map((i) => i.key), ["x", "m"]);
  assert.equal(s.v.st.edit.draft.inputs[0].label, "하중");
  release();
  await p;
  assert.equal(byLabel(s.box, "입력 1번 줄 이름").disabled, false);
  assert.equal(btn(s.box, "입력 2번 줄 위로").disabled, false);
  assert.equal(btn(s.box, "입력 1번 줄 위로").disabled, true, "첫 줄의 위로는 원래대로 막힘");
  assert.equal(all(s.box).filter((e) => e.className === "msel-bad").length, 1, "문제 줄 표시");
});

test("목록을 새로 읽어 정의가 빠져도 고친 내용이 있으면 편집 화면·초안을 둔다(rv1 L6 #2)", async () => {
  let list = ITEMS;
  const s = await editing({ replies: { mysel_list: () => list } });
  typeIn(byLabel(s.box, "입력 1번 줄 이름"), "고침");
  list = { items: [ITEMS.items[1]], errors: [{ file: "a.one.mdsel", error: "깨짐" }] };
  await s.v.refresh();
  assert.ok(s.v.st.edit, "편집 유지");
  assert.equal(s.v.st.edit.draft.inputs[0].label, "고침");
  assert.equal(s.v.st.id, "a.one");
  assert.match(s.status().textContent, /편집 화면을 그대로 둡니다/);
  const t = await editing({ replies: { mysel_list: () => list } });
  await t.v.refresh();
  assert.equal(t.v.st.id, null, "안 고쳤으면 예전처럼 닫는다");
});

test("큰 정수가 원본 글에 있으면 편집을 막고 이유를 보인다, 문자열 안 숫자는 괜찮다(rv1 L6 #4)", async () => {
  const big = { format: "mdesign.selector/1", id: "a.one", name: "큰 수", inputs: [{ key: "x", default: 1 }] };
  const bigText = J(big).replace('"default":1', '"default":9007199254740993'); // JS 객체로는 쓸 수 없는 원본 글자
  let s = await editing({ replies: { mysel_open: J({ ...open2(big), text: bigText }) } });
  assert.equal(s.v.st.edit, null);
  assert.equal(find(s.box, (e) => e.tag === "button" && e.title === "이 정의를 표 형식으로 고치기").disabled, true);
  assert.ok(texts(s.box).some((t) => t.includes("큰 정수") && t.includes("편집을 막았습니다")));
  assert.ok(bigText.includes("9007199254740993"));
  const ok = { ...big, name: "9007199254740993", inputs: [{ key: "x", default: 9007199254740991 }, { key: "y", default: 1.5e300 }] };
  s = await editing({ replies: { mysel_open: J(open2(ok)) } });
  assert.ok(s.v.st.edit, "안전 정수·문자열 안 숫자·실수는 편집 가능");
});

test("후보 표 칸은 그 칸의 원래 종류를 따른다 — 혼합 열에서 숫자를 고쳐도 숫자(rv1 L6 #5)", async () => {
  const mixed = { ...ORIG, tables: { T: { kind: "rows", columns: [{ key: "model" }, { key: "len" }], rows: [["M1", 1], ["M2", "n/a"]], key: "model" } } };
  const s = await editing({ replies: { mysel_open: J(open2(mixed)), mysel_save: ENGINE_BAD([]) } });
  typeIn(byLabel(s.box, "후보 표(T) 1번 줄 len"), "2");
  typeIn(byLabel(s.box, "후보 표(T) 2번 줄 len"), "m/a");
  await btn(s.box, "후보 표(T) 표에 줄 더하기").click();
  typeIn(byLabel(s.box, "후보 표(T) 3번 줄 len"), "5");
  await btn(s.box, SAVE).click();
  assert.deepEqual(savedText(s).tables.T.rows.slice(0, 2), [["M1", 2], ["M2", "m/a"]]);
  assert.equal(savedText(s).tables.T.rows[2][1], "5", "열이 혼합이면 새 칸은 글");
});

test("saved 뒤 목록을 기다리는 사이 탭을 닫으면 열기·계산을 부르지 않는다(rv1 L6 #6)", async () => {
  let release;
  let n = 0;
  const s = await editing({ replies: { mysel_save: { status: "saved", id: "a.one", name: "첫째", hash: "h2", created: false, problems: [] }, mysel_list: () => (++n > 1 ? new Promise((r) => (release = () => r(ITEMS))) : ITEMS) } });
  const before = s.calls.length;
  const p = btn(s.box, SAVE).click();
  await tick();
  assert.equal(await s.v.confirmLeave(), true);
  s.v.stop();
  release();
  await p;
  assert.deepEqual(s.calls.slice(before).map((c) => c[0]), ["mysel_save", "mysel_list"]);
});

test("키 기반 문제 글(calc(y).expr·inputs[0](x)·checks(c))도 그 줄을 표시한다(rv1 L6 #7)", async () => {
  const s = await editing({ replies: { mysel_save: ENGINE_BAD(["calc(g).expr: 식 오류", "inputs[1](m): 문제", "checks(없음): 문제"]) } });
  await btn(s.box, SAVE).click();
  const bad = all(s.box).filter((e) => e.tag === "tr" && e.className === "msel-bad").map((e) => e.children[0].textContent);
  assert.deepEqual(bad.sort(), ["2", "2"], "계산 g 는 2번 줄, 입력 m 도 2번 줄, 없는 키는 표시 없음");
});
