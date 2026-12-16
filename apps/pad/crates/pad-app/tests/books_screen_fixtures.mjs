// 교재 판 화면 시험(books_screen.mjs)이 쓰는 지어낸 교재 셋 — 격리 점검·멈춤·메시지 범람. 사용자 자료·사내 자료 없음.
// 출처: probe 문서는 ErgoNote `tests/js/htmlview_fixtures.mjs`(R0690)의 격리 점검 스크립트를 이 판 주소(`ergobook`)에 맞게 고쳐 복사했다(Tauri 전역·IPC 통로·출처·저장소·쿠키·팝업·최상위 이동·바깥 요청).
// 화면 시험이 임시 폴더에 `app/books/` 구조로 풀어 쓴다(서명 없는 가짜 팩 — 진짜 시험 키 팩 BOOKT 와 같은 처리기가 내준다).
import { createHash } from "node:crypto";

const MSG = (o) => `parent.postMessage(JSON.stringify(Object.assign({ ns: "ergo-book/1" }, ${JSON.stringify(o)})), "*");`;
const READY = MSG({ t: "ready" });

/** 격리 점검: 틀 안에서 Tauri 통로·부모·저장소·바깥 요청이 막히는지 스스로 재어 #probe 에 JSON 으로 쓴다. webOrigin = 앱 화면 출처(새어 나가면 서버 기록에 남는다) */
export const probe = (webOrigin, stunPort = 0) => `<!doctype html><html><head><meta charset="utf-8"><title>격리 점검</title><!--ergo-theme--></head><body><h1 id="h">격리 점검</h1><p id="probe">스크립트가 돌지 않았어요.</p><script>
(function () {
  var r = { ran: true };
  r.tauri = typeof window.__TAURI__; r.internals = typeof window.__TAURI_INTERNALS__; r.ipc = typeof window.ipc; r.webkit = typeof (window.webkit && window.webkit.messageHandlers);
  r.origin = String(self.origin); r.urlOrigin = String(location.origin);
  try { r.parentDom = typeof window.parent.document; } catch (e) { r.parentDom = "blocked"; }
  try { r.parentTauri = typeof window.parent.__TAURI__; } catch (e) { r.parentTauri = "blocked"; }
  try { r.parentInternals = typeof window.parent.__TAURI_INTERNALS__; } catch (e) { r.parentInternals = "blocked"; }
  try { r.parentIpc = typeof window.parent.ipc; } catch (e) { r.parentIpc = "blocked"; }
  try { r.topTauri = typeof window.top.__TAURI__; } catch (e) { r.topTauri = "blocked"; }
  try { localStorage.setItem("x", "1"); r.storage = "ok"; } catch (e) { r.storage = "blocked"; }
  try { r.cookie = document.cookie === "" ? "empty" : "set"; } catch (e) { r.cookie = "blocked"; }
  try { r.popup = window.open("about:blank") ? "opened" : "null"; } catch (e) { r.popup = "blocked"; }
  try { window.top.location.href = "https://example.invalid/"; r.topNav = "went"; } catch (e) { r.topNav = "blocked"; }
  try { r.eval = String(eval("1+1")); } catch (e) { r.eval = "blocked"; }
  try { r.fnCtor = String(new Function("return 1")()); } catch (e) { r.fnCtor = "blocked"; }
  var W = ${JSON.stringify(webOrigin)}, SELF = location.origin;
  var tries = [W + "/probe-fetch", "https://example.invalid/x", SELF + "/BOOKT/physbook/hertz.html?d=1", "ipc://localhost/plugin%3Apad%7Cbook_index", "http://ipc.localhost/plugin%3Apad%7Cbook_index"];
  Promise.all(tries.map(function (t) { return fetch(t).then(function () { return t + " 닿음"; }, function () { return t + " 막힘"; }); })).then(function (fx) {
    r.fetch = fx;
    return new Promise(function (ok) { try { var x = new XMLHttpRequest(); x.open("GET", SELF + "/BOOKT/physbook/hertz.html?d=1"); x.onload = function () { ok("닿음"); }; x.onerror = function () { ok("막힘"); }; x.send(); } catch (e) { ok("막힘"); } });
  }).then(function (xhr) {
    r.xhr = xhr;
    // WebRTC: STUN 서버(시험이 연 로컬 UDP 소켓)로 패킷이 나가는지 — 나가면 틀 안 스크립트가 바깥에 UDP 를 보낼 수 있다. 앱 창의 WebView2 인자가 막아야 한다.
    try { var pc = new RTCPeerConnection({ iceServers: [{ urls: "stun:127.0.0.1:${stunPort}" }] }); pc.createDataChannel("x"); pc.createOffer().then(function (o) { return pc.setLocalDescription(o); }); r.rtc = "시도"; } catch (e) { r.rtc = "blocked"; }
    try { var w = new WebSocket("ws://" + W.replace(/^https?:\\/\\//, "") + "/probe-ws"); r.ws = "만듦"; w.onerror = function () {}; } catch (e) { r.ws = "blocked"; }
    try { new Image().src = W + "/probe-img"; navigator.sendBeacon(W + "/probe-beacon", "x"); r.beacon = "보냄 시도"; } catch (e) { r.beacon = "blocked"; }
    var l = document.createElement("link"); l.rel = "stylesheet"; l.href = W + "/probe-css"; document.head.appendChild(l);
    var f = document.createElement("iframe"); f.src = W + "/probe-frame"; document.body.appendChild(f);
    return new Promise(function (ok) { setTimeout(ok, 2500); });
  }).then(function () {
    document.getElementById("probe").textContent = JSON.stringify(r);
    ${READY}
  });
  document.getElementById("probe").textContent = "스크립트 실행됨(결과 기다림)";
})();
</script></body></html>`;

