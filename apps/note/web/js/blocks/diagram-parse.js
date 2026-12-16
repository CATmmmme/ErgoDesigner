// 도식 글 문법 읽기(순수, DOM 없음). ```diagram 짧은 문법과 Mermaid 비슷한 문법을 같이 받는다.
// 종류: flow(흐름도)·sequence(순서도)·state(상태도)·timeline·tree(트리·조직도·mindmap)·layers(레이어 스택)·quadrant(사분면)·
//       swimlane(스윔레인)·er(데이터 모델)·pie(원)·bar(막대). 모르는 줄은 건너뛰고 notes 에 남긴다.
// click·style·classDef·linkStyle·%%{init} 은 읽지 않는다(스크립트·인라인 스타일로 가는 길 없음).
import { markOf, splitSub } from "./diagram-geom.js";

const MAX_SRC = 20000, MAX_NODES = 300, MAX_EDGES = 600, MAX_ITEMS = 60;

const unq = (s) => { const t = String(s).trim(); return /^".*"$/.test(t) ? t.slice(1, -1) : t; };
export const unesc = (s) => unq(s).replace(/<br\s*\/?>/gi, "\n").replace(/#quot;/g, "\"").replace(/#(\d+);/g, (_, n) => { const c = Number(n); return c > 31 && c < 0x10ffff ? String.fromCodePoint(c) : ""; });
const short = (l) => String(l).trim().slice(0, 60);
/** 읽지 못한 줄: 알림 + 원문 그대로 남김(도식 고치기 창이 저장할 때 지우지 않게 끝에 다시 쓴다) */
function skip(out, line, note = "읽지 못한 줄: ") { out.notes.push(note + short(line)); if (out.unread) out.unread.push(String(line).trim()); }
/** 글 → {name, sub, focal, optional} ('이름 | 보조 !') */
function labelOf(raw) {
  const m = markOf(unesc(raw));
  const s = splitSub(m.text);
  const n = markOf(s.name); // '이름 ! | 보조' 처럼 이름 쪽에 붙여도 된다
  return { name: n.text, sub: s.sub, focal: m.focal || n.focal, optional: m.optional || n.optional };
}

// ---------- 흐름도(Mermaid flowchart·graph + 짧은 문법) ----------

// 모양: [글] (글) ((글)) {글} >글] ([글]) [[글]] [(글)] {{글}} [/글/]
const SHAPES = [
  ["((", "))", "circle"], ["([", "])", "stadium"], ["[[", "]]", "subroutine"], ["[(", ")]", "cylinder"], ["{{", "}}", "hexagon"],
  ["[/", "/]", "para"], ["[\\", "\\]", "para"], ["[", "]", "rect"], ["(", ")", "round"], ["{", "}", "diamond"], [">", "]", "flag"],
];
const NODE_RE = /^([\p{L}\p{N}_]+)/u;
// 글 붙은 화살표(-- 글 -->)를 먼저 본다. 묶음: 1 되돌이 2 앞 3 글 4 몸 5 머리 | 6 되돌이 7 몸 8 머리 | 9 |글|
const EDGE_RE = /^(?:(<?)(--|==|-\.)\s+([^\n]*?)\s+(-{2,}|={2,}|\.-+|-\.-*)(>|x|o)?|(<?)(-{2,}|={2,}|-\.+-|-(?=>)|=(?=>))(>|x|o)?)(?:\|([^|\n]*)\|)?/;

function readNode(s) {
  const m = NODE_RE.exec(s);
  if (!m) return null;
  let rest = s.slice(m[1].length);
  let label = null, shape = null;
  for (const [o, c, sh] of SHAPES) {
    if (!rest.startsWith(o)) continue;
    let from = o.length;
    if (rest[from] === "\"") { const q = rest.indexOf("\"", from + 1); if (q > 0) from = q + 1; } // 따옴표 안 닫는 괄호는 라벨 글자(Mermaid)
    const end = rest.indexOf(c, from);
    if (end < 0) continue;
    label = rest.slice(o.length, end);
    shape = sh;
    rest = rest.slice(end + c.length);
    break;
  }
  let focal = false;
  const cls = /^:::([\w-]+)/.exec(rest);
  if (cls) { focal = /^(focal|accent|main)$/i.test(cls[1]); rest = rest.slice(cls[0].length); }
  const bang = /^\s*!(?![=-])/.exec(rest);
  if (bang) { focal = true; rest = rest.slice(bang[0].length); }
  const ask = /^\s*\?(?=\s|$)/.exec(rest); // 'B ?' — 선택(점선 상자)
  if (ask) rest = rest.slice(ask[0].length);
  return { id: m[1], label, shape, focal, optional: !!ask, rest };
}

function parseFlow(lines, dir, out, kind = "flow") {
  const nodes = new Map();
  const edges = [];
  const touch = (n) => {
    if (!nodes.has(n.id)) {
      if (nodes.size >= MAX_NODES) return null;
      nodes.set(n.id, { id: n.id, label: n.id, sub: "", shape: "rect", focal: false, optional: false, order: nodes.size });
    }
    const t = nodes.get(n.id);
    if (n.label !== null) { const l = labelOf(n.label); Object.assign(t, { label: l.name, sub: l.sub, shape: n.shape, optional: l.optional }); if (l.focal) t.focal = true; }
    if (n.focal) t.focal = true;
    if (n.optional) t.optional = true;
    return t;
  };
  const group = (s) => {
    const ids = [];
    for (;;) {
      s = s.trimStart();
      const n = readNode(s);
      if (!n) break;
      if (touch(n)) ids.push(n.id);
      s = n.rest.trimStart();
      if (s.startsWith("&")) { s = s.slice(1); continue; }
      break;
    }
    return { ids, rest: s };
  };
  for (const raw of lines) {
    const line = raw.trim();
    let m;
    if (!line || /^(subgraph|end$|direction\b|classDef\b|style\b|linkStyle\b|click\b|%%)/.test(line)) {
      if (/^(click|style|classDef|linkStyle)\b/.test(line)) out.notes.push(line.split(/\s/)[0] + " 은 그리지 않아요");
      if (/^subgraph\b/.test(line)) out.notes.push("subgraph 묶음은 아직 상자만 그려요");
      if (line && out.unread) out.unread.push(line);
      continue;
    }
    if ((m = /^title\s+(.+)$/.exec(line))) { out.title = unesc(m[1]); continue; }
    if ((m = /^class\s+([\w,\s]+?)\s+([\w-]+)$/.exec(line))) {
      if (/^(focal|accent|main)$/i.test(m[2])) for (const id of m[1].split(",")) { const n = nodes.get(id.trim()); if (n) n.focal = true; }
      continue;
    }
    let g = group(line);
    if (!g.ids.length) { skip(out, line); continue; }
    let s = g.rest;
    while (s) {
      const e = EDGE_RE.exec(s);
      if (!e) { out.notes.push("읽지 못한 줄: " + short(line)); break; }
      const body = (e[2] || "") + (e[4] || e[7] || "");
      let head = e[5] || e[8] || "";
      if (/^-$|^=$/.test(e[7] || "") && !head) head = ">";
      const kindE = body.includes("=") ? "thick" : body.includes(".") ? "dotted" : "solid";
      const label = unesc(e[9] !== undefined ? e[9] : e[3] || "");
      const nx = group(s.slice(e[0].length));
      if (!nx.ids.length) { out.notes.push("화살표 뒤가 비었어요: " + short(line)); break; }
      for (const a of g.ids) for (const b of nx.ids) if (edges.length < MAX_EDGES) edges.push({ from: a, to: b, label, kind: kindE, arrow: head === ">" ? "arrow" : head === "x" ? "cross" : head === "o" ? "circle" : "none", back: !!(e[1] || e[6]) });
      g = nx;
      s = nx.rest;
    }
  }
  return { type: kind, dir, title: out.title || "", nodes: [...nodes.values()], edges, notes: out.notes };
}

// ---------- 상태도(Mermaid stateDiagram + 짧은 문법) ----------
function parseState(lines, dir, out) {
  const nodes = new Map();
  const edges = [];
  let starts = 0, ends = 0;
  const touch = (rawId, end) => {
    let id = rawId.trim();
    if (id === "[*]") id = end ? "[*]end" : "[*]start";
    if (!nodes.has(id)) {
      if (nodes.size >= MAX_NODES) return null;
      const shape = id === "[*]start" ? "start" : id === "[*]end" ? "end" : "state";
      nodes.set(id, { id, label: shape === "state" ? id : "", sub: "", shape, focal: false, optional: false, order: nodes.size });
      if (shape === "start") starts++;
      if (shape === "end") ends++;
    }
    return nodes.get(id);
  };
  for (const raw of lines) {
    const line = raw.trim();
    let m;
    if (!line || line.startsWith("%%")) continue;
    if (/^(classDef|class|style)\b/.test(line)) { if (out.unread) out.unread.push(line); continue; }
    if ((m = /^title\s+(.+)$/.exec(line))) { out.title = unesc(m[1]); continue; }
    if ((m = /^direction\s+(TB|TD|BT|LR|RL)$/.exec(line))) { dir = m[1] === "TD" ? "TB" : m[1]; continue; }
    if (/^(note\b|end note|state\s+\S+\s*\{|\}|--$)/.test(line)) { skip(out, line, "묶음·메모는 아직 그리지 않아요: "); continue; }
    if ((m = /^state\s+"([^"]*)"\s+as\s+([\p{L}\p{N}_]+)\s*(!)?$/u.exec(line))) {
      const n = touch(m[2]); const l = labelOf(m[1] + (m[3] ? " !" : ""));
      if (n) Object.assign(n, { label: l.name, sub: l.sub, focal: l.focal || n.focal, optional: l.optional });
      continue;
    }
    if ((m = /^state\s+([\p{L}\p{N}_]+)\s*<<(choice|fork|join)>>$/u.exec(line))) { const n = touch(m[1]); if (n) Object.assign(n, { shape: m[2] === "choice" ? "choice" : "bar", label: "" }); continue; }
    if ((m = /^(\[\*\]|[\p{L}\p{N}_]+)\s*(-->|->|==>|=>|-\.->)\s*(\[\*\]|[\p{L}\p{N}_]+)\s*(?::\s*(.*))?$/u.exec(line))) {
      const a = touch(m[1], false), b = touch(m[3], true);
      if (a && b && edges.length < MAX_EDGES) {
        const lab = markOf(unesc(m[4] || ""));
        edges.push({ from: a.id, to: b.id, label: lab.text, kind: m[2].includes("=") || lab.focal ? "thick" : m[2].includes(".") ? "dotted" : "solid", arrow: "arrow", back: false });
      }
      continue;
    }
    if ((m = /^([\p{L}\p{N}_]+)\s*:\s*(.+)$/u.exec(line))) {
      const n = touch(m[1]); const l = labelOf(m[2]);
      if (n) Object.assign(n, { label: l.name, sub: l.sub, focal: l.focal || n.focal, optional: l.optional });
      continue;
    }
    if ((m = /^([\p{L}\p{N}_]+)(\s+!)?$/u.exec(line))) { const n = touch(m[1]); if (n && m[2]) n.focal = true; continue; }
    skip(out, line);
  }
  return { type: "state", dir, title: out.title || "", nodes: [...nodes.values()], edges, notes: out.notes, starts, ends };
}

