// .mcdx 변환 보고서 화면 시험(W8-5 P5-MC2, 판 5단계로 '의존성 순서로 바꾸기' 화면은 걷음): 보고서 글, 영역 넣기 메뉴 항목, 대화상자 → mcdx_import → 보고서. 가짜 DOM 은 common/fake_dom.cjs.
// 실행: node --test crates/pad-app/tests/mcdxreport.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const { El } = require("./common/fake_dom.cjs");
const mcdx = require("../web/mcdxreport.js");

const makeDoc = (ids) => {
  const byId = Object.fromEntries(ids.map((id) => [id, new El("div")]));
  return { byId, createElement: (tag) => new El(tag), getElementById: (id) => byId[id] || null };
};

const report = (items = [], board) => ({ regions: 7, definitions: 7, redefinitions: 1, globals: 0, items, ...(board ? { board } : {}) });

function setup({ replies = {}, answers = [] } = {}) {
  const document = makeDoc(["add-pop"]);
  const calls = [];
  const said = [];
  const asked = [];
  const invoke = async (cmd, args) => {
    calls.push([cmd, args]);
    const r = replies[cmd];
    if (r instanceof Error) throw r;
    return r ?? null;
  };
  const ctx = {
    drain: async () => { calls.push(["drain"]); },
    say: (text, isError) => said.push([text, isError]),
    ask: async (text, labels, opts) => { asked.push([text, labels, opts]); return answers.shift() ?? labels.at(-1); },
  };
  const api = mcdx.install(document, invoke, ctx);
  return { document, api, calls, said, asked };
}

test("golden: 보고서 글 — 개수 한 줄, 손실은 코드별로 묶어 예 3개까지, 확인 필요(O1·N1)는 따로", () => {
  const items = [
    ...[1, 2, 3, 4, 5].map((n) => ({ code: "V1", region: `r${n}`, left: 0, top: n * 19.2, message: `서식 ${n}` })),
    { code: "G1", region: "r9", left: 0, top: 19.2, message: "참조 미해소(정의 없음): w" },
    { code: "O1", region: "r8", left: 5, top: 7, message: "겹침" },
  ];
  const s = mcdx.summarizeImport(report(items));
  assert.equal(s.count, 7);
  const lines = s.text.split("\n");
  assert.equal(lines[0], "영역 7개 · 정의 7개(다시 정의 1개, 전역 0개)를 가져왔습니다.");
  assert.ok(lines.includes("옮기지 못했거나 바뀐 항목 6건"));
  assert.ok(lines.includes("V1 서식 손실 — 5건"));
  assert.equal(lines.filter((l) => l.startsWith("  · r") && l.includes("서식")).length, 3, "예는 3개까지");
  assert.ok(lines.includes("  …외 2건"));
  assert.ok(lines.includes("G1 참조 미해소 — 1건"));
  assert.ok(lines.includes("  · r9 (왼쪽 0, 위 19.2): 참조 미해소(정의 없음): w"));
  assert.ok(lines.includes("원본과 맞는지 확인할 항목 1건") && lines.includes("O1 겹친 영역의 읽는 순서 — 1건"));
});

test("edge: 손실이 0건이어도 보고서는 만들고, 보고서가 비었거나 모르는 코드여도 깨지지 않는다", () => {
  assert.match(mcdx.summarizeImport(report()).text, /옮기지 못했거나 확인할 항목은 없습니다/);
  assert.equal(mcdx.summarizeImport(undefined).count, 0);
  const s = mcdx.summarizeImport(report([{ code: "Q9", region: "", left: 0, top: 0, message: "문서 전체" }]));
  assert.ok(s.text.includes("Q9 — 1건") && s.text.includes("  · 문서 전체"));
});

test("golden: 판으로 열었다는 줄 — 카드 수·묶음 수(5단계)", () => {
  const s = mcdx.summarizeImport(report([], { cards: 5, groups: 2 }));
  assert.ok(s.text.split("\n").includes("새 판으로 열었습니다 — 카드 5장 · 묶음 2개. 저장하면 판(.odboard)이 됩니다."));
  assert.ok(!mcdx.summarizeImport(report([], { cards: 3, groups: 0 })).text.includes("묶음"));
  assert.ok(!mcdx.summarizeImport(report()).text.includes("새 판"), "판 보고가 없으면 그 줄도 없다");
});

test("golden: 메뉴 항목은 가져오기 하나뿐(순서 바꾸기 항목은 걷음)", () => {
  const t = setup();
  assert.deepEqual(t.document.byId["add-pop"].children.map((c) => c.id), ["mcdx-import"]);
  assert.equal(t.api.imp.hidden, false);
  assert.equal(t.api.runReorder, undefined);
});

test("golden: 가져오기 → 열기 대화상자(mcdx) → mcdx_import → 대기열 비움 → 보고서(닫기만)", async () => {
  const t = setup({ replies: { dialog_pick: "C:/a/b.mcdx", mcdx_import: { id: "d2", report: report() } } });
  const s = await t.api.runImport();
  assert.equal(s.count, 0);
  assert.deepEqual(t.calls.map((c) => c[0]), ["dialog_pick", "mcdx_import", "drain"]);
  assert.deepEqual(t.calls[0][1], { filter: "Mathcad Prime 문서(.mcdx)", exts: ["mcdx"], saving: false });
  assert.deepEqual(t.calls[1][1], { path: "C:/a/b.mcdx" });
  assert.deepEqual(t.asked[0][1], ["닫기"]);
  assert.equal(t.said.length, 0);
});

test("edge: 대화상자 취소·가져오기 오류는 조용히 넘어가지 않고 알린다", async () => {
  const cancel = setup({ replies: { dialog_pick: null } });
  assert.equal(await cancel.api.runImport(), null);
  assert.deepEqual(cancel.calls.map((c) => c[0]), ["dialog_pick"]);
  const broken = setup({ replies: { dialog_pick: "C:/a/b.mcdx", mcdx_import: new Error("mcdx_unsafe_zip: 열 수 없음") } });
  assert.equal(await broken.api.runImport(), null);
  assert.deepEqual(broken.said, [["Error: mcdx_unsafe_zip: 열 수 없음", true]]);
});
