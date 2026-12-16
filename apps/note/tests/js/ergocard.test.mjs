// 앱 사이 링크 카드(R0726 연동 2단계 N2): 모양 정하기(cardModel)·이름표 고쳐 쓰기(replaceLinkLabel)·카드 흐름(눌러서 한 번만 peek, [새 값으로]·[열기]·닫기).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { normLabel, normUri, findLinkLabels, cardModel, replaceLinkLabel, showErgoCard, closeErgoCard } = await import(web("ui/ergocard.js"));
const { installErgoLinkClicks } = await import(web("ui/ergolink.js"));

const findLinkLabel = (t, u) => findLinkLabels(t, u)[0] ?? null; // 첫 이름표만 보는 짧은 꼴(시험용)
const PAD = "ergo://pad/%EC%B6%95/a.odpad#r1";

test("normLabel: 공백을 한 칸으로 줄이고 앞뒤를 뗀다", () => {
  assert.equal(normLabel("  d =\t42.3  mm \n"), "d = 42.3 mm");
  assert.equal(normLabel(undefined), "");
});

test("패드 카드: 이름표와 지금 값이 같으면 same, 다르면 changed + 새 이름표", () => {
  const peek = { app: "pad", found: true, region_found: true, open: false, text: "d = 50 mm", label: "d = 50 mm" };
  const same = cardModel("pad", peek, { uri: PAD, label: "d = 50  mm" });
  assert.equal(same.state, "same");
  assert.deepEqual(same.lines, ["지금 값: d = 50 mm", "링크의 이름표와 같아요"]);
  const ch = cardModel("pad", peek, { uri: PAD, label: "d = 42.3 mm" });
  assert.equal(ch.state, "changed");
  assert.equal(ch.newLabel, "d = 50 mm");
  assert.deepEqual(ch.lines, ["링크: d = 42.3 mm", "지금: d = 50 mm"]);
  assert.equal(ch.where, "저장된 문서에서 계산한 값");
  assert.equal(cardModel("pad", { ...peek, open: true }, { uri: PAD, label: "x" }).where, "열려 있는 화면의 값");
});

test("패드 카드: 문서·영역이 없음·계산 오류·값 없음·문서 링크는 이름표를 고치라고 하지 않는다", () => {
  const chip = { uri: PAD, label: "d = 1" };
  assert.equal(cardModel("pad", { found: true, region_found: false }, chip).state, "gone");
  assert.equal(cardModel("pad", { found: false }, chip).state, "gone");
  const err = cardModel("pad", { found: true, region_found: true, error: "0 으로 나눔" }, chip);
  assert.deepEqual([err.state, err.lines[1], err.newLabel], ["error", "0 으로 나눔", undefined]);
  assert.equal(cardModel("pad", { found: true, region_found: true, text: "", label: null }, chip).state, "none");
  assert.equal(cardModel("pad", { found: true, region_found: true, open: true }, { uri: "ergo://pad/a.odpad", label: "a" }).state, "doc");
  assert.equal(cardModel("pad", null, chip).state, "error");
});

test("허브 카드: 할 일은 완료·칸·마감, 지운 것·없는 것은 gone, 이름표를 고치라고 하지 않는다", () => {
  const t = cardModel("hub", { app: "hub", kind: "task", found: true, title: "베어링 발주", done: false, column: "진행", due: "2026-12-20", deleted: false }, { label: "x" });
  assert.deepEqual([t.state, t.lines, t.newLabel], ["info", ["할 일: 베어링 발주", "진행 중 · 진행", "마감 2026-12-20"], undefined]);
  assert.equal(cardModel("hub", { app: "hub", kind: "task", found: true, title: "a", done: true }, {}).lines[1], "완료");
  const m = cardModel("hub", { app: "hub", kind: "meeting", found: true, title: "주간", date: "2026-12-07", start: "10:00", end: "11:00" }, {});
  assert.deepEqual(m.lines, ["회의: 주간", "2026-12-07 10:00–11:00"]);
  assert.deepEqual(cardModel("hub", { app: "hub", kind: "task", found: true, title: "a", deleted: true }, {}).lines, ["할 일: a", "휴지통에 있어요"]);
  assert.equal(cardModel("hub", { app: "hub", kind: "task", found: false }, {}).state, "gone");
});

