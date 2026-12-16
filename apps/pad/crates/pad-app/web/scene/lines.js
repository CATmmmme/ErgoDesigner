// 원본: OdysseySelector 2973f202 webapp/scene/lines.js — 내용 그대로
// 굵은 선·점 그리기(three.js 는 선 굵기를 못 바꾸므로 화면 px 굵기 띠를 직접 만든다) — 보이는 부분은 실선, 물체 뒤로 가려진
// 부분은 같은 선을 깊이 비교만 반대로(GreaterDepth) 다시 그려 흐린 점선으로 보인다("숨은선"). 색·굵기·점선 모양은 모두 인자로 받는다.
// 가려짐 판정은 GPU 깊이 판으로 하므로 면(메시)을 먼저 그려 깊이를 채운 뒤 이 선들을 그린다(renderOrder).

const LINE_VERT = `
attribute vec3 aEnd;
attribute float aSide;
attribute float aTip;
attribute float aWidth;
attribute vec4 aColor;     // rgb + 보이는 부분 불투명도
attribute vec2 aFlags;     // x: 보이는 부분도 점선(1) / y: 가려진 부분 불투명도
attribute vec2 aDistance;  // 연결 경로의 시작·끝 누적 화면 거리
uniform vec2 uRes;         // 그림판 크기(물리 px)
uniform float uBias;       // 뷰 거리 대비 당김 비율(기존 depth_bias 토큰)
uniform float uHidden;     // 1 = 가려진 부분을 그리는 판
uniform float uPR;
varying vec4 vColor;
varying float vAlong;
varying float vDash;
varying float vClipW;
void main() {
  vec4 ms = modelViewMatrix * vec4(position, 1.0);
  vec4 me = modelViewMatrix * vec4(aEnd, 1.0);
  ms.xyz *= (1.0 - uBias);
  me.xyz *= (1.0 - uBias);
  vec4 cs = projectionMatrix * ms;
  vec4 ce = projectionMatrix * me;
  vec2 ps = cs.xy / cs.w * 0.5 * uRes;
  vec2 pe = ce.xy / ce.w * 0.5 * uRes;
  vec2 d = pe - ps;
  float len = length(d);
  vec2 dir = len > 1e-4 ? d / len : vec2(1.0, 0.0);
  vec2 n = vec2(-dir.y, dir.x);
  vec4 c = aTip > 0.5 ? ce : cs;
  vec2 pc = c.xy / c.w * 0.5 * uRes;
  float hw = aWidth * uPR * 0.5;
  float sgn = aTip > 0.5 ? 1.0 : -1.0;
  pc += n * aSide * hw + dir * sgn * hw;
  // w 를 곱해 넘긴 뒤 나누면 원근 보간에서도 화면 거리가 선형이다.
  vAlong = ((aTip > 0.5 ? aDistance.y : aDistance.x) + sgn * hw) * c.w;
  vClipW = c.w;
  gl_Position = vec4(pc / (0.5 * uRes) * c.w, c.z, c.w);
  vColor = vec4(aColor.rgb, uHidden > 0.5 ? aFlags.y : aColor.a);
  if (len <= 1e-4) vColor.a = 0.0;  // 축 방향 시점의 퇴화 생성선을 작은 사각형으로 남기지 않는다
  vDash = uHidden > 0.5 ? 1.0 : aFlags.x;
}`;

const LINE_FRAG = `
uniform vec2 uDash;        // 점선 (그리는 길이, 비우는 길이) 물리 px
varying vec4 vColor;
varying float vAlong;
varying float vDash;
varying float vClipW;
void main() {
  if (vColor.a <= 0.001) discard;
  if (vDash > 0.5 && mod(vAlong / vClipW, uDash.x + uDash.y) > uDash.x) discard;
  gl_FragColor = vec4(vColor.rgb, vColor.a);
  #include <colorspace_fragment>
}`;

const POINT_VERT = `
attribute float aSize;     // 지름(css px)
attribute vec4 aColor;
attribute vec2 aKind;      // x: 0 채운 원 / 1 고리, y: 가려진 부분 불투명도
uniform float uPR;
uniform float uBias;
uniform float uHidden;
varying vec4 vColor;
varying float vKind;
void main() {
  vec4 mv = modelViewMatrix * vec4(position, 1.0);
  mv.xyz *= (1.0 - uBias);
  gl_Position = projectionMatrix * mv;
  gl_PointSize = aSize * uPR;
  vColor = vec4(aColor.rgb, uHidden > 0.5 ? aKind.y : aColor.a);
  vKind = aKind.x;
}`;

