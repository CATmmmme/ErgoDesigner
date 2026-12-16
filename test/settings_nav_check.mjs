// 설정 탭 공용 틀(shell/web/ui/settingsnav.js, R0746 나2) 단위 시험 — 가짜 DOM. 실행: node test/settings_nav_check.mjs
// 노트 설정 틀(apps/note/web/js/ui/settingsview.js)과 같은 찾기·키보드 규칙을 지키는지도 같은 입력으로 견준다.
import assert from "node:assert/strict";

class El {
  constructor() { this.children = []; this.attrs = {}; this.listeners = {}; this.dataset = {}; this.hidden = false; this.cls = new Set(); this.textContent = ""; this.value = ""; this.tabIndex = 0; this.focused = false; }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  addEventListener(t, f) { this.listeners[t] = f; }
  append(k) { this.children.push(k); }
  focus() { this.focused = true; }
  get classList() { return { toggle: (c, on) => (on ? this.cls.add(c) : this.cls.delete(c)) }; }
}
globalThis.document = { createElement: () => new El() };
const { matches, nextCat, mountSettingsNav, CAT_KEY, OFF } = await import("../shell/web/ui/settingsnav.js");
const note = await import("../apps/note/web/js/ui/settingsview.js");

// 규칙이 노트 틀과 같다
for (const q of ["", "볼트", "  볼트  폴더 ", "없는말", "SYNC"]) {
  assert.equal(matches("한 볼트 폴더 하나", "자료", q), note.rowMatches({ name: "한 볼트 폴더 하나" }, "자료", q), `찾기 '${q}'`);
}
assert.ok(matches("동기화 서버", "동기화", "동기"));
assert.ok(matches("서버", "동기화", "동기화 서버"), "갈래 이름도 찾는다");
const ids = ["a", "b", "c"];
for (const k of ["ArrowDown", "ArrowUp", "Home", "End", "x"]) for (const cur of ids) assert.equal(nextCat(ids, cur, k), note.nextCat(ids, cur, k), `${cur} ${k}`);

// 틀: 갈래를 고르면 그 갈래 구역만, 찾으면 갈래 상관없이 맞는 구역만
const nav = new El(), search = new El(), empty = new El();
empty.hidden = true;
const mk = (cat, text) => Object.assign(new El(), { textContent: text, cat });
const secs = [mk("data", "한 볼트 폴더"), mk("sync", "서버 주소 암호"), mk("sync", "자동 동기화"), mk("apps", "노트 설정 열기")];
const saved = [];
const m = mountSettingsNav({ cats: [{ id: "data", label: "자료" }, { id: "sync", label: "동기화" }, { id: "apps", label: "앱 설정" }], sections: secs.map((el) => ({ cat: el.cat, el })), nav, search, empty, store: { setItem: (k, v) => saved.push([k, v]) }, start: "sync" });
const shown = () => secs.filter((s) => !s.cls.has(OFF) && !s.hidden).map((s) => s.textContent);
assert.deepEqual(shown(), ["서버 주소 암호", "자동 동기화"], "처음 갈래 = 기억한 갈래");
assert.equal(nav.children.length, 3);
nav.children[0].listeners.click();
assert.deepEqual(shown(), ["한 볼트 폴더"]);
assert.deepEqual(saved.at(-1), [CAT_KEY, "data"], "마지막 갈래를 기억");
search.value = "노트";
search.listeners.input();
assert.deepEqual(shown(), ["노트 설정 열기"], "찾으면 다른 갈래의 구역도 보인다");
assert.equal(empty.hidden, true);
search.value = "없는말";
search.listeners.input();
assert.deepEqual(shown(), []);
assert.equal(empty.hidden, false, "맞는 것이 없으면 안내");
nav.listeners.keydown({ key: "End", preventDefault() {} });
assert.deepEqual(shown(), ["노트 설정 열기"], "갈래를 고르면 찾기는 비워진다");
assert.equal(search.value, "");
assert.equal(nav.children[2].focused, true);
assert.equal(nav.children[2].attrs["aria-selected"], "true");

// 결함 찾기 1: 갈래·찾기가 구역의 `hidden` 을 덮어쓰지 않는다 — 화면이 접어 둔 구역(볼트가 있으면 패드 폴더)은 어느 갈래·찾기에서도 접힌 채
{
  const nav2 = new El(), search2 = new El();
  const folded = mk("pad", "패드 폴더 고르기");
  folded.hidden = true; // settings.js 가 접음
  const other = mk("pad", "패드 화면 설명");
  const m2 = mountSettingsNav({ cats: [{ id: "data", label: "자료" }, { id: "pad", label: "패드" }], sections: [folded, other].map((el) => ({ cat: el.cat, el })), nav: nav2, search: search2, empty: null, store: null, start: "data" });
  assert.equal(folded.hidden, true, "갈래를 보여 주는 쪽이 접힘을 풀지 않는다");
  nav2.children[1].listeners.click();
  assert.equal(folded.hidden, true, "패드 갈래를 열어도 접힌 채");
  assert.equal(folded.cls.has(OFF), false, "갈래가 맞으니 갈래 쪽 숨김은 아니다");
  assert.equal(other.cls.has(OFF), false);
  search2.value = "폴더";
  search2.listeners.input();
  assert.equal(folded.hidden, true, "찾기에 맞아도 접힌 채");
  // 결함 찾기 2회차 4: 접힌 구역에만 맞는 찾기어면 '맞는 것 없음' 안내가 뜬다(접힌 구역은 세지 않는다)
  const empty2 = new El(); empty2.hidden = true;
  const m3 = mountSettingsNav({ cats: [{ id: "pad", label: "패드" }], sections: [{ cat: "pad", el: folded }], nav: new El(), search: Object.assign(new El(), { value: "폴더" }), empty: empty2, store: null, start: "pad" });
  assert.equal(empty2.hidden, false, "접힌 구역뿐이면 맞는 것 없음");
  folded.hidden = false; m3.show();
  assert.equal(empty2.hidden, true, "펴지면 보인다");
  folded.hidden = true;
  // 접힘이 풀리면(볼트를 지움) 갈래가 맞는 한 보인다
  folded.hidden = false;
  assert.equal(folded.cls.has(OFF), false);
  nav2.children[0].listeners.click();
  assert.equal(folded.cls.has(OFF), true, "다른 갈래에서는 갈래 쪽 숨김");
  assert.equal(folded.hidden, false, "갈래 숨김은 hidden 을 건드리지 않는다");
}
console.log("settings_nav_check: 통과");
