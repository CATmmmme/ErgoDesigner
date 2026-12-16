import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";
const J = await import(web("jsoncanvas.js"));
const G = await import(web("graphlayout.js"));
const D = await import(web("diff.js"));
const { VaultIndex } = await import(web("vaultindex.js"));

// JSON Canvas 1.0 규격 예(모든 노드 종류·선 속성·모르는 키 포함)
const SAMPLE = {
  nodes: [
    { id: "6f0ad84f44ce9c17", type: "text", text: "# 안녕\n**굵게**", x: -100, y: -50, width: 250, height: 120, color: "1" },
    { id: "a1b2c3d4e5f60718", type: "file", file: "폴더/노트.md", subpath: "#제목", x: 300, y: 0, width: 400, height: 300 },
    { id: "0123456789abcdef", type: "link", url: "https://jsoncanvas.org", x: 0, y: 400, width: 300, height: 80, color: "#ff8800" },
    { id: "fedcba9876543210", type: "group", label: "묶음", background: "bg.png", backgroundStyle: "cover", x: -150, y: -100, width: 1000, height: 700 },
    { id: "ffff000011112222", type: "text", text: "", x: 10, y: 10, width: 50, height: 50, myPluginKey: { keep: [1, 2] } },
  ],
  edges: [
    { id: "e1", fromNode: "6f0ad84f44ce9c17", fromSide: "right", toNode: "a1b2c3d4e5f60718", toSide: "left", toEnd: "arrow", label: "이어짐", color: "4" },
    { id: "e2", fromNode: "a1b2c3d4e5f60718", toNode: "0123456789abcdef", fromEnd: "none", toEnd: "none" },
  ],
  extraTopLevel: "남김",
};

test("JSON Canvas 왕복: 읽기→쓰기→읽기 같음, 모르는 키·키 순서 유지", () => {
  const text = JSON.stringify(SAMPLE, null, "\t");
  const doc = J.parseCanvas(text);
  const out = J.serializeCanvas(doc);
  assert.equal(out, text);
  assert.deepEqual(J.parseCanvas(out), doc);
  assert.deepEqual(doc.nodes[4].myPluginKey, { keep: [1, 2] });
  assert.equal(doc.extraTopLevel, "남김");
});

test("JSON Canvas: 빈 글·빈 객체는 빈 캔버스", () => {
  assert.deepEqual(J.parseCanvas(""), { nodes: [], edges: [] });
  assert.deepEqual(J.parseCanvas("{}"), { nodes: [], edges: [] });
});

test("JSON Canvas: 규격 위반은 알린다", () => {
  for (const bad of ["[1]", "{\"nodes\":{}}", "{\"nodes\":[{\"id\":\"a\",\"type\":\"text\",\"x\":0,\"y\":0,\"width\":1}]}",
    "{\"nodes\":[{\"id\":\"a\",\"type\":\"text\",\"text\":\"\",\"x\":0,\"y\":0,\"width\":1,\"height\":1},{\"id\":\"a\",\"type\":\"text\",\"text\":\"\",\"x\":0,\"y\":0,\"width\":1,\"height\":1}]}",
    "{\"edges\":[{\"id\":\"e\",\"fromNode\":\"a\",\"toNode\":\"b\",\"fromSide\":\"middle\"}]}", "not json"]) {
    assert.throws(() => J.parseCanvas(bad), J.CanvasFormatError, bad);
  }
});

test("JSON Canvas: 좌표·크기는 정수, file 노드 subpath 는 글(규격 1.0)", () => {
  const node = (o) => JSON.stringify({ nodes: [{ id: "a", type: "file", x: 0, y: 0, width: 1, height: 1, file: "a.md", ...o }] });
  for (const o of [{ x: 0.5 }, { height: 2.25 }, { subpath: 42 }]) assert.throws(() => J.parseCanvas(node(o)), J.CanvasFormatError, JSON.stringify(o));
  assert.equal(J.parseCanvas(node({ subpath: "#h", x: -3 })).nodes[0].subpath, "#h");
});

