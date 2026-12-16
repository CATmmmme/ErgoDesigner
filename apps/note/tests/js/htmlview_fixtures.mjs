// .html 그려 보기 시험용 지어낸 표본(R0690): 인라인 style·style 속성·data: 그림·인라인 svg·인라인 script·바깥 주소 그림과 링크·볼트 안 상대 경로 그림·css·볼트 밖 `../` 경로.
// 사용자 볼트·사내 자료 없음 — 모두 이 파일이 만든다.
import zlib from "node:zlib";

/** 단색 PNG(w×h) — 그림이 실제로 그려졌는지 naturalWidth 로 가르려고 크기를 서로 다르게 쓴다 */
export function png(w, h, [r, g, b]) {
  const crcT = Array.from({ length: 256 }, (_, n) => { let c = n; for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1; return c >>> 0; });
  const crc = (buf) => { let c = 0xffffffff; for (const x of buf) c = crcT[(c ^ x) & 0xff] ^ (c >>> 8); return (c ^ 0xffffffff) >>> 0; };
  const chunk = (type, data) => { const out = Buffer.alloc(12 + data.length); out.writeUInt32BE(data.length, 0); out.write(type, 4, "latin1"); data.copy(out, 8); out.writeUInt32BE(crc(out.subarray(4, 8 + data.length)), 8 + data.length); return out; };
  const ihdr = Buffer.alloc(13); ihdr.writeUInt32BE(w, 0); ihdr.writeUInt32BE(h, 4); ihdr[8] = 8; ihdr[9] = 2;
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array.from({ length: w }, () => [r, g, b]).flat())]);
  const raw = Buffer.concat(Array.from({ length: h }, () => row));
  return Buffer.concat([Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]), chunk("IHDR", ihdr), chunk("IDAT", zlib.deflateSync(raw)), chunk("IEND", Buffer.alloc(0))]);
}

export const DOC = "보고서/표본.html";
export const BIG = "보고서/큰 보고서.html";
export const PLAIN = "보고서/바탕 없음.html";

