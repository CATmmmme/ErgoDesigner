// 편람 카드 보기(재료북·가공북·구매품북) 시험: report.card 가 있는 응답을 카드로 그리고, 그림은 허용 목록만 옮기며, 카드를 고르면 입력 `card` 편집이 한 번 나간다.
// 표본: fixtures/handbook_card.json — 선정기 matbook 에서 뽑은 한 카드(표 줄을 줄임, 근거 확인 전 수치·어긋난 값 하나는 모양만 따른 시험값). 실제 Chrome 에서의 그림 걸러내기는 browser_smoke.mjs.
// 실행: node --test crates/pad-app/tests/handbook_card.test.js
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const view = require("../web/selectorview.js");
const FX = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "handbook_card.json"), "utf8"));
const clone = (x) => JSON.parse(JSON.stringify(x));

// ---- 가짜 DOM(요소·속성·글만) ----
class Node {
  constructor(tag, ns) { this.tag = tag; this.ns = ns; this.children = []; this.attrs = {}; this.className = ""; this.own = ""; this.dataset = {}; this.listeners = {}; this.style = {}; this.hidden = false; this.open = false; }
  append(...xs) { this.children.push(...xs.map((x) => (typeof x === "string" ? Object.assign(new Node("#text"), { own: x }) : x))); }
  setAttribute(k, v) { this.attrs[k] = String(v); if (k === "class") this.className = String(v); }
  removeAttribute(k) { delete this.attrs[k]; }
  addEventListener(t, f) { this.listeners[t] = f; }
  focus() { Node.active = this; }
  set textContent(v) { this.own = String(v); this.children = []; }
  get textContent() { return this.own + this.children.map((c) => c.textContent).join(""); }
}
const doc = { createElement: (t) => new Node(t), createElementNS: (ns, t) => new Node(t, ns), createTextNode: (t) => Object.assign(new Node("#text"), { own: t }) };
const all = (n, out = []) => (out.push(n), n.children.forEach((c) => all(c, out)), out);
const byClass = (n, c) => all(n).filter((e) => String(e.className).split(" ").includes(c));
const texts = (n, c) => byClass(n, c).map((e) => e.textContent);

