// 할 일 관리 — 화면 틀(컨트롤러). 규칙·자료는 모두 Rust(`todo_call`)에 있고, 여기는 페이지 전환·머리 줄·되돌리기·2초 점검·저장 시점만 맡는다.
// 원본 ui/tabs/todo.py 의 TodoTab(`_build`·`show`·`refresh`·`reload`·`poll`·`undo`·`redo`)에 해당. 시계(탭 안 여섯 자리·바탕화면)는 `clock.js`(R0707) — 머리 줄 [플로팅 ▾] 의 시계 항목은 W8(`float/menu.js`)이 바탕화면 시계를 켠다.
import { h, modalOpen, typing, isImeKeyEvent } from "../../dom.js";
import { openMenu, closeMenu, blockNativeContextMenu } from "../../menu.js";
import { makePop } from "../../pop_menu.js";
import { info } from "../../dialog.js";
import { loadLabels } from "../../labels.js";
import { rpc } from "./rpc.js";
import { History, entryOf } from "./history.js";
import { createKanban } from "./kanban.js";
import { createCalendar } from "./calendar.js";
import { createTrash, createBoard, openReport } from "./misc.js";
import { createSchedule, createMeeting, createBand, openPlanItem } from "./plan.js";
import { createMemo } from "./memo.js";
import { createClock } from "./clock.js";
import { openTaskDialog } from "./task_dialog.js";
import { taskLabel } from "./task_menu.js";
import { createFilter } from "./filter.js";
import { createBar } from "./bar.js";

const PAGES = [["kanban", "칸반"], ["calendar", "달력"], ["schedule", "일정"], ["meeting", "회의"], ["memo", "메모"]];
const LINE_PAGES = ["kanban", "calendar", "schedule"];             // 줄이 좁아도 남는 페이지 — 회의·메모는 자리가 있을 때만 줄에 나온다(bar.js), 휴지통·보드 설정은 늘 뜨는 메뉴에
const MENU_PAGES = [["trash", "휴지통"], ["board", "보드 설정"]];
const POLL_MS = 2000;                                              // 원본 POLL_SEC
const SAVED_KEYS = ["page", "hide_done", "calendar_view", "meeting_band_open", "schedule_filter_open", "notes_project", "menu_pinned", "filters", "filter_active"];

