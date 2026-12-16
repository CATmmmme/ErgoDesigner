// 셀렉터 영역 쓴 줄 표시·선정 이유(R0685 3차) 시험: 카드 표 줄 표시·해제 op(스냅숏 꼴)·강조 유지·접힘·값 다름·이유 입력·계산 도구·인쇄·앱 연결.
// 실행: node --test crates/pad-app/tests/selector_evidence.test.js
const fs = require("node:fs");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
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


const cardOf = (tables, extra = {}) => ({ items: [], card: { id: "c1", title: "카드 하나", group: "그룹", tables, ...extra } });
const rowsOf = (n) => Array.from({ length: n }, (_, i) => [`k${i}`, `v${i}`]);
const T = (title, n = 12, cols = ["이름", "값"]) => ({ title, columns: cols, rows: rowsOf(n) });
const trs = (n) => all(n).filter((e) => e.tag === "tr");
const rowsMarked = (n) => trs(n).filter((e) => e.className.split(" ").includes("hb-marked"));
const sent = [];
const ev = (used = [], extra = {}) => ({ used, reason: "", onUsed: (u) => sent.push(["used", u]), onReason: (t) => sent.push(["reason", t]), onDraft: () => {}, ...extra });
const entry = (table, table_index, row, cells, columns = ["이름", "값"]) => ({ table, table_index, row, columns, cells });
const live = (card, evidence, extra = {}) => view.drawCard(doc, card, { pick: {}, evidence, ...extra });

test("줄 표시: 체크 상자(또는 줄 누름)가 쓴 줄 스냅숏(표 제목·순번·줄 번호·열 이름·칸 값)을 담은 목록을 보내고, 표시된 줄은 강조된다", () => {
  sent.length = 0;
  const card = cardOf([T("표 A", 3), T("표 B", 3)]);
  const box = live(card, ev());
  const cbs = all(box).filter((e) => e.className === "hb-mark");
  assert.equal(cbs.length, 6);
  assert.ok(cbs[0].attrs["aria-label"].includes("쓴 줄로 표시"));
  cbs[4].checked = true;
  cbs[4].listeners.change();
  assert.deepEqual(sent, [["used", [entry("표 B", 1, 1, ["k1", "v1"])]]]);
  // 줄 자체를 눌러도 같다
  sent.length = 0;
  trs(box).find((t) => t.className.includes("hb-pickable")).listeners.click({ target: null });
  assert.deepEqual(sent[0][1], [entry("표 A", 0, 0, ["k0", "v0"])]);
  // 이미 쓴 줄을 다시 누르면 그 항목만 빠진 목록
  sent.length = 0;
  const used = [entry("표 A", 0, 2, ["k2", "v2"]), entry("표 B", 1, 1, ["k1", "v1"])];
  const again = live(card, ev(used));
  assert.equal(rowsMarked(again).length, 2);
  const marked = all(again).filter((e) => e.className === "hb-mark" && e.checked);
  assert.equal(marked.length, 2);
  marked[0].checked = false;
  marked[0].listeners.change();
  assert.deepEqual(sent, [["used", [used[1]]]]);
});

test("줄 표시: 다시 그려도 강조 유지 · 접힌 표(5줄 밖)에서도 표시된 줄은 보인다 · 쓴 줄이 있는 표는 한 줄로 접힌다", () => {
  const card = cardOf([T("긴 표", 30), T("다른 표", 8)]);
  const used = [entry("긴 표", 0, 20, ["k20", "v20"])];
  const open = new Map();
  const box = live(card, ev(used), { tablesOpen: open, onTable: (k, o) => open.set(k, o) });
  const [t0, t1] = byClass(box, "hb-table");
  assert.ok(t0.className.split(" ").includes("gated"), "쓴 줄이 있는 표는 접힘");
  assert.ok(!t1.className.split(" ").includes("gated"), "쓴 줄 없는 표는 그대로");
  const gate = byClass(t0, "hb-gate")[0];
  assert.equal(gate.textContent, "전체 30줄 · 쓴 줄 1 — 표 펼치기");
  assert.equal(byClass(t1, "hb-gate").length, 0);
  const hidden0 = trs(t0).filter((e) => e.className.split(" ").includes("hb-more"));
  assert.equal(hidden0.length, 24, "30줄 중 5줄 밖 25줄에서 쓴 줄 하나는 접히지 않는다");
  assert.ok(rowsMarked(t0).length === 1 && !rowsMarked(t0)[0].className.includes("hb-more"));
  gate.listeners.click();
  assert.ok(!t0.className.split(" ").includes("gated"));
  assert.equal(gate.textContent, "표 접기");
  assert.deepEqual([...open], [["c1#0!", true]]);
  const redo = live(card, ev(used), { tablesOpen: open });
  assert.ok(!byClass(redo, "hb-table")[0].className.split(" ").includes("gated"), "펼침은 바깥이 쥐어 다시 그려도 유지");
  assert.equal(rowsMarked(redo).length, 1, "강조도 유지");
});

