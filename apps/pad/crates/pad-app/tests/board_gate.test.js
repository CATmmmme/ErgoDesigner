// 보드가 기본 화면이 되는 조건(보드 설계서 7.2 첫 줄 — 1단계에는 스위치 '판(시험)', 5단계부터 기본). 동기화 소유 규칙 시험(허브 padarea·노트 sync.js·pad_owned_cases.json)은 동기화를 걷으며(R0752) 뺐다.
// 실행: node --test crates/pad-app/tests/board_gate.test.js
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");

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