// ---- 그림 걸러내기용 작은 XML 읽개(진짜 DOMParser 대역: nodeType·localName·attributes·childNodes·nodeValue 만) ----
function parseXml(text) {
  const stack = [{ nodeType: 9, childNodes: [] }];
  for (const m of text.matchAll(/<(\/?)([A-Za-z][\w:-]*)((?:\s+[^\s=>]+="[^"]*")*)\s*(\/?)>|([^<]+)/g)) {
    if (m[5] !== undefined) { stack.at(-1).childNodes.push({ nodeType: 3, nodeValue: m[5] }); continue; }
    if (m[1]) { stack.pop(); continue; }
    const attributes = [...m[3].matchAll(/([^\s=]+)="([^"]*)"/g)].map((a) => ({ name: a[1], value: a[2] }));
    const node = { nodeType: 1, localName: m[2], attributes, childNodes: [] };
    stack.at(-1).childNodes.push(node);
    if (!m[4]) stack.push(node);
  }
  return stack[0].childNodes[0];
}
class FakeParser { parseFromString(t) { return { documentElement: parseXml(t) }; } }

test("카드 그리기: 제목·그룹·분류·요약·설명·장점/단점/쓰는 곳·수치·표·어긋난 값 둘 다·근거", () => {
  const box = view.drawCard(doc, FX.report);
  const c = FX.report.card;
  assert.deepEqual(texts(box, "hb-title"), [c.title]);
  assert.deepEqual(texts(box, "hb-group"), [c.group]);
  assert.deepEqual(texts(box, "hb-attrs"), ["재료 계열 철강 · 열처리 경화 표면경화"]);
  assert.deepEqual(texts(box, "hb-summary"), [c.summary]);
  assert.deepEqual(texts(box, "hb-body"), c.body);
  const listed = byClass(box, "hb-list").map((l) => [l.children[0].textContent, l.children[1].children.map((li) => li.textContent)]);
  assert.deepEqual(listed, [["장점", c.pros], ["단점", c.cons], ["쓰는 곳", c.uses]]);
  // 수치: 이름·값, 확인 전 근거를 가리킨 것에만 칩
  const facts = byClass(box, "hb-fact").map((f) => [f.children[0].textContent, f.children[1].textContent.replace(/\s*확인 전$/, ""), f.children[1].children.some((x) => x.textContent === "확인 전")]);
  assert.deepEqual(facts.map((f) => f[2]), [false, false, false, true]);
  assert.deepEqual(facts[0].slice(0, 2), [c.facts[0].name, c.facts[0].value]);
  // 표: 제목·열·줄, 사용자 편람 표 칩, 근거 1 이 확인 전이라 '확인 전' 칩
  const table = byClass(box, "hb-table")[0];
  assert.deepEqual(texts(table, "hb-table-title"), [c.tables[0].title]);
  assert.deepEqual(texts(table, "chip"), [], "칩은 표마다가 아니라 카드 머리에 한 번");
  assert.deepEqual(texts(byClass(box, "hb-head")[0], "chip"), [c.group, "사용자 편람 표", "확인 전"]);
  assert.deepEqual(all(table).filter((e) => e.tag === "th").map((e) => e.textContent), c.tables[0].columns);
  assert.equal(all(table).filter((e) => e.tag === "tr").length, 1 + c.tables[0].rows.length);
  assert.equal(byClass(table, "hb-scroll").length, 1, "넓은 표는 영역 안 가로 스크롤 그릇");
  // 어긋난 값: 편람 값과 출처 값을 둘 다
  assert.deepEqual([texts(box, "hb-conflict-user"), texts(box, "hb-conflict-source")], [["편람: 830 MPa 이상"], ["출처: 780 MPa 이상"]]);
  // 근거: 책·위치·주소, 둘째는 확인 전
  const refs = byClass(box, "hb-ol")[0].children;
  assert.equal(refs.length, c.refs.length);
  assert.match(refs[0].textContent, /고베제강.*성분표.*kobelco/);
  assert.ok(!/확인 전/.test(refs[0].textContent));
  assert.match(refs[1].textContent, /확인 전$/);
  // 항목 표(drawTable)는 카드 보기에서 그리지 않는다
  assert.equal(all(box).filter((e) => e.attrs["aria-label"] === "항목 표" || e.className === "sel-table").length, 0);
});

test("카드가 없는 응답은 예전 그대로 항목 표, 카드가 있으면 항목 표 없이 카드·고르기(notes 요약은 카드에 있어 뺀다)", () => {
  const plain = { text: "적합", selector: { validity: "complete", report: { items: [{ key: "life", name: "수명", status: "pass", value_state: "finite", value_text: "1" }], notes: ["메모"] } } };
  const parts = view.drawResult(doc, plain, {});
  assert.deepEqual(parts.map((p) => p.className.split(" ")[0]), ["sel-table", "sel-notes"]);
  const card = { text: "맞는 재료 카드 4개", selector: { validity: "complete", report: { ...FX.report, notes: ["요약 중복"], cautions: ["깨진 카드 1개"] } } };
  const cparts = view.drawResult(doc, card, {});
  assert.deepEqual(cparts.map((p) => p.className.split(" ")[0]), ["hb-card", "sel-notes"]);
  assert.deepEqual(texts(cparts[1], "n-caution"), ["깨진 카드 1개"]);
  assert.equal(texts(cparts[1], "n-note").length, 0);
  const withPick = view.drawResult(doc, card, { pick: {} });
  assert.deepEqual(withPick.map((p) => p.className.split(" ")[0]), ["hb-two"], "목록을 청하면 두 칸 하나");
  const two = withPick[0];
  assert.deepEqual(two.children.map((c) => c.className), ["hb-nav-col", "hb-main"]);
  assert.deepEqual(two.children[0].children.map((c) => c.className), ["hb-nav-toggle", "hb-nav"]);
  assert.deepEqual(two.children[1].children.map((c) => c.className.split(" ")[0]), ["hb-card", "sel-notes"]);
  assert.ok(view.drawResult(doc, { ...card, selector: { ...card.selector, validity: "stale" } }, {})[0].className.includes("unsure"));
});

test("카드 목록: 맞는 카드를 묶음별 details 로(제목에 카드 수), 지금 카드가 든 묶음만 펼침·지금 카드 표시, 누르면 id 가 나가고 묶음 접힘은 바깥이 쥔다", () => {
  const picked = [];
  const groups = [];
  const box = view.drawCardPicker(doc, FX.report, { onPick: (id) => picked.push(id), onGroup: (n, o) => groups.push([n, o]) });
  assert.equal(box.tag, "nav");
  assert.equal(box.attrs["aria-label"], "카드 목록");
  const items = byClass(box, "hb-pick-item");
  assert.deepEqual(items.map((b) => b.dataset.card), ["ss400", "s45c", "s50c", "scm415"]);
  assert.deepEqual(items.filter((b) => b.attrs["aria-current"]).map((b) => b.dataset.card), ["scm415"]);
  const grp = byClass(box, "hb-grp");
  assert.deepEqual(grp.map((g) => [texts(g, "hb-grp-name")[0], texts(g, "hb-grp-n")[0], g.open]), [["탄소강·구조용강", "3", false], ["합금강·구조용강", "1", true]]);
  items[1].listeners.click();
  assert.deepEqual(picked, ["s45c"]);
  assert.deepEqual(groups, [["탄소강·구조용강", true]], "고른 카드의 묶음은 다시 그린 뒤에도 펼쳐 둔다");
  byClass(grp[0], "hb-grp-sum")[0].listeners.click(); // 누르기 직전 접힘 → 누른 뒤 펼침
  assert.deepEqual(groups.at(-1), ["탄소강·구조용강", true]);
  // 바깥이 쥔 접힘: 지금 카드 묶음을 접어 두면 접힌 채, 다른 묶음을 펼쳐 두면 펼친 채
  const kept = view.drawCardPicker(doc, FX.report, { open: new Map([["합금강·구조용강", false], ["탄소강·구조용강", true]]) });
  assert.deepEqual(byClass(kept, "hb-grp").map((g) => g.open), [true, false]);
});

test("카드 목록: 찾기(filter)는 제목·요약에 낱말이 모두 든 카드만 남기고 묶음 수·펼침을 맞추며, 없으면 안내 글, 비우면 원래대로(엔진 호출 없음)", () => {
  let handle;
  const box = view.drawCardPicker(doc, FX.report, { onDraw: (n, b, f) => { handle = { n, b, f }; } });
  assert.equal(typeof handle.f, "function");
  const title = (id) => handle.b.get(id).children[0].textContent;
  const word = title("s45c").slice(0, 2);
  const hit = [...handle.b].filter(([, b]) => !b.hidden).length;
  assert.equal(hit, 4);
  const total = handle.f(word);
  assert.equal(total, [...handle.b.values()].filter((b) => !b.hidden).length);
  assert.ok(total >= 1 && total <= 4);
  const grp = byClass(box, "hb-grp");
  for (const g of grp) assert.equal(g.hidden, byClass(g, "hb-pick-item").every((b) => b.hidden), "맞는 카드가 없는 묶음은 숨김");
  assert.ok(grp.filter((g) => !g.hidden).every((g) => g.open), "찾는 동안 남은 묶음은 펼침");
  assert.match(texts(box, "hb-grp-n").join(), /\d\/\d/, "묶음 제목 수는 맞는 수/전체");
  assert.equal(handle.f("이런글은없다zzzz"), 0);
  assert.equal(byClass(box, "hb-nav-empty")[0].hidden, false);
  assert.ok(grp.every((g) => g.hidden));
  handle.f("");
  assert.equal(byClass(box, "hb-nav-empty")[0].hidden, true);
  assert.deepEqual(grp.map((g) => [g.hidden, g.open]), [[false, false], [false, true]], "비우면 처음 접힘으로");
  assert.equal(handle.f("  "), 4, "공백뿐인 글은 거르지 않는다");
  // 낱말이 둘이면 모두 들어야 한다
  const first = title("ss400"), second = title("scm415");
  assert.equal(handle.f(`${first.slice(0, 2)} ${second.slice(0, 2)}`) <= handle.f(first.slice(0, 2)), true);
  // 처음부터 찾는 글을 주면 처음부터 거른다
  const q = view.drawCardPicker(doc, FX.report, { query: "이런글은없다zzzz" });
  assert.equal(byClass(q, "hb-nav-empty")[0].hidden, false);
});

test("카드 목록: ↑↓·Home·End 로 묶음 제목과 펼친 묶음의 카드 단추를 오간다(접힌 묶음의 카드는 건너뜀)", () => {
  const box = view.drawCardPicker(doc, FX.report, {});
  const sums = byClass(box, "hb-grp-sum");
  const items = byClass(box, "hb-pick-item");
  // 처음엔 둘째 묶음(합금강)만 펼침: 순서 = 탄소강 제목 · 합금강 제목 · scm415
  const press = (target, key) => { let stopped = false; box.listeners.keydown({ key, target, preventDefault: () => { stopped = true; } }); return stopped; };
  assert.equal(press(sums[0], "ArrowDown"), true);
  assert.equal(Node.active, sums[1]);
  press(sums[1], "ArrowDown");
  assert.equal(Node.active, items[3]);
  assert.equal(press(items[3], "ArrowDown"), false, "끝에서는 가만히");
  press(items[3], "ArrowUp");
  assert.equal(Node.active, sums[1]);
  press(sums[1], "Home");
  assert.equal(Node.active, sums[0]);
  press(sums[0], "End");
  assert.equal(Node.active, items[3]);
  assert.equal(press(sums[0], "a"), false, "다른 키는 건드리지 않는다");
});

test("카드 목록: 맞는 카드가 없으면 near_ 목록(가까운 카드) 한 묶음, 목록 자체가 없으면 null", () => {
  const rep = clone(FX.report);
  rep.items = [{ key: "near_s45c", name: "가장 가까운 카드", value_text: "탄소강 S45C", note: "다른 조건: 내식성" }];
  const box = view.drawCardPicker(doc, rep, {});
  assert.deepEqual(texts(box, "hb-nav-note"), ["맞는 카드 없음 — 가까운 카드 1개"]);
  assert.deepEqual(texts(box, "hb-pick-title"), ["탄소강 S45C"]);
  assert.equal(byClass(box, "hb-pick-item")[0].dataset.card, "s45c");
  assert.deepEqual(texts(box, "hb-grp-name"), ["가까운 카드"]);
  assert.equal(view.drawCardPicker(doc, { ...rep, items: [] }, {}), null);
});

test("결론: 엔진 big_number(이름·값·허용·사용률 막대)와 항목 판정 개수만 쓰고 없으면 null, 묵은 값이면 흐림", () => {
  const rep = { big_number: { label: "수명", text: "12000 h", limit_text: "≥10000 h", ratio: 0.8, color: "ok" },
    items: [{ key: "a", status: "pass", status_label: "통과" }, { key: "b", status: "pass" }, { key: "c", status: "fail", status_label: "부적합" }, { key: "d", status: "info" }] };
  const box = view.drawConclusion(doc, { selector: { validity: "complete", report: rep } });
  assert.equal(box.attrs.role, "group");
  assert.deepEqual(texts(box, "sel-kpi-l"), ["수명", "항목 판정"]);
  assert.deepEqual(texts(box, "sel-kpi-v"), ["12000 h", "통과 2 · 부적합 1"]);
  assert.deepEqual(texts(box, "sel-kpi-s"), ["허용 ≥10000 h"]);
  assert.ok(byClass(box, "sel-kpi")[0].className.includes("k-ok"));
  const bar = byClass(box, "sel-kpi-bar")[0];
  assert.equal(bar.attrs["aria-label"], "사용률 0.80");
  assert.equal(bar.children[0].className, "ok");
  assert.equal(bar.children[0].style.width, `${(0.8 / 1.5) * 100}%`);
  const over = view.drawConclusion(doc, { selector: { validity: "complete", report: { big_number: { ...rep.big_number, ratio: 1.7, color: "error" } } } });
  assert.equal(byClass(over, "sel-kpi-bar")[0].children[0].className, "over");
  assert.equal(byClass(over, "sel-kpi-bar")[0].children[0].style.width, "100%");
  assert.ok(view.drawConclusion(doc, { selector: { validity: "stale", report: rep } }).className.includes("unsure"));
  assert.equal(view.drawConclusion(doc, { selector: { validity: "complete", report: { items: [] } } }), null);
  assert.equal(view.drawConclusion(doc, { error: "x" }), null);
  assert.equal(view.drawConclusion(doc, { selector: { validity: "complete", report: { big_number: "x", items: [null, 3] } } }), null, "모양이 틀린 값은 건너뛴다");
});

test("계산 도구 결과: 화면(more 옵션)은 결론 + 주의(접지 않음) + 접힌 항목 표, 인쇄(옵션 없음)는 표·주의 전부 펼쳐서", () => {
  const res = { text: "적합", selector: { validity: "complete", report: { big_number: { label: "수명", text: "1", ratio: 0.5, color: "ok" }, items: [{ key: "life", name: "수명", status: "pass", value_state: "finite", value_text: "1" }], cautions: ["주의 한 줄"], notes: ["해석 메모 하나", "해석 메모 둘"] } } };
  const toggles = [];
  const screen = view.drawResult(doc, res, { more: { open: false, onToggle: (o) => toggles.push(o) } });
  assert.deepEqual(screen.map((p) => p.className.split(" ")[0]), ["sel-kpis", "sel-notes", "sel-more"]);
  const more = screen[2];
  assert.equal(more.tag, "details");
  assert.equal(more.open, false);
  assert.equal(more.children[0].tag, "summary");
  assert.equal(more.children[0].textContent, "자세히 · 계산 항목 1줄 · 해석 메모 2줄", "요약 글은 접힌 것(항목 표·해석 메모)을 센다");
  assert.equal(byClass(more, "sel-table").length, 1);
  assert.deepEqual(texts(more, "n-note"), ["해석 메모 하나", "해석 메모 둘"], "해석 메모는 자세히 안");
  assert.deepEqual(texts(screen[1], "n-caution"), ["주의 한 줄"]);
  assert.equal(byClass(screen[1], "n-note").length, 0, "접지 않는 줄에는 메모가 없다");
  more.open = true;
  more.listeners.toggle();
  assert.deepEqual(toggles, [true]);
  assert.equal(view.drawResult(doc, res, { more: { open: true } })[2].open, true, "접힘 상태는 바깥이 준다");
  const print = view.drawResult(doc, res, {});
  assert.deepEqual(print.map((p) => p.className.split(" ")[0]), ["sel-table", "sel-notes"], "인쇄는 접힘·결론 없이 전부");
  assert.deepEqual(texts(print[1], "n-note"), ["해석 메모 하나", "해석 메모 둘"], "인쇄에는 메모도 그대로");
  // 표가 없으면 자세히는 없고 주의는 그대로
  assert.deepEqual(view.drawResult(doc, { selector: { validity: "complete", report: { items: [] } } }, { more: {} }), []);
  const only = view.drawResult(doc, { selector: { validity: "partial", report: { items: [], pending: ["입력 하나가 비었습니다"] } } }, { more: {} });
  assert.deepEqual(only.map((p) => p.className.split(" ")[0]), ["sel-notes"]);
});

test("계산 도구 결과: 묵은 값 경고와 대기 줄은 자세히를 펼치지 않아도 접히지 않은 곳에 있다", () => {
  const res = { text: "?", selector: { validity: "stale", report: { items: [{ key: "life", name: "수명", status: "pending", value_state: "finite", value_text: "1" }], pending: ["안전계수 미완료 — 결과에서 빠짐"] } } };
  const screen = view.drawResult(doc, res, { more: { open: false } });
  const notes = screen.find((p) => p.className.split(" ")[0] === "sel-notes");
  assert.deepEqual(notes.children.map((li) => li.textContent), [view.STALE_WARNING, "안전계수 미완료 — 결과에서 빠짐"]);
  const more = screen.find((p) => p.tag === "details");
  assert.ok(!byClass(more, "n-warn").length && !byClass(more, "n-pending").length);
});

const SVG = (inner) => `<svg viewBox="0 0 10 10" width="10">${inner}</svg>`;
const sanitize = (text) => view.sanitizeSvg(doc, text, "그림", FakeParser);

test("그림: 허용 요소·속성만 옮기고 class 는 mf-·hb- 만, 글은 text 류 안에서만", () => {
  const svg = sanitize(SVG('<g class="mf-solid hb-label evil" data-shade="2" data-lit="1"><path d="M0 0L5 5" class="hb-dim" fill="none"/><text x="1" y="2">치수 5</text><circle cx="5" cy="5" r="2" class="other"/></g>'));
  assert.equal(svg.tag, "svg");
  assert.equal(svg.ns, "http://www.w3.org/2000/svg");
  assert.equal(svg.attrs.viewBox, "0 0 10 10");
  assert.equal(svg.className, "mf-svg hb-svg");
  const g = svg.children[0];
  assert.deepEqual([g.className, g.attrs["data-shade"], g.attrs["data-lit"]], ["mf-solid hb-label", "2", "1"]);
  assert.deepEqual(g.children.map((c) => c.tag), ["path", "text", "circle"]);
  assert.equal(g.children[2].className, "", "허용 접두어가 없는 class 는 버린다");
  assert.equal(all(svg).find((e) => e.tag === "text").textContent, "치수 5");
});

test("그림: 나쁜 요소·속성(script·style·foreignObject·image·use·on*·href·바깥 url)은 걸러진다", () => {
  const bad = sanitize(SVG([
    '<script>alert(1)</script>',
    '<style>*{fill:red}</style>',
    '<foreignObject><div>x</div></foreignObject>',
    '<image href="http://x/a.png" width="1"/>',
    '<use href="#a" xlink:href="http://x"/>',
    '<g onclick="alert(1)" onload="x()" style="fill:red" href="http://x"><rect x="1" y="1" width="2" height="2" fill="url(http://evil/x)" stroke="javascript:alert(1)"/></g>',
    '<path d="M0 0" fill="url(&quot;http://x&quot;)" stroke="url(  data:image/svg+xml,x)"/>',
  ].join("")));
  const els = all(bad);
  assert.deepEqual([...new Set(els.map((e) => e.tag))].filter((t) => t !== "#text").sort(), ["g", "path", "rect", "svg"]);
  for (const e of els) for (const k of Object.keys(e.attrs)) {
    assert.ok(!/^on|^style$|href/i.test(k), `나쁜 속성 ${k} 이 남음`);
    assert.ok(!/url\(\s*(?!['"]?#)|javascript:|data:/i.test(e.attrs[k]), `나쁜 값 ${k}=${e.attrs[k]}`);
  }
  assert.equal(els.filter((e) => e.tag === "text" || e.tag === "#text").length, 0);
});

test("그림: id 와 안쪽 url(#id) 참조는 접두어를 달아 화면 요소를 가리지 않고, 그림이 아니거나 비면 null", () => {
  const svg = sanitize(SVG('<defs><clipPath id="c"><rect width="5" height="5"/></clipPath></defs><g clip-path="url(#c)"><rect width="9" height="9" id="doc"/></g>'));
  const ids = all(svg).map((e) => e.attrs.id).filter(Boolean);
  assert.ok(ids.every((i) => /^hbf\d+-/.test(i)), ids.join());
  const g = all(svg).find((e) => e.tag === "g");
  assert.equal(g.attrs["clip-path"], `url(#${ids[0]})`, "참조가 접두어 붙은 id 를 가리킨다");
  assert.equal(sanitize("<div>x</div>"), null);
  assert.equal(sanitize(""), null);
  assert.equal(sanitize(undefined), null);
  assert.equal(view.sanitizeSvg(doc, SVG(""), "", undefined), null, "DOMParser 가 없으면 그림 없이");
});

test("그림: 카드의 figure_svg 가 있으면 mf 그릇 안에 그리고, 없으면 그림 칸이 없다", () => {
  const rep = clone(FX.report);
  assert.equal(byClass(view.drawCard(doc, rep, { DOMParser: FakeParser }), "hb-fig").length, 0);
  rep.card.figure_svg = SVG('<rect width="5" height="5" class="mf-fill"/>');
  const box = view.drawCard(doc, rep, { DOMParser: FakeParser });
  assert.deepEqual(byClass(box, "hb-fig")[0].className.split(" "), ["hb-fig", "mf"]);
  assert.equal(byClass(box, "hb-fig")[0].children[0].attrs["aria-label"], `${rep.card.title} 그림`);
});

test("regression: 편람 카드는 그림(3D·치수)이 제목 바로 아래, 선정 이유·쓴 값 상자와 표보다 위", () => {
  const rep = clone(FX.report);
  rep.card.figure_svg = SVG('<rect width="5" height="5" class="mf-fill"/>');
  rep.card.figure_dims_svg = SVG('<line x1="0" y1="0" x2="5" y2="0"/>');
  const cls = (n) => String(n.className).split(" ");
  for (const opts of [{}, { evidence: { used: [], reason: "" } }]) {
    const box = view.drawCard(doc, rep, { DOMParser: FakeParser, ...opts });
    const kids = box.children.map(cls);
    const at = (name) => kids.findIndex((c) => c.includes(name));
    assert.equal(at("hb-head"), 0);
    assert.equal(at("hb-figs"), 1, `그림 줄이 머리 바로 아래: ${kids.map((c) => c[0])}`);
    for (const later of ["hb-reason-field", "hb-used", "hb-summary", "hb-table-box"]) if (at(later) >= 0) assert.ok(at(later) > 1, `${later} 는 그림 아래`);
  }
});

test("치수 그림: figure_dims_svg 는 같은 정화 경로로 '치수' 이름과 함께 3D 그림 옆(.hb-figs)에 그리고, 없으면 예전과 같다", () => {
  const rep = clone(FX.report);
  rep.card.figure_svg = SVG('<rect width="5" height="5" class="mf-fill"/>');
  const solo = view.drawCard(doc, rep, { DOMParser: FakeParser });
  assert.equal(byClass(solo, "hb-figs").length, 0, "치수 그림이 없으면 한 줄 상자도 없다");
  assert.equal(byClass(solo, "hb-fig-cap").length, 0);
  rep.card.figure_dims_svg = SVG('<text class="hb-dim" x="1" y="2">D 40</text><line class="hb-lead" x1="0" y1="0" x2="3" y2="3"/><script>x()</script><path d="M0 0" onclick="x()" class="hb-axis"/>');
  const box = view.drawCard(doc, rep, { DOMParser: FakeParser });
  const row = byClass(box, "hb-figs")[0];
  assert.deepEqual(row.children.map((f) => f.children[0].textContent), ["형상", "치수"]);
  const dims = row.children[1].children[1];
  assert.equal(dims.attrs["aria-label"], `${rep.card.title} 치수`);
  const els = all(dims);
  assert.ok(els.some((e) => e.className === "hb-dim") && els.some((e) => e.className === "hb-lead"), "hb-* 클래스는 남는다");
  assert.ok(!els.some((e) => e.tag === "script" || (e.attrs && "onclick" in e.attrs)), "스크립트·이벤트 속성은 걸러진다");
  // 치수 그림만 있는 카드: 이름 없이 그림 하나
  delete rep.card.figure_svg;
  const only = view.drawCard(doc, rep, { DOMParser: FakeParser });
  assert.equal(byClass(only, "hb-figs").length, 0);
  assert.equal(byClass(only, "hb-fig").length, 1);
  // 못 읽는 치수 그림은 건너뛴다(3D 그림은 그대로)
  rep.card.figure_svg = SVG('<rect width="5" height="5"/>');
  rep.card.figure_dims_svg = "not svg";
  assert.equal(byClass(view.drawCard(doc, rep, { DOMParser: FakeParser }), "hb-fig").length, 1);
});

// ---- 앱 연결: 카드를 고르면 set_selector 한 번(입력 card), 카드 없는 응답은 예전 그대로 ----
const source = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const a = source.indexOf("const SRC =");
const b = source.indexOf('test("저장 대화상자', a);
const { boot, summary, update, settle } = new Function("fs", "path", "vm", "__dirname", `${source.slice(a, b)}\nreturn { boot, summary, update, settle };`)(fs, path, vm, __dirname);
const ids = FX.report.items.filter((i) => i.key.startsWith("match_")).map((i) => i.key.slice(6));
const TOOL = {
  id: "matbook", title: "재료북", maker: "교재", status: "검증 완료",
  inputs: [{ key: "family", kind: "chips", label: "재료 계열", unit: "", value: "any", options: [{ value: "any", label: "전체" }, { value: "steel", label: "철강" }] },
    { key: "card", kind: "chips", label: "카드", unit: "", value: ids[0], options: ids.map((v) => ({ value: v, label: v })) }],
};
const cardResult = () => ({ text: FX.report.headline, selector: { validity: "complete", verdict: "info", verdict_label: "참고", verdict_color: "info", complete: true, report: clone(FX.report) } });
const region = (inputs = []) => ({ section: "s", id: "r1", kind: "selector", selector: { tool_id: "matbook", inputs, options: {}, selection: null, pins: {} } });
const walkAll = (el, out = []) => (out.push(el), (el.children || []).forEach((c) => walkAll(c, out)), out);
const cls = (el, c) => walkAll(el).filter((e) => String(e.className).split(" ").includes(c));

test("앱: 카드 응답이면 카드 보기와 고르기가 그려지고 항목 표는 없다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL] } });
  await settle();
  app.show(summary("d1", null, [region([{ pin: "card", text: '"scm415"' }])], { results: { r1: cardResult() } }));
  const row = app.row("r1");
  assert.equal(cls(row.selRes, "hb-card").length, 1);
  assert.equal(cls(row.selRes, "hb-pick-item").length, 4);
  assert.equal(cls(row.selRes, "sel-table").length, 0);
  assert.deepEqual(cls(row.selRes, "hb-title").map((e) => e.textContent), [FX.report.card.title]);
});

test("앱: 목록에서 카드를 누르면 입력 card 편집이 set_selector 한 번으로 나가고 묶음 접힘 상태는 다시 그려도 유지된다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: () => update(["r1"], { changed: [], results: { r1: cardResult() } }) } });
  await settle();
  app.show(summary("d1", null, [region([{ pin: "family", text: '"steel"' }])], { results: { r1: cardResult() } }));
  const row = app.row("r1");
  const nav = cls(row.selRes, "hb-nav")[0];
  const first = cls(nav, "hb-grp")[0];
  assert.equal(first.open, false, "지금 카드(scm415)가 없는 묶음은 접힘");
  cls(first, "hb-grp-sum")[0].listeners.click();
  assert.equal(row.hbOpen.get("탄소강·구조용강"), true);
  cls(row.selRes, "hb-pick-item").find((x) => x.dataset.card === "s45c").listeners.click();
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args), [{ id: "d1", op: { op: "set_selector", region: "r1", inputs: [{ pin: "family", text: '"steel"' }, { pin: "card", text: '"s45c"' }], selection: null } }]);
  const again = cls(app.row("r1").selRes, "hb-nav")[0];
  assert.notEqual(again, nav, "실제로 새로 그려졌다");
  assert.equal(cls(again, "hb-grp")[0].open, true, "확정 응답으로 다시 그려도 펼침 유지");
});

test("앱: 카드 응답이면 머리줄(찾기·조건 N)이 보이고 card 칸은 숨기며, 조건 단추가 조건 칸을 펼치고 접는다(N 은 '전체'가 아닌 조건 수)", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL] } });
  await settle();
  app.show(summary("d1", null, [region([{ pin: "family", text: '"steel"' }])], { results: { r1: cardResult() } }));
  const row = app.row("r1");
  assert.equal(row.selWrap.className, "sel-wrap is-card");
  assert.equal(row.selBar.hidden, false);
  assert.equal(row.selForm.hidden, true, "조건은 접어 둔다");
  const card = row.pins.find((p) => p.pin === "card");
  assert.equal(card.label.hidden, true, "card 칸은 목록이 대신한다(칸은 남는다)");
  assert.equal(row.pins.find((p) => p.pin === "family").label.hidden, false);
  assert.equal(row.selCondBtn.textContent, "조건 1 ▾", "family 는 철강(전체가 아님)");
  row.selCondBtn.listeners.click();
  assert.equal(row.selForm.hidden, false);
  assert.equal(row.selCondBtn.attrs["aria-expanded"], "true");
  assert.equal(row.selCondBtn.textContent, "조건 1 ▴");
  const sel = row.pins.find((p) => p.pin === "family").input;
  sel.value = "";
  app.fn("layoutSel", row);
  assert.equal(row.selCondBtn.textContent, "조건 0 ▴", "기본(전체)로 되돌리면 0");
  row.selCondBtn.listeners.click();
  assert.equal(row.selForm.hidden, true);
  assert.equal(row.selCondBtn.attrs["aria-expanded"], "false");
});

