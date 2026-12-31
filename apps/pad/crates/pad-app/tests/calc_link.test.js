// 계산기 화면과 앱이 주고받는 길(web/calc/link.js, R0768): 짝 맞추기 · 모르는 요청 · 시간 제한 · 한도 · 망가진 메시지.
// 실행: node --test crates/pad-app/tests/calc_link.test.js
const test = require("node:test");
const assert = require("node:assert/strict");
const L = require("../web/calc/link.js");

/** 서로 이어진 가짜 포트 둘(메시지는 다음 마이크로태스크에). */
function pair() {
  const a = { onmessage: null }, b = { onmessage: null };
  const wire = (from, to) => { from.postMessage = (data) => queueMicrotask(() => to.onmessage?.({ data })); };
  wire(a, b);
  wire(b, a);
  return [a, b];
}
function links(handlers = {}, more = {}) {
  const [a, b] = pair();
  return { app: L.createLink(a, { handlers, ...more }), screen: L.createLink(b), a, b };
}
const code = (p) => p.then(() => "됨", (e) => e.code);
const settle = () => new Promise((ok) => setImmediate(ok));

test("앱이 여는 창구 표는 팩을 받는 쪽(Rust screen_decl.rs)과 같다", () => {
  const rust = require("node:fs").readFileSync(require("node:path").join(__dirname, "../../pad-sel/src/screen_decl.rs"), "utf8");
  const body = /pub const APP_PORTS[^=]*= &\[([\s\S]*?)\n\];/.exec(rust)[1];
  const ports = Object.fromEntries([...body.matchAll(/\("([^"]+)", &\[([^\]]*)\]\)/g)].map(([, name, list]) => [name, [...list.matchAll(/"([^"]+)"/g)].map((m) => m[1])]));
  assert.deepEqual(ports, Object.fromEntries(Object.entries(L.APP_PORTS).map(([k, v]) => [k, [...v]])));
});

test("부탁마다 제 답이 온다 — 순서가 뒤바뀌어도", async () => {
  const held = [];
  const { screen } = links({ "calc.run": ({ n }) => new Promise((ok) => held.push(() => ok({ n: n * 2 }))) });
  const first = screen.ask("calc.run", { n: 1 }), second = screen.ask("calc.run", { n: 2 });
  await settle();
  held.reverse().forEach((f) => f());
  assert.deepEqual(await Promise.all([first, second]), [{ n: 2 }, { n: 4 }]);
});

test("모르는 요청은 버리지 않고 unknown 으로 답한다 — 물려받은 이름(toString)도", async () => {
  const { screen } = links();
  assert.equal(await code(screen.ask("calc.later")), "unknown");
  assert.equal(await code(screen.ask("toString")), "unknown");
});

test("처리하다 난 오류는 까닭과 함께 오고, 약속한 code 는 그대로 온다", async () => {
  const { screen } = links({ a: () => { throw new Error("까닭 글"); }, b: async () => { throw new L.LinkError("no_calc", "팩이 바뀜"); }, c: () => { throw Object.assign(new Error("x"), { code: "ENOENT" }); } });
  await assert.rejects(screen.ask("a"), (e) => e.code === "failed" && e.message === "까닭 글");
  await assert.rejects(screen.ask("b"), (e) => e.code === "no_calc" && e.message === "팩이 바뀜");
  assert.equal(await code(screen.ask("c")), "failed");
});

test("답이 없으면 시간 제한에 끝나고, 늦게 온 답은 다음 부탁과 섞이지 않는다", async () => {
  let late;
  const { screen } = links({ slow: () => new Promise((ok) => { late = ok; }), quick: () => ({ v: 1 }) });
  assert.equal(await code(screen.ask("slow", {}, 5)), "timeout");
  late({ v: 9 });
  assert.deepEqual(await screen.ask("quick"), { v: 1 });
});

test("너무 큰 것은 보내기 전에 막고, 답이 크면 too_big, 받은 것이 크면 알리고 버린다", async () => {
  const faults = [];
  const big = "가".repeat(L.MAX_MESSAGE / 3 + 1);
  const { screen, a } = links({ back: () => ({ big }) }, { onFault: (w) => faults.push(w) });
  assert.equal(await code(screen.ask("back", { big })), "too_big");
  assert.equal(await code(screen.ask("back")), "too_big");
  a.onmessage({ data: `"${big}"` });
  assert.deepEqual(faults, ["너무 큰 메시지"]);
});

test("약속을 어긴 메시지는 던지지 않고 알리기만 한다", () => {
  const faults = [];
  const { a } = links({}, { onFault: (w) => faults.push(w) });
  for (const data of [{ id: 1 }, "{", "null", "[]", '{"t":"x"}', '{"id":"1","t":"x"}']) a.onmessage({ data });
  assert.equal(faults.length, 6);
});

test("너무 잦은 부탁은 busy 이고 다음 1초에는 다시 된다", async () => {
  let t = 0;
  const { screen } = links({ x: () => ({}) }, { now: () => t });
  const got = await Promise.all(Array.from({ length: L.MAX_PER_SECOND + 5 }, () => code(screen.ask("x"))));
  assert.equal(got.filter((c) => c === "됨").length, L.MAX_PER_SECOND);
  assert.equal(got.filter((c) => c === "busy").length, 5);
  t = 1000;
  assert.equal(await code(screen.ask("x")), "됨");
});

test("regression: 잦은 계산이 내용 바뀜을 밀어내지 않는다 — 요청 이름마다 따로 센다", async () => {
  const { screen } = links({ x: () => ({}), y: () => ({}) }, { now: () => 0 });
  await Promise.all(Array.from({ length: L.MAX_PER_SECOND + 1 }, () => code(screen.ask("x"))));
  assert.equal(await code(screen.ask("y")), "됨");
});

test("한도를 5초 내리 넘기면 한 번 알리고, 쉬어 가면 다시 센다", async () => {
  let t = 0, floods = 0;
  const { screen } = links({ x: () => ({}) }, { now: () => t, onFlood: () => { floods += 1; } });
  const burst = () => Promise.all(Array.from({ length: L.MAX_PER_SECOND + 1 }, () => code(screen.ask("x"))));
  for (const s of [0, 1, 2, 3, 5, 6, 7, 8]) { t = s * 1000; await burst(); }
  assert.equal(floods, 0);
  for (const s of [9, 10]) { t = s * 1000; await burst(); }
  assert.equal(floods, 1);
});

test("닫으면 기다리던 부탁이 closed 로 끝나고 그 뒤 메시지를 듣지 않는다", async () => {
  let served = 0;
  const { app, screen } = links({ never: () => { served += 1; return new Promise(() => {}); } });
  const p = code(screen.ask("never"));
  await settle();
  screen.close();
  assert.equal(await p, "closed");
  assert.equal(await code(screen.ask("never")), "closed");
  app.close();
  assert.equal(served, 1);
});

test("팩이 적은 needs·wants 가운데 이 앱에 없는 것만 가려낸다", () => {
  assert.deepEqual(L.lacking(["state@1", "calc@1/calc.run"]), []);
  assert.deepEqual(L.lacking(["doc@2", "calc@1/calc.later", "constructor"]), ["doc@2", "calc@1/calc.later", "constructor"]);
  assert.deepEqual(L.lacking(undefined), []);
});
