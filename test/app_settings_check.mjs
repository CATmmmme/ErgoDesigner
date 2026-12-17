// 앱별 설정 줄(R0746 나2 2단계, 연동.md §20)의 앱 쪽 순수 부분 시험 — node 만으로 돈다.   node test/app_settings_check.mjs
// 본다(2회차 위험을 다시 만들지 않는다): ① 준비되기 전(시작 중·볼트 없음·읽는 중)에는 줄이 없고 값도 안 받는다 ② 볼트 설정 영역이 보류(hold)면 그 영역 칸은 꺼지고 쓰기가 거절돼
// localStorage·볼트로 아무것도 안 간다 ③ 그리기·갱신은 값을 보내지 않는다(기본값으로 덮는 길 없음) ④ 저장이 실패하면 메모리 값을 되돌린다 ⑤ 범위·종류가 어긋난 값은 거절 ⑥ 시작 스크립트(settings_init.js)와 같이 돌려 hold 에서 패드 칸이 볼트로 안 가고 sync 에서는 바뀐 칸만 간다.
import { readFileSync } from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";
import { noteSettings, applyNote, HOLD_WHY } from "../apps/note/web/js/ui/shellsettings.js";
import { hubSettings, hubApply } from "../apps/hub/web/js/shellrows.js";

let n = 0;
const ok = (m) => { n += 1; console.log("ok", m); };
const plain = (x) => JSON.parse(JSON.stringify(x));

// ───── 노트 ─────
const nenv = (o = {}) => {
  const calls = [];
  const e = {
    phase: "ready", settings: { livePreview: true, templateFolder: "templates" }, mode: "sync", card: { now: 20, isDefault: false }, raw: false,
    accent: { b: "#3366cc", swatches: ["#3366cc"], isDefault: true }, tplDefault: "templates",
    setCard: (v) => calls.push(["setCard", v]), setRaw: (v) => calls.push(["setRaw", v]), setLive: (v) => calls.push(["setLive", v]), setAccent: async (v) => { calls.push(["setAccent", v]); },
    save: async () => { calls.push(["save", JSON.stringify(e.settings)]); }, norm: (p) => { if (p.includes("..")) throw new Error("밖"); return p; },
    openGraph: () => calls.push(["openGraph"]), openSync: () => calls.push(["openSync"]), after: () => calls.push(["after"]), ...o,
  };
  return { e, calls };
};
for (const phase of ["booting", "loading", "start"]) {
  const { e, calls } = nenv({ phase });
  const s = noteSettings(e);
  assert.equal(s.ready, false); assert.equal(s.rows, undefined, "준비 전엔 줄이 없다"); assert.ok(s.why);
  for (const [id, v] of [["card", 5], ["live", false], ["tpl", "x"], ["hidden", true], ["accent", "#112233"], ["graph", true]]) {
    const r = await applyNote(e, id, v);
    assert.equal(r.level, "error", `${phase}: ${id} 거절`);
  }
  assert.deepEqual(calls, [], `${phase}: 앱 값에 아무것도 안 닿는다`);
}
ok("note: before ready — no rows and nothing is written");
{
  const { e } = nenv({ settings: null });
  assert.equal(noteSettings(e).ready, false);
  assert.equal((await applyNote(e, "live", false)).level, "error");
  ok("note: ready phase without a loaded settings object is not ready");
}
{
  const { e, calls } = nenv({ mode: "hold" });
  const s = noteSettings(e);
  assert.equal(s.ready, true);
  const byId = Object.fromEntries(s.rows.map((r) => [r.id, r]));
  assert.equal(byId.card.disabled, true); assert.equal(byId.rawEdit.disabled, true); assert.equal(byId.card.why, HOLD_WHY);
  assert.ok(!byId.live.disabled && !byId.tpl.disabled && !byId.hidden.disabled, "볼트 app.json 칸은 hold 와 상관없다(NOTE_KEYS 가 아님)");
  for (const [id, v] of [["card", 5], ["card", null], ["rawEdit", true]]) assert.equal((await applyNote(e, id, v)).text, HOLD_WHY, `hold: ${id} 거절`);
  assert.deepEqual(calls, [], "hold: 카드 바탕·원문 수정은 앱에도 localStorage 에도 안 간다");
  assert.equal(await applyNote(e, "live", false), null);
  ok("note: hold disables exactly the NOTE_KEYS rows and refuses them");
}
{
  const { e, calls } = nenv();
  const before = JSON.stringify(e.settings);
  noteSettings(e); noteSettings(e);
  assert.equal(JSON.stringify(e.settings), before); assert.deepEqual(calls, [], "줄을 알리기만 해서는 아무것도 안 쓴다");
  assert.equal(await applyNote(e, "card", null), null); assert.deepEqual(calls.pop(), ["setCard", null], "기본값은 null 로 — 숫자를 지어 보내지 않는다");
  assert.equal((await applyNote(e, "card", "20")).level, "error", "숫자가 아닌 값 거절");
  assert.equal((await applyNote(e, "rawEdit", 1)).level, "error");
  assert.equal((await applyNote(e, "live", "true")).level, "error");
  assert.equal((await applyNote(e, "nope", true)).level, "error");
  assert.equal((await applyNote(e, "graph", false)).level, "error", "동작 줄은 true 만");
  assert.equal((await applyNote(e, "tpl", "../밖")).level, "error", "볼트 밖 경로 거절");
  assert.deepEqual(calls.filter((c) => c[0] !== "setCard"), [], "거절된 값은 아무것도 안 바꾼다");
  assert.equal(await applyNote(e, "graph", true), null); assert.deepEqual(calls.pop(), ["openGraph"]);
  ok("note: shape checks, null = default, actions only on true");
}
{
  const { e } = nenv({ save: async () => { throw new Error("디스크 가득"); } });
  e.settings.showHidden = false;
  const r = await applyNote(e, "hidden", true);
  assert.match(r.text, /디스크 가득/); assert.equal(e.settings.showHidden, false, "저장이 실패하면 메모리 값을 되돌린다");
  const r2 = await applyNote(e, "newfolder", "a");
  assert.equal(Object.prototype.hasOwnProperty.call(e.settings, "newNoteFolder"), false, "원래 없던 칸은 다시 없앤다");
  assert.equal(r2.level, "error");
  ok("note: a failed save reverts the in-memory value");
}
{
  const { e, calls } = nenv();
  assert.equal(await applyNote(e, "tpl", "  "), null); assert.equal(e.settings.templateFolder, "templates", "빈 입력은 기본 틀 폴더");
  assert.equal(await applyNote(e, "live", false), null); assert.deepEqual(calls.filter((c) => c[0] === "setLive"), [["setLive", false]]);
  ok("note: writes go through the same save, one cell per change");
}

