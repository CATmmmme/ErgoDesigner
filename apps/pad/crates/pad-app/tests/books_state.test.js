// 교재 판 순수 논리 시험(교재 팩 설계서 S2): `ergo-book/1` 받는 쪽 검사·속도 조절·틀 주소·테마 메시지·목차 모델·열다 멈춤 규칙.
// 실행: node --test crates/pad-app/tests/books_state.test.js   (DOM 없음 — 틀·화면은 books_screen.mjs 가 실제 브라우저로 본다)
const test = require("node:test");
const assert = require("node:assert/strict");
const B = require("../web/books/state.js");

const FRAME = { id: "frame" };
const ev = (data, over = {}) => ({ source: FRAME, origin: "null", data, ...over });
const msg = (o) => JSON.stringify({ ns: "ergo-book/1", ...o });

test("accept: ready·pos 만 통과, 출처·길이·모양이 어긋나면 null", () => {
  assert.deepEqual(B.accept(ev(msg({ t: "ready" })), FRAME), { t: "ready" });
  assert.deepEqual(B.accept(ev(msg({ t: "pos", step: "step4", extra: 1 })), FRAME), { t: "pos", step: "step4" }); // 여분 키는 버린다
  assert.equal(B.accept(ev(msg({ t: "ready" }), { source: {} }), FRAME), null, "다른 창에서 온 것");
  assert.equal(B.accept(ev(msg({ t: "ready" }), { origin: "http://x" }), FRAME), null, "출처가 null 이 아님");
  assert.equal(B.accept(ev(msg({ t: "ready" }), { source: null }), FRAME), null);
  assert.equal(B.accept(ev(msg({ t: "ready" })), null), null, "틀이 없음");
  assert.equal(B.accept(ev({ ns: "ergo-book/1", t: "ready" }), FRAME), null, "글이 아니라 객체");
  assert.equal(B.accept(ev(new Uint8Array(3)), FRAME), null);
  assert.equal(B.accept(ev("{not json"), FRAME), null);
  for (const bad of ["null", "1", '"x"', "[]", "[1,2]"]) assert.equal(B.accept(ev(bad), FRAME), null, bad);
  assert.equal(B.accept(ev(JSON.stringify({ ns: "other/1", t: "ready" })), FRAME), null);
  assert.equal(B.accept(ev(JSON.stringify({ t: "ready" })), FRAME), null);
  for (const t of ["cite", "cite?", "theme", "eval", "", null, 7]) assert.equal(B.accept(ev(msg({ t })), FRAME), null, String(t));
  // 요청 없이 온 cite 는 S2 에서 늘 버린다(요청을 보내지 않는다)
  assert.equal(B.accept(ev(msg({ t: "cite", nonce: "n", values: {} })), FRAME), null);
});

test("accept: 길이 상한 96 KiB 는 파싱 전에 본다, pos 의 step 은 id 모양만", () => {
  const ok = msg({ t: "pos", step: "a".repeat(64) });
  assert.deepEqual(B.accept(ev(ok), FRAME), { t: "pos", step: "a".repeat(64) });
  assert.equal(B.accept(ev(msg({ t: "pos", step: "a".repeat(65) })), FRAME), null);
  const huge = msg({ t: "ready", pad: "x".repeat(B.MAX_MESSAGE) });
  assert.ok(huge.length > B.MAX_MESSAGE);
  assert.equal(B.accept(ev(huge), FRAME), null);
  const edge = msg({ t: "ready" });
  assert.deepEqual(B.accept(ev(edge + " ".repeat(B.MAX_MESSAGE - edge.length)), FRAME), { t: "ready" }, "정확히 상한이면 통과");
  assert.equal(B.accept(ev(edge + " ".repeat(B.MAX_MESSAGE - edge.length + 1)), FRAME), null);
  for (const step of ["", " x", "x y", "../x", "a/b", "<b>", "한글", "-a", "_a", "a;b", 5, null, {}, ["a"]]) assert.equal(B.accept(ev(msg({ t: "pos", step })), FRAME), null, JSON.stringify(step));
  assert.equal(B.accept(ev(msg({ t: "pos" })), FRAME), null);
});

