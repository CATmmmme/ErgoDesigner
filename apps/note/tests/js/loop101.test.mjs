// 학술팀 101회 지적 재현(loop101 A.md 1~7번) + 같은 원인 형제(blocks/notion.js 큰 블록 옮기기).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// 창을 띄우지 않고 도우미 판을 부르기 위한 최소 DOM
const el = { setAttribute() {}, append() {}, addEventListener() {}, remove() {}, classList: { add() {}, remove() {} } };
globalThis.Node = Object;
globalThis.document = { createElement: () => ({ ...el }), body: el, addEventListener() {} };
globalThis.window = el;

// ---------- 2. 반올림한 강조 좌표가 다시 검증·재독돼도 남는다(멱등) ----------
test("2: 끝이 1 에 닿는 강조는 반올림 뒤 재검증·저장·재독이 유지된다", async () => {
  const { validHighlight, writeHighlight, parseHighlights } = await import(web("pdfhighlights.js"));
  const h = { page: 1, color: "yellow", text: "한글😀", rects: [[0.666665, 0, 0.333335, 0.1]] };
  const v = validHighlight(h, 1);
  assert.ok(v);
  assert.ok(v.rects[0][0] + v.rects[0][2] <= 1);
  assert.deepEqual(validHighlight(v, 1), v);
  const back = parseHighlights(writeHighlight("", "책.pdf", h, 1), "책.pdf", 1);
  assert.equal(back.length, 1);
  assert.deepEqual(back[0].rects, v.rects);
  // 옛 판이 저장한 x+폭 1.00001 줄도 재독한다
  const old = "- [[책.pdf#page=1]] 강조(노랑) “가” <!-- odyssey-pdf-highlight:{\"v\":1,\"color\":\"yellow\",\"text\":\"가\",\"rects\":[[0.66667,0,0.33334,0.1]]} -->";
  assert.equal(parseHighlights(old, "책.pdf", 1).length, 1);
  // 경계 밖은 여전히 거부
  assert.equal(validHighlight({ ...h, rects: [[0.5, 0, 0.6, 0.1]] }, 1), null);
});

// ---------- 3. Setext 제목은 제목으로 보고 원문을 고치지 않는다 ----------
test("3: Setext 제목(=== ·---) 참조는 원문 유지 + 제목 링크", async () => {
  const { ensureBlockId } = await import(web("blockref.js"));
  for (const src of ["제목\n===", "제목\n---", "앞\n\n제목\n=="]) {
    const at = src.split("\n").length - 2;
    for (const line of [at, at + 1]) {
      const r = ensureBlockId(src, line, () => 0);
      assert.equal(r.text, src);
      assert.equal(r.id, null);
      assert.equal(r.heading, "제목");
    }
  }
  // 빈 줄 뒤 === 는 밑줄이 아니라 문단
  assert.equal(ensureBlockId("가\n\n===", 2, () => 0).text, "가\n\n=== ^aaaaaa");
  // 밑줄 아래 문단은 따로
  assert.deepEqual(ensureBlockId("제목\n===\n본문", 2, () => 0).text, "제목\n===\n본문 ^aaaaaa");
});

// ---------- 4. 목록의 게으른 이어 쓰기 줄 id 는 항목 머리까지 ----------
test("4: 들여 쓰지 않은 이어 쓰기 줄에 id 가 있으면 목록 머리를 포함한다", async () => {
  const { blockText } = await import(web("blockref.js"));
  assert.equal(blockText("- 항목\n이어쓰기 ^id", "id"), "- 항목\n이어쓰기");
  assert.equal(blockText("- 첫째\n- 항목\n이어쓰기 ^id", "id"), "- 항목\n이어쓰기");
  // 제목 아래 문단은 목록이 아니다
  assert.equal(blockText("# 제목\n문단 ^id", "id"), "문단");
});

// ---------- 5. 큰 공통 구간 병합이 스택을 넘지 않는다 ----------
test("5: merge3 는 15만 줄 기준본의 앞·뒤 삽입을 합친다", async () => {
  const { merge3 } = await import(web("merge3.js"));
  const b = "가\n".repeat(150000) + "끝\n";
  assert.equal(merge3(b, "내\n" + b, b + "뒤\n"), "내\n" + b + "뒤\n");
  // 겹친 덩어리 안에 큰 구간이 끼어도
  const mid = "가\n".repeat(150000);
  assert.equal(merge3("a\n" + mid + "z\n", "A\n" + mid + "z\n", "a\n" + mid + "Z\n"), "A\n" + mid + "Z\n");
});

test("5 형제: 블록 옮기기·복제가 15만 줄 블록에서 스택을 넘지 않는다(blocks/notion.js)", async () => {
  const { moveBlocks, duplicateBlocks } = await import(web("blocks/notion.js"));
  const big = "```\n" + "x\n".repeat(150000) + "```";
  const r = moveBlocks("위\n\n" + big, [2], -1);
  assert.equal(r.text, big + "\n\n위");
  assert.equal(duplicateBlocks(big, [0]).text, big + "\n\n" + big);
});

// ---------- 6. 닫히지 않은 /* 반복은 한 번 훑는다 ----------
test("6: 닫히지 않은 블록 주석 시작 12만 개를 한 주석으로 한 번에 강조", async () => {
  const { highlight } = await import(web("highlight.js"));
  const src = "/*x".repeat(120000); // 360KB: 고치기 전(제곱)이면 약 9초
  const t = performance.now();
  const out = highlight(src, "js");
  const ms = performance.now() - t;
  assert.equal(out, `<span class="hl-com">${src}</span>`);
  assert.ok(ms < 3000, `${Math.round(ms)}ms`); // 넉넉한 상한 — 한 번 훑기는 수십 ms
  // 닫힌 주석은 그대로
  assert.equal(highlight("/*a*/ x", "js"), '<span class="hl-com">/*a*/</span> x');
  assert.equal(highlight("/*x".repeat(3), "sql"), `<span class="hl-com">${"/*x".repeat(3)}</span>`);
});

// ---------- 7. MIME 허용 목록은 자기 키만 ----------
test("7: constructor 같은 상속 속성 MIME 은 그림이 아니다", async () => {
  const { imageFiles, pastedName } = await import(web("pasteimage.js"));
  for (const type of ["constructor", "toString", "__proto__", "hasOwnProperty"]) {
    const f = new File(["문서"], "x.txt", { type });
    assert.equal(imageFiles({ files: [f], items: [{ kind: "file", type, getAsFile: () => f }] }).length, 0, type);
    assert.match(pastedName(new Date(2026, 9, 30), type), /\.png$/);
  }
  const png = new File(["x"], "a.png", { type: "image/png" });
  assert.equal(imageFiles({ files: [png] }).length, 1);
  assert.equal(pastedName(new Date(2026, 9, 30), "image/jpeg"), "붙여넣은 그림 20261030000000.jpg");
});


await run();
