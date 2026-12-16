// 설정 틀의 공용 부분(R0746 나2, 사용자 2026-12-10 "안 A 전부") — 왼쪽 갈래 목록 + 위 '설정 찾기'. 노트 설정 창의 틀(apps/note/web/js/ui/settingsview.js)에서 찾기 규칙(rowMatches)·갈래 키보드(nextCat)를
// 그대로 옮겼다(노트·패드·허브 웹은 각자 번들이라 껍데기 쪽 파일을 서로 import 하지 못한다 — 같은 규칙을 두 곳에 두고 아래 시험이 같은 값을 지킨다).
// 껍데기 설정 탭은 칸마다 조작 요소가 이미 HTML 에 있어 '구역(section) 하나 = 갈래 안의 한 묶음'으로 보고 찾기·갈래 보이기만 맡는다. DOM 만 만지고 저장은 모른다.

/** 갈래·찾기에 안 맞아 숨긴 구역에 붙는 클래스(설정 css 가 display:none) — 구역의 `hidden` 은 건드리지 않는다(R0746 결함 찾기 1) */
export const OFF = "cat-off";
export const CAT_KEY = "ergo.settings.cat"; // 마지막에 본 갈래(이 기기 화면 상태, 설정 값 아님)

/** 찾기: 낱말마다 이름·설명·갈래 이름 어딘가에 있으면 맞음(대소문자 무시) */
export function matches(text, catLabel, query) {
  const words = String(query || "").toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const hay = `${text} ${catLabel}`.toLowerCase();
  return words.every((w) => hay.includes(w));
}

/** 갈래 목록 키보드: ↑↓ 는 돌고, Home·End 는 끝. 다른 키면 null */
export function nextCat(ids, cur, key) {
  const i = Math.max(0, ids.indexOf(cur)), n = ids.length;
  if (!n) return null;
  if (key === "ArrowDown") return ids[(i + 1) % n];
  if (key === "ArrowUp") return ids[(i - 1 + n) % n];
  if (key === "Home") return ids[0];
  if (key === "End") return ids[n - 1];
  return null;
}

/**
 * cats: [{id, label}] · sections: [{cat, el}] · nav: 갈래 단추를 담을 요소 · search: 입력칸 · empty: 맞는 것이 없을 때 보일 요소 · store: localStorage 꼴(없어도 됨)
 * 찾는 낱말이 있으면 갈래와 상관없이 맞는 구역만, 없으면 고른 갈래의 구역만 보인다. `sections` 는 같은 배열을 그대로 쓴다 — 앱 줄처럼 나중에 생기는 구역은 그 배열에 넣고 `show()` 를 부른다.
 * `onShow({cur, q})` 는 보이기를 다시 할 때마다 불린다(앱 갈래가 처음 보일 때 그 앱 탭을 만들어 두려고). 돌려줌: {select, show}
 */
export function mountSettingsNav({ cats, sections, nav, search, empty, store, start, onShow }) {
  const ids = cats.map((c) => c.id);
  let cur = ids.includes(start) ? start : ids[0];
  const buttons = new Map();
  for (const c of cats) {
    const b = document.createElement("button");
    b.type = "button"; b.setAttribute("role", "tab"); b.textContent = c.label; b.dataset.cat = c.id;
    b.addEventListener("click", () => select(c.id));
    buttons.set(c.id, b);
    nav.append(b);
  }
  const label = (id) => cats.find((c) => c.id === id)?.label || "";
  function show() {
    const q = search.value.trim();
    let any = false;
    for (const s of sections) {
      const on = q ? matches(s.el.textContent, label(s.cat), q) : s.cat === cur;
      s.el.classList.toggle(OFF, !on); // `hidden` 속성은 화면 쪽이 다른 까닭(볼트가 있으면 패드 폴더 구역 접기 등)으로 쓴다 — 갈래 보이기는 클래스로 따로
      any ||= on && !s.el.hidden; // 화면이 접어 둔 구역은 맞아도 보이지 않으니 '맞는 것 없음' 판단에 세지 않는다
    }
    if (empty) empty.hidden = any;
    for (const [id, b] of buttons) { b.setAttribute("aria-selected", String(!q && id === cur)); b.tabIndex = id === cur ? 0 : -1; }
    if (onShow) onShow({ cur, q });
  }
  function select(id, focus = false) {
    cur = id;
    try { store?.setItem(CAT_KEY, id); } catch { /* 기억 못 해도 그대로 */ }
    search.value = "";
    show();
    if (focus) buttons.get(id).focus();
  }
  nav.addEventListener("keydown", (e) => {
    const n = nextCat(ids, cur, e.key);
    if (n) { e.preventDefault(); select(n, true); }
  });
  search.addEventListener("input", show);
  show();
  return { select, show };
}