// ───── 허브 ─────
const hubD = () => ({
  win: { window: { tray_icon: true }, label: { size: "normal", px: 0, max: 12, sizes: [{ key: "small", label: "작게" }, { key: "normal", label: "보통" }] } },
  clock: { theme: { follow: true }, colors: [{ key: "bg", label: "바탕" }, { key: "fg", label: "글자" }],
    style: { bold: false, font: "mono", ticks: "none", hands: "plain", rounding: 4, bg_alpha: 0.8, date: true },
    spec: { show: [{ key: "date", label: "날짜" }], fonts: [{ key: "mono", label: "고정폭" }], ticks: [{ key: "none", label: "없음" }], hands: [{ key: "plain", label: "기본" }], round_max: 20, alpha_min: 0.2 },
    desk: { min: 0.5, max: 3, step: 0.1, scale: 1 } },
  accent: null, screen: { bg: "#181a20", fg: "#f4f5f6" },
});
{
  for (const env of [{ ready: false }, { ready: true, mobile: false, noD: true }]) {
    const s = hubSettings(env.noD ? null : hubD(), env);
    assert.equal(s.ready, false); assert.equal(s.rows, undefined);
  }
  assert.equal(hubSettings({ win: null, clock: hubD().clock }, { ready: true }).ready, false);
  const calls = [];
  let core = { win: null, clock: null }; // 코어가 지금 가진 값(설정 탭이 읽어 둔 D 와 달라질 수 있다)
  const io = { invoke: async (...a) => { if (a[0] === "conf_window_state") return core.win; if (a[0] === "conf_clock_state") return core.clock; calls.push(a); }, setAccent: async (v) => calls.push(["accent", v]), openConf: (p) => calls.push(["conf", p]), fullscreen: () => calls.push(["fs"]) };
  assert.equal((await hubApply(null, "label_size", "large", io)).level, "error"); assert.deepEqual(calls, [], "읽기 전에는 아무것도 안 보낸다");
  ok("hub: not ready → no rows, nothing sent");
  const D = hubD();
  core = { win: hubD().win, clock: hubD().clock };
  const s = hubSettings(D, { ready: true, mobile: false });
  assert.equal(s.ready, true);
  const ids = s.rows.map((r) => r.id);
  assert.equal(new Set(ids).size, ids.length, "줄 id 가 겹치지 않는다");
  assert.ok(!ids.includes("tray_icon") && ids.includes("clock_color_bg") && ids.includes("clock_show_date") && ids.includes("act_fullscreen"));
    assert.deepEqual(calls, [], "줄을 알리기만 해서는 아무것도 안 보낸다");
  ok("hub: rows announced without sending anything");
    await hubApply(D, "label_px", 99, io); assert.deepEqual(calls.pop(), ["conf_label_set", { size: "normal", px: 12 }], "범위를 넘으면 끝값");
  const lp = s.rows.find((r) => r.id === "label_px"); assert.equal(lp.max, 12);
  const big = hubSettings({ ...D, win: { ...D.win, label: { ...D.win.label, px: 20 } } }, { ready: true, mobile: false }).rows.find((r) => r.id === "label_px");
  assert.equal(big.max, 20, "코어가 읽는 큰 값(최대 32)이 저장돼 있으면 줄 범위가 그 값을 담는다 — 칸이 값을 잘라 보이지 않게");
  const desk = s.rows.find((r) => r.id === "desk_scale"); assert.deepEqual([desk.unit, desk.mul], ["%", 100], "시계 크기는 % 로 보인다(보내는 값은 배율 그대로)");
  await hubApply(D, "clock_rounding", -3, io); assert.deepEqual(plain(calls.pop()), ["conf_clock_style_set", { values: { rounding: 0 } }]);
  await hubApply(D, "clock_alpha", 5, io); assert.deepEqual(plain(calls.pop()), ["conf_clock_style_set", { values: { bg_alpha: 1 } }]);
  await hubApply(D, "clock_color_bg", "#112233", io); assert.deepEqual(plain(calls.pop()), ["conf_clock_theme_set", { values: { bg: "#112233" } }]);
  await hubApply(D, "clock_follow", false, io);
  assert.deepEqual(plain(calls.pop()), ["conf_clock_theme_set", { values: { follow: false, bg: "#181a20", fg: "#f4f5f6" } }], "끌 때 비어 있는 색은 지금 화면 색으로 채운다(색이 사라지지 않게)");
  await hubApply(D, "clock_follow", true, io); assert.deepEqual(plain(calls.pop()), ["conf_clock_theme_set", { values: { follow: true } }]);
  await hubApply(D, "clock_reset", true, io); assert.deepEqual(plain(calls.pop()), ["conf_clock_theme_set", { values: { follow: true, bg: "", fg: "" } }], "시계 색 기본으로: 여섯 색을 비운다");
  await hubApply(D, "act_io", true, io); assert.deepEqual(calls.pop(), ["conf", "io"]);
  await hubApply(D, "act_fullscreen", true, io); assert.deepEqual(calls.pop(), ["fs"]);
  assert.deepEqual(calls, []);
  for (const [id, v] of [["tray_icon", 1], ["label_size", 3], ["label_px", "3"], ["clock_font", "없는글꼴"], ["clock_show_nope", true], ["clock_color_nope", "#fff"], ["clock_color_bg", 5], ["desk_scale", NaN], ["act_io", false], ["zzz", true], ["accent", 3]]) {
    const r = await hubApply(D, id, v, io);
    assert.equal(r.level, "error", `${id} 거절`);
  }
  assert.deepEqual(calls, [], "거절된 값은 아무것도 안 보낸다");
  const bad = { ...io, invoke: async () => { throw new Error("코어 거절"); } };
  assert.match((await hubApply(D, "label_px", 3, bad)).text, /코어 거절/);
  ok("hub: every row maps to the existing core command, clamps and refuses wrong shapes");
  const look = (accent) => hubSettings({ ...D, accent }, { ready: true, mobile: false }).rows.find((r) => r.id === "drawbom_look");
  assert.equal(look({ b: "#9b5cff", drawbom: false }), undefined, "넘어오지 않은 PC 에는 줄이 없다");
  assert.equal(look({ b: "#9b5cff", drawbom: true }).value, ""); assert.equal(look({ b: "#3a85c2", drawbom: true, vars: {} }).value, "drawbom", "지금 DrawBOM 색이면 골라진 모습");
  const themed = { ...io, setTheme: async (v) => calls.push(["theme", v]) };
  assert.equal(await hubApply(D, "drawbom_look", "drawbom", themed), null); assert.deepEqual(calls.pop(), ["theme", "drawbom"]);
  assert.equal((await hubApply(D, "drawbom_look", "dark", themed)).level, "error"); assert.deepEqual(calls, []);
  ok("edge_ hub: the DrawBOM look row shows only on a PC that came from DrawBOM and sends only that look");
}

