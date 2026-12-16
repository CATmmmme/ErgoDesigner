// 도식 모형 → ```diagram 짧은 문법 글(순수, DOM 없음). 도식 고치기 창(diagram-edit.js)이 저장할 때 쓴다.
// 약속: parseDiagram(serializeDiagram(m)) 이 m 과 같은 내용(시험 diagram-serial.test.mjs 가 종류마다 왕복 확인).
//  - 글자 표시: 줄 나눔 → <br>, 문법과 겹치는 글자는 '#번호;'(diagram-parse 의 unesc 가 되돌림).
//  - 읽지 못한 줄·%% 메모(d.unread)는 지우지 않고 끝에 그대로 다시 쓴다.
//  - 종류 바꾸기(convertKind)는 이름·연결처럼 옮길 수 있는 것만 옮긴다.
import { parseDiagram } from "./diagram-parse.js";

export const KINDS = ["flow", "sequence", "state", "timeline", "tree", "layers", "quadrant", "swimlane", "er", "pie", "bar"];
/** 종류 → 짧은 문법 첫 줄 */
export const HEAD = { flow: "흐름도", sequence: "순서도", state: "상태도", timeline: "타임라인", tree: "트리", layers: "레이어", quadrant: "사분면", swimlane: "스윔레인", er: "데이터 모델", pie: "원", bar: "막대" };

/** 종류마다 예시(종류 고르기 판 썸네일·새 도식) */
export const SAMPLES = {
  flow: "흐름도\n시작(시작)\n일[할 일]\n판단{끝났나?}\n끝(끝) !\n시작 --> 일\n일 --> 판단\n판단 -->|예| 끝\n판단 -.->|아니오| 일",
  sequence: "순서도\nparticipant 나\nparticipant 앱\nparticipant 서버\n나 -> 앱 : 누름\n앱 -> 서버 : 요청\n서버 --> 앱 : 결과 !\n앱 --> 나 : 보여 줌",
  state: "상태도\n대기\n진행\n완료 !\n[*] --> 대기\n대기 --> 진행 : 시작\n진행 --> 완료 : 끝냄\n완료 --> [*]",
  timeline: "타임라인\n2026-01 : 기획\n2026-03 : 시안 | 첫 판\n2026-06 : 출시 !",
  tree: "트리\n대표 !\n  개발\n    앱\n    서버\n  디자인",
  layers: "레이어\nL3 | 화면 | 읽기·편집\nL2 | 블록 | 도식·표 !\nL1 | 저장 | md 파일",
  quadrant: "사분면\nx-axis 쉬움 --> 어려움\ny-axis 효과 작음 --> 효과 큼\nquadrant-1 큰 일\nquadrant-2 바로 하기\nquadrant-3 미루기\nquadrant-4 빼기\n붙여넣기 : [0.2, 0.8] !\n표 편집 : [0.7, 0.65]\n아이콘 : [0.3, 0.25]",
  swimlane: "스윔레인\n사용자 : 요청, 확인\n앱 : 처리 !\n요청 -> 처리\n처리 -> 확인",
  er: "데이터 모델\nUSER {\n  int id PK\n  string name\n}\nORDER {\n  int id PK\n  int user_id FK\n}\nUSER ||--o{ ORDER : 주문",
  pie: "원\n\"편집\" : 45\n\"읽기\" : 30\n\"찾기\" : 15 !\n\"설정\" : 10",
  bar: "막대\n1월 : 12\n2월 : 18\n3월 : 24 !\n4월 : 20",
};

