// 팩 결과 설명 보이기·숨기기(R0749) 시험: 화면 그리기(selectorview)·인쇄 스냅숏 연결·설정 칸(packexplain)·앱 연결 글.
// 숨기는 것 넷 — [AI 제안] 표지·해석 / 가정 줄 / 출처·근거 / 계산 사유·풀이. 값·단위·판정(판정 못 함 포함)·주의는 남는다. 기본(보임)은 옛 그리기와 같다. 보고 notes 는 경고·판정 글만 남는다(결함 찾기 1회차).
// 형번·숫자는 지어낸 값이다(카탈로그 값 아님). Rust 쪽은 pad-file export/selector.rs·pad-app docexport_selector.rs·pad-cli export.rs 시험.
// 실행: node --test crates/pad-app/tests/explain_toggle.test.js
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");

const view = require("../web/selectorview.js");

class Node {
  constructor(tag, ns) { this.tag = tag; this.ns = ns; this.children = []; this.attrs = {}; this.className = ""; this.own = ""; this.dataset = {}; this.listeners = {}; this.style = {}; this.hidden = false; this.open = false; this.title = ""; }
  append(...xs) { this.children.push(...xs.map((x) => (typeof x === "string" ? Object.assign(new Node("#text"), { own: x }) : x))); }
  setAttribute(k, v) { this.attrs[k] = String(v); if (k === "class") this.className = String(v); }
  removeAttribute(k) { delete this.attrs[k]; }
  addEventListener(t, f) { this.listeners[t] = f; }
  replaceChildren(...xs) { this.children = []; this.append(...xs); }
  set textContent(v) { this.own = String(v); this.children = []; }
  get textContent() { return this.own + this.children.map((c) => c.textContent).join(""); }
}
const doc = { createElement: (t) => new Node(t), createElementNS: (ns, t) => new Node(t, ns), createTextNode: (t) => Object.assign(new Node("#text"), { own: t }) };
const all = (n, out = []) => (out.push(n), n.children.forEach((c) => all(c, out)), out);
const flat = (nodes) => (Array.isArray(nodes) ? nodes : [nodes]).filter(Boolean);
const text = (nodes) => flat(nodes).map((n) => n.textContent).join("\n");
const classes = (nodes, cls) => flat(nodes).flatMap((n) => all(n)).filter((e) => String(e.className).split(" ").includes(cls));
const dump = (n) => JSON.stringify(flat(n).map(function walk(x) { return { t: x.tag, c: x.className, o: x.own, a: x.attrs, ti: x.title, k: x.children.map(walk) }; }));

const AI = "해석[AI 제안]: 모멘트 이름 짝짓기를 가정했다.";
const ITEM = { key: "fs", name: "정적안전계수", note: "식 하나로 구한 풀이 메모", status: "pass", status_label: "통과", unit: "", value_state: "finite", value_text: "3.1", comparison: "ge", allowed_text: "1.5", source_refs: [{ formula_id: "가짜식-1", file: "fake.pdf", page: 3 }] };
const WAIT = { key: "life", name: "수명", status: "pending", status_label: "판정 못 함", unit: "km", value_state: "unavailable", value_text: "", source_refs: [] };
const REPORT = { items: [ITEM, WAIT], notes: ["풀이: 하중을 모멘트로 환산했다.", AI], cautions: ["주의: 입력 하나가 한계에 가깝다."], pending: ["대기: 수명 조건이 모자란다."] };
const result = (extra = {}) => ({ text: "적합", selector: { validity: "complete", verdict: "pass", complete: true, verdict_label: "적합", verdict_color: "ok", report: { ...REPORT, ...extra } } });
const COMPAT = { v: 1, from: "THK", to: "IKO", count: 1, notes: ["호환 = 레일 치수가 같음.", AI], items: [{ maker: "IKO", series: "XX", model: "XX 11", aliases: [], compared: [], others: [], error: null, result: { verdict: "ok", verdict_label: "적합", verdict_color: "ok", headline: "XX 11", items: [ITEM], notes: ["형번 메모 글"], cautions: ["형번 주의 글"] } }] };
const CANDS = { rows: [{ model: "XX 11", verdict: "ok", verdict_label: "적합", margin: 1.2, missing: [] }, { model: "XX 12", verdict: "none", verdict_label: "판정 못 함", missing: ["load"] }], partial: { given: ["a"], missing: { load: ["load"] }, assumed: [{ key: "Yd_mm", value: 0 }] } };