// 결함 찾기 1회차 1: 짝이 되는 값은 쓰기 직전 코어에서 다시 읽는다 — 설정 탭의 D 가 낡아도(가져오기·다른 창이 바꾼 뒤) 바뀐 값을 덮지 않는다
{
  const calls = [];
  const D = hubD(); // 설정 탭이 읽어 둔 값: size normal·px 0, 시계 따르기·색 없음
  const now = hubD(); now.win.label.size = "large"; now.win.label.px = 7; now.clock.theme = { follow: false, bg: "#112233", fg: "", date: "", accent: "", border: "", hand: "" };
  const io = { invoke: async (c, a) => { if (c === "conf_window_state") return now.win; if (c === "conf_clock_state") return now.clock; calls.push([c, a]); }, setAccent: async () => {}, openConf() {}, fullscreen() {} };
  await hubApply(D, "label_px", 6, io);
  assert.deepEqual(plain(calls.pop()), ["conf_label_set", { size: "large", px: 6 }], "px 만 바꿀 때 단계는 코어의 지금 값(large)");
  await hubApply(D, "label_size", "small", io);
  assert.deepEqual(plain(calls.pop()), ["conf_label_set", { size: "small", px: 7 }], "단계만 바꿀 때 px 는 코어의 지금 값(7)");
  await hubApply(D, "clock_follow", false, io);
  assert.deepEqual(plain(calls.pop()), ["conf_clock_theme_set", { values: { follow: false, fg: "#f4f5f6" } }], "이미 정해진 바탕색(bg)은 건드리지 않고 비어 있던 칸만 채운다");
  // 코어를 못 읽으면 쓰지 않는다
  const dead = { ...io, invoke: async (c, a) => { if (c.startsWith("conf_") && c.endsWith("_state")) throw new Error("읽기 실패"); calls.push([c, a]); } };
  assert.match((await hubApply(D, "label_px", 5, dead)).text, /읽기 실패/); assert.match((await hubApply(D, "clock_follow", false, dead)).text, /읽기 실패/);
  const empty = { ...io, invoke: async (c, a) => { if (c.startsWith("conf_") && c.endsWith("_state")) return null; calls.push([c, a]); } };
  assert.equal((await hubApply(D, "label_size", "small", empty)).level, "error");
  assert.deepEqual(calls, [], "못 읽으면 아무것도 쓰지 않는다");
  ok("hub: paired values are re-read from the core right before writing (stale D never overwrites)");
}