// ---------- 글자 표시 ----------
const code = (c) => "#" + c.codePointAt(0) + ";";
/** 공통: #번호; 꼴·<br>·; ·%% 를 글자 그대로 남게 */
function escBase(s) {
  // 한 번에 바꾼다(앞서 넣은 '#59;' 를 다시 건드리지 않게)
  return String(s ?? "").replace(/#(?=(?:\d+|quot);)|<(?=br\s*\/?>)|;|%%|\r?\n/gi, (m) => (m === "#" ? "#35;" : m === "<" ? "#60;" : m === ";" ? "#59;" : m === "%%" ? "%#37;" : "<br>"));
}
/** 이름 끝 ' !'·' ?'·' | ' 는 표시로 읽히니 글자에서 붙여 쓴다(이 셋은 문법 표시라 이름에 못 둔다) */
export function cleanName(s) {
  return String(s ?? "").replace(/\s+\|\s+/g, " / ").replace(/\s+([!?])$/u, "$1").trim();
}
const lab = (name, sub, focal, optional, chars) => {
  const e = (t) => escBase(cleanName(t)).replace(chars || /(?!)/g, code);
  let s = e(name);
  if (sub) s += " | " + e(sub);
  if (optional) s += " ?";
  if (focal) s += " !";
  return s;
};
const num = (v) => { const n = Number(v); return Number.isFinite(n) ? String(n) : "0"; };

// ---------- 흐름도 ----------
const SHAPE_OC = { rect: ["[", "]"], round: ["(", ")"], circle: ["((", "))"], stadium: ["([", "])"], subroutine: ["[[", "]]"], cylinder: ["[(", ")]"], hexagon: ["{{", "}}"], para: ["[/", "/]"], diamond: ["{", "}"], flag: [">", "]"] };
export const FLOW_SHAPES = Object.keys(SHAPE_OC);
const RESERVED = /^(subgraph|end$|direction\b|classDef\b|style\b|linkStyle\b|click\b|title\s|class\s)/;
const WORDS = /^(end|subgraph|title|class|style|click|direction|state|participant|actor|note|loop|alt|opt|par|else|section|lane|up|down|unit|showData)$/i;
/** 이름 → 쓸 수 있는 id(글자·숫자·_), taken 과 겹치지 않게 */
export function safeId(s, taken = new Set(), base = "n") {
  let id = String(s || "").normalize("NFC").replace(/[^\p{L}\p{N}_]+/gu, "_").replace(/^_+|_+$/g, "").slice(0, 24);
  if (!id || RESERVED.test(id) || WORDS.test(id)) id = base + (id ? "_" + id : "");
  let k = id, i = 2;
  while (taken.has(k)) k = id + "_" + i++;
  return k;
}
function flowLines(d) {
  const out = [HEAD.flow + (d.dir && d.dir !== "TB" ? " " + d.dir : "")];
  if (d.title) out.push("title " + escBase(d.title));
  for (const n of d.nodes) {
    const [o, c] = SHAPE_OC[n.shape] || SHAPE_OC.rect;
    // 닫는 괄호 글자·| ·" 는 글자 표시로
    const chars = new RegExp("[" + [...new Set((c + "|\"").split(""))].map((x) => "\\" + x).join("") + "]", "g");
    const plain = n.label === n.id && !n.sub && (n.shape || "rect") === "rect" && !n.optional;
    out.push(plain ? n.id + (n.focal ? " !" : "") : `${n.id}${o}${lab(n.label, n.sub, false, false, chars)}${c}${n.focal ? " !" : ""}${n.optional ? " ?" : ""}`);
  }
  for (const e of d.edges) {
    const head = e.arrow === "arrow" ? ">" : e.arrow === "cross" ? "x" : e.arrow === "circle" ? "o" : "";
    const body = e.kind === "thick" ? (head ? "==" : "===") : e.kind === "dotted" ? (head ? "-.-" : "-.-") : head ? "--" : "---";
    const lb = e.label ? "|" + escBase(e.label).replace(/\|/g, "#124;") + "|" : "";
    out.push(`${e.from} ${e.back ? "<" : ""}${body}${head}${lb} ${e.to}`);
  }
  return out;
}

// ---------- 상태도 ----------
function stateLines(d) {
  const out = [HEAD.state + (d.dir && d.dir !== "LR" ? " " + d.dir : "")];
  if (d.title) out.push("title " + escBase(d.title));
  for (const n of d.nodes) {
    if (n.shape === "start" || n.shape === "end") continue;
    if (n.shape === "choice" || n.shape === "bar") { out.push(`state ${n.id} <<${n.shape === "choice" ? "choice" : "fork"}>>`); continue; }
    if (n.label === n.id && !n.sub && !n.optional) out.push(n.id + (n.focal ? " !" : ""));
    else if (!n.label && !n.sub) out.push(`state "${n.optional ? " ?" : ""}" as ${n.id}${n.focal ? " !" : ""}`);
    else out.push(`${n.id} : ${lab(n.label, n.sub, n.focal, n.optional)}`);
  }
  for (const e of d.edges) {
    const a = e.from.startsWith("[*]") ? "[*]" : e.from, b = e.to.startsWith("[*]") ? "[*]" : e.to;
    const op = e.kind === "thick" ? "==>" : e.kind === "dotted" ? "-.->" : "-->";
    out.push(`${a} ${op} ${b}${e.label ? " : " + escBase(cleanName(e.label)) : ""}`);
  }
  return out;
}

// ---------- 순서도 ----------
const SEQ_OPS = {
  short: { "0arrow": "->", "1arrow": "-->", "0cross": "-x", "1cross": "--x", "0open": "-)", "1open": "--)" },
  mermaid: { "0arrow": "->>", "1arrow": "-->>", "0none": "->", "1none": "-->", "0cross": "-x", "1cross": "--x", "0open": "-)", "1open": "--)" },
};
function sequenceLines(d) {
  const mer = d.steps.some((s) => s.kind === "msg" && s.arrow === "none");
  const ops = mer ? SEQ_OPS.mermaid : SEQ_OPS.short;
  const out = [mer ? "sequenceDiagram" : HEAD.sequence];
  if (d.title) out.push("title " + escBase(d.title));
  for (const p of d.parts) {
    const kw = p.actor ? "actor" : "participant";
    const plain = p.label === p.id && !p.sub && !p.focal && !p.optional;
    out.push(plain ? `${kw} ${p.id}` : `${kw} ${p.id} as ${lab(p.label, p.sub, p.focal, p.optional)}`);
  }
  let depth = 0;
  const ind = (k = 0) => "  ".repeat(Math.max(0, depth + k));
  for (const s of d.steps) {
    if (s.kind === "msg") {
      const op = ops[(s.dashed ? 1 : 0) + s.arrow] || ops[(s.dashed ? 1 : 0) + "arrow"];
      const t = escBase(cleanName(s.text)) + (s.focal ? " !" : "");
      out.push(`${ind()}${s.from} ${op} ${s.to} :${t ? " " + t : ""}`);
    } else if (s.kind === "open") { out.push(`${ind()}${s.op}${s.guard ? " " + escBase(s.guard) : ""}`); depth++; }
    else if (s.kind === "else") out.push(`${ind(-1)}${s.op || "else"}${s.guard ? " " + escBase(s.guard) : ""}`);
    else if (s.kind === "end") { depth--; out.push(ind() + "end"); }
    else if (s.kind === "note") out.push(`${ind()}note ${s.where} ${s.ids.join(",")}: ${escBase(s.text)}`);
  }
  return out;
}

// ---------- 타임라인 ----------
function timelineLines(d) {
  const out = [HEAD.timeline];
  if (d.title) out.push("title " + escBase(d.title));
  let sec = "";
  const colon = /(\s):(?=\s)/g;
  for (const e of d.events) {
    if ((e.section || "") !== sec) { sec = e.section || ""; if (sec) out.push("section " + escBase(sec)); }
    const more = e.more || [];
    const subIsMore = more.length && e.sub === more.join(" · ");
    const when = escBase(cleanName(e.when)).replace(/:/g, "#58;") || "-";
    let s = `${when} : ${lab(e.name, subIsMore ? "" : e.sub, e.focal, false).replace(colon, "$1#58;")}`;
    for (const m of more) s += " : " + escBase(m).replace(colon, "$1#58;");
    out.push(s);
  }
  return out;
}

// ---------- 트리 ----------
const TREE_HEAD = { org: "조직도", tree: HEAD.tree, mindmap: "mindmap" };
function treeLines(d) {
  const out = [TREE_HEAD[d.variant] || HEAD.tree];
  if (d.title) out.push("title " + escBase(d.title));
  const walk = (n, depth) => {
    const t = lab(n.name, n.sub, n.focal, n.optional).replace(/^([-*+])(?=\s)/, (c) => code(c)).replace(/^::/, "#58;:");
    out.push("  ".repeat(depth) + (t || "-"));
    for (const c of n.children || []) walk(c, depth + 1);
  };
  for (const r of d.roots) walk(r, 0);
  return out;
}

// ---------- 레이어 ----------
function layerLines(d) {
  const out = [HEAD.layers];
  if (d.title) out.push("title " + escBase(d.title));
  if (d.up) out.push("up " + escBase(d.up));
  if (d.down) out.push("down " + escBase(d.down));
  const e = (t) => escBase(cleanName(t)).replace(/^([-*+])(?=\s)/, (c) => code(c));
  for (const l of d.layers) out.push(`${e(l.tag) || "-"} | ${e(l.name) || "-"} |${l.note ? " " + e(l.note) : ""}${l.focal ? " !" : ""}`);
  return out;
}

// ---------- 사분면 ----------
function quadrantLines(d) {
  const out = [HEAD.quadrant];
  if (d.title) out.push("title " + escBase(d.title));
  for (const ax of ["x", "y"]) {
    const [a, b] = d[ax] || ["", ""];
    if (a) out.push(`${ax}-axis ${escBase(a)} --> ${escBase(b) || "-"}`);
    else if (b) out.push(`${ax}-axis ${escBase(b)}`);
  }
  (d.names || []).forEach((n, i) => { if (n) out.push(`quadrant-${i + 1} ${escBase(n)}`); });
  for (const p of d.points) out.push(`${escBase(cleanName(p.name)).replace(/:/g, "#58;") || "점"} : [${num(p.x)}, ${num(p.y)}]${p.focal ? " !" : ""}`);
  return out;
}

// ---------- 스윔레인 ----------
const SW_CH = /[,:>|]/g;
function swimLines(d) {
  const out = [HEAD.swimlane];
  if (d.title) out.push("title " + escBase(d.title));
  d.lanes.forEach((ln, i) => {
    const steps = d.steps.filter((s) => s.lane === i);
    const list = steps.map((s) => lab(s.name, s.sub, s.focal, s.optional, SW_CH)).join(", ");
    out.push(`${escBase(cleanName(ln.name)).replace(SW_CH, code) || "줄"} :${list ? " " + list : ""}`);
  });
  const nm = (id) => escBase(cleanName(id)).replace(SW_CH, code);
  for (const e of d.edges) {
    const op = e.kind === "thick" ? "=>" : e.kind === "dotted" ? "-->" : "->";
    out.push(`${nm(e.from)} ${op} ${nm(e.to)}${e.label ? " : " + escBase(e.label) : ""}`);
  }
  return out;
}

// ---------- 데이터 모델 ----------
const CARD_L = { "1": "||", "0..1": "|o", N: "}|", "0..N": "}o" };
const CARD_R = { "1": "||", "0..1": "o|", N: "|{", "0..N": "o{" };
export const CARDS = Object.keys(CARD_L);
function erLines(d) {
  const out = [HEAD.er];
  if (d.title) out.push("title " + escBase(d.title));
  const head = (e) => e.id + (e.name && e.name !== e.id ? `["${String(e.name).replace(/"/g, "'").replace(/\n/g, " ")}"]` : "") + (e.focal ? " !" : "");
  for (const e of d.entities) {
    if (!e.fields.length) { out.push(head(e)); continue; }
    out.push(head(e) + " {");
    for (const f of e.fields) out.push(`  ${f.type || "string"} ${f.name || "col"}${f.keys && f.keys.length ? " " + f.keys.join(",") : ""}${f.note ? ` "${String(f.note).replace(/"/g, "'")}"` : ""}`);
    out.push("}");
  }
  for (const r of d.rels) {
    const t = escBase(cleanName(r.label)) + (r.focal ? " !" : "");
    out.push(`${r.from} ${CARD_L[r.ca] || "||"}${r.dashed ? ".." : "--"}${CARD_R[r.cb] || "||"} ${r.to}${t ? " : " + t : ""}`);
  }
  return out;
}

