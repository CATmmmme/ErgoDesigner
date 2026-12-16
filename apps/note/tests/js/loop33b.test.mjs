// 학술팀 33회 지적(loop33 A.md 1·8·9·10·11·12·13번) 재현: DB 설정 읽기 오류, 날짜(0~99년·달력), 속성 이름 바꾸기와 수식, CSV 구분자·손상 입력
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
import { dom, byTag } from "./db/dom.mjs";

globalThis.document ??= { addEventListener() {} }; // fileview.js 가 ui.js 를 불러올 때 문서·창 이벤트를 건다 — 순수 함수만 시험
globalThis.window ??= { addEventListener() {} };
const { mountFolderPage } = await import(web("db/folderpage.js"));
const { starterConfig, stringifyConfig, schemaOf } = await import(web("db/dbconfig.js"));
const { computeRows, formatDateValue, coerceValue, parseDateValue } = await import(web("db/props.js"));
const { normalizeNotes } = await import(web("db/query.js"));
const { compileFormula, evaluateFormula, renameFormulaProp } = await import(web("db/formula.js"));
const { parseCsv, csvDelim, toCsv } = await import(web("fileview.js"));

const tick = () => new Promise(setImmediate);
const calc = (src) => { const c = compileFormula(src); if (c.error) throw new Error(c.error); return evaluateFormula(c.ast); };

test("1: 설정 읽기가 파일 없음이 아닌 오류로 실패하면 기본 설정을 쓰지 않는다", async () => {
  const { host } = dom();
  const writes = [];
  const page = mountFolderPage(host, "db", { getNotes: () => new Map(), readText: async () => { throw Object.assign(new Error("EACCES"), { code: "EACCES" }); }, writeText: async (p, t) => writes.push(p) });
  await tick();
  assert.equal(writes.length, 0, "읽지 못한 기존 설정을 덮어쓰면 안 된다");
  assert.match(host.textContent, /EACCES/u, "오류를 보인다");
  page.destroy();
});
test("1: 설정 파일이 정말 없으면(hasFile false) 지금처럼 만든다", async () => {
  const { host } = dom();
  const writes = [];
  const page = mountFolderPage(host, "db", { getNotes: () => new Map(), hasFile: () => false, readText: async () => { throw new Error("없음"); }, writeText: async (p) => writes.push(p) });
  await tick();
  assert.deepEqual(writes, ["db/_db.json"]);
  page.destroy();
});

// MDN Date.UTC: "Years between 0 and 99 are converted to a year in the 20th century (1900 + year)" — 그 보정을 피해야 0099 가 99
test("8: 0~99년 날짜를 1900년대로 바꾸지 않는다", () => {
  assert.equal(calc('year("0099-01-01")'), 99);
  assert.equal(calc('dateStart("0099-01-01")'), "0099-01-01");
  assert.equal(calc('dateAdd("0050-03-01", 1, "days")'), "0050-03-02");
  assert.equal(calc('year("2026-10-24")'), 2026);
});

// RFC 3339 5.7: 2월은 윤년 29일·평년 28일, 윤년 = 4로 나눠지고 (100으로 안 나눠지거나 400으로 나눠짐)
test("9: 달력에 없는 날짜는 속성 쓰기·수식 모두 거절", () => {
  assert.throws(() => formatDateValue("2026-02-30"));
  assert.throws(() => formatDateValue("2026-02-01", "2026-13-01"));
  assert.throws(() => coerceValue("date", "2026-02-30"));
  assert.throws(() => coerceValue("date", "2026-02-01/2026-02-30"));
  assert.equal(parseDateValue("2026-04-31"), null);
  assert.throws(() => calc('dateStart("2026-02-30")'), /잘못된 날짜/u);
  assert.throws(() => calc('year("1900-02-29")'), /잘못된 날짜/u);
  assert.equal(formatDateValue("2024-02-29"), "2024-02-29");
  assert.equal(formatDateValue("2000-02-29"), "2000-02-29");
  assert.equal(calc('dateEnd("2026-02-01/2026-02-28")'), "2026-02-28");
});

