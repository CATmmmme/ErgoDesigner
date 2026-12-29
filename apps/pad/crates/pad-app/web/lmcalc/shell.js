// LM 가이드 계산기 판(R0762): 머리 줄(이름·새 계산·열기·복사·비교·문서) · 자동 저장 · 목록 · 비교. 계산 칸은 panel.js, 저장 순서·비교 줄은 files.js.
// 계산은 invoke("selector_preview", {tool:"lm_calc", input}), 파일은 lmcalc_list/read/write/delete. 글은 모두 textContent. 고전 스크립트: window.padLm.
(function (root) {
  const G = root.padLmLogic;
  const F = root.padLmFiles;
  const C = root.padLmCalc;
  const P = root.padPanel;
  const fromInput = root.padLmFromInput;
  const NO_PACK = "LM 계산기 팩이 없습니다";
  const LAST_KEY = "padLm.last";
  const STATUS = { clean: "", pending: "저장 대기", saving: "저장 중…", saved: "저장됨", error: "저장 실패", conflict: "저장 안 됨" };
  const WORDS = Object.fromEntries([...G.POSTURES, ...G.CARRIED, ...G.FORCE_PHASES]);

  let session = null; // {entry, state, history} — 판을 닫아도 남는다(저장 못 한 것이 있으면 다시 열 때 그대로)
  let live = null;
  let warned = null; // 끝내기를 한 번 멈춘 계산과 그때의 판 {entry, version}

  /** 글을 치는 칸(제 되돌리기가 있는 것)인가. */
  const textBox = (el) => !!el && (el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && !["checkbox", "radio", "button"].includes(el.type)));

  const lastId = (value) => {
    try {
      if (value === undefined) return root.localStorage.getItem(LAST_KEY);
      if (value === null) root.localStorage.removeItem(LAST_KEY);
      else root.localStorage.setItem(LAST_KEY, value);
    } catch { /* 저장소가 막혀 있으면 이번 실행 동안만 기억한다 */ }
    return null;
  };

  /**
   * ctx: {document, invoke, returnFocus, docId?(), insertToDoc?(payload), updateInDoc?(regionId,payload), linkedRegion?, fromRegion?, onUnlink?()}.
   * linkedRegion = {docId?, regionId, calcId, title, input} — 문서의 요약과 이어진 계산. fromRegion(기본: linkedRegion 이 있으면 참)이면 마지막 계산 대신 그것을 연다(먼저 지금 계산을 저장한다).
   * 그 계산 파일과 문서에 든 입력이 다르면 어느 것을 열지 묻는다. 다른 계산을 열면 연결을 버린다(onUnlink).
   * payload = {docId(단추를 누른 순간의 문서 — 그 문서에만 쓴다), linkCalcId?(갱신: 이어진 요약의 계산 id), calcId, name, title(=name), input, result}.
   * 넣기·갱신이 {ok:false, error} 를 주면 그 글을 보인다. 돌려주는 값: {panel, state(), idle()}.
   */
  function open({ document = root.document, invoke, returnFocus = null, docId = () => null, insertToDoc = null, updateInDoc = null, linkedRegion = null, fromRegion = !!linkedRegion, onUnlink = null } = {}) {
    const ce = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
    const button = (cls, text, onclick) => { const b = ce("button", cls, text); b.type = "button"; if (onclick) b.addEventListener("click", onclick); return b; };
    let link = linkedRegion; // 넣기에 성공하면 새 영역으로 바뀐다
    const regionKey = (l) => `${l.docId ?? ""}/${l.regionId}`;
    let calc = null, choices = null, noPack = false, closed = false, jobs = 0;

    const panel = P.open({ document, title: "LM 가이드 계산", label: "THK LM 가이드 계산기", className: "wb-lm", returnFocus, onClose: () => {
      closed = true;
      leave(); // 닫을 때 저장 — 판이 사라져도 끝까지 간다
      calc?.destroy();
      if (live === api) live = null;
      return true;
    } });

    // ---- 머리 줄 ----
    const nameBox = ce("input", "wb-in lm-title-in");
    nameBox.type = "text";
    nameBox.autocomplete = "off";
    nameBox.spellcheck = false;
    nameBox.dataset.dirty = "1";
    nameBox.setAttribute("aria-label", "계산 이름");
    nameBox.addEventListener("input", () => session?.entry.edit({ name: nameBox.value }));
    const saveText = ce("span", "wb-state lm-save");
    saveText.setAttribute("role", "status");
    const busy = ce("span", "wb-state lm-busy");
    const newBtn = button("wb-btn lm-new", "새 계산", () => work(async () => { if (await leave()) mount(fresh()); }));
    const openBtn = button("wb-btn lm-openlist", "열기", () => work(showList));
    const copyBtn = button("wb-btn lm-copy", "복사", () => work(copy));
    const cmpBtn = button("wb-btn lm-compare", "비교", () => work(showCompare));
    const insertBtn = insertToDoc && button("wb-btn lm-insert", "문서에 넣기", () => {
      const at = docId(); // 누른 순간의 문서 — 답을 기다리는 사이 바뀌면 쓰지 않는다
      work(() => toDoc(async (p) => {
        const r = await insertToDoc({ ...p, docId: at });
        if (r?.regionId) link = { docId: r.docId, regionId: r.regionId, calcId: p.calcId };
        return r;
      }, "문서에 넣었습니다"));
    });
    const updateBtn = updateInDoc && button("wb-btn lm-update", "문서의 요약 갱신", () => {
      const at = docId(), target = link;
      work(() => toDoc(async (p) => {
        if (!target || (target.docId ?? null) !== at) return { ok: false, error: "이 요약은 다른 문서의 것이라 갱신하지 않았습니다" };
        const r = await updateInDoc(target.regionId, { ...p, docId: at, linkCalcId: target.calcId });
        if (r?.ok !== false) link = { ...target, calcId: p.calcId };
        return r;
      }, "문서의 요약을 갱신했습니다"));
    });
    const acts = [newBtn, openBtn, copyBtn, cmpBtn, insertBtn, updateBtn].filter(Boolean);
    panel.head.append(nameBox, saveText, busy, ce("span", "wb-grow"), ...acts, button("wb-btn lm-close", "닫기", () => panel.close("close")));

    const conflict = ce("div", "lm-conflict");
    conflict.setAttribute("role", "alert");
    conflict.hidden = true;
    const conflictText = ce("span");
    const reloadBtn = button("wb-btn lm-reload", "다시 읽기", () => work(reload));
    const saveCopyBtn = button("wb-btn lm-savecopy", "사본으로 저장", () => work(async () => {
      const { entry: e } = session;
      if (!e.missing) await e.saveCopy();
      else {
        if (linked(session)) session.fromRegion = regionKey(link); // 새 파일이 되어도 문서의 그 요약과 이어 둔다
        await e.saveCopy("");
      }
      paintHead();
    }));
    conflict.append(conflictText, reloadBtn, saveCopyBtn);
    const note = ce("p", "lm-msg");
    note.setAttribute("role", "status");
    note.hidden = true;
    const host = ce("div", "lm-host");
    const viewBox = ce("div", "lm-alt");
    viewBox.hidden = true;
    panel.body.append(conflict, note, host, viewBox);

    const say = (text) => { note.textContent = text; note.hidden = !text; };

    // ---- 되돌리기: 판이 떠 있는 동안 Ctrl+Z/Y 는 계산의 것이다(뒤 문서로 가지 않는다 — app.js 는 판이 있으면 비킨다) ----
    function undoKey(e) {
      if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
      const k = e.key.toLowerCase();
      const back = k === "z" && !e.shiftKey;
      if (!back && k !== "y" && !(k === "z" && e.shiftKey)) return;
      const el = document.activeElement;
      if (textBox(el) && panel.el.contains(el) && (el.value !== (el.dataset.base ?? el.value) || (!back && el.dataset.undone))) return; // 치던 글은 칸이 먼저 되돌린다
      e.preventDefault();
      e.stopPropagation();
      if (!calc || host.hidden || !session?.history.step(session.state, back)) return;
      session.entry.edit({ input: G.toInput(session.state), draft: G.toDraft(session.state) });
      calc.refresh();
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
      if (jobs) return;
      jobs += 1;
      say("");
      try { await fn(); } catch (e) { say(String(e?.message || e)); }
      jobs -= 1;
      paintHead();
    }
    function paintHead() {
      const e = session?.entry;
      if (e && nameBox !== document.activeElement) nameBox.value = e.name;
      nameBox.disabled = !e || noPack;
      for (const b of acts) b.disabled = !e || noPack;
      // 요약과 이어진 계산(또는 그 요약의 입력으로 만든 것)일 때만
      if (updateBtn) updateBtn.hidden = !e || !linked(session);
      saveText.textContent = !e ? "" : e.status === "error" ? `${STATUS.error}: ${e.error}` : STATUS[e.status];
      saveText.dataset.status = e?.status ?? "";
      conflict.hidden = e?.status !== "conflict";
      const gone = !!e?.missing;
      conflictText.textContent = gone ? "계산 파일이 없습니다. 지금 내용을 새 파일로 저장할 수 있습니다." : "다른 곳에서 바뀌어 덮지 않았습니다.";
      reloadBtn.hidden = gone;
      saveCopyBtn.textContent = gone ? "새로 저장" : "사본으로 저장";
    }

    // ---- 창구 ----
    const send = (input) => invoke("selector_preview", { tool: G.TOOL, input }).then((r) => ({ input, out: r.result }));
    const runner = G.createRunner(send, ({ error, reply, stale }) => {
      if (error && lacksPack(error)) return showNoPack();
      if (reply && Array.isArray(reply.out?.errors)) session?.entry.result(reply.input, F.summaryOf(reply.out));
      if (!closed) calc?.apply(error, reply?.out, stale);
    }, (on) => { busy.textContent = on ? "계산 중…" : ""; host.setAttribute("aria-busy", String(on)); });
    /** 버리면 안 되는 한 번짜리 셈. */
    const answer = (input) => new Promise((ok, bad) => runner.once(input, (error, reply) => (error ? bad(error) : ok(reply.out))));
    const lacksPack = (error) => /계산 항목 '.*' 가 없습니다|선정기 엔진이 묶여 있지 않/.test(String(error?.message || error));
    function showNoPack() {
      noPack = true;
      runner.stop();
      busy.textContent = "";
      const box = ce("div", "lm-nopack");
      box.append(ce("p", "lm-nopack-t", NO_PACK), ce("p", "wb-dim", "팩을 가져온 뒤 다시 열어 주세요."));
      calc?.destroy();
      calc = null;
      host.replaceChildren(box);
      showView(null);
      paintHead();
    }

    // ---- 계산 한 건 ----
    /** 저장해 둔 계산과 겹치지 않는 이름: base, base 2, base 3 … (목록을 못 읽으면 base). */
    async function freeName(base) {
      let names;
      try { names = new Set((await invoke("lmcalc_list")).map((it) => it.name)); } catch { return base; }
      let name = base;
      for (let n = 2; names.has(name); n += 1) name = `${base} ${n}`;
      return name;
    }
    function makeSession(state, record = null, extra = {}) {
      const entry = F.createEntry({
        write: (args) => invoke("lmcalc_write", args), blankInput: G.toInput(G.newState()), record, input: G.toInput(state), draft: G.toDraft(state), freeName, ...extra,
        onStatus: (e) => {
          if (e.status === "saved" && warned?.entry === e) warned = null; // 저장에 성공하면 끝내기 경고를 다시 켠다
          if (session?.entry !== e) return;
          if (e.id) lastId(e.id);
          live?.paintHead();
        },
      });
      return { entry, state, history: G.createHistory(state) };
    }
    const fresh = () => makeSession(G.newState());
    const fromRecord = (record) => makeSession(fromInput(record.data.input, record.data.draft), record);
    /** 이 계산이 문서의 그 요약과 이어져 있나: 그 요약에서 연 것이거나 같은 계산 id. */
    const linked = (s) => !!link && (s.fromRegion === regionKey(link) || (!!link.calcId && s.entry.id === link.calcId));
    async function read(id) {
      const record = await invoke("lmcalc_read", { id });
      if (record.data?.version !== 1 || !record.data.input) throw new Error("읽을 수 없는 판의 파일입니다");
      return record;
    }
    function mount(next) {
      session = next;
      if (link && !linked(next)) { link = null; onUnlink?.(); }
      nameBox.value = next.entry.name;
      if (next.entry.id) lastId(next.entry.id);
      else next.entry.suggest();
      if (noPack) return;
      calc?.destroy();
      calc = C.mount({
        document, runner, state: next.state, choices,
        onChange: (key) => { next.history.record(next.state, key); next.entry.edit({ input: G.toInput(next.state), draft: G.toDraft(next.state) }); },
        onStepEnd: () => next.history.end(),
      });
      host.replaceChildren(calc.el);
      showView(null);
      paintHead();
      calc.draw();
    }
    /** 지금 계산을 떠나기 전: 요약을 맞추고 쓴다. 참 = 떠나도 잃는 것이 없다. */
    async function leave() {
      const e = session?.entry;
      if (!e) return true;
      if (e.summaryStale && !noPack) {
        const input = e.input;
        try { e.result(input, F.summaryOf(await answer(input))); } catch { /* 셈이 실패해도 입력은 저장한다 */ }
      }
      const ok = await e.flush();
      if (!ok && !closed && e.status !== "conflict") say("저장하지 못해 옮기지 않았습니다. 다시 눌러 주세요.");
      return ok;
    }
    /** 판을 열 때: 연결된 계산 → 지금 계산 → 마지막 계산 → 새 계산. 남은 것은 먼저 저장하고, 못 하면 그것부터 보인다. */
    async function load() {
      const keep = session;
      if (keep && !(await leave())) {
        mount(keep);
        return say("저장하지 못한 계산이 있어 그 계산을 먼저 보입니다.");
      }
      const wanted = fromRegion && link ? link : null;
      const id = wanted ? wanted.calcId : keep ? keep.entry.id : lastId();
      const fromDoc = (suffix) => ({ ...makeSession(fromInput(wanted.input), null, { name: `${wanted.title || "새 계산"}${suffix}` }), fromRegion: regionKey(wanted) });
      if (!id) return mount(wanted ? fromDoc("") : keep ?? fresh());
      let record;
      try {
        record = await read(id);
      } catch (e) {
        if (wanted?.input) { // 계산 파일이 이 PC 에 없다 — 문서에 담긴 입력으로 연다
          mount(fromDoc(""));
          return say("이 PC 에 계산 파일이 없어 문서에 담긴 입력으로 열었습니다.");
        }
        mount(fresh());
        return say(`계산을 열지 못했습니다: ${e?.message || e}`);
      }
      const same = keep?.entry.id === id && keep.entry.rev === record.rev ? keep : null;
      const canon = (input) => JSON.stringify(G.toInput(fromInput(input)));
      if (wanted?.input && canon(record.data.input) !== canon(wanted.input) && (await askVersion(record.name)) === "doc") return mount(fromDoc(" (문서)"));
      mount(same ?? fromRecord(record));
    }
    /** 계산 파일과 문서에 든 내용이 다를 때 → "file" | "doc". 고를 때까지 계산을 띄우지 않는다. */
    function askVersion(name) {
      session = null;
      paintHead();
      return new Promise((done) => {
        const box = ce("div", "lm-choose");
        box.setAttribute("role", "group");
        box.setAttribute("aria-label", "어느 것을 열지 고르기");
        const file = button("wb-btn lm-choose-file", "계산 파일", () => done("file"));
        box.append(
          ce("p", "lm-nopack-t", "계산 파일과 문서에 든 내용이 다릅니다"),
          ce("p", "wb-dim", `계산 파일 '${name}' 은 이 PC 에 저장한 것, 문서에 든 것은 요약을 넣을 때의 입력입니다. 문서에 든 것은 새 계산으로 열며 계산 파일은 그대로 둡니다.`),
          file, button("wb-btn lm-choose-doc", "문서에 든 것", () => done("doc")),
        );
        host.replaceChildren(box);
        file.focus();
      });
    }
    async function reload() {
      const e = session.entry;
      const record = await read(e.id);
      await e.discard();
      mount({ ...fromRecord(record), fromRegion: session.fromRegion });
    }
    async function copy() {
      if (!(await leave())) return;
      const from = session;
      const next = makeSession(G.restore(from.state), null, { name: await freeName(`${from.entry.name} 사본`), summary: from.entry.current });
      mount(next);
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
        const mine = e.rev;
        let why = "";
        try { theirs = (await invoke("lmcalc_read", { id: e.id })).rev; } catch (err) { theirs = null; why = String(err?.message || err); }
        if (e.rev !== mine) continue; // 읽는 사이 우리가 다시 썼다
        if (theirs === mine) return "";
        if (why && !F.isGone(why)) return `계산 파일을 읽지 못해 넣지 않았습니다(${why}). 다시 눌러 주세요.`;
        break;
      }
      e.conflict(theirs === null ? "changed: 계산 파일이 없습니다" : "changed: 계산 파일이 다른 곳에서 바뀌었습니다");
      return cannot(e);
    }
    async function toDoc(fn, done) {
      if (!(await leave())) return say(cannot(session.entry));
      const e = session.entry;
      if (e.id === null && !(await e.flush({ force: true }))) return say(cannot(e));
      const why = await unchanged(e);
      if (why) return say(why);
      const input = e.input;
      const result = await answer(input);
      const name = e.name.trim() || F.UNNAMED;
      const made = await fn({ calcId: e.id, name, title: name, input, result });
      say(made?.ok === false ? made.error : done);
    }

    // ---- 목록 · 비교 ----
    function showView(node) {
      viewBox.replaceChildren(...(node ? [node] : []));
      viewBox.hidden = !node;
      host.hidden = !!node;
      if (!node) calc?.draw();
    }
    const viewHead = (title, ...more) => {
      const h = ce("div", "lm-view-head");
      h.append(ce("h3", "lm-h", title), ...more, ce("span", "wb-grow"), button("wb-btn lm-back", "계산으로", () => showView(null)));
      return h;
    };
    const table = (cls, heads, rows) => {
      const t = ce("table", `wb-table ${cls}`);
      const tr = ce("tr");
      tr.append(...heads.map((h) => ce("th", "", h)));
      const thead = ce("thead");
      thead.append(tr);
      const body = ce("tbody");
      body.append(...rows);
      t.append(thead, body);
      return t;
    };
    const newestFirst = async () => [...(await invoke("lmcalc_list"))].sort((a, b) => (b.modified_ms ?? 0) - (a.modified_ms ?? 0));
    const when = (ms) => (ms ? new Date(ms).toLocaleString("ko-KR", { year: "2-digit", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", hour12: false }) : "–");

    async function showList() {
      await leave();
      const items = await newestFirst();
      const box = ce("div", "lm-files");
      const rows = items.map((it) => {
        const tr = ce("tr");
        tr.dataset.id = it.id;
        const current = it.id === session.entry.id;
        if (current) tr.className = "on";
        const nameCell = ce("td", "lm-file-name", it.name);
        if (current) nameCell.append(ce("span", "lm-rec", "열림"));
        const del = button("wb-btn lm-file-del", "지우기", () => {
          if (del.dataset.sure) return work(() => remove(it.id));
          del.dataset.sure = "1";
          del.textContent = "정말 지우기";
          del.classList.add("danger");
        });
        del.addEventListener("blur", () => { delete del.dataset.sure; del.textContent = "지우기"; del.classList.remove("danger"); });
        const actions = ce("td", "lm-file-acts");
        if (!it.error) actions.append(button("wb-btn lm-file-open", "열기", () => work(async () => {
          if (current) return showView(null);
          if (!(await leave())) return;
          const record = await read(it.id);
          mount(fromRecord(record));
        })));
        actions.append(del);
        if (it.error) {
          const bad = ce("td", "lm-file-bad", `읽을 수 없음: ${it.error}`);
          bad.colSpan = 4;
          tr.append(nameCell, bad, actions);
        } else {
          const order = ce("td", "lm-code-s", it.order || "–");
          if (it.order && it.complete === false) order.append(ce("span", "lm-pill warn", "미완성"));
          tr.append(nameCell, ce("td", "", it.model || "–"), ce("td", "", it.verdict || "–"), order, ce("td", "", when(it.modified_ms)), actions);
        }
        return tr;
      });
      box.append(viewHead(`저장한 계산 ${F.fmt(items.length)}개`));
      box.append(items.length ? table("lm-file-table", ["이름", "형번", "판정", "주문 형번", "고친 때", ""], rows) : ce("p", "wb-empty", "저장한 계산이 없습니다."));
      showView(box);
    }
    async function remove(id) {
      const current = id === session.entry.id;
      if (current) await session.entry.discard(); // 쓰는 중이면 끝난 뒤 지운다
      try {
        await invoke("lmcalc_delete", { id });
      } catch (e) {
        if (current) { session = null; await load(); }
        throw e;
      }
      if (lastId() === id) lastId(null);
      if (current) mount(fresh());
      await showList();
    }

    async function showCompare() {
      await leave();
      const mine = session;
      const others = (await newestFirst()).filter((it) => !it.error && it.id !== mine.entry.id);
      const box = ce("div", "lm-cmp");
      const result = ce("div", "lm-cmp-body");
      const pickBox = ce("select", "wb-in lm-cmp-pick");
      pickBox.setAttribute("aria-label", "비교할 계산");
      for (const [value, text] of [["", "비교할 계산 고르기"], ...others.map((it) => [it.id, `${it.name} · ${it.model || "형번 없음"}`])]) {
        const o = ce("option", "", text);
        o.value = value;
        pickBox.append(o);
      }
      let asked = 0;
      pickBox.addEventListener("change", async () => {
        const ticket = ++asked;
        const id = pickBox.value;
        result.replaceChildren();
        if (!id) return;
        result.append(ce("p", "wb-dim", "셈하는 중…"));
        try {
          const record = await read(id);
          const a = G.toInput(mine.state);
          const b = record.data.input;
          const [outA, outB] = [await answer(a), await answer(b)];
          if (ticket === asked) paintCompare(result, [mine.entry.name, record.name], G.toInput(fromInput(a)), G.toInput(fromInput(b)), outA, outB);
        } catch (e) {
          if (ticket === asked) result.replaceChildren(ce("p", "lm-error", String(e?.message || e)));
        }
      });
      box.append(viewHead(`비교 — ${mine.entry.name}`, ...(others.length ? [pickBox] : [])), result);
      if (!others.length) result.append(ce("p", "wb-empty", "비교할 다른 계산이 없습니다. '복사'로 하나 더 만들 수 있습니다."));
      showView(box);
      if (others.length === 1) { pickBox.value = others[0].id; pickBox.dispatchEvent(new root.Event("change")); }
    }
    function paintCompare(into, names, a, b, outA, outB) {
      const rowsOf = (list, cls) => list.map((r) => {
        const tr = ce("tr", r.a === r.b ? "" : cls);
        tr.append(ce("th", "", r.label), ce("td", "", r.a), ce("td", "", r.b));
        return tr;
      });
      const inputs = F.diffInputs(a, b, WORDS);
      into.replaceChildren(
        ce("h3", "lm-h", "결과 (지금 다시 셈함)"), table("lm-cmp-table lm-cmp-out", ["", ...names], rowsOf(F.resultRows(outA, outB), "diff")),
        ce("h3", "lm-h", "다른 입력"), inputs.length ? table("lm-cmp-table lm-cmp-in", ["", ...names], rowsOf(inputs, "")) : ce("p", "wb-dim", "입력이 같습니다."),
      );
    }

    const api = { panel, state: () => session?.state, idle: () => !!(calc || noPack) && runner.idle() && !jobs && session?.entry.status !== "saving", paintHead };
    live = api;
    paintHead();
    host.append(ce("p", "wb-dim lm-loading", "여는 중…"));
    runner.once({ choices: true }, (error, reply) => {
      if (error) return lacksPack(error) ? showNoPack() : say(String(error?.message || error));
      choices = Array.isArray(reply.out?.series) ? reply.out : {};
      calc?.setChoices(choices);
    });
    load().then(() => { paintHead(); if (!closed) panel.focusFirst(); });
    return api;
  }

  /** 끝내기 전(app.js): 남은 것을 쓴다. 못 쓰면 거짓을 줘 끝내기를 멈춘다 — 그 뒤 더 고치지 않고 다시 끝내면 참. */
  async function flush() {
    const e = session?.entry;
    if (!e || (await e.flush())) { warned = null; return true; }
    if (warned?.entry === e && warned.version === e.version) return true; // 경고 뒤 그대로일 때만 끝낸다
    warned = { entry: e, version: e.version };
    return false;
  }

  // 새로고침·창 숨김: 미저장분을 기다리지 않고 쓴다(화면이 사라지면 자동 저장 타이머가 돌지 않는다)
  const saveNow = () => { session?.entry.flush({ now: true }); };
  root.addEventListener?.("pagehide", saveNow);
  root.document?.addEventListener?.("visibilitychange", () => { if (root.document.visibilityState === "hidden") saveNow(); });

  const api = { open, flush, live: () => live, NO_PACK };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padLm = api;
})(typeof window !== "undefined" ? window : globalThis);
