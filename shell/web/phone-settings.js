// 폰 설정 화면(R0748 폰 2단계, 설계 docs/연동.md §21) — 데스크톱 설정 탭의 앱별 설정 한 틀을 폰 폭(360dp 한 단)에 그대로 쓴다: 갈래 = 공통·노트·패드·허브.
// 줄 그리기·보내기·갈래·찾기는 데스크톱과 같은 한 벌(ui/appsettings.js·approws.js·settingsnav.js)이고, 명령(`app_settings_state`·`app_settings_open`·`app_setting_set`)은 폰 껍데기 웹(phone.js)이 같은 이름·모양으로 답한다.
// 공통 갈래: 테마(어둡게·밝게 — 세 앱이 함께, 1단계에는 바꿀 길이 없었다). 대표색은 앱이 알린 줄이라 앱 갈래에 있다. 저장은 바로 하나뿐(R0746).
import { toast } from "./ui/toast.js";
import { mountSettingsNav } from "./ui/settingsnav.js";
import { buildRow } from "./ui/approws.js";
import { mountAppSettings } from "./ui/appsettings.js";
import { phoneAdjust } from "./phone-settings-rules.js";
import { mountSync } from "./ui/syncpanel.js";

const $ = (id) => document.getElementById(id);
const invoke = (cmd, args) => window.__ergo.invoke(cmd, args);
const tell = (text, level = "info") => toast(text, { level });

const TITLES = { note: "노트", pad: "패드", hub: "허브" };
const CATS = [{ id: "common", label: "공통" }, { id: "sync", label: "동기화" }, ...Object.entries(TITLES).map(([id, label]) => ({ id, label }))];
const secs = [];
let curCat = "common", navReady = false;

// 앱 갈래 — 앱이 알린 줄을 그린다(폰에서 뜻 없는 줄은 phoneAdjust 가 빼고 까닭을 한 줄로)
const appSet = mountAppSettings({
  titles: TITLES, invoke, tell, secs,
  holderOf: (id) => $(`app-${id}`),
  changed: () => { if (navReady) nav.show(); },
  curApp: () => curCat,
  goTo: (tab) => invoke("palette_run", { tab }).catch(() => {}),
  adjust: phoneAdjust,
});

// 동기화 갈래(R0739 4e) — 데스크톱 설정 탭과 같은 한 벌(ui/syncpanel.js). 명령(`sync_*`)은 폰 Rust(src/sync.rs, cfg(mobile))가 같은 이름·모양으로 답한다
// 노트 영역의 멈춤(대량 삭제)은 노트 화면이 알고 있다 — 껍데기(phone.js)가 노트 iframe 의 상태를 읽어 주고 노트의 동기화 칸을 열어 준다
const sync = mountSync({
  $, invoke, tell, progress: (text) => { $("sync-status").textContent = text || ""; }, phone: true,
  noteState: () => window.top.__phoneNoteSync?.() ?? null,
  openNote: () => window.top.__phoneOpenNoteSync?.(),
});

// 공통 갈래의 테마 줄 — 다른 줄과 같은 칸(choice 둘 → 라디오)
const themeData = (theme) => ({
  id: "theme", group: "화면", name: "테마", desc: "노트·패드·허브가 함께 바뀌어요. 고르면 바로 저장돼요.", type: "choice",
  options: [{ value: "dark", label: "어둡게" }, { value: "light", label: "밝게" }], value: theme === "light" ? "light" : "dark",
});
let themeRow = null;
async function readTheme() {
  try { return (await invoke("phone_look")).theme; } catch { return "dark"; }
}
async function mountTheme() {
  themeRow = buildRow(themeData(await readTheme()), async (_id, theme) => {
    try { await invoke("phone_theme_set", { theme }); return true; } catch (e) { tell(String(e), "error"); return false; }
  });
  $("theme-row").append(themeRow.el);
}
// 껍데기가 모습이 바뀌었다고 알린다(어느 앱에서 바꿨든) — 칸이 따라온다
window.__phoneLook = (look) => themeRow?.update(themeData(look && look.theme));

for (const el of document.querySelectorAll("section[data-cat]")) secs.push({ cat: el.dataset.cat, el });
for (const id of Object.keys(TITLES)) appSet.appOf(id); // 상태 줄 구역을 처음부터 둔다 — 안 열린 앱도 이름으로 찾으면 보인다
const nav = mountSettingsNav({
  cats: CATS, nav: $("set-cats"), search: $("set-search"), empty: $("set-empty"), store: null, start: "common", sections: secs,
  // 앱 갈래를 처음 보면 그 앱을 보이지 않게 만들어 둔다(찾는 중에는 만들지 않는다)
  onShow: ({ cur, q }) => { curCat = cur; if (!q && TITLES[cur]) appSet.ask(); },
});
navReady = true;

// 껍데기가 부르는 손잡이
window.__ergoAppSettingsChanged = () => { appSet.refresh().catch(() => {}); }; // 앱이 줄을 알렸다
window.__ergoSettingsGo = (app) => { if (CATS.some((c) => c.id === app)) nav.select(app); }; // 앱 안 [설정]이 그 앱 갈래로
window.__ergoShown = (go) => { // 이 화면을 다시 보일 때 — 숨어 있는 동안 바뀐 것을 다시 읽는다. go: 앱 안 [설정]이 가려는 갈래(있으면 마지막으로 보던 갈래는 다시 묻지 않는다)
  appSet.asked.clear();
  readTheme().then((t) => themeRow?.update(themeData(t))).catch(() => {});
  sync.refresh().catch(() => {}); // 숨어 있는 동안 자동 동기화가 바꾼 상태
  Promise.all([appSet.refresh(), appSet.ask(go || null, true)]).catch(() => {});
};
// 안드로이드 뒤로 가기: 찾는 글이 있으면 그것부터 지운다(껍데기는 true 면 거기서 멈춘다)
window.__ergoBack = () => {
  const q = $("set-search");
  if (!q.value) return false;
  q.value = "";
  nav.show();
  return true;
};

Promise.all([mountTheme(), appSet.refresh(), sync.refresh()]).catch(() => {}).then(() => window.__ergo.report("settings_ready"));