test("createGate: 초당 20개 상한(넘으면 flooded)·pos 는 200 ms 간격", () => {
  const g = B.createGate();
  for (let i = 0; i < 20; i++) assert.ok(g.allow(1000 + i, "ready"), `${i}`);
  assert.equal(g.allow(1050, "ready"), false);
  assert.equal(g.flooded, true);
  assert.ok(g.dropped >= 1);
  assert.ok(g.allow(2100, "ready"), "1초 뒤에는 다시 받는다");
  const p = B.createGate();
  assert.ok(p.allow(0, "pos"));
  assert.equal(p.allow(100, "pos"), false, "200 ms 안");
  assert.ok(p.allow(200, "pos"));
  assert.ok(p.allow(250, "ready"), "ready 는 pos 간격과 별개");
  assert.equal(p.flooded, false);
});

test("frameUrl: 장 id 인코딩·질문 글자·대표색은 올바른 것만", () => {
  const u = B.frameUrl("ergobook://localhost/", "BOOKT", "physbook", "hertz", { scripts: true, theme: "light", accent: "#FF8F2E" });
  assert.equal(u, "ergobook://localhost/BOOKT/physbook/hertz.html?d=1&t=light&s=1&a=%23ff8f2e");
  assert.equal(B.frameUrl("http://ergobook.localhost/", "B", "b", "c", { scripts: false, theme: "weird" }), "http://ergobook.localhost/B/b/c.html?d=1&t=dark");
  assert.ok(!B.frameUrl("x/", "B", "b", "c", { accent: "red" }).includes("a="), "틀린 대표색은 안 싣는다");
  assert.ok(!B.frameUrl("x/", "B", "b", "c", { accent: "#12345g" }).includes("a="));
  assert.ok(B.frameUrl("x/", "a b", "c/d", "e?f").includes("a%20b/c%2Fd/e%3Ff.html"));
});

test("themeVars·themeMessage: 허용 이름 열둘만, 값은 글자 규칙을 지킨 것만, 대표색은 --chart-2", () => {
  const dark = Object.fromEntries(B.THEME_NAMES.map((n) => [n, "#101010"]));
  const table = { dark, light: { ...dark, "--background": "#f6f7f9" } };
  assert.equal(B.THEME_NAMES.length, 12);
  assert.equal(B.themeVars(table, "light", null)["--background"], "#f6f7f9");
  assert.equal(B.themeVars(table, "dark", "#abcdef")["--chart-2"], "#abcdef");
  assert.equal(B.themeVars(table, "dark", "#abcdeg")["--chart-2"], "#101010");
  assert.equal(B.themeVars(table, "nope", null)["--background"], "#101010", "모르는 테마는 어둡게");
  assert.deepEqual(B.themeVars(null, "dark", null), {});
  const sent = JSON.parse(B.themeMessage({ ...dark, "--evil": "red", "--foreground": "url(javascript:x);}", "--card": "#fff;}</style>", "--border": "rgba(1, 2, 3, 0.25)", "--font-sans": "\"Segoe UI\",sans-serif" }));
  assert.equal(sent.ns, "ergo-book/1");
  assert.equal(sent.t, "theme");
  assert.ok(!("--evil" in sent.vars), "허용 이름 밖");
  assert.ok(!("--foreground" in sent.vars) && !("--card" in sent.vars), "중괄호·세미콜론·꺾쇠가 든 값");
  assert.equal(sent.vars["--border"], "rgba(1, 2, 3, 0.25)");
  assert.equal(sent.vars["--font-sans"], "\"Segoe UI\",sans-serif");
  assert.equal(JSON.parse(B.themeMessage(null)).vars && Object.keys(JSON.parse(B.themeMessage(null)).vars).length, 0);
});