test("기본(보임)은 옛 그리기와 같다: 켠 상태·opts.explain=true 를 같게 그리고, 한 번 껐다 켜도 같다", () => {
  assert.equal(view.explainOn(), true);
  const base = dump(view.drawResult(doc, result({ compat: COMPAT, cand_list: CANDS }), {}));
  assert.equal(dump(view.drawResult(doc, result({ compat: COMPAT, cand_list: CANDS }), { explain: true })), base);
  view.setExplain(false);
  assert.notEqual(dump(view.drawResult(doc, result({ compat: COMPAT, cand_list: CANDS }), {})), base);
  view.setExplain(true);
  assert.equal(dump(view.drawResult(doc, result({ compat: COMPAT, cand_list: CANDS }), {})), base);
});

test("숨김: 항목 표의 출처 열·항목 메모·보고 notes 가 빠지고 값·단위·판정·주의·대기는 남는다", () => {
  const on = view.drawResult(doc, result(), { explain: true });
  const off = view.drawResult(doc, result(), { explain: false });
  assert.match(text(on), /출처/);
  assert.match(text(on), /풀이: 하중을 모멘트로/);
  assert.match(text(on), /AI 제안/);
  assert.doesNotMatch(text(off), /출처|풀이: 하중|AI 제안|모멘트 이름 짝짓기/);
  for (const keep of ["정적안전계수", "3.1", "통과", "1.5", "수명", "판정 못 함", "주의: 입력 하나가", "대기: 수명 조건이"]) assert.ok(text(off).includes(keep), `남아야 함: ${keep}`);
  assert.equal(classes(off, "sel-name").every((n) => !n.title), true, "항목 메모(풀이 글) 풍선도 뺀다");
  assert.ok(classes(on, "sel-name").some((n) => n.title));
  const heads = (n) => classes(n, "sel-item").length;
  assert.equal(heads(on), heads(off), "항목 줄 수는 같다");
});

test("숨김: 호환 형번 절은 근거·해석·형번 메모를 빼고 표·값·주의를 둔다 · 접힌 줄 글에서도 '해석[AI 제안] 포함' 이 빠진다", () => {
  const on = view.drawCompat(doc, { compat: COMPAT }, { calcOpen: true, explain: true });
  const off = view.drawCompat(doc, { compat: COMPAT }, { calcOpen: true, explain: false });
  assert.match(text(on), /AI 제안/);
  assert.match(text(on), /호환 = 레일 치수가 같음/);
  assert.match(text(on), /형번 메모 글/);
  assert.doesNotMatch(text(off), /AI 제안|호환 = 레일|형번 메모 글/);
  assert.ok(text(off).includes("형번 주의 글"), "주의는 남는다");
  assert.ok(text(off).includes("XX 11") && text(off).includes("3.1"));
  const folded = (o) => text(view.drawCompat(doc, {}, { state: () => ({ state: "idle" }), available: true, explain: o }));
  assert.match(folded(true), /해석\[AI 제안\] 포함/);
  assert.doesNotMatch(folded(false), /AI 제안/);
  assert.match(folded(false), /펼치면 계산합니다/);
});

test("숨김: 후보 목록은 가정 줄만 빼고 머리 줄·여유·판정 못 함·사유 칸은 그대로", () => {
  const on = view.drawCandidateList(doc, CANDS, { explain: true });
  const off = view.drawCandidateList(doc, CANDS, { explain: false });
  assert.equal(classes(on, "sel-cand-assumed").length, 1);
  assert.equal(classes(off, "sel-cand-assumed").length, 0);
  assert.equal(text(off), text(on).replace(classes(on, "sel-cand-assumed")[0].textContent, "").replace(/\n\n/, "\n"));
  assert.ok(text(off).includes("판정 못 함") && text(off).includes("여유 1.20") && text(off).includes("넣은 조건"));
});

const TABLE = { title: "표 A", columns: ["형번", "값"], rows: [["XX 11", "10"], ["XX 12", "20"]], marks: ["ok", "none"], mark_parts: [{ life: "ok" }, null], mark_notes: ["줄별 근거 한 줄", "다른 근거 한 줄"], symbols: [{ sym: "Fa", name: "축방향 힘", ai: true }, { sym: "Fb", name: "다른 힘", ai: false }] };
const BK = [{ key: "bk_a", name: "정적 하중", value_text: "12.5", unit: "kN" }, { key: "bk_none", name: "하중 없음", value_text: "넣지 않음", note: "사유 글이다" }, { key: "bk_basis", name: "근거", value_text: "계산 근거 글이다", note: "근거 보충 글" }];
const CARD = { items: BK, card: { id: "c1", title: "카드 하나", group: "그룹", tables: [TABLE], refs: [{ formula_id: "가짜식-1", file: "fake.pdf" }] } };