test("줄 표시: 쓴 줄이 없는 카드에는 안내 한 줄이 표 위에 있고 쓴 줄이 생기면 사라진다", () => {
  const card = cardOf([T("표", 3)]);
  assert.deepEqual(texts(live(card, ev()), "hb-markhint"), ["쓴 줄을 누르면 근거로 남습니다"]);
  assert.deepEqual(texts(live(card, ev([entry("표", 0, 0, ["k0", "v0"])])), "hb-markhint"), []);
  assert.deepEqual(texts(view.drawCard(doc, card, { evidence: ev() }), "hb-markhint"), [], "인쇄에는 없다");
  assert.deepEqual(texts(live(cardOf([]), ev()), "hb-markhint"), [], "표가 없으면 안내도 없다");
});

test("쓴 값: 카드 머리 바로 아래(그림·요약 앞)에 표 제목·열 이름·줄, 줄마다 빼기 단추 — 빼면 그 항목만 뺀 목록", () => {
  sent.length = 0;
  const used = [entry("표 A", 0, 2, ["k2", "v2"]), entry("표 A", 0, 0, ["k0", "v0"]), entry("표 B", 1, 1, ["k1", "v1"])];
  const card = cardOf([T("표 A", 3), T("표 B", 3)], { summary: "요약 글", figure_svg: null });
  const box = live(card, ev(used));
  const kids = box.children.map((c) => c.className.split(" ")[0]);
  assert.ok(kids.indexOf("hb-used") === kids.indexOf("hb-head") + 1, "머리 바로 아래");
  assert.ok(kids.indexOf("hb-used") < kids.indexOf("hb-rest"), "요약은 접힘 상자 안이고 그 상자는 쓴 값 뒤");
  const usedBox = byClass(box, "hb-used")[0];
  assert.deepEqual(texts(usedBox, "hb-used-title"), ["표 A", "표 B"]);
  const first = byClass(usedBox, "hb-used-group")[0];
  assert.deepEqual(all(first).filter((e) => e.tag === "th" && e.className !== "hb-pick-h").map((e) => e.textContent), ["이름", "값"]);
  assert.deepEqual(trs(first).slice(1).map((r) => all(r).filter((e) => e.tag === "td" && e.className !== "hb-pick").map((e) => e.textContent)), [["k0", "v0"], ["k2", "v2"]], "줄 번호순");
  const xs = byClass(usedBox, "hb-x");
  assert.equal(xs.length, 3);
  xs[0].listeners.click();
  assert.deepEqual(sent, [["used", [used[0], used[2]]]]);
  assert.equal(byClass(box, "hb-stale-line").length, 0, "값이 같으면 경고 없음");
});

