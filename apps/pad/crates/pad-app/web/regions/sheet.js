// W8-2: 계산은 Rust 몫. 캔버스 하나·편집 입력칸 하나로 희소 시트를 다룬다.
(function (root) {
  const LIMITS = Object.freeze({ columns: 16384, rows: 1048576, cells: 100000, text: 4096 });
  const clone = (v) => JSON.parse(JSON.stringify(v));
  const tsv = () => root.padTable || (typeof require === "function" ? require("./table.js") : null);
  const element = (doc, tag, cls = "", text) => {
    const el = doc.createElement(tag); el.className = cls;
    if (text !== undefined) el.textContent = text;
    return el;
  };
  function column(n) {
    let s = "";
    for (n++; n; n = Math.floor((n - 1) / 26)) s = String.fromCharCode(65 + (n - 1) % 26) + s;
    return s;
  }
  const address = (p) => column(p.c) + (p.r + 1);
  function parseAddress(s) {
    const m = /^([A-Z]{1,3})([1-9][0-9]*)$/.exec(s);
    if (!m) return null;
    const c = [...m[1]].reduce((n, ch) => n * 26 + ch.charCodeAt(0) - 64, 0) - 1, r = Number(m[2]) - 1;
    return c < LIMITS.columns && r < LIMITS.rows ? { r, c } : null;
  }
  function normalizedRange(text) {
    if (typeof text !== "string") return null;
    const parts = text.split(":").map(parseAddress);
    if (parts.length > 2 || parts.some((p) => !p)) return null;
    const a = parts[0], b = parts[1] || a;
    const first = address({ r: Math.min(a.r, b.r), c: Math.min(a.c, b.c) }), last = address({ r: Math.max(a.r, b.r), c: Math.max(a.c, b.c) });
    return first === last ? first : `${first}:${last}`;
  }
  function clean(spec) {
    if (!spec || typeof spec !== "object" || Array.isArray(spec)) throw new Error("시트 모양이 없습니다");
    return Object.fromEntries(["cells", "names", "cols", "rows"].filter((k) => spec[k] != null).map((k) => [k, clone(spec[k])]));
  }
  function check(spec) {
    for (const k of ["cells", "names", "cols", "rows"]) {
      if (spec[k] != null && (typeof spec[k] !== "object" || Array.isArray(spec[k]))) throw new Error(`시트 ${k}는 객체여야 합니다`);
    }
    const cells = Object.entries(spec.cells || {});
    if (cells.length > LIMITS.cells) throw new Error("시트 칸 100,000개 상한을 넘었습니다");
    for (const [a, s] of cells) {
      if (!parseAddress(a)) throw new Error("시트 주소 상한을 넘었습니다");
      if (typeof s !== "string" || new TextEncoder().encode(s).length > LIMITS.text) throw new Error("칸 글 4096 바이트 상한을 넘었습니다");
    }
    return spec;
  }
  const setOp = (region, spec) => ({ op: "kind", kind: "sheet", region, spec: check(clean(spec)) });
  function putCells(spec, start, block) {
    if (!block.length || !parseAddress(address(start))) throw new Error("붙여넣을 위치가 없습니다");
    if (start.r + block.length > LIMITS.rows || block.some((row) => start.c + row.length > LIMITS.columns)) throw new Error("시트 주소 상한을 넘었습니다");
    const next = clean(spec); next.cells = { ...next.cells };
    block.forEach((row, dr) => row.forEach((s, dc) => {
      const a = address({ r: start.r + dr, c: start.c + dc });
      if (s === "") delete next.cells[a]; else next.cells[a] = s;
    }));
    return check(next);
  }
  function display(spec, result, a) {
    const cell = result?.cells?.[a];
    return cell?.error != null ? { text: "! 오류", error: `오류${cell.code ? ` (${cell.code})` : ""}: ${cell.error}` }
      : { text: String(cell?.text ?? spec.cells?.[a] ?? ""), error: "" };
  }
  function style(doc) {
    if (!doc.head || doc.getElementById?.("pad-sheet-style")) return;
    const link = element(doc, "link"); link.id = "pad-sheet-style"; link.rel = "stylesheet"; link.href = "regions/sheet.css"; doc.head.append(link);
  }
  // 표시 축: 덮어쓴 크기만 누적한다. 먼 주소도 전체 행·열을 순회하지 않는다.
  function axis(count, base, overrides, key) {
    const sizes = new Map(), deltas = [0];
    for (const [name, size] of Object.entries(overrides || {})) {
      const i = key(name);
      if (Number.isInteger(i) && i >= 0 && i < count && Number.isFinite(size) && size >= 0) sizes.set(i, size);
    }
    const indices = [...sizes.keys()].sort((a, b) => a - b);
    indices.forEach((i) => deltas.push(deltas.at(-1) + sizes.get(i) - base));
    function offset(i) {
      let lo = 0, hi = indices.length;
      while (lo < hi) { const mid = (lo + hi) >>> 1; if (indices[mid] < i) lo = mid + 1; else hi = mid; }
      return i * base + deltas[lo];
    }
    function at(px) {
      let lo = 0, hi = count;
      while (lo < hi) { const mid = (lo + hi) >>> 1; if (offset(mid + 1) <= px) lo = mid + 1; else hi = mid; }
      return Math.min(lo, count - 1);
    }
    function visible(scroll, length) {
      const cells = [];
      for (let i = at(scroll); i < count && offset(i) < scroll + length;) {
        const size = sizes.get(i) ?? base;
        if (size > 0) cells.push({ i, pos: offset(i) - scroll, size });
        const next = at(offset(i + 1)); i = Math.max(i + 1, next);
      }
      return cells;
    }
    return { offset, at, visible, size: (i) => sizes.get(i) ?? base, total: offset(count) };
  }
  // SH3 조건 글: `>5` `<5` `=글` `3..7`(사이). 비교 값은 보이는 글의 앞 토큰 수(단위는 무시), `=` 은 수가 아니면 글 같음(대소문자 무시) `[AI 제안]`.
  const leadNumber = (t) => { const w = String(t).trim().split(/\s+/)[0]; const n = w === "" ? NaN : Number(w); return Number.isFinite(n) ? n : null; };
  function parseCondition(text) {
    const t = String(text).trim(), between = /^(\S+?)\s*\.\.\s*(\S+)$/.exec(t), one = /^(>|<|=)\s*(.+)$/.exec(t);
    if (between) { const a = leadNumber(between[1]), b = leadNumber(between[2]); return a === null || b === null ? null : { op: "..", lo: Math.min(a, b), hi: Math.max(a, b) }; }
    return one ? { op: one[1], num: leadNumber(one[2]), text: one[2].trim().toLowerCase() } : null;
  }
  function matches(cond, shownText) {
    const t = String(shownText).trim(); if (!t) return false;
    const n = leadNumber(t);
    if (cond.op === "..") return n !== null && n >= cond.lo && n <= cond.hi;
    if (cond.op === "=") return cond.num !== null && n !== null ? n === cond.num : t.toLowerCase() === cond.text;
    return n !== null && cond.num !== null && (cond.op === ">" ? n > cond.num : n < cond.num);
  }
  const TONES = Object.freeze({ ok: "정상(초록)", warn: "주의(노랑)", error: "오류(빨강)" }), MAX_RULES = 64;
  function createGrid(doc, initial, { region, apply, result = null, call } = {}) {
    style(doc);
    let spec = check(clean(initial)), shown = result, p = { r: 0, c: 0 }, anchor = { ...p }, active = null;
    let composing = false, deferredBlur = false, sending = false, revision = 0, message = "", dragging = false;
    // 화면 상태(저장하지 않음 `[AI 제안]`): 필터 하나·조건부 서식 규칙·잘라 둔 범위.
    let filter = null, hiddenCount = 0, cutMark = null, filterHidden = new Set(); const rules = [];
    // 잘라 둔 뒤 칸 내용이 바뀌면(편집·되돌리기·바깥 갱신) 표시를 푼다 — 옛 글로 옮기지 않게.
    const sameCells = (x, y) => { x ??= {}; y ??= {}; const kx = Object.keys(x); return kx.length === Object.keys(y).length && kx.every((k) => Object.hasOwn(y, k) && x[k] === y[k]); }; // 키 순서와 무관한 칸별 비교
    const forgetCut = (next) => { if (cutMark && !sameCells(next.cells, spec.cells)) cutMark = null; };
    const queue = [], drafts = new Map(), queued = new Map();
    let draining = Promise.resolve(true);
    let scrollX = 0, scrollY = 0, width = 0, height = 0, xAxis, yAxis, metrics, lastView;
    const win = doc.defaultView || root, editable = typeof apply === "function";
    const host = element(doc, "div", "sheet-editor"), bar = element(doc, "div", "sheet-bar");
    const name = element(doc, "input", "sheet-name"), note = element(doc, "span", "sheet-note");
    name.setAttribute("aria-label", "시트 주소 또는 범위 이름"); name.disabled = !editable;
    note.setAttribute("role", "status");
    const viewport = element(doc, "div", "sheet-viewport"), canvas = element(doc, "canvas", "sheet-canvas");
    canvas.tabIndex = 0; canvas.setAttribute("role", "grid"); canvas.setAttribute("aria-label", "시트 격자");
    canvas.setAttribute("aria-rowcount", LIMITS.rows); canvas.setAttribute("aria-colcount", LIMITS.columns);
    const input = element(doc, "textarea", "sheet-input"); input.hidden = true; input.spellcheck = false;
    const tools = element(doc, "div", "sheet-tools");
    function tool(label, tip, run) {
      const b = element(doc, "button", "sheet-tool", label); b.type = "button"; b.title = tip; b.setAttribute("aria-label", tip);
      b.addEventListener("click", () => { void run().then(() => canvas.focus()); }); return b;
    }
    const field = (cls, label) => { const f = element(doc, "input", cls); f.setAttribute("aria-label", label); f.title = label; f.placeholder = label; return f; };
    const filterBox = field("sheet-filter", "필터 조건 (>5 · <5 · =글 · 3..7, 비우면 해제)"), ruleBox = field("sheet-rule", "서식 조건 (>5 · <5 · =글 · 3..7, 비우면 선택 범위 서식 지움)");
    const toneBox = element(doc, "select", "sheet-tone"); toneBox.setAttribute("aria-label", "서식 색");
    for (const [k, label] of Object.entries(TONES)) { const o = element(doc, "option", "", label); o.value = k; toneBox.append(o); }
    const mutable = !!(editable && call);
    tools.append(
      tool("정렬 ▲", "선택 범위를 기준 칸의 열로 오름차순 정렬 (Alt+Shift+↑)", () => sortRange(false)), tool("정렬 ▼", "선택 범위를 기준 칸의 열로 내림차순 정렬 (Alt+Shift+↓)", () => sortRange(true)),
      tool("아래로 채우기", "범위의 첫 행을 아래로 채우기 (Ctrl+D)", () => fillRange(true)), tool("오른쪽으로 채우기", "범위의 첫 열을 오른쪽으로 채우기 (Ctrl+R)", () => fillRange(false)),
      filterBox, ruleBox, toneBox,
    );
    for (const b of tools.children) if (b.tagName === "button") b.disabled = !mutable;
    bar.append(name, note); viewport.append(canvas, input); host.append(bar, tools, viewport);
    function range() { return { r0: Math.min(p.r, anchor.r), r1: Math.max(p.r, anchor.r), c0: Math.min(p.c, anchor.c), c1: Math.max(p.c, anchor.c) }; }
    function rangeText() { const s = range(), a = address({ r: s.r0, c: s.c0 }), b = address({ r: s.r1, c: s.c1 }); return a === b ? a : `${a}:${b}`; }
    function status() {
      const a = address(p), d = display(spec, shown, a);
      const view = filter ? ` · 필터 ${column(filter.c)}열 ${filter.text} (${hiddenCount}행 숨김)` : "";
      note.textContent = `${a} · ${spec.cells?.[a] ?? ""} · ${d.error || d.text}${view}${message ? ` · ${message}` : ""}`;
      if (doc.activeElement !== name) name.value = Object.entries(spec.names || {}).find(([, v]) => normalizedRange(v) === rangeText())?.[0] ?? rangeText();
    }
    function configure() {
      const css = win.getComputedStyle?.(host);
      const number = (token, fallback) => parseFloat(css?.getPropertyValue(token)) || fallback;
      // [AI 제안] 새 치수의 정본은 sheet.css 토큰. 가짜 DOM도 같은 기본값을 쓴다.
      metrics = { col: number("--sheet-col", 96), row: number("--sheet-row", 24), header: number("--sheet-header", 48), lines: number("--sheet-visible-rows", 12), font: number("--sheet-font-size", 14), inset: number("--sheet-inset", 4), stroke: number("--sheet-stroke", 1), mark: number("--sheet-mark", 3) };
      xAxis = axis(LIMITS.columns, metrics.col, spec.cols, (s) => parseAddress(`${s}1`)?.c);
      yAxis = axis(LIMITS.rows, metrics.row, { ...spec.rows, ...filterRows() }, (s) => Number(s) - 1);
    }
    // 필터가 숨길 행(크기 0 로 덮어 보기만 바꾼다 — 칸·계산·저장은 그대로). 첫 행(머리)은 늘 보인다.
    function filterRows() {
      hiddenCount = 0; filterHidden = new Set(); if (!filter) return {};
      const hidden = {};
      for (let r = filter.r0 + 1; r <= filter.r1; r++) {
        const d = display(spec, shown, address({ r, c: filter.c }));
        if (d.error || !matches(filter.cond, d.text)) { hidden[String(r + 1)] = 0; filterHidden.add(r); hiddenCount++; }
      }
      return hidden;
    }
    const toneOf = (r, c, d) => d.error ? null : rules.find((x) => r >= x.r0 && r <= x.r1 && c >= x.c0 && c <= x.c1 && matches(x.cond, d.text))?.tone ?? null;
    function positionInput() {
      if (!active) return;
      const left = metrics.header + xAxis.offset(active.c) - scrollX, top = metrics.row + yAxis.offset(active.r) - scrollY;
      Object.assign(input.style, { left: `${left}px`, top: `${top}px`, width: `${xAxis.size(active.c)}px`, height: `${yAxis.size(active.r)}px` });
    }
    function paint() {
      if (!metrics) configure();
      const css = win.getComputedStyle?.(host), context = canvas.getContext("2d");
      width = Math.max(metrics.header + 1, viewport.clientWidth || host.clientWidth || metrics.header + metrics.col * 6);
      height = metrics.row * (metrics.lines + 1);
      scrollX = Math.max(0, Math.min(scrollX, Math.max(0, xAxis.total - width + metrics.header)));
      scrollY = Math.max(0, Math.min(scrollY, Math.max(0, yAxis.total - height + metrics.row)));
      const ratio = win.devicePixelRatio || 1;
      canvas.width = Math.round(width * ratio); canvas.height = Math.round(height * ratio);
      canvas.style.height = `${height}px`;
      const xs = xAxis.visible(scrollX, width - metrics.header), ys = yAxis.visible(scrollY, height - metrics.row);
      lastView = { columns: xs.length, rows: ys.length, width, height };
      if (context) {
        const color = (token) => css?.getPropertyValue(token).trim() || "inherit";
        context.setTransform(ratio, 0, 0, ratio, 0, 0);
        context.fillStyle = color("--input"); context.fillRect(0, 0, width, height);
        context.font = `${metrics.font}px ${css?.getPropertyValue("--font-mono") || "monospace"}`;
        context.textBaseline = "middle"; context.lineWidth = metrics.stroke;
        const selected = range();
        context.save(); context.beginPath(); context.rect(metrics.header, metrics.row, width - metrics.header, height - metrics.row); context.clip();
        for (const y of ys) for (const x of xs) {
          const left = metrics.header + x.pos, top = metrics.row + y.pos, a = address({ r: y.i, c: x.i }), d = display(spec, shown, a);
          const chosen = y.i >= selected.r0 && y.i <= selected.r1 && x.i >= selected.c0 && x.i <= selected.c1;
          const tone = toneOf(y.i, x.i, d);
          if (tone) { context.fillStyle = color(`--${tone}-bg`); context.fillRect(left, top, x.size, y.size); }
          if (chosen) { context.fillStyle = color("--primary-bg"); context.fillRect(left, top, x.size, y.size); }
          context.strokeStyle = color("--border-strong"); context.strokeRect(left, top, x.size, y.size);
          if (d.error) { context.fillStyle = color("--error"); context.fillRect(left, top, metrics.mark, y.size); }
          if (d.text) {
            const numeric = !d.error && !spec.cells?.[a]?.startsWith("'") && /^[+-]?(?:\d|\.\d)/.test(d.text);
            context.fillStyle = color(d.error ? "--error" : tone ? `--${tone}-ink` : "--text"); context.textAlign = numeric ? "right" : "left";
            context.save(); context.beginPath(); context.rect(left + metrics.inset, top, Math.max(0, x.size - metrics.inset * 2), y.size); context.clip();
            context.fillText(d.text, left + (numeric ? x.size - metrics.inset : metrics.inset), top + y.size / 2); context.restore();
          }
        }
        context.strokeStyle = color("--primary"); context.lineWidth = metrics.stroke * 2;
        context.strokeRect(metrics.header + xAxis.offset(selected.c0) - scrollX, metrics.row + yAxis.offset(selected.r0) - scrollY, xAxis.offset(selected.c1 + 1) - xAxis.offset(selected.c0), yAxis.offset(selected.r1 + 1) - yAxis.offset(selected.r0));
        context.restore();
        context.fillStyle = color("--card"); context.fillRect(0, 0, width, metrics.row); context.fillRect(0, 0, metrics.header, height);
        context.fillStyle = color("--text-muted"); context.textAlign = "center";
        for (const x of xs) context.fillText(column(x.i), metrics.header + x.pos + x.size / 2, metrics.row / 2);
        for (const y of ys) context.fillText(String(y.i + 1), metrics.header / 2, metrics.row + y.pos + y.size / 2);
      }
      positionInput(); status();
    }
    function reveal() {
      const x = xAxis.offset(p.c), y = yAxis.offset(p.r), w = width - metrics.header, h = height - metrics.row;
      if (x < scrollX) scrollX = x; else if (x + xAxis.size(p.c) > scrollX + w) scrollX = Math.max(x, x + xAxis.size(p.c) - w);
      if (y < scrollY) scrollY = y; else if (y + yAxis.size(p.r) > scrollY + h) scrollY = Math.max(y, y + yAxis.size(p.r) - h);
    }
    function select(r, c, extend = false) {
      p = { r: Math.max(0, Math.min(LIMITS.rows - 1, r)), c: Math.max(0, Math.min(LIMITS.columns - 1, c)) };
      if (!extend) anchor = { ...p };
      message = ""; reveal(); paint();
    }
    function move(key, shift, ctrl = false) {
      let { r, c } = p;
      if (key === "Home") { c = 0; if (ctrl) r = 0; }
      else if (key === "Tab") {
        const index = Math.max(0, Math.min(LIMITS.rows * LIMITS.columns - 1, r * LIMITS.columns + c + (shift ? -1 : 1)));
        r = Math.floor(index / LIMITS.columns); c = index % LIMITS.columns;
      }
      else if (key === "Enter") r += shift ? -1 : 1;
      else if (key === "ArrowLeft") c--; else if (key === "ArrowRight") c++;
      else if (key === "ArrowUp") r--; else if (key === "ArrowDown") r++;
      if (key.startsWith("Arrow") || key === "Enter") { // Enter 도 숨은 행(필터·0 높이)을 건너뛴다
        const horizontal = key === "ArrowLeft" || key === "ArrowRight", axis = horizontal ? xAxis : yAxis;
        const step = key === "ArrowLeft" || key === "ArrowUp" || key === "Enter" && shift ? -1 : 1, limit = horizontal ? LIMITS.columns : LIMITS.rows;
        let i = horizontal ? c : r;
        while (i >= 0 && i < limit && axis.size(i) === 0) i += step;
        if (i < 0 || i >= limit) { paint(); return; }
        if (horizontal) c = i; else r = i;
      }
      select(r, c, shift && key.startsWith("Arrow"));
    }
    function open(value) {
      if (!editable || active) return;
      active = { ...p }; input.value = value ?? drafts.get(address(active))?.text ?? spec.cells?.[address(active)] ?? "";
      input.hidden = false; input.setAttribute("aria-label", `${address(active)} 입력`); reveal(); paint(); input.focus();
      if (value === undefined) input.select?.(); else input.setSelectionRange?.(input.value.length, input.value.length);
    }
    function send(build, draft) {
      if (!editable || composing) return Promise.resolve(false);
      let resolve;
      const promise = new Promise((done) => { resolve = done; });
      queue.push({ build, draft, resolve });
      if (draft) queued.set(draft, promise);
      if (!sending) draining = drain();
      return promise;
    }
    async function drain() {
      sending = true; name.disabled = true;
      let ok = true;
      while (queue.length) {
        const job = queue.shift();
        try {
          const op = setOp(region, typeof job.build === "function" ? job.build() : job.build), sentRevision = revision;
          if (await apply(op) === false) throw new Error("시트 편집을 저장하지 못했습니다");
          if (revision === sentRevision) { forgetCut(op.spec); spec = op.spec; }
          if (job.draft && drafts.get(address(job.draft.point)) === job.draft) drafts.delete(address(job.draft.point));
          message = ""; configure(); paint(); job.resolve(true);
        } catch (err) {
          ok = false;
          if (job.draft) {
            // 뒤 칸의 글도 보존한 뒤 실패한 칸을 다시 연다. 대기 op는 재시도 전 보내지 않는다.
            if (active) drafts.set(address(active), { point: { ...active }, text: input.value });
            active = null; input.hidden = true; select(job.draft.point.r, job.draft.point.c);
            drafts.set(address(job.draft.point), job.draft); open(job.draft.text);
          }
          message = String(err.message || err); status(); job.resolve(false);
          for (const waiting of queue.splice(0)) { queued.delete(waiting.draft); waiting.resolve(false); }
        } finally { queued.delete(job.draft); }
        if (!ok) break;
      }
      sending = false; name.disabled = !editable; return ok;
    }
    function remember() {
      const a = address(active), previous = drafts.get(a);
      if (previous?.text === input.value) return previous;
      if (input.value === (spec.cells?.[a] ?? "") && !previous) return null;
      putCells(spec, active, [[input.value]]); // 즉시 검증하여 잘못된 글은 이동 전에 알린다.
      const draft = { point: { ...active }, text: input.value }; drafts.set(a, draft); return draft;
    }
    function submit(draft) {
      return queued.get(draft) || send(() => putCells(spec, draft.point, [[draft.text]]), draft);
    }
    async function flush() {
      if (composing) return false;
      try {
        if (active) remember();
        const jobs = [...drafts.values()].map(submit);
        const results = await Promise.all(jobs);
        await draining;
        return results.every(Boolean) && !drafts.size;
      }
      catch (err) { message = err.message; status(); return false; }
    }
    async function finish(key, shift = false, focus = true) {
      if (composing) return false;
      let draft;
      try { if (active) draft = remember(); }
      catch (err) { message = err.message; status(); return false; }
      input.hidden = true; active = null; deferredBlur = false;
      if (key) move(key, shift); else paint();
      if (focus) canvas.focus();
      return draft ? submit(draft) : true;
    }
    input.addEventListener("compositionstart", () => { composing = true; });
    input.addEventListener("compositionend", () => { composing = false; if (deferredBlur) { deferredBlur = false; void finish(null, false, false); } });
    input.addEventListener("blur", () => { if (!active) return; if (composing) deferredBlur = true; else void finish(null, false, false); });
    input.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (composing || isImeKeyEvent(e)) return;
      if (e.key === "Escape") { e.preventDefault(); drafts.delete(address(active)); active = null; input.hidden = true; deferredBlur = false; message = ""; paint(); canvas.focus(); }
      else if (["Enter", "Tab"].includes(e.key) && !e.altKey && !e.ctrlKey && !e.metaKey) { e.preventDefault(); void finish(e.key, e.shiftKey); }
    });
    async function paste(e) {
      if (active || composing || isImeKeyEvent(e) || sending || !editable) return;
      const text = e.clipboardData?.getData("text/plain"); if (!text) return;
      e.preventDefault(); e.stopPropagation();
      try {
        const s = range(), start = { r: s.r0, c: s.c0 };
        if (cutMark && text === cutMark.text) {
          const mark = cutMark; cutMark = null;
          if (await transformRange("move", mark.range, { to: address(start) })) select(start.r, start.c);
          return;
        }
        cutMark = null;
        const block = tsv().parseTSV(text);
        // [AI 제안] 필터가 숨긴 행을 덮는 여러 행 붙여넣기는 막고 알린다(보이는 행에만 쓰기는 하지 않음 — 더 작은 쪽).
        if (filter && block.length > 1 && block.some((_, k) => filterHidden.has(start.r + k))) throw new Error("필터가 숨긴 행을 덮게 됩니다 — 필터를 풀고 붙여넣으세요");
        putCells(spec, start, block);
        select(start.r, start.c); canvas.focus();
        await send(() => putCells(spec, start, block));
      } catch (err) { message = err.message; status(); }
    }
    function copy() {
      const s = range(), count = (s.r1 - s.r0 + 1) * (s.c1 - s.c0 + 1);
      // [AI 제안] 빈 칸을 포함한 직사각 복사 범위도 기존 칸 수 상한 안에서만 만든다.
      if (count > LIMITS.cells) throw new Error("복사 범위 100,000칸 상한을 넘었습니다");
      const rows = [];
      for (let r = s.r0; r <= s.r1; r++) {
        const row = []; for (let c = s.c0; c <= s.c1; c++) row.push(spec.cells?.[address({ r, c })] ?? ""); rows.push(row);
      }
      return tsv().toTSV(rows);
    }
    canvas.addEventListener("copy", (e) => {
      e.preventDefault(); e.stopPropagation(); cutMark = null; // 새 복사는 앞의 잘라내기를 취소한다

      try { e.clipboardData?.setData("text/plain", copy()); } catch (err) { message = err.message; status(); }
    });
    canvas.addEventListener("paste", paste); input.addEventListener("paste", paste);
    canvas.addEventListener("cut", (e) => {
      e.preventDefault(); e.stopPropagation(); if (!mutable) return;
      try { const text = copy(); e.clipboardData?.setData("text/plain", text); cutMark = { range: rangeText(), text }; message = "잘라 둠 — 붙여넣을 칸에서 Ctrl+V"; status(); } catch (err) { message = err.message; status(); }
    });
    // 참조 조정은 Rust(sheet.rs `transform`)가 한다: 대기 중인 입력을 확정한 뒤 spec 을 보내 새 spec 을 받고, kind op 하나로 저장한다(되돌리기 한 번).
    async function transformRange(action, rangeText_, extra = {}) {
      if (!mutable) return false;
      try {
        if (!await flush()) return false;
        const before = revision, reply = await call("transform", { spec, action, range: rangeText_, ...extra });
        if (!reply?.spec) throw new Error("시트 편집 응답이 없습니다");
        if (revision !== before) throw new Error("시트가 그 사이 바뀌어 편집을 취소했습니다");
        return await send(reply.spec);
      } catch (err) { message = String(err.message || err); status(); return false; }
    }
    async function sortRange(descending) {
      const s = range(), keyColumn = p.c, single = s.r0 === s.r1 && s.c0 === s.c1; // 명령을 받은 순간의 범위·기준 열을 먼저 잡는다(저장 응답 사이 선택이 옮겨져도 안 바뀐다)
      if (!await flush()) return false; // 입력 중인 칸을 먼저 확정해, 정렬 키가 확정된 값으로 만들어지게 한다
      let area = s;
      if (single) { // 한 칸만 골랐으면 쓴 범위 전체(첫 행부터) `[AI 제안]`
        const used = Object.keys(spec.cells || {}).map(parseAddress).filter(Boolean);
        if (!used.length) { message = "정렬할 칸이 없습니다"; status(); return false; }
        area = { r0: 0, r1: Math.max(...used.map((q) => q.r)), c0: Math.min(...used.map((q) => q.c)), c1: Math.max(...used.map((q) => q.c)) };
      }
      if (keyColumn < area.c0 || keyColumn > area.c1) { message = "기준 칸(활성 칸)의 열이 정렬 범위 안에 없습니다"; status(); return false; }
      if (area.r1 - area.r0 + 1 > LIMITS.cells) { message = "정렬 범위 100,000행 상한을 넘었습니다"; status(); return false; }
      const keys = []; for (let r = area.r0; r <= area.r1; r++) { const d = display(spec, shown, address({ r, c: keyColumn })); keys.push(d.error ? "" : d.text); }
      const text = `${address({ r: area.r0, c: area.c0 })}:${address({ r: area.r1, c: area.c1 })}`;
      return transformRange("sort", text, { key: column(keyColumn), desc: descending, keys });
    }
    function fillRange(down) {
      const s = range(), a = { ...s };
      if (down && s.r0 === s.r1) a.r0 = s.r0 - 1; else if (!down && s.c0 === s.c1) a.c0 = s.c0 - 1; // 한 칸이면 위(왼쪽) 칸을 복사
      if (a.r0 < 0 || a.c0 < 0) { message = "채울 칸이 없습니다"; status(); return Promise.resolve(false); }
      return transformRange(down ? "fill_down" : "fill_right", `${address({ r: a.r0, c: a.c0 })}:${address({ r: a.r1, c: a.c1 })}`);
    }
    function setFilter(text) {
      if (text.trim() === "") { filter = null; message = ""; } else {
        const cond = parseCondition(text);
        if (!cond) { message = "필터 조건 모양: >5 · <5 · =글 · 3..7"; status(); return false; }
        const s = range(), multi = s.r1 > s.r0, used = Object.keys(spec.cells || {}).map(parseAddress).filter(Boolean);
        filter = { c: p.c, r0: multi ? s.r0 : 0, r1: multi ? Math.min(s.r1, s.r0 + LIMITS.cells) : Math.max(0, ...used.map((q) => q.r)), cond, text: text.trim() };
      }
      configure(); paint(); return true;
    }
    function setRule(text) {
      const s = range();
      if (text.trim() === "") { for (let i = rules.length; i--;) { const x = rules[i]; if (x.r0 <= s.r1 && x.r1 >= s.r0 && x.c0 <= s.c1 && x.c1 >= s.c0) rules.splice(i, 1); } message = ""; paint(); return true; }
      const cond = parseCondition(text);
      if (!cond) { message = "서식 조건 모양: >5 · <5 · =글 · 3..7"; status(); return false; }
      if (rules.length >= MAX_RULES) { message = `서식 규칙 ${MAX_RULES}개 상한을 넘었습니다`; status(); return false; }
      rules.push({ ...s, cond, tone: toneBox.value || "warn" }); message = ""; paint(); return true;
    }
    for (const [box, run] of [[filterBox, setFilter], [ruleBox, setRule]]) {
      box.addEventListener("keydown", (e) => {
        e.stopPropagation(); if (composing || isImeKeyEvent(e) || e.key !== "Enter") return;
        e.preventDefault(); if (run(box.value)) canvas.focus();
      });
    }
    async function clear() {
      const s = range();
      await send(() => {
        const next = clean(spec); next.cells = { ...next.cells };
        for (const a of Object.keys(next.cells)) { const q = parseAddress(a); if (q.r >= s.r0 && q.r <= s.r1 && q.c >= s.c0 && q.c <= s.c1) delete next.cells[a]; }
        return next;
      });
    }
    canvas.addEventListener("keydown", (e) => {
      if (active) return;
      if (isImeKeyEvent(e) || e.key === "Process") { open(""); return; }
      const mod = e.ctrlKey || e.metaKey, lower = String(e.key).toLowerCase();
      if (e.altKey && e.shiftKey && !mod && (e.key === "ArrowUp" || e.key === "ArrowDown")) { e.preventDefault(); e.stopPropagation(); void sortRange(e.key === "ArrowDown"); return; }
      if (mod && !e.altKey && !e.shiftKey && (lower === "d" || lower === "r")) { e.preventDefault(); e.stopPropagation(); void fillRange(lower === "d"); return; }
      if (["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Enter", "Home"].includes(e.key)) {
        e.preventDefault(); e.stopPropagation(); move(e.key, e.shiftKey, e.ctrlKey || e.metaKey);
      } else if (["Delete", "Backspace"].includes(e.key) && editable) { e.preventDefault(); e.stopPropagation(); void clear(); }
      else if (e.key === "F2") { e.preventDefault(); e.stopPropagation(); open(); }
      else if (e.key && [...e.key].length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) { e.preventDefault(); e.stopPropagation(); open(e.key); }
    });
    function hit(e) {
      const rect = canvas.getBoundingClientRect(), x = (e.clientX - rect.left) * width / (rect.width || width), y = (e.clientY - rect.top) * height / (rect.height || height);
      if (x < metrics.header || y < metrics.row || x >= width || y >= height) return null;
      return { r: yAxis.at(scrollY + y - metrics.row), c: xAxis.at(scrollX + x - metrics.header) };
    }
    canvas.addEventListener("pointerdown", async (e) => {
      if (e.button != null && e.button !== 0 || composing || sending) return;
      const q = hit(e); if (!q) return;
      e.preventDefault();
      if (active && !await finish(null, false, false)) return;
      select(q.r, q.c, e.shiftKey); dragging = true; canvas.setPointerCapture?.(e.pointerId); canvas.focus();
    });
    canvas.addEventListener("pointermove", (e) => { if (!dragging) return; const q = hit(e); if (q) select(q.r, q.c, true); });
    const stopDrag = () => { dragging = false; };
    canvas.addEventListener("pointerup", stopDrag); canvas.addEventListener("pointercancel", stopDrag); canvas.addEventListener("lostpointercapture", stopDrag);
    canvas.addEventListener("dblclick", () => open());
    canvas.addEventListener("wheel", (e) => {
      if (e.ctrlKey || e.metaKey) return;
      e.preventDefault(); e.stopPropagation(); if (active) return;
      const unit = e.deltaMode === 1 ? metrics.row : e.deltaMode === 2 ? height - metrics.row : 1;
      scrollX += (e.deltaX || (e.shiftKey ? e.deltaY : 0) || 0) * unit;
      scrollY += (e.shiftKey ? 0 : e.deltaY || 0) * unit; paint();
    }, { passive: false });
    name.addEventListener("keydown", async (e) => {
      e.stopPropagation(); if (composing || isImeKeyEvent(e) || e.key !== "Enter" || sending) return;
      e.preventDefault(); const value = name.value, q = parseAddress(value);
      if (q) { select(q.r, q.c); canvas.focus(); status(); return; }
      if (!editable) return;
      const next = clean(spec), text = rangeText(); next.names = { ...next.names };
      if (value === "") { for (const [k, v] of Object.entries(next.names)) if (normalizedRange(v) === text) delete next.names[k]; }
      else next.names = { ...next.names, [value]: text };
      if (await send(next)) { canvas.focus(); status(); }
    });
    configure(); paint();
    const resize = win.ResizeObserver ? new win.ResizeObserver(() => { configure(); paint(); }) : null; resize?.observe(viewport);
    function recolor() { if (host.isConnected === false) { resize?.disconnect(); theme?.disconnect(); return; } configure(); paint(); }
    const theme = win.MutationObserver && doc.documentElement ? new win.MutationObserver(recolor) : null;
    theme?.observe(doc.documentElement, { attributes: true, attributeFilter: ["class", "style", "data-theme"] }); // 밝게·어둡게(R0662): 캔버스 격자는 변수를 칠하는 때 읽으므로 테마 속성이 바뀌면 다시 칠한다
    return {
      element: host, canvas, input, name, note, tools, filterBox, ruleBox, toneBox, open, select, flush, copy, paint, sortRange, fillRange, setFilter, setRule,
      update(next, nextResult) { const cleaned = check(clean(next)); forgetCut(cleaned); spec = cleaned; shown = nextResult; revision++; configure(); paint(); },
      snapshot: () => clone(spec), selection: () => ({ ...range(), active: { ...p } }), viewport: () => ({ ...lastView, scrollX, scrollY }),
      pending: () => sending || composing || drafts.size > 0 || !!active && input.value !== (spec.cells?.[address(active)] ?? ""),
      isComposing: () => composing,
    };
  }
  function print(doc, region, ctx = {}) {
    style(doc);
    const spec = check(clean(region.spec)), result = ctx.results?.[region.id]?.sheet;
    const host = element(doc, "div", "pregion sheet"), table = element(doc, "table", "sheet-print"), head = element(doc, "thead"), body = element(doc, "tbody");
    const used = Object.entries(spec.cells || {}).filter(([, s]) => s !== "").map(([a]) => parseAddress(a));
    if (used.length) {
      const { r0, r1, c0, c1 } = used.reduce((bounds, q) => ({ r0: Math.min(bounds.r0, q.r), r1: Math.max(bounds.r1, q.r), c0: Math.min(bounds.c0, q.c), c1: Math.max(bounds.c1, q.c) }), { r0: LIMITS.rows, r1: 0, c0: LIMITS.columns, c1: 0 });
      const tr = element(doc, "tr"); tr.append(element(doc, "th"));
      for (let c = c0; c <= c1; c++) { const th = element(doc, "th", "", column(c)); th.setAttribute("scope", "col"); tr.append(th); } head.append(tr);
      for (let r = r0; r <= r1; r++) {
        const line = element(doc, "tr"), th = element(doc, "th", "", String(r + 1)); th.setAttribute("scope", "row"); line.append(th);
        for (let c = c0; c <= c1; c++) { const d = display(spec, result, address({ r, c })); line.append(element(doc, "td", d.error ? "sheet-error" : "", d.error || d.text)); } body.append(line);
      }
    }
    table.append(head, body); host.append(table); return host;
  }
  const api = { LIMITS, column, address, parseAddress, parseCondition, matches, check, setOp, putCells, createGrid, print, display }; // display: 폰 판(phone_list.js)이 읽기 표를 그릴 때 같은 칸 글 규칙을 쓴다
  if (typeof module === "object" && module.exports) module.exports = api; else root.padSheet = api;
  root.padKinds?.register("sheet", {
    order: 26, label: "시트",
    menu: { id: "add-sheet", icon: "plus", label: "시트 영역 더하기", insert: () => ({ kind: "sheet" }) },
    draw(row) {
      try { check(clean(row.view.spec)); } catch { return false; }
      row.mode = "sheet"; row.sheet = createGrid(row.body.ownerDocument || root.document, row.view.spec, { region: row.view.id, apply: row.edit, call: row.call, result: row.result?.sheet }); row.body.append(row.sheet.element);
    },
    update: (row) => row.sheet?.update(row.view.spec, row.result?.sheet),
    flush: (row) => row.sheet?.flush(), pending: (row) => row.sheet?.pending() || false, print,
  });
})(typeof window !== "undefined" ? window : globalThis);