test("앱: 카드 도구(입력에 card 칸이 있는 도구)는 첫 응답 전·오류·엔진 없음일 때도 카드 배치로 그리고, 카드 응답이 와도 배치가 튀지 않는다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL] } });
  await settle();
  app.show(summary("d1", null, [region([{ pin: "family", text: '"steel"' }])], { results: {} }));
  const row = app.row("r1");
  const layout = () => [row.selWrap.className, row.selBar.hidden, row.selForm.hidden, row.selFind.hidden];
  assert.deepEqual(layout(), ["sel-wrap is-card", false, false, true], "응답 전: 목록이 없으니 card 칸이 바로 보이고(조건 펼침) 카드 찾기는 숨는다");
  assert.equal(row.pins.find((p) => p.pin === "card").label.hidden, false);
  app.fn("setResult", row, { error: "엔진 없음" });
  assert.deepEqual(layout(), ["sel-wrap is-card", false, false, true], "오류");
  app.fn("setResult", row, cardResult());
  assert.deepEqual(layout(), ["sel-wrap is-card", false, true, false], "카드 응답: 조건은 접고 카드 찾기가 보인다");
  assert.equal(row.pins.find((p) => p.pin === "card").label.hidden, true, "목록이 생기면 card 칸은 목록이 대신");
});

