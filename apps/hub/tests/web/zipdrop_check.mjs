// 탭 안 .zip 끌어놓기 시험(R0748 결함 찾기 1회차 2) — 디자이너 허브 탭(window.__ergo)에 .zip 을 끌어 놓으면 업데이트 zip 살피기(update_drop)는 탭에서 막혀 있어
// 예전엔 그 거절 오류를 띄우고 zip 을 삼켰다(설정 zip 가져오기·도구 넘기기가 안 불림). 지금은 탭에서 업데이트 갈래를 건너뛰고 설정 zip → 도구 순으로 넘어간다.
// 사용: node tests/web/zipdrop_check.mjs <크롬 경로> <캡처 폴더>
import { launch } from "./harness.mjs";

const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/zipdrop_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { prelude: "window.__ergo = { id: 'tab-hub', invoke() {}, report() {} };" });
const { A, check, sleep } = T;
const { ev } = A;
const drop = (p) => ev(`window.__emit('tauri://drag-drop', { paths: [${JSON.stringify(p)}], position: { x: 300, y: 300 } })`);

try {
  await A.send("Page.navigate", { url: T.base });
  await A.waitFor("document.querySelector('#app > .panes .tabbar-more')", 8000);
  await sleep(500);

  // 설정 zip 도 업데이트 zip 도 아닌 .zip — 거절 오류 글 없이 설정 zip 인지만 묻고 도구에게 넘어간다
  await ev("window.__calls.length = 0");
  await drop("C:/x/other.zip");
  await sleep(800);
  const txt = await ev("document.body.innerText");
  const calls = await ev("window.__calls");
  check("탭 안 .zip 끌어놓기: 업데이트 zip 거절 오류(단독판에서 하세요 · 살펴보지 못했습니다)가 안 뜸", !/단독판|살펴보지 못했습니다|쓰지 않는 기능/.test(txt), txt.split("\n").filter((l) => /zip|단독판/.test(l)).join(" | "));
  check("탭 안 .zip 끌어놓기: 설정 zip 인지 묻는 갈래(conf_is_settings_zip)까지 감", calls.includes("conf_is_settings_zip"), calls.join());
  check("탭 안 .zip 끌어놓기: 업데이트 zip 살피기(update_drop)는 부르지 않음", !calls.includes("update_drop"), calls.join());

  // 설정 zip — 가져오기 갈래가 불려 그 결과 창이 열린다
  await ev("window.__conf.settingsZips.push('C:/x/settings-backup.zip'); window.__conf.imports['C:/x/settings-backup.zip'] = { kind: 'message', title: '설정 가져오기', text: 'ZIPDROP-MARK', level: 'info' };");
  await ev("window.__calls.length = 0");
  await drop("C:/x/settings-backup.zip");
  await sleep(800);
  const calls2 = await ev("window.__calls");
  const dlg = await ev("document.querySelector('[role=dialog]:not(.pop, .row-pop)')?.innerText || ''");
  check("탭 안 설정 zip 끌어놓기: 설정 가져오기(conf_import_open)가 불리고 그 결과 창이 열림", calls2.includes("conf_import_open") && dlg.includes("ZIPDROP-MARK"), `${calls2.join()} / ${dlg}`);
} catch (e) {
  check("시험 중 예외 없음", false, e.stack || e);
  try { await A.shot("zipdrop-error"); } catch { /* 무시 */ }
}
await T.finish();