test("10: 속성 이름을 바꾸면 수식의 prop(옛이름)도 바뀌어 값이 그대로", async () => {
  const cfg = starterConfig("db");
  cfg.properties = [{ name: "a", type: "number" }, { name: "f", type: "formula", formula: 'prop("a")*2' }];
  cfg.views = [{ id: "v", name: "v", type: "table", columns: ["@name", "a", "f"], filter: [], sort: [], widths: {} }];
  cfg.active = "v";
  let settings = stringifyConfig(cfg);
  const notes = new Map([["db/n.md", { text: "---\na: 2\n---\n" }]]);
  const { host } = dom();
  const page = mountFolderPage(host, "db", { getNotes: () => notes, readText: async (p) => p.endsWith("_db.json") ? settings : notes.get(p).text, writeText: async (p, t) => { settings = t; }, writeNote: async (p, t) => notes.set(p, { text: t }) });
  await tick();
  await byTag(host, "button").find((b) => b.textContent === "a").fire("click");
  byTag(host, "input").find((i) => i.getAttribute("aria-label") === "속성 이름").value = "b";
  await byTag(host, "button").find((b) => b.textContent === "저장").fire("click");
  const f = page.config().properties.find((p) => p.name === "f");
  assert.equal(f.formula, 'prop("b")*2');
  assert.equal(computeRows(normalizeNotes(notes), { schema: schemaOf(page.config()) })[0].computed.f, 4); // 2×2
  page.destroy();
});
test("10: renameFormulaProp 는 prop 인자 글만, 정확히 같은 이름만 바꾼다", () => {
  assert.equal(renameFormulaProp('prop("a") + prop( \'a\' ) + prop("ab") + "a" + len("a")', "a", 'b"c'), 'prop("b\\"c") + prop( "b\\"c") + prop("ab") + "a" + len("a")');
  assert.equal(calc(renameFormulaProp('"x" + "a"', "a", "z")), "xa");
  assert.equal(renameFormulaProp('prop("a', "a", "b"), 'prop("a', "읽지 못하는 식은 그대로");
});

// RFC 4180 2절 6: 따옴표로 감싼 칸 안의 구분자는 칸의 일부
test("11: 구분자 짐작은 따옴표 안 ; 를 세지 않는다", () => {
  const s = '"a;b;c",d\r\n1,2\r\n';
  const d = csvDelim("a.csv", s);
  assert.equal(d, ",");
  assert.deepEqual(parseCsv(s, d), [["a;b;c", "d"], ["1", "2"]]);
  assert.equal(toCsv(parseCsv(s, d), d, { eol: "\r\n" }), s, "다시 써도 첫 줄 ; 칸을 감싸 다음에 열 때 구분자가 그대로");
  assert.equal(toCsv([["a", "1;5"], ["x", "2;5"]], ","), 'a,"1;5"\nx,2;5\n', "둘째 줄부터는 필요한 칸만");
  assert.equal(toCsv([["a,b", "c"]], "\t"), "a,b\tc\n");
  assert.equal(csvDelim("a.csv", "a;b;c\n1;2;3"), ";");
  assert.equal(csvDelim("a.csv", '"x,y";b;c\n'), ";");
});

// RFC 4180 ABNF: escaped = DQUOTE *(TEXTDATA / COMMA / CR / LF / 2DQUOTE) DQUOTE — 닫는 따옴표 다음은 COMMA·CRLF·끝뿐
test("12: 닫히지 않은 따옴표·닫는 따옴표 뒤 글자는 오류", () => {
  assert.throws(() => parseCsv('"abc'), /따옴표/u);
  assert.throws(() => parseCsv('"a"x,2'), /따옴표/u);
  assert.throws(() => parseCsv('1,"a\n2,3'), /따옴표/u);
  assert.deepEqual(parseCsv('"a",2\n"b""c"\r\n""'), [["a", "2"], ['b"c'], [""]]);
});

await run();
