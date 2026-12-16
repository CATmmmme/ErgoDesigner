// 찾기 탭 open() 시험(R0745): 글자가 맞은 줄(text·both·표지 없음)은 검색어를 find 로 넘기고, 뜻만 맞은 줄(sense, R0740)은 안 넘긴다. 링크(uri)는 늘 그대로.
// search.js 의 open() 원문을 그대로 떼어 가짜 api 로 돌린다.   node test/search_open_check.mjs
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
const src = readFileSync(fileURLToPath(new URL("../shell/web/tabs/search.js", import.meta.url)), "utf8");
const m = src.match(/async function open\(it\) \{[\s\S]*?\n\}/);
if (!m) { console.error("open() 를 못 찾았다"); process.exit(1); }
const run = async (it, q) => {
  const calls = [];
  const api = async (cmd, args) => { calls.push([cmd, args]); };
  await new Function("S", "api", "toast", m[0] + "; return open;")({ q }, api, () => {})(it);
  return calls;
};
const cases = [
  ["글자 줄", { uri: "ergo://note/a.md", via: "text" }, "축 지름", { uri: "ergo://note/a.md", find: "축 지름" }],
  ["글자·뜻 줄", { uri: "ergo://pad/a.odboard#r1", via: "both" }, "축", { uri: "ergo://pad/a.odboard#r1", find: "축" }],
  ["판 카드 제목 줄(5단계: 카드 첫 영역에 붙은 제목이 글자로 맞음)", { uri: "ergo://pad/보드.odboard#r3", via: "text" }, "구동부", { uri: "ergo://pad/보드.odboard#r3", find: "구동부" }],
  ["표지 없는 줄(뜻 찾기 꺼짐)", { uri: "ergo://hub/memo/m1" }, "축", { uri: "ergo://hub/memo/m1", find: "축" }],
  ["뜻만 맞은 줄", { uri: "ergo://note/b.md#h", via: "sense" }, "부하", { uri: "ergo://note/b.md#h" }],
];
let bad = 0;
for (const [name, it, q, want] of cases) {
  const c = await run(it, q);
  const ok = c.length === 1 && c[0][0] === "ergo_open" && JSON.stringify(c[0][1]) === JSON.stringify(want);
  if (!ok) { bad++; console.error("실패:", name, JSON.stringify(c)); }
}
console.log(JSON.stringify({ ok: bad === 0, cases: cases.length, bad }));
process.exit(bad ? 1 : 0);
