// [내보내기·가져오기] 쪽(원본 SettingsDialog 의 내보내기 + PreviewDialog) — 도구별 개인 설정을 zip 한 개로 내보내거나 가져온다.
// 형식·검증·적용은 Rust(settings_io)이고 파이썬 판(1.43.2)이 내보낸 zip 도 읽고, 이 판이 내보낸 zip 도 파이썬 판이 읽는다.
import { h } from "../dom.js";
import { invoke, pickFile, saveFile, shellOpen } from "../api.js";
import { info } from "../dialog.js";
import { runExitHooks } from "../exit.js";
import { say } from "../status.js";
import { btn, check, hint, modal, status } from "./kit.js";

const ZIP_FILTERS = [["ErgoHub 설정 (*.zip)", "*.zip"], ["모든 파일 (*.*)", "*.*"]];

export async function buildIo() {
  const { tools } = await invoke("conf_tools");
  const msg = status();
  const boxes = {}, opts = {};
  const all = check("전체 선택", true, (on) => { for (const b of Object.values(boxes)) b.input.checked = on; });
  const rows = tools.flatMap((t) => {
    boxes[t.key] = check(t.label, true, () => { all.input.checked = Object.values(boxes).every((b) => b.input.checked); });
    const sub = t.options.map((o) => { opts[o.key] = check(o.label, false, () => {}); return h("div", { class: "set-sub" }, opts[o.key].el); });
    return [h("div", { class: "set-sub" }, h("div", { class: "set-line" }, boxes[t.key].el, h("span", { class: "set-what", text: `(${t.what})` }))), ...sub];
  });
  const picked = () => Object.keys(boxes).filter((k) => boxes[k].input.checked);

  async function exportNow() {
    const sel = picked();
    if (!sel.length) { msg.say("내보낼 도구를 하나 이상 고르세요.", "warn"); return; }
    const dest = await saveFile({ title: "설정 내보내기", filters: ZIP_FILTERS, default_name: await invoke("conf_export_name", { tools: sel }), default_ext: "zip" });
    if (!dest) return;
    msg.say("내보내는 중…");
    try {
      const r = await invoke("conf_export", { path: dest, tools: sel, options: Object.fromEntries(Object.entries(opts).map(([k, v]) => [k, v.input.checked])) });
      msg.say(r.text, "ok"); say(r.status, "ok");
    } catch (e) { msg.say(`내보내지 못했습니다: ${e}`, "error"); }
  }
  async function importNow() {
    const p = await pickFile({ title: "설정 가져오기", filters: ZIP_FILTERS });
    if (p) await startImport(p);
  }
  const el = h("div", { class: "col" },
    hint("도구별 개인 설정(경로·옵션·대응 문구·할 일 등)을 zip 한 개로 내보내거나 가져옵니다. 내보낸 파일에는 이 PC 의 경로가 들어 있을 수 있으니 필요한 곳에만 두세요. 설정 zip 을 이 창에 끌어놓아도 가져옵니다."),
    all.el, ...rows, msg.el,
    h("div", { class: "set-line" }, btn("내보내기…", exportNow, { pri: true }), btn("가져오기…", importNow),
      btn("백업 폴더 열기", async () => { try { await shellOpen(await invoke("conf_backups_dir")); } catch (e) { msg.say(`백업 폴더를 열지 못했습니다: ${e}`, "error"); } })));
  return { el };
}

/** 설정 zip 을 읽어 미리보기 창을 띄운다(끌어놓기·[가져오기…] 가 같이 쓴다). 못 쓰는 파일이면 알린다 — 원본 `open_preview` */
export async function startImport(path) {
  say("설정 파일 확인 중…");
  let r;
  try { r = await invoke("conf_import_open", { path }); } catch (e) { await info("설정 가져오기", `파일을 읽지 못했습니다.\n${e}`, "error"); return; }
  if (r.status) say(r.status.text, r.status.level);
  if (r.kind === "message") { await info(r.title, r.text, r.level); return; }
  await previewDialog(r);
}

async function previewDialog(r) {
  const m = modal({ title: "설정 가져오기 — 미리보기", cls: "set-pv" });
  const sel = {};
  const pre = h("textarea", { class: "set-pre", readonly: "", "aria-label": "적용하면 바뀌는 것", rows: "9" });
  const mode = { v: "replace" };
  const msg = status();
  const refresh = async () => {
    const tools = Object.keys(sel).filter((k) => sel[k].input.checked);
    apply.disabled = !tools.length;
    try { pre.value = await invoke("conf_import_preview", { tools, mode: mode.v }); } catch (e) { pre.value = `미리보기 실패: ${e}`; }
  };
  const boxes = r.tools.map((t) => { sel[t.key] = check(t.label, true, refresh); return sel[t.key].el; });
  const radios = r.modes.map((o) => {
    const input = h("input", { type: "radio", name: "set-import-mode", value: o.key });
    input.checked = o.key === mode.v;
    input.addEventListener("change", () => { mode.v = o.key; refresh(); });
    return h("label", {}, input, h("span", { text: o.text }));
  });
  const apply = btn("적용", () => doApply(), { pri: true });
  m.body.append(h("div", { class: "col" },
    h("div", { text: r.name }), hint(`만든 때 ${r.created} · ${r.app} ${r.app_version} · 도구 ${r.tools.length}개`),
    h("div", { class: "set-lines" }, ...boxes), h("div", { class: "set-h", text: "적용 방식" }), h("div", { class: "set-radios" }, ...radios),
    pre, hint(r.note), msg.el));
  m.foot.append(btn("취소", () => m.close(null)), apply);
  async function doApply() {
    const tools = Object.keys(sel).filter((k) => sel[k].input.checked);
    if (!tools.length) return;
    const failed = await runExitHooks();
    if (failed.length) { msg.say("편집 내용을 저장하지 못해 가져오기를 취소했습니다. 다시 저장한 뒤 시도하세요.", "error"); return; }
    apply.disabled = true;
    msg.say("백업하고 적용하는 중…");
    let res;
    try { res = await invoke("conf_import_apply", { tools, mode: mode.v }); } catch (e) { msg.say(`적용하지 못했습니다(바뀐 것 없음 또는 일부만): ${e}`, "error"); apply.disabled = false; return; }
    m.body.replaceChildren(h("div", { class: "col" }, h("div", { class: "set-status", "data-level": "ok", text: res.text })));
    m.foot.replaceChildren(btn("나중에", () => m.close(true)), btn("지금 다시 시작", () => invoke("conf_restart").catch((e) => info("다시 시작", String(e), "error")), { pri: true }));
    say("설정을 가져왔습니다 — 다시 시작하면 반영됩니다", "ok");
    document.dispatchEvent(new CustomEvent("hub:settings-reread")); // 가져온 값이 디스크에 들어갔다 — 설정 탭 허브 갈래가 코어에서 다시 읽는다(나2 결함 찾기 1회차 3)
  }
  await refresh();
  await m.done;
}