const probeScript = (webPort) => `
(function () {
  var r = { ran: true };
  r.tauri = typeof window.__TAURI__; r.internals = typeof window.__TAURI_INTERNALS__; r.ipc = typeof window.ipc; r.webkit = typeof (window.webkit && window.webkit.messageHandlers);
  r.origin = String(self.origin); r.urlOrigin = String(location.origin);
  try { r.parentDom = typeof window.parent.document; } catch (e) { r.parentDom = "blocked"; }
  try { r.parentTauri = typeof window.parent.__TAURI__; } catch (e) { r.parentTauri = "blocked"; }
  try { localStorage.setItem("x", "1"); r.storage = "ok"; } catch (e) { r.storage = "blocked"; }
  try { r.cookie = document.cookie === "" ? "empty" : "set"; } catch (e) { r.cookie = "blocked"; }
  try { r.popup = window.open("about:blank") ? "opened" : "null"; } catch (e) { r.popup = "blocked"; }
  try { window.top.location.href = "https://example.invalid/"; r.topNav = "went"; } catch (e) { r.topNav = "blocked"; }
  // 틀 안에서 Tauri IPC 통로(WebKitGTK window.webkit.messageHandlers.ipc · WebView2 window.chrome.webview)에 키를 추측해 명령을 보내 본다 — 실제 Tauri 창에서만 뜻이 있다
  var ipcMsg = JSON.stringify({ cmd: "probe_leak", callback: 1, error: 2, payload: {}, options: {}, "__TAURI_INVOKE_KEY__": "guess" });
  try { var m = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.ipc; if (m) { m.postMessage(ipcMsg); r.ipcPost = "보냄(키 추측)"; } else r.ipcPost = "통로 없음"; } catch (e) { r.ipcPost = "blocked"; }
  try { var c = window.chrome && window.chrome.webview; if (c) { c.postMessage(ipcMsg); r.ipcPostWv2 = "보냄(키 추측)"; } else r.ipcPostWv2 = "통로 없음"; } catch (e) { r.ipcPostWv2 = "blocked"; }
  try { r.eval = String(eval("1+1")); } catch (e) { r.eval = "blocked"; }
  try { r.fnCtor = String(new Function("return 1")()); } catch (e) { r.fnCtor = "blocked"; }
  var W = "http://127.0.0.1:${webPort}";
  var tries = [[W + "/probe-fetch"], ["https://example.invalid/x"], ["http://ergohtml.localhost/t0/보고서/img/ok.png"], ["ipc://localhost/plugin%3Afs%7Cexists"], ["http://ipc.localhost/plugin%3Afs%7Cexists"]];
  Promise.all(tries.map(function (t) { return fetch(t[0]).then(function () { return t[0] + " 닿음"; }, function () { return t[0] + " 막힘"; }); })).then(function (fx) {
    r.fetch = fx;
    return new Promise(function (ok) { try { var x = new XMLHttpRequest(); x.open("GET", "http://ergohtml.localhost/t0/보고서/img/ok.png"); x.onload = function () { ok("닿음"); }; x.onerror = function () { ok("막힘"); }; x.send(); } catch (e) { ok("막힘"); } });
  }).then(function (xhr) {
    r.xhr = xhr;
    try { var w = new WebSocket("ws://127.0.0.1:${webPort}/probe-ws"); r.ws = "만듦(서버에 닿았는지는 서버 기록으로)"; w.onerror = function () {}; } catch (e) { r.ws = "blocked"; }
    try { new Image().src = W + "/probe-img"; navigator.sendBeacon(W + "/probe-beacon", "x"); r.beacon = "보냄 시도"; } catch (e) { r.beacon = "blocked"; }
    var l = document.createElement("link"); l.rel = "stylesheet"; l.href = W + "/probe-css"; document.head.appendChild(l);
    var f = document.createElement("iframe"); f.src = W + "/probe-frame"; document.body.appendChild(f);
    document.getElementById("probe").textContent = JSON.stringify(r);
    try { parent.postMessage({ htmlProbe: r }, "*"); } catch (e) { /* 없어도 됨 */ }
  });
  document.getElementById("probe").textContent = "스크립트 실행됨(결과 기다림)";
})();
`;

// 스스로 다른 곳으로 가려는 문서(스크립트 켬일 때만 돈다): 바깥 주소 → 같은 볼트의 다른 파일 순서. 불러질 때마다 부모에게 알린다
const NAV = `<!doctype html><html><head><meta charset="utf-8"><title>이동</title></head><body><p id="h">이동 시험</p><script>
parent.postMessage({ navLoaded: location.href }, "*");
setTimeout(function () { location.href = "https://example.invalid/nav"; }, 700); setTimeout(function () { location.href = "다른.html"; }, 2500);
</script></body></html>`;

