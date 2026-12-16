// S4 결함 찾기 1회차 수정 시험(재현 먼저). 실행: node --test crates/pad-app/tests/cite_fix.test.js — 자료는 모두 지어낸 것.
const test = require("node:test");
const assert = require("node:assert/strict");
const { Element } = require("./common/fake_dom.cjs");

const kinds = require("../web/kinds.js");
globalThis.padKinds = kinds;
globalThis.padBookState = require("../web/books/state.js");
const cite = require("../web/regions/cite.js");
const D = require("../web/books/cite_dialog.js");
const S = globalThis.padBookState;

const document = { createElement(tag) { return new Element(tag, this); } };
const flat = (n) => (n.textContent || "") + (n.children || []).map(flat).join(" ");
const count = (hay, needle) => hay.split(needle).length - 1;

// 실제 교재 cite.json 모양: 식·그림 앵커의 text 는 title 과 같고, 그림 앵커에는 refs 가 없다(step 이 가진다).
const CJ = {
  v: 1, book: "physbook", chapter: "hertz", title: "① 헤르츠 접촉",
  anchors: [
    { id: "step2", kind: "step", title: "② 딱딱함", text: "글", eqs: [{ id: "eq-hooke", text: "σ = E ε", note: "n" }], figs: ["fig-strain"], values: [], refs: ["j", "k"] },
    { id: "fig-strain", kind: "fig", title: "그림 strain", text: "그림 strain", step: "step2" },
    { id: "eq-hooke", kind: "eq", title: "σ = E ε", text: "σ = E ε", step: "step2", note: "식 4.1", refs: ["k"] },
  ],
  refs: { j: { book: "문헌 J", where: "", url: "", checked: false, note: "" }, k: { book: "문헌 K", where: "", url: "", checked: true, note: "" } },
};
const CH = { pack: "BOOK", pack_version: "v1", book: "physbook", bookTitle: "물리역학", id: "hertz", title: "① 헤르츠 접촉", sha256: "b".repeat(64) };

test("F4 식만 고른 항목은 같은 식이 한 번만 보인다(제목·글·식 세 번 아님)", () => {
  const { spec } = D.buildSpec({ cite: CJ, selected: ["eq-hooke"], chapter: CH });
  assert.equal(spec.items[0].text, "", "text 가 title 과 같으면 비운다");
  const row = { view: { id: "c1", kind: "cite", spec }, out: new Element("output", document), body: document.createElement("div"), edit: async () => true };
  cite.def.draw(row);
  const det = row.body.children[0].children[1].children.find((c) => c.tagName === "details");
  det.open = true; det.fire("toggle");
  assert.equal(count(flat(det), "σ = E ε"), 1, "화면 접힘 안");
  assert.equal(count(flat(cite.print(document, spec ? { spec } : {}, {})), "σ = E ε"), 1, "인쇄");
});

test("F3 그림만 고르면 그 그림이 속한 단계의 출처를 물려받는다", () => {
  const { spec } = D.buildSpec({ cite: CJ, selected: ["fig-strain"], chapter: CH });
  assert.deepEqual(spec.refs.map((r) => r.book), ["문헌 J", "문헌 K"]);
  const eqOnly = D.buildSpec({ cite: CJ, selected: ["eq-hooke"], chapter: CH }).spec;
  assert.deepEqual(eqOnly.refs.map((r) => r.book), ["문헌 K"], "식은 자기 출처");
});

const findAll = (n, pred, out = []) => { if (pred(n)) out.push(n); for (const c of n.children || []) findAll(c, pred, out); return out; };
const SPEC = { v: 1, use: "처음", book: { pack: "BOOK", book: "physbook", chapter: "hertz" }, items: [{ anchor: "step2", kind: "step", title: "t", text: "", eqs: [] }], values: [], refs: [], cited_at: "2026-12-08 00:00" };

test("F2 활용 줄 Enter 한 번이면 op 한 개 — 다시 그릴 때 blur 가 commit 을 또 부르지 않는다", async () => {
  const ops = [];
  const row = { view: { id: "c1", kind: "cite", spec: SPEC }, out: new Element("output", document), body: document.createElement("div") };
  let input;
  row.edit = async (op) => {
    ops.push(op);
    input.fire("blur"); // 응답으로 다시 그리면 떼어지는 입력 칸이 blur 를 낸다
    await new Promise((r) => setTimeout(r, 0));
    return true;
  };
  cite.def.draw(row);
  input = findAll(row.body, (n) => n.tagName === "input")[0];
  input.value = "새 활용";
  input.fire("keydown", { key: "Enter", preventDefault() {} });
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(ops.length, 1);
});

