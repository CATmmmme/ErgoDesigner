// 원본: OdysseySelector 2973f202 webapp/scene/md-scene.js — 고친 곳: import 경로 + _color 가 색 변수를 장면 그릇(this)에서 읽음(패드 전역 토큰에 없는 색·숫자를 .pad-scene3d 범위로 더했기 때문) + disconnectedCallback 에서 OrbitControls.dispose()(떼어진 canvas·document 듣개를 풀기 위해 — 접었다 펼치는 패드 쓰임에 필요)
// md-scene — 모든 도구가 쓰는 3D 도식 엔진(Lit 부품, md-layout 의 slot="diagram" 에 넣는다).
// 엔진은 계산을 모른다: 장면 자료(scene.md, mdscene/1)의 "기준점 + 키 값 × 방향" 규칙으로 기하만 갱신한다. 실제 재계산 연결은 도구 쪽(1-5).
//
// 속성·메서드
//   scene            장면 자료(객체). 넣으면 검사(schema.js) 후 그린다.
//   activeKey        지금 고치는 키(속성 active-key). 그 키의 치수·물체·라벨이 굵고 진하게, 나머지는 흐리게.
//   setValue(key, v, {silent})   값 바꾸기(호스트 → 도식). setValues({...}), values(), openEditor(keys, opts), viewTo(이름|벡터)
// 이벤트(모두 bubbles·composed)
//   change     {key, value, source}   값이 확정됐을 때(편집창 입력·끌기 끝). source = "editor" | "drag"
//   scenedragstart {keys}               끌기가 시작될 때 한 번(호스트가 시작 상태를 적어 두는 용)
//   scenedrag  {key, value, cancelled?}  끄는 동안 단계가 바뀔 때마다(취소로 시작값이 돌아올 때는 cancelled:true)
//   keyfocus   {key, keys}            도식에서 고른 키(조건 단의 그 칸을 강조하라는 신호). 고름이 풀리면 key=null
// 상호작용: 한 손가락/마우스 왼쪽 끌기 = 회전, 두 손가락/휠 = 확대, 두 손가락 이동·오른쪽 끌기 = 이동, 두 번 누르기 = 원래대로.
//   질량 물체: 짧게 누르면 편집창, 끌기 문턱(touch.drag_slop)을 넘으면 정해진 축(body.drag.plane 이면 그 두 키의 평면)으로 끌려
//   값이 단계 단위로 바뀐다. 축 선택을 손가락 방향으로 추측하지 않는다 — 키마다 정해진 방향(장면 자료의 dir)만 쓴다.
//   끌기가 취소되면(포인터 취소·두 번째 손가락) 값이 시작값으로 돌아가고 scenedrag {cancelled:true} 로 알린다(change 는 없다).
//   검사용: pickAt(clientX, clientY) = 그 자리에서 눌릴 몸체 id.
import { LitElement, html, css, baseStyles, define, tok } from "./shared.js";
import { THREE, OrbitControls } from "../vendor/three/three-bundle.js";
import { validateScene } from "./schema.js";
import { valuesOf, resolvePoints, refPos, boxOf, radiusOf, labelText, deriveOne, deriveAll, formatValue, bodyAxes, snap, planeCoords } from "./core.js";
import { layoutLabels } from "./label-layout.js";
import { makeLineMaterials, makePointMaterials, buildLineGeometry, buildPointGeometry, updateLineGeometry } from "./lines.js";

const T = (name) => tok("scene-" + name.replace(/_/g, "-"));
const VIEWS = [
  { name: "iso", label: "원래대로" },
  { name: "front", label: "정면" },
  { name: "side", label: "옆면" },
  { name: "top", label: "윗면" },
];
const UP = [0, 0, 1];

export class MdScene extends LitElement {
  static properties = {
    activeKey: { type: String, attribute: "active-key", reflect: true },
    note: { type: String },   // 도식 안 아래쪽 안내 띠(빈 글이면 없음). 카드 크기·자리를 바꾸지 않는다(R0247, R0347 도식 범위 안내)
    _msg: { state: true },
  };

  static styles = [baseStyles, css`
    :host { display: flex; flex-direction: column; height: var(--scene-h, auto); background: var(--card); border-radius: var(--r-card); overflow: hidden; }   /* --scene-h 등: md-layout 의 좁게 위 판이 정한다(없으면 원래 모양) */
    .stage { position: relative; flex: var(--scene-flex, 0 0 auto); aspect-ratio: var(--scene-ar, 4 / 3); max-height: var(--scene-max, max(calc(var(--tap) * 4), calc(72vh - var(--sheet-h, 0) * var(--hair) * 1.5))); width: 100%; min-height: var(--scene-min, max(calc(var(--tap) * 4), calc(var(--tap) * 7 - var(--sheet-h, 0) * var(--hair)))); touch-action: none; user-select: none; -webkit-user-select: none; }
    canvas { position: absolute; inset: 0; width: 100%; height: 100%; display: block; touch-action: none; outline: none; }
    svg.leaders { position: absolute; inset: 0; width: 100%; height: 100%; pointer-events: none; overflow: visible; }
    svg.leaders line { stroke: var(--text-muted); stroke-width: var(--scene-leader-px); stroke-linecap: round; }
    .labels { position: absolute; inset: 0; pointer-events: none; overflow: hidden; }
    .lb {
      position: absolute; left: 0; top: 0; pointer-events: auto; white-space: nowrap;
      padding: var(--sp-1) var(--sp-2); border-radius: var(--r-input);
      background: color-mix(in srgb, var(--card) 90%, transparent); border: var(--hair) solid var(--line);
      font-size: var(--fs-small); font-weight: var(--fw-semi); line-height: var(--lh-tight); color: var(--text);
      will-change: transform; touch-action: none;
    }
    .lb[hidden] { display: none; }
    .lb.clip { overflow: hidden; text-overflow: ellipsis; box-sizing: border-box; }          /* 칸보다 큰 라벨은 줄이고 말줄임(전체 문구는 title) */
    .lb[data-overlap="1"] { border-color: var(--border-strong); box-shadow: 0 0 0 var(--hair) var(--border-strong); }          /* 겹치지 않는 자리가 정말 없을 때: 위에 얹고 진한 테두리로 구별. 흐린 검정 그림자는 어둡게 회색 바탕 위에 밝게 글자색과 같은 회색 면을 만든다(R0471 지시서13) */
    .lb[data-unknown="1"] { border-style: dashed; color: var(--warn) !important; }
    .lb.edit { cursor: pointer; border-color: currentColor; }
    .lb.edit::before { content: ""; position: absolute; inset: calc(var(--sp-2) * -1); }          /* 눌리는 자리를 손가락 크기로 넓힌다 */
    .lb[data-sub]::after { content: attr(data-sub); display: block; font-size: var(--fs-small); font-weight: var(--fw-regular, 400); color: inherit; opacity: 0.8; }          /* 작은 부제: 글자 내용(textContent)에는 들어가지 않는다 */
    .lb.fade { opacity: var(--scene-fade-alpha); }
    .lb.hot { background: var(--checked); color: var(--text); border-color: var(--primary); }
    .note {
      position: absolute; left: var(--sp-2); right: var(--sp-2); bottom: var(--sp-2); pointer-events: none;
      padding: var(--sp-2) var(--sp-3); border-radius: var(--r-input); border: var(--hair) solid var(--line);
      background: color-mix(in srgb, var(--card) 92%, transparent);
      font-size: var(--fs-small); font-weight: var(--fw-semi); line-height: var(--lh-tight); color: var(--text);
    }
    .msg { position: absolute; inset: 0; display: grid; place-content: center; padding: var(--sp-5); text-align: center; color: var(--text-muted); font-weight: var(--fw-semi); }
    .bar { display: var(--scene-bar, flex); flex-wrap: wrap; gap: var(--sp-2); padding: var(--sp-3); container-type: inline-size; }
    /* 바 폭이 10em 이하면 보기 단추를 한 줄에 하나씩 쌓고, 그보다 넓으면 내용 폭으로 감아(아래 min-width: 10em) 한 단추도 잘리지 않게 한다. em 은 글자 크기에 따라 함께 커진다 */
    @container (max-width: 10em) { .bar .vb { flex: 1 1 100%; } }          /* .bar 로 한 단계 높여야 뒤의 기본 .vb(flex auto)에 지지 않는다(R0471 지시서13) */
    .vb {
      flex: 1 1 auto; display: inline-flex; align-items: center; justify-content: center;
      min-height: var(--tap); min-width: var(--tap-min); padding: 0 var(--sp-4); border-radius: var(--r-btn);
      background: var(--card); color: var(--text); font-weight: var(--fw-semi);
    }
    .vb[aria-pressed="true"] { background: var(--checked); color: var(--text); border-color: var(--primary); }
    .fallback { padding: var(--sp-3); }
    .caption { flex: 0 0 auto; padding: var(--sp-1) var(--sp-3); font-size: var(--fs-small); line-height: var(--lh-tight); color: var(--text-muted); }
    /* 낮은 도식에서도 불필요한 두 줄 예약 없이 내용 폭으로 감아 캔버스 높이를 남긴다. */
    @container (min-width: 10em) { .bar .vb { flex: 1 1 auto; padding: 0 var(--sp-2); } }
    .fallback[hidden] { display: none; }
    .stash { display: none; }
  `];

