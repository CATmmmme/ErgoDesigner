// DOM 없는 찾기·바꾸기·탐색 모델 계약. 실제 IPC 연결과 키 이동은 browser_smoke.mjs 23에서 확인한다.
const test = require("node:test");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const assert = require("node:assert/strict");
const { spans, find, senseUnits, replaceOps, replacementPlan, nextIndex } = require("../web/find.js");
const math = (id, source, extra = {}) => ({ id, kind: "math", source, ...extra });
const text = (id, content) => ({ id, kind: "text", body: { type: "doc", content } });
const node = (value, marks) => ({ type: "text", text: value, ...(marks ? { marks } : {}) });
const para = (...content) => ({ type: "paragraph", content });
const heading = (level, value) => ({ type: "heading", attrs: { level }, content: [node(value)] });

test("A LaTeX 명령과 함수 이름 속 글은 찾되 바꾸지 않는다 (R1·R2)", () => {
  const doc = [text("t", [para(node("a = "), { type: "math_inline", attrs: { latex: "\\frac{a}{b}" } })])];
  const hits = find(doc, "a");
  assert.equal(hits.filter(h => !h.writable).length, 1);
  assert.equal(JSON.parse(replaceOps(doc, hits, "c")[0].body).content[0].content[1].attrs.latex, "\\frac{c}{b}");
  const formula = [math("m", "sqrt(r) + radius")];
  assert.equal(replaceOps(formula, find(formula, "r"), "y")[0].source, "sqrt(y) + radius");
  assert.equal(find(formula, "r").filter(h => !h.writable).length, 2);
  assert.deepEqual(replaceOps(formula, find(formula, "sqrt"), "sin"), []);
});

test("B 서식 삭제 뒤 같은 표지의 이웃 글을 합치고 canon으로 읽는다 (R3)", async () => {
  const { canon } = await import("../web/textmodel.js");
  for (const [content, query, replacement, expected] of [
    [[node("a"), node("b", [{ type: "strong" }]), node("c")], "b", "", "ac"],
    [[node("ab"), node("cd", [{ type: "em" }]), node("ef")], "bcde", "X", "aXf"],
  ]) {
    const doc = [text("t", [para(...content)])];
    const body = JSON.parse(replaceOps(doc, find(doc, query), replacement)[0].body);
    assert.deepEqual(body.content[0].content, [node(expected)]);
    assert.notEqual(canon(body), null);
  }
});

// 실제 찾기 띠의 이벤트 처리기를 작은 DOM 대역으로 호출한다.
function findUI(regions = [text("t", [para(node("a a"))])], extra = {}) {
  const elements = new Map();
  const document = { activeElement: null, getElementById: id => elements.get(id) };
  for (const id of ["find-bar", "find-query", "find-replacement", "find-case", "find-word", "find-sub", "find-count", "find-preview", "find-one", "find-all", "find-next", "find-prev", "find-close", "find-kind", "find-sense", "find-sense-count", "find-sense-snip", "find-sense-prev", "find-sense-next", "regions"]) {
    elements.set(id, { id, value: "", checked: false, hidden: id === "find-bar", isConnected: true,
      listeners: {}, focus() { document.activeElement = this; }, select() {}, blur() {},
      addEventListener(k, fn) { this.listeners[k] = fn; }, click() { return this.onclick?.(); },
      closest(selector) { return selector === "#find-bar" && id.startsWith("find-") ? elements.get("find-bar") : null; },
    });
  }
  const get = id => elements.get(id);
  const { create } = require("../web/find.js");
  const ui = create({ document, getRegions: () => regions, flush: async () => true,
    apply: async op => { const r = regions.find(r => r.id === op.region); if (op.body) r.body = JSON.parse(op.body); else r.source = op.source; ui.refresh(); return true; },
    reveal: () => null, focusRegion() {}, say() {}, ...extra });
  const key = (target, key, extra = {}) => {
    const e = { target, key, prevented: false, preventDefault() { this.prevented = true; }, stopPropagation() {}, ...extra };
    get("find-bar").listeners.keydown(e); return e;
  };
  return { ui, get, document, key, regions };
}

