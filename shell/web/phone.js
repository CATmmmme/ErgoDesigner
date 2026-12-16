// 폰 껍데기(R0748 1·2단계). 위 막대 = 노트·패드·허브·찾기 아이콘 + 오른쪽 끝 설정, 아래 = 앱마다 iframe 한 장(처음 누를 때 만들고 이후 숨김·보임만 — 편집 상태 유지).
// iframe 안 앱의 Tauri IPC·`window.__ergo` 는 phone-ipc-shim.js 가 잇는다(설명은 그 파일 머리). 앱이 `__ergo.invoke("ergo_open")` 처럼 부르는 껍데기 몫 가운데
// 폰에서는 이 파일이 하는 것(건너가기·찾기 닫기·설정 화면의 앱별 설정 중계)은 `window.__phone.commands` 에 둔다. 설정 화면은 phone-settings.html(iframe 한 장, 2단계).
// 안드로이드 뒤로 가기는 MainActivity.kt 가 `window.__phoneBack()` 을 불러 묻는다(아래 `back`, 순서는 phone-back.js).
import { BackTrail } from "./phone-back.js";
const T = window.__TAURI__;
const invoke = (c, a) => T.core.invoke(c, a);
const report = (tag, data) => invoke("phone_report", { tag, data }).catch(() => {});

const APPS = [
  { id: "note", title: "노트", page: "note/index.html", icon: "icons/note.svg" },
  { id: "pad", title: "패드", page: "pad/index.html", icon: "icons/pad.svg" },
  { id: "hub", title: "허브", page: "hub/index.html", icon: "icons/hub.svg" },
  { id: "search", title: "찾기", page: "phone-search.html", glyph: "search" },
  { id: "settings", title: "설정", page: "phone-settings.html", glyph: "settings" },
];
const SETTING_APPS = { note: "노트", pad: "패드", hub: "허브" }; // 앱별 설정 한 틀이 알리는 앱(데스크톱 app_settings.rs APPS 와 같다)
const LOOK_FRAMES = ["search", "settings"]; // 껍데기 모습(테마·대표색 변수)을 직접 입는 화면 — 앱 화면(노트·패드·허브)은 자기 줄을 따라 스스로 입는다

// ---- 모양(테마·대표색) --------------------------------------------------------------------------------
// 색 파일(Rust `phone_look`)에서 읽은 {theme, vars} 를 껍데기·찾기 화면 문서 뿌리에 입힌다. 앱 화면(노트·패드·허브)은 자기 줄을 따라 스스로 입는다.
let lookJson = "";
function paint(doc, look) {
  const r = doc.documentElement;
  r.dataset.theme = look.theme;
  for (const [k, v] of Object.entries(look.vars || {})) r.style.setProperty(k, v);
}
/** 시스템 막대(상태 표시줄·아래 몸짓 막대) 뒤 틈 색을 테마에 맞춘다 — 앱(MainActivity.kt)이 열어 둔 한 방향 다리 `ErgoAndroid.setTheme(#RRGGBB, 어두운지)`. 다리가 없으면(브라우저 시험) 아무 일도 안 한다. */
function pushBars(look) {
  const bridge = window.ErgoAndroid;
  if (!bridge || typeof bridge.setTheme !== "function") return;
  const light = look.theme === "light";
  const m = /^#([0-9a-f]{6})$/i.exec(String(getComputedStyle(document.documentElement).getPropertyValue("--bg")).trim());
  try { bridge.setTheme(m ? "#" + m[1].toLowerCase() : light ? "#d8dbe1" : "#0c0d11", !light); } catch { /* 막대 색만 못 바꿈 */ }
}
function applyLook(look) {
  if (!look) return;
  const s = JSON.stringify(look);
  if (s === lookJson) return;
  lookJson = s;
  paint(document, look);
  pushBars(look);
  for (const id of LOOK_FRAMES) {
    const f = frames.get(id);
    try { if (f?.contentDocument?.documentElement) paint(f.contentDocument, look); } catch { /* 아직 안 뜸 */ }
    try { f?.contentWindow?.__phoneLook?.(look); } catch { /* 아직 안 뜸 */ }
  }
}
const refreshLook = () => invoke("phone_look").then(applyLook).catch(() => {});

