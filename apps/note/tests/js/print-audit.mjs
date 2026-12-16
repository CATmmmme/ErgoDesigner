// 인쇄(PDF) 색 검사 도우미 — 화면 시험(screen.mjs)이 불러 쓴다. 브라우저 안에서 도는 함수를 글로 돌려준다.
// 인쇄 동안(<html data-print>)의 본문 요소 글자색·바탕색·명암비를 잰다. 어두운 판 바탕이 남으면 darkBg 가 참이다. (R0620)
export const PRINT_NOTE_BODY = [
  "# 인쇄 시험 제목", "",
  "본문 글 [[환영해요]] 링크와 #인쇄태그 태그 그리고 ==강조== 글.", "",
  "| 이름 | 값 |", "|---|---|", "| 가 | 1 |", "| 나 | 2 |", "",
  "```js", "const a = \"문자\"; // 주석", "function f() { return 42; }", "```", "",
  "문장 안 `인라인 코드` 입니다.", "",
  "> 인용 글", "",
  "> [!note] 콜아웃 제목", "> 콜아웃 속 글", "",
  "- [x] 한 일", "- [ ] 할 일", "",
  "수식 $x^2 + y^2 = z^2$ 과 블록 수식", "", "$$\\int_0^1 x\\,dx = \\frac{1}{2}$$", "",
  "```mermaid", "graph LR", "  A[시작] -->|예| B{판단}", "  B --> C((끝))", "```", "",
].join("\n");

export const PRINT_ROWS = [
  ["제목 h1", ".preview h1"], ["본문 p", ".preview p"], ["링크", ".preview a:not(.tag)"], ["태그", ".preview a.tag"], ["강조 mark", ".preview mark"],
  ["표 th", ".preview th"], ["표 td", ".preview td"], ["코드 블록 pre", ".preview pre"], ["코드 글자 code", ".preview pre code"], ["인라인 코드", ".preview p code"],
  ["인용", ".preview blockquote"], ["콜아웃", ".preview .callout"], ["콜아웃 제목", ".preview .callout-title"], ["체크 목록", ".preview li.task-item"],
  ["도식 글자", ".preview .dg-svg text"],
];