test("앱: 카드 찾기는 목록만 거르고(엔진 호출·저장 없음) 다시 그려도 글과 거르기가 남는다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: () => update(["r1"], { changed: [], results: { r1: cardResult() } }) } });
  await settle();
  app.show(summary("d1", null, [region([{ pin: "family", text: '"steel"' }])], { results: { r1: cardResult() } }));
  const row = app.row("r1");
  assert.equal(row.selFind.attrs["aria-label"], "카드 찾기");
  const before = app.cmds("doc_apply").length;
  row.selFind.value = "zzzz없는글";
  row.selFind.listeners.input();
  assert.equal(row.hbQuery, "zzzz없는글");
  assert.equal(cls(row.selRes, "hb-nav-empty")[0].hidden, false);
  assert.equal(app.cmds("doc_apply").length, before, "엔진·저장 호출 없음");
  app.fn("setResult", row, cardResult()); // 다시 그림
  assert.equal(cls(row.selRes, "hb-nav-empty")[0].hidden, false, "다시 그려도 거르기 유지");
  assert.equal(row.selFind.value, "zzzz없는글", "입력 칸은 그대로(다시 만들지 않는다)");
  row.selFind.value = "";
  row.selFind.listeners.input();
  assert.equal(cls(row.selRes, "hb-nav-empty")[0].hidden, true);
});

