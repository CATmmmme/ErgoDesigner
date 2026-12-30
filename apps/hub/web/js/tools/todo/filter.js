// 태그 필터 — 이름 붙여 저장한 필터(어느 태그를 볼지)를 머리 줄 [필터 ▾] 로 뜨는 메뉴에 두고, 고른 필터로 칸반·달력·일정·회의를 함께 거른다.
// 태그는 기존 색상 라벨 그대로다(항목마다 하나 — 할 일·일정·회의가 같은 `label` 칸). 거르기는 Rust(`TagFilter`)가 하고 여기는 필터 목록 저장·고르기·편집만 한다.
// 저장: 설정 todo 의 `filters: [{id, name, tags:[라벨 키], untagged}]` · `filter_active: id`("" = 전체).
import { h } from "../../dom.js";
import { openMenu } from "../../menu.js";
import { loadLabels } from "../../labels.js";
import { createTag, openTagManager, MANAGE_TEXT } from "../../tags.js";
import { modal, ask, askFields, labelMenu, labelColor, dot } from "./util.js";

const PAGES = ["kanban", "calendar", "schedule", "meeting"];   // 필터가 걸리는 페이지(메모·휴지통·보드 설정은 그대로)
const LATE_PAGES = ["kanban", "calendar"];   // [지난 것] 은 할 일에만 — 일정·회의에는 마감이 없다
const NAME_MAX = 30;

/** 태그 이름을 물어 새로 만든다 → 라벨 키|null. 같은 이름이 이미 있으면 그 태그를 준다 */
export async function askNewTag() {
  let key = null;
  const v = await askFields("새 태그", [{ key: "name", label: "태그 이름", hint: "예: 개인, 업무" }], {
    okText: "만들기",
    validate: async ({ name }) => { try { key = await createTag(name, "todo"); return ""; } catch (e) { return String(e?.message || e); } },
  });
  return v ? key : null;
}

const named = (c) => c.group !== "color";   // 이름을 붙인 태그(로컬·글로벌) — "color" 는 이름 없는 기본 색
const chip = (c, on, onclick) => h("button", { type: "button", class: "btn sm td-chip" + (on ? " on" : ""), "data-key": c.key, "aria-pressed": String(!!on), title: c.tip || c.text, onclick }, dot(c.hex), h("span", { text: c.text }));

/** 편집 창의 태그 줄 — 이름 붙인 태그를 한 번 눌러 고른다(다시 누르면 뺀다) · [색…] 은 이름 없는 색까지 · [+ 새 태그]. `{el, set(key), get()}` */
export function createTagRow() {
  let cur = "";
  const chips = h("div", { class: "td-chips" });
  const more = h("button", { type: "button", class: "btn sm", "aria-label": "색상 라벨", title: "이름 없는 색까지 모두 보기", onclick: () => labelMenu(more, cur || null, (k) => set(k), "색상 라벨") });
  const add = h("button", { type: "button", class: "btn sm ghost", text: "+ 새 태그", onclick: async () => { const k = await askNewTag(); if (k) set(k); } });
  const el = h("div", { class: "td-row td-tagrow" }, h("span", { class: "td-lab-t", text: "태그" }), chips, more, add);
  async function paint() {
    const lab = await loadLabels("todo").catch(() => null);
    const list = (lab?.choices || []).filter(named);
    chips.replaceChildren(...list.map((c) => chip(c, c.key === cur, () => set(c.key === cur ? "" : c.key))));
    chips.hidden = !list.length;
    const plain = cur && !list.some((c) => c.key === cur);   // 이름 없는 색을 골라 둔 항목
    more.replaceChildren(...(plain ? [dot(labelColor(cur))] : []), h("span", { text: plain ? lab?.choices.find((c) => c.key === cur)?.text || cur : cur ? "색…" : "없음" }));
  }
  function set(key) { cur = key || ""; paint(); }
  return { el, set, get: () => cur };
}