// 브라우저 안에서 도는 식(글). 반환: JSON { paper, rows: [{ name, color, bg, ratio, darkBg }] }
// scope: 본문 전체 훑기의 뿌리 선택자(앱 읽기 화면 ".preview", 내보낸 파일 ".export-page"). 내보낸 파일은 rows 도 exportRows() 로 바꿔 쓴다.
export const exportRows = () => PRINT_ROWS.map(([n, sel]) => [n, sel.replace(".preview", ".export-page")]);
export const printAuditExpr = (rows = PRINT_ROWS, scope = ".preview") => `(() => {
  const cv = document.createElement("canvas"); cv.width = cv.height = 1;
  const cx = cv.getContext("2d", { willReadFrequently: true });
  const rgba = (c) => { cx.clearRect(0, 0, 1, 1); cx.fillStyle = "#000"; cx.fillStyle = c; cx.fillRect(0, 0, 1, 1); const d = cx.getImageData(0, 0, 1, 1).data; return [d[0], d[1], d[2], d[3] / 255]; };
  const lin = (v) => { v /= 255; return v <= 0.03928 ? v / 12.92 : Math.pow((v + 0.055) / 1.055, 2.4); };
  const lum = (c) => 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
  const over = (top, under) => { const a = top[3]; return [0, 1, 2].map((i) => top[i] * a + under[i] * (1 - a)).concat([1]); };
  const hex = (c) => "#" + c.slice(0, 3).map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
  // 요소 뒤로 겹친 바탕을 위로 쌓아 실제 보이는 바탕 하나로(맨 아래는 종이 = 흰색)
  const effBg = (el) => {
    const layers = [];
    for (let e = el; e; e = e.parentElement) {
      const cs = getComputedStyle(e);
      const f = e instanceof SVGElement ? null : cs.backgroundColor;
      if (f) { const c = rgba(f); if (c[3] > 0) layers.push(c); if (c[3] >= 1) break; }
    }
    let out = [255, 255, 255, 1];
    for (const l of layers.reverse()) out = over(l, out);
    return { c: out, layers };
  };
  const out = [];
  const paperEl = document.body;
  const paper = effBg(paperEl);
  for (const [name, sel] of ${JSON.stringify(rows)}) {
    const el = document.querySelector(sel);
    if (!el) { out.push({ name, missing: true }); continue; }
    const cs = getComputedStyle(el);
    const svg = el instanceof SVGElement;
    let bg, layers;
    if (svg) { const r = el.ownerSVGElement && el.ownerSVGElement.querySelector(".dg-bg"); const f = r ? rgba(getComputedStyle(r).fill) : [255, 255, 255, 1]; bg = over(f, [255, 255, 255, 1]); layers = [f]; }
    else { const b = effBg(el); bg = b.c; layers = b.layers; }
    const col = over(rgba(svg ? cs.fill : cs.color), bg);
    const l1 = lum(col), l2 = lum(bg);
    const ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
    // 어두운 판 바탕: 겹친 바탕 어느 층이든 반투명 0.3 넘고 밝기가 낮으면 남은 것
    const darkBg = layers.some((c) => c[3] > 0.3 && lum(c) < 0.25) || lum(bg) < 0.25;
    out.push({ name, color: hex(col), bg: hex(bg), ratio: Math.round(ratio * 100) / 100, darkBg });
  }
  // 본문 전체 훑기: 글자가 직접 든 요소마다 같은 계산(코드 색칠 조각·목록·태그 등 위 줄에 없는 것까지)
  let n = 0, worst = null; const dark = [];
  for (const el of document.querySelectorAll(${JSON.stringify(scope + ", " + scope + " *")})) {
    if (![...el.childNodes].some((t) => t.nodeType === 3 && t.textContent.trim())) continue;
    const cs = getComputedStyle(el), svg = el instanceof SVGElement;
    let bg, layers;
    if (svg) { const r = el.ownerSVGElement && el.ownerSVGElement.querySelector(".dg-bg"); const f = r ? rgba(getComputedStyle(r).fill) : [255, 255, 255, 1]; bg = over(f, [255, 255, 255, 1]); layers = [f]; }
    else { const b = effBg(el); bg = b.c; layers = b.layers; }
    const col = over(rgba(svg ? cs.fill : cs.color), bg), l1 = lum(col), l2 = lum(bg);
    const ratio = (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
    const nm = el.tagName.toLowerCase() + (el.className && typeof el.className === "string" ? "." + el.className.trim().split(" ").join(".") : "");
    n++;
    if (!worst || ratio < worst.ratio) worst = { name: nm, color: hex(col), bg: hex(bg), ratio: Math.round(ratio * 100) / 100 };
    if (lum(bg) < 0.25) dark.push(nm + " " + hex(bg));
  }
  return JSON.stringify({ sweep: { n, worst, dark: dark.slice(0, 8) }, paper: hex(paper.c), theme: document.documentElement.dataset.theme || null, print: document.documentElement.dataset.print || null, rows: out });
})()`;

// 판정: 종이 흰색 계열·모든 줄 있음·명암비 4.5 이상·어두운 바탕 없음. 실패 사유 글(없으면 "")
export function printVerdict(snap) {
  const bad = [];
  const p = parseInt(snap.paper.slice(1), 16);
  if (!(((p >> 16) & 255) >= 240 && ((p >> 8) & 255) >= 240 && (p & 255) >= 240)) bad.push("종이 " + snap.paper);
  for (const r of snap.rows) {
    if (r.missing) bad.push(r.name + " 없음");
    else if (r.darkBg) bad.push(`${r.name} 어두운 바탕 ${r.bg}`);
    else if (r.ratio < 4.5) bad.push(`${r.name} 명암비 ${r.ratio}`);
  }
  const w = snap.sweep;
  if (!w || w.n < 20) bad.push("전체 훑기 요소 수 " + (w && w.n));
  else { if (w.worst.ratio < 4.5) bad.push(`훑기 최저 ${w.worst.name} ${w.worst.color}/${w.worst.bg} 명암비 ${w.worst.ratio}`); if (w.dark.length) bad.push("훑기 어두운 바탕 " + w.dark.join(",")); }
  return bad.join("; ");
}

export const printTable = (snap) => `| 전체 훑기(${snap.sweep.n}개) 최저 ${snap.sweep.worst.name} | ${snap.sweep.worst.color} | ${snap.sweep.worst.bg} | ${snap.sweep.worst.ratio} |\n` + snap.rows.map((r) => r.missing ? `| ${r.name} | 없음 | | |` : `| ${r.name} | ${r.color} | ${r.bg} | ${r.ratio}${r.darkBg ? " (어두운 바탕)" : ""} |`).join("\n");
