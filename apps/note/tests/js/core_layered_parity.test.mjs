// Rust 핵심(core/src/layered.rs, WASM) ↔ 옛 JS 구현(tests/js/legacy/diagram-layout.js) 차이 시험 — R0625 3단계 넷째 묶음(도식 층 배치 엔진 layered).
// 실수까지 비트가 같아야 한다(-0 과 +0·NaN 도 구분). 위치 Map 은 넣은 순서까지, 길 배열·되돌린 변 번호·W·H 를 견준다.
// 입력은 고정 씨앗 난수: 층 배치 직접 호출(노드 0~60개·되돌이·자기 고리·겹변·없는 노드·같은 이름·분수·0·음수 크기·모든 모양·네 방향·이름표 채널 값) +
// 흐름도·상태도·ER 글 → 전체 배치(layoutDiagram) 결과 전부 + 손으로 고른 경계(빈·한 노드·순환·긴 사슬·수백 노드·긴 이름·한글·이모지·짝 없는 서로게이트).
// PARITY_X=12 처럼 곱수를 주면 난수 사례를 늘린다(씨앗도 바뀐다).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

const X = Math.max(1, Number(process.env.PARITY_X) || 1);
const NEW = await import(web("blocks/diagram-layout.js"));
const D = await import(web("blocks/diagram.js"));
const SER = await import(web("blocks/diagram-serial.js"));
const OLD = await import(new URL("./legacy/diagram-layout.js", import.meta.url).href);
const GEOM = await import(web("blocks/diagram-geom.js"));

function rng(seed) {
  let a = (seed + (X - 1) * 7919) >>> 0;
  const next = () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const int = (n) => Math.floor(next() * n);
  return { next, int, pick: (xs) => xs[int(xs.length)], chance: (p) => next() < p };
}

function canon(v) {
  switch (typeof v) {
    case "string": return "s" + JSON.stringify(v);
    case "number": return Object.is(v, -0) ? "n-0" : "n" + String(v);
    case "boolean": return "b" + v;
    case "undefined": return "u";
    case "object": {
      if (v === null) return "null";
      if (v instanceof Map) return "M[" + [...v].map(([k, x]) => canon(k) + "=>" + canon(x)).join(",") + "]";
      if (Array.isArray(v)) return "[" + Array.from(v, canon).join(",") + "]";
      return "{" + Object.keys(v).map((k) => JSON.stringify(k) + ":" + canon(v[k])).join(",") + "}";
    }
    default: return typeof v;
  }
}
const outcome = (fn) => { try { return "ok:" + canon(fn()); } catch (e) { return "err:" + (e instanceof Error ? e.constructor.name : "?"); } };

const stats = new Map();
const okStats = new Map();
const mismatches = [];
let reported = 0;
function compare(cat, input, oldFn, newFn) {
  stats.set(cat, (stats.get(cat) ?? 0) + 1);
  const a = outcome(oldFn), b = outcome(newFn);
  if (a.startsWith("ok:")) okStats.set(cat, (okStats.get(cat) ?? 0) + 1);
  if (a !== b) mismatches.push({ cat, input: typeof input === "string" ? input : JSON.stringify(input), old: a.slice(0, 600), neu: b.slice(0, 600) });
}
function finish() {
  const fresh = mismatches.slice(reported);
  reported = mismatches.length;
  if (!fresh.length) return;
  const show = fresh.slice(0, 6).map((m) => `[${m.cat}] 입력 ${m.input.slice(0, 600)}\n  옛 ${m.old}\n  새 ${m.neu}`).join("\n");
  assert.fail(`옛 판과 다른 결과 ${fresh.length}건:\n${show}`);
}

