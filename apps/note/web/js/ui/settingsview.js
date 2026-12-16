// 설정 창 틀(사용자 2026-10-25 "노션이나 옵시디언 설정창을 참고해서 카테고리를 나누거나, ui배치를 개선"):
// 왼쪽 갈래 목록 + 오른쪽 내용, 위에 설정 찾기, 줄마다 '이름 + 한 줄 설명 | 오른쪽 조작'(켜고 끄기는 스위치), '이 기기만'은 작은 꼬리표.
// 조작 요소·저장 방식(취소/저장)·설정 키는 app.js openSettings 가 그대로 쥔다 — 여기는 배치·찾기·키보드만.
// ui.js 를 불러오지 않는다(node 시험) — h 는 부르는 쪽이 넘긴다.

export const CAT_KEY = "odyssey.settings.cat"; // 마지막에 본 갈래(이 기기 화면 상태, 설정 값 아님)

/** 찾기: 낱말마다 이름·설명·갈래 이름 어딘가에 있으면 맞음(대소문자 무시) */
export function rowMatches(row, catLabel, query) {
  const words = String(query || "").toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const hay = `${row.name} ${row.desc || ""} ${catLabel}`.toLowerCase();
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

/** 조작 요소 값 묶음(바뀐 게 있는지 보기) — 찾기 칸과, 고르면 바로 저장되는 것(set-instant, 대표색)은 뺀다 */
export function controlState(els) {
  return els.filter((el) => !el.classList.contains("set-search") && !el.classList.contains("set-instant")).map((el) => (el.type === "checkbox" ? String(el.checked) : String(el.value))).join("\u0001");
}

/**
 * cats: [{id, label, rows: [{name, desc?, scope?, control?, block?}]}] — control 은 오른쪽 조작, block 은 줄 아래 통째(배경 묶음 등).
 * 돌려줌: {el, search}
 */
export function settingsLayout(h, cats, { start, store } = {}) {
  const ids = cats.map((c) => c.id);
  let cur = ids.includes(start) ? start : ids[0];
  const search = h("input", { class: "input set-search", type: "search", placeholder: "설정 찾기", "aria-label": "설정 찾기" });
  const tabs = new Map();
  const nav = h("div", { class: "set-nav", role: "tablist", "aria-orientation": "vertical", "aria-label": "설정 갈래" });
  const panels = new Map();
  const content = h("div", { class: "set-content" });
  const empty = h("p", { class: "muted set-empty hidden", text: "맞는 설정이 없어요." });
  for (const c of cats) {
    const tab = h("button", { type: "button", class: "set-tab", role: "tab", id: "set-tab-" + c.id, "aria-controls": "set-panel-" + c.id, text: c.label,
      on: { click: () => select(c.id, true) } });
    tabs.set(c.id, tab);
    nav.append(tab);
    const rows = c.rows.map((r) => {
      const text = h("div", { class: "set-text" },
        h("div", { class: "set-name" }, r.name, r.scope ? h("span", { class: "set-scope", text: r.scope }) : null),
        r.desc ? h("div", { class: "set-desc", text: r.desc }) : null);
      const el = h("div", { class: "set-row" + (r.block ? " set-row-block" : "") }, text, r.control ? h("div", { class: "set-ctl" }, r.control) : null, r.block || null);
      return { r, el };
    });
    const panel = h("section", { class: "set-panel", role: "tabpanel", id: "set-panel-" + c.id, "aria-labelledby": "set-tab-" + c.id },
      h("h3", { class: "set-panel-title", text: c.label }), ...rows.map((x) => x.el));
    panels.set(c.id, { panel, rows, label: c.label });
    content.append(panel);
  }
  content.append(empty);
  function show() {
    const q = search.value.trim();
    let any = false;
    for (const [id, p] of panels) {
      let hit = 0;
      for (const x of p.rows) { const ok = rowMatches(x.r, p.label, q); x.el.classList.toggle("hidden", !ok); if (ok) hit++; }
      const on = q ? hit > 0 : id === cur;
      p.panel.classList.toggle("hidden", !on);
      any ||= on;
    }
    empty.classList.toggle("hidden", any);
    for (const [id, t] of tabs) { t.setAttribute("aria-selected", String(!q && id === cur)); t.tabIndex = id === cur ? 0 : -1; }
  }
  function select(id, focus = false) {
    cur = id;
    try { store?.setItem(CAT_KEY, id); } catch { /* 기억 못 해도 그대로 */ }
    if (search.value) search.value = "";
    show();
    if (focus) tabs.get(id).focus();
  }
  nav.addEventListener("keydown", (e) => {
    const n = nextCat(ids, cur, e.key);
    if (n) { e.preventDefault(); e.stopPropagation(); select(n, true); }
  });
  search.addEventListener("input", show);
  show();
  return { el: h("div", { class: "set-layout" }, h("div", { class: "set-side" }, search, nav), content), search };
}
