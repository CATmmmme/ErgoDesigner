// 폰 뒤로 가기 순서(shell/web/phone-back.js)·폰 설정 줄 거르기(shell/web/phone-settings-rules.js)의 순수 시험(R0748 폰 2단계) — node 만으로 돈다.   node test/phone_back_check.mjs
// 본다: ① 앞서 보던 탭으로 되돌아가고 같은 탭은 한 번만 쌓인다 ② 첫 탭에서 첫 뒤로는 안내, 안내가 떠 있는 동안 또 누르면 종료, 시간이 지나면 다시 안내
// ③ 뒤로 가기로 온 탭은 떠난 탭을 쌓지 않는다(찾기 닫기) ④ 앱 안에서 처리하면(disarm) 종료 안내가 걷힌다 ⑤ 허브 시계·창 줄은 빠지고 까닭이 한 줄씩, 나머지는 그대로 ⑥ 모르는 앱·줄 없음은 건드리지 않는다.
import assert from "node:assert/strict";
import { BackTrail, EXIT_MS } from "../shell/web/phone-back.js";
import { phoneAdjust, PHONE_OFF } from "../shell/web/phone-settings-rules.js";

let cases = 0;
const ok = (name, fn) => { fn(); cases++; console.log("ok", name); };

ok("처음 탭에서 첫 뒤로는 안내, 안내 중 또 누르면 종료", () => {
  const t = new BackTrail("note"); t.visit("note");
  assert.deepEqual(t.back(1000), { warn: true });
  assert.deepEqual(t.back(1000 + EXIT_MS - 1), { exit: true });
});
ok("안내가 지난 뒤 누르면 다시 안내(종료 아님)", () => {
  const t = new BackTrail("note"); t.visit("note");
  t.back(1000);
  assert.deepEqual(t.back(1000 + EXIT_MS + 1), { warn: true });
  assert.deepEqual(t.back(1000 + EXIT_MS + 2), { exit: true });
});
ok("앞서 보던 탭으로 되돌아가고, 그 탭에서 또 뒤로 가면 더 앞선 탭 → 첫 탭", () => {
  const t = new BackTrail("note"); t.visit("note"); t.visit("pad"); t.visit("hub");
  let r = t.back(0); assert.deepEqual(r, { to: "pad" }); t.visit(r.to, true);
  r = t.back(0); assert.deepEqual(r, { to: "note" }); t.visit(r.to, true);
  assert.deepEqual(t.back(0), { warn: true });
});
ok("같은 탭을 오가도 쌓임은 한 번(note→pad→note→pad 에서 뒤로 = note, 그다음 안내)", () => {
  const t = new BackTrail("note"); t.visit("note"); t.visit("pad"); t.visit("note"); t.visit("pad");
  const r = t.back(0); assert.deepEqual(r, { to: "note" }); t.visit("note", true);
  assert.deepEqual(t.back(0), { warn: true });
});
ok("첫 탭이 아닌 탭에서 쌓인 것이 없으면 첫 탭으로", () => {
  const t = new BackTrail("note"); t.visit("hub"); // 첫 탭을 거치지 않고 열린 경우
  assert.deepEqual(t.back(0), { to: "note" });
});
ok("뒤로 가기로 온 탭은 떠난 탭을 쌓지 않는다 — 찾기를 닫으면 찾기가 '앞서 본 탭'으로 남지 않는다", () => {
  const t = new BackTrail("note"); t.visit("note"); t.visit("pad"); t.visit("search");
  t.visit("pad", true); // 찾기 [닫기] = 뒤로
  assert.deepEqual(t.back(0), { to: "note" });
});
ok("현재 탭을 돌려주지 않는다(쌓임에 현재 탭이 끼어도)", () => {
  const t = new BackTrail("note"); t.visit("note"); t.visit("pad"); t.trail.push("pad");
  assert.deepEqual(t.back(0), { to: "note" });
});
ok("탭을 바꾸면 종료 안내가 걷히고, 앱 안 처리(disarm)도 걷는다", () => {
  const t = new BackTrail("note"); t.visit("note");
  t.back(100); t.visit("pad");
  assert.deepEqual(t.back(101), { to: "note" });
  t.visit("note", true); t.back(200); t.disarm();
  assert.deepEqual(t.back(201), { warn: true }, "disarm 뒤 첫 뒤로는 다시 안내");
});
ok("같은 탭을 다시 보여도 아무 것도 안 바뀐다", () => {
  const t = new BackTrail("note"); t.visit("note"); t.back(100); t.visit("note");
  assert.deepEqual(t.back(101), { exit: true }, "안내가 유지된다");
});

const row = (id, group = "g") => ({ id, group, name: id, type: "switch", value: false });
ok("허브: 시계·바탕화면 시계·전체화면·내보내기 줄은 빠지고 까닭이 한 줄씩, 나머지는 그대로", () => {
  const rows = ["accent", "clock_color", "clock_shape", "desk_scale", "act_fullscreen", "act_io", "act_location", "alarm_sound"].map((id) => row(id));
  const { rows: kept, notes } = phoneAdjust("hub", rows);
  assert.deepEqual(kept.map((r) => r.id), ["accent", "alarm_sound"]);
  assert.equal(notes.length, 3);
  for (const n of notes) assert.match(n, /^폰에서 뺀 줄 — .+: .+\.$/);
});
ok("규칙에 맞는 줄이 없으면 안내도 없다(규칙 하나만 맞아도 그 규칙의 안내만)", () => {
  assert.deepEqual(phoneAdjust("hub", [row("accent")]), { rows: [row("accent")], notes: [] });
  assert.equal(phoneAdjust("hub", [row("act_fullscreen")]).notes.length, 1);
});
ok("패드·모르는 앱은 줄을 그대로 둔다 · 노트는 [노트 동기화] 줄 하나만 뺀다", () => {
  const rows = [row("clock_color"), row("a")];
  for (const app of ["pad", "zzz"]) assert.deepEqual(phoneAdjust(app, rows), { rows, notes: [] });
  assert.deepEqual(phoneAdjust("note", rows), { rows, notes: [] });
  const sync = phoneAdjust("note", [row("a"), row("syncpane")]);
  assert.deepEqual(sync.rows, [row("a")]); assert.equal(sync.notes.length, 1); assert.match(sync.notes[0], /노트 동기화/);
  assert.deepEqual(Object.keys(PHONE_OFF), ["note", "hub"]);
});
ok("원래 줄 배열을 바꾸지 않는다", () => {
  const rows = [row("clock_color"), row("a")]; const before = JSON.stringify(rows);
  phoneAdjust("hub", rows);
  assert.equal(JSON.stringify(rows), before);
});
console.log(JSON.stringify({ pass: true, cases }));