// ---------- 층 배치 직접 호출 ----------
const SHAPES = ["rect", "rect", "rect", "diamond", "round", "stadium", "circle", "choice", "start", "end", undefined, "zzz"];
const SIZES = [12, 16, 56, 80, 120, 160, 200, 280, 33.3, 47.5, 0, 1e-7, 1e5];
const DIRS = ["TB", "BT", "LR", "RL", undefined, "td", "tb"];
function randomGraph(r, maxN) {
  const n = r.int(maxN + 1);
  const dupId = r.chance(0.04);
  const nodes = Array.from({ length: n }, (_, i) => ({ id: dupId && i > 1 && r.chance(0.3) ? "n" + r.int(i) : "n" + i, w: r.chance(0.85) ? r.pick(SIZES.slice(0, 9)) : r.pick(SIZES), h: r.chance(0.85) ? r.pick([12, 16, 40, 48, 56, 80, 33.3]) : r.pick(SIZES), shape: r.pick(SHAPES) }));
  const m = n ? r.int(Math.min(120, n * 3 + 3)) : r.int(3);
  const mode = r.int(5);
  const edges = Array.from({ length: m }, (_, i) => {
    let a, b;
    if (mode === 0) { a = r.int(n || 1); b = r.int(n || 1); }
    else if (mode === 1) { b = 1 + r.int(Math.max(1, n - 1)); a = r.int(b); }                 // 앞으로만(비순환)
    else if (mode === 2) { a = r.int(Math.min(n, 4) || 1); b = r.int(n || 1); }               // 몇 곳에서 퍼짐
    else if (mode === 3) { b = r.int(Math.min(n, 3) || 1); a = r.int(n || 1); }               // 몇 곳으로 모임
    else { a = i % (n || 1); b = (i * 7 + 3) % (n || 1); }
    const e = { from: r.chance(0.02) ? "없는" : "n" + a, to: r.chance(0.02) ? "없는2" : "n" + b };
    if (r.chance(0.4)) e.label = r.pick(["예", "아니오", "x", "라벨 긴 글자"]);
    return e;
  });
  const opt = r.pick([{}, { labelW: 0, labelH: 12 }, { labelW: 80, labelH: 14 }, { labelW: 33.3, labelH: 22 }, { labelH: 0 }, { labelW: NaN, labelH: NaN }, { labelW: 1e3, labelH: 1e3 }]);
  return [nodes, edges, r.pick(DIRS), opt];
}
const both = (cat, args) => compare(cat, args, () => OLD.layered(...structuredClone(args)), () => NEW.layered(...structuredClone(args)));

test("층 배치 직접 호출: 무작위 그래프(0~14·15~60 노드)", () => {
  const r = rng(2026112201);
  for (let i = 0; i < 12000 * X; i++) both("layered 작은 그래프", randomGraph(r, 14));
  for (let i = 0; i < 2500 * X; i++) both("layered 중간 그래프", randomGraph(r, 60));
  finish();
});