const NOW = new Date(2026, 11, 5, 9, 0);
test("replaceLinkLabel: 같은 링크의 이름표만 새 값으로(제목 날짜는 오늘), 다른 글자·다른 링크는 그대로", () => {
  const src = `앞 [d = 42.3 mm](${PAD} "패드 2026-12-04") 뒤\n[다른](ergo://pad/b.odpad#r2 "패드 2026-12-04")\n[밖](https://a.b/c)\n`;
  const r = replaceLinkLabel(src, PAD, "d = 50 mm", NOW);
  assert.equal(r.count, 1);
  assert.equal(r.text, `앞 [d \\= 50 mm](${PAD} "패드 2026-12-05") 뒤\n[다른](ergo://pad/b.odpad#r2 "패드 2026-12-04")\n[밖](https://a.b/c)\n`);
});

test("replaceLinkLabel: 새 이름표의 대괄호는 이스케이프, 같은 값은 건드리지 않음, 꺾쇠 링크·여러 곳·코드 울타리", () => {
  const src = [`[a](${PAD})`, `[a](${PAD})`, "```", `[a](${PAD})`, "```", `[이미](<${PAD}> "메모")`].join("\n");
  const r = replaceLinkLabel(src, PAD, "x [1]", NOW);
  assert.equal(r.count, 3, "울타리 안은 빼고 나머지 셋");
  assert.equal(r.text, [`[x \\[1\\]](${PAD})`, `[x \\[1\\]](${PAD})`, "```", `[a](${PAD})`, "```", `[x \\[1\\]](<${PAD}> "메모")`].join("\n"));
  assert.equal(replaceLinkLabel(`[그대로](${PAD})`, PAD, "그대로", NOW).count, 0);
  assert.equal(replaceLinkLabel("링크 없음", PAD, "x", NOW).count, 0);
});

// ---- 카드 흐름: 아주 작은 가짜 DOM
function fakeDom() {
  const mkEl = (tag) => {
    const e = { tag, className: "", textContent: "", children: [], style: {}, attrs: {}, listeners: {}, isConnected: true, offsetWidth: 260, offsetHeight: 120,
      setAttribute(k, v) { this.attrs[k] = v; },
      append(...c) { this.children.push(...c); c.forEach((x) => { x.parent = this; }); },
      addEventListener(t, fn) { this.listeners[t] = fn; },
      focus() { this.focused = true; },
      remove() { this.isConnected = false; if (this.parent) this.parent.children = this.parent.children.filter((x) => x !== this); },
      replaceWith(n) { const p = this.parent; if (p) { p.children[p.children.indexOf(this)] = n; n.parent = p; } this.isConnected = false; },
      querySelector(sel) { const all = []; const walk = (n) => { n.children.forEach((c) => { all.push(c); walk(c); }); }; walk(this); return all.find((c) => c.tag === sel) || null; },
      all(sel) { const all = []; const walk = (n) => { n.children.forEach((c) => { if (c.tag === sel) all.push(c); walk(c); }); }; walk(this); return all; },
    };
    return e;
  };
  const body = mkEl("body");
  const doc = { body, createElement: mkEl, chips: [], querySelectorAll() { return this.chips; } };
  return { doc, body };
}
const chipEl = (label, uri, app) => ({ dataset: { ergo: uri, ergoApp: app }, textContent: label, getAttribute: () => "#", getBoundingClientRect: () => ({ left: 40, top: 100, bottom: 120 }), isConnected: true, focus() {} });
const tick = () => new Promise((r) => setTimeout(r, 0));