test("쓴 값: 팩의 지금 값과 다르면(값 바뀜·줄 없음·표 없음) '확인 필요' 칩, 값을 조용히 바꾸지 않는다(스냅숏 그대로)", () => {
  const card = cardOf([T("표 A", 3), T("", 2)]);
  const used = [
    entry("표 A", 0, 1, ["k1", "옛값"]), // 값 바뀜
    entry("표 A", 0, 7, ["k9", "v9"]), // 줄 없음
    entry("없는 표", 5, 0, ["a", "b"]), // 표 없음
    entry("", 1, 1, ["k1", "v1"]), // 제목 없는 표는 순번으로 — 있음
    entry("표 A", 0, 0, ["k0", "v0"]), // 있음
    entry("표 A", 3, 2, ["k2", "v2"]), // 순번이 틀려도 제목으로 찾고 줄도 있음
  ];
  const box = live(card, ev(used));
  const lines = texts(box, "hb-stale-line");
  assert.equal(lines.length, 3);
  assert.ok(lines.every((l) => l.startsWith("확인 필요 — 팩의 지금 값과 다릅니다")));
  assert.deepEqual(lines.map((l) => l.replace(/^확인 필요 — 팩의 지금 값과 다릅니다 /, "")), ["2번째 줄(k1)", "8번째 줄(k9)", "1번째 줄(a)"]);
  const stale = trs(box).filter((r) => r.className.includes("hb-stale"));
  assert.deepEqual(stale.map((r) => all(r).filter((e) => e.tag === "td" && e.className !== "hb-pick").map((e) => e.textContent)), [["k1", "옛값"], ["k9", "v9"], ["a", "b"]], "저장된 값 그대로");
  assert.ok(![...all(box)].some((e) => /지금 값으로 바꾸기/.test(e.textContent)), "바꾸기 단추 없음");
  assert.equal(rowsMarked(box).filter((r) => r.className.includes("hb-pickable")).length, 3, "지금 표에서 찾은 줄(순번·제목 찾기 포함)만 표에 강조");
});

test("선정 이유: 입력 칸(자리표시 글) — blur·Enter 에서 한 번만 op, 치는 동안은 초안 알림, 같은 글이면 op 없음", () => {
  sent.length = 0;
  const drafts = [];
  const card = cardOf([T("표", 3)]);
  const box = live(card, ev([], { reason: "처음", onDraft: (t) => drafts.push(t) }));
  const input = byClass(box, "hb-reason-in")[0];
  assert.equal(input.placeholder, "왜 이 값을 골랐는지 한 줄");
  assert.equal(input.value, "처음");
  assert.equal(input.attrs["aria-label"], "선정 이유");
  input.value = "내구 수명 때문에 골랐다";
  input.listeners.input();
  assert.deepEqual(drafts, ["내구 수명 때문에 골랐다"]);
  let prevented = 0;
  input.listeners.keydown({ key: "Enter", preventDefault: () => { prevented += 1; } });
  input.listeners.blur();
  assert.deepEqual(sent, [["reason", "내구 수명 때문에 골랐다"]], "Enter 뒤 blur 가 와도 한 번");
  assert.equal(prevented, 1);
  sent.length = 0;
  input.value = "내구 수명 때문에 골랐다";
  const other = byClass(live(card, ev([], { reason: "같음" })), "hb-reason-in")[0];
  other.value = "같음 ";
  other.listeners.blur();
  assert.deepEqual(sent, [], "공백만 다른 같은 글은 보내지 않는다");
  const drafted = byClass(live(card, ev([], { reason: "저장", draft: "치던 글" })), "hb-reason-in")[0];
  assert.equal(drafted.value, "치던 글", "다시 그려도 치던 글을 잃지 않는다");
});

test("선정 이유 입력 칸: 한글 조합 중 Enter(isComposing·keyCode 229)는 저장 op 를 보내지 않는다", () => {
  sent.length = 0;
  const card = cardOf([T("표", 3)]);
  const input = byClass(live(card, ev([], { reason: "처음" })), "hb-reason-in")[0];
  input.value = "조합 중인 글";
  let prevented = 0;
  for (const init of [{ isComposing: true }, { keyCode: 229 }]) input.listeners.keydown({ key: "Enter", preventDefault: () => { prevented += 1; }, ...init });
  assert.deepEqual(sent, []);
  assert.equal(prevented, 0);
  input.listeners.keydown({ key: "Enter", preventDefault: () => { prevented += 1; } });
  assert.deepEqual(sent, [["reason", "조합 중인 글"]], "조합 아닌 Enter 는 그대로 저장");
});