test("층 배치 직접 호출: 손으로 고른 경계(빈·한 노드·자기 고리·순환·사슬·별·완전 그래프·같은 이름)", () => {
  const mk = (n, f = {}) => Array.from({ length: n }, (_, i) => ({ id: "n" + i, w: 120, h: 48, shape: f.shape || "rect", ...f.over }));
  const E = (pairs) => pairs.map(([a, b, l]) => ({ from: "n" + a, to: "n" + b, ...(l ? { label: l } : {}) }));
  const cases = [
    [[], [], "TB", {}], [mk(1), [], "TB", {}], [mk(1), E([[0, 0]]), "TB", {}], [mk(1), E([[0, 0, "고리"]]), "LR", { labelW: 40, labelH: 12 }],
    [mk(2), E([[0, 1], [1, 0]]), "TB", {}], [mk(3), E([[0, 1], [1, 2], [2, 0]]), "LR", {}], [mk(3), E([[0, 1], [0, 1], [0, 1, "x"], [1, 0]]), "BT", {}],
    [mk(5), E([[0, 1], [0, 2], [0, 3], [0, 4], [1, 4], [2, 4], [3, 4]]), "TB", {}], [mk(5, { shape: "diamond" }), E([[0, 1], [0, 2], [0, 3], [0, 4]]), "TB", {}],
    [mk(5, { shape: "round" }), E([[0, 1], [0, 2], [0, 3], [0, 4], [1, 4], [2, 4]]), "RL", {}], [mk(5, { shape: "circle" }), E([[0, 1], [1, 2], [2, 3], [3, 4], [0, 4]]), "TB", {}],
    [mk(6), E([[0, 5], [0, 4], [0, 3], [1, 5], [2, 5]]), "TB", { labelH: 20 }], [mk(4), E([[0, 1, "a"], [0, 2, "b"], [0, 3, "c"], [1, 3], [2, 3]]), "LR", { labelW: 60 }],
    [[...mk(2), { id: "n0", w: 50, h: 50, shape: "rect" }], E([[0, 1], [1, 0]]), "TB", {}], [mk(3), [{ from: "n0", to: "없음" }, { from: "없음", to: "n1" }, { from: "n1", to: "n2" }], "TB", {}],
    [Array.from({ length: 12 }, (_, i) => ({ id: "n" + i, w: 80 + i * 7, h: 40, shape: "rect" })), E(Array.from({ length: 11 }, (_, i) => [i, i + 1]).concat([[0, 11], [0, 6, "긴 화살표"]])), "TB", { labelH: 14 }],
    [mk(40), E(Array.from({ length: 39 }, (_, i) => [i, i + 1])), "TB", {}],                                                  // 사슬
    [mk(40), E(Array.from({ length: 39 }, (_, i) => [0, i + 1])), "LR", {}],                                                 // 별
    [mk(12), E(Array.from({ length: 12 }, (_, a) => Array.from({ length: 12 }, (_, b) => [a, b])).flat()), "TB", {}],          // 완전 그래프
    [mk(2000), E(Array.from({ length: 1999 }, (_, i) => [i, i + 1])), "TB", {}],                                              // 아주 긴 사슬(JS 재귀가 견디는 깊이)
    [mk(300), E(Array.from({ length: 300 }, (_, i) => [(i * 7) % 300, (i * 13 + 5) % 300, i % 5 ? "" : "x"])), "TB", { labelW: 30, labelH: 12 }],
    [mk(300), E(Array.from({ length: 600 }, (_, i) => [i % 300, (i * 31 + 7) % 300])), "LR", {}],
    [mk(3, { over: { w: NaN } }), E([[0, 1], [1, 2]]), "TB", {}], [mk(3, { over: { w: Infinity } }), E([[0, 1], [1, 2]]), "TB", {}],
    [mk(3, { over: { w: -50 } }), E([[0, 1], [1, 2]]), "TB", {}],
  ];
  for (const c of cases) both("layered 경계", c);
  finish();
});

