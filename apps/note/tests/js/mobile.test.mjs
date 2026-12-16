// 안드로이드(폰) 판 표식과 시스템 막대 색(R0688) — js/ui/mobile.js: 폰 판별(설치형 안드로이드 또는 ?mobile)·막대 색 값·테마가 바뀔 때 앱에 알리기.
// 앱 쪽 배선(시작 화면 문구·기본 앱 열기 숨김·초기화 호출)과 안드로이드 껍질(MainActivity.kt 의 다리·안전 영역)·색 파일 자리를 글로 확인한다.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const read = (p) => readFileSync(new URL(`../../${p}`, import.meta.url), "utf8");
const m = await import(web("ui/mobile.js"));

const win = (o = {}) => ({ __TAURI__: o.tauri ? {} : undefined, navigator: { userAgent: o.ua || "Mozilla/5.0 (Windows NT 10.0)" }, location: { search: o.search || "" }, ...o.extra });

test("폰 판별: 설치형 + Android 사용자 에이전트, 또는 주소의 ?mobile 만 — 데스크톱·그냥 브라우저는 아니다", () => {
  assert.equal(m.wantsMobile(win({ tauri: true, ua: "Mozilla/5.0 (Linux; Android 16)" })), true);
  assert.equal(m.wantsMobile(win({ tauri: false, ua: "Mozilla/5.0 (Linux; Android 16)" })), false, "Tauri 없는 안드로이드 브라우저는 폰 판이 아니다");
  assert.equal(m.wantsMobile(win({ tauri: true })), false, "윈도 설치형");
  assert.equal(m.wantsMobile(win({})), false);
  assert.equal(m.wantsMobile(win({ search: "?mobile" })), true);
  assert.equal(m.wantsMobile(win({ search: "?a=1&mobile=1" })), true);
  assert.equal(m.wantsMobile(win({ search: "?mobilex" })), false);
  assert.equal(m.wantsMobile(win({ search: "?x=mobile" })), false);
});

test("막대 색: --bg 가 #rrggbb 면 그것, 아니면 테마별 기본 · 밝게만 '어둡지 않음'", () => {
  assert.deepEqual(m.barTheme("#0c0d11", "dark"), { hex: "#0c0d11", dark: true });
  assert.deepEqual(m.barTheme(" #D8DBE1 ", "light"), { hex: "#d8dbe1", dark: false });
  assert.deepEqual(m.barTheme("", "dark"), { hex: "#0c0d11", dark: true });
  assert.deepEqual(m.barTheme("rgb(1,2,3)", "light"), { hex: "#d8dbe1", dark: false });
  assert.deepEqual(m.barTheme(undefined, undefined), { hex: "#0c0d11", dark: true });
});

function fakeEnv(opts) {
  const calls = [];
  let observer = null;
  globalThis.MutationObserver = class { constructor(f) { observer = f; } observe() {} };
  const root = { dataset: { theme: "dark" } };
  const w = { ...win(opts), getComputedStyle: () => ({ getPropertyValue: () => (root.dataset.theme === "light" ? "#d8dbe1" : "#0c0d11") }), ErgoAndroid: opts.bridge === false ? undefined : { setTheme: (...a) => calls.push(a) } };
  return { root, w, calls, fire: () => observer && observer() };
}

test("initMobile: 표식을 달고 처음 값을 보내며, 테마가 바뀌면 다시 보낸다", () => {
  const e = fakeEnv({ search: "?mobile" });
  assert.equal(m.initMobile(e.root, e.w), true);
  assert.equal(e.root.dataset.mobile, "1");
  assert.deepEqual(e.calls, [["#0c0d11", true]]);
  e.root.dataset.theme = "light"; e.fire();
  assert.deepEqual(e.calls[1], ["#d8dbe1", false]);
});

test("initMobile: 폰이 아니면 아무것도 안 한다(표식 없음·다리 안 부름)", () => {
  const e = fakeEnv({});
  assert.equal(m.initMobile(e.root, e.w), false);
  assert.equal(e.root.dataset.mobile, undefined);
  assert.deepEqual(e.calls, []);
});

