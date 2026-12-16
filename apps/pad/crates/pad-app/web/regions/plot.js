// 그래프 영역(P3-PL1). 참고처: IBM Carbon (업무 화면 — 차트, 축 라벨 [단위], 툴팁식 추적 읽기).
// Rust(pad-core regions/plot.rs)가 traces 식을 평가해 이진 프레임(`PLT1`)으로 주면, 이 파일이 풀어(decode) G1(web/plot)용 명세로 바꾸고(build)
// 확대·이동·추적·마커·인쇄 SVG 를 맡는다. 순수 함수(decode·build·zoom·pan·nearest·markers·printSvg)와 화면 연결(def)을 나눠 두었다.
// 종류 xy·scatter·polar·contour·surface·scatter3d(W8-3 PX3a — polar·contour 는 web/plot, 3D 는 web/plot3d)와 bar·histogram·box(PX3b, 통계는 Rust 가 세고 decode 가 윤곽선 점열로 바꿔 xy 와 같은 선 경로로 그린다).
// z 식 칸은 contour·surface·scatter3d 에서만, histogram 의 x 칸은 구간 수 식(비우면 Sturges), box 는 x 칸을 안 쓴다.
// 저장: kind·traces[{x,y,z?,name?,axis?,style?}]·axes{x,y,y2?:{min?,max?,log?,label?}}·legend·markers[{x,label?}] (op: {op:"kind", kind:"plot", region, spec}).
// 차트 꾸미기(W8-3 나머지, 새 키 없이 이미 있는 자리에): legend{title,show?:false,pos?:tl|tr|bl|br} · axes.x|y|y2{label,minor?:true,fmt?:fixed|sci,digits?} · traces[i].style{color,width}.
// 도면 위 그래프: axes.overlay{drawing:<도면 영역 id>}(새 최상위 키·파일 판 없이 axes 안에) — 계열 좌표는 그 도면의 좌표(mm, y 위쪽 +)이고 도면 영역은 그대로 두며 그림만 뒤에 깐다. 둘 다 없으면 옛 문서와 똑같이 그린다.
// 마커 x 는 축 표시 단위(프레임이 주는 단위) 값이다. 확대·이동 상태(view)는 저장하지 않는다(화면 상태).
// 공용 화면 연결 계약(C2 소유): row.edit(op) → Promise<boolean>. 프레임은 row.bin("frame") → Promise<ArrayBuffer>(doc_kind_bin 연결은 S6 뒤 리더). 둘 다 없으면 연결 전임을 알린다.
(function (root) {
  "use strict";
  // [AI 제안 2026-11-10, "권장대로"] 확대 한계: 기본 범위의 1e-6 배까지 확대, 100 배까지 축소. 마커 50 개까지. 기본 크기 640x360. 휠 한 칸 확대 배율 0.8.
  const MIN_SPAN = 1e-6, MAX_SPAN = 100, MAX_MARKERS = 50, SIZE = { width: 640, height: 360 }, WHEEL = 0.8;
  // 종류 이름은 Rust plot.rs PLOT_KINDS 와 같다. 뒤 넷(W8-3 PX3a): polar·contour 는 web/plot, surface·scatter3d 는 web/plot3d 로 그린다.
  const KINDS = ["xy", "scatter", "polar", "contour", "surface", "scatter3d", "bar", "histogram", "box"], KEYS = ["kind", "traces", "axes", "legend", "markers"];
  // [AI 제안] 차트 꾸미기 값: 범례 위치 이름·숫자 서식·선 굵기(px)·고정/지수 자릿수 범위.
  const LEGEND_POS = { tl: "왼쪽 위", tr: "오른쪽 위", bl: "왼쪽 아래", br: "오른쪽 아래" }, FMT = { auto: "자동", fixed: "고정 소수", sci: "지수" };
  const WIDTH = [0.5, 8], DIGITS_MAX = 10;
  const PALETTE = ["#0072B2", "#D55E00", "#009E73", "#CC79A7", "#E69F00", "#56B4E9", "#F0E442", "#000000"]; // web/plot/model.js PALETTE(Okabe-Ito)와 같다 — 색 칸의 처음 값
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const KIND_LABEL = { xy: "선 (xy)", scatter: "산점", polar: "극좌표", contour: "등고선", surface: "3D 곡면", scatter3d: "3D 산점", bar: "막대", histogram: "히스토그램", box: "상자 그림" }; // [AI 제안] 종류 고르기 글
  const stat = (k) => k === "histogram" || k === "box";
  const DEFAULT_LABEL = { histogram: { y: "개수" } }; // [AI 제안] 저장된 축 라벨이 없을 때만
  const is3d = (k) => k === "surface" || k === "scatter3d";
  const usesZ = (k) => k === "contour" || is3d(k);
  const interactive = (k) => !k || k === "xy" || k === "scatter" || k === "bar" || stat(k); // 확대·이동·마커는 xy 같은 축을 쓰는 종류에서만
  let load3d = () => import("../plot3d/view.js");
  const states = new WeakMap();
  const finite = (v) => typeof v === "number" && Number.isFinite(v);

  // ---- 저장 명세 검사 ----
  function check(spec, prev) { // prev: 이미 저장된 명세 — 꾸밈 값 검사는 거기에 없던 새 값에만 건다(저장된 값은 build 처럼 무시)
    const s = spec ?? {};
    if (typeof s !== "object" || Array.isArray(s)) throw Error("그래프 설정이 올바르지 않습니다");
    if ("kind" in s && !KINDS.includes(s.kind)) throw Error(`지원하지 않는 그래프 종류 ${s.kind}`);
    if ("traces" in s) {
      if (!Array.isArray(s.traces)) throw Error("traces 는 배열이어야 합니다");
      s.traces.forEach((t, i) => {
        for (const a of ["x", "y"]) if ((a !== "x" || t?.x !== undefined || !stat(s.kind)) && (typeof t?.[a] !== "string" || !t[a].trim())) throw Error(`traces[${i}].${a} 는 비지 않은 식이어야 합니다`);
        if (t.z !== undefined && (typeof t.z !== "string" || !t.z.trim())) throw Error(`traces[${i}].z 는 비지 않은 식이어야 합니다`); // 필요한 종류에서 빠졌는지는 Rust 평가가 알려 준다
        if (t.axis !== undefined && t.axis !== "y" && t.axis !== "y2") throw Error(`traces[${i}].axis 는 y 또는 y2 여야 합니다`);
      });
    }
    if ("axes" in s && !isObj(s.axes)) throw Error("axes 는 객체여야 합니다");
    checkStyle(s, prev);
    if ("markers" in s) {
      if (!Array.isArray(s.markers)) throw Error("markers 는 배열이어야 합니다");
      if (s.markers.length > MAX_MARKERS) throw Error(`마커는 ${MAX_MARKERS}개까지 둘 수 있습니다`);
      s.markers.forEach((m, i) => {
        if (!finite(m?.x)) throw Error(`markers[${i}].x 는 유한한 수여야 합니다`);
        if (m.label !== undefined && typeof m.label !== "string") throw Error(`markers[${i}].label 은 글이어야 합니다`);
      });
    }
    return s;
  }
  // 차트 꾸미기·도면 위 그래프 값 검사(없는 키는 통과 — 옛 문서).
  function checkStyle(s, prev) {
    const fresh = (get) => !prev || JSON.stringify(get(s)) !== JSON.stringify(get(prev)), had = (f) => new Set((prev?.traces ?? []).map((t) => f(t?.style)));
    const lg = s.legend;
    if (isObj(lg)) {
      if (lg.show !== undefined && fresh((x) => x.legend?.show) && typeof lg.show !== "boolean") throw Error("legend.show 는 참·거짓이어야 합니다");
      if (lg.pos !== undefined && fresh((x) => x.legend?.pos) && !Object.hasOwn(LEGEND_POS, lg.pos)) throw Error("legend.pos 는 tl·tr·bl·br 중 하나여야 합니다");
    }
    for (const n of ["x", "y", "y2"]) {
      const a = s.axes?.[n];
      if (!isObj(a)) continue;
      if (a.minor !== undefined && fresh((x) => x.axes?.[n]?.minor) && typeof a.minor !== "boolean") throw Error(`axes.${n}.minor 는 참·거짓이어야 합니다`);
      if (a.fmt !== undefined && fresh((x) => x.axes?.[n]?.fmt) && !Object.hasOwn(FMT, a.fmt)) throw Error(`axes.${n}.fmt 는 auto·fixed·sci 중 하나여야 합니다`);
      if (a.digits !== undefined && fresh((x) => x.axes?.[n]?.digits) && !(Number.isInteger(a.digits) && a.digits >= 0 && a.digits <= DIGITS_MAX)) throw Error(`axes.${n}.digits 는 0~${DIGITS_MAX} 정수여야 합니다`);
    }
    const colors = had((st) => st?.color), widths = had((st) => st?.width);
    (s.traces ?? []).forEach((t, i) => {
      const st = t?.style;
      if (!isObj(st)) return;
      if (st.color !== undefined && !colors.has(st.color) && !(typeof st.color === "string" && /^#[0-9a-f]{6}$/i.test(st.color))) throw Error(`traces[${i}].style.color 는 #rrggbb 여야 합니다`);
      if (st.width !== undefined && !widths.has(st.width) && !(finite(st.width) && st.width >= WIDTH[0] && st.width <= WIDTH[1])) throw Error(`traces[${i}].style.width 는 ${WIDTH[0]}~${WIDTH[1]} 여야 합니다`);
    });
    const ov = s.axes?.overlay;
    if (ov !== undefined && fresh((x) => x.axes?.overlay) && !(isObj(ov) && typeof ov.drawing === "string" && ov.drawing)) throw Error("axes.overlay 는 {drawing: 도면 영역 id} 여야 합니다");
  }
  // Rust KindOp 는 알려진 키만 받는다.
  const pick = (spec) => Object.fromEntries(KEYS.filter((k) => spec && k in spec).map((k) => [k, spec[k]]));

  // ---- 통계 종류의 윤곽선 점열(NaN 쌍으로 도형을 끊는다) ----
  const outline = (base, pts) => ({ ...base, n: pts.length / 2, xy: Float64Array.from(pts) });
  const BREAK = [NaN, NaN];
  // 히스토그램: 경계 e(bins+1)·개수 c(bins) → 계단 윤곽 (e0,0) (e0,c0) (e1,c0) (e1,c1) … (eN,0)
  function histPoints(e, c) {
    const out = [e[0], 0];
    c.forEach((v, i) => out.push(e[i], v, e[i + 1], v));
    out.push(e[c.length], 0);
    return out;
  }
  // 막대: (x,y) 쌍마다 사각형. 폭 = 이웃 x 간격 최솟값의 0.8(하나뿐이면 0.8) [AI 제안], 바닥은 y=0. 유한하지 않은 쌍은 건너뛴다.
  function barPoints(xy) {
    const xs = [], bars = [];
    for (let i = 0; i < xy.length; i += 2) if (Number.isFinite(xy[i]) && Number.isFinite(xy[i + 1])) { xs.push(xy[i]); bars.push([xy[i], xy[i + 1]]); }
    const sorted = [...xs].sort((a, b) => a - b);
    let gap = Infinity;
    for (let i = 1; i < sorted.length; i++) if (sorted[i] > sorted[i - 1]) gap = Math.min(gap, sorted[i] - sorted[i - 1]);
    const h = (Number.isFinite(gap) ? gap : 1) * 0.4, out = [];
    for (const [x, y] of bars) out.push(x - h, 0, x - h, y, x + h, y, x + h, 0, x - h, 0, ...BREAK);
    return out;
  }
  // 상자: p 번째 상자(가운데 p, 반폭 0.3, 수염 끝 가로선 반폭 0.15) [AI 제안]. b = [아래 수염, Q1, 중앙값, Q3, 위 수염, 이상점…], 이상점은 짧은 가로선.
  function boxPoints(b, p) {
    const [wl, q1, med, q3, wh, ...outs] = b, w = 0.3, c = 0.15, out = [];
    out.push(p - w, q1, p + w, q1, p + w, q3, p - w, q3, p - w, q1, ...BREAK, p - w, med, p + w, med, ...BREAK);
    out.push(p, q1, p, wl, ...BREAK, p - c, wl, p + c, wl, ...BREAK, p, q3, p, wh, ...BREAK, p - c, wh, p + c, wh, ...BREAK);
    for (const o of outs) out.push(p - c, o, p + c, o, ...BREAK);
    return out;
  }

  // ---- 이진 프레임 (Rust plot.rs encode 와 같은 모양) ----
  function decode(buf) {
    const bytes = buf instanceof Uint8Array ? buf : new Uint8Array(buf);
    if (bytes.length < 8 || String.fromCharCode(...bytes.subarray(0, 4)) !== "PLT1") throw Error("그래프 프레임이 아닙니다");
    const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
    const len = view.getUint32(4, true);
    if (8 + len > bytes.length) throw Error("그래프 프레임 머리가 잘렸습니다");
    const head = JSON.parse(new TextDecoder().decode(bytes.subarray(8, 8 + len)));
    let at = Math.ceil((8 + len) / 8) * 8;
    const take = (n) => {
      const end = at + n * 8;
      if (!(n >= 0) || end > bytes.length) throw Error("그래프 프레임 자료가 잘렸습니다");
      const out = new Float64Array(n);
      for (let i = 0; i < n; i++) out[i] = view.getFloat64(at + i * 8, true); // 정렬과 무관하게 읽는다
      at = end;
      return out;
    };
    // 계열 본문: n = xy 쌍 · nx·ny = 격자(x, y, z 행 우선) · n3 = (x,y,z) 묶음 (Rust plot.rs 머리 설명)
    const series = (head.series ?? []).map((s, si) => {
      const base = { name: s.name ?? null, axis: s.axis ?? "y", style: s.style ?? null };
      if (s.bins !== undefined) { const edges = take(s.bins + 1), counts = take(s.bins); return outline(base, histPoints(edges, counts)); }
      if (s.out !== undefined) return outline(base, boxPoints(take(5 + s.out), si + 1));
      if (s.nx !== undefined) {
        const x = take(s.nx), y = take(s.ny), flat = take(s.nx * s.ny);
        return { ...base, n: flat.length, grid: { x, y, z: Array.from({ length: s.ny }, (_, j) => flat.subarray(j * s.nx, (j + 1) * s.nx)) } };
      }
      if (s.n3 !== undefined) {
        const t = take(s.n3 * 3), col = (k) => Float64Array.from({ length: s.n3 }, (_, i) => t[3 * i + k]);
        return { ...base, n: s.n3, x: col(0), y: col(1), z: col(2) };
      }
      const xy = take(s.n * 2);
      return head.kind === "bar" ? outline(base, barPoints(xy)) : { ...base, n: s.n, xy };
    });
    const { x = "", y = "", y2 = "", z = "" } = head.units ?? {};
    return { kind: head.kind ?? "xy", units: { x, y, y2, z }, axes: head.axes ?? {}, legend: head.legend ?? null, markers: Array.isArray(head.markers) ? head.markers : [], series };
  }

  // ---- 축 ----
  const axisLabel = (label, unit) => (label && unit ? `${label} [${unit}]` : unit ? `[${unit}]` : label || "");
  const cfgOf = (frame, name) => (frame.axes && typeof frame.axes[name] === "object" && frame.axes[name]) || {};
  const hasY2 = (frame) => frame.series.some((s) => s.axis === "y2");
  const axisNames = (frame) => (hasY2(frame) ? ["x", "y", "y2"] : ["x", "y"]);

  // 유한한(로그면 양수인) 점의 최소·최대. 없으면 null. NaN·Infinity 는 건너뛴다.
  function extent(frame, name) {
    const log = !!cfgOf(frame, name).log, k = name === "x" ? 0 : 1;
    let lo = Infinity, hi = -Infinity;
    for (const s of frame.series) {
      if (name !== "x" && s.axis !== name) continue;
      for (let i = k; i < s.xy.length; i += 2) {
        const v = s.xy[i];
        if (!Number.isFinite(v) || (log && v <= 0)) continue;
        if (v < lo) lo = v;
        if (v > hi) hi = v;
      }
    }
    const ob = frame.overlay?.bounds; // 도면 위 그래프: 도면 범위도 보이는 범위에 든다
    if (ob && !log && (name === "x" || name === "y")) {
      const [a, b] = name === "x" ? [ob[0], ob[2]] : [ob[1], ob[3]];
      lo = Math.min(lo, a); hi = Math.max(hi, b);
    }
    return lo <= hi ? [lo, hi] : null;
  }
  // 확대 전 기본 범위: 저장된 min·max 가 먼저, 없으면 자료 범위 + 5 % 여백(G1 autoRange 와 같다).
  function baseRange(frame, name) {
    const r = rawRange(frame, name), o = frame.overlay;
    const fixed = (n) => finite(cfgOf(frame, n).min) || finite(cfgOf(frame, n).max) || cfgOf(frame, n).log;
    if (!o?.box || (name !== "x" && name !== "y") || fixed("x") || fixed("y")) return r;
    // 도면은 mm 대 mm 가 같아야 하므로(가로·세로 같은 배율) 덜 긴 쪽 범위를 가운데 기준으로 늘린다.
    const [x0, x1] = rawRange(frame, "x"), [y0, y1] = rawRange(frame, "y"), k = Math.max((x1 - x0) / o.box.w, (y1 - y0) / o.box.h);
    const [lo, hi] = name === "x" ? [x0, x1] : [y0, y1], half = (k * (name === "x" ? o.box.w : o.box.h)) / 2, c = (lo + hi) / 2;
    return [c - half, c + half];
  }
  function rawRange(frame, name) {
    const cfg = cfgOf(frame, name), log = !!cfg.log, e = extent(frame, name);
    let [lo, hi] = e ?? (log ? [1, 10] : [0, 1]);
    if (e) {
      const t = log ? Math.log10 : (v) => v, u = log ? (v) => 10 ** v : (v) => v;
      let [a, b] = [t(lo), t(hi)];
      if (a === b) { a -= 1; b += 1; } else { const p = (b - a) * 0.05; a -= p; b += p; }
      [lo, hi] = [u(a), u(b)];
    }
    return [finite(cfg.min) ? cfg.min : lo, finite(cfg.max) ? cfg.max : hi];
  }
  const rangeOf = (frame, view, name) => view?.[name] ?? baseRange(frame, name);

  // G1 명세. view = { x?:[min,max], y?, y2? } 확대 상태. size 기본 640x360.
  const colorOf = (s) => {
    const st = typeof s.style === "string" ? { kind: s.style } : s.style && typeof s.style === "object" ? s.style : {};
    return typeof st.color === "string" && /^#[0-9a-f]{6}$/i.test(st.color) ? st.color : undefined;
  };
  const titleOf = (frame) => (frame.legend && typeof frame.legend === "object" && typeof frame.legend.title === "string" ? { title: frame.legend.title } : {});
  // 극좌표·등고선·3D 명세(web/plot kinds.js·web/plot3d model.js 의 spec). 확대 상태(view)는 xy·scatter 만 쓴다.
  function buildOther(frame, size) {
    const { kind, series } = frame;
    if (is3d(kind)) {
      if (kind === "surface") return { kind, grid: series[0]?.grid };
      return { kind, series: series.map((s) => ({ x: s.x, y: s.y, z: s.z, name: s.name ?? undefined, color: colorOf(s) })) };
    }
    const spec = { kind, width: size.width, height: size.height, series: [], ...titleOf(frame) };
    if (kind === "polar") {
      spec.series = series.map((s) => ({ theta: s.xy.filter((_, i) => i % 2 === 0), r: s.xy.filter((_, i) => i % 2 === 1), name: s.name ?? undefined, color: colorOf(s) }));
    } else if (series[0]) { // contour: 계열 하나의 격자
      delete spec.series;
      spec.grid = series[0].grid;
      spec.x = { label: axisLabel(cfgOf(frame, "x").label, frame.units.x) };
      spec.y = { label: axisLabel(cfgOf(frame, "y").label, frame.units.y) };
    } else Object.assign(spec, { kind: undefined, x: { min: 0, max: 1 }, y: { min: 0, max: 1 } }); // 빈 등고선은 빈 틀
    return spec;
  }

  function build(frame, view = {}, size = SIZE) {
    if (!interactive(frame.kind)) return buildOther(frame, size);
    const axis = (name) => {
      const cfg = cfgOf(frame, name), [min, max] = rangeOf(frame, view, name);
      const out = { min, max, log: !!cfg.log, label: axisLabel(cfg.label ?? DEFAULT_LABEL[frame.kind]?.[name], frame.units[name]) };
      if (typeof cfg.minor === "boolean") out.minor = cfg.minor;
      if (cfg.fmt === "fixed" || cfg.fmt === "sci") Object.assign(out, { fmt: cfg.fmt, digits: Number.isInteger(cfg.digits) && cfg.digits >= 0 && cfg.digits <= DIGITS_MAX ? cfg.digits : 2 }); // [AI 제안] 자릿수 기본 2
      return out;
    };
    const spec = { width: size.width, height: size.height, x: axis("x"), y: axis("y"), series: [] };
    if (hasY2(frame)) spec.y2 = axis("y2");
    const lg = frame.legend;
    if (isObj(lg) && typeof lg.title === "string") spec.title = lg.title;
    if (isObj(lg) && (lg.show === false || Object.hasOwn(LEGEND_POS, lg.pos))) spec.legend = { show: lg.show !== false, pos: Object.hasOwn(LEGEND_POS, lg.pos) ? lg.pos : "tl" };
    frame.series.forEach((s, i) => {
      const style = typeof s.style === "string" ? { kind: s.style } : s.style && typeof s.style === "object" ? s.style : {};
      const kind = style.kind === "scatter" || style.kind === "line" ? style.kind : frame.kind === "scatter" ? "scatter" : "line";
      const out = { xy: s.xy, kind, axis: s.axis, name: s.name ?? undefined };
      if (typeof style.color === "string" && /^#[0-9a-f]{6}$/i.test(style.color)) out.color = style.color;
      if (finite(style.size) && style.size > 0) out.size = style.size;
      if (finite(style.width) && style.width >= WIDTH[0] && style.width <= WIDTH[1]) out.width = style.width;
      spec.series.push(out);
    });
    return spec;
  }

  // ---- 확대·이동 ----
  const lin = (log) => (log ? [Math.log10, (v) => 10 ** v] : [(v) => v, (v) => v]);
  // 커서 위치(fx: 왼→오른, fy: 아래→위, 0..1)를 고정하고 factor(<1 확대, >1 축소) 배로 범위를 바꾼다. 한계는 기본 범위의 [MIN_SPAN, MAX_SPAN] 배.
  function zoom(frame, view, { fx = 0.5, fy = 0.5, factor }) {
    if (!(factor > 0) || !Number.isFinite(factor)) throw Error("확대 배율은 양수여야 합니다");
    const next = { ...view };
    for (const name of axisNames(frame)) {
      const [t, u] = lin(!!cfgOf(frame, name).log), f = name === "x" ? fx : fy;
      const [a0, b0] = baseRange(frame, name).map(t), [a, b] = rangeOf(frame, view, name).map(t);
      const c = a + (b - a) * f, base = b0 - a0;
      let span = (b - a) * factor;
      span = Math.min(Math.max(span, base * MIN_SPAN), base * MAX_SPAN);
      const lo = c - f * span;
      next[name] = [u(lo), u(lo + span)];
    }
    return next;
  }
  // 화면에서 (dx, dy) 만큼(그림 영역 폭·높이의 비율, 오른쪽·아래가 +) 끌었을 때의 범위.
  function pan(frame, view, { dx = 0, dy = 0 }) {
    const next = { ...view };
    for (const name of axisNames(frame)) {
      const [t, u] = lin(!!cfgOf(frame, name).log), [a, b] = rangeOf(frame, view, name).map(t);
      const d = name === "x" ? -dx * (b - a) : dy * (b - a);
      next[name] = [u(a + d), u(b + d)];
    }
    return next;
  }
  const resetView = () => ({});

  // ---- 추적 ----
  // 데이터 좌표 (x, y?)에 가장 가까운 점. 거리는 보이는 범위로 나눈 값(y 를 주지 않으면 x 만). 점이 없으면 null.
  function nearest(frame, view, x, y) {
    const sx = Math.abs(rangeOf(frame, view, "x")[1] - rangeOf(frame, view, "x")[0]) || 1;
    let best = null;
    frame.series.forEach((s, si) => {
      const [a, b] = rangeOf(frame, view, s.axis), sy = Math.abs(b - a) || 1;
      for (let i = 0; i < s.n; i++) {
        const px = s.xy[2 * i], py = s.xy[2 * i + 1];
        if (!Number.isFinite(px) || !Number.isFinite(py)) continue;
        const dx = (px - x) / sx, dy = y === undefined ? 0 : (py - y) / sy, d = dx * dx + dy * dy;
        if (!best || d < best.d) best = { d, series: si, index: i, x: px, y: py, axis: s.axis, name: s.name };
      }
    });
    if (best) delete best.d;
    return best;
  }
  const fmt = (v) => String(Number(v.toPrecision(6)));
  const readout = (frame, hit) => {
    if (!hit) return "";
    const ux = frame.units.x, uy = frame.units[hit.axis];
    return `${hit.name ?? `계열 ${hit.series + 1}`}: x = ${fmt(hit.x)}${ux ? ` ${ux}` : ""}, y = ${fmt(hit.y)}${uy ? ` ${uy}` : ""}`;
  };

  // ---- 도면 위 그래프 ----
  // 도면 영역 본문의 도형 범위 [x0, y0, x1, y1](도면 좌표 mm, y 위쪽 +). 도형이 없으면 null. 여백은 web/regions/drawing.js svg() 와 같은 10 %.
  function shapeBounds(spec) {
    const pts = [];
    for (const sh of spec?.shapes ?? []) {
      if (sh.c) pts.push([sh.c[0] - sh.r, sh.c[1] - sh.r], [sh.c[0] + sh.r, sh.c[1] + sh.r]);
      else pts.push(sh.p1, sh.p2, ...(sh.at ? [sh.at] : []));
    }
    if (!pts.length || pts.some((q) => !Array.isArray(q) || !q.every(finite))) return null;
    const xs = pts.map((q) => q[0]), ys = pts.map((q) => q[1]), x = Math.min(...xs), y = Math.min(...ys);
    const w = Math.max(...xs) - x, h = Math.max(...ys) - y, pad = Math.max(w, h, 1) / 10;
    return [x - pad, y - pad, x + Math.max(w, 1) + pad, y + Math.max(h, 1) + pad];
  }
  // 그림 영역(px) 크기: web/plot/model.js layout 과 같은 여백(좌 56·우 16(이중 Y 56)·위 16(제목 28)·아래 40).
  const plotBox = (frame, size) => ({ w: Math.max(1, size.width - 56 - (hasY2(frame) ? 56 : 16)), h: Math.max(1, size.height - (isObj(frame.legend) && frame.legend.title ? 28 : 16) - 40) });
  // 프레임에 도면(그 영역의 본문)을 얹은 사본. 도면이 없거나 도형이 없으면 프레임 그대로.
  // values: 도면 영역 결과의 라벨·구동 식 값(도면 영역 화면과 같게). 로그 축이면 도면을 안 깔므로 범위에도 넣지 않는다.
  function withOverlay(frame, drawing, size, values = []) {
    const bounds = drawing && shapeBounds(drawing);
    if (!bounds || !interactive(frame.kind) || cfgOf(frame, "x").log || cfgOf(frame, "y").log) return frame;
    return { ...frame, overlay: { drawing, values, bounds, box: plotBox(frame, size) } };
  }
  // 보이는 범위(model.ax)에 맞춘 도면 SVG 요소: 그림 영역 자리에 가로·세로 배율 그대로 늘려 놓는다. 로그 축이면 null.
  function backdropEl(doc, overlay, model) {
    const { rect: r, ax } = model;
    if (ax.x.log || ax.y.log || !root.padDrawing) return null;
    const el = root.padDrawing.svg(doc, overlay.drawing, overlay.values ?? [], [ax.x.min, -ax.y.max, ax.x.max - ax.x.min, ax.y.max - ax.y.min]);
    for (const [k, v] of Object.entries({ x: r.x, y: r.y, width: r.w, height: r.h, preserveAspectRatio: "none" })) el.setAttribute(k, String(v));
    Object.assign(el.style, { position: "absolute", left: `${r.x}px`, top: `${r.y}px`, width: `${r.w}px`, height: `${r.h}px` });
    return el;
  }

  // ---- 차트 꾸미기: 패널 값(d) ↔ 저장 명세 ----
  // d = { title, xLabel, yLabel, legendShow, legendPos, minor, fmt, digits, overlay, traces:[{color?, width?}] }. 기본값과 같은 것은 키를 남기지 않는다(옛 문서와 똑같이 저장).
  function decorOf(spec) {
    const lg = isObj(spec.legend) ? spec.legend : {}, ax = (n) => (isObj(spec.axes?.[n]) ? spec.axes[n] : {});
    return {
      title: typeof lg.title === "string" ? lg.title : "", xLabel: ax("x").label ?? "", yLabel: ax("y").label ?? "",
      legendShow: lg.show !== false, legendPos: Object.hasOwn(LEGEND_POS, lg.pos) ? lg.pos : "tl",
      minor: ax("x").minor === true || ax("y").minor === true, fmt: ax("x").fmt ?? ax("y").fmt ?? "auto", digits: ax("x").digits ?? ax("y").digits ?? 2,
      overlay: spec.axes?.overlay?.drawing ?? "",
      traces: (spec.traces ?? []).map((t) => (isObj(t.style) ? { color: t.style.color, width: t.style.width } : {})),
    };
  }
  // 판에서 바뀐 항목(d 가 decorOf(spec) 와 다른 것)만 고친다 — 손대지 않은 항목은 저장값 그대로(문자열 style·minor:false 같은 옛 모양 보존).
  function decorate(spec, d) {
    const base = decorOf(spec), out = { ...pick(spec) }, put = (o, k, v, keep) => (keep ? (o[k] = v) : delete o[k]), diff = (k) => JSON.stringify(d[k]) !== JSON.stringify(base[k]);
    const lg = { ...(isObj(spec.legend) ? spec.legend : {}) };
    if (diff("title")) put(lg, "title", d.title, !!d.title);
    if (diff("legendShow")) put(lg, "show", false, d.legendShow === false);
    if (diff("legendPos")) put(lg, "pos", d.legendPos, Object.hasOwn(LEGEND_POS, d.legendPos) && d.legendPos !== "tl");
    put(out, "legend", lg, Object.keys(lg).length > 0);
    const axes = { ...(isObj(spec.axes) ? spec.axes : {}) }, names = ["x", "y", ...((spec.traces ?? []).some((t) => t.axis === "y2") ? ["y2"] : [])];
    for (const n of names) {
      const a = { ...(isObj(axes[n]) ? axes[n] : {}) };
      if (n !== "y2" && diff(n === "x" ? "xLabel" : "yLabel")) put(a, "label", n === "x" ? d.xLabel : d.yLabel, !!(n === "x" ? d.xLabel : d.yLabel));
      if (diff("minor")) put(a, "minor", true, !!d.minor);
      if (diff("fmt") || diff("digits")) { put(a, "fmt", d.fmt, d.fmt === "fixed" || d.fmt === "sci"); put(a, "digits", d.digits, d.fmt === "fixed" || d.fmt === "sci"); }
      put(axes, n, a, Object.keys(a).length > 0);
    }
    if (diff("overlay")) put(axes, "overlay", { drawing: d.overlay }, !!d.overlay);
    put(out, "axes", axes, Object.keys(axes).length > 0);
    if (out.traces) out.traces = out.traces.map((t, i) => {
      const dt = d.traces?.[i], bt = base.traces[i] ?? {};
      if (!dt || (dt.color === bt.color && dt.width === bt.width)) return t;
      const st = { ...(isObj(t.style) ? t.style : typeof t.style === "string" ? { kind: t.style } : {}) }, nt = { ...t };
      if (dt.color !== bt.color) put(st, "color", dt.color, !!dt.color);
      if (dt.width !== bt.width) put(st, "width", dt.width, finite(dt.width));
      put(nt, "style", st, Object.keys(st).length > 0);
      return nt;
    });
    return check(out, spec);
  }

  // ---- 마커 (저장 명세를 새로 만들어 돌려준다) ----
  function addMarker(spec, x, label) {
    if (!finite(x)) throw Error("마커 위치는 유한한 수여야 합니다");
    const markers = [...(spec.markers ?? [])];
    if (markers.length >= MAX_MARKERS) throw Error(`마커는 ${MAX_MARKERS}개까지 둘 수 있습니다`);
    markers.push(label ? { x: Number(x.toPrecision(8)), label } : { x: Number(x.toPrecision(8)) });
    return { ...pick(spec), markers };
  }
  function removeMarker(spec, index) {
    const markers = spec.markers ?? [];
    if (!Number.isInteger(index) || index < 0 || index >= markers.length) throw Error("없는 마커입니다");
    return { ...pick(spec), markers: markers.filter((_, i) => i !== index) };
  }
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);
  // 마커 세로선 SVG 조각(G1 model 의 그림 영역·x 축 사용). 범위 밖 마커는 그리지 않는다.
  function markersSvg(model, markers) {
    const { rect: r, ax } = model, out = [];
    (markers ?? []).forEach((m, i) => {
      if (!finite(m?.x)) return;
      const t = ax.x.t(m.x);
      if (!Number.isFinite(t) || t < ax.x.tmin || t > ax.x.tmax) return;
      const px = Math.round((r.x + ((t - ax.x.tmin) / (ax.x.tmax - ax.x.tmin)) * r.w) * 100) / 100;
      out.push(`<g class="marker" data-index="${i}"><line x1="${px}" y1="${r.y}" x2="${px}" y2="${r.y + r.h}" stroke="#da1e28" stroke-dasharray="4 3"/>${m.label ? `<text x="${px + 3}" y="${r.y + 11}" font-size="11" fill="#da1e28" font-family="Pretendard, sans-serif">${esc(m.label)}</text>` : ""}</g>`);
    });
    return out.join("");
  }

  // ---- G1 불러오기·인쇄 SVG ----
  let g1;
  const loadG1 = () => (g1 ??= Promise.all([import("../plot/model.js"), import("../plot/svg.js")]).then(([m, s]) => ({ prepare: m.prepare, exportSvg: s.exportSvg })));
  // 인쇄용 SVG 문자열(흰 배경·축·단위 라벨·벡터 자료·마커). 자료가 없어도 축 틀은 그린다. 인쇄 쪽이 부른다.
  // drawing: 도면 위 그래프일 때 그 도면 영역의 본문(spec). 없으면 axes.overlay 가 있어도 도면 없이 그린다.
  async function printSvg(frame, { view = {}, width = 640, height = 360, drawing, values } = {}) {
    if (is3d(frame.kind)) throw Error("3D 그래프는 SVG 로 낼 수 없습니다 — snapshot3d 로 그림 한 장을 받으세요");
    const { prepare, exportSvg } = await loadG1();
    const shown = withOverlay(frame, drawing, { width, height }, values), spec = build(shown, view, { width, height }), model = prepare(spec);
    if (shown.overlay) {
      try { const el = backdropEl(root.document, shown.overlay, model); if (el) spec.backdrop = new root.XMLSerializer().serializeToString(el); } catch (e) { void e; } // 도면을 못 그려도 그래프는 낸다
    }
    const svg = exportSvg(model);
    return interactive(frame.kind) ? svg.replace(/<\/svg>\s*$/, `${markersSvg(model, frame.markers)}</svg>`) : svg;
  }
  // 3D 인쇄용: 숨긴 자리에 한 번 그려 캔버스 그림(data:image/png)을 받는다. 인쇄 쪽이 region.plotImage 로 건넨다. WebGL 을 못 쓰면 던진다.
  async function snapshot3d(frame, { width = SIZE.width, height = SIZE.height } = {}) {
    const doc = root.document, host = doc.createElement("div");
    Object.assign(host.style, { position: "fixed", left: "-10000px", top: "0", width: `${width}px`, height: `${height}px` });
    doc.body.append(host);
    let view;
    try {
      view = (await load3d()).create(host, build(frame, {}, { width, height }));
      return view.canvas.toDataURL("image/png"); // create 가 같은 일손 안에서 그렸으므로 버퍼가 살아 있다
    } finally { view?.dispose(); host.remove(); }
  }

  // ---- 화면 연결 ----
  const el = (doc, tag, text) => { const e = doc.createElement(tag); if (text !== undefined) e.textContent = text; return e; };
  const status = (s, text, alert) => { s.status.textContent = text; s.status.setAttribute("role", alert ? "alert" : "status"); };

  async function refresh(s) {
    if (typeof s.row.bin !== "function") return status(s, "이 화면에서는 아직 그래프 자료를 받을 수 없습니다", true);
    try {
      s.frame = decode(await s.row.bin("frame"));
      s.error = "";
      status(s, s.frame.series.length ? "" : "(그릴 계열이 없습니다 — 아래에서 식을 더하세요)", false);
    } catch (e) { s.error = String(e.message || e); s.frame = null; status(s, s.error, true); }
    return paint(s);
  }
  // 3D 그림은 영역이 사라지면(떼어지면) 치운다 — 종류 등록표에 치우는 자리가 없어 DOM 을 지켜본다.
  function stop3d(s) {
    s.watch?.disconnect(); s.watch = null;
    s.v3?.dispose(); s.v3 = null;
  }
  function watch3d(s, doc) {
    if (typeof MutationObserver !== "function" || !doc.body) return;
    s.watch = new MutationObserver(() => { if (!s.stage.isConnected) stop3d(s); });
    s.watch.observe(doc.body, { childList: true, subtree: true });
  }
  const unitsLine = (u) => [["x", u.x], ["y", u.y], ["z", u.z]].filter(([, v]) => v).map(([k, v]) => `${k} [${v}]`).join(" · ");
  async function paint3d(s, seq) {
    try {
      const { create } = await load3d();
      if (seq !== s.seq) return;
      const spec = build(s.frame);
      if (s.v3) s.v3.update(spec); else { s.v3 = create(s.host3d, spec); watch3d(s, s.row.body.ownerDocument || root.document); }
      s.readout.textContent = unitsLine(s.frame.units);
    } catch (e) { stop3d(s); status(s, `3D 그래프를 그리지 못했습니다: ${e.message || e}`, true); }
  }
  async function paint(s) {
    const seq = s.seq = (s.seq ?? 0) + 1;
    const three = !!s.frame && is3d(s.frame.kind);
    s.stage.dataset.kind = s.frame?.kind ?? s.spec.kind ?? "xy";
    for (const e of [s.canvas, s.axes, s.top]) e.hidden = three;
    s.host3d.hidden = !three;
    if (!three) stop3d(s);
    if (!s.frame || !interactive(s.frame.kind)) s.model = null; // 옛 종류의 확대·마커 계산이 남지 않게
    s.under.innerHTML = "";
    if (s.frame && interactive(s.frame.kind)) { // 도면 위 그래프: 고른 도면 영역의 지금 본문을 얹는다(없어졌으면 도면 없이)
      const f = { ...s.frame }; delete f.overlay;
      const d = s.row.drawings?.().find((x) => x.id === s.spec.axes?.overlay?.drawing);
      s.frame = withOverlay(f, d?.spec, SIZE, d?.values);
    }
    if (three) return paint3d(s, seq);
    if (!s.frame || typeof Worker === "undefined") { s.top.innerHTML = ""; return; }
    const { PlotClient } = await import("../plot/client.js");
    if (seq !== s.seq) return;
    s.client ??= root.__padPlotClient ??= new PlotClient();
    const spec = build(s.frame, s.view, SIZE);
    spec.series = spec.series?.map((x) => (x.xy ? { ...x, xy: x.xy.slice() } : x)); // 이진 전송으로 비워지므로 사본
    s.client.render(s.id, { canvas: s.canvas, overlay: s.axes }, spec);
    if (!interactive(s.frame.kind)) { s.model = null; s.top.innerHTML = ""; return; } // 극좌표·등고선은 확대·마커 없음
    const { prepare } = await loadG1();
    if (seq !== s.seq) return;
    s.model = prepare(spec);
    s.top.innerHTML = markersSvg(s.model, s.frame.markers);
    if (s.frame.overlay) {
      try { const el = backdropEl(s.row.body.ownerDocument || root.document, s.frame.overlay, s.model); if (el) s.under.append(el); } catch (e) { status(s, `도면을 그리지 못했습니다: ${e.message || e}`, true); }
    }
  }
  function pointer(s, e) {
    const b = s.stage.getBoundingClientRect(), r = s.model.rect;
    const px = e.clientX - b.left - r.x, py = e.clientY - b.top - r.y;
    return { fx: px / r.w, fy: 1 - py / r.h, inside: px >= 0 && py >= 0 && px <= r.w && py <= r.h };
  }
  function save(s, spec) {
    const op = { op: "kind", kind: "plot", region: s.row.view.id, spec: check(pick(spec), s.spec) };
    if (typeof s.row.edit !== "function") { status(s, "이 화면에서는 아직 그래프를 저장할 수 없습니다", true); return Promise.resolve(false); }
    return Promise.resolve(s.row.edit(op)).then((ok) => {
      if (ok !== true) throw Error("저장하지 못했습니다. 다시 시도하세요");
      s.spec = op.spec; status(s, "저장됨", false); return true;
    }).catch((e) => { status(s, String(e.message || e), true); return false; });
  }
  function bind(s) {
    const { stage } = s;
    stage.addEventListener("wheel", (e) => {
      if (!s.model) return;
      const p = pointer(s, e); if (!p.inside) return;
      e.preventDefault();
      s.view = zoom(s.frame, s.view, { fx: p.fx, fy: p.fy, factor: e.deltaY < 0 ? WHEEL : 1 / WHEEL });
      paint(s);
    }, { passive: false });
    stage.addEventListener("pointerdown", (e) => { if (s.model && pointer(s, e).inside) s.drag = { x: e.clientX, y: e.clientY }; });
    stage.addEventListener("pointerup", () => { s.drag = null; });
    stage.addEventListener("pointermove", (e) => {
      if (!s.model) return;
      if (s.drag) {
        const r = s.model.rect;
        s.view = pan(s.frame, s.view, { dx: (e.clientX - s.drag.x) / r.w, dy: (e.clientY - s.drag.y) / r.h });
        s.drag = { x: e.clientX, y: e.clientY };
        paint(s);
        return;
      }
      const p = pointer(s, e);
      if (!p.inside) { s.readout.textContent = ""; return; }
      const [x0, x1] = rangeOf(s.frame, s.view, "x");
      s.readout.textContent = readout(s.frame, nearest(s.frame, s.view, x0 + p.fx * (x1 - x0)));
    });
    stage.addEventListener("dblclick", (e) => {
      if (!s.model) return;
      const p = pointer(s, e); if (!p.inside) return;
      const [x0, x1] = rangeOf(s.frame, s.view, "x");
      try { save(s, addMarker(s.spec, x0 + p.fx * (x1 - x0))).then((ok) => ok && refresh(s)); } catch (err) { status(s, err.message, true); }
    });
  }

  function draw(row) {
    const doc = row.body.ownerDocument || root.document;
    row.mode = "keep"; // 앱의 수식 편집기에 그래프 op 를 보내지 않는다.
    const s = { row, id: `plot-${row.view.id}`, spec: row.view.spec || {}, view: {}, frame: null, error: "" };
    s.stage = el(doc, "div");
    Object.assign(s.stage.style, { position: "relative", width: `${SIZE.width}px`, height: `${SIZE.height}px`, maxWidth: "100%", touchAction: "none" });
    s.canvas = el(doc, "canvas");
    s.host3d = el(doc, "div");
    Object.assign(s.host3d.style, { position: "absolute", inset: "0" });
    s.host3d.hidden = true;
    s.axes = el(doc, "div");
    s.top = el(doc, "div");
    s.under = el(doc, "div"); // 도면 위 그래프의 도면 그림(캔버스 뒤)
    s.canvas.style.position = "relative"; // 겹침 순서: 도면 < 캔버스 < 축·마커
    for (const layer of [s.under, s.axes, s.top]) Object.assign(layer.style, { position: "absolute", inset: "0", pointerEvents: "none" });
    s.canvas.setAttribute("role", "img");
    s.canvas.setAttribute("aria-label", "그래프");
    s.stage.append(s.under, s.canvas, s.axes, s.top, s.host3d);
    s.readout = el(doc, "p");
    s.readout.setAttribute("aria-live", "polite");
    s.status = el(doc, "p");
    const reset = el(doc, "button", "보기 되돌리기");
    reset.type = "button";
    reset.onclick = () => { s.view = resetView(); paint(s); };
    // 종류 고르기: 키보드로 고를 수 있는 <select> 하나 → op 한 번. 저장이 안 되면 원래 종류로 되돌린다.
    s.kind = el(doc, "select");
    s.kind.setAttribute("aria-label", "그래프 종류");
    for (const k of KINDS) { const o = el(doc, "option", KIND_LABEL[k]); o.value = k; s.kind.append(o); }
    const sync = () => {
      const k = s.spec.kind ?? "xy";
      s.deco?.fill();
      s.rebuild?.();
      s.kind.value = k;
      reset.hidden = !interactive(k);
      for (const r of s.rows.children) for (const i of r.querySelectorAll("input")) fit(i, k);
    };
    s.sync = sync;
    s.kind.onchange = () => {
      const kind = s.kind.value;
      try { save(s, { ...pick(s.spec), kind }).then((ok) => { if (!ok) return sync(); s.view = resetView(); sync(); refresh(s); }); } catch (e) { status(s, e.message, true); sync(); }
    };
    s.rows = el(doc, "div");
    s.rows.className = "traces";
    const add = el(doc, "button", "계열 더하기"), apply = el(doc, "button", "그래프 적용");
    add.type = apply.type = "button";
    const line = (t = {}, src) => {
      const r = el(doc, "div");
      r.className = "trace";
      const field = (key, label) => { const i = el(doc, "input"); i.type = "text"; i.value = t[key] ?? ""; i.dataset.orig = i.value; i.dataset.key = key; i.setAttribute("aria-label", label); return i; };
      const del = el(doc, "button", "빼기"); del.type = "button"; del.onclick = () => r.remove();
      const zf = field("z", "z 식");
      r.append(field("x", "x 식"), field("y", "y 식"), zf, field("name", "이름"), del);
      r.querySelectorAll("input").forEach((i) => fit(i, s.spec.kind));
      if (src !== undefined) r.dataset.src = String(src); // 계열 줄은 사본을 안 들고 저장된 계열의 번호만 — 꾸미기·undo 로 바뀐 값은 그래프 적용 때 s.spec 에서 읽는다
      return r;
    };
    // 줄은 늘 저장 본문 s.spec.traces 에서 다시 만든다(update·sync·저장 뒤). 판에 고친 칸(값·줄 더함·뺌)이 있을 때만 sync 가 건너뛰고, 그때 적용은 아래 검사가 막는다.
    const build = () => { s.rows.replaceChildren(...(s.spec.traces ?? []).map((t, i) => line(t, i))); s.built = { spec: s.spec, rows: [...s.rows.children] }; };
    const dirty = () => { const cur = [...s.rows.children]; return cur.length !== s.built.rows.length || cur.some((r, k) => r !== s.built.rows[k] || [...r.querySelectorAll("input")].some((i) => i.value !== i.dataset.orig)); };
    s.rebuild = () => { if (!dirty()) build(); };
    build();
    add.onclick = () => s.rows.append(line());
    apply.onclick = () => {
      if (JSON.stringify(s.built.spec.traces ?? []) !== JSON.stringify(s.spec.traces ?? [])) { build(); return status(s, "다른 곳에서 계열이 바뀌어 줄을 새로 불렀습니다. 확인한 뒤 다시 적용하세요", true); }
      const traces = [...s.rows.children].map((r) => {
        const t = { ...(r.dataset.src === undefined ? {} : s.spec.traces?.[Number(r.dataset.src)]) };
        for (const i of r.querySelectorAll("input")) if (i.value.trim()) t[i.dataset.key] = i.value.trim(); else delete t[i.dataset.key];
        return t;
      }), next = { ...pick(s.spec), traces };
      if (JSON.stringify(next) === JSON.stringify(pick(s.spec))) return status(s, "바뀐 것이 없습니다", false);
      try { save(s, next).then((ok) => { if (!ok) return; build(); refresh(s); }); } catch (e) { status(s, e.message, true); }
    };
    s.deco = decoPanel(s, doc);
    row.body.append(s.stage, s.readout, s.status, s.kind, reset, s.rows, add, apply, s.deco.box);
    sync();
    states.set(row, s);
    bind(s);
    refresh(s);
  }
  // 차트 꾸미기 판(영역 안 접이식): 제목·축 이름·범례·부 격자·숫자 서식·계열 색·굵기·도면. '꾸미기 적용' 한 번 = op 하나.
  function decoPanel(s, doc) {
    const box = el(doc, "details"), sum = el(doc, "summary", "차트 꾸미기");
    box.className = "chart-style";
    const inp = (type, label, extra = {}) => { const i = el(doc, "input"); i.type = type; i.setAttribute("aria-label", label); Object.assign(i, extra); return i; };
    const choose = (label, map) => { const e = el(doc, "select"); e.setAttribute("aria-label", label); fillOptions(e, Object.entries(map)); return e; };
    const fillOptions = (e, pairs) => { e.innerHTML = ""; e.append(...pairs.map(([v, t]) => { const o = el(doc, "option", t); o.value = v; return o; })); };
    const f = {
      title: inp("text", "제목"), xLabel: inp("text", "x축 이름"), yLabel: inp("text", "y축 이름"),
      legendShow: inp("checkbox", "범례 보이기"), legendPos: choose("범례 위치", LEGEND_POS),
      minor: inp("checkbox", "부 격자"), fmt: choose("축 숫자 서식", FMT), digits: inp("number", "서식 자릿수", { min: 0, max: DIGITS_MAX, step: 1 }),
      overlay: choose("도면 위에 그리기", { "": "없음" }),
    };
    const tr = el(doc, "div"), apply = el(doc, "button", "꾸미기 적용"), field = (label, e) => { const l = el(doc, "label", label); l.append(e); return l; };
    apply.type = "button";
    box.append(sum, field("제목", f.title), field("x축 이름", f.xLabel), field("y축 이름", f.yLabel), field("범례 보이기", f.legendShow), field("범례 위치", f.legendPos),
      field("부 격자", f.minor), field("축 숫자 서식", f.fmt), field("자릿수", f.digits), field("도면 위에 그리기", f.overlay), tr, apply);
    const rowsIn = [];
    let base = decorOf(s.spec), digitsFill = ""; // 판을 채울 때의 저장값 — 건드리지 않은 칸은 이 값으로 읽는다
    // 패널 값을 저장 값 모양으로 읽는다: 색은 건드렸거나 이미 저장된 것만 남긴다.
    const read = () => ({
      title: f.title.value.trim(), xLabel: f.xLabel.value.trim(), yLabel: f.yLabel.value.trim(), legendShow: f.legendShow.checked, legendPos: f.legendPos.value,
      minor: f.minor.checked, fmt: f.fmt.value, digits: f.digits.value.trim() === "" || f.digits.value === digitsFill ? base.digits : Number(f.digits.value), overlay: f.overlay.value,
      traces: rowsIn.map(({ color, width }, i) => ({ color: color.dataset.touched === "1" || color.value !== color.dataset.fill ? color.value : base.traces[i]?.color, width: width.value === width.dataset.fill ? base.traces[i]?.width : width.value === "" ? undefined : Number(width.value) })),
    });
    const fill = () => {
      const k = s.spec.kind ?? "xy", d = base = decorOf(s.spec);
      box.hidden = !interactive(k);
      f.title.value = d.title; f.xLabel.value = d.xLabel; f.yLabel.value = d.yLabel; f.legendShow.checked = d.legendShow; f.legendPos.value = d.legendPos;
      f.minor.checked = d.minor; f.fmt.value = d.fmt; f.digits.value = d.digits; digitsFill = f.digits.value;
      const ids = (s.row.drawings?.() ?? []).map((x) => x.id);
      fillOptions(f.overlay, [["", "없음"], ...(d.overlay && !ids.includes(d.overlay) ? ids.concat(d.overlay) : ids).map((id) => [id, id])]);
      f.overlay.value = d.overlay;
      rowsIn.length = 0;
      tr.innerHTML = "";
      (s.spec.traces ?? []).forEach((t, i) => {
        const line = el(doc, "div"), color = inp("color", `계열 ${i + 1} 색`), width = inp("number", `계열 ${i + 1} 선 굵기`, { min: WIDTH[0], max: WIDTH[1], step: 0.5 });
        color.value = d.traces[i].color ?? PALETTE[i % PALETTE.length]; color.dataset.fill = color.value; // 브라우저가 정리한 값(소문자·#000000) — 이것과 같으면 손대지 않은 것
        color.addEventListener("input", () => { color.dataset.touched = "1"; });
        width.value = d.traces[i].width ?? ""; width.dataset.fill = width.value;
        line.append(el(doc, "span", t.name || `계열 ${i + 1}`), color, width);
        tr.append(line);
        rowsIn.push({ color, width });
      });
    };
    apply.onclick = () => {
      try {
        const next = decorate(s.spec, read());
        if (JSON.stringify(next) === JSON.stringify(pick(s.spec))) return status(s, "바뀐 것이 없습니다", false);
        save(s, next).then((ok) => ok && refresh(s));
      } catch (e) { status(s, e.message, true); }
    };
    return { box, fill, read };
  }
  // 종류에 따라 입력 칸 모양: z 는 contour·3D 만, x 는 box 에서 숨기고 histogram 에서는 구간 수 식.
  function fit(i, k) {
    if (i.dataset.key === "z") i.hidden = !usesZ(k);
    if (i.dataset.key === "x") { i.hidden = k === "box"; i.setAttribute("aria-label", k === "histogram" ? "구간 수 식 (비우면 자동)" : "x 식"); }
  }
  function update(row) {
    const s = states.get(row);
    if (!s) return;
    s.spec = row.view.spec || {};
    s.sync?.();
    refresh(s);
  }

  const def = {
    order: 80, label: "그래프", draw, update,
    menu: { id: "add-plot", icon: "plus", label: "그래프 영역 넣기", insert: () => ({ kind: "plot" }) },
    // 인쇄: region.plotSvg(인쇄 쪽이 printSvg 로 미리 만든 SVG 글)가 있으면 그것을, 없으면 자리 글.
    print(doc, region) {
      const box = el(doc, "div");
      box.className = "pregion plot";
      if (typeof region?.plotSvg === "string") box.innerHTML = region.plotSvg;
      else if (is3d(region?.spec?.kind)) { // 3D: 인쇄 쪽이 snapshot3d 로 받은 그림(region.plotImage)이 있으면 그림 한 장
        if (typeof region.plotImage === "string" && region.plotImage.startsWith("data:image/")) {
          const img = el(doc, "img"); img.src = region.plotImage; img.alt = "3D 그래프"; box.append(img);
        } else box.textContent = "3D 그래프는 인쇄에 안 나옵니다";
      } else box.textContent = "(그래프 — 인쇄 자료 준비 전)";
      return box;
    },
  };
  if (root.padKinds) root.padKinds.register("plot", def);
  const api = { check, pick, decode, axisLabel, extent, baseRange, build, zoom, pan, resetView, nearest, readout, addMarker, removeMarker, markersSvg, printSvg, snapshot3d, decorate, decorOf, shapeBounds, withOverlay, LEGEND_POS, FMT, def, is3d, use3d: (f) => { load3d = f; }, MIN_SPAN, MAX_SPAN, MAX_MARKERS };
  if (typeof module === "object" && module.exports) module.exports = api;
})(typeof window !== "undefined" ? window : globalThis);