// ---------- 글 → 전체 배치 ----------
const NAMES = ["a", "b", "시작", "끝", "노드", "긴이름".repeat(8), "😀", "한글 이름", "x y", "\ud83d", "A_1", "ñ", "日本語"];
const SH = [["[", "]"], ["(", ")"], ["{", "}"], ["((", "))"], ["([", "])"], ["[[", "]]"], ["{{", "}}"], [">", "]"]];
function flowSrc(r) {
  const n = 1 + r.int(r.chance(0.1) ? 40 : 10);
  const head = r.pick(["흐름도", "flowchart TD", "graph LR", "graph TB", "flowchart BT", "flowchart RL", "흐름도 LR"]);
  let s = head + "\n";
  if (r.chance(0.2)) s += "title " + r.pick(NAMES) + "\n";
  for (let i = 0; i < n; i++) { const [o, c] = r.pick(SH); s += `n${i}${o}${r.pick(NAMES)}${r.chance(0.3) ? " | " + r.pick(NAMES) : ""}${c}${r.chance(0.1) ? " !" : ""}\n`; }
  const m = r.int(n * 2 + 2);
  for (let i = 0; i < m; i++) s += `n${r.int(n)} ${r.pick(["-->", "---", "-.->", "==>", "--o", "--x", "<-->"])}${r.chance(0.4) ? "|" + r.pick(NAMES) + "|" : ""} n${r.int(n)}\n`;
  return s;
}
function stateSrc(r) {
  const n = 1 + r.int(8);
  let s = r.pick(["상태도", "stateDiagram-v2", "stateDiagram", "stateDiagram-v2\ndirection LR"]) + "\n";
  const ids = Array.from({ length: n }, (_, i) => "s" + i);
  if (r.chance(0.3)) s += `state c${r.int(2)} <<choice>>\n`;
  if (r.chance(0.2)) s += `state f <<fork>>\nf --> ${r.pick(ids)}\n`;
  for (const id of ids) if (r.chance(0.5)) s += `${id} : ${r.pick(NAMES)}\n`;
  s += `[*] --> ${r.pick(ids)}\n`;
  const m = r.int(n * 2 + 2);
  for (let i = 0; i < m; i++) s += `${r.pick(ids)} --> ${r.chance(0.1) ? "[*]" : r.pick(ids)}${r.chance(0.5) ? " : " + r.pick(NAMES) : ""}\n`;
  return s;
}
function erSrc(r) {
  const n = 1 + r.int(6);
  let s = r.pick(["데이터 모델", "erDiagram"]) + "\n";
  const ents = Array.from({ length: n }, (_, i) => "E" + i);
  for (const e of ents) {
    s += `${e} {\n`;
    for (let k = 0, f = r.int(5); k < f; k++) s += `  ${r.pick(["int", "string", "text"])} ${r.pick(["id", "name", "한글", "x_y"])}${k} ${r.pick(["", "PK", "FK", "UK"])}\n`;
    s += "}\n";
  }
  for (let i = 0, m = r.int(n * 2 + 1); i < m; i++) s += `${r.pick(ents)} ${r.pick(["||--o{", "|o--||", "}o--o{", "||--||"])} ${r.pick(ents)} : ${r.pick(NAMES)}\n`;
  return s;
}
const LEG = { flow: OLD.layoutFlow, state: OLD.layoutState, er: OLD.layoutEr };
function pipeline(cat, src) {
  const t = D.parseDiagram(src).type;
  const f = LEG[t];
  if (!f || !D.layoutDiagram(D.parseDiagram(src))) { stats.set(cat + "(종류 밖)", (stats.get(cat + "(종류 밖)") ?? 0) + 1); return; }
  compare(cat, src, () => { const d = D.parseDiagram(src); return [f(d), d.notes, d.nodes]; }, () => { const d = D.parseDiagram(src); return [D.layoutDiagram(d), d.notes, d.nodes]; });
}

test("글 → 전체 배치: 무작위 흐름도·상태도·ER 가 옛 판과 같다", () => {
  const r = rng(2026112202);
  for (let i = 0; i < 2500 * X; i++) pipeline("흐름도", flowSrc(r));
  for (let i = 0; i < 1500 * X; i++) pipeline("상태도", stateSrc(r));
  for (let i = 0; i < 1500 * X; i++) pipeline("ER", erSrc(r));
  finish();
});

test("글 → 전체 배치: 예제·손으로 고른 글(빈·한 노드·순환·자기 고리·긴 이름·큰 도식)", () => {
  const big = (n) => { let s = "흐름도\n"; for (let i = 0; i < n; i++) s += `n${i}[노드 ${i} 이름]\n`; for (let i = 1; i < n; i++) s += `n${(i * 7) % i} --> n${i}\n`; for (let i = 0; i < n / 2; i++) s += `n${i} -->|라벨 ${i}| n${(i * 13 + 5) % n}\n`; return s; };
  const cases = [...Object.values(SER.SAMPLES), "흐름도", "흐름도\na", "흐름도\na --> a", "흐름도\na --> b\nb --> a", "흐름도\na[" + "가".repeat(200) + "] --> b", "상태도\n[*] --> [*]", "상태도", "데이터 모델", "흐름도\na[\ud83d] --> b[😀]\nb -->|\ude00| a",
    "graph LR\nA{결정} -->|예| B\nA -->|아니오| C\nA --> D\nA --> E\nB --> F\nC --> F\nD --> F\nE --> F", big(20), big(100), big(300)];
  for (const s of cases) pipeline("손 고른 글", s);
  finish();
});