const FRAME = {};
const ev = (m) => ({ source: FRAME, origin: "null", data: typeof m === "string" ? m : JSON.stringify({ ns: S.NS, ...m }) });

test("F7 장 값이 64개를 넘어도 고른 앵커의 값은 받는다(요청한 id 만 센다)", () => {
  const ids = ["a", "b", "c"];
  const values = Object.fromEntries(Array.from({ length: 100 }, (_, i) => [`k${i}`, { v: i, s: `${i} N` }]));
  for (const id of ids) values[id] = { v: 1, s: "1 N" };
  const got = S.accept(ev({ t: "cite", nonce: "n", values }), FRAME, null, 1500, S.citeRequest("n", ids, [], 1000));
  assert.deepEqual(got.values.map((v) => v.id), ids);
});

test("F7 고른 값이 64개를 넘으면 앞 64개만 넣고 몇 개 뺐는지 알린다", () => {
  const vals = Array.from({ length: 70 }, (_, i) => ({ id: `v${i}`, label: `값${i}`, unit: "", role: "out" }));
  const cj = { anchors: [{ id: "step1", kind: "step", title: "t", text: "x", eqs: [], figs: [], values: vals, refs: [] }], refs: {} };
  assert.equal(D.valueDefs(cj, ["step1"]).length, 70);
  assert.equal(D.limitedDefs(cj, ["step1"]).defs.length, 64);
  const answer = { values: vals.slice(0, 64).map((v) => ({ id: v.id, v: 1, s: "1" })), fig: null };
  const made = D.buildSpec({ cite: cj, selected: ["step1"], chapter: CH, answer });
  assert.equal(made.spec.values.length, 64);
  assert.equal(made.cut, 6);
  assert.match(D.skipNote(made), /값 6개는 64개를 넘어 뺐어요/);
});

test("F5 숫자가 아니라 뺀 값 개수를 한 줄로 알린다(설계 4-4a 7항)", () => {
  assert.equal(D.skipNote({ skipped: 2, cut: 0 }), "값 2개는 숫자가 아니라 뺐어요.");
  assert.equal(D.skipNote({ skipped: 0, cut: 0 }), "");
});

test("F6 값을 못 받는 까닭에 맞는 문구 — 스크립트 꺼짐·아직 여는 중·2초 초과", () => {
  assert.match(D.unavailableNote("scripts-off"), /스크립트가 꺼져/);
  assert.match(D.unavailableNote("not-ready"), /아직 열리는 중/);
  assert.match(D.unavailableNote(null), /2초 안에/);
  for (const w of ["scripts-off", "not-ready"]) assert.doesNotMatch(D.unavailableNote(w), /2초/);
});

test("보안3 접혀 있는 동안은 수식도 그림도 안 그린다(펼칠 때만) — 식이 많은 인용을 열어도 문서가 멈추지 않는다", () => {
  const svg = '<svg xmlns="http://www.w3.org/2000/svg"><rect width="1" height="1"/></svg>';
  const eqs = Array.from({ length: 40 }, (_, i) => ({ id: `eq-${i}`, text: `e${i}`, tex: `x_{${i}}`, note: "" }));
  const spec = { ...SPEC, items: [{ anchor: "step2", kind: "step", title: "t", text: "글", eqs, figure_svg: svg }] };
  let calls = 0;
  globalThis.padMath = { markup: (tex) => { calls += 1; return `<b>${tex}</b>`; } };
  try {
    const row = { view: { id: "c1", kind: "cite", spec }, out: new Element("output", document), body: document.createElement("div"), edit: async () => true };
    cite.def.draw(row);
    assert.equal(calls, 0, "접힘: 수식 그리기 0번");
    const figs = () => findAll(row.body, (n) => n.className === "cite-fig" || n.className === "cite-nofig").length; // node 엔 DOMParser 가 없어 그림 자리 글(cite-nofig)로 나온다 — 그림을 그리려 한 흔적
    assert.equal(figs(), 0, "접힘: 그림 0개");
    assert.equal(findAll(row.body, (n) => n.className === "cite-eq").length, 0, "접힘: 식 칸 0개");
    const det = findAll(row.body, (n) => n.tagName === "details")[0];
    det.open = true; det.fire("toggle");
    assert.equal(calls, 40, "펼침: 식마다 한 번");
    assert.equal(figs(), 1, "펼침: 그림 한 개");
    det.fire("toggle");
    assert.equal(calls, 40, "다시 토글해도 다시 안 그린다");
  } finally { delete globalThis.padMath; }
});

