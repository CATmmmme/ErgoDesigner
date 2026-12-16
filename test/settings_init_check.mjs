// 노트·패드 탭 시작 스크립트(shell/src/settings_init.js, R0743)의 웹 쪽 단위 시험 — 가짜 localStorage·가짜 invoke 로 node 에서 돈다.
//   node test/settings_init_check.mjs
// 원칙(R0743 결함 찾기 2회차): 볼트가 원본, 첫 옮기기 한 번만 PC → 볼트 전체 복사, 그 뒤 PC → 볼트는 바뀐 칸만(칸별), 실패한 칸만 대기 목록에 남겨 다음 시작에 그 칸만 다시 보낸다.
// 본다: ① first(기록 없음): 볼트에 있는 칸은 볼트 값, 없는 칸은 지우지 않고 PC 값을 한 번 볼트로 ② 칸 쓰기·지우기는 그 칸만 볼트로 ③ first + 파일 없음·깨짐: PC 값 전부를 한 번 복사
// ④ hold(기록 있는데 파일 없음·깨짐·못 읽음): localStorage·볼트 모두 안 건드리고 바뀐 칸만 대기 목록에 쌓음(재현 late·1번) ⑤ 새로고침은 다시 채우지 않음
// ⑥ sync: 볼트에 없는 칸은 PC 에서도 지움(재현 reset) · 쓰기 실패는 그 칸만 대기 목록에 남아 다음에 그 칸만 다시 보냄, 다른 칸·null 통째 쓰기 없음(재현 pending) ⑦ 첫 복사가 실패하면 그 칸들만 대기
// ⑧ 부분 프레임·껍데기 밖·호출 실패에서도 화면이 안 죽음 ⑨ 값이 안 바뀐 setItem·없는 칸 removeItem 은 보내지 않음(3회차 1번).
import { readFileSync } from "node:fs";
import vm from "node:vm";
import assert from "node:assert/strict";

const src = readFileSync(new URL("../shell/src/settings_init.js", import.meta.url), "utf8");

class Storage {
  constructor() { this.m = new Map(); }
  getItem(k) { return this.m.has(k) ? this.m.get(k) : null; }
  setItem(k, v) { this.m.set(String(k), String(v)); }
  removeItem(k) { this.m.delete(String(k)); }
}

function page({ cfg, local = {}, session = {}, ergo = true, top = true, failInvoke = false, path = "/", ls = null }) {
  const localStorage = ls || new Storage(), sessionStorage = new Storage(); // ls: 같은 앱 켜짐에서 웹뷰만 새로 만들어질 때 남는 디스크 localStorage
  for (const [k, v] of Object.entries(local)) localStorage.setItem(k, v);
  for (const [k, v] of Object.entries(session)) sessionStorage.setItem(k, v);
  const calls = [];
  const window = { localStorage, sessionStorage };
  window.top = top ? window : {};
  if (ergo) window.__ergo = { invoke: async (cmd, args) => { calls.push([cmd, args]); if (failInvoke) throw new Error("거절"); return { status: "copied", values: {} }; } };
  vm.runInNewContext(src.replace("__ERGO_SETTINGS__", JSON.stringify(cfg)), { window, Object, Promise, String, location: { pathname: path } });
  return { window, localStorage, sessionStorage, calls };
}
const plain = (x) => JSON.parse(JSON.stringify(x)); // vm 안에서 만든 객체는 프로토타입이 달라 그냥 견주면 다르다고 나온다
const tick = () => new Promise((r) => setTimeout(r, 5));
const NOTE = ["odyssey.card", "odyssey.rawEdit"];
let n = 0;
const ok = (name) => { n += 1; console.log("ok", name); };

const PEND = (a) => "__ergoSettingsPending:" + a;
const pend = (p, area = "note") => { const v = p.localStorage.getItem(PEND(area)); return v === null ? null : JSON.parse(v); };