test("JSON Canvas: 끝점·가까운 변·노드 지우면 선도 지움·그룹 안 노드", () => {
  const doc = J.parseCanvas(JSON.stringify(SAMPLE));
  const a = doc.nodes[0];
  assert.deepEqual(J.anchor(a, "right"), { x: 150, y: 10 });
  assert.equal(J.nearestSide(a, { x: 1000, y: 10 }), "right");
  const r = J.removeNodes(doc, ["a1b2c3d4e5f60718"]);
  assert.equal(r.edges.length, 0);
  assert.equal(r.nodes.length, 4);
  assert.deepEqual(J.nodesInGroup(doc, doc.nodes[3]).map((n) => n.id).sort(), ["6f0ad84f44ce9c17", "a1b2c3d4e5f60718", "0123456789abcdef", "ffff000011112222"].sort());
  assert.match(J.newId(), /^[0-9a-f]{16}$/);
});

function sampleIndex() {
  const ix = new VaultIndex();
  const files = ["a.md", "b.md", "c.md", "d.md", "외톨이.md", "그림.png", "판.canvas"];
  ix.setFiles(files.map((path) => ({ path, kind: "file" })));
  ix.setNote("a.md", "[[b]] [[c]] [[없음]] #주제 ![[그림.png]]");
  ix.setNote("b.md", "[[c]] [[a]]");
  ix.setNote("c.md", "[[d]]");
  ix.setNote("d.md", "끝");
  ix.setNote("외톨이.md", "혼자");
  ix.setNote("판.canvas", JSON.stringify({ nodes: [{ id: "n1", type: "file", file: "d.md", x: 0, y: 0, width: 10, height: 10 }], edges: [] }));
  return ix;
}

test("그래프 링크 추출: 노트·캔버스, 중복·양방향은 선 하나", () => {
  const { notes, files } = sampleIndex().graphInput();
  const g = G.buildGraph(notes, files);
  const edges = g.links.map((l) => [l.source, l.target].sort().join("-")).sort();
  assert.deepEqual(edges, ["a.md-b.md", "a.md-c.md", "b.md-c.md", "c.md-d.md", "d.md-판.canvas"]);
  assert.equal(g.nodes.length, 6);
  assert.equal(g.nodes.find((n) => n.id === "판.canvas").kind, "canvas");
});

test("그래프 켜고 끄기: 없는 노트·태그·첨부·외톨이", () => {
  const { notes, files } = sampleIndex().graphInput();
  const g = G.buildGraph(notes, files, { showUnresolved: true, showTags: true, showAttachments: true, showOrphans: false });
  const ids = g.nodes.map((n) => n.id);
  assert.ok(ids.includes("?없음"));
  assert.ok(ids.includes("#주제"));
  assert.ok(ids.includes("그림.png"));
  assert.ok(!ids.includes("외톨이.md"));
});

test("주변 그래프 깊이 1·2·3, 검색어 거르기", () => {
  const { notes, files } = sampleIndex().graphInput();
  const ids = (o) => G.buildGraph(notes, files, o).nodes.map((n) => n.id).sort();
  assert.deepEqual(ids({ center: "a.md", depth: 1 }), ["a.md", "b.md", "c.md"]);
  assert.deepEqual(ids({ center: "a.md", depth: 2 }), ["a.md", "b.md", "c.md", "d.md"]);
  assert.deepEqual(ids({ center: "a.md", depth: 3 }), ["a.md", "b.md", "c.md", "d.md", "판.canvas"]);
  assert.deepEqual(ids({ filter: "외톨" }), ["외톨이.md"]);
});

test("힘 배치: 이어진 노드가 안 이어진 노드보다 가깝고, 값이 유한", () => {
  const g = { nodes: [{ id: "a" }, { id: "b" }, { id: "c" }, { id: "z" }], links: [{ source: "a", target: "b" }, { source: "b", target: "c" }] };
  const sim = new G.ForceSim(g, { seed: 3 }).run(400);
  const p = Object.fromEntries(sim.nodes.map((n) => [n.id, n]));
  for (const n of sim.nodes) assert.ok(Number.isFinite(n.x) && Number.isFinite(n.y));
  const d = (x, y) => Math.hypot(p[x].x - p[y].x, p[x].y - p[y].y);
  assert.ok(d("a", "b") < d("a", "z"));
  assert.ok(sim.nodeAt(p.a.x, p.a.y).id === "a");
});

// ---- 성능 손질 뒤 회귀(Myers diff·역링크 맵·사분 트리·끝 경로 해석) ----
function lcg(seed) { let s = seed >>> 0; return () => ((s = (s * 1664525 + 1013904223) >>> 0) / 2 ** 32); }