test("C 하나 바꾸기는 삽입 끝 뒤 일치로 이동한다", async () => {
  const { ui, get } = findUI();
  await ui.open(); get("find-query").value = "a"; get("find-replacement").value = "ab"; ui.refresh();
  await get("find-one").click();
  assert.equal(get("find-count").textContent, "2 / 2개 일치");
  await get("find-one").click();
  assert.equal(get("find-count").textContent, "1 / 2개 일치");
});

// ---- 뜻 찾기(R0747) ----
const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const els = () => { const m = new Map(); const reveal = (id) => { if (!m.has(id)) { const cls = new Set(); m.set(id, { el: { cls, scrolled: 0, classList: { add: (c) => cls.add(c), remove: (c) => cls.delete(c) }, scrollIntoView() { this.scrolled++; } } }); } return m.get(id); }; return { m, reveal }; };
const three = () => [text("r1", [para(node("a b"))]), text("r2", [para(node("뜻만 맞는 영역"))]), text("r3", [para(node("a c"))])];

test("S1 senseUnits: 영역 하나가 한 토막(자리=영역 id), 글이 없는 영역은 뺀다", () => {
  const units = senseUnits([math("m", "d = 42 mm"), text("t", [para(node("첫 문단")), para(node("둘째"))]), text("e", [para(node(" "))]), { id: "s", kind: "selector", tool_title: "축 선정", selector: { selection: { model: "A-1" }, reason: "토크 여유" } }, { id: "x", kind: "plot" }]);
  assert.deepEqual(units, [{ anchor: "m", text: "d = 42 mm" }, { anchor: "t", text: "첫 문단\n둘째" }, { anchor: "s", text: "축 선정\nA-1\n토크 여유" }]);
});

test("S2 글자 일치를 다 돈 뒤 다음이 뜻 영역으로 이어지고, 뜻 끝에서 글자 일치로 돌아온다", async () => {
  const E = els(); const calls = [];
  const { ui, get } = findUI(three(), { reveal: E.reveal, sense: async (q, units) => { calls.push([q, units.map((u) => u.anchor)]); return [{ anchor: "r2", snippet: "뜻만 맞는 영역" }]; } });
  await ui.open(); get("find-query").value = "a"; get("find-query").oninput();
  await wait(380);
  assert.deepEqual(calls, [["a", ["r1", "r2", "r3"]]]);
  assert.equal(get("find-sense").hidden, false);
  assert.equal(get("find-sense-count").textContent, "1곳");
  assert.equal(get("find-count").textContent, "1 / 2개 일치");
  get("find-next").click(); // 글자 일치 2
  assert.equal(get("find-count").textContent, "2 / 2개 일치");
  assert.ok(![...E.m.values()].some((v) => v.el.cls.has("find-sense-current")), "글자 일치를 도는 동안은 뜻 칠 없음");
  get("find-next").click(); // 글자 끝 → 뜻
  assert.ok(E.m.get("r2").el.cls.has("find-sense-current") && E.m.get("r2").el.scrolled >= 1);
  assert.ok(!E.m.get("r3").el.cls.has("find-current"), "글자 일치 칠은 거둠");
  assert.equal(get("find-sense-count").textContent, "1 / 1곳");
  get("find-next").click(); // 뜻 끝 → 글자 처음
  assert.ok(!E.m.get("r2").el.cls.has("find-sense-current"));
  assert.equal(get("find-count").textContent, "1 / 2개 일치");
  get("find-prev").click(); // 글자 처음에서 이전 → 뜻 끝
  assert.ok(E.m.get("r2").el.cls.has("find-sense-current"));
  ui.close();
  assert.ok(!E.m.get("r2").el.cls.has("find-sense-current"), "닫으면 칠을 거둔다");
  assert.equal(get("find-sense").hidden, true);
});

