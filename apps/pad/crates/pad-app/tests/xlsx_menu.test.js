// xlsx 가져오기·내보내기 화면 시험(P6b): 영역 넣기 메뉴 항목 → 열기 대화상자 → xlsx_to_table, 표 머리줄 내보내기 → 저장 대화상자 → table_to_xlsx,
// 덮어쓰기 확인은 저장 대화상자(OS)가 하므로 화면은 다시 묻지 않는다(overwrite=true 한 번). 가짜 DOM 은 common/fake_dom.cjs.
// 실행: node --test crates/pad-app/tests/xlsx_menu.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const { El } = require("./common/fake_dom.cjs");
const fs = require("node:fs");
const path = require("node:path");
const xlsx = require("../web/xlsxview.js");

const makeDoc = () => {
  const pop = new El("div");
  return { pop, createElement: (tag) => new El(tag), getElementById: (id) => (id === "add-pop" ? pop : null) };
};

function setup({ picked = "/d/a/out.xlsx", answers = [], failures = [], update = { changed: true } } = {}) {
  const document = makeDoc();
  const calls = [];
  const said = [];
  const asked = [];
  const queue = [...failures];
  const invoke = async (cmd, args) => {
    calls.push([cmd, args]);
    if (cmd === "dialog_pick") return picked;
    if (cmd === "table_to_xlsx" && queue.length) throw queue.shift();
    return { rows: 2, columns: 3 };
  };
  const ctx = {
    getDoc: () => ({ id: "d1" }),
    call: async (cmd, args) => { calls.push([cmd, args]); return update; },
    flush: async () => { calls.push(["flush"]); },
    say: (text, isError) => said.push([text, isError]),
    ask: async (text, labels) => { asked.push([text, labels]); return answers.shift(); },
  };
  return { document, api: xlsx.install(document, invoke, ctx), calls, said, asked };
}

test("golden: 메뉴 항목 하나, 누르면 열기 대화상자(xlsx) → xlsx_to_table 에 고른 경로를 넘기고 수식 알림을 보인다", async () => {
  const t = setup({ picked: "/d/a/in.xlsx", update: { changed: true, notice: "수식 칸 2개는 값으로 가져옴" } });
  const [item] = t.document.pop.children;
  assert.equal(item.id, "xlsx-import");
  assert.equal(item.attrs.role, "menuitem");
  assert.equal(item.children[0].textContent, "xlsx 를 표로…");
  await item.click();
  assert.deepEqual(t.calls, [["dialog_pick", { filter: "Excel 통합 문서(xlsx)", exts: ["xlsx"], saving: false, id: "d1" }], ["xlsx_to_table", { path: "/d/a/in.xlsx" }]]);
  assert.deepEqual(t.said, [["수식 칸 2개는 값으로 가져옴", false]]);
});

test("edge: 가져오기 대화상자를 취소하면 아무것도 부르지 않고, 명령이 실패하면 오류를 알린다", async () => {
  const t = setup({ picked: null });
  assert.equal(await t.api.importXlsx(), null);
  assert.deepEqual(t.calls.map((c) => c[0]), ["dialog_pick"]);
  const u = setup();
  u.api = xlsx.install(makeDoc(), async () => "/d/x.xlsx", { getDoc: () => ({ id: "d1" }), call: async () => { throw "시트가 없는 xlsx 입니다"; }, say: (...a) => u.said.push(a), ask: async () => {} });
  await u.api.importXlsx();
  assert.deepEqual(u.said, [["시트가 없는 xlsx 입니다", true]]);
});

test("golden: 내보내기는 입력 확정(flush) → 저장 대화상자 → table_to_xlsx 한 번(overwrite=true), 덮어쓰기는 저장 대화상자가 이미 물었으므로 다시 묻지 않는다", async () => {
  const t = setup();
  await t.api.exportRegion("r7");
  assert.deepEqual(t.calls, [
    ["flush"],
    ["dialog_pick", { filter: "Excel 통합 문서(xlsx)", exts: ["xlsx"], saving: true }],
    ["table_to_xlsx", { id: "d1", region: "r7", path: "/d/a/out.xlsx", overwrite: true }],
  ]);
  assert.deepEqual(t.asked, []);
  assert.deepEqual(t.said, [["표 2행 3열을 xlsx 로 내보냈습니다", false]]);
});

test("regression: 실패는 묻지 않고 오류로 알리며, 저장 대화상자를 취소하면 쓰지 않는다", async () => {
  const t = setup({ failures: ["xlsx 를 내보내려면 먼저 문서를 저장해야 합니다"] });
  assert.equal(await t.api.exportRegion("r7"), null);
  assert.deepEqual(t.asked, []);
  assert.equal(t.said[0][1], true);
  const c = setup({ picked: null });
  await c.api.exportRegion("r7");
  assert.equal(c.calls.some((x) => x[0] === "table_to_xlsx"), false);
});