// ---------- 순서도(시퀀스) ----------
function parseSequence(lines, out, mermaid) {
  const parts = new Map();
  const steps = [];
  const part = (raw, label, actor) => {
    let id = String(raw).trim();
    if (!id) return null;
    if (!parts.has(id)) {
      if (parts.size >= 40) return null;
      parts.set(id, { id, label: id, sub: "", actor: !!actor, focal: false, optional: false, order: parts.size });
    }
    const p = parts.get(id);
    if (label) { const l = labelOf(label); Object.assign(p, { label: l.name, sub: l.sub, focal: l.focal, optional: l.optional }); }
    if (actor) p.actor = true;
    return id;
  };
  for (const raw of lines) {
    const line = raw.trim();
    let m;
    if (!line || line.startsWith("%%")) continue;
    if (/^(autonumber|activate|deactivate|rect|box|links?|properties|create|destroy)\b/.test(line)) { if (out.unread) out.unread.push(line); continue; }
    if ((m = /^title\s+(.+)$/.exec(line))) { out.title = unesc(m[1]); continue; }
    if ((m = /^(participant|actor)\s+(.+?)(?:\s+as\s+(.+))?$/.exec(line))) {
      const mk = markOf(m[2]);
      part(mk.text, m[3] ? m[3] : mk.focal || mk.optional ? m[2] : null, m[1] === "actor");
      continue;
    }
    if ((m = /^(loop|alt|opt|par|critical|break)\b\s*(.*)$/.exec(line))) { steps.push({ kind: "open", op: m[1], guard: unesc(m[2]) }); continue; }
    if ((m = /^(else|and|option)\b\s*(.*)$/.exec(line))) { steps.push({ kind: "else", op: m[1], guard: unesc(m[2]) }); continue; }
    if (line === "end") { steps.push({ kind: "end" }); continue; }
    if ((m = /^note\s+(left of|right of|over)\s+([^:]+):\s*(.*)$/i.exec(line))) {
      const ids = m[2].split(",").map((x) => part(x)).filter(Boolean);
      if (ids.length) steps.push({ kind: "note", where: m[1].toLowerCase(), ids, text: unesc(m[3]) });
      continue;
    }
    if ((m = /^([^\s:>~-][^:>~]*?)\s*(-->>|->>|-->|->|--x|-x|--\)|-\)|~>)\s*([+-]?)([^:]+?)\s*:\s*(.*)$/.exec(line))) {
      const a = part(m[1]), b = part(m[4]);
      if (!a || !b || steps.length >= MAX_EDGES) continue;
      const op = m[2], t = markOf(unesc(m[5]));
      let arrow, dashed = op.startsWith("--");
      if (op.includes("x")) arrow = "cross";
      else if (op.includes(")") || op === "~>") arrow = "open";
      else if (op.includes(">>")) arrow = "arrow";
      else arrow = mermaid ? "none" : "arrow"; // 짧은 문법: -> 도 머리 있는 부름, --> 는 점선 돌려줌
      if (op === "~>") dashed = true;
      steps.push({ kind: "msg", from: a, to: b, dashed, arrow, text: t.text, focal: t.focal });
      continue;
    }
    skip(out, line);
  }
  return { type: "sequence", title: out.title || "", parts: [...parts.values()], steps, notes: out.notes };
}

