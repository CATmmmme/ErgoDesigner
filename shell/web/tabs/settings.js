// 설정 탭(R0714 3차) — 에르고캐드플러그인 설치·업데이트(src/cad_plugin.rs, R0752 0.1.6)·한 볼트(R0739, src/vault.rs)·패드 폴더(고르기·지우기, src/pad_folder.rs)와 자기 업데이트: 확인 폴더·시작 확인·지금 확인·업데이트·건너뛰기. 명령은 껍데기가 이 웹뷰에만 준다(capabilities/tab-settings.json).
// 정하는 규칙(어느 판이 새 판인가·zip 검증·교체)은 모두 Rust 쪽이고 여기는 보이기만 한다.
// 알림(저장했습니다·확인 결과·오류)은 공용 토스트(`../ui/toast.js`, R0721) — 옆 줄(#status)에는 진행 중 글(확인하는 중…)만 둔다.
import { toast } from "../ui/toast.js";
import { CAT_KEY, mountSettingsNav } from "../ui/settingsnav.js";
import { mountAppSettings } from "../ui/appsettings.js";
const $ = (id) => document.getElementById(id);
const invoke = (cmd, args) => window.__ergo.invoke(cmd, args);
let found = null; // {version, path, same} — same: 지금과 같은 판(다시 설치)
const progress = (text) => { $("status").textContent = text || ""; };
/** 끝난 일의 알림 — 진행 줄은 비우고 토스트로 알린다. level: info|ok|error */
const tell = (text, level = "info") => { progress(""); toast(text, { level }); };

function showFound(f) {
  found = f && f.version ? f : null;
  $("found").hidden = !found;
  if (!found) return;
  $("found-text").textContent = found.same
    ? `지금 쓰는 판(${found.version})이 가장 높은 판입니다 — 다시 설치하면 앱이 잠시 꺼졌다가 다시 열립니다. 노트에 저장 안 된 글이 있으면 설치하지 않습니다.`
    : `새 판 ${found.version} 가 있습니다 — 업데이트하면 앱이 잠시 꺼졌다가 새 판으로 다시 열립니다. 노트에 저장 안 된 글이 있으면 업데이트하지 않습니다.`;
  $("apply").textContent = found.same ? "다시 설치" : "업데이트";
  $("skip").hidden = !!found.same;
}

function render(st) {
  $("ver").textContent = `${st.app} ${st.version}`;
  $("dir").value = st.folder.update_dir;
  $("on-start").checked = st.folder.update_on_start;
  const inst = $("install");
  inst.hidden = st.install.ok;
  inst.textContent = st.install.ok ? "" : st.install.reason;
  $("apply").disabled = !st.install.ok;
  renderFound(st);
}

/** 확인 결과만 다시 그린다 — 입력하던 칸은 안 건드린다 */
function renderFound(st) {
  $("last").textContent = st.last_text;
  if (st.notice) {
    const n = $("notice");
    n.hidden = false;
    n.classList.toggle("bad", !st.notice.ok);
    n.textContent = st.notice.text;
  }
  showFound(st.pending);
}

/** 이 화면을 띄워 둔 사이 시작 확인이 찾은 새 판(디자이너·에르고캐드플러그인)을 보인다 */
async function refreshFound() {
  const st = await invoke("update_state");
  if (st.pending || st.notice) renderFound(st);
  await refreshCad(false);
}

async function refresh() { render(await invoke("update_state")); await refreshVault(); await refreshPrefs(); await refreshPad(); await refreshApps(); refreshDrawbom().catch(() => {}); /* 기다리지 않는다 — DrawBOM 폴더가 느릴 수 있다 */ }

