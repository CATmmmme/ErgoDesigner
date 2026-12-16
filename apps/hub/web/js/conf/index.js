// 설정·업데이트(W9) 시작 연결 — app.js 가 시작 끝에 한 번 부른다. 시작 확인·시험 경로(ERGOHUB_SMOKE_UPDATE_ZIP).
// 끌어놓기는 틀(app.js)이 `tauri://drag-drop` 을 한 곳에서 받아 `takeDrop` → 도구(`drawbom:drop`) 순으로 넘긴다(설계도 5.5).
import { invoke, listen } from "../api.js";
import { S } from "../state.js";
import { rebindVersion } from "../head.js";
import { initDiag } from "./diag.js";
import { initFeedback } from "./feedback.js";
import { info, aboutBox } from "../dialog.js";
import { say } from "../status.js";
import { startImport } from "./p_io.js";
import { embedded } from "../host.js";
import { acceptFolderDrop, askFolder, checkNow, handleDrop } from "./update.js";

/** 끌어놓은 경로를 conf 가 가져가는지 — 가져가면 true(도구에 넘기지 않는다). 원본 전역 처리기 순서: 확인 폴더 지정 창 → 업데이트 zip → 설정 zip.
 *  업데이트 zip 이 아닌 zip(설정 zip 도 아닌 것 포함)·zip 이 아닌 파일은 false 라 앞에 보이는 도구가 받는다. 틀이 부른다. */
export async function takeDrop(files) {
  if (!files.length) return false;
  if (await acceptFolderDrop(files)) return true;
  if (!files.some((f) => /\.zip$/i.test(f))) return false;   // zip 이 아니면 이 처리기와 상관없다
  if (!embedded && await handleDrop(files)) return true;   // 탭(embedded) 안에는 업데이트 zip 살피기가 없다(update_drop 은 탭에서 거절) — 건너뛰고 설정 zip·도구 갈래로(R0748 결함 찾기 1회차 2)
  // 설정 zip(manifest kind) 이면 가져오기 미리보기 — 아니면 false(도구에게)
  if (await invoke("conf_is_settings_zip", { path: files[0] })) { await startImport(files[0]); return true; }
  return false;
}

export async function initConf() {
  initDiag();
  await bindVersion();
  if (S.info.mobile) return;   // 안드로이드: 업데이트 확인 폴더 지정 창·시작 확인·개선 요청·옛 MDesign 옮김 알림이 없다(R0688) — 앱 갱신은 설치 파일
  initFeedback();   // 기다리지 않는다 — 단추·시작 확인은 따로 돈다
  await showMigration();
  if (embedded) return;   // 업데이트 시작 확인·확인 폴더 지정 창은 실행 파일 주인(단독판)만 — 탭 안에서는 껍데기가 갱신된다
  let s;
  try { s = await invoke("update_startup"); } catch { return; }   // 시작 확인은 덤 — 못 해도 조용히(원본도 시작 확인 오류를 알리지 않는다)
  if (s.smoke_zip) { setTimeout(() => handleDrop([s.smoke_zip], { auto: true }), 500); return; }   // 시험 경로 — 확인 창에 자동 [업데이트]
  if (s.ask) await askFolder();
  else if (s.check) await checkNow(false);
}

/** 시작 때 옛 MDesign 자료·바로가기를 옮겼으면 알린다 — 처음 옮긴 때만 모달, 그 밖은 상태줄 한 줄(원본 `migration_notice`) */
async function showMigration() {
  let n;
  try { n = await invoke("conf_migration"); } catch { return; }   // 알림은 덤 — 못 읽어도 조용히
  if (!n) return;
  if (n.kind === "modal") await info("옛 MDesign 설정 이전", n.text, n.level === "warn" ? "warn" : "");
  else say(n.text, n.level === "warn" ? "warn" : "ok");
}

/** 버전 단추 — 툴팁에 최신 5판 업데이트 내역, 누르면 전체 내역 창(원본 version_tooltip). 읽지 못하면 W0 의 정보 창 그대로 */
async function bindVersion() {
  let c;
  try { c = await invoke("conf_changelog"); } catch { return; }
  rebindVersion(() => aboutBox(c.title, c.text), c.tooltip);
}
