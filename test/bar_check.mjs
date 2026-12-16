// 막대 웹(shell/web/bar.js) 단위 시험 — 가짜 DOM 으로 실행해 창 단추 모양(최대화 표시)이 껍데기가 알린 상태를 따르는지 본다. 실행: node test/bar_check.mjs
// 지적 3(ergo-shell, R0714): 최대화 상태로 시작하면 막대 웹뷰가 아직 없어 껍데기가 `__barMax` 를 못 불렀다 — 막대가 시작 때 스스로 `__ergo.max`(시작 스크립트가 넣어 준 값)를 읽어야 한다.
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

// bar.js 는 ES 모듈(공용 토스트를 import)이라 가짜 DOM 시험에서는 import 줄을 떼고 `toast` 를 시험 안에서 준다
const src = fs.readFileSync(new URL("../shell/web/bar.js", import.meta.url), "utf8").replace(/^import .*$/m, "");

function run(max, tabs = [], svg = "", more = {}) {
  const attrs = new Set();
  const el = () => ({ title: "", children: [], dataset: {}, attrs: {}, setAttribute(k, v) { this.attrs[k] = v; }, toggleAttribute() {}, addEventListener() {}, append(...c) { this.children.push(...c); }, remove() {}, hasAttribute: () => false });
  const calls = [];
  const label = { textContent: "" };
  const els = { tabs: el(), tools: el(), "tools-end": el(), "wc-min": el(), "wc-max": el(), "wc-close": el(), status: { ...el(), querySelector: () => label, listeners: {}, addEventListener(t, fn) { this.listeners[t] = fn; } } };
  const doc = {
    getElementById: (id) => els[id],
    addEventListener() {},
    createElement: el,
    createElementNS: el,
    documentElement: { toggleAttribute: (n, on) => (on ? attrs.add(n) : attrs.delete(n)) },
  };
  const win = { __ergo: { max, invoke: (cmd, args) => { calls.push([cmd, args]); return Promise.resolve({ tabs, active: null, ...more }); } } };
  vm.runInNewContext(src, { window: win, document: doc, Element: class {}, toast() {}, setTimeout, clearTimeout, fetch: () => Promise.resolve({ text: () => Promise.resolve(svg) }) });
  return { win, attrs, btn: els["wc-max"], tabsEl: els.tabs, status: els.status, label, calls };
}