test("S3 뜻 찾기를 못 쓰면(sense 없음·null·던짐) 뜻 줄이 없고 글자 찾기는 그대로", async () => {
  for (const sense of [undefined, async () => null, async () => { throw new Error("껍데기 오류"); }]) {
    const { ui, get } = findUI(three(), { sense });
    await ui.open(); get("find-query").value = "a"; get("find-query").oninput();
    await wait(380);
    assert.equal(get("find-sense").hidden, true);
    get("find-next").click(); get("find-next").click();
    assert.equal(get("find-count").textContent, "1 / 2개 일치", "글자 둘을 돌고 처음으로");
  }
});

test("S4 한글 조합 중에는 묻지 않고 조합이 끝나면 한 번 묻는다 · 빈 질문·오래된 답은 버린다", async () => {
  let n = 0; const answers = [];
  const { ui, get } = findUI(three(), { sense: (q) => new Promise((r) => { n++; answers.push([q, r]); }) });
  await ui.open();
  const q = get("find-query");
  q.listeners.compositionstart();
  q.value = "ㅇ"; q.oninput(); await wait(380);
  assert.equal(n, 0, "조합 중엔 안 묻는다");
  q.value = "아"; q.listeners.compositionend(); await wait(380);
  assert.equal(n, 1);
  q.value = "아이"; q.oninput(); await wait(380);
  assert.equal(n, 2);
  answers[0][1]([{ anchor: "r2", snippet: "옛 답" }]); // 오래된 답
  await wait(20);
  assert.equal(get("find-sense").hidden, true, "오래된 답은 버린다");
  answers[1][1]([{ anchor: "r2", snippet: "새 답" }]); await wait(20);
  assert.equal(get("find-sense").hidden, false);
  q.value = ""; q.oninput(); await wait(380);
  assert.equal(get("find-sense").hidden, true, "빈 질문은 줄을 거둔다");
});

test("S5 글자·뜻이 둘 다 맞은 영역은 한 번만 들르고 '글자·뜻', 뜻 영역을 보는 동안은 바꾸기가 꺼진다", async () => {
  const E = els();
  const { ui, get } = findUI(three(), { reveal: E.reveal, sense: async () => [{ anchor: "r1", snippet: "a b" }, { anchor: "r2", snippet: "뜻만 맞는 영역" }] });
  await ui.open(); get("find-query").value = "a"; get("find-query").oninput();
  await wait(380);
  assert.equal(get("find-sense-count").textContent, "1곳", "글자 일치가 있는 r1 은 뜻 순회에서 빠진다");
  assert.equal(get("find-kind").textContent, "글자·뜻", "r1 의 글자 일치는 뜻으로도 맞음");
  get("find-next").click(); // r3
  assert.equal(get("find-kind").textContent, "글자");
  get("find-next").click(); // 뜻 r2
  assert.equal(get("find-kind").textContent, "뜻");
  assert.equal(get("find-one").disabled, true, "뜻 영역을 보는 중엔 바꾸기 꺼짐");
  get("find-replacement").value = "Z"; await get("find-one").click();
  assert.deepEqual([...E.m.keys()].length >= 1, true);
  get("find-next").click(); // 처음(r1)
  assert.equal(get("find-count").textContent, "1 / 2개 일치");
  assert.equal(get("find-one").disabled, false, "글자 일치로 돌아오면 바꾸기 켜짐");
  // 뜻 찾기를 못 쓰면 표시 없음
  const off = findUI(three(), { reveal: E.reveal, sense: async () => null });
  await off.ui.open(); off.get("find-query").value = "a"; off.get("find-query").oninput(); await wait(380);
  assert.equal(off.get("find-kind").hidden, true);
});

test("E 열린 띠 밖에서 다시 열면 돌아갈 초점을 갱신한다", async () => {
  const { ui, document } = findUI();
  const first = { isConnected: true, focus() { document.activeElement = this; } };
  const second = { ...first };
  first.focus(); await ui.open(); second.focus(); await ui.open(); ui.close();
  assert.equal(document.activeElement, second);
});

