// 대화 상자가 여럿 떠 있을 때 키(Enter·Esc)는 맨 위 상자만 받는다(ergo-shell 결함 찾기 2회차 지적 3) — 키 한 번에 모두 닫히거나 아래 상자가 먼저 답하면 안 된다.
// 사용: node tests/web/dialog_stack_check.mjs <크롬 경로> <캡처 폴더>
import { launch } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/dialog_stack_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { mocks: ["mock_conf.js"] });
const { A, check, sleep } = T;
const ev = (s) => A.ev(s);
await T.open("");

// 초점이 상자 밖(본문)에 있을 때의 키 — 단추에 초점이 있으면 브라우저가 Enter 를 단추 누름으로 처리해 상자 쪽 처리기는 보지 않는다
const press = (key) => ev(`document.body.dispatchEvent(new KeyboardEvent('keydown', { key: ${JSON.stringify(key)}, bubbles: true, cancelable: true }))`);
const count = () => ev(`document.querySelectorAll('.scrim .dialog').length`);   // 나가는 중인 상자(.scrim-out)는 열린 것으로 세지 않는다
const open3 = () => ev(`(async () => { const { dialog } = await import('/js/dialog.js'); window.__r = []; for (const n of ['아래', '가운데', '위']) dialog({ title: n, body: n, buttons: [{ text: '확인', value: n, pri: true }] }).then((v) => window.__r.push(v)); })()`);

await open3(); await sleep(200);
check("상자 셋이 떠 있다", (await count()) === 3);
await press("Enter"); await sleep(100);
check("Enter 한 번 → 맨 위 상자 하나만 닫힘(위)", (await count()) === 2 && JSON.stringify(await ev("window.__r")) === '["위"]', JSON.stringify(await ev("window.__r")));
await press("Escape"); await sleep(100);
check("Esc 한 번 → 그 아래 상자 하나만 닫힘(가운데는 취소 null)", (await count()) === 1 && JSON.stringify(await ev("window.__r")) === '["위",null]', JSON.stringify(await ev("window.__r")));
await press("Enter"); await sleep(100);
check("마지막 상자는 Enter 로 닫힘(아래)", (await count()) === 0 && JSON.stringify(await ev("window.__r")) === '["위",null,"아래"]', JSON.stringify(await ev("window.__r")));
// 상자가 다 닫힌 뒤 새 상자는 다시 키를 받는다(쌓인 표식이 남지 않는다)
await ev(`(async () => { const { dialog } = await import('/js/dialog.js'); window.__r2 = undefined; dialog({ title: '새', body: 'x' }).then((v) => { window.__r2 = v; }); })()`); await sleep(150);
await press("Enter"); await sleep(100);
check("다 닫힌 뒤 새 상자도 Enter 로 닫힘", (await count()) === 0 && (await ev("window.__r2")) === true);
await T.finish();