export async function buildTodo(parent, ctx) {
  blockNativeContextMenu();
  const set = await ctx.section().catch(() => ({}));
  const app = {
    ctx, set, st: null, hist: new History(), page: null, pages: {}, loading: false, disposed: false, busy: 0, lateIds: [],
    labels: await loadLabels("todo").catch(() => null),
  };
  const root = h("div", { class: "t-todo" });
  parent.append(root);

  // ───── 규칙 호출·결과 처리 ─────
  /** 규칙 호출. 실패하면 상태 줄에 알리고 null(원본은 예외를 상태 줄로) */
  app.call = async (name, args = {}) => {
    try { return await rpc(name, args); } catch (e) { ctx.say(String(e), "error"); return null; }
  };
  app.say = (text, level = "") => ctx.say(text, level);
  /** 설정 한 칸 저장(저장하지 않고 기억만 하는 값은 넘기지 않는다) — 실패하면 상태 줄 오류 */
  app.save = async (values, { replace = false } = {}) => {
    try { const sec = await (replace ? ctx.replace(values) : ctx.save(values)); Object.assign(app.set, sec && typeof sec === "object" ? sec : values); }
    catch (e) { ctx.say(`설정을 저장하지 못했습니다 — ${e}`, "error"); }
  };

  /** 쓰기 결과 처리 — 되돌리기 기록·상태 줄·화면 다시 그리기. 결과가 false(할 일이 없음 등)면 false */
  app.commit = async (r, { board = false, quiet = false, refresh = true, note = "" } = {}) => {
    if (!r) return false;
    if (r === false || r.ok === false || r.skipped) { if (r.error || r.msg) ctx.say(r.error || r.msg, "warn"); return false; }
    if (r.warn) { ctx.say(r.warn, "warn"); return false; }
    if (r.state) app.st = r.state;
    const e = board ? (r.changed ? boardEntry(r) : null) : entryOf(r, app.call);
    if (e) app.hist.push(e);
    if (!quiet && (r.state?.status || r.msg || note)) ctx.say([r.state?.status || r.msg, note].filter(Boolean).join(" — "), note ? "warn" : r.level || "");
    if (refresh) await app.refresh();
    return true;
  };
  const boardEntry = (r) => ({ label: r.msg || "보드",
    undo: () => app.call("put_board", { want: r.before, expect: r.after, verb: "되돌림" }), redo: () => app.call("put_board", { want: r.after, expect: r.before, verb: "다시 함" }) });
  /** 쓰기 명령 한 번 + 처리 */
  app.run = async (name, args = {}, opts) => app.commit(await app.call(name, args), opts);

  const undoWith = async (take) => {
    if (!app.hist.canUndo) { ctx.say("되돌릴 작업이 없습니다"); return; }
    await flushPage();
    const r = await take();
    if (r) { const x = r.result; ctx.say(x?.state?.status || x?.msg || `되돌림: ${r.label}`, x?.skipped ? "warn" : "ok"); if (x?.state) app.st = x.state; await app.refresh(); }
  };
  app.undo = () => undoWith(() => app.hist.undo());
  app.undoEntry = (e) => undoWith(() => app.hist.undoEntry(e));
  app.redo = async () => {
    if (!app.hist.canRedo) { ctx.say("다시 할 작업이 없습니다"); return; }
    await flushPage();
    const r = await app.hist.redo();
    if (r) { const x = r.result; ctx.say(x?.state?.status || x?.msg || `다시 함: ${r.label}`, x?.skipped ? "warn" : "ok"); if (x?.state) app.st = x.state; await app.refresh(); }
  };

  // ───── 머리 줄 ─────
  const pageBtns = {};
  const mkPage = ([key, label]) => (pageBtns[key] = h("button", { type: "button", class: "btn", text: label, "data-page": key, onclick: () => app.show(key) }));
  const goto = async (key) => { pop.done(); await app.show(key); };
  const mkMenuPage = ([key, label]) => (pageBtns[key] = h("button", { type: "button", class: "btn", text: label, "data-page": key, onclick: () => goto(key) }));
  const foldBtn = h("button", { type: "button", class: "btn on", title: "페이지 바꾸기", "aria-haspopup": "menu", onclick: () => openMenu(foldBtn, PAGES.map(([k, text]) => ({ text, mark: k === app.page, onClick: () => goto(k) }))) });   // 줄이 아주 좁을 때 보기 단추들을 하나로
  const hereBtn = h("button", { type: "button", class: "btn on", hidden: true, "aria-current": "page", title: "지금 보는 페이지" });   // 메뉴에 든 페이지를 보는 동안 줄에 이름을 보인다 — 필터 뒤에 두어 앞 단추들이 밀리지 않게
  const newBtn = h("button", { type: "button", class: "btn pri", text: "+ 새 할 일", title: "새 할 일", "aria-label": "새 할 일", onclick: () => app.newTask() });
  const reportBtn = h("button", { type: "button", class: "btn", text: "업무 보고서", title: "그날 완료한 할 일을 모아 복사합니다", onclick: () => { pop.done(); openReport(app); } });
  const warnBtn = h("button", { type: "button", class: "btn", text: "경고", hidden: true, onclick: () => showWarnings() });
  const helpBtn = h("button", { type: "button", class: "btn sq", text: "?", title: "도움말", "aria-label": "도움말", onclick: async () => {
    const r = await app.call("help", { page: app.page });
    if (r) info("할 일 관리 사용법", r.text);
  } });
  const isLine = ([k]) => LINE_PAGES.includes(k);
  const lineBtns = PAGES.filter(isLine).map(mkPage), moreBtns = PAGES.filter((p) => !isLine(p)).map(mkMenuPage), menuBtns = MENU_PAGES.map(mkMenuPage);
  app.filter = createFilter(app);   // 태그 필터(칸반·달력·일정·회의)
  const filterBox = h("section", { class: "td-pop-sec" }, h("div", { class: "td-lab-t", text: "필터" }), app.filter.el);
  const linePages = h("div", { class: "td-pages", role: "tablist" }), menuPages = h("div", { class: "td-pages" });
  const pop = makePop(ctx, { root, title: "할 일 메뉴", text: "메뉴", tip: "필터·회의·메모·업무 보고서·휴지통·보드 설정", cls: "td-pop", pinned: !!set.menu_pinned, head: [helpBtn], body: [
    filterBox,
    h("section", { class: "td-pop-sec" }, h("div", { class: "td-lab-t", text: "페이지" }), menuPages),
    h("div", { class: "td-acts" }, reportBtn)] });
  const strip = h("div", { class: "td-ckline" });   // 시계 자리 — 탭 줄에 겹쳐 놓는다(bar.js)
  const head = h("div", { class: "td-head" },
    linePages, hereBtn,
    h("div", { class: "td-grow" }),
    h("div", { class: "td-acts" }, newBtn, warnBtn, pop.btn), strip);
  const band = createBand(app);
  const body = h("div", { class: "td-body" });
  root.prepend(head, band.el, body);
  // 칸이 좁으면 모습(level)을 바꿔 한 줄을 지킨다 — 어느 모습을 고를지는 bar.js, 모습마다 무엇을 놓을지는 여기
  const pagesOf = (l) => (l.fold ? [foldBtn] : [...lineBtns, ...(l.more ? moreBtns : [])]);
  const hereShown = (l) => !l.fold && !(l.more ? PAGES.map(([k]) => k) : LINE_PAGES).includes(app.page);
  /** 메뉴 단추 글자 — 필터가 메뉴 안에 있으면서 거르는 중이면 왜 덜 보이는지 한 줄에서 알 수 있게 */
  const popText = (l) => {
    const on = l.filter || app.filter.el.hidden ? [] : [app.filter.active()?.name, app.filter.lateOn() ? "지난 것" : ""].filter(Boolean);
    return on.length ? `필터: ${on.join("·")}` : "메뉴";
  };
  let popKey = "";
  const updateHead = () => { paintHead(bar.level()); bar.arrange(); };
  const paintHead = (l) => {
    const n = app.st?.warnings?.length || 0;
    warnBtn.hidden = !n; warnBtn.textContent = `경고 ${n}`; warnBtn.classList.toggle("on", !!n);
    for (const [k, b] of Object.entries(pageBtns)) b.classList.toggle("on", k === app.page);
    for (const b of lineBtns) { b.setAttribute("role", "tab"); b.setAttribute("aria-selected", String(b.dataset.page === app.page)); }
    const here = pageBtns[app.page]?.textContent || "";
    hereBtn.hidden = !hereShown(l); hereBtn.textContent = here; foldBtn.textContent = `${here} ▾`;
    filterBox.hidden = l.filter || app.filter.el.hidden;
    pop.setText(popText(l));
    // 필터가 메뉴 안에 있으면 글자가 페이지마다 다르다("필터: 업무" ↔ "메뉴") — 넓은 쪽 폭을 지켜 옆의 [+ 새 할 일] 이 움직이지 않게
    const key = JSON.stringify([l, app.set.filter_active, app.filter.late(), document.documentElement.style.getPropertyValue("--k")]);
    if (key !== popKey) { popKey = key; pop.btn.style.minWidth = ""; }
    if (!l.filter) pop.btn.style.minWidth = `${pop.btn.offsetWidth}px`;
  };
  const newText = (l) => (l.fold ? "+" : "+ 새 할 일");
  const copy = (e, text = null) => { const c = e.cloneNode(true); if (text !== null) c.textContent = text; return c; };
  const bar = app.bar = createBar({ root, head, strip, clock: () => app.clock, moved: () => pop.place(),   // 고정해 둔 메뉴가 단추를 따라간다
    compose(l) {
      linePages.replaceChildren(...pagesOf(l)); menuPages.replaceChildren(...(l.more ? [] : moreBtns), ...menuBtns);
      if (l.filter) linePages.after(app.filter.el); else filterBox.append(app.filter.el);
      newBtn.textContent = newText(l); newBtn.classList.toggle("sq", !!l.fold);
      paintHead(l);
    },
    parts(l) {
      const nb = copy(newBtn, newText(l)); nb.classList.toggle("sq", !!l.fold);
      const here = copy(hereBtn, "보드 설정"); here.hidden = !!l.fold;   // 가장 긴 이름만큼 늘 비워 둔다 — 페이지를 바꿔도 모습이 달라지지 않게
      return [h("div", { class: "td-pages" }, ...pagesOf(l).map((b) => copy(b))), ...(l.filter ? [app.filter.probe()] : []), here, h("div", { class: "td-acts" }, nb, copy(warnBtn), copy(pop.btn, `${popText(l)} ▾`))];
    } });
  app.clock = await createClock(app, { head: strip, body });   // 탭 안 시계(R0707)

  // 껍데기가 설정을 바꿨다(허브 탭 밖 설정 탭이 보낸 `hub:settings-changed`) — 이 탭이 메모리에 쥔 설정·태그·시계를 새 값으로 바꾼다.
  // 안 그러면 열려 있던 탭의 다음 저장(시계 `persist`·태그 목록 통째 저장)이 옛 값을 다시 써서 바뀐 값을 덮는다.
  const onSettingsChanged = async () => {
    if (app.disposed) return;
    const sec = await ctx.section().catch(() => null);
    if (!sec || app.disposed) return;
    for (const k of Object.keys(app.set)) if (!(k in sec)) delete app.set[k];
    Object.assign(app.set, sec);
    app.labels = await loadLabels("todo").catch(() => app.labels);
    await app.clock?.reload();
    const now = JSON.stringify(app.filter.arg());
    app.filter.render(); updateHead();
    if (now !== app.shownFilter) await app.refresh();
  };
  // 태그 이름·색이 바뀌었다(태그 관리·새 태그) — 필터 줄과 지금 페이지를 새 이름으로
  const onLabels = () => { if (!app.disposed) app.refresh(); };
  window.addEventListener("drawbom:labels", onLabels);
  document.addEventListener("hub:settings-changed", onSettingsChanged);

  async function showWarnings() {
    const ws = app.st?.warnings || [];
    await info(`경고 ${ws.length}건`, ws.length ? ws.join("\n") : "경고가 없습니다.", "warn");
  }

  // ───── 페이지 ─────
  const factories = { kanban: createKanban, calendar: createCalendar, schedule: createSchedule, meeting: createMeeting, memo: createMemo, trash: createTrash, board: createBoard };
  /** 지금 페이지의 미뤄 둔 글을 저장 — 저장했거나 할 것이 없으면 true, 실패(false 를 줌·예외)하면 상태 줄에 알리고 false */
  const flushPage = async () => { try { return (await app.pages[app.page]?.flush?.()) !== false; } catch (e) { ctx.say(String(e), "error"); return false; } };
  app.show = async (key, save = true) => {
    if (!factories[key]) key = "kanban";
    if (key !== app.page && app.pages[app.page]?.leave) { if ((await app.pages[app.page].leave()) === false) return false; }
    if (!app.pages[key]) { app.pages[key] = factories[key](app); app.pages[key].el.hidden = true; body.append(app.pages[key].el); }
    app.page = key;
    for (const [k, p] of Object.entries(app.pages)) p.el.hidden = k !== key;
    if (save && app.set.page !== key) app.save({ page: key });
    app.filter.render(); updateHead();
    await app.refresh();
    return true;
  };

  /** 지금 페이지를 규칙에서 다시 읽어 그린다(상태·띠 포함) */
  app.refresh = async () => {
    if (app.disposed) return;
    if (app.loading) { app.again = true; return; }
    app.loading = true;
    try {
      do {
        app.again = false;
        const st = await app.call("state", { filter: app.filter.arg() });
        if (st) { app.st = st; app.lateIds = st.late; }
        app.filter.render(); updateHead();
        app.shownFilter = JSON.stringify(app.filter.arg());
        await band.render();
        await app.pages[app.page]?.render();
      } while (app.again);
    } catch (e) { ctx.say(`화면을 그리지 못했습니다 — ${e}`, "error"); } finally { app.loading = false; }
  };

  app.labelOf = (tid, pos) => taskLabel(app, tid, pos);
  app.gotoMeeting = async (mid) => { if (await app.show("meeting")) await app.pages.meeting.open(mid); };
  app.gotoTask = async (tid) => {
    app.selected = tid;
    if (app.filter.lateOn() && !app.lateIds.includes(tid)) await app.filter.setLate(false);
    if (app.filter.active() && !app.filter.covers((await app.call("task_get", { tid }))?.task?.label)) await app.filter.apply("");   // 가려는 카드를 필터가 숨기면 전체로
    await app.show("kanban");
  };
  app.newTask = (defaults = {}) => openTaskDialog(app, { defaults: { label: app.filter.defaultLabel(), ...defaults } });
  app.editTask = (tid, opts = {}) => openTaskDialog(app, { tid, ...opts });

  // ───── 2초마다 밖에서 바뀐 파일 점검(원본 `_tick`→`poll`) ─────
  const poll = async () => {
    if (app.disposed || !ctx.visible() || document.hidden || app.busy || app.loading || !app.st) return;
    let r;
    try { r = await rpc("poll", { sig: app.st.sig }); } catch { return; }
    if (!r) return;
    if (r.tasks || r.plan || r.notes || r.today !== app.st.today) { await app.pages[app.page]?.external?.(r); await app.refresh(); }
  };
  const timer = setInterval(poll, POLL_MS);

  // ───── 단축키 — Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z (입력칸에서는 그 칸 몫). Ctrl+H(메뉴 띄우기)는 틀이 듣는다 — ctx.setFold ─────
  const onKey = (e) => {
    if (!ctx.visible() || isImeKeyEvent(e) || modalOpen()) return;
    if (!(e.ctrlKey || e.metaKey)) return;
    const k = e.key.toLowerCase();
    if (typing()) return;
    if (k === "z" && !e.shiftKey) { e.preventDefault(); app.undo(); }
    else if (k === "y" || (k === "z" && e.shiftKey)) { e.preventDefault(); app.redo(); }
  };
  document.addEventListener("keydown", onKey);

  // 종료 때 저장(원본 `close`): 미뤄 둔 메모·회의 입력을 지금 저장한다. 실패하면 throw → 틀이 [그래도 종료] 를 묻는다(탭 안에서는 껍데기가 이 탭을 앞에 낸다).
  // 저장(`save`)과 마무리(글 칸 닫기 = `flush`)를 나눈다 — 껍데기의 종료·업데이트 '준비' 단계는 저장만 불러, 다른 탭 때문에 종료가 접혀도 쓰던 글 칸이 닫히지 않는다.
  ctx.addExit("저장", async () => { for (const p of Object.values(app.pages)) await (p.save ?? p.flush)?.call(p, true); }, { save: true });
  ctx.addExit("글 칸 닫기", async () => { for (const p of Object.values(app.pages)) await p.flush?.(true); });

  const dispose = () => {
    if (app.disposed) return;
    app.disposed = true; clearInterval(timer); bar.dispose(); app.clock?.dispose(); document.removeEventListener("keydown", onKey); document.removeEventListener("hub:settings-changed", onSettingsChanged); window.removeEventListener("drawbom:labels", onLabels); closeMenu();
    for (const p of Object.values(app.pages)) { try { p.dispose?.(); } catch (e) { console.error(e); } }
  };
  ctx.onDispose(dispose);

  // 시작: 저장한 페이지를 되살린다
  await app.show(factories[set.page] ? set.page : "kanban", false);
  return { dispose, editTask: app.editTask, openPlan: (kind, id) => openPlanItem(app, kind, id), showPage: (p) => app.show(p), page: (p) => app.pages[p] ?? null, setClockPos: (pos) => app.clock?.setPos(pos), clockPos: () => app.clock?.pos() ?? null };   // editTask = 알람 [열기] · openPlan·showPage = ErgoDesigner 링크(web/js/ergolink.js) · setClockPos = 바탕화면 시계 메뉴 [위치](web/js/float/main.js)
}
