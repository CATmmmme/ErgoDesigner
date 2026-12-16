// 셀렉터 영역의 도식(P2-L2 → R-sel3d): 도구 tool.json 의 장면(mdscene/1, 셀렉터 webapp/scene/scene.md)을 메커니즘북 도식과 같은 등각 SVG 로 보인다(그리는 틀은 selector_iso.js, three.js 는 쓰지 않는다).
// 계산은 하지 않는다 — 입력값을 장면 키에 그대로 넣을 뿐이다. 장면 규칙 모듈(scene/core.js)은 도식을 처음 펼칠 때만 동적 import 한다(계산서 여는 속도에 영향 없게).
// 고전 스크립트: 브라우저에서는 window.padSelector3d, node 시험에서는 require() 가 같은 객체를 준다. 연결(영역 머리띠 단추 자리·print.js 정지 그림)은 통합 몫.
// 장면 고르기 규칙 출처: OdysseySelector webapp/ui/tool.js scenePathOf(917-944)·cellsToScene(1006)·applySceneValues(960) — 같은 규칙, model_to_scene 만 더했다([AI 제안]).
(function (root) {
  const tokenOf = (v) => (typeof v === "string" ? v : JSON.stringify(v ?? null));
  const str = (v) => (typeof v === "string" && v ? v : null);
  const finite = (n) => typeof n === "number" && Number.isFinite(n);

  /** 도구 tool.json(`scene`·`inputs`)과 입력값({키: 값}, 형번은 inputs.model) → 장면 파일 경로. 장면이 없는 도구는 null. */
  function pickScenePath(tool, inputs = {}) {
    const sc = tool && tool.scene;
    if (!sc || typeof sc !== "object") return null;
    const value = (key) => tokenOf(inputs[key] ?? null);
    const model = typeof inputs.model === "string" ? inputs.model : "";
    if (sc.path_by && typeof sc.path_by === "object") {
      for (const [key, paths] of Object.entries(sc.path_by)) {
        const v = value(key);
        if (paths && Object.hasOwn(paths, v) && str(paths[v])) return paths[v];
      }
      return str(sc.path);
    }
    const by = sc.by_input;
    if (Array.isArray(by)) {
      for (const k of by) {
        if (k && typeof k === "object") { // 형번별 장면 {"model": {"형번 앞부분": 경로}}: 가장 긴 앞부분이 맞는 것 하나
          const hit = Object.entries(k.model || {}).filter(([pre]) => model.startsWith(pre)).sort((a, b) => b[0].length - a[0].length)[0];
          if (hit && str(hit[1])) return hit[1];
          continue;
        }
        const inp = (tool.inputs || []).find((i) => i.key === k);
        const opt = inp && (inp.options || []).find((o) => tokenOf(o.value) === value(k));
        if (opt && str(opt.scene)) return opt.scene;
      }
    } else if (by && by.key && by.paths) {
      const p = by.paths[value(by.key)];
      if (str(p)) return p;
    }
    if (model && sc.model_to_scene && Object.hasOwn(sc.model_to_scene, model) && str(sc.model_to_scene[model])) return sc.model_to_scene[model];
    return str(sc.path);
  }

  /** 도구가 장면을 갖는가(단추를 보일지). pickScenePath 가 고를 수 있는 경로(path·path_by·by_input·옵션 scene·model_to_scene)가 하나라도 있으면 있다. */
  function hasScene(tool) {
    const sc = tool && tool.scene;
    if (!sc || typeof sc !== "object") return false;
    const any = (v) => (typeof v === "string" ? v.startsWith("scene/") : v && typeof v === "object" ? Object.values(v).some(any) : false);
    const linked = Array.isArray(sc.by_input) ? sc.by_input : []; // 옵션 scene 은 배열 꼴 by_input 에 키가 있을 때만 pickScenePath 가 읽는다
    return any(sc) || (tool.inputs || []).some((i) => linked.includes(i.key) && (i.options || []).some((o) => any(o.scene)));
  }

  const inRange = (v, lo, hi) => finite(v) && (!finite(lo) || v >= lo) && (!finite(hi) || v <= hi);

  /** `bind: "scene"` 숫자 입력값을 장면 키에 넣는다(tool.js cellsToScene 규칙): 칸 범위 밖 값은 넣지 않고, preserve_scene_limits 칸은 장면 범위 안의 값만. 넣은 {키: 값} 을 돌려준다. */
  function applyInputs(tool, inputs, scene) {
    const done = {};
    for (const inp of (tool && tool.inputs) || []) {
      const spec = inp && inp.bind === "scene" && inp.kind === "number" ? scene.keys && scene.keys[inp.key] : null;
      const v = inputs[inp && inp.key];
      if (!spec || !finite(v)) continue;
      if (inp.preserve_scene_limits === true) {
        if (inRange(v, inp.min, inp.max) && inRange(v, spec.min, spec.max)) spec.value = done[inp.key] = v;
        continue;
      }
      if (!inRange(v, inp.min, inp.max)) continue;
      spec.value = done[inp.key] = v;
      if (finite(inp.min)) spec.min = inp.min;
      if (finite(inp.max)) spec.max = inp.max;
    }
    return done;
  }

  const el = (doc, tag, cls, text) => {
    const e = doc.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };

  const CORE_URL = "../scene/core.js"; // 이 파일(regions/selector3d.js) 기준: 점 풀기·숫자 서식 규칙(순수 함수)
  let engine = null;
  const defaultLoad = () => (engine = engine || import(CORE_URL).catch((e) => ((engine = null), Promise.reject(e))));
  const iso = () => root.padSelectorIso || require("./selector_iso.js"); // 그리는 틀(등각 SVG, 메커니즘북 도식과 같은 kit)

  // 메커니즘북(BOOK 팩 mechbook) 도구의 장면 경로 scene/tools/mechbook/<기구>.json 은 장면 파일 대신 기구 영역의 등각 입체 도식(padMechFigure)으로 보인다.
  // 기구 도식 스크립트가 안 실렸거나 그 기구가 없으면 null — 옛 길(장면 파일 + selector_iso)로 떨어진다. node 에서는 시험이 먼저 require 해 둔다.
  const mechKindOf = (path) => {
    const m = /^scene\/tools\/mechbook\/([a-z_]+)\.json$/.exec(path || "");
    const MF = root.padMechFigure;
    return m && MF && MF.FIGURES && Object.hasOwn(MF.FIGURES, m[1]) ? m[1] : null;
  };

  /** 기구 도식 카드 하나를 view 계약({node, set, png, pngNow, destroy})으로 감싼다. 정성 도식(치수·비례 아님) — 기구 영역과 같은 카드·입력 각 막대·재생. */
  function mountMech(doc, kind, rasterize) {
    const MF = root.padMechFigure, win = doc.defaultView || root;
    const m = MF.model(kind, "qualitative", null);
    const card = MF.mount(doc, m, {});
    let png = null, pngT = NaN, timer = 0, dead = false; // pngT: 그 PNG 를 만든 입력 각 — 막대·재생으로 자세가 바뀌면 옛 그림을 내지 않는다
    const printPng = async () => { // 인쇄용: 화면 테마와 무관하게 밝은 바탕, 지금 입력 각 그대로
      const P = MF.projection(m), make = (t) => doc.createElement(t);
      const wrap = make("figure"), plate = make("div"), ps = doc.createElementNS ? doc.createElementNS("http://www.w3.org/2000/svg", "svg") : make("svg");
      wrap.className = "mf";
      wrap.setAttribute("style", iso().PAPER_STYLE); // 종이 값 한 벌은 selector_iso.js 가 쥔다(화면 테마·대표색이 PDF 로 새지 않게)
      plate.className = "mf-plate";
      ps.setAttribute("class", "mf-svg");
      ps.setAttribute("viewBox", "0 0 " + MF.W + " " + P.H);
      const t = card.state.t;
      ps.innerHTML = MF.markup(m, P, t);
      plate.append(ps);
      wrap.append(plate);
      card.node.append(wrap);
      try { const p = await (rasterize || iso().rasterize)(ps, MF.W, P.H); if (p && !dead) { png = p; pngT = t; } return p; } finally { wrap.remove(); }
    };
    const settle = () => { timer = win.setTimeout(() => { timer = 0; printPng(); }, 120); };
    settle();
    // 도구의 θ(입력 위치, deg) 가 바뀌면 그 각으로 간다. 사용자가 막대를 잡고 있거나 재생 중이면 건드리지 않고, 이 기구가 못 가는 각(링크가 안 닿음)·같은 각이면 그대로.
    let holding = false;
    const onDown = (e) => { if (String(e && e.target && e.target.className).includes("mf-range")) holding = true; };
    const onUp = () => { holding = false; };
    card.node.addEventListener?.("pointerdown", onDown);
    win.addEventListener?.("pointerup", onUp);
    win.addEventListener?.("pointercancel", onUp);
    let lastTheta = NaN;
    const setTheta = (deg) => {
      if (!finite(deg) || deg === lastTheta) return;
      lastTheta = deg;
      const st = card.state, v = ((deg % 360) + 360) % 360;
      if (holding || st.playing || (!MF.FIGURES[kind].free && !MF.poseAt(m, v))) return;
      st.t = v;
      st.moved = Math.abs(v - m.theta0) > 1e-9;
      if (st.range) st.range.value = String(Math.round(v));
      card.draw();
      if (timer) win.clearTimeout(timer);
      settle();
    };
    return {
      node: card.node,
      setTheta,
      set() {}, // 장면 값(scene_inputs)은 받지 않는다 — 입력 각은 setTheta·카드 막대가 맡는다
      png: () => (pngT === card.state.t ? png : null),
      pngNow: async () => { if (timer) { win.clearTimeout(timer); timer = 0; } if (dead) return null; return (await printPng()) ?? null; },
      destroy() { dead = true; win.removeEventListener?.("pointerup", onUp); win.removeEventListener?.("pointercancel", onUp); if (timer) win.clearTimeout(timer); if (card.state.frame && win.cancelAnimationFrame) win.cancelAnimationFrame(card.state.frame); card.state.playing = false; card.node.remove(); },
    };
  }

  /**
   * 영역 하나의 도식. host 에 단추(handle.button)와 그릇(handle.panel)을 붙인다.
   * open: true 면 만들자마자 펼친다(메커니즘북 — 사용자가 접으면 restore 도 다시 펼치지 않는다).
   * readScene(toolId, path) → 장면 JSON 글(또는 객체)·없으면 null. load() → scene/core.js 모듈(시험은 진짜를 넘긴다).
   */
  function create({ document: doc, host, tool, inputs = {}, matches: firstMatches = [], readScene, load = defaultLoad, rasterize, open = false }) {
    const toolId = tool && tool.id;
    const button = el(doc, "button", "chip sel3d-toggle", "도식");
    button.type = "button";
    button.setAttribute("aria-expanded", "false");
    const panel = el(doc, "div", "pad-scene3d sel3d-panel");
    panel.hidden = true;
    const note = el(doc, "p", "sel3d-note");
    note.setAttribute("role", "status");
    note.hidden = true;
    panel.append(note);
    const box = el(doc, "div", "sel3d");
    box.append(button, panel);
    button.hidden = !hasScene(tool);
    host.append(box);

    const h = { state: "closed", button, panel, path: null, kind: null };
    let current = inputs, view = null, scene = null, ticket = 0, pending = null, matches = firstMatches, grid = null;

    // 메커니즘북: 찾기 결과에 맞는 기구가 둘 이상이면 격자(mechanism_gallery 의 kinds)로 한 번에 펼쳐 보이고 카드를 누르면 큰 도식이 그 기구로 바뀐다(조건 칸·저장은 그대로, 화면만 바뀐다). 입력의 기구 칸을 바꾸면 그 기구로 돌아간다.
    // θ 가 비어 입력에서 빠지면 도구의 기본 θ 로(엔진이 그 값으로 계산한다).
    const thetaNow = () => (finite(current.theta) ? current.theta : tool.defaults && tool.defaults.theta);
    const fitting = () => matches.filter((id) => mechKindOf(`scene/tools/mechbook/${id}.json`));
    const mountKind = (kind) => {
      if (view) view.destroy();
      h.kind = kind;
      view = mountMech(doc, kind, rasterize);
      view.setTheta(thetaNow());
      panel.append(view.node);
      drawNav();
    };
    // 격자는 맞는 기구 목록이 같으면 다시 만들지 않고 지금 기구 표시만 옮긴다(누른 카드의 초점 유지).
    const drawNav = () => {
      const list = fitting(), G = root.padMechGallery;
      if (h.kind === null || list.length < 2 || h.state === "closed" || !G) { dropGrid(); return; }
      if (!grid || grid.key !== list.join()) {
        dropGrid();
        const g = G.mount(doc, { kinds: list, onPick: (k) => mountKind(k) });
        grid = { g, key: list.join() };
        panel.insertBefore ? panel.insertBefore(g.node, view && view.node) : panel.append(g.node);
      }
      grid.g.mark(h.kind);
    };
    const dropGrid = () => { if (grid) { grid.g.destroy(); grid.g.node.remove(); } grid = null; };

    const say = (text) => { note.textContent = text || ""; note.hidden = !text; };
    const setState = (s) => { h.state = s; button.setAttribute("aria-expanded", String(s !== "closed")); panel.hidden = s === "closed"; };
    const cancel = () => { ++ticket; pending = null; }; // 진행 중 읽기를 무효로
    const drop = () => { if (view) view.destroy(); dropGrid(); view = scene = null; h.kind = null; };

    async function fetchScene(path) {
      const raw = await readScene(toolId, path);
      if (raw == null) throw new Error("장면 파일 없음");
      const sc = typeof raw === "string" ? JSON.parse(raw) : structuredClone(raw);
      sc.keys = sc.keys || {};
      sc.derived = sc.derived || [];
      return sc;
    }

    async function show() {
      cancel();
      const mine = ticket;
      const path = pickScenePath(tool, current);
      if (!path) { setState("closed"); return; }
      const kind = mechKindOf(path);
      if (kind) { // 장면 파일·scene/core.js 를 읽지 않는다
        drop();
        h.path = path;
        say("");
        setState("live");
        mountKind(kind);
        return;
      }
      pending = path;
      try {
        const [sc, core] = await Promise.all([fetchScene(path), load()]);
        if (mine !== ticket) return; // 늦게 온 앞 요청은 버린다
        pending = null;
        if (pickScenePath(tool, current) !== path) return show(); // 읽는 동안 입력이 바뀜: 지금 입력으로 다시
        applyInputs(tool, current, sc);
        drop();
        h.path = path;
        say("");
        scene = sc;
        view = iso().mount(doc, core, sc, { width: 480, rasterize });
        panel.append(view.node);
        setState("live");
      } catch (e) {
        if (mine !== ticket) return;
        pending = null;
        drop();
        say(e && e.message === "장면 파일 없음" ? "이 계산 항목의 도식 파일이 없어요." : "도식을 불러오지 못했어요.");
        setState("error");
      }
    }

    /** 지금 그림을 PNG data URL 로(펼친 도식이 없으면 null). 인쇄용 — 움직임이 끝날 때마다 미리 만들어 둔 것이라 아직 못 만들었으면 null. */
    function snapshot() {
      return h.state === "live" && view ? view.png() : null;
    }

    /** 인쇄 길: 미리 만든 그림이 아직 없어도 지금 그림을 그 자리에서 PNG 로 만들어 돌려준다(Rust 인쇄는 PNG data URL 만 받는다). 펼친 도식이 없으면 null. */
    async function snapshotNow() {
      if (h.state !== "live" || !view) return null;
      return (await view.pngNow()) ?? view.png();
    }

    function collapse() {
      cancel();
      drop();
      say("");
      setState("closed");
    }

    function expand() {
      drop();
      setState("loading");
      say("도식을 불러오는 중…");
      return show();
    }

    /** 입력이 바뀌었다: 장면 파일이 달라지면 갈아 끼우고, 같으면 값만 넣어 부드럽게 움직인다. 접힌 상태면 다음에 펼칠 때 반영된다. */
    function update(next, opts) {
      current = next || {};
      if (opts && Array.isArray(opts.matches) && JSON.stringify(opts.matches) !== JSON.stringify(matches)) {
        matches = opts.matches;
        if (h.state === "live" && h.kind) {
          // 목록이 바뀌면 보던 기구가 목록에 있으면 그대로, 없으면 첫 기구로, 목록이 비면 입력(기구 칸)의 기구로.
          const list = fitting();
          const back = list.length ? (list.includes(h.kind) ? null : list[0]) : mechKindOf(pickScenePath(tool, current));
          if (back && back !== h.kind) mountKind(back); else drawNav();
        }
      }
      if (h.state !== "live" && h.state !== "loading") return Promise.resolve();
      const want = pickScenePath(tool, current);
      if (pending !== null) {
        if (want === pending) return Promise.resolve(); // 끝나면 그때의 입력으로 붙는다
        if (h.state === "live" && want === h.path) cancel(); // 걸어 둔 다른 장면 읽기는 버리고 지금 장면에 값만
        else return show();
      } else if (want !== h.path) return show();
      if (h.state !== "live") return Promise.resolve();
      if (h.kind && view) view.setTheta(thetaNow());
      else if (scene && view) view.set(applyInputs(tool, current, scene));
      return Promise.resolve();
    }

    function destroy() {
      collapse();
      box.remove();
    }

    // 떼었다 붙이느라 접힌 영역을 되살린다(open 영역을 사용자가 단추로 접지 않았을 때만).
    let userClosed = false;
    const restore = () => { if (open && !userClosed && h.state === "closed") return expand(); return Promise.resolve(); };
    button.addEventListener("click", () => {
      if (h.state === "closed" || h.state === "error") { userClosed = false; return expand(); }
      userClosed = true;
      return collapse();
    });
    Object.assign(h, { expand, collapse, update, snapshot, snapshotNow, destroy, restore });
    if (open) expand();
    Object.defineProperty(h, "expanded", { get: () => h.state !== "closed" }); // Object.assign 은 getter 를 값으로 굳히므로 따로 건다
    return h;
  }

  const api = { create, pickScenePath, hasScene, applyInputs };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padSelector3d = api;
})(typeof window !== "undefined" ? window : globalThis);