test("카드 흐름: 눌러야 peek 한 번 → 바뀜 카드 → [새 값으로] 가 고치고 닫음, [열기] 는 ergo_open", async () => {
  const { doc, body } = fakeDom();
  const calls = [];
  const w = { document: doc, innerWidth: 800, innerHeight: 600, __ergo: { invoke: async (c, a) => { calls.push([c, a]); return null; } } };
  const fixes = [];
  const deps = { peek: async (uri) => { calls.push(["peek", uri]); return { app: "pad", found: true, region_found: true, open: true, text: "d = 50 mm", label: "d = 50 mm" }; }, newValue: async (v) => { fixes.push(v); return true; }, toast: () => assert.fail("알림 없음") };
  const a = chipEl("d = 42.3 mm", PAD, "pad");
  showErgoCard(w, a, deps);
  assert.equal(body.children.length, 1);
  assert.match(body.children[0].textContent, /확인하는 중/);
  assert.deepEqual(calls, [], "카드가 뜨기 전에 peek 하지 않는다(눌러야 부른다 — 호출은 다음 틱)");
  await tick(); await tick();
  assert.deepEqual(calls, [["peek", PAD]]);
  const card = body.children[0];
  assert.match(card.className, /state-changed/);
  const labels = card.all("button").map((b) => b.textContent);
  assert.deepEqual(labels, ["새 값으로", "열기", "닫기"]);
  card.all("button")[0].listeners.click();
  await tick();
  assert.deepEqual(fixes, [{ uri: PAD, label: "d = 50 mm" }]);
  assert.equal(body.children.length, 0, "고친 뒤 카드가 닫힌다");
  // 다시 열어 [열기]
  showErgoCard(w, a, deps); await tick(); await tick();
  body.children[0].all("button")[1].listeners.click();
  await tick();
  assert.deepEqual(calls.at(-1), ["ergo_open", { uri: PAD }]);
  assert.equal(body.children.length, 0);
});

test("카드 흐름: 같은 값이면 [새 값으로] 가 없고, peek 오류도 카드로 보이고, 늦은 답은 닫힌 카드를 되살리지 않는다", async () => {
  const { doc, body } = fakeDom();
  const w = { document: doc, innerWidth: 800, innerHeight: 600, __ergo: { invoke: async () => null } };
  const toast = () => assert.fail("알림 없음");
  showErgoCard(w, chipEl("d = 50 mm", PAD, "pad"), { peek: async () => ({ found: true, region_found: true, open: false, label: "d = 50 mm", text: "d = 50 mm" }), newValue: async () => true, toast });
  await tick(); await tick();
  assert.deepEqual(body.children[0].all("button").map((b) => b.textContent), ["열기", "닫기"]);
  showErgoCard(w, chipEl("x", "ergo://hub/task/t1", "hub"), { peek: async () => { throw "허브 자료를 읽는 데 시간이 너무 걸려요"; }, newValue: async () => true, toast });
  await tick(); await tick();
  assert.equal(body.children.length, 1, "카드는 한 번에 하나");
  assert.match(body.children[0].className, /state-error/);
  assert.match(body.children[0].children[1].textContent, /시간이 너무 걸려요/);
  // 늦은 답
  let release; const slow = new Promise((r) => { release = r; });
  showErgoCard(w, chipEl("x", PAD, "pad"), { peek: () => slow, newValue: async () => true, toast });
  await tick();
  assert.equal(closeErgoCard(w), true);
  release({ found: true, region_found: true, label: "y", text: "y" });
  await tick(); await tick();
  assert.equal(body.children.length, 0, "닫힌 뒤 온 답은 카드를 만들지 않는다");
  assert.equal(closeErgoCard(w), false);
});

