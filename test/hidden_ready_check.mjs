// 숨은 창(`--tray`)에서 만든 웹뷰는 그림 틀(rAF)이 안 돌아도 '준비'를 알리고, 보이는 창은 지금처럼 그림 틀을 기다린다(R0758, shell/src/page_init.js).
//   node test/hidden_ready_check.mjs
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const src = fs.readFileSync(new URL("../shell/src/page_init.js", import.meta.url), "utf8");

/** 시작 스크립트를 돌리고 load 를 낸 뒤 보고된 종류를 돌려준다. `frames` 가 거짓이면 rAF 가 안 도는 화면 */
async function reports(hidden, frames) {
  const js = Object.entries({ ID: "bar", READY: "null", LOOK: "{theme:'dark',vars:{}}", MAX: "false", FRAME: "null", CELLR: "8", HIDDEN: String(hidden) })
    .reduce((s, [k, v]) => s.replaceAll(`= __ERGO_${k}__;`, `= ${v};`).replace(`"__ERGO_${k}__"`, `"${v}"`), src);
  const kinds = [], loads = [];
  const window = { __TAURI_INTERNALS__: { invoke: (_, a) => { kinds.push(a.kind); return Promise.resolve(); } } };
  const document = { documentElement: { dataset: {}, style: { setProperty() {} } }, addEventListener() {}, querySelector: () => null };
  vm.runInNewContext(js, {
    window, document, setTimeout, innerWidth: 800, innerHeight: 600,
    addEventListener: (name, fn) => { if (name === "load") loads.push(fn); },
    requestAnimationFrame: (fn) => { if (frames) setTimeout(fn, 0); },
  });
  loads.forEach((fn) => fn());
  await new Promise((r) => setTimeout(r, 50));
  return kinds.filter((k) => k === "ready");
}

assert.deepEqual(await reports(true, false), ["ready"], "숨은 창: 그림 틀 없이도 알린다");
assert.deepEqual(await reports(false, false), [], "보이는 창: 그림 틀이 오기 전에는 알리지 않는다");
assert.deepEqual(await reports(false, true), ["ready"], "보이는 창: 그림 틀 뒤에 알린다");
console.log("hidden_ready_check: 통과");
