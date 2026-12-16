// 그래프 늘 출렁임 화면 시험(R0682) — 머리 없는 Edge 로 앱을 실제로 띄워 본다.
// 사용: node graph_live_screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>
// ERGO_GRAPH_BENCH=1 이면 시험 대신 노드 수별 프레임 비용 표(걸음·출렁임·그리기 ms)를 찍는다(설계도 R0682 표의 출처).
// 브라우저 안 새 볼트·지어낸 노트만 쓴다 — 사용자 볼트·서버는 건드리지 않는다.
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { launchEdge } from "./cdp.mjs";

const [url, edge, outDir] = process.argv.slice(2);
if (!url || !edge || !outDir) { console.log("사용: node graph_live_screen.mjs <앱 주소> <Edge 경로> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true });
const BENCH = process.env.ERGO_GRAPH_BENCH === "1";

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
let pass = 0, fail = 0;
function check(name, ok, detail = "") {
  if (ok) { pass++; console.log("ok - " + name + (detail ? " — " + detail : "")); }
  else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); }
}

const cdp = launchEdge(edge, { profilePrefix: "ergo-graphlive-profile-", outDir, logMax: 4000, timeout: 120000, shotDelay: 0 });
const { proc, events, send, page, ev, waitFor, shot, cleanup, connect } = cdp;
const click = (sel) => ev(`(() => { const el = document.querySelector(${JSON.stringify(sel)}); if (!el) return false; el.click(); return true; })()`);
const SC = "window.__odyssey.S";

/** 안쪽에서 ms 동안 GraphView.frame 이 불린 횟수·평균 ms(그리기 포함) */
const frameStats = (ms) => ev(`(async () => { window.__gf = 0; window.__gms = 0; await new Promise((r) => setTimeout(r, ${ms})); return { n: window.__gf, mean: window.__gf ? window.__gms / window.__gf : 0 }; })()`);
/** 노드의 화면 좌표(2D: 세상 좌표 × 확대 + 이동, 층 보기: 투영 장면) */
const screenPos = () => ev(`(() => { const g = ${SC}.view.graph, k = g.view.k;
  if (g.s.layers3d) return g.layerScene().nodes.map((n) => [n.x * k + g.view.x, n.y * k + g.view.y]);
  return g.sim.nodes.map((n) => [n.x * k + g.view.x, n.y * k + g.view.y]); })()`);
const diff = (a, b) => { const d = a.map((p, i) => Math.hypot(p[0] - b[i][0], p[1] - b[i][1])); return { moved: d.filter((v) => v > 0.05).length, max: Math.max(...d), mean: d.reduce((s, v) => s + v, 0) / d.length }; };