test("initMobile: 다리가 없거나 다리가 던져도 표식만 달고 멈추지 않는다", () => {
  const a = fakeEnv({ search: "?mobile", bridge: false });
  assert.equal(m.initMobile(a.root, a.w), true);
  assert.equal(a.root.dataset.mobile, "1");
  const b = fakeEnv({ search: "?mobile" });
  b.w.ErgoAndroid.setTheme = () => { throw new Error("막대 못 바꿈"); };
  assert.doesNotThrow(() => m.initMobile(b.root, b.w));
});

test("thisDevice: 폰이면 '이 기기', 아니면 '이 PC'", () => {
  assert.equal(m.thisDevice({ dataset: { mobile: "1" } }), "이 기기");
  assert.equal(m.thisDevice({ dataset: {} }), "이 PC");
});

test("앱 배선: 초기화 호출·시작 화면 문구·기본 앱으로 열기 숨김·환영 노트 단축키 줄", () => {
  const app = read("web/js/app.js");
  assert.match(app, /^initMobile\(root\);/m);
  assert.match(app, /phoneUi\(\) \? "이 기기 폴더" : "이 PC 폴더"/);
  assert.match(app, /phoneUi\(\) \? null : h\("p", \{ class: "small muted", text: "단축키: Ctrl\+O/, "시작 화면의 단축키 줄은 폰에서 안 그린다");
  assert.match(app, /S\.vault\.openExternal && !phoneUi\(\)/, "안드로이드에서는 기본 앱으로 열기·폴더에서 보기 단추가 없다");
  assert.match(app, /phoneUi\(\) \? WELCOME\.replace\(/);
  const WELCOME = /const WELCOME = `([\s\S]*?)`;/.exec(app)[1];
  assert.ok(WELCOME.replace(/\n> \[!tip\] 단축키\n.*\n/, "").indexOf("Ctrl") < 0, "환영 노트에서 단축키 줄만 빠진다");
  assert.ok(WELCOME.includes("> [!tip] 단축키"));
});

test("앱 껍질: MainActivity.kt 의 안전 영역 여백·막대 색 다리(#rrggbb 만 받음)", () => {
  const kt = read("src-tauri/gen/android/app/src/main/java/app/odyssey/notes/MainActivity.kt");
  assert.match(kt, /WindowInsetsCompat\.Type\.systemBars\(\) or WindowInsetsCompat\.Type\.displayCutout\(\) or WindowInsetsCompat\.Type\.ime\(\)/);
  assert.match(kt, /v\.setPadding\(b\.left, b\.top, b\.right, b\.bottom\)/);
  assert.match(kt, /addJavascriptInterface\(object \{[\s\S]*fun setTheme\(hex: String, dark: Boolean\)[\s\S]*\}, "ErgoAndroid"\)/);
  assert.match(kt, /Regex\("#\[0-9a-fA-F\]\{6\}"\)\.matches\(hex\)\) return/);
  assert.match(kt, /SystemBarStyle\.light\(Color\.TRANSPARENT, Color\.TRANSPARENT\)/);
  const html = read("web/index.html");
  assert.ok(html.indexOf("css/mobile.css") > html.indexOf("css/light.css"), "mobile.css 는 마지막(light.css 뒤)");
});

test("안드로이드 색 파일: 앱 설정 폴더(HOME 이 없어서)·cfg(mobile) 안에서만", () => {
  const nc = read("crates/ergo-note-plugin/src/note_color.rs");
  assert.match(nc, /#\[cfg\(mobile\)\]\npub static MOBILE_DIR: std::sync::OnceLock<PathBuf>/);
  assert.match(nc, /#\[cfg\(mobile\)\]\n    if let Some\(d\) = MOBILE_DIR\.get\(\)/);
  const lib = read("crates/ergo-note-plugin/src/lib.rs");
  assert.match(lib, /#\[cfg\(mobile\)\]\n\s+if let Ok\(dir\) = app\.path\(\)\.app_config_dir\(\)/);
});

await run();