// 노트: app.json 을 있는데 못 읽었으면(settingsLost) 파일 칸 넷은 꺼지고 쓰기는 거절 — 기본값 묶음을 실제 값처럼 알리지 않는다
{
  const { e, calls } = nenv({ lost: true });
  const s = noteSettings(e), by = Object.fromEntries(s.rows.map((r) => [r.id, r]));
  assert.equal(s.ready, true);
  for (const id of ["live", "tpl", "newfolder", "hidden"]) { assert.equal(by[id].disabled, true, id); assert.match(by[id].why, /읽지 못해/); }
  assert.ok(!by.card.disabled && !by.accent?.disabled, "카드 바탕·대표색은 app.json 이 아니라 영향 없다");
  for (const [id, v] of [["live", false], ["tpl", "x"], ["newfolder", "y"], ["hidden", true]]) assert.equal((await applyNote(e, id, v)).level, "error", `${id} 거절`);
  assert.deepEqual(calls.filter((c) => c[0] === "save" || c[0] === "setLive"), [], "저장도 반영도 안 한다");
  ok("note: unreadable app.json disables its four rows and refuses writes");
}

// ───── 패드 + 시작 스크립트(settings_init.js) 같이 ─────
const padSrc = readFileSync(new URL("../apps/pad/crates/pad-app/web/shellsettings.js", import.meta.url), "utf8");
const initSrc = readFileSync(new URL("../shell/src/settings_init.js", import.meta.url), "utf8");
class Storage { constructor() { this.m = new Map(); } getItem(k) { return this.m.has(k) ? this.m.get(k) : null; } setItem(k, v) { this.m.set(String(k), String(v)); } removeItem(k) { this.m.delete(String(k)); } }
const tick = () => new Promise((r) => setTimeout(r, 5));
function padPage({ mode, parts = true, local = {}, file = mode === "hold" ? "missing" : "ok" }) {
  const localStorage = new Storage();
  for (const [k, v] of Object.entries(local)) localStorage.setItem(k, v);
  const calls = [];
  const window = { localStorage, sessionStorage: new Storage(), addEventListener() {} };
  window.top = window;
  window.__ergo = { invoke: async (cmd, args) => { calls.push([cmd, args]); return { status: "copied", values: {} }; } };
  vm.runInNewContext(initSrc.replace("__ERGO_SETTINGS__", JSON.stringify({ area: "pad", keys: ["odyssey.pad.card", "padWbDock", "odyssey.pad.explain"], file, mode, values: {} })), { window, Object, Promise, String });
  calls.length = 0; // 시작 때의 첫 복사·다시 보내기는 이 시험의 관심이 아니다
  const log = [];
  if (parts) {
    window.padBackground = { CARD: { min: 0, max: 60, step: 1 }, cardNow: () => 20, setCard: (v) => { log.push(["setCard", v]); localStorage.setItem("odyssey.pad.card", String(v)); } };
    let on = true;
    window.padExplain = { on: () => on, set: (v) => { on = v; log.push(["explain", v]); localStorage.setItem("odyssey.pad.explain", v ? "1" : "0"); }, listen() {} };
    window.padAppColor = { state: () => ({ b: "#3366cc", swatches: [{ hex: "#3366cc" }], default: true }), setAccent: async (v) => { log.push(["accent", v]); }, listen() {} };
  }
  vm.runInNewContext(padSrc, { window, Promise, String });
  return { window, localStorage, calls, log };
}
{
  const p = padPage({ mode: "sync", parts: false });
  const s = plain(p.window.__ergoSettings());
  assert.equal(s.ready, false); assert.equal(s.rows, undefined, "패드 화면이 준비되기 전에는 줄이 없다");
  p.window.__ergoSetSetting("card", 5);
  assert.equal(plain(p.window.__ergoSettings()).notice?.level, "error", "준비 전 값은 거절하고 알린다");
  assert.equal(p.localStorage.getItem("odyssey.pad.card"), null, "아무것도 안 쓴다");
  await tick(); assert.deepEqual(p.calls, [], "볼트로도 안 간다");
  ok("pad: before the page is ready — no rows, a value is refused, nothing written");
}
{
  const p = padPage({ mode: "hold", local: { "odyssey.pad.card": "33" } });
  const s = plain(p.window.__ergoSettings());
  const by = Object.fromEntries(s.rows.map((r) => [r.id, r]));
  assert.equal(by.card.disabled, true); assert.equal(by.explain.disabled, true); assert.ok(!by.accent.disabled, "대표색은 색 파일이라 hold 와 상관없다");
  p.window.__ergoSetSetting("card", 50); p.window.__ergoSetSetting("explain", false);
  assert.deepEqual(p.log, [], "hold: 앱 쪽 setter 에 닿지 않는다");
  assert.equal(p.localStorage.getItem("odyssey.pad.card"), "33", "localStorage 그대로(볼트 값을 모르는 채 덮지 않는다)");
  await tick(); assert.deepEqual(p.calls, [], "볼트로 아무것도 안 간다");
  assert.equal(plain(p.window.__ergoSettings()).notice.level, "error");
  p.window.__ergoSetSetting("accent", "#112233"); assert.deepEqual(p.log, [["accent", "#112233"]], "대표색은 hold 에서도 바뀐다(색 파일)");
  ok("pad: hold disables card/explain, refuses writes, nothing reaches localStorage or the vault");
}
{
  const p = padPage({ mode: "sync", local: { "odyssey.pad.card": "20" } });
  p.window.__ergoSettings(); p.window.__ergoSettings();
  await tick(); assert.deepEqual([p.log, p.calls], [[], []], "줄을 알리기만 해서는 아무것도 안 쓴다");
  p.window.__ergoSetSetting("card", 45); await tick();
  assert.equal(p.localStorage.getItem("odyssey.pad.card"), "45");
  assert.deepEqual(plain(p.calls), [["ergo_settings_set", { area: "pad", key: "odyssey.pad.card", value: "45" }]], "바뀐 칸 하나만 볼트로 간다");
  p.calls.length = 0;
  p.window.__ergoSetSetting("explain", false); await tick();
  assert.deepEqual(plain(p.calls), [["ergo_settings_set", { area: "pad", key: "odyssey.pad.explain", value: "0" }]]);
  p.window.__ergoSetSetting("card", "45"); p.window.__ergoSetSetting("explain", "no"); p.window.__ergoSetSetting("zzz", true);
  assert.equal(plain(p.window.__ergoSettings()).notice.level, "error", "모양이 어긋난 값은 거절");
  assert.equal(p.log.length, 2, "거절된 값은 setter 에 안 닿는다");
  ok("pad: sync — one changed cell reaches the vault; wrong shapes refused");
}
console.log(JSON.stringify({ pass: true, cases: n }));
