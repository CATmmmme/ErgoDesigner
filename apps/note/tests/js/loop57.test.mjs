// 학술팀 57회 지적 재현(loop57 A.md 1~8번). DOM 은 최소 가짜 객체.
import assert from "node:assert/strict";
import { test, run, web, applyChanges } from "./harness.mjs";
import { rewriteImageLine, imageAlias } from "../../web/js/blocks/imagecard.js"; // 가짜 document 전에(codemirror 묶음이 읽을 때 document 를 본다)

class E { constructor() { this.children = []; this.dataset = {}; this.classList = { add() {} }; } append(...x) { this.children.push(...x); } setAttribute() {} addEventListener() {} querySelector() { return null; } }
globalThis.Node ??= E;
globalThis.document ??= { addEventListener() {}, createElement: () => new E(), createElementNS: () => new E(), createTextNode: () => new E() };
globalThis.window ??= { addEventListener() {} };

// ---------- 1. pages/views: 숨긴 즐겨찾기는 왼쪽 나무에서도 뺀다 ----------
test("1: 숨긴 즐겨찾기는 나무에 안 보인다", async () => {
  const { setPagesHost } = await import(web("pages/host.js"));
  const { renderPageTree } = await import(web("pages/views.js"));
  setPagesHost({ files: () => ["a.md", "b.md"], folders: () => [], hidden: () => false, favorites: () => ["a.md", "b.md"], hasFile: () => true, noteText: () => "" });
  const paths = (e) => [...(e.dataset?.path ? [e.dataset.path] : []), ...(e.children || []).flatMap(paths)];
  assert.deepEqual(paths(renderPageTree({ hidden: (p) => p === "a.md", isOpen: () => false })), ["b.md", "b.md"], "즐겨찾기·전체 둘 다 b 만");
});

// ---------- 2. pages/hide: 휴지통 후보가 함께 있으면 이동 추정 보류 ----------
test("2: 휴지통 후보와 같은 이름 새 파일이 함께면 숨김을 옮기지 않는다", async () => {
  const { followExternal } = await import(web("pages/hide.js"));
  assert.deepEqual(followExternal(["a/x.md"], new Set(["a/x.md"]), new Set([".trash/x.md", "b/x.md"])), { list: ["a/x.md"], changed: false });
  assert.deepEqual(followExternal(["a/x.md"], new Set(["a/x.md"]), new Set(["b/x.md"])), { list: ["b/x.md"], changed: true }, "휴지통 후보 없으면 전처럼 옮김");
});

// ---------- 3. vaultcrypto: 손상된 머리는 검증 단계에서 거절 ----------
test("3: verifyKeys 가 손상된 소금·kdf 를 거절", async () => {
  const { createVaultHeader, verifyKeys } = await import(web("vaultcrypto.js"));
  const { header, keys } = await createVaultHeader("pw", { name: "scrypt", N: 16, r: 1, p: 1 });
  await verifyKeys(keys, header);
  await assert.rejects(verifyKeys(keys, { ...header, salt: "!" }));
  await assert.rejects(verifyKeys(keys, { ...header, salt: "" }));
  await assert.rejects(verifyKeys(keys, { ...header, kdf: { name: "scrypt", N: 0, r: 1, p: 1 } }));
});

// ---------- 4. diagram-geom: 되돌아오는 꼭짓점은 지우지 않는다 ----------
test("4: 같은 축 되돌아오는 점 보존", async () => {
  const { cleanPts, roundPath } = await import(web("blocks/diagram-geom.js"));
  assert.deepEqual(cleanPts([[0, 0], [10, 0], [5, 0]]), [[0, 0], [10, 0], [5, 0]]);
  assert.deepEqual(cleanPts([[0, 0], [0, 10], [0, -5]]), [[0, 0], [0, 10], [0, -5]]);
  assert.deepEqual(cleanPts([[0, 0], [5, 0], [10, 0]]), [[0, 0], [10, 0]], "사이 점은 전처럼 뺀다");
  assert.match(roundPath([[0, 0], [10, 0], [5, 0]]), /10/);
});

