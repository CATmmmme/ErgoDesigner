// 표준 글꼴(Helvetica 4종)만 쓰고 글꼴을 싣지 않은 PDF 를 노트 PDF 보기로 열어 pdf.js 가 standard_fonts/LiberationSans-*.ttf 로 글자를 그리는지 잰다.
// 사용: node pdffont_screen.mjs <앱 주소> <Edge 경로> → 줄(4)마다 먹물 폭 비율 JSON 한 줄과 PASS/FAIL 요약. 합성 PDF 만 쓴다.
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, existsSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [url, edge] = process.argv.slice(2);
if (!url || !edge) { console.log("사용: node pdffont_screen.mjs <앱 주소> <Edge 경로>"); process.exit(2); }
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

// 줄마다 Helvetica·-Bold·-Oblique·-BoldOblique (글꼴 파일을 싣지 않음 → pdf.js 가 표준 글꼴 데이터로 그림)
const LINE = "Hamburgefonstiv 0123456789 The quick brown fox";
const names = ["Helvetica", "Helvetica-Bold", "Helvetica-Oblique", "Helvetica-BoldOblique"];
const content = names.map((_, i) => `BT /F${i + 1} 24 Tf 40 ${300 - i * 60} Td (${LINE}) Tj ET`).join("\n");
const makePdf = (content, fontDicts) => {
  const objects = ["<< /Type /Catalog /Pages 2 0 R >>", "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
    `<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 360] /Resources << /Font << ${fontDicts.map((_, i) => `/F${i + 1} ${i + 5} 0 R`).join(" ")} >> >> /Contents 4 0 R >>`,
    `<< /Length ${content.length} >>\nstream\n${content}\nendstream`, ...fontDicts];
  let pdf = "%PDF-1.4\n"; const offs = [];
  objects.forEach((o, i) => { offs.push(pdf.length); pdf += `${i + 1} 0 obj\n${o}\nendobj\n`; });
  const xref = pdf.length;
  return pdf + `xref\n0 ${objects.length + 1}\n0000000000 65535 f \n` + offs.map((v) => String(v).padStart(10, "0") + " 00000 n \n").join("") +
    `trailer\n<< /Size ${objects.length + 1} /Root 1 0 R >>\nstartxref\n${xref}\n%%EOF\n`;
};
const pdf = makePdf(content, names.map((n) => `<< /Type /Font /Subtype /Type1 /BaseFont /${n} >>`));
// U+2011(줄 안 바뀌는 하이픈): 글꼴 없는 Helvetica 에 /uni2011 글자를 쓴 줄과 그 글자만 뺀 줄 — Liberation Sans 2.1.5 에는 이 글자가 없다
const pdf2011 = makePdf("BT /F1 48 Tf 40 250 Td (II\\001II) Tj ET\nBT /F1 48 Tf 40 130 Td (IIII) Tj ET",
  ["<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding << /Type /Encoding /Differences [1 /uni2011] >> >>"]);

let pass = 0, fail = 0;
const check = (name, ok, detail = "") => { if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); } };

const profile = mkdtempSync(join(tmpdir(), "odyssey-pdffont-"));
const proc = spawn(edge, ["--headless=new", "--remote-debugging-port=0", `--user-data-dir=${profile}`, "--no-first-run", "--password-store=basic", "--no-default-browser-check",
  "--disable-extensions", "--disable-sync", "--disable-background-networking", "--window-size=1440,900", ...JSON.parse(process.env.ERGO_EDGE_ARGS || "[]"), "about:blank"], { stdio: ["ignore", "ignore", "ignore"], windowsHide: true });