  constructor() {
    super();
    this.activeKey = null;
    this.note = "";
    this._msg = "";
    this._data = null;
    this._values = {};
    this._pts = new Map();
    this._pending = null;
    this._lbl = [];
    this._editors = new Map();
    this._open = null;           // 열려 있는 편집창 기록
    this._sel = null;            // 고른 몸체
    this._frames = [];
    this._sync = false;
    this._hiddenOn = true;
    this._colors = new Map();
    this._userMoved = false;
    this._view = "iso";
    this._anim = null;
    this._drag = null;
    this._raf = 0;
    this._ro = null;
  }

  // ---------------------------------------------------------------- 외부 API
  get scene() { return this._data; }
  set scene(v) {
    this._pending = v;
    if (this._renderer) { this._applyScene(v); }
  }

  values() { return { ...this._values }; }

  setValue(key, v, opts = {}) {
    if (!this._data || !this._data.keys[key] || !Number.isFinite(v) || this._values[key] === v) { return; }
    const readonly = this._data.keys[key].readonly === true;
    if (readonly && (opts.source === "editor" || opts.source === "drag")) { return; }
    this._values[key] = v;
    this._afterValues();
    if (!opts.silent && !readonly) { this._emit("change", { key, value: v, source: opts.source || "host" }); }
  }

  setValues(obj, opts = {}) { for (const [k, v] of Object.entries(obj)) { this.setValue(k, v, opts); } }

  /** 키 목록을 담은 편집창을 연다. opts: { title, anchorRect, active } */
  async openEditor(keys, opts = {}) {
    keys = keys.filter((k) => this._editableKey(k));
    if (!keys.length) { return; }
    const title = opts.title || (this._data.keys[keys[0]] || {}).label || "수치 고치기";
    const rec = this._editorFor(keys, title);
    this._open = rec;
    this._lastEditor = rec.el;
    this._syncEditor(rec);
    const layout = this.closest("md-layout");
    if (layout) {
      await layout.openEditor(rec.el, { anchorRect: opts.anchorRect, title, subtitle: opts.subtitle, returnTo: opts.returnTo });
    } else {
      this._fallbackEl = this._fallbackEl || this.renderRoot.querySelector(".fallback");
      this._fallbackEl.hidden = false;
      this._fallbackEl.replaceChildren(rec.el);
    }
  }

  get editorOpen() { return !!this._open; }
  /** 가장 최근에 연 편집창 요소(닫은 뒤에도 돌려준다). */
  editorElement() { return this._open ? this._open.el : this._lastEditor || null; }

  /** 몸체 누르기를 그대로 흉내(편집창 열기). 검사·키보드용. */
  pressBody(id) {
    const b = this._data.bodies.find((x) => x.id === id) || this._data.bodies[0];
    const s = this.bodyScreen(b.id);
    this._bodyPressed(b, s.x, s.y);
  }

  closeEditor() {
    const layout = this.closest("md-layout");
    if (layout) { layout.closeEditor(); } else { this._editorClosed(); }
  }

  /** 보기 이동. name = iso|front|side|top 또는 [x,y,z](대상→눈 방향). */
  viewTo(name, opts = {}) {
    if (!this._data) { return; }
    const dir = Array.isArray(name) ? name : this._data.camera.views[name] || this._data.camera.views.iso;
    if (typeof name === "string") { this._view = name; }
    this._userMoved = false;
    this._R = this._fitCurrent();                                  // 질량·라벨이 지금 있는 자리까지 시점에 담는다(1-9 후속)
    const dv = new THREE.Vector3(...dir).normalize();
    const fit = this._tightFit(dv, this._fitDistance());           // 구 맞춤으로 안전하게 담은 뒤, 화면에 비친 모양이 칸을 채우도록 가깝게·가운데로(2026-10-13 R0247)
    this._flyTo(dv, fit.dist, opts.instant, fit.center);
    this.requestUpdate();
  }

  /** 맞춤에 쓰는 점: 모든 기준점 + 상자 모서리(지금 값 기준). */
  _fitPoints() {
    const sc = this._data, pts = resolvePoints(sc, this._values), out = [];
    for (const p of pts.values()) { out.push(new THREE.Vector3(p[0], p[1], p[2])); }
    for (const sh of sc.shapes) {
      if (sh.kind === "cylinder") {                                // 원기둥은 두 끝 원을 감싸는 바깥 16각형까지 — 원기둥만 있는 장면(rod_end)이 한 줄 위 점 몇 개로만 맞춰져 칸의 58 % 만 채웠다
        const outer = radiusOf(sh, this._values) / Math.cos(Math.PI / 16);           // 안쪽 16점은 원보다 최대 1.9 % 작다 — 바깥 다각형이라야 원을 다 덮는다(학술 2026-10-18 F-C)
        for (const [a] of cylinderEdges(refPos(pts, sh.p0), refPos(pts, sh.p1), outer, 16)) { out.push(new THREE.Vector3(...a)); }
        continue;
      }
      if (sh.kind !== "box") { continue; }
      const { c, size } = boxOf(pts, sh);
      for (const i of [-1, 1]) { for (const j of [-1, 1]) { for (const k of [-1, 1]) { out.push(new THREE.Vector3(c[0] + (i * size[0]) / 2, c[1] + (j * size[1]) / 2, c[2] + (k * size[2]) / 2)); } } }
    }
    return out;
  }

  /** 손잡이(bodies[].at) 자리(지금 값 기준) — 고리가 칸 안에 들도록 맞춤에서 따로 여유를 준다. */
  _handleSpots() {
    const pts = resolvePoints(this._data, this._values), out = [];
    for (const b of this._data.bodies || []) { const p = b && b.at != null ? refPos(pts, b.at) : null; if (p) { out.push(new THREE.Vector3(p[0], p[1], p[2])); } }
    return out;
  }

  /** 꽉 채움 맞춤: 비치는 모양(점·상자 모서리)의 경계 상자가 칸의 fit_fill 비율이 되도록 거리를, 가운데에 오도록 보는 중심을 고친다. 원근이라 몇 번 되풀이한다. */
  _tightFit(dir, dist0) {
    const fill = T("fit_fill");
    const t0 = new THREE.Vector3(...this._data.camera.target);
    if (!(fill > 0) || !this._camera) { return { dist: dist0, center: t0 }; }
    const pts = this._fitPoints();
    if (!pts.length) { return { dist: dist0, center: t0 }; }
    const cam = this._camera.clone();
    const tanH = Math.tan((cam.fov * Math.PI) / 360);
    const center = t0.clone();
    let dist = dist0;
    const lo = this._R * T("min_dist") * 1.02, hi = Math.max(this._R * T("max_dist"), dist0 * 1.05);
    // 손잡이 고리(handle_px)는 픽셀 크기라 비율 맞춤으로는 낮은 칸(넓게 1366 도식 높이 176)에서 고리가 칸 밖으로 넘친다 — 맞춤이 남기는 가장자리 여백(1 - fit_fill)으로 모자라는 만큼만 손잡이 점을 부풀려 경계 상자에 넣는다(NSK bearing 2026-10-21)
    const hs = this._handleSpots(), pad = T("handle_px") / 2;
    const px = this._w > 0 ? Math.max(0, pad / (this._w / 2) - (1 - fill)) : 0, py = this._h > 0 ? Math.max(0, pad / (this._h / 2) - (1 - fill)) : 0;
    const measure = () => {
      cam.position.copy(center).addScaledVector(dir, dist);
      cam.lookAt(center); cam.updateMatrixWorld(true); cam.updateProjectionMatrix();
      let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
      for (const p of pts) { const v = p.clone().project(cam); x0 = Math.min(x0, v.x); x1 = Math.max(x1, v.x); y0 = Math.min(y0, v.y); y1 = Math.max(y1, v.y); }
      for (const p of hs) { const v = p.clone().project(cam); x0 = Math.min(x0, v.x - px); x1 = Math.max(x1, v.x + px); y0 = Math.min(y0, v.y - py); y1 = Math.max(y1, v.y + py); }
      return { cx: (x0 + x1) / 2, cy: (y0 + y1) / 2, e: Math.max((x1 - x0) / 2, (y1 - y0) / 2) };
    };
    const recenter = (m) => {
      const right = new THREE.Vector3().setFromMatrixColumn(cam.matrixWorld, 0), upv = new THREE.Vector3().setFromMatrixColumn(cam.matrixWorld, 1);
      center.addScaledVector(right, m.cx * dist * tanH * cam.aspect).addScaledVector(upv, m.cy * dist * tanH);
    };
    const nearLimit = () => {                                     // 카메라 쪽으로 튀어나온 점이 카메라 가까이 오면 원근이 터지므로 그만큼은 떨어진다
      let dm = 0;
      for (const p of pts) { dm = Math.max(dm, p.clone().sub(center).dot(dir)); }
      return dm * 2;
    };
    for (let it = 0; it < 8; it++) {
      const m = measure();
      recenter(m);
      if (!(m.e > 1e-6)) { break; }
      dist = Math.min(hi, Math.max(lo, nearLimit(), dist * (m.e / fill)));
    }
    for (let it = 0; it < 6; it++) {                              // 마무리 확인: 마지막 거리·중심에서도 모든 점이 칸 안(95%)에 있어야 한다
      const m = measure();
      if (m.e <= 0.95 && Math.abs(m.cx) <= 0.05 && Math.abs(m.cy) <= 0.05) { break; }
      recenter(m);
      if (m.e > 0.95) { dist = Math.min(hi, Math.max(dist, nearLimit()) * (m.e / 0.9)); }
    }
    return { dist, center };
  }