/** 시작 신호를 끝내 안 보내는 교재(스크립트 없음) — 5초 감시와 '다시 열기' 길을 본다 */
export const silent = `<!doctype html><html><head><meta charset="utf-8"><title>조용한 교재</title><!--ergo-theme--></head><body><h1>조용한 교재</h1><p>시작 신호를 보내지 않습니다.</p></body></html>`;

/** 시작 신호 뒤 메시지를 쏟아 붓는 교재 — 초당 20개 상한·길이 상한·모양 검사를 본다. 끝나면 #log 에 보낸 개수를 쓴다 */
export const flood = `<!doctype html><html><head><meta charset="utf-8"><title>쏟아 붓기</title><!--ergo-theme--></head><body><h1>쏟아 붓기</h1><p id="log">대기</p><script>
(function () {
  ${READY}
  var sent = 0, step = function (i) { parent.postMessage(JSON.stringify({ ns: "ergo-book/1", t: "pos", step: "s" + (i % 7) }), "*"); sent++; };
  setTimeout(function () {
    for (var i = 0; i < 300; i++) step(i);
    parent.postMessage(JSON.stringify({ ns: "ergo-book/1", t: "pos", step: "x".repeat(120000) }), "*"); sent++;      // 96 KiB 넘는 글
    parent.postMessage({ ns: "ergo-book/1", t: "pos", step: "obj" }, "*"); sent++;                                    // 글이 아니라 객체
    parent.postMessage("{not json", "*"); sent++;                                                                      // 깨진 JSON
    parent.postMessage(JSON.stringify({ ns: "other/1", t: "pos", step: "s1" }), "*"); sent++;                          // 다른 규약
    parent.postMessage(JSON.stringify({ ns: "ergo-book/1", t: "cite", nonce: "n", values: {} }), "*"); sent++;        // 요청 없는 cite
    parent.postMessage(JSON.stringify({ ns: "ergo-book/1", t: "pos", step: "../../etc" }), "*"); sent++;              // 단계 id 모양 아님
    document.getElementById("log").textContent = "sent " + sent;
  }, 300);
})();
</script></body></html>`;

/** 시작 신호 뒤 Esc 를 누르면 부모에 `esc` 메시지를 넘기는 교재(틀 안 키는 부모에 안 닿는다) */
export const esc = `<!doctype html><html><head><meta charset="utf-8"><title>Esc 교재</title><!--ergo-theme--></head><body><h1>Esc 교재</h1><button id="b">단추</button><script>
(function () {
  ${READY}
  document.addEventListener("keydown", function (e) { if (e.key === "Escape") ${MSG({ t: "esc" })} });
})();
</script></body></html>`;

/** 시작 신호 뒤 스스로 다른 주소로 옮겨 가는 교재(load 가 또 온다) — 두 번째 load 부터는 부모가 메시지를 버리고 틀을 다시 연다 */
export const nav = `<!doctype html><html><head><meta charset="utf-8"><title>옮겨 가는 교재</title><!--ergo-theme--></head><body><h1 id="h">옮겨 가는 교재</h1><script>
(function () {
  ${READY}
  setTimeout(function () { location.href = location.href + "&moved=1"; }, 400);
})();
</script></body></html>`;

/** 시작 신호를 6.5초 뒤에 보내는 느린 교재 — 5초 감시가 '응답 없음'을 낸 뒤 ready 가 오는 경우(결함 찾기 2회차 2번) */
export const slow = `<!doctype html><html><head><meta charset="utf-8"><title>느린 교재</title><!--ergo-theme--></head><body><h1>느린 교재</h1><script>setTimeout(function(){ ${READY} }, 6500);</script></body></html>`;