async function bench() {
  // 노드 수별: 한 걸음(step)·출렁임(drift)·그리기(draw) 평균 ms — 크롬 소프트웨어 그리기라 GPU 가 있는 실제 창보다 느릴 수 있다.
  const rows = [];
  for (const n of JSON.parse(process.env.ERGO_GRAPH_BENCH_N || "[50, 500, 2000, 5000]")) {
    const r = await ev(`(async () => {
      const { GraphView } = await import("./js/graphview.js"), L = await import("./js/graphlayout.js");
      const box = document.createElement("div"); document.body.append(box);
      Object.assign(box.style, { position: "fixed", left: "0", top: "0", width: "1100px", height: "700px", zIndex: "99" });
      const notes = new Map(), files = [];
      let s = 12345; const rnd = () => { s = (s * 1103515245 + 12345) & 0x7fffffff; return s / 0x7fffffff; };
      for (let i = 0; i < ${n}; i++) files.push("노트" + i + ".md");
      for (let i = 0; i < ${n}; i++) { const links = []; if (i > 0) links.push({ resolved: files[Math.floor(rnd() * i)], target: "" }); if (rnd() < 0.5) links.push({ resolved: files[Math.floor(rnd() * ${n})], target: "" }); notes.set(files[i], { links, tags: [] }); }
      const out = {};
      for (const layers3d of [false, true]) {
        const v = new GraphView(box, { input: () => ({ notes, files }), center: () => null, onOpen() {}, settings: { motion: true, layers3d, panelOpen: false } });
        Object.assign(v.wrap.style, { width: "1100px", height: "700px" }); // 쪽 틀 없이 놓았으니 칸 크기를 직접 준다
        const t0 = performance.now();
        while (!(v.warm <= 0 && v.sim.alpha <= L.LIVE.rest)) { if (performance.now() - t0 > 90000) break; await new Promise((r) => setTimeout(r, 50)); }
        out.settleMs = Math.round(performance.now() - t0);
        v.fit();
        const time = (f, k) => { const a = performance.now(); for (let i = 0; i < k; i++) f(i); return (performance.now() - a) / k; };
        const key = layers3d ? "layers" : "flat";
        out[key] = {
          k: +v.view.k.toFixed(3),
          step: time(() => v.sim.step(), ${n} > 2000 ? 5 : 20),
          drift: time((i) => v.sim.drift(1000 + i * 17, 3 / v.view.k), 50),
          draw: time((i) => { v.sim.drift(5000 + i * 17, 3 / v.view.k); v.draw(); }, ${n} > 2000 ? 8 : 30),
          stride: L.liveStride(${n}),
        };
        out[key].draw -= out[key].drift; // draw 는 drift 를 포함해 쟀으니 뺀다
        // 그림을 실제로 칠하는 비용까지: 그린 뒤 한 점을 읽어 캔버스를 비우게 한다(소프트웨어 그리기라 GPU 창보다 느릴 수 있는 쪽)
        out[key].flush = time((i) => { v.sim.drift(9000 + i * 17, 3 / v.view.k); v.draw(); v.ctx.getImageData(0, 0, 1, 1); }, ${n} > 2000 ? 8 : 30) - out[key].drift;
        // 실제 고리: 2초 동안 프레임 함수가 불린 횟수·그린 횟수(draw 호출)·불린 한 번당 평균 ms
        let calls = 0, ms = 0, draws = 0;
        const f = v.frame.bind(v), d = v.draw.bind(v);
        v.frame = (ts) => { const a = performance.now(); calls++; f(ts); ms += performance.now() - a; };
        v.draw = () => { draws++; d(); };
        v.animate = GraphView.prototype.animate; // 다음 프레임부터 고친 frame 을 쓰게 한 번 다시 건다
        cancelAnimationFrame(v.raf); v.raf = 0; v.animate();
        await new Promise((r) => setTimeout(r, 2000));
        out[key].loop = { framesPerSec: calls / 2, drawsPerSec: draws / 2, msPerCall: ms / Math.max(1, calls) };
        v.destroy();
      }
      box.remove();
      return out;
    })()`);
    rows.push({ n, ...r });
    console.log(JSON.stringify({ n, ...r }));
  }
  return rows;
}