test("F 비모달 띠의 Tab은 브라우저 기본 이동을 허용한다", async () => {
  const { ui, get, key } = findUI(); await ui.open();
  assert.equal(key(get("find-sub"), "Tab").prevented, false);
});

test("I 조합 Enter는 isComposing과 keyCode 229 모두 무시한다", async () => {
  const { ui, get, key } = findUI(); await ui.open(); get("find-query").value = "a"; ui.refresh();
  for (const extra of [{ isComposing: true }, { keyCode: 229 }]) {
    assert.equal(key(get("find-query"), "Enter", extra).prevented, true);
    assert.equal(get("find-count").textContent, "1 / 2개 일치");
    assert.equal(key(get("find-one"), "Enter", extra).prevented, true);
  }
});

test("A 바꿀 수 없는 일치 수를 띠에 알린다", async () => {
  const { ui, get } = findUI([math("m", "sqrt(r)")]);
  await ui.open(); get("find-query").value = "r"; ui.refresh();
  assert.match(get("find-count").textContent, /1곳은 바꿀 수 없음/);
  assert.equal(get("find-one").disabled, true);
  assert.equal(get("find-all").disabled, false);
});

test("H 중첩 첨자도 이름 하나이고 숫자·문자열 원문은 검색 전용이다", () => {
  const doc = [math("m", 'x_{a_{1}} + x + 1e3 + 0xFF + "a"')];
  assert.equal(replaceOps(doc, find(doc, "x"), "y")[0].source, 'x_{a_{1}} + y + 1e3 + 0xFF + "a"');
  assert.equal(replaceOps(doc, find(doc, "x", { subscripts:true }), "y")[0].source, 'y_{a_{1}} + y + 1e3 + 0xFF + "a"');
  for (const query of ["e3", "xFF", "a"]) assert.deepEqual(replaceOps(doc, find(doc, query), "z"), []);
});

test("R1 식 안 찾기는 모든 부분 일치를 보이고 바꾸기만 이름 전체로 제한한다", () => {
  const count = (source, query, options) => { const h = find([math("m", source)], query, options); return [h.length, h.filter(x => x.writable).length]; };
  assert.deepEqual(count("radius", "rad"), [1, 0]);
  assert.deepEqual(count("a + b", "+"), [1, 0]);
  assert.deepEqual(count("x1 + x", "x"), [2, 1]);
  assert.deepEqual(count("\\mathrm{kg}", "k"), [1, 0]);
  assert.deepEqual(count("\\text{안녕하세요}", "안녕"), [1, 0]);
  assert.deepEqual(count("x_{max}", "max", { subscripts: true }), [1, 0]);
  assert.deepEqual(count("x_{max}", "max"), [0, 0]);
  const inline = [text("t", [para({ type: "math_inline", attrs: { latex: "radius + r" } })])];
  assert.deepEqual([find(inline, "r").length, find(inline, "r").filter(h => h.writable).length], [2, 1]);
  assert.deepEqual(count("ab abc", "ab", { wholeWord: true }), [1, 1]); // 단어 단위는 a035f8c 와 같은 뜻
});

test("R2 개수 안내는 원문 일치 수와 바꿀 수 없는 수가 맞는다", async () => {
  const { ui, get } = findUI([math("m", "sqrt(r) + radius")]);
  await ui.open(); get("find-query").value = "r"; ui.refresh();
  assert.equal(get("find-count").textContent, "1 / 3개 일치 · 2곳은 바꿀 수 없음");
});

test("R3 내장 함수 이름은 잠그고 문서가 정의한 함수 이름은 바꾼다", () => {
  const doc = [math("d", "f(x) := x^2"), math("c", "f(2) + sin(1)")];
  assert.equal(find(doc, "f").filter(h => h.writable).length, 2);
  assert.equal(find(doc, "sin").filter(h => h.writable).length, 0);
  const op = replaceOps(doc, find(doc, "f"), "g");
  assert.deepEqual(op.map(o => o.source), ["g(x) := x^2", "g(2) + sin(1)"]);
});