test("앱: 카드 아닌 응답은 머리줄 없이 입력 칸이 그대로 보이고 결론 + 접힌 자세히(접힘 상태는 다시 그려도 row 에 남는다)", async () => {
  const plain = { text: "적합", selector: { validity: "complete", verdict: "pass", verdict_label: "적합", verdict_color: "ok", complete: true, report: { big_number: { label: "수명", text: "12", ratio: 0.5, color: "ok" }, items: [{ key: "life", name: "수명", status: "pass", value_state: "finite", value_text: "12" }] } } };
  const CALC = { id: "ballscrew", title: "볼스크류", maker: "공용", status: "검증 완료", inputs: [{ key: "load", kind: "number", label: "하중", unit: "N", value: 1000 }] };
  const app = boot({ rpc: { selector_tools: () => [TOOL, CALC] } });
  await settle();
  app.show(summary("d1", null, [{ ...region([]), selector: { ...region([]).selector, tool_id: "ballscrew" } }], { results: { r1: plain } }));
  const row = app.row("r1");
  assert.equal(row.selWrap.className, "sel-wrap");
  assert.equal(row.selBar.hidden, true);
  assert.equal(row.selForm.hidden, false);
  assert.ok(row.pins.every((p) => !p.label.hidden));
  assert.deepEqual(cls(row.selRes, "sel-kpi-v").map((e) => e.textContent), ["12", "통과 1"]);
  const more = cls(row.selRes, "sel-more")[0];
  assert.equal(more.open, false);
  more.open = true;
  more.listeners.toggle();
  assert.equal(row.moreOpen, true);
  app.fn("setResult", row, plain);
  assert.equal(cls(row.selRes, "sel-more")[0].open, true);
  assert.equal(cls(row.selRes, "hb-two").length, 0);
});

// ---- 결함 찾기 1회차(R-books 패드 2차) ----
test("카드 안 모양이 틀린 값·줄은 건너뛰고 나머지를 그린다(표 줄·설명·수치·근거·어긋난 값·장점 줄이 null/객체여도 멈추지 않는다)", () => {
  const rep = clone(FX.report);
  const c = rep.card;
  const n = { facts: c.facts.length, refs: c.refs.length, rows: c.tables[0].rows.length, conflicts: c.conflicts.length };
  c.tables[0].rows = [null, "글자", ...c.tables[0].rows];
  c.body = {};
  c.facts = [null, 7, ...c.facts];
  c.refs = [null, ...c.refs];
  c.conflicts = [null, ...c.conflicts];
  c.pros = [null, ...c.pros];
  c.tables = [null, ...c.tables];
  const box = view.drawCard(doc, rep);
  assert.deepEqual(texts(box, "hb-title"), [c.title]);
  assert.deepEqual(texts(box, "hb-summary"), [c.summary]);
  assert.equal(texts(box, "hb-body").length, 0);
  assert.equal(byClass(box, "hb-fact").length, n.facts, "모양이 맞는 수치만");
  assert.equal(byClass(box, "hb-table").length, 1);
  assert.equal(all(byClass(box, "hb-table")[0]).filter((e) => e.tag === "tr").length, 1 + n.rows, "머리줄 + 모양이 맞는 줄");
  assert.equal(byClass(box, "hb-conflict").length, n.conflicts);
  assert.equal(all(byClass(box, "hb-ol")[0]).filter((e) => e.tag === "li").length, n.refs);
});

test("카드가 객체가 아니면 예전 항목 표로, 영역 그리기가 멈추지 않는다", () => {
  for (const bad of ["카드", 5, [], true]) {
    const rep = clone(FX.report);
    rep.card = bad;
    const parts = view.drawResult(doc, { text: "x", selector: { validity: "complete", report: rep } });
    assert.ok(parts.length >= 1, String(bad));
    assert.equal(parts.flatMap((p) => byClass(p, "hb-card")).length, 0, String(bad));
  }
  const rep = clone(FX.report);
  rep.items = { a: 1 };
  assert.doesNotThrow(() => view.drawResult(doc, { text: "x", selector: { validity: "complete", report: rep } }, { pick: {} }));
});

test("그림: url( 은 대소문자·공백·역슬래시 변형까지 따져 안쪽 참조만 남기고 접두어 붙은 id 로 잇는다", () => {
  const bad = ["u\\72l(https://evil.invalid/a.svg#g)", "URL(https://evil.invalid/a.svg)", "url (https://evil.invalid/x)", "url(#a) url(https://evil.invalid/x)", "url(#a) red", "url(#a\\62)", "url(\\#a)"];
  for (const v of bad) {
    const svg = sanitize(SVG(`<defs><clipPath id="a"/></defs><rect width="1" height="1" fill="${v}" stroke="${v}"/>`));
    const rect = all(svg).find((e) => e.tag === "rect");
    assert.deepEqual([rect.attrs.fill, rect.attrs.stroke], [undefined, undefined], `남은 값: ${v}`);
  }
  const ok = sanitize(SVG('<defs><clipPath id="c"/><linearGradient id="g"/></defs><g clip-path="URL(#c)"><rect width="1" height="1" fill="url( #g )"/><rect width="1" height="1" fill="Url(#g)"/></g>'));
  const [c, g] = all(ok).map((e) => e.attrs.id).filter(Boolean);
  assert.equal(all(ok).find((e) => e.tag === "g").attrs["clip-path"], `url(#${c})`);
  assert.deepEqual(all(ok).filter((e) => e.tag === "rect").map((e) => e.attrs.fill), [`url(#${g})`, `url(#${g})`]);
});