test("보안4 손으로 고친 파일: null·비객체 항목은 건너뛰고 나머지는 그린다(화면·펼침·인쇄 모두 던지지 않는다)", () => {
  const weird = {
    v: 1, use: "u", book: { pack: "BOOK", book: "physbook", chapter: "hertz", book_title: "책", chapter_title: "장" },
    items: [null, 7, "x", [], { anchor: "step2", kind: "step", title: "정상 단계", text: "본문", eqs: [null, 3, { id: "eq-a", text: "식 A", tex: "", note: "" }], figure_svg: 5 }, { anchor: "step3", kind: "step", title: "eqs 없음", text: null, eqs: null }],
    values: [null, "v", { id: "F", label: "하중 F", shown: "100 N", role: "in" }],
    refs: [null, false, { book: "문헌 J", checked: "yes" }],
    cited_at: 12,
  };
  const row = { view: { id: "c1", kind: "cite", spec: weird }, out: new Element("output", document), body: document.createElement("div"), edit: async () => true };
  assert.doesNotThrow(() => cite.def.draw(row));
  const det = findAll(row.body, (n) => n.tagName === "details")[0];
  assert.doesNotThrow(() => { det.open = true; det.fire("toggle"); });
  const shown = flat(row.body);
  for (const t of ["정상 단계", "식 A", "eqs 없음", "하중 F 100 N", "문헌 J"]) assert.ok(shown.includes(t), `${t} 가 보인다`);
  assert.doesNotThrow(() => cite.print(document, { id: "c1", spec: weird }, {}));
  assert.doesNotThrow(() => cite.judge(weird, { state: "same", anchors: { missing: [null, 3] } }));
  for (const bad of [null, 5, "글", [], { items: "x", values: 1, refs: {}, book: [] }]) {
    const r = { view: { id: "c2", kind: "cite", spec: bad }, out: new Element("output", document), body: document.createElement("div"), edit: async () => true };
    assert.doesNotThrow(() => { cite.def.draw(r); cite.print(document, { id: "c2", spec: bad }, {}); }, JSON.stringify(bad));
  }
});

test("보안4 상태 확인이 거부·빈 답이면 '확인 못 함' 칩이 보인다(조용히 칩 없음이 아니다) — 호스트가 없을 때만 칩 없음", async () => {
  const chipOf = (row) => findAll(row.body, (n) => typeof n.className === "string" && n.className.includes("cite-state")).map((n) => n.textContent);
  const mk = () => ({ view: { id: "c1", kind: "cite", spec: SPEC }, out: new Element("output", document), body: document.createElement("div"), edit: async () => true });
  const tick = () => new Promise((r) => setTimeout(r, 5));
  try {
    cite.connect({ status: () => Promise.reject(new Error("book_status 거부")), open() {} });
    const a = mk(); cite.def.draw(a); await tick();
    assert.deepEqual(chipOf(a), ["상태를 확인하지 못했어요"], "거부");
    const btn = findAll(a.body, (n) => n.className === "cite-open")[0];
    assert.equal(btn.disabled, true, "열기는 꺼짐");
    cite.connect({ status: async () => null, open() {} });
    const b = mk(); cite.def.draw(b); await tick();
    assert.deepEqual(chipOf(b), ["상태를 확인하지 못했어요"], "빈 답");
    cite.connect({ status: async () => ({ state: "same", anchors: { missing: [], alias: {} } }), open() {} });
    const c = mk(); cite.def.draw(c); await tick();
    assert.deepEqual(chipOf(c), [], "정상이면 칩 없음");
    cite.connect(null);
    const d = mk(); cite.def.draw(d); await tick();
    assert.deepEqual(chipOf(d), [], "호스트 없음(문서만 읽는 환경)은 칩 없음");
  } finally { cite.connect(null); }
});

