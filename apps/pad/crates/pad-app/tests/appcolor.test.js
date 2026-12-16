// 앱 대표색(R0660) 화면 쪽: 명령이 돌려준 색을 CSS 변수·큰 도형 data URI 로 덮고, 명령이 없거나 값이 없으면 기본 모양(덮지 않음)을 지키고,
// '배경 설정'의 대표색 줄(견본 여덟·직접 고르기·기본값)이 app_color_set 을 부르는지 본다. 식·색 파일은 Rust 시험(brand.rs) 몫이다.
// 실행: node --test crates/pad-app/tests/appcolor.test.js
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");
const web = path.join(__dirname, "../web");
const source = fs.readFileSync(path.join(web, "appcolor.js"), "utf8");

// Rust(brand.rs)가 주는 견본·테마·글자색 모양 — 견본 색 목록은 약속(app_colors.rs SWATCHES)에만 있고 화면은 받은 대로 그린다.
const SWATCHES = [["파랑", "#2f86ff"], ["주황", "#ff8f2e"], ["청록", "#1fbfa6"], ["보라", "#9b5cff"], ["은회색", "#a7b0bd"], ["분홍", "#ff5c8a"], ["노랑", "#f2c230"], ["초록", "#5ad15a"]].map(([name, hex]) => ({ name, hex }));
const PINK = { a: "#ffaec5", b: "#ff5c8a", c: "#b84263", hi: "#ffd1de", dk: "#73293e", acc_hi: "#ff91b0", acc_lo: "#d14b71", default: false, svg: "<svg fill='#ff5c8a'/>", theme: "dark", ink: "#802e45", swatches: SWATCHES };
const DEFAULT = { a: "#ffd166", b: "#ff8f2e", c: "#e7462c", hi: "#ffe19c", dk: "#9c2a12", acc_hi: "#ffba52", acc_lo: "#ef602d", default: true, svg: "<svg fill='#ff8f2e'/>", theme: "dark", ink: "#804817", swatches: SWATCHES };
const LIGHT = (v) => ({ ...v, theme: "light" });

class El {
  constructor(tag) { this.tag = tag; this.children = []; this.events = {}; this.attrs = {}; this.styles = new Map(); this.textContent = ""; this.className = ""; this.disabled = false; this.value = ""; this.style = { setProperty: (k, v) => this.styles.set(k, v) }; }
  setAttribute(k, v) { this.attrs[k] = String(v); if (k === "value") this.value = String(v); }
  getAttribute(k) { return this.attrs[k] ?? null; }
  removeAttribute(k) { delete this.attrs[k]; }
  append(...els) { this.children.push(...els); }
  addEventListener(k, fn) { this.events[k] = fn; }
  fire(k) { return this.events[k](); }
  all(pred, out = []) { if (pred(this)) out.push(this); this.children.forEach((c) => c.all?.(pred, out)); return out; }
  byClass(cls) { return this.all((e) => e.className.split(" ").includes(cls)); }
}
require("./common/readonly_guard.cjs").guardReadonly(El);

// tauri: undefined 면 __TAURI__ 없음. invoke(cmd,args) 대역과 event.listen 대역을 준다.
function boot({ tauri = true, rpc = {}, embedded } = {}) {
  const calls = [], handlers = {};
  const root = new El("html");
  root.style = { setProperty: (k, v) => root.styles.set(k, v), removeProperty: (k) => root.styles.delete(k) };
  const window = {};
  if (embedded !== undefined) window.padHost = { embedded };
  if (tauri) {
    window.__TAURI__ = {
      core: { invoke: async (cmd, args) => { calls.push(JSON.parse(JSON.stringify({ cmd, args: args ?? null }))); const r = rpc[cmd]; if (!r) return null; const v = r(args); if (v instanceof Error) throw v; return v; } },
      event: { listen: (name, fn) => { handlers[name] = fn; return Promise.resolve(() => {}); } },
    };
  }
  vm.runInNewContext(source, { window, document: { documentElement: root, createElement: (t) => new El(t) }, encodeURIComponent, String });
  return { root, api: window.padAppColor, calls, handlers };
}
const vars = (app) => Object.fromEntries(app.root.styles);

test("명령이 없으면(브라우저 시험) 아무것도 덮지 않고 줄도 없다", async () => {
  const app = boot({ tauri: false });
  await app.api.loaded;
  assert.equal(app.root.styles.size, 0);
  assert.equal(app.api.row(), null);
});

test("명령이 값을 안 주면(null) 기본 모양 그대로, 명령이 실패해도 뜬다", async () => {
  const none = boot();
  await none.api.loaded;
  assert.deepEqual(none.calls.map((c) => c.cmd), ["app_colors"]);
  assert.equal(none.root.styles.size, 0);
  assert.equal(none.api.row(), null, "색을 못 받았으면 설정 줄을 안 보인다");
  const bad = boot({ rpc: { app_colors: () => new Error("색 파일 자리를 알 수 없습니다") } });
  await bad.api.loaded;
  assert.equal(bad.root.styles.size, 0);
});

