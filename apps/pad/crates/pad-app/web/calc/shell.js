// 계산기 팩의 공용 계산 창(R0768): 머리 줄(이름·새 계산·열기·복사·비교·문서) · 자동 저장 · 목록 · 되돌리기 · 끝내기 전 저장. 어느 계산기인지 모른다 —
// 계산 한 건의 편집기는 팩의 화면이 격리 틀(host.js)에서 그리고, 상태는 이 창이 쥔다(틀이 죽어도 마지막 내용이 남는다). 약속 원본: Odyssey work/engineer/ergodesigner/팩-화면-설계.md.
// 계산은 invoke("selector_preview", {tool, input}), 파일은 calcfile_list/read/write/delete. 글은 모두 textContent. 고전 스크립트: window.padCalcShell.
(function (root) {
  "use strict";
  const node = typeof module === "object" && module.exports;
  const F = node ? require("./files.js") : root.padCalcFiles;
  const H = node ? require("./host.js") : root.padCalcHost;
  const L = node ? require("./link.js") : root.padCalcLink;
  const STATUS = { clean: "", pending: "저장 대기", saving: "저장 중…", saved: "저장됨", error: "저장 실패", conflict: "저장 안 됨" };
  /** 화면 상태의 상한(파일 상한과 같다, 설계 3단계). */
  const MAX_STATE = 1 << 20;
  /** 끝내기 전에는 화면의 답을 이만큼만 기다린다 — 껍데기(shellquit.js)가 3초 안에 답을 바란다. */
  const QUIT_WAIT_MS = 1500;
  /** 문서에 넣는 중에 닫으면 이만큼까지 기다린다. */
  const INSERT_WAIT_MS = 10000;
  const NEWER = "이 계산은 더 새 팩으로 만들었습니다 — 팩을 새 판으로 바꾸세요.";

  const sessions = new Map(); // 도구 id → {entry, history, fromRegion} — 창을 닫아도 남는다(저장 못 한 것이 있으면 다시 열 때 그대로)
  let live = null;
  const warned = new Map(); // 끝내기를 한 번 멈춘 계산 → 그때의 판

  /** 글을 치는 칸(제 되돌리기가 있는 것)인가. */
  const textBox = (el) => !!el && (el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && !["checkbox", "radio", "button"].includes(el.type)));
  const isObject = (v) => !!v && typeof v === "object" && !Array.isArray(v);

  /**
   * ctx: {document, screen(calc_screens 의 한 줄: {id, title, tool, src, …}), invoke, returnFocus, docId?(), insertToDoc?(payload), updateInDoc?(regionId, payload), linkedRegion?, fromRegion?, onUnlink?(), notify?(글: 창이 닫힌 뒤의 알림)}.
   * linkedRegion = {docId?, regionId, calcId, title, format, state} — 문서의 카드와 이어진 계산. fromRegion(기본: linkedRegion 이 있으면 참)이면 마지막 계산 대신 그것을 연다(먼저 지금 계산을 저장한다).
   * 그 계산 파일과 문서에 든 내용이 다르면 어느 것을 열지 묻는다. 다른 계산을 열면 연결을 버린다(onUnlink).
   * payload = {docId(단추를 누른 순간의 문서 — 그 문서에만 쓴다), linkCalcId?(갱신: 이어진 카드의 계산 id), calcId, tool, format, title, label, state, card, report}.
   * 넣기·갱신이 {ok:false, error} 를 주면 그 글을 보인다. 돌려주는 값: {panel, state(), idle()}.
   */
  function open({ document = root.document, win = root, screen, invoke, returnFocus = null, docId = () => null, insertToDoc = null, updateInDoc = null, linkedRegion = null, fromRegion = !!linkedRegion, onUnlink = null, notify = () => {}, mountHost = H.mount }) {
    const ce = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
    const button = (cls, text, onclick) => { const b = ce("button", cls, text); b.type = "button"; if (onclick) b.addEventListener("click", onclick); return b; };
    const tool = screen.tool;
    const lastKey = `pad.calc.last.${tool}`;
    let link = linkedRegion; // 넣기에 성공하면 새 영역으로 바뀐다
    const regionKey = (l) => `${l.docId ?? ""}/${l.regionId}`;
    let frame = null, format = 0, seq = 0, shown = null, inserting = null, // shown = 화면이 지금 보이는 계산. 이것이 아닌 계산에는 화면의 답을 담지 않는다
      closed = false, closing = false, jobs = 0, comparing = false;
    let session = sessions.get(tool) ?? null;
    const setSession = (next) => { session = next; if (next) sessions.set(tool, next); else sessions.delete(tool); };
    const mine = (it) => !!it.error || it.tool === tool; // 목록에는 이 계산기의 것과 못 읽는 파일만
    /** 마지막 계산 id. 적은 적이 없으면 null, 일부러 비웠으면 "". */
    const lastId = (value) => {
      try {
        if (value === undefined) return win.localStorage.getItem(lastKey);
        win.localStorage.setItem(lastKey, value);
      } catch { /* 저장소가 막혀 있으면 이번 실행 동안만 기억한다 */ }
      return null;
    };

    const panel = win.padPanel.open({ document, title: screen.title, label: screen.title, className: "wb-calc", returnFocus, onClose: (reason) => {
      if (closing || !frame || !session) { finish(); return true; }
      if (reason === "replace" || reason === "doc") { // 곧바로 닫혀야 한다 — 화면이 이미 알린 내용까지 저장한다(바뀜은 늦어도 0.1초 안에 온다)
        session.entry.flush();
        finish();
        return true;
      }
      closing = true; // 치던 칸까지 받은 뒤 닫는다. 화면이 답하지 않아도 3초 뒤에는 닫힌다. 문서에 넣는 중이면 그것부터(한 번 더 누르면 바로 닫힌다)
      Promise.race([inserting?.catch(() => {}), new Promise((ok) => (inserting ? win.setTimeout(ok, INSERT_WAIT_MS) : ok()))]).then(leave).then(() => panel.close(reason));
      return false;
    } });
    function finish() {
      closed = true;
      frame?.close();
      if (live === api) live = null;
    }

    // ---- 머리 줄 ----
    const nameBox = ce("input", "wb-in calc-title-in");
    nameBox.type = "text";
    nameBox.autocomplete = "off";
    nameBox.spellcheck = false;
    nameBox.dataset.dirty = "1";
    nameBox.setAttribute("aria-label", "계산 이름");
    nameBox.addEventListener("input", () => session?.entry.edit({ name: nameBox.value }));
    const saveText = ce("span", "wb-state calc-save");
    saveText.setAttribute("role", "status");
    const busy = ce("span", "wb-state calc-busy");
    const newBtn = button("wb-btn calc-new", "새 계산", () => work(async () => { if (await leave()) await mount(fresh()); }));
    const openBtn = button("wb-btn calc-openlist", "열기", () => work(showList));
    const copyBtn = button("wb-btn calc-copy", "복사", () => work(copy));
    const cmpBtn = button("wb-btn calc-compare", "비교", () => work(showCompare));
    const insertBtn = insertToDoc && button("wb-btn calc-insert", "문서에 넣기", () => {
      const at = docId(); // 누른 순간의 문서 — 답을 기다리는 사이 바뀌면 쓰지 않는다
      work(() => insert(async (p) => {
        const r = await insertToDoc({ ...p, docId: at });
        if (r?.regionId) link = { docId: r.docId, regionId: r.regionId, calcId: p.calcId };
        return r;
      }, "문서에 넣었습니다"));
    });
    const updateBtn = updateInDoc && button("wb-btn calc-update", "문서의 카드 갱신", () => {
      const at = docId(), target = link;
      work(() => insert(async (p) => {
        if (!target || (target.docId ?? null) !== at) return { ok: false, error: "이 카드는 다른 문서의 것이라 갱신하지 않았습니다" };
        const r = await updateInDoc(target.regionId, { ...p, docId: at, linkCalcId: target.calcId });
        if (r?.ok !== false) link = { ...target, calcId: p.calcId };
        return r;
      }, "문서의 카드를 갱신했습니다"));
    });
    const acts = [newBtn, openBtn, copyBtn, cmpBtn, insertBtn, updateBtn].filter(Boolean);
    panel.head.append(nameBox, saveText, busy, ce("span", "wb-grow"), ...acts, button("wb-btn calc-close", "닫기", () => panel.close("close")));

    const conflict = ce("div", "calc-conflict");
    conflict.setAttribute("role", "alert");
    conflict.hidden = true;
    const conflictText = ce("span");
    const reloadBtn = button("wb-btn calc-reload", "다시 읽기", () => work(reload));
    const saveCopyBtn = button("wb-btn calc-savecopy", "사본으로 저장", () => work(async () => {
      const { entry: e } = session;
      if (!e.missing) await e.saveCopy();
      else {
        if (linked(session)) session.fromRegion = regionKey(link); // 새 파일이 되어도 문서의 그 카드와 이어 둔다
        await e.saveCopy("");
      }
    }));
    conflict.append(conflictText, reloadBtn, saveCopyBtn);
    const note = ce("p", "calc-msg");
    note.setAttribute("role", "status");
    note.hidden = true;
    const cmpBar = ce("div", "calc-cmpbar");
    cmpBar.hidden = true;
    const host = ce("div", "calc-host");
    const viewBox = ce("div", "calc-alt");
    viewBox.hidden = true;
    panel.body.append(conflict, note, cmpBar, host, viewBox);

    const say = (text) => { note.textContent = text; note.hidden = !text; };

    // ---- 되돌리기: 창이 떠 있는 동안 Ctrl+Z/Y 는 계산의 것이다(뒤 문서로 가지 않는다 — app.js 는 창이 있으면 비킨다). 초점이 틀 안이면 화면이 look.key 로 넘긴다 ----
    async function undo(back) {
      if (!frame || !host.isConnected || host.hidden || !session) return;
      if (comparing) return; // 안 보이는 계산을 고치지 않는다
      const to = session.history.step(back);
      if (to === undefined) return;
      session.entry.edit({ ...to, blank: F.same(to.data, session.first) });
      await show(back ? "undo" : "redo").catch((e) => say(e.message));
    }
    function undoKey(e) {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const k = e.key.toLowerCase();
      const back = k === "z" && !e.shiftKey;
      if (!back && k !== "y" && !(k === "z" && e.shiftKey)) return;
      const el = document.activeElement;
      if (textBox(el) && panel.el.contains(el) && (el.value !== (el.dataset.base ?? el.value) || (!back && el.dataset.undone))) return; // 치던 글은 칸이 먼저 되돌린다
      e.preventDefault();
      e.stopPropagation();
      undo(back);
    }
    document.addEventListener("keydown", undoKey, true);
    panel.onClose(() => document.removeEventListener("keydown", undoKey, true));
    // 칸에 '치던 글'이 있나: 초점을 받았거나 확정한 때의 글(dataset.base)과 견준다
    panel.el.addEventListener("focusin", (e) => { if (textBox(e.target)) e.target.dataset.base = e.target.value; });
    panel.el.addEventListener("change", (e) => { if (textBox(e.target)) { e.target.dataset.base = e.target.value; delete e.target.dataset.undone; } }, true);
    panel.el.addEventListener("input", (e) => {
      if (!textBox(e.target)) return;
      if (e.inputType === "historyUndo") e.target.dataset.undone = "1";
      else if (e.inputType !== "historyRedo") delete e.target.dataset.undone;
    }, true);

    /** 머리 단추의 일 하나. 겹쳐 누르면 무시한다. */
    async function work(fn) {
      if (jobs || closed) return;
      jobs += 1;
      say("");
      try { await fn(); } catch (e) { say(String(e?.message || e)); }
      jobs -= 1;
      paintHead();
    }
    function paintHead() {
      const e = session?.entry;
      if (e && nameBox !== document.activeElement) nameBox.value = e.name;
      const off = !e || !format;
      nameBox.disabled = off;
      for (const b of acts) b.disabled = off;
      cmpBtn.hidden = !frame?.can("state.compare");
      if (insertBtn) insertBtn.hidden = !frame?.can("doc.make");
      // 문서의 카드와 이어진 계산(또는 그 카드의 내용으로 만든 것)일 때만
      if (updateBtn) updateBtn.hidden = off || !frame.can("doc.make") || !linked(session);
      saveText.textContent = !e ? "" : e.status === "error" ? `${STATUS.error}: ${e.error}` : STATUS[e.status];
      saveText.dataset.status = e?.status ?? "";
      conflict.hidden = e?.status !== "conflict";
      const gone = !!e?.missing;
      conflictText.textContent = gone ? "계산 파일이 없습니다. 지금 내용을 새 파일로 저장할 수 있습니다." : "다른 곳에서 바뀌어 덮지 않았습니다.";
      reloadBtn.hidden = gone;
      saveCopyBtn.textContent = gone ? "새로 저장" : "사본으로 저장";
    }

    // ---- 화면의 부탁 ----
    let running = null, queued = 0; // 계산은 한 번에 하나, 하나까지 기다린다(설계 calc@1)
    async function calcRun({ input }) {
      if (!isObject(input)) throw new L.LinkError("bad", "계산 입력이 없습니다");
      if (running && queued) throw new L.LinkError("busy", "앞의 계산이 끝나지 않았습니다");
      if (running) { queued += 1; try { await running; } finally { queued -= 1; } }
      busy.textContent = "계산 중…";
      const job = invoke("selector_preview", { tool, input });
      running = job.then(() => {}, () => {});
      const mineJob = running;
      try {
        return { result: (await job).result };
      } catch (e) {
        const text = String(e?.message || e);
        throw new L.LinkError(/계산 항목 '.*' 가 없습니다|선정기 엔진이 묶여 있지 않/.test(text) ? "no_calc" : "failed", text);
      } finally {
        if (running === mineJob) { running = null; busy.textContent = ""; }
      }
    }
    /** 화면이 준 상태를 믿기 전에: 객체이고 상한 안인가. */
    function checkState(state) {
      if (!isObject(state)) throw new L.LinkError("bad", "계산 내용이 없습니다");
      if (new TextEncoder().encode(JSON.stringify(state)).length > MAX_STATE) {
        say("계산 내용이 너무 커서 저장하지 못합니다(상한 1 MB).");
        throw new L.LinkError("too_big", "계산 내용이 너무 큽니다");
      }
      return state;
    }
    /** 화면이 준 내용을 계산에 담는다. 되돌리기도 그 내용의 자료 판을 함께 쥔다. */
    function put(s, data, blank, group = null) {
      s.entry.edit({ data, format, blank });
      s.history.record({ format: s.entry.format, data }, group);
    }
    /** 이 순번의 것인가 — 앞 순번(되돌리기·다른 계산을 열기 전)의 늦은 바뀜은 버린다. */
    const fresher = (b) => !!session && b.seq === seq;
    const handlers = {
      "state.changed": (b) => {
        if (!fresher(b)) return { stale: true };
        const data = checkState(b.state);
        put(session, data, b.blank === true, typeof b.group === "string" ? b.group : null);
        if (Array.isArray(b.list)) session.entry.result(data, b.list);
      },
      "state.step_end": () => { session?.history.end(); },
      "state.list": (b) => { if (fresher(b)) session.entry.result(b.for, b.list); },
      "calc.run": calcRun,
      "look.key": ({ key }) => {
        if (key === "undo" || key === "redo") undo(key === "undo");
        else if (key === "esc" && comparing) endCompare();
        else if (key === "esc") panel.close("esc");
        else throw new L.LinkError("bad", "모르는 키입니다");
      },
    };

    // ---- 틀 ----
    const sayLoading = (text) => host.replaceChildren(ce("p", "wb-dim calc-loading", text));
    /** 틀을 띄우고 인사까지. 못 열면 까닭과 '다시 열기' 를 보인다. */
    async function openFrame() {
      frame?.close();
      format = 0;
      shown = null;
      const box = ce("p", "wb-dim calc-loading", "여는 중…");
      const mine = mountHost({ document, win, screen, handlers, onFault: (why) => console.warn(`계산기 화면: ${why}`), onLost: (why) => { if (frame === mine) lost(why); } });
      frame = mine;
      host.replaceChildren(box, mine.el);
      try {
        const hello = await mine.opened;
        if (frame !== mine) return false;
        format = hello.format;
        await mine.ask("look.set", H.look(document.documentElement, win));
        box.remove();
        return true;
      } catch (e) {
        if (frame === mine && !closed) lost(e.message);
        return false;
      }
    }
    function lost(why) {
      format = 0;
      frame?.close();
      const box = ce("div", "calc-lost");
      box.setAttribute("role", "alert");
      box.append(ce("p", "calc-lost-t", "계산기 화면이 열리지 않습니다"), ce("p", "wb-dim", why), button("wb-btn calc-reopen", "다시 열기", () => work(async () => { if (await openFrame()) await start(); })));
      host.replaceChildren(box);
      showView(null);
      paintHead();
    }
    const repaint = () => { if (format) frame.ask("look.set", H.look(document.documentElement, win)).catch(() => {}); };
    const watch = win.MutationObserver ? new win.MutationObserver(repaint) : null; // 앱의 밝게·어둡게가 바뀌면 다시 보낸다
    watch?.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "class", "style"] });
    panel.onClose(() => watch?.disconnect());

    /** 지금 계산을 화면에 보인다. */
    async function show(why) {
      const at = session;
      seq += 1;
      shown = null;
      endCompare(); // 화면도 비교 표를 거두고 새 내용을 그린다
      await frame.ask("state.set", { state: at.entry.data, format: at.entry.format, why, seq });
      if (session === at) shown = at;
    }
    /** 치던 칸까지 받아 지금 계산에 담는다. 화면이 답하지 않으면 마지막으로 받은 내용 그대로다. */
    async function take(wait) {
      const at = session;
      if (!format || !at || shown !== at) return;
      let b;
      try { b = await frame.ask("state.flush", {}, wait); } catch { return; }
      if (session !== at || shown !== at || b.seq !== seq) return;
      try { checkState(b.state); } catch { return; }
      if (at.entry.data === null) { // 새 계산의 첫 내용
        at.entry.seed(b.state, format);
        at.first = b.state;
        at.history = F.createHistory({ format, data: b.state });
      } else put(at, b.state, b.blank === true);
      if (Array.isArray(b.list)) at.entry.result(b.state, b.list);
    }

    // ---- 계산 한 건 ----
    /** 저장해 둔 계산과 겹치지 않는 이름: base, base 2, base 3 … (목록을 못 읽으면 base). */
    async function freeName(base) {
      let names;
      try { names = new Set((await invoke("calcfile_list")).filter(mine).map((it) => it.name)); } catch { return base; }
      let name = base;
      for (let n = 2; names.has(name); n += 1) name = `${base} ${n}`;
      return name;
    }
    function makeSession(extra) {
      const entry = F.createEntry({
        write: (args) => invoke("calcfile_write", args), tool, format, freeName, ...extra,
        onStatus: (e) => {
          if (e.status === "saved") warned.delete(e); // 저장에 성공하면 끝내기 경고를 다시 켠다
          if (sessions.get(tool)?.entry !== e) return;
          if (e.id) lastId(e.id);
          live?.paintHead();
        },
      });
      return { entry, first: null, history: F.createHistory({ format: entry.format, data: entry.data }), fromRegion: null };
    }
    const fresh = () => makeSession({});
    const fromRecord = (record) => makeSession({ record });
    /** 이 계산이 문서의 그 카드와 이어져 있나: 그 카드에서 연 것이거나 같은 계산 id. */
    const linked = (s) => !!link && (s.fromRegion === regionKey(link) || (!!link.calcId && s.entry.id === link.calcId));
    async function read(id) {
      const record = await invoke("calcfile_read", { id });
      if (record.tool !== tool) throw new Error("다른 계산기의 파일입니다");
      if (record.format > format) throw new Error(NEWER); // 더 새 자료는 화면에 넘기지 않는다 — 옛 화면이 열어 덮으면 새 칸이 사라진다
      return record;
    }
    async function mount(next) {
      setSession(next);
      if (link && !linked(next)) { link = null; onUnlink?.(); }
      nameBox.value = next.entry.name;
      if (next.entry.id) lastId(next.entry.id);
      else next.entry.suggest();
      showView(null);
      await show("open");
      if (next.entry.data === null) await take();
      paintHead();
    }
    /** 지금 계산을 떠나기 전: 화면에서 마지막 내용을 받아 쓴다. 참 = 떠나도 잃는 것이 없다. */
    async function leave() {
      const e = session?.entry;
      if (!e) return true;
      await take();
      const ok = await e.flush();
      if (!ok && !closed && !closing && e.status !== "conflict") say("저장하지 못해 옮기지 않았습니다. 다시 눌러 주세요.");
      return ok;
    }
    /** 창을 열 때: 연결된 계산 → 지금 계산 → 마지막 계산 → 새 계산. 남은 것은 먼저 저장하고, 못 하면 그것부터 보인다. */
    async function start() {
      const keep = session;
      if (keep && keep.entry.data !== null && !(await keep.entry.flush())) {
        await mount(keep);
        return say("저장하지 못한 계산이 있어 그 계산을 먼저 보입니다.");
      }
      const wanted = fromRegion && link ? link : null;
      const newer = !!wanted && wanted.format > format; // 문서에 든 내용을 이 화면이 못 읽는다
      const fromDoc = (suffix) => {
        const next = makeSession({ data: wanted.state, format: wanted.format, blank: false, name: `${wanted.title || "새 계산"}${suffix}` });
        next.fromRegion = regionKey(wanted);
        return next;
      };
      const id = wanted ? wanted.calcId : keep ? keep.entry.id : lastId() ?? (await newestFirst().catch(() => [])).find((it) => !it.error)?.id;
      if (!id) {
        await mount(wanted && !newer ? fromDoc("") : wanted ? fresh() : keep ?? fresh());
        return newer ? say(NEWER) : undefined;
      }
      let record;
      try {
        record = await read(id);
      } catch (e) {
        const gone = F.isGone(e?.message || e);
        if (wanted?.state && gone && !newer) { // 계산 파일이 이 PC 에 없다 — 문서에 담긴 내용으로 연다
          await mount(fromDoc(""));
          return say("이 PC 에 계산 파일이 없어 문서에 담긴 내용으로 열었습니다.");
        }
        await mount(fresh());
        return say(gone && newer ? NEWER : `계산을 열지 못했습니다: ${e?.message || e}`);
      }
      const same = keep?.entry.id === id && keep.entry.rev === record.rev ? keep : null;
      if (wanted?.state && !newer && !F.same(record.data, wanted.state) && (await askVersion(record.name)) === "doc") return mount(fromDoc(" (문서)"));
      return mount(same ?? fromRecord(record));
    }
    /** 계산 파일과 문서에 든 내용이 다를 때 → "file" | "doc". 고를 때까지 계산을 띄우지 않는다. */
    function askVersion(name) {
      setSession(null);
      paintHead();
      return new Promise((done) => {
        const box = ce("div", "calc-choose");
        box.setAttribute("role", "group");
        box.setAttribute("aria-label", "어느 것을 열지 고르기");
        const file = button("wb-btn calc-choose-file", "계산 파일", () => done("file"));
        box.append(
          ce("p", "calc-lost-t", "계산 파일과 문서에 든 내용이 다릅니다"),
          ce("p", "wb-dim", `계산 파일 '${name}' 은 이 PC 에 저장한 것, 문서에 든 것은 카드를 넣을 때의 내용입니다. 문서에 든 것은 새 계산으로 열며 계산 파일은 그대로 둡니다.`),
          file, button("wb-btn calc-choose-doc", "문서에 든 것", () => done("doc")),
        );
        showView(box);
        file.focus();
      });
    }
    async function reload() {
      const e = session.entry;
      const record = await read(e.id);
      await e.discard();
      const next = fromRecord(record);
      next.fromRegion = session.fromRegion;
      await mount(next);
    }
    async function copy() {
      if (!(await leave())) return;
      const from = session.entry;
      const next = makeSession({ data: from.data, format: from.format, list: from.current, blank: false, name: await freeName(`${from.name} 사본`) });
      await mount(next);
      await next.entry.flush({ force: true });
    }
    /** 문서에 못 넣는 까닭(저장 쪽). */
    const cannot = (e) => (e.missing ? "계산 파일이 없어 넣지 않았습니다." : e.status === "conflict" ? "계산 파일이 다른 곳에서 바뀌어 넣지 않았습니다." : "계산을 저장하지 못해 넣지 않았습니다.");
    /**
     * 파일이 이 창이 아는 판 그대로인가 → "" 또는 문서에 못 넣는 까닭. 내용이 바뀌었거나 없어졌으면 '다시 읽기 / 사본으로 저장'(없으면 '새로 저장')을 띄운다.
     * 읽지 못한 것은 충돌이 아니다 — 다시 누르면 된다.
     */
    async function unchanged(e) {
      let theirs = null;
      for (let tries = 0; tries < 3; tries += 1) {
        if (!(await e.flush())) return cannot(e);
        const ours = e.rev;
        let why = "";
        try { theirs = (await invoke("calcfile_read", { id: e.id })).rev; } catch (err) { theirs = null; why = String(err?.message || err); }
        if (e.rev !== ours) continue; // 읽는 사이 우리가 다시 썼다
        if (theirs === ours) return "";
        if (why && !F.isGone(why)) return `계산 파일을 읽지 못해 넣지 않았습니다(${why}). 다시 눌러 주세요.`;
        break;
      }
      e.conflict(theirs === null ? "changed: 계산 파일이 없습니다" : "changed: 계산 파일이 다른 곳에서 바뀌었습니다");
      return cannot(e);
    }
    /** 문서에 넣기·갱신. 그 사이 창이 닫혔으면 못 넣은 까닭을 앱의 알림으로 낸다 — 창의 글은 아무도 못 본다. */
    async function insert(fn, done) {
      inserting = toDoc(fn);
      try {
        await inserting;
        say(done);
      } catch (e) {
        if (closed || closing) notify(`'${screen.title}' 의 계산을 문서에 넣지 못했습니다: ${e?.message || e}`);
        throw e;
      } finally { inserting = null; }
    }
    async function toDoc(fn) {
      if (!(await leave())) throw new Error(cannot(session.entry));
      const e = session.entry;
      if (e.id === null && !(await e.flush({ force: true }))) throw new Error(cannot(e));
      const why = await unchanged(e);
      if (why) throw new Error(why);
      const title = e.name.trim() || F.UNNAMED;
      const made = await frame.ask("doc.make", { title });
      if (!F.same(made.state, e.data)) throw new Error("계산이 그 사이 바뀌어 넣지 않았습니다. 다시 눌러 주세요."); // 조각은 저장한 내용의 것이어야 한다
      const r = await fn({ calcId: e.id, tool, format: e.format, title, label: screen.title, state: made.state, card: made.card, report: made.report });
      if (r?.ok === false) throw new Error(r.error);
    }

    // ---- 목록 · 비교 ----
    function showView(el) {
      viewBox.replaceChildren(...(el ? [el] : []));
      viewBox.hidden = !el;
      host.hidden = !!el;
    }
    const newestFirst = async () => (await invoke("calcfile_list")).filter(mine).sort((a, b) => (b.modified_ms ?? 0) - (a.modified_ms ?? 0));
    const when = (ms) => (ms ? new Date(ms).toLocaleString("ko-KR", { year: "2-digit", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hour12: false }) : "–");

    async function showList() {
      await leave();
      const items = await newestFirst();
      const labels = [...new Set(items.flatMap((it) => (it.list ?? []).map((c) => c.label)))]; // 칸 이름은 계산기가 정한다
      const rows = items.map((it) => {
        const tr = ce("tr");
        tr.dataset.id = it.id;
        const current = it.id === session.entry.id;
        if (current) tr.className = "on";
        const nameCell = ce("td", "calc-file-name", it.name);
        if (current) nameCell.append(ce("span", "calc-rec", "열림"));
        const del = button("wb-btn calc-file-del", "지우기", () => {
          if (del.dataset.sure) return work(() => remove(it.id));
          del.dataset.sure = "1";
          del.textContent = "정말 지우기";
          del.classList.add("danger");
        });
        del.addEventListener("blur", () => { delete del.dataset.sure; del.textContent = "지우기"; del.classList.remove("danger"); });
        const actions = ce("td", "calc-file-acts");
        if (!it.error) actions.append(button("wb-btn calc-file-open", "열기", () => work(async () => {
          if (current) return showView(null);
          if (!(await leave())) return;
          await mount(fromRecord(await read(it.id)));
        })));
        actions.append(del);
        if (it.error) {
          const bad = ce("td", "calc-file-bad", `읽을 수 없음: ${it.error}`);
          bad.colSpan = labels.length + 1;
          tr.append(nameCell, bad, actions);
        } else {
          tr.append(nameCell, ...labels.map((label) => {
            const c = it.list.find((x) => x.label === label);
            const td = ce("td", "", c?.text || "–");
            if (c?.tone) td.dataset.tone = c.tone;
            return td;
          }), ce("td", "", when(it.modified_ms)), actions);
        }
        return tr;
      });
      const box = ce("div", "calc-files"), head = ce("div", "calc-view-head");
      head.append(ce("h3", "calc-h", `저장한 계산 ${items.length}개`), ce("span", "wb-grow"), button("wb-btn calc-back", "계산으로", () => showView(null)));
      box.append(head);
      if (items.length) {
        const t = ce("table", "wb-table calc-file-table"), thead = ce("thead"), tr = ce("tr"), body = ce("tbody");
        tr.append(...["이름", ...labels, "고친 때", ""].map((h) => ce("th", "", h)));
        thead.append(tr);
        body.append(...rows);
        t.append(thead, body);
        box.append(t);
      } else box.append(ce("p", "wb-empty", "저장한 계산이 없습니다."));
      showView(box);
    }
    async function remove(id) {
      const current = id === session.entry.id;
      if (current) await session.entry.discard(); // 쓰는 중이면 끝난 뒤 지운다
      try {
        await invoke("calcfile_delete", { id });
      } catch (e) {
        if (current) { setSession(null); await start(); }
        throw e;
      }
      if (lastId() === id) lastId("");
      if (current) await mount(fresh());
      await showList();
    }

    /** 비교: 고르는 일은 앱이, 견주어 그리는 일은 화면이 한다. */
    async function showCompare() {
      await leave();
      const others = (await newestFirst()).filter((it) => !it.error && it.id !== session.entry.id);
      if (!others.length) return say("비교할 다른 계산이 없습니다. '복사'로 하나 더 만들 수 있습니다.");
      const pick = ce("select", "wb-in calc-cmp-pick");
      pick.setAttribute("aria-label", "비교할 계산");
      for (const [value, text] of [["", "비교할 계산 고르기"], ...others.map((it) => [it.id, [it.name, it.list[0]?.text].filter(Boolean).join(" · ")])]) {
        const o = ce("option", "", text);
        o.value = value;
        pick.append(o);
      }
      const choose = async () => {
        const id = pick.value;
        try {
          const record = id && (await read(id));
          if (!comparing || pick.value !== id) return; // 읽는 사이 다른 것을 골랐거나 비교를 끝냈다
          await frame.ask("state.compare", { other: record ? { name: record.name, state: record.data, format: record.format } : null });
          say("");
        } catch (e) { say(String(e?.message || e)); }
      };
      pick.addEventListener("change", choose);
      showView(null);
      comparing = true;
      cmpBar.replaceChildren(ce("span", "wb-dim", "비교할 계산"), pick, button("wb-btn calc-cmp-end", "비교 끝", () => endCompare()));
      cmpBar.hidden = false;
      if (others.length === 1) { pick.value = others[0].id; await choose(); }
      else pick.focus();
    }
    function endCompare() {
      if (!comparing) return;
      comparing = false;
      cmpBar.hidden = true;
      cmpBar.replaceChildren();
      frame.ask("state.compare", { other: null }).catch(() => {});
    }

    const api = {
      panel, paintHead, state: () => session?.entry.data, screen: () => screen,
      /** 끝내기 전: 화면에서 마지막 내용을 받는다. */
      take,
      idle: () => !jobs && !running && !!format && !!session && session.entry.data !== null && session.entry.status !== "saving",
    };
    live = api;
    paintHead();
    sayLoading("여는 중…");
    openFrame().then(async (ok) => {
      if (!ok || closed) return;
      await work(start);
      if (!closed && viewBox.hidden) { frame.el.focus?.({ preventScroll: true }); frame.ask("look.focus").catch(() => {}); }
    });
    return api;
  }

  /** 끝내기 전(app.js): 남은 것을 쓴다. 못 쓰면 거짓을 줘 끝내기를 멈춘다 — 그 뒤 더 고치지 않고 다시 끝내면 참. */
  async function flush() {
    await live?.take(QUIT_WAIT_MS);
    let ok = true;
    for (const { entry: e } of [...sessions.values()]) {
      if (await e.flush()) warned.delete(e);
      else if (warned.get(e) !== e.version) { // 경고 뒤 그대로일 때만 끝낸다
        warned.set(e, e.version);
        ok = false;
      }
    }
    return ok;
  }

  // 새로고침·창 숨김: 미저장분을 기다리지 않고 쓴다(화면이 사라지면 자동 저장 타이머가 돌지 않는다)
  const saveNow = () => { for (const { entry } of sessions.values()) entry.flush({ now: true }); };
  root.addEventListener?.("pagehide", saveNow);
  root.document?.addEventListener?.("visibilitychange", () => { if (root.document.visibilityState === "hidden") saveNow(); });

  const api = { open, flush, live: () => live };
  if (node) module.exports = api;
  else root.padCalcShell = api;
})(typeof window !== "undefined" ? window : globalThis);
