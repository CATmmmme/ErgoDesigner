// 명령 팔레트 웹(shell/web/tabs/palette.js·ui/paletterows.js, R0746 나3) 단위 시험. 실행: node test/palette_check.mjs
// (1) 탭 웹 스크립트가 모두 문법이 맞는다 — 괄호 하나가 틀려 팔레트 탭이 통째로 비었던 일(캡처로 발견)을 막는다  (2) 줄 만들기·찾기
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";

const root = new URL("../shell/web/", import.meta.url).pathname;
for (const dir of ["tabs", "ui", ""]) {
  for (const f of fs.readdirSync(root + dir).filter((n) => n.endsWith(".js"))) {
    try { execFileSync("node", ["--input-type=module", "--check"], { input: fs.readFileSync(`${root}${dir}/${f}`), stdio: ["pipe", "pipe", "pipe"] }); }
    catch (e) { assert.fail(`${dir}/${f} 문법 오류: ${String(e.stderr).split("\n").slice(0, 4).join(" | ")}`); }
  }
}

const { matches, buildRows } = await import("../shell/web/ui/paletterows.js");
const tabs = [{ id: "note", title: "노트" }, { id: "pad", title: "패드" }];
const cmds = [{ app: "pad", app_title: "패드", id: "new", title: "새 문서", key: "Ctrl+N" }, { app: "note", app_title: "노트", id: "설정", title: "설정" }];
let r = buildRows(tabs, cmds, "");
assert.equal(r.length, 4);
assert.deepEqual(r.map((x) => x.kind), ["tab", "tab", "cmd", "cmd"]);
assert.deepEqual(buildRows(tabs, cmds, "패드").map((x) => x.title), ["패드 탭으로 가기", "새 문서"], "앱 이름도 찾는다");
assert.deepEqual(buildRows(tabs, cmds, "새 ctrl").length, 0, "낱말 모두가 이름·앱 이름에 있어야 한다(키 글은 안 찾는다)");
assert.ok(matches({ title: "새 문서", group: "패드" }, "문서 패드"), "낱말 순서는 상관없다");
assert.equal(buildRows(tabs, cmds, "없는말").length, 0);
assert.deepEqual(r[2], { kind: "cmd", group: "패드", title: "새 문서", key: "Ctrl+N", tab: "pad", id: "new" });
console.log("palette_check: 통과");