test("F9 인용 영역 50개를 한꺼번에 그려도 상태 요청은 장마다 한 번 — 영역마다 부르지 않는다", async () => {
  const calls = [];
  const SHA = "a".repeat(64);
  const host = {
    status: async (args) => { calls.push(args); return { state: args.sha256 && args.sha256 !== SHA ? "changed" : "same", sha256: SHA, version: "v1", anchors: { present: args.anchors, missing: [], alias: {} } }; },
    open() {},
  };
  const chipOf = (row) => findAll(row.body, (n) => typeof n.className === "string" && n.className.includes("cite-state")).map((n) => n.textContent);
  const mk = (i, chapter, sha) => ({ view: { id: `c${i}`, kind: "cite", spec: { ...SPEC, book: { pack: "BOOK", book: "physbook", chapter, chapter_sha256: sha }, items: [{ anchor: `step${i % 7}`, kind: "step", title: "t", text: "", eqs: [] }] } }, out: new Element("output", document), body: document.createElement("div"), edit: async () => true });
  try {
    cite.connect(host);
    const rows = Array.from({ length: 50 }, (_, i) => mk(i, i < 40 ? "hertz" : "screw", i % 10 === 0 ? "b".repeat(64) : SHA));
    for (const r of rows) cite.def.draw(r);
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(calls.length, 2, `호출 ${calls.length}번(장 둘 → 둘)`);
    assert.deepEqual(calls.map((c) => c.chapter).sort(), ["hertz", "screw"]);
    assert.ok(calls.every((c) => c.sha256 === null && c.anchors.length <= 7), "묶음 요청은 sha 를 안 보내고 앵커는 합집합");
    // 영역마다 자기 sha 로 같음/바뀜을 가른다
    assert.deepEqual(chipOf(rows[0]), ["교재가 바뀌었어요 — 인용 당시 글"]);
    assert.deepEqual(chipOf(rows[1]), []);
    assert.deepEqual(chipOf(rows[40]), ["교재가 바뀌었어요 — 인용 당시 글"]);
    // 한 영역을 따로 나중에 그리면(스크롤) 새로 묻는다 — 낡은 답을 재활용하지 않는다(팩을 넣거나 뺀 직후의 '같음' 방지)
    cite.def.draw(mk(60, "hertz", SHA));
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(calls.length, 3);
  } finally { cite.connect(null); }
});

test("F9 앵커 합집합이 64개를 넘으면 묶지 않고 영역마다 묻는다(Rust 가 앞 64개만 보므로)", async () => {
  const calls = [];
  cite.connect({ status: async (a) => { calls.push(a); return { state: "same", sha256: "c".repeat(64), anchors: { present: a.anchors, missing: [], alias: {} } }; }, open() {} });
  try {
    const mk = (i) => ({ view: { id: `c${i}`, kind: "cite", spec: { ...SPEC, items: Array.from({ length: 40 }, (_, k) => ({ anchor: `a${i}-${k}`, kind: "step", title: "t", text: "", eqs: [] })) } }, out: new Element("output", document), body: document.createElement("div"), edit: async () => true });
    for (let i = 0; i < 3; i++) cite.def.draw(mk(i));
    await new Promise((r) => setTimeout(r, 10));
    assert.equal(calls.length, 3);
    assert.ok(calls.every((c) => c.anchors.length === 40));
  } finally { cite.connect(null); }
});

// ── 2회차 7번: refs 가 배열이 아니면 빈 목록(던지지 않음) ──
test("refList: 앵커·단계의 refs 가 배열이 아니어도(글·객체·숫자·null) 던지지 않고 빈 출처", () => {
  for (const bad of ["abc", { 0: "j" }, 7, null, true]) {
    const c = { anchors: [{ id: "s1", kind: "step", title: "t", text: "x", refs: bad }, { id: "f1", kind: "fig", step: "s1", title: "g", text: "" }], refs: { j: { book: "B", where: "", url: "", checked: true, note: "" } } };
    assert.deepEqual(D.refList(c, ["s1"]), [], `단계 refs=${JSON.stringify(bad)}`);
    assert.deepEqual(D.refList(c, ["f1"]), [], `그림이 단계 refs=${JSON.stringify(bad)} 를 물려받음`);
  }
});