test("조각 누름: card 가 있으면 패드·허브는 카드 먼저(ergo_open 안 부름), 노트는 바로 건너감, card 없으면 모두 바로", async () => {
  const mkWin = () => {
    const calls = []; let click = null;
    const w = { document: { documentElement: { dataset: {} }, addEventListener: (t, fn) => { if (t === "click") click = fn; } }, __ergo: { invoke: async (c, a) => { calls.push([c, a]); return null; } } };
    return { w, calls, fire: (dataset) => click({ target: { closest: () => ({ dataset, getAttribute: () => "#" }) }, preventDefault() {}, stopPropagation() {} }) };
  };
  const a = mkWin(); const cards = [];
  installErgoLinkClicks(a.w, () => {}, { card: (el, uri, app) => cards.push([uri, app]) });
  a.fire({ ergo: PAD, ergoApp: "pad" }); a.fire({ ergo: "ergo://hub/task/t1", ergoApp: "hub" }); a.fire({ ergo: "ergo://note/a.md", ergoApp: "note" });
  assert.deepEqual(cards, [[PAD, "pad"], ["ergo://hub/task/t1", "hub"]]);
  assert.deepEqual(a.calls, [["ergo_open", { uri: "ergo://note/a.md" }]]);
  const b = mkWin();
  installErgoLinkClicks(b.w, () => {});
  b.fire({ ergo: PAD, ergoApp: "pad" });
  assert.deepEqual(b.calls, [["ergo_open", { uri: PAD }]]);
});


test("replaceLinkLabel: 줄 안 코드·길이가 다른 울타리·들여 쓴 코드·머리말·HTML 주석 안의 링크는 고치지 않는다", () => {
  const L = `[a](${PAD})`;
  const src = [
    "---", `메모: ${L}`, "---",
    `본문 \`${L}\` 그리고 ${L}`, // 줄 안 코드 안은 그대로, 밖은 고침
    "````", L, "```", L, "````", // 네 개짜리 울타리 안의 세 개 표지는 닫는 줄이 아니다
    "~~~", L, "~~~",
    "", `    ${L}`, "", // 들여 쓴 코드
    "<!--", L, "-->",
    `- 목록 항목`, "", `    ${L} (목록 이어 쓴 줄은 코드가 아니다)`,
  ].join("\n");
  const r = replaceLinkLabel(src, PAD, "새", NOW);
  assert.equal(r.count, 2, "고친 곳: 줄 안 코드 밖 하나 + 목록 안 이어 쓴 줄");
  const out = r.text.split("\n");
  assert.equal(out[1], `메모: ${L}`);
  assert.equal(out[3], `본문 \`${L}\` 그리고 [새](${PAD})`);
  assert.deepEqual(out.slice(4, 9), ["````", L, "```", L, "````"]);
  assert.equal(out[10], L);
  assert.equal(out[13], `    ${L}`);
  assert.equal(out[16], L);
  assert.ok(out[out.length - 1].startsWith("    [새]"));
});

test("링크 비교: 앱 이름·머리글은 대소문자를 가리지 않고 경로는 가린다, 퍼센트 부호 16진 대소문자는 같다", () => {
  assert.equal(normUri("ERGO://Pad/%ec%b6%95/a.odpad#r1"), "ergo://pad/%EC%B6%95/a.odpad#r1");
  assert.notEqual(normUri("ergo://pad/A.odpad"), normUri("ergo://pad/a.odpad"));
  const src = "[대](ergo://pad/A.odpad#r1) [소](ergo://pad/a.odpad#r1) [머리](ERGO://PAD/a.odpad#r1)";
  const r = replaceLinkLabel(src, "ergo://pad/a.odpad#r1", "새", NOW);
  assert.equal(r.count, 2);
  assert.equal(r.text, "[대](ergo://pad/A.odpad#r1) [새](ergo://pad/a.odpad#r1) [새](ERGO://PAD/a.odpad#r1)");
});