test("계산 도구 영역: 결론 아래에 같은 선정 이유 입력, 인쇄는 글만(없으면 줄 없음)", () => {
  sent.length = 0;
  const result = { text: "t", selector: { validity: "complete", verdict: "pass", verdict_label: "통과", verdict_color: "ok", complete: true, report: { headline: "h", big_number: { label: "수명", text: "5000 h", color: "ok" }, items: [{ key: "a", name: "a", status: "pass", value_text: "1" }], notes: [] } } };
  const parts = view.drawResult(doc, result, { more: { open: false }, pick: {}, evidence: ev([], { reason: "" }) });
  const kinds = parts.map((p) => p.className.split(" ")[0]);
  assert.deepEqual(kinds.slice(0, 2), ["sel-kpis", "hb-reason-field"], "결론 바로 아래");
  byClass(parts[1], "hb-reason-in")[0].value = "카탈로그 권장";
  byClass(parts[1], "hb-reason-in")[0].listeners.blur();
  assert.deepEqual(sent, [["reason", "카탈로그 권장"]]);
  const printed = view.drawResult(doc, result, { evidence: { used: [], reason: "카탈로그 권장" } });
  assert.deepEqual(printed.filter((p) => p.className === "hb-reason").map((p) => p.textContent), ["선정 이유: 카탈로그 권장"]);
  assert.equal(view.drawResult(doc, result, { evidence: { used: [], reason: "" } }).filter((p) => p.className === "hb-reason").length, 0);
  assert.equal(all(printed[0]).filter((e) => e.tag === "input").length + printed.flatMap((p) => all(p)).filter((e) => e.tag === "input").length, 0, "인쇄에 입력 칸 없음");
});

test("인쇄: 선정 이유·쓴 값이 카드 머리 아래에, 쓴 줄 있는 표는 '전체 N줄 가운데 쓴 줄 M줄만 옮겼습니다', 없는 표는 전부, 입력·단추·체크 상자 없음", () => {
  const card = cardOf([T("표 A", 12), T("표 B", 4)], { summary: "요약" });
  const used = [entry("표 A", 0, 3, ["k3", "v3"]), entry("표 A", 0, 4, ["k4", "v4"]), entry("표 A", 0, 9, ["k9", "다름"])];
  const box = view.drawCard(doc, card, { evidence: { used, reason: "이 이유" } });
  const kids = box.children.map((c) => c.className.split(" ")[0]);
  assert.deepEqual(kids.slice(0, 4), ["hb-head", "hb-used", "hb-reason", "hb-summary"]);
  assert.deepEqual(texts(box, "hb-reason"), ["선정 이유: 이 이유"]);
  assert.deepEqual(texts(box, "hb-subset"), ["전체 12줄 가운데 쓴 줄 3줄만 옮겼습니다"]);
  const tabs = byClass(box, "hb-table");
  assert.equal(trs(tabs[0]).length, 0, "쓴 줄 있는 표는 전체를 다시 찍지 않는다");
  assert.equal(trs(tabs[1]).length, 1 + 4, "쓴 줄 없는 표는 전부");
  assert.equal(texts(box, "hb-stale-line").length, 1, "값이 다른 줄은 인쇄에도 표시");
  assert.equal(all(box).filter((e) => e.tag === "input" || e.tag === "button").length, 0);
  assert.equal(byClass(box, "hb-gate").length, 0);
  const none = view.drawCard(doc, card, { evidence: { used: [], reason: "" } });
  assert.deepEqual([byClass(none, "hb-used").length, byClass(none, "hb-reason").length, byClass(none, "hb-subset").length], [0, 0, 0]);
});

test("모양이 틀린 쓴 줄·이유는 건너뛴다(null·문자열·칸 없음), 같은 줄 두 번은 한 번", () => {
  const card = cardOf([T("표", 3)]);
  const good = entry("표", 0, 1, ["k1", "v1"]);
  const box = live(card, ev([null, "x", { cells: 3 }, good, { ...good }], { reason: {} }));
  assert.equal(trs(byClass(box, "hb-used")[0]).length, 2);
  assert.equal(byClass(box, "hb-reason-in")[0].value, "");
});

test("열 하나 표(글 줄 표)는 hb-one 으로 줄바꿈하고 옆 굴림 안내를 달지 않는다, 열 둘 이상은 그대로", () => {
  const one = live(cardOf([{ title: "절", columns: ["내용"], rows: [["긴 문장"]] }, T("둘", 2)]), ev());
  const [a, b] = byClass(one, "hb-scroll");
  assert.ok(a.className.split(" ").includes("hb-one") && !a.attrs.role, "열 하나: 굴림 감시 없음");
  assert.ok(!b.className.split(" ").includes("hb-one") && b.attrs.role === "region", "열 둘: 지금 그대로");
});