// ---------- 원·막대 ----------
function pieLines(d) {
  const out = [HEAD.pie];
  if (d.title) out.push("title " + escBase(d.title));
  if (d.showData) out.push("showData");
  for (const s of d.slices) out.push(`"${cleanName(s.label).replace(/"/g, "'").replace(/\n/g, " ")}" : ${num(s.value)}${s.focal ? " !" : ""}`);
  return out;
}
function barLines(d) {
  const out = [HEAD.bar];
  if (d.title) out.push("title " + escBase(d.title));
  if (d.unit) out.push("unit " + escBase(d.unit));
  if (d.yLabel) out.push(`y-axis "${String(d.yLabel).replace(/"/g, "'")}"`);
  for (const b of d.bars) {
    const l = cleanName(b.label).replace(/\n/g, " ");
    const bare = l && !/[:"]/.test(l) && !/^(title|unit|x-axis|y-axis|bar|line)\b/.test(l) && !/^%%/.test(l);
    out.push(`${bare ? l : `"${l.replace(/"/g, "'")}"`} : ${num(b.value)}${b.focal ? " !" : ""}`);
  }
  return out;
}

const WRITERS = { flow: flowLines, state: stateLines, sequence: sequenceLines, timeline: timelineLines, tree: treeLines, layers: layerLines, quadrant: quadrantLines, swimlane: swimLines, er: erLines, pie: pieLines, bar: barLines };