test("R4 바꾸기 단추에 초점이 있으면 단추가 꺼지기 전에 찾기 칸으로 옮긴다", async () => {
  const { ui, get, document } = findUI([math("m", "a+a")]);
  await ui.open(); get("find-query").value = "a"; get("find-replacement").value = "b"; ui.refresh();
  get("find-all").focus();
  await get("find-all").click();
  assert.equal(document.activeElement, get("find-query"));
});

test("R4 초점이 body 일 때 다시 열어도 돌아갈 곳을 덮지 않는다", async () => {
  const { ui, document } = findUI();
  const body = { isConnected: true, focus() { document.activeElement = this; } };
  document.body = body;
  const origin = { isConnected: true, focus() { document.activeElement = this; } };
  origin.focus(); await ui.open(); body.focus(); await ui.open(); ui.close();
  assert.equal(document.activeElement, origin);
});

test("대소문자 기본 무시, 선택하면 구분하며 정규식 문자는 문자 그대로", () => {
  assert.equal(spans("Ab aB ab", "ab").length, 3);
  assert.equal(spans("Ab aB ab", "ab", { caseSensitive: true }).length, 1);
  assert.deepEqual(spans("[a]+ [b]", "[a]+"), [{ start: 0, end: 4 }]);
  assert.deepEqual(spans("abc", ""), []);
});
test("단어 경계는 한글·그리스 문자·조합 문자·숫자를 포함한다", () => {
  assert.equal(spans("값 값들 값2 값", "값", { wholeWord: true }).length, 2);
  assert.equal(spans("α αβ á a", "α", { wholeWord: true }).length, 1);
  assert.equal(spans("á a", "a", { wholeWord: true }).length, 1);
});
test("H 아래첨자 끔은 x만, 켬은 x_1의 밑 이름도 찾는다", () => {
  const regions = [math("m", "x_1 + x_2 + x + xy")];
  assert.equal(find(regions, "x", { wholeWord: true }).length, 3); // 찾기는 a035f8c 와 같다(아래첨자 끔이면 x_1 의 밑 x 도 보임)
  assert.equal(find(regions, "x", { wholeWord: true }).filter(h => h.writable).length, 1); // 바꾸기는 이름 하나뿐
  assert.equal(find(regions, "x_1").length, 0);
  assert.equal(find(regions, "x_1", { subscripts: true, wholeWord: true }).length, 1);
  assert.equal(find(regions, "x", { subscripts: true, wholeWord: true }).length, 1); // '_' 는 단어 글자(a035f8c)
  const hits = find(regions, "x", { wholeWord: true });
  assert.equal(replaceOps(regions, hits, "y")[0].source, "x_1 + x_2 + y + xy");
  assert.equal(replaceOps(regions, find(regions, "x", { subscripts: true }), "y")[0].source, "y_1 + y_2 + y + xy");
  assert.deepEqual(spans("x_1+y", "x+y", {}, true), []);
});
test("글·제목·인라인 수식만 찾고 결과·다른 종류는 제외한다", () => {
  const doc = [text("t", [heading(1, "검사"), para(node("검사"), { type: "math_inline", attrs: { latex: "x_1" } })]), math("m", "z", { result: "검사" }), { id: "s", kind: "selector", source: "검사" }];
  assert.equal(find(doc, "검사").length, 2);
  assert.equal(find(doc, "x_1", { subscripts: true }).length, 1);
});
test("서식 경계를 이어 찾고 바꿀 때 앞쪽 마크와 다른 속성을 보존한다", () => {
  const doc = [text("t", [para(node("abc", [{ type: "strong" }]), node("def"))])];
  doc[0].body.extra = { keep: true };
  const ops = replaceOps(doc, find(doc, "bcde"), "XY");
  assert.equal(ops[0].op, "set_body");
  const body = JSON.parse(ops[0].body);
  assert.deepEqual(body.content[0].content, [node("aXY", [{ type: "strong" }]), node("f")]);
  assert.deepEqual(body.extra, { keep: true });
  assert.equal(doc[0].body.content[0].content[0].text, "abc");
});
test("여러 문단을 가로질러 찾지 않고 빈 text 노드를 지운다", () => {
  const doc = [text("t", [para(node("a")), para(node("b"))])];
  assert.equal(find(doc, "ab").length, 0);
  const op = replaceOps(doc, find(doc, "a"), "")[0];
  assert.deepEqual(JSON.parse(op.body).content[0].content, []);
});
test("반복 일치 바꾸기는 뒤에서부터 적용하고 $&를 문자 그대로 삽입한다", () => {
  const doc = [text("t", [para(node("aa aa aa"))])];
  const op = replaceOps(doc, find(doc, "aa"), "$&")[0];
  assert.equal(JSON.parse(op.body).content[0].content[0].text, "$& $& $&");
});
test("잠긴 영역은 찾을 수 있지만 바꾸기 op는 내지 않는다", () => {
  for (const extra of [{ locked: true }, { readonly: true }, { read_only: true }, { protected: true }, { editable: false }]) {
    const doc = [math("m", "x", extra)];
    const hits = find(doc, "x");
    assert.equal(hits.length, 1);
    assert.deepEqual(replaceOps(doc, hits, "y"), []);
  }
});
test("같은 영역 모두 바꾸기는 set_source 하나로 기존 undo 단위를 유지한다", () => {
  const doc = [math("m", "x+x+x")], original = doc[0].source;
  const plan = replacementPlan(doc, find(doc, "x"), "y");
  assert.equal(plan.ops.length, 1);
  assert.deepEqual(plan.ops[0], { op: "set_source", region: "m", source: "y+y+y" });
  // 정본을 직접 바꾸지 않는다. undo 응답과 화면 동기화는 smoke 23에서 확인한다.
  assert.equal(doc[0].source, original);
});
test("여러 영역 모두 바꾸기는 묶음 API가 없어 부분 적용 없이 설명한다", () => {
  const doc = [math("a", "x"), math("b", "x")];
  const plan = replacementPlan(doc, find(doc, "x"), "y");
  assert.deepEqual(plan.ops, []);
  assert.match(plan.reason, /묶음/);
  assert.deepEqual(replacementPlan(doc, find(doc, "x"), "x"), { ops: [], reason: "" });
});
test("다음·이전은 끝에서 순환하고 일치가 없으면 -1", () => {
  assert.equal(nextIndex(2, 3), 0);
  assert.equal(nextIndex(0, 3, -1), 2);
  assert.equal(nextIndex(-1, 0), -1);
});

// 셀렉터 영역 찾기(R0716 ②-C, 설계안 6.3 #5): 읽기만 — 도구 제목·고른 형번·선정 이유·쓴 줄이 찾아지고 바꾸기 대상은 아니다. 자료는 지어낸 것.
test("셀렉터 영역: 도구 제목·형번·선정 이유·쓴 줄이 찾아지고 바꾸기는 하지 않는다", () => {
  const sel = { id: "w1", kind: "selector", tool_title: "데모 가이드", selector: { tool_id: "demo", selection: { model: "DM-25" }, reason: "공간이 좁아 정함", used: [{ table: "치수표", cells: ["DM-25", { text: "25 mm" }] }] } };
  for (const q of ["데모", "DM-25", "공간이", "25 mm"]) {
    const hits = find([sel], q, {});
    assert.ok(hits.length >= 1, q);
    assert.ok(hits.every((h) => h.regionId === "w1" && h.writable === false), `${q} 는 읽기만`);
  }
  assert.deepEqual(replaceOps([sel], find([sel], "DM-25", {}), "X"), []);
  assert.equal(find([{ id: "p", kind: "selector", selector: { tool_id: "demo" } }], "demo", {}).length, 0, "도구 id 는 찾는 글이 아니다");
});