test("Myers diff: 무작위 300쌍 모두 같은 줄 수와 바뀐 줄 수가 맞는다", () => {
  const r = lcg(11);
  for (let t = 0; t < 300; t++) {
    const a = Array.from({ length: Math.floor(r() * 30) }, () => "줄" + Math.floor(r() * 6));
    const b = a.filter(() => r() > 0.25).map((x) => (r() < 0.2 ? x + "!" : x));
    for (let k = Math.floor(r() * 4); k > 0; k--) b.splice(Math.floor(r() * (b.length + 1)), 0, "새" + k);
    const A = a.join("\n"), B = b.join("\n");
    const ops = D.diffLines(D.splitLines(A), D.splitLines(B));
    const eq = ops.filter((o) => o.type === "eq").length;
    assert.equal(ops.length - eq, D.splitLines(A).length + D.splitLines(B).length - 2 * eq);
  }
});

test("Myers diff: 최소 편집(같은 줄 수 = LCS 길이)", () => {
  const lcs = (x, y) => { const L = Array.from({ length: x.length + 1 }, () => new Array(y.length + 1).fill(0)); for (let i = x.length - 1; i >= 0; i--) for (let j = y.length - 1; j >= 0; j--) L[i][j] = x[i] === y[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1]); return L[0][0]; };
  const r = lcg(5);
  for (let t = 0; t < 100; t++) {
    const a = Array.from({ length: Math.floor(r() * 20) }, () => String(Math.floor(r() * 4)));
    const b = Array.from({ length: Math.floor(r() * 20) }, () => String(Math.floor(r() * 4)));
    const eq = D.diffLines(a, b).filter((o) => o.type === "eq").length;
    assert.equal(eq, lcs(a, b));
  }
});

test("역링크 맵: 노트를 고치면 그 노트분만 바뀌고, 새 파일이 생기면 다시 해석", () => {
  const ix = new VaultIndex();
  const f = (path) => ({ path, kind: "file", mtime: 1, size: 1 });
  ix.setFiles([f("a.md"), f("b.md"), f("c.md")]);
  ix.setNote("a.md", "[[b]] [[c]] [[없음]]");
  ix.setNote("b.md", "[[c]]");
  ix.setNote("c.md", "");
  assert.deepEqual(ix.backlinks("c.md").map((x) => x.source), ["a.md", "b.md"]);
  ix.setNote("b.md", "링크 없음");
  assert.deepEqual(ix.backlinks("c.md").map((x) => x.source), ["a.md"]);
  assert.equal(ix.backlinks("없음.md").length, 0);
  ix.addFile(f("없음.md"));
  ix.setNote("없음.md", "");
  assert.deepEqual(ix.backlinks("없음.md").map((x) => x.source), ["a.md"]);
  assert.deepEqual(ix.notesLinkingTo(["c.md"]), ["a.md"]);
  ix.removeFile("a.md");
  assert.equal(ix.backlinks("c.md").length, 0);
});

test("끝 경로 링크 [[폴더/이름]] 은 이름 맵으로 찾고 같은 폴더를 먼저", () => {
  const ix = new VaultIndex();
  const f = (path) => ({ path, kind: "file", mtime: 1, size: 1 });
  ix.setFiles([f("x/일/회의.md"), f("y/일/회의.md"), f("y/이/회의.md"), f("z/그림.png")]);
  assert.equal(ix.resolve("일/회의", "y/일/메모.md"), "y/일/회의.md"); assert.equal(ix.resolve("일/회의", ""), "x/일/회의.md");
  assert.equal(ix.resolve("이/회의.md", ""), "y/이/회의.md");
  assert.equal(ix.resolve("z/그림.png", ""), "z/그림.png");
  assert.equal(ix.resolve("없는/회의", ""), null);
});

test("검색: 소문자 캐시는 노트를 고치면 새로 만든다, 줄 번호·자리 맞음", () => {
  const ix = new VaultIndex();
  ix.setFiles([{ path: "n.md", kind: "file", mtime: 1, size: 1 }]);
  ix.setNote("n.md", "첫 줄\n둘째 Apple 줄\n셋째 apple");
  let r = ix.search("apple");
  assert.equal(r[0].total, 2);
  assert.deepEqual(r[0].matches.map((m) => [m.line, m.text.slice(m.start, m.end)]), [[1, "Apple"], [2, "apple"]]);
  ix.setNote("n.md", "바나나");
  assert.equal(ix.search("apple").length, 0);
});

