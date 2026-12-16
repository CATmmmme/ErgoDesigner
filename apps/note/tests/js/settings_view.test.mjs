// 설정 창 갈래 배치(사용자 2026-10-25 "노션이나 옵시디언 설정창을 참고해서 카테고리를 나누거나, ui배치를 개선"):
// 찾기 맞춤·갈래 키보드 이동·바뀐 값 보기(저장 단추 흐리기)·app.js 연결(설정 키 그대로)·칸 뒤 흐림 뺌.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";
const V = await import(web("ui/settingsview.js"));
const read = (p) => readFileSync(new URL("../../" + p, import.meta.url), "utf8");

test("찾기: 낱말마다 이름·설명·갈래 이름에서, 대소문자 무시, 빈 찾기는 다 맞음", () => {
  const row = { name: "실시간 미리보기", desc: "커서 없는 줄은 md 기호를 숨겨요" };
  assert.equal(V.rowMatches(row, "편집기", ""), true);
  assert.equal(V.rowMatches(row, "편집기", "미리"), true);
  assert.equal(V.rowMatches(row, "편집기", "MD 숨겨"), true);
  assert.equal(V.rowMatches(row, "편집기", "편집기"), true);
  assert.equal(V.rowMatches(row, "편집기", "배경"), false);
  assert.equal(V.rowMatches({ name: "볼트" }, "정보", "볼트 없는말"), false);
});

test("갈래 키보드: ↑↓ 는 돌고 Home·End, 다른 키는 null", () => {
  const ids = ["look", "editor", "files"];
  assert.equal(V.nextCat(ids, "look", "ArrowDown"), "editor");
  assert.equal(V.nextCat(ids, "files", "ArrowDown"), "look");
  assert.equal(V.nextCat(ids, "look", "ArrowUp"), "files");
  assert.equal(V.nextCat(ids, "editor", "Home"), "look");
  assert.equal(V.nextCat(ids, "editor", "End"), "files");
  assert.equal(V.nextCat(ids, "editor", "a"), null);
  assert.equal(V.nextCat([], "x", "ArrowDown"), null);
});

test("바뀐 값 보기: 체크·값이 바뀌면 달라지고 찾기 칸은 빼고 본다", () => {
  const el = (type, v, cls = "") => ({ type, value: v, checked: v === true, classList: { contains: (c) => cls.split(" ").includes(c) } });
  const a = el("checkbox", true), b = el("text", "틀"), q = el("search", "", "input set-search");
  const base = V.controlState([a, b, q]);
  q.value = "찾는 말";
  assert.equal(V.controlState([a, b, q]), base, "찾기 칸은 무시");
  const col = el("color", "#2f86ff", "set-instant"), base2 = V.controlState([a, b, col]);
  col.value = "#ff5c8a";
  assert.equal(V.controlState([a, b, col]), base2, "고르면 바로 저장되는 대표색 칸은 저장 단추 상태에 안 든다(R0660)");
  a.checked = false;
  assert.notEqual(V.controlState([a, b, q]), base);
});

test("app.js: 갈래 여섯·설정 키 그대로·저장 단추 흐리기·마지막 갈래 기억", () => {
  const app = read("web/js/app.js");
  for (const c of ['id: "look"', 'id: "editor"', 'id: "files"', 'id: "sync"', 'id: "graph"', 'id: "about"']) assert.ok(app.includes(c), c);
  for (const k of ["S.settings.templateFolder =", "S.settings.newNoteFolder =", "S.settings.showHidden = hidden.checked", "S.settings.livePreview = live.checked", "setRawEditPref(rawEdit.checked)", "bgSet.save()"]) assert.ok(app.includes(k), k);
  assert.match(app, /saveBtn\.disabled = controlState\(ctls\) === base/);
  assert.match(app, /start: full \? localStorage\.getItem\(CAT_KEY\)/); // 디자이너 밖 단독판만 마지막 갈래를 기억한다(안에서는 그래프·정보 두 갈래뿐 — R0746 나2)
  assert.equal(V.CAT_KEY, "odyssey.settings.cat");
});

test("칸 뒤 흐림 없음(R0645): 앱 CSS 어디에도 backdrop-filter 흐림이 없고 glass 막대·토큰도 없다", () => {
  assert.doesNotMatch(read("web/js/ui/cardbg.js"), /glass/);
  assert.doesNotMatch(read("web/css/theme.css"), /--bgimg-glass|--float-blur/);
  for (const f of ["app.css", "deep.css", "loop.css"]) assert.doesNotMatch(read("web/css/" + f).replace(/\/\*[\s\S]*?\*\//g, ""), /backdrop-filter: *blur|data-glass/, f); // 떠 있는 창은 불투명 판(R0645)
});

test("정보 갈래에 저작권 표시 한 줄(R0670)", () => {
  const app = read("web/js/app.js");
  const about = app.slice(app.indexOf('id: "about"'));
  assert.ok(about.includes('{ name: "저작권", desc: "© 2026 Moon. 무상 사용 허락, 보증 없음." }'));
});

await run();