test("노드가 수백 개여도 같고 JS 재귀 깊이에 안 걸린다(Rust 는 재귀 없음)", () => {
  const n = 9000;
  const nodes = Array.from({ length: n }, (_, i) => ({ id: i, w: 40, h: 20, shape: "rect" }));
  const edges = Array.from({ length: n - 1 }, (_, i) => ({ from: i, to: i + 1 }));
  const r = NEW.layered(nodes, edges, "TB", {});
  assert.equal(r.pos.size, n);
  assert.equal(r.rev.length, 0);
});

test("내보낸 core.diagram_layered 는 잘못된 입력을 한국어 오류로 돌려주고 trap 을 내지 않는다(결함 찾기 1회차 낮음 1)", async () => {
  const { core } = await import(web("core.js"));
  const F = (a) => new Float64Array(a), I = (a) => new Int32Array(a), U = (a) => new Uint8Array(a);
  const call = (w, h, sh, a, b, l) => core.diagram_layered(F(w), F(h), U(sh), I(a), I(b), U(l), 0, 0, 12);
  const bad = [
    [[100, 100], [40], [0, 0], [0], [1], [0]], // 높이가 짧음
    [[100, 100], [40, 40], [0], [0], [1], [0]], // 모양이 짧음
    [[100, 100], [40, 40], [0, 0], [0], [], [0]], // 변 끝이 짧음
    [[100, 100], [40, 40], [0, 0], [0], [1], []], // 이름표가 짧음
    [[100, 100], [40, 40], [0, 0], [5], [0], [0]], // 시작 번호가 노드 수 이상
    [[100, 100], [40, 40], [0, 0], [0], [2], [0]], // 끝 번호가 노드 수 이상
    [[100, 100], [40, 40], [0, 0], [2], [-1], [0]], // 반대쪽이 -1 이어도 번호가 넘침
  ];
  // 되풀이: 옛 판은 trap 마다 그림자 스택이 새서 약 2,000 번째에 인스턴스가 망가졌다(실측)
  for (let k = 0; k < 5000; k++) {
    for (const args of bad) {
      assert.throws(() => call(...args), (e) => e instanceof Error && e.constructor.name !== "RuntimeError" && /도식 배치 입력/.test(e.message));
    }
  }
  assert.equal(call([100, 100], [40, 40], [0, 0], [0], [1], [0]).length, 14); // 정상 입력은 그대로
  assert.equal(call([100, 100], [40, 40], [0, 0], [-1, -7], [1, 0], [0, 0]).length > 5, true); // 음수는 없는 노드(건너뜀)
  assert.deepEqual([...core.note_word_count(new Uint16Array([97, 32, 98]), 0)], [2, 3]); // 같은 인스턴스의 다른 호출도 멀쩡
});

test("시험이 센 사례 수를 보고한다", () => {
  let total = 0;
  for (const [c, n] of stats) if (!c.includes("(종류 밖)")) total += n;
  const rows = [...stats].map(([c, n]) => `${c} ${n}(값 ${okStats.get(c) ?? 0})`).join(" · ");
  console.log(`비교 ${total}건, 어긋남 ${mismatches.length}건 — ${rows}`);
  assert.equal(mismatches.length, 0);
  assert.ok(total >= 19000 * X, `비교 건수 ${total}`);
});

void GEOM;
await run();
