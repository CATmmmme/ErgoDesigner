// 메모판 뜻 찾기(R0747) 허브 실제 화면 시험 — 진짜 규칙 서버(todo_serve)에 지어낸 메모를 넣고, 가짜 껍데기 `window.__ergo.invoke("ergo_sense_doc")` 가
// 글자로는 안 맞고 뜻으로만 맞은 카드를 돌려줄 때 메모판 찾기에서 카드마다 '글자'·'뜻'·'글자·뜻' 표시가 붙고, "다음" 이 글자 일치 → 뜻 일치로 이어 다니는지,
// 모델이 없거나(off)·던지면(throw)·껍데기가 없으면(단독) 표시·오류 없이 지금처럼 글자만 되는지 본다. 한글 조합 중에는 묻지 않는다.
// 사용: node tests/web/memo_sense_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { launch } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/memo_sense_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }
const { rpc, route, stop } = startTodoServe(serveBin);
const ids = {};
for (const [k, x, y, body] of [["T", 40, 40, "구름 접촉부 윤활 점검 — 지어낸 글"], ["S", 360, 40, "베어링 수명 검토 메모 — 지어낸 글"], ["O", 680, 40, "장보기 목록 — 지어낸 글"]]) ids[k] = (await rpc("memo_new", { x, y, body })).id;
// 가짜 껍데기: 질문에 '구름' 이 든 카드와 '베어링' 이 든 카드를 뜻 일치로 돌려준다(글자 일치는 '구름' 하나뿐). window.__sense 로 방식·부른 수를 바꾼다.
const FAKE = `window.__sense = { mode: "ok", calls: [] };
window.__ergo = { id: "tab-hub", report() {}, invoke: async (cmd, args) => {
  if (cmd !== "ergo_sense_doc") return null;
  window.__sense.calls.push(args.q);
  if (window.__sense.mode === "throw") throw new Error("모델 오류");
  if (window.__sense.mode === "off") return { status: "off", message: "모델 없음", hits: [] };
  const re = /흔들림/.test(args.q) ? /베어링/ : /구름|베어링/; // '흔들림' 은 글자로는 어느 카드에도 안 맞고 뜻으로는 베어링 카드만 맞는다
  const hits = args.units.filter((u) => re.test(u.text)).map((u, i) => ({ anchor: u.anchor, line: 0, cos: 0.8 - i * 0.1, snippet: u.text.slice(0, 20) }));
  return { status: "ok", message: "", hits: window.__sense.mode === "dup" ? hits.flatMap((h) => [h, { ...h, cos: h.cos - 0.05 }]) : hits }; // dup: 긴 메모가 덩이 둘로 나뉘어 같은 자리가 두 번 오는 경우
} };
window.__rej = []; addEventListener("unhandledrejection", (e) => window.__rej.push(String(e.reason && e.reason.stack || e.reason)));`;
const mocks = ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "todo"].map((k) => `mock_${k}.js`);
const { A, base, check, close, results } = await launch(chrome, outDir, { only: true, route, profilePrefix: "ergo-hub-memosense-", prelude: FAKE, mocks });
const { send, ev, shot, click, clickText, waitFor, consoleErrors } = A;
const kinds = () => ev(`Object.fromEntries([...document.querySelectorAll(".td-memo .td-note")].map((e) => [e.dataset.id || e.textContent.slice(0, 4), e.dataset.kind || ""]))`);
const kindOfText = (t) => ev(`(() => { const e = [...document.querySelectorAll(".td-memo .td-note")].find((x) => x.textContent.includes(${JSON.stringify(t)})); return e ? (e.dataset.kind || "") : "(없음)"; })()`);
const cur = () => ev(`(() => { const e = document.querySelector(".td-memo .td-note.match, .td-memo .td-note.found-current"); return e ? e.textContent.replace(/^[▾▸\s]+/, "").slice(0, 6) : ""; })()`);
async function open() {
  await send("Page.navigate", { url: base });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  await click("button[data-opener]");
  await click(".toolbox [data-tool=todo]");
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000);
  await clickText(".td-pages .btn", "메모"); await sleep(800);
}
const setQuery = async (v) => { await ev(`(() => { const s = document.querySelector(".td-memo .td-search"); s.focus(); s.value = ${JSON.stringify(v)}; s.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`); await sleep(900); };
const nextClick = async () => { await ev(`[...document.querySelectorAll(".td-memo .td-nb-find .btn")].find((b) => b.textContent.trim() === "다음").click()`); await sleep(500); };
try {
  await open();
  check("메모 카드 셋", (await ev(`document.querySelectorAll(".td-memo .td-note").length`)) === 3);
  await setQuery("구름");
  check("글자·뜻: 글자와 뜻이 함께 맞은 카드 '글자·뜻'", (await kindOfText("구름 접촉부")) === "글자·뜻", await kindOfText("구름 접촉부"));
  check("뜻: 뜻으로만 맞은 카드 '뜻'", (await kindOfText("베어링 수명")) === "뜻", await kindOfText("베어링 수명"));
  check("맞지 않은 카드는 표시 없음", (await kindOfText("장보기")) === "", await kindOfText("장보기"));
  check("뜻만 맞은 카드에 점선 표시(found-sense)", await ev(`[...document.querySelectorAll(".td-memo .td-note.found-sense")].map((e) => e.textContent.replace(/^[▾▸\s]+/, "").slice(0, 3)).join() === "베어링"`));
  check("글자·뜻 카드의 표시가 화면에 그려짐(::after 내용)", await ev(`(() => { const e = [...document.querySelectorAll(".td-memo .td-note")].find((x) => x.textContent.includes("구름 접촉부")); return getComputedStyle(e, "::after").content.includes("글자·뜻"); })()`));
  await shot("hub-memosense-dark.png");
  await nextClick();
  const c1 = await cur();
  await nextClick();
  const c2 = await cur();
  check("다음: 글자 일치 카드 먼저", c1.startsWith("구름"), c1);
  check("다음: 이어서 뜻 일치 카드", c2.startsWith("베어링"), c2);
  await nextClick();
  check("다음: 끝에서 처음(글자)으로 되돌아옴", (await cur()).startsWith("구름"), await cur());
  await ev(`(document.documentElement.dataset.theme = "light", true)`); await sleep(300);
  await shot("hub-memosense-light.png");
  await ev(`(document.documentElement.dataset.theme = "dark", true)`);
  check("뜻만 맞은 카드는 칠·고리 없이 왼쪽 가장자리 줄 하나(현재 카드의 고리도 뺌)", await ev(`(() => { const e = document.querySelector(".td-memo .td-note.found-sense"); const c = getComputedStyle(e); return /inset/.test(c.boxShadow) && (c.boxShadow.match(/rgb/g) || []).length === 1 && c.outlineStyle === "none"; })()`));
  // 같은 카드가 덩이 둘로 두 번 와도(dup) '다음' 이 한 카드에 갇히지 않는다
  await ev(`window.__sense.mode = "dup"; true`);
  await setQuery("구름 ");
  await setQuery("구름");
  const seq = [];
  for (let i = 0; i < 3; i++) { await nextClick(); seq.push(await cur()); }
  check("같은 카드가 두 번 와도 다음이 갇히지 않음(두 카드를 번갈아 짚음)", seq[0] !== seq[1] && seq[1] !== seq[2] && seq.every(Boolean), JSON.stringify(seq));
  await ev(`window.__sense.mode = "ok"; true`);
  // 글자로는 어느 카드에도 안 맞고 뜻으로만 맞는 질문: '다음' 이 켜져 있고 뜻 표시가 붙는다
  await setQuery("흔들림");
  check("뜻 일치만 있어도 다음 단추가 켜짐", await ev(`![...document.querySelectorAll(".td-memo .td-nb-find .btn")].find((b) => b.textContent.trim() === "다음").disabled`));
  check("뜻 일치만 있는 질문: 베어링 카드만 '뜻'", (await kindOfText("베어링 수명")) === "뜻" && (await kindOfText("구름 접촉부")) === "");
  await nextClick();
  check("뜻 일치만 있어도 다음이 그 카드를 가운데로 짚음", (await cur()).startsWith("베어링"), await cur());
  // 질문이 바뀌거나 조합이 시작되면 옛 뜻 표시를 바로 거둔다
  await ev(`(() => { const s = document.querySelector(".td-memo .td-search"); s.dispatchEvent(new CompositionEvent("compositionstart")); return true; })()`);
  check("조합이 시작되면 옛 뜻 표시가 바로 걷힘", await ev(`!document.querySelector(".td-memo .td-note[data-kind], .td-memo .td-note.found-sense")`));
  await ev(`document.querySelector(".td-memo .td-search").dispatchEvent(new CompositionEvent("compositionend"))`); await sleep(1000);
  await setQuery("구름");
  // 조합 중에는 모델을 부르지 않는다
  await ev(`window.__sense.calls.length = 0; (() => { const s = document.querySelector(".td-memo .td-search"); s.dispatchEvent(new CompositionEvent("compositionstart")); s.value = "베어"; s.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`); await sleep(900);
  check("한글 조합 중에는 뜻을 묻지 않음", (await ev(`window.__sense.calls.length`)) === 0, String(await ev(`window.__sense.calls.length`)));
  await ev(`document.querySelector(".td-memo .td-search").dispatchEvent(new CompositionEvent("compositionend"))`); await sleep(1000);
  check("조합이 끝나면 묻고 표시", (await ev(`window.__sense.calls.at(-1)`)) === "베어" && (await kindOfText("베어링 수명")) === "글자·뜻", await kindOfText("베어링 수명"));
  // 검색어를 지우면 표시가 모두 사라진다
  await setQuery("");
  check("검색어를 비우면 표시 없음", await ev(`!document.querySelector(".td-memo .td-note[data-kind], .td-memo .td-note.found-sense")`));
  // 모델 없음·던짐 — 글자만, 오류 없음
  for (const mode of ["off", "throw"]) {
    await ev(`window.__sense.mode = ${JSON.stringify(mode)}`);
    await setQuery("구름");
    check(`${mode}: 글자 일치 카드는 그대로 맞고 표시는 없음`, (await kindOfText("구름 접촉부")) === "" && (await ev(`document.querySelectorAll(".td-memo .td-note.match, .td-memo .td-note.found").length`)) >= 1);
    check(`${mode}: 뜻만 맞은 카드는 표시 없음`, (await kindOfText("베어링 수명")) === "");
    await nextClick();
    check(`${mode}: 다음은 글자 일치만`, (await cur()).startsWith("구름"), await cur());
    await setQuery("");
  }
  check("처리 안 된 약속 거부 없음", (await ev(`window.__rej.length`)) === 0, JSON.stringify(await ev(`window.__rej`)));
  const errs = consoleErrors.filter((e) => !/favicon/.test(e));
  check("콘솔 오류 없음", errs.length === 0, errs.join(" | ").slice(0, 300));
} catch (e) { check("시험 중 예외", false, e && e.stack || e); }
const first = results();
close();
// 단독(껍데기 없음): 같은 화면을 window.__ergo 없이 새로 띄워 표시·오류가 없는지
const H2 = await launch(chrome, outDir, { only: true, route, profilePrefix: "ergo-hub-memosense2-", prelude: "window.__rej = []; addEventListener('unhandledrejection', (e) => window.__rej.push(String(e.reason && e.reason.stack || e.reason)));", mocks });
{
  const { send: s2, ev: e2, click: c2, clickText: ct2, waitFor: w2 } = H2.A;
  try {
    await s2("Page.navigate", { url: H2.base });
    await w2("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
    await c2("button[data-opener]"); await c2(".toolbox [data-tool=todo]");
    await w2("!!document.querySelector('.t-todo .td-cols .td-card')", 8000);
    await ct2(".td-pages .btn", "메모"); await sleep(800);
    await e2(`(() => { const s = document.querySelector(".td-memo .td-search"); s.focus(); s.value = "구름"; s.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`); await sleep(900);
    H2.check("단독: 글자 일치 카드가 맞고 표시는 없음", (await e2(`document.querySelectorAll(".td-memo .td-note[data-kind], .td-memo .td-note.found-sense").length`)) === 0 && (await e2(`document.querySelectorAll(".td-memo .td-note.match, .td-memo .td-note.found").length`)) >= 1);
    H2.check("단독: 오류 없음", (await e2(`window.__rej.length`)) === 0 && H2.A.consoleErrors.filter((e) => !/favicon/.test(e)).length === 0);
  } catch (e) { H2.check("단독 시험 중 예외", false, e && e.stack || e); }
}
const second = H2.results();
H2.close(); stop();
const pass = first.pass + second.pass, fail = first.fail + second.fail;
console.log(`\n${pass} 통과, ${fail} 실패`);
process.exit(fail ? 1 : 0);
