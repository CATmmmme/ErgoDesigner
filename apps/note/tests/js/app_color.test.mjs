// 앱 대표색(R0660, 사용자 2026-11-23) — js/ui/appcolor.js: 받은 색이 CSS 변수·배경 아이콘에 덮이고, 기본색이면 걷히고,
// 명령이 없으면(브라우저만) 아무것도 하지 않으며, 설정 한 줄(견본 8개·자유 색·기본값)이 Rust 명령을 부르고 거절 글을 보이는지. 색 식은 Rust 쪽 시험이 맡는다.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run } from "./harness.mjs";

globalThis.document ??= { addEventListener() {} };
const read = (p) => readFileSync(new URL(`../../${p}`, import.meta.url), "utf8");
let seq = 0;
const HOST_URL = new URL("../../web/js/host.js", import.meta.url).href; // 어댑터는 진짜 것을 쓴다 — 노트 명령 이름 앞에 plugin:note| 가 붙는지도 함께 본다

// 견본 목록은 Rust(약속 사본의 SWATCHES)가 준다 — 여기는 그 모양만 흉내 낸다
const SW = ["#2f86ff", "#ff8f2e", "#1fbfa6", "#9b5cff", "#a7b0bd", "#ff5c8a", "#f2c230", "#5ad15a"];
const DEFAULT = { a: "#6fd6ff", b: "#2f86ff", c: "#3a4be0", hi: "#bfe6ff", dk: "#1a2590", acc_hi: "#59baff", acc_lo: "#3660eb", is_default: true, ghost_svg: "<svg id='orig'/>", theme: "dark", ink: "#184380", swatches: SW };
const PINK = { a: "#ffaec5", b: "#ff5c8a", c: "#b84263", hi: "#ffd1de", dk: "#73293e", acc_hi: "#ff91b0", acc_lo: "#d14b71", is_default: false, ghost_svg: "<svg xmlns='http://www.w3.org/2000/svg'><stop stop-color='#ff91b0'/></svg>", theme: "dark", ink: "#802e45", swatches: SW };
const LIGHT = { ...DEFAULT, theme: "light" }; // 밝게 + 기본색
const LIGHT_PINK = { ...PINK, theme: "light" }; // 밝게 + 바꾼 색

// appcolor.js 를 새로 평가한다(가짜 DOM·가짜 Tauri). tauri: null 이면 브라우저만. 돌려줌: { m, props, nodes, calls, listened, restore }
async function boot({ tauri = null } = {}) {
  const nodes = [], props = new Map(), calls = [], listened = {};
  globalThis.h = (tag, a = {}, ...kids) => {
    const e = { tag, ...a, children: kids.flat(), events: {}, attrs: {}, styleProps: {}, textContent: a.text || "",
      style: { setProperty(k, v) { e.styleProps[k] = v; } }, setAttribute(k, v) { e.attrs[k] = v; }, addEventListener(k, f) { e.events[k] = f; },
      replaceChildren(...k) { e.children = k; }, append(...k) { e.children.push(...k); } };
    nodes.push(e); return e;
  };
  const saved = { document: globalThis.document, tauri: globalThis.__TAURI__ };
  const root = { dataset: {}, style: { setProperty: (k, v) => props.set(k, v), removeProperty: (k) => props.delete(k), getPropertyValue: (k) => props.get(k) || "" } };
  globalThis.document = { addEventListener() {}, documentElement: root };
  if (tauri) {
    globalThis.__TAURI__ = {
      core: { invoke: async (cmd, args) => { assert.match(cmd, /^plugin:note\|/, "노트 명령은 plugin:note| 로 부른다"); const c = cmd.slice("plugin:note|".length); calls.push([c, args]); return tauri(c, args); } },
      event: { listen: async (name, fn) => { listened[name] = fn; return () => {}; } },
    };
  } else delete globalThis.__TAURI__;
  const restore = () => { globalThis.document = saved.document; if (saved.tauri) globalThis.__TAURI__ = saved.tauri; else delete globalThis.__TAURI__; };
  try {
    const code = read("web/js/ui/appcolor.js").replace(/^import \{ h \} .*;\r?\n/m, "const h=globalThis.h;\n").replace(/^import \{ noteInvoke \} .*;\r?\n/m, `import { noteInvoke } from "${HOST_URL}";\n`) + `\n// 평가 ${++seq}`;
    const m = await import("data:text/javascript," + encodeURIComponent(code));
    await new Promise((r) => setTimeout(r, 0)); // 시작 때 읽기(비동기)가 끝나게
    return { m, props, nodes, calls, listened, restore };
  } catch (e) { restore(); throw e; }
}
async function withBoot(opt, fn) { const b = await boot(opt); try { await fn(b); } finally { b.restore(); } }
const cls = (e) => String(e.class || "");
const byClass = (b, c) => b.nodes.filter((e) => cls(e).split(" ").includes(c));