/** 모형 → 펜스 안 글(펜스 줄은 빼고). 모르는 종류면 null */
export function serializeDiagram(d) {
  const w = d && WRITERS[d.type];
  if (!w) return null;
  const lines = w(d);
  for (const u of d.unread || []) if (u) lines.push(u);
  return lines.join("\n");
}

/** 글 → 고치기 창이 다룰 모형(한 번 쓰고 다시 읽어 늘 같은 꼴). 다룰 수 없으면 null */
export function editableModel(src) {
  const d = parseDiagram(src);
  if (!WRITERS[d.type]) return null;
  return parseDiagram(serializeDiagram(d));
}

/** 내용 비교용: 알림·순서 번호를 뺀 모형 */
export function contentOf(d) {
  const strip = (o) => {
    if (Array.isArray(o)) return o.map(strip);
    if (!o || typeof o !== "object") return o;
    const r = {};
    for (const [k, v] of Object.entries(o)) if (!["notes", "order", "unread", "head"].includes(k)) r[k] = strip(v);
    return r;
  };
  const c = strip(d);
  if (c && c.type === "state" && Array.isArray(c.nodes)) c.nodes = [...c.nodes].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0)); // 시작·끝 점은 전이에서 생겨 자리가 바뀔 수 있다
  if (c && c.type === "timeline") for (const e of c.events) delete e.more; // 'more' 는 sub 로 합쳐 읽힌다
  return c;
}