// ── 2회차 2번: 식 총량 상한을 그릴 때도(파일 열기·인쇄 — 모양 검사를 안 거치는 길) ──
test("식 글 합이 64 KiB 를 넘는 인용은 식을 그리지 않고 자리 글(글·그림·출처는 그대로) — 수식 그리기를 부르지 않는다", () => {
  const eq = (i) => ({ id: `eq-${i}`, text: "x".repeat(3000), tex: "y".repeat(100), note: "" });
  const mk = (n) => ({ ...SPEC, items: [{ anchor: "step1", kind: "step", title: "단계", text: "본문", eqs: Array.from({ length: n }, (_, i) => eq(i)), figure_svg: "" }] });
  let calls = 0;
  const markup = (t) => { calls += 1; return `<b>${t.length}</b>`; };
  const doc = document;
  const okSpec = mk(10); // 10 × 3100 = 31 KB
  const big = mk(25);    // 25 × 3100 = 77.5 KB > 64 KiB
  assert.equal(cite.tooManyEqs(okSpec), false);
  assert.equal(cite.tooManyEqs(big), true);
  const a = cite.bodyParts(doc, okSpec, markup);
  assert.equal(calls, 10, "한도 안: 식마다 그린다");
  assert.doesNotMatch(a.map(flat).join(""), /너무 많아/);
  calls = 0;
  const b = cite.bodyParts(doc, big, markup);
  assert.equal(calls, 0, "한도 밖: 수식 그리기를 부르지 않는다");
  const text = b.map(flat).join("");
  assert.match(text, /식이 너무 많아 그리지 않았어요/);
  assert.match(text, /본문/, "글은 그대로");
  assert.match(text, /출처/, "출처 줄은 늘 나간다");
  // 인쇄도 같은 길
  calls = 0;
  cite.print(doc, { spec: big }, { markup });
  assert.equal(calls, 0);
  assert.equal(cite.MAX_EQ_TOTAL, 65536);
});

// ── 2회차 6번: Rust 가 받지만 그릴 때 웹이 null 로 만드는 손으로 고친 파일의 그림은 자리 글로 끝난다(던지지 않음) ──
// 보안 세션 보고 6항(Rust 만 더 느슨한 쪽): xmlns 없음·뿌리 앞 NBSP·&#1;·&#xFFFE;·`<rect/ >`·접두어 중복·공백 없는 속성·깊이 65·접두어 요소·XML 선언·DOCTYPE·0 많은 글자 참조.
test("Rust 만 받는 모양의 그림은 그릴 때 던지지 않고 그림 또는 '(그림을 그릴 수 없어요)' 자리 글", () => {
  const NS = 'xmlns="http://www.w3.org/2000/svg"';
  const looser = {
    "xmlns 없음": "<svg><rect/></svg>",
    "뿌리 앞 NBSP": ` <svg ${NS}/>`,
    "&#1;": `<svg ${NS}><text>&#1;</text></svg>`,
    "&#xFFFE;": `<svg ${NS}><text>&#xFFFE;</text></svg>`,
    "<rect/ >": `<svg ${NS}><rect/ ></svg>`,
    "접두어 속성 중복": `<svg ${NS} xmlns:a="u" xmlns:b="u"><rect a:x="1" b:x="2"/></svg>`,
    "공백 없는 속성": `<svg ${NS}><rect x="1"y="2"/></svg>`,
    "깊이 65": `<svg ${NS}>${"<g>".repeat(64)}${"</g>".repeat(64)}</svg>`,
    "접두어 요소": `<svg ${NS} xmlns:s="http://www.w3.org/2000/svg"><s:rect/></svg>`,
    "XML 선언": `<?xml version="1.0"?><svg ${NS}/>`,
    "DOCTYPE": `<!DOCTYPE svg><svg ${NS}/>`,
    "0 많은 글자 참조": `<svg ${NS}><text>&#00000000000065;</text></svg>`,
  };
  const { MiniDOMParser } = require("./common/mini_xml.cjs");
  class Throwing { parseFromString() { throw new Error("읽기 실패"); } }
  const saved = globalThis.DOMParser;
  try {
    for (const P of [MiniDOMParser, Throwing, undefined]) {
      globalThis.DOMParser = P;
      for (const [name, svg] of Object.entries(looser)) {
        const spec = { ...SPEC, items: [{ anchor: "step2", kind: "step", title: "t", text: "", eqs: [], figure_svg: svg }] };
        let parts;
        assert.doesNotThrow(() => { parts = cite.bodyParts(document, spec, null); }, `${name}: 던지지 않는다`);
        const all = parts.map(flat).join(" ");
        const hasImg = JSON.stringify(parts).includes('"cite-fig"');
        assert.ok(hasImg || all.includes("(그림을 그릴 수 없어요)"), `${name}: 그림이거나 자리 글(${P ? P.name : "DOMParser 없음"})`);
      }
    }
  } finally { globalThis.DOMParser = saved; }
});