  /** 검사용: 비친 모양(점·상자 모서리)의 경계 상자가 칸 폭·높이에서 차지하는 비율. 꽉 채움 검사(R0247). */
  fitStats() {
    if (!this._data || !this._camera) { return null; }
    this._camera.updateMatrixWorld(true);
    let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
    for (const p of this._fitPoints()) { const s = this._toScreen([p.x, p.y, p.z]); x0 = Math.min(x0, s.x); x1 = Math.max(x1, s.x); y0 = Math.min(y0, s.y); y1 = Math.max(y1, s.y); }
    return { fx: (x1 - x0) / this._w, fy: (y1 - y0) / this._h, w: this._w, h: this._h };
  }

  /** 검사용: 카메라를 구면 좌표(도)로 바로 옮긴다. polar 0 = 위, azimuth 0 = +x. */
  setPose(azimuth, polar, distFactor = 1) {
    const a = (azimuth * Math.PI) / 180, p = (polar * Math.PI) / 180;
    const dir = new THREE.Vector3(Math.sin(p) * Math.cos(a), Math.sin(p) * Math.sin(a), Math.cos(p));
    this._userMoved = true;
    this._flyTo(dir, this._fitDistance() * distFactor, true);
  }

  // ---------------------------------------------------------------- 검사용 조회(숫자)
  stats() { return { frames: this._frames.slice(), sync: this._sync }; }
  resetStats() { this._frames = []; }
  setSync(on) { this._sync = !!on; }
  setHiddenLines(on) { this._hiddenOn = !!on; if (this._lineHid) { this._lineHid.visible = !!on; this._ptsHid.visible = !!on; } this.requestRender(); }
  labelInfo() {
    return this._lbl.filter((r) => !r.el.hidden).map((r) => {
      const b = r.el.getBoundingClientRect();
      return { id: r.id, text: r.el.textContent, x: b.left, y: b.top, w: b.width, h: b.height, key: r.key || null, hot: r.el.classList.contains("hot"), fade: r.el.classList.contains("fade"), overlap: r.el.dataset.overlap === "1", unknown: r.el.dataset.unknown === "1" };
    });
  }
  stageRect() { const b = this.renderRoot.querySelector(".stage").getBoundingClientRect(); return { x: b.left, y: b.top, w: b.width, h: b.height }; }
  /** 몸체 누르는 고리의 화면(client) 중심. */
  bodyScreen(id) {
    const b = this._data.bodies.find((x) => x.id === id);
    const s = this._toScreen(this._pts.get(b.at));
    const r = this.stageRect();
    return { x: r.x + s.x, y: r.y + s.y };
  }
  emphasizedKeys() { return [...this._emphKeys()]; }
  cameraState() { return { position: this._camera.position.toArray(), target: this._controls.target.toArray() }; }
  /** 검사용: 기준점(id)의 화면(client) 좌표. */
  pointScreen(id) {
    const s = this._toScreen(this._pts.get(id)), r = this.stageRect();
    return { x: r.x + s.x, y: r.y + s.y };
  }
  /** 검사용: 치수선 양 끝점(a, b)의 화면(client) 좌표. */
  dimScreen(id) {
    const m = this._data.dims.find((x) => x.id === id), r = this.stageRect();
    const f = (ref) => { const s = this._toScreen(refPos(this._pts, ref)); return { x: r.x + s.x, y: r.y + s.y }; };
    return { a: f(m.a), b: f(m.b) };
  }
  /** 검사용: 상자 도형(id)의 중심 화면(client) 좌표와, 여덟 모서리를 감싸는 화면 크기(px). */
  boxScreen(id) {
    const sh = this._data.shapes.find((x) => x.id === id), r = this.stageRect();
    const c = boxOf(this._pts, sh).c, sz = this._boxSizeOf(sh);
    const xs = [], ys = [];
    for (const i of [-1, 1]) { for (const j of [-1, 1]) { for (const k of [-1, 1]) {
      const s = this._toScreen([c[0] + (i * sz[0]) / 2, c[1] + (j * sz[1]) / 2, c[2] + (k * sz[2]) / 2]);
      xs.push(s.x); ys.push(s.y);
    } } }
    const mid = this._toScreen(c);
    return { x: r.x + mid.x, y: r.y + mid.y, w: Math.max(...xs) - Math.min(...xs), h: Math.max(...ys) - Math.min(...ys) };
  }
  /** 그 키를 1만큼 올릴 때 누르는 고리가 화면(px)에서 움직이는 방향·길이. bodyId 를 주면 그 몸체 기준. */
  axisScreen(key, bodyId) {
    const body = bodyId ? this._data.bodies.find((b) => b.id === bodyId) : this._bodyOfKey(key);
    const ax = bodyAxes(this._data, body).find((a) => a.key === key);
    const p = this._pts.get(body.at);
    const s0 = this._toScreen(p), s1 = this._toScreen([p[0] + ax.dir[0], p[1] + ax.dir[1], p[2] + ax.dir[2]]);
    return { dx: s1.x - s0.x, dy: s1.y - s0.y };
  }
  /** 검사용: 물체·선·점 판의 그리기 수(숨은선 판이 실제로 있는지). */
  drawInfo() { return { hiddenLines: this._lineHid ? this._lineHid.geometry.index.count / 6 : 0, hiddenOn: this._lineHid ? this._lineHid.visible : false }; }

  // ---------------------------------------------------------------- 수명
  render() {
    return html`
      <div class="stage">
        <canvas></canvas>
        <svg class="leaders" aria-hidden="true"></svg>
        <div class="labels"></div>
        ${this.note ? html`<div class="note" role="status">${this.note}</div>` : ""}
        ${this._msg ? html`<div class="msg" role="alert">${this._msg}</div>` : ""}
      </div>
      ${this._data?.metadata?.caption?.length ? html`<div class="caption">${this._data.metadata.caption.map((text) => html`<div>${text}</div>`)}</div>` : ""}
      <div class="bar" role="group" aria-label="보기 바꾸기">
        ${VIEWS.map((v) => html`<button class="vb" data-tap="main" data-role="view-${v.name}" aria-pressed=${this._view === v.name && !this._userMoved ? "true" : "false"}
          @click=${() => this.viewTo(v.name)}>${v.label}</button>`)}
      </div>
      <div class="fallback" hidden></div>
      <div class="stash"></div>`;
  }

