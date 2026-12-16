// 학술팀 81회 지적 재현(loop81 A.md 1~6번).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// 창·이모지 칸을 띄우지 않고 부르기 위한 최소 DOM: 만든 요소와 건 이벤트를 기억한다
const made = [];
class E {
  constructor(tag = "") { this.tagName = String(tag).toUpperCase(); this.children = []; this.dataset = {}; this.style = {}; this.on = {}; this.classList = { add() {}, remove() {}, toggle() {} }; made.push(this); }
  append(...x) { this.children.push(...x); }
  replaceChildren(...x) { this.children = x; }
  setAttribute() {}
  addEventListener(t, f) { (this.on[t] ??= []).push(f); }
  removeEventListener() {}
  querySelector() { return null; }
  remove() {}
  focus() {}
  contains() { return false; }
  getBoundingClientRect() { return { width: 0, height: 0 }; }
}
const docOn = {};
globalThis.Node ??= E;
globalThis.window ??= { addEventListener() {} };
globalThis.innerWidth = globalThis.innerHeight = 800;
globalThis.document ??= {
  body: new E("body"), activeElement: null,
  addEventListener(t, f) { (docOn[t] ??= []).push(f); },
  removeEventListener(t, f) { const a = docOn[t] || []; if (a.includes(f)) a.splice(a.indexOf(f), 1); },
  createElement: (t) => new E(t), createElementNS: (_, t) => new E(t), createTextNode: () => new E("#text"),
};
const key = (k, target, extra = {}) => { const e = { key: k, target, defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {}, ...extra }; return e; };

// ---------- 1. 창: 초점이 단추·링크면 Enter 를 가로채지 않는다 ----------
test("1: 취소 단추에서 Enter 는 저장 단추를 누르지 않고, 입력칸 Enter 는 기본 단추", async () => {
  const { dialog } = await import(web("ui.js"));
  const buttons = [{ label: "취소", value: false }, { label: "저장", kind: "primary", enter: true, value: true }];
  const n0 = (docOn.keydown || []).length;
  const p = dialog({ body: new E("div"), buttons });
  const onKey = docOn.keydown[n0];
  for (const tagName of ["BUTTON", "A"]) {
    const e = key("Enter", { tagName });
    onKey(e);
    assert.equal(e.defaultPrevented, false, tagName + " 는 스스로 눌린다");
  }
  onKey(key("Escape", { tagName: "BUTTON" }));
  assert.equal(await p, null, "Enter 로 저장되지 않았다");
  const p2 = dialog({ body: new E("div"), buttons });
  docOn.keydown.at(-1)(key("Enter", { tagName: "INPUT" }));
  assert.equal(await p2, true, "입력칸 Enter 는 기본 단추");
});

// ---------- 2. 이모지 찾기: 한글 조합 확정 Enter 는 고르지 않는다 ----------
test("2: isComposing Enter 는 이모지를 고르지 않는다", async () => {
  const { pickEmoji } = await import(web("blocks/emoji.js"));
  const picked = [];
  const n0 = made.length;
  pickEmoji(0, 0, (v) => picked.push(v));
  const search = made.slice(n0).find((x) => x.tagName === "INPUT" && x.on.keydown);
  search.value = "메모";
  search.on.keydown[0](key("Enter", search, { isComposing: true }));
  assert.deepEqual(picked, []);
  search.on.keydown[0](key("Enter", search));
  assert.deepEqual(picked, ["📝"], "조합이 끝난 Enter 는 그대로 고른다");
});

// ---------- 3. 콜아웃 아이콘 자르기는 코드 포인트 단위 ----------
test("3: 긴 아이콘을 서로게이트 쌍 가운데서 자르지 않는다", async () => {
  const { setCalloutIcon, calloutIcon } = await import(web("blocks/notion.js"));
  const s = setCalloutIcon("> [!note] body", "a".repeat(15) + "😀");
  assert.equal(s.isWellFormed(), true);
  assert.equal(calloutIcon(s), "a".repeat(15) + "😀", "16 코드 포인트는 그대로");
  assert.equal(calloutIcon(setCalloutIcon("> [!note] body", "😀".repeat(20))), "😀".repeat(16));
});

// ---------- 5. 인용 안 제목 뒤 > 없는 줄은 인용 밖(CommonMark 5.1 게으른 이어 쓰기는 문단만) ----------
test("5: 인용 제목 블록을 지워도 뒤 본문은 남는다", async () => {
  const { deleteBlock, parseBlocks } = await import(web("blocks/model.js"));
  assert.equal(deleteBlock("> # title\noutside", 0).text, "outside");
  const ends = (t) => parseBlocks(t).blocks.map((b) => [b.kind, b.start, b.end]);
  assert.deepEqual(ends("> # t\noutside"), [["quote", 0, 0], ["paragraph", 1, 1]]);
  assert.deepEqual(ends("> ***\noutside"), [["quote", 0, 0], ["paragraph", 1, 1]], "구분선 뒤도 밖");
  assert.deepEqual(ends("> ```\n> code\noutside"), [["quote", 0, 1], ["paragraph", 2, 2]], "펜스 안 줄 뒤도 밖");
  assert.deepEqual(ends("> foo\nlazy"), [["quote", 0, 1]], "문단 뒤는 게으른 이어 쓰기");
  assert.deepEqual(ends("> > foo\nlazy"), [["quote", 0, 1]], "겹 인용 문단도");
  assert.deepEqual(ends("> - foo\nlazy"), [["quote", 0, 1]], "인용 안 목록 항목 문단도");
  // 같은 원인: 목록 항목 제목 뒤 들여 쓰지 않은 줄도 항목 밖(CommonMark 5.2)
  assert.deepEqual(ends("- # t\noutside"), [["list", 0, 0], ["paragraph", 1, 1]]);
  assert.deepEqual(ends("- a\nlazy"), [["list", 0, 1]], "문단 항목은 게으른 이어 쓰기 그대로");
});

// ---------- 6. ~~~ 펜스 정보 문자열의 백틱은 허용(CommonMark 4.5) ----------
test("6: 정보 문자열에 백틱이 든 ~~~ 펜스", async () => {
  const { deleteBlock, parseBlocks } = await import(web("blocks/model.js"));
  const t = "~~~ a`b\n## literal\n~~~\n\n# after";
  assert.deepEqual(parseBlocks(t).blocks.map((b) => [b.kind, b.start, b.end]), [["code", 0, 2], ["heading", 4, 4]]);
  assert.equal(deleteBlock(t, 0).text.includes("# after"), true);
  assert.equal(parseBlocks("``` a`b\nx").blocks[0].kind, "paragraph", "백틱 펜스의 정보 문자열엔 백틱 금지 그대로");
  // 같은 원인: 읽기 보기 렌더러의 같은 정규식
  const { renderMarkdown } = await import(web("markdown.js"));
  const html = renderMarkdown(t).html;
  assert.equal(/<h2/.test(html), false, "펜스 안 ## 는 제목이 아니다");
  assert.equal(/<h1[^>]*>after<\/h1>/.test(html), true, "닫는 펜스 뒤 제목은 그대로");});

await run();