// ---------- 원·막대 ----------
function parsePie(head, lines, out) {
  let title = "", showData = /showData/.test(head);
  const t0 = /title\s+(.+)$/.exec(head);
  if (t0) title = unesc(t0[1]);
  const slices = [];
  for (const raw of lines) {
    const line = raw.trim();
    let m;
    if (!line || line.startsWith("%%")) continue;
    if ((m = /^title\s+(.+)$/.exec(line))) { title = unesc(m[1]); continue; }
    if (line === "showData") { showData = true; continue; }
    // 지수 꼴(1e-7)도 읽는다: 쓰기(String(n))가 아주 작거나 큰 값을 그렇게 내놓는다
    if ((m = /^(?:"([^"\n]*)"|([^:"]+?))\s*(!)?\s*:\s*(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)\s*(!)?$/.exec(line))) {
      const v = Number(m[4]);
      const l = markOf((m[1] ?? m[2]) + (m[3] || m[5] ? " !" : ""));
      if (v > 0 && slices.length < 40) slices.push({ label: l.text, value: v, focal: l.focal });
      continue;
    }
    skip(out, line);
  }
  return { type: "pie", title, showData, slices, notes: out.notes };
}

const listOf = (s) => {
  const out = [];
  const re = /\s*(?:"([^"]*)"|([^,\]]+))\s*(?:,|$)/g;
  let m;
  const body = String(s).replace(/^\s*\[|\]\s*$/g, "");
  while ((m = re.exec(body)) && out.length < MAX_ITEMS) { if (m[0] === "") break; out.push((m[1] ?? m[2] ?? "").trim()); }
  return out;
};
function parseBar(lines, out) {
  let title = "", xs = null, ys = null, yLabel = "", unit = "";
  const bars = [];
  for (const raw of lines) {
    const line = raw.trim();
    let m;
    if (!line || line.startsWith("%%")) continue;
    if ((m = /^title\s+(.+)$/.exec(line))) { title = unesc(m[1]); continue; }
    if ((m = /^unit\s+(.+)$/.exec(line))) { unit = unesc(m[1]); continue; }
    if ((m = /^x-axis\s+(\[.*\])$/.exec(line))) { xs = listOf(m[1]); continue; }
    if ((m = /^y-axis\s+(?:"([^"]*)"|([^\d"][^\d]*?))?\s*(?:(-?\d+(?:\.\d+)?)\s*-->\s*(-?\d+(?:\.\d+)?))?$/.exec(line))) { yLabel = (m[1] ?? m[2] ?? "").trim(); continue; }
    if ((m = /^bar\s+(\[.*\])$/.exec(line))) { ys = listOf(m[1]).map(Number); continue; }
    if (/^(line|x-axis|y-axis)\b/.test(line)) { skip(out, line, ""); out.notes[out.notes.length - 1] = line.split(/\s/)[0] + " 은 막대에서 그리지 않아요"; continue; }
    if ((m = /^(?:"([^"\n]*)"|([^:"]+?))\s*:\s*(-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?)\s*(!)?$/.exec(line))) {
      const l = markOf((m[1] ?? m[2]) + (m[4] ? " !" : ""));
      if (bars.length < MAX_ITEMS) bars.push({ label: l.text, value: Number(m[3]), focal: l.focal });
      continue;
    }
    skip(out, line);
  }
  if (ys && !bars.length) ys.forEach((v, i) => { if (Number.isFinite(v) && bars.length < MAX_ITEMS) { const l = markOf(xs && xs[i] !== undefined ? xs[i] : String(i + 1)); bars.push({ label: l.text, value: v, focal: l.focal }); } });
  return { type: "bar", title, yLabel, unit, bars, notes: out.notes };
}

