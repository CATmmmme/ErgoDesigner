// 셀렉터 등각 도식(selector_iso.js) 시험: 알아보는 부품(고리 쌍→기둥·같은 중심 원→공·원통이 뚫는 상자·레일), 보기 방향, 예외·넘침 없음.
// 장면 자료는 tests/fixtures/scene 의 것과 이 파일의 작은 합성 장면. `SELECTOR_ROOT=<셀렉터 저장소>` 를 주면 tools/ 아래 모든 장면도 한 번씩 그려 본다.
// 실행: node --test crates/pad-app/tests/selector_iso.test.js
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const { pathToFileURL } = require("node:url");
const iso = require(path.join(__dirname, "../web/regions/selector_iso.js"));
const mf = require(path.join(__dirname, "../web/regions/mechanism_figure.js"));

const VIEW = { azimuth: 53, elevation: 31 };
let corePromise;
const loadCore = () => (corePromise ||= import(pathToFileURL(path.join(__dirname, "../web/scene/core.js")).href));
const scene = (extra) => ({ schema: "mdscene/1", keys: {}, derived: [], points: [], shapes: [], dims: [], labels: [], camera: { target: [0, 0, 0], radius: 100, views: { iso: [0.75, -1, 0.7], front: [0, -1, 0], side: [1, 0, 0], top: [0, -0.001, 1] } }, ...extra });
const ring = (id, cx, r, n = 16) => Array.from({ length: n }, (_, i) => ({ id: `${id}_${i}`, at: [cx, r * Math.cos((2 * Math.PI * i) / n), r * Math.sin((2 * Math.PI * i) / n)] }));
const loopLines = (id, n = 16) => Array.from({ length: n }, (_, i) => ({ id: `${id}_edge_${i}`, kind: "line", p0: `${id}_${i}`, p1: `${id}_${(i + 1) % n}`, color: "primary", style: "solid" }));

function problems(r, width) {
  const bad = [];
  if (/NaN|undefined|Infinity/.test(r.svg)) bad.push("글자열에 NaN·undefined·Infinity");
  const b = mf.boundsOf(r.svg);
  if (r.svg && (b.x0 < -2 || b.y0 < -2 || b.x1 > width + 2 || b.y1 > r.h + 2)) bad.push(`카드 밖으로 넘침 ${JSON.stringify(b)} / ${width}x${r.h}`);
  return bad;
}

test("알아보기: 고리 쌍은 기둥, 같은 중심 원 셋은 공, 쌍이 아닌 선은 선 묶음", async () => {
  const core = await loadCore();
  const sc = scene({
    points: [...ring("a", 0, 20), ...ring("b", 30, 20), { id: "c0", at: [15, 0, 0] }, { id: "c1", at: [15, 30, 0] }],
    shapes: [...loopLines("a"), ...loopLines("b"), ...Array.from({ length: 4 }, (_, i) => ({ id: `ax_${i * 4}`, kind: "line", p0: `a_${i * 4}`, p1: `b_${i * 4}`, color: "primary", style: "solid" })), { id: "free", kind: "line", p0: "c0", p1: "c1", color: "text-muted", style: "solid" }],
  });
  const m = iso.build(core, sc, core.valuesOf(sc));
  assert.deepEqual(m.items.map((i) => i.type).sort(), ["prism", "wire"]);
  const prism = m.items.find((i) => i.type === "prism");
  assert.equal(prism.circle, true);
  assert.ok(Math.abs(prism.r - 20) < 1e-6 && Math.abs(prism.h - 30) < 1e-6);

  const ball = scene({
    points: [{ id: "o", at: [0, 0, 0] }, ...ring("x", 0, 5).map((p) => ({ ...p })), ...Array.from({ length: 16 }, (_, i) => ({ id: `y_${i}`, at: [5 * Math.cos((2 * Math.PI * i) / 16), 0, 5 * Math.sin((2 * Math.PI * i) / 16)] }))],
    shapes: [...loopLines("x"), ...loopLines("y")],
  });
  const m2 = iso.build(core, ball, core.valuesOf(ball));
  assert.deepEqual(m2.items.map((i) => i.type), ["ball"]);
});

test("알아보기: 원통이 뚫고 지나는 상자는 원통을 둘로 쪼개고 상자에 구멍 표지, 블록 곁 레일 선은 레일 부품", async () => {
  const core = await loadCore();
  const sc = scene({
    points: [{ id: "s0", at: [-100, 0, 0] }, { id: "s1", at: [100, 0, 0] }, { id: "bx", at: [0, 0, 0] }, { id: "r0", at: [-80, 0, -10] }, { id: "r1", at: [80, 0, -10] }],
    shapes: [
      { id: "shaft", kind: "cylinder", p0: "s0", p1: "s1", radius: 5, color: "text" },
      { id: "housing", kind: "box", center: "bx", size: [20, 40, 40], color: "primary" },
    ],
  });
  const m = iso.build(core, sc, core.valuesOf(sc));
  assert.equal(m.items.filter((i) => i.type === "cyl").length, 2, "상자 양쪽 두 토막");
  assert.equal(m.items.find((i) => i.type === "box").bore.length, 1);
  const lm = scene({
    points: [{ id: "o", at: [0, 0, 0] }, { id: "r0", at: [-60, 0, -12] }, { id: "r1", at: [60, 0, -12] }],
    shapes: [{ id: "rail", kind: "line", p0: "r0", p1: "r1", color: "text-muted", style: "solid" }, { id: "block1", kind: "box", center: "o", size: [50, 34, 14], color: "primary", tone: "soft" }],
  });
  const m2 = iso.build(core, lm, core.valuesOf(lm));
  assert.deepEqual(m2.items.map((i) => i.type).sort(), ["box", "rail"]);
  assert.equal(m2.items.find((i) => i.type === "box").role, "lmblock");
});

