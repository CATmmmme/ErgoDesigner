// 한글 조합 Enter·Esc 가드 시험(관리 유닛 요청 2026-12-01) — ① 정적: 웹 화면 코드에서 Enter·Esc 를 비교하는 줄은 맨 앞(앞 6줄 안)에서 isImeKeyEvent(e) 로 조합 중 키를 넘겨야 한다(입력칸이 아닌 것만 아래 EXEMPT).
// ② 화면: isComposing:true·keyCode 229 키 사건이 대화 상자 확정·개선 요청 전송·Esc 닫기를 부르지 않고, 조합 아닌 키는 그대로 동작한다. 윈도 WebView2 의 실제 한글 입력기는 여기서 못 본다(리눅스 헤드리스 크롬에는 한글 IME 가 없다).
// 사용: node tests/web/ime_check.mjs <크롬 경로> <캡처 폴더>
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { launch, WEB } from "./harness.mjs";

const EXEMPT = [   // 입력칸이 아니라 단추·타일·메뉴·끌기·알림 창 — 조합이 있을 수 없는 곳
  ["float/alarm.js", "알람 창에는 입력칸이 없다"], ["menu.js", "메뉴 닫기"], ["tabs.js", "탭 끌기 취소"],
  ["tools/shortcuts/drag.js", "끌기 취소"], ["tools/shortcuts.js", 'e.key === "Enter" || e.key === " "'], ["tools/todo/util.js", "const key = (e) => { if (e.key === \"Escape\")"],
  ["tools/drawing_index.js", 'hint: "Enter"'],
];
const walk = (d) => readdirSync(d).flatMap((n) => { const p = join(d, n); return statSync(p).isDirectory() ? walk(p) : p.endsWith(".js") ? [p] : []; });
const RE = /["'](Enter|NumpadEnter|Escape|Esc)["']|keyCode\s*===?\s*(13|27)\b/;
const bare = [];
for (const f of walk(join(WEB, "js"))) {
  const rel = f.slice(join(WEB, "js").length + 1).replaceAll("\\", "/"), L = readFileSync(f, "utf8").split("\n");
  L.forEach((l, i) => {
    if (!RE.test(l) || /^\s*\/\//.test(l)) return;
    if (/isImeKeyEvent/.test(L.slice(Math.max(0, i - 6), i + 1).join("\n"))) return;
    if (EXEMPT.some(([f2, frag]) => f2 === rel && (frag.length < 20 || l.includes(frag)))) return;
    bare.push(`${rel}:${i + 1}`);
  });
}

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/ime_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: ["mock_conf.js"] });
const { A, check, sleep } = T;
const ev = (s) => A.ev(s);
check("정적: Enter·Esc 를 비교하는 입력칸 처리기는 모두 isImeKeyEvent 가드가 맨 앞에 있다", bare.length === 0, bare.join(", "));
check("정적: isImeKeyEvent 는 dom.js 에 하나만 정의(다른 파일에 isComposing||229 따로 두지 않음)", !walk(join(WEB, "js")).some((f) => !f.endsWith("dom.js") && /isComposing\s*\|\|\s*\w+\.keyCode\s*===\s*229/.test(readFileSync(f, "utf8"))));

await T.open("");
// 키 사건: 조합 중(isComposing) · 입력기 처리 중(keyCode 229, isComposing 없음) · 보통
const press = (sel, key, init) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); e.dispatchEvent(new KeyboardEvent('keydown', Object.assign({ key: ${JSON.stringify(key)}, bubbles: true, cancelable: true }, ${JSON.stringify(init)}))); })()`);
const COMPOSE = [{ isComposing: true }, { keyCode: 229 }];

// ① 공용 대화 상자(dialog.js) — 입력칸의 Enter 는 기본 단추, Esc 는 취소
await ev(`(async () => { const { dialog } = await import('/js/dialog.js'); const { h } = await import('/js/dom.js');
  window.__ime = { r: undefined }; dialog({ title: '조합 시험', body: h('input', { class: 'input', type: 'text', 'aria-label': '이름' }), buttons: [{ text: '저장', value: 'ok', pri: true }, { text: '취소', value: null }] }).then((v) => { window.__ime.r = v; }); })()`);
await sleep(200);
for (const init of COMPOSE) for (const key of ["Enter", "Escape"]) {
  await press(".dialog input", key, init); await sleep(60);
  check(`대화 상자: 조합 중 ${key}(${JSON.stringify(init)}) → 닫히지 않음`, await ev(`window.__ime.r === undefined && !!document.querySelector('.dialog')`));
}
await press(".dialog input", "Enter", {}); await sleep(120);
check("대화 상자: 조합 아닌 Enter → 기본 단추(저장)로 닫힘", await ev(`window.__ime.r === 'ok' && !document.querySelector('.dialog')`));

// ② 개선 요청 쓰기 창(conf/feedback.js) — 제목 칸 Enter = 전송, Ctrl+Enter(내용) = 전송, Esc = 닫기
const setIn = (sel, v) => ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); e.value = ${JSON.stringify(v)}; e.dispatchEvent(new Event('input', { bubbles: true })); })()`);
const sends = () => ev(`window.__conf.fb.sends.length`);
await ev(`(async () => { const m = await import('/js/conf/feedback.js'); m.openFeedback(); })()`); await sleep(300);
await setIn(".fb-win input", "조합 시험"); await setIn(".fb-win textarea", "내용");
for (const init of COMPOSE) {
  await press(".fb-win input", "Enter", init); await press(".fb-win textarea", "Enter", { ...init, ctrlKey: true }); await press(".fb-win input", "Escape", init); await sleep(120);
  check(`개선 요청: 조합 중(${JSON.stringify(init)}) 제목 Enter·내용 Ctrl+Enter 는 전송 안 함, Esc 는 창을 안 닫음`, (await sends()) === 0 && await ev(`!!document.querySelector('.fb-win')`));
}
await press(".fb-win input", "Enter", {}); await sleep(250);
check("개선 요청: 조합 아닌 제목 Enter → 전송(1건)·창 닫힘", (await sends()) === 1 && await ev(`!document.querySelector('.fb-win')`));
await ev(`(async () => { const m = await import('/js/conf/feedback.js'); m.openFeedback(); })()`); await sleep(300);
await press(".fb-win input", "Escape", {}); await sleep(150);
check("개선 요청: 조합 아닌 Esc → 창 닫힘", await ev(`!document.querySelector('.fb-win')`));

await T.finish();