test("표 note 가 '원본 값 확인 필요' 로 시작하면 자세히에 접지 않고 표 아래에 보인다(쓴 줄로 접힌 표·인쇄 포함), 다른 note 는 자세히 안", () => {
  const WARN = "원본 값 확인 필요 — 쪽 번호 어긋남";
  const card = cardOf([{ ...T("경고 표", 3), note: WARN }, { ...T("보통 표", 3), note: "그냥 설명" }]);
  const box = live(card, ev([entry("경고 표", 0, 1, ["k1", "v1"])]));
  const tabs = byClass(box, "hb-table");
  assert.deepEqual(texts(tabs[0], "hb-note"), [WARN]);
  assert.ok(byClass(tabs[0], "hb-note")[0].className.includes("hb-note-warn"));
  assert.ok(tabs[0].className.split(" ").includes("gated"), "접힌 표에도 글은 남는다(CSS 가 note 는 숨기지 않음)");
  assert.deepEqual(texts(tabs[1], "hb-note"), [], "보통 note 는 표 아래에 없고");
  assert.deepEqual(texts(byClass(box, "hb-more-box")[0], "hb-note"), ["그냥 설명"], "자세히 안에 있다");
  const printed = view.drawCard(doc, card, { evidence: { used: [entry("경고 표", 0, 1, ["k1", "v1"])], reason: "" } });
  assert.deepEqual(texts(byClass(printed, "hb-table")[0], "hb-note"), [WARN], "갈음 줄 표에서도 경고는 찍힌다");
  assert.deepEqual(texts(byClass(printed, "hb-table")[1], "hb-note"), ["그냥 설명"]);
});

test("같은 표 note 되풀이(R0685 뒤이음 2): 화면은 첫 표만 온전하고 뒤 표는 짧은 표시(경고 색 유지), 다른 글·인쇄는 표마다 온전히", () => {
  const WARN = "원본 값 확인 필요 — 쪽 번호 어긋남", WARN2 = "원본 값 확인 필요 — 다른 까닭", PLAIN = "그냥 설명";
  const mk = (note) => ({ ...T("표", 3), note });
  const card = cardOf([mk(WARN), mk(WARN), mk(WARN2), mk(WARN), mk(PLAIN), mk(PLAIN)]);
  const box = live(card, ev());
  const warn = byClass(box, "hb-note-warn");
  assert.deepEqual(warn.map((n) => n.textContent), [WARN, "위 표와 같은 주의", WARN2, "위 표와 같은 주의"]);
  assert.deepEqual(warn.map((n) => n.className.split(" ").includes("hb-note-same")), [false, true, false, true]);
  assert.deepEqual(texts(byClass(box, "hb-more-box")[0], "hb-note"), [PLAIN, "위 표와 같은 설명"], "보통 note 도 자세히 안에서 되풀이만 줄인다");
  const again = live(card, ev()); // 다시 그리면 처음부터 센다
  assert.deepEqual(texts(again, "hb-note-warn")[0], WARN);
  const printed = view.drawCard(doc, card, {});
  assert.deepEqual(texts(printed, "hb-note"), [WARN, WARN, WARN2, WARN, PLAIN, PLAIN], "인쇄·내보내기는 표마다 그대로");
  const kept = view.drawCard(doc, card, { evidence: { used: [entry("표", 0, 1, ["k1", "v1"])], reason: "" } });
  assert.ok(!texts(kept, "hb-note").some((t) => t.startsWith("위 표와")), "쓴 줄이 있는 인쇄 표도 줄이지 않는다");
});

test("카드 그림: viewBox 가 있으면 비율대로 줄어들게 두고, 없으면 hb-svg-fixed(그림 칸 안에서만 굴림)", () => {
  const svg = (attrs) => `<svg xmlns="http://www.w3.org/2000/svg" ${attrs}><rect x="1" y="1" width="5" height="5"/></svg>`;
  const cls = (text) => view.sanitizeSvg(doc, text, "그림", FakeParser).attrs.class;
  assert.equal(cls(svg('viewBox="0 0 480 320"')), "mf-svg hb-svg");
  assert.equal(cls(svg('width="480" height="320"')), "mf-svg hb-svg hb-svg-fixed");
});