export function createFilter(app) {
  const el = h("div", { class: "td-filter", role: "toolbar", "aria-label": "태그 필터" });
  const list = () => (Array.isArray(app.set.filters) ? app.set.filters.filter((f) => f && typeof f === "object" && f.id) : []);
  const active = () => list().find((f) => f.id === app.set.filter_active) || null;
  let late = false, bulk = null;   // 날짜 지난 것만 보기(앱을 끄면 풀린다) · 방금 한꺼번에 완료한 되돌리기 기록
  const lateOn = () => late && LATE_PAGES.includes(app.page);

  /** 규칙 호출에 붙이는 인자 — 전체면 null */
  const arg = () => { const f = active(); return f || lateOn() ? { tags: Array.isArray(f?.tags) ? f.tags : [], untagged: !!f?.untagged, late: lateOn() } : null; };
  /** 지금 필터에 이 태그를 단 항목이 보이는가 */
  const covers = (label) => { const f = arg(); return !f || (!f.tags.length && !f.untagged) || (label ? f.tags.includes(label) : f.untagged); };
  /** 새 항목에 미리 넣을 태그 — 태그 하나만 보는 필터일 때 그 태그 */
  const defaultLabel = () => { const f = arg(); return f && f.tags.length === 1 && !f.untagged ? f.tags[0] : ""; };
  /** 이 태그로 저장한 항목이 지금 필터에서 안 보이면 상태 줄에 덧붙일 글(보이면 "") */
  const hiddenNote = (label) => (covers(label) ? (lateOn() ? "지난 것만 보는 중이라 보이지 않을 수 있습니다" : "") : `지금 필터(${active().name})에서는 보이지 않습니다`);

  async function apply(id) {
    if ((app.set.filter_active || "") !== id) { app.set.filter_active = id; app.save({ filter_active: id }); }
    render(); await app.refresh();
  }
  async function setLate(on) { late = on; render(); await app.refresh(); }
  /** 보이는 지난 것(`app.lateIds` — 단추에 적힌 건수와 같은 목록)을 한꺼번에 완료로 */
  async function completeLate() {
    if (!(await app.run("complete_late", { ids: app.lateIds }))) return;
    bulk = app.hist.past.at(-1); render();
  }
  async function saveList(filters, id = app.set.filter_active || "") {
    Object.assign(app.set, { filters, filter_active: id });
    await app.save({ filters, filter_active: id });
    render(); await app.refresh();
  }

  async function edit(f = null) {
    let lab = await loadLabels("todo").catch(() => null);
    const on = new Set(f?.tags || []);
    const name = h("input", { class: "input", type: "text", maxlength: String(NAME_MAX), placeholder: "비우면 태그 이름으로", "aria-label": "필터 이름" });
    name.value = f?.name || "";
    const untagged = h("input", { type: "checkbox", "aria-label": "태그 없는 항목도 보기" });
    untagged.checked = !!f?.untagged;
    const box = h("div", { class: "td-chips" }), colors = h("div", { class: "td-chips" });
    const colorsBox = h("details", { class: "td-colors" }, h("summary", { class: "muted", text: "이름 없는 색" }), colors);
    const msg = h("div", { class: "td-err", role: "alert" });
    const paint = () => {
      const all = lab?.choices || [];
      const mk = (c) => chip(c, on.has(c.key), () => { if (on.has(c.key)) on.delete(c.key); else on.add(c.key); msg.textContent = ""; paint(); });
      const tags = all.filter(named), plain = all.filter((c) => !named(c));
      box.replaceChildren(...(tags.length ? tags.map(mk) : [h("span", { class: "faint", text: "아직 만든 태그가 없습니다." })]));
      colors.replaceChildren(...plain.map(mk));
      colorsBox.hidden = !plain.length;
    };
    paint();
    colorsBox.open = (lab?.choices || []).some((c) => !named(c) && on.has(c.key));
    const reload = async () => { lab = await loadLabels("todo").catch(() => lab); paint(); };
    const save = async (close) => {
      const tags = (lab?.choices || []).filter((c) => on.has(c.key));
      if (!tags.length && !untagged.checked) { msg.textContent = "볼 태그를 하나 이상 고르세요"; return; }
      const auto = [...tags.map((c) => c.text), ...(untagged.checked ? ["태그 없음"] : [])].join("·").slice(0, NAME_MAX);
      const next = { id: f?.id || `f${Date.now().toString(36)}`, name: name.value.trim() || auto, tags: tags.map((c) => c.key), untagged: untagged.checked };
      if (list().some((x) => x.id !== next.id && x.name === next.name)) { msg.textContent = "같은 이름의 필터가 있습니다"; return; }
      close();
      await saveList(f ? list().map((x) => (x.id === f.id ? next : x)) : [...list(), next], next.id);
    };
    const buttons = [{ text: "저장", pri: true, onClick: save }, { text: "취소", onClick: (c) => c() }];
    if (f) buttons.push({ text: "지우기", onClick: async (c) => { c(); await remove(f); } });
    modal({ title: f ? "필터 편집" : "새 필터", cls: "td-filter-dlg", wide: true, buttons, onCancel: (c) => c(),
      onClose: () => window.removeEventListener("drawbom:labels", reload),
      body: h("div", { class: "td-form" },
        h("label", { class: "td-lab" }, h("span", { text: "이름" }), name),
        h("div", { class: "td-lab-t", text: "보일 태그" }), box,
        h("div", { class: "td-row" },
          h("button", { type: "button", class: "btn sm", text: "+ 새 태그", onclick: async () => { const k = await askNewTag(); if (k) { on.add(k); msg.textContent = ""; await reload(); } } }),
          h("button", { type: "button", class: "btn sm ghost", text: MANAGE_TEXT, onclick: () => openTagManager("todo") })),
        colorsBox,
        h("label", { class: "chk" }, untagged, h("span", { text: "태그 없는 항목도 보기" })), msg) });
    window.addEventListener("drawbom:labels", reload);   // 창이 떠 있는 동안 [태그 관리…] 에서 바꾼 이름·색
  }

  async function remove(f) {
    if (!(await ask("필터 지우기", `필터 '${f.name}'을(를) 지웁니다. 할 일·일정과 태그는 그대로 남습니다.`, "지우기"))) return;
    await saveList(list().filter((x) => x.id !== f.id), app.set.filter_active === f.id ? "" : app.set.filter_active || "");
  }
  const shift = (f, d) => { const l = list(), i = l.findIndex((x) => x.id === f.id), j = i + d; if (j < 0 || j >= l.length) return; [l[i], l[j]] = [l[j], l[i]]; saveList(l); };

  function menu(f, e) {
    e.preventDefault();
    const l = list(), i = l.findIndex((x) => x.id === f.id);
    openMenu({ x: e.clientX, y: e.clientY }, [{ head: f.name }, { text: "편집…", onClick: () => edit(f) },
      { text: "왼쪽으로", disabled: i <= 0, onClick: () => shift(f, -1) }, { text: "오른쪽으로", disabled: i >= l.length - 1, onClick: () => shift(f, 1) },
      "-", { text: "지우기", onClick: () => remove(f) }]);
  }

  function render() {
    const cur = active(), l = list();
    el.hidden = !PAGES.includes(app.page);
    const pill = (text, on, onclick, extra = {}, ...dots) => h("button", { type: "button", class: "btn sm td-chip" + (on ? " on" : ""), "aria-pressed": String(on), onclick, ...extra }, ...dots, h("span", { text }));
    el.replaceChildren(
      pill("전체", !cur && !lateOn(), () => { late = false; return apply(""); }),
      ...l.map((f) => pill(f.name, f === cur, () => apply(f === cur ? "" : f.id), { "data-filter": f.id, title: "눌러서 이 태그만 보기 · 우클릭 = 편집·순서·지우기", oncontextmenu: (e) => menu(f, e) },
        ...(f.tags || []).slice(0, 4).map((k) => dot(labelColor(k))))),
      h("button", { type: "button", class: "btn sm ghost", text: "+ 필터", title: "볼 태그를 골라 이름을 붙여 저장합니다", onclick: () => edit() }),
      ...(cur ? [h("button", { type: "button", class: "btn sm ghost", text: "필터 편집", "data-edit": "", onclick: () => edit(cur) })] : []));
    const off = !LATE_PAGES.includes(app.page);   // 일정·회의에서는 흐리게 남겨 둔다 — 빼면 뒤의 필터 단추가 밀린다
    const n = app.lateIds.length, undo = app.hist.past.includes(bulk);
    el.children[0].after(
      pill(`지난 것 ${n}`, lateOn(), () => setLate(!late), { "data-late": "", disabled: off, title: off ? "칸반·달력에서만 씁니다" : "마감이 지났는데 아직 완료하지 않은 할 일만 보기" }),
      ...(late && (n || !undo) ? [h("button", { type: "button", class: "btn sm td-late-act", disabled: off || !n, text: "모두 완료", title: `보이는 지난 할 일 ${n}건을 한꺼번에 완료로 바꿉니다`, onclick: completeLate })] : []),
      ...(late && undo ? [h("button", { type: "button", class: "btn sm td-late-act", disabled: off, text: "되돌리기", title: "방금 한꺼번에 완료한 것만 원래대로 돌립니다", onclick: () => app.undoEntry(bulk) })] : []));
  }

  /** 폭을 잴 사본 — [지난 것]·[모두 완료] 자리를 늘 비워 둬, 켜고 끄거나 페이지를 옮겨도 머리 줄의 모습이 바뀌지 않게 한다 */
  function probe() {
    const c = el.cloneNode(true), b = (cls, text) => h("button", { type: "button", class: `btn sm ${cls}`, text });
    c.hidden = false;
    if (!c.querySelector("[data-late]")) c.append(b("td-chip", "지난 것 0"));
    if (!c.querySelector(".td-late-act")) c.append(b("", "모두 완료"));
    return c;
  }

  return { el, probe, render, lateOn, late: () => late, setLate, arg, active, covers, defaultLabel, hiddenNote, apply, edit };
}
