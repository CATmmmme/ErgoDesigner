// 칸 최소 폭(R0705, 사용자 2026-11-26 "허브에서 화면 나누기하면 … 한계가 있네, 더 줄일 수 있게 해줘") 화면 시험 — 헤드리스 크롬 + 가짜 Tauri.
// ① 끌기 범위 식(paneRatioRange)이 비율이 아니라 최소 폭(112px × 글자 배율)으로 정하는지 ② 저장 비율 0.05 로 그린 칸이 정확히 최소 폭이고, 옛 저장값(0.5)은 그대로인지
// ③ 창을 좁혀도 저장 비율 때문에 한 칸이 최소 폭 밑으로 내려가지 않는지 ④ 가장 좁은 폭에서 도구 일곱의 첫 화면에 겹침·삐져나옴이 없는지(글자 100%·130%) ⑤ 경계를 실제로 끌어 최소 폭에서 멈추는지.
// 사용: node tests/web/pane_min_check.mjs <크롬 경로> <캡처 폴더>
import { launch } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/pane_min_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: [] });
const { A, check, sleep } = T;
const { ev, shot, size } = A;
const TOOLS = ["바로가기", "도면 복사", "도면 검색", "BOM 비교", "BOM 검사", "도면 수정", "할 일 관리"];
const act = (name, arg) => ev(`import('/js/api.js').then((m) => m.act(${JSON.stringify(name)}, ${JSON.stringify(arg)})).then(() => 1)`);
const widths = () => ev("[...document.querySelectorAll('.pane')].map((p) => p.getBoundingClientRect().width)");
const gutterX = () => ev("(() => { const r = document.querySelector('.gutter').getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2]; })()");

/** 왼쪽 칸 안 겹침·삐져나옴 — 조작 요소(단추·고르기·입력·탭)끼리 안 겹치고, 칸 밖으로 나간 것은 가로로 굴려서 닿을 수 있어야 한다 */
const AUDIT = `(() => {
  const P = document.querySelector('.pane.left'), pr = P.getBoundingClientRect(), out = [];
  const vis = (e) => { const r = e.getBoundingClientRect(), c = getComputedStyle(e); return r.width > 0 && r.height > 0 && c.visibility !== 'hidden' && c.display !== 'none' && !e.closest('[hidden]'); };
  const name = (e) => ((e.getAttribute('aria-label') || e.textContent || e.className || e.tagName) + '').trim().replace(/\\s+/g, ' ').slice(0, 22);
  // 굴리는·잘라내는 조상 칸에 가려진 부분은 뺀 '보이는 자리'로 잰다(탭 줄에서 옆으로 굴러 간 탭은 [▦] 위에 겹쳐 보이지 않는다)
  const shown = (e) => {
    let r = e.getBoundingClientRect(), L = r.left, R = r.right, T = r.top, B = r.bottom;
    for (let p = e.parentElement; p; p = p.parentElement) {
      const c = getComputedStyle(p); if (c.overflowX === 'visible' && c.overflowY === 'visible') continue;
      const b = p.getBoundingClientRect(); L = Math.max(L, b.left); R = Math.min(R, b.right); T = Math.max(T, b.top); B = Math.min(B, b.bottom);
    }
    return R > L && B > T ? { left: L, right: R, top: T, bottom: B } : null;
  };
  const ctl = [...P.querySelectorAll('.btn, select, input, textarea, .tab, [role=tab], [role=button]')].filter(vis).filter((e) => shown(e));
  for (let i = 0; i < ctl.length; i++) for (let j = i + 1; j < ctl.length; j++) {
    const A = ctl[i], B = ctl[j]; if (A.contains(B) || B.contains(A)) continue;
    const a = shown(A), b = shown(B);
    if (a.left < b.right - 0.5 && b.left < a.right - 0.5 && a.top < b.bottom - 0.5 && b.top < a.bottom - 0.5) out.push('겹침: ' + name(A) + ' / ' + name(B));
  }
  for (const e of ctl) {
    const r = e.getBoundingClientRect(); let reach = false, clipped = '';
    for (let p = e.parentElement; p && p !== P; p = p.parentElement) {
      const c = getComputedStyle(p), pb = p.getBoundingClientRect(), x = c.overflowX;
      const outside = r.right > pb.right + 0.5 || r.left < pb.left - 0.5;
      if (!outside) continue;
      if (x === 'auto' || x === 'scroll') { reach = true; break; }
      if (x === 'hidden' || x === 'clip') { clipped = p.className.toString().slice(0, 30); break; }
    }
    if (clipped) out.push('가려짐(굴러도 못 닿음): ' + name(e) + ' [' + e.className + ' ' + Math.round(r.left) + '~' + Math.round(r.right) + ' 칸 ' + Math.round(pr.left) + '~' + Math.round(pr.right) + ' 조상 ' + clipped + ']');
    else if (!reach && (r.right > pr.right + 0.5 || r.left < pr.left - 0.5)) out.push('칸 밖으로 나감: ' + name(e));
  }
  for (const i of P.querySelectorAll('input')) {
    if (!vis(i) || !shown(i) || ['checkbox', 'radio', 'range', 'color', 'file', 'hidden'].includes(i.type)) continue;
    if (i.getBoundingClientRect().width < 63.5) out.push('입력칸이 너무 좁음(' + Math.round(i.getBoundingClientRect().width) + 'px): ' + name(i));
  }
  if (document.documentElement.scrollWidth > innerWidth + 1) out.push('문서가 창보다 넓음');
  return out;
})()`;

