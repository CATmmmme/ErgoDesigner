// 한글 조합 Enter·Esc 가드 시험(관리 유닛 요청 2026-12-01). 조합 중(isComposing)·입력기 처리 중(keyCode 229)에 눌린 Enter 는 조합 확정이고 Esc 는 조합 취소라
// 저장·확정·닫기로 새면 안 된다. 입력칸 키 처리기는 맨 앞에서 web/js/ime.js 의 isImeKeyEvent(e) 로 넘긴다(학술팀 81회 6bb5854 의 공용판).
// 윈도 WebView2 의 실제 한글 입력기는 여기서 못 본다(리눅스에는 한글 IME 가 없다) — 이 시험은 키 사건 모양과 처리기 배치만 본다.
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { test, run, web } from "./harness.mjs";

const ROOT = fileURLToPath(new URL("../../web/js", import.meta.url));
// 입력칸이 아닌 곳(단추·목록 줄·탭·끌기)이거나, 같은 처리기 맨 앞에서 이미 넘긴 줄 — [파일, 줄에 들어 있는 글, 까닭]
const EXEMPT = [
  ["app.js", '["Esc", "창·메뉴 닫기"]', "단축키 도움말 글"],
  ["app.js", 'if (e.key === "Enter") it.click();', "즐겨찾기 줄(입력칸 아님)"],
  ["app.js", 'k === "Enter" && !mod', "트리 줄 키(입력칸 아님)"],
  ["app.js", 'k === "Escape" && TS.clip', "트리 줄 키(입력칸 아님)"],
  ["app.js", 'if (e.key === "Enter") open();', "목록 줄"],
  ["app.js", 'if (e.key === "Enter") openFile(p);', "목록 줄"],
  ["blocks/handle.js", 'e.key === "Enter" || e.key === " "', "블록 손잡이 단추"],
  ["blocks/livepreview.js", 'e.key === "Enter" || e.key === " "', "표 손잡이 단추"],
  ["blocks/notionui.js", 'e.key === "Escape"', "NotionKeys.key 맨 앞(isImeKeyEvent)에서 넘김"],
  ["blocks/notionui.js", 'e.key === "Enter"', "NotionKeys.key 맨 앞(isImeKeyEvent)에서 넘김"],
  ["canvasview.js", 'else if (e.key === "Escape") { this.sel.clear()', "입력·글칸 대상은 위에서 돌려보냄(캔버스 선택 풀기)"],
  ["db/rowui.js", "e.key === 'Escape' && ra(ctx)", "입력·글칸 대상은 맨 앞에서 돌려보냄(행 선택 풀기)"],
  ["db/popclose.js", 'key: "Escape"', "닫기 키를 보내는 쪽(처리기 아님) — 받는 칸의 처리기가 조합 가드를 한다"],
  ["editor.js", 'key: "Escape", run', "CodeMirror 키맵 — view.composing 으로 넘김"],
  ["fileview.js", 'cropMode && k ===', "그림 자르기 무대(입력칸 아님)"],
  ["panes/panes.js", 'if (e.key === "Enter") H.showTab', "탭 요소"],
  ["pdfviewer.js", 'e.key === "Escape" && !popup.hidden', "PDF 팝업(입력칸 아님)"],
  ["props/panel.js", 'e.key === "Enter") { e.preventDefault(); row.querySelector', "속성 줄 요소(target === row)"],
  ["props/panel.js", 'e.key === "Escape") { selected.clear()', "속성 줄 요소(target === row)"],
];
const RE = /["'](Enter|NumpadEnter|Escape|Esc)["']|keyCode\s*===?\s*(13|27)\b/;
const walk = (d) => readdirSync(d).flatMap((n) => { const p = join(d, n); return statSync(p).isDirectory() ? walk(p) : p.endsWith(".js") ? [p] : []; });

test("isImeKeyEvent: 조합 중 또는 keyCode 229 만 참, 보통 키·빈 값은 거짓", async () => {
  const { isImeKeyEvent } = await import(web("ime.js"));
  assert.equal(isImeKeyEvent({ key: "Enter", isComposing: true }), true);
  assert.equal(isImeKeyEvent({ key: "Enter", keyCode: 229 }), true);
  assert.equal(isImeKeyEvent({ key: "Enter", keyCode: 13, isComposing: false }), false);
  assert.equal(isImeKeyEvent({ key: "Escape" }), false);
  assert.equal(isImeKeyEvent(null), false);
});

test("정적: Enter·Esc 를 비교하는 입력칸 처리기는 앞 8줄 안에서 isImeKeyEvent 로 조합 중 키를 넘긴다", () => {
  const bare = [];
  for (const f of walk(ROOT)) {
    const rel = relative(ROOT, f).split(sep).join("/");
    if (rel === "ime.js") continue;
    const L = readFileSync(f, "utf8").split("\n");
    L.forEach((l, i) => {
      if (!RE.test(l) || /^\s*\/\//.test(l)) return;
      if (/isImeKeyEvent/.test(L.slice(Math.max(0, i - 8), i + 1).join("\n"))) return;
      if (EXEMPT.some(([f2, frag]) => f2 === rel && l.includes(frag))) return;
      bare.push(`${rel}:${i + 1}  ${l.trim().slice(0, 100)}`);
    });
  }
  assert.deepEqual(bare, [], "조합 중 Enter·Esc 가드가 없는 처리기");
});

test("정적: 조합 검사(isComposing||229)는 ime.js 하나뿐 — 다른 파일에 따로 두지 않는다", () => {
  const dup = walk(ROOT).filter((f) => !f.endsWith(`${sep}ime.js`) && /\b(?:e|ev|event)\.isComposing\b|keyCode\s*===?\s*229/.test(readFileSync(f, "utf8")));
  assert.deepEqual(dup.map((f) => relative(ROOT, f)), []);
});

// ---- 화면: 공용 대화 상자(ui.js dialog) — Esc 닫기·Enter 기본 단추가 조합 중에는 일어나지 않는다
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
const key = (k, target, extra = {}) => ({ key: k, target, defaultPrevented: false, preventDefault() { this.defaultPrevented = true; }, stopPropagation() {}, ...extra });

test("대화 상자: 조합 중(isComposing·keyCode 229) Enter·Esc 는 확정도 취소도 아니다, 조합 아닌 키는 그대로", async () => {
  const { dialog } = await import(web("ui.js"));
  const buttons = [{ label: "취소", value: false }, { label: "저장", kind: "primary", enter: true, value: true }];
  const n0 = (docOn.keydown || []).length;
  let settled = "대기";
  const p = dialog({ body: new E("div"), buttons }).then((v) => { settled = v; return v; });
  const onKey = docOn.keydown[n0];
  for (const extra of [{ isComposing: true }, { keyCode: 229 }]) for (const k of ["Enter", "Escape"]) {
    const e = key(k, { tagName: "INPUT" }, extra);
    onKey(e);
    assert.equal(e.defaultPrevented, false, `${k} ${JSON.stringify(extra)} 는 조합 몫`);
  }
  await new Promise((r) => setImmediate(r));
  assert.equal(settled, "대기", "조합 중 키로는 닫히지 않았다");
  onKey(key("Enter", { tagName: "INPUT" }));
  assert.equal(await p, true, "조합 아닌 Enter 는 기본 단추");
});

await run();