test("그리기: 카메라 방향(장면 좌표)이 kit 방위·고도로 — 정면은 고도 낮게, 윗면은 높게, y 를 뒤집어 좌우가 거울이 안 된다", () => {
  const f = iso.angles([0, -1, 0]), t = iso.angles([0, -0.001, 1]), i = iso.angles([0.75, -1, 0.7]);
  assert.ok(f.elevation <= 4.01 && t.elevation >= 87 && i.elevation > 25 && i.elevation < 40);
  assert.ok(Math.abs(f.azimuth - 90) < 1e-9, "정면 = 눈이 -y 에 있다(kit 은 y 가 거울이라 +90°)");
  assert.ok(i.azimuth > 0 && i.azimuth < 90);
});

test("그리기: 정지 장면 둘(견본)을 네 방향·두 폭으로 그려도 넘침·NaN 없음, 값을 바꾸면 그림이 달라진다", async () => {
  const core = await loadCore();
  for (const name of ["demo_slide.json", "demo_rod.json"]) {
    const sc = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures/scene", name), "utf8"));
    for (const width of [340, 520]) {
      for (const dir of Object.values(sc.camera.views)) {
        const r = iso.render(core, sc, core.valuesOf(sc), iso.angles(dir), width);
        assert.ok(r.svg.length > 200, name);
        assert.deepEqual(problems(r, width), [], `${name} ${width} ${dir}`);
      }
    }
    const key = Object.keys(sc.keys)[0];
    if (key) {
      const spec = sc.keys[key], a = iso.render(core, sc, core.valuesOf(sc), VIEW, 480).svg;
      const b = iso.render(core, sc, core.valuesOf(sc, { [key]: spec.value + (spec.step || 1) * 5 }), VIEW, 480).svg;
      assert.notEqual(a, b, `${name} 값이 바뀌면 도식이 따라 움직임`);
    }
  }
});

test("카드: 보기 단추는 장면의 views 만큼, 끌기·방향키가 방위를 돌리고 destroy 가 듣개·타이머를 놓는다", async () => {
  const core = await loadCore();
  const mk = (tag) => ({ tag, children: [], attrs: {}, listeners: {}, className: "", textContent: "", innerHTML: "", append(...k) { this.children.push(...k); }, remove() {}, setAttribute(k, v) { this.attrs[k] = String(v); }, getAttribute(k) { return this.attrs[k]; }, addEventListener(t, f) { this.listeners[t] = f; }, click() { this.listeners.click(); } });
  const doc = { createElement: mk };
  const sc = scene({ points: [{ id: "o", at: [0, 0, 0] }], shapes: [{ id: "bx", kind: "box", center: "o", size: [10, 10, 10], color: "primary" }] });
  const m = iso.mount(doc, core, sc, { width: 400, rasterize: async () => null });
  const all = []; const walk = (n) => (all.push(n), n.children.forEach(walk)); walk(m.node);
  const buttons = all.filter((n) => n.tag === "button");
  assert.deepEqual(buttons.map((b) => b.textContent), ["등각", "정면", "옆면", "윗면"]);
  assert.equal(buttons[0].attrs["aria-pressed"], "true");
  const svg = all.find((n) => n.tag === "svg");
  const before = svg.innerHTML;
  buttons[1].click();
  assert.equal(buttons[1].attrs["aria-pressed"], "true", "정면 단추가 눌린 상태");
  assert.notEqual(svg.innerHTML, before);
  svg.listeners.keydown({ key: "ArrowRight", preventDefault() {} });
  assert.equal(buttons.every((b) => b.attrs["aria-pressed"] === "false"), true, "돌리면 정해진 보기가 아니다");
  m.destroy();
});

