// 밝게 화면 시험용 페이지 안 탐침(R0662): browser_smoke.mjs 가 이 파일을 읽어 페이지에서 돌린다(`themeProbe(opts)`).
// 보는 것 — ① 글자·입력칸·아이콘과 그 바탕의 명암비를 계산된 색으로 잰다(글자 4.5:1, 큰 글자·아이콘 3:1; WCAG 2.x 상대 휘도 식 (L1+0.05)/(L2+0.05))
//          ② 밝은 판 위에 어둡게 값이 남은 조각(바탕이 아주 어두운 넓은 칸)을 찾는다.
// 로그에는 선택자·색·비율만 담고 글 내용은 담지 않는다(시험 문서의 제목·본문이 로그에 안 남게).
// opts: { frame: 'iframe 선택자'(그 안의 문서를 본다), skip: ['선택자', ...](예외 — 이유는 호출한 쪽 주석에) }
function themeProbe(opts) {
  opts = opts || {};
  const doc = opts.frame ? document.querySelector(opts.frame).contentDocument : document;
  const win = doc.defaultView;
  const ctx = new OffscreenCanvas(1, 1).getContext("2d", { willReadFrequently: true });
  const rgba = (css) => { // color-mix·color(srgb …) 같은 계산값도 캔버스가 8비트 rgba 로 풀어 준다
    ctx.clearRect(0, 0, 1, 1);
    ctx.fillStyle = "#000"; ctx.fillStyle = css;
    ctx.fillRect(0, 0, 1, 1);
    const d = ctx.getImageData(0, 0, 1, 1).data;
    return d[3] === 0 ? { r: 0, g: 0, b: 0, a: 0 } : { r: d[0], g: d[1], b: d[2], a: d[3] / 255 };
  };
  const over = (top, under) => { const a = top.a + under.a * (1 - top.a); return a === 0 ? { r: 0, g: 0, b: 0, a: 0 } : { r: (top.r * top.a + under.r * under.a * (1 - top.a)) / a, g: (top.g * top.a + under.g * under.a * (1 - top.a)) / a, b: (top.b * top.a + under.b * under.a * (1 - top.a)) / a, a }; };
  const lin = (c) => { const s = c / 255; return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4; };
  const lum = (c) => 0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b);
  const ratio = (a, b) => { const x = lum(a), y = lum(b); return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05); };
  const hex = (c) => "#" + [c.r, c.g, c.b].map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
  const sel = (el) => { // 선택자(글 내용 없이): 태그#id.클래스두개
    const cls = typeof el.className === "string" ? el.className.trim().split(/\s+/).filter(Boolean).slice(0, 2) : [];
    return el.localName + (el.id ? "#" + el.id : "") + cls.map((c) => "." + c).join("");
  };
  const GRAD = /(?:rgba?|color)\([^)]*\)/g;
  // 요소 뒤 바탕 후보들: 조상의 단색 칸을 아래에서 위로 겹치고, 그라데이션은 끝점 색마다 한 후보로 갈라 가장 나쁜 쪽을 잰다.
  const backdrops = (el) => {
    const layers = [];
    for (let n = el; n && n.nodeType === 1; n = n.parentElement) {
      const cs = win.getComputedStyle(n);
      const bg = rgba(cs.backgroundColor), img = cs.backgroundImage;
      const stops = img && img !== "none" && /gradient/.test(img) ? (img.match(GRAD) || []).map(rgba) : null;
      if (stops && stops.length) layers.push({ stops });
      if (bg.a > 0) layers.push({ bg });
      if (bg.a >= 1 && !stops) break;
    }
    let cands = [rgba(win.getComputedStyle(doc.documentElement).backgroundColor)];
    if (cands[0].a < 1) cands = [over(cands[0], { r: 255, g: 255, b: 255, a: 1 })];
    for (const l of layers.reverse()) {
      if (l.bg) cands = cands.map((u) => over(l.bg, u));
      else cands = l.stops.flatMap((s) => cands.map((u) => over(s, u))).slice(0, 12);
    }
    return cands;
  };
  const opacityOf = (el) => { let o = 1; for (let n = el; n && n.nodeType === 1; n = n.parentElement) o *= parseFloat(win.getComputedStyle(n).opacity) || 0; return o; };
  const shown = (el) => { const r = el.getBoundingClientRect(); return (r.width > 0 && r.height > 0 && el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) ? r : null; };
  const skipSel = (opts.skip || []).join(",");
  const off = (el) => el.closest("[disabled],[aria-disabled='true'],[inert]") || (skipSel && el.closest(skipSel));
  const low = [], dark = [], seen = new Set();
  let texts = 0, icons = 0;
  const push = (list, item) => { const k = item.sel + item.kind + (item.fg || "") + (item.bg || ""); if (seen.has(k)) return; seen.add(k); list.push(item); };
  const check = (el, fg, need, kind) => {
    const f = { ...fg, a: fg.a * opacityOf(el) };
    let worst = null;
    for (const b of backdrops(el)) { const c = ratio(over(f, b), b); if (!worst || c < worst.c) worst = { c, b }; }
    if (worst && worst.c < need) push(low, { sel: sel(el), kind, ratio: Math.round(worst.c * 100) / 100, need, fg: hex(fg), bg: hex(worst.b) });
  };
  for (const el of doc.body.querySelectorAll("*")) {
    if (/^(script|style|link|meta|title|head|option)$/.test(el.localName) || el.closest("svg") && !(el instanceof win.SVGSVGElement) && el.localName !== "text") continue;
    const r = shown(el);
    if (!r || off(el)) continue;
    const cs = win.getComputedStyle(el);
    const px = parseFloat(cs.fontSize), big = px >= 24 || (px >= 18.66 && parseInt(cs.fontWeight, 10) >= 700);
    // ① 글자: 자기 글 노드가 있는 요소
    const own = [...el.childNodes].some((n) => n.nodeType === 3 && n.nodeValue.trim());
    if (own && el.localName !== "svg") { texts++; check(el, rgba(el instanceof win.SVGElement ? cs.fill : cs.color), big ? 3 : 4.5, "text"); }
    // 입력칸: 값 글자와 안내 글자
    if (/^(input|textarea)$/.test(el.localName) && !/^(checkbox|radio|range|color|button|submit|file|hidden)$/.test(el.type || "")) {
      if (el.value) { texts++; check(el, rgba(cs.color), big ? 3 : 4.5, "input"); }
      if (el.placeholder && !el.value) { texts++; check(el, rgba(win.getComputedStyle(el, "::placeholder").color), 4.5, "placeholder"); }
    }
    // 아이콘: 작은 svg(그림·도식 제외)의 선·채움
    if (el instanceof win.SVGSVGElement && r.width <= 64 && !el.closest(".mf, .si, .mg, figure, [data-plot], .plot")) {
      const st = rgba(cs.stroke), fl = rgba(cs.fill);
      const fg = cs.stroke !== "none" && parseFloat(cs.strokeWidth) > 0 && st.a > 0 ? st : fl.a > 0 && cs.fill !== "none" ? fl : null;
      if (fg) { icons++; check(el, fg, 3, "icon"); }
    }
    // 캔버스(시트 격자처럼 변수를 그릴 때 읽는 것): 2D 캔버스의 화소 평균이 아주 어두우면 어둡게 값이 남은 것
    if (el.localName === "canvas" && r.width * r.height >= 300) {
      try {
        const c2 = el.getContext("2d"), w = Math.min(el.width, 64), h = Math.min(el.height, 64);
        if (c2 && w && h) { const d = c2.getImageData(0, 0, w, h).data; let sum = 0; for (let i = 0; i < d.length; i += 4) sum += lum({ r: d[i], g: d[i + 1], b: d[i + 2] }); if (sum / (d.length / 4) < 0.06) push(dark, { sel: sel(el), kind: "canvas", bg: "평균 어두움", area: Math.round(r.width * r.height) }); }
      } catch (e) { /* 막힌 캔버스는 건너뜀 */ }
    }
    // ② 어둡게 값 조각: 칸 바탕(단색·그라데이션 끝점)이 아주 어둡고 넓은 것
    if (r.width * r.height >= 300 && el.localName !== "svg" && !el.closest("svg")) {
      const bg = rgba(cs.backgroundColor), img = cs.backgroundImage;
      const stops = img && /gradient/.test(img) ? (img.match(GRAD) || []).map(rgba) : [];
      const cols = [bg, ...stops].filter((c) => c.a >= 0.6);
      for (const c of cols) { const eff = over(c, backdrops(el.parentElement || el)[0]); if (lum(eff) < 0.06) push(dark, { sel: sel(el), kind: "dark", bg: hex(eff), area: Math.round(r.width * r.height) }); }
    }
  }
  return { texts, icons, low, dark };
}