// 한 볼트(R0739, src/vault.rs) — 정한 볼트(saved)와 쓰는 볼트(active)가 다르면 '다음에 켤 때 적용'이다. 복사 기록·경고·노트가 연 다른 볼트로 바꾸기를 보인다.
const AREA = { hub: "허브", "pad-data": "패드 자료", "pad-docs": "패드 문서", "settings-designer": "디자이너 설정", "settings-note": "노트 설정", "settings-pad": "패드 설정" };
function renderVault(st) {
  $("vault-dir").value = st.saved || st.active || "";
  $("vault-pick").disabled = st.forced;
  $("vault-clear").disabled = st.forced || !st.saved;
  const lines = [];
  if (st.forced) lines.push("시험 인자(--vault-dir)가 정한 볼트를 쓰는 중이라 바꿀 수 없어요.");
  else if (st.missing) lines.push("정해 둔 볼트 폴더를 찾을 수 없어요 — 지금은 옛 자리를 쓰고 있어요. 다시 고르거나 지우세요.");
  else if (!st.saved && !st.active) lines.push("아직 한 볼트가 없어요 — 패드·허브 자료는 옛 자리에 있어요. 노트에서 폴더를 열면 그 폴더가 한 볼트가 돼요.");
  else if (st.pending) lines.push(st.active ? `다음에 켤 때 바뀌어요. 지금은 ${st.active} 를 쓰고 있어요.` : "다음에 켤 때 이 볼트로 모아요 — 옛 자리 자료는 복사만 하고 지우지 않아요. 지금은 옛 자리를 쓰고 있어요.");
  if (st.areas.length) lines.push("옮긴 기록: " + st.areas.map((a) => `${AREA[a.name] || a.name} ${a.status === "copied" ? `${a.files}개 복사` : "볼트에 이미 있어 건너뜀"}`).join(" · "));
  if (st.failed.length) lines.push("못 옮긴 것이 있어요(다음에 켤 때 다시 해 봐요): " + st.failed.map((f) => `${AREA[f.name] || f.name}${f.error ? ` — ${f.error}` : ""}`).join(" · "));
  $("vault-note").hidden = !lines.length;
  $("vault-note").textContent = lines.join(" ");
  const warn = [st.warning, st.settings_error].filter(Boolean).join(" "); // 위치 경고 + 노트·패드 설정을 볼트에 못 쓴 일(R0743, 한 번)
  $("vault-warn").hidden = !warn;
  $("vault-warn").textContent = warn;
  const sw = $("vault-switch");
  sw.hidden = !(st.note_differs && st.note && !st.forced);
  sw.textContent = st.note ? `노트에서 연 볼트(${st.note.name || st.note.path})로 바꾸기` : "";
}
async function refreshVault() { renderVault(await invoke("vault_state")); }
// 껍데기가 이 탭을 다시 보일 때 부른다(`tabs::open_or_show`) — 숨어 있는 동안 노트가 볼트를 열어 바뀐 한 볼트·패드 폴더를 다시 읽는다
window.__ergoShown = () => { asked.clear(); /* 보기 전 갈래도 다음에 볼 때 다시 묻는다(나2 1회차 3) */ Promise.all([refreshFound(), refreshVault(), refreshPrefs(), refreshPad(), refreshApps(), askApp(null, true)]).catch(() => {}); };
$("vault-pick").addEventListener("click", async () => {
  $("vault-pick").disabled = true;
  try { const st = await invoke("vault_pick"); renderVault(st); await refreshPad(); if (st.picked) tell("한 볼트를 정했습니다 — 다음에 켤 때 적용돼요", "ok"); } catch (e) { tell(String(e), "error"); }
  $("vault-pick").disabled = false;
});
$("vault-clear").addEventListener("click", async () => {
  try { renderVault(await invoke("vault_clear")); await refreshPad(); tell("한 볼트를 지웠습니다 — 폴더와 안의 자료는 그대로예요", "ok"); } catch (e) { tell(String(e), "error"); }
});
$("vault-switch").addEventListener("click", async () => {
  try { renderVault(await invoke("vault_use_note")); await refreshPad(); tell("노트가 연 볼트로 바꿨습니다 — 다음에 켤 때 적용돼요", "ok"); } catch (e) { tell(String(e), "error"); }
});