test("findLinkLabel: 이름표 원문(마크다운 소스의 이스케이프를 푼 글) — 렌더된 글이 아니다 · 코드 안 링크는 안 찾는다", () => {
  assert.equal(findLinkLabel(`[d \\= 50 \\*mm\\*](${PAD})`, PAD), "d = 50 *mm*");
  assert.equal(findLinkLabel(`**[굵게](${PAD})**`, PAD), "굵게");
  assert.equal(findLinkLabel("`[코드](" + PAD + ")`", PAD), null);
  assert.equal(findLinkLabel("없음", PAD), null);
});

test("이름표를 고쳐 쓸 때 마크다운 기호(* ` $ = ~ _)도 이스케이프하고, 다시 읽으면 같은 글", () => {
  const r = replaceLinkLabel(`[a](${PAD})`, PAD, "d = 50 mm a_b *c* $y$ ~z~ `x`", NOW);
  assert.equal(r.text, `[d \\= 50 mm a\\_b \\*c\\* \\$y\\$ \\~z\\~ \\\`x\\\`](${PAD})`);
  assert.equal(findLinkLabel(r.text, PAD), "d = 50 mm a_b *c* $y$ ~z~ `x`");
  assert.equal(replaceLinkLabel(r.text, PAD, "d = 50 mm a_b *c* $y$ ~z~ `x`", NOW).count, 0, "같은 글이면 건드리지 않는다");
});

test("카드 모델: 닫힌 문서의 기호 영역(needs_open)은 까닭을 보이고, 문서 없음 오류는 '찾을 수 없음' 상태", async () => {
  const m = cardModel("pad", { found: true, region_found: true, open: false, needs_open: true }, { uri: `${PAD}`, label: "x" });
  assert.equal(m.state, "none");
  assert.equal(m.lines[0], "패드에서 열어야 구할 수 있어요");
  const { doc, body } = fakeDom();
  const w = { document: doc, innerWidth: 800, innerHeight: 600, __ergo: { invoke: async () => null } };
  showErgoCard(w, chipEl("x", PAD, "pad"), { peek: async () => { throw new Error("문서를 찾을 수 없습니다: /sync/a.odpad"); }, newValue: async () => true, toast() {} });
  await tick(); await tick();
  assert.equal(body.children[0].className, "ergo-card state-gone");
});

test("카드 흐름: 이름표 원문(sourceLabels)으로 값 바뀜을 가린다 — 렌더된 글이 달라도 원문이 같으면 같은 값", async () => {
  const { doc, body } = fakeDom();
  const w = { document: doc, innerWidth: 800, innerHeight: 600, __ergo: { invoke: async () => null } };
  const peek = async () => ({ found: true, region_found: true, open: true, text: "d = 50 mm", label: "d = 50 mm" });
  // 화면에 그려진 글은 `d  50 mm`(기호가 빠진 모습) 이지만 원문은 `d = 50 mm`
  showErgoCard(w, chipEl("d 50 mm", `${PAD}`, "pad"), { peek, newValue: async () => true, toast() {}, sourceLabels: () => ["d = 50 mm"] });
  await tick(); await tick();
  assert.equal(body.children[0].className, "ergo-card state-same");
});