test("카드 머리: 고른 카드가 찾기 조건과 맞지 않을 때 엔진이 주는 경고(items sel 줄 note)를 글로 보인다", () => {
  const rep = clone(FX.report);
  const note = "찾기 조건과 맞지 않는 카드입니다(조건을 '전체'로 두면 맞습니다).";
  if (!rep.items.some((i) => i.key === "sel")) rep.items.push({ key: "sel", name: "고른 카드", value_text: rep.card.summary, note: "" });
  assert.deepEqual(texts(view.drawCard(doc, rep), "hb-offcond"), [], "경고가 없으면 줄도 없다");
  rep.items.find((i) => i.key === "sel").note = note;
  const box = view.drawCard(doc, rep);
  assert.deepEqual(texts(box, "hb-offcond"), [note]);
  assert.ok(all(box.children[0]).includes(byClass(box, "hb-offcond")[0]), "카드 머리 안");
});

// ---- 엔진 응답 모양의 지어낸 견본(구매품북 partbook · 가공북 procbook: 분류 열처리·후처리(표면처리) 나눔) ----
const MADE = ["made_partbook.json", "made_procbook.json"].map((f) => JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", f), "utf8")));
for (const r of MADE) {
  test(`견본 응답(${r.tool_id} ${r.card_id}): 그대로 넣으면 카드·그림이 그려지고 고르기 목록이 응답과 맞는다`, () => {
    const box = view.drawCard(doc, r.report, { DOMParser: FakeParser });
    assert.deepEqual(texts(box, "hb-title"), [r.report.card.title]);
    const svg = all(byClass(box, "hb-fig")[0]).find((e) => e.tag === "svg");
    assert.equal(svg.tag, "svg");
    assert.ok(all(svg).length > 20, "그림 요소가 옮겨졌다");
    assert.ok(all(svg).filter((e) => e.tag === "text").every((e) => e.textContent.length > 0), "글 요소의 글이 옮겨졌다");
    const parts = view.drawResult(doc, { text: "x", selector: { validity: "complete", report: r.report } }, { DOMParser: FakeParser, pick: {} });
    assert.equal(parts.flatMap((p) => byClass(p, "hb-pick-item")).length, r.report.matches.length, "맞는 카드 수 = 목록 단추 수");
  });
}

test("가공북 견본 응답: 묶음 이름이 '후처리(표면처리)'·'열처리' 따로이고 옛 '표면처리' 묶음은 없다", () => {
  const r = MADE.find((x) => x.tool_id === "procbook");
  const nav = view.drawCardPicker(doc, r.report, {});
  const names = texts(nav, "hb-grp-name");
  assert.ok(names.includes("후처리(표면처리)") && names.includes("열처리"), names.join());
  assert.ok(!names.includes("표면처리"));
  assert.ok(texts(view.drawCard(doc, r.report, { DOMParser: FakeParser }), "hb-attrs")[0].includes("후처리"), "카드 머리의 분류 글");
});

test("견본 응답의 그림 속성: 값 없는 data-lit=\"\"·data-edge·data-crease 와 data-dashed 가 옮겨져 CSS 가 먹는다", () => {
  const svg = all(byClass(view.drawCard(doc, MADE[0].report, { DOMParser: FakeParser }), "hb-fig")[0]).find((e) => e.tag === "svg");
  for (const k of ["data-lit", "data-edge", "data-crease"]) assert.ok(all(svg).some((e) => k in e.attrs), `${k} 가 빠짐`);
  const dashed = view.sanitizeSvg(doc, '<svg viewBox="0 0 1 1"><path class="mf-line" data-dashed="" d="M0 0"/></svg>', "", FakeParser);
  assert.ok("data-dashed" in all(dashed).find((e) => e.tag === "path").attrs);
});

// ---- 앱: 카드를 고른 뒤 다시 그려도 고르기 목록의 스크롤·포커스를 지킨다 ----
test("앱: 카드를 고른 뒤 다시 그릴 때 목록의 스크롤 위치와 누른 카드 단추의 포커스를 지킨다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: () => update(["r1"], { changed: [], results: { r1: cardResult() } }) } });
  await settle();
  app.show(summary("d1", null, [region([{ pin: "family", text: '"steel"' }])], { results: { r1: cardResult() } }));
  const row = app.row("r1");
  const old = cls(row.selRes, "hb-nav")[0];
  old.scrollTop = 123;
  const btn = cls(row.selRes, "hb-pick-item").find((x) => x.dataset.card === "s45c");
  btn.focus();
  btn.listeners.click();
  await settle();
  const np = cls(app.row("r1").selRes, "hb-nav")[0];
  assert.notEqual(np, old, "실제로 새로 그려졌다");
  assert.equal(np.scrollTop, 123);
  const act = app.run("document.activeElement");
  assert.ok(act && act.dataset.card === "s45c" && np.contains(act), "새 단추에 포커스가 돌아와 있다");
});

test("앱: 처음 그릴 때 지금 카드가 목록 보이는 범위 밖이면 목록을 굴려 안에 오게 한다(이미 보이면 그대로)", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL] } });
  await settle();
  // 가짜 요소에 잰 자리를 준다: 목록 0~100, 지금 카드 단추 300~340(밖), 그 밖 단추 0~30.
  app.run("Object.getPrototypeOf(document.createElement()).scrollTop = 0; Object.getPrototypeOf(document.createElement()).getBoundingClientRect = function () { const c = String(this.className), cur = this.attrs && this.attrs['aria-current']; const [top, bottom] = c === 'hb-nav' ? [0, 100] : cur ? [300, 340] : [0, 30]; return { top, bottom, height: bottom - top }; }");
  app.show(summary("d1", null, [region([{ pin: "card", text: '"scm415"' }])], { results: { r1: cardResult() } }));
  const nav = cls(app.row("r1").selRes, "hb-nav")[0];
  assert.ok(nav.scrollTop > 0, `지금 카드 쪽으로 굴렸다: ${nav.scrollTop}`);
});

// ---- R0685: 같은 글 한 번·칩 한 번·큰 표 안내·좁은 폭 목록 접기 ----
const cardOf = (patch) => ({ ...FX.report, card: { ...clone(FX.report.card), ...patch } });
const rowsOf = (n) => Array.from({ length: n }, (_, i) => [`r${i}`, `v${i}`]);

test("같은 글 되풀이: 분류 줄이 그룹 칩과 같은 말이면 한 번만, 요약이 제목과 같으면 접고, 표 제목이 카드 제목과 같으면 표 머리를 만들지 않는다", () => {
  const rep = cardOf({ title: "SHAFT_HOLE", group: "공차·거칠기", summary: "shaft hole", tables: [{ title: "SHAFT_HOLE", columns: ["a"], rows: [["1"]], from_user: true }] });
  rep.items = rep.items.map((i) => (i.key === "attrs" ? { ...i, value_text: "분류 공차·거칠기" } : i));
  const box = view.drawCard(doc, rep);
  assert.deepEqual(texts(box, "hb-attrs"), [], "칩과 같은 분류 줄은 접는다");
  assert.deepEqual(texts(box, "hb-summary"), [], "제목과 같은 요약은 접는다(대소문자·밑줄·공백 무시)");
  assert.equal(byClass(box, "hb-table-head").length, 0, "표 제목이 카드 제목과 같으면 머리 줄 없음");
  assert.deepEqual(texts(box, "hb-title"), ["SHAFT_HOLE"], "제목 자체는 남는다");
  // 다른 말이면 그대로
  const other = view.drawCard(doc, cardOf({ summary: "다른 설명" }));
  assert.deepEqual(texts(other, "hb-summary"), ["다른 설명"]);
  assert.equal(texts(other, "hb-attrs").length, 1);
});