try {
  await size(1360, 860, 1);
  await T.open();

  // ① 식 — 창 폭이 달라도 좁은 쪽은 최소 폭
  {
    const m = await ev("import('/js/panes.js').then((p) => JSON.stringify({ min: p.PANE_MIN, a: p.paneRatioRange(1344, 1), b: p.paneRatioRange(1344, 1.6), c: p.paneRatioRange(884, 1), d: p.paneRatioRange(200, 1), e: p.paneRatioRange(4000, 1) }))");
    const v = JSON.parse(m);
    check("최소 폭 112px", v.min === 112, m);
    check("끌기 범위: 1344px 에서 112/1344 ~ 1-112/1344(= 0.083~0.917 — 옛 0.2~0.8 보다 넓다)", Math.abs(v.a[0] - 112 / 1344) < 1e-9 && Math.abs(v.a[1] - (1 - 112 / 1344)) < 1e-9 && v.a[0] < 0.2, m);
    check("글자 배율 1.6 이면 최소 폭도 1.6 배(179.2px)", Math.abs(v.b[0] - 179.2 / 1344) < 1e-9, m);
    check("창 최소 폭(900)에서도 범위가 열려 있음(0.127~0.873)", Math.abs(v.c[0] - 112 / 884) < 1e-9, m);
    check("두 칸의 최소 폭 합보다 좁으면 가운데(0.5)", v.d[0] === 0.5 && v.d[1] === 0.5, m);
    check("아주 넓은 화면은 저장 한계 0.05·0.95 에서 멈춤", v.e[0] === 0.05 && v.e[1] === 0.95, m);
  }

  // ② 저장 비율 → 칸 폭
  await act("ws_set_split", { on: true });
  await sleep(300);
  {
    const k = await ev("parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--k'))");
    const cssMin = await ev("(() => { const d = document.createElement('div'); d.style.width = 'var(--pane-min)'; document.body.append(d); const w = d.getBoundingClientRect().width; d.remove(); return w; })()");
    check("CSS --pane-min 이 JS 최소 폭과 같음(112px × k)", cssMin === 112 * k, cssMin);
    await act("ws_set_ratio", { ratio: 0.5 }); await sleep(150);
    const w5 = await widths();
    check("옛 저장값 0.5: 두 칸이 같은 폭", Math.abs(w5[0] - w5[1]) < 1, w5);
    await act("ws_set_ratio", { ratio: 0.2 }); await sleep(150);
    const w2 = await widths();
    check("옛 저장값 0.2 는 그대로 읽힘(왼쪽 = (1360-16-8)×0.2 ≈ 267px)", Math.abs(w2[0] - 267.2) < 1.5, w2);
    await act("ws_set_ratio", { ratio: 0.05 }); await sleep(150);
    const w05 = await widths();
    check("저장 비율 0.05: 왼쪽 칸이 최소 폭 112px", Math.abs(w05[0] - 112) < 1, w05);
    check("저장 비율 0.05: 저장값 그대로(0.05)", (await ev("import('/js/state.js').then((m) => m.S.view.ws.split.ratio)")) === 0.05);
    // ③ 창을 좁혀도(저장 비율 0.05 와 0.95 둘 다) 한 칸이 최소 폭 밑으로 안 내려감
    for (const W of [900, 1100]) {
      await size(W, 700, 1); await sleep(250);
      await act("ws_set_ratio", { ratio: 0.05 }); await sleep(150);
      const a = await widths();
      await act("ws_set_ratio", { ratio: 0.95 }); await sleep(150);
      const b = await widths();
      check(`창 ${W}: 비율 0.05·0.95 모두 두 칸이 최소 폭(112) 이상`, Math.min(...a, ...b) >= 111.5, JSON.stringify([a, b]));
    }
    await size(1360, 860, 1); await sleep(250);
    await act("ws_set_ratio", { ratio: 0.05 }); await sleep(150);
  }

  // ⑤ 경계를 실제로 끌기
  {
    const [x, y] = await gutterX();
    await A.send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
    await A.send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
    await A.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 400, y });
    await A.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 2, y });
    await A.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: 2, y, button: "left", clickCount: 1 });
    await sleep(300);
    const w = await widths();
    const r = await ev("import('/js/state.js').then((m) => m.S.view.ws.split.ratio)");
    check("경계를 맨 왼쪽 끝까지 끌면 왼쪽 칸이 최소 폭에서 멈춤(111.5~113)", w[0] >= 111.5 && w[0] <= 113, w);
    check("끌고 놓으면 저장 비율 = 최소 폭 비율(0.083 — 옛 한계 0.2 보다 작음)", r > 0.05 && r < 0.2 && Math.abs(r - 112 / 1344) < 0.002, r);
    // 오른쪽 끝
    const [x2, y2] = await gutterX();
    await A.send("Input.dispatchMouseEvent", { type: "mousePressed", x: x2, y: y2, button: "left", clickCount: 1 });
    await A.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 1300, y: y2 });
    await A.send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 1359, y: y2 });
    await A.send("Input.dispatchMouseEvent", { type: "mouseReleased", x: 1359, y: y2, button: "left", clickCount: 1 });
    await sleep(300);
    const wr = await widths();
    check("경계를 맨 오른쪽 끝까지 끌면 오른쪽 칸이 최소 폭에서 멈춤", wr[1] >= 111.5 && wr[1] <= 113, wr);
    await act("ws_set_ratio", { ratio: 0.05 }); await sleep(200);
  }

  // ④ 폭 훑기 — 최소 폭·260·300·340·400·480·560·640px, 글자 100·130·160%, 도구 일곱 첫 화면(굴려서 닿는 것은 괜찮고 잘려서 못 닿는 단추·겹침·너무 좁은 입력칸이 없어야 한다)
  for (const name of TOOLS) if (name !== "바로가기") await T.openTool(name).catch((e) => check(`도구 열기: ${name}`, false, String(e).slice(0, 120)));
  const ids = await ev("import('/js/state.js').then((m) => JSON.stringify(m.S.view.ws.panes.left))");
  const IDS = JSON.parse(ids);
  check("도구 일곱 탭이 왼쪽 칸에 열림", IDS.length === 7, ids);
  const bad = {};
  let n = 0;
  for (const pct of [100, 130, 160]) {
    if (pct !== 100) await T.fontScale(pct);
    const k = await ev("parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--k'))");
    const min = Math.round(112 * k);
    for (const W of [...new Set([min, 260, 300, 340, 400, 480, 560, 640].map((x) => Math.max(x, min)))]) {
      await act("ws_set_ratio", { ratio: W / 1336 }); await sleep(250);
      for (let t = 0; t < 7; t++) {
        await act("ws_set_active", { id: IDS[t] }); await sleep(220);
        const w0 = (await widths())[0], r = await ev(AUDIT); n++;
        if (r.length || Math.abs(w0 - W) > 2) bad[`글자 ${pct}% · 폭 ${W} · ${TOOLS[t]}`] = r.join("; ") || `폭 ${w0}`;
        if (pct === 100 && (W === min || W === 260) && (t === 2 || t === 5 || W === min)) await shot(`narrow-${W === min ? "min" : W}-${t + 1}-${TOOLS[t].replace(/\s/g, "_")}`);
      }
    }
  }
  check(`폭 훑기 ${n}곳(도구 7 × 폭 × 글자 3): 잘려서 못 닿는 단추·겹침·좁은 입력칸 0`, Object.keys(bad).length === 0, JSON.stringify(bad).slice(0, 380));
  for (const [k, v] of Object.entries(bad).slice(0, 25)) console.log("  ·", k, "→", v.slice(0, 200));
  await T.fontScale(100);

  // ⑥ 분할 안 한 화면: [▦ 화면] 단추 폭이 옛 모양("▦ 화면" 글 한 덩이)과 같음(R0705 결함 3)
  await act("ws_set_split", { on: false }); await sleep(300);
  const bw = await ev("(() => { const b = document.querySelector('.pane.left .tabbar .btn'); const ref = b.cloneNode(false); ref.textContent = '▦ 화면'; b.after(ref); const r = [b.getBoundingClientRect().width, ref.getBoundingClientRect().width, b.getAttribute('aria-label')]; ref.remove(); return r; })()");
  check("분할 안 한 화면: [▦ 화면] 단추 폭이 옛 글 한 덩이 모양과 같음, aria-label 있음", Math.abs(bw[0] - bw[1]) < 0.05 && bw[2] === "화면 구성", JSON.stringify(bw));
} finally { await T.finish(); }
