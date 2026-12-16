// 학술팀 54회 지적 재현(loop54 A.md 1~4번). UI 의존성은 최소 가짜 객체, 소스 변환은 메모리에서만.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const made = [];
globalThis.window ??= { addEventListener() {} };
globalThis.document = {
  activeElement: null, addEventListener() {},
  createElement(tag) {
    const n = { tagName: tag.toUpperCase(), children: [], ev: {}, dataset: {}, style: {}, classList: { add() {}, remove() {}, toggle() {}, contains() { return false; } },
      setAttribute() {}, addEventListener(k, f) { (this.ev[k] ??= []).push(f); }, append(...a) { this.children.push(...a); }, replaceChildren(...a) { this.children = a; },
      querySelectorAll() { return []; }, querySelector() { return null; }, contains() { return false; }, isConnected: true };
    made.push(n); return n;
  },
};
const src = (m) => readFileSync(new URL(`../../web/js/${m}`, import.meta.url), "utf8");
const dataModule = (code) => import("data:text/javascript," + encodeURIComponent(code));

// ---------- 1. panes: 늦게 끝난 그리기가 다음 칸 보기를 덮지 않는다 ----------
test("1: 앞 그리기가 오래 걸려도 마지막 요청 칸의 보기", async () => {
  const code = src("panes/panes.js").replace("../ui.js", web("ui.js")).replace("../ime.js", web("ime.js")).replace("./tree.js", web("panes/tree.js")) + "\nexport function mountFake(){panesEl={}}";
  const P = await dataModule(code);
  const realTimeout = globalThis.setTimeout;
  globalThis.setTimeout = (f, ms, ...a) => realTimeout(f, ms >= 5000 ? 0 : ms, ...a); // 감시 시간(5초)을 기다리지 않고 바로
  try {
    const S = { view: null, ws: { tabs: [{ path: "A", pane: "a" }, { path: "B", pane: "b" }], active: 0, layout: { root: { type: "split", dir: "row", sizes: [1, 1], children: [{ type: "leaf", id: "a" }, { type: "leaf", id: "b" }] } } } };
    P.setPanesHost({ S, setViewHost() {}, afterFocus() {}, saveWorkspace() {}, async showTabNow(i) { if (i === 0) await new Promise((r) => realTimeout(r, 50)); S.view = { path: S.ws.tabs[i].path }; } });
    P.attachPanes(S.ws); P.mountFake();
    await Promise.all([P.paneShow(0, true), P.paneShow(1, true)]);
    await new Promise((r) => realTimeout(r, 80));
    assert.deepEqual({ focused: P.__panes.focused, view: S.view.path }, { focused: "b", view: "B" });
  } finally { globalThis.setTimeout = realTimeout; }
});

// ---------- 2. props: 미리보기 칸 속성 바꾸기는 최신 본문 위에서 ----------
test("2: 다른 칸에서 본문이 바뀐 뒤 미리보기 속성 체크 — 본문 NEW 유지", async () => {
  const P = await import(web("props/panel.js"));
  const T = await import(web("panes/panes.js"));
  const S = { view: null, ws: { tabs: [{ path: "n.md", pane: "p" }], active: 0, layout: { root: { type: "leaf", id: "p" } } } };
  T.setPanesHost({ S }); T.attachPanes(S.ws);
  let live = "---\ndone: false\n---\nOLD";
  made.length = 0;
  P.mountNoteProps(document.createElement("div"), { path: "n.md", text: live, latest: () => live, apply: (t) => { live = t; } });
  await Promise.resolve();
  S.view = { path: "n.md", previewEl: {} };
  live = live.replace("OLD", "NEW");
  T.paneDocSync("n.md", live, true);
  const c = made.filter((n) => n.type === "checkbox").at(-1);
  c.checked = true;
  for (const f of c.ev.change) f();
  assert.equal(live, "---\ndone: true\n---\nNEW");
});

// ---------- 3. blocks/model: 목록 안 들여 쓴 코드 펜스는 한 블록 ----------
test("3: 목록 항목 안 펜스 안쪽 줄을 고르면 펜스 전체", async () => {
  const { parseBlocks, blockAtLine, moveBlock } = await import(web("blocks/model.js"));
  const f = "```", t = ["- parent", "    " + f + "js", "    a", "", "    b", "    " + f, "", "# Other"].join("\n");
  const b = blockAtLine(parseBlocks(t), 4);
  assert.deepEqual([b.kind, b.start, b.end, b.lang], ["code", 1, 5, "js"]);
  // 펜스 통째로(여는 줄~닫는 줄) 옮겨지고, 맨 위 단계로 가면 들여쓰기는 moveBlock 규칙대로 벗겨진다
  assert.equal(moveBlock(t, b.start, 7, "after").text, ["- parent", "", "# Other", "", f + "js", "a", "", "b", f].join("\n"));
  // 들여쓰기 0칸 펜스·4칸 들여쓴 코드(목록 밖)는 그대로
  assert.equal(parseBlocks([f, "x", f].join("\n")).blocks[0].kind, "code");
  assert.equal(parseBlocks(["    " + f, "x"].join("\n")).blocks[0].kind, "paragraph");
});

// ---------- 4. blocks/handle: 끄는 동안 문서가 바뀌면 끌기를 그만둔다 ----------
test("4: 끌기 중 앞에 줄이 들어오면 다른 블록을 옮기지 않는다", async () => {
  const { moveBlock, minimalChange } = await import(web("blocks/model.js"));
  const s = src("blocks/handle.js");
  const C = Function("moveBlock", "minimalChange", s.slice(s.indexOf("function applyResult"), s.indexOf("/** 열 안 블록")).replace("export const", "const") + s.slice(s.indexOf("class HandlePlugin"), s.indexOf("/** 손잡이 +")) + ";return HandlePlugin")(moveBlock, minimalChange);
  let text = "# A\n\n# B\n\n# C";
  const view = { state: { doc: { toString: () => text } }, dom: { classList: { remove() {} } }, dispatch({ changes: c }) { text = text.slice(0, c.from) + c.insert + text.slice(c.to); }, focus() {} };
  const cls = { classList: { remove() {} } };
  const p = Object.assign(Object.create(C.prototype), { view, drop: cls, handle: cls, plus: cls, drag: { src: { type: "block", start: 2 }, moved: true, target: { type: "flow", line: 6, where: "after" } } });
  text = "# X\n\n" + text;
  p.update({ docChanged: true });
  p.up({});
  assert.equal(text, "# X\n\n# A\n\n# B\n\n# C", "끌기 취소 — 아무 블록도 옮기지 않는다");
  assert.equal(p.drag, null);
});

run();