test("regression: 앱 연결 — 표 머리줄에 xlsx 단추 하나만 더하고, 눌렀을 때 exportRegion 을 부르며, 덮어쓰기 호출은 이 파일 밖에 없다", () => {
  const app = fs.readFileSync(path.join(__dirname, "../web/app.js"), "utf8");
  assert.match(app, /kinds\.register\("table", \{ tools: \(\) => \[\.\.\.TOOLS, XLSX_TOOL, CSV_TOOL\] \}\)/);
  assert.match(app, /className === "xlsx"\) xlsx\?\.exportRegion\(id\)/);
  assert.match(app, /className === "csv"\) xlsx\?\.exportCsv\(id\)/);
  assert.equal(/table_to_(xlsx|csv)/.test(app), false, "app.js 는 명령을 직접 부르지 않는다(xlsxview.js 만)");
  const view = fs.readFileSync(path.join(__dirname, "../web/xlsxview.js"), "utf8");
  assert.equal((view.match(/overwrite: true/g) || []).length, 1, "덮어쓰기 호출은 exportAs 하나(xlsx·csv 공용)");
  assert.equal(view.includes("ctx.ask("), false, "덮어쓰기는 저장 대화상자가 묻는다 — 화면이 또 묻지 않는다");
});

test("regression: 입력 확정이 실패(flush=false)하면 저장 대화상자도 명령도 부르지 않는다", async () => {
  const t = setup();
  const view = xlsx.install(t.document, async (cmd, args) => { t.calls.push([cmd, args]); return "/d/a/out.xlsx"; }, { getDoc: () => ({ id: "d1" }), flush: async () => false, say: (...a) => t.said.push(a), ask: async () => {} });
  t.calls.length = 0;
  assert.equal(await view.exportRegion("r7"), null);
  assert.deepEqual(t.calls, []);
});

test("regression: 경로 글에 '이미 있습니다' 가 들어도 고정 앞머리가 아니면 묻지 않고 오류로 보인다", async () => {
  const t = setup({ picked: "/tmp/이미 있습니다.xlsx", failures: ["파일 경로 '/tmp/이미 있습니다.xlsx' 가 문서 폴더 밖을 가리킵니다"] });
  assert.equal(await t.api.exportRegion("r7"), null);
  assert.deepEqual(t.asked, []);
  assert.equal(t.said[0][1], true);
  assert.deepEqual(t.calls.filter((c) => c[0] === "table_to_xlsx").length, 1);
});

test("golden: csv 메뉴 항목은 xlsx 항목 옆에 하나, 누르면 열기 대화상자(csv) → csv_to_table 에 고른 경로를 넘긴다", async () => {
  const t = setup({ picked: "/d/a/in.csv" });
  const [, item] = t.document.pop.children;
  assert.equal(item.id, "csv-import");
  assert.equal(item.attrs.role, "menuitem");
  assert.equal(item.children[0].textContent, "csv 를 표로…");
  await item.click();
  assert.deepEqual(t.calls, [["dialog_pick", { filter: "CSV 파일(csv)", exts: ["csv"], saving: false, id: "d1" }], ["csv_to_table", { path: "/d/a/in.csv" }]]);
});

test("edge: csv 대화상자 취소는 명령 없음, 명령이 실패하면 오류 알림", async () => {
  const t = setup({ picked: null });
  assert.equal(await t.api.importCsv(), null);
  assert.deepEqual(t.calls.map((c) => c[0]), ["dialog_pick"]);
  const said = [];
  const api = xlsx.install(makeDoc(), async () => "/d/a/in.csv", {
    getDoc: () => ({ id: "d1" }), call: async () => { throw "csv 경로 '/d/a/in.csv' 가 문서 폴더 밖을 가리킵니다"; }, say: (...a) => said.push(a),
  });
  assert.equal(await api.importCsv(), null);
  assert.deepEqual(said, [["csv 경로 '/d/a/in.csv' 가 문서 폴더 밖을 가리킵니다", true]]);
});

test("golden: csv 내보내기는 입력 확정(flush) → 저장 대화상자(csv) → table_to_csv 한 번(overwrite=true), 다시 묻지 않는다", async () => {
  const t = setup({ picked: "/d/a/out.csv" });
  await t.api.exportCsv("r7");
  assert.deepEqual(t.calls, [
    ["flush"],
    ["dialog_pick", { filter: "CSV 파일(csv)", exts: ["csv"], saving: true }],
    ["table_to_csv", { id: "d1", region: "r7", path: "/d/a/out.csv", overwrite: true }],
  ]);
  assert.deepEqual(t.asked, []);
  assert.deepEqual(t.said, [["표 2행 3열을 csv 로 내보냈습니다", false]]);
});

test("edge: csv 내보내기 — 저장 대화상자 취소는 명령 없음, 확정 실패(flush=false)는 대화상자도 명령도 없음, Rust 거절은 오류로 보인다", async () => {
  const c = setup({ picked: null });
  assert.equal(await c.api.exportCsv("r7"), null);
  assert.equal(c.calls.some((x) => x[0] === "table_to_csv"), false);
  const calls = [];
  const noFlush = xlsx.install(makeDoc(), async (cmd) => { calls.push(cmd); return "/d/a/out.csv"; }, { getDoc: () => ({ id: "d1" }), flush: async () => false, say: () => {} });
  assert.equal(await noFlush.exportCsv("r7"), null);
  assert.deepEqual(calls, []);
  const said = [];
  const refusing = xlsx.install(makeDoc(), async (cmd) => { if (cmd === "table_to_csv") throw "csv 를 내보내려면 먼저 문서를 저장해야 합니다"; return "/d/a/out.csv"; }, { getDoc: () => ({ id: "d1" }), say: (...a) => said.push(a) });
  assert.equal(await refusing.exportCsv("r7"), null);
  assert.deepEqual(said, [["csv 를 내보내려면 먼저 문서를 저장해야 합니다", true]]);
});
