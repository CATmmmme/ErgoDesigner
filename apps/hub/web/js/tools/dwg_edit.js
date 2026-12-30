// 도면 수정 — 화면 본체. 원본 `ui/tabs/dwg_edit.py`(DwgEditTab)·`ui/tabs/dwg_edit_rules.py`(RuleDialog)의 화면 동작을 옮겼다.
// 규칙(도면 판정·AutoCAD 로 고치기·결과 엑셀·규칙 파일·표 줄 글)은 모두 Rust(`drawbom-core` tools/dwg_edit, 명령 `dwg_edit_*`)이고 여기는 받은 모양을 그리기만 한다.
// 이 도구는 상태가 없다 — 화면이 표 줄·결과를 들고 있다가 `dwg_edit_view` 에 넘겨 글·거르기를 받는다. 오래 걸리는 미리 보기·실행은 `dwg_edit:progress` 이벤트로 진행을 받고 [중지] 로 멈춘다.
// 이 파일과 `css/tools/dwg_edit.css`·`js/tools/bom_kit/`·`crates/hub-plugin/src/tools/dwg_edit.rs`·`crates/core/src/tools/dwg_edit/` 만 고친다.
import { h, isImeKeyEvent } from "../dom.js";
import { leaveModal } from "../motion.js";
import { invoke, listen, shellOpen } from "../api.js";
import { toolRoot, btn, helpButton, combo, makePulse, makeTable, dropZones, pathRow, basename } from "./bom_kit/kit.js";
import { makePop } from "../pop_menu.js";

const TITLE = "도면 수정";
// 표 열(원본 TABLE_COLS) — 폭이 없으면 늘어나는 열
const COLS = [["결과", 110], ["도면", null], ["원래 형식", 150], ["이유", null]].map(([label, w]) => ({ label, w }));
const MATCH = "일치";   // 규칙 표에서 고르기 칸으로 그리는 열(원본 MATCH)

