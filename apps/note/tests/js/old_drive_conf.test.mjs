// 옛 Drive 설정(R0609에서 통로를 뺌)이 저장된 볼트가 새 판으로 올라왔을 때: 동기화 안 붙음 + 서버 등록 칸, 저장값은 읽기만 하고 안 바꾸며, 서버로 새로 등록할 때 덮인다.
// app.js 의 실제 함수 본문(syncConf·syncReady·restoreSync·renderSync)을 글로 잘라 가짜 S·가짜 DOM 으로 돌린다.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";

const app = readFileSync(new URL(web("app.js")), "utf8").replace(/\r\n/g, "\n");
const cut = (from, to) => srcCut(app, from, to);
const fn = (name) => srcFn(app, name);
const SRC = cut("async function syncConf", "async function startSync") + fn("syncRulesBlock") + cut("const FILTER_LABELS", "async function renderSync") + fn("renderSync") + fn("forgetButton");

const OLD_CONF = { mode: "gdrive", format: "obj", deviceName: "옛 PC", account: "a@example.invalid", auto: true, folder: "f1" };
const OLD_STATES = { "sync/V:gstate": { cursor: 3, files: {} }, "sync/V:gobjstate": { cursor: 9, files: { "a.md": { rev: "r" } } } };

function setup() {
  const store = new Map([["sync/V:conf", structuredClone(OLD_CONF)], ["keys/V", { enc: 1 }], ...Object.entries(structuredClone(OLD_STATES))]);
  const snapshot = () => structuredClone([...store]);
  const writes = [], startCalls = [];
  const V = { id: "V", closed: false, key: (k) => "V:" + k };
  const S = { v: V, sync: null, syncing: null, keys: null };
  const el = (tag, attrs, ...kids) => { const n = { tag, attrs: attrs || {}, kids: kids.flat().filter(Boolean), value: attrs?.value ?? "",
    append(...k) { n.kids.push(...k.flat().filter(Boolean)); }, replaceChildren(...k) { n.kids = k.flat().filter(Boolean); }, addEventListener() {} }; return n; };
  const find = (n, label) => (n && typeof n === "object" ? (n.kids.includes(label) ? n : n.kids.map((k) => find(k, label)).find(Boolean)) : null);
  const side = el("div");
  class Api { static async pair() { return { device_key: "새키", device_id: "d1", name: "새 이름" }; } async getVaultHeader() { return { v: 1 }; } }
  const e = new Function("c", `with(c){${SRC};return {syncReady, renderSync}}`)(new Proxy({
    S, designerSyncOn: () => false, // 디자이너 안(R0739 4c)이 아닌 단독판 흐름을 본다
    h: el, icon: () => null, paneHead: (t, b) => el("div", {}, t, b), sideEl: side, location: { origin: "http://x" }, guessDeviceName: () => "pc", syncLogDialog() {}, SyncApi: Api,
    kvGet: async (st, k) => structuredClone(store.get(st + "/" + k) ?? null),
    kvSet: async (st, k, v) => { writes.push("set " + st + "/" + k); store.set(st + "/" + k, structuredClone(v)); },
    kvDel: async (st, k) => { writes.push("del " + st + "/" + k); store.delete(st + "/" + k); },
    toast() {}, dialog: async () => false, confirmDanger: async () => false, startSync: async () => { startCalls.push(1); },
    openVaultHeader: async () => ({}), createVaultHeader: async () => ({}), WrongPasswordError: class extends Error {}, updateStatus() {}, showSide() {}, phoneUi: () => false,
  }, { has: (t, k) => typeof k === "string" && (k in t || !(k in globalThis)), get: (t, k) => { if (k === Symbol.unscopables) return undefined; if (k in t) return t[k]; throw new Error("시험 환경에 없는 이름: " + String(k)); } }));
  return { store, snapshot, writes, startCalls, S, e, side, find };
}

test("옛 Drive 설정이 남은 볼트: 동기화 안 붙음으로 보이고 서버 등록 칸이 뜨며 저장값·로컬은 안 바뀐다", async () => {
  const t = setup();
  assert.equal(t.e.syncReady(OLD_CONF), false, "옛 설정은 동기화 준비로 안 봄");
  const before = t.snapshot();
  await t.e.renderSync();
  assert.ok(t.find(t.side, "기기 등록"), "서버 등록 단추가 떠야 함");
  assert.ok(!t.find(t.side, "볼트 열기") && !t.find(t.side, "지금 동기화"), "동기화가 붙은 화면이면 안 됨");
  assert.equal(t.S.sync, null);
  assert.deepEqual(t.writes, [], "화면을 그리며 저장값을 쓰거나 지우지 않음");
  assert.deepEqual(t.snapshot(), before, "conf·gstate·gobjstate 그대로");
});

test("옛 Drive 설정이 남은 볼트: 앱을 다시 켜도(restoreSync) 동기화를 시작하지 않는다", async () => {
  const t = setup();
  const src = cut("async function syncConf", "async function startSync");
  const e = new Function("c", `with(c){${src};return {restoreSync}}`)({
    S: t.S, designerSyncOn: () => false, kvGet: async (st, k) => structuredClone(t.store.get(st + "/" + k) ?? null), kvDel() {}, toast() {}, startSync: async () => { t.startCalls.push(1); },
  });
  await e.restoreSync();
  assert.deepEqual(t.startCalls, []);
});

test("옛 Drive 설정이 남은 볼트: 서버로 새로 등록하면 conf 가 덮이고(옛 mode·계정 없음) 옛 상태 키는 읽지도 지우지도 않는다", async () => {
  const t = setup();
  await t.e.renderSync();
  const btn = t.find(t.side, "기기 등록");
  const inputs = []; (function walk(n) { if (n && typeof n === "object") { if (n.tag === "input") inputs.push(n); n.kids.forEach(walk); } })(t.side);
  assert.equal(inputs[1].value, "옛 PC", "기기 이름 칸은 옛 설정 이름을 기본으로");
  inputs[0].value = "https://서버.test:8765/"; inputs[2].value = "123456";
  await btn.attrs.on.click();
  const conf = t.store.get("sync/V:conf");
  assert.equal(conf.deviceKey, "새키");
  assert.equal(conf.server, "https://서버.test:8765");
  assert.ok(!("mode" in conf) && !("format" in conf) && !("account" in conf) && !("folder" in conf), JSON.stringify(conf));
  assert.deepEqual(t.writes, ["set sync/V:conf"]);
  for (const k of Object.keys(OLD_STATES)) assert.deepEqual(t.store.get(k), OLD_STATES[k], k + " 건드리지 않음");
  for (let i = 0; i < 5; i++) await new Promise(setImmediate); // 클릭 처리기는 renderSync 를 기다리지 않는다
  assert.ok(t.find(t.side, "볼트 열기"), "등록 뒤에는 볼트 암호 칸");
});

await run();
