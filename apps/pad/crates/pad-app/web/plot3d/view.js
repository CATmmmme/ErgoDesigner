// 3D 곡면·산점 그리기(three 동봉본). create(host, spec) → {update(spec), dispose()}.
// 자료 좌표 → 한 변 1 인 상자(-0.5..0.5)로 메시 scale·position 만 맞춘다(법선은 three 의 normalMatrix 가 바로잡음).
// 쓰는 법은 scene/md-scene.js 와 같다: WebGLRenderer + OrbitControls, 치울 때 dispose + forceContextLoss.
import { THREE, OrbitControls } from "../vendor/three/three-bundle.js";
import { prepare } from "./model.js";

const cssVar = (el, name, fallback) => getComputedStyle(el).getPropertyValue(name).trim() || fallback;

function labelSprite(text, color) {
  const c = document.createElement("canvas"), g = c.getContext("2d");
  const font = "48px sans-serif";
  g.font = font;
  c.width = Math.ceil(g.measureText(text).width) + 8; c.height = 64;
  g.font = font; g.fillStyle = color; g.textBaseline = "middle"; g.fillText(text, 4, 32);
  const tex = new THREE.CanvasTexture(c);
  const sp = new THREE.Sprite(new THREE.SpriteMaterial({ map: tex, depthTest: false, transparent: true }));
  sp.scale.set(0.09 * c.width / c.height * 1.0, 0.09, 1);
  sp.renderOrder = 10;
  return sp;
}

export function create(host, spec) {
  const canvas = document.createElement("canvas");
  canvas.style.cssText = "display:block;inline-size:100%;block-size:100%";
  host.appendChild(canvas);
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true });
  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(40, 1, 0.1, 100);
  camera.up.set(0, 0, 1);
  camera.position.set(1.6, -1.9, 1.3);
  const controls = new OrbitControls(camera, canvas);
  scene.add(new THREE.AmbientLight(0xffffff, 0.8));
  const key = new THREE.DirectionalLight(0xffffff, 1.4);
  key.position.set(1, -1, 2);
  scene.add(key);
  let content = null, disposed = false, first = true, lastSpec = spec;

  const render = () => { if (!disposed) renderer.render(scene, camera); };
  controls.addEventListener("change", render);
  const resize = () => {
    const w = host.clientWidth || 480, h = host.clientHeight || 360;
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(w, h, false);
    camera.aspect = w / h; camera.updateProjectionMatrix();
    render();
  };
  const ro = new ResizeObserver(resize); ro.observe(host);

  function clear() {
    if (!content) return;
    scene.remove(content);
    content.traverse((o) => { o.geometry?.dispose(); if (o.material) { o.material.map?.dispose(); o.material.dispose(); } });
    content = null;
  }

  function update(next) {
    if (disposed) return;
    lastSpec = next;
    clear();
    const model = prepare(next), ax = model.axes;
    const fg = cssVar(host, "--text", "#222"), muted = cssVar(host, "--text-muted", "#666");
    content = new THREE.Group();
    const lo = ["x", "y", "z"].map((a) => ax[a].min), span = ["x", "y", "z"].map((a) => ax[a].max - ax[a].min);
    const data = new THREE.Group(); // 자료 좌표 → 상자
    data.scale.set(1 / span[0], 1 / span[1], 1 / span[2]);
    data.position.set(-lo[0] / span[0] - 0.5, -lo[1] / span[1] - 0.5, -lo[2] / span[2] - 0.5);
    const attr = (arr) => new THREE.BufferAttribute(arr, 3);
    if (model.surface?.indices.length) {
      const s = model.surface, g = new THREE.BufferGeometry();
      g.setAttribute("position", attr(s.positions)); g.setAttribute("normal", attr(s.normals)); g.setAttribute("color", attr(s.colors));
      g.setIndex(new THREE.BufferAttribute(s.indices, 1));
      data.add(new THREE.Mesh(g, new THREE.MeshLambertMaterial({ vertexColors: true, side: THREE.DoubleSide, polygonOffset: true, polygonOffsetFactor: 1, polygonOffsetUnits: 1 })));
      const lg = new THREE.BufferGeometry();
      lg.setAttribute("position", attr(s.gridLines));
      data.add(new THREE.LineSegments(lg, new THREE.LineBasicMaterial({ color: muted, transparent: true, opacity: 0.35 })));
    }
    if (model.scatter?.count) {
      const p = model.scatter, g = new THREE.BufferGeometry();
      g.setAttribute("position", attr(p.positions)); g.setAttribute("color", attr(p.colors));
      data.add(new THREE.Points(g, new THREE.PointsMaterial({ size: 6, sizeAttenuation: false, vertexColors: true })));
    }
    content.add(data);
    // 축 상자(모서리 12개)
    const box = new THREE.LineSegments(new THREE.EdgesGeometry(new THREE.BoxGeometry(1, 1, 1)), new THREE.LineBasicMaterial({ color: muted }));
    content.add(box);
    // 눈금 글: x 는 앞 아래 모서리, y 는 오른쪽 아래 모서리, z 는 앞 왼쪽 세로 모서리 바깥
    const at = (a, v) => (v - ax[a].min) / (ax[a].max - ax[a].min) - 0.5;
    const off = 0.07;
    for (const t of ax.x.ticks) { const s = labelSprite(t.label, muted); s.position.set(at("x", t.v), -0.5 - off, -0.5 - off); content.add(s); }
    for (const t of ax.y.ticks) { const s = labelSprite(t.label, muted); s.position.set(0.5 + off, at("y", t.v), -0.5 - off); content.add(s); }
    for (const t of ax.z.ticks) { const s = labelSprite(t.label, muted); s.position.set(-0.5 - off, -0.5 - off, at("z", t.v)); content.add(s); }
    for (const [a, pos] of [["x", [0, -0.5 - 3 * off, -0.5 - off]], ["y", [0.5 + 3 * off, 0, -0.5 - off]], ["z", [-0.5 - 3 * off, -0.5 - 3 * off, 0.5 + off]]]) {
      const s = labelSprite(a, fg); s.position.set(...pos); content.add(s);
    }
    scene.add(content);
    if (first) { first = false; resize(); } else render();
  }

  // 테마(data-theme)가 바뀌면 눈금·축 글 색을 다시 읽어 그린다(scene/md-scene.js 가 같은 속성을 지켜보는 것과 같은 길, R0662). 브라우저 밖 시험에는 MutationObserver 가 없다.
  const themeObs = typeof MutationObserver === "function" ? new MutationObserver(() => update(lastSpec)) : null;
  themeObs?.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });

  function dispose() {
    if (disposed) return;
    themeObs?.disconnect();
    ro.disconnect();
    controls.dispose();
    clear();
    disposed = true;
    renderer.dispose();
    renderer.forceContextLoss();
    canvas.remove();
  }

  update(spec);
  return { update, dispose, canvas };
}