const INDEX = { packs: [{ pack: "BOOKT", version: "v1", books: [
  { id: "physbook", title: "물리역학", chapters: [{ id: "hertz", title: "①", theme: "follow" }, { id: "beam", title: "②", theme: "follow" }, { id: "last", title: "③", theme: "fixed", bg: "#101820", cite: true }] },
  { id: "reading", title: "읽을거리", chapters: [{ id: "story", title: "이야기", theme: "follow" }] }] }] };

test("flatten·neighbor·startKey: 목차 순서, 책 경계는 넘지 않고, 시작 장은 지정 → 마지막 → 첫 장", () => {
  const list = B.flatten(INDEX);
  assert.deepEqual(list.map((c) => c.key), ["BOOKT/physbook/hertz", "BOOKT/physbook/beam", "BOOKT/physbook/last", "BOOKT/reading/story"]);
  assert.equal(list[2].bg, "#101820");
  assert.equal(list[2].cite, true);
  assert.equal(list[0].bg, null);
  assert.equal(B.neighbor(list, "BOOKT/physbook/hertz", 1).id, "beam");
  assert.equal(B.neighbor(list, "BOOKT/physbook/hertz", -1), null);
  assert.equal(B.neighbor(list, "BOOKT/physbook/last", 1), null, "다음 책으로 넘어가지 않는다");
  assert.equal(B.neighbor(list, "BOOKT/none/x", 1), null);
  assert.equal(B.startKey(list, { last: "BOOKT/physbook/beam" }, null), "BOOKT/physbook/beam");
  assert.equal(B.startKey(list, { last: "BOOKT/physbook/gone" }, null), "BOOKT/physbook/hertz", "없어진 장은 건너뛴다");
  assert.equal(B.startKey(list, { last: "BOOKT/physbook/beam" }, "BOOKT/reading/story"), "BOOKT/reading/story");
  assert.equal(B.startKey(list, { last: null }, "BOOKT/zzz/zzz"), "BOOKT/physbook/hertz");
  assert.equal(B.startKey([], {}, null), null);
  assert.deepEqual(B.flatten(null), []);
});

test("memoOf·scriptPlan: 열다 멈춘 장은 이번에 스크립트를 끄고, 사용자가 끈 세션은 끈 채로", () => {
  const state = { items: { "P/b/c": { step: "s2", seen: true, opening: true }, "P/b/d": { step: 5, seen: 1 } } };
  assert.deepEqual(B.memoOf(state, "P/b/c"), { step: "s2", seen: true, opening: true });
  assert.deepEqual(B.memoOf(state, "P/b/d"), { step: null, seen: true, opening: false });
  assert.deepEqual(B.memoOf(state, "P/b/none"), { step: null, seen: false, opening: false });
  assert.deepEqual(B.memoOf(null, "x"), { step: null, seen: false, opening: false });
  assert.deepEqual(B.scriptPlan({ opening: false }, false), { scripts: true, why: null });
  assert.deepEqual(B.scriptPlan({ opening: true }, false), { scripts: false, why: "stalled" });
  assert.deepEqual(B.scriptPlan({ opening: true }, true), { scripts: false, why: "user" });
  assert.deepEqual(B.scriptPlan({ opening: false }, true), { scripts: false, why: "user" });
});

test("상수는 설계서·Rust 와 같다(96 KiB·초당 20개·200 ms·5초)", () => {
  assert.equal(B.MAX_MESSAGE, 96 * 1024);
  assert.equal(B.MAX_PER_SECOND, 20);
  assert.equal(B.POS_GAP_MS, 200);
  assert.equal(B.READY_MS, 5000);
  // 테마 이름 열둘은 Rust book_serve::THEME_NAMES 와 한 글자도 다르지 않다
  const fs = require("node:fs");
  const rs = fs.readFileSync(require("node:path").join(__dirname, "../../pad-plugin/src/book_serve.rs"), "utf8");
  const block = rs.slice(rs.indexOf("pub const THEME_NAMES"), rs.indexOf("];", rs.indexOf("pub const THEME_NAMES")));
  assert.deepEqual([...block.matchAll(/"(--[a-z0-9-]+)"/g)].map((m) => m[1]), B.THEME_NAMES);
});