// ① first(기록 없음) + 파일 읽힘: 볼트에 있는 칸은 볼트 값, 없는 칸은 지우지 않고 이 PC 값을 볼트로 한 번 보낸다, 이 PC 칸은 그대로
{
  const p = page({ cfg: { area: "note", keys: NOTE, file: "ok", mode: "first", values: { "odyssey.card": "44" } }, local: { "odyssey.card": "10", "odyssey.rawEdit": "1", "odyssey.lastVault": "idb-1" } });
  assert.equal(p.localStorage.getItem("odyssey.card"), "44");
  assert.equal(p.localStorage.getItem("odyssey.rawEdit"), "1", "첫 옮기기에서는 볼트에 없는 칸을 지우지 않는다");
  assert.equal(p.localStorage.getItem("odyssey.lastVault"), "idb-1");
  await tick();
  assert.deepEqual(plain(p.calls), [["ergo_settings_import", { area: "note", values: { "odyssey.rawEdit": "1" } }]], "볼트에 없는 칸만 한 번 복사");
  ok("first: hydrate from vault, keep and copy once the keys the vault lacks");
  // ② 칸 쓰기·지우기는 그 칸만 볼트로, 다른 칸은 안 감
  p.calls.length = 0;
  p.localStorage.setItem("odyssey.card", "50");
  p.localStorage.setItem("odyssey.lastVault", "idb-2");
  p.localStorage.removeItem("odyssey.rawEdit");
  p.localStorage.removeItem("odyssey.lastVault");
  await tick();
  assert.deepEqual(plain(p.calls), [
    ["ergo_settings_set", { area: "note", key: "odyssey.card", value: "50" }],
    ["ergo_settings_set", { area: "note", key: "odyssey.rawEdit", value: null }],
  ]);
  assert.equal(p.localStorage.getItem("odyssey.card"), "50");
  assert.equal(p.localStorage.getItem("odyssey.lastVault"), null);
  assert.equal(pend(p), null, "다 보냈으면 대기 목록은 없다");
  ok("write-through only the changed known keys");
}
// ③ first + 파일이 없거나 깨졌다: localStorage 는 그대로, 지금 값(목록에 있는 것만) 전부를 한 번 복사하고 그 뒤 쓰기가 간다
for (const file of ["missing", "broken"]) {
  const p = page({ cfg: { area: "pad", keys: ["odyssey.pad.card", "padWbDock"], file, mode: "first", values: {} }, local: { "odyssey.pad.card": "20", "odyssey.lastVault": "x" } });
  p.localStorage.setItem("padWbDock", "1");
  await tick();
  assert.equal(p.localStorage.getItem("odyssey.pad.card"), "20", "지우지 않는다");
  assert.deepEqual(p.calls.map((c) => c[0]), ["ergo_settings_import", "ergo_settings_set"], "첫 복사가 칸 쓰기보다 앞선다");
  assert.deepEqual(plain(p.calls[0][1]), { area: "pad", values: { "odyssey.pad.card": "20" } });
  ok(`first + ${file} file: copy this PC once, keep localStorage`);
}
// ④ hold — 못 읽음(모른다)·기록은 있는데 파일이 없음(late)·깨짐: localStorage 도 볼트도 안 건드리고, 바뀐 칸만 대기 목록에 쌓는다(볼트로는 아무것도 안 감)
for (const file of ["unreadable", "missing", "broken"]) {
  const p = page({ cfg: { area: "note", keys: ["odyssey.card", "odyssey.rawEdit", "ergo.ink.tool"], file, mode: "hold", values: {} }, local: { "odyssey.card": "44", "odyssey.rawEdit": "1", "ergo.ink.tool": "{\"pen\":\"brush\"}" } });
  assert.deepEqual([p.localStorage.getItem("odyssey.card"), p.localStorage.getItem("odyssey.rawEdit"), p.localStorage.getItem("ergo.ink.tool")], ["44", "1", "{\"pen\":\"brush\"}"], "지우지 않는다");
  p.localStorage.setItem("odyssey.card", "30");
  p.localStorage.removeItem("odyssey.rawEdit");
  await tick();
  assert.equal(p.localStorage.getItem("odyssey.card"), "30");
  assert.equal(p.localStorage.getItem("odyssey.rawEdit"), null);
  assert.deepEqual(plain(p.calls), [], "hold 인 동안은 볼트로 아무것도 보내지 않는다(파일을 새로 만들지 않는다)");
  assert.deepEqual(pend(p), { "odyssey.card": "30", "odyssey.rawEdit": null }, "바뀐 칸만 대기 목록에");
  ok(`hold (${file}): touch nothing, queue only the changed cells`);
}
// ⑤ 새로고침(표식 있음): 다시 채우지 않는다 — 그동안 쓴 값을 옛 스냅샷으로 덮지 않게
{
  const p = page({ cfg: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: { "odyssey.card": "1" } }, local: { "odyssey.card": "77" }, session: { "__ergoSettings:note": "1" } });
  assert.equal(p.localStorage.getItem("odyssey.card"), "77");
  p.localStorage.setItem("odyssey.card", "78");
  await tick();
  assert.equal(p.calls.length, 1);
  ok("reload keeps the live value");
}
// ⑥-a sync: 볼트에 없는 칸은 이 PC 에서도 지운다(재현 reset — 다른 PC 의 '기본값'이 퍼진다), 볼트에 있는 칸은 볼트 값, 아무것도 볼트로 보내지 않는다
{
  const p = page({ cfg: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: { "odyssey.rawEdit": "1" } }, local: { "odyssey.card": "30", "odyssey.rawEdit": "0", "odyssey.lastVault": "idb-1" } });
  assert.equal(p.localStorage.getItem("odyssey.card"), null, "볼트에 없는 칸은 PC 에서도 지운다");
  assert.equal(p.localStorage.getItem("odyssey.rawEdit"), "1");
  assert.equal(p.localStorage.getItem("odyssey.lastVault"), "idb-1", "이 PC 칸은 건드리지 않는다");
  await tick();
  assert.deepEqual(plain(p.calls), [], "볼트에 없는 칸을 PC 값으로 채워 보내지 않는다(결함 2)");
  ok("sync: a key the vault lacks is removed here too, nothing is sent back");
}
// ⑥-b 쓰기 실패 → 그 칸만 대기 목록, 다음 시작에 볼트를 읽은 값이 아니라 대기 값이 먼저·그 칸만 다시 보냄(재현 pending — 다른 PC 가 쓴 새 값을 덮거나 지우지 않는다)
{
  const a = page({ cfg: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: { "odyssey.card": "30", "odyssey.rawEdit": "1" } }, local: { "odyssey.card": "30", "odyssey.rawEdit": "1" }, failInvoke: true });
  a.localStorage.setItem("odyssey.card", "40");
  await tick();
  assert.deepEqual(pend(a), { "odyssey.card": "40" }, "실패한 칸만 대기");
  // 그 사이 다른 PC 가 볼트의 카드 값을 55·rawEdit 을 지움·exportPaper 를 a4 로 바꿨다. 이 PC 다음 시작:
  const vault = { "odyssey.card": "55", "odyssey.exportPaper": "a4" };
  const b = page({ cfg: { area: "note", keys: ["odyssey.card", "odyssey.rawEdit", "odyssey.exportPaper"], file: "ok", mode: "sync", values: vault }, local: Object.fromEntries(a.localStorage.m) });
  assert.equal(b.localStorage.getItem("odyssey.card"), "40", "대기 칸은 대기 값이 먼저(볼트 55 로 되돌아가지 않는다)");
  assert.equal(b.localStorage.getItem("odyssey.exportPaper"), "a4", "다른 칸은 볼트 값을 따른다");
  assert.equal(b.localStorage.getItem("odyssey.rawEdit"), null, "볼트에 없는 칸은 지워진다");
  await tick();
  assert.deepEqual(plain(b.calls), [["ergo_settings_set", { area: "note", key: "odyssey.card", value: "40" }]], "대기 칸 하나만 다시 보낸다 — 통째 쓰기·null 쓰기 없음");
  assert.equal(pend(b), null, "보내기가 성공하면 그 칸의 대기를 지운다");
  // 다시 보내기도 실패하면 그 칸은 대기에 남는다
  const c = page({ cfg: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: vault }, local: Object.fromEntries(a.localStorage.m), failInvoke: true });
  await tick();
  assert.deepEqual(pend(c), { "odyssey.card": "40" });
  ok("failed write queues only that cell; next start resends only that cell and keeps the other PC's values");
}
// ⑥-c 지운 칸(null)이 대기 목록에 있어도 그 칸만 다시 보내고, 볼트 값이 PC 로 되살아나지 않는다
{
  const p = page({ cfg: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: { "odyssey.card": "30", "odyssey.rawEdit": "1" } }, local: { "odyssey.rawEdit": "1", [PEND("note")]: JSON.stringify({ "odyssey.card": null }) } });
  assert.equal(p.localStorage.getItem("odyssey.card"), null, "대기 중인 지우기를 볼트 값으로 되살리지 않는다");
  await tick();
  assert.deepEqual(plain(p.calls), [["ergo_settings_set", { area: "note", key: "odyssey.card", value: null }]]);
  assert.equal(pend(p), null);
  ok("a queued removal wins over the vault value and is resent as that cell only");
}
// ⑦ 첫 복사가 실패하면 그 칸들만 대기 목록에 둔다 — 다음 시작에 칸별로 다시 보낸다
{
  const a = page({ cfg: { area: "note", keys: NOTE, file: "missing", mode: "first", values: {} }, local: { "odyssey.card": "30", "odyssey.rawEdit": "1" }, failInvoke: true });
  await tick();
  assert.deepEqual(pend(a), { "odyssey.card": "30", "odyssey.rawEdit": "1" });
  ok("failed first copy leaves exactly those cells in the queue");
}
// ⑨ 값이 안 바뀐 setItem·없는 칸의 removeItem 은 '바뀐 칸'이 아니다 — 보내지도 대기에 쌓지도 않는다(3회차 1번: 켜 둔 PC 의 옛 값이 다른 PC 의 새 값을 덮던 길 — 설정창 [저장] 이 안 바뀐 칸도 setItem·removeItem 한다)
for (const mode of ["sync", "first", "hold"]) {
  const p = page({ cfg: { area: "note", keys: NOTE, file: mode === "hold" ? "missing" : "ok", mode, values: { "odyssey.card": "30" } }, local: { "odyssey.card": "30" } });
  await tick();
  p.calls.length = 0;
  p.localStorage.setItem("odyssey.card", "30"); // 같은 값
  p.localStorage.removeItem("odyssey.rawEdit"); // 원래 없는 칸
  await tick();
  assert.deepEqual(plain(p.calls), [], `${mode}: 안 바뀐 칸은 보내지 않는다`);
  assert.equal(pend(p), null, `${mode}: 대기에도 안 쌓는다`);
  p.localStorage.setItem("odyssey.card", "31"); // 진짜 바뀜
  p.localStorage.setItem("odyssey.rawEdit", "1");
  p.localStorage.removeItem("odyssey.rawEdit");
  await tick();
  if (mode === "hold") assert.deepEqual(pend(p), { "odyssey.card": "31", "odyssey.rawEdit": null });
  else assert.deepEqual(plain(p.calls).map((c) => [c[1].key, c[1].value]), [["odyssey.card", "31"], ["odyssey.rawEdit", "1"], ["odyssey.rawEdit", null]]);
}
ok("unchanged setItem and removeItem of an absent key are not sent");
// ⑧ 하위 프레임·껍데기 밖: 아무것도 안 건드림 · 호출 실패는 삼킨다 · 모르는 갈래는 건드리지 않는 쪽
{
  const a = page({ cfg: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: { "odyssey.card": "9" } }, local: { "odyssey.card": "5" }, top: false });
  assert.equal(a.localStorage.getItem("odyssey.card"), "5");
  const b = page({ cfg: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: { "odyssey.card": "9" } }, local: { "odyssey.card": "5" }, ergo: false });
  assert.equal(b.localStorage.getItem("odyssey.card"), "5");
  const c = page({ cfg: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: {} }, failInvoke: true });
  c.localStorage.setItem("odyssey.card", "3");
  await tick();
  assert.equal(c.localStorage.getItem("odyssey.card"), "3", "볼트 쓰기가 거절돼도 화면 값은 그대로");
  const d = page({ cfg: { area: "note", keys: NOTE, file: "ok", mode: "???", values: { "odyssey.card": "9" } }, local: { "odyssey.card": "5" } });
  assert.equal(d.localStorage.getItem("odyssey.card"), "5");
  await tick();
  assert.deepEqual(plain(d.calls), []);
  ok("sub-frame, outside the shell, a failing invoke and an unknown mode");
}
// ⑩ 폰(R0739 4e): 한 스크립트를 모든 프레임에 붙이고 `{frames:{note, pad}}` 를 준다 — 경로가 /note/·/pad/ 인 iframe 만 그 영역으로 돈다(껍데기 최상위·찾기·설정·허브 화면은 건드리지 않는다)
{
  const frames = {
    note: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: { "odyssey.card": "44" } },
    pad: { area: "pad", keys: ["odyssey.pad.explain"], file: "ok", mode: "sync", values: { "odyssey.pad.explain": "off" } },
  };
  const inNote = page({ cfg: { frames }, local: { "odyssey.card": "10" }, top: false, path: "/note/index.html" });
  assert.equal(inNote.localStorage.getItem("odyssey.card"), "44", "노트 iframe 은 노트 영역의 볼트 값으로 채운다");
  inNote.localStorage.setItem("odyssey.card", "50");
  await tick();
  assert.deepEqual(plain(inNote.calls), [["ergo_settings_set", { area: "note", key: "odyssey.card", value: "50" }]], "칸 쓰기는 그 영역 이름으로 볼트에");
  const inPad = page({ cfg: { frames }, top: false, path: "/pad/index.html" });
  assert.equal(inPad.localStorage.getItem("odyssey.pad.explain"), "off", "패드 iframe 은 패드 영역");
  assert.equal(inPad.localStorage.getItem("odyssey.card"), null, "다른 영역의 칸은 만들지 않는다");
  for (const path of ["/hub/index.html", "/phone-settings.html", "/phone-search.html", "/phone.html"]) {
    const other = page({ cfg: { frames }, local: { "odyssey.card": "10" }, top: false, path });
    other.localStorage.setItem("odyssey.card", "11");
    await tick();
    assert.equal(other.localStorage.getItem("odyssey.card"), "11", `${path}: 값을 채우지 않는다`);
    assert.deepEqual(plain(other.calls), [], `${path}: 볼트로 보내지 않는다`);
  }
  const topFrame = page({ cfg: { frames }, local: { "odyssey.card": "10" }, top: true, path: "/note/index.html" });
  assert.equal(topFrame.localStorage.getItem("odyssey.card"), "10", "최상위 문서는 프레임 꼴에서 건드리지 않는다");
  ok("phone: one script for all frames, only /note/ and /pad/ iframes act on their own area");
}
// 폰: 같은 켜짐에서 웹뷰만 새로 만들어지면(액티비티 재생성 — wry 가 저장해 둔 시작 스크립트를 다시 씀, 새 sessionStorage) 켤 때 값으로 되돌리지 않는다. 새로 켜면(표식이 다름) 볼트 값을 다시 채운다(결함 찾기 1회차 자료 낮음)
{
  const mk = (nonce) => ({ frames: { note: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: { "odyssey.card": "A", "odyssey.rawEdit": "1" } } }, nonce });
  const first = page({ cfg: mk("p1-111"), top: false, path: "/note/index.html" });
  assert.equal(first.localStorage.getItem("odyssey.card"), "A");
  first.localStorage.setItem("odyssey.card", "B");
  first.localStorage.removeItem("odyssey.rawEdit");
  await tick();
  const second = page({ cfg: mk("p1-111"), ls: first.localStorage, top: false, path: "/note/index.html" }); // 같은 스크립트·새 sessionStorage
  assert.equal(second.localStorage.getItem("odyssey.card"), "B", "같은 켜짐의 새 웹뷰가 세션 중 바꾼 칸을 되돌리지 않는다");
  assert.equal(second.localStorage.getItem("odyssey.rawEdit"), null, "지운 칸도 되살리지 않는다");
  second.localStorage.setItem("odyssey.card", "C");
  await tick();
  assert.deepEqual(plain(second.calls).at(-1), ["ergo_settings_set", { area: "note", key: "odyssey.card", value: "C" }], "그래도 이후 바뀐 칸은 볼트로 간다");
  const cold = page({ cfg: { ...mk("p2-222"), frames: { note: { area: "note", keys: NOTE, file: "ok", mode: "sync", values: { "odyssey.card": "C", "odyssey.rawEdit": "9" } } } }, ls: second.localStorage, top: false, path: "/note/index.html" });
  assert.equal(cold.localStorage.getItem("odyssey.card"), "C");
  assert.equal(cold.localStorage.getItem("odyssey.rawEdit"), "9", "앱을 새로 켜면(다른 표식) 볼트 값을 다시 채운다");
  ok("phone: a recreated webview in the same app run keeps session edits; a new app run refills from the vault");
}
console.log(JSON.stringify({ pass: true, cases: n }));
