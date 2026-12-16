// 3차 B 도식(diagram-design 규칙을 옮긴 그리기) 시험: 종류별 읽기·배치(직각 선·이름표가 상자를 안 가림)·XSS·내보내기 허용 목록·CSS 한 원본.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";
const D = await import(web("blocks/diagram.js"));
const X = await import(web("blocks/diagram-export.js"));
const E = await import(web("blocks/exportcss.js"));
const N = await import(web("exportnote.js"));
const M = await import(web("blocks/mdext.js"));
const LS = await import(web("blocks/livescan.js"));

class FakeEl {
  constructor(tag, ns, doc) { this.tagName = tag; this.ns = ns; this.attrs = {}; this.children = []; this._text = ""; this.ownerDocument = doc; this.className = ""; }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return this.attrs[k]; }
  append(...k) { for (const c of k) this.children.push(c); }
  replaceChildren(...k) { this.children = []; this._text = ""; this.append(...k); }
  set textContent(v) { this.children = []; this._text = String(v); }
  get textContent() { return this._text + this.children.map((c) => c.textContent).join(""); }
  set innerHTML(_) { throw new Error("innerHTML 을 쓰면 안 된다"); }
  set outerHTML(_) { throw new Error("outerHTML 을 쓰면 안 된다"); }
  insertAdjacentHTML() { throw new Error("insertAdjacentHTML 을 쓰면 안 된다"); }
  all() { return [this, ...this.children.flatMap((c) => c.all())]; }
}
class FakeDoc {
  createElementNS(ns, tag) { return new FakeEl(tag, ns, this); }
  createElement(tag) { return new FakeEl(tag, null, this); }
}
const fakeBox = () => new FakeDoc().createElement("div");
const BAD_TAGS = new Set(["script", "foreignobject", "iframe", "object", "embed", "a", "image", "use", "style", "img", "animate", "set", "animatetransform", "animatemotion"]);
const assertSafeTree = (root) => {
  for (const e of root.all()) {
    assert.ok(!BAD_TAGS.has(String(e.tagName).toLowerCase()), "위험 요소: " + e.tagName);
    for (const [k, v] of Object.entries(e.attrs)) {
      assert.ok(!/^on/i.test(k), "on* 속성: " + k);
      assert.ok(!/^(href|xlink:href|src|style)$/i.test(k), "주소·스타일 속성: " + k);
      assert.ok(!/javascript:|<|>/i.test(v), `속성 값에 위험 글자: ${k}=${v}`);
    }
  }
};

// 종류마다 하나(짧은 문법·Mermaid 문법 섞어서)
const S = {
  flow: "흐름도\ntitle 이걸 스킬로 만들까?\n시작(새 일) --> 한번[한 번 손으로 해 보기]\n한번 --> 반복{세 번 넘게 되풀이?}\n반복 -- 아니오 --> 일회(한 번으로 끝 | 손으로 유지)\n반복 -- 예 --> 재사용{다른 일에도 쓰나?}\n재사용 -- 아니오 --> 메모(프로젝트 메모 | 이 일에만)\n재사용 ==>|예| 스킬(스킬로 쓰기 | 재사용 + 자료)!",
  mermaid: "graph LR\n  A[Client] -->|HTTPS| B(API Gateway)\n  B --> C[Auth service]\n  B --> D[(Orders DB)]\n  C -.-> E[/Audit log/]\n  B ==> F[Worker]:::focal",
  sequence: "sequenceDiagram\n  participant U as 사용자\n  participant S as 서버\n  U->>S: 로그인 요청\n  alt 맞음\n    S-->>U: 토큰 !\n  else 틀림\n    S-->>U: 오류\n  end\n  Note over U,S: 토큰은 1시간",
  state: "상태도\ntitle 주문 상태\n[*] --> 대기\n대기 --> 결제 : 주문\n결제 --> 배송 : 결제 완료\n결제 --> 취소 : 실패\n배송 --> 완료 : 도착 !\n완료 --> [*]\n취소 --> [*]",
  timeline: "타임라인\ntitle 출시 계획\n2026-01 : 기획 | 요구 정리\n2026-02 : 시안\n2026-06 : 출시 ! | 1.0",
  tree: "조직도\ntitle 팀 구성\n대표 | 결정 !\n  개발\n    앱\n    서버\n  디자인\n  영업",
  mindmap: "mindmap\n  root((노트 앱))\n    편집\n      블록\n    보기",
  layers: "레이어\nup 추상\nL3 | 화면 | 읽기\nL2 | 블록 | 도식 !\nL1 | 저장 | md",
  quadrant: "사분면\nx-axis 쉬움 --> 어려움\ny-axis 작음 --> 큼\nquadrant-1 큰 일\n붙여넣기 : [0.2, 0.85] !\n표 편집 : [0.6, 0.7]",
  swimlane: "스윔레인\n사용자 : 요청 > 확인\n오디세이 : 기록 > 전달 !\n리더 : 실행 > 보고\n요청 -> 기록\n전달 => 실행\n보고 -> 확인",
  er: "erDiagram\n  USER {\n    int id PK\n    string name\n  }\n  ORDER {\n    int id PK\n    int user_id FK\n  }\n  USER ||--o{ ORDER : places",
  pie: "pie title 시간\n  \"편집\" : 45\n  \"읽기\" : 30\n  \"찾기\" : 15 !",
  bar: "막대\ntitle 월별\n1월 : 12\n2월 : 18\n3월 : 24 !",
};
const TYPE = { flow: "flow", mermaid: "flow", sequence: "sequence", state: "state", timeline: "timeline", tree: "tree", mindmap: "tree", layers: "layers", quadrant: "quadrant", swimlane: "swimlane", er: "er", pie: "pie", bar: "bar" };

