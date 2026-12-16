// 찾기 탭 group() 의 '맞는 것이 없어요' 문구 시험(R0740 결함 2회차 1): 결과가 있는 칸에는 그 문구가 같이 뜨면 안 된다.
// search.js 의 group() 원문을 그대로 떼어 가짜 el 로 돌린다.   node test/search_group_check.mjs
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
const src = readFileSync(fileURLToPath(new URL("../shell/web/tabs/search.js", import.meta.url)), "utf8");
const m = src.match(/function group\(app, label\) \{[\s\S]*?\n\}/);
if (!m) { console.error("group() 를 못 찾았다"); process.exit(1); }
const el = (tag, attrs, ...kids) => ({ tag, cls: (attrs && attrs.class) || "", text: kids.filter((k) => typeof k === "string").join(""), kids, append(x) { this.kids.push(x); } });
const row = (it) => el("button", { class: "item" }, it.title);
const stateWord = (p) => `${p.items.length}건`;
const lines = (p) => {
  const S = { parts: new Map([["note", p]]) };
  return new Function("S", "el", "row", "stateWord", m[0] + "; return group;")(S, el, row, stateWord)("note", "노트").kids.map((k) => `${k.cls}:${k.text}`);
};
const none = (l) => l.some((s) => s.includes("맞는 것이 없어요"));
const cases = [
  ["결과 있음 + more 없음", { status: "ok", items: [{ title: "축" }] }, (l) => !none(l)],
  ["결과 있음 + more 있음", { status: "ok", items: [{ title: "축" }], more: 3 }, (l) => !none(l) && l.some((s) => s.includes("3건 더 있어요"))],
  ["결과 없음 + more 없음", { status: "ok", items: [] }, (l) => none(l)],
  ["결과 없음 + more 있음", { status: "ok", items: [], more: 2 }, (l) => !none(l) && l.some((s) => s.includes("2건 더 있어요"))],
  ["오류 칸", { status: "error", message: "x", items: [] }, (l) => !none(l)],
];
let bad = 0;
for (const [name, p, ok] of cases) { const l = lines(p); if (!ok(l)) { bad++; console.error("실패:", name, JSON.stringify(l)); } }
console.log(JSON.stringify({ ok: bad === 0, cases: cases.length, bad }));
process.exit(bad ? 1 : 0);
