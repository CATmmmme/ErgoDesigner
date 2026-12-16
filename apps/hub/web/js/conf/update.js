// 업데이트 화면 — 끌어놓기·확인 폴더·이전 판으로. 규칙·글은 모두 Rust(drawbom-core update·update_check)가 만들고 여기는 보이기·누르기만 한다.
// 흐름 원본: drawbom/ui/update_ui.py — 확인 → 풀기(진행 막대) → 종료 훅(저장 실패면 [그래도 업데이트]) → 교체 스크립트 넘기기 → 앱 종료.
import { h } from "../dom.js";
import { invoke, listen, pickFile, pickFolder } from "../api.js";
import { dialog, info } from "../dialog.js";
import { runExitHooks } from "../exit.js";
import { S } from "../state.js";
import { say } from "../status.js";
import { leaveModal } from "../motion.js";

const title = () => `${S.info.title} 업데이트`;
let busy = false;

/** 예·아니오 — 단추 글을 정한다. enter: 기본(Enter) 단추가 [예] 인가 */
async function ask(t, text, yes, level = "", { enter = true } = {}) {
  return (await dialog({ title: t, body: text, level, buttons: [{ text: "취소", value: false, pri: !enter }, { text: yes, value: true, pri: enter }] })) === true;
}

/** 진행 창 — 닫기 단추 없음. set(비율|null, 글) · close() */
function progressBox(t, text) {
  const fill = h("i");
  const bar = h("div", { class: "conf-bar", role: "progressbar", "aria-label": "진행" }, fill);
  const label = h("div", { class: "conf-bar-text", text: "준비" });
  const scrim = h("div", { class: "scrim", "data-motion": "fade" }, h("div", { class: "dialog", role: "dialog", "aria-modal": "true", "aria-label": t, "data-motion": "pop" },
    h("h2", { text: t }), h("div", { class: "db" }, h("div", { class: "conf-prog" }, h("div", { text }), bar, label))));
  document.body.append(scrim);
  return {
    set(frac, msg) {
      bar.classList.toggle("busy", frac === null || frac === undefined);
      if (typeof frac === "number") fill.style.setProperty("--p", String(Math.round(Math.max(0, Math.min(1, frac)) * 100) / 100));
      label.textContent = msg || "";
    },
    close() { leaveModal(scrim); },
    el: scrim,
  };
}

/** 앱 종료 저장 훅을 돌린다 — 저장 못 한 도구가 있으면 알리고 고르게 한다(1.7.3). 계속해도 되면 true */
async function whenSaved(action) {
  const failed = await runExitHooks();
  if (!failed.length) return true;
  const t = await invoke("update_save_fail_text", { names: failed, action });
  return (await dialog({ title: title(), body: t.text, level: "warn", buttons: [{ text: "취소", value: false, pri: true }, { text: t.yes, value: true }] })) === true;
}

/** 풀기 → 종료 훅 → 넘기기. path: 검증을 통과한 zip */
async function stageAndHandOver(path, version) {
  if (busy) { await info(title(), "업데이트를 이미 진행 중입니다.", "warn"); return; }
  busy = true;
  const prog = progressBox(title(), `${S.info.version} → ${version} 풀고 검증하는 중…`);
  say(`업데이트 ${version} 풀고 검증하는 중…`);
  const off = await listen("update:progress", (p) => prog.set(p.frac, p.text));
  try {
    await invoke("update_stage", { path });
  } catch (e) {
    off(); prog.close(); busy = false;
    say(`업데이트 실패: ${e}`, "error");
    await info(title(), `업데이트 zip 을 풀거나 검증하지 못했습니다 — 아무것도 바꾸지 않았습니다.\n\n${e}`, "error");
    return;
  }
  off();
  if (!(await whenSaved("update"))) {
    prog.close(); busy = false;
    await invoke("update_cancel");
    say("업데이트를 취소했습니다(저장하지 못한 도구가 있음).", "warn");
    return;
  }
  prog.set(1, "교체 준비 끝");
  say(`업데이트: 프로그램을 닫고 ${version} 로 바꿉니다…`, "ok");
  try {
    await invoke("update_handover");
  } catch (e) {
    prog.close(); busy = false;
    say(`업데이트 실패: ${e}`, "error");
    await info(title(), `업데이트 zip 을 풀거나 검증하지 못했습니다 — 아무것도 바꾸지 않았습니다.\n\n${e}`, "error");
  }
}