test("바꾼 색이면 acc-hi·mid·lo 와 큰 도형(data URI)만 덮고 링크 색 등 다른 변수는 건드리지 않는다", async () => {
  const app = boot({ rpc: { app_colors: () => PINK } });
  await app.api.loaded;
  const v = vars(app);
  assert.deepEqual(Object.keys(v).sort(), ["--acc-hi", "--acc-lo", "--acc-mid", "--ghost-img"]);
  assert.equal(v["--acc-hi"], "#ff91b0"); assert.equal(v["--acc-mid"], "#ff5c8a"); assert.equal(v["--acc-lo"], "#d14b71");
  const m = /^url\("data:image\/svg\+xml,([^"]*)"\)$/.exec(v["--ghost-img"]);
  assert.ok(m, v["--ghost-img"]);
  assert.equal(decodeURIComponent(m[1]), PINK.svg);
  assert.ok(!/[<>"#]/.test(m[1]), "data URI 안에 날 글자(< > \" #)가 없다");
});

test("기본색 값이 오면 덮은 것을 걷어 deep.css 의 기본 모양으로 돌아간다 · 초점 때 Rust 가 보낸 이벤트도 같은 길", async () => {
  const app = boot({ rpc: { app_colors: () => PINK } });
  await app.api.loaded;
  assert.equal(app.root.styles.size, 4);
  app.handlers["app-colors-changed"]({ payload: DEFAULT });
  assert.equal(app.root.styles.size, 0);
  app.handlers["app-colors-changed"]({ payload: PINK });
  assert.equal(app.root.styles.get("--acc-mid"), "#ff5c8a");
  app.handlers["app-colors-changed"]({ payload: null });
  assert.equal(app.root.styles.get("--acc-mid"), "#ff5c8a", "이상한 값은 무시");
});

test("대표색 줄: 견본 여덟(앱 기본 다섯 + 분홍·노랑·초록) + 직접 고르기 + 기본값, 고르면 app_color_set 하나를 부르고 받은 값을 반영한다", async () => {
  const app = boot({ rpc: { app_colors: () => DEFAULT, app_color_set: ({ hex }) => (hex === null ? DEFAULT : { ...PINK, b: hex }) } });
  await app.api.loaded;
  const el = app.api.row();
  const sw = el.byClass("ac-sw");
  assert.deepEqual(sw.map((b) => b.getAttribute("data-hex")), ["#2f86ff", "#ff8f2e", "#1fbfa6", "#9b5cff", "#a7b0bd", "#ff5c8a", "#f2c230", "#5ad15a"]);
  assert.ok(sw.every((b) => b.styles.get("background") === b.getAttribute("data-hex") && b.getAttribute("type") === "button"));
  const reset = el.byClass("ac-reset")[0], picker = el.byClass("ac-pick")[0];
  assert.equal(reset.textContent, "기본값"); assert.equal(reset.disabled, true, "기본색이면 기본값 단추는 꺼짐");
  assert.equal(picker.getAttribute("type"), "color");
  await sw[5].fire("click");
  assert.deepEqual(app.calls.filter((c) => c.cmd === "app_color_set"), [{ cmd: "app_color_set", args: { hex: "#ff5c8a" } }]);
  assert.equal(app.root.styles.get("--acc-mid"), "#ff5c8a", "고르면 바로 화면에 반영");
  assert.equal(sw[5].getAttribute("aria-pressed"), "true"); assert.equal(sw[0].getAttribute("aria-pressed"), "false");
  assert.equal(reset.disabled, false);
  picker.value = "#12ab9c"; await picker.fire("change");
  assert.equal(app.calls.at(-1).args.hex, "#12ab9c");
  await reset.fire("click");
  assert.deepEqual(app.calls.at(-1), { cmd: "app_color_set", args: { hex: null } });
  assert.equal(app.root.styles.size, 0, "기본값 = 덮은 것을 걷음");
  assert.equal(reset.disabled, true);
});

test("어두운 색 거절: 오류 글을 줄 아래에 보이고 화면은 그대로다", async () => {
  const app = boot({ rpc: { app_colors: () => PINK, app_color_set: () => new Error("더 밝은 색을 골라 주세요") } });
  await app.api.loaded;
  const el = app.api.row(), msg = el.byClass("ac-msg")[0];
  const picker = el.byClass("ac-pick")[0];
  picker.value = "#101010"; await picker.fire("change");
  assert.equal(msg.textContent, "더 밝은 색을 골라 주세요");
  assert.equal(app.root.styles.get("--acc-mid"), "#ff5c8a", "저장 못 했으니 그대로");
  assert.equal(picker.value, "#ff5c8a", "고르개도 되돌린다");
  await el.byClass("ac-sw")[2].fire("click");
  assert.equal(msg.textContent, "더 밝은 색을 골라 주세요", "다시 시도하면 글을 지우고 새 결과를 보인다(여기서는 같은 오류)");
});

test("R0662 테마 붙이고 떼는 곳은 theme() 하나: light 면 뿌리에 data-theme=light, 그 밖(없음·dark·모르는 값)은 속성을 뗀다", async () => {
  const app = boot({ tauri: false });
  await app.api.loaded;
  app.api.theme("light");
  assert.equal(app.root.getAttribute("data-theme"), "light");
  app.api.theme("dark");
  assert.equal(app.root.getAttribute("data-theme"), null, "어둡게는 속성이 없는 것과 같다");
  app.api.theme("light"); app.api.theme();
  assert.equal(app.root.getAttribute("data-theme"), null);
  app.api.theme("light"); app.api.theme("sepia");
  assert.equal(app.root.getAttribute("data-theme"), null, "모르는 값은 어둡게");
});

test("R0662 답에 theme 이 있으면 apply 가 theme() 로 붙이고 뗀다 · 밝게+바꾼 색이면 --acc-ink 를 ink 로 덮고 어둡게·기본색이면 걷는다", async () => {
  const app = boot({ rpc: { app_colors: () => LIGHT(PINK) } });
  await app.api.loaded;
  assert.equal(app.root.getAttribute("data-theme"), "light");
  assert.equal(app.root.styles.get("--acc-ink"), "#802e45");
  app.handlers["app-colors-changed"]({ payload: PINK });
  assert.equal(app.root.getAttribute("data-theme"), null, "어둡게 답이면 뗀다");
  assert.equal(app.root.styles.has("--acc-ink"), false, "어둡게의 --acc-ink 는 deep.css 몫");
  assert.deepEqual(Object.keys(vars(app)).sort(), ["--acc-hi", "--acc-lo", "--acc-mid", "--ghost-img"]);
  app.handlers["app-colors-changed"]({ payload: LIGHT(DEFAULT) });
  assert.equal(app.root.getAttribute("data-theme"), "light");
  assert.equal(app.root.styles.size, 0, "밝게+기본색은 theme-light.css 값 그대로(덮지 않음)");
  app.handlers["app-colors-changed"]({ payload: { ...PINK, theme: undefined } });
  assert.equal(app.root.getAttribute("data-theme"), "light", "theme 이 없는 답은 테마를 건드리지 않는다");
});

test("R0662 브라우저만(Tauri 없음)이면 테마도 건드리지 않고 조용히 어둡게로 남는다", async () => {
  const app = boot({ tauri: false });
  await app.api.loaded;
  assert.equal(app.root.getAttribute("data-theme"), null);
  assert.equal(app.root.styles.size, 0);
  assert.equal(app.api.row(), null);
  assert.deepEqual(app.calls, []);
});

test("R0662 테마 줄: 대표색 줄 바로 위, 어둡게·밝게 둘, 지금 값이 눌림, 누르면 app_theme_set 하나로 바로 반영(저장 단추 없음)", async () => {
  const app = boot({ rpc: { app_colors: () => PINK, app_theme_set: ({ theme }) => ({ ...PINK, theme }) } });
  await app.api.loaded;
  const el = app.api.row();
  const lines = el.children.filter((c) => c.className.includes("ac-line"));
  assert.deepEqual(lines.map((l) => l.children[0].textContent), ["테마", "대표색"], "테마 줄이 대표색 줄 바로 위");
  const opts = el.byClass("ac-theme-opt");
  assert.deepEqual(opts.map((b) => [b.textContent, b.getAttribute("data-theme-value"), b.getAttribute("type")]), [["어둡게", "dark", "button"], ["밝게", "light", "button"]]);
  assert.deepEqual(opts.map((b) => b.getAttribute("aria-pressed")), ["true", "false"]);
  await opts[1].fire("click");
  assert.deepEqual(app.calls.filter((c) => c.cmd === "app_theme_set"), [{ cmd: "app_theme_set", args: { theme: "light" } }]);
  assert.equal(app.root.getAttribute("data-theme"), "light", "누르면 바로 반영");
  assert.equal(app.root.styles.get("--acc-ink"), "#802e45");
  assert.deepEqual(opts.map((b) => b.getAttribute("aria-pressed")), ["false", "true"]);
  await opts[0].fire("click");
  assert.equal(app.root.getAttribute("data-theme"), null);
  assert.deepEqual(opts.map((b) => b.getAttribute("aria-pressed")), ["true", "false"]);
  assert.equal(el.byClass("ac-theme-opt").length, 2);
});

test("R0662 테마 쓰기가 실패하면 대표색 줄과 같은 자리(ac-msg)에 글을 보이고 화면·눌림은 그대로다", async () => {
  const app = boot({ rpc: { app_colors: () => PINK, app_theme_set: () => new Error("색 파일을 쓰지 못했습니다: 접근 거부") } });
  await app.api.loaded;
  const el = app.api.row(), msg = el.byClass("ac-msg");
  assert.equal(msg.length, 1, "오류 글 자리는 하나");
  await el.byClass("ac-theme-opt")[1].fire("click");
  assert.equal(msg[0].textContent, "색 파일을 쓰지 못했습니다: 접근 거부");
  assert.equal(app.root.getAttribute("data-theme"), null);
  assert.deepEqual(el.byClass("ac-theme-opt").map((b) => b.getAttribute("aria-pressed")), ["true", "false"]);
});

test("R0662 바깥(런처·다른 창)에서 테마가 바뀌어 초점 때 이벤트가 오면 열려 있는 줄의 눌림도 따라온다", async () => {
  const app = boot({ rpc: { app_colors: () => PINK } });
  await app.api.loaded;
  const el = app.api.row(), opts = el.byClass("ac-theme-opt");
  app.handlers["app-colors-changed"]({ payload: LIGHT(PINK) });
  assert.equal(app.root.getAttribute("data-theme"), "light");
  assert.deepEqual(opts.map((b) => b.getAttribute("aria-pressed")), ["false", "true"]);
  app.handlers["app-colors-changed"]({ payload: PINK });
  assert.equal(app.root.getAttribute("data-theme"), null);
  assert.deepEqual(opts.map((b) => b.getAttribute("aria-pressed")), ["true", "false"]);
});

test("R0662 견본은 Rust 가 준 swatches 로만 그린다(화면에 색 목록·거절 문구를 두지 않는다)", async () => {
  assert.ok(!/#2f86ff|#5ad15a|더 밝은 색/.test(source), "appcolor.js 에 견본 hex·거절 문구가 없다");
  const app = boot({ rpc: { app_colors: () => ({ ...PINK, swatches: [{ name: "하나", hex: "#123456" }] }) } });
  await app.api.loaded;
  assert.deepEqual(app.api.row().byClass("ac-sw").map((b) => b.getAttribute("data-hex")), ["#123456"]);
});

test("R0662 창 바탕: tauri.conf.json 은 창에 바탕색(backgroundColor)을 박지 않는다(투명 창 + 문서 --bg) — 밝게에서 어두운 조각·번쩍임이 없다", () => {
  const conf = JSON.parse(fs.readFileSync(path.join(__dirname, "../../pad-desktop/tauri.conf.json"), "utf8"));
  for (const w of conf.app.windows) assert.ok(!("backgroundColor" in w) && !("windowEffects" in w), `창 ${w.label} 에 박힌 바탕색이 있다`);
  const main = fs.readFileSync(path.join(__dirname, "../../pad-desktop/src/main.rs"), "utf8");
  assert.ok(!/set_background_color|background_color\(/.test(main), "Rust 가 창 바탕색을 박지 않는다");
});

test("1회차 listen: 색·테마가 반영될 때마다 듣개가 새 값을 받고, 떼는 함수를 부르면 더는 안 받는다(md-scene 색 캐시를 비우는 길)", async () => {
  const app = boot({ rpc: { app_colors: () => PINK } });
  await app.api.loaded;
  const seen = [];
  const off = app.api.listen((v) => seen.push([v.b, v.theme, app.root.styles.get("--acc-mid") ?? null]));
  app.handlers["app-colors-changed"]({ payload: LIGHT(PINK) });
  assert.deepEqual(seen, [["#ff5c8a", "light", "#ff5c8a"]], "반영(변수 덮기)이 끝난 뒤에 불린다");
  app.api.apply(DEFAULT);
  assert.equal(seen.length, 2);
  assert.equal(seen[1][2], null, "기본색이면 덮은 변수를 걷은 뒤에 불린다");
  off();
  app.api.apply(PINK);
  assert.equal(seen.length, 2, "뗀 듣개는 부르지 않는다");
});

test("대표색 줄 설명: 탭 안(padHost.embedded)이면 은퇴한 ErgoLauncher 를 말하지 않고, 단독판은 그대로(R0746 가1)", async () => {
  const noteOf = async (embedded) => {
    const app = boot({ embedded, rpc: { app_colors: () => DEFAULT } });
    await app.api.loaded;
    return app.api.row().byClass("bg-note").at(-1).textContent;
  };
  const tab = await noteOf(true), solo = await noteOf(false);
  assert.ok(!/ErgoLauncher/.test(tab) && /노트·허브/.test(tab) && /계산서 속 색/.test(tab), tab);
  assert.ok(/ErgoLauncher/.test(solo) && /계산서 속 색/.test(solo), solo);
});