// ---------- 타임라인 ----------
function parseTimeline(lines, out) {
  const events = [];
  let title = "", section = "";
  for (const raw of lines) {
    const line = raw.trim();
    let m;
    if (!line || line.startsWith("%%")) continue;
    if ((m = /^title\s+(.+)$/.exec(line))) { title = unesc(m[1]); continue; }
    if ((m = /^section\s+(.+)$/.exec(line))) { section = unesc(m[1]); continue; }
    if ((m = /^:\s*(.+)$/.exec(line)) && events.length) { const p = events[events.length - 1]; p.more.push(unesc(m[1])); continue; }
    if ((m = /^([^:]+?)\s*:\s*(.+)$/.exec(line))) {
      const parts = m[2].split(/\s+:\s+/).map(unesc);
      const l = labelOf(parts[0]);
      if (events.length < MAX_ITEMS) events.push({ when: unesc(m[1]), name: l.name, sub: l.sub, focal: l.focal, more: parts.slice(1), section });
      continue;
    }
    skip(out, line);
  }
  for (const e of events) if (e.more.length && !e.sub) e.sub = e.more.join(" · ");
  return { type: "timeline", title, events, notes: out.notes };
}

// ---------- 트리·조직도·mindmap(들여쓰기) ----------
function parseTree(lines, out, variant) {
  const roots = [];
  const stack = [];
  let title = "", count = 0;
  for (const raw of lines) {
    if (!raw.trim() || raw.trim().startsWith("%%")) continue;
    const t = raw.replace(/\t/g, "    ");
    const line = t.trim();
    let m;
    if (!stack.length && (m = /^title\s+(.+)$/.exec(line))) { title = unesc(m[1]); continue; }
    if (/^::/.test(line)) continue; // mindmap 아이콘·클래스
    if (count >= MAX_NODES) break;
    const indent = t.length - t.trimStart().length;
    let text = line.replace(/^[-*+]\s+/, "");
    // mindmap 모양 벗기기: id((글)) id[글] (글) …
    const sh = /^[\p{L}\p{N}_-]*\s*(?:\(\(|\)\)|\{\{|\(|\[|\))(.*?)(?:\)\)|\(\(|\}\}|\)|\]|\()\s*([!?]?)$/u.exec(text);
    if (sh && variant === "mindmap") text = sh[1] + (sh[2] ? " " + sh[2] : "");
    const l = labelOf(text);
    const node = { name: l.name, sub: l.sub, focal: l.focal, optional: l.optional, children: [], depth: 0 };
    count++;
    while (stack.length && stack[stack.length - 1].indent >= indent) stack.pop();
    if (stack.length) { const p = stack[stack.length - 1].node; node.depth = p.depth + 1; p.children.push(node); }
    else roots.push(node);
    stack.push({ indent, node });
  }
  return { type: "tree", variant, title, roots, notes: out.notes };
}