test("사분 트리 밀기: 1500노드도 좌표가 유한하고 정확 계산과 같은 방향으로 퍼진다", () => {
  const nodes = Array.from({ length: 1500 }, (_, i) => ({ id: "n" + i, kind: "note", label: "n" + i, degree: 0 }));
  const links = nodes.slice(1).map((n, i) => ({ source: "n" + i, target: n.id }));
  const sim = new G.ForceSim({ nodes, links }, { seed: 3 });
  const spread = () => Math.max(...sim.nodes.map((p) => Math.hypot(p.x, p.y)));
  const s0 = spread();
  for (let i = 0; i < 30; i++) sim.step();
  assert.ok(sim.nodes.every((p) => Number.isFinite(p.x) && Number.isFinite(p.y)));
  assert.ok(spread() > 0 && spread() !== s0);
  const k = sim.runFor(5, 1000);
  assert.ok(k >= 1 && k < 1000);
  assert.ok(G.stepBudget(10000) < G.stepBudget(100));
});

// 그래프 설정 패널(사용자 2026-10-25 "그래프뷰 설정도 추가해줘")
const qNodes = [
  { id: "일/가.md", kind: "note", label: "가", tags: ["주제/작은", "할일"] },
  { id: "일/나 다.md", kind: "note", label: "나 다", tags: [] },
  { id: "개인/라.md", kind: "note", label: "라", tags: ["주제"] },
  { id: "#주제", kind: "tag", label: "#주제" },
  { id: "?없음", kind: "unresolved", label: "없음" },
];
const q = (s) => qNodes.filter(G.compileQuery(s)).map((n) => n.label);

test("거르기 조건: path:·file:·tag:(하위 태그)·뺄말·따옴표·그리고, 빈 조건은 null", () => {
  assert.equal(G.compileQuery(""), null);
  assert.equal(G.compileQuery("  path: "), null, "치는 중인 path: 는 조건 아님");
  assert.deepEqual(q("path:일/"), ["가", "나 다"]);
  assert.deepEqual(q("tag:#주제"), ["가", "라", "#주제"], "하위 태그 주제/작은 도, 태그 노드도");
  assert.deepEqual(q("tag:주제/작은"), ["가"]);
  assert.deepEqual(q("-path:일/"), ["라", "#주제", "없음"]);
  assert.deepEqual(q('"나 다"'), ["나 다"]);
  assert.deepEqual(q("path:일 tag:할일"), ["가"]);
  assert.deepEqual(q("FILE:라"), ["라"], "대소문자 무시");
  assert.deepEqual(q("path:없음"), [], "없는 노트·태그는 경로가 아님");
});

test("buildGraph: 거르기에 path:·tag:, 선 방향과 서로 링크(both)", () => {
  const { notes, files } = sampleIndex().graphInput();
  const g = G.buildGraph(notes, files, { filter: "tag:주제" });
  assert.deepEqual(g.nodes.map((n) => n.id), ["a.md"]);
  const all = G.buildGraph(notes, files);
  const ab = all.links.find((l) => [l.source, l.target].sort().join() === "a.md,b.md");
  const cd = all.links.find((l) => [l.source, l.target].sort().join() === "c.md,d.md");
  assert.equal(ab.both, true, "a↔b 서로 링크");
  assert.ok(!cd.both && cd.source === "c.md" && cd.target === "d.md", "c→d 한쪽");
  const sim = new G.ForceSim(all);
  assert.equal(sim.links.filter((l) => l.both).length, 1);
});

test("무리: 처음 맞는 무리 색, 순서가 앞선 무리 우선, 수 세기, 빈 조건은 안 맞음", () => {
  const ns = qNodes.map((n) => ({ ...n }));
  const counts = G.applyGroups(ns, [{ query: "tag:주제", color: "#111111" }, { query: "path:일/", color: "#222222" }, { query: "", color: "#333333" }]);
  assert.deepEqual(counts, [3, 1, 0]);
  assert.deepEqual(ns.map((n) => n.group), [0, 1, 0, 0, -1]);
  G.applyGroups(ns, [{ query: "path:일/", color: "#222222" }, { query: "tag:주제", color: "#111111" }]);
  assert.equal(ns[0].group, 0, "순서를 바꾸면 앞 무리가 이긴다");
  assert.deepEqual(G.applyGroups(ns, []), []);
  assert.equal(ns[0].group, -1);
});