const SELECTOR_SCENES = path.join(process.env.SELECTOR_ROOT || "", "webapp/scene/tools");
// 아래 시험은 옛 도구의 장면이 든 셀렉터 체크아웃에서만 뜻이 있다. 지금 선정기에는 그 장면이 없어(R0768) 폴더만 보지 않고 장면 파일이 있는지 본다.
const haveScenes = !!process.env.SELECTOR_ROOT && fs.existsSync(SELECTOR_SCENES) && fs.readdirSync(SELECTOR_SCENES, { recursive: true }).some((f) => f.endsWith(".json"));
const noScenes = !haveScenes && "SELECTOR_ROOT 에 옛 도구의 장면이 없다";
test("나머지 장면 종류 전부: 셀렉터 저장소의 tools/ 아래 모든 장면을 등각으로 그려도 예외·넘침·NaN 이 없다", { skip: noScenes }, async () => {
  const core = await loadCore();
  const files = [];
  const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).forEach((e) => (e.isDirectory() ? walk(path.join(d, e.name)) : e.name.endsWith(".json") && files.push(path.join(d, e.name))));
  walk(SELECTOR_SCENES);
  assert.ok(files.length > 100, `장면 ${files.length}개`);
  const bad = [];
  let slowest = 0;
  for (const f of files) {
    const sc = JSON.parse(fs.readFileSync(f, "utf8"));
    for (const width of [340, 520]) {
      try {
        const t0 = performance.now();
        const r = iso.render(core, sc, core.valuesOf(sc), iso.angles(sc.camera.views.iso), width);
        slowest = Math.max(slowest, performance.now() - t0);
        const p = problems(r, width);
        if (!r.svg) p.push("빈 그림");
        if (p.length) bad.push(`${path.relative(SELECTOR_SCENES, f)} ${width}: ${p.join("; ")}`);
      } catch (e) { bad.push(`${path.relative(SELECTOR_SCENES, f)} ${width}: 예외 ${e.message}`); }
    }
  }
  console.log(`장면 ${files.length}개, 가장 느린 한 장 ${Math.round(slowest)} ms`);
  assert.deepEqual(bad, []);
});

const SELECTOR_TOOLS = path.join(process.env.SELECTOR_ROOT || "", "webapp/scene/tools");
const sceneFile = (rel) => JSON.parse(fs.readFileSync(path.join(SELECTOR_TOOLS, rel), "utf8"));

test("볼나사 고정-고정: 스트로크 원통은 축을 덮지 않는 유령 띠, 질량 상자는 너트 윗면 위에 얹힌다", { skip: noScenes }, async () => {
  const core = await loadCore();
  const sc = sceneFile("ballscrew_fixed_fixed.json");
  const m = iso.build(core, sc, core.valuesOf(sc));
  const sleeve = m.items.find((i) => i.id === "stroke_sleeve");
  assert.ok(sleeve.ghost && sleeve.band, "스트로크 띠는 유령");
  assert.ok(m.items.some((i) => i.role === "threaded"), "나사축 부품");
  const box = m.items.find((i) => i.id === "mass_box"), flange = m.items.find((i) => i.id === "nut_flange");
  assert.ok(box.c[2] - box.size[2] / 2 >= flange.c0[2] + flange.r - 1e-6, "상자 바닥이 플랜지 윗면 이상");
});

test("좁은 폭은 번호 점 + 목록(라벨 글이 그림 위에 없다), 안내 글은 notes, 베어링 고리 쌍·롤러는 묶인다", { skip: noScenes }, async () => {
  const core = await loadCore();
  const sc = sceneFile("bearing/tapered_pair.json");
  const narrow = iso.render(core, sc, core.valuesOf(sc), VIEW, 360), wide = iso.render(core, sc, core.valuesOf(sc), VIEW, 720);
  assert.ok(narrow.legend.length >= 10 && narrow.notes.length === 2, `범례 ${narrow.legend.length} · 안내 ${narrow.notes.length}`);
  assert.ok(!/외륜배면|전체 폭/.test(narrow.svg), "좁은 폭 그림 위에 긴 라벨 글 없음");
  assert.equal(wide.legend.length, 0);
  assert.ok(/외륜배면/.test(wide.svg));
  const m = iso.build(core, sc, core.valuesOf(sc));
  assert.equal(m.items.filter((i) => i.type === "prism").length, 4);
});

// ---- Codex 결함 보고(2026-11-17) 재현 시험
const fakeDoc = () => {
  const mk = (tag) => ({ tag, children: [], attrs: {}, listeners: {}, className: "", textContent: "", innerHTML: "", append(...k) { this.children.push(...k); }, remove() { this.removed = true; }, setAttribute(k, v) { this.attrs[k] = String(v); }, getAttribute(k) { return this.attrs[k]; }, addEventListener(t, f) { this.listeners[t] = f; } });
  return { createElement: mk };
};
const rafWin = (frames) => ({ setTimeout: () => 1, clearTimeout() {}, matchMedia: () => ({ matches: false }), requestAnimationFrame: (f) => (frames.push(f), frames.length), cancelAnimationFrame() {} });
const walkAll = (root) => { const all = []; const walk = (n) => (all.push(n), n.children.forEach(walk)); walk(root); return all; };

