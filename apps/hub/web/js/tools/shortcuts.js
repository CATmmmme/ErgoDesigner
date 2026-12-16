// 바로가기(W2) 화면 — 원본 drawbom/ui/tabs/shortcuts.py 의 `ShortcutsTab`. 규칙·저장은 Rust(`shortcuts_*` 명령, crates/core/src/tools/shortcuts),
// 여기는 데이터 한 벌(`st.data`)을 쥐고 편집 동작 하나마다 `shortcuts_apply {data, op}` 로 적용·저장하고 받은 모양을 그린다.
// 되돌리기 기록은 이 화면이 쥔다(원본 ui/undo.History — 스냅숏 100단계). 문서: docs/tools/shortcuts.md.
import { h, modalOpen, typing, isImeKeyEvent } from "../dom.js";
import { invoke, listen } from "../api.js";
import { info, confirmBox } from "../dialog.js";
import { openMenu, closeMenu } from "../menu.js";
import { labelHex, loadLabels } from "../labels.js";
import { CHANGED as ACCENT_CHANGED } from "../accent.js";
import { openTagManager } from "../tags.js";
import {
  HINT, LABEL_ALL, MANAGE_TEXT, POLL_MS, SC_SCALE_STEP, SEARCH_HINT, TITLE, ICON_MAX, clampScale, rangeKeys, statusKey, statusNotice,
} from "./shortcuts/model.js";
import { askText } from "./shortcuts/modal.js";
import { buildAddTile, buildButtonTile, buildSmallTile, makeMeasure, makeTips } from "./shortcuts/tiles.js";
import { attachDrag } from "./shortcuts/drag.js";
import { catMenu, itemMenu, labelMenu } from "./shortcuts/menus.js";
import { openEditDialog } from "./shortcuts/edit.js";
import { openIconPicker } from "./shortcuts/picker.js";

const HISTORY_LIMIT = 100;
const MSG_NO_UNDO = "되돌릴 것이 없습니다", MSG_NO_REDO = "다시 할 것이 없습니다", MSG_FAILED = "되돌리지 못했습니다";