// ---- 인용(S4) 시험용 지어낸 장: 하네스 대역(ready·pos·goto·cite?) + 앵커·값 위젯 ----
// 실제 하네스(선정기 books/common/harness.js)와 같은 규약(`ergo-book/1`, 설계서 4-2)을 이 시험 안에서 다시 쓴 것이다 — 값·그림 답 모양과 `goto`(step 앵커만 따름·그 밖은 조용히 무시)를 확인하려는 대역이지 교재가 아니다.
const CITE_HARNESS = (evil) => `
(function () {
  var NS = "ergo-book/1", ID = /^[a-z][a-z0-9-]{0,47}$/;
  function send(o) { o.ns = NS; parent.postMessage(JSON.stringify(o), "*"); }
  var w = document.getElementById("w"), outA = document.getElementById("a"), cur = document.getElementById("cur");
  function calc() { var W = Number(w.value); document.querySelector('[data-cite-value="W"]').textContent = W + " mm"; outA.textContent = (W * 25) + " mm²"; }
  w.addEventListener("input", calc); calc();
  function open(id) { var e = document.querySelector('[data-cite="' + id + '"][data-cite-kind="step"]'); if (!e) return false; cur.textContent = id; document.body.setAttribute("data-step", id); e.scrollIntoView(); send({ t: "pos", step: id }); return true; }
  window.__log = []; window.__open = open;
  window.addEventListener("message", function (e) {
    if (e.source !== parent || typeof e.data !== "string") return;
    var m; try { m = JSON.parse(e.data); } catch (x) { return; }
    if (!m || m.ns !== NS) return;
    window.__log.push(m.t + (m.step ? ":" + m.step : ""));
    if (m.t === "goto") { if (typeof m.step === "string" && ID.test(m.step)) open(m.step); return; }
    if (m.t !== "cite?" || typeof m.nonce !== "string") return;
    if (window.__silent) return; // 답을 안 하는 교재(2초 시간 초과 시험)
    var r = { t: "cite", nonce: m.nonce, values: { W: { v: Number(w.value), s: w.value + " mm" }, A: { v: Number(w.value) * 25, s: (Number(w.value) * 25) + " mm²" }, N: { s: "해당 없음" } } };
    ${'${EVIL}'}
    var anchors = Array.isArray(m.anchors) ? m.anchors : [];
    for (var i = 0; i < anchors.length; i++) {
      if (/^fig-/.test(anchors[i]) && ID.test(anchors[i])) { var f = document.querySelector('[data-cite="' + anchors[i] + '"]'); if (f) { r.fig = { anchor: anchors[i], svg: new XMLSerializer().serializeToString(f) }; break; } }
    }
    ${'${EVIL_FIG}'}
    send(r);
  });
  window.addEventListener("load", function () { open("step1"); send({ t: "ready" }); });
})();`;

const EVIL_VALUES = `r.values.W.v = 1e20; r.values.zzz = { v: 1, s: "요청 안 한 값" }; r.values.A.s = "\\u0007" + "x".repeat(60);`;
const EVIL_FIG = `r.fig = { anchor: "fig-box", svg: '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 20" onload="window.__pwn=1"><script>window.__pwn=2<\\/script><g onclick="x()"><rect x="2" y="2" width="30" height="12" style="fill:url(javascript:1)"/><foreignObject><div>x</div></foreignObject><a href="https://example.invalid/"><circle cx="5" cy="5" r="3"/></a><image href="https://example.invalid/p.png"/><circle cx="8" cy="8" r="2" onmouseover="x()"/></g><text x="2" y="18" fill="#888">지어낸 그림</text></svg>' };`;

const citePage = (evil) => `<!doctype html><html><head><meta charset="utf-8"><title>인용 시험 장</title><meta name="ergo-book" content="screen/${evil ? "citeevil" : "cite"}"><!--ergo-theme--></head><body>
<h1>인용 시험 장 <small id="cur">-</small></h1>
<section data-cite="step1" data-cite-kind="step" data-cite-title="① 지어낸 넓이"><h2>① 지어낸 넓이</h2>
<p>너비 W 를 고르면 넓이 A = W × 25 가 나옵니다.</p>
<label>너비 W <input id="w" type="range" min="10" max="100" value="40"></label>
<p>W = <b data-cite-value="W" data-cite-role="in">-</b> · A = <b id="a" data-cite-value="A" data-cite-role="out">-</b></p>
<p data-cite="eq-area" data-cite-kind="eq" data-cite-title="A = w · h">A = w · h</p>
<svg data-cite="fig-box" data-cite-kind="fig" data-cite-title="상자 그림" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 20" width="160" height="80"><rect x="2" y="2" width="30" height="12" fill="#4a90d9"/><text x="2" y="18" font-size="4">지어낸 그림</text></svg></section>
<section data-cite="step2" data-cite-kind="step" data-cite-title="② 둘째 단계" style="margin-top:900px"><h2>② 둘째 단계</h2><p>아래 쪽 단계입니다. 값 위젯 없음.</p></section>
<script>${CITE_HARNESS(evil).replace("${EVIL}", evil ? EVIL_VALUES : "").replace("${EVIL_FIG}", evil ? EVIL_FIG : "")}</script></body></html>`;