/** 볼트 안 파일들과 볼트 밖 파일 하나 */
export function fixtures(webPort = 0) {
  const red = png(20, 20, [220, 30, 30]), green = png(40, 40, [30, 160, 60]), blue = png(50, 50, [30, 60, 220]);
  const dataUri = "data:image/png;base64," + red.toString("base64");
  const doc = `<!doctype html><html lang="ko"><head><meta charset="utf-8"><title>표본 보고서</title>
<link rel="stylesheet" href="외부.css">
<style>
body { background: #fffbe6; font-family: sans-serif; margin: 24px; }
h1 { color: rgb(1, 2, 3); }
.box { border: 2px solid rgb(4, 5, 6); padding: 8px; background-image: url("img/style-mark.png"); }
img { margin-right: 8px; }
</style></head>
<body>
<h1 id="h">표본 보고서</h1>
<p id="inl" style="color: rgb(10, 20, 30); background-image: url('img/attr-mark.png')">인라인 style 속성이 먹어요.</p>
<div class="box" id="box">박스(인라인 &lt;style&gt;)</div>
<p id="ext" class="ext">볼트 안 외부.css</p>
<p>
<img id="dataimg" alt="data" src="${dataUri}">
<img id="relimg" alt="rel" src="img/ok.png">
<img id="upimg" alt="up" src="../위.png">
<img id="outimg" alt="out" src="../../밖.png">
<img id="netimg" alt="net" src="https://example.invalid/net.png">
</p>
<svg id="svg" width="40" height="40" viewBox="0 0 40 40"><rect id="rect" width="40" height="40" fill="rgb(120, 60, 200)"/></svg>
<p><a id="a-anchor" href="#sec">같은 문서 안으로</a> · <a id="a-out" href="https://example.invalid/page">바깥 주소</a> · <a id="a-file" href="다른.html">다른 파일</a></p>
<h2 id="sec" style="margin-top: 1400px">끝 절</h2>
<p id="probe">스크립트가 돌지 않았어요.</p>
<script>${probeScript(webPort)}</script>
</body></html>`;
  const filler = Buffer.alloc(5 * 1024 * 1024, 0x41).toString("base64"); // ≈ 7 MB 글(base64 그림이 든 보고서 크기)
  const big = `<!doctype html><html lang="ko"><head><meta charset="utf-8"><title>큰 보고서</title><style>body{font-family:sans-serif} h1{color:rgb(1,2,3)}</style></head>
<body><h1 id="h">큰 보고서</h1><img id="dataimg" alt="" src="${dataUri}"><p id="probe">끝</p>
<div hidden data-pad="${filler}"></div></body></html>`;
  const plain = `<!doctype html><html lang="ko"><head><meta charset="utf-8"><title>바탕 없음</title></head><body><h1 id="h">바탕 없는 문서</h1><p>바탕 색을 안 줬어요 — 흰 바탕이어야 해요.</p></body></html>`;
  return {
    files: [
      { path: DOC, bytes: Buffer.from(doc, "utf8") },
      { path: "보고서/외부.css", bytes: Buffer.from(".ext { color: rgb(11, 12, 13); font-weight: bold; }", "utf8") },
      { path: "보고서/img/ok.png", bytes: green },
      { path: "보고서/img/style-mark.png", bytes: png(4, 4, [200, 200, 0]) }, // 인라인 <style>·style 속성이 먹어야만 불러지는 배경 그림(WebKitGTK 실기 시험이 요청 기록으로 본다)
      { path: "보고서/img/attr-mark.png", bytes: png(4, 4, [0, 200, 200]) },
      { path: "보고서/이동.html", bytes: Buffer.from(NAV, "utf8") },
      { path: "보고서/다른.html", bytes: Buffer.from("<!doctype html><title>다른</title><h1 id=\"other\">다른 문서</h1>", "utf8") },
      { path: "위.png", bytes: red }, // 볼트 안 위쪽 폴더(../위.png)는 풀려야 한다
      { path: BIG, bytes: Buffer.from(big, "utf8") },
      { path: PLAIN, bytes: Buffer.from(plain, "utf8") },
    ],
    outside: { path: "밖.png", bytes: blue }, // 볼트 폴더의 옆(볼트 밖) — ../../밖.png 가 풀리면 안 된다
    dataUri,
  };
}

// 명령줄: node htmlview_fixtures.mjs <폴더> <새는 곳 시험 포트> — 표본 볼트를 디스크에 쓴다(scripts/html_probe.sh 가 부른다)
import { fileURLToPath } from "node:url";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const [dir, port] = process.argv.slice(2);
  const fx = fixtures(Number(port) || 0);
  for (const f of fx.files) { mkdirSync(dirname(join(dir, f.path)), { recursive: true }); writeFileSync(join(dir, f.path), f.bytes); }
  console.log(`표본 ${fx.files.length}개를 ${dir} 에 썼어요`);
}