test("입력 오류 결과(ok:false → {error, code})는 머리띠에 '오류' 칩만 — '지원 안 함' 은 엔진이 verdict unsupported 로 답한 때만(linear_bush 온도 -300)", () => {
  const msg = "LM 20: 이 조건은 계산하지 못했습니다 - 사용 온도 -300.0℃ 는 절대영도(-273.15℃) 아래라 입력할 수 없습니다";
  const band = view.drawBand(doc, { id: "linear_bush", title: "리니어 부시", status: "검증 완료" }, "linear_bush", { error: msg, code: "calc_rejected", origin: "r1" });
  const chips = all(band).filter((e) => String(e.className).startsWith("chip")).map((e) => e.textContent);
  assert.deepEqual(chips, ["오류"]);
  assert.ok(!band.textContent.includes("지원 안 함") && band.textContent.includes("절대영도"));
});

// ---- 앱 연결(가짜 엔진): 줄 누름 → set_selector_evidence → view 반영 → 다시 그림 ----
const source = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const a = source.indexOf("const SRC =");
const b = source.indexOf('test("저장 대화상자', a);
const { boot, summary, update, settle } = new Function("fs", "path", "vm", "__dirname", `${source.slice(a, b)}\nreturn { boot, summary, update, settle };`)(fs, path, vm, __dirname);
const TOOL = { id: "matbook", title: "재료북", maker: "교재", status: "검증 완료", inputs: [{ key: "card", kind: "chips", label: "카드", unit: "", value: "c1", options: [{ value: "c1", label: "c1" }, { value: "c2", label: "c2" }] }] };
const cardReport = () => ({ headline: "h", notes: [], items: [{ key: "match_c1", note: "묶음", value_text: "첫째" }, { key: "match_c2", note: "묶음", value_text: "둘째" }], card: { id: "c1", title: "카드 하나", group: "그룹", summary: "요약", tables: [T("긴 표", 30)] } });
const cardResult = () => ({ text: "h", selector: { validity: "complete", verdict: "info", verdict_label: "참고", verdict_color: "info", complete: true, report: cardReport() } });
const region = (extra = {}) => ({ section: "s", id: "r1", kind: "selector", selector: { tool_id: "matbook", inputs: [{ pin: "card", text: '"c1"' }], options: {}, selection: null, pins: {}, used: [], reason: "", ...extra } });
const walkAll = (el, out = []) => (out.push(el), (el.children || []).forEach((c) => walkAll(c, out)), out);
const cls = (el, c) => walkAll(el).filter((e) => String(e.className).split(" ").includes(c));

// 가짜 엔진: 증빙 op 를 받아 영역 뷰의 used·reason 을 바꿔 돌려준다(저장 쪽 규칙 — 빠진 키는 유지, 카드가 바뀌면 used 비움 — 은 Rust 시험이 지킨다).
function fakeEngine() {
  const state = { used: [], reason: "" };
  return {
    state,
    rpc: {
      selector_tools: () => [TOOL],
      doc_apply: ({ op }) => {
        if (op.op === "set_selector_evidence") {
          if ("used" in op) state.used = op.used;
          if ("reason" in op) state.reason = op.reason;
        }
        return update(["r1"], { changed: [region({ used: state.used, reason: state.reason })], results: {} });
      },
    },
  };
}

test("앱: 줄을 누르면 set_selector_evidence 한 번(스냅숏), 응답이 오면 강조된 채 다시 그려지고 다시 누르면 빠진다", async () => {
  const eng = fakeEngine();
  const app = boot({ rpc: eng.rpc });
  await settle();
  app.show(summary("d1", null, [region()], { results: { r1: cardResult() } }));
  let row = app.row("r1");
  assert.deepEqual(cls(row.selRes, "hb-markhint").map((e) => e.textContent), ["쓴 줄을 누르면 근거로 남습니다"]);
  const cb = cls(row.selRes, "hb-mark")[7];
  cb.checked = true;
  cb.listeners.change();
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args), [{ id: "d1", op: { op: "set_selector_evidence", region: "r1", used: [{ table: "긴 표", table_index: 0, row: 7, columns: ["이름", "값"], cells: ["k7", "v7"] }] } }]);
  row = app.row("r1");
  assert.equal(cls(row.selRes, "hb-marked").length, 1, "응답 뒤 강조 유지");
  assert.equal(cls(row.selRes, "hb-markhint").length, 0, "안내는 사라짐");
  assert.equal(cls(row.selRes, "hb-used").length, 1);
  assert.equal(row.evUsed, null, "답이 오면 보낸 값 보관은 비움");
  assert.ok(cls(row.selRes, "hb-table")[0].className.includes("gated"));
  cls(row.selRes, "hb-x")[0].listeners.click();
  await settle();
  assert.deepEqual(app.cmds("doc_apply").at(-1).args.op, { op: "set_selector_evidence", region: "r1", used: [] });
  assert.equal(cls(app.row("r1").selRes, "hb-used").length, 0);
});