try {
  await connect();
  await page("Runtime.enable"); await page("Log.enable"); await page("Page.enable");
  await page("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false });
  await page("Page.navigate", { url });

  check("시작 화면이 뜬다", await waitFor(`document.querySelector(".start")`));
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  check("새 볼트 이름 창", await waitFor(`document.querySelector(".dialog .btn.primary")`));
  await click(".dialog .btn.primary");
  check("볼트가 열린다", await waitFor(`document.querySelector(".shell .doc-title") && document.querySelector(".doc-title").value === "환영해요"`));
  await sleep(500);

  if (BENCH) { await bench(); await cleanup(); process.exit(0); }

  // 프레임 세기: GraphView.frame 을 감싼다(앱이 쓰는 같은 모듈 — 같은 주소)
  await ev(`(async () => { const { GraphView } = await import("./js/graphview.js"); const f = GraphView.prototype.frame; window.__gf = 0; window.__gms = 0;
    GraphView.prototype.frame = function (ts) { const t = performance.now(); window.__gf++; const r = f.call(this, ts); window.__gms += performance.now() - t; return r; }; return true; })()`);
  // 지어낸 노트 90 개(폴더 둘 + 루트)·서로 링크 — 색인에만 넣는다(디스크·볼트에 안 씀)
  await ev(`(() => { const S = ${SC}, paths = []; for (let i = 0; i < 90; i++) paths.push((i % 3 === 0 ? "가/" : i % 3 === 1 ? "나/" : "") + "노트" + i + ".md");
    for (const p of paths) S.index.addFile({ path: p, kind: "file", mtime: Date.now(), size: 20 });
    paths.forEach((p, i) => S.index.setNote(p, "# " + p + "\\n\\n[[노트" + ((i * 7 + 1) % 90) + "]] [[노트" + ((i + 1) % 90) + "]]\\n")); return true; })()`);
  await click('.ribbon .ib[aria-label^="그래프"]');
  check("그래프 탭이 뜨고 노드가 90개", await waitFor(`${SC}.view && ${SC}.view.graph && ${SC}.view.graph.sim && ${SC}.view.graph.sim.nodes.length >= 90`, 8000));
  check("첫 배치가 식어 쉬는 구간(alpha <= 0.01)에 든다", await waitFor(`(() => { const g = ${SC}.view.graph; return g.warm <= 0 && g.sim.alpha <= 0.01; })()`, 20000));
  await sleep(500);

  // 1) 끌지 않아도 계속 움직인다 — 2D
  const st0 = await ev(`${SC}.view.graph.sim.steps`);
  const fs = await frameStats(2000);
  check("쉬는 구간에도 프레임이 계속 돈다(2초에 60 번 이상)", fs.n >= 60, `${fs.n}프레임, 평균 ${fs.mean.toFixed(2)}ms`);
  check("그런데 힘 계산(step)은 돌지 않는다", (await ev(`${SC}.view.graph.sim.steps`)) === st0);
  // 늘 돌아도 주 스레드는 한가한가(Performance 의 TaskDuration = 주 스레드가 일한 초)
  await page("Performance.enable");
  const taskSec = async () => (await page("Performance.getMetrics")).metrics.find((m) => m.name === "TaskDuration").value;
  const c0 = await taskSec(); await sleep(3000); const busy = ((await taskSec()) - c0) / 3;
  check("늘 돌아도 주 스레드 사용이 낮다(90 노드, 20% 미만)", busy < 0.2, `${(busy * 100).toFixed(1)}%`);
  await shot("live-2d-a.png");
  const a = await screenPos();
  await sleep(3500);
  await shot("live-2d-b.png");
  const b = await screenPos();
  const d = diff(a, b);
  check("3.5초 사이 노드 자리가 달라졌다(대부분)", d.moved >= 80, `움직인 ${d.moved}/90, 평균 ${d.mean.toFixed(2)}px, 최대 ${d.max.toFixed(2)}px`);
  check("달라진 폭이 작다(글자를 읽는 데 방해 안 됨, 최대 10px 이하)", d.max <= 10, `최대 ${d.max.toFixed(2)}px`);
  const view = await ev(`(() => { const g = ${SC}.view.graph; return { w: g.w, h: g.hgt, k: g.view.k }; })()`);
  const pts = await screenPos();
  check("화면 밖으로 안 나간다", pts.every((p) => p[0] >= 0 && p[0] <= view.w && p[1] >= 0 && p[1] <= view.h), `확대 ${view.k.toFixed(2)}`);
  check("이름 글자가 보이는 확대(labelAlpha > 0)", await ev(`(async () => { const L = await import("./js/graphlayout.js"), g = ${SC}.view.graph; return L.labelAlpha(g.view.k, g.s.textFade) > 0; })()`));

  // 2) 층 보기
  await ev(`(() => { const g = ${SC}.view.graph; g.s.layers3d = true; g.changed("layerMode"); return true; })()`);
  await sleep(600);
  const la = await screenPos(); await sleep(2500); const lb = await screenPos();
  const ld = diff(la, lb);
  check("층 보기에서도 계속 움직인다", ld.moved >= 80 && ld.max <= 12, `움직인 ${ld.moved}/90, 최대 ${ld.max.toFixed(2)}px`);
  await shot("live-layers.png");
  await ev(`(() => { const g = ${SC}.view.graph; g.s.layers3d = false; g.changed("layerMode"); return true; })()`);
  await sleep(600);

  // 3) 칸이 가려지면 쉬고 다시 보이면 이어서(실제 교차 관찰자·크기 관찰자)
  await ev(`(() => { ${SC}.view.graph.wrap.style.display = "none"; return true; })()`);
  await sleep(500);
  const hid = await frameStats(1000);
  check("그래프 칸을 가리면 프레임이 멈춘다", hid.n === 0, `${hid.n}프레임`);
  await ev(`(() => { ${SC}.view.graph.wrap.style.display = ""; return true; })()`);
  check("다시 보이면 프레임이 이어진다", await waitFor(`(async () => { window.__gf = 0; await new Promise((r) => setTimeout(r, 400)); return window.__gf > 10; })()`, 4000));

  // 4) 운영체제 '움직임 줄이기'
  await page("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  await sleep(800);
  const rmf = await frameStats(1000);
  const p1 = await screenPos(); await sleep(500); const p2 = await screenPos();
  check("움직임 줄이기: 프레임이 멈추고 자리도 그대로", rmf.n === 0 && diff(p1, p2).moved === 0, `${rmf.n}프레임`);
  await page("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "no-preference" }] });
  check("움직임 줄이기를 풀면 이어서 움직인다", await waitFor(`(async () => { window.__gf = 0; await new Promise((r) => setTimeout(r, 400)); return window.__gf > 10; })()`, 4000));

  // 5) 움직임 끔
  await ev(`(() => { const g = ${SC}.view.graph; g.s.motion = false; g.changed("motion"); return true; })()`);
  await sleep(800);
  const mf = await frameStats(1000);
  check("움직임을 끄면 프레임이 멈춘다", mf.n === 0, `${mf.n}프레임`);
  await ev(`(() => { const g = ${SC}.view.graph; g.s.motion = true; g.changed("motion"); return true; })()`);
  check("움직임을 다시 켜면 이어서 돈다", await waitFor(`(async () => { window.__gf = 0; await new Promise((r) => setTimeout(r, 400)); return window.__gf > 10; })()`, 4000));

  // 6) 다른 탭으로 가면 그래프가 닫히고 프레임이 남지 않는다
  await ev(`(() => { window.__oldGraph = ${SC}.view.graph; return true; })()`);
  await ev(`window.__odyssey.openFile("환영해요.md").then(() => true)`);
  check("다른 노트 탭으로 가면 그래프가 닫힌다", await waitFor(`${SC}.view && ${SC}.view.path === "환영해요.md"`, 5000));
  await sleep(300);
  const gone = await frameStats(1000);
  check("닫은 그래프의 프레임은 남지 않는다", gone.n === 0 && (await ev(`window.__oldGraph.dead === true && window.__oldGraph.raf === 0`)), `${gone.n}프레임`);

  // 7) 오른쪽 지역 그래프도 같다
  await click('.right-tabs .ib[data-view="local"]');
  check("오른쪽 지역 그래프가 뜬다", await waitFor(`document.querySelector(".right .graph-host canvas")`));
  check("지역 그래프도 식은 뒤 계속 돈다", await waitFor(`(async () => { window.__gf = 0; await new Promise((r) => setTimeout(r, 500)); return window.__gf > 20; })()`, 20000));
  await shot("live-local.png");
  await click('.right-tabs .ib[data-view="backlinks"]');
  await sleep(300);
  const rg = await frameStats(1000);
  check("지역 그래프 탭을 떠나면 프레임이 멈춘다", rg.n === 0, `${rg.n}프레임`);

  const errs = events.filter((e) => e.method === "Runtime.exceptionThrown" || (e.method === "Log.entryAdded" && e.params.entry.level === "error"));
  check("화면 오류·CSP 위반 0", errs.length === 0, errs.slice(0, 3).map((e) => JSON.stringify(e.params).slice(0, 300)).join(" | "));
} catch (e) {
  console.error("화면 시험 중단:", e.stack || e);
  check("시험이 끝까지 돈다", false, "Edge 종료=" + proc.exitCode + " · Edge 로그=" + cdp.edgeLog());
} finally {
  await cleanup();
}
console.log(`PASS ${pass} FAIL ${fail}`);
process.exit(fail ? 1 : 0);
