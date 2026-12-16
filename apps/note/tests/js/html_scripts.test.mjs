// R0748 폰 결함 찾기 1회차: 폰 껍데기는 볼트 안 .html 의 스크립트를 처음부터 끈다(defaultOff) — 사용자가 켠 경로만 돈다. 평소(데스크톱)는 그대로.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const { htmlScripts } = await import(web("htmlscripts.js"));

test("평소: 켜짐이 기본, 사용자가 끄면 꺼짐", () => {
  const h = htmlScripts();
  assert.equal(h.isOn("a.html"), true);
  h.set("a.html", false);
  assert.equal(h.isOn("a.html"), false);
  h.set("a.html", true);
  assert.equal(h.isOn("a.html"), true);
});

test("defaultOff: 꺼짐이 기본, 사용자가 켠 경로만 켜짐", () => {
  const h = htmlScripts({ defaultOff: true });
  assert.equal(h.isOn("a.html"), false);
  assert.equal(h.why("a.html"), "default");
  h.set("a.html", true);
  assert.equal(h.isOn("a.html"), true);
  assert.equal(h.isOn("b.html"), false);
  h.set("a.html", false);
  assert.equal(h.isOn("a.html"), false);
});

test("defaultOff: 이름 바꾸기·지우기·볼트 바꾸기가 켠 기억을 따라간다", () => {
  const h = htmlScripts({ defaultOff: true });
  h.set("x/a.html", true);
  h.move("x/a.html", "x/b.html");
  assert.equal(h.isOn("x/a.html"), false);
  assert.equal(h.isOn("x/b.html"), true);
  h.forget("x");
  assert.equal(h.isOn("x/b.html"), false);
  h.set("c.html", true);
  h.clear();
  assert.equal(h.isOn("c.html"), false);
});

test("앱은 폰 껍데기가 알린 htmlScriptsOff 로 defaultOff 를 켜고, 껍데기 shim 이 그 값을 true 로 둔다", () => {
  const app = readFileSync(new URL(web("app.js")), "utf8");
  assert.match(app, /htmlScripts\(\{ defaultOff: window\.__ergo\?\.htmlScriptsOff === true \}\)/);
  const shim = readFileSync(new URL("../../../../shell/web/phone-ipc-shim.js", import.meta.url), "utf8");
  assert.match(shim, /htmlScriptsOff: true/);
});

await run();