export async function build(parent, ctx) {
  const meta = await invoke("dwg_edit_meta");
  const sec = await ctx.section();
  const kinds = meta.kinds;
  const kindOf = () => kinds.find((k) => k.name === kindBox.value) || kinds[0];
  // 표 상태 — 통째로 갈아 끼운다. folder = 표가 나온 때의 폴더(실행 = 결과 폴더, 미리 보기 = 도면 폴더)
  let cur = { rows: [], preview: false, result: null, folder: "" };
  let running = false;
  let closed = false;
  let seq = 0;
  let rulesDialog = null;

  const root = toolRoot(parent, "t-dwg-edit");

  // ---- 화면 만들기
  const pulse = makePulse();
  const kindBox = combo(kinds.map((k) => k.name), kinds.some((k) => k.name === sec.kind) ? sec.kind : kinds[0].name, () => { buttons(); names(); }, "작업"); // 지난번 고른 작업(R0714 상태 기억 — 없는 이름이면 첫 작업)
  const rulesBtn = btn("규칙 편집…", () => editRules());
  const srcRow = pathRow({ label: "① 도면 폴더", value: String(sec.src_dir || ""), title: "도면 폴더 고르기", onChange: () => names() });
  const outRow = pathRow({ label: "② 결과 폴더", value: String(sec.out_dir || ""), title: "결과 폴더 고르기", onChange: () => names() });
  const menu = h("div", { class: "bk-menu" },
    h("div", { class: "bk-bar" },
      h("span", { class: "bk-lbl", text: "작업" }), kindBox.el, rulesBtn,
      h("span", { class: "de-note", text: "도면 폴더는 읽기만 합니다 — 원본은 고치지 않습니다" })),
    srcRow.el, outRow.el);
  const previewBtn = btn("미리 보기", () => preview());
  const runBtn = btn("실행", () => run(), "pri");
  const stopBtn = btn("중지", () => stop());
  // 한 줄에는 무엇을 어디로 하는지(작업 · 도면 폴더 → 결과 폴더)와 실행 단추만 — 고르기는 뜨는 창에. 폴더를 아직 안 골랐으면 처음부터 띄운다
  const nameEl = h("div", { class: "de-names", "aria-label": "작업과 폴더" });
  const pop = makePop(ctx, { root, title: "작업과 폴더", text: "폴더", tip: "작업·도면 폴더·결과 폴더·규칙", pinned: !!sec.menu_pinned, open: !srcRow.get() || !outRow.get(), cls: "bk-pop de-pop", head: [helpButton(meta.help_title, meta.help)], body: [menu] });
  const bar = h("div", { class: "bk-bar bk-top" }, nameEl, previewBtn, runBtn, stopBtn, pulse.el, h("span", { class: "grow" }), pop.btn);
  function names() {
    const s = srcRow.get(), o = outRow.get();
    nameEl.textContent = `${kindBox.value} · ${s ? basename(s) : "도면 폴더 없음"} → ${o ? basename(o) : "결과 폴더 없음"}`;
    nameEl.title = `작업: ${kindBox.value}\n도면 폴더: ${s || "-"}\n결과 폴더: ${o || "-"}`;
  }
  names();

  const filterBox = combo(["전체"], "전체", () => refresh(), "거르기");
  const sumEl = h("div", { class: "bk-sum" });
  const filterBar = h("div", { class: "bk-bar" }, h("span", { class: "bk-lbl", text: "거르기" }), filterBox.el, sumEl);
  const table = makeTable(ctx, { name: "result", columns: COLS, label: "도면 수정 결과" });
  const openDirBtn = btn("결과 폴더 열기", () => openFolder());
  const openXlsBtn = btn("결과 엑셀 열기", () => openExcel());
  const openBar = h("div", { class: "bk-bar" }, openDirBtn, openXlsBtn);
  root.prepend(bar, h("div", { class: "bk-sep" }), filterBar, table.el, openBar);

  // 폴더 줄에 폴더를 끌어놓기 — 폴더 하나만 받는다(원본 PathRow.accept_drop). 도는 동안은 줄이 잠겨 있어 받지 않는다
  const folderZone = (row) => ({ el: row.el, accept: async (paths) => {
    if (running) return false;
    const p = await invoke("dwg_edit_drop_folder", { paths });
    if (!p) return false;
    row.set(p); names();
    return true;
  } });
  dropZones(ctx, root, () => [folderZone(srcRow), folderZone(outRow)], null, () => pop.open());   // 폴더를 끌고 들어오면 놓을 줄이 보이게 창을 띄운다

  // ---- 설정(폴더 둘) — 끝날 때와 작업을 시작할 때 저장
  const saveState = () => ctx.save({ src_dir: srcRow.get(), out_dir: outRow.get(), kind: kindBox.value });
  const saveQuiet = () => saveState().catch((e) => ctx.say(`설정을 저장하지 못했습니다 — ${e}`, "error"));
  ctx.addExit("설정", saveState, { auto: true });

  // ---- 진행(Rust 가 보내는 이벤트 — 이 탭 것만)
  let off = null;
  listen("dwg_edit:progress", (p) => { if (p && p.tab === ctx.id && running && !closed) pulse.set(p.frac, p.text); }).then((f) => { if (closed) f(); else off = f; }, () => {});

  /** 도는 동안은 [중지]만 — 폴더 줄·[찾아보기]·끌어놓기·작업 칸·[규칙 편집…]도 잠근다(끝난 결과가 바뀐 폴더 것처럼 보이지 않게, 원본 _buttons) */
  function buttons() {
    const idle = !running;
    previewBtn.disabled = runBtn.disabled = kindBox.el.disabled = !idle;
    srcRow.enable(idle); outRow.enable(idle);
    rulesBtn.disabled = !(idle && kindOf().section);
    stopBtn.disabled = idle;
    openDirBtn.disabled = !cur.result;
    openXlsBtn.disabled = !(cur.result && cur.result.엑셀);
  }

  // ---- 표·요약 — 거르기 항목은 미리 보기/실행에 따라 다르다
  async function refresh() {
    const mine = ++seq;
    const v = await invoke("dwg_edit_view", { rows: cur.rows, preview: cur.preview, filter: filterBox.value, result: cur.result, folder: cur.folder });
    if (mine !== seq) return v.summary;
    filterBox.setItems(v.items, v.filter);
    table.setRows(v.rows.map((r) => ({ cells: r.values, tone: r.bad ? "bad" : "dim" })));   // 오류·사람 확인 필요는 경고색, 그 밖은 흐린색
    sumEl.textContent = v.summary; sumEl.hidden = !v.summary;
    buttons();
    return v.summary;
  }
  function show(rows, folder, result = null, previewing = false) {
    cur = { rows, preview: previewing, result, folder };
    return refresh();
  }

  // ---- 작업(미리 보기·실행)
  /** 도는 상태를 먼저 세운 뒤 일을 한다 — 두 번 눌러도 한 번만 시작. 명령이 오류 글을 던지면 상태 줄에(폴더·AutoCAD·규칙 파일 문제도 같다) */
  async function start(name, work) {
    running = true;
    pulse.pulse(`${name} 중…`);
    buttons();
    saveQuiet();
    try { await work(); }
    catch (e) { if (!closed) ctx.say(String(e), "error"); }
    finally { running = false; if (!closed) { pulse.stop(""); buttons(); } }
  }

  async function preview() {
    if (running) return null;
    const src = srcRow.get();
    if (!src) { ctx.say("① 도면 폴더를 고르세요.", "warn"); return null; }
    const kind = kindBox.value;
    return start("미리 보기", async () => {
      const r = await invoke("dwg_edit_preview", { tab: ctx.id, src, kind });
      if (closed) return;
      if (r.cancelled) { ctx.say("미리 보기 — 멈췄습니다", "warn"); return; }
      const sum = await show(r.rows, src, null, true);
      if (!closed) ctx.say(r.rows.length ? sum : "도면 폴더에 DWG 파일이 없습니다", r.rows.length ? "ok" : "warn");
    });
  }

  async function run() {
    if (running) return null;
    const src = srcRow.get(), out = outRow.get();
    if (!src || !out) { ctx.say("① 도면 폴더와 ② 결과 폴더를 고르세요.", "warn"); return null; }
    const kind = kindBox.value;
    return start("실행", async () => {
      // [중지] 하면 하던 도면까지 끝낸 결과가 온다(원본 on_cancel → handle.result) — 그대로 보여 주고 다시 [실행]하면 이어서
      const r = await invoke("dwg_edit_run", { tab: ctx.id, src, out, kind });
      if (closed) return;
      await show(r.rows, out, r.result, false);
      if (!closed) ctx.say(r.status.text, r.status.level);
    });
  }

  async function stop() {
    if (!running) return;
    try { await invoke("dwg_edit_stop", { tab: ctx.id }); } catch (e) { ctx.say(String(e), "error"); return; }
    ctx.say("하던 도면까지 끝내고 멈춥니다");
  }

  async function openFolder() { return !!cur.result && (await shellOpen(cur.folder)); }   // 실행한 결과 폴더(뒤에 칸을 바꿔도)
  async function openExcel() { return !!(cur.result && cur.result.엑셀) && (await shellOpen(cur.result.엑셀)); }

  // ---- 규칙 편집 창(원본 RuleDialog) — 고른 작업의 규칙만 표로 고치고, 저장은 Rust 가 파일을 다시 읽어 그 구역만 바꾼다
  /** 규칙 파일을 못 읽으면 열지 않는다(다른 작업의 규칙을 덮어쓰지 않게) */
  async function editRules() {
    if (running || rulesDialog) return null;
    const kind = kindOf();
    if (!kind.section) return null;
    let rows;
    try { rows = await invoke("dwg_edit_rules_load", { kind: kind.name }); } catch (e) { ctx.say(String(e), "error"); return null; }
    if (closed) return null;
    rulesDialog = openRules(kind, rows);
    return rulesDialog;
  }

  function openRules(kind, rows0) {
    const section = kind.section, spec = meta.rules[section], cols = spec.columns;
    let cells = [];                      // 줄마다 칸 요소(입력 칸·고르기 칸)
    const prev = document.activeElement;
    const grid = h("div", { class: "dr-grid" });
    grid.style.setProperty("--dr-cols", `repeat(${cols.length}, minmax(0, 1fr)) calc(34px * var(--k))`);
    const scroll = h("div", { class: "dr-table", tabindex: "0", role: "grid", "aria-label": `${kind.name} 규칙 표` }, grid);
    const msg = h("div", { class: "dr-msg", role: "status", hidden: true });
    const say = (text, tone = "") => { msg.textContent = text; msg.className = `dr-msg ${tone}`.trim(); msg.hidden = !text; };

    const makeCell = (key, value) => {
      if (key !== MATCH) return h("input", { class: "input dr-c", type: "text", value, spellcheck: "false", "aria-label": cols.find((c) => c[1] === key)[0] });
      const modes = meta.modes.includes(value) || !value ? meta.modes : [...meta.modes, value];   // 낯선 값도 지우지 않고 그대로 둔다
      const sel = h("select", { class: "input dr-c dr-sel", "aria-label": "일치" }, modes.map((m) => h("option", { value: m, text: m })));
      sel.value = value || meta.modes[0];
      return sel;
    };
    const read = () => cells.map((row) => row.map((c) => c.value));
    /** 표를 새로 그린다 */
    const draw = (rows) => {
      cells = [];
      const frag = document.createDocumentFragment();
      frag.append(...cols.map(([head]) => h("div", { class: "dr-h", role: "columnheader", text: head })), h("div", { class: "dr-h", "aria-hidden": "true" }));
      rows.forEach((values, i) => {
        const row = cols.map(([, key], j) => makeCell(key, values[j] ?? ""));
        cells.push(row);
        frag.append(...row, h("button", { type: "button", class: "btn sm sq ghost dr-x", text: "×", title: "이 줄 지우기", "aria-label": "이 줄 지우기", onclick: () => remove(i) }));
      });
      grid.replaceChildren(frag);
    };
    const remove = (i) => { const rows = read(); rows.splice(i, 1); draw(rows); };
    const add = () => { draw([...read(), cols.map(() => "")]); cells[cells.length - 1][0].focus(); scroll.scrollTop = scroll.scrollHeight; };
    const paste = async () => {
      let added;
      try { added = await invoke("dwg_edit_rules_paste", { section }); } catch (e) { say(String(e), "warn"); return 0; }
      if (!added.length) { say("클립보드에 붙여넣을 글이 없습니다", "warn"); return 0; }
      draw([...read(), ...added]);
      say(`${added.length}줄을 더했습니다 — [저장]해야 적용`);
      return added.length;
    };
    const save = async () => {
      const r = await invoke("dwg_edit_rules_save", { section, rows: read() });
      draw(r.rows);   // 빈 줄을 뺀 표 — 검사 글의 줄 번호가 표와 맞게
      if (!r.ok) { say(r.error, "warn"); return false; }
      ctx.say(`규칙 ${r.count}줄 저장`, "ok");
      close();
      return true;
    };

    const onKey = (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); } };
    const dlg = h("div", { class: "dialog wide t-dwg-rules", role: "dialog", "aria-modal": "true", "aria-label": `${kind.name} 규칙`, "data-motion": "pop" },
      h("h2", { text: `${kind.name} 규칙` }),
      h("p", { class: "dr-info", text: spec.info }),
      h("p", { class: "dr-info", text: meta.paste_info }),
      scroll,
      h("div", { class: "dr-bar" }, btn("줄 추가", add), btn("붙여넣기", paste)),
      msg,
      h("div", { class: "df" }, btn("저장", save, "pri"), btn("취소", () => close())));
    const scrim = h("div", { class: "scrim", "data-motion": "fade" }, dlg);
    function close() {
      if (!scrim.isConnected) return;
      document.removeEventListener("keydown", onKey, true);
      leaveModal(scrim);
      if (rulesDialog === api) rulesDialog = null;
      if (prev && prev.focus && prev.isConnected) prev.focus();
    }
    const api = { close, add, paste, save, say, read, get cells() { return cells; } };
    document.addEventListener("keydown", onKey, true);
    document.body.append(scrim);
    draw(rows0);
    (cells[0]?.[0] || dlg.querySelector(".btn")).focus();
    return api;
  }

  ctx.onDispose(() => {
    closed = true;
    if (running) invoke("dwg_edit_stop", { tab: ctx.id }).catch(() => {});   // 하던 도면까지 끝내고 멈춤 — 다시 [실행]하면 이어서
    rulesDialog?.close();
    if (off) off();
  });
  buttons();
  await refresh();
  return {};
}
