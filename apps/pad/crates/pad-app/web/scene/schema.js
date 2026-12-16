// 원본: OdysseySelector 2973f202 webapp/scene/schema.js — 내용 그대로
// 장면 자료 형식 검사기(mdscene/1). 브라우저·node 어디서나 돈다. 쓰는 법: validateScene(scene, { colorNames }) → 오류 문장 배열(비면 통과).
// 형식 설명은 scene.md. 색은 tokens.json 의 color 이름(hex 금지)이다.
import { bodyAxes, MAX_DECIMALS, MIN_STEP, PLANE_MIN_SIN, planeSin } from "./core.js";

export const FORMAT = "mdscene/1";
const HEX = /^#|^rgb|^hsl/i;
const TOKEN = /^[a-z][a-z0-9-]*$/;

const isNum = (x) => typeof x === "number" && Number.isFinite(x);
const isVec = (v) => Array.isArray(v) && v.length === 3 && v.every(isNum);
const isPos = (x) => isNum(x) && x > 0;
const isObj = (x) => x !== null && typeof x === "object" && !Array.isArray(x);

export function validateScene(s, opts = {}) {
  const errs = [];
  const err = (m) => errs.push(m);
  if (!s || typeof s !== "object") { return ["장면이 객체가 아니다"]; }
  if (s.format !== FORMAT) { err(`format 은 "${FORMAT}" 이어야 한다`); }
  if (s.up !== "z") { err('up 은 "z" 만 지원한다'); }

  // 배열 칸: 필수는 없으면 오류, 선택은 없으면 빈 배열(엔진 _applyScene 이 같은 규칙으로 채운다). 객체 아닌 원소는 오류로 알리고 뺀다.
  const list = (name, required) => {
    const v = s[name];
    if (v === undefined && !required) { return []; }
    if (!Array.isArray(v)) { err(`${name} 가 배열이 아니다`); return []; }
    if (!v.every(isObj)) { err(`${name}: 원소는 객체여야 한다`); }
    return v.filter(isObj);
  };

  const colorOk = (c, where) => {
    if (typeof c !== "string" || !TOKEN.test(c) || HEX.test(c)) { err(`${where}: 색은 토큰 이름이어야 한다(받은 값 ${JSON.stringify(c)})`); return; }
    if (opts.colorNames && !opts.colorNames.includes(c)) { err(`${where}: 없는 색 토큰 ${c}`); }
  };

  // ---- 키
  const decimalsOk = (o, where) => {
    if (o.decimals !== undefined && !(Number.isInteger(o.decimals) && o.decimals >= 0 && o.decimals <= MAX_DECIMALS)) {
      err(`${where}: decimals 는 0~${MAX_DECIMALS} 정수여야 한다(받은 값 ${JSON.stringify(o.decimals)})`);
    }
  };
  const keys = s.keys && typeof s.keys === "object" ? s.keys : {};
  if (!s.keys || typeof s.keys !== "object") { err("keys 가 없다"); }
  for (const [k, sp] of Object.entries(keys)) {
    if (!sp || !isNum(sp.value)) { err(`키 ${k}: value 가 숫자가 아니다`); continue; }
    if (typeof sp.unit !== "string") { err(`키 ${k}: unit 이 글자가 아니다`); }
    if (!isNum(sp.step) || sp.step <= 0) { err(`키 ${k}: step 은 0 보다 큰 숫자`); }
    else if (sp.step < MIN_STEP) { err(`키 ${k}: step 은 ${MIN_STEP} 이상이어야 한다(표시·단계 맞춤이 소수 ${MAX_DECIMALS} 자리까지라 더 작으면 0 이 된다)`); }
    // null은 숫자 편집 무상한. 손잡이는 유한 rail_min/rail_max를 별도로 쓴다.
    const lo = sp.min === null ? -Infinity : sp.min, hi = sp.max === null ? Infinity : sp.max;
    if (!(sp.min === null || isNum(sp.min)) || !(sp.max === null || isNum(sp.max)) || lo > hi) { err(`키 ${k}: min ≤ max 숫자 또는 null이어야 한다`); }
    else if (sp.value < lo || sp.value > hi) { err(`키 ${k}: value 가 범위 밖`); }
    const railMin = sp.rail_min ?? sp.min, railMax = sp.rail_max ?? sp.max;
    if (!isNum(railMin) || !isNum(railMax) || railMin > railMax) { err(`키 ${k}: rail_min ≤ rail_max 유한 숫자여야 한다`); }
    decimalsOk(sp, `키 ${k}`);
  }

  // ---- 파생 값(장면 키 → 기호 값, core.js deriveOne)
  const derivedIds = new Set();
  const derived = Array.isArray(s.derived) ? s.derived : [];
  if (s.derived !== undefined && !Array.isArray(s.derived)) { err("derived 가 배열이 아니다"); }
  for (const d of derived) {
    const w = `파생 값 ${d && d.id}`;
    if (!d || typeof d.id !== "string" || !d.id) { err("파생 값: id 가 없다"); continue; }
    if (derivedIds.has(d.id)) { err(`파생 값 id 겹침: ${d.id}`); }
    derivedIds.add(d.id);
    if (!keys[d.of]) { err(`${w}: 없는 키 ${d.of}`); }
    if (typeof d.unit !== "string") { err(`${w}: unit 이 글자가 아니다`); }
    if (!isNum(d.step) || d.step <= 0) { err(`${w}: step 은 0 보다 큰 숫자`); }
    if (d.scale !== undefined && (!isNum(d.scale) || d.scale === 0)) { err(`${w}: scale 은 0 이 아닌 숫자`); }
    if (d.offset !== undefined && !isNum(d.offset)) { err(`${w}: offset 은 숫자`); }
    if (d.valid_min !== undefined && !isNum(d.valid_min)) { err(`${w}: valid_min 은 숫자`); }
    if (d.side !== undefined && (!d.abs || !d.side || typeof d.side.pos !== "string" || typeof d.side.neg !== "string")) { err(`${w}: side 는 abs 파생에 {pos, neg} 글자로`); }
    decimalsOk(d, w);
  }

  // ---- 기준점
  const ids = new Set();
  const pointIds = new Set();
  const dup = (id, where) => {
    if (typeof id !== "string" || !id) { err(`${where}: id 가 없다`); return; }
    if (ids.has(id)) { err(`id 겹침: ${id}`); }
    ids.add(id);
  };
  const nErrBeforePoints = errs.length;
  const points = list("points", true);
  for (const p of points) { dup(p.id, "기준점"); pointIds.add(p.id); }
  for (const p of points) {
    if (p.by !== undefined && !(Array.isArray(p.by) && p.by.every(isObj))) { err(`기준점 ${p.id}: by 는 {key, dir} 목록`); }
    const by = Array.isArray(p.by) ? p.by.filter(isObj) : [];
    if (p.at !== undefined && !isVec(p.at)) { err(`기준점 ${p.id}: at 은 [x,y,z]`); }
    if (p.from !== undefined && !pointIds.has(p.from)) { err(`기준점 ${p.id}: 없는 from ${p.from}`); }
    if (p.from === undefined && p.at === undefined && !by.length) { err(`기준점 ${p.id}: from·at·by 중 하나는 있어야 한다`); }
    if (p.mark !== undefined && p.mark !== true && p.mark !== false) { colorOk(p.mark, `기준점 ${p.id} mark`); }
    for (const b of by) {
      if (!keys[b.key]) { err(`기준점 ${p.id}: 없는 키 ${b.key}`); }
      if (!isVec(b.dir)) { err(`기준점 ${p.id}: by.dir 은 [x,y,z]`); }
    }
  }
  const pointsOk = errs.length === nErrBeforePoints;       // 기준점 구조가 깨졌으면 bodyAxes(아래)를 부르지 않는다(검사기 자체 예외 방지)
  // 순환: from 사슬을 따라가 본다
  const fromOf = new Map(points.map((p) => [p.id, p.from]));
  const fromCycle = new Set();
  for (const p of points) {
    const seen = new Set();
    for (let id = p.id; id; id = fromOf.get(id)) {
      if (seen.has(id)) { err(`기준점이 서로를 가리킨다: ${p.id}`); fromCycle.add(p.id); break; }
      seen.add(id);
    }
  }

  const refOk = (r, where) => {
    if (typeof r === "string") { if (!pointIds.has(r)) { err(`${where}: 없는 기준점 ${r}`); } return; }
    if (!isVec(r)) { err(`${where}: 점 id 또는 [x,y,z] 여야 한다`); }
  };

  // ---- 도형
  const shapeIds = new Set();
  for (const sh of list("shapes", true)) {
    dup(sh.id, "도형"); shapeIds.add(sh.id);
    const w = `도형 ${sh.id}`;
    colorOk(sh.color, w);
    if (sh.tone !== undefined && sh.tone !== "soft" && sh.tone !== "solid") { err(`${w}: tone 은 soft|solid`); }
    if ("alpha" in sh || "opacity" in sh) { err(`${w}: 반투명은 지원하지 않는다(면이 깜빡이지 않게 모두 불투명)`); }
    if (sh.kind === "box") {
      if (sh.lo !== undefined || sh.hi !== undefined) {                     // 두 맞모서리(lo·hi) — 키를 따라 크기가 바뀌는 상자
        refOk(sh.lo, w + " lo"); refOk(sh.hi, w + " hi");
        if (sh.center !== undefined || sh.size !== undefined) { err(`${w}: lo·hi 와 center·size 는 함께 쓰지 않는다`); }
      } else {
        refOk(sh.center, w + " center");
        if (!isVec(sh.size) || sh.size.some((x) => x <= 0)) { err(`${w}: size 는 양수 [x,y,z]`); }
      }
    } else if (sh.kind === "cylinder") {
      refOk(sh.p0, w + " p0"); refOk(sh.p1, w + " p1");
      if (sh.radius_by ? !(typeof sh.radius === "number" && sh.radius >= 0) : !isPos(sh.radius)) { err(`${w}: radius 는 양수(radius_by 가 있으면 0 이상)`); }
      for (const t of sh.radius_by || []) {                                   // 반지름 = radius + Σ k×키 값
        if (!keys[t.key]) { err(`${w}: radius_by 에 없는 키 ${t.key}`); }
        if (typeof t.k !== "number" || !Number.isFinite(t.k)) { err(`${w}: radius_by k 는 수`); }
      }
    } else if (sh.kind === "arrow") {
      refOk(sh.from, w + " from"); refOk(sh.to, w + " to");
      for (const f of ["shaft_radius", "head_length", "head_radius"]) { if (!isPos(sh[f])) { err(`${w}: ${f} 는 양수`); } }
    } else if (sh.kind === "line") {
      refOk(sh.p0, w + " p0"); refOk(sh.p1, w + " p1");
      if (sh.style !== "solid" && sh.style !== "dashed") { err(`${w}: style 은 solid|dashed`); }
    } else {
      err(`${w}: 알 수 없는 kind ${sh.kind}`);
    }
  }

  // ---- 치수
  for (const d of list("dims", false)) {
    dup(d.id, "치수");
    const w = `치수 ${d.id}`;
    refOk(d.a, w + " a"); refOk(d.b, w + " b");
    if (d.key !== undefined && d.key !== null && !keys[d.key]) { err(`${w}: 없는 키 ${d.key}`); }
    if (d.derived !== undefined && !derivedIds.has(d.derived)) { err(`${w}: 없는 파생 값 ${d.derived}`); }
    if (d.text_unknown !== undefined && typeof d.text_unknown !== "string") { err(`${w}: text_unknown 은 글자`); }
    if (d.sub !== undefined && typeof d.sub !== "string") { err(`${w}: sub(작은 부제)는 글자`); }
    if (!isVec(d.tick)) { err(`${w}: tick 은 끝 표시 방향 [x,y,z]`); }
    if (!isNum(d.tick_length) || d.tick_length <= 0) { err(`${w}: tick_length 는 양수`); }
    if (typeof d.text !== "string" || !d.text) { err(`${w}: text(표시 문구)가 없다`); }
  }

  // ---- 몸체(질량·하중 물체)
  const defs = new Map(points.map((p) => [p.id, p]));
  for (const b of list("bodies", false)) {
    dup(b.id, "몸체");
    const w = `몸체 ${b.id}`;
    if (!pointIds.has(b.at)) { err(`${w}: at 이 없는 기준점 ${b.at}`); }
    if (!Array.isArray(b.shapes) || !b.shapes.length || b.shapes.some((x) => !shapeIds.has(x))) { err(`${w}: shapes 는 있는 도형 id 목록`); }
    if (typeof b.label !== "string" || !b.label) { err(`${w}: label(편집창 제목)이 없다`); }
    if (b.keys !== undefined && (!Array.isArray(b.keys) || b.keys.some((k) => !keys[k]))) { err(`${w}: keys 는 있는 키 목록`); }
    if (pointsOk && pointIds.has(b.at) && !fromCycle.has(b.at)) {
      const axes = bodyAxes(s, b);
      if (!axes.length) { err(`${w}: 기준점 ${b.at} 에 위치를 정하는 키(by)가 없다`); }
      if (b.drag !== undefined) {
        const pl = b.drag && b.drag.plane;
        if (!Array.isArray(pl) || pl.length !== 2 || pl[0] === pl[1] || pl.some((k) => !axes.some((a) => a.key === k))) { err(`${w}: drag.plane 은 이 몸체가 움직이는 서로 다른 두 키`); }
        else {
          const A = axes.find((a) => a.key === pl[0]).dir, B = axes.find((a) => a.key === pl[1]).dir;
          if (!(planeSin(A, B) >= PLANE_MIN_SIN)) { err(`${w}: drag.plane 의 두 축이 거의 나란하다(사이 각의 sin ${planeSin(A, B).toExponential(2)} < ${PLANE_MIN_SIN}) - 평면 좌표를 풀 수 없다`); }
        }
      }
    }
  }

  // ---- 라벨
  for (const l of list("labels", false)) {
    dup(l.id, "라벨");
    const w = `라벨 ${l.id}`;
    refOk(l.anchor, w + " anchor");
    colorOk(l.color, w);
    if (typeof l.text !== "string" || !l.text) { err(`${w}: text 가 없다`); }
    if (l.key !== undefined && l.key !== null && !keys[l.key]) { err(`${w}: 없는 키 ${l.key}`); }
    if (l.derived !== undefined && !derivedIds.has(l.derived)) { err(`${w}: 없는 파생 값 ${l.derived}`); }
  }

  // ---- 카메라
  const c = s.camera;
  if (!c || !isVec(c.target) || !isPos(c.radius) || !c.views || !["iso", "front", "side", "top"].every((v) => isVec(c.views[v]))) {
    err("camera: target·radius·views{iso,front,side,top} 가 있어야 한다");
  }
  return errs;
}