test("이스케이프한 괄호가 있는 이름표(`\\[`·`\\]`)도 한 링크로 읽고, 값이 같으면 같다 · [새 값으로] 를 두 번 눌러도 글이 한 벌", () => {
  for (const shown of ["v = [1.0, 2.0, …", "[0, 1)", "a ] b"]) {
    const { mdLinkText } = { mdLinkText: (l) => `[${l.replace(/[\\[\]*`$=~_]/g, "\\$&")}](${PAD} "패드 2026-12-04")` };
    const src = `앞 ${mdLinkText(shown)} 뒤\n둘째 줄`;
    assert.equal(findLinkLabel(src, PAD), shown, `읽기: ${shown}`);
    assert.equal(replaceLinkLabel(src, PAD, shown, NOW).count, 0, `같은 값은 건드리지 않음: ${shown}`);
    const once = replaceLinkLabel(`앞 [옛 값](${PAD} "패드 2026-12-01") 뒤`, PAD, shown, NOW).text;
    assert.equal(findLinkLabel(once, PAD), shown);
    const twice = replaceLinkLabel(once, PAD, shown, NOW);
    assert.equal(twice.count, 0);
    assert.equal(twice.text, once);
    assert.equal(once.split(PAD).length, 2, "링크는 한 벌만");
    const changed = replaceLinkLabel(once, PAD, shown + "9", NOW).text;
    assert.equal(changed.split(PAD).length, 2, `다른 값으로 두 번째 고쳐도 한 벌: ${shown}`);
  }
});

test("같은 링크가 둘 이상이면 이름표 하나라도 낡았으면 '값 바뀜', [새 값으로] 는 모두 고치고 두 번 눌러도 한 벌", async () => {
  // 본문(조각이 아닌 줄 링크) 둘 + 카드 안 하나가 같은 링크 — 화면 순번에 기대지 않는다
  const src = `[새 값](${PAD}) 와 [옛 값](${PAD}) 그리고\n> [새 값](${PAD})`;
  assert.deepEqual(findLinkLabels(src, PAD), ["새 값", "옛 값", "새 값"]);
  const { doc, body } = fakeDom();
  const w = { document: doc, innerWidth: 800, innerHeight: 600, __ergo: { invoke: async () => null } };
  const peek = async () => ({ found: true, region_found: true, open: true, text: "새 값", label: "새 값" });
  // 눌린 조각의 보이는 글이 '새 값' 이어도 다른 링크가 낡았으면 값 바뀜
  showErgoCard(w, chipEl("새 값", PAD, "pad"), { peek, newValue: async () => true, toast() {}, sourceLabels: (u) => findLinkLabels(src, u) });
  await tick(); await tick();
  assert.equal(body.children[0].className, "ergo-card state-changed");
  assert.ok(body.children[0].children.some((c) => /옛 값/.test(c.textContent || "")), "낡은 이름표를 '링크:' 줄에 보인다");
  closeErgoCard(w);
  // 모두 같은 값이면 '같아요'
  showErgoCard(w, chipEl("새 값", PAD, "pad"), { peek, newValue: async () => true, toast() {}, sourceLabels: (u) => findLinkLabels("[새 값](" + PAD + ") [새 값](" + PAD + ")", u) });
  await tick(); await tick();
  assert.equal(body.children[0].className, "ergo-card state-same");
  // [새 값으로]: 같은 링크 모두, 두 번째는 할 일이 없다
  const r = replaceLinkLabel(src, PAD, "새 값", NOW);
  assert.equal(r.count, 1);
  assert.deepEqual(findLinkLabels(r.text, PAD), ["새 값", "새 값", "새 값"]);
  const r2 = replaceLinkLabel(r.text, PAD, "새 값", NOW);
  assert.equal(r2.count, 0);
  assert.equal(r2.text, r.text);
  const all = replaceLinkLabel(`[가](${PAD}) [나](${PAD}) \`[코드](${PAD})\``, PAD, "다", NOW);
  assert.equal(all.count, 2);
  assert.equal(all.text, `[다](${PAD}) [다](${PAD}) \`[코드](${PAD})\``);
});

test("껍데기가 실제로 내는 '패드 문서가 없어요: …' 오류는 '찾을 수 없음' 상태", async () => {
  const { doc, body } = fakeDom();
  const w = { document: doc, innerWidth: 800, innerHeight: 600, __ergo: { invoke: async () => null } };
  showErgoCard(w, chipEl("x", PAD, "pad"), { peek: async () => { throw new Error("패드 문서가 없어요: 축/a.odpad"); }, newValue: async () => true, toast() {} });
  await tick(); await tick();
  assert.equal(body.children[0].className, "ergo-card state-gone");
});

await run();