// ---------- 레이어 스택 ----------
function parseLayers(lines, out) {
  const layers = [];
  let title = "", up = "", down = "";
  for (const raw of lines) {
    const line = raw.trim();
    let m;
    if (!line || line.startsWith("%%")) continue;
    if ((m = /^title\s+(.+)$/.exec(line))) { title = unesc(m[1]); continue; }
    if ((m = /^(up|위)\s+(.+)$/.exec(line))) { up = unesc(m[2]); continue; }
    if ((m = /^(down|아래)\s+(.+)$/.exec(line))) { down = unesc(m[2]); continue; }
    const mk = markOf(unesc(line.replace(/^[-*+]\s+/, "")));
    const f = mk.text.replace(/\s+\|$/, " | ").split(/\s+\|\s+/).map((x) => { const p = markOf(x); if (p.focal) mk.focal = true; return p.text; });
    if (layers.length >= 12) { out.notes.push("레이어는 12개까지 그려요"); break; }
    if (f.length >= 3) layers.push({ tag: f[0], name: f[1], note: f.slice(2).join(" | "), focal: mk.focal });
    else layers.push({ tag: "", name: f[0], note: f[1] || "", focal: mk.focal });
  }
  const n = layers.length;
  layers.forEach((l, i) => { if (!l.tag) l.tag = "L" + (n - i); });
  return { type: "layers", title, up, down, layers, notes: out.notes };
}

