// [업데이트] 쪽(원본 UpdatePage) — 업데이트 확인 폴더·시작할 때 확인·[지금 확인]·마지막 확인·이전 판으로·zip 고르기. 값은 이 PC 설정(`ui.update_*`)이고 내보내기에 넣지 않는다.
// 확인·업데이트·되돌리기 흐름은 update.js(끌어놓기와 같은 길), 규칙은 Rust(update·update_check).
import { h } from "../dom.js";
import { invoke, pickFolder } from "../api.js";
import { S } from "../state.js";
import { btn, check, hint, line, status } from "./kit.js";
import { checkNow, fetchAndStage, pickZipAndUpdate, startRollback } from "./update.js";

const ACT_LABEL = { new: "업데이트", same: "다시 설치" };
const LEVEL = { new: "ok", same: "", latest: "ok", error: "error", skipped: "" };

export async function buildUpdate() {
  let st = await invoke("update_state");
  const input = h("input", { class: "input", type: "text", "aria-label": "확인 폴더", placeholder: "새 판 zip 을 올려 두는 폴더" });
  const msg = status();
  const last = h("div", { class: "set-what" });
  const skipText = h("span", { class: "set-what" });
  const skipBtn = btn("건너뛰기 취소", () => save({ update_skip: "" }), { cls: "sm" });
  const act = btn("", () => { if (actRes) fetchAndStage(actRes); }, { pri: true });
  const rbBtn = btn("이전 판으로", () => startRollback());
  const rbText = h("span", { class: "set-what" });
  let actRes = null;

  async function save(values, note) {
    try { st = { ...st, ...(await invoke("update_folder_set", { values })) }; show(); if (note) msg.say(note, "ok"); } catch (e) { msg.say(`저장하지 못했습니다 — ${e}`, "error"); }
  }
  function show() {
    input.value = st.folder.update_dir;
    last.textContent = st.last_text;
    skipText.textContent = st.folder.update_skip ? `건너뛴 판: ${st.folder.update_skip}` : "";
    skipBtn.hidden = !st.folder.update_skip;
    rbBtn.disabled = !st.rollback.ok;
    rbText.textContent = st.rollback_line;
  }
  async function checkClick() {
    const path = input.value.trim().replace(/^"|"$/g, "");
    if (path !== st.folder.update_dir) await save({ update_dir: path }, "업데이트 확인 폴더를 저장했습니다");
    if (!path) { msg.say("업데이트 확인 폴더를 먼저 정하세요", "warn"); return; }
    msg.say("확인 중…");
    const r = await checkNow(true);
    st = await invoke("update_state"); show();
    const res = r && r.result;
    actRes = res && ACT_LABEL[res.status] ? res : null;
    act.hidden = !actRes;
    if (actRes) act.textContent = ACT_LABEL[res.status];
    if (!res) { msg.say(r?.status_text || "확인하지 않았습니다", "warn"); return; }
    const ig = res.ignored && res.ignored.length ? `\n무시한 zip: ${res.ignored.slice(0, 4).map(([n, why]) => `${n}(${why})`).join("; ")}` : "";
    msg.say(`${res.message}${ig}`, LEVEL[res.status] || "");
  }
  input.addEventListener("change", () => save({ update_dir: input.value.trim().replace(/^"|"$/g, "") }, "업데이트 확인 폴더를 저장했습니다"));
  const onStart = check("시작할 때 확인", st.folder.update_on_start, (v) => save({ update_on_start: v }));
  const ask = check("폴더가 비었으면 시작할 때 '업데이트 확인 폴더 지정' 창 띄우기", !st.folder.update_ask_off, (v) => save({ update_ask_off: !v }));
  act.hidden = true;
  const el = h("div", { class: "col" },
    hint(`이 폴더에서 ${S.info.pack}-<판>.zip 을 찾아 지금보다 높은 판이 있으면 업데이트할지 묻습니다(가장 높은 판). [지금 확인]은 지금과 같은 판 zip 도 다시 설치할지 묻습니다. 네트워크 폴더도 읽기만 하고, zip 은 이 PC 로 복사해 풉니다. 끌어놓기 업데이트도 그대로 됩니다.`),
    h("div", { class: "conf-path" }, h("span", { class: "lbl", text: "확인 폴더" }), input, btn("폴더 고르기…", async () => { const p = await pickFolder({ title: "업데이트 확인 폴더", initial: input.value || undefined }); if (p) { input.value = p; await save({ update_dir: p }, "업데이트 확인 폴더를 저장했습니다"); } })),
    onStart.el, ask.el,
    line("", btn("지금 확인", checkClick, { pri: true }), skipText, skipBtn),
    last,
    line("", act, msg.el),
    line("", rbBtn, rbText),
    line("", btn("zip 고르기…", () => pickZipAndUpdate()), h("span", { class: "set-what", text: "받아 둔 업데이트 zip(다음 판·이전 파이썬 판 모두)을 골라 바로 업데이트합니다." })));
  show();
  return { el };
}