test("브라우저만(명령 없음): 아무 변수도 덮지 않고 기본으로 남고, 설정 줄도 쓰지 않는다", () => withBoot({}, (b) => {
  assert.equal(b.props.size, 0);
  assert.equal(b.m.colorAvailable(), false);
  assert.equal(b.calls.length, 0);
}));

test("명령이 실패하거나 엉뚱한 값을 주어도 기본으로 남는다", async () => {
  await withBoot({ tauri: () => { throw "명령 없음"; } }, (b) => assert.equal(b.props.size, 0));
  await withBoot({ tauri: () => ({ b: "red" }) }, (b) => assert.equal(b.props.size, 0));
  await withBoot({ tauri: () => null }, (b) => assert.equal(b.props.size, 0));
});

test("기본색을 받으면 덮은 변수가 없다(CSS 의 원래 값 그대로)", () => withBoot({ tauri: () => DEFAULT }, (b) => {
  assert.deepEqual(b.calls, [["app_colors", undefined]]);
  assert.equal(b.props.size, 0);
}));

test("바꾼 색을 받으면 포인트 세 값과 배경 아이콘이 덮이고, 기본으로 돌아가면 걷힌다", () => withBoot({ tauri: () => PINK }, (b) => {
  assert.equal(b.props.get("--acc-mid"), "#ff5c8a");
  assert.equal(b.props.get("--acc-hi"), "#ff91b0");
  assert.equal(b.props.get("--acc-lo"), "#d14b71");
  const img = b.props.get("--ghost-img");
  assert.ok(img.startsWith('url("data:image/svg+xml;utf8,') && img.endsWith('")'), img);
  assert.equal(decodeURIComponent(img.slice('url("data:image/svg+xml;utf8,'.length, -2)), PINK.ghost_svg);
  assert.ok(!/[ "<>#]/.test(img.slice(30, -2)), "data URI 본문은 인코딩되어 따옴표·#·공백이 없다");
  b.m.applyColors(DEFAULT);
  assert.equal(b.props.size, 0);
}));

test("초점 때 Rust 가 보내는 app-color 를 들어 바로 반영한다", () => withBoot({ tauri: () => DEFAULT }, (b) => {
  assert.equal(typeof b.listened["app-color"], "function");
  b.listened["app-color"]({ payload: PINK });
  assert.equal(b.props.get("--acc-mid"), "#ff5c8a");
  b.listened["app-color"]({ payload: DEFAULT });
  assert.equal(b.props.size, 0);
}));

test("호스트가 eval 로 밀어 넣는 문(__setAppColors)이 이벤트와 같은 길로 반영한다", () => withBoot({ tauri: () => DEFAULT }, (b) => {
  assert.equal(typeof globalThis.__setAppColors, "function");
  globalThis.__setAppColors(LIGHT_PINK);
  assert.equal(b.props.get("--acc-mid"), "#ff5c8a");
  globalThis.__setAppColors(DEFAULT);
  assert.equal(b.props.size, 0);
  delete globalThis.__setAppColors;
}));

test("설정 줄: 견본 8개(기본 다섯 색 + 셋)·자유 색·기본값, 견본은 누른 표시를 따른다", () => withBoot({ tauri: () => DEFAULT }, (b) => {
  const s = b.m.colorSettings();
  const sw = byClass(b, "color-swatch");
  assert.equal(sw.length, 8);
  assert.deepEqual(sw.map((e) => e.styleProps["--sw"]), SW, "견본 목록은 Rust 가 준 것 그대로(JS 에 따로 없다)");
  assert.equal(sw.filter((e) => e.attrs["aria-pressed"] === "true").length, 1);
  assert.equal(sw[0].attrs["aria-pressed"], "true");
  const free = byClass(b, "set-app-color")[0];
  assert.equal(free.type, "color");
  assert.ok(cls(free).includes("set-instant"), "고르면 바로 저장되는 칸은 저장 단추 상태에서 뺀다");
  assert.equal(byClass(b, "set-app-color-reset")[0].text, "기본값");
  assert.ok(s.el);
}));

test("설정 줄: 견본을 누르면 app_color_set 을 부르고 화면에 바로 반영, 기본값은 null", () => withBoot({ tauri: (cmd, a) => (cmd === "app_color_set" ? (a.hex ? { ...PINK, b: a.hex } : DEFAULT) : DEFAULT) }, async (b) => {
  b.m.colorSettings();
  const sw = byClass(b, "color-swatch");
  await sw[5].events.click(); // 분홍
  assert.deepEqual(b.calls.at(-1), ["app_color_set", { hex: "#ff5c8a" }]);
  assert.equal(b.props.get("--acc-mid"), "#ff5c8a");
  assert.equal(sw[5].attrs["aria-pressed"], "true");
  assert.equal(sw[0].attrs["aria-pressed"], "false");
  await byClass(b, "set-app-color")[0].events.change(); // 자유 색 칸
  assert.deepEqual(b.calls.at(-1), ["app_color_set", { hex: byClass(b, "set-app-color")[0].value }]);
  await byClass(b, "set-app-color-reset")[0].events.click();
  assert.deepEqual(b.calls.at(-1), ["app_color_set", { hex: null }]);
  assert.equal(b.props.size, 0);
  assert.equal(sw[0].attrs["aria-pressed"], "true");
}));

test("설정 줄: 어두운 색은 거절 글을 보이고 색은 그대로", () => withBoot({ tauri: (cmd) => { if (cmd === "app_color_set") throw "더 밝은 색을 골라 주세요."; return PINK; } }, async (b) => {
  b.m.colorSettings();
  const free = byClass(b, "set-app-color")[0];
  free.value = "#000000";
  await free.events.change();
  assert.equal(byClass(b, "app-color-msg")[0].textContent, "더 밝은 색을 골라 주세요.");
  assert.equal(b.props.get("--acc-mid"), "#ff5c8a", "저장 안 된 색으로 바뀌지 않는다");
  assert.equal(free.value, "#ff5c8a", "자유 색 칸은 지금 색으로 되돌아온다");
}));

test("CSS: 배경 아이콘은 --ghost-img 로 덮을 수 있고 없으면 지금 그림, 변수 덮기는 값 표의 기본 포인트 값을 안 바꾼다", () => {
  const deep = read("web/css/deep.css");
  assert.match(deep, /background-image: var\(--ghost-img, url\("data:image\/svg\+xml;utf8,<svg /);
  assert.match(deep, /--acc-mid: #2f86ff;/);
  assert.match(read("web/js/ui/settingsview.js"), /!el\.classList\.contains\("set-instant"\)/);
  assert.match(read("web/js/app.js"), /colorAvailable\(\) \? \[\{ name: "대표색"/);
  // 문서 속 링크 색은 대표색을 따르지 않는다
  assert.match(read("web/js/ui/appcolor.js"), /const VARS = \["--acc-hi", "--acc-mid", "--acc-lo", "--acc-ink", "--ghost-img"\];/);
});

// ── 밝게 ① (R0662·R0660 W2·W7·W10) ──
test("setTheme: 문서 뿌리의 data-theme 을 붙이는 한 곳 — 어둡게·밝게 둘, 모르는 값은 어둡게", () => withBoot({}, (b) => {
  const root = globalThis.document.documentElement;
  b.m.setTheme("light"); assert.equal(root.dataset.theme, "light");
  b.m.setTheme("dark"); assert.equal(root.dataset.theme, "dark");
  b.m.setTheme("light"); b.m.setTheme("엉뚱한 값"); assert.equal(root.dataset.theme, "dark");
  b.m.setTheme(undefined); assert.equal(root.dataset.theme, "dark");
}));

test("W2: withAppDefaults 는 도는 동안 대표색 덮기를 걷고 어둡게로 두며, 끝나면(던져도) 되돌린다 — 내보내기가 화면의 대표색·테마를 굽지 않게", () => withBoot({ tauri: () => PINK }, (b) => {
  const root = globalThis.document.documentElement;
  b.m.setTheme("light");
  const before = [...b.props.entries()];
  assert.ok(b.props.get("--acc-mid") === "#ff5c8a" && before.length === 4);
  let seen = null;
  const r = b.m.withAppDefaults(() => { seen = { n: b.props.size, theme: root.dataset.theme }; return 7; });
  assert.deepEqual(seen, { n: 0, theme: "dark" }, "도는 동안: 덮은 변수 없음·어둡게");
  assert.equal(r, 7);
  assert.deepEqual([...b.props.entries()].sort(), before.sort(), "끝나면 덮은 값 그대로");
  assert.equal(root.dataset.theme, "light");
  assert.throws(() => b.m.withAppDefaults(() => { throw new Error("읽기 실패"); }), /읽기 실패/);
  assert.equal(b.props.get("--acc-hi"), "#ff91b0"); assert.equal(root.dataset.theme, "light", "던져도 되돌린다");
  b.m.applyColors(DEFAULT); // 기본색이면 덮은 것이 없고, 끝난 뒤에도 없다
  b.m.withAppDefaults(() => {});
  assert.equal(b.props.size, 0);
}));

test("W7: 설정 줄을 연 채 밖에서 색이 바뀌면(app-color) 견본 눌림·자유 색 칸이 따라가고, 화면에서 떨어진 줄은 건드리지 않는다", () => withBoot({ tauri: () => DEFAULT }, (b) => {
  const s = b.m.colorSettings();
  const sw = byClass(b, "color-swatch"), free = byClass(b, "set-app-color")[0];
  assert.equal(sw[0].attrs["aria-pressed"], "true");
  b.listened["app-color"]({ payload: PINK });
  assert.equal(sw[5].attrs["aria-pressed"], "true", "분홍 견본이 눌림");
  assert.equal(sw[0].attrs["aria-pressed"], "false");
  assert.equal(free.value, "#ff5c8a");
  s.el.isConnected = false; // 설정 창이 닫혀 떨어짐
  b.listened["app-color"]({ payload: DEFAULT });
  assert.equal(sw[5].attrs["aria-pressed"], "true", "떨어진 줄은 다시 그리지 않는다");
  assert.equal(free.value, "#ff5c8a");
}));

test("W10: 모듈 밖으로 내보내는 것은 밖에서 쓰는 것만(안 쓰던 ghostUrl·loadColors·initAppColor 는 안)", () => withBoot({}, (b) => {
  assert.deepEqual(Object.keys(b.m).sort(), ["accentState", "applyColors", "colorAvailable", "colorSettings", "holdAppDefaults", "onColorsApplied", "setAccent", "setTheme", "themeSettings", "withAppDefaults"]);
}));

// ── 밝게 ② (R0662 둘째 마디) — 테마를 Rust 가 색과 같이 주고, 설정 '테마' 줄이 누르는 대로 저장·반영한다 ──
test("받은 값의 테마를 붙인다: 밝게면 data-theme=light, 아니거나 잘못된 값이면 어둡게, 브라우저만이면 아무것도 안 붙인다", async () => {
  await withBoot({ tauri: () => LIGHT }, (b) => assert.equal(globalThis.document.documentElement.dataset.theme, "light"));
  await withBoot({ tauri: () => DEFAULT }, (b) => assert.equal(globalThis.document.documentElement.dataset.theme, "dark"));
  await withBoot({ tauri: () => ({ ...LIGHT, theme: "auto" }) }, (b) => assert.equal(globalThis.document.documentElement.dataset.theme, "dark"));
  await withBoot({ tauri: () => LIGHT }, (b) => { b.m.applyColors({ b: "red" }); assert.equal(globalThis.document.documentElement.dataset.theme, "dark", "잘못된 값 = 기본(어둡게)"); });
  await withBoot({}, (b) => { assert.equal(globalThis.document.documentElement.dataset.theme, undefined); assert.equal(b.props.size, 0); });
});

test("--acc-ink 는 밝게 + 바꾼 색일 때만 Rust 가 준 값으로 덮는다(어둡게·기본색은 값 표 그대로)", async () => {
  await withBoot({ tauri: () => LIGHT_PINK }, (b) => { assert.equal(b.props.get("--acc-ink"), "#802e45"); assert.equal(b.props.get("--acc-mid"), "#ff5c8a"); });
  await withBoot({ tauri: () => PINK }, (b) => assert.equal(b.props.has("--acc-ink"), false, "어둡게의 --acc-ink 는 --primary 그대로"));
  await withBoot({ tauri: () => LIGHT }, (b) => assert.equal(b.props.size, 0, "밝게 + 기본색: 덮은 것 없음(light.css 의 #184380)"));
  await withBoot({ tauri: () => ({ ...LIGHT_PINK, ink: "red" }) }, (b) => assert.equal(b.props.has("--acc-ink"), false, "hex 가 아니면 쓰지 않는다"));
  await withBoot({ tauri: () => LIGHT_PINK }, (b) => { b.m.applyColors(PINK); assert.equal(b.props.has("--acc-ink"), false, "어둡게로 돌아가면 걷는다"); });
});

test("W2(밝게): withAppDefaults 는 --acc-ink 도 걷는다 — 내보내기가 밝게 대표색을 굽지 않게", () => withBoot({ tauri: () => LIGHT_PINK }, (b) => {
  const root = globalThis.document.documentElement;
  assert.equal(b.props.size, 5);
  let seen = null;
  b.m.withAppDefaults(() => { seen = { n: b.props.size, theme: root.dataset.theme }; });
  assert.deepEqual(seen, { n: 0, theme: "dark" });
  assert.equal(b.props.get("--acc-ink"), "#802e45");
  assert.equal(root.dataset.theme, "light");
}));

test("설정 '테마' 줄: 어둡게·밝게 둘, 지금 값이 눌린 모양, 저장 단추와 무관한 set-instant", () => withBoot({ tauri: () => LIGHT }, (b) => {
  const t = b.m.themeSettings();
  const btn = byClass(b, "set-app-theme");
  assert.deepEqual(btn.map((e) => e.text), ["어둡게", "밝게"]);
  assert.deepEqual(btn.map((e) => e.attrs["aria-pressed"]), ["false", "true"]);
  assert.ok(btn.every((e) => cls(e).includes("set-instant")));
  assert.ok(t.el);
}));

test("설정 '테마' 줄: 누르면 app_theme_set 을 부르고 바로 반영(문서 뿌리·눌림), 어둡게로도 돌아온다", () => withBoot({ tauri: (cmd, a) => (cmd === "app_theme_set" ? { ...DEFAULT, theme: a.theme } : DEFAULT) }, async (b) => {
  const root = globalThis.document.documentElement;
  b.m.themeSettings();
  const btn = byClass(b, "set-app-theme");
  assert.deepEqual(btn.map((e) => e.attrs["aria-pressed"]), ["true", "false"]);
  await btn[1].events.click();
  assert.deepEqual(b.calls.at(-1), ["app_theme_set", { theme: "light" }]);
  assert.equal(root.dataset.theme, "light");
  assert.deepEqual(btn.map((e) => e.attrs["aria-pressed"]), ["false", "true"]);
  await btn[0].events.click();
  assert.deepEqual(b.calls.at(-1), ["app_theme_set", { theme: "dark" }]);
  assert.equal(root.dataset.theme, "dark");
  assert.deepEqual(btn.map((e) => e.attrs["aria-pressed"]), ["true", "false"]);
}));

test("설정 '테마' 줄: 저장이 실패하면 글을 보이고 테마·눌림은 그대로", () => withBoot({ tauri: (cmd) => { if (cmd === "app_theme_set") throw "테마를 저장하지 못했어요: 권한 없음"; return DEFAULT; } }, async (b) => {
  const root = globalThis.document.documentElement;
  b.m.themeSettings();
  const btn = byClass(b, "set-app-theme");
  await btn[1].events.click();
  assert.equal(byClass(b, "app-theme-msg")[0].textContent, "테마를 저장하지 못했어요: 권한 없음");
  assert.equal(root.dataset.theme, "dark");
  assert.deepEqual(btn.map((e) => e.attrs["aria-pressed"]), ["true", "false"]);
}));

test("바깥(런처 등)에서 테마가 바뀌면 초점 때 받은 app-color 로 따라오고, 열린 '테마'·'대표색' 줄도 같이 그려진다", () => withBoot({ tauri: () => DEFAULT }, (b) => {
  const root = globalThis.document.documentElement;
  b.m.themeSettings(); b.m.colorSettings();
  const btn = byClass(b, "set-app-theme"), sw = byClass(b, "color-swatch");
  b.listened["app-color"]({ payload: LIGHT_PINK });
  assert.equal(root.dataset.theme, "light");
  assert.deepEqual(btn.map((e) => e.attrs["aria-pressed"]), ["false", "true"]);
  assert.equal(sw[5].attrs["aria-pressed"], "true");
  b.listened["app-color"]({ payload: DEFAULT });
  assert.equal(root.dataset.theme, "dark");
  assert.deepEqual(btn.map((e) => e.attrs["aria-pressed"]), ["true", "false"]);
  assert.equal(b.props.size, 0);
}));

test("견본 목록·어두운 색 거절 글·색 식은 JS 에 없다(Rust 가 준다)", () => {
  const js = read("web/js/ui/appcolor.js");
  assert.ok(!/#2f86ff|#ff8f2e|#5ad15a/i.test(js.replace(/\/\/.*$/gm, "")), "견본 hex 목록을 JS 에 두지 않는다");
  assert.ok(!js.split("\n").some((l) => !l.trim().startsWith("//") && /더 밝은 색을 골라/.test(l)), "거절 글은 명령이 주는 것을 그대로 보인다");
  assert.ok(!/\*\s*(50|72|28)\b|0\.5\b|\bmix\(/.test(js.replace(/\/\/.*$/gm, "")), "색 식이 없다");
});

test("설정 줄 자리: '테마' 줄이 '모양' 절의 '대표색' 줄 바로 위, 같은 설치형 조건", () => {
  const app = read("web/js/app.js");
  assert.match(app, /colorAvailable\(\) \? \[\{ name: "테마"[^\n]*control: themeSettings\(\)\.el \}\] : \[\]\),\r?\n\s*\.\.\.\(colorAvailable\(\) \? \[\{ name: "대표색"/);
});

// ── 밝게 결함 찾기 1회차(R0662·R0660 N1·N2·C1) ──
test("N1: holdAppDefaults 는 돌려준 함수를 부를 때까지(인쇄 afterprint) 대표색·ink·밝게를 걷어 두고, 그동안 온 새 값은 되돌릴 때 붙인다", () => withBoot({ tauri: () => LIGHT_PINK }, (b) => {
  const root = globalThis.document.documentElement;
  assert.equal(b.props.get("--acc-ink"), "#802e45");
  const release = b.m.holdAppDefaults();
  assert.deepEqual({ n: b.props.size, theme: root.dataset.theme }, { n: 0, theme: "dark" }, "걷혀 있는 동안: 덮은 변수·ink 없음, 어둡게");
  assert.equal(b.m.holdAppDefaults()(), undefined, "이미 걷혀 있으면 아무것도 안 하는 함수(그것을 불러도 되돌리지 않는다)");
  assert.equal(b.props.size, 0);
  b.listened["app-color"]({ payload: PINK }); // 인쇄 대화 상자가 떠 있는 동안 초점이 돌아와 새 값이 온다
  assert.deepEqual({ n: b.props.size, theme: root.dataset.theme }, { n: 0, theme: "dark" }, "그 값은 화면에 닿지 않는다");
  release();
  assert.equal(b.props.get("--acc-mid"), "#ff5c8a"); assert.equal(b.props.has("--acc-ink"), false, "되돌릴 때 새 값(어둡게 분홍)을 붙인다 — 옛 밝게 ink 가 아니다");
  assert.equal(root.dataset.theme, "dark");
  release(); // 두 번 불러도(afterprint 와 시간 초과 둘 다) 한 번만
  assert.equal(b.props.get("--acc-mid"), "#ff5c8a");
  const again = b.m.holdAppDefaults(); again();
  assert.equal(b.props.get("--acc-mid"), "#ff5c8a", "새로 걷었다 되돌려도 같다");
}));

test("N1: 걷혀 있는 동안 새 값이 없으면 걷기 전 값(밝게·대표색·ink)이 그대로 돌아온다", () => withBoot({ tauri: () => LIGHT_PINK }, (b) => {
  const root = globalThis.document.documentElement;
  const before = [...b.props.entries()].sort();
  const release = b.m.holdAppDefaults();
  release();
  assert.deepEqual([...b.props.entries()].sort(), before);
  assert.equal(root.dataset.theme, "light");
}));

test("N2·C1: onColorsApplied 는 테마·대표색을 화면에 붙인 뒤 불리고, 걷혀 있는 동안에는 안 불리다 되돌릴 때 한 번 불린다", () => withBoot({ tauri: () => DEFAULT }, (b) => {
  const root = globalThis.document.documentElement;
  const seen = [];
  b.m.onColorsApplied(() => seen.push({ theme: root.dataset.theme, mid: b.props.get("--acc-mid") || null }));
  b.listened["app-color"]({ payload: LIGHT_PINK });
  assert.deepEqual(seen, [{ theme: "light", mid: "#ff5c8a" }], "다시 그릴 때는 이미 새 테마·색이 붙어 있다(캔버스가 CSS 변수를 읽는다)");
  b.listened["app-color"]({ payload: DEFAULT });
  assert.deepEqual(seen.at(-1), { theme: "dark", mid: null });
  const n = seen.length;
  const release = b.m.holdAppDefaults();
  b.listened["app-color"]({ payload: LIGHT });
  assert.equal(seen.length, n, "걷혀 있는 동안은 다시 그리지 않는다(걷힌 값을 읽게 되므로)");
  release();
  assert.deepEqual(seen.slice(n), [{ theme: "light", mid: null }], "되돌릴 때 새 값을 붙이고 한 번 다시 그린다");
}));

test("N2: 다시 그리기가 던져도 색 반영은 끝나고 다른 받는 곳도 불린다", () => withBoot({ tauri: () => DEFAULT }, (b) => {
  let ok = 0;
  b.m.onColorsApplied(() => { throw new Error("그리기 실패"); });
  b.m.onColorsApplied(() => { ok++; });
  assert.doesNotThrow(() => b.m.applyColors(PINK));
  assert.equal(b.props.get("--acc-mid"), "#ff5c8a"); assert.equal(ok, 1);
}));

test("N1·N2·W4: 앱 쪽 배선 — 인쇄는 걷고 afterprint 에서 되돌리며, 색 반영 뒤 열린 그래프를 다시 그리고, 시작 때 미리 붙은 밝게를 어둡게로 되돌리지 않는다", () => {
  const app = read("web/js/app.js");
  assert.match(app, /const release = holdAppDefaults\(\);[^\n]*\n\s*root\.dataset\.print = "1";\n\s*const back = \(\) => \{ delete root\.dataset\.print; release\(\);/);
  assert.match(app, /onColorsApplied\(redrawGraphs\);/);
  assert.match(app, /function redrawGraphs\(\) \{ refreshRightGraph\(\); if \(S\.view && S\.view\.graph\) S\.view\.graph\.draw\(\); \}/);
  assert.match(app, /if \(!root\.dataset\.theme\) setTheme\("dark"\);/);
});

test("W4: 창을 만들 때 Rust 가 밝게를 미리 붙이는 스크립트를 넣는다(단일 인스턴스 플러그인 뒤, 색 파일 한 번 읽음)", () => {
  const main = read("src-tauri/src/lib.rs");
  assert.match(main, /\.append_invoke_initialization_script\(ergo_note_plugin::theme_init_script\(\)\)/);
  assert.match(read("crates/ergo-note-plugin/src/lib.rs"), /note_color::color_path\(\)\.map\(\|p\| note_color::theme_init_script\(&p\)\)\.unwrap_or_default\(\)/);
  assert.ok(main.indexOf("tauri_plugin_single_instance::init") < main.indexOf("append_invoke_initialization_script("), "단일 인스턴스가 먼저");
});

await run();