// ---------- 5. diagram-geom wrap: 결합문자 긴 라벨이 제곱 시간이 아니다 ----------
test("5: 결합문자 16,000자 라벨 배치가 1초 안", async () => {
  const { parseDiagram, layoutDiagram } = await import(web("blocks/diagram.js"));
  const s = "flowchart TD\nA[" + "a".repeat(40) + "́".repeat(16000) + "b]";
  const t = performance.now();
  layoutDiagram(parseDiagram(s));
  const ms = performance.now() - t;
  assert.ok(ms < 1000, `${Math.round(ms)}ms (고치기 전 실측 6,120ms)`);
});

// ---------- 6. imagecard: 너비 없는 숫자 캡션 왕복 ----------
test("6: 숫자 캡션은 너비로 바뀌지 않는다", async () => {
  const { renderMarkdown } = await import(web("markdown.js"));
  const line = rewriteImageLine("![[a.png]]", { caption: "2026" });
  const m = /\|([^\]]*)\]\]/.exec(line);
  assert.deepEqual(imageAlias(m[1]), { caption: "2026", width: 0 });
  assert.equal(rewriteImageLine(line, { width: 300 }), "![[a.png|2026|300]]");
  assert.equal(rewriteImageLine("![[a.png|2026|300]]", { width: 0 }), line, "너비를 빼도 캡션 그대로");
  assert.deepEqual(imageAlias("300"), { caption: "", width: 300 }, "기존 ![[a.png|300]] = 너비");
  const html = renderMarkdown(line).html;
  assert.doesNotMatch(html, /width=/);
  assert.match(html, /nb-caption">2026</);
});

// ---------- 7. markguard: 속성 뒤 ^id 가 있어도 다음 줄 처음 Backspace 보호 ----------
test("7: ^id 뒤 줄 잇기에서 본문과 블록 ID 가 섞이지 않는다", async () => {
  const { parseMarks } = await import(web("blocks/notion.js"));
  const { markSpans, guardDelete } = await import(web("blocks/markguard.js"));
  const spans = (t) => markSpans(t.split("\n"), (_, s) => { const x = parseMarks(s); return x ? [x.from, x.to] : null; });
  let t = "a {.red} ^id\nb";
  let at = t.indexOf("\n");
  let g = guardDelete(t, at, at + 1, spans(t));
  assert.ok(g && g.changes, "보호가 걸린다");
  assert.equal(applyChanges(t, g.changes), "ab {.red} ^id");
  // 속성 칸에서 Delete(다음 줄과 잇기)도 ^id 를 남긴다
  const m = spans(t)[0];
  g = guardDelete(t, m.from, m.to, spans(t));
  assert.equal(applyChanges(t, g.changes), "ab {.red} ^id");
  t = "a {.red} ^id"; at = spans(t)[0];
  assert.deepEqual(guardDelete(t, at.from, at.to, spans(t)), { block: true }, "마지막 줄이면 막기");
  t = "a {.red}\nb"; at = t.indexOf("\n");
  assert.equal(applyChanges(t, guardDelete(t, at, at + 1, spans(t)).changes), "ab {.red}", "id 없는 줄은 전과 같다");
});

// ---------- 8. mdext: 정렬 표시가 붙어도 너비·캡션 보존 ----------
test("8: 정렬 카드도 너비·캡션을 낸다", async () => {
  const { renderMarkdown } = await import(web("markdown.js"));
  const html = renderMarkdown("![[a.png|caption|300]] {.center}").html;
  assert.match(html, /nb-align-center/);
  assert.match(html, /width="300"/);
  assert.match(html, /alt="caption"/);
  assert.match(html, /nb-caption">caption</);
});

await run();