test("칩: 표가 여럿이어도 '사용자 편람 표'·'확인 전' 은 카드 머리에 한 번, 해당 없으면 없음", () => {
  const t = { title: "표", columns: ["a"], rows: [["1"]], from_user: true, ref: 0 };
  const box = view.drawCard(doc, cardOf({ tables: [t, { ...t, title: "표2" }], refs: [{ book: "책", where: "쪽", checked: false }] }));
  assert.deepEqual(texts(box, "chip").filter((x) => x !== FX.report.card.group && x !== "확인 전" || x === "확인 전").filter((x) => /편람 표|확인 전/.test(x)).slice(0, 2), ["사용자 편람 표", "확인 전"]);
  assert.equal(byClass(box, "hb-head")[0].children.filter((c) => /편람 표/.test(c.textContent)).length, 1);
  assert.equal(byClass(box, "hb-table").map((x) => texts(x, "chip").length).reduce((a, b) => a + b, 0), 0);
  const plain = view.drawCard(doc, cardOf({ tables: [{ ...t, from_user: false, ref: 5 }], refs: [] }));
  assert.deepEqual(texts(byClass(plain, "hb-head")[0], "chip"), [FX.report.card.group]);
});

test("큰 표: 열 이름이 전부 비면 머리 줄 없음, 일부만 비면 그대로", () => {
  const blank = view.drawCard(doc, cardOf({ tables: [{ title: "표", columns: ["", " ", ""], rows: rowsOf(2) }] }), {});
  assert.equal(all(blank).filter((e) => e.tag === "th").length, 0);
  const some = view.drawCard(doc, cardOf({ tables: [{ title: "표", columns: ["", "b"], rows: rowsOf(2) }] }), {});
  assert.equal(all(some).filter((e) => e.tag === "th").length, 2);
});

test("큰 표: 화면(pick)에서는 5줄만 보이고 펼치기 단추로 전부, 펼침은 바깥이 쥔다 · 인쇄(pick 없음)는 접지 않고 단추도 없다", () => {
  const card = cardOf({ tables: [{ title: "표", columns: ["a", "b"], rows: rowsOf(30) }] });
  const opened = new Map();
  const live = view.drawCard(doc, card, { pick: {}, tablesOpen: opened, onTable: (k, o) => opened.set(k, o) });
  const table = byClass(live, "hb-table")[0];
  const more = () => all(live).filter((e) => e.tag === "tr" && e.className === "hb-more").length;
  assert.equal(more(), 25, "5줄 뒤 25줄이 접힘 대상");
  const btn = byClass(live, "hb-fold")[0];
  assert.match(btn.textContent, /나머지 25줄 펼치기/);
  assert.equal(btn.attrs["aria-expanded"], "false");
  btn.listeners.click();
  assert.ok(byClass(live, "hb-table")[0].className.split(" ").includes("open"));
  assert.equal(btn.attrs["aria-expanded"], "true");
  assert.match(btn.textContent, /처음 5줄만/);
  assert.deepEqual([...opened], [[`${card.card.id}#0`, true]]);
  const again = view.drawCard(doc, card, { pick: {}, tablesOpen: opened });
  assert.ok(byClass(again, "hb-table")[0].className.split(" ").includes("open"), "다시 그려도 펼친 채");
  const small = view.drawCard(doc, cardOf({ tables: [{ title: "표", columns: ["a"], rows: rowsOf(5) }] }), { pick: {} });
  assert.equal(byClass(small, "hb-fold").length, 0, "5줄 이하는 접지 않음");
  const print = view.drawCard(doc, card, {});
  assert.equal(byClass(print, "hb-fold").length, 0);
  assert.equal(all(print).filter((e) => e.className === "hb-more").length, 0, "인쇄는 표를 전부 찍는다");
  assert.equal(all(print).filter((e) => e.tag === "tr").length, 1 + 30);
  assert.equal(table.tag, "div");
});

test("큰 표: 칸보다 넓을 때만 '열 N개 중 M개 보임' 안내·초점·가장자리 흐림(data-edge)이 켜지고, 안 넘치면 숨는다", () => {
  const card = cardOf({ tables: [{ title: "표", columns: Array.from({ length: 70 }, (_, i) => `c${i}`), rows: rowsOf(2) }] });
  let observe;
  class RO { constructor(f) { observe = f; } observe() {} disconnect() {} }
  const box = view.drawCard(doc, card, { pick: {}, ResizeObserver: RO });
  const scroll = byClass(box, "hb-scroll")[0], hint = byClass(box, "hb-hint")[0];
  const table = scroll.children[0];
  assert.equal(hint.hidden, true, "그리기 전에는 안내 없음");
  const origin = 300; // 굴림 칸이 화면 왼쪽에서 떨어진 만큼(두 칸 배치) — 칸 기준으로 재야 맞다
  scroll.getBoundingClientRect = () => ({ left: origin });
  const place = () => table.children[0].children.forEach((c, i) => { c.getBoundingClientRect = () => ({ left: origin + i * 100 - scroll.scrollLeft, right: origin + i * 100 + 100 - scroll.scrollLeft }); });
  place();
  Object.assign(scroll, { clientWidth: 420, scrollWidth: 7000, scrollLeft: 0 });
  observe();
  assert.equal(hint.hidden, false);
  assert.equal(hint.textContent, "열 70개 중 4개 보임 — 옆으로 밀어 보세요");
  assert.equal(scroll.attrs["data-edge"], "r");
  assert.equal(scroll.tabIndex, 0);
  scroll.scrollLeft = 500;
  scroll.listeners.scroll();
  assert.match(hint.textContent, /70개 중 4개/);
  assert.equal(scroll.attrs["data-edge"], "lr");
  scroll.scrollLeft = 6580;
  scroll.listeners.scroll();
  assert.equal(scroll.attrs["data-edge"], "l");
  Object.assign(scroll, { scrollWidth: 400, scrollLeft: 0 });
  scroll.listeners.scroll();
  assert.equal(hint.hidden, true);
  assert.equal(scroll.attrs["data-edge"], undefined);
});

test("좁은 폭 목록: 단추로 접힌 채 시작하고 누르면 펼침이 바깥에 알려지며, 찾는 글을 치면 펼쳐진다", () => {
  const state = [];
  let handle;
  const res = { text: "x", selector: { validity: "complete", report: FX.report } };
  const [two] = view.drawResult(doc, res, { pick: { onNav: (o) => state.push(o), onDraw: (n, b, f) => { handle = f; } } });
  const col = two.children[0], toggle = col.children[0];
  assert.equal(col.className, "hb-nav-col", "접힌 채 시작");
  assert.equal(two.className, "hb-two", "두 칸은 목록을 펼쳤을 때만");
  assert.equal(toggle.attrs["aria-expanded"], "false");
  assert.match(toggle.textContent, /다른 카드 고르기 · 4개/);
  toggle.listeners.click();
  assert.equal(col.className, "hb-nav-col open");
  assert.equal(two.className, "hb-two open");
  toggle.listeners.click();
  assert.equal(col.className, "hb-nav-col");
  handle("scm");
  assert.equal(col.className, "hb-nav-col open", "찾는 글이 있으면 펼침");
  assert.deepEqual(state, [true, false, true]);
  const [open2] = view.drawResult(doc, res, { pick: { navOpen: true } });
  assert.equal(open2.children[0].className, "hb-nav-col open", "바깥이 펼침을 쥔다");
});