// ---- 막대 ------------------------------------------------------------------------------------------
const bar = document.getElementById("bar");
const holder = document.getElementById("frames");
const frames = new Map();
let current = null;
let before = "note"; // 찾기 [닫기] 가 돌아갈 탭
const trail = new BackTrail("note"); // 뒤로 가기가 돌아갈 탭들(순서는 phone-back.js)

const NS = "http://www.w3.org/2000/svg";
const GEAR = "M19.4 15a1.65 1.65 0 00.33 1.82l.06.06a2 2 0 010 2.83 2 2 0 01-2.83 0l-.06-.06a1.65 1.65 0 00-1.82-.33 1.65 1.65 0 00-1 1.51V21a2 2 0 01-2 2 2 2 0 01-2-2v-.09A1.65 1.65 0 009 19.4a1.65 1.65 0 00-1.82.33l-.06.06a2 2 0 01-2.83 0 2 2 0 010-2.83l.06-.06a1.65 1.65 0 00.33-1.82 1.65 1.65 0 00-1.51-1H3a2 2 0 01-2-2 2 2 0 012-2h.09A1.65 1.65 0 004.6 9a1.65 1.65 0 00-.33-1.82l-.06-.06a2 2 0 010-2.83 2 2 0 012.83 0l.06.06a1.65 1.65 0 001.82.33H9a1.65 1.65 0 001-1.51V3a2 2 0 012-2 2 2 0 012 2v.09a1.65 1.65 0 001 1.51 1.65 1.65 0 001.82-.33l.06-.06a2 2 0 012.83 0 2 2 0 010 2.83l-.06.06a1.65 1.65 0 00-.33 1.82V9a1.65 1.65 0 001.51 1H21a2 2 0 012 2 2 2 0 01-2 2h-.09a1.65 1.65 0 00-1.51 1z";

/** 도구 탭의 선 아이콘(글자 색을 따른다) — 데스크톱 막대(bar.js `glyph`)와 같은 모양: 찾기(돋보기)·설정(톱니, Feather `settings` MIT) */
function glyph(kind) {
  const svg = document.createElementNS(NS, "svg");
  svg.setAttribute("class", "tool-glyph" + (kind === "settings" ? " gear" : ""));
  svg.setAttribute("aria-hidden", "true");
  const add = (tag, attrs) => { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v); svg.append(e); };
  if (kind === "settings") {
    svg.setAttribute("viewBox", "0 0 24 24");
    add("circle", { cx: 12, cy: 12, r: 3 });
    add("path", { d: GEAR });
  } else {
    svg.setAttribute("viewBox", "0 0 20 20");
    add("circle", { cx: 8.5, cy: 8.5, r: 5.5 });
    add("path", { d: "M12.6 12.6L17 17" });
  }
  return svg;
}

/** 앱 아이콘 — 그림 파일(icons/*.svg)을 인라인으로 넣어 고리·띠 색을 CSS 변수가 칠하게 한다. 같은 문서 안에서 gradient id 가 겹치면 첫 것이 모두 쓰이므로 탭 id 를 앞에 붙인다(데스크톱 bar.js `tabIcon` 과 같다).
 *  파일 머리 주석에 `--` 가 있어 <img> 로는 XML 오류로 안 뜬다 — 주석을 떼고 넣는다. */
