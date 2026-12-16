// R0690 후속: .html 보기 스크립트 끈 경로 기억(htmlscripts.js) + 앱 배선(원문 확인)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";
const { htmlScripts } = await import(web("htmlscripts.js"));

test("기본은 켜짐", () => { const m = htmlScripts(); assert.equal(m.isOn("a.html"), true); assert.equal(m.why("a.html"), null); });
test("사용자가 끄면 그 경로는 꺼진 채(보기를 새로 만들어도), 켜면 다시 켜짐", () => {
  const m = htmlScripts(); m.set("a.html", false);
  assert.equal(m.isOn("a.html"), false); assert.equal(m.why("a.html"), "user"); assert.equal(m.isOn("b.html"), true);
  m.set("a.html", true); assert.equal(m.isOn("a.html"), true);
});
test("지난 탭 다시 열기 경로는 꺼진 채로, 켜면 풀리고 이미 사용자가 끈 것은 그대로", () => {
  const m = htmlScripts(); m.set("u.html", false); m.restore(["r.html", "u.html"]);
  assert.equal(m.isOn("r.html"), false); assert.equal(m.why("r.html"), "restore"); assert.equal(m.why("u.html"), "user");
  m.set("r.html", true); assert.equal(m.isOn("r.html"), true);
  m.restore([]); assert.equal(m.isOn("x.html"), true);
});
test("이름이 바뀌면 새 경로로 옮기고 옛 경로는 비운다(이유도 같이)", () => {
  const m = htmlScripts(); m.set("a.html", false); m.restore(["r.html"]);
  m.move("a.html", "b.html"); m.move("r.html", "s.html"); m.move("없음.html", "c.html");
  assert.deepEqual([m.isOn("a.html"), m.isOn("b.html"), m.why("s.html"), m.isOn("c.html")], [true, false, "restore", true]);
});
test("release: 복원 표시만 푼다(사용자가 끈 것은 그대로)", () => {
  const m = htmlScripts(); m.restore(["r.html"]); m.set("u.html", false);
  m.release("r.html"); m.release("u.html"); m.release("없음.html");
  assert.deepEqual([m.isOn("r.html"), m.isOn("u.html")], [true, false]);
});
test("forget: 지우면 그 경로(폴더면 안쪽 파일도)의 기억을 버리고 이름만 비슷한 것은 건드리지 않는다", () => {
  const m = htmlScripts(); m.set("a/x.html", false); m.restore(["a/y.html"]); m.set("ab/z.html", false); m.set("a.html", false);
  m.forget("a");
  assert.deepEqual([m.isOn("a/x.html"), m.isOn("a/y.html"), m.isOn("ab/z.html"), m.isOn("a.html")], [true, true, false, false]);
  m.forget("a.html"); assert.equal(m.isOn("a.html"), true);
});
test("move: 옮기는 쪽에 기억이 없으면 덮어쓴 새 경로의 옛 기억을 지운다", () => {
  const m = htmlScripts(); m.set("old.html", false); m.move("none.html", "old.html"); assert.equal(m.isOn("old.html"), true);
});
test("볼트를 바꾸면 비운다", () => { const m = htmlScripts(); m.set("a.html", false); m.clear(); assert.equal(m.isOn("a.html"), true); });
test("앱 배선: 다시 열기 복원·이름 바꾸기·볼트 전환·보기 연결이 있다", () => {
  const app = readFileSync(new URL("../../web/js/app.js", import.meta.url), "utf8");
  assert.match(app, /if \(!fresh\) \{[\s\S]{0,900}HTML_SCRIPTS\.restore\(/);
  assert.match(app, /HTML_SCRIPTS\.move\(a, b\)/);
  assert.match(app, /HTML_SCRIPTS\.clear\(\)/);
  assert.match(app, /HTML_SCRIPTS\.forget\(path\)/); // trashPaths
  assert.match(app, /async function closeTab[\s\S]{0,900}HTML_SCRIPTS\.release\(t\.path\)/);
  assert.match(app, /async function openFile[\s\S]{0,400}HTML_SCRIPTS\.release\(path\)/);
  assert.match(app, /scripts: HTML_SCRIPTS\.isOn\(t\.path\), onScripts: \(on\) => HTML_SCRIPTS\.set\(t\.path, on\)/);
});
await run();