  firstUpdated() {
    const canvas = this.renderRoot.querySelector("canvas");
    this._stage = this.renderRoot.querySelector(".stage");
    this._labelsEl = this.renderRoot.querySelector(".labels");
    this._svg = this.renderRoot.querySelector("svg.leaders");
    try {
      this._renderer = new THREE.WebGLRenderer({ canvas, antialias: true, stencil: true });
      this._renderer.autoClearStencil = true;                      // 숨은선의 화소 점유는 프레임마다 비운다
    } catch (e) {
      this._msg = "이 기기에서는 3D 도식을 그릴 수 없어요.";
      return;
    }
    this._pr = Math.min(window.devicePixelRatio || 1, 2);
    this._renderer.setPixelRatio(this._pr);
    this._scene3d = new THREE.Scene();
    this._camera = new THREE.PerspectiveCamera(T("fov"), 1, 0.1, 1000);
    this._camera.up.set(...UP);
    this._group = new THREE.Group();
    this._scene3d.add(this._group);
    this._scene3d.add(new THREE.AmbientLight(0xffffff, T("light_ambient")));
    this._key = new THREE.DirectionalLight(0xffffff, T("light_key"));
    this._scene3d.add(this._key, this._key.target);
    this._uni = {
      uRes: { value: new THREE.Vector2(1, 1) }, uBias: { value: T("depth_bias") }, uPR: { value: this._pr },
      uDash: { value: new THREE.Vector2(T("dash_px") * this._pr, T("gap_px") * this._pr) },
    };
    this._lineMat = makeLineMaterials(THREE, this._uni);
    this._ptMat = makePointMaterials(THREE, this._uni, 0.22);
    this._ray = new THREE.Raycaster();

    this._controls = new OrbitControls(this._camera, canvas);          // 먼저 우리 pointerdown 이 불리도록 아래에서 따로 단다(캡처 단계)
    this._controls.enableDamping = false;
    this._controls.screenSpacePanning = true;
    this._controls.mouseButtons = { LEFT: THREE.MOUSE.ROTATE, MIDDLE: THREE.MOUSE.DOLLY, RIGHT: THREE.MOUSE.PAN };
    this._controls.touches = { ONE: THREE.TOUCH.ROTATE, TWO: THREE.TOUCH.DOLLY_PAN };
    this._controls.addEventListener("start", () => { this._userMoved = true; this._anim = null; this.requestUpdate(); });
    this._controls.addEventListener("change", () => this.requestRender());
    canvas.addEventListener("pointerdown", (e) => this._down(e), true);          // 캡처: 몸체를 누르면 회전을 먼저 끈다
    canvas.addEventListener("pointermove", (e) => this._move(e));
    canvas.addEventListener("pointerup", (e) => this._up(e));
    canvas.addEventListener("pointercancel", (e) => this._cancel(e));
    canvas.addEventListener("dblclick", () => this.viewTo("iso"));

    this._ro = new ResizeObserver(() => this._resize());
    this._ro.observe(this._stage);
    this._themeObs = new MutationObserver(() => this._themeChanged());
    this._themeObs.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "data-theme-choice"] });
    this._offAppColor = window.padAppColor?.listen?.(() => this._themeChanged()); // 대표색은 뿌리 인라인 변수라 위 속성 감시에 안 잡힌다 — appcolor.js 가 반영할 때 같이 부른다
    this._mq = window.matchMedia("(prefers-color-scheme: dark)");
    this._mqFn = () => this._themeChanged();
    this._mq.addEventListener("change", this._mqFn);
    if (this._pending) { this._applyScene(this._pending); }
    this._resize();
  }

  connectedCallback() {
    super.connectedCallback();
    this._layoutClose = () => this._editorClosed();
    this._layoutEl = this.closest("md-layout");
    if (this._layoutEl) { this._layoutEl.addEventListener("editorclose", this._layoutClose); }
  }

  disconnectedCallback() {
    super.disconnectedCallback();
    if (this._layoutEl) { this._layoutEl.removeEventListener("editorclose", this._layoutClose); }
    if (this._ro) { this._ro.disconnect(); }
    if (this._themeObs) { this._themeObs.disconnect(); }
    this._offAppColor?.();
    if (this._mq) { this._mq.removeEventListener("change", this._mqFn); }
    cancelAnimationFrame(this._raf);
    if (this._controls) { this._controls.dispose(); }
    if (this._renderer) { this._renderer.dispose(); this._renderer = null; }
  }

  updated(changed) {
    if (changed.has("activeKey") && this._data) { this._recalc(); }
  }

  // ---------------------------------------------------------------- 장면 넣기
  _applyScene(sc) {
    const errs = validateScene(sc);
    if (errs.length) {
      console.error("장면 자료 오류", errs);
      this._msg = "장면 자료가 올바르지 않아요.";
      return;
    }
    this._msg = "";
    for (const k of ["bodies", "dims", "labels"]) { if (!Array.isArray(sc[k])) { sc[k] = []; } }   // 스키마가 없음을 허용하는 배열(볼스크류 등은 몸체가 없다)
    this._data = sc;
    this._values = valuesOf(sc);
    this._sel = null;
    this._editors.clear();
    this._clearGroup();
    this._buildMeshes();
    this._buildLabels();
    this._R = this._R0 = this._fitRadius(sc);
    this._recalc();
    this._userMoved = false;
    this.viewTo("iso", { instant: true });
    this._resize();
  }

  /** 화면 맞춤에 쓸 반지름: 처음 값에서 모든 기준점·상자 모서리가 target 에서 떨어진 최대 거리(장면 자료의 camera.radius 는 상한). */
  _fitRadius(sc, values = valuesOf(sc), cap = true) {
    const pts = resolvePoints(sc, values);
    const t = sc.camera.target;
    const far = (p) => Math.hypot(p[0] - t[0], p[1] - t[1], p[2] - t[2]);
    let r = 0;
    for (const p of pts.values()) { r = Math.max(r, far(p)); }
    for (const sh of sc.shapes) {
      if (sh.kind !== "box") { continue; }
      const { c, size } = boxOf(pts, sh);
      for (const i of [-1, 1]) { for (const j of [-1, 1]) { for (const k of [-1, 1]) { r = Math.max(r, far([c[0] + (i * size[0]) / 2, c[1] + (j * size[1]) / 2, c[2] + (k * size[2]) / 2])); } } }
    }
    return r > 0 ? (cap ? Math.min(r, sc.camera.radius) : r) : sc.camera.radius;
  }

  /** 지금 값(질량 중심 위치 포함)과 라벨 여유까지 담는 맞춤 반지름. 처음 값의 맞춤(_R0)보다 작아지지 않고, 위쪽 상한은 없다(담기 우선 - 학술 E5, 부품이 작아지는 것은 받아들인다). */
  _fitCurrent() {
    const rc = this._fitRadius(this._data, this._values, false) * T("fit_label_extra");
    return Math.max(this._R0, rc);
  }

  _clearGroup() {
    for (const c of [...this._group.children]) {
      this._group.remove(c);
      c.traverse((o) => { if (o.geometry) { o.geometry.dispose(); } if (o.material && o.material.dispose) { o.material.dispose(); } });
    }
    for (const o of [this._lineVis, this._lineHid, this._ptsVis, this._ptsHid, this._handles]) { if (o && o.geometry) { o.geometry.dispose(); } }
    this._lineVis = this._lineHid = this._ptsVis = this._ptsHid = this._handles = null;
    this._meshes = new Map();
  }

  _color(name) {
    let c = this._colors.get(name);
    if (!c) {
      const raw = getComputedStyle(this).getPropertyValue("--" + name).trim();
      c = new THREE.Color(raw || "black");
      this._colors.set(name, c);
    }
    return c;
  }

  _shapeColor(sh) {
    const c = this._color(sh.color).clone();
    if (sh.tone === "soft") { c.lerp(this._color("card"), T("soft_mix")); }
    return c;
  }

  _buildMeshes() {
    const mkMat = (sh) => new THREE.MeshLambertMaterial({ color: this._shapeColor(sh), polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 });
    const cyl = new THREE.CylinderGeometry(1, 1, 1, 32);
    const cone = new THREE.ConeGeometry(1, 1, 32);
    const box = new THREE.BoxGeometry(1, 1, 1);
    this._bodyBoxIds = new Set(this._data.bodies.flatMap((b) => b.shapes));          // 몸체 상자는 화면 최소 크기를 지킨다(손가락으로 누를 수 있게)
    for (const sh of this._data.shapes) {
      if (sh.kind === "line") { continue; }
      const mat = mkMat(sh);
      let rec;
      if (sh.kind === "box") { rec = { sh, objs: [new THREE.Mesh(box, mat)] }; }
      else if (sh.kind === "cylinder") { rec = { sh, objs: [new THREE.Mesh(cyl, mat)] }; }
      else { rec = { sh, objs: [new THREE.Mesh(cyl, mat), new THREE.Mesh(cone, mat)] }; }
      rec.mat = mat;
      for (const o of rec.objs) { o.userData.shapeId = sh.id; this._group.add(o); }
      this._meshes.set(sh.id, rec);
    }
  }

  // ---------------------------------------------------------------- 기하 갱신
  _afterValues() {
    this._recalc();
    this._syncEditors();
  }

  /** 값·강조·색이 바뀔 때마다: 점 다시 계산 → 물체 놓기 → 선·점 다시 만들기 → 라벨 글자. */
  _recalc() {
    if (!this._data || !this._renderer) { return; }
    this._pts = resolvePoints(this._data, this._values);
    const P = (r) => refPos(this._pts, r);
    const Y = new THREE.Vector3(0, 1, 0);
    const place = (obj, a, b, radius) => {                // 원기둥 몸통: a→b
      const va = new THREE.Vector3(...a), vb = new THREE.Vector3(...b);
      const d = vb.clone().sub(va);
      const len = Math.max(d.length(), 1e-6);
      obj.position.copy(va).addScaledVector(d, 0.5);
      obj.quaternion.setFromUnitVectors(Y, d.clone().divideScalar(len));
      obj.scale.set(radius, len, radius);
    };
    for (const rec of this._meshes.values()) {
      const sh = rec.sh;
      if (sh.kind === "box") {
        rec.objs[0].position.set(...boxOf(this._pts, sh).c);
        rec.objs[0].scale.set(...this._boxSizeOf(sh));
      } else if (sh.kind === "cylinder") {
        place(rec.objs[0], P(sh.p0), P(sh.p1), radiusOf(sh, this._values));
      } else {                                              // 화살표: 몸통 + 머리
        const a = new THREE.Vector3(...P(sh.from)), b = new THREE.Vector3(...P(sh.to));
        const d = b.clone().sub(a);
        const len = Math.max(d.length(), 1e-6);
        const dir = d.clone().divideScalar(len);
        const head = Math.min(sh.head_length, len * 0.6);
        const neck = b.clone().addScaledVector(dir, -head);
        place(rec.objs[0], [a.x, a.y, a.z], [neck.x, neck.y, neck.z], sh.shaft_radius);
        rec.objs[1].position.copy(b).addScaledVector(dir, -head / 2);
        rec.objs[1].quaternion.setFromUnitVectors(Y, dir);
        rec.objs[1].scale.set(sh.head_radius, head, sh.head_radius);
      }
    }
    this._rebuildOverlays();
    this._refreshLabelTexts();
    this.requestRender();
  }

  /** 몸체 상자의 실제 크기: 자료 크기와 '화면 최소 크기(scene.body_min_px)에 해당하는 길이' 중 큰 쪽(중심은 그대로). */
  _boxSizeOf(sh) {
    if (sh.kind !== "box") { return sh.size; }
    if (!this._pts.size) { return sh.size || [1, 1, 1]; }
    const { c, size } = boxOf(this._pts, sh);
    if (!this._bodyBoxIds || !this._bodyBoxIds.has(sh.id) || !this._camera || !this._h) { return size; }
    const dist = this._camera.position.distanceTo(new THREE.Vector3(c[0], c[1], c[2]));
    const perPx = (2 * dist * Math.tan((this._camera.fov * Math.PI) / 360)) / this._h;
    const m = T("body_min_px") * perPx;
    return size.map((x) => Math.max(x, m));
  }

  /** 카메라가 움직여 화면 최소 크기에 걸린 상자 크기가 달라졌으면 맞춰 놓고 참을 돌려준다. */
  _refreshBoxSizes() {
    let changed = false;
    for (const rec of this._meshes.values()) {
      if (rec.sh.kind !== "box" || !this._bodyBoxIds.has(rec.sh.id)) { continue; }
      const sz = this._boxSizeOf(rec.sh), cur = rec.objs[0].scale;
      if (Math.abs(cur.x - sz[0]) + Math.abs(cur.y - sz[1]) + Math.abs(cur.z - sz[2]) > 1e-3) { rec.objs[0].scale.set(...sz); changed = true; }
    }
    return changed;
  }

  /** 치수·라벨이 따르는 키: key 가 있으면 그것, 파생 값이 있으면 그 파생 값의 원래 키(질량 중심 좌표). */
  _itemKey(it) {
    if (it.key) { return it.key; }
    const d = it.derived ? (this._data.derived || []).find((x) => x.id === it.derived) : null;
    return d ? d.of : null;
  }

  _emphKeys() {
    const s = new Set();
    if (this.activeKey) { s.add(this.activeKey); }
    else if (this._sel) { for (const a of bodyAxes(this._data, this._sel)) { s.add(a.key); } }
    return s;
  }

  _rgb(name) { const c = this._color(name); return [c.r, c.g, c.b]; }

  _rebuildOverlays() {
    const d = this._data;
    const emph = this._emphKeys();
    const anyEmph = emph.size > 0 && d.dims.some((m) => { const k = this._itemKey(m); return k && emph.has(k); });
    const P = (r) => refPos(this._pts, r);
    const segs = [], dots = [];
    const hAlpha = T("hidden_alpha"), hAct = T("hidden_alpha_active"), fade = T("fade_alpha");

    for (const sh of d.shapes) {
      if (sh.kind !== "line") { continue; }
      segs.push({ a: P(sh.p0), b: P(sh.p1), color: this._rgb(sh.color), alpha: anyEmph ? fade + 0.2 : 0.9, hiddenAlpha: hAlpha, width: T("line_px"), dashed: sh.style === "dashed" });
    }
    for (const p of d.points) {
      if (p.mark) { dots.push({ p: this._pts.get(p.id), size: T("point_px") * 1.4, color: this._rgb(typeof p.mark === "string" ? p.mark : "text"), alpha: 1, hiddenAlpha: hAlpha, ring: true }); }
    }
    for (const m of d.dims) {
      const a = new THREE.Vector3(...P(m.a)), b = new THREE.Vector3(...P(m.b));
      const mk = this._itemKey(m);
      const act = !!(mk && emph.has(mk));
      const faded = anyEmph && !act;
      const col = this._rgb(act ? "primary" : (m.color || "text-muted"));
      const alpha = act ? 1 : faded ? fade : 0.9;
      const hid = act ? hAct : faded ? hAlpha * 0.6 : hAlpha;
      const w = act ? T("dim_active_px") : T("dim_px");
      segs.push({ a: [a.x, a.y, a.z], b: [b.x, b.y, b.z], color: col, alpha, hiddenAlpha: hid, width: w, dashed: false });
      const t = new THREE.Vector3(...m.tick).normalize().multiplyScalar(m.tick_length * (act ? 1.5 : 1));
      for (const q of [a, b]) {
        const s0 = q.clone().sub(t), s1 = q.clone().add(t);
        segs.push({ a: [s0.x, s0.y, s0.z], b: [s1.x, s1.y, s1.z], color: col, alpha, hiddenAlpha: hid, width: w, dashed: false });
        dots.push({ p: [q.x, q.y, q.z], size: act ? T("point_active_px") : T("point_px"), color: col, alpha, hiddenAlpha: hid, ring: false });
      }
    }
    // 몸체 윤곽: 평소엔 가려질 때만 점선, 고른 몸체는 보이는 쪽도 강조색 실선 + 움직일 수 있는 범위(레일)
    const handles = [];
    // 모든 물체 윤곽: 상자 12 모서리, 원기둥 양 끝 원 + 시점 접선 2개. 보이는 쪽 alpha 0 = 가려질 때만 보인다.
    const bodyOf = new Map();
    for (const body of d.bodies) { for (const sid of body.shapes) { bodyOf.set(sid, body); } }
    for (const sh of d.shapes) {
      if (sh.kind !== "box" && sh.kind !== "cylinder") { continue; }
      const body = bodyOf.get(sh.id);
      const picked = !!body && this._sel === body;
      const bcol = picked ? this._rgb("primary") : this._rgb(sh.color);
      const seg = { color: bcol, alpha: picked ? 1 : 0, hiddenAlpha: picked ? hAct : (body ? hAlpha * 1.2 : hAlpha), width: picked ? T("dim_px") : T("line_px"), dashed: false };
      for (const [e0, e1, meta] of shapeOutlineSegments(sh, P, this._boxSizeOf(sh), T("outline_segments"), this._pts, this._values)) { segs.push({ a: e0, b: e1, ...seg, ...meta }); }
    }
    for (const body of d.bodies) {
      const picked = this._sel === body;
      if (picked) {
        for (const ax of bodyAxes(d, body)) {
          if (emph.size && !emph.has(ax.key)) { continue; }
          if (this.activeKey !== ax.key) { continue; }                      // 레일은 지금 고치는 키 하나만(질량 중심 키 셋의 긴 범위가 화면을 덮지 않게)
          const spec = d.keys[ax.key];
          const base = { ...this._values };
          const at = (v) => { base[ax.key] = v; return refPos(resolvePoints(d, base), body.at); };
          const lo = at(spec.rail_min ?? spec.min), hi = at(spec.rail_max ?? spec.max);
          segs.push({ a: lo, b: hi, color: this._rgb("primary"), alpha: 0.55, hiddenAlpha: hAlpha, width: T("rail_px"), dashed: true });
          dots.push({ p: lo, size: T("point_px"), color: this._rgb("primary"), alpha: 0.9, hiddenAlpha: hAlpha, ring: true });
          dots.push({ p: hi, size: T("point_px"), color: this._rgb("primary"), alpha: 0.9, hiddenAlpha: hAlpha, ring: true });
        }
      }
      handles.push({ p: this._pts.get(body.at), size: T("handle_px"), color: this._rgb(picked ? "primary" : "current"), alpha: 0.95, hiddenAlpha: 0.95, ring: true });
    }

    const swap = (old, make, parent) => {
      if (old) { parent.remove(old); old.geometry.dispose(); }
      return make();
    };
    const g = this._group;
    const lineObj = (geo, mat, order) => { const m = new THREE.Mesh(geo, mat); m.renderOrder = order; m.frustumCulled = false; g.add(m); return m; };
    const ptObj = (geo, mat, order) => { const m = new THREE.Points(geo, mat); m.renderOrder = order; m.frustumCulled = false; g.add(m); return m; };
    // 먼저 들어온 숨은선이 스텐실 화소를 차지하므로 고른 부품·치수부터 그린다.
    segs.sort((a, b) => b.hiddenAlpha - a.hiddenAlpha);
    this._lineVis = swap(this._lineVis, () => lineObj(buildLineGeometry(THREE, segs), this._lineMat.visible, 1), g);
    this._lineHid = swap(this._lineHid, () => lineObj(this._lineVis.geometry, this._lineMat.hidden, 2), g);
    this._ptsVis = swap(this._ptsVis, () => ptObj(buildPointGeometry(THREE, dots), this._ptMat.visible, 1), g);
    this._ptsHid = swap(this._ptsHid, () => ptObj(buildPointGeometry(THREE, dots), this._ptMat.hidden, 2), g);
    this._handles = swap(this._handles, () => ptObj(buildPointGeometry(THREE, handles), this._ptMat.overlay, 3), g);
    this._lineHid.visible = this._ptsHid.visible = this._hiddenOn;
  }

  _themeChanged() {
    this._colors.clear(); // 장면 자료가 오기 전에 바뀐 색도 캐시에 남지 않게 먼저 비운다
    if (!this._data) { return; }
    for (const rec of this._meshes.values()) { rec.mat.color.copy(this._shapeColor(rec.sh)); }
    this._renderer.setClearColor(this._color("card"), 1);
    this._recalc();
  }

  // ---------------------------------------------------------------- 라벨
  _buildLabels() {
    this._labelsEl.replaceChildren();
    this._svg.replaceChildren();
    this._lbl = [];
    const d = this._data;
    const mk = (id, text, key, color, anchorFn, extra = {}) => {
      const el = document.createElement("div");
      const editable = this._editableKey(key);
      el.className = "lb" + (editable ? " edit" : "");
      el.style.color = `var(--${color})`;
      if (editable) { el.setAttribute("role", "button"); el.tabIndex = 0; el.dataset.key = key; }
      el.dataset.id = id;
      if (extra.item && extra.item.sub) { el.dataset.sub = extra.item.sub; }
      this._labelsEl.append(el);
      const line = document.createElementNS("http://www.w3.org/2000/svg", "line");
      line.style.display = "none";
      this._svg.append(line);
      const rec = { id, el, line, text, key, anchorFn, w: 0, h: 0, shown: "", dx: 0, dy: 0, ...extra };
      el.addEventListener("click", () => this._labelPressed(rec));
      el.addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); this._labelPressed(rec); } });
      this._lbl.push(rec);
    };
    for (const m of d.dims) {
      const ik = this._itemKey(m);
      mk(m.id, m.text, ik, ik ? "text" : "text-muted", () => {
        const a = refPos(this._pts, m.a), b = refPos(this._pts, m.b);
        return [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2, (a[2] + b[2]) / 2];
      }, { item: m });
    }
    for (const l of d.labels) { mk(l.id, l.text, this._itemKey(l), l.color, () => refPos(this._pts, l.anchor), { item: l }); }
  }

  _refreshLabelTexts() {
    const emph = this._emphKeys();
    const anyEmph = emph.size > 0;
    for (const r of this._lbl) {
      const txt = labelText(this._data, r.item, this._values);
      if (txt !== r.shown) {
        r.el.style.maxWidth = ""; r.el.style.maxHeight = ""; r.el.classList.remove("clip");
        r.el.textContent = txt; r.shown = txt; r.el.title = ""; r.w = r.el.offsetWidth; r.h = r.el.offsetHeight;
      }
      const dd = r.item.derived ? (this._data.derived || []).find((x) => x.id === r.item.derived) : null;
      r.el.dataset.unknown = dd && deriveOne(dd, this._values[dd.of]).value === null ? "1" : "";
      const hot = !!(r.key && emph.has(r.key));
      r.el.classList.toggle("hot", hot);
      r.el.classList.toggle("fade", anyEmph && !hot);
    }
  }

  _placeLabels() {
    const W = this._w, H = this._h;
    const items = [];
    for (const r of this._lbl) {
      const s = this._toScreen(r.anchorFn());
      r.vis = s.z < 1;
      r.el.hidden = !r.vis;
      if (!r.vis) { r.line.style.display = "none"; continue; }
      if (!r.w) { r.w = r.el.offsetWidth; r.h = r.el.offsetHeight; }
      items.push({ id: r.id, ax: s.x, ay: s.y, w: r.w, h: r.h, priority: r.el.classList.contains("hot") ? 3 : r.key ? 1 : 0, prev: r.placed ? { dx: r.dx, dy: r.dy } : undefined, rec: r });
    }
    const hp = T("handle_px");
    const obstacles = this._data.bodies.map((b) => { const s = this._toScreen(this._pts.get(b.at)); return { x: s.x - hp / 2, y: s.y - hp / 2, w: hp, h: hp }; });
    const out = layoutLabels(items, { w: W, h: H }, { gap: T("label_gap_px"), edge: T("label_edge_px"), leaderMin: T("leader_min_px"), obstacles });
    for (const it of items) {
      const o = out.get(it.id), r = it.rec;
      r.dx = o.dx; r.dy = o.dy; r.placed = true;
      if (o.shrunk) { r.el.classList.add("clip"); r.el.style.maxWidth = `${Math.floor(o.w)}px`; r.el.style.maxHeight = `${Math.floor(o.h)}px`; r.el.title = r.shown; }      // E7: 화면 칸보다 큰 라벨(폭·높이 모두 DOM 에 반영)
      else if (r.el.classList.contains("clip")) { r.el.classList.remove("clip"); r.el.style.maxWidth = ""; r.el.style.maxHeight = ""; r.el.title = ""; }
      r.el.dataset.overlap = o.overlap ? "1" : "";                                                                              // E6: 빈 자리가 없을 때 호출부가 표시한다
      r.el.style.zIndex = o.overlap ? String(1 + Math.round(it.priority)) : "";
      r.el.style.transform = `translate(${o.x.toFixed(1)}px, ${o.y.toFixed(1)}px)`;
      if (o.leader) {
        const cx = Math.min(Math.max(it.ax, o.x), o.x + o.w), cy = Math.min(Math.max(it.ay, o.y), o.y + o.h);
        r.line.setAttribute("x1", it.ax.toFixed(1)); r.line.setAttribute("y1", it.ay.toFixed(1));
        r.line.setAttribute("x2", cx.toFixed(1)); r.line.setAttribute("y2", cy.toFixed(1));
        r.line.style.display = "";
      } else { r.line.style.display = "none"; }
    }
  }

  _toScreen(p) {
    const v = new THREE.Vector3(p[0], p[1], p[2]).project(this._camera);
    return { x: (v.x * 0.5 + 0.5) * this._w, y: (-v.y * 0.5 + 0.5) * this._h, z: v.z };
  }

  // ---------------------------------------------------------------- 편집창
  _bodyOfKey(key) { return this._data.bodies.find((b) => bodyAxes(this._data, b).some((a) => a.key === key)) || null; }

  _anchorRectFor(clientX, clientY, half) {
    return { left: clientX - half, top: clientY - half, right: clientX + half, bottom: clientY + half, width: half * 2, height: half * 2, x: clientX - half, y: clientY - half };
  }

  /** 편집창 머리띠 부제: 무엇을 고치는지. 몸체의 subject 키가 있으면 '그 값의 위치', 없으면 누른 키의 값. */
  _subtitleFor(keys, body, key) {
    if (this._data.derived && this._data.derived.length && body) {                       // 질량 중심 좌표 장면: 기호 값(Lp1·Lp2·Ly·Lr)으로 알려 준다
      const dv = deriveAll(this._data, this._values);
      return this._data.derived.map((d) => {
        const r = dv[d.id];
        return r.value === null ? `${d.label} 미확정` : `${d.label} ${formatValue(d, r.value)} ${d.unit} ${r.side}`.trim();
      }).join(" · ");
    }
    const k = (body && body.subject) || key || keys[0];
    const sp = this._data.keys[k];
    if (!sp) { return ""; }
    const v = `${sp.label || k} ${formatValue(sp, this._values[k])} ${sp.unit || ""}`.trim();
    return body && body.subject ? `${v} 의 위치` : `${v} 의 값`;
  }

  _editableKey(key) { return !!this._data?.keys[key] && this._data.keys[key].readonly !== true; }
  _editableAxes(body) { return bodyAxes(this._data, body).filter((a) => this._editableKey(a.key)); }

  _labelPressed(rec) {
    if (!this._editableKey(rec.key)) { return; }
    const body = this._bodyOfKey(rec.key);
    this._sel = body;
    this.activeKey = rec.key;
    const keys = body ? this._editableAxes(body).map((a) => a.key) : [rec.key];
    this._emit("keyfocus", { key: rec.key, keys: [rec.key] });
    if (!rec.el.hasAttribute("tabindex")) { rec.el.setAttribute("tabindex", "-1"); }       // 닫을 때 포커스가 돌아올 곳
    this.openEditor(keys, { title: body ? body.label : undefined, subtitle: this._subtitleFor(keys, body, rec.key), anchorRect: rec.el.getBoundingClientRect(), returnTo: rec.el });
  }

  _bodyPressed(body, cx, cy) {
    const keys = this._editableAxes(body).map((a) => a.key);
    if (!keys.length) { return; }
    this._sel = body;
    this.activeKey = null;
    this._emit("keyfocus", { key: null, keys });
    const cv = this.renderRoot.querySelector("canvas");
    if (cv && !cv.hasAttribute("tabindex")) { cv.setAttribute("tabindex", "-1"); }
    this.openEditor(keys, { title: body.label, subtitle: this._subtitleFor(keys, body, null), anchorRect: this._anchorRectFor(cx, cy, T("handle_px") / 2), returnTo: cv });
  }

  _editorFor(keys, title) {
    const id = keys.join("|");
    let rec = this._editors.get(id);
    if (rec) { return rec; }
    const el = document.createElement("div");
    el.setAttribute("heading", title);
    el.style.display = "grid";
    el.style.gridTemplateColumns = "minmax(0, 1fr)";        // 칸이 편집창 폭을 넘지 않게
    el.style.gap = "var(--sp-4)";
    const nums = new Map();
    for (const k of keys) {
      const sp = this._data.keys[k];
      const n = document.createElement("md-number");
      n.setAttribute("key", k);
      n.setAttribute("data-editor", "");
      n.label = sp.label || k; n.unit = sp.unit; n.min = sp.min; n.max = sp.max; n.step = sp.step; n.decimals = sp.decimals; n.value = this._values[k];
      nums.set(k, n);
      el.append(n);
    }
    el.addEventListener("change", (e) => {
      const dt = e.detail;
      if (!dt || e.target.tagName !== "MD-NUMBER") { return; }
      e.stopPropagation();
      if (dt.valid) { this.setValue(dt.key, dt.value, { source: "editor" }); }
    });
    el.addEventListener("focusin", (e) => {
      const n = e.composedPath().find((x) => x.tagName === "MD-NUMBER");
      if (n && n.key !== this.activeKey) { this.activeKey = n.key; this._emit("keyfocus", { key: n.key, keys: [n.key] }); }
    });
    rec = { id, el, nums };
    this._editors.set(id, rec);
    this.renderRoot.querySelector(".stash").append(el);
    return rec;
  }

  _syncEditor(rec) {
    for (const [k, n] of rec.nums) { if (n.value !== this._values[k]) { n.value = this._values[k]; } }
  }

  _syncEditors() { for (const rec of this._editors.values()) { this._syncEditor(rec); } }

  _editorClosed() {
    if (!this._open) { return; }
    this._open = null;
    if (this._fallbackEl) { this._fallbackEl.hidden = true; }
    this._sel = null;
    this.activeKey = null;
    this._emit("keyfocus", { key: null, keys: [] });
    if (this._data) { this._recalc(); }
  }

  _emit(name, detail) { this.dispatchEvent(new CustomEvent(name, { detail, bubbles: true, composed: true })); }

  // ---------------------------------------------------------------- 누르기·끌기
  _pointer(e) {
    const r = this._stage.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  }

  /** 이 자리(stage 좌표)에서 눌릴 몸체. 고리(누르는 원) 안이 먼저, 없으면 면 — 면은 몸체마다 가장 가까운 면까지 거리를 비교해 앞 몸체를 고른다(배열 순서와 무관, 학술 E9). */
  _pickBody(x, y) {
    let best = null;
    const hit = T("hit_px");
    for (const body of this._data.bodies) {
      if (!this._editableAxes(body).length) { continue; }
      const s = this._toScreen(this._pts.get(body.at));
      const dist = Math.hypot(s.x - x, s.y - y);
      if (dist <= hit && (!best || dist < best.dist)) { best = { body, dist }; }
    }
    if (!best) {
      this._group.updateMatrixWorld(true);
      this._ray.setFromCamera(new THREE.Vector2((x / this._w) * 2 - 1, -(y / this._h) * 2 + 1), this._camera);
      for (const body of this._data.bodies) {
        if (!this._editableAxes(body).length) { continue; }
        const objs = body.shapes.flatMap((sid) => (this._meshes.get(sid) || { objs: [] }).objs);
        const hits = this._ray.intersectObjects(objs, false);
        if (hits.length && (!best || hits[0].distance < best.dist)) { best = { body, dist: hits[0].distance }; }
      }
    }
    return best ? best.body : null;
  }

  /** 검사용: 화면(client) 좌표에서 눌릴 몸체 id(없으면 null). */
  pickAt(clientX, clientY) {
    const r = this._stage.getBoundingClientRect();
    const b = this._pickBody(clientX - r.left, clientY - r.top);
    return b ? b.id : null;
  }

  _down(e) {
    if (!this._data || (e.pointerType === "mouse" && e.button !== 0)) { return; }
    if (this._drag) { this._finishDrag(false); this._controls.enabled = true; return; }      // 두 번째 손가락: 끌기 취소(값은 시작값으로), 화면 조작으로
    const p = this._pointer(e);
    const body = this._pickBody(p.x, p.y);
    if (!body) { return; }
    this._controls.enabled = false;
    e.target.setPointerCapture(e.pointerId);
    this._drag = { body, id: e.pointerId, sx: p.x, sy: p.y, cx: e.clientX, cy: e.clientY, mode: "pending", axes: this._editableAxes(body) };
  }

  _move(e) {
    const dr = this._drag;
    if (!dr) {
      if (e.pointerType === "mouse" && this._data) { const p = this._pointer(e); e.target.style.cursor = this._pickBody(p.x, p.y) ? "grab" : ""; }
      return;
    }
    if (e.pointerId !== dr.id) { return; }
    const p = this._pointer(e);
    if (dr.mode === "pending") {
      if (Math.hypot(p.x - dr.sx, p.y - dr.sy) < tok("touch-drag-slop")) { return; }      // 끌기 문턱(공용 토큰 touch.drag_slop)
      if (!this._startDrag(dr)) { return; }
    }
    if (dr.mode === "drag") { this._dragTo(dr, p); }
  }

  /** 포인터 광선 → 평면(점 P0, 법선 n)과의 교점. 광선이 평면과 거의 나란하면 null(토큰 scene.plane_min_cos). */
  _rayPlane(dr, x, y) {
    this._ray.setFromCamera(new THREE.Vector2((x / this._w) * 2 - 1, -(y / this._h) * 2 + 1), this._camera);
    const o = this._ray.ray.origin, R = this._ray.ray.direction;
    const c = dr.normal.dot(R);
    if (Math.abs(c) < T("plane_min_cos")) { return null; }
    return o.clone().addScaledVector(R, dr.normal.dot(dr.P0.clone().sub(o)) / c);
  }

  /** 평면 위의 점 X 를 두 키 축의 좌표 (a, b)로: X - P0 = a·dirA + b·dirB (축이 직각이 아니어도 풀린다). */
  _planeCoords(dr, X) {
    const w = X.clone().sub(dr.P0);
    return planeCoords([w.x, w.y, w.z], [dr.dirA.x, dr.dirA.y, dr.dirA.z], [dr.dirB.x, dr.dirB.y, dr.dirB.z]);      // 두 축이 거의 평행이면 null(학술 N4)
  }

  /** 끌기 시작. 축 선택을 손가락 방향으로 추측하지 않는다: 몸체에 drag.plane 이 있으면 그 두 키의 평면, 키가 하나면 그 축, 그 밖에는 끌기 없이 누르기만. */
  _startDrag(dr) {
    const d = this._data;
    const plane = dr.body.drag && dr.body.drag.plane;
    const P0 = new THREE.Vector3(...this._pts.get(dr.body.at));
    dr.P0 = P0;
    if (plane) {
      const A = dr.axes.find((a) => a.key === plane[0]), B = dr.axes.find((a) => a.key === plane[1]);
      if (!A || !B || !this._editableKey(A.key) || !this._editableKey(B.key)) { return false; }
      dr.dirA = new THREE.Vector3(...A.dir); dr.dirB = new THREE.Vector3(...B.dir);
      dr.normal = dr.dirA.clone().cross(dr.dirB).normalize();
      const X0 = this._rayPlane(dr, dr.sx, dr.sy);
      if (!X0) { return false; }                                               // 시선이 평면과 나란하다: 끌기를 시작하지 않는다
      dr.kind = "plane";
      dr.ab0 = this._planeCoords(dr, X0);
      if (!dr.ab0) { return false; }                                           // 두 축이 거의 나란해 좌표를 못 푼다(장면 검사가 거르지만 방어)
      dr.items = [{ ax: A, which: "a" }, { ax: B, which: "b" }];
    } else if (dr.axes.length === 1) {
      dr.kind = "axis";
      dr.axis = dr.axes[0];
      dr.t0 = this._axisParam(dr, dr.sx, dr.sy);
      if (dr.t0 === null) { return false; }                                    // 축이 시선과 나란하다
      dr.items = [{ ax: dr.axes[0], which: "t" }];
    } else {
      dr.mode = "tap";                                                         // 축이 여럿인데 정한 끌기 방식이 없다: 끌지 않고 누르기(편집창)만
      return false;
    }
    for (const it of dr.items) { it.spec = d.keys[it.ax.key]; it.start = this._values[it.ax.key]; it.last = it.start; }
    dr.mode = "drag";
    this._sel = dr.body;
    this.activeKey = dr.kind === "axis" ? dr.items[0].ax.key : null;
    this._emit("keyfocus", { key: this.activeKey, keys: dr.items.map((it) => it.ax.key) });
    this._emit("scenedragstart", { keys: dr.items.map((it) => it.ax.key) });             // 호스트가 시작 때의 상태(예: 안쪽/바깥)를 적어 두고 취소 때 되돌리게(학술 N2)
    return true;
  }

  /** 포인터 광선과 가장 가까운 축 위의 점의 매개변수(키 단위). 축이 시선과 나란하면 null. */
  _axisParam(dr, x, y) {
    this._ray.setFromCamera(new THREE.Vector2((x / this._w) * 2 - 1, -(y / this._h) * 2 + 1), this._camera);
    const D = new THREE.Vector3(...dr.axis.dir), R = this._ray.ray.direction, w0 = dr.P0.clone().sub(this._ray.ray.origin);
    const a = D.dot(D), b = D.dot(R), d = D.dot(w0), e = R.dot(w0);
    const den = a - b * b;
    return Math.abs(den) < 1e-9 ? null : (b * e - d) / den;
  }

  _dragTo(dr, p) {
    let ab = null;
    if (dr.kind === "plane") {
      const X = this._rayPlane(dr, p.x, p.y);
      if (!X) { return; }
      const c = this._planeCoords(dr, X);
      if (!c) { return; }
      ab ={ a: c.a - dr.ab0.a, b: c.b - dr.ab0.b };
    } else {
      const t = this._axisParam(dr, p.x, p.y);
      if (t === null) { return; }
      ab = { t: t - dr.t0 };
    }
    const changed = [];
    for (const it of dr.items) {
      const v = snap(it.spec, it.start + ab[it.which]);
      if (v === it.last) { continue; }
      it.last = v;
      this._values[it.ax.key] = v;
      changed.push(it);
    }
    if (!changed.length) { return; }
    this._afterValues();
    for (const it of changed) { this._emit("scenedrag", { key: it.ax.key, value: it.last }); }
  }

  _up(e) {
    const dr = this._drag;
    if (!dr || e.pointerId !== dr.id) { return; }
    const tapped = dr.mode !== "drag";
    const body = dr.body;
    this._finishDrag(true);
    if (tapped) { this._bodyPressed(body, e.clientX, e.clientY); }
  }

  _cancel(e) {
    if (this._drag && e.pointerId === this._drag.id) { this._finishDrag(false); }
  }

  /** 끌기 끝. commit=false(취소)면 바뀐 키를 시작값으로 되돌리고 키마다 scenedrag {cancelled:true} 로 알린다(change 는 없다) — 호스트 칸이 도식과 어긋나지 않게(학술 E1). */
  _finishDrag(commit) {
    const dr = this._drag;
    this._drag = null;
    this._controls.enabled = true;
    if (!dr) { return; }
    if (dr.mode === "drag") {
      const moved = dr.items.filter((it) => it.last !== it.start);
      if (commit) {
        for (const it of moved) { this._emit("change", { key: it.ax.key, value: it.last, source: "drag" }); }
      } else if (moved.length) {
        for (const it of moved) { this._values[it.ax.key] = it.start; it.last = it.start; }
        this._afterValues();
        for (const it of moved) { this._emit("scenedrag", { key: it.ax.key, value: it.start, cancelled: true }); }
      }
      if (!this._open) { this.activeKey = null; this._sel = null; this._emit("keyfocus", { key: null, keys: [] }); this._recalc(); }
    }
  }

  // ---------------------------------------------------------------- 카메라·그리기
  _fitDistance() {
    const vf = (this._camera.fov * Math.PI) / 180;
    const half = Math.min(vf / 2, Math.atan(Math.tan(vf / 2) * this._camera.aspect));
    return (this._R * T("fit_margin")) / Math.sin(half);
  }

  _flyTo(dir, dist, instant, center) {
    const tgt = center ? center.clone() : new THREE.Vector3(...this._data.camera.target);
    const from = { dir: this._camera.position.clone().sub(this._controls.target).normalize(), dist: this._camera.position.distanceTo(this._controls.target), tgt: this._controls.target.clone() };
    const finalize = () => {
      this._controls.target.copy(tgt);
      this._camera.position.copy(tgt).addScaledVector(dir, dist);
      this._controls.minDistance = this._R * T("min_dist");
      this._controls.maxDistance = Math.max(this._R * T("max_dist"), dist * 1.25);          // 폭이 좁고 키가 큰 칸(넓게 기본 배치 1366)에서는 맞춤 거리가 확대 한계보다 멀 수 있다 - 맞춤이 한계에 잘리지 않게 [사용자 2026-10-18 학술 권장]
      this._controls.update();
      this.requestRender();
    };
    const reduced = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (instant || reduced || !Number.isFinite(from.dist) || from.dist === 0) { this._anim = null; finalize(); return; }
    this._anim = { t0: performance.now(), ms: T("view_ms"), from, dir, dist, tgt, finalize };
    this._stepAnim();
  }

  _stepAnim() {
    const a = this._anim;
    if (!a) { return; }
    const k = Math.min(1, (performance.now() - a.t0) / a.ms);
    const e = k * k * (3 - 2 * k);
    const dir = a.from.dir.clone().lerp(a.dir, e).normalize();
    const dist = a.from.dist + (a.dist - a.from.dist) * e;
    const tgt = a.from.tgt.clone().lerp(a.tgt, e);
    this._controls.target.copy(tgt);
    this._camera.position.copy(tgt).addScaledVector(dir, dist);
    this._controls.update();
    this._renderNow();
    if (k < 1) { requestAnimationFrame(() => this._stepAnim()); } else { this._anim = null; a.finalize(); }
  }

  _resize() {
    if (!this._renderer || !this._stage) { return; }
    const w = Math.max(1, this._stage.clientWidth), h = Math.max(1, this._stage.clientHeight);
    this._w = w; this._h = h;
    this._renderer.setSize(w, h, false);
    this._renderer.setClearColor(this._color("card"), 1);
    this._camera.aspect = w / h;
    this._camera.updateProjectionMatrix();
    this._uni.uRes.value.set(w * this._pr, h * this._pr);
    if (this._data && !this._userMoved) { this.viewTo(this._view, { instant: true }); }
    this.requestRender();
  }

  requestRender() {
    if (this._raf || !this._renderer) { return; }
    this._raf = requestAnimationFrame(() => { this._raf = 0; this._renderNow(); });
  }

  _renderNow() {
    if (!this._renderer || !this._data) { return; }
    const t0 = performance.now();
    const cam = this._camera, tgt = this._controls.target;
    if (this._refreshBoxSizes()) { this._rebuildOverlays(); }        // 줌에 따라 화면 최소 크기에 걸리는 몸체 상자
    const dist = cam.position.distanceTo(tgt);
    cam.near = dist * T("near_ratio");
    cam.far = dist + this._R * T("far_extra");
    cam.updateProjectionMatrix();
    cam.updateMatrixWorld();
    if (this._lineVis) { updateLineGeometry(THREE, this._lineVis.geometry, cam, this._uni.uRes.value); }
    const off = new THREE.Vector3(0.4, 0.7, 0.2).applyQuaternion(cam.quaternion).multiplyScalar(dist);        // 카메라를 따라다니는 빛(시험판과 같은 방향)
    this._key.position.copy(cam.position).add(off);
    this._key.target.position.copy(tgt);
    this._renderer.render(this._scene3d, cam);
    this._placeLabels();
    if (this._sync) {                                    // 검사용: 그리기가 실제로 끝날 때까지 기다려 재서 GPU 시간까지 포함한다(한 픽셀 읽기로 동기화)
      const gl = this._renderer.getContext();
      gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, new Uint8Array(4));
    }
    this._frames.push(performance.now() - t0);
    if (this._frames.length > 3000) { this._frames.shift(); }
  }
}
define("md-scene", MdScene);