test("숨김: 카드의 [AI 제안] 표지·계산 근거·출처 목록은 빠지고 기호·값·판정 칩·줄별 근거(판정 못 함 사유)·표는 남는다", () => {
  for (const live of [false, true]) {
    const o = (explain) => ({ explain, ...(live ? { pick: {} } : {}) });
    const on = text(view.drawCard(doc, CARD, o(true)));
    const off = text(view.drawCard(doc, CARD, o(false)));
    for (const gone of ["AI 제안", "사유 글이다", "계산 근거 글이다", "근거 보충 글", "가짜식-1"]) {
      assert.doesNotMatch(off, new RegExp(gone), `숨김에서 빠져야 함(live=${live}): ${gone}`);
    }
    for (const keep of ["카드 하나", "XX 11", "XX 12", "Fa 축방향 힘", "Fb 다른 힘", "정적 하중 12.5 kN", "하중 없음 — 넣지 않음", "줄별 근거 한 줄", "다른 근거 한 줄"]) assert.ok(off.includes(keep), `남아야 함(live=${live}): ${keep}`); // 줄별 근거(mark_notes)는 '판정 못 함' 사유라 남긴다(결함 찾기 1회차 3)
    assert.match(on, /AI 제안/);
    assert.match(on, /줄별 근거 한 줄/);
    assert.match(on, /계산 근거/);
    assert.match(on, /사유 글이다/);
    assert.ok(classes(view.drawCard(doc, CARD, o(false)), "hb-judge").length === 2, "판정 칸 수는 같다");
  }
});

test("인쇄: print.js 는 스냅숏의 explain:false 일 때만 숨기고, 키가 없으면 보임(옛 스냅숏과 같다)", () => {
  const src = fs.readFileSync(path.join(__dirname, "../web/print.js"), "utf8");
  assert.match(src, /selView\.setExplain\(summary\.explain !== false\)/);
  assert.ok(src.indexOf("setExplain") < src.indexOf("render(", src.indexOf("setExplain")), "그리기 전에 정한다");
});

test("설정 칸(packexplain): 기본 보임·키 없음, 끄면 '0' 저장, 켜면 키 삭제, 듣개·selView 에 알린다", () => {
  const store = new Map();
  const win = { padSelView: view, localStorage: { getItem: (k) => (store.has(k) ? store.get(k) : null), setItem: (k, v) => store.set(k, String(v)), removeItem: (k) => store.delete(k) }, document: doc };
  const run = new Function("window", "localStorage", "document", fs.readFileSync(path.join(__dirname, "../web/packexplain.js"), "utf8"));
  run(win, win.localStorage, doc);
  const px = win.padExplain;
  assert.equal(px.KEY, "odyssey.pad.explain");
  assert.equal(px.on(), true);
  const seen = [];
  px.listen((on) => seen.push(on));
  px.set(false);
  assert.equal(store.get(px.KEY), "0");
  assert.equal(px.on(), false);
  assert.equal(view.explainOn(), false);
  px.set(true);
  assert.equal(store.has(px.KEY), false, "보임이 기본이라 키를 지운다(볼트 파일에도 지움으로 간다)");
  assert.equal(view.explainOn(), true);
  assert.deepEqual(seen, [false, true]);
  const row = px.row();
  assert.match(text(row), /선정기 팩 결과/);
  const box = all(row).find((e) => e.tag === "input");
  const visible = text(all(row).find((e) => String(e.className).includes("pe-line")));
  assert.equal(box.attrs["aria-label"].replace(/\s+/g, ""), visible.replace(/\s+/g, ""), "낭독 이름 = 화면 글(label-in-name)");
  assert.doesNotMatch(text(row), /기본은 보임/, "문장 끝은 서술형");
  assert.match(text(row), /눈 단추/, "다른 한 곳(영역 머리줄 눈 단추)을 알린다");
  assert.ok(all(row).some((e) => e.tag === "input" && e.attrs.type === "checkbox"));
});