let ws = null, seq = 0, session = null;
const pending = new Map();
const send = (method, params = {}, sessionId) => {
  const id = ++seq; ws.send(JSON.stringify({ id, method, params, ...(sessionId ? { sessionId } : {}) }));
  return new Promise((res, rej) => { const t = setTimeout(() => rej(new Error("CDP 시간 초과 " + method)), 20000); t.unref(); pending.set(id, { res: (v) => { clearTimeout(t); res(v); }, rej }); });
};
const ev = async (expr) => {
  const r = await send("Runtime.evaluate", { expression: expr, awaitPromise: true, returnByValue: true }, session);
  if (r.exceptionDetails) throw new Error("evaluate: " + (r.exceptionDetails.exception?.description || r.exceptionDetails.text));
  return r.result.value;
};
const waitFor = async (expr, ms = 15000) => {
  for (const t0 = Date.now(); Date.now() - t0 < ms;) { try { if (await ev(`(async () => !!(await (${expr})))()`)) return true; } catch { /* 아직 */ } await sleep(100); }
  return false;
};
try {
  const portFile = join(profile, "DevToolsActivePort");
  let port = null;
  for (let i = 0; i < 150 && !port; i++) { if (existsSync(portFile)) port = Number(readFileSync(portFile, "utf8").split(/\r?\n/)[0]) || null; if (!port) await sleep(100); }
  if (!port) throw new Error("Edge 디버그 포트를 찾지 못했어요");
  const ver = await (await fetch(`http://127.0.0.1:${port}/json/version`)).json();
  ws = new WebSocket(ver.webSocketDebuggerUrl);
  await new Promise((res, rej) => { ws.onopen = res; ws.onerror = () => rej(new Error("CDP 연결 실패")); });
  ws.onmessage = (m) => { const msg = JSON.parse(m.data); const p = msg.id && pending.get(msg.id); if (p) { pending.delete(msg.id); msg.error ? p.rej(new Error(msg.error.message)) : p.res(msg.result); } };
  const { targetId } = await send("Target.createTarget", { url: "about:blank" });
  ({ sessionId: session } = await send("Target.attachToTarget", { targetId, flatten: true }));
  await send("Runtime.enable", {}, session); await send("Page.enable", {}, session);
  await send("Emulation.setDeviceMetricsOverride", { width: 1440, height: 900, deviceScaleFactor: 1, mobile: false }, session);
  await send("Page.navigate", { url }, session);
  check("시작 화면", await waitFor(`document.querySelector(".start")`));
  await ev(`[...document.querySelectorAll(".start .btn")].find((b) => b.textContent.includes("브라우저 안에 새 볼트"))?.click()`);
  await waitFor(`document.querySelector(".dialog .btn.primary")`);
  await ev(`document.querySelector(".dialog .btn.primary").click()`);
  check("볼트가 열림", await waitFor(`document.querySelector(".shell .doc-title")`));
  await ev(`(async () => { const O = window.__odyssey; const b = Uint8Array.from(atob(${JSON.stringify(Buffer.from(pdf, "latin1").toString("base64"))}), (c) => c.charCodeAt(0));
    await O.S.vault.write("글꼴시험.pdf", b); await O.refreshFiles(); await O.openFile("글꼴시험.pdf"); })()`);
  check("PDF 쪽이 그려짐", await waitFor(`document.querySelector('.fv-pdf-stage[data-ready="true"] .fv-pdf-page canvas')`));
  // 캔버스에서 먹물(어두운 픽셀) 줄 띠 4개를 찾아 띠마다 먹물 폭·픽셀 수를 캔버스 폭 비율로 낸다
  await ev(`window.__inkBands = (c) => {
    const w = c.width, h = c.height, d = c.getContext("2d").getImageData(0, 0, w, h).data;
    const dark = (x, y) => { const i = (y * w + x) * 4; return d[i + 3] > 0 && d[i] + d[i + 1] + d[i + 2] < 384; };
    const rows = []; for (let y = 0; y < h; y++) { let n = 0; for (let x = 0; x < w; x++) if (dark(x, y)) n++; rows.push(n); }
    const bands = []; let s = -1, gap = 0;
    for (let y = 0; y <= h; y++) { if (y < h && rows[y] > 0) { if (s < 0) s = y; gap = 0; } else if (s >= 0 && ++gap > 4) { bands.push([s, y - gap]); s = -1; } }
    return { w, h, bands: bands.map(([a, b]) => { let x0 = w, x1 = -1, n = 0; for (let y = a; y <= b; y++) for (let x = 0; x < w; x++) if (dark(x, y)) { n++; if (x < x0) x0 = x; if (x > x1) x1 = x; } return { width: +((x1 - x0 + 1) / w).toFixed(4), ink: +(n / (w * h)).toFixed(5) }; }) };
  }`);
  const ok = (m) => m.bands.length === 4 && m.bands.every((b) => b.ink > 0.001 && b.width > 0.4);
  const m = await ev(`window.__inkBands(document.querySelector('.fv-pdf-page canvas'))`);
  console.log("MEASURE viewer " + JSON.stringify(m));
  check("보기: 글자 줄 4개가 그려지고 줄마다 먹물이 있음(빈 쪽 아님)", ok(m), JSON.stringify(m.bands));
  // Windows 에는 Arial 이 있어 보기는 시스템 글꼴을 먼저 쓴다 → 동봉 파일을 실제로 쓰게 시스템 글꼴을 끈 같은 설정으로도 그린다
  const render = (bytes, sys) => ev(`(async () => {
    const lib = await import("./vendor/pdfjs-6.5.438/pdf.min.mjs"); lib.GlobalWorkerOptions.workerSrc = new URL("./vendor/pdfjs-6.5.438/pdf.worker.min.mjs", location.href).href;
    const doc = await lib.getDocument({ data: Uint8Array.from(atob(${JSON.stringify(Buffer.from(bytes, "latin1").toString("base64"))}), (c) => c.charCodeAt(0)), isEvalSupported: false, useWasm: false, useSystemFonts: ${sys},
      cMapUrl: new URL("./vendor/pdfjs-6.5.438/cmaps/", location.href).href, cMapPacked: true, standardFontDataUrl: new URL("./vendor/pdfjs-6.5.438/standard_fonts/", location.href).href }).promise;
    const p = await doc.getPage(1), vp = p.getViewport({ scale: 1 }), c = document.createElement("canvas"); c.width = vp.width; c.height = vp.height;
    const x = c.getContext("2d"); x.fillStyle = "#fff"; x.fillRect(0, 0, c.width, c.height);
    await p.render({ canvasContext: x, viewport: vp }).promise;
    return { ...window.__inkBands(c), fetched: performance.getEntriesByType("resource").map((e) => e.name.split("/").pop()).filter((n) => n.startsWith("LiberationSans")) };
  })()`);
  const d = await render(pdf, false);
  console.log("MEASURE bundled " + JSON.stringify(d));
  check("동봉 글꼴(시스템 글꼴 끔): 파일 4개를 받아 글자 줄 4개가 그려짐", ok(d) && d.fetched.length >= 4, JSON.stringify(d));
  // 글꼴을 Liberation Sans 1.07.4 → 2.1.5 로 바꾸기 전(2026-11-08) 같은 시험 값 — 두 판은 Arial 과 같은 글자 폭이라 글줄 폭이 같아야 한다(±0.01)
  const before = [0.9017, 0.93, 0.9033, 0.9317];
  check("동봉 글꼴: 줄 폭이 1.x 때와 같음(±0.01)", d.bands.length === 4 && d.bands.every((b, i) => Math.abs(b.width - before[i]) <= 0.01), JSON.stringify(d.bands.map((b) => b.width)));
  // U+2011: 동봉 글꼴만 쓰면(시스템 글꼴 끔) 안 그려지는 알려진 한계 — 노트 보기(web/js/pdfviewer.js)는 useSystemFonts 를 안 꺼 pdf.js 기본값(브라우저에서 true)이라 시스템 글꼴로 그린다.
  // 동봉 글꼴에 이 글자가 생기면 첫 검사가 깨지니 그때 SOURCE_LIBERATION.md 의 한계 줄을 지운다.
  const inkOf = (m) => m.bands.length === 2 ? m.bands.map((b) => b.ink) : null;
  const bundled2011 = inkOf(await render(pdf2011, false)), system2011 = inkOf(await render(pdf2011, true));
  console.log("MEASURE u2011 bundled " + JSON.stringify(bundled2011) + " system " + JSON.stringify(system2011));
  check("U+2011: 동봉 글꼴만 쓰면 하이픈이 안 그려짐(알려진 한계, SOURCE_LIBERATION.md)", !!bundled2011 && bundled2011[0] === bundled2011[1], JSON.stringify(bundled2011));
  check("U+2011: 시스템 글꼴 대체(보기 기본값)로는 하이픈이 그려짐", !!system2011 && system2011[0] > system2011[1], JSON.stringify(system2011));
  const texts = await ev(`[...document.querySelectorAll('.fv-pdf-page .textLayer span')].map((s) => s.textContent)`);
  check("글자층에 글자 4줄", texts.filter((t) => t.includes("Hamburgefonstiv")).length === 4, JSON.stringify(texts));
} catch (e) { fail++; console.log("not ok - 예외 — " + e.message); }
finally {
  try { await send("Browser.close"); } catch { /* 이미 닫힘 */ }
  await sleep(500); try { proc.kill(); } catch { /* 이미 닫힘 */ }
  for (let i = 0; i < 5; i++) { try { rmSync(profile, { recursive: true, force: true }); break; } catch { await sleep(300); } }
  console.log(`PASS ${pass} FAIL ${fail}`); process.exit(fail ? 1 : 0);
}