test("설정 꼴 맞추기: 범위·눈금, 글자·빈 칸은 기본값, 무리 색 검사, 사용자 기본값", () => {
  assert.equal(G.clampSetting("repelForce", 99), 20);
  assert.equal(G.clampSetting("repelForce", -3), 0);
  assert.equal(G.clampSetting("repelForce", 7.3), 7.5);
  assert.equal(G.clampSetting("nodeSize", "1.26"), 1.3);
  assert.equal(G.clampSetting("linkDistance", ""), 70);
  assert.equal(G.clampSetting("linkDistance", "abc", 100), 100);
  const s = G.normalizeSettings({ repelForce: "x", arrows: 1, depth: 9, groups: [{ query: "a", color: "red" }, null, { query: "b", color: "#ABCDEF" }], filter: 3 }, { repelForce: 12 });
  assert.equal(s.repelForce, 12, "사용자 기본값");
  assert.equal(s.arrows, true);
  assert.equal(s.depth, 3);
  assert.equal(s.filter, "");
  assert.deepEqual(s.groups.map((g) => g.color), [G.GROUP_COLORS[0], "#ABCDEF"]);
  const d = G.normalizeSettings(undefined, undefined);
  assert.equal(d.motion, true);
  assert.notEqual(d.groups, G.GRAPH_DEFAULTS.groups, "기본값 배열을 나눠 쓰지 않는다");
});

test("힘 막대: 기본값이 예전 고정값과 같고, setForces 는 배치를 두고 값만 바꾼다", () => {
  assert.deepEqual(G.forceOpts(G.GRAPH_DEFAULTS), { center: 0.01, repel: 60, linkStrength: 0.08, linkDistance: 70 });
  const g = { nodes: [{ id: "a" }, { id: "b" }], links: [{ source: "a", target: "b" }] };
  const sim = new G.ForceSim(g, G.forceOpts({ ...G.GRAPH_DEFAULTS, linkDistance: 200 })).run(400);
  const d1 = Math.hypot(sim.nodes[0].x - sim.nodes[1].x, sim.nodes[0].y - sim.nodes[1].y);
  const x0 = sim.nodes[0].x;
  sim.setForces({ linkDistance: 30 });
  assert.equal(sim.nodes[0].x, x0, "값만 바꾸면 자리는 그대로");
  sim.alpha = 1; sim.run(400);
  const d2 = Math.hypot(sim.nodes[0].x - sim.nodes[1].x, sim.nodes[0].y - sim.nodes[1].y);
  assert.ok(d2 < d1, `연결 거리 줄이면 가까워짐 ${d1.toFixed(0)}→${d2.toFixed(0)}`);
});

test("글자 흐림·노드 크기: 기준 이상 1·60% 아래 0·사이 서서히, 0 이면 늘 보임, 크기 배율은 찾기에도", () => {
  assert.equal(G.labelAlpha(1, 0.5), 1);
  assert.equal(G.labelAlpha(0.25, 0.5), 0);
  const mid = G.labelAlpha(0.4, 0.5);
  assert.ok(mid > 0 && mid < 1);
  assert.equal(G.labelAlpha(0.01, 0), 1);
  const n = { degree: 4 };
  assert.equal(G.nodeRadius(n, 2), G.nodeRadius(n) * 2);
  const sim = new G.ForceSim({ nodes: [{ id: "a", degree: 0 }], links: [] });
  const p = sim.nodes[0];
  assert.equal(sim.nodeAt(p.x + 12, p.y, 0, 1), null);
  assert.equal(sim.nodeAt(p.x + 12, p.y, 0, 3).id, "a");
});

test("그래프 설정 연결: 패널·설정 창 갈래·보기 묶음·기본값 되돌리기", () => {
  const gv = readFileSync(new URL("../../web/js/graphview.js", import.meta.url), "utf8");
  const app = readFileSync(new URL("../../web/js/app.js", import.meta.url), "utf8");
  for (const k of ['toggle("showAttachments"', 'toggle("arrows"', 'toggle("motion"', 'slider("textFade"', 'slider("nodeSize"', 'slider("linkWidth"', 'slider("centerForce"', 'slider("repelForce"', 'slider("linkForce"', 'slider("linkDistance"', "기본값으로 되돌리기", "보기 묶음", 'type: "number"']) assert.ok(gv.includes(k), k);
  assert.match(gv, /this\.sim\.setForces\(forceOpts\(this\.s\)\)/);
  assert.match(app, /block: graphForm\(graphDef, \(\) => \{\}, \{ all: true \}\)/);
  assert.match(app, /S\.settings\.graphDefaults = g/);
  assert.equal((app.match(/\.\.\.graphShared \}\);/g) || []).length, 2, "전체·지역 그래프 둘 다");
});

await run();