test("결함1: 음수·0·NaN 블록 폭·길이가 와도 레일 구멍·나사산 반복이 멈추지 않는다", async () => {
  const core = await loadCore();
  for (const size of [[10, -10, 10], [0, 0, 0], [NaN, NaN, 10], [-1e9, -1e9, 10], [1e-9, 1e-9, 1e-9]]) {
    const sc = scene({ points: [{ id: "o", at: [0, 0, 0] }, { id: "r0", at: [-60, 0, -12] }, { id: "r1", at: [60, 0, -12] }], shapes: [{ id: "rail", kind: "line", p0: "r0", p1: "r1", color: "text-muted", style: "solid" }, { id: "block1", kind: "box", center: "o", size, color: "primary" }] });
    assert.equal(typeof iso.render(core, sc, core.valuesOf(sc), VIEW, 480).svg, "string");
  }
  const tiny = scene({ points: [{ id: "a", at: [0, 0, 0] }, { id: "b", at: [1e6, 0, 0] }], shapes: [{ id: "shaft", kind: "cylinder", p0: "a", p1: "b", radius: 1e-6, color: "text" }] });
  assert.equal(typeof iso.render(core, tiny, core.valuesOf(tiny), VIEW, 480).svg, "string");
});

test("결함2: 방향키로 360° 경계를 넘긴 뒤 보기 단추를 눌러도 움직임이 끝난다", async () => {
  const core = await loadCore();
  const frames = [], doc = fakeDoc();
  doc.defaultView = rafWin(frames);
  const sc = scene({ points: [{ id: "o", at: [0, 0, 0] }], shapes: [{ id: "bx", kind: "box", center: "o", size: [10, 10, 10], color: "primary" }] });
  const m = iso.mount(doc, core, sc, { width: 400, rasterize: async () => null });
  const svg = walkAll(m.node).find((n) => n.tag === "svg");
  for (let i = 0; i < 22; i++) svg.listeners.keydown({ key: "ArrowRight", preventDefault() {} });
  m.setView("side");
  let t = 0, n = 0;
  while (frames.length && n++ < 600) frames.shift()((t += 16));
  assert.equal(frames.length, 0, "600 프레임 안에 rAF 가 끝나야 한다");
  m.destroy();
});

test("결함3·4: snapshotNow 는 갱신 직후에도 목표값으로, 폭 340 이어도 넓은 배치(라벨 글이 그림 위에)로 그린다", async () => {
  const core = await loadCore();
  const doc = fakeDoc();
  doc.defaultView = rafWin([]);
  const sc = scene({ keys: { L: { label: "L", unit: "mm", value: 10, step: 1 } }, points: [{ id: "o", at: [0, 0, 0] }], shapes: [{ id: "bx", kind: "box", center: "o", size: [10, 10, 10], color: "primary" }], labels: [{ id: "lb", anchor: "o", text: "길이 {L}", color: "text" }] });
  const seen = [];
  const m = iso.mount(doc, core, sc, { width: 340, rasterize: async (svg, w) => (seen.push({ w, html: svg.innerHTML }), "data:image/png;base64,x") });
  m.set({ L: 33 });
  assert.ok(await m.pngNow());
  const last = seen[seen.length - 1];
  assert.equal(last.w, 640, "인쇄 폭은 고정");
  assert.ok(/길이/.test(last.html) && !/si-num/.test(last.html), "라벨 글이 그림 위에, 번호 점은 없다");
  assert.ok(/33/.test(last.html) && !/길이 10/.test(last.html), "목표값 33(옛 10 아님)");
});