test("앱: 연달아 누르면 앞서 보낸 목록 위에 쌓이고(마지막 목록이 둘), 선정 이유는 used 키 없이 reason 만 보낸다", async () => {
  const eng = fakeEngine();
  const app = boot({ rpc: eng.rpc });
  await settle();
  app.show(summary("d1", null, [region()], { results: { r1: cardResult() } }));
  const boxes = cls(app.row("r1").selRes, "hb-mark");
  boxes[1].checked = true;
  boxes[1].listeners.change();
  const second = cls(app.row("r1").selRes, "hb-mark")[3]; // 첫 누름이 낙관적으로 다시 그린 상자 — 응답 전에 둘째
  second.checked = true;
  second.listeners.change();
  await settle();
  const ops = app.cmds("doc_apply").map((c) => c.args.op);
  assert.deepEqual(ops.at(-1).used.map((u) => u.row), [1, 3]);
  const input = cls(app.row("r1").selRes, "hb-reason-in")[0];
  input.value = "이유 글";
  input.listeners.input();
  input.listeners.blur();
  await settle();
  assert.deepEqual(app.cmds("doc_apply").at(-1).args.op, { op: "set_selector_evidence", region: "r1", reason: "이유 글" });
  assert.equal(cls(app.row("r1").selRes, "hb-reason-in")[0].value, "이유 글");
  assert.equal(app.row("r1").evReason, null);
});

test("앱: 카드를 바꿔 Rust 가 쓴 값을 비운 응답이 오면 쓴 값은 사라지고 선정 이유는 남는다", async () => {
  const used = [entry("긴 표", 0, 2, ["k2", "v2"])];
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: () => update(["r1"], { changed: [region({ used: [], reason: "남음" })], results: { r1: cardResult() } }) } });
  await settle();
  app.show(summary("d1", null, [region({ used, reason: "남음" })], { results: { r1: cardResult() } }));
  assert.equal(cls(app.row("r1").selRes, "hb-used").length, 1);
  assert.equal(cls(app.row("r1").selRes, "hb-reason-in")[0].value, "남음");
  cls(app.row("r1").selRes, "hb-pick-item").find((x) => x.dataset.card === "c2").listeners.click();
  await settle();
  await settle();
  assert.equal(app.cmds("doc_apply")[0].args.op.op, "set_selector", "카드를 바꾸는 확정 하나");
  assert.equal(cls(app.row("r1").selRes, "hb-used").length, 0);
  assert.equal(cls(app.row("r1").selRes, "hb-reason-in")[0].value, "남음");
});

test("앱: 보내기가 실패하면(1000줄 초과 등) 보관한 값을 버리고 저장된 값으로 되돌려 그린다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: () => new Error("쓴 줄이 1000줄을 넘습니다") } });
  await settle();
  app.show(summary("d1", null, [region()], { results: { r1: cardResult() } }));
  cls(app.row("r1").selRes, "hb-mark")[0].listeners.change();
  await settle();
  await settle();
  assert.equal(app.row("r1").evUsed, null);
  assert.equal(cls(app.row("r1").selRes, "hb-used").length, 0, "저장 안 된 줄은 화면에서도 빠진다");
});

// ---- '고른 것만 보기'(쓴 줄이 있는 카드의 화면 접힘) ----
const REST_WARN = "원본 값 확인 필요 — 쪽 번호 어긋남";
const restCard = () => cardOf([{ ...T("경고 표", 3), note: REST_WARN }, T("보통 표", 3)], { summary: "요약 글", reason: undefined });
const restBtn = (box) => byClass(box, "hb-rest-btn")[0];
const restBox = (box) => byClass(box, "hb-rest")[0];
const collapsed = (box) => restBox(box).className.split(" ").includes("collapsed");
const usedOne = () => [entry("경고 표", 0, 1, ["k1", "v1"])];