// ---------- 종류 바꾸기 ----------
/** 모형 → 공용 꼴 {title, items:[{name,sub,focal,value,when,x,y}], links:[{a,b,label}]} */
export function toGeneric(d) {
  const g = { title: d.title || "", items: [], links: [] };
  const idx = new Map();
  const add = (key, it) => { idx.set(key, g.items.length); g.items.push({ name: it.name || "", sub: it.sub || "", focal: !!it.focal, value: it.value, when: it.when, x: it.x, y: it.y }); };
  const link = (a, b, label) => { if (idx.has(a) && idx.has(b)) g.links.push({ a: idx.get(a), b: idx.get(b), label: label || "" }); };
  switch (d.type) {
    case "flow": case "state":
      for (const n of d.nodes) if (n.shape !== "start" && n.shape !== "end") add(n.id, { name: n.label || n.id, sub: n.sub, focal: n.focal });
      for (const e of d.edges) link(e.from, e.to, e.label);
      break;
    case "sequence":
      for (const p of d.parts) add(p.id, { name: p.label, sub: p.sub, focal: p.focal });
      for (const s of d.steps) if (s.kind === "msg") link(s.from, s.to, s.text);
      break;
    case "er":
      for (const e of d.entities) add(e.id, { name: e.name, focal: e.focal });
      for (const r of d.rels) link(r.from, r.to, r.label);
      break;
    case "swimlane":
      for (const s of d.steps) add(s.id, { name: s.name, sub: s.sub, focal: s.focal });
      for (const e of d.edges) link(e.from, e.to, e.label);
      break;
    case "tree": {
      let k = 0;
      const walk = (n, parent) => { const key = "t" + k++; add(key, n); if (parent) link(parent, key, ""); (n.children || []).forEach((c) => walk(c, key)); };
      d.roots.forEach((r) => walk(r, null));
      break;
    }
    case "timeline": d.events.forEach((e, i) => add(i, { name: e.name, sub: e.sub, focal: e.focal, when: e.when })); break;
    case "layers": d.layers.forEach((l, i) => add(i, { name: l.name, sub: l.note, focal: l.focal })); break;
    case "quadrant": d.points.forEach((p, i) => add(i, { name: p.name, focal: p.focal, x: p.x, y: p.y })); break;
    case "pie": d.slices.forEach((s, i) => add(i, { name: s.label, focal: s.focal, value: s.value })); break;
    case "bar": d.bars.forEach((b, i) => add(i, { name: b.label, focal: b.focal, value: b.value })); break;
  }
  return g;
}