export async function build(parent, ctx) {
  const root = h("div", { class: "t-shortcuts sc-root" });
  parent.append(root);

  // ---- 상태 --------------------------------------------------------------------------------------------------
  const sc = {
    ctx, data: { version: 1, columns: "자동", size: "보통", categories: [] }, warning: "", broken: false, mtime: null, consts: null,
    query: "", scale: 1, view: "buttons", catViews: {}, labelFilter: "", edit: false, menuHidden: false,
    selected: new Set(), anchor: null, msg: "", vis: [], cols: {},
    statusCache: new Map(), iconCache: new Map(), copyUrls: new Map(), labels: { choices: [], map: new Map() },
    drag: { active: false }, fontPx: 14, saved: "",
  };
  const hist = { undo: [], redo: [], applying: false };
  let renderTok = 0, scanning = false, suppress = false, disposed = false, lastAvail = -1;
  sc.measure = makeMeasure(root);

  // ---- 작은 도우미 ----------------------------------------------------------------------------------------------
  const key = (ci, ii) => `${ci},${ii}`;
  sc.item = (ci, ii) => sc.data.categories[ci]?.items?.[ii] ?? null;
  sc.isSel = (ci, ii) => sc.selected.has(key(ci, ii));
  sc.selList = () => [...sc.selected].map((k) => k.split(",").map(Number)).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  sc.clearSelection = () => { sc.selected = new Set(); sc.anchor = null; };
  sc.statusKeyOf = statusKey;
  sc.viewOf = (ci) => sc.catViews[sc.data.categories[ci]?.name] ?? sc.view;
  sc.viewLabel = (v) => sc.consts?.views.find((x) => x.key === v)?.label ?? v;
  sc.labelOf = (k) => (k ? sc.labels.choices.find((c) => c.key === k) ?? null : null);
  sc.hexOf = (k) => labelHex(k, "shortcuts");
  sc.labelName = (k) => sc.labelOf(k)?.text ?? null;
  sc.colsOf = (ci) => sc.cols[ci] ?? 1;
  sc.suppressClick = () => { suppress = true; setTimeout(() => { suppress = false; }, 250); };
  sc.refreshLabels = async () => { sc.labels = await loadLabels("shortcuts"); };
  sc.manageTags = () => openTagManager("shortcuts");

  const el = {};   // 화면 요소 모음
  const say = (text) => { sc.msg = text; setStatus(); };
  sc.say = say;

  function setStatus() {
    const n = (sc.data.categories || []).reduce((a, c) => a + c.items.length, 0);
    let bad = 0;
    for (const c of sc.data.categories) for (const it of c.items) if (sc.statusCache.get(statusKey(it))?.state === "bad") bad++;
    const note = statusNotice({ buttons: n, categories: sc.data.categories.length, bad, warning: sc.warning, msg: sc.msg });
    if (note) ctx.say(note.text, note.level);
  }

  // ---- 저장·되돌리기 ------------------------------------------------------------------------------------------
  /** 동작 하나를 적용·저장하고 다시 그린다 → { ok, ret }. 저장이 안 되면 화면 데이터를 그대로 두고 안내(원본은 고친 데이터가 남았다 — docs/tools/shortcuts.md '다른 점') */
  async function commit(op, msgOrFn = "") {
    let r;
    try { r = await invoke("shortcuts_apply", { args: { data: sc.data, op, keep_broken: sc.broken } }); } catch (e) {
      await info(TITLE, `바로가기를 저장하지 못했습니다:\n${e}`, "error");
      return { ok: false, ret: null };
    }
    const msg = typeof msgOrFn === "function" ? msgOrFn(r.ret, r.data) : msgOrFn;
    const before = sc.saved, after = JSON.stringify(r.data);
    sc.data = r.data;
    if (before && before !== after && !hist.applying) {
      hist.undo.push({ state: before, label: msg || "바로가기 편집" });
      if (hist.undo.length > HISTORY_LIMIT) hist.undo.shift();
      hist.redo.length = 0;
    }
    sc.saved = after;
    sc.broken = false; sc.warning = ""; sc.mtime = r.mtime; sc.msg = msg;
    await render();
    return { ok: true, ret: r.ret };
  }
  sc.commit = commit;

  async function stepHistory(src, dst) {
    if (!src.length) return null;
    const e = src[src.length - 1], cur = JSON.stringify(sc.data), prevData = sc.data;
    hist.applying = true;
    try {
      sc.data = JSON.parse(e.state);
      sc.clearSelection();
      const r = await commit({ op: "none" }, "되돌렸습니다");
      if (!r.ok) { sc.data = prevData; return false; }
    } finally { hist.applying = false; }
    src.pop();
    dst.push({ state: cur, label: e.label });
    return e.label || true;
  }
  async function undoRedo(kind) {
    const res = kind === "undo" ? await stepHistory(hist.undo, hist.redo) : await stepHistory(hist.redo, hist.undo);
    if (res === null) ctx.say(kind === "undo" ? MSG_NO_UNDO : MSG_NO_REDO);
    else if (res === false) ctx.say(MSG_FAILED, "warn");
    else {
      const name = typeof res === "string" ? res : "";
      ctx.say(kind === "undo" ? (name ? `되돌림: ${name}` : "되돌렸습니다") + " (Ctrl+Y 다시 하기)" : name ? `다시 함: ${name}` : "다시 했습니다");
    }
  }

  // ---- 읽기 --------------------------------------------------------------------------------------------------
  async function reload(note = "") { await applyLoaded(await invoke("shortcuts_load"), note); }
  async function applyLoaded(r, note = "") {
    sc.data = r.data; sc.warning = r.warning; sc.broken = !!r.warning; sc.mtime = r.mtime; sc.consts = r.consts;
    sc.clearSelection();
    sc.saved = JSON.stringify(sc.data);
    hist.undo.length = 0; hist.redo.length = 0;       // 다시 읽은 파일 = 새 기준
    syncSelects();
    sc.msg = note;
    await render();
  }

  // ---- 그리기 ------------------------------------------------------------------------------------------------
  async function ensureCopies() {
    const need = [];
    for (const c of sc.data.categories) for (const it of c.items) {
      const n = it.icon?.kind === "file" ? it.icon.copy : null;
      if (n && !sc.copyUrls.has(n) && !need.includes(n)) need.push(n);
    }
    if (!need.length) return;
    const got = await invoke("shortcuts_icon_data", { copies: need });
    for (const n of need) sc.copyUrls.set(n, got[n] ?? null);
  }
  const availWidth = () => Math.max(el.body.clientWidth - 8, 100);   // 원본 avail_width: 본문 폭 − 눈금자 − 8, 최소 100(clientWidth 는 눈금자 제외)

  async function render() {
    const tok = ++renderTok;
    sc.tips?.hide();
    closeMenu();
    sc.fontPx = parseFloat(getComputedStyle(root).fontSize) || 14;
    root.style.setProperty("--sc-fs", sc.fontPx * sc.scale + "px");
    const k = (sc.fontPx / 14) * sc.scale;
    const q = sc.query.trim(), filtering = !!(q || sc.labelFilter);
    const [vis] = await Promise.all([invoke("shortcuts_filter", { data: sc.data, query: sc.query, label: sc.labelFilter }), ensureCopies()]);
    const avail = availWidth();
    lastAvail = avail;
    const views = new Set(sc.data.categories.map((_, ci) => sc.viewOf(ci)));
    const lay = {};
    await Promise.all([...views].map(async (v) => { lay[v] = await invoke("shortcuts_layout", { view: v, size: sc.data.size, k, columns: sc.data.columns, avail }); }));
    if (tok !== renderTok || disposed) return;

    sc.vis = vis;
    const byCat = new Map();
    for (const [ci, ii] of vis) (byCat.get(ci) ?? byCat.set(ci, []).get(ci)).push(ii);
    const total = sc.data.categories.reduce((a, c) => a + c.items.length, 0);
    el.count.textContent = filtering ? `검색 ${vis.length}건 / 버튼 ${total}개` : `버튼 ${total}개`;
    if (sc.edit) sc.selected = new Set([...sc.selected].filter((s) => sc.item(...s.split(",").map(Number)))); else sc.clearSelection();
    syncChrome();

    const nodes = [];
    sc.cols = {};
    sc.data.categories.forEach((cat, ci) => {
      const rows = byCat.get(ci) ?? [];
      if (filtering && !rows.length) return;
      const view = sc.viewOf(ci), d = lay[view];
      sc.cols[ci] = d.cols;
      const head = h("div", { class: "sc-cat-head" },
        h("span", { class: "sc-cat-name", title: "우클릭: 이 카테고리 보기", text: cat.name }),
        h("span", { class: "faint", text: `(${cat.items.length})` }),
        cat.name in sc.catViews ? h("span", { class: "faint", text: `· ${sc.viewLabel(sc.catViews[cat.name])} 보기` }) : null,
        sc.edit ? h("span", { class: "sc-cat-tools" },
          h("button", { type: "button", class: "btn sm", text: "이름", onclick: () => renameCategory(ci) }),
          h("button", { type: "button", class: "btn sm", text: "위로", disabled: ci === 0, onclick: () => moveCategory(ci, -1) }),
          h("button", { type: "button", class: "btn sm", text: "아래로", disabled: ci >= sc.data.categories.length - 1, onclick: () => moveCategory(ci, 1) }),
          h("button", { type: "button", class: "btn sm", text: "삭제", onclick: () => deleteCategory(ci) }),
          h("button", { type: "button", class: "btn sm", text: "+ 버튼", onclick: () => addDialog(ci) })) : null);
      const tiles = rows.map((ii) => {
        const it = cat.items[ii];
        return view === "buttons" ? buildButtonTile(sc, ci, ii, it, d) : buildSmallTile(sc, ci, ii, it, view, d);
      });
      if (sc.edit && !filtering) tiles.push(buildAddTile(sc, ci, view, d));
      const grid = tiles.length
        ? h("div", { class: "sc-grid", style: { gridTemplateColumns: `repeat(${d.cols}, ${d.w}px)`, gap: d.gap + "px" } }, ...tiles)
        : h("div", { class: "sc-empty faint", text: "비어 있습니다. 파일·폴더나 버튼을 여기에 끌어놓거나 [편집]에서 추가하세요." });
      nodes.push(h("section", { class: "sc-cat", "data-ci": ci }, head, h("hr", { class: "sc-sep" }), grid));
    });
    if (filtering && !vis.length) nodes.push(h("div", { class: "sc-empty faint", text: `'${q || sc.labelName(sc.labelFilter) || ""}' 에 맞는 버튼이 없습니다` }));
    el.body.replaceChildren(...nodes);
    setStatus();
    startScan();
  }

  /** 편집 표시·선택 글자·글자 배율 등 도구 줄을 지금 상태로 */
  function syncChrome() {
    el.editBtn.textContent = sc.edit ? "편집 끝내기" : "편집";
    el.editBtn.classList.toggle("on", sc.edit);
    el.editBar.hidden = !sc.edit;
    el.selText.textContent = sc.selected.size ? `고름 ${sc.selected.size}개` : "클릭·Ctrl·Shift: 여러 개 고르기";
    el.scaleText.textContent = `${Math.round(sc.scale * 100)}%`;
    el.menu.hidden = sc.menuHidden;
    el.fold.hidden = !sc.menuHidden;
  }
  function syncSelects() {
    el.size.value = sc.data.size;
    el.cols.value = sc.data.columns;
    el.view.value = sc.view;
    el.labelFilter.value = sc.labels.choices.some((c) => c.key === sc.labelFilter) ? sc.labelFilter : "";
  }

  // ---- 링크 상태·셸 아이콘 훑기(백그라운드) ---------------------------------------------------------------------
  async function startScan() {
    if (scanning || disposed) return;
    const todo = [], seen = new Set();
    for (const c of sc.data.categories) for (const it of c.items) {
      const k = statusKey(it);
      if (sc.statusCache.has(k) || seen.has(k)) continue;
      seen.add(k);
      todo.push({ key: k, item: it });
    }
    if (!todo.length) return;
    scanning = true;
    try {
      const res = await invoke("shortcuts_scan", { entries: todo, icons: sc.iconCache.size < ICON_MAX });
      for (const r of res) {
        sc.statusCache.set(r.key, r.status);
        if (r.icon && sc.iconCache.size < ICON_MAX) sc.iconCache.set(r.key, r.icon);
      }
    } catch { scanning = false; return; }
    scanning = false;
    if (!disposed) await render();
  }

  // ---- 동작 --------------------------------------------------------------------------------------------------
  sc.launchItem = (item) => invoke("shortcuts_launch", { item });
  sc.canReveal = (item) => invoke("shortcuts_can_reveal", { item });
  sc.run = async (ci, ii) => {
    const it = sc.item(ci, ii);
    if (!it) return null;
    const r = await sc.launchItem(it);
    say(r.ok ? `${it.name}  ·  ${r.msg}` : `${it.name}  ·  실행 실패`);
    if (!r.ok) await info("실행할 수 없습니다", `${it.name}\n\n${r.msg}`, "warn");
    return r.ok;
  };
  sc.reveal = async (ci, ii) => {
    const it = sc.item(ci, ii);
    if (!it) return null;
    const r = await invoke("shortcuts_reveal", { item: it });
    say(r.msg);
    if (!r.ok) await info("폴더 위치 열기", r.msg, "warn");
    return r.ok;
  };
  sc.tileClick = async (ci, ii, ev) => {
    if (suppress) return;
    if (!sc.edit) { await sc.run(ci, ii); return; }
    const k = key(ci, ii), ctrl = ev.ctrlKey || ev.metaKey, shift = ev.shiftKey;
    if (shift && sc.anchor) {
      const hit = sc.vis.some(([c, i]) => key(c, i) === sc.anchor) && sc.vis.some(([c, i]) => key(c, i) === k);
      if (hit) {
        const range = rangeKeys(sc.vis, sc.anchor.split(",").map(Number), [ci, ii]).map(([c, i]) => key(c, i));
        sc.selected = new Set([...(ctrl ? sc.selected : []), ...range]);
      } else sc.selected = new Set([k]);
    } else if (ctrl) {
      if (!sc.selected.delete(k)) sc.selected.add(k);
      sc.anchor = k;
    } else { sc.selected = new Set([k]); sc.anchor = k; }
    await render();
  };
  sc.setLabel = (keys, labelKey) => commit({ op: "set_labels", keys, label: labelKey || null },
    (n) => (n ? `색상 라벨 ${labelKey ? sc.labelName(labelKey) ?? labelKey : "없음"} — ${n}개` : ""));
  sc.editDialog = (ci, ii) => { if (sc.item(ci, ii)) openEditDialog(sc, ci, ii); };
  const addDialog = (ci) => openEditDialog(sc, ci ?? 0, null);
  sc.iconDialog = async (ci, ii) => {
    const it = sc.item(ci, ii);
    if (!it) return;
    const r = await openIconPicker(sc, { id: it.id ?? null, icon: it.icon ?? null, name: it.name, badge: it.badge });
    if (r === undefined || sc.item(ci, ii)?.id !== it.id) return;
    if (r.icon?.copy) sc.copyUrls.delete(r.icon.copy);
    await commit({ op: "set_icon", ci, ii, icon: r.icon }, `'${it.name ?? ""}' 아이콘을 ${r.icon === null ? "기본으로 되돌렸습니다" : "바꿨습니다"}`);
  };
  sc.duplicate = async (ci, ii) => {
    const name = sc.item(ci, ii)?.name ?? "";
    sc.clearSelection();
    await commit({ op: "duplicate_item", ci, ii }, `'${name}' 을(를) 복제했습니다`);
  };
  sc.move = async (ci, ii, delta) => {
    const n = sc.data.categories[ci].items.length;
    if (Math.max(0, Math.min(n - 1, ii + delta)) === ii) return;
    sc.clearSelection();
    await commit({ op: "move_item", ci, ii, delta });
  };
  sc.moveTo = async (ci, ii, cj) => {
    const name = sc.item(ci, ii)?.name ?? "", to = sc.data.categories[cj]?.name ?? "";
    sc.clearSelection();
    await commit({ op: "move_item_to", ci, ii, cj }, `'${name}' 을(를) '${to}' 로 옮겼습니다`);
  };
  sc.deleteItem = async (ci, ii) => {
    const it = sc.item(ci, ii);
    if (!it) return;
    if (!(await confirmBox("버튼 삭제", `'${it.name}' 을(를) 지울까요?`))) return;
    if (sc.item(ci, ii)?.id !== it.id) return;
    sc.clearSelection();
    await commit({ op: "delete_item", ci, ii }, `'${it.name}' 을(를) 지웠습니다`);
  };
  async function addCategory() {
    const name = await askText("카테고리 추가", "새 카테고리 이름", "", { max: sc.consts.cat_max, validate: (v) => (v.trim() ? null : "이름을 적으세요") });
    if (name === null) return;
    await commit({ op: "add_category", name }, (ci, d) => `카테고리 '${d.categories[ci]?.name ?? name}' 을(를) 만들었습니다`);
  }
  async function renameCategory(ci) {
    const name = await askText("이름 바꾸기", "카테고리 이름", sc.data.categories[ci].name, { max: sc.consts.cat_max, validate: (v) => (v.trim() ? null : "이름을 적으세요") });
    if (name === null) return;
    await commit({ op: "rename_category", ci, name });
  }
  async function moveCategory(ci, delta) {
    const j = Math.max(0, Math.min(sc.data.categories.length - 1, ci + delta));
    if (j === ci) return;
    sc.clearSelection();
    await commit({ op: "move_category", ci, delta });
  }
  async function deleteCategory(ci) {
    const cat = sc.data.categories[ci];
    if (cat.items.length && !(await confirmBox("카테고리 삭제", `'${cat.name}' 안의 버튼 ${cat.items.length}개도 함께 지워집니다.\n계속할까요?`))) return;
    if (sc.data.categories[ci]?.name !== cat.name) return;
    sc.clearSelection();
    await commit({ op: "delete_category", ci }, `카테고리 '${cat.name}' 을(를) 지웠습니다`);
  }
  sc.dropButtons = async (ids, cj, beforeId) => {
    if (!ids.length || !sc.data.categories[cj]) return 0;
    sc.clearSelection();
    const r = await commit({ op: "move_ids", ids, cj, before_id: beforeId ?? null }, (n) => (n ? `버튼 ${n}개를 옮겼습니다(Ctrl+Z 되돌리기)` : ""));
    return r.ret;
  };
  sc.dropCategory = async (ci, cj) => {
    if (ci === cj || !sc.data.categories[cj]) return;
    sc.clearSelection();
    await commit({ op: "move_category_to", ci, cj }, "카테고리 순서를 바꿨습니다(Ctrl+Z 되돌리기)");
  };
  async function setOption(k, v) { await commit({ op: "set_option", key: k, value: v }); }
  async function setQuery(q, fromBox = false) {
    if (q !== sc.query) sc.clearSelection();
    sc.query = q;
    if (!fromBox) { el.search.value = q; el.qInput.value = q; }
    await render();
  }
  async function setView(v) { sc.view = v; await render(); await saveState(); }
  sc.setCatView = async (ci, v) => {
    const name = sc.data.categories[ci]?.name;
    if (name === undefined) return;
    if (v) sc.catViews[name] = v; else delete sc.catViews[name];
    await render();
    await saveState();
  };
  async function setLabelFilter(k) {
    if (k === "__manage__") { el.labelFilter.value = sc.labelFilter; sc.manageTags(); return; }
    if (k !== sc.labelFilter) sc.clearSelection();
    sc.labelFilter = k;
    await render();
    await saveState();
  }
  async function setScale(v) {
    const n = clampScale(v);
    if (n === sc.scale) return;
    sc.scale = n;
    await render();
    await saveState();
  }
  async function toggleEdit(on) {
    sc.edit = on === undefined ? !sc.edit : !!on;
    if (!sc.edit) sc.clearSelection();
    await render();
  }
  async function setMenuHidden(v) {
    sc.menuHidden = !!v;
    el.qRow.hidden = true;
    syncChrome();
    try { await ctx.save({ menu_hidden: sc.menuHidden }); } catch (e) { ctx.say(`설정을 저장하지 못했습니다 — ${e}`, "error"); }
    requestAnimationFrame(() => render());
  }
  ctx.setFold({ hidden: () => sc.menuHidden, set: setMenuHidden });   // 탭 우클릭 [메뉴 숨기기]·Ctrl+H 는 틀이 듣는다

  // ---- 화면 값 저장·복원(원본 save_state·restore_state) ------------------------------------------------------------
  async function saveState() {
    await ctx.save({ query: sc.query, font_scale: sc.scale, view: sc.view, label_filter: sc.labelFilter });
    await ctx.replace({ cat_views: { ...sc.catViews } });
  }
  async function restoreState() {
    let sec = {};
    try { sec = (await ctx.section()) || {}; } catch { sec = {}; }
    sc.query = String(sec.query || "");
    sc.scale = clampScale(sec.font_scale ?? 1);
    sc.view = sc.consts.views.some((v) => v.key === sec.view) ? sec.view : "buttons";
    const cv = sec.cat_views;
    sc.catViews = {};
    if (cv && typeof cv === "object" && !Array.isArray(cv)) for (const [k, v] of Object.entries(cv)) if (sc.consts.views.some((x) => x.key === v)) sc.catViews[String(k)] = v;
    sc.labelFilter = sc.labels.choices.some((c) => c.key === sec.label_filter) ? sec.label_filter : "";
    sc.menuHidden = !!sec.menu_hidden;
    el.search.value = el.qInput.value = sc.query;
  }

  // ---- 틀 ----------------------------------------------------------------------------------------------------
  const helpBtn = () => h("button", { type: "button", class: "btn sm sq", text: "?", title: HINT, "aria-label": "바로가기 사용법", onclick: () => info("바로가기 사용법", HINT) });
  const sel = (label, cls, ...opts) => h("select", { class: "input sc-sel " + cls, "aria-label": label }, ...opts);
  const lbl = (t, ...kids) => h("label", { class: "sc-fld" }, h("span", { class: "muted", text: t }), ...kids);

  el.count = h("span", { class: "faint sc-count" });
  el.search = h("input", { class: "input sc-search", type: "text", placeholder: SEARCH_HINT, "aria-label": SEARCH_HINT, oninput: () => setQuery(el.search.value, true) });
  el.size = sel("크기", "size", ...["작게", "보통", "크게"].map((v) => h("option", { value: v, text: v })));
  el.cols = sel("열", "cols", ...["자동", "1", "2", "3", "4", "5", "6", "7", "8"].map((v) => h("option", { value: v, text: v })));
  el.view = sel("보기", "view", ...[["buttons", "버튼"], ["icons", "아이콘만"], ["icon_names", "아이콘+이름"], ["list", "목록"]].map(([v, t]) => h("option", { value: v, text: t })));
  el.view.title = "버튼 / 아이콘만 / 아이콘+이름 / 목록 — 이 탭만(카테고리 이름 우클릭으로 카테고리별로도)";
  el.labelFilter = sel("라벨 거르기", "lf");
  el.labelFilter.title = "색상 라벨로 거르기";
  el.scaleText = h("span", { class: "sc-scale-t", text: "100%" });
  const scaleTip = "바로가기 버튼 글자 크기(이 탭만 — 앱 전체 글자 크기와 별개). 버튼 크기도 같이 바뀝니다.";
  el.editBtn = h("button", { type: "button", class: "btn", text: "편집", title: "버튼 추가·카테고리 관리 단추를 보이기/숨기기", onclick: () => toggleEdit() });

  el.selText = h("span", { class: "faint" });
  el.labelSet = sel("라벨 지정", "ls");
  el.editBar = h("div", { class: "sc-row sc-editbar", hidden: true },
    h("button", { type: "button", class: "btn pri", text: "+ 버튼 추가", onclick: () => addDialog(null) }),
    h("button", { type: "button", class: "btn", text: "+ 카테고리", onclick: addCategory }),
    el.selText, el.labelSet,
    h("button", { type: "button", class: "btn", text: "선택 해제", onclick: async () => { sc.clearSelection(); await render(); } }));

  el.menu = h("div", { class: "sc-menu" },
    h("div", { class: "sc-row" },
      h("div", { class: "sc-grp" }, h("h2", { class: "sc-title", text: TITLE }), el.count, helpBtn(), h("button", { type: "button", class: "btn sm sq ghost", text: "▴", title: "메뉴 숨기기(Ctrl+H) — 본문만 보이게", "aria-label": "메뉴 숨기기", onclick: () => setMenuHidden(true) })),
      h("div", { class: "sc-grp" }, el.search, h("button", { type: "button", class: "btn", text: "지우기", onclick: () => setQuery("") })),
      h("div", { class: "sc-grp" }, lbl("크기", el.size), lbl("열", el.cols)),
      h("div", { class: "sc-grp" }, lbl("보기", el.view), el.labelFilter),
      h("div", { class: "sc-grp", title: scaleTip }, h("span", { class: "muted", text: "버튼 글자" }),
        h("button", { type: "button", class: "btn sm sq", text: "−", "aria-label": "버튼 글자 줄이기", onclick: () => setScale(sc.scale - SC_SCALE_STEP) }), el.scaleText,
        h("button", { type: "button", class: "btn sm sq", text: "+", "aria-label": "버튼 글자 키우기", onclick: () => setScale(sc.scale + SC_SCALE_STEP) })),
      h("div", { class: "sc-grp" }, el.editBtn)),
    el.editBar);
  el.qInput = h("input", { class: "input sc-search", type: "text", placeholder: "검색(Ctrl+F) — ESC 로 닫기", "aria-label": "검색", oninput: () => setQuery(el.qInput.value, true) });
  el.qRow = h("div", { class: "sc-grp", hidden: true }, el.qInput);
  el.fold = h("div", { class: "sc-row sc-foldbar", hidden: true },
    h("button", { type: "button", class: "btn sm", text: "≡ 메뉴", title: "위쪽 메뉴 보이기(Ctrl+H)", onclick: () => setMenuHidden(false) }), helpBtn(), el.qRow);
  el.body = h("div", { class: "sc-body" });
  root.append(el.menu, el.fold, el.body);

  // 본문 이벤트(타일은 다시 그릴 때마다 바뀌므로 본문에 한 번만 건다)
  sc.tips = makeTips(sc);
  const tileOf = (e) => e.target.closest?.(".sc-tile[data-id]");
  el.body.addEventListener("click", (e) => {
    const add = e.target.closest(".sc-add");
    if (add) { addDialog(+add.dataset.add); return; }
    const t = tileOf(e);
    if (t) sc.tileClick(+t.dataset.ci, +t.dataset.ii, e);
  });
  el.body.addEventListener("keydown", (e) => {
    const t = e.target.matches?.(".sc-tile[data-id]") ? e.target : null;
    if (t && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); sc.tileClick(+t.dataset.ci, +t.dataset.ii, e); }
  });
  el.body.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    sc.tips.hide();
    const t = tileOf(e);
    if (t) { itemMenu(sc, +t.dataset.ci, +t.dataset.ii, { x: e.clientX, y: e.clientY }); return; }
    const c = e.target.closest(".sc-cat-name");
    if (c) catMenu(sc, +c.closest(".sc-cat").dataset.ci, { x: e.clientX, y: e.clientY });
  });
  el.body.addEventListener("mousedown", (e) => { if (e.button === 1) e.preventDefault(); });   // 휠 클릭 자동 스크롤 방지
  el.body.addEventListener("auxclick", (e) => {
    if (e.button !== 1) return;
    e.preventDefault();
    const t = tileOf(e);
    if (t) labelMenu(sc, +t.dataset.ci, +t.dataset.ii, { x: e.clientX, y: e.clientY });
  });
  el.body.addEventListener("pointerover", (e) => { const t = tileOf(e); if (t && !t.contains(e.relatedTarget)) sc.tips.over(t, e.clientX, e.clientY); });
  el.body.addEventListener("pointerout", (e) => { const t = tileOf(e); if (t && !t.contains(e.relatedTarget)) sc.tips.out(); });
  el.body.addEventListener("scroll", () => sc.tips.hide());
  const detachDrag = attachDrag(sc, el.body);

  el.size.addEventListener("change", () => setOption("size", el.size.value));
  el.cols.addEventListener("change", () => setOption("columns", el.cols.value));
  el.view.addEventListener("change", () => setView(el.view.value));
  el.labelFilter.addEventListener("change", () => setLabelFilter(el.labelFilter.value));
  el.labelSet.addEventListener("change", async () => {
    const v = el.labelSet.value;
    el.labelSet.value = "__title__";
    if (v === "__title__") return;
    if (v === "__manage__") { sc.manageTags(); return; }
    await sc.setLabel(sc.selList(), v === "__none__" ? null : v);
  });

  function fillLabelSelects() {
    const opt = (c) => h("option", { value: c.key, text: "● " + c.text, style: { color: c.hex } });
    const manage = h("option", { value: "__manage__", text: MANAGE_TEXT });
    el.labelFilter.replaceChildren(h("option", { value: "", text: LABEL_ALL }), ...sc.labels.choices.map(opt), manage);
    el.labelSet.replaceChildren(h("option", { value: "__title__", text: "라벨 지정…" }), h("option", { value: "__none__", text: "없음" }), ...sc.labels.choices.map(opt), manage.cloneNode(true));
    el.labelSet.value = "__title__";
  }

  // 키(활성 탭에만): 되돌리기·다시 하기, 접힌 채 검색(Ctrl+H 는 틀이 듣는다 — ctx.setFold)
  const onKey = (e) => {
    if (!ctx.visible() || modalOpen() || sc.drag.active || isImeKeyEvent(e)) return;
    const k = e.key.toLowerCase();
    if (e.ctrlKey && k === "f" && sc.menuHidden) { e.preventDefault(); el.qRow.hidden = false; el.qInput.value = sc.query; el.qInput.focus(); return; }
    if (e.key === "Escape" && sc.menuHidden && !el.qRow.hidden) { el.qRow.hidden = true; return; }
    if (typing(e.target) || !e.ctrlKey) return;
    if (k === "z") { e.preventDefault(); undoRedo(e.shiftKey ? "redo" : "undo"); }
    else if (k === "y") { e.preventDefault(); undoRedo("redo"); }
  };
  document.addEventListener("keydown", onKey);
  // 태그 관리에서 라벨 이름·색이 바뀌면(`drawbom:labels`) 목록·타일을 다시 그린다
  const onLabels = async () => { if (disposed) return; await sc.refreshLabels(); fillLabelSelects(); await render(); };
  window.addEventListener("drawbom:labels", onLabels);
  // 대표색이 바뀌면 다시 그린다 — 색 이름이 사라진 글자 배지의 대체색(`accentMid`)이 지금 대표색이다(R0660 W7)
  const onAccent = () => { if (!disposed) render(); };
  window.addEventListener(ACCENT_CHANGED, onAccent);

  // 파일·폴더 끌어놓기 — 틀(app.js)이 앱의 `tauri://drag-drop`(dragDropEnabled — docs/stage3/frame.md)을 받아 업데이트·설정 zip 을 걸러낸 뒤 `drawbom:drop` {paths, x, y(CSS px)} 로 넘겨 준다
  const onDropEvt = async (e) => {
    const p = e.detail;
    if (disposed || !ctx.visible() || modalOpen() || !p?.paths?.length) return;
    const { x, y } = p;
    const rr = root.getBoundingClientRect();
    if (x < rr.left || x > rr.right || y < rr.top || y > rr.bottom) return;
    const box = [...el.body.querySelectorAll(".sc-cat")].find((c) => { const r = c.getBoundingClientRect(); return x >= r.left && x <= r.right && y >= r.top && y <= r.bottom; });
    if (sc.query) { sc.query = ""; el.search.value = el.qInput.value = ""; }
    await commit({ op: "add_paths", paths: p.paths, ci: box ? +box.dataset.ci : null }, (v, d) => (v?.n ? `${v.n}개를 '${d.categories[v.ci]?.name ?? ""}' 에 추가했습니다` : ""));
  };
  window.addEventListener("drawbom:drop", onDropEvt);

  // 폭이 바뀌면(창 크기·분할·탭 앞으로) 열 수가 달라질 수 있어 다시 그린다(원본 `_check_cols`)
  const ro = new ResizeObserver(() => { if (Math.abs(availWidth() - lastAvail) >= 1) render(); });
  ro.observe(el.body);
  // 머리 줄 [글자 크기] 는 문서 맨 위 `--k` 만 바꾼다 — 칸 치수는 글자 크기로 정하므로 달라지면 다시 그린다
  const mo = new MutationObserver(() => { if (Math.abs((parseFloat(getComputedStyle(root).fontSize) || 14) - sc.fontPx) >= 0.05) render(); });
  mo.observe(document.documentElement, { attributes: true, attributeFilter: ["style"] });

  // 파일이 밖에서 바뀌었는지 2초마다(원본 `_tick`) — 창이 떠 있는 동안은 건너뛴다
  const poll = setInterval(async () => {
    if (disposed || modalOpen() || sc.drag.active) return;
    let m;
    try { m = await invoke("shortcuts_stat"); } catch { return; }
    if (m !== sc.mtime && !modalOpen()) await reload("바로가기 파일이 바뀌어 다시 읽었습니다");
  }, POLL_MS);

  ctx.addExit("저장", saveState, { auto: true });
  ctx.onDispose(() => {
    disposed = true;
    clearInterval(poll);
    ro.disconnect();
    mo.disconnect();
    document.removeEventListener("keydown", onKey);
    window.removeEventListener("drawbom:labels", onLabels);
    window.removeEventListener(ACCENT_CHANGED, onAccent);
    detachDrag();
    sc.tips.hide();
    window.removeEventListener("drawbom:drop", onDropEvt);
    root.remove();
  });

  // ---- 시작 --------------------------------------------------------------------------------------------------
  const first = await invoke("shortcuts_load");
  sc.consts = first.consts;
  await sc.refreshLabels();
  fillLabelSelects();
  await restoreState();
  await applyLoaded(first);
  return {};
}