// ---------- 사분면 ----------
function parseQuadrant(lines, out) {
  const q = { type: "quadrant", title: "", x: ["", ""], y: ["", ""], names: ["", "", "", ""], points: [], notes: out.notes };
  for (const raw of lines) {
    const line = raw.trim();
    let m;
    if (!line || line.startsWith("%%") || /^(classDef|style)\b/.test(line)) continue;
    if ((m = /^title\s+(.+)$/.exec(line))) { q.title = unesc(m[1]); continue; }
    if ((m = /^([xy])-axis\s+(.+?)(?:\s+-->\s+(.+))?$/.exec(line))) { q[m[1]] = m[3] !== undefined ? [unesc(m[2]), unesc(m[3])] : ["", unesc(m[2])]; continue; }
    if ((m = /^quadrant-([1-4])\s+(.+)$/.exec(line))) { q.names[Number(m[1]) - 1] = unesc(m[2]); continue; }
    if ((m = /^(.+?)(?::::[\w-]+)?\s*:\s*\[\s*(-?\d*\.?\d+(?:[eE][+-]?\d+)?)\s*,\s*(-?\d*\.?\d+(?:[eE][+-]?\d+)?)\s*\](.*)$/.exec(line))) {
      const l = markOf(unesc(m[1]) + (/!/.test(m[4]) ? " !" : ""));
      const x = Math.min(1, Math.max(0, Number(m[2]))), y = Math.min(1, Math.max(0, Number(m[3])));
      if (x === 0.5 || y === 0.5) out.notes.push(`'${l.text}' 이(가) 축 위에 있어 어느 칸인지 흐려요`);
      if (q.points.length < 40) q.points.push({ name: l.text, x, y, focal: l.focal });
      continue;
    }
    skip(out, line);
  }
  return q;
}

// ---------- 스윔레인 ----------
function parseSwimlane(lines, out) {
  const lanes = [];
  const steps = new Map();
  const edges = [];
  let title = "";
  const step = (raw, lane) => {
    const l = labelOf(raw);
    if (!l.name) return null;
    if (!steps.has(l.name)) {
      if (steps.size >= MAX_NODES) return null;
      if (lane === undefined) { out.notes.push(`'${l.name}' 은 어느 줄(lane)에도 없어요`); return null; }
      steps.set(l.name, { id: l.name, name: l.name, sub: l.sub, focal: l.focal, optional: l.optional, lane, order: steps.size });
    } else if (l.focal) steps.get(l.name).focal = true;
    return steps.get(l.name);
  };
  for (const raw of lines) {
    const line = raw.trim();
    let m;
    if (!line || line.startsWith("%%")) continue;
    if ((m = /^title\s+(.+)$/.exec(line))) { title = unesc(m[1]); continue; }
    if ((m = /^(.+?)\s+(->|-->|=>|~>)\s+(.+?)(?:\s*:\s*(.*))?$/.exec(line)) && !/^lane\s/.test(line)) {
      const a = step(m[1]), b = step(m[3]);
      if (a && b && edges.length < MAX_EDGES) edges.push({ from: a.id, to: b.id, label: unesc(m[4] || ""), kind: m[2] === "=>" ? "thick" : m[2] === "-->" || m[2] === "~>" ? "dotted" : "solid", arrow: "arrow" });
      continue;
    }
    if ((m = /^(?:lane\s+)?([^:]+?)\s*:\s*(.*)$/.exec(line))) {
      if (lanes.length >= 12) { out.notes.push("줄(lane)은 12개까지 그려요"); continue; }
      const li = lanes.length;
      lanes.push({ name: unesc(m[1]) });
      const chain = m[2].includes(" > ");
      const names = m[2].split(chain ? /\s+>\s+/ : /\s*,\s*/).filter((x) => x.trim());
      let prev = null;
      for (const n of names) {
        const s = step(n, li);
        if (s && prev && chain) edges.push({ from: prev.id, to: s.id, label: "", kind: "solid", arrow: "arrow" });
        if (s) prev = s;
      }
      continue;
    }
    skip(out, line);
  }
  return { type: "swimlane", title, lanes, steps: [...steps.values()], edges, notes: out.notes };
}