test("앱 연결: 영역 머리 눈 단추·설정 줄·내보내기·인쇄 호출은 숨길 때만 explain:false 를 보낸다 · 볼트 설정 칸에 열쇠가 있다", () => {
  const app = fs.readFileSync(path.join(__dirname, "../web/app.js"), "utf8");
  assert.equal((app.match(/\.\.\.\(explainOn\(\) \? \{\} : \{ explain: false \}\)/g) || []).length, 2, "doc_export·doc_print_pdf");
  assert.match(app, /window\.padExplain\?\.row\(\)/);
  assert.match(app, /className === "explain"/);
  assert.match(app, /icon\(on \? "hidekw" : "explain"\)/, "눈 그림은 누르면 일어날 일(보이는 중 = 빗금 눈)");
  assert.match(app, /b\.title = EXPLAIN_TIP\[on\]/, "풍선 글이 상태를 따른다");
  assert.match(app, /setAttribute\("aria-label", row\.name \? `\$\{row\.name\} \$\{b\.title\}` : b\.title\)/, "낭독 이름도 같은 글(영역 이름 앞붙임은 nameRows 와 같다)");
  const idx = fs.readFileSync(path.join(__dirname, "../web/index.html"), "utf8");
  assert.ok(idx.indexOf("packexplain.js") > idx.indexOf("selectorview.js"));
  // 흰 목록은 나5(R0746)로 허브 core 한 곳에 있다 — 껍데기 vault_settings.rs 는 다시 내보내기만 한다
  const vs = fs.readFileSync(path.join(__dirname, "../../../../hub/crates/core/src/todosync/settingsarea.rs"), "utf8");
  assert.match(vs, /PAD_KEYS: &\[&str\] = &\[[^\]]*"odyssey\.pad\.explain"/);
});

// ---- 결함 찾기 1회차(R0749) ----
const SURVEY = JSON.parse(fs.readFileSync(path.join(__dirname, "../../pad-file/tests/fixtures/pack_notes_survey.json"), "utf8"));

test("경고 규칙: 선정기 pack-* notes 실제 문장 중 경고·판정 글은 모두 남고 사유 글은 모두 빠진다 · Rust 낱말 목록과 같다", () => {
  assert.ok(SURVEY.warn.length > 100 && SURVEY.reason.length > 100, "훑은 문장이 들어 있다");
  assert.deepEqual(SURVEY.warn.filter((t) => !view.isWarnNote(t)), [], "놓친 경고 글");
  assert.deepEqual(SURVEY.reason.filter((t) => view.isWarnNote(t)), [], "경고로 잘못 남는 사유 글");
  assert.equal(view.isWarnNote("판정 안 함: 허용 하중 [AI 제안]"), false, "[AI 제안] 해석 글은 늘 숨긴다");
  assert.equal(view.isWarnNote(42), false);
  const rs = fs.readFileSync(path.join(__dirname, "../../pad-file/src/export/selector.rs"), "utf8");
  const block = /const WARN_WORDS: &\[&str\] = &\[([\s\S]*?)\n\];/.exec(rs)[1];
  const rustWords = [...block.matchAll(/"((?:[^"\\]|\\.)*)"/g)].map((m) => JSON.parse(`"${m[1]}"`));
  assert.deepEqual(rustWords, view.WARN_WORDS, "JS·Rust 낱말 목록이 한 벌");
});

test("숨김: 보고 notes 는 경고·판정 글만 남아 주의 갈래로 접힘 밖에 나오고 사유·해석 글은 빠진다 · 보임은 그대로", () => {
  const warn = SURVEY.warn[0], warn2 = "위험 속도 판정 안 함: Nc 결과 또는 최고 회전수가 없다.";
  const notes = ["풀이: 하중을 모멘트로 환산했다.", warn, AI, warn2];
  const r = result({ notes });
  const off = text(view.drawNotes(doc, r, undefined, false));
  assert.ok(off.includes(warn) && off.includes(warn2) && off.includes("주의: 입력 하나가") && off.includes("대기: 수명 조건이"));
  assert.doesNotMatch(off, /풀이: 하중|AI 제안/);
  const li = (n) => classes(n, "n-caution").map((e) => e.textContent);
  assert.ok(li(view.drawNotes(doc, r, undefined, false)).includes(warn), "주의 갈래로 올려 그린다");
  const on = text(view.drawNotes(doc, r, undefined, true));
  assert.ok(on.includes("풀이: 하중") && on.includes(warn) && on.includes("AI 제안"));
  assert.ok(classes(view.drawNotes(doc, r, undefined, true), "n-note").length === 4, "보임은 notes 가 note 갈래 그대로");
  // 접힘 구조(opts.more): 숨김이면 경고 글은 접힘 밖(주의), 접힘 안 메모에는 없다
  const parts = (explain) => view.drawResult(doc, r, { explain, more: { open: false, onToggle: () => {}, refsOpen: new Map() } });
  assert.ok(text(parts(false)).includes(warn2));
  assert.equal(classes(parts(false), "n-note").length, 0);
  assert.ok(classes(parts(true), "n-note").length === 4);
});

