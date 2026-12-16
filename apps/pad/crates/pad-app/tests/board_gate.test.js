// 보드가 기본 화면이 되는 조건(보드 설계서 7.2 첫 줄 — 1단계에는 스위치 '판(시험)', 5단계부터 기본): 판 파일(`.odboard`)이 노트 영역으로 새지 않게 동기화 소유 규칙 셋에 판이 들어 있어야 한다.
// 셋 — 허브 `todosync::padarea::DOC_EXTS`(Rust)·노트 `web/js/sync.js` 의 패드 확장자·둘이 같이 보는 대조표 `pad_owned_cases.json`. 하나라도 빠지면 이 시험이 떨어져 합치지 않는다.
// 실행: node --test crates/pad-app/tests/board_gate.test.js
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");

const apps = path.join(__dirname, "..", "..", "..", "..");
const read = (...p) => fs.readFileSync(path.join(apps, ...p), "utf8");

test("판 소유 규칙: 허브 padarea 가 .odboard 를 패드 문서로 본다", () => {
  const src = read("hub", "crates", "core", "src", "todosync", "padarea.rs");
  const m = /const DOC_EXTS: \[&str; \d+\] = \[([^\]]*)\];/.exec(src);
  assert.ok(m, "padarea.rs 에 DOC_EXTS 가 없다");
  assert.ok(m[1].includes('"odboard"'), m[1]);
});

test("판 소유 규칙: 노트 sync.js 가 .odboard 와 그 저널을 패드 몫으로 본다", () => {
  const src = read("note", "web", "js", "sync.js");
  assert.match(src, /const padDocName = \(n\) =>[^\n]*hasExt\(n, "odboard"\)/);
  assert.ok(src.includes('lower.endsWith(".odboard.journal")'), "판 저널은 기기 전용 — 올리지 않는다");
});

test("판 소유 규칙: 대조표에 판·판 저널·판 그림 자산이 패드 몫으로 들어 있다", () => {
  const cases = JSON.parse(read("note", "tests", "js", "pad_owned_cases.json"));
  for (const p of ["보드.odboard", "a/b.odboard.journal", "보드.odboard.assets/{H64}"]) assert.ok(cases.owned.includes(p), p);
});

test("5단계: 판이 기본 화면 — 스위치 칸·단추가 없고 새 문서는 새 판이다", () => {
  const src = fs.readFileSync(path.join(__dirname, "..", "web", "app.js"), "utf8");
  assert.ok(!src.includes("BOARD_KEY") && !src.includes("boardSwitchOn") && !src.includes("board-switch"), "스위치 잔재");
  assert.match(src, /const boardFor = \(summary\) => !!boardUI && isBoardSummary\(summary\);/);
  assert.match(src, /invoke\("doc_new", \{ board: true \}\)/);
});

test("결함 찾기 1회차 1: 경로 없는 판의 저장 대화상자는 판이다 — Ctrl+S·바깥 변경 '다른 이름'·새 판 모두 board:true", () => {
  const src = fs.readFileSync(path.join(__dirname, "..", "web", "app.js"), "utf8");
  assert.match(src, /const save = \(board\) => invoke\("dialog_save_doc", board \? \{ board: true \} : \{\}\);/);
  assert.match(src, /async function writeDoc\(id, known, picked, board = false\)/);
  assert.match(src, /path = await save\(board\);/, "바깥 변경 다른 이름 저장");
  assert.match(src, /const board = !!doc\.board;\s+const path = known \|\| \(await save\(board\)\);/, "saveDoc");
  assert.match(src, /writeDoc\(id, known, path, board\)/);
  assert.match(src, /writeDoc\(s\.id, null, path, true\)/, "새 판");
});