// 1) 최대화로 시작 — 껍데기가 아직 막대에 아무것도 부를 수 없는 때(웹뷰가 없었다)
{
  const { attrs, btn } = run(true);
  assert.ok(attrs.has("data-maximized"), "최대화로 시작했는데 막대 단추가 '최대화' 모양 그대로");
  assert.equal(btn.title, "이전 크기로");
}
// 2) 보통 크기로 시작
{
  const { attrs, btn } = run(false);
  assert.ok(!attrs.has("data-maximized"));
  assert.equal(btn.title, "최대화");
}
// 3) 이후 껍데기가 알리면 따라간다
{
  const { win, attrs, btn } = run(false);
  win.__barMax(true);
  assert.ok(attrs.has("data-maximized") && btn.title === "이전 크기로");
  win.__barMax(false);
  assert.ok(!attrs.has("data-maximized") && btn.title === "최대화");
}
// 4) 탭 아이콘(R0737) — <img> 가 아니라 인라인 svg 를 넣는 칸(class ic ic-<탭 id>)이고, 같은 문서 안에서 gradient id 가 겹치지 않게 탭 id 를 앞에 붙인다
{
  const svg = '<svg><linearGradient id="ring"><stop class="r0"/></linearGradient><circle stroke="url(#ring)"/></svg>';
  const { tabsEl } = run(false, [{ id: "hub", title: "허브", icon: "icons/hub.svg" }, { id: "plain", title: "그냥" }], svg);
  await new Promise((r) => setTimeout(r, 20));
  const [hub, plain] = tabsEl.children;
  const ic = hub.children[0];
  assert.equal(ic.className, "ic ic-hub", "아이콘 칸 class 가 앱 대표색 변수 규칙(.ic-hub)을 못 부른다");
  assert.ok(ic.innerHTML.includes('id="hub-ring"') && ic.innerHTML.includes("url(#hub-ring)"), "gradient id 에 탭 id 를 안 붙였다(앱마다 색이 다른데 첫 gradient 가 모두 쓰인다)");
  assert.ok(!plain.children.some((c) => c.className?.startsWith("ic")), "아이콘 없는 탭에 아이콘 칸이 생겼다");
}
// 5) 상태 점(R0746 가10) — 볼트 이름·대기 중 볼트·동기화 결과를 한 점으로: 색(level)은 가장 나쁜 것, 글(title)은 줄마다 한 가지, 이름은 막대에 보인다
{
  const { win, status, label } = run(false);
  const at = new Date(2026, 11, 10, 9, 5).getTime();
  const show = (st) => { win.__barStatus(st); return { level: status.dataset.level, title: status.title, aria: status.attrs["aria-label"], label: label.textContent }; };
  let r = show({ vault: { name: null }, sync: { on: false } });
  assert.equal(r.level, "off");
  assert.ok(r.title.includes("정하지 않았어요") && r.title.includes("눌러서 설정 탭 열기"));
  r = show({ vault: { name: "내볼트", active_name: "내볼트", pending: false, missing: false }, sync: { on: true, last: { at, ok: true, conflicts: 0 } } });
  assert.deepEqual([r.level, r.label], ["ok", "내볼트"]);
  assert.ok(r.title.includes("볼트: 내볼트") && r.title.includes("동기화: 12/10 09:05 맞춤"), r.title);
  r = show({ vault: { name: "새볼트", active_name: "옛볼트", pending: true }, sync: { on: false } });
  assert.equal(r.level, "warn");
  assert.ok(r.title.includes("대기 중: 다시 시작하면 '새볼트'") && r.title.includes("지금은 '옛볼트'") && r.title.includes("동기화: 연결하지 않았어요"), r.title);
  // 설정에서 볼트를 지운 뒤(saved_name null, name 은 지금 쓰는 볼트) — '에 모아요' 가 아니라 '볼트를 쓰지 않아요'(R0746 결함 찾기 1회차 8번)
  r = show({ vault: { name: "옛볼트", saved_name: null, active_name: "옛볼트", pending: true }, sync: { on: false } });
  assert.equal(r.level, "warn");
  assert.ok(r.title.includes("다시 시작하면 볼트를 쓰지 않아요(지금은 '옛볼트')") && !r.title.includes("에 패드·허브 자료를 모아요"), r.title);
  r = show({ vault: { name: "v" }, sync: { on: true, last: { at, ok: true, conflicts: 2 } } });
  assert.equal(r.level, "warn");
  assert.ok(r.title.includes("충돌 2건"));
  r = show({ vault: { name: "v", pending: true }, sync: { on: true, last: { at, ok: false, halt: "", error: "서버에 닿지 않아요" } } });
  assert.equal(r.level, "error", "대기(경고)와 실패(오류)가 같이 있으면 오류가 이긴다");
  assert.ok(r.title.includes("12/10 09:05 실패 — 서버에 닿지 않아요") && r.aria.startsWith("상태: 볼트: v"), r.title);
  r = show({ vault: { name: "v", missing: true }, sync: { on: true, last: null } });
  assert.equal(r.level, "error");
  assert.ok(r.title.includes("폴더를 찾을 수 없어요") && r.title.includes("아직 맞춘 적이 없어요"));
  r = show({ vault: { name: "v" }, sync: { on: true, folder_changed: true, last: { at, ok: true } } });
  assert.equal(r.level, "error");
  // 설정 보류(R0743): 정상이어도 노랑(warn), 어느 영역인지 글에 적는다 — 비어 있으면 아무 말 없음
  r = show({ vault: { name: "v" }, sync: { on: false }, held: ["note", "pad"] });
  assert.equal(r.level, "warn");
  assert.ok(r.title.includes("설정 보류: 노트·패드"));
  r = show({ vault: { name: "v" }, sync: { on: false }, held: [] });
  assert.equal(r.level, "ok");
  assert.ok(!r.title.includes("보류"));
  // 결함 찾기 4: 파일이 내려온 뒤에도 열린 탭은 아직 보류 — 점은 남고 글이 '다시 시작하면 적용'으로 바뀐다
  r = show({ vault: { name: "v" }, sync: { on: false }, held: [], held_arrived: ["note"] });
  assert.equal(r.level, "warn");
  assert.ok(r.title.includes("설정 보류: 노트 — 다시 시작하면 동기화 값이 적용돼요") && !r.title.includes("못 읽어서"));
  // R0746 나5: 동기화가 볼트 설정 파일을 바꿨다 — 다시 시작하면 적용(보류 줄과 겹치는 영역은 한 번만)
  r = show({ vault: { name: "v" }, sync: { on: false }, held: [], held_arrived: [], settings_arrived: ["note", "pad"] });
  assert.equal(r.level, "warn");
  assert.ok(r.title.includes("설정 동기화: 노트·패드 — 다른 기기의 설정을 받았어요. 다시 시작하면 적용돼요"));
  r = show({ vault: { name: "v" }, sync: { on: false }, held: [], held_arrived: ["note"], settings_arrived: ["note", "pad"] });
  assert.ok(r.title.includes("설정 동기화: 패드 —") && !r.title.includes("설정 동기화: 노트"), "보류 줄에 이미 있는 영역은 또 적지 않는다");
  r = show({ vault: { name: "v" }, sync: { on: false }, held: [], settings_arrived: [] });
  assert.equal(r.level, "ok");
  // 눌러서 설정 탭으로 — 설정 탭 단추가 있으면 shell_switch_tab
  assert.equal(typeof status.listeners.click, "function");
}
// 6) 점을 누르면 설정 탭을 연다(shell_switch_tab) — 시작 때 shell_status 를 한 번 읽는다
{
  const { status, calls } = run(false, [{ id: "settings", title: "설정" }]);
  await new Promise((r) => setTimeout(r, 20));
  assert.ok(calls.some(([c]) => c === "shell_status"), "시작 때 상태를 안 읽는다");
  status.listeners.click();
  assert.equal(JSON.stringify(calls.filter(([c]) => c === "shell_switch_tab").map(([, a]) => a)), '[{"id":"settings"}]');
}
// 7) 꺼 둔 탭(설정 [화면·창]) — 막대에서 빠지고, 보고 있는 동안만 나온다
{
  const tabs = [{ id: "note", title: "노트" }, { id: "pad", title: "패드" }, { id: "hub", title: "허브" }];
  const bar = async (more) => {
    const t = run(false, tabs, "", more);
    await new Promise((r) => setTimeout(r, 20));
    return { ...t, shown: () => t.tabsEl.children.filter((b) => !b.hidden).map((b) => b.dataset.tab).join(" ") };
  };
  // regression_: 꺼 둔 탭 값이 없으면 지금과 같은 목록
  assert.equal((await bar({ active: "note" })).shown(), "note pad hub", "regression_no_off_shows_every_tab");
  // golden_: 켜고 끈 조합별 막대 목록(허브를 볼 때)
  for (const [off, want] of [[[], "note pad hub"], [["note"], "pad hub"], [["pad"], "note hub"], [["note", "pad"], "hub"]]) {
    assert.equal((await bar({ active: "hub", off })).shown(), want, `golden_bar_list_${off.join("_") || "none"}`);
  }
  // edge_: 다 꺼도 링크로 연 탭은 보는 동안만 나온다 · 설정에서 바꾸면 바로 반영 · 보고 있는 탭을 꺼도 떠날 때까지는 남는다
  const t = await bar({ active: "hub", off: ["note", "pad"] });
  t.win.__barActive("pad");
  assert.equal(t.shown(), "pad hub", "edge_opened_off_tab_is_shown_while_active");
  t.win.__barActive("settings");
  assert.equal(t.shown(), "hub", "edge_opened_off_tab_leaves_again");
  t.win.__barOff(["pad"]);
  assert.equal(t.shown(), "note hub", "edge_toggle_applies_at_once");
  t.win.__barActive("note");
  t.win.__barOff(["note", "pad"]);
  assert.equal(t.shown(), "note hub", "edge_active_tab_stays_until_left");
}
console.log("bar_check: 통과");