const flat = (items) => items.flatMap((it) => (it.k === "g" ? [it, ...flat(it.items)] : [it]));

// ---------- 읽기 ----------
test("읽기: 열한 종류(+Mermaid·mindmap) 모두 알아본다", () => {
  for (const [k, src] of Object.entries(S)) assert.equal(D.parseDiagram(src).type, TYPE[k], k);
  assert.equal(D.parseDiagram("gantt\n  title x").type, "unknown");
  assert.equal(D.parseDiagram("A --> B").type, "flow", "머리 없이 화살표만 있으면 흐름도");
});
test("읽기: 흐름도 강조(!·:::focal·class)·선택(?)·이름 | 보조·선 종류", () => {
  const d = D.parseDiagram(S.flow);
  const n = Object.fromEntries(d.nodes.map((x) => [x.id, x]));
  assert.equal(d.title, "이걸 스킬로 만들까?");
  assert.equal(n["스킬"].focal, true);
  assert.equal(n["일회"].sub, "손으로 유지");
  assert.equal(n["반복"].shape, "diamond");
  assert.equal(d.edges.find((e) => e.to === "스킬").kind, "thick");
  const m = D.parseDiagram(S.mermaid);
  assert.equal(m.nodes.find((x) => x.id === "F").focal, true);
  assert.equal(m.edges.find((e) => e.to === "E").kind, "dotted");
  assert.equal(m.dir, "LR");
  const o = D.parseDiagram("흐름도\nA --> B ?\nclass A focal");
  assert.equal(o.nodes.find((x) => x.id === "B").optional, true);
  assert.equal(o.nodes.find((x) => x.id === "A").focal, true);
});
test("읽기: 순서도 짧은 문법(-> 부름, --> 대답 점선, ! 강조)과 Mermaid 묶음(alt·else·end)", () => {
  const s = D.parseDiagram("순서도\nA -> B : 부름\nB --> A : 대답 !");
  const msgs = s.steps.filter((x) => x.kind === "msg");
  assert.equal(msgs.length, 2);
  assert.equal(msgs[0].dashed, false); assert.equal(msgs[1].dashed, true); assert.equal(msgs[1].focal, true);
  const m = D.parseDiagram(S.sequence);
  assert.deepEqual(m.parts.map((p) => p.label), ["사용자", "서버"]);
  assert.ok(m.steps.some((x) => x.kind === "open" || x.kind === "block"), "alt 묶음");
});
test("읽기: 상태도 시작·끝([*])·이름표, 타임라인 날짜·강조, 트리 깊이, 레이어 순서", () => {
  const st = D.parseDiagram(S.state);
  assert.ok(st.nodes.some((n) => n.shape === "start") && st.nodes.some((n) => n.shape === "end"));
  assert.equal(st.edges.find((e) => e.label === "도착").focal ?? st.edges.find((e) => e.label === "도착").kind === "thick", true);
  const tl = D.parseDiagram(S.timeline);
  assert.deepEqual(tl.events.map((e) => e.when), ["2026-01", "2026-02", "2026-06"]);
  assert.equal(tl.events[2].focal, true); assert.equal(tl.events[2].name, "출시"); assert.equal(tl.events[2].sub, "1.0");
  const tr = D.parseDiagram(S.tree);
  assert.equal(tr.roots.length, 1); assert.equal(tr.roots[0].children.length, 3); assert.equal(tr.roots[0].focal, true);
  const ly = D.parseDiagram(S.layers);
  assert.deepEqual(ly.layers.map((l) => l.name), ["화면", "블록", "저장"]);
  assert.equal(ly.layers[1].focal, true);
});
test("읽기: 사분면 점(0~1 밖은 막음)·스윔레인 줄·ER 열·원·막대 값", () => {
  const q = D.parseDiagram(S.quadrant + "\n밖 : [3, -1]");
  assert.equal(q.points.length, 3);
  for (const p of q.points) assert.ok(p.x >= 0 && p.x <= 1 && p.y >= 0 && p.y <= 1, "0~1 안");
  const sw = D.parseDiagram(S.swimlane);
  assert.deepEqual(sw.lanes.map((l) => l.name), ["사용자", "오디세이", "리더"]);
  const er = D.parseDiagram(S.er);
  assert.deepEqual(er.entities.map((e) => e.name), ["USER", "ORDER"]);
  assert.equal(er.rels.length, 1);
  assert.deepEqual(D.parseDiagram(S.pie).slices.map((s) => s.value), [45, 30, 15]);
  assert.deepEqual(D.parseDiagram(S.bar).bars.map((b) => b.value), [12, 18, 24]);
});

