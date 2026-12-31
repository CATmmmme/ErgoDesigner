// 메모판 노트 카드(사용자 2026-12-30) 허브 실제 화면 시험 — 진짜 규칙 서버(todo_serve)와 지어낸 볼트를 쥔 가짜 껍데기로: [노트 불러오기] → 카드, 노트를 고치면 카드도 바뀜, 누르면 노트가 열림,
// 옮긴 노트를 따라감, 없어지면 없다고 보임·다른 노트로 잇기, 카드를 지워도 노트는 그대로, 메모 파일에 노트 본문이 안 남음, 찾기, 메뉴 한 줄.
// 사용: node tests/web/memo_note_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>
import { launch } from "./harness.mjs";
import { startTodoServe } from "./todo_serve.mjs";
import { sleep } from "./cdp.mjs";

const [chrome, outDir, serveBin] = process.argv.slice(2);
if (!chrome || !outDir || !serveBin) { console.log("사용: node tests/web/memo_note_check.mjs <크롬 경로> <캡처 폴더> <todo_serve 경로>"); process.exit(2); }
const { rpc, route, stop } = startTodoServe(serveBin);
const plain = (await rpc("memo_new", { x: 640, y: 40, body: "보통 메모 — 지어낸 글" })).id;
// 가짜 껍데기: notecard.rs 와 같은 답 꼴(목록·카드·지문). 진짜 규칙은 그쪽 시험이 본다
const FAKE = `window.__vault = { "업무/시험 준비.md": "시편 세 개 준비\\n- [ ] 게이지 영점 확인", "업무/월간 점검표.md": "1주 청소 · 2주 윤활", "공구 목록.md": "토크 렌치" };
window.__opened = []; window.__mode = "ok";
const line = (p) => "[" + p.split("/").pop().slice(0, -3) + "](ergo://note/" + p.split("/").map(encodeURIComponent).join("/") + "?vault=V)";
const show = (p) => ({ path: p, vault: "V", title: p.split("/").pop().slice(0, -3), folder: p.split("/").slice(0, -1).join("/"), body: line(p) });
window.__ergo = { id: "tab-hub", report() {}, invoke: async (cmd, a) => {
  const v = window.__vault;
  if (cmd === "ergo_open") { window.__opened.push(decodeURIComponent(a.uri)); return null; }
  if (window.__mode === "off") throw new Error("노트 볼트를 먼저 정해 주세요");
  if (cmd === "ergo_note_list") return { vault: "V", items: Object.keys(v).filter((p) => a.q.split(" ").every((w) => p.includes(w))).map(show) };
  if (cmd === "ergo_note_cards") return { cards: a.cards.map((c) => {
    const at = (p, state) => (state === "ok" && c.stamp === v[p] ? { id: c.id, state: "same" } : { id: c.id, state, ...show(p), text: v[p], print: "p" + v[p].length, stamp: v[p] });
    if (v[c.path] !== undefined) return at(c.path, "ok");
    const hit = a.seek && c.print ? Object.keys(v).filter((p) => "p" + v[p].length === c.print) : [];
    return hit.length === 1 ? at(hit[0], "moved") : { id: c.id, state: "missing", title: c.path.split("/").pop().slice(0, -3), folder: "" };
  }) };
  return null;
} };
window.__rej = []; addEventListener("unhandledrejection", (e) => window.__rej.push(String(e.reason && e.reason.stack || e.reason)));`;
const mocks = ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "bom_check", "dwg_edit", "todo"].map((k) => `mock_${k}.js`);
const { A, base, check, close, results } = await launch(chrome, outDir, { only: true, route, profilePrefix: "ergo-hub-memonote-", prelude: FAKE, mocks });
const { send, ev, shot, click, clickText, waitFor, consoleErrors } = A;
const card = ".td-memo .td-note.note";
const text = (sel) => ev(`document.querySelector(${JSON.stringify(sel)})?.textContent ?? "(없음)"`);
const centre = async (js) => JSON.parse(await ev(`(() => { const e = ${js}; if (!e) return "null"; const r = e.getBoundingClientRect(); return JSON.stringify([r.left + r.width / 2, r.top + r.height / 2]); })()`));
const mouse = async (p, { button = "left", to = null } = {}) => {
  await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0], y: p[1] });
  await send("Input.dispatchMouseEvent", { type: "mousePressed", x: p[0], y: p[1], button, clickCount: 1 });
  if (to) for (let i = 1; i <= 5; i++) { await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: p[0] + (to[0] * i) / 5, y: p[1] + (to[1] * i) / 5, button, buttons: 1 }); await sleep(40); }
  await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: p[0] + (to?.[0] || 0), y: p[1] + (to?.[1] || 0), button, clickCount: 1 });
  await sleep(500);
};
const memos = async () => (await rpc("memo_list", {})).items;
const type = async (v) => { await ev(`(() => { const s = document.querySelector(".td-notepick .input"); s.value = ${JSON.stringify(v)}; s.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`); await sleep(400); };
const menuPick = async (t) => { await ev(`[...document.querySelectorAll(".menu .mi")].find((b) => b.textContent.includes(${JSON.stringify(t)})).click()`); await sleep(500); };
try {
  await send("Page.navigate", { url: base });
  await waitFor("window.__calls && window.__calls.includes('app_started')", 8000); await sleep(300);
  await click("button[data-opener]"); await click(".toolbox [data-tool=todo]");
  await waitFor("!!document.querySelector('.t-todo .td-cols .td-card')", 8000);
  await clickText(".td-pages .btn", "메모"); await sleep(800);

  await clickText(".td-memo .td-notebar .btn", "노트 불러오기"); await sleep(400);
  check("[노트 불러오기]: 볼트의 노트 셋이 목록에", (await ev(`document.querySelectorAll(".td-np-list .mi").length`)) === 3);
  await type("시험");
  check("이름으로 거름", (await ev(`[...document.querySelectorAll(".td-np-name")].map((e) => e.textContent).join()`)) === "시험 준비");
  await shot("hub-memonote-pick");
  await send("Input.dispatchKeyEvent", { type: "keyDown", key: "Enter", code: "Enter", windowsVirtualKeyCode: 13 }); await sleep(900);
  check("고르면 카드로: 제목·앞부분·폴더", /시험 준비.*시편 세 개 준비.*게이지 영점 확인.*노트 · 업무$/.test((await text(card)).replace(/\n/g, "")), await text(card));
  const made = (await memos()).find((n) => n.note);
  check("메모 파일에는 경로와 링크 한 줄만, 노트 본문은 없음", made.note.path === "업무/시험 준비.md" && /^\[시험 준비\]\(ergo:\/\/note\/\S+\)$/.test(made.body) && !JSON.stringify(made).includes("시편"), JSON.stringify(made.body));
  check("목록 창이 닫히고 메뉴는 한 줄", await ev(`!document.querySelector(".td-notepick") && (() => { const r = [...document.querySelector(".td-memo .td-notebar").children].filter((e) => e.getClientRects().length).map((e) => e.getBoundingClientRect()); return Math.max(...r.map((x) => x.top)) < Math.min(...r.map((x) => x.bottom)); })()`));

  await ev(`window.__vault["업무/시험 준비.md"] = "고친 첫 줄\\n둘째 줄"; true`); await sleep(3600);
  check("노트를 고치면 카드도 바뀜", (await text(card)).includes("고친 첫 줄") && !(await text(card)).includes("시편"), await text(card));
  await shot("hub-memonote-card");

  await mouse(await centre(`document.querySelector("${card} .td-nb-body")`));
  check("누르면 그 노트가 열림(편집 칸은 안 뜸)", (await ev(`window.__opened.join()`)) === "ergo://note/업무/시험 준비.md?vault=V" && !(await ev(`!!document.querySelector(".td-note-ta")`)), await ev(`window.__opened.join()`));
  await mouse(await centre(`document.querySelector("${card} .td-nb-body")`), { to: [64, 48] });
  const moved = (await memos()).find((n) => n.id === made.id);
  check("끌면 옮겨지고 노트는 열리지 않음", moved.x !== made.x && (await ev(`window.__opened.length`)) === 1, `${made.x} → ${moved.x}`);
  await mouse(await centre(`document.querySelector('.td-memo .td-note[data-id="${plain}"] .td-nb-body')`));
  check("보통 메모는 눌러도 노트를 열지 않음", (await ev(`window.__opened.length`)) === 1);

  await rpc("memo_note_fix", { id: made.id, note: { path: "업무/시험 준비.md", vault: "V", print: "p11" }, body: made.body }); // 지문이 적힌 뒤(화면은 10초 뒤에 적는다)
  await sleep(2600);
  await ev(`(() => { const v = window.__vault; v["보관/새 이름.md"] = v["업무/시험 준비.md"]; delete v["업무/시험 준비.md"]; return true; })()`); await sleep(4000);
  const follow = (await memos()).find((n) => n.id === made.id);
  check("밖에서 옮기고 이름을 바꿔도 따라감(카드·메모 파일 모두)", (await text(`${card} .td-nc-title`)) === "새 이름" && follow.note.path === "보관/새 이름.md" && follow.body.startsWith("[새 이름]"), JSON.stringify([await text(`${card} .td-nc-title`), follow.note.path]));

  const find = async (v) => { await ev(`(() => { const s = document.querySelector(".td-memo .td-search"); s.value = ${JSON.stringify(v)}; s.dispatchEvent(new Event("input", { bubbles: true })); return true; })()`); await sleep(900); };
  await find("둘째");
  check("내용으로 찾기: 카드에 보이는 노트 글로 찾아짐", await ev(`document.querySelector("${card}").classList.contains("found")`));
  await find("vault");
  check("내용으로 찾기: 링크 주소 글자로는 안 찾아짐", !(await ev(`document.querySelector("${card}").classList.contains("found")`)));
  await find("");

  await ev(`delete window.__vault["보관/새 이름.md"]; true`); await sleep(4000);
  check("노트가 없어지면 없다고 보임", (await text(card)).includes("노트를 찾지 못했습니다"), await text(card));
  await mouse(await centre(`document.querySelector("${card} .td-nb-body")`));
  check("없어진 노트는 눌러도 열지 않음", (await ev(`window.__opened.length`)) === 1);
  await shot("hub-memonote-missing");
  await mouse(await centre(`document.querySelector("${card} .td-nb-body")`), { button: "right" });
  await menuPick("다른 노트로 잇기"); await type("공구");
  await ev(`document.querySelector(".td-np-list .mi").click()`); await sleep(900);
  check("다른 노트로 잇기", (await text(card)).includes("토크 렌치") && (await memos()).find((n) => n.id === made.id).note.path === "공구 목록.md", await text(card));

  await mouse(await centre(`document.querySelector("${card} .td-nb-body")`), { button: "right" });
  await menuPick("지우기");
  check("카드를 지워도 노트는 남음", !(await ev(`!!document.querySelector("${card}")`)) && (await ev(`"공구 목록.md" in window.__vault`)));
  await rpc("memo_change", { changes: { [made.id]: { deleted: false } } });
  await ev(`window.__mode = "off"; true`); await sleep(4000);
  check("노트를 읽을 수 없으면 이름만", (await text(`${card} .td-nc-title`)) === "공구 목록" && (await text(card)).includes("허브 탭에서 보입니다"), await text(card));
  check("처리 안 된 오류 없음", !(await ev(`window.__rej.length`)) && !consoleErrors.length, JSON.stringify([await ev(`window.__rej`), consoleErrors]).slice(0, 600));
} catch (e) { check("시험 중 예외 없음", false, String(e.stack || e)); } finally { /* 아래에서 닫는다 */ }
const { pass, fail } = results();
close(); stop();
console.log(`\n${pass} 통과, ${fail} 실패`);
process.exit(fail ? 1 : 0);
