// 학술팀 85회 지적 재현(loop85 A.md 4~9번 — 1~3번은 동기화 기능을 걷으며 함께 뺐다).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// 창을 띄우지 않고 표·그림 보기를 부르기 위한 최소 DOM: 만든 요소와 건 이벤트를 기억한다
const made = [];
class E {
  constructor(t) { this.tagName = t; this.children = []; this.dataset = {}; this.ev = {}; this.attrs = {}; this.style = {}; this.classList = { add() {}, remove() {}, toggle() {} }; made.push(this); }
  setAttribute(k, v) { this.attrs[k] = v; }
  append(...x) { this.children.push(...x); }
  replaceChildren(...x) { this.children = x; }
  addEventListener(k, f) { this.ev[k] = f; }
  removeEventListener() {}
  replaceWith() {}
  remove() {}
  focus() {}
  querySelector() { return null; }
  getBoundingClientRect() { return { width: 100, height: 100 }; }
  getContext() { return { drawImage() {}, translate() {}, scale() {}, rotate() {} }; }
  toBlob(f) { f(new Blob([this.width + "x" + this.height])); }
}
globalThis.Node = E;
globalThis.window = { addEventListener() {} };
globalThis.document = {
  documentElement: { style: {} }, body: new E("body"), activeElement: null,
  addEventListener() {}, removeEventListener() {},
  createElement: (t) => new E(t), createElementNS: (_, t) => new E(t), createTextNode: (t) => t,
};
globalThis.ResizeObserver = class { observe() {} disconnect() {} };


// ---------- 4. 제목 앵커는 모두 다르다 ----------
test("4: 자동 접미사와 실제 제목·Setext 제목이 앵커를 겹치지 않는다", async () => {
  const { renderMarkdown } = await import(web("markdown.js"));
  const slugs = (t) => renderMarkdown(t).headings.map((x) => x.slug);
  assert.deepEqual(slugs("# A\n# A\n# A-1"), ["a", "a-1", "a-1-1"]);
  assert.deepEqual(slugs("A\n===\n\n# A"), ["a", "a-1"]);
  assert.deepEqual(slugs("# A-1\n# A\n# A"), ["a-1", "a", "a-2"]);
  const html = renderMarkdown("A\n===\n\n# A").html;
  assert.equal((html.match(/id="h-a"/g) || []).length, 1);
});

// ---------- 5. 공백만 든 코드 스팬은 공백 그대로(CommonMark 0.31.2 §6.1) ----------
test("5: 공백만 든 코드 스팬", async () => {
  const { inline } = await import(web("markdown.js"));
  assert.equal(inline("`  `"), "<code>  </code>");
  assert.equal(inline("` `"), "<code> </code>");
  assert.equal(inline("` a `"), "<code>a</code>", "양끝 한 칸 빼기는 그대로");
});

// ---------- 6. 같은 폴더 상대 링크 고치기는 ./ 를 남긴다 ----------
test("6: 이름 바꾸기 뒤 ./ 상대 링크가 볼트 기준 링크로 바뀌지 않는다", async () => {
  const { rewriteLinks, makeResolver, extractLinks } = await import(web("links.js"));
  const old = ["d/s.md", "d/a.md", "b.md"], next = ["d/s.md", "d/b.md", "b.md"];
  const r = rewriteLinks("[x](./a.md)", "d/s.md", old, new Map([["d/a.md", "d/b.md"]]), next);
  assert.equal(r.text, "[x](./b.md)");
  assert.equal(makeResolver(next).resolve(extractLinks(r.text)[0].target, "d/s.md"), "d/b.md");
});

// ---------- 7. 선택 끝이 다음 블록 시작이면 그 블록은 대상이 아니다 ----------
test("7: 다음 블록 시작에서 끝난 선택은 그 블록을 지우지 않는다", async () => {
  const { EditorState } = await import("../../web/vendor/codemirror/codemirror-6.bundle.js");
  const N = await import(web("blocks/notionui.js"));
  for (const [anchor, head] of [[0, 5], [5, 0]]) {
    const v = { state: EditorState.create({ doc: "# A\n\n# B", selection: { anchor, head }, extensions: [N.blockSelField] }), dom: { classList: { toggle() {} } }, dispatch(t) { this.state = this.state.update(t).state; } };
    assert.deepEqual(N.targetStarts(v), [0]);
    N.multiActions.remove(v);
    assert.equal(v.state.doc.toString().includes("# B"), true, `${anchor}→${head}`);
  }
});

// ---------- 8. 표: 바깥 바뀜 뒤 Ctrl+Z 가 옛 내용으로 되돌려 저장하지 않는다 ----------
test("8: CSV 외부 변경 뒤 편집 없는 Ctrl+Z 는 그대로", async () => {
  const { sheetView } = await import(web("fileview.js"));
  const out = [], n0 = made.length;
  const s = sheetView({ path: "x.csv", text: "a,b\n", onChange: (t) => out.push(t) });
  s.setText("REMOTE,NEW\n");
  made.slice(n0).find((e) => e.tagName === "table").ev.keydown({ ctrlKey: true, key: "z", preventDefault() {} });
  assert.equal(s.getText(), "REMOTE,NEW\n");
  assert.deepEqual(out, []);
  s.destroy();
});

// ---------- 9. 그림: 저장 중 더한 편집은 저장 끝나도 '저장 안 됨' ----------
test("9: 그림 저장 중 편집하면 끝난 뒤에도 dirty", async () => {
  const { imageView } = await import(web("fileview.js"));
  const n0 = made.length, mine = () => made.slice(n0);
  let release, saved;
  const v = imageView({ path: "x.png", bytes: new Uint8Array(), neighbors: {}, save: async (b) => { saved = new TextDecoder().decode(b); await new Promise((r) => (release = r)); } });
  const img = mine().find((e) => e.tagName === "img");
  img.naturalWidth = 2; img.naturalHeight = 3; img.ev.load();
  mine().find((e) => e.attrs.title === "좌우 뒤집기").ev.click();
  const saving = mine().find((e) => e.attrs.title === "저장 (Ctrl+S)").ev.click();
  mine().find((e) => e.textContent === "사본으로 저장").ev.click();
  await new Promise(setImmediate);
  mine().find((e) => e.attrs.title === "오른쪽으로 돌리기").ev.click();
  release();
  await saving;
  assert.equal(saved, "2x3");
  assert.equal(v.dirty, true, "저장한 2x3 과 지금 3x2 가 다르다");
  // 편집 없이 저장이 끝나면 깨끗
  const again = mine().find((e) => e.attrs.title === "저장 (Ctrl+S)").ev.click();
  mine().filter((e) => e.textContent === "사본으로 저장").at(-1).ev.click();
  await new Promise(setImmediate);
  release();
  await again;
  assert.equal(v.dirty, false);
});

await run();