// ---------- ER(데이터 모델) ----------
const CARD = (s) => {
  const many = /[{}]/.test(s), zero = /o/.test(s);
  return many ? (zero ? "0..N" : "N") : zero ? "0..1" : "1";
};
function parseEr(lines, out) {
  const ents = new Map();
  const rels = [];
  let title = "", cur = null;
  const ent = (raw) => {
    const mm = /^([\p{L}\p{N}_-]+)(?:\["([^"]*)"\])?\s*(!)?$/u.exec(raw.trim());
    if (!mm) return null;
    if (!ents.has(mm[1])) { if (ents.size >= 40) return null; ents.set(mm[1], { id: mm[1], name: mm[2] || mm[1], fields: [], focal: false, order: ents.size }); }
    const e = ents.get(mm[1]);
    if (mm[2]) e.name = mm[2];
    if (mm[3]) e.focal = true;
    return e;
  };
  for (const raw of lines) {
    const line = raw.trim();
    let m;
    if (!line || line.startsWith("%%")) continue;
    if (cur) {
      if (line === "}") { cur = null; continue; }
      if ((m = /^([\w\p{L}()[\],.-]+)\s+([\p{L}\p{N}_*-]+)\s*((?:PK|FK|UK)(?:\s*,\s*(?:PK|FK|UK))*)?\s*(?:"([^"]*)")?$/u.exec(line))) {
        if (cur.fields.length < 24) cur.fields.push({ type: m[1], name: m[2], keys: (m[3] || "").replace(/\s/g, "").split(",").filter(Boolean), note: m[4] || "" });
        continue;
      }
      skip(out, line, "읽지 못한 칸: ");
      continue;
    }
    if ((m = /^title\s+(.+)$/.exec(line))) { title = unesc(m[1]); continue; }
    if ((m = /^(.+?)\s*\{\s*$/.exec(line))) { cur = ent(m[1]); if (!cur) skip(out, line); continue; }
    if ((m = /^([\p{L}\p{N}_-]+)\s+([|}{o]{2})(--|\.\.)([|}{o]{2})\s+([\p{L}\p{N}_-]+)\s*(?::\s*(.*))?$/u.exec(line))) {
      const a = ent(m[1]), b = ent(m[5]);
      if (a && b && rels.length < MAX_EDGES) { const l = markOf(unesc(m[6] || "")); rels.push({ from: a.id, to: b.id, ca: CARD(m[2]), cb: CARD(m[4]), label: l.text, dashed: m[3] === "..", focal: l.focal }); }
      continue;
    }
    if (ent(line)) continue;
    skip(out, line);
  }
  return { type: "er", title, entities: [...ents.values()], rels, notes: out.notes };
}

// ---------- 머리 ----------
const KW = (words) => new RegExp("^(?:" + words + ")(?![\\p{L}\\p{N}_-])\\s*(.*)$", "u");
const HEADS = [
  [KW("graph|flowchart|flow|흐름도"), "flow"],
  [KW("sequenceDiagram"), "sequence-m"],
  [KW("sequence|순서도|시퀀스"), "sequence"],
  [KW("stateDiagram-v2|stateDiagram|state|상태도"), "state"],
  [KW("timeline|타임라인"), "timeline"],
  [KW("mindmap"), "mindmap"],
  [KW("org|조직도"), "org"],
  [KW("tree|트리"), "tree"],
  [KW("layers|stack|레이어"), "layers"],
  [KW("quadrantChart|quadrant|사분면"), "quadrant"],
  [KW("swimlane|lanes|스윔레인"), "swimlane"],
  [KW("erDiagram|er|데이터 ?모델"), "er"],
  [KW("pie|원"), "pie"],
  [KW("xychart-beta|xychart|bar|막대"), "bar"],
];
const DIR_RE = /^(TD|TB|BT|LR|RL)(?![\w])\s*(.*)$/i;

/** 도식 글 → 모형. 모르는 종류면 {type:'unknown'} */
export function parseDiagram(src) {
  let all = String(src || "").slice(0, MAX_SRC).replace(/\r/g, "").replace(/%%\{[\s\S]*?\}%%/g, "");
  let fmTitle = "";
  const fm = /^\s*---\n([\s\S]*?)\n---\n/.exec(all);
  if (fm) { const t = /^title:\s*(.+)$/m.exec(fm[1]); if (t) fmTitle = unesc(t[1]); all = all.slice(fm[0].length); }
  // ; 은 줄 나눔(Mermaid) — 글 안 '#59;' 같은 글자 표시는 나누지 않는다(도식 고치기 창이 쓰는 꼴)
  const raw = all.split(/\n|(?<!#(?:\d+|quot));(?=\s*(?:$|[\p{L}\p{N}_]))/u);
  const lines = raw.map((l) => l.replace(/%%.*$/, ""));
  const k = lines.findIndex((l) => l.trim());
  const out = { notes: [], title: fmTitle, unread: [] };
  if (k < 0) return { type: "empty", notes: [] };
  const head = lines[k].trim();
  // 줄 전체 %% 메모도 원문으로 남긴다(읽지 못한 줄과 같이 끝에 다시 쓴다)
  raw.forEach((l, i) => { if (i > k && /^\s*%%(?!\{)/.test(l)) out.unread.push(l.trim()); });
  const rest = lines.slice(k + 1);
  const withTitle = (d) => { if (!d.title && out.title) d.title = out.title; d.unread = out.unread; return d; };
  for (const [re, kind] of HEADS) {
    const m = re.exec(head);
    if (!m) continue;
    let extra = m[1].trim(), dir = "";
    const dm = DIR_RE.exec(extra);
    if (dm && (kind === "flow" || kind === "state")) { dir = dm[1].toUpperCase(); extra = dm[2].trim(); if (dir === "TD") dir = "TB"; }
    if (kind !== "pie" && kind !== "flow" && extra) { const t = /^(?:title\s+)?(.+)$/.exec(extra); if (t) out.title = unesc(t[1]); }
    if (kind === "flow") return withTitle(parseFlow(extra ? [extra, ...rest] : rest, dir || "TB", out));
    if (kind === "sequence-m") return withTitle(parseSequence(rest, out, true));
    if (kind === "sequence") return withTitle(parseSequence(rest, out, false));
    if (kind === "state") return withTitle(parseState(rest, dir || (/^(state|상태도)/.test(head) ? "LR" : "TB"), out));
    if (kind === "timeline") return withTitle(parseTimeline(rest, out));
    if (kind === "mindmap" || kind === "org" || kind === "tree") return withTitle(parseTree(rest, out, kind));
    if (kind === "layers") return withTitle(parseLayers(rest, out));
    if (kind === "quadrant") return withTitle(parseQuadrant(rest, out));
    if (kind === "swimlane") return withTitle(parseSwimlane(rest, out));
    if (kind === "er") return withTitle(parseEr(rest, out));
    if (kind === "pie") return withTitle(parsePie(head, rest, out));
    if (kind === "bar") { if (/horizontal/.test(extra)) out.notes.push("가로 막대는 세로로 그려요"); return withTitle(parseBar(rest, out)); }
  }
  // 머리 없이 화살표부터 쓰면 흐름도
  if (EDGE_RE.test((readNode(head) || { rest: "" }).rest.trimStart()) && readNode(head)) return withTitle(parseFlow(lines.slice(k), "TB", out));
  return { type: "unknown", head: head.split(/\s/)[0].slice(0, 40), notes: [] };
}