test("숨김: 호환 절·형번 메모도 경고·판정 글은 남고 해석·사유 글은 빠진다", () => {
  const w1 = "적용 범위 밖 입력 — 값은 참고용으로 계산했으나 적합 판정에서 제외합니다(note-0183 H).";
  const w2 = "{} 가 음수 - 식 그대로 계산한 값이다(반대 방향 하중). 수명 계산에는 크기를 쓰는지 확인할 것.";
  const c = JSON.parse(JSON.stringify(COMPAT));
  c.notes = ["호환 = 레일 치수가 같음.", w1, AI];
  c.items[0].result = { ...c.items[0].result, notes: ["형번 풀이 글", w2, AI] };
  const off = text(view.drawCompat(doc, { compat: c }, { calcOpen: true, explain: false }));
  assert.ok(off.includes(w1) && off.includes(w2), "경고 글 남음");
  assert.doesNotMatch(off, /호환 = 레일|형번 풀이 글|AI 제안/);
  const on = text(view.drawCompat(doc, { compat: c }, { calcOpen: true, explain: true }));
  assert.ok(on.includes("호환 = 레일") && on.includes("형번 풀이 글") && on.includes(w1) && on.includes(w2));
});

test("숨김: 후보 목록 사유('판정 못 함: 사유')·카드 줄별 근거(mark_notes)는 남는다", () => {
  const rows = [{ model: "XX 12", verdict: "none", verdict_label: "판정 못 함", missing: ["load"], why: "하중 입력이 없어서" }];
  const off = text(view.drawCandidateList(doc, { rows, partial: {} }, { explain: false }));
  assert.ok(off.includes("판정 못 함"));
  const card = text(view.drawCard(doc, CARD, { explain: false }));
  assert.ok(card.includes("줄별 근거 한 줄") && card.includes("다른 근거 한 줄"));
});

test("숨김: 계산 근거만 있는 하중·상황 계산 구역은 빈 구역으로 남지 않는다", () => {
  const only = { items: [{ key: "bk_basis", name: "근거", value_text: "계산 근거 글이다" }], card: { id: "c1", title: "카드", tables: [] } };
  assert.equal(classes(view.drawCard(doc, only, { explain: true }), "hb-calc").length, 1);
  assert.equal(classes(view.drawCard(doc, only, { explain: false }), "hb-calc").length, 0);
  const with_value = { items: [...BK], card: { id: "c1", title: "카드", tables: [] } };
  assert.equal(classes(view.drawCard(doc, with_value, { explain: false }), "hb-calc").length, 1, "값 줄이 있으면 구역 유지");
});

test("숨김: 근거 목록을 숨겨도 '확인 전' 은 남는다(화면·접힘 화면) · 확인 전이 없으면 줄도 없다", () => {
  const mk = (refs) => ({ items: [], card: { id: "c1", title: "카드", tables: [], refs } });
  const bad = mk([{ book: "가짜책", where: "p.1", checked: false }, { book: "다른책", where: "p.2", checked: true }]);
  for (const live of [false, true]) {
    const o = (explain) => ({ explain, ...(live ? { pick: {} } : {}) });
    const off = text(view.drawCard(doc, bad, o(false)));
    assert.match(off, /확인 전 근거 1건/, `live=${live}`);
    assert.doesNotMatch(off, /가짜책|다른책/);
    const on = text(view.drawCard(doc, bad, o(true)));
    assert.match(on, /가짜책/);
    assert.equal(classes(view.drawCard(doc, mk([{ book: "책", checked: true }]), o(false)), "hb-refs-unchecked").length, 0);
  }
});

test("열린 작업대·책 창은 설명 스위치가 바뀌면 바로 다시 그린다(듣개를 달고 닫을 때 뗀다)", () => {
  const wb = (f) => fs.readFileSync(path.join(__dirname, "../web/workbench", f), "utf8");
  const tool = wb("tool_view.js"), book = wb("book_view.js");
  assert.match(tool, /padExplain\.listen/);
  assert.match(tool, /const off = \(\) => \{ offDoc\(\); offExplain\(\); \}/);
  assert.match(book, /root\.padExplain\.listen\(\(\) => paintCard\(\)\)/);
  assert.match(book, /panel\.onClose\(\(\) => \{\s*offExplain\(\);/);
  const bookKeep = /\[확인 전\] 근거 \$\{bad\}건/;
  assert.match(book, bookKeep);
  const mech = fs.readFileSync(path.join(__dirname, "../web/regions/mechanism.js"), "utf8");
  assert.match(mech, /padExplain\.listen/);
});