// DrawBOM 자료 가져오기(허브 core migrate/import.rs) — 누르면 예약만 하고, 합치기는 다음에 켤 때 허브가 자료를 읽기 전에 한다. DrawBOM 자료도 지난 결과도 없으면 구역을 감춘다. 예약한 뒤 허브 자리가 바뀌었으면(moved) 다시 눌러 지금 자리로 예약한다.
function renderDrawbom(st) {
  const why = st?.requested && !st.moved ? "다음에 켤 때 가져와요." : st?.available ? "" : st?.away ? "DrawBOM 저장 위치에 지금 닿지 않아요." : "이 PC 에 DrawBOM 자료가 없어요.";
  $("drawbom-section").hidden = !(st?.available || st?.away || st?.requested || st?.text);
  $("drawbom-import").disabled = !!why;
  $("drawbom-ask").hidden = true;
  const text = [why, st?.text && `지난 결과(${st.time}): ${st.text}`].filter(Boolean).join(" ");
  $("drawbom-note").hidden = !text;
  $("drawbom-note").textContent = text;
}
async function refreshDrawbom() { renderDrawbom(await invoke("drawbom_import_state")); }
$("drawbom-import").addEventListener("click", () => { $("drawbom-ask").hidden = false; $("drawbom-yes").focus(); });
$("drawbom-no").addEventListener("click", () => { $("drawbom-ask").hidden = true; $("drawbom-import").focus(); });
$("drawbom-yes").addEventListener("click", async () => {
  $("drawbom-yes").disabled = true;
  try { renderDrawbom(await invoke("drawbom_import_request")); tell("다음에 켤 때 DrawBOM 자료를 가져와요", "ok"); } catch (e) { tell(String(e), "error"); }
  $("drawbom-yes").disabled = false;
});

// 화면·창(R0746 가5, src/prefs.rs) — 패드 설명 줄은 앱별 설정 한 틀(아래 '앱별 설정')로 갔다. 테마는 공유 색 파일, 'X 누르면 트레이로'는 허브 설정 ui.tray_close 한 칸(허브 [창·알림]과 같은 값), 노트·패드 탭 보이기는 이 PC 의 shell-state.json(막대에는 바로, 만들지 않는 것은 다음 시작부터).
function renderPrefs(st) {
  $("theme-dark").checked = st.theme !== "light";
  $("theme-light").checked = st.theme === "light";
  $("tray-close").checked = !!st.tray_close;
  $("tray-note").hidden = !(st.tray_close && !st.tray_icon);
  for (const t of ["note", "pad"]) $(`tab-${t}`).checked = !!st[`tab_${t}`];
  openKey = st.open_key || "";
  openKeyError = st.open_key_error || "";
  $("open-key-row").hidden = !st.open_key_ok;
  $("open-key-clear").disabled = !openKey;
  showKey();
  $("autostart-row").hidden = !st.autostart_ok;
  $("autostart").checked = !!st.autostart;
}
async function refreshPrefs() { renderPrefs(await invoke("prefs_state")); }
async function setPref(key, value) {
  try { renderPrefs(await invoke("prefs_set", { key, value })); } catch (e) { tell(String(e), "error"); await refreshPrefs(); }
}
for (const t of ["dark", "light"]) $(`theme-${t}`).addEventListener("change", (e) => { if (e.target.checked) setPref("theme", t); });
$("tray-close").addEventListener("change", () => setPref("tray_close", $("tray-close").checked));
for (const t of ["note", "pad"]) $(`tab-${t}`).addEventListener("change", (e) => setPref(`tab_${t}`, e.target.checked));
$("autostart").addEventListener("change", () => setPref("autostart", $("autostart").checked));

