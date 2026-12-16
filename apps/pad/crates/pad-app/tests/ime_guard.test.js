// 한글 조합 Enter·Esc 가드 시험(관리 유닛 요청 2026-12-01). 조합 중(isComposing)·입력기 처리 중(keyCode 229)에 눌린 Enter 는 조합 확정이고 Esc 는 조합 취소라
// 저장·전송·닫기로 새면 안 된다. 입력칸 키 처리기는 맨 앞에서 ime.js 의 isImeKeyEvent(e) 로 넘긴다. 실행: node --test crates/pad-app/tests/ime_guard.test.js
// 윈도 WebView2 의 실제 한글 입력기는 여기서 못 본다(리눅스에는 한글 IME 가 없다) — 이 시험은 키 사건 모양과 처리기 배치만 본다. 화면 처리기별 동작은 각 영역 시험(mysel·selector_evidence·web_app …)이 본다.
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const { isImeKeyEvent } = require("../web/ime.js");

const WEB = path.join(__dirname, "..", "web");
// 입력칸이 아닌 곳(단추·타일·목록·끌기·계산 함수)이거나, 같은 처리기 맨 앞에서 이미 넘긴 줄 — [파일, 줄에 들어 있는 글]
const EXEMPT = [
  ["hover.js", "['Enter',' '].includes(event.key)"],             // 수 조각(포커스 받는 요소) 하이라이트
  ["mathfield.js", 'keys: "Home / End"'],                          // 단축키 도움말 글
  ["regions/drawing.js", "if (e.key === 'Escape') action"],       // handleKey 순수 함수 — 부르는 처리기(box.onkeydown)가 먼저 넘김
  ["regions/sheet.js", 'key === "Enter"'],                         // 칸 이동 계산 함수(key 인자) — 입력 처리기(finish)는 맨 앞에서 넘김
  ["regions/table.js", '"Enter"'],                                 // 이동 계산 함수·같은 처리기 맨 앞에서 넘긴 줄
  ["scene/md-scene.js", 'e.key === "Enter" || e.key === " "'],   // 도식 라벨 단추
  ["workbench/evidence.js", '"aria-keyshortcuts", "Enter"'],       // 보조 기기용 단축키 안내 글(키 처리기 아님)
];
const RE = /["'](Enter|NumpadEnter|Escape|Esc)["']|keyCode\s*===?\s*(13|27)\b/;
const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((n) => n.name === "vendor" ? [] : n.isDirectory() ? walk(path.join(d, n.name)) : n.name.endsWith(".js") ? [path.join(d, n.name)] : []);

test("isImeKeyEvent: 조합 중 또는 keyCode 229 만 참, 보통 키·빈 값은 거짓", () => {
  assert.equal(isImeKeyEvent({ key: "Enter", isComposing: true }), true);
  assert.equal(isImeKeyEvent({ key: "Enter", keyCode: 229 }), true);
  assert.equal(isImeKeyEvent({ key: "Enter", keyCode: 13, isComposing: false }), false);
  assert.equal(isImeKeyEvent({ key: "Escape" }), false);
  assert.equal(isImeKeyEvent(null), false);
  assert.equal(isImeKeyEvent(undefined), false);
});

test("정적: Enter·Esc 를 비교하는 입력칸 처리기는 앞 8줄 안에서 isImeKeyEvent 로 조합 중 키를 넘긴다", () => {
  const bare = [];
  for (const f of walk(WEB)) {
    const rel = path.relative(WEB, f).split(path.sep).join("/");
    if (rel === "ime.js") continue;
    const L = fs.readFileSync(f, "utf8").split("\n");
    L.forEach((l, i) => {
      if (!RE.test(l) || /^\s*\/\//.test(l)) return;
      if (/isImeKeyEvent/.test(L.slice(Math.max(0, i - 8), i + 1).join("\n"))) return;
      if (EXEMPT.some(([f2, frag]) => f2 === rel && l.includes(frag))) return;
      bare.push(`${rel}:${i + 1}  ${l.trim().slice(0, 100)}`);
    });
  }
  assert.deepEqual(bare, [], "조합 중 Enter·Esc 가드가 없는 처리기");
});

test("정적: isImeKeyEvent 정의는 ime.js 하나뿐(다른 파일에 isComposing||229 를 따로 두지 않음)", () => {
  const dup = walk(WEB).filter((f) => !f.endsWith("ime.js") && /isComposing\s*\|\|\s*\w+\.keyCode\s*===?\s*229|keyCode\s*===?\s*229\s*\|\|\s*\w+\.isComposing/.test(fs.readFileSync(f, "utf8")));
  assert.deepEqual(dup.map((f) => path.relative(WEB, f)), []);
});

test("index.html 은 host.js 다음, 이 함수를 쓰는 어느 스크립트보다 먼저 ime.js 를 불러온다", () => {
  const html = fs.readFileSync(path.join(WEB, "index.html"), "utf8");
  const srcs = [...html.matchAll(/<script[^>]*src="([^"]+)"/g)].map((m) => m[1]);
  assert.equal(srcs[0], "host.js");
  assert.equal(srcs[1], "ime.js");
});
