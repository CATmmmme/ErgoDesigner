// 태그 관리 — 색상 라벨에 이름(태그)을 붙이는 화면(원본 ui/tags_ui.py `TagPage`·`open_manager`).
// 규칙·정리·저장·쓰는 곳 세기·지우기는 Rust(`drawbom_core::labeltags`, 명령 `labels_tags_*`·`labels_usage`·`labels_clear_usage`) 몫이고, 여기는 목록을 그리고 눌림을 명령으로 바꾼다.
// 부르는 곳: 탭 우클릭 메뉴·바로가기 라벨 메뉴/콤보·할 일 라벨 메뉴 맨 아래 [태그 관리…] → `openTagManager(scope)`(그 도구의 로컬 칸 + 글로벌). 설정 창의 [태그] 칸은 `buildTagPage(parent, { scopePick: true })` 를 쓴다.
// 바꾸는 즉시 저장한다(이름·설명 칸은 Enter 또는 칸을 떠날 때). 저장하면 `drawbom:labels` 를 알려 열린 도구가 라벨 이름·메뉴를 다시 그린다.
import { h, isImeKeyEvent } from "./dom.js";
import { leaveModal } from "./motion.js";
import { labelsTagsGet, labelsTagsSave, labelsUsage, labelsClearUsage } from "./api.js";
import { setView } from "./state.js";
import { loadLabels } from "./labels.js";

export const MANAGE_TEXT = "태그 관리…";                 // 원본 MANAGE_TEXT
const DEFAULT_COLOR = "#5a8cdc";                        // 원본 새 색 기본값 (90, 140, 220)
const SCOPE_KEYS = ["tabs", "shortcuts", "todo"];

/** 저장이 바뀌었음을 알린다 — 라벨 목록 캐시를 새로 읽고 `drawbom:labels` 를 보낸다(원본 `theme.notify_change`) */
async function announce() {
  await Promise.all(SCOPE_KEYS.map((s) => loadLabels(s).catch(() => null)));
  window.dispatchEvent(new CustomEvent("drawbom:labels"));
}

// 새 태그에 저절로 줄 색 — 기본 8색 중 이름도 없고 쓰는 곳도 없는 것 먼저, 다 쓰면 아래 색, 그다음은 색상환을 돌며 만든다
const EXTRA_COLORS = ["#6366f1", "#84cc16", "#06b6d4", "#f43f5e", "#d946ef", "#a16207", "#64748b", "#0f766e"];
const wheel = (i) => { const f = (n) => { const k = (n + (i * 137.5) / 30) % 12; return Math.round(255 * (0.55 - 0.3 * Math.max(-1, Math.min(k - 3, 9 - k, 1)))).toString(16).padStart(2, "0"); }; return "#" + f(0) + f(8) + f(4); };

/** 이름만으로 태그 하나 만들기(색은 저절로) → 라벨 키. 같은 이름이 이미 있으면 그 키. 이름이 비었거나 저장하지 못하면 던진다 */
export async function createTag(name, scope) {
  const nm = String(name || "").trim();
  if (!nm) throw new Error("태그 이름을 적으세요");
  const tags = await labelsTagsGet();
  const mine = (tags.local[scope] ??= []);
  if ([...nm].length > (tags.limits.name ?? 30)) throw new Error(`태그 이름은 ${tags.limits.name ?? 30}자까지입니다`);
  const same = [...mine, ...tags.global].find((e) => e.name === nm);
  if (same) return same.key;
  if (mine.length >= (tags.limits.entries ?? 60)) throw new Error(`태그는 ${tags.limits.entries ?? 60}개까지입니다`);
  const used = new Set([...mine, ...tags.global].map((e) => e.key));
  let key = null;
  for (const b of tags.builtin) {   // 이름 없이 색으로만 쓰던 항목이 새 태그에 딸려 들어가지 않게 쓰는 색은 건너뛴다
    if (!used.has(b.key) && !(await labelsUsage(b.key)).total) { key = b.key; break; }
  }
  key ??= EXTRA_COLORS.find((c) => !used.has(c));
  for (let i = 0; !key; i++) { const c = wheel(i); if (!used.has(c)) key = c; }
  mine.push({ key, name: nm, desc: "" });
  await labelsTagsSave({ global: tags.global, local: tags.local });
  await announce();
  return key;
}