// ---------- 배치 ----------
const pathSegs = (d) => {
  // M x,y · L x,y · Q cx,cy x,y 만 쓴다. L 마디는 가로나 세로여야 한다(직각 연결선, 모서리만 Q 로 둥글게)
  const t = d.match(/[MLQ]|-?[\d.]+/g);
  const segs = []; let cur = null, i = 0;
  while (i < t.length) {
    const c = t[i++];
    if (c === "M") { cur = [+t[i], +t[i + 1]]; i += 2; }
    else if (c === "L") { const p = [+t[i], +t[i + 1]]; i += 2; segs.push([cur, p]); cur = p; }
    else if (c === "Q") { cur = [+t[i + 2], +t[i + 3]]; i += 4; }
    else throw new Error("모르는 경로 명령 " + c);
  }
  return segs;
};
test("배치: 모든 종류가 그려지고 크기가 유한하다", () => {
  for (const [k, src] of Object.entries(S)) {
    const L = D.layoutDiagram(D.parseDiagram(src));
    assert.ok(L, k);
    assert.ok(Number.isFinite(L.width) && Number.isFinite(L.height) && L.width > 100 && L.height > 60, k);
    for (const it of flat(L.items)) for (const v of ["x", "y", "w", "h", "x1", "y1", "x2", "y2", "cx", "cy", "r"]) if (it[v] !== undefined) assert.ok(Number.isFinite(it[v]), `${k} ${it.k}.${v}`);
  }
});
test("배치: 순서도 안 닫은 묶음은 입력 끝에서 end 와 똑같이 닫는다(안쪽부터, 바깥이 감쌈)", () => {
  const body = "sequenceDiagram\n  A->>B: x\n  alt 맞음\n    B-->>A: y\n  loop 반복\n    A->>B: z";
  const open = D.layoutDiagram(D.parseDiagram(body));
  assert.deepEqual(open, D.layoutDiagram(D.parseDiagram(body + "\n  end\n  end")));
  const [outer, inner] = flat(open.items).filter((it) => it.k === "rect" && it.c === "dg-frame");
  assert.ok(outer && inner, "묶음 둘");
  assert.ok(outer.x <= inner.x - 4 && outer.x + outer.w >= inner.x + inner.w + 4 && outer.y + outer.h === inner.y + inner.h + 20);
});
test("배치: 흐름도·상태도·스윔레인 연결선은 직각(가로·세로 마디만)", () => {
  for (const k of ["flow", "mermaid", "state", "swimlane"]) {
    const L = D.layoutDiagram(D.parseDiagram(S[k]));
    const edges = flat(L.items).filter((it) => it.k === "path" && /dg-edge/.test(it.c));
    assert.ok(edges.length > 0, k);
    for (const e of edges) for (const [a, b] of pathSegs(e.d)) assert.ok(Math.abs(a[0] - b[0]) < 0.11 || Math.abs(a[1] - b[1]) < 0.11, `${k} 비스듬한 마디 ${e.d}`);
  }
});
test("배치: 화살표 이름표(가림 바탕)는 상자를 가리지 않고, 선은 상자보다 먼저 그린다", () => {
  for (const k of ["flow", "mermaid", "state", "swimlane"]) {
    const L = D.layoutDiagram(D.parseDiagram(S[k]));
    const groups = flat(L.items).filter((it) => it.k === "g" && it.c === "dg-n");
    const boxes = groups.map((g) => g.items.find((x) => x.k === "rect")).filter(Boolean);
    const masks = flat(L.items).filter((it) => it.k === "rect" && it.c === "dg-mask");
    for (const m of masks) for (const b of boxes) assert.ok(!(m.x < b.x + b.w && b.x < m.x + m.w && m.y < b.y + b.h && b.y < m.y + m.h), `${k} 이름표가 상자를 가림`);
    const top = L.items.map((it) => (it.k === "g" && it.c === "dg-n" ? "n" : it.k === "path" && /dg-edge/.test(it.c) ? "e" : ""));
    const lastEdge = top.lastIndexOf("e"), firstNode = top.indexOf("n");
    if (firstNode >= 0 && lastEdge >= 0) assert.ok(lastEdge < firstNode, `${k}: 선 다음에 상자`);
  }
});
test("배치: 상자는 서로 겹치지 않고 강조색은 한 곳 이상 쓰지만 넘치지 않는다", () => {
  for (const k of ["flow", "mermaid", "state", "tree", "swimlane"]) {
    const L = D.layoutDiagram(D.parseDiagram(S[k]));
    const groups = flat(L.items).filter((it) => it.k === "g" && it.c === "dg-n");
    const boxes = groups.map((g) => g.items.find((x) => x.k === "rect" && /dg-box|dg-under/.test(x.c || ""))).filter(Boolean);
    const shapes = groups.flatMap((g) => g.items.filter((x) => /dg-box/.test(x.c || "")));
    for (let i = 0; i < boxes.length; i++) for (let j = i + 1; j < boxes.length; j++) {
      const a = boxes[i], b = boxes[j];
      assert.ok(!(a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h), `${k} 상자 겹침`);
    }
    const focal = shapes.filter((b) => /is-focal/.test(b.c || "")).length;
    const accentEdges = flat(L.items).filter((it) => it.k === "path" && /dg-edge.*is-accent/.test(it.c || "")).length;
    assert.ok(focal <= 2, `${k} 강조 상자 ${focal}`);
    assert.ok(focal + accentEdges >= 1, `${k} 강조 없음`);
  }
});