test("받는 쪽 속도 제한은 출처를 본 직후, 파싱 전에 건다(초당 20개·UTF-8 96 KiB)", () => {
  const realParse = JSON.parse;
  let parses = 0;
  JSON.parse = (...a) => { parses += 1; return realParse(...a); };
  try {
    const g = B.createGate();
    let ok = 0;
    for (let i = 0; i < 100; i++) if (B.accept(ev(msg({ t: "ready" })), FRAME, g, 1000 + i)) ok += 1;
    assert.equal(ok, 20, "초당 20개만 통과");
    assert.equal(parses, 20, "상한을 넘은 80개는 JSON.parse 까지 가지 않는다");
    assert.equal(g.flooded, true);
    assert.equal(g.dropped, 80);
    // 출처가 틀린 것은 개수에 안 센다(남의 창이 상한을 소모시키지 못하게)
    const h = B.createGate();
    for (let i = 0; i < 100; i++) assert.equal(B.accept(ev(msg({ t: "ready" }), { source: {} }), FRAME, h, 0), null);
    assert.equal(h.flooded, false);
    // 바이트 기준: 한글 4만 자는 글자 수로는 상한 안이지만 UTF-8 로는 12만 바이트라 파싱 전에 버린다
    parses = 0;
    const big = "한".repeat(40000);
    assert.ok(big.length < B.MAX_MESSAGE && Buffer.byteLength(big) > B.MAX_MESSAGE);
    assert.equal(B.accept(ev(`{"ns":"ergo-book/1","t":"ready","pad":"${big}"}`), FRAME, B.createGate(), 0), null);
    assert.equal(parses, 0, "바이트 상한은 파싱 전에 본다");
    // pos 간격은 파싱 뒤(종류를 알아야)지만 통과한 pos 만 간격을 갱신한다
    const p = B.createGate();
    assert.deepEqual(B.accept(ev(msg({ t: "pos", step: "a" })), FRAME, p, 0), { t: "pos", step: "a" });
    assert.equal(B.accept(ev(msg({ t: "pos", step: "b" })), FRAME, p, 100), null, "200 ms 안");
    assert.deepEqual(B.accept(ev(msg({ t: "pos", step: "c" })), FRAME, p, 250), { t: "pos", step: "c" });
  } finally { JSON.parse = realParse; }
});

test("단계 id 길이 상한은 Rust book_state::MAX_STEP 과 같다", () => {
  const rs = require("node:fs").readFileSync(require("node:path").join(__dirname, "../../pad-plugin/src/book_state.rs"), "utf8");
  const max = Number(/pub const MAX_STEP: usize = (\d+);/.exec(rs)[1]);
  assert.equal(B.MAX_STEP, max);
  assert.ok(B.accept(ev(msg({ t: "pos", step: "a".repeat(max) })), FRAME), "상한 길이는 받는다");
  assert.equal(B.accept(ev(msg({ t: "pos", step: "a".repeat(max + 1) })), FRAME), null, "상한 + 1 은 버린다");
});

test("틀 load 횟수: 두 번째 load 부터는 부모가 판을 다시 열라고 알린다", () => {
  const c = B.createLoadCounter();
  assert.equal(c.onLoad(), "first");
  assert.equal(c.onLoad(), "reopen", "틀이 스스로 다른 곳으로 가서 다시 load 됨");
  assert.equal(c.onLoad(), "reopen");
  c.reset();
  assert.equal(c.onLoad(), "first");
});