test("R0660 W1: 인쇄 PNG 는 종이 변수를 인라인으로 건 .mf 감싸개 안에서 굽고(화면 테마·대표색을 안 읽는다), 굽고 나면 감싸개를 뗀다", async () => {
  const core = await loadCore();
  const doc = fakeDoc();
  doc.defaultView = rafWin([]);
  const sc = scene({ points: [{ id: "o", at: [0, 0, 0] }], shapes: [{ id: "bx", kind: "box", center: "o", size: [10, 10, 10], color: "primary" }] });
  const seen = [];
  const m = iso.mount(doc, core, sc, { width: 400, rasterize: async (svg) => { const wrap = walkAll(m.node).find((n) => n.tag === "figure" && n.attrs.style && /--mf-top/.test(n.attrs.style)); seen.push({ style: wrap && wrap.attrs.style, inside: !!wrap && walkAll(wrap).includes(svg) }); return "data:image/png;base64,x"; } });
  assert.ok(await m.pngNow());
  assert.equal(seen.length, 1);
  assert.ok(seen[0].inside, "그림 svg 가 종이 감싸개 안에 있다");
  for (const name of ["--primary", "--primary-ink", "--ok", "--ok-ink", "--warn-ink", "--current", "--text", "--card", "--mf-top", "--mf-lit"]) assert.ok(new RegExp(`${name}:`).test(seen[0].style), `${name} 이 인라인으로 박힘`);
  assert.ok(/--primary:#245fca/.test(seen[0].style) && !/#ff8f2e|#804817/i.test(seen[0].style), "종이 값 — 대표색(주황)·밝게 값이 아니다");
  const wraps = walkAll(m.node).filter((n) => n.tag === "figure" && n.attrs.style && /position:absolute/.test(n.attrs.style));
  assert.ok(wraps.length === 1 && wraps[0].removed === true, "굽고 나면 감싸개를 뗀다");
});

test("결함5: 색 문자열의 따옴표·꺾쇠는 마크업이 되지 못하고, 이름표·#rrggbb 는 그대로 쓴다", async () => {
  const core = await loadCore();
  const evil = 'current"><text>INJECT</text><g data-x="';
  const sc = scene({ points: [{ id: "o", at: [0, 0, 0] }, { id: "p", at: [40, 0, 0] }], shapes: [{ id: "bx", kind: "box", center: "o", size: [10, 10, 10], color: evil }, { id: "ar", kind: "arrow", from: "o", to: "p", color: evil }, { id: "w", kind: "line", p0: "o", p1: "p", color: evil, style: "solid" }], labels: [{ id: "lb", anchor: "o", text: "x", color: evil }] });
  for (const width of [340, 600]) assert.ok(!/INJECT/.test(iso.render(core, sc, core.valuesOf(sc), VIEW, width).svg), `폭 ${width}`);
  const ok = scene({ points: [{ id: "o", at: [0, 0, 0] }], shapes: [{ id: "bx", kind: "box", center: "o", size: [10, 10, 10], color: "#1a2b3c" }, { id: "b2", kind: "box", center: "o", size: [5, 5, 5], color: "current" }] });
  const svg = iso.render(core, ok, core.valuesOf(ok), VIEW, 480).svg;
  assert.ok(/data-color="#1a2b3c"/.test(svg) && /data-color="current"/.test(svg));
});

// ---- 선 묶음이던 장면 45개(9종류): 모양에서 입체·평면 도식으로 알아본다(R-sel3d 마무리)
const KINDS = [ // [장면, 기대 부품 종류, 평면 여부]
  ["section_properties/section_properties_weight_1889-V7_2.json", "loft", false], ["section_properties/section_properties_weight_1889-V2_0.json", "mesh", false],
  ["mathbook/vector_sum.json", "flat", true], ["misumi_tech_tables/misumi_tech_tables_table.json", "flat", true], ["misumi_unit_convert/misumi_unit_convert.json", "flat", true],
  ["misumi_linear_life/misumi_linear_life_mean.json", "flat", true], ["misumi_chain/misumi_chain.json", "flat", true],
  ["spring/spring_series.json", "coil", false], ["jis_spring/jis_spring_compression.json", "coil", false],
];
test("선 묶음 장면 9종류: 대표 장면은 선 묶음 길(wire 부품)을 안 타고 입체·평면 도식으로 알아본다", { skip: noScenes }, async () => {
  const core = await loadCore();
  for (const [rel, type, flat] of KINDS) {
    const sc = sceneFile(rel), m = iso.build(core, sc, core.valuesOf(sc));
    assert.ok(m.items.some((i) => i.type === type), `${rel}: ${type} 부품`);
    assert.equal(m.flat !== undefined, flat, `${rel}: 평면 여부`);
    assert.ok(!m.items.some((i) => i.type === "wire" && i.id !== "aux" && i.id !== "left"), `${rel}: 선 묶음이 남지 않음`);
    for (const width of [340, 520]) { const r = iso.render(core, sc, core.valuesOf(sc), iso.angles(sc.camera.views.iso), width); assert.deepEqual(problems(r, width), [], `${rel} ${width}`); assert.equal(r.flat, flat); }
  }
});

test("선 묶음 알아보기 방어: 점이 NaN·같은 자리·하나뿐이어도 멈추거나 NaN 을 그림에 내지 않는다", async () => {
  const core = await loadCore();
  const cube = (k) => { const P = (x, y, z) => [x, y, z]; const c = [P(0, 0, 0), P(1, 0, 0), P(0, 1, 0), P(1, 1, 0), P(0, 0, 1), P(1, 0, 1), P(0, 1, 1), P(1, 1, 1)].map(([x, y, z], i) => ({ id: `c${i}`, at: [x * k, y * k, z * k] })); const e = [[0, 1], [0, 2], [0, 4], [1, 3], [1, 5], [2, 3], [2, 6], [3, 7], [4, 5], [4, 6], [5, 7], [6, 7]]; return scene({ points: c, shapes: e.map(([a, b], i) => ({ id: `cu_edge${i}`, kind: "line", p0: `c${a}`, p1: `c${b}`, color: "primary", style: "solid" })) }); };
  const helix = (turns, n = 60) => scene({ points: Array.from({ length: n }, (_, i) => ({ id: `h${i}`, at: [10 * Math.cos((turns * 2 * Math.PI * i) / n), 10 * Math.sin((turns * 2 * Math.PI * i) / n), i] })), shapes: Array.from({ length: n - 1 }, (_, i) => ({ id: `coil_edge${i}`, kind: "line", p0: `h${i}`, p1: `h${i + 1}`, color: "text-muted", style: "solid" })) });
  const cases = [cube(10), cube(0), cube(1e-12), cube(1e9), helix(8), helix(0), helix(1e-9),
    scene({ points: [{ id: "a", at: [0, 0, 0] }], shapes: [{ id: "w", kind: "line", p0: "a", p1: "a", color: "primary", style: "solid" }] }),
    scene({ points: [{ id: "a", at: [NaN, 0, 0] }, { id: "b", at: [1, Infinity, 0] }], shapes: [{ id: "w", kind: "line", p0: "a", p1: "b", color: "primary", style: "solid" }] }),
    scene({ points: [{ id: "a", at: [0, 0, 0] }, { id: "b", at: [5, 0, 0] }, { id: "c", at: [5, 0, 5] }], shapes: [{ id: "l0", kind: "line", p0: "a", p1: "b", color: "ok", style: "dashed" }, { id: "l1", kind: "line", p0: "b", p1: "c", color: "ok", style: "dashed" }, { id: "l2", kind: "line", p0: "c", p1: "a", color: "ok", style: "dashed" }] })];
  cases.forEach((sc, n) => { const r = iso.render(core, sc, core.valuesOf(sc), VIEW, 400); assert.equal(typeof r.svg, "string", `사례 ${n}`); assert.ok(!/NaN|undefined|Infinity/.test(r.svg), `사례 ${n} 글자열`); });
  const r = iso.render(core, cube(10), core.valuesOf(cube(10)), VIEW, 400);
  assert.ok(/mf-shade/.test(r.svg) && !/si-flat/.test(r.svg), "상자 12선은 음영 있는 상자");
  const flatSc = scene({ points: [{ id: "a", at: [0, 0, 0] }, { id: "b", at: [5, 0, 0] }, { id: "c", at: [5, 0, 5] }], shapes: [{ id: "ab", kind: "line", p0: "a", p1: "b", color: "ok", style: "solid" }, { id: "bc", kind: "line", p0: "b", p1: "c", color: "ok", style: "solid" }, { id: "ca", kind: "line", p0: "c", p1: "a", color: "ok", style: "solid" }] });
  assert.ok(/si-flat-area/.test(iso.render(core, flatSc, core.valuesOf(flatSc), VIEW, 400).svg), "닫힌 평면 선은 면");
});

test("알아본 장면의 실시간 값: 라벨이 보이는 값(이름 값 단위)만, 손잡이 좌표·그림 좌표는 안 나오고 보일 값이 없으면 빈 글", { skip: noScenes }, async () => {
  const core = await loadCore(), read = (rel) => { const sc = sceneFile(rel); return iso.render(core, sc, core.valuesOf(sc), iso.angles(sc.camera.views.iso), 520).readout; };
  assert.equal(read("section_properties/section_properties_weight_1889-V7_2.json"), "안 지름 16.000 mm · 높이 50.000 mm");
  assert.equal(read("mathbook/vector_sum.json"), "");
  for (const rel of KINDS.map((x) => x[0])) assert.ok(!/그림 좌표|\d{4,}\.\d{3}|(?<![\d.])0\.000 mm/.test(read(rel)), `${rel}: 손잡이 좌표 없음`);
});

test("평면 도식 카드: 보기 단추가 숨고 끌기·방향키로 돌지 않는다", async () => {
  const core = await loadCore();
  const sc = scene({ points: [{ id: "a", at: [0, 0, 0] }, { id: "b", at: [5, 0, 0] }, { id: "c", at: [5, 0, 5] }], shapes: [{ id: "l0", kind: "line", p0: "a", p1: "b", color: "ok", style: "solid" }, { id: "l1", kind: "line", p0: "b", p1: "c", color: "ok", style: "solid" }] });
  const doc = fakeDoc(), m = iso.mount(doc, core, sc, { width: 400, rasterize: async () => null }), all = walkAll(m.node);
  const svg = all.find((n) => n.tag === "svg"), before = svg.innerHTML;
  assert.ok(all.filter((n) => n.tag === "div" && n.className.includes("si-views")).every((n) => n.hidden === true));
  svg.listeners.keydown({ key: "ArrowRight", preventDefault() {} });
  assert.equal(svg.innerHTML, before);
  assert.equal(svg.attrs["data-flat"], "1");
  m.destroy();
});

// ---- Codex 결함 보고 2차(2026-11-17, 선정기 45장) 재현 시험
const V7 = "section_properties/section_properties_weight_1889-V7_2.json";
const v7Values = (core, sc, z) => { const v = core.valuesOf(sc); v.v_1889_V7_2_h = z; for (const k of Object.keys(v)) if (/^p\d+_z$/.test(k) && v[k] > 1) v[k] = z; return v; };

test("결함1(2차): 목록으로 옮긴 치수가 인쇄 그림에도 실린다(spring_single 5, 그림 높이도 그만큼 늘어난다)", { skip: noScenes }, async () => {
  const core = await loadCore();
  for (const [rel, n] of [["spring/spring_single.json", 5]]) {
    const sc = sceneFile(rel), doc = fakeDoc();
    doc.defaultView = rafWin([]);
    const seen = [], m = iso.mount(doc, core, sc, { width: 480, rasterize: async (svg, w, h) => (seen.push({ w, h, html: svg.innerHTML }), "data:image/png;base64,x") });
    assert.ok(await m.pngNow());
    const last = seen[seen.length - 1], r = iso.render(core, sc, core.valuesOf(sc), iso.angles(sc.camera.views.iso), 640);
    assert.ok(r.legend.length >= n, `${rel}: 목록 ${r.legend.length}`);
    for (const e of r.legend) assert.ok(last.html.includes(e.text.replace(/&/g, "&amp;")), `${rel}: 인쇄 그림에 "${e.text}"`);
    assert.ok(last.h > r.h, `${rel}: 목록 자리만큼 그림이 길어진다 ${last.h} > ${r.h}`);
    m.destroy();
  }
});

test("결함2(2차): 높이 치수는 높이 후보에 붙고, 같은 길이의 안쪽 반경에는 붙지 않는다", { skip: noScenes }, async () => {
  const core = await loadCore(), sc = sceneFile(V7), values = v7Values(core, sc, 8), m = iso.build(core, sc, values);
  const att = iso.attachDims(m.items, sc, m.ref, iso.angles(sc.camera.views.iso), values), h = att.get("dim1");
  assert.ok(h, "높이 치수가 붙는다");
  assert.ok(Math.abs(Math.abs(h[0][2] - h[1][2]) - 8) < 1e-6, `높이 치수는 두 끝의 높이가 8 mm 다르다 ${h[0][2]} ${h[1][2]}`);
});

test("결함3(2차): 가늘고 긴 입체(높이 1000 mm)는 평면이 아니고, 원래 평면 도식은 평면으로 남는다", { skip: noScenes }, async () => {
  const core = await loadCore(), sc = sceneFile(V7);
  assert.equal(iso.build(core, sc, v7Values(core, sc, 1000)).flat, undefined);
  const vs = sceneFile("mathbook/vector_sum.json");
  assert.notEqual(iso.build(core, vs, core.valuesOf(vs)).flat, undefined);
});

test("결함4(2차): 코일 분할 수에 상한 — 10,000분할이어도 그림 노드가 수백 개, 기본 스프링도 가볍다", { skip: noScenes }, async () => {
  const core = await loadCore(), n = 10000, turns = 8;
  const sc = scene({ points: Array.from({ length: n }, (_, i) => ({ id: `h${i}`, at: [10 * Math.cos((turns * 2 * Math.PI * i) / n), 10 * Math.sin((turns * 2 * Math.PI * i) / n), (100 * i) / n] })), shapes: Array.from({ length: n - 1 }, (_, i) => ({ id: `coil_edge${i}`, kind: "line", p0: `h${i}`, p1: `h${i + 1}`, color: "text-muted", style: "solid" })) });
  const nodes = (svg) => (svg.match(/<(path|g|rect|text)\b/g) || []).length;
  const r = iso.render(core, sc, core.valuesOf(sc), VIEW, 400);
  assert.ok(/si-coil/.test(r.svg), "코일로 알아본다");
  assert.ok(nodes(r.svg) < 800, `노드 ${nodes(r.svg)}`);
  const sp = sceneFile("spring/spring_single.json"), rs = iso.render(core, sp, core.valuesOf(sp), iso.angles(sp.camera.views.iso), 520);
  assert.ok(nodes(rs.svg) < 700, `기본 스프링 노드 ${nodes(rs.svg)}`);
});

test("결함5(2차): 평면 카드는 방향키 기본 동작(스크롤)을 막지 않고 설명에 방향키 돌림이 없다. 입체 카드는 그대로", async () => {
  const core = await loadCore();
  const flatSc = scene({ points: [{ id: "a", at: [0, 0, 0] }, { id: "b", at: [5, 0, 0] }, { id: "c", at: [5, 0, 5] }], shapes: [{ id: "l0", kind: "line", p0: "a", p1: "b", color: "ok", style: "solid" }, { id: "l1", kind: "line", p0: "b", p1: "c", color: "ok", style: "solid" }] });
  const boxSc = scene({ points: [{ id: "o", at: [0, 0, 0] }], shapes: [{ id: "bx", kind: "box", center: "o", size: [10, 10, 10], color: "primary" }] });
  const press = (sc) => { const m = iso.mount(fakeDoc(), core, sc, { width: 400, rasterize: async () => null }), svg = walkAll(m.node).find((n) => n.tag === "svg"); let prevented = 0; svg.listeners.keydown({ key: "ArrowDown", preventDefault() { prevented++; } }); m.destroy(); return { prevented, label: svg.attrs["aria-label"] }; };
  const f = press(flatSc), b = press(boxSc);
  assert.equal(f.prevented, 0);
  assert.ok(!/방향키/.test(f.label), f.label);
  assert.equal(b.prevented, 1);
  assert.ok(/방향키/.test(b.label));
});

// ---- Codex 결함 보고 2차 재보고(2026-11-17) 재현 시험: 코일 반 바퀴 선·인쇄 목록
const helixScene = (turns, n) => scene({ points: Array.from({ length: n }, (_, i) => ({ id: `h${i}`, at: [10 * Math.cos((turns * 2 * Math.PI * i) / n), 10 * Math.sin((turns * 2 * Math.PI * i) / n), (100 * i) / n] })), shapes: Array.from({ length: n - 1 }, (_, i) => ({ id: `coil_edge${i}`, kind: "line", p0: `h${i}`, p1: `h${i + 1}`, color: "text-muted", style: "solid" })) });
const coilStats = (svg) => {
  const edges = [...svg.matchAll(/class="si-coil-edge"[^>]* d="([^"]+)"/g)].map((m) => m[1]);
  const xs = edges.flatMap((d) => [...d.matchAll(/[ML]([-\d.]+) ([-\d.]+)/g)].map((m) => +m[1]));
  return { edges: edges.length, xrange: xs.length ? Math.max(...xs) - Math.min(...xs) : 0, nodes: (svg.match(/<(path|g|rect|text|circle)\b/g) || []).length };
};

test("코일(재현): 권수가 장면의 회전 수 그대로 보이고(16·30·140권 → 반 바퀴 선 2배), 10,080분할도 직선으로 무너지지 않는다", async () => {
  const core = await loadCore();
  for (const [turns, n] of [[16, 960], [30, 960], [140, 10080]]) {
    const sc = helixScene(turns, n), r = iso.render(core, sc, core.valuesOf(sc), VIEW, 400), st = coilStats(r.svg);
    assert.ok(Math.abs(st.edges - 2 * turns) <= 1, `${turns}권: 반 바퀴 선 ${st.edges}`);
    assert.ok(st.xrange > 40, `${turns}권: 가로 범위 ${st.xrange} — 직선으로 무너짐`);
    assert.ok(st.nodes <= turns * 2 * 3 + 40, `${turns}권: 노드 ${st.nodes}`);
    assert.ok(!r.notes.includes("권수 줄여 그림"), `${turns}권은 줄이지 않는다`);
    assert.ok(!/NaN|undefined|Infinity/.test(r.svg));
  }
});

test("코일(재현): 회전 수가 상한(반 바퀴 400개)을 넘으면 권수를 줄여 그리고 카드 설명에 알린다", async () => {
  const core = await loadCore(), sc = helixScene(250, 10000), r = iso.render(core, sc, core.valuesOf(sc), VIEW, 400), st = coilStats(r.svg);
  assert.ok(st.edges >= 399 && st.edges <= 401, `반 바퀴 선 ${st.edges}`);
  assert.ok(st.xrange > 40, `가로 범위 ${st.xrange}`);
  assert.ok(r.notes.includes("권수 줄여 그림"), JSON.stringify(r.notes));
});

test("코일(재현): 방위·고도를 바꿔도(정면·옆·윗면 포함) 8권이 반 바퀴 선 16~18개로 나온다", async () => {
  const core = await loadCore(), sc = helixScene(8, 480);
  for (const az of [0, 53, 90, 200]) for (const el of [4, 31, 88]) {
    const r = iso.render(core, sc, core.valuesOf(sc), { azimuth: az, elevation: el }, 400), st = coilStats(r.svg);
    assert.ok(st.edges >= 16 && st.edges <= 18, `${az}/${el}: 선 ${st.edges}`);
    assert.ok(!/NaN|undefined|Infinity/.test(r.svg));
  }
});

test("인쇄 목록(재현): 한글이 가득 찬 줄이 폭 640 안에 들어가고 한 항목은 최대 2줄(말줄임)", () => {
  const w = (s) => [...s].reduce((a, ch) => a + (ch.charCodeAt(0) > 0x2e80 ? 12 : 12 * 0.56), 0);
  const lg = iso.printLegend([{ n: 1, text: "가".repeat(110), cls: "" }], 400, 640);
  const lines = [...lg.svg.matchAll(/<text[^>]*>([^<]*)<\/text>/g)].map((m) => m[1]);
  assert.equal(lines.length, 2);
  for (const ln of lines) assert.ok(8 + w(ln) <= 640, `줄 폭 ${8 + w(ln)}`);
  assert.ok(lines[1].endsWith("…"), "2줄을 넘으면 말줄임");
});

test("인쇄 목록(재현): 목록은 최대 12줄, 넘으면 마지막 줄이 `… 외 N개`", () => {
  const legend = Array.from({ length: 60 }, (_, i) => ({ n: i + 1, text: "나".repeat(1000), cls: "" }));
  const lg = iso.printLegend(legend, 400, 640), lines = [...lg.svg.matchAll(/<text[^>]*>([^<]*)<\/text>/g)].map((m) => m[1]);
  assert.ok(lines.length <= 12 && lines.length >= 11, `줄 ${lines.length}`);
  assert.equal(lines[lines.length - 1], "… 외 55개");
  assert.ok(lg.h <= 12 * 17 + 6, `높이 ${lg.h}`);
  assert.equal([...iso.printLegend(legend.slice(0, 3), 400, 640).svg.matchAll(/<text/g)].length, 6, "여섯 줄이면 그대로");
  assert.equal(iso.printLegend([], 400, 640).h, 0);
});