// 조합키로 바로 열기(R0758, src/open_key.rs) — 칸에서 누른 누름쇠와 `code` 를 `+` 로 이어 보낸다. 받고 거절하는 규칙은 Rust 쪽이고, Rust 값 꼴에 없는 것(누름쇠 없음·Win)만 여기서 거절한다.
let openKey = "", openKeyError = "", openKeyReject = "", previewing = false;
const KEY_NAMES = { Backquote: "`", Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/", ArrowUp: "↑", ArrowDown: "↓", ArrowLeft: "←", ArrowRight: "→" };
const keyName = (code) => KEY_NAMES[code] ?? code.replace(/^(Key|Digit)(?=.$)/, "").replace(/^Numpad(?=.$)/, "숫자판 ");
const held = (e) => [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift"].filter(Boolean);
/** 칸과 까닭 줄을 저장된 값으로 */
function showKey() {
  previewing = false;
  $("open-key").value = openKey.split("+").map(keyName).join(" + ");
  const why = openKeyReject || openKeyError;
  $("open-key-note").textContent = why;
  $("open-key-note").hidden = !why;
}
/** 누름쇠만 눌린 동안의 보이기 — 저장하지 않는다 */
function previewKey(e) {
  const mods = held(e);
  if (!mods.length) return showKey();
  previewing = true;
  $("open-key").value = `${mods.join(" + ")} + …`;
}
function rejectKey(why) { openKeyReject = why; showKey(); tell(why, "error"); }
async function setOpenKey(value) {
  openKeyReject = "";
  previewing = false;
  try { renderPrefs(await invoke("prefs_set", { key: "open_key", value })); }
  catch (e) { openKeyReject = String(e); tell(openKeyReject, "error"); await refreshPrefs(); }
}
$("open-key").addEventListener("keydown", (e) => {
  if (e.code === "Tab" && !e.ctrlKey && !e.altKey && !e.metaKey) return; // Tab·Shift+Tab 은 초점 이동
  e.preventDefault();
  if (e.repeat) return;
  if (/^(Control|Alt|Shift|Meta)(Left|Right)$/.test(e.code)) return previewKey(e);
  const mods = held(e);
  if (!mods.length && !e.metaKey) {
    if (e.code === "Escape") { openKeyReject = ""; return showKey(); }
    if (e.code === "Backspace" || e.code === "Delete") return openKey ? setOpenKey("") : undefined;
    return rejectKey("Ctrl 이나 Alt 를 같이 눌러 주세요");
  }
  if (e.metaKey) return rejectKey("Win 키가 든 조합은 쓸 수 없어요");
  setOpenKey([...mods, e.code].join("+"));
});
$("open-key").addEventListener("keyup", (e) => { e.preventDefault(); if (previewing) previewKey(e); });
$("open-key").addEventListener("blur", () => { if (previewing) showKey(); });
$("open-key-clear").addEventListener("click", () => setOpenKey(""));

// 패드 폴더 — 쓰는 폴더(effective)를 보인다. 시험 인자가 정한 폴더면 저장값보다 앞선다는 것과, 쓰는 폴더가 사라졌으면 그 말을 줄 밑에 적는다.
function renderPad(st) {
  $("pad-dir").value = st.effective || "";
  const byVault = !!st.vault && !st.forced; // 한 볼트가 있으면 패드 폴더는 볼트 안 '패드' 로 정해진다(R0739)
  $("pad-pick").disabled = byVault;
  $("pad-clear").disabled = byVault || !st.saved;
  // 볼트가 있으면 폴더를 따로 고르는 구역을 접고 한 줄로 보인다(R0746 가4) — 볼트를 지우면 다시 펼친다.
  $("pad-section").hidden = byVault;
  $("pad-line").hidden = !byVault;
  if (byVault) $("pad-line-path").textContent = st.effective || `${st.vault}/패드`;
  const note = $("pad-note");
  const text = byVault ? `한 볼트를 쓰는 동안 패드 폴더는 볼트 안 '패드' 폴더(${st.vault})로 정해져요. 직접 정하려면 위 한 볼트를 지우세요.${st.saved ? ` 이전에 정한 폴더(${st.saved})는 그대로 두었어요.` : ""}`
    : st.forced ? `시험 인자(--pad-folder)가 정한 폴더를 쓰는 중이라 저장값${st.saved ? `(${st.saved})` : ""}보다 앞섭니다.`
    : st.unreachable ? "패드 폴더에 닿지 못했어요 — 네트워크 폴더가 끊겼는지 확인하세요."
    : st.effective && !st.exists ? "이 폴더를 찾을 수 없어요 — 다시 고르거나 지우세요." : "";
  note.hidden = !text;
  note.textContent = text;
}
async function refreshPad() { renderPad(await invoke("pad_folder_state")); }
$("pad-pick").addEventListener("click", async () => {
  $("pad-pick").disabled = true;
  try {
    const st = await invoke("pad_folder_pick");
    renderPad(st);
    if (st.picked) tell("패드 폴더를 정했습니다", "ok");
  } catch (e) { tell(String(e), "error"); }
  $("pad-pick").disabled = false;
});
$("pad-clear").addEventListener("click", async () => {
  try { renderPad(await invoke("pad_folder_clear")); tell("패드 폴더를 지웠습니다", "ok"); }
  catch (e) { tell(String(e), "error"); }
});


// 저장 방식은 즉시 하나(R0746 나2) — 업데이트 폴더는 입력을 마치면(Enter·칸을 벗어남) 바로 저장한다
$("dir").addEventListener("change", async () => {
  try { await invoke("update_set", { values: { update_dir: $("dir").value } }); tell("저장했습니다", "ok"); await refresh(); }
  catch (e) { tell(String(e), "error"); }
});
$("on-start").addEventListener("change", () => invoke("update_set", { values: { update_on_start: $("on-start").checked } }).catch((e) => tell(String(e), "error")));
$("check").addEventListener("click", async () => {
  $("check").disabled = true;
  progress("확인하는 중…");
  try {
    await invoke("update_set", { values: { update_dir: $("dir").value } }); // 입력칸의 값으로 확인한다
    const r = await invoke("update_check", { manual: true });
    const res = r.result;
    const ignored = res.ignored && res.ignored.length ? ` (무시한 zip ${res.ignored.length}개: ${res.ignored.map((x) => x[0]).join(", ")})` : "";
    tell(res.message + ignored, res.status === "error" ? "error" : res.status === "new" ? "ok" : "info");
    showFound(res.status === "new" || res.status === "same" ? { version: res.version, path: res.path, same: res.status === "same" } : null);
    $("last").textContent = r.last_text || $("last").textContent;
  } catch (e) { tell(String(e), "error"); }
  $("check").disabled = false;
});
$("apply").addEventListener("click", async () => {
  if (!found) return;
  $("apply").disabled = true;
  progress(found.path.startsWith("https://") ? "인터넷에서 받아 검증하는 중… (몇 분 걸릴 수 있습니다)" : "받아서 검증하는 중… (수십 초 걸릴 수 있습니다)");
  try { await invoke("update_apply", { path: found.path, version: found.version }); tell("앱이 곧 꺼졌다가 다시 열립니다…"); }
  catch (e) { tell(String(e), "error"); $("apply").disabled = false; }
});
$("skip").addEventListener("click", async () => {
  if (!found) return;
  try { tell(await invoke("update_skip", { version: found.version })); showFound(null); } catch (e) { tell(String(e), "error"); }
});

// 에르고캐드플러그인(TT, src/cad_plugin.rs) — 깔린 판(install-state.json)·릴리스의 새 판·[설치]/[업데이트]. 받기·검사·설치는 Rust 쪽 백그라운드이고 여기는 1초마다 상태를 읽어 보이기만 한다.
const CAD_BUSY_CANCELABLE = ["listing", "downloading", "checking", "waiting"];
const CAD_ACT = { install: "설치", update: "업데이트", current: "다시 설치" };
let cadTimer = 0, cadShown = "", cadErr = "", cadChecked = false, cadLooked = false;
function cadStatusText(j) {
  switch (j.phase) {
    case "listing": return "릴리스를 확인하는 중…";
    case "downloading": return `${j.version} 판을 받아 검증하는 중… (몇 분 걸릴 수 있습니다)`;
    case "checking": return "받은 파일을 검사하는 중…";
    case "waiting": return "AutoCAD·인벤터가 닫히길 기다리는 중…";
    case "installing": return `${j.version} 판을 설치하는 중… (AutoCAD·인벤터를 켜지 마세요)`;
    default: return "";
  }
}
function renderCad(st, checkError) {
  const j = st.job;
  $("cad-installed").textContent = st.installed.text;
  $("cad-latest").textContent = st.latest ? `릴리스의 새 판 ${st.latest.version}` : checkError ? `새 판을 확인하지 못했어요 — ${checkError}` : cadChecked ? "릴리스에 에르고캐드플러그인 설치 파일이 아직 없어요" : "새 판을 아직 확인하지 않았어요 — [새 판 확인]을 눌러 주세요";
  const un = $("cad-unsupported");
  un.hidden = st.supported;
  un.textContent = st.unsupported_text;
  const label = CAD_ACT[st.action];
  $("cad-act").textContent = label || (st.installed.status === "none" ? "설치" : "업데이트");
  $("cad-act").disabled = !st.supported || j.busy || !label; // blocked(설치 기록이 깨짐)·none(새 판을 모름)이면 못 누른다
  $("cad-act").title = st.action === "blocked" ? "설치 기록 파일이 깨져 있어 설치기가 멈춥니다" : st.action === "none" ? "먼저 [새 판 확인]으로 새 판을 찾아 주세요" : "";
  $("cad-check").disabled = !st.supported || j.busy;
  $("cad-cancel").hidden = !(j.busy && CAD_BUSY_CANCELABLE.includes(j.phase));
  $("cad-status").textContent = j.busy ? cadStatusText(j) : "";
  const wait = $("cad-wait");
  wait.hidden = !(j.busy && j.phase === "waiting");
  wait.textContent = wait.hidden ? "" : `${j.names.join("·")} 이(가) 켜져 있어요. 열어 둔 작업을 저장하고 닫으면 이어서 설치합니다. 창이 안 보이는데도 계속 켜져 있다고 나오면 작업 관리자에서 acad.exe 를 끝내 주세요.`;
  // 끝난 일은 한 번만 알린다
  const done = !j.busy && (j.phase === "done" || j.phase === "error");
  $("cad-result").hidden = !done;
  $("cad-result").classList.toggle("bad", j.phase === "error");
  $("cad-result-text").textContent = done ? j.message : "";
  $("cad-tail").textContent = done ? j.tail.join("\n") : "";
  if (done && cadShown !== j.phase + j.message) { cadShown = j.phase + j.message; toast(j.message, { level: j.phase === "done" ? "ok" : "error" }); }
  return j.busy;
}
async function refreshCad(check) {
  let st;
  try {
    st = await invoke(check ? "cad_plugin_check" : "cad_plugin_state");
    if (check) { cadChecked = true; cadErr = st.check_error || ""; }
  } catch (e) { toast(String(e), { level: "error" }); return; }
  const busy = renderCad(st, cadErr);
  if (busy && !cadTimer) cadTimer = setInterval(async () => { try { if (!renderCad(await invoke("cad_plugin_state"), "")) { clearInterval(cadTimer); cadTimer = 0; } } catch { clearInterval(cadTimer); cadTimer = 0; } }, 1000);
  if (!busy && cadTimer) { clearInterval(cadTimer); cadTimer = 0; }
}
$("cad-check").addEventListener("click", async () => { $("cad-status").textContent = "릴리스를 확인하는 중…"; await refreshCad(true); if (!cadTimer) $("cad-status").textContent = ""; });
$("cad-act").addEventListener("click", async () => {
  $("cad-act").disabled = true; // 두 번 눌러도 한 번만 시작한다(Rust 쪽도 한 번에 하나)
  try { await invoke("cad_plugin_install"); } catch (e) { toast(String(e), { level: "error" }); }
  await refreshCad(false);
});
$("cad-cancel").addEventListener("click", () => invoke("cad_plugin_cancel").then(() => { $("cad-status").textContent = "취소하는 중…"; }).catch((e) => toast(String(e), { level: "error" })));
// 이 갈래를 처음 열면 새 판을 한 번 확인한다(윈도가 아니면 확인하지 않는다)
function cadFirstLook() { if (cadLooked) return; cadLooked = true; invoke("cad_plugin_state").then((st) => { if (st.supported && !st.job.busy) return refreshCad(true); }).catch(() => {}); }

// 앱별 설정(R0746 나2 2단계, 설계 연동.md §20) — 노트·패드·허브 탭이 알린 줄(껍데기 app_settings.rs 가 거름)을 갈래마다 그린다. 그리기·보내기는 폰 설정 화면과 같은 한 벌(ui/appsettings.js, R0748 폰 2단계).
const APP_TITLE = { note: "노트", pad: "패드", hub: "허브" };
const APPS = Object.keys(APP_TITLE);
const secs = []; // 갈래·찾기가 보는 구역 목록(앱 줄 구역은 나중에 생기고 사라진다 — 같은 배열을 nav 가 그대로 쓴다)
const appSet = mountAppSettings({
  titles: APP_TITLE, invoke, tell, secs,
  holderOf: (id) => $(`app-${id}`),
  changed: () => { if (navReady) nav.show(); },
  curApp: () => curCat,
  goTo: (tab) => invoke("palette_run", { tab }).catch(() => {}),
});
const { appOf, asked } = appSet;
const refreshApps = appSet.refresh, askApp = appSet.ask;
let curCat = null, navReady = false;
window.__ergoAppSettingsChanged = () => { refreshApps().catch(() => {}); }; // 앱이 줄을 알렸다(껍데기가 부른다)

// 갈래·찾기(R0746 나2) — 구역 하나가 갈래 안의 한 묶음이다. 갈래는 자료(볼트)·화면·창·노트·패드·허브(앱별 설정)·업데이트
const CATS = [{ id: "data", label: "자료" }, { id: "look", label: "화면·창" }, { id: "note", label: "노트" }, { id: "pad", label: "패드" }, { id: "hub", label: "허브" }, { id: "cad", label: "에르고캐드플러그인" }, { id: "update", label: "업데이트" }];
let store = null;
try { store = window.localStorage; } catch { /* 저장소를 못 쓰면 첫 갈래 */ }
let saved = null;
try { saved = store?.getItem(CAT_KEY); } catch { /* 없는 것으로 */ }
const navSections = [...document.querySelectorAll("section[data-cat]")];
for (const el of navSections) secs.push({ cat: el.dataset.cat, el });
for (const id of APPS) appOf(id); // 상태 줄 구역(앱마다 하나)을 처음부터 둔다 — 안 열린 앱도 '노트' 로 찾으면 보인다
const nav = mountSettingsNav({
  cats: CATS, nav: $("set-cats"), search: $("set-search"), empty: $("set-empty"), store, start: saved,
  sections: secs,
  // 앱 갈래를 처음 보면 그 앱 탭을 보이지 않게 만들어 둔다(찾는 중에는 만들지 않는다)
  onShow: ({ cur, q }) => { curCat = cur; if (!q && APPS.includes(cur)) askApp(); if (!q && cur === "cad") cadFirstLook(); },
});
navReady = true;
// 화면이 구역을 접거나 펴면(볼트가 생기고 없어짐 — 패드 폴더 구역) '맞는 설정 없음' 판단을 다시 한다(결함 찾기 2회차 4)
const foldWatch = new MutationObserver(() => nav.show());
for (const el of navSections) foldWatch.observe(el, { attributes: true, attributeFilter: ["hidden"] });
// 앱 안에서 '설정'을, 막대의 새 판 알림에서 [보기]를 눌렀다(껍데기 `page_report("settings_open")`) — 그 갈래로
window.__ergoSettingsGo = (cat) => { if (!CATS.some((c) => c.id === cat)) return; nav.select(cat); if (cat === "update" || cat === "cad") refreshFound().catch(() => {}); };

refreshCad(false).catch(() => {});
refresh().then(() => window.__ergo.report("settings_ready"));
