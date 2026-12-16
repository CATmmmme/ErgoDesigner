// 내 선정기 탭(W7-12 P2-L5b): 저장 폴더의 정의(.mdsel) 목록 → 열기(입력 칸) → 계산 결과 보기, 가져오기(.mdsel·.mdpack)·내보내기·원본 PDF 첨부.
// 계산·검사·파일 읽기·쓰기는 Rust 명령 mysel_*(뒤쪽 mysel.rs 계약 그대로)이 하고, 여기서는 부르고 응답 글을 그대로 보이기만 한다. 경로는 웹에 오가지 않는다(고른 경로 글만 되돌려 줌).
// 정의 편집 화면(W8-10 L6): 표 형식으로 고치기·새로 만들기 → mysel_save(뒤쪽 계약 그대로, 지우기 없음). 참고처 Fluent 2. 시험: tests/mysel.test.js. 설계: docs/설계도.md 'mysel/mysel.js' 줄.
(function (root) {
  const DEF_FILTER = "내 선정기(.mdsel·.mdpack)";
  const DELAY_MS = 250; // 입력을 멈춘 뒤 계산하기까지 `[AI 제안]`
  const ROWS_MAX = 200; // 결과 표에 그리는 행 상한 `[AI 제안]`
  const CHIP = { 적합: "s-pass", 통과: "s-pass", 미달: "s-fail", 보류: "s-pending", 제외: "s-info" };
  const EMPTY = "내 선정기 정의가 아직 없습니다. '가져오기…' 로 .mdsel 또는 .mdpack 파일을 넣으세요."; // `[AI 제안]`

  // 오류는 글이나 Error, 엔진의 {code, message} 객체로 온다 — 어느 쪽이든 읽을 수 있는 글 하나로.
  const text = (e) => (e && typeof e === "object" && !(e instanceof Error) ? String(e.message ?? e.code ?? JSON.stringify(e)) : String(e?.message ?? e));
  // 엔진은 기본값(kind "number", scope "global")을 정의에서 생략한다.
  const kindOf = (s) => s.kind ?? (s.choices?.length ? "choice" : "number");
  const show = (v) => (v === null || v === undefined || v === "" ? "—" : typeof v === "object" ? JSON.stringify(v) : String(v));
  const pdfText = (pdfs) => {
    const n = pdfs?.length ?? 0;
    const miss = (pdfs ?? []).filter((p) => !p.present).length;
    return !n ? "PDF 없음" : miss ? `PDF ${n}개 중 ${miss}개 없음` : `PDF ${n}개`;
  };
  // 목록 안 키: ↑↓ 는 한 칸씩(끝에서 멈춤), Home·End 는 처음·끝. 갈 곳이 없으면 null.
  function nav(key, index, count) {
    if (!count) return null;
    if (key === "ArrowDown") return Math.min(index + 1, count - 1);
    if (key === "ArrowUp") return Math.max(index - 1, 0);
    if (key === "Home") return 0;
    if (key === "End") return count - 1;
    return null;
  }

  // ---- 편집 표 칸 정의(W8-10 L6) — 읽은 정의 객체를 그대로 두고 고친 칸만 바꾼다(모르는 키 보존, 기본값 생략 유지) ----
  const numOrText = (t) => (Number.isFinite(Number(t)) ? Number(t) : t); // 숫자로 안 읽히면 글 그대로 보내 엔진이 거절하게 한다
  const jsonOrText = (t) => {
    try {
      return JSON.parse(t);
    } catch {
      return t;
    }
  };
  const cellText = (v) => (v === undefined || v === null ? "" : typeof v === "object" ? JSON.stringify(v) : String(v));
  const txt = (k, label, required) => ({ label, get: (o) => cellText(o[k]), set: (o, t) => (t === "" && !required ? delete o[k] : (o[k] = t)) });
  const num = (k, label) => ({ label, get: (o) => cellText(o[k]), set: (o, t) => (t.trim() === "" ? delete o[k] : (o[k] = numOrText(t))) });
  const pick = (k, label, options, get) => ({ label, options, get, set: (o, t) => (o[k] = t) });
  const INPUT_COLS = [
    txt("key", "키", true), txt("label", "이름"), txt("unit", "단위"),
    pick("kind", "종류", ["number", "text", "choice", "list", "table"], kindOf),
    { label: "기본값", get: (o) => cellText(o.default), set: (o, t) => (t === "" ? delete o.default : (o.default = kindOf(o) === "number" ? numOrText(t) : kindOf(o) === "table" || kindOf(o) === "list" ? jsonOrText(t) : t)) },
    num("min", "최소"), num("max", "최대"),
    { label: "선택지(쉼표)", get: (o) => (o.choices ?? []).join(", "), set: (o, t) => (t.trim() === "" ? delete o.choices : (o.choices = t.split(",").map((x) => x.trim()).filter(Boolean))) },
    txt("note", "설명"),
  ];
  const CALC_COLS = [
    txt("key", "키", true), txt("label", "이름"), txt("unit", "단위"), txt("expr", "식", true),
    pick("scope", "범위", ["global", "row", "summary"], (o) => o.scope ?? "global"), num("round", "자리수"),
    { label: "보임", check: true, get: (o) => o.show !== false, set: (o, v) => (v ? delete o.show : (o.show = false)) },
  ];
  const CHECK_COLS = [txt("key", "키", true), txt("label", "이름"), txt("pass", "통과 조건", true), txt("hold", "보류 조건"), txt("reason", "사유"), txt("hold_reason", "보류 사유")];
  // 후보 표 칸: 그 열에 글 값이 하나라도 있으면 글 열(쓴 그대로), 아니면 JSON 으로 읽고 안 읽히면 글.
  const cellCol = (c, i, rows) => ({
    label: c.label || c.key || `열 ${i + 1}`,
    get: (r) => cellText(r[i]),
    set: (r, t) => {
      const seen = rows.map((x) => x[i]).filter((v) => v !== undefined && v !== "");
      const asText = typeof r[i] === "string" || (r[i] === undefined && !(seen.length && seen.every((v) => typeof v !== "string"))); // 그 칸의 원래 종류, 새 칸은 열의 다른 칸이 모두 숫자일 때만 숫자
      r[i] = asText ? t : t.trim() === "" ? "" : jsonOrText(t);
    },
  });
  // JS 숫자로 읽으면 값이 바뀌는 정수 글자(안전 정수 범위 밖)가 원본 글에 있는지. 문자열 안은 건너뛴다.
  const unsafeInt = (t) => (t.match(/"(?:[^"\\]|\\.)*"|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?/g) ?? []).some((k) => /^-?\d+$/.test(k) && !Number.isSafeInteger(Number(k)));
  const SHOWN_TOP = new Set(["format", "id", "name", "inputs", "calc", "checks"]);
  const NEW_DEF = () => ({ format: "mdesign.selector/1", id: "", name: "", tables: {}, inputs: [], calc: [], checks: [], select: { mode: "none" } });

  // ask(글, 단추 이름들, {focusIndex}) → 고른 이름 (app.js 의 앱 안 질문 대화상자).
  function create({ document, invoke, ask, box, delay = DELAY_MS, setTimer = setTimeout, clearTimer = clearTimeout }) {
    const st = { items: [], errors: [], listError: null, id: null, opened: null, values: {}, edit: null };
    let listSeq = 0, openSeq = 0, runSeq = 0, saveSeq = 0, timer = null, busy = false;
    const mk = (tag, cls, t) => {
      const e = document.createElement(tag);
      if (cls) e.className = cls;
      if (t !== undefined) e.textContent = t;
      return e;
    };
    const button = (label, title, fn) => {
      const b = mk("button", "btn", label);
      b.type = "button";
      b.title = title;
      b.setAttribute("aria-label", title);
      b.onclick = fn;
      return b;
    };

    const root_ = mk("div", "msel");
    root_.setAttribute("role", "region");
    root_.setAttribute("aria-label", "내 선정기");
    const bar = mk("div", "msel-bar");
    const importBtn = button("가져오기…", "내 선정기 정의(.mdsel) 또는 묶음(.mdpack) 파일 가져오기", () => importFile());
    const reloadBtn = button("새로 읽기", "저장된 정의 목록을 다시 읽기", () => refresh());
    const newBtn = button("새로 만들기", "빈 정의를 표 형식으로 새로 만들기", () => startNew());
    bar.append(mk("h2", "msel-title", "내 선정기"), importBtn, reloadBtn, newBtn);
    const listPane = mk("nav", "msel-list");
    listPane.setAttribute("aria-label", "내 선정기 정의 목록");
    const detail = mk("section", "msel-detail");
    detail.setAttribute("aria-label", "선택한 정의");
    const body = mk("div", "msel-body");
    body.append(listPane, detail);
    root_.append(bar, body);
    box.append(root_);

    // 알림은 공용 토스트 한 곳(R0721, notify.js).
    const say = (t, isError) => globalThis.padNotify?.(t, { level: isError ? "error" : "info" });
    // 파일 대화상자·가져오기처럼 한 번에 하나만 도는 일: 도는 동안 단추를 잠가 겹쳐 뜨지 않게 한다.
    async function exclusive(fn) {
      if (busy) return;
      busy = true;
      for (const b of [importBtn, reloadBtn, ...detail.querySelectorAll?.(".msel-act") ?? []]) b.disabled = true;
      try {
        return await fn();
      } catch (e) {
        say(text(e), true);
      } finally {
        busy = false;
        for (const b of [importBtn, reloadBtn, ...detail.querySelectorAll?.(".msel-act") ?? []]) b.disabled = false;
      }
    }

    // ---- 목록 ----
    function drawList() {
      const out = [];
      const btns = [];
      if (st.listError) {
        const p = mk("p", "msel-err", st.listError);
        p.setAttribute("role", "alert");
        out.push(p);
      } else if (!st.items.length && !st.errors.length) {
        out.push(mk("p", "msel-empty", EMPTY));
      }
      if (st.items.length) {
        const ul = mk("ul", "msel-items");
        st.items.forEach((it, i) => {
          const li = mk("li");
          const b = mk("button", `msel-item${it.id === st.id ? " on" : ""}`);
          b.type = "button";
          b.title = `${it.name || it.id} (${it.id}) 열기`;
          if (it.id === st.id) b.setAttribute("aria-current", "true");
          b.append(mk("span", "msel-name", it.name || it.id), mk("span", "msel-id", it.id), mk("span", "msel-pdf", pdfText(it.pdfs)));
          b.onclick = () => openDef(it.id);
          b.onkeydown = (e) => {
            const j = nav(e.key, i, st.items.length);
            if (j === null) return;
            e.preventDefault?.();
            btns[j].focus?.();
          };
          btns.push(b);
          li.append(b);
          ul.append(li);
        });
        out.push(ul);
      }
      if (st.errors.length) {
        const ul = mk("ul", "msel-errors");
        ul.setAttribute("aria-label", "읽지 못한 정의");
        for (const e of st.errors) ul.append(mk("li", "msel-err", `${e.file}: ${e.error}`));
        out.push(mk("h3", "msel-sub", `읽지 못한 정의 ${st.errors.length}개`), ul);
      }
      listPane.replaceChildren(...out);
      listBtns = btns;
    }
    let listBtns = [];

    async function refresh() {
      const my = ++listSeq;
      let r;
      try {
        r = await invoke("mysel_list");
      } catch (e) {
        if (my !== listSeq) return;
        Object.assign(st, { items: [], errors: [], listError: `목록을 읽지 못했습니다: ${text(e)}` });
        return drawList();
      }
      if (my !== listSeq) return;
      Object.assign(st, { items: r?.items ?? [], errors: r?.errors ?? [], listError: null });
      drawList();
      if (st.id && !st.items.some((i) => i.id === st.id)) {
        if (st.edit && (dirty() || st.edit.saving)) say(`목록에서 '${st.id}' 정의가 보이지 않지만 고친 내용이 있어 편집 화면을 그대로 둡니다`, false);
        else closeDef();
      }
    }

    // ---- 열기·계산 ----
    function closeDef() {
      openSeq++;
      runSeq++;
      saveSeq++; // 탭을 닫으면 진행 중 저장 응답도 버린다
      clearTimer(timer);
      Object.assign(st, { id: null, opened: null, values: {}, edit: null });
      detail.replaceChildren(mk("p", "msel-empty", "왼쪽 목록에서 정의를 고르면 입력 칸과 계산 결과가 보입니다."));
    }

    async function openDef(id) {
      if (!(await leaveEdit())) return;
      const my = ++openSeq;
      runSeq++;
      clearTimer(timer);
      Object.assign(st, { id, opened: null, values: {} });
      drawList();
      detail.replaceChildren(mk("p", "msel-empty", "여는 중…"));
      let o;
      try {
        o = JSON.parse(await invoke("mysel_open", { id }));
        if (!o || typeof o !== "object") throw new Error("엔진 응답이 객체가 아닙니다");
      } catch (e) {
        if (my !== openSeq) return;
        const p = mk("p", "msel-err", `열지 못했습니다: ${text(e)}`);
        p.setAttribute("role", "alert");
        const acts = mk("div", "msel-acts");
        acts.append(exportButton()); // 내보내기는 엔진을 부르지 않아 팩이 없어도 된다
        return detail.replaceChildren(p, acts);
      }
      if (my !== openSeq) return;
      st.opened = o;
      drawDetail();
      await runNow();
    }

    let resultBox = null;
    const exportButton = () => Object.assign(button("내보내기…", "이 정의를 새 파일(.mdsel 또는 .mdpack)로 내보내기", () => exportDef()), { className: "btn msel-act" });
    function drawDetail() {
      const o = st.opened;
      const def = o.definition;
      const item = st.items.find((i) => i.id === st.id);
      const head = mk("div", "msel-head");
      head.append(mk("h3", "msel-def", def?.name || item?.name || st.id), mk("code", "msel-id", st.id));
      const acts = mk("div", "msel-acts");
      const pdf = button("PDF 첨부…", "이 정의의 원본 카탈로그 PDF 첨부하기", () => attachPdf());
      const edt = button("편집", "이 정의를 표 형식으로 고치기", () => startEdit());
      const canEdit = !!def && typeof def === "object" && !!o.hash && typeof o.text === "string"; // 읽지 못한 정의·지문·원본 글 없는 응답은 고칠 수 없다
      const big = canEdit && unsafeInt(o.text);
      edt.disabled = !canEdit || big;
      for (const b of [edt, pdf]) b.className += " msel-act";
      acts.append(edt, pdf, exportButton());
      const out = [head, acts];
      if (big) out.push(mk("p", "msel-note", "이 정의에는 JS 가 정확히 읽지 못하는 큰 정수(±9007199254740991 밖)가 있어 편집하면 값이 바뀔 수 있으므로 편집을 막았습니다."));
      if (o.ok === false || o.problems?.length) {
        const ul = mk("ul", "msel-err-list");
        ul.setAttribute("role", "alert");
        for (const p of o.problems?.length ? o.problems : [o.error ? text(o.error) : "엔진이 정의를 받아들이지 않았습니다"]) ul.append(mk("li", "msel-err", text(p)));
        out.push(mk("h3", "msel-sub", "정의의 문제"), ul);
      }
      const inputs = def?.inputs ?? [];
      if (inputs.length) {
        const form = mk("form", "msel-form");
        form.setAttribute("aria-label", "입력");
        form.onsubmit = (e) => {
          e?.preventDefault?.();
          runNow();
        };
        inputs.forEach((s, i) => form.append(field(s, i, o.initial ?? {})));
        form.append(button("계산", "입력값으로 다시 계산하기", () => runNow()));
        out.push(mk("h3", "msel-sub", "입력"), form);
      }
      resultBox = mk("div", "msel-result");
      resultBox.setAttribute("aria-live", "polite");
      out.push(mk("h3", "msel-sub", "결과"), resultBox);
      detail.replaceChildren(...out);
    }

    // 입력 한 칸. 숫자·글·고르기만 고칠 수 있고, 표·목록 칸은 처음 값 그대로 계산한다(값은 편집 화면의 기본값 칸에서 바꾼다).
    function field(spec, i, initial) {
      const row = mk("div", "msel-field");
      const id = `msel-in-${i}`;
      const label = spec.label || spec.key;
      const start = initial[spec.key] ?? spec.default;
      st.values[spec.key] = { spec, edited: false, text: start === undefined || start === null ? "" : typeof start === "object" ? JSON.stringify(start) : String(start) };
      const cell = st.values[spec.key];
      if (kindOf(spec) === "table" || kindOf(spec) === "list") {
        row.append(mk("span", "msel-label", label), mk("span", "msel-note", `${kindOf(spec) === "table" ? "표" : "목록"} 칸 — 처음 값으로 계산합니다(값은 '편집'의 기본값 칸에서 바꿉니다)`));
        return row;
      }
      const lb = mk("label", "msel-label", label);
      lb.htmlFor = id;
      let ctl;
      if (kindOf(spec) === "choice") {
        ctl = mk("select", "msel-ctl");
        for (const c of spec.choices ?? []) ctl.append(Object.assign(mk("option", "", String(c)), { value: String(c) }));
        ctl.onchange = () => edit(cell, ctl.value, true);
      } else {
        ctl = mk("input", "msel-ctl");
        ctl.type = "text";
        if (kindOf(spec) === "number") ctl.setAttribute("inputmode", "decimal");
        ctl.oninput = () => edit(cell, ctl.value, false);
        ctl.onkeydown = (e) => e.key === "Enter" && !isImeKeyEvent(e) && (e.preventDefault?.(), runNow());
      }
      ctl.id = id;
      ctl.value = cell.text;
      if (spec.note) ctl.title = spec.note;
      row.append(lb, ctl);
      if (spec.unit) row.append(mk("span", "msel-unit", spec.unit));
      return row;
    }
    function edit(cell, value, now) {
      Object.assign(cell, { text: value, edited: true });
      if (now) return runNow();
      clearTimer(timer);
      timer = setTimer(runNow, delay);
    }

    // 엔진에 보낼 입력 객체의 JSON 글. 숫자 칸은 숫자로 읽히면 숫자, 아니면 글 그대로(엔진이 '숫자여야 합니다' 로 거절하고 그 글이 결과에 보인다). 빈 숫자 칸은 뺀다.
    function valuesText() {
      const v = {};
      for (const { spec, text: t } of Object.values(st.values)) {
        const kind = kindOf(spec);
        if (kind === "number") {
          if (t.trim() === "") continue;
          const n = Number(t);
          v[spec.key] = Number.isFinite(n) ? n : t;
        } else if (kind === "table" || kind === "list") {
          if (t) v[spec.key] = JSON.parse(t);
        } else v[spec.key] = t;
      }
      return JSON.stringify(v);
    }

    async function runNow() {
      clearTimer(timer);
      const id = st.id;
      if (!id || !st.opened || !resultBox) return;
      const my = ++runSeq;
      const target = resultBox;
      let res;
      try {
        res = JSON.parse(await invoke("mysel_run", { id, values: valuesText() }));
      } catch (e) {
        if (my !== runSeq) return; // 늦게 온 옛 응답은 버린다
        const p = mk("p", "msel-err", `계산하지 못했습니다: ${text(e)}`);
        p.setAttribute("role", "alert");
        return target.replaceChildren(p);
      }
      if (my !== runSeq) return;
      target.replaceChildren(...drawResult(res));
    }

    function drawResult(res) {
      const out = [];
      if (!res || res.ok === false || res.error) {
        const p = mk("p", "msel-err", `계산 오류: ${res?.error ? text(res.error) : res?.message ? text(res.message) : JSON.stringify(res)}`);
        p.setAttribute("role", "alert");
        return [p];
      }
      const c = res.counts || {};
      out.push(mk("p", "msel-counts", `적합 ${c.적합 ?? 0} · 보류 ${c.보류 ?? 0} · 제외 ${c.제외 ?? 0}`));
      for (const [cls, list] of [["msel-err", res.errors], ["msel-warn", res.warnings]]) {
        if (!list?.length) continue;
        const ul = mk("ul", `msel-lines ${cls}`);
        if (cls === "msel-err") ul.setAttribute("role", "alert");
        for (const t of list) ul.append(mk("li", "", text(t)));
        out.push(ul);
      }
      const defs = st.opened?.definition?.calc ?? [];
      const calcs = defs.filter((x) => x.scope === "row");
      const globals = defs.filter((x) => x.scope !== "row");
      if (globals.length) {
        const dl = mk("dl", "msel-globals");
        for (const x of globals) dl.append(mk("dt", "", `${x.label || x.key}${x.unit ? ` (${x.unit})` : ""}`), mk("dd", "msel-num", show(res.globals?.[x.key])));
        out.push(mk("h3", "msel-sub", "공통 계산"), dl);
      }
      const rows = res.rows ?? [];
      if (!rows.length) return [...out, mk("p", "msel-empty", "후보 행이 없습니다.")];
      const wrap = mk("div", "msel-table-wrap");
      const table = mk("table", "msel-table");
      table.setAttribute("aria-label", "계산 결과 표");
      const head = mk("tr");
      for (const h of ["모델", "판정", ...calcs.map((x) => `${x.label || x.key}${x.unit ? ` (${x.unit})` : ""}`), "판정 항목", "사유"]) {
        const th = mk("th", "", h);
        th.scope = "col";
        head.append(th);
      }
      table.append(head);
      for (const r of rows.slice(0, ROWS_MAX)) {
        const tr = mk("tr");
        const st1 = mk("td");
        st1.append(mk("span", `chip ${CHIP[r.status] || ""}`, r.status));
        const checks = mk("td");
        for (const k of r.checks ?? []) {
          const cmp = k.op ? ` (${show(k.value)} ${k.op} ${show(k.limit)})` : "";
          const chip = mk("span", `chip ${CHIP[k.status] || ""}`, `${k.label || k.key} ${k.status}${cmp}`);
          if (k.reason) chip.title = k.reason;
          checks.append(chip);
        }
        tr.append(mk("td", "", show(r.model)), st1, ...calcs.map((x) => mk("td", "msel-num", show(r.values?.[x.key]))), checks, mk("td", "", (r.reasons ?? []).join("; ")));
        table.append(tr);
      }
      wrap.append(table);
      out.push(wrap);
      if (rows.length > ROWS_MAX) out.push(mk("p", "msel-note", `…외 ${rows.length - ROWS_MAX}행은 그리지 않았습니다`));
      return out;
    }

    // ---- 정의 편집(W8-10 L6): 표 형식. 읽은 정의 객체(draft)를 그대로 두고 고친 칸만 바꿔 글로 만든다 ----
    const dirty = () => !!st.edit && JSON.stringify(st.edit.draft) !== st.edit.snap;
    const alertBox = (cls, t) => {
      const p = mk("p", cls, t);
      p.setAttribute("role", "alert");
      return p;
    };

    // 편집을 벗어나도 되는지: 고친 것이 있을 때만 묻는다(기본 초점 취소). 저장 중에는 벗어나지 않는다.
    async function leaveEdit() {
      const e = st.edit;
      if (!e) return true;
      if (e.saving) return say("저장 중입니다 — 끝난 뒤에 다시 하세요", false), false;
      if (dirty() && (await ask("고친 내용이 있습니다. 버리고 나갈까요?", ["버리기", "취소"], { focusIndex: 1 })) !== "버리기") return false;
      if (st.edit === e) st.edit = null;
      saveSeq++;
      return true;
    }

    async function startEdit() {
      const o = st.opened;
      if (!o?.definition || !o.hash || typeof o.text !== "string" || unsafeInt(o.text) || !(await leaveEdit())) return;
      if (st.opened !== o) return; // 묻는 동안 다른 정의로 바뀜
      clearTimer(timer);
      runSeq++;
      let draft;
      try {
        draft = JSON.parse(o.text); // 편집 모델은 저장된 원본 글 — definition(정규화본)은 보이기에만 쓴다
      } catch {
        return say("저장된 정의 글을 읽지 못해 편집할 수 없습니다", true);
      }
      st.edit = { mode: "edit", id: st.id, hash: o.hash, draft, snap: JSON.stringify(draft), saving: false };
      drawEdit();
    }

    async function startNew() {
      if (!(await leaveEdit())) return;
      closeDef();
      const draft = NEW_DEF();
      st.edit = { mode: "new", id: null, hash: null, draft, snap: JSON.stringify(draft), saving: false };
      drawList();
      drawEdit();
    }

    async function cancelEdit() {
      if (!(await leaveEdit())) return;
      if (st.opened) {
        drawDetail();
        await runNow();
      } else closeDef();
    }

    function drawEdit() {
      const e = st.edit;
      const d = e.draft;
      const rowEls = {};
      const msg = mk("div", "msel-edit-msg");
      e.msg = msg;
      const saveBtn = button("저장", "엔진 검사를 거쳐 정의를 저장하기", () => save());
      const cancelBtn = button("취소", "고치기를 그만두고 계산 화면으로 돌아가기", () => cancelEdit());
      e.saveBtn = saveBtn;
      e.statics = [saveBtn, cancelBtn];
      e.repaints = [];
      const acts = mk("div", "msel-acts");
      acts.append(saveBtn, cancelBtn);
      const out = [mk("h3", "msel-def", e.mode === "new" ? "새 정의 만들기" : `정의 편집 — ${d.name || e.id}`), acts, msg];

      const field = (label, get, set, disabled) => {
        const row = mk("div", "msel-field");
        const lb = mk("label", "msel-label", label);
        const ctl = mk("input", "msel-ctl");
        ctl.type = "text";
        ctl.value = get();
        ctl.id = `msel-ed-${label}`;
        lb.htmlFor = ctl.id;
        ctl.disabled = !!disabled;
        ctl.oninput = () => !e.saving && set(ctl.value);
        row.append(lb, ctl);
        return [row, ctl];
      };
      const [nameRow, nameCtl] = field("이름", () => d.name ?? "", (t) => (d.name = t));
      const [idRow, idCtl] = field("id", () => d.id ?? "", (t) => (d.id = t), e.mode !== "new");
      idCtl.title = e.mode === "new" ? "새 정의의 id(영문·숫자·_ . -, 저장 뒤에는 바꿀 수 없음)" : "저장된 정의의 id 는 바꿀 수 없습니다";
      e.idCtl = idCtl;
      e.statics.push(nameCtl);
      out.push(mk("h3", "msel-sub", "기본 정보"), nameRow, idRow);
      // 표 하나: items 배열의 줄을 칸마다 입력으로. 줄 더하기·빼기·순서 옮기기는 배열만 바꾼다(없던 구역은 줄을 더할 때 비로소 정의에 붙인다).
      const grid = (name, title, items, cols, fresh) => {
        const wrap = mk("div", "msel-table-wrap");
        const table = mk("table", "msel-table msel-grid");
        table.setAttribute("aria-label", title);
        let paint;
        const addBtn = button("줄 더하기", `${title} 표에 줄 더하기`, () => {
          if (!d[name] && !name.includes(".")) d[name] = items;
          if (e.saving) return;
          items.push(fresh());
          paint((c) => c[items.length - 1].first);
        });
        const mkCtl = (c, it, i) => {
          const ctl = mk(c.options ? "select" : "input", "msel-ctl");
          if (c.check) {
            ctl.type = "checkbox";
            ctl.checked = c.get(it);
            ctl.onchange = () => !e.saving && c.set(it, ctl.checked);
          } else if (c.options) {
            const cur = c.get(it);
            for (const v of c.options.includes(cur) ? c.options : [...c.options, cur]) ctl.append(Object.assign(mk("option", "", String(v)), { value: String(v) }));
            ctl.value = cur;
            ctl.onchange = () => !e.saving && c.set(it, ctl.value);
          } else {
            ctl.type = "text";
            ctl.value = c.get(it);
            ctl.oninput = () => !e.saving && c.set(it, ctl.value);
          }
          ctl.disabled = e.saving; // 저장 중에는 막는다
          ctl.setAttribute("aria-label", `${title} ${i + 1}번 줄 ${c.label}`);
          return ctl;
        };
        paint = (pickFocus) => {
          const head = mk("tr");
          for (const h of ["#", ...cols.map((c) => c.label), "줄"]) {
            const th = mk("th", "", h);
            th.scope = "col";
            head.append(th);
          }
          const trs = [head];
          const ctls = [];
          items.forEach((it, i) => {
            const tr = mk("tr");
            rowEls[`${name}[${i}]`] = tr;
            const n = mk("th", "msel-num", String(i + 1));
            n.scope = "row";
            tr.append(n);
            const first = [];
            for (const c of cols) {
              const td = mk("td");
              const ctl = mkCtl(c, it, i);
              first.push(ctl);
              td.append(ctl);
              tr.append(td);
            }
            const act = mk("td", "msel-rowacts");
            const act1 = (label, what, fn, off) => {
              const b = button(label, `${title} ${i + 1}번 줄 ${what}`, () => {
                if (e.saving) return;
                fn();
                paint((c) => c[off(i)]?.[what === "빼기" ? "rm" : what === "위로" ? "up" : "down"]);
              });
              return b;
            };
            const up = act1("↑", "위로", () => items.splice(i - 1, 0, items.splice(i, 1)[0]), (k) => k - 1);
            const down = act1("↓", "아래로", () => items.splice(i + 1, 0, items.splice(i, 1)[0]), (k) => k + 1);
            const rm = act1("빼기", "빼기", () => items.splice(i, 1), (k) => Math.min(k, items.length - 1));
            up.disabled = e.saving || i === 0;
            down.disabled = e.saving || i === items.length - 1;
            rm.disabled = e.saving;
            act.append(up, down, rm);
            tr.append(act);
            trs.push(tr);
            ctls.push({ first: first[0], up: up.disabled ? down : up, down: down.disabled ? up : down, rm });
          });
          table.replaceChildren(...trs);
          if (pickFocus) (pickFocus(ctls) ?? addBtn).focus?.();
        };
        paint(null);
        e.repaints.push(paint);
        e.statics.push(addBtn);
        wrap.append(table);
        return [mk("h3", "msel-sub", `${title}`), wrap, addBtn];
      };
      for (const [name, title, cols, fresh] of [["inputs", "입력", INPUT_COLS, () => ({ key: "" })], ["calc", "계산", CALC_COLS, () => ({ key: "", expr: "" })], ["checks", "판정", CHECK_COLS, () => ({ key: "", pass: "" })]]) {
        out.push(...grid(name, title, d[name] ?? [], cols, fresh));
      }
      // 후보 표: select.table 이 가리키는 표가 파일 안 행(rows)일 때만 고친다. 아니면 읽기 전용으로 이유를 적는다.
      const tn = d.select?.table;
      const tb = tn && d.tables?.[tn];
      const cand = tb && !tb.rows_from && Array.isArray(tb.columns) && tb.columns.length && Array.isArray(tb.rows) && tb.rows.every((r) => Array.isArray(r));
      if (cand) out.push(...grid(`tables.${tn}.rows`, `후보 표(${tn})`, tb.rows, tb.columns.map((c, i) => cellCol(c, i, tb.rows)), () => tb.columns.map(() => undefined)));
      else out.push(mk("h3", "msel-sub", "후보 표"), mk("p", "msel-note", !tn ? "이 정의에는 후보 표가 없습니다." : !tb ? `후보 표 '${tn}' 를 정의에서 찾지 못해 표로 고칠 수 없습니다.` : `후보 표 '${tn}' 는 카탈로그 참조(rows_from)이거나 행·열 모양이 표로 고칠 수 없는 꼴이라 읽기 전용입니다.`));
      const kept = Object.keys(d).filter((k) => !SHOWN_TOP.has(k));
      out.push(mk("p", "msel-note", `표로 고치지 않고 그대로 보존하는 부분: ${kept.length ? kept.join(", ") : "없음"}`));
      e.rowEls = rowEls;
      detail.replaceChildren(...out);
      (e.mode === "new" ? idCtl : nameRow.children[1]).focus?.();
    }

    // 저장 중에는 편집 칸·줄 단추를 막고 끝나면 푼다(저장 요청에 실린 글과 화면이 어긋나지 않게).
    function setSaving(e, on) {
      e.saving = on;
      for (const el of e.statics) el.disabled = on;
      e.idCtl.disabled = on || e.mode !== "new";
      for (const p of e.repaints) p(null);
    }

    // 문제 목록·알림을 편집 화면 위쪽 상자에 보이고, 'inputs[2]: …' 처럼 줄을 가리키면 그 줄을 표시한다.
    function showEditMsg(e, lines, notice) {
      for (const tr of Object.values(e.rowEls)) {
        tr.className = "";
        tr.setAttribute?.("aria-invalid", "false");
      }
      const out = [];
      if (notice) out.push(alertBox("msel-err", notice));
      if (lines.length) {
        const ul = mk("ul", "msel-err-list");
        ul.setAttribute("role", "alert");
        for (const p of lines) {
          ul.append(mk("li", "msel-err", p));
          // 엔진 문제 글 앞머리: 읽기 단계는 `calc[1]`, 검사 단계는 `calc(y)`·`inputs[0](x)`(schema.py) — 키로 적힌 것은 줄 번호로 바꾼다
          const m = /^(inputs|calc|checks)(?:\[(\d+)\])?(?:\(([^)]*)\))?/.exec(p);
          const n = !m ? -1 : m[2] !== undefined ? Number(m[2]) : m[3] !== undefined ? (e.draft[m[1]] ?? []).findIndex((x) => x?.key === m[3]) : -1;
          const tr = n >= 0 && e.rowEls[`${m[1]}[${n}]`];
          if (tr) {
            tr.className = "msel-bad";
            tr.setAttribute("aria-invalid", "true");
          }
        }
        out.push(mk("h3", "msel-sub", "저장하지 않았습니다 — 정의의 문제"), ul);
      }
      e.msg.replaceChildren(...out);
    }

    async function save() {
      const e = st.edit;
      if (!e || e.saving) return; // 저장 중 두 번 눌러도 호출은 한 번
      setSaving(e, true);
      const my = ++saveSeq;
      let r;
      try {
        r = await invoke("mysel_save", { id: e.id, text: JSON.stringify(e.draft, null, 2), expected: e.hash });
        if (typeof r === "string") r = JSON.parse(r);
      } catch (err) {
        if (my !== saveSeq) return;
        setSaving(e, false);
        return showEditMsg(e, [], `저장하지 못했습니다: ${text(err)}`);
      }
      if (my !== saveSeq) return; // 탭을 닫았거나 편집을 벗어남
      setSaving(e, false);
      const s = r?.status;
      if (s === "saved") {
        st.edit = null;
        say(`'${r.name || r.id}'(${r.id}) 를 저장했습니다${r.created ? "(새 정의)" : ""}`, false);
        const o0 = openSeq;
        await refresh();
        if (my !== saveSeq || o0 !== openSeq) return; // 목록을 기다리는 사이 탭을 닫았거나 다른 정의를 열었다
        return openDef(r.id);
      }
      if (s === "invalid") return showEditMsg(e, (r.problems ?? []).map(text));
      if (s === "conflict") {
        showEditMsg(e, [], `같은 id '${r.id}'(${r.name || r.id}) 의 정의가 이미 있어 저장하지 않았습니다 — 덮어쓰지 않습니다. id 를 바꿔 다시 저장하세요.`);
        return e.idCtl.focus?.();
      }
      if (s === "stale") {
        showEditMsg(e, [], "그 사이 저장된 정의가 바뀌었습니다 — 다시 열어야 저장할 수 있습니다.");
        if ((await ask("그 사이 정의가 바뀌었습니다. 내 편집을 버리고 바뀐 정의를 다시 열까요?", ["편집 버리고 다시 열기", "취소"], { focusIndex: 1 })) !== "편집 버리고 다시 열기") return;
        if (st.edit !== e || my !== saveSeq) return;
        st.edit = null;
        const o0 = openSeq;
        await refresh();
        if (my !== saveSeq || o0 !== openSeq) return;
        return openDef(e.id);
      }
      showEditMsg(e, [], `알 수 없는 저장 결과: ${JSON.stringify(r)}`);
    }

    // ---- 가져오기·첨부·내보내기 ----
    async function pick(exts, saving) {
      return invoke("dialog_pick", { filter: DEF_FILTER, exts, saving });
    }

    const importFile = () =>
      exclusive(async () => {
        const path = await pick(["mdsel", "mdpack"], false);
        if (!path) return;
        let r = await invoke("mysel_import", { path, replace: false });
        if (r.status === "conflict") {
          const answer = await ask(`'${r.name || r.id}'(${r.id}) 정의가 이미 있고 내용이 다릅니다. 바꾸면 옛 정의는 replaced 폴더에 복사해 둡니다.`, ["바꾸기", "취소"], { focusIndex: 1 });
          if (answer !== "바꾸기") return say(`'${r.name || r.id}'(${r.id}) 는 충돌이라 바꾸지 않았습니다`, false);
          r = await invoke("mysel_import", { path, replace: true });
        }
        const warn = r.warnings?.length ? ` — 주의: ${r.warnings.join(" / ")}` : "";
        const who = `'${r.name || r.id}'(${r.id})`;
        if (r.status === "invalid") say(`가져오지 못했습니다: ${(r.problems ?? []).join(" / ") || "정의가 올바르지 않습니다"}`, true);
        else if (r.status === "same") say(`${who} 는 이미 같은 정의가 있어 바꾼 것이 없습니다${warn}`, false);
        else if (r.status === "imported") say(`${who} 를 가져왔습니다(PDF ${r.pdf_count ?? 0}개)${warn}`, false);
        else say(`알 수 없는 가져오기 결과: ${JSON.stringify(r)}`, true);
        await refresh();
        if (r.status === "imported" && st.id === r.id) await openDef(r.id); // 열려 있던 정의가 바뀌었다
      });

    const attachPdf = () =>
      exclusive(async () => {
        const id = st.id;
        if (!id) return;
        const path = await invoke("dialog_pick", { filter: "원본 PDF(.pdf)", exts: ["pdf"], saving: false });
        if (!path) return;
        const r = await invoke("mysel_attach_pdf", { id, path });
        say(`PDF 를 첨부했습니다(${r.source?.pdf ?? r.source?.id ?? "원본"})${r.moved_old ? " — 같은 이름의 다른 PDF 는 pdf_replaced 폴더로 옮겨 두었습니다" : ""}`, false);
        await refresh();
      });

    const exportDef = () =>
      exclusive(async () => {
        const id = st.id;
        if (!id) return;
        const withPdf = st.items.find((i) => i.id === id)?.pdfs?.some((p) => p.present);
        let includePdf = false;
        if (withPdf) {
          const answer = await ask("첨부한 PDF 도 함께 .mdpack 으로 내보낼까요?", ["PDF 포함(.mdpack)", "정의만(.mdsel)", "취소"]);
          if (answer === "취소" || !answer) return;
          includePdf = answer.startsWith("PDF 포함");
        }
        const path = await invoke("dialog_pick", { filter: includePdf ? "내 선정기 묶음(.mdpack)" : "내 선정기 정의(.mdsel)", exts: [includePdf ? "mdpack" : "mdsel"], saving: true });
        if (!path) return;
        const r = await invoke("mysel_export", { id, path, includePdf });
        say(`내보냈습니다(.${r.format}, PDF ${r.pdf_count ?? 0}개)`, false);
      });

    closeDef();
    drawList();
    return {
      st,
      nav,
      refresh,
      openDef,
      runNow,
      importFile,
      attachPdf,
      exportDef,
      startEdit,
      startNew,
      cancelEdit,
      save,
      confirmLeave: leaveEdit, // 탭을 닫기 전: 고친 것이 있을 때만 묻는다
      stop: closeDef, // 탭을 닫을 때: 예약한 계산을 취소하고 늦게 오는 열기·계산 응답을 버린다
      // 탭이 보일 때: 목록을 다시 읽고 처음 누를 곳에 초점을 둔다.
      async show() {
        await refresh();
        (listBtns[0] ?? importBtn).focus?.();
      },
      items: () => listBtns,
    };
  }

  const api = { create, nav, pdfText, EMPTY };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padMysel = api;
})(typeof window !== "undefined" ? window : globalThis);