/** 끌어놓은(또는 고른) 경로들 처리 — 업데이트 zip 이면 처리하고 true, 아니면 false(다음 처리기에게). 원본 `handle_drop`. auto: 확인 없이 [업데이트](시험 경로) */
export async function handleDrop(files, { auto = false } = {}) {
  let r;
  try { r = await invoke("update_drop", { files }); } catch (e) { say(`업데이트 zip 을 살펴보지 못했습니다 — ${e}`, "error"); return true; }
  if (r.kind === "none") return false;
  if (r.status) say(r.status.text, r.status.level);
  if (r.kind === "message") { await info(r.title, r.text, r.level); return true; }
  if (auto || await ask(r.title, r.text, "업데이트", r.level === "warn" ? "warn" : "")) await stageAndHandOver(r.path, r.version);
  return true;
}

/** [zip 고르기…] — 끌어놓기와 같은 흐름. 업데이트 zip 이 아니면 알린다 */
export async function pickZipAndUpdate() {
  const p = await pickFile({ title: "업데이트 zip 고르기", filters: [["업데이트 zip", "*.zip"], ["모든 파일", "*.*"]] });
  if (!p) return;
  if (!(await handleDrop([p]))) await info(title(), `업데이트 zip 이 아닙니다.\n\n파일: ${p}`, "warn");
}

// ---- 업데이트 확인 폴더 ---------------------------------------------------------------------------------------------

export async function fetchAndStage(res) {
  say(`업데이트 ${res.version} 받는 중…`);
  let local;
  try { local = await invoke("update_fetch", { path: res.path, version: res.version }); } catch (e) {
    say(`업데이트 zip 을 복사하지 못했습니다: ${String(e).split("\n")[0]}`, "error");
    await info(title(), String(e), "warn");
    return;
  }
  await stageAndHandOver(local, res.version);
}

/** 새 판 모달 — [업데이트] [업데이트 내역 보기] [이 버전 건너뛰기] [나중에] */
async function showNewVersion(res, text) {
  for (;;) {
    const v = await dialog({ title: title(), body: text, wide: true, buttons: [
      { text: "업데이트", value: "update", pri: true }, { text: "업데이트 내역 보기", value: "log" }, { text: "이 버전 건너뛰기", value: "skip" }, { text: "나중에", value: "later" }] });
    if (v === "update") { await fetchAndStage(res); return; }
    if (v === "log") {
      const t = await invoke("update_changelog", { path: res.path });
      await info(`${title()} — ${res.version} 업데이트 내역`, t);
      continue;
    }
    if (v === "skip") say(await invoke("update_skip", { version: res.version }));
    return;
  }
}

/** 같은 판 모달(1.0.1, [지금 확인]만) — [다시 설치] [나중에] */
async function showSameVersion(res, text) {
  const v = await dialog({ title: title(), body: text, wide: true, buttons: [{ text: "다시 설치", value: "update", pri: true }, { text: "나중에", value: "later" }] });
  if (v === "update") await fetchAndStage(res);
}

/** 업데이트 확인 폴더 확인 — manual([지금 확인]): 건너뛴 판도 묻고 같은 판 zip 도 찾으며 최신·폴더 없음도 상태 줄에 알린다. 결과(없으면 null) */
export async function checkNow(manual = false) {
  if (manual) say("업데이트 확인 중…");
  let r;
  try { r = await invoke("update_check", { manual }); } catch (e) { say(`업데이트 확인 오류: ${e}`, "warn"); return null; }
  if (r.status_text) say(r.status_text, r.level || "");
  if (!r.ran) return null;
  const res = r.result;
  if (res.status === "new") await showNewVersion(res, r.new_text);
  else if (res.status === "same" && manual) await showSameVersion(res, r.same_text);
  return r;
}