// ---------- 그리기·XSS ----------
const XSS = ["<script>alert(1)</script>", "<img src=x onerror=alert(1)>", "javascript:alert(1)", "\"><svg onload=alert(1)>", "</text><script>x</script>", "<foreignObject><a href=x>"];
test("그리기: 모든 종류 SVG(role=img·제목·설명), 클래스만 쓰고 style 없음, dg-ok 표시", () => {
  for (const [k, src] of Object.entries(S)) {
    const box = fakeBox();
    const r = D.renderDiagram(box, src);
    assert.equal(r.ok, true, k);
    assert.match(box.className, /\bdg-ok\b/);
    const svg = box.children.find((c) => c.tagName === "svg");
    assert.equal(svg.attrs.role, "img");
    assert.match(svg.attrs.class, new RegExp(`dg-svg dg-k-${TYPE[k]}`));
    assert.ok(svg.children.some((c) => c.tagName === "title") && svg.children.some((c) => c.tagName === "desc"));
    assertSafeTree(box);
  }
  const bad = fakeBox();
  assert.equal(D.renderDiagram(bad, "gantt\n  x").ok, false);
  assert.doesNotMatch(bad.className, /dg-ok/);
});
test("XSS: 열한 종류 모두 이름·제목·이름표에 넣은 태그는 글자로만, 위험 요소·속성 없음", () => {
  for (const x of XSS) {
    const q = x.replace(/[\[\]{}()|"]/g, "");
    const srcs = [
      `흐름도\ntitle ${q}\nA[${q}] -- ${q} --> B(${q} | ${q})`,
      `graph TD\n  A["${q}"] -->|${q}| B\n  click A "javascript:alert(1)"\n  style A fill:#f00`,
      `sequenceDiagram\n  participant A as ${q}\n  A->>B: ${q}\n  Note over A: ${q}\n  alt ${q}\n  A-->>B: x\n  end`,
      `stateDiagram-v2\n  [*] --> A : ${q}\n  state "${q}" as B\n  A --> B`,
      `타임라인\ntitle ${q}\n2026-01 : ${q} | ${q}`,
      `조직도\n${q}\n  ${q}`,
      `레이어\nup ${q}\n${q} | ${q} | ${q}`,
      `사분면\nx-axis ${q} --> ${q}\nquadrant-1 ${q}\n${q} : [0.5, 0.5]`,
      `스윔레인\n${q} : ${q} > 나\n나 -> ${q} : ${q}`,
      `erDiagram\n  A {\n    string ${q} PK\n  }\n  A ||--o{ B : ${q}`,
      `pie title ${q}\n  "${q}" : 1`,
      `막대\ntitle ${q}\n${q} : 3`,
      `${q}\n  A --> B`,
    ];
    for (const src of srcs) { const box = fakeBox(); D.renderDiagram(box, src); assertSafeTree(box); }
  }
  const box = fakeBox();
  D.renderDiagram(box, "흐름도\nA[<img src=x onerror=alert(1)>] --> B");
  assert.match(box.textContent, /<img src=x onerror=alert\(1\)>/, "글자로 남는다");
});

// ---------- 내보내기 ----------
test("내보내기: 도식 SVG 는 허용 목록으로 — 글은 escape, 모르는 태그·속성은 빠진다", () => {
  const box = fakeBox();
  D.renderDiagram(box, "흐름도\nA[<b>x</b> & \"q\"] --> B");
  const svg = box.children.find((c) => c.tagName === "svg");
  const out = X.serializeDiagramSvg(svg);
  assert.match(out, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg"/);
  assert.match(out, /&lt;b&gt;x&lt;\/b&gt; &amp; &quot;q&quot;/);
  assert.doesNotMatch(out, /<b>|style=|on[a-z]+=/);
  const doc = new FakeDoc();
  const evil = doc.createElementNS("", "svg");
  evil.setAttribute("class", "dg-svg");
  evil.setAttribute("onload", "alert(1)");
  evil.setAttribute("style", "x");
  const s = doc.createElementNS("", "script"); s.textContent = "alert(1)";
  const fo = doc.createElementNS("", "foreignObject");
  const p = doc.createElementNS("", "path"); p.setAttribute("d", "M0,0 L1,1\" onload=\"x"); p.setAttribute("marker-end", "url(http://x/#a)");
  const r = doc.createElementNS("", "rect"); r.setAttribute("width", "10"); r.setAttribute("fill", "url(javascript:x)");
  evil.append(s, fo, p, r);
  const o2 = X.serializeDiagramSvg(evil);
  assert.equal(o2, '<svg xmlns="http://www.w3.org/2000/svg" class="dg-svg"><path></path><rect width="10"></rect></svg>');
});
test("내보내기: serializeSafe 는 dg-svg 만 살리고 다른 svg 는 빼며, 그린 도식 옆 원문은 뺀다", () => {
  const mk = (tag, cls, kids = [], text) => {
    const n = { nodeType: 1, tagName: tag.toUpperCase(), childNodes: kids, attributes: cls ? [{ name: "class", value: cls }] : [], getAttribute: (k) => (k === "class" ? cls ?? null : null), parentNode: null };
    for (const k of kids) k.parentNode = n;
    n.querySelector = (sel) => (sel === ":scope > .dg-ok" ? kids.find((k) => /\bdg-ok\b/.test(k.getAttribute ? k.getAttribute("class") || "" : "")) || null : null);
    if (text !== undefined) n.childNodes.push({ nodeType: 3, nodeValue: text });
    return n;
  };
  const dsvg = mk("svg", "dg-svg dg-k-flow", [mk("rect", "dg-bg")]);
  const other = mk("svg", "x", [mk("rect", "y")]);
  const wrap = mk("div", "nb-widget", [mk("div", "nb-diagram-box dg-ok", [dsvg]), mk("pre", "nb-src", [], "graph TD")]);
  const out = N.serializeSafe(mk("div", "page", [wrap, other]));
  assert.match(out, /<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" class="dg-svg dg-k-flow"><rect class="dg-bg"><\/rect><\/svg>/);
  assert.doesNotMatch(out, /graph TD/, "그린 도식의 원문은 뺀다");
  assert.doesNotMatch(out, /class="y"/, "다른 svg 는 뺀다");
  const failed = mk("div", "nb-widget", [mk("div", "nb-diagram-box", []), mk("pre", "nb-src", [], "gantt")]);
  assert.match(N.serializeSafe(failed), /gantt/, "그리지 못했으면 원문이 남는다");
});
test("CSS: blocks.css 의 dg 묶음 = DIAGRAM_CSS = 내보내기 CSS 안, hex·px 없음, 쓰는 변수는 theme.css 어두운 판·인쇄 판에 다 있다", () => {
  const css = readFileSync(new URL("../../web/css/blocks.css", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  const m = /\/\* dg:start[^\n]*\*\/\n([^]*?)\/\* dg:end \*\//.exec(css);
  assert.ok(m, "dg:start … dg:end");
  assert.equal(m[1], X.DIAGRAM_CSS);
  assert.ok(E.BLOCKS_EXPORT_CSS.includes(X.DIAGRAM_CSS));
  for (const v of X.DIAGRAM_EXPORT_VARS) assert.ok(E.BLOCKS_EXPORT_VARS.includes(v), v);
  assert.doesNotMatch(X.DIAGRAM_CSS, /#[0-9a-f]{3,8}\b|\d+px\b/i);
  assert.doesNotMatch(X.DIAGRAM_CSS, /\.nb-src\s*\{[^}]*display:\s*none/);
  const theme = readFileSync(new URL("../../web/css/theme.css", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  const light = theme.slice(theme.indexOf("[data-print]")); // 인쇄·내보내기용 흰 종이 값(앱 화면은 어두운 판만, R0620)
  for (const v of X.DIAGRAM_EXPORT_VARS.filter((v) => v.startsWith("--dg-"))) {
    assert.ok(new RegExp(v + ":").test(theme), "변수 없음 " + v);
  }
  for (const v of ["--dg-paper", "--dg-ink", "--dg-muted", "--dg-accent", "--dg-node", "--dg-accent-tint"]) assert.ok(new RegExp(v + ":").test(light), "인쇄 판에 없음 " + v);
});
test("자리: ```diagram 울타리는 읽기 화면·실시간 미리보기에서 도식으로", () => {
  assert.ok(M.NB_FENCES.has("diagram") && M.NB_FENCES.has("mermaid"));
  assert.equal(LS.WIDGET_LANGS.diagram, "mermaid");
  assert.equal(LS.WIDGET_LANGS.mermaid, "mermaid");
});
test("출처: diagram.js 맨 위에 MIT 출처 한 줄, vendor 에 원문 라이선스", () => {
  const js = readFileSync(new URL("../../web/js/blocks/diagram.js", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  assert.match(js.split("\n").slice(0, 4).join("\n"), /diagram-design[^\n]*MIT[^\n]*Cathryn Lavery/);
  assert.match(js.split("\n").slice(0, 4).join("\n"), /코드는 옮기지 않았다/);
  const lic = readFileSync(new URL("../../web/vendor/diagram-design-LICENSE", import.meta.url), "utf8").replace(/\r\n/g, "\n");
  assert.match(lic, /^MIT License\s+Copyright \(c\) 2025 Cathryn Lavery/);
});

run();