/** 태그 관리 한 장. opts: { scope, scopePick, onChange(tags) } → { el, ready, setScope, close() } */
export function buildTagPage(parent, { scope = "shortcuts", scopePick = false, onChange = null } = {}) {
  const el = h("div", { class: "tg-page" });
  parent.append(el);
  let tags = { global: [], local: { tabs: [], shortcuts: [], todo: [] }, scopes: [], builtin: [], limits: {} };
  let cur = SCOPE_KEYS.includes(scope) ? scope : "shortcuts";
  let pending = 0, chain = Promise.resolve(), inputs = [], stale = false;

  const help = h("p", { class: "tg-help", text: "색상 라벨에 이름(태그)을 붙입니다 — 예: 빨강 = 긴급, 파랑 = 협력사. 글로벌 태그는 모든 도구에서, 로컬 태그는 그 도구에서만 보입니다(같은 색이면 그 도구에서는 로컬 이름이 먼저). 저장된 색은 그대로라 태그를 바꿔도 항목의 라벨은 바뀌지 않습니다." });
  const pick = h("select", { class: "input tg-scope-sel", "aria-label": "로컬 태그를 볼 도구", onchange: () => setScope(pick.value) });
  const pickRow = h("label", { class: "tg-scope", hidden: !scopePick }, h("span", { text: "로컬 태그를 볼 도구" }), pick);
  const box = h("div", { class: "tg-box" });
  const colorIn = h("input", { class: "tg-color", type: "color", value: DEFAULT_COLOR, "aria-label": "새 색" });
  const nameIn = h("input", { class: "input tg-new-name", type: "text", placeholder: "태그 이름", "aria-label": "새 태그 이름",
    onkeydown: (e) => { if (e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); addColor("global"); } } });
  const newRow = h("div", { class: "tg-new" }, h("span", { class: "tg-new-t", text: "새 색" }), colorIn, nameIn,
    h("button", { type: "button", class: "btn sm", text: "글로벌에 추가", onclick: () => addColor("global") }),
    h("button", { type: "button", class: "btn sm", text: "이 도구에 추가", onclick: () => addColor("local") }));
  const msg = h("p", { class: "tg-msg", role: "status" });
  const confirmBox = h("div", { class: "tg-confirm", hidden: true });
  el.append(help, pickRow, box, newRow, msg, confirmBox);

  const say = (t, warn = false) => { msg.textContent = t; msg.classList.toggle("warn", warn); };
  const rows = (where) => (where === "global" ? tags.global : (tags.local[cur] ??= []));
  const scopeLabel = (k) => tags.scopes.find((s) => s.key === k)?.label ?? k;
  const colorName = (k) => tags.builtin.find((b) => b.key === k)?.name ?? k;
  const hexOf = (e) => e.hex || (/^#[0-9a-f]{6}$/i.test(e.key) ? e.key : tags.builtin.find((b) => b.key === e.key)?.hex) || "#888888";
  const sig = (t) => JSON.stringify([t.global.map((e) => [e.key, e.name, e.desc]), SCOPE_KEYS.map((s) => (t.local[s] || []).map((e) => [e.key, e.name, e.desc]))]);

  // ---- 저장(차례대로 — 앞 저장이 끝나기 전에 다음 것이 앞지르지 않게) ----
  function save(note = "저장했습니다") {
    pending++;
    const p = chain.then(async () => {
      try {
        const out = await labelsTagsSave({ global: tags.global, local: tags.local });
        say(note);
        await announce();
        if (onChange) onChange(out);
        if (pending === 1 && sig(out) !== sig(tags)) { tags = out; fill(); }   // Rust 가 정리한 것(겹침·길이·개수)이 있으면 그대로 받는다
        return true;
      } catch (e) { say("저장하지 못했습니다: " + e, true); return false; } finally { pending--; if (!pending && stale) reload(); }
    });
    chain = p;
    return p;
  }

  /** 줄 입력칸에 쓰고 아직 저장하지 않은 이름·설명을 목록에 담는다 — 목록을 다시 그리는 동작 앞에 불러 쓰던 내용이 지워지지 않게(원본 `_sync`). 바뀌었으면 참 */
  function sync() {
    let changed = false;
    for (const { input, where, key, field } of inputs) {
      if (!input.isConnected) continue;
      const v = input.value.trim();
      const e = rows(where).find((x) => x.key === key);
      if (e && (e[field] || "") !== v) { e[field] = v; changed = true; }
    }
    return changed;
  }

  // ---- 그리기 ----
  function fill() {
    inputs = [];
    pick.replaceChildren(...tags.scopes.map((s) => h("option", { value: s.key, text: s.label, selected: s.key === cur })));
    const secs = [["local", `이 도구(${scopeLabel(cur)}) — 로컬`], ["global", "글로벌 — 모든 도구"]];
    const kids = [];
    for (const [where, title] of secs) {
      const list = rows(where);
      kids.push(h("h3", { class: "tg-h", text: title }));
      if (!list.length) kids.push(h("div", { class: "tg-none", text: "(없음)" }));
      list.forEach((e, i) => kids.push(rowEl(where, i, e)));
    }
    const used = new Set([...tags.global, ...rows("local")].map((e) => e.key));
    const free = tags.builtin.filter((b) => !used.has(b.key));
    if (free.length) {
      kids.push(h("div", { class: "tg-freehead", text: "태그 없는 색:" }),
        h("div", { class: "tg-free" }, ...free.map((b) => h("button", { type: "button", class: "btn sm tg-chip", title: "누르면 글로벌 태그 줄을 만든다(이름을 적어 넣기)",
          style: { "--hue": b.hex }, onclick: () => addEntry("global", b.key) }, h("span", { text: "● " + b.name })))));
    }
    box.replaceChildren(...kids);
  }

  function rowEl(where, i, e) {
    const last = rows(where).length - 1;
    const field = (name, ph, label) => {
      const input = h("input", { class: "input tg-in", type: "text", value: e[name] || "", placeholder: ph, "aria-label": `${label} — ${colorName(e.key)}`,
        maxlength: String(name === "name" ? tags.limits.name ?? 30 : tags.limits.desc ?? 200), onchange: () => setField(where, e.key, name, input.value) });
      inputs.push({ input, where, key: e.key, field: name });
      return input;
    };
    const btn = (text, tip, fn, dis = false, cls = "") => h("button", { type: "button", class: "btn sm" + (cls ? " " + cls : ""), text, title: tip, "aria-label": tip, disabled: dis, onclick: fn });
    return h("div", { class: "tg-row", "data-key": e.key },
      h("i", { class: "tg-dot", style: { background: hexOf(e) } }),
      h("span", { class: "tg-cname", text: colorName(e.key) }),
      field("name", "태그 이름", "태그 이름"),
      field("desc", "설명(선택)", "설명"),
      h("span", { class: "tg-act" },
        btn("↑", "위로", () => move(where, i, -1), i === 0, "sq"),
        btn("↓", "아래로", () => move(where, i, 1), i === last, "sq"),
        btn(where === "local" ? "→글로벌" : "→이 도구", where === "local" ? "글로벌로 옮기기" : "이 도구로 옮기기", () => transfer(where, i)),
        btn("✕", "이 태그 지우기", () => askDelete(where, i), false, "sq")));
  }

  // ---- 동작 ----
  async function setField(where, key, field, value) {
    const e = rows(where).find((x) => x.key === key);
    if (!e) return;
    e[field] = String(value || "").trim();
    await save();
  }

  async function move(where, i, d) {
    sync();
    const list = rows(where), j = i + d;
    if (!(i >= 0 && i < list.length && j >= 0 && j < list.length)) return;
    [list[i], list[j]] = [list[j], list[i]];
    fill();
    await save();
  }

  /** 글로벌 ↔ 로컬 옮기기(같은 색이 저쪽에 있으면 그 줄을 바꾼다) */
  async function transfer(where, i) {
    sync();
    const src = rows(where), other = where === "local" ? "global" : "local";
    if (!(i >= 0 && i < src.length)) return;
    const [e] = src.splice(i, 1);
    const dst = rows(other);
    dst.splice(0, dst.length, ...dst.filter((x) => x.key !== e.key), e);
    fill();
    await save("옮겼습니다: " + (e.name || colorName(e.key)));
  }

  async function addEntry(where, key, name = "") {
    const k = /^#[0-9a-f]{6}$/i.test(key) ? key.toLowerCase() : tags.builtin.some((b) => b.key === key) ? key : null;
    if (!k) { say("색은 #rrggbb 로", true); return null; }
    sync();
    const list = rows(where);
    if (list.some((x) => x.key === k)) { say("이미 있는 색입니다", true); return null; }
    const nm = String(name || "").trim().slice(0, tags.limits.name ?? 30);
    list.push({ key: k, name: nm, desc: "", hex: /^#/.test(k) ? k : tags.builtin.find((b) => b.key === k)?.hex });
    fill();
    await save("추가했습니다: " + (nm || colorName(k)));
    return k;
  }

  async function addColor(where) {
    const k = await addEntry(where, colorIn.value, nameIn.value);
    if (k) nameIn.value = "";
  }

  /** ✕ — 기본 색이거나 다른 쪽(글로벌/다른 도구)에도 있는 색이면 태그 줄만 지운다. 사용자 색이 더 없으면 쓰는 곳 수를 보이고 [지우기 — 라벨 없음으로]/[취소] 줄을 같은 창 안에 펼친다 */
  async function askDelete(where, i) {
    sync();
    const list = rows(where);
    if (!(i >= 0 && i < list.length)) return;
    const k = list[i].key;
    const elsewhere = (where !== "global" && tags.global.some((x) => x.key === k))
      || SCOPE_KEYS.some((s) => !(where === "local" && s === cur) && (tags.local[s] || []).some((x) => x.key === k));
    if (tags.builtin.some((b) => b.key === k) || elsewhere) {
      list.splice(i, 1);
      fill();
      await save("태그를 지웠습니다(색·항목 라벨은 그대로)");
      return;
    }
    let n;
    try { n = await labelsUsage(k); } catch (e) { say("쓰는 곳을 세지 못했습니다: " + e, true); return; }
    confirmBox.replaceChildren(
      h("p", { class: "tg-warn", text: `사용자 색 ${k} 를 지웁니다 — 쓰는 곳 ${n.total}개(할 일 ${n.todo} · 바로가기 ${n.shortcuts} · 탭 ${n.tabs})는 라벨 없음이 됩니다.` }),
      h("div", { class: "tg-confirm-b" },
        h("button", { type: "button", class: "btn", text: "지우기 — 라벨 없음으로", onclick: () => remove(where, k) }),
        h("button", { type: "button", class: "btn ghost", text: "취소", onclick: () => { confirmBox.hidden = true; } })));
    confirmBox.hidden = false;
  }

  /** 사용자 색 지우기 — 쓰는 곳을 라벨 없음으로(Rust: 할 일·메모·바로가기·탭 색, 열린 작업 공간 사본 포함) 하고 그 태그 줄을 뺀다 */
  async function remove(where, key) {
    sync();
    const before = JSON.parse(JSON.stringify({ global: tags.global, local: tags.local }));
    let out;
    try { out = await labelsClearUsage(key); } catch (e) { say(`색을 지우지 못했습니다: ${e}. 이미 정리된 항목이 있을 수 있습니다. 다시 시도하세요.`, true); return; }
    if (out.view?.ws) setView(out.view);                 // 탭 색이 바뀐 작업 공간
    const list = rows(where);
    list.splice(0, list.length, ...list.filter((x) => x.key !== key));
    const ok = await save(`지웠습니다 — 라벨 없음으로 바꾼 곳 ${out.usage.total}개`);
    if (!ok) { tags.global = before.global; tags.local = before.local; fill(); return; }
    confirmBox.hidden = true;
    fill();
  }

  async function setScope(s) {
    sync();
    cur = SCOPE_KEYS.includes(s) ? s : "shortcuts";
    confirmBox.hidden = true;
    fill();
  }

  /** 껍데기가 설정을 바꿨다(`hub:settings-changed`) — 열려 있는 목록을 새 값으로 바꾼다. 안 그러면 이 창의 다음 저장(목록 통째)이 옛 목록을 다시 써서 바뀐 태그를 덮는다.
   *  저장이 도는 중이면 끝난 뒤에 하고, 쓰다 만 칸의 글은 새 목록 위에 그대로 얹는다(`sync()` 와 같은 뜻 — 저장은 칸을 떠날 때) */
  async function reload() {
    if (!el.isConnected) { document.removeEventListener("hub:settings-changed", onSettings); return; }
    if (pending) { stale = true; return; }
    stale = false;
    const typed = inputs.filter((x) => x.input.isConnected).map((x) => ({ ...x, v: x.input.value.trim() }))
      .filter((x) => x.v !== (rows(x.where).find((r) => r.key === x.key)?.[x.field] || ""));   // 쓰다 만 칸만(모델과 같은 칸은 새 값을 따른다)
    let fresh;
    try { fresh = await labelsTagsGet(); } catch { return; }
    if (pending || !el.isConnected) { stale = true; return; }
    if (sig(fresh) === sig(tags) && !typed.length) return;
    tags = fresh;
    for (const { where, key, field, v } of typed) { const e = rows(where).find((x) => x.key === key); if (e) e[field] = v; }
    fill();
  }
  const onSettings = () => { reload(); };
  document.addEventListener("hub:settings-changed", onSettings);

  const ready = labelsTagsGet().then((v) => { tags = v; fill(); }).catch((e) => say("태그를 읽지 못했습니다: " + e, true));
  return { el, ready, setScope, flush: async () => { if (sync()) await save(); await chain; }, get tags() { return tags; } };
}

/** 라벨 메뉴 맨 아래 [태그 관리…] — 그 도구의 로컬 칸 + 글로벌을 작은 창에 띄운다(Esc·[닫기]). scope 가 없으면 도구를 고르는 칸을 둔다 */
export function openTagManager(scope = null) {
  if (document.querySelector(".scrim.tg-scrim")) return null;
  const prev = document.activeElement;
  let page;
  const done = async () => {
    document.removeEventListener("keydown", onKey, true);
    await page.flush();                                   // 쓰다 만 이름·설명을 잃지 않게(원본: 칸을 떠나면 저장)
    leaveModal(scrim);
    if (prev && prev.focus && prev.isConnected) prev.focus();
  };
  const onKey = (e) => {
    if (isImeKeyEvent(e)) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); done(); }   // Enter 는 닫지 않는다 — 입력칸에서는 그 칸의 저장 몫
  };
  const body = h("div", { class: "tg-body" });
  const close = h("button", { type: "button", class: "btn pri", text: "닫기", onclick: done });
  const dlg = h("div", { class: "dialog tg-dialog", role: "dialog", "aria-modal": "true", "aria-label": "태그 관리", "data-motion": "pop" },
    h("h2", { text: "태그 관리" }), body, h("div", { class: "df" }, close));
  const scrim = h("div", { class: "scrim tg-scrim", "data-motion": "fade" }, dlg);
  document.addEventListener("keydown", onKey, true);
  document.body.append(scrim);
  page = buildTagPage(body, { scope: scope ?? "shortcuts", scopePick: scope === null });
  page.ready.then(() => { dlg.querySelector("h2").textContent = "태그 관리 — " + (scope === null ? "전체" : page.tags.scopes.find((s) => s.key === scope)?.label ?? ""); });
  close.focus();
  return page;
}