// ---- 이전 판으로 -----------------------------------------------------------------------------------------------------

export async function startRollback() {
  if (busy) { await info(title(), "업데이트를 이미 진행 중입니다.", "warn"); return; }
  const r = await invoke("update_rollback_ask");
  if (!r.ok) { await info(title(), r.text, r.level || ""); return; }
  if (!(await ask(r.title, r.text, "이전 판으로", "warn"))) return;
  busy = true;
  if (!(await whenSaved("rollback"))) { busy = false; say("이전 판으로 되돌리기를 취소했습니다(저장하지 못한 도구가 있음).", "warn"); return; }
  say(`이전 판으로: 프로그램을 닫고 ${r.version || "이전 판"} 로 바꿉니다…`, "ok");
  try {
    await invoke("update_rollback_handover");
  } catch (e) {
    busy = false;
    say(`이전 판으로 되돌리지 못했습니다: ${e}`, "error");
    await info(title(), `이전 판으로 되돌리지 못했습니다 — 아무것도 바꾸지 않았습니다.\n\n${e}`, "error");
  }
}

// ---- 시작할 때 '업데이트 확인 폴더 지정' 창(0.7.0) ---------------------------------------------------------------------

let askSetter = null;
/** 지정 창이 떠 있으면 끌어놓은 경로를 받아 폴더로 채운다 — 받았으면 true */
export async function acceptFolderDrop(files) {
  if (!askSetter || !files.length) return false;
  askSetter(await invoke("update_folder_of", { path: files[0] }));
  return true;
}

/** 폴더 고르기·끌어놓기 줄 + [다시 묻지 않기] + [저장]·[나중에]. Esc = [나중에]. 저장하면 `update_dir` 에 적고 '시작할 때 확인' 이면 바로 한 번 확인한다. */
export async function askFolder() {
  const input = h("input", { class: "input", type: "text", "aria-label": "확인 폴더", placeholder: "새 판 zip 을 올려 두는 폴더" });
  const never = h("input", { type: "checkbox" });
  const msg = h("div", { class: "conf-msg", role: "status" });
  const pick = h("button", { type: "button", class: "btn", text: "폴더 고르기…", onclick: async () => { const p = await pickFolder({ title: "업데이트 확인 폴더", initial: input.value || undefined }); if (p) input.value = p; } });
  const body = h("div", { class: "col" },
    h("div", { text: `새 판(${S.info.pack}-<판>.zip)을 올려 두는 폴더를 고르거나 이 창에 끌어놓으세요. 정해 두면 시작할 때 새 판이 있는지 보고 업데이트할지 묻습니다. 나중에 설정 [업데이트] 에서도 바꿀 수 있습니다.` }),
    h("div", { class: "conf-path" }, h("span", { class: "lbl", text: "확인 폴더" }), input, pick),
    h("label", { class: "chk" }, never, h("span", { text: "다시 묻지 않기" })), msg);
  askSetter = (p) => { if (p) input.value = p; };
  try {
    for (;;) {
      const v = await dialog({ title: "업데이트 확인 폴더 지정", body, wide: true, buttons: [{ text: "나중에", value: "later" }, { text: "저장", value: "save", pri: true }] });
      if (v !== "save") {
        if (never.checked) await invoke("update_folder_set", { values: { update_ask_off: true } });
        return "later";
      }
      const path = input.value.trim().replace(/^"|"$/g, "");
      if (!path) { msg.textContent = "폴더를 고르거나 끌어놓으세요(지정하지 않으려면 [나중에])"; continue; }
      const vals = { update_dir: path };
      if (never.checked) vals.update_ask_off = true;
      const st = await invoke("update_folder_set", { values: vals });
      say(`업데이트 확인 폴더를 정했습니다: ${path}`, "ok");
      if (st.folder.update_on_start) checkNow(false);
      return "saved";
    }
  } finally { askSetter = null; }
}