const POINT_FRAG = `
uniform float uRing;       // 고리 두께(지름 대비 비율)
uniform float uHidden;
varying vec4 vColor;
varying float vKind;
void main() {
  if (vColor.a <= 0.001) discard;
  float r = length(gl_PointCoord - vec2(0.5)) * 2.0;
  if (r > 1.0) discard;
  float inner = 1.0 - uRing;
  if ((vKind > 0.5 || uHidden > 0.5) && r < inner) discard;      // 고리(가려진 부분은 늘 고리)
  gl_FragColor = vec4(vColor.rgb, vColor.a);
  #include <colorspace_fragment>
}`;

/** 선 재질 두 벌: visible(보이는 부분), hidden(가려진 부분). */
export function makeLineMaterials(THREE, uniforms) {
  const base = {
    vertexShader: LINE_VERT, fragmentShader: LINE_FRAG, transparent: true, depthWrite: false, side: THREE.DoubleSide,
  };
  const mk = (hidden) => new THREE.ShaderMaterial({
    ...base,
    uniforms: { ...uniforms, uHidden: { value: hidden ? 1 : 0 } },
    depthTest: true,
    depthFunc: hidden ? THREE.GreaterDepth : THREE.LessEqualDepth,
    stencilWrite: hidden,
    stencilRef: 1,
    stencilFunc: THREE.NotEqualStencilFunc,
    stencilFail: THREE.KeepStencilOp,
    stencilZFail: THREE.KeepStencilOp,
    stencilZPass: THREE.ReplaceStencilOp,
  });
  return { visible: mk(false), hidden: mk(true) };
}

/** 점 재질: depth=false 면 깊이와 상관없이 늘 위에 그린다(누르는 고리). */
export function makePointMaterials(THREE, uniforms, ringRatio) {
  const mk = (hidden, depth) => new THREE.ShaderMaterial({
    vertexShader: POINT_VERT, fragmentShader: POINT_FRAG, transparent: true, depthWrite: false,
    uniforms: { ...uniforms, uHidden: { value: hidden ? 1 : 0 }, uRing: { value: ringRatio } },
    depthTest: depth,
    depthFunc: hidden ? THREE.GreaterDepth : THREE.LessEqualDepth,
    stencilWrite: hidden,
    stencilRef: 1,
    stencilFunc: THREE.NotEqualStencilFunc,
    stencilFail: THREE.KeepStencilOp,
    stencilZFail: THREE.KeepStencilOp,
    stencilZPass: THREE.ReplaceStencilOp,
  });
  return { visible: mk(false, true), hidden: mk(true, true), overlay: mk(false, false) };
}

/**
 * 선분 목록 → BufferGeometry. seg = { a:[x,y,z], b:[x,y,z], color:[r,g,b](선형), alpha, hiddenAlpha, width(css px), dashed, path?, silhouette? }
 * 한 선분 = 사각형 하나(꼭짓점 4).
 */
export function buildLineGeometry(THREE, segs) {
  const n = segs.length;
  const pos = new Float32Array(n * 12), end = new Float32Array(n * 12), side = new Float32Array(n * 4), tip = new Float32Array(n * 4);
  const width = new Float32Array(n * 4), col = new Float32Array(n * 16), flags = new Float32Array(n * 8);
  const idx = new Uint32Array(n * 6);
  const distance = new Float32Array(n * 8);
  const corners = [[0, -1], [0, 1], [1, -1], [1, 1]];       // [끝(0 시작·1 끝), 옆(-1·+1)]
  segs.forEach((s, i) => {
    for (let k = 0; k < 4; k++) {
      const v = i * 4 + k;
      pos.set(s.a, v * 3); end.set(s.b, v * 3);
      tip[v] = corners[k][0]; side[v] = corners[k][1]; width[v] = s.width;
      col.set([s.color[0], s.color[1], s.color[2], s.alpha], v * 4);
      flags[v * 2] = s.dashed ? 1 : 0; flags[v * 2 + 1] = s.hiddenAlpha;
    }
    const b = i * 4;
    idx.set([b, b + 1, b + 2, b + 2, b + 1, b + 3], i * 6);
  });
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
  g.setAttribute("aEnd", new THREE.BufferAttribute(end, 3));
  g.setAttribute("aSide", new THREE.BufferAttribute(side, 1));
  g.setAttribute("aTip", new THREE.BufferAttribute(tip, 1));
  g.setAttribute("aWidth", new THREE.BufferAttribute(width, 1));
  g.setAttribute("aColor", new THREE.BufferAttribute(col, 4));
  g.setAttribute("aFlags", new THREE.BufferAttribute(flags, 2));
  g.setAttribute("aDistance", new THREE.BufferAttribute(distance, 2));
  g.userData.lineSegments = segs;
  g.setIndex(new THREE.BufferAttribute(idx, 1));
  g.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 1e9);       // 화면에서 늘 그린다(꼭짓점 위치가 옆으로 벌어지므로 자르기 끔)
  return g;
}