// ---- R0685: 간추린 카드(화면)와 전부 펼친 카드(인쇄) ----
test("간추린 카드: 수치 4줄·표 5줄·근거 한 줄·'자세히' 하나(설명·장점/단점·나머지 수치·표 설명·어긋난 값 상세)·머리에 어긋난 값 칩, 인쇄(pick 없음)는 전부 펼친다", () => {
  const facts = Array.from({ length: 6 }, (_, i) => ({ name: `수치${i}`, value: `${i}` }));
  const card = cardOf({ facts, tables: [{ title: "표", columns: ["a"], rows: rowsOf(8), note: "표 설명 글" }], refs: [{ book: "책A", where: "쪽", checked: false }, { book: "책B", where: "쪽", checked: true }, { book: "책C", where: "쪽", checked: false }] });
  const live = view.drawCard(doc, card, { pick: {} });
  assert.equal(byClass(live, "hb-fact").length, 6, "수치 6줄 중");
  const more = byClass(live, "hb-more-box");
  assert.equal(more.length, 1, "자세히 단추는 카드에 하나");
  assert.equal(more[0].tag, "details");
  assert.equal(more[0].open, false);
  assert.match(texts(live, "hb-more-box-sum")[0], /^자세히 · 설명 \d+단락 · 장점·단점·쓰는 곳 · 수치 2줄 더 · 표 설명 · 어긋난 값 1$/);
  const inside = (cls) => byClass(more[0], cls).length;
  assert.ok(inside("hb-body") >= 1 && inside("hb-lists") === 1 && inside("hb-conflicts") === 1 && inside("hb-note") >= 1, "접힌 안쪽: 설명·장점/단점·어긋난 값 상세·표 설명");
  assert.equal(byClass(more[0], "hb-fact").length, 2, "나머지 수치 2줄은 자세히 안 — 밖에는 처음 4줄");
  assert.equal(byClass(live, "hb-summary").length, 1, "요약은 늘 보임");
  assert.deepEqual(texts(live, "hb-conflict-chip"), ["어긋난 값 1"], "머리의 어긋난 값 칩");
  assert.ok(byClass(live, "hb-head")[0].children.includes(byClass(live, "hb-conflict-chip")[0]));
  assert.equal(byClass(live, "hb-more").length, 0 + 3, "표 5줄 뒤 3줄이 접힘 대상(hb-more 는 줄 이름)");
  const refs = byClass(live, "hb-refs")[0];
  assert.equal(refs.tag, "details");
  assert.equal(texts(refs, "hb-refs-sum")[0], "근거 3건 · 확인 전 2");
  assert.equal(byClass(refs, "hb-ol")[0].children.length, 3, "목록은 안쪽에 전부");
  // 어긋난 값 칩을 누르면 자세히가 펼쳐진다
  byClass(live, "hb-conflict-chip")[0].listeners.click();
  assert.equal(more[0].open, true);
  // 인쇄: 접힘 없이 전부, 옛 순서
  const print = view.drawCard(doc, card, {});
  assert.equal(byClass(print, "hb-more-box").length, 0);
  assert.equal(byClass(print, "hb-fact").length, 6);
  assert.equal(byClass(print, "hb-conflict-chip").length, 0);
  assert.equal(byClass(print, "hb-refs")[0].tag, "div");
  assert.equal(byClass(print, "hb-ol")[0].children.length, 3);
  assert.equal(all(print).filter((e) => e.tag === "tr").length, 1 + 8);
  assert.deepEqual(texts(print, "hb-note").filter((t) => t === "표 설명 글"), ["표 설명 글"]);
});

test("간추린 카드: 펼침(자세히·근거)은 바깥 Map 이 쥐어 다시 그려도 유지되고 바뀌면 알린다 · 숨길 것이 없으면 자세히가 없다", () => {
  const card = cardOf({});
  const opened = new Map();
  const live = view.drawCard(doc, card, { pick: {}, cardOpen: opened, onCard: (k, o) => opened.set(k, o) });
  const more = byClass(live, "hb-more-box")[0];
  more.open = true;
  more.listeners.toggle();
  assert.deepEqual([...opened], [[`${card.card.id}:more`, true]]);
  const again = view.drawCard(doc, card, { pick: {}, cardOpen: opened });
  assert.equal(byClass(again, "hb-more-box")[0].open, true);
  const bare = view.drawCard(doc, cardOf({ body: [], pros: [], cons: [], uses: [], facts: [], tables: [], conflicts: [], refs: [] }), { pick: {} });
  assert.equal(byClass(bare, "hb-more-box").length, 0);
  assert.equal(byClass(bare, "hb-refs").length, 0);
});

// ---- R0737 1a: 표 아래 '기호' 줄 ----
test("기호 줄: 견본 응답(구매품북)에서 symbolsLine 이 선정기 symbols_line 글(items symbols_N)과 한 글자도 다르지 않다", () => {
  const rep = MADE[0].report;
  const tables = rep.card.tables;
  const items = rep.items.filter((i) => /^symbols_\d+$/.test(i.key));
  assert.ok(items.length >= 1 && items.length === tables.filter((t) => Array.isArray(t.symbols) && t.symbols.length).length);
  items.forEach((it) => assert.equal(view.symbolsLine(tables[Number(it.key.slice(8)) - 1].symbols), it.value_text, it.key));
  // 모든 표에 대해(엔진 응답에서 items 번호는 표 순번이 아니라 기호 있는 표의 순번일 수 있어 글 집합으로도 본다)
  const lines = tables.map((t) => view.symbolsLine(t.symbols)).filter(Boolean);
  assert.deepEqual(lines.sort(), items.map((i) => i.value_text).sort());
});

test("기호 줄: 화면·인쇄 모두 표 바로 아래에 '기호' 줄 하나, [AI 제안] 은 따로 보이는 표지, 줄 글은 symbolsLine 과 같다", () => {
  for (const opts of [{ pick: {} }, {}]) {
    const box = view.drawCard(doc, MADE[0].report, opts);
    const t = byClass(box, "hb-table")[0];
    const p = byClass(t, "hb-sym");
    assert.equal(p.length, 1);
    assert.equal(p[0].tag, "p");
    const sym = MADE[0].report.card.tables[0].symbols;
    assert.equal(p[0].textContent, `기호 ${view.symbolsLine(sym)}`);
    assert.equal(byClass(p[0], "hb-ai").length, sym.filter((e) => e.ai).length, "[AI 제안] 개수");
    assert.ok(byClass(p[0], "hb-ai").every((e) => e.textContent === "[AI 제안]"));
    // 표(스크롤 칸) 뒤, 접는 단추 앞
    const kids = t.children, iScroll = kids.findIndex((k) => String(k.className).includes("hb-scroll"));
    assert.ok(kids.indexOf(p[0]) > iScroll);
    const fold = kids.findIndex((k) => k.className === "hb-fold");
    if (fold >= 0) assert.ok(kids.indexOf(p[0]) < fold);
  }
});

test("기호 줄: 기호 없는 표('*')는 그 사실을 적고, symbols 없거나 비거나 모양이 틀린 옛 카드는 예전과 똑같이(줄 없음)", () => {
  const tbl = { title: "표", columns: ["a", "b"], rows: [["1", "2"]] };
  const drawn = (t) => view.drawCard(doc, cardOf({ tables: [t] }), { pick: {} });
  assert.deepEqual(texts(drawn({ ...tbl, symbols: [{ col: "*", sym: "", name: "" }] }), "hb-sym"), ["기호 기호 없음 — 열 이름 그대로 읽는다"]);
  assert.equal(view.symbolsLine([{ col: "*" }]), "기호 없음 — 열 이름 그대로 읽는다");
  for (const symbols of [undefined, null, [], "d", [null, 3, "x"], {}]) {
    const box = drawn({ ...tbl, symbols });
    assert.equal(byClass(box, "hb-sym").length, 0, JSON.stringify(symbols));
  }
  // 옛 카드 그림이 symbols 를 더하지 않은 것과 같다: 표 안 노드 수·class 가 같다
  const sig = (b) => all(b).map((n) => `${n.tag}.${n.className}`).join("|");
  assert.equal(sig(drawn({ ...tbl, symbols: [] })), sig(drawn(tbl)));
  assert.equal(view.symbolsLine(undefined), "");
  // 단위·이름·AI 꼴
  assert.equal(view.symbolsLine([{ col: "d", sym: "d", name: "안지름", unit: "mm", ai: true }, { col: "T", sym: "T", name: "폭" }, { col: "x", sym: "", name: "이름만" }]), "d 안지름 (mm) [AI 제안] · T 폭 · 이름만");
});

test("기호 줄: 쓴 줄로 접힌 표(.gated)에서는 표와 함께 접히고(화면 CSS), 인쇄 CSS 에도 줄 규칙이 있다", () => {
  const css = fs.readFileSync(path.join(__dirname, "../web/app.css"), "utf8");
  assert.match(css, /\.hb-table\.gated > :is\([^)]*\.hb-sym[^)]*\) \{ display: none; \}/);
  const pcss = fs.readFileSync(path.join(__dirname, "../web/print.css"), "utf8");
  assert.match(pcss, /\.hb-sym\b/);
});
