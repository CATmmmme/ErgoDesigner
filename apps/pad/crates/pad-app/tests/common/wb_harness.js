// 시험 판: app.js 가 판에 내주는 ctx 와 같은 모양을 문서 흉내(영역 몇 개)와 실제 엔진 서버(wb_engine.py)로 채운다. Rust 가 하는 일(set_selector → 재계산 → 응답)을 같은 순서로 흉내 낸다.
// 엔진 응답은 서버가 파이썬 엔진을 부른 그대로다 — 값을 지어내지 않는다.
const E = { main: "http://127.0.0.1:18771" }; // 선정기 main(작업대·물리역학 모두 합쳐진 실제 엔진)
const post = async (base, path, body) => (await fetch(base + path, { method: "POST", headers: { "content-type": "text/plain" }, body: JSON.stringify(body) })).json();
const tools = await (await fetch(E.main)).json();
const baseOf = () => E.main;
const toolOf = (id) => tools.find((t) => t.id === id);

const listeners = new Set();
const rows = new Map();
const order = [];
let seq = 0;
const host = document.getElementById("regions");
const calls = [];

function inputOf(sel) {
  const out = {};
  for (const { pin, text } of sel.inputs) {
    const t = String(text).trim();
    if (t === "") continue;
    try { out[pin] = JSON.parse(t); } catch { out[pin] = parseFloat(t); }
  }
  return out;
}
function requestOf(sel) {
  const w = sel.workbench || { facets: [], checks: [] };
  const facets = (w.facets || []).filter((f) => !("text" in f) || String(f.text).trim() !== "").map(({ text, unit, ...rest }) => (text === undefined ? rest : { ...rest, value: parseFloat(text) }));
  return { v: 1, facets, checks: w.checks || [] };
}
async function recompute(row) {
  const sel = row.view.selector;
  const input = inputOf(sel);
  const tool = toolOf(sel.tool_id);
  const send = { ...input };
  if (tool && tool.workbench) send.workbench = { ...requestOf(sel), ...(sel.selection && sel.selection.model ? { pick: sel.selection.model } : {}) };
  const report = await post(baseOf(sel.tool_id), "/calc", { tool: sel.tool_id, input: send });
  row.result = { selector: { validity: report.ok ? "complete" : "error", verdict: report.verdict, complete: !!report.ok, verdict_label: report.verdict_label, verdict_color: report.verdict_color, inputs: report.input || input, report }, text: report.headline || "" };
}
function paintRow(row) {
  const tool = toolOf(row.view.selector.tool_id);
  const body = document.createElement("div");
  body.className = "body";
  const head = document.createElement("div");
  head.className = "sel-top sel-title";
  head.textContent = tool ? tool.title : row.view.selector.tool_id;
  const wrap = document.createElement("div"); // 앱 layoutSel 이 작업대 도구에 주는 틀(sel-wrap > sel-main > sel-res — R0752 2차부터 다른 선정기와 같은 틀)
  wrap.className = "sel-wrap";
  const main = document.createElement("div");
  main.className = "sel-main";
  const res = document.createElement("div");
  res.className = "sel-res";
  const ev = window.padWbState.evidenceOf(row.view.selector, tool, row.result);
  if (ev) res.append(window.padWbEvidence.drawLive(document, ev, { onChange: () => window.__h.openWorkbench(row.view.id) }));
  main.append(res);
  wrap.append(main);
  body.append(head, wrap);
  row.el.replaceChildren(body);
}
function addRow(tool_id, below) {
  const id = `r${++seq}`;
  const el = document.createElement("section");
  el.className = "region sel"; // 앱의 셀렉터 영역과 같은 틀(app.css .region.sel — 한 칸, body 영역)
  el.tabIndex = 0;
  el.style.cssText = "margin:8px 16px;padding:8px";
  const row = { view: { id, kind: "selector", section: "s", selector: { tool_id, inputs: [], selection: null, workbench: null, reason: "" } }, result: null, el };
  rows.set(id, row);
  const at = below ? order.indexOf(below) + 1 : order.length;
  order.splice(at, 0, id);
  host.replaceChildren(...order.map((i) => rows.get(i).el));
  paintRow(row);
  return row;
}
const ctx = {
  document, selView: window.padSelView,
  invoke: async (cmd, args) => {
    calls.push([cmd, args && args.region]);
    if (cmd === "selector_workbench") {
      const row = rows.get(args.region);
      const sel = row.view.selector;
      const input = row.result.selector.inputs;
      const req = { ...requestOf(sel), ...(sel.selection && sel.selection.model ? { pick: sel.selection.model } : {}), ...(args.compare && args.compare.length ? { compare: args.compare } : {}) };
      const rep = await post(baseOf(sel.tool_id), "/candidates", { tool: sel.tool_id, input: { ...input, workbench: req } });
      if (!rep.ok) throw new Error(rep.error && rep.error.message || "작업대 계산 실패");
      return { input, request: req, workbench: rep.workbench };
    }
    if (cmd === "selector_preview") return { input: args.input, result: await post(baseOf(args.tool), "/calc", { tool: args.tool, input: args.input }) };
    throw new Error(`시험 판이 모르는 명령: ${cmd}`);
  },
  tools: () => tools,
  docId: () => "d1",
  order: () => [...order],
  region: (id) => rows.get(id) || null,
  focusOf: (id) => (rows.get(id) || {}).el || null,
  edit: async (op) => {
    calls.push([op.op, op.region || op.tool_id]);
    if (op.op === "insert_region") { const row = addRow(op.tool_id, op.below || null); await recompute(row); paintRow(row); return true; } // Rust 는 영역을 넣자마자 한 번 계산한다
    if (op.op === "set_selector") {
      const row = rows.get(op.region);
      const s = row.view.selector;
      if ("inputs" in op) s.inputs = op.inputs.map((x) => ({ pin: x.pin, text: x.text }));
      if ("selection" in op) s.selection = op.selection;
      if ("workbench" in op) s.workbench = op.workbench;
      await recompute(row);
      paintRow(row);
      for (const f of [...listeners]) f();
      return true;
    }
    return false;
  },
  insertAt: () => (order.length ? { below: order[order.length - 1] } : { after: null }),
  setChosen: () => {},
  onDocChange: (f) => (listeners.add(f), () => listeners.delete(f)),
  helpers: {
    choiceText: (v, unit) => (v === null ? "" : typeof v === "boolean" ? (v ? "1 < 2" : "2 < 1") : typeof v === "string" ? JSON.stringify(v) : unit ? `${v} ${unit}` : String(v)),
    unitSuffix: (u) => (u ? ` ${u}` : ""),
    placeholder: (i) => (i && i.value !== null && i.value !== undefined ? String(i.value) : ""),
  },
};
// 팩 목록 표 판 시험 자료(지어낸 팩 이름·서명)
let packs = [
  { name: "parts", title: "부품 팩", version: "2.1", tools: ["lmguide", "ballscrew", "bearing"], state: "정상", signer: "오디세이" },
  { name: "book", title: "설계북 팩", version: "1.4", tools: 9, state: "정상", signer: "오디세이" },
  { name: "old", title: "옛 부품 팩", version: "0.9", tools: ["x"], state: "손상: 서명이 맞지 않음", signer: "개인 ab12" },
];
window.__h = {
  openPacks: () => window.padWbLists.openPacks({ document, packs, superseded: new Map([["parts", ["옛 부품 팩"]]]), remove: async (name) => (packs = packs.filter((p) => p.name !== name)) }),
  ctx, rows, calls, order,
  addRow, recompute, paintRow,
  openParts: () => window.padWbParts.openParts(ctx, {}),
  openBook: (start) => window.padWbBook.open(ctx, { start }),
  openWorkbench: (id) => window.padWbParts.openWorkbench(ctx, id, {}),
  ready: true,
};