/** 원통 단면에서 (시점-접점)·법선=0 인 두 생성선. 직교 시점은 광선 방향을 받는다. */
export function cylinderSilhouette(p0, p1, r, cameraPosition, viewDirection = null) {
  const sub = (a, b) => a.map((x, i) => x - b[i]);
  const dot = (a, b) => a.reduce((s, x, i) => s + x * b[i], 0);
  const axis = sub(p1, p0), length = Math.hypot(...axis);
  if (length < 1e-9 || r <= 0) { return []; }
  const ax = axis.map((x) => x / length);
  const eye = viewDirection ? viewDirection.map((x) => -x) : sub(cameraPosition, p0);
  const axial = dot(eye, ax), w = eye.map((x, i) => x - axial * ax[i]), d = Math.hypot(...w);
  if (d < 1e-9 || (!viewDirection && d <= r)) { return []; }
  const u = w.map((x) => x / d);
  const v = [ax[1] * u[2] - ax[2] * u[1], ax[2] * u[0] - ax[0] * u[2], ax[0] * u[1] - ax[1] * u[0]];
  const c = viewDirection ? 0 : r / d, s = Math.sqrt(Math.max(0, 1 - c * c));
  return [-1, 1].map((side) => {
    const off = u.map((x, i) => r * (c * x + side * s * v[i]));
    return [p0.map((x, i) => x + off[i]), p1.map((x, i) => x + off[i])];
  });
}

/** 카메라·크기가 달라졌을 때 기존 버퍼만 갱신한다. 경로마다 화면 길이를 정확히 누적한다. */
export function updateLineGeometry(THREE, g, camera, res) {
  const segs = g.userData.lineSegments;
  if (!segs) { return; }
  const state = [...camera.matrixWorld.elements, ...camera.projectionMatrix.elements, res.x, res.y];
  if (g.userData.lineView?.every((v, i) => v === state[i])) { return; }
  g.userData.lineView = state;
  const pos = g.getAttribute("position"), end = g.getAttribute("aEnd"), distance = g.getAttribute("aDistance");
  const a = new THREE.Vector3(), b = new THREE.Vector3(), eye = new THREE.Vector3(), dir = new THREE.Vector3();
  camera.getWorldPosition(eye);
  if (camera.isOrthographicCamera) { camera.getWorldDirection(dir); }
  const paths = new Map();
  segs.forEach((seg, i) => {
    let p0 = seg.a, p1 = seg.b;
    if (seg.silhouette) {
      const cy = seg.silhouette;
      const pair = cylinderSilhouette(cy.p0, cy.p1, cy.r, eye.toArray(), camera.isOrthographicCamera ? dir.toArray() : null)[cy.side];
      // 축 방향·원통 안에서는 생성선을 퇴화시켜 끝 원만 남긴다.
      [p0, p1] = pair || [cy.p0, cy.p0];
      for (let k = 0; k < 4; k++) { pos.setXYZ(i * 4 + k, ...p0); end.setXYZ(i * 4 + k, ...p1); }
    }
    a.set(...p0).project(camera); b.set(...p1).project(camera);
    const len = Math.hypot((b.x - a.x) * res.x / 2, (b.y - a.y) * res.y / 2);
    const start = seg.path === undefined ? 0 : (paths.get(seg.path) || 0);
    const finish = start + (Number.isFinite(len) ? len : 0);
    for (let k = 0; k < 4; k++) { distance.setXY(i * 4 + k, start, finish); }
    if (seg.path !== undefined) { paths.set(seg.path, finish); }
  });
  pos.needsUpdate = end.needsUpdate = distance.needsUpdate = true;
}

/** 점 목록 → Points 지오메트리. pt = { p:[x,y,z], size(css px), color:[r,g,b], alpha, hiddenAlpha, ring } */
export function buildPointGeometry(THREE, pts) {
  const n = pts.length;
  const pos = new Float32Array(n * 3), size = new Float32Array(n), col = new Float32Array(n * 4), kind = new Float32Array(n * 2);
  pts.forEach((q, i) => {
    pos.set(q.p, i * 3); size[i] = q.size;
    col.set([q.color[0], q.color[1], q.color[2], q.alpha], i * 4);
    kind[i * 2] = q.ring ? 1 : 0; kind[i * 2 + 1] = q.hiddenAlpha;
  });
  const g = new THREE.BufferGeometry();
  g.setAttribute("position", new THREE.BufferAttribute(pos, 3));
  g.setAttribute("aSize", new THREE.BufferAttribute(size, 1));
  g.setAttribute("aColor", new THREE.BufferAttribute(col, 4));
  g.setAttribute("aKind", new THREE.BufferAttribute(kind, 2));
  g.boundingSphere = new THREE.Sphere(new THREE.Vector3(), 1e9);
  return g;
}