function appIcon(app) {
  const span = document.createElement("span");
  span.className = `ic ic-${app.id}`;
  span.setAttribute("aria-hidden", "true");
  fetch(app.icon).then((r) => r.text()).then((t) => {
    span.innerHTML = t.replace(/<!--[\s\S]*?-->/g, "").replace(/id="([\w-]+)"/g, `id="${app.id}-$1"`).replace(/url\(#([\w-]+)\)/g, `url(#${app.id}-$1)`);
  }).catch(() => span.remove());
  return span;
}

for (const app of APPS) {
  const b = document.createElement("button");
  b.type = "button"; b.dataset.id = app.id; b.setAttribute("role", "tab"); b.setAttribute("aria-label", app.title); b.title = app.title;
  if (app.glyph) { b.className = "tool"; b.append(glyph(app.glyph)); } else b.append(appIcon(app));
  b.setAttribute("aria-controls", `frame-${app.id}`);
  b.addEventListener("click", () => show(app.id));
  bar.append(b);
}
// 탭 목록 키보드: 왼쪽·오른쪽 화살표는 이웃 탭으로(끝에서 돌아옴), Home·End 는 처음·끝 — 고른 탭만 Tab 순서에 든다(WAI-ARIA tabs 패턴)
bar.addEventListener("keydown", (e) => {
  const tabs = [...bar.children];
  const i = tabs.indexOf(document.activeElement);
  if (i < 0) return;
  const to = { ArrowRight: (i + 1) % tabs.length, ArrowLeft: (i - 1 + tabs.length) % tabs.length, Home: 0, End: tabs.length - 1 }[e.key];
  if (to === undefined) return;
  e.preventDefault();
  tabs[to].focus();
  show(tabs[to].dataset.id);
});
// 설정은 오른쪽 끝(데스크톱 막대와 같은 자리) — 찾기까지는 앱, 설정만 따로 붙인다
bar.querySelector('[data-id="search"]').classList.remove("tool");

/** pre: 보이지 않게 미리 만든다(설정 화면이 안 열린 앱의 줄을 불러오려고) — 크기는 그대로 두고 visibility 만 가리고 inert 로 초점도 막는다(display:none 이면 앱이 0 크기로 처음 그린다). 그 앱을 `show` 할 때 보임·inert 를 푼다 */
function makeFrame(app, pre = false) {
  const fr = document.createElement("iframe");
  fr.id = `frame-${app.id}`;
  fr.setAttribute("title", app.title);
  fr.setAttribute("allow", "clipboard-read; clipboard-write");
  if (pre) { fr.classList.add("pre"); fr.inert = true; } // inert: 보이지 않는 앱에 손가락·Tab 이 못 닿게(스크립트 focus() 는 phone-ipc-shim.js 가 `.pre` 동안 막는다 — 패드가 복구 질문을 띄우며 설정 칸의 키보드를 뺏던 것, R0748 결함 찾기 1회차). 보일 때 둘 다 푼다
  holder.appendChild(fr);
  if (LOOK_FRAMES.includes(app.id)) fr.addEventListener("load", () => { try { if (lookJson) paint(fr.contentDocument, JSON.parse(lookJson)); } catch { /* 아직 안 뜸 */ } });
  fr.src = app.page;
  return fr;
}
/** 미리 열려 있던 앱 화면에 질문(대화상자)이 떠 있으면 그 첫 입력에 초점 */
function focusAsk(fr) {
  setTimeout(() => {
    try {
      const d = fr.contentDocument, dlg = d && d.querySelector('[role="dialog"],[role="alertdialog"],[aria-modal="true"]');
      const f = dlg && [...dlg.querySelectorAll("input,textarea,select,button")].find((x) => !x.disabled && x.getClientRects().length);
      if (f) f.focus();
    } catch { /* 아직 안 뜸 */ }
  }, 0);
}
const ensureFrame = (id, pre = false) => frames.get(id) || (frames.set(id, makeFrame(APPS.find((a) => a.id === id), pre)), frames.get(id));

function show(id, { back = false, go = null } = {}) {
  const app = APPS.find((a) => a.id === id);
  if (!app) return;
  if (id === "search" && current && current !== "search" && current !== "settings") before = current;
  for (const b of bar.children) { const on = b.dataset.id === id; b.setAttribute("aria-selected", String(on)); b.tabIndex = on ? 0 : -1; }
  ensureFrame(id);
  for (const [k, fr] of frames) {
    if (k !== id) { if (!fr.classList.contains("pre")) fr.hidden = true; continue; } // 아직 보이지 않게 열어 둔 것은 그대로 둔다 — 여기서 display:none 을 걸면 첫 그림이 0 크기로 그려진다
    const wasPre = fr.classList.contains("pre");
    fr.hidden = false; fr.classList.remove("pre"); fr.inert = false;
    if (wasPre) focusAsk(fr); // 숨어 있는 동안 앱이 띄운 질문(패드 복구 등)은 초점이 막혀 있었다 — 보이면 그 첫 칸에 초점을 준다
  }
  trail.visit(id, back);
  const was = current;
  current = id;
  if (id === "settings") {
    if (go) pendingGo = go;
    if (was !== "settings") { try { frames.get("settings").contentWindow.__ergoShown?.(go); } catch { /* 아직 안 뜸 — 뜨면 settings_ready 가 알린다 */ } }
    sendGo();
  }
  refreshLook(); // 앱 설정 화면에서 고친 대표색을 막대 아이콘이 따라오게 — 탭을 옮길 때마다 한 번 읽는다
  if (id === "search") invoke("phone_search_warm").catch(() => {}); // 찾기 탭을 열 때마다 모델·뜻 색인을 미리(이미 맞춰져 있으면 금방 끝난다)
  if (id === "search") { try { frames.get("search").contentWindow.__searchFocus?.(); } catch { /* 아직 안 뜸 */ } }
}

// ---- 앱 사이 건너가기 (`ergo://note|pad|hub/…`) ------------------------------------------------------
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** iframe 안 앱이 `__ergoLink` 를 세울 때까지 기다린다(앱 화면은 그 함수를 일찍 세우고 부팅이 끝나면 쌓인 것을 처리한다) */
async function whenReady(id, name, ms = 15000) {
  for (let t = 0; t < ms; t += 100) {
    try { const w = frames.get(id)?.contentWindow; if (w && typeof w[name] === "function") return w; } catch { /* 아직 안 뜸 */ }
    await sleep(100);
  }
  throw new Error("앱 화면이 아직 준비되지 않았어요");
}
const dec = (s) => decodeURIComponent(s);

async function openLink(uri, find) {
  let u;
  try { u = new URL(uri); } catch { throw new Error("링크 글자가 올바르지 않아요"); }
  if (u.protocol !== "ergo:") throw new Error("ergo:// 링크만 열 수 있어요");
  const app = u.hostname, rest = u.pathname.replace(/^\//, "");
  const hash = u.hash ? dec(u.hash.slice(1)) : null;
  if (app === "pad") {
    const ok = await invoke("phone_open_pad", { rel: rest.split("/").map(dec).join("/"), region: hash, find: find || null });
    if (!ok) throw new Error("그 문서를 찾을 수 없어요");
    show("pad");
  } else if (app === "note") {
    show("note");
    const w = await whenReady("note", "__ergoLink");
    w.__ergoLink({ path: rest.split("/").map(dec).join("/"), heading: hash, vault: u.searchParams.get("vault"), ...(find ? { find } : {}) });
  } else if (app === "hub") {
    const [kind, ...id] = rest.split("/");
    show("hub");
    const w = await whenReady("hub", "__ergoLink");
    w.__ergoLink({ kind: dec(kind), id: dec(id.join("/")), ...(find ? { find } : {}) });
  } else throw new Error("알 수 없는 앱 링크예요");
}

// ---- 설정 화면(2단계) — 앱별 설정 한 틀의 껍데기 몫 ----------------------------------------------------
// 앱 iframe 이 `__ergoSettings()` 를 알리면(shim → onReport "settings") Rust(`phone_settings_report`, 데스크톱 app_settings.rs 와 같은 거르기)로 거른 줄을 쥐고 설정 화면에 알린다.
// 설정 화면이 칸을 바꾸면 `app_setting_set` → Rust(`phone_setting_check`, 같은 route 검사)를 통과한 값만 그 앱의 `__ergoSetSetting` 으로 넘긴다. 껍데기는 값을 쓰지 않는다.
const reported = new Map(); // 앱 id → 거른 상태 {ready, why, notice, rows}
let pendingGo = null; // 설정 화면이 뜨기 전에 온 '그 앱 갈래로' — 뜨면(settings_ready) 한 번 보낸다
function sendGo() {
  if (!pendingGo) return;
  try {
    const w = frames.get("settings")?.contentWindow;
    if (typeof w?.__ergoSettingsGo === "function") { w.__ergoSettingsGo(pendingGo); pendingGo = null; }
  } catch { /* 아직 안 뜸 */ }
}
const settingsChanged = (id) => { try { frames.get("settings")?.contentWindow?.__ergoAppSettingsChanged?.(id); } catch { /* 아직 안 뜸 */ } };
function onSettingsReport(id, data) {
  if (!Object.hasOwn(SETTING_APPS, id)) return;
  invoke("phone_settings_report", { tab: id, data }).then((st) => { reported.set(id, st); settingsChanged(id); }).catch(() => {});
}

// ---- 안드로이드 뒤로 가기 ---------------------------------------------------------------------------
// ①② 지금 화면의 앱이 `__ergoBack()` 으로 먼저 처리한다(열린 대화상자·메뉴·팔레트·찾기 칸 닫기, 앱 안쪽 뒤로 — true 면 거기서 멈춘다). ③④ 처리하지 않았으면 phone-back.js 순서: 앞서 보던 탭 → 첫 탭이면 종료 안내.
// 돌려줌: 껍데기가 처리했나(false = 앱을 끝내도 된다). 앱이 던져도 뒤로 가기는 막히지 않는다.
function back() {
  try { if (frames.get(current)?.contentWindow?.__ergoBack?.() === true) { trail.disarm(); return true; } } catch { /* 그 앱이 아직 안 뜸 — 탭 쪽 순서로 */ }
  const r = trail.back(Date.now());
  if (r.to) { show(r.to, { back: true }); return true; }
  if (r.warn) { notify("한 번 더 누르면 종료돼요", 2000); return true; }
  return false;
}
window.__phoneBack = () => { try { return back(); } catch { return false; } };

window.__phone = {
  show, openLink, frames, back, state: () => ({ current, before, look: lookJson, trail: [...trail.trail] }),
  // 앱 안 `__ergo.invoke(명령)` 가운데 껍데기 웹이 하는 것(phone-ipc-shim.js 가 먼저 본다)
  commands: {
    ergo_open: ({ uri, find }) => openLink(uri, find).then(() => true),
    ergo_search_back: () => { show(before || "note", { back: true }); }, // 찾기를 닫는 것은 뒤로 가기와 같다 — 찾기 탭을 앞서 본 탭으로 쌓지 않는다
    // 설정 화면(phone-settings.js)이 데스크톱 설정 탭과 같은 이름으로 부르는 것
    app_settings_state: () => ({ apps: Object.entries(SETTING_APPS).map(([id, title]) => ({ id, title, open: frames.has(id), state: reported.get(id) ?? null })) }),
    app_settings_open: ({ tab }) => {
      if (!Object.hasOwn(SETTING_APPS, tab)) throw new Error(`설정을 알리는 앱이 아니에요: ${tab}`);
      if (!frames.has(tab)) { ensureFrame(tab, true); return; } // 보이지 않게 열어 둔다 — 뜨면 앱이 스스로 줄을 알린다
      try { frames.get(tab).contentWindow.__ergoSettingsChanged?.(); } catch { /* 아직 안 뜸 */ }
    },
    app_setting_set: async ({ tab, id, value }) => {
      const checked = await invoke("phone_setting_check", { tab, id, value });
      const w = frames.get(tab)?.contentWindow;
      if (typeof w?.__ergoSetSetting !== "function") throw new Error("그 앱 화면이 열려 있지 않아요");
      w.__ergoSetSetting(id, checked);
    },
    palette_run: ({ tab }) => { if (APPS.some((a) => a.id === tab)) show(tab); }, // 앱 안 창을 여는 줄 — 그 앱으로 간다
    // 테마: 세 앱·껍데기가 함께 바뀐다(Rust `share_theme` 이 ergo-theme-set 을 받아 네 줄을 맞춘다 — 앱이 보내던 것과 같은 알림)
    phone_theme_set: ({ theme }) => {
      if (theme !== "dark" && theme !== "light") throw new Error("테마는 어둡게·밝게 둘뿐이에요");
      return T.event.emit("ergo-theme-set", { app: "phone", theme });
    },
  },
  // 앱 안 '설정' 단추(`__ergo.report("settings_open")`)는 설정 화면의 그 앱 갈래로. 앱이 알리는 설정 줄(`settings`)은 거르고 쥔다. 명령 팔레트·종료 알림은 폰에 없다
  onReport: (kind, data, id) => {
    if (kind === "settings_open") show("settings", { go: Object.hasOwn(SETTING_APPS, id) ? id : "common" });
    else if (kind === "settings") onSettingsReport(id, data);
    else if (kind === "settings_ready" && id === "settings") sendGo();
  },
};

// 어느 앱이든 테마를 바꾸면 Rust(`share_theme`)가 네 줄을 맞추고 `phone-look` 을 보낸다 — 껍데기·노트 화면에 입힌다(패드·허브는 플러그인이 각자 알린다)
const toast = document.getElementById("toast");
let toastTimer = 0;
function notify(text, ms = 6000) {
  toast.textContent = text; toast.hidden = false;
  clearTimeout(toastTimer); toastTimer = setTimeout(() => { toast.hidden = true; }, ms);
}
T.event.listen("phone-look", (e) => {
  applyLook(e.payload.look);
  if (e.payload.failed?.length) notify(`테마를 ${e.payload.failed.join("·")} 에 저장하지 못했어요. 다음에 켤 때 앱마다 테마가 다를 수 있어요.`);
  try { frames.get("note")?.contentWindow?.__setAppColors?.(e.payload.note); } catch { /* 노트가 아직 안 떴다 */ }
});
document.addEventListener("visibilitychange", () => { if (!document.hidden) refreshLook(); });

// 동기화(R0739 4e, src/sync.rs) — 자동 동기화는 앱이 앞에 있을 때만 돈다(배터리, 백그라운드 서비스 없음): 앞·뒤로 바뀔 때마다 Rust 에 알리고, 앞으로 오면 Rust 가 바로 한 번 맞춘다.
const wake = () => invoke("phone_sync_wake", { visible: !document.hidden }).catch(() => {});
document.addEventListener("visibilitychange", wake);
wake();
// 동기화 상태·연결이 바뀌었다(자동·손으로 누른 것 모두) — 설정 화면은 상태를 다시 읽고, 노트는 접속 정보를 다시 받는다(데스크톱의 탭 `eval` 대신 한 이벤트)
T.event.listen("phone-sync-changed", () => {
  try { frames.get("settings")?.contentWindow?.__ergoSyncChanged?.(); } catch { /* 아직 안 뜸 — 뜰 때 스스로 읽는다 */ }
  try { frames.get("note")?.contentWindow?.__ergoSyncLinkChanged?.(); } catch { /* 노트가 아직 안 떴다 — 뜰 때 `sync_link` 를 부른다 */ }
});

// 설정 화면의 동기화 갈래가 노트 영역의 상태(대량 삭제 멈춤)를 읽고 노트의 동기화 칸을 열 수 있게(R0739 4e 결함 찾기 1회차) — 노트는 노트 화면(웹)이 맞추므로 멈춤 상태도 거기 있다
window.__phoneNoteSync = () => { try { return frames.get("note")?.contentWindow?.__ergoNoteSyncState?.() ?? null; } catch { return null; } };
window.__phoneNoteSyncChanged = () => { try { frames.get("settings")?.contentWindow?.__ergoSyncChanged?.(); } catch { /* 설정 화면이 아직 안 뜸 — 뜰 때 스스로 읽는다 */ } };
window.__phoneOpenNoteSync = () => { show("note"); try { frames.get("note")?.contentWindow?.__ergoShowSyncPane?.(); } catch { /* 노트가 아직 안 떴다 */ } };

(async () => {
  await refreshLook();
  show("note");
  await report("ready", { w: innerWidth, h: innerHeight, ua: navigator.userAgent.slice(0, 80) });
})();