/** 공용 꼴 → 그 종류 모형(글로 써서 다시 읽은 꼴). 옮길 게 없으면 예시 */
export function fromGeneric(type, g) {
  const items = g.items.filter((it) => String(it.name || "").trim());
  if (!items.length) { const d = parseDiagram(SAMPLES[type]); if (g.title) d.title = g.title; return parseDiagram(serializeDiagram(d)); }
  const keep = new Map(g.items.map((it, i) => [i, items.indexOf(it)]));
  const links = g.links.map((l) => ({ a: keep.get(l.a), b: keep.get(l.b), label: l.label })).filter((l) => l.a >= 0 && l.b >= 0);
  const ids = [];
  const taken = new Set();
  for (const it of items) { const id = safeId(it.name, taken); taken.add(id); ids.push(id); }
  let d;
  switch (type) {
    case "flow": case "state":
      d = { type, dir: type === "state" ? "LR" : "TB", nodes: items.map((it, i) => ({ id: ids[i], label: it.name, sub: it.sub, shape: type === "state" ? "state" : "rect", focal: it.focal, optional: false })), edges: links.map((l) => ({ from: ids[l.a], to: ids[l.b], label: l.label, kind: "solid", arrow: "arrow", back: false })) };
      break;
    case "sequence":
      d = { type, parts: items.map((it, i) => ({ id: ids[i], label: it.name, sub: it.sub, actor: false, focal: it.focal, optional: false })), steps: links.map((l) => ({ kind: "msg", from: ids[l.a], to: ids[l.b], dashed: false, arrow: "arrow", text: l.label, focal: false })) };
      break;
    case "er":
      d = { type, entities: items.map((it, i) => ({ id: ids[i], name: it.name, fields: [], focal: it.focal })), rels: links.map((l) => ({ from: ids[l.a], to: ids[l.b], ca: "1", cb: "N", label: l.label, dashed: false, focal: false })) };
      break;
    case "swimlane": {
      const names = [];
      const seen = new Set();
      for (const it of items) { let n = cleanName(it.name), k = 2; while (seen.has(n)) n = cleanName(it.name) + " " + k++; seen.add(n); names.push(n); }
      d = { type, lanes: [{ name: "줄 1" }], steps: items.map((it, i) => ({ id: names[i], name: names[i], sub: it.sub, focal: it.focal, optional: false, lane: 0 })), edges: links.map((l) => ({ from: names[l.a], to: names[l.b], label: l.label, kind: "solid", arrow: "arrow" })) };
      break;
    }
    case "tree": {
      const kids = items.map(() => []);
      const hasParent = new Set();
      for (const l of links) if (!hasParent.has(l.b) && l.a !== l.b) { hasParent.add(l.b); kids[l.a].push(l.b); }
      const seen = new Set();
      const mk = (i, depth) => { seen.add(i); const it = items[i]; return { name: it.name, sub: it.sub, focal: it.focal, optional: false, depth, children: depth >= 3 ? [] : kids[i].filter((c) => !seen.has(c)).map((c) => mk(c, depth + 1)) }; };
      const roots = [];
      items.forEach((_, i) => { if (!hasParent.has(i) && !seen.has(i)) roots.push(mk(i, 0)); });
      items.forEach((_, i) => { if (!seen.has(i)) roots.push(mk(i, 0)); });
      d = { type, variant: "tree", roots };
      break;
    }
    case "timeline": d = { type, events: items.map((it, i) => ({ when: it.when || String(i + 1), name: it.name, sub: it.sub, focal: it.focal, more: [], section: "" })) }; break;
    case "layers": d = { type, up: "", down: "", layers: items.slice(0, 12).map((it, i, a) => ({ tag: "L" + (a.length - i), name: it.name, note: it.sub, focal: it.focal })) }; break;
    case "quadrant": d = { type, x: ["", ""], y: ["", ""], names: ["", "", "", ""], points: items.map((it, i) => ({ name: it.name, x: Number.isFinite(it.x) ? it.x : ((i % 4) + 1) / 5, y: Number.isFinite(it.y) ? it.y : ((Math.floor(i / 4) % 4) + 1) / 5, focal: it.focal })) }; break;
    case "pie": d = { type, showData: false, slices: items.map((it) => ({ label: it.name, value: it.value > 0 ? it.value : 1, focal: it.focal })) }; break;
    case "bar": d = { type, yLabel: "", unit: "", bars: items.map((it) => ({ label: it.name, value: Number.isFinite(it.value) ? it.value : 1, focal: it.focal })) }; break;
    default: return null;
  }
  d.title = g.title || "";
  return parseDiagram(serializeDiagram(d));
}

/** 종류 바꾸기: 옮길 수 있는 이름·연결·값은 옮긴다 */
export function convertKind(d, type) {
  if (!d || d.type === type) return d;
  return fromGeneric(type, toGeneric(d));
}