test("고른 것만 보기: 쓴 줄 있는 카드는 접힌 채 그려지고 쓴 값·선정 이유·근거 줄은 접힘 밖, 왕복하면 글·aria-expanded 가 바뀐다", () => {
  const card = restCard();
  card.card.refs = [{ book: "책", where: "p.1", checked: true }];
  const box = live(card, ev(usedOne(), { reason: "이 이유" }));
  const btn = restBtn(box), rest = restBox(box);
  assert.ok(collapsed(box));
  assert.equal(btn.textContent, "나머지 내용 보기 · 표 2개");
  assert.equal(btn.attrs["aria-expanded"], "false");
  assert.equal(btn.tag, "button");
  assert.ok(!all(rest).includes(byClass(box, "hb-used")[0]), "쓴 값은 접힘 밖");
  assert.ok(byClass(box, "hb-used").length === 1 && !all(rest).some((e) => e.className === "hb-used"));
  assert.ok(box.children.includes(byClass(box, "hb-refs")[0]) && !all(rest).some((e) => e.className === "hb-refs"), "근거 줄은 접힘 밖");
  assert.ok(!all(rest).some((e) => e.className === "hb-reason" || e.className.includes("hb-reason")), "이유는 접힘 밖");
  assert.ok(all(rest).some((e) => e.className === "hb-summary") && byClass(rest, "hb-table").length === 2, "요약·표는 접힘 안");
  btn.listeners.click();
  assert.ok(!collapsed(box));
  assert.equal(btn.textContent, "고른 것만 보기");
  assert.equal(btn.attrs["aria-expanded"], "true");
  btn.listeners.click();
  assert.ok(collapsed(box) && btn.attrs["aria-expanded"] === "false");
  // 경고 note 는 접힘 CSS 가 남기도록 표시된다(쓴 줄 있는 표만)
  const tabs = byClass(rest, "hb-table");
  assert.equal(tabs[0].dataset.keepnote, "1");
  assert.equal(tabs[1].dataset.keepnote, undefined);
});

test("고른 것만 보기: 펼침은 바깥 Map(cardOpen·onCard)에 쥐어 다시 그려도 이어지고, 쓴 줄 0개 카드엔 단추가 없다", () => {
  const open = new Map();
  const x = { cardOpen: open, onCard: (k, v) => open.set(k, v) };
  const card = restCard();
  const a = live(card, ev(usedOne()), x);
  restBtn(a).listeners.click();
  assert.equal(open.get("c1:used"), true);
  assert.ok(!collapsed(live(card, ev(usedOne()), x)), "다시 그려도 펼침");
  const none = live(card, ev([]), {});
  assert.equal(byClass(none, "hb-rest-btn").length, 0);
  assert.equal(byClass(none, "hb-rest").length, 0, "상자도 없다 — 지금과 같다");
  assert.equal(byClass(live(card, undefined, {}), "hb-rest-btn").length, 0, "증빙 없는 카드도 같다");
});

test("고른 것만 보기: 0→1 로 체크한 직후엔 펼친 채(체크 조작을 한 카드), 직접 접으면 접힌다", () => {
  const open = new Map();
  const x = { cardOpen: open, onCard: (k, v) => open.set(k, v) };
  const card = restCard();
  sent.length = 0;
  const first = live(card, ev([]), x);
  const cb = all(first).filter((e) => e.className === "hb-mark")[1];
  cb.checked = true;
  cb.listeners.change();
  assert.equal(sent.length, 1);
  const after = live(card, ev(sent[0][1]), x); // 앱이 새 목록으로 다시 그림
  assert.ok(!collapsed(after), "체크한 카드는 펼침");
  restBtn(after).listeners.click();
  assert.ok(collapsed(live(card, ev(sent[0][1]), x)));
  // 문서를 새로 열 때(Map 비어 있음)는 접힌 채
  assert.ok(collapsed(live(card, ev(sent[0][1]), { cardOpen: new Map() })));
});

test("고른 것만 보기: 인쇄(live 아님) 출력은 접힘 상자·단추 없이 그대로 전부", () => {
  const card = restCard();
  const printed = view.drawCard(doc, card, { evidence: { used: usedOne(), reason: "이유" } });
  assert.equal(byClass(printed, "hb-rest").length + byClass(printed, "hb-rest-btn").length, 0);
  assert.ok(byClass(printed, "hb-summary").length === 1 && byClass(printed, "hb-table").length === 2);
});