/** 물체 하나의 윤곽선 목록 [[a,b],...] - 숨은선 기법을 바꿔 끼우는 단일 자리(P = 기준 이름 → 좌표, boxSize = 화면 최소 크기 반영 상자 크기, n = 원 분할 수). */
function shapeOutlineSegments(sh, P, boxSize, n, pts, values) {
  if (sh.kind === "box") { return boxEdges(boxOf(pts, sh).c, boxSize); }
  if (sh.kind === "cylinder") { return cylinderEdges(P(sh.p0), P(sh.p1), radiusOf(sh, values), n); }
  return [];
}

/** 원기둥 윤곽: 양 끝 원(n 분할, 경로별 점선 누적) + 카메라 변화 때 갱신하는 접선 두 줄. */
function cylinderEdges(p0, p1, r, n) {
  const a = new THREE.Vector3(...p0), b = new THREE.Vector3(...p1);
  const ax = b.clone().sub(a);
  if (ax.length() < 1e-9) { return []; }
  ax.normalize();
  const u = new THREE.Vector3().crossVectors(ax, Math.abs(ax.y) < 0.9 ? new THREE.Vector3(0, 1, 0) : new THREE.Vector3(1, 0, 0)).normalize();
  const v = new THREE.Vector3().crossVectors(ax, u);
  const ring = (c, k) => c.clone().addScaledVector(u, Math.cos((2 * Math.PI * k) / n) * r).addScaledVector(v, Math.sin((2 * Math.PI * k) / n) * r);
  const arr = (q) => [q.x, q.y, q.z];
  const out = [];
  for (const c of [a, b]) {
    const path = {};
    for (let k = 0; k < n; k++) { out.push([arr(ring(c, k)), arr(ring(c, k + 1)), { path }]); }
  }
  for (let side = 0; side < 2; side++) { out.push([p0, p1, { silhouette: { p0, p1, r, side } }]); }
  return out;
}

/** 상자 모서리 12개. */
function boxEdges(c, s) {
  const h = [s[0] / 2, s[1] / 2, s[2] / 2];
  const v = (i, j, k) => [c[0] + (i ? h[0] : -h[0]), c[1] + (j ? h[1] : -h[1]), c[2] + (k ? h[2] : -h[2])];
  const out = [];
  for (const j of [0, 1]) { for (const k of [0, 1]) { out.push([v(0, j, k), v(1, j, k)]); } }
  for (const i of [0, 1]) { for (const k of [0, 1]) { out.push([v(i, 0, k), v(i, 1, k)]); } }
  for (const i of [0, 1]) { for (const j of [0, 1]) { out.push([v(i, j, 0), v(i, j, 1)]); } }
  return out;
}