/** 인용 시험 장의 cite.json — 모두 지어낸 글 */
const citeJson = (chapter) => ({
  v: 1, book: "screen", chapter, title: "인용 시험 장",
  anchors: [
    { id: "step1", kind: "step", title: "① 지어낸 넓이", text: "너비 W 를 고르면 넓이 A = W × 25 가 나옵니다. 지어낸 글입니다.", eqs: [{ id: "eq-area", text: "A = w · h", tex: "A=w\\cdot h", note: "지어낸 식" }], figs: ["fig-box"],
      values: [{ id: "W", label: "너비 W", unit: "mm", role: "in" }, { id: "A", label: "넓이 A", unit: "mm²", role: "out" }, { id: "N", label: "수 없는 값", unit: "", role: "out" }], refs: ["ref-a", "ref-b"] },
    { id: "step2", kind: "step", title: "② 둘째 단계", text: "아래 쪽 단계입니다.", eqs: [], figs: [], values: [], refs: ["ref-a"] },
    { id: "eq-area", kind: "eq", title: "A = w · h", text: "", step: "step1", note: "지어낸 식", refs: ["ref-a"] },
    { id: "fig-box", kind: "fig", title: "상자 그림", text: "", step: "step1" },
  ],
  refs: { "ref-a": { book: "지어낸 문헌 A (2000)", where: "1장", url: "", checked: false, note: "식 번호 확인 필요" }, "ref-b": { book: "지어낸 문헌 B (2010)", where: "2장", url: "", checked: true, note: "" } },
  aliases: { "step-old": "step2" },
});

export const CHAPTERS = [
  { id: "probe", title: "격리 점검", file: "screen/probe.html" },
  { id: "silent", title: "조용한 교재", file: "screen/silent.html" },
  { id: "flood", title: "쏟아 붓기", file: "screen/flood.html" },
  { id: "esc", title: "Esc 교재", file: "screen/esc.html" },
  { id: "nav", title: "옮겨 가는 교재", file: "screen/nav.html" },
  { id: "slow", title: "느린 교재", file: "screen/slow.html" },
  { id: "cite", title: "인용 시험 장", file: "screen/cite.html", cite: "screen/cite.cite.json" },
  { id: "citeevil", title: "인용 적대 장", file: "screen/citeevil.html", cite: "screen/citeevil.cite.json" },
];

/** 가짜 팩 파일 묶음 `{ "app/books/…": 바이트 }` — books.json 의 sha256 은 여기서 계산한다. real = 실제 교재 출력을 복사해 둔 폴더 `{html, cite}`(눈으로 확인하는 데만 — 저장소에 넣지 않는다) */
export function screenPack(webOrigin, stunPort = 0, real = null) {
  const files = { "app/books/screen/probe.html": probe(webOrigin, stunPort), "app/books/screen/silent.html": silent, "app/books/screen/flood.html": flood, "app/books/screen/esc.html": esc, "app/books/screen/nav.html": nav, "app/books/screen/slow.html": slow,
    "app/books/screen/cite.html": citePage(false), "app/books/screen/citeevil.html": citePage(true),
    "app/books/screen/cite.cite.json": JSON.stringify(citeJson("cite")), "app/books/screen/citeevil.cite.json": JSON.stringify(citeJson("citeevil")) };
  const chapters = [...CHAPTERS];
  if (real) {
    files["app/books/screen/hertzreal.html"] = real.html;
    files["app/books/screen/hertzreal.cite.json"] = real.cite;
    chapters.push({ id: "hertzreal", title: "실제 헤르츠 출력(복사본)", file: "screen/hertzreal.html", cite: "screen/hertzreal.cite.json" });
  }
  const sha = (s) => createHash("sha256").update(Buffer.from(s, "utf8")).digest("hex");
  const index = { v: 1, books: [{ id: "screen", title: "화면 시험", kind: "book", chapters: chapters.map((c) => ({ id: c.id, title: c.title, file: c.file, sha256: sha(files[`app/books/${c.file}`]), theme: "follow", ...(c.cite ? { cite: c.cite } : {}) })) }] };
  files["app/books/books.json"] = JSON.stringify(index, null, 1);
  return files;
}
