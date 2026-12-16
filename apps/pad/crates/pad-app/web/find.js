// 찾기 모델은 DOM·계산 엔진에 의존하지 않는다. 바꾸기 계획은 기존 set_source/set_body op만 낸다.
(function (root) {
  const DEFAULTS = Object.freeze({ caseSensitive: false, wholeWord: false, subscripts: false }); // [사용자 2026-11-10] 기본 선택
  const word = (c) => !!c && /[\p{L}\p{N}\p{M}_]/u.test(c);
  // 원문을 해석·계산하지 않고 이름 경계만 읽는다. 명령·호출 이름·문자열은 검색 전용이다.
  function mathTokens(text, userFns) {
    const tokens = [], re = /\\[A-Za-z]+|"(?:\\.|[^"\\])*"|0[xX][\da-fA-F]+|0[bB][01]+|0[oO][0-7]+|(?:\d+(?:\.\d+)?|\.\d+)(?:[eE][+-]?\d+)?(?:[ij](?![\p{ID_Continue}′]))?|[\p{ID_Start}][\p{ID_Continue}′]*/gu;
    for (let m; (m = re.exec(text));) {
      const start = m.index;
      let end = re.lastIndex;
      // ID_Continue의 '_'는 패드에서 아래첨자 구분자다.
      const underscore = m[0].indexOf("_");
      const baseEnd = underscore < 0 ? end : start + underscore;
      if (underscore >= 0) end = baseEnd;
      if (text[end] === "_") {
        end++;
        if (text[end] === "{") {
          let depth = 0;
          do { const c = text[end++]; if (c === "{") depth++; if (c === "}") depth--; } while (end < text.length && depth);
        } else {
          const sub = /^(?:\\[A-Za-z]+|[\p{ID_Continue}′]+)/u.exec(text.slice(end));
          if (sub) end += sub[0].length;
        }
      }
      re.lastIndex = end;
      // 호출 이름은 내장 함수일 때만 잠근다. 엔진 목록은 Rust에만 있어, 문서가 `f(x) := …` 로 정의한 이름을 뺀 나머지를 내장으로 본다.
      const call = /^\s*\(/u.test(text.slice(end)) && !userFns.has(text.slice(start, baseEnd));
      tokens.push({ start, end, baseEnd, readonly: /^[\\"\d.]/u.test(m[0]) || call });
    }
    return tokens;
  }
  // 찾기는 모든 부분 일치를 보이고(a035f8c), writable 은 바꿀 수 있는 일치만이다: 이름 하나 전체, 숨은 latex·숫자·문자열·내장 함수 이름 제외.
  function spans(text, query, options = {}, math = false, userFns = new Set()) {
    if (!query) return [];
    const opts = { ...DEFAULTS, ...options };
    let projected = "";
    const offsets = [];
    for (let i = 0; i < text.length;) {
      // 식 이름의 아래첨자만 제외한다. 원문 위치는 남겨 아래첨자 켬일 때만 x_1 도 바꾼다.
      const sub = math && !opts.subscripts && text[i] === "_" && /^_(?:\{[^}]*\}|[\p{L}\p{N}\p{M}]+)/u.exec(text.slice(i));
      if (sub) { i += sub[0].length; continue; }
      offsets.push(i);
      projected += text[i++];
    }
    const escaped = query.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const re = new RegExp(escaped, opts.caseSensitive ? "gu" : "giu");
    const out = [], tokens = math ? mathTokens(text, userFns) : [];
    for (const m of projected.matchAll(re)) {
      const start = m.index, end = start + m[0].length;
      if (offsets[end - 1] - offsets[start] !== end - start - 1) continue; // 생략한 아래첨자를 가로질러 지우지 않는다
      if (opts.wholeWord && (word(Array.from(projected.slice(0, start)).at(-1)) || word(Array.from(projected.slice(end))[0]))) continue;
      const s = offsets[start], e = offsets[end - 1] + 1;
      if (!math) { out.push({ start: s, end: e }); continue; }
      const t = tokens.find((k) => k.start <= s && s < k.end);
      const whole = t && !t.readonly && s === t.start && (opts.subscripts || t.baseEnd === t.end) && (e === t.end || (opts.subscripts && e === t.baseEnd));
      out.push({ start: s, end: e, writable: !!whole });
    }
    return out;
  }

  // 서식 경계는 이어 찾되 문단·인라인 수식 경계는 넘지 않는다. 알 수 없는 본문 속성은 그대로 둔다.
  function blocks(body) {
    const out = [];
    function walk(node, path) {
      if (!node) return;
      if (["paragraph", "heading"].includes(node.type)) {
        let run = [], text = "";
        const finish = () => { if (run.length) out.push({ text, run, math: false }); run = []; text = ""; };
        (node.content || []).forEach((child, i) => {
          const at = [...path, "content", i];
          if (child.type === "text") { run.push({ path: at, start: text.length, end: text.length + child.text.length }); text += child.text; }
          else {
            finish();
            if (child.type === "math_inline") out.push({ text: child.attrs?.latex || "", run: [{ path: [...at, "attrs", "latex"], value: true, start: 0, end: (child.attrs?.latex || "").length }], math: true });
          }
        });
        finish();
      } else (node.content || []).forEach((child, i) => walk(child, [...path, "content", i]));
    }
    walk(body, []);
    return out;
  }
  // 셀렉터 영역(R0716 ②-C, 설계안 6.3 #5): 읽기만 — 도구 제목·고른 형번·선정 이유·쓴 줄이 찾아진다(바꾸기는 하지 않는다, 영역 종류가 math·text 가 아니라 replaceOps 도 건너뛴다).
  function selectorParts(r) {
    const s = r.selector || {}, used = Array.isArray(s.used) ? s.used : [];
    const lines = [r.tool_title, s.selection && s.selection.model, s.reason, r.verdict_text, ...used.map((u) => [u && u.table, ...(Array.isArray(u && u.cells) ? u.cells.map((c) => (c && typeof c === "object" ? c.text ?? "" : c)) : [])].join(" "))];
    return lines.filter((t) => typeof t === "string" && t.trim()).map((text) => ({ text, math: false, readonly: true }));
  }
  const writable = (r) => !r.locked && !r.readonly && !r.read_only && !r.protected && r.editable !== false;
  function find(regions, query, options) {
    const out = [], userFns = new Set();
    for (const r of regions) if (r.kind === "math") for (const m of (r.source || "").matchAll(/(?:^|[\n;])\s*([\p{ID_Start}][\p{ID_Continue}′]*)\s*\([^()]*\)\s*(?::=|≔)/gu)) userFns.add(m[1].split("_")[0]);
    for (const r of regions) {
      const parts = r.kind === "math" ? [{ text: r.source || "", math: true }] : r.kind === "text" ? blocks(r.body) : r.kind === "selector" ? selectorParts(r) : [];
      parts.forEach((part, block) => {
        for (const span of spans(part.text, query, options, part.math, userFns)) out.push({ regionId: r.id, block, ...span, writable: writable(r) && span.writable !== false && !part.readonly, text: part.text.slice(span.start, span.end) });
      });
    }
    return out;
  }
  // 뜻 찾기(R0747): 영역 하나가 글 한 토막 — 자리는 영역 id. 찾기(find)와 같은 영역 글을 줄바꿈으로 이어 보낸다(수식 영역은 원문, 셀렉터는 제목·형번·이유). 글이 없는 영역은 뺀다.
  function senseUnits(regions) {
    const out = [];
    for (const r of regions) {
      const parts = r.kind === "math" ? [{ text: r.source || "" }] : r.kind === "text" ? blocks(r.body) : r.kind === "selector" ? selectorParts(r) : [];
      const text = parts.map((p) => p.text).filter((t) => t && t.trim()).join("\n");
      if (text) out.push({ anchor: String(r.id), text });
    }
    return out;
  }
  const at = (obj, path) => path.reduce((v, key) => v[key], obj);
  function replaceOps(regions, matches, replacement) {
    const ops = [];
    for (const r of regions) {
      if (!writable(r)) continue;
      const hits = matches.filter((m) => m.regionId === r.id && m.writable);
      if (!hits.length) continue;
      if (r.kind === "math") {
        let source = r.source;
        for (const h of hits.toSorted((a, b) => b.start - a.start)) source = source.slice(0, h.start) + replacement + source.slice(h.end);
        if (source !== r.source) ops.push({ op: "set_source", region: r.id, source });
      } else if (r.kind === "text") {
        const body = JSON.parse(JSON.stringify(r.body)), parts = blocks(body);
        for (const h of hits.toSorted((a, b) => b.block - a.block || b.start - a.start)) {
          let first = true;
          for (const piece of parts[h.block].run) {
            if (piece.end <= h.start || piece.start >= h.end) continue;
            const node = at(body, piece.path.slice(0, -1));
            const key = piece.path.at(-1);
            const value = piece.value ? node[key] : node[key].text;
            const next = value.slice(0, Math.max(0, h.start - piece.start)) + (first ? replacement : "") + value.slice(Math.min(value.length, h.end - piece.start));
            if (piece.value) node[key] = next; else node[key].text = next;
            first = false;
          }
        }
        normalize(body);
        if (JSON.stringify(body) !== JSON.stringify(r.body)) ops.push({ op: "set_body", region: r.id, body: JSON.stringify(body) });
      }
    }
    return ops;
  }
  // 같은 표지의 이웃 글을 합쳐 ProseMirror가 다시 읽을 수 있는 본문으로 만든다.
  // 모르는 속성은 지우거나 합쳐 잃지 않는다.
  const stable = (value) => JSON.stringify(value, (_, v) => v && !Array.isArray(v) && typeof v === "object" ? Object.fromEntries(Object.entries(v).sort(([a], [b]) => a.localeCompare(b))) : v);
  function normalize(node) {
    if (!node.content) return;
    const content = [];
    for (const child of node.content) {
      normalize(child);
      if (child.type === "text" && !child.text) continue;
      const prev = content.at(-1);
      const style = ({ text, marks = [], ...rest }) => stable({ ...rest, marks: marks.map(stable).sort() });
      if (child.type === "text" && prev?.type === "text" && style(child) === style(prev)) prev.text += child.text;
      else content.push(child);
    }
    node.content = content;
  }
  // 엔진에 묶음 op가 없으므로 여러 영역을 따로 바꿔 '한 번 되돌리기'라고 표시하지 않는다.
  function replacementPlan(regions, matches, replacement) {
    const ops = replaceOps(regions, matches, replacement);
    return ops.length > 1 ? { ops: [], reason: "여러 영역의 모두 바꾸기는 묶음 편집 지원이 필요합니다. 다음 일치에서 하나씩 바꾸세요." } : { ops, reason: "" };
  }
  const nextIndex = (index, count, direction = 1) => count ? (index + direction + count) % count : -1;

  function create({ document, getRegions, flush, apply, reveal, focusRegion, say, sense, readOnly = () => false }) {
    const $ = (id) => document.getElementById(id), bar = $("find-bar");
    if (!bar) return null;
    const query = $("find-query"), replacement = $("find-replacement");
    let hits = [], index = -1, previous = null, previousRegion = null, working = false, marked = null;
    // 뜻 찾기(R0747): sense(q, units) → Promise<[{anchor, snippet}] | null> — 없거나 null 이면 뜻 줄을 보이지 않는다(단독판·모델 없음). 글자 일치를 다 돈 뒤 다음(Enter)이 뜻이 맞은 영역으로 이어진다.
    let senseRaw = [], senseOn = false, senseHits = [], senseIdx = -1, senseMode = false, senseSeq = 0, senseTimer = 0, senseMarked = null, composing = false;
    const senseRow = $("find-sense"), kindEl = $("find-kind");
    // 글자 일치가 있는 영역은 이미 한 번 들르므로 뜻 이어 보기 목록(senseHits)에서 뺀다 — 두 번 들르지 않고 그 영역은 '글자·뜻' 으로 표시한다(R0747 결함 12)
    function syncSense() {
      const text = new Set(hits.map((h) => String(h.regionId)));
      senseHits = senseRaw.filter((h) => !text.has(String(h.anchor)));
    }
    function kindUi() {
      if (!kindEl) return;
      const hit = hits[index];
      const kind = !senseOn ? "" : senseMode ? "뜻" : hit ? (senseRaw.some((h) => String(h.anchor) === String(hit.regionId)) ? "글자·뜻" : "글자") : "";
      kindEl.hidden = !kind; kindEl.textContent = kind;
    }
    const options = () => ({ caseSensitive: $("find-case").checked, wholeWord: $("find-word").checked, subscripts: $("find-sub").checked });
    // 모든 일치를 칠하고(`::highlight(ergo-find)`) 지금 일치를 세로 가운데로 굴린다(R0745). 그려진 글 노드가 없는 영역(수식 칸·입력칸)은 영역 단위 강조(`find-current`)가 대신한다.
    function paint(hit, center = true) {
      const FM = root.padFindMark;
      if (!FM || !hit || !query.value) { FM?.clear(); return false; }
      const m = FM.mark($("regions"), [query.value], { caseSensitive: $("find-case").checked, wholeWord: $("find-word").checked });
      const here = m.ranges.map((r, i) => [r, i]).filter(([r]) => marked?.contains?.(r.startContainer));
      const mine = hits.filter((h) => h.regionId === hit.regionId);
      const k = here.length === mine.length ? mine.indexOf(hit) : 0; // 그려진 글과 자료의 일치 수가 같으면 차례로 짝짓고, 다르면 영역의 첫 칠
      const at = here[k]?.[1];
      if (at === undefined) return false;
      m.setCurrent(at);
      if (center) m.center(at);
      return true;
    }
    function highlight() {
      marked?.classList.remove("find-current");
      if (bar.hidden) { marked = null; root.padFindMark?.clear(); return; }
      const hit = hits[index];
      marked = hit ? reveal(hit.regionId)?.el : null;
      marked?.classList.add("find-current");
      if (!paint(hit)) marked?.scrollIntoView({ block: "center" });
      const skipped = hits.filter(h => !h.writable).length;
      $("find-count").textContent = (hits.length ? `${index + 1} / ${hits.length}개 일치` : "0개 일치") + (skipped ? ` · ${skipped}곳은 바꿀 수 없음` : "");
      $("find-preview").textContent = hit ? `${hit.writable ? "" : "바꿀 수 없음 · "}${hit.text}` : "";
      const ro = readOnly(); // 폰 판(6단계): 찾기만 되고 바꾸기는 꺼 둔다
      replacement.disabled = ro;
      $("find-one").disabled = ro || working || senseMode || !hit?.writable; // 뜻 영역을 보는 중엔 화면에 없는 글자 일치를 바꾸지 않는다(R0747 결함 5)
      $("find-all").disabled = ro || working || !hits.some((h) => h.writable);
      kindUi();
    }
    function refresh() {
      if (bar.hidden) return;
      if (senseMode) clearSense(true); // 글·질문이 바뀌면 뜻 이어 보기는 처음부터
      const old = hits[index];
      hits = find(getRegions(), query.value, options());
      index = Math.max(0, hits.findIndex((h) => h.regionId === old?.regionId && h.block === old.block && h.start === old.start));
      if (!hits.length) index = -1;
      syncSense(); senseUi();
      highlight();
    }
    function senseUi() {
      if (!senseRow) return;
      senseRow.hidden = bar.hidden || !senseHits.length;
      $("find-sense-count").textContent = !senseHits.length ? "" : senseIdx < 0 ? `${senseHits.length}곳` : `${senseIdx + 1} / ${senseHits.length}곳`;
      $("find-sense-snip").textContent = senseIdx < 0 ? "글자 일치를 다 돈 뒤 다음(Enter)으로 이어 봐요" : senseHits[senseIdx]?.snippet || "";
    }
    function clearSense(keepHits = false) {
      senseMarked?.classList.remove("find-sense-current"); senseMarked = null; senseMode = false; senseIdx = -1;
      if (!keepHits) { senseRaw = []; senseHits = []; senseOn = false; clearTimeout(senseTimer); senseSeq++; }
      $("find-one").disabled = working || !hits[index]?.writable;
      senseUi(); kindUi();
    }
    // 영역을 스크롤 칸의 세로 가운데로: 먼 영역은 굴린 뒤 가상화가 높이를 다시 재서 어긋나므로 몇 프레임 더 맞춘다(사용자가 굴리거나 누르면 멈춤). 칸보다 큰 영역은 윗 끝을 맞춘다.
    let centerSeq = 0;
    function centerEl(el) {
      const win = document.defaultView, seq = ++centerSeq;
      if (!win?.requestAnimationFrame || !win.getComputedStyle) return;
      let host = null;
      for (let e = el.parentElement; e; e = e.parentElement) if (/auto|scroll/.test(win.getComputedStyle(e).overflowY) && e.scrollHeight > e.clientHeight) { host = e; break; }
      if (!host) return;
      let frames = 0;
      const stop = () => { centerSeq++; for (const t of ["wheel", "touchstart", "pointerdown"]) host.removeEventListener(t, stop, true); };
      for (const t of ["wheel", "touchstart", "pointerdown"]) host.addEventListener(t, stop, { capture: true, passive: true });
      const tick = () => {
        if (seq !== centerSeq || !el.isConnected) return;
        const b = host.getBoundingClientRect(), r = el.getBoundingClientRect();
        const delta = r.height > b.height ? r.top - b.top - 8 : r.top + r.height / 2 - (b.top + b.height / 2);
        if (Math.abs(delta) > 1.5 && frames++ < 24) { host.scrollTop += delta; win.requestAnimationFrame(tick); return; }
        stop();
      };
      win.requestAnimationFrame(tick);
    }
    function showSense(j) {
      const hit = senseHits[j];
      if (!hit) return;
      marked?.classList.remove("find-current"); root.padFindMark?.clear(); // 글자 일치의 칠을 거둔다
      senseMarked?.classList.remove("find-sense-current");
      senseMode = true; senseIdx = j;
      senseMarked = reveal(hit.anchor)?.el || null;
      senseMarked?.scrollIntoView?.({ block: "center" });
      if (senseMarked) centerEl(senseMarked);
      senseMarked?.classList.add("find-sense-current"); // 굴린 뒤에 칠한다 — 먼 영역은 굴리는 중에 본문이 만들어지며 클래스가 다시 정해진다
      $("find-count").textContent = "뜻 일치";
      $("find-preview").textContent = "";
      $("find-one").disabled = true; // 화면에 보이는 것은 뜻 영역이고 '바꾸기'는 글자 일치를 바꾼다
      senseUi(); kindUi();
    }
    // 뜻 줄은 한글 조합이 끝난 뒤 한 번 묻고, 늦게 온 옛 답은 버린다
    function askSense() {
      clearTimeout(senseTimer);
      const q = query.value.trim(), seq = ++senseSeq;
      if (senseMode) clearSense(true);
      if (!sense || !q || bar.hidden) { senseRaw = []; senseHits = []; senseOn = false; senseUi(); kindUi(); return; }
      senseTimer = setTimeout(async () => {
        let got = null;
        try { got = await sense(q, senseUnits(getRegions())); } catch { got = null; }
        if (seq !== senseSeq || bar.hidden) return;
        const order = new Map(getRegions().map((r, i) => [String(r.id), i]));
        senseOn = Array.isArray(got);
        senseRaw = senseOn ? got.filter((h) => h && order.has(String(h.anchor))).sort((a, b) => order.get(String(a.anchor)) - order.get(String(b.anchor))) : [];
        senseIdx = -1; syncSense(); senseUi(); kindUi();
      }, 300);
    }
    // 다음·이전: 글자 일치의 끝에서 뜻 영역으로, 뜻의 끝에서 글자 일치로(처음·끝을 이어 돈다)
    function step(dir) {
      if (senseMode) {
        const j = senseIdx + dir;
        if (j >= 0 && j < senseHits.length) { showSense(j); return; }
        clearSense(true);
        if (hits.length) { index = dir > 0 ? 0 : hits.length - 1; highlight(); } else showSense(dir > 0 ? 0 : senseHits.length - 1);
        return;
      }
      if (senseHits.length && (!hits.length || (dir > 0 ? index === hits.length - 1 : index <= 0))) { showSense(dir > 0 ? 0 : senseHits.length - 1); return; }
      index = nextIndex(index, hits.length, dir); highlight();
    }
    async function open() {
      if (document.activeElement !== document.body && !document.activeElement?.closest?.("#find-bar")) {
        previous = document.activeElement;
        previousRegion = previous?.closest?.(".region")?.dataset.regionId;
      }
      if (!await flush()) return;
      bar.hidden = false;
      $("find-open")?.setAttribute("aria-expanded", "true");
      refresh(); askSense(); query.focus(); query.select();
    }
    function close() {
      bar.hidden = true; marked?.classList.remove("find-current"); root.padFindMark?.clear(); clearSense();
      $("find-open")?.setAttribute("aria-expanded", "false");
      query.blur();
      if (previous?.isConnected) {
        if (root.padFrame?.restoreRibbonFocus) root.padFrame.restoreRibbonFocus(previous);
        else previous.focus();
      }
      else if (previousRegion) focusRegion(previousRegion);
      else $("regions").focus();
    }
    async function replace(all) {
      if (readOnly()) return say("보기만이라 고칠 수 없습니다", "info");
      if (working || (senseMode && !all)) return;
      // 꺼질 단추에 초점이 있으면 body 로 떨어져 Esc 가 띠를 못 닫는다.
      if (document.activeElement === $("find-one") || document.activeElement === $("find-all")) query.focus();
      working = true; highlight();
      try {
        if (!await flush()) return;
        refresh();
        const old = hits[index], order = getRegions().map(r => r.id);
        const plan = replacementPlan(getRegions(), all ? hits : hits[index] ? [hits[index]] : [], replacement.value);
        if (plan.reason) return say(plan.reason, true);
        for (const op of plan.ops) if (!await apply(op)) return;
        refresh();
        if (!all && old && plan.ops.length) {
          const end = old.start + replacement.value.length;
          const next = hits.findIndex(h => order.indexOf(h.regionId) > order.indexOf(old.regionId) ||
            (h.regionId === old.regionId && (h.block > old.block || (h.block === old.block && h.start >= end))));
          index = hits.length ? Math.max(0, next) : -1;
          highlight();
        }
      } catch (e) { say(String(e), true); }
      finally { working = false; highlight(); }
    }
    // 스크롤로 새로 그려진(가상화) 영역에도 칠이 닿게 다시 칠한다 — 굴리지는 않는다
    let repaint = null;
    // 영역 본문이 다시 만들어지면(가상화) 영역 요소의 클래스가 처음 값으로 돌아간다 — 굴림이 가라앉은 뒤 영역 강조(글자 일치·뜻 일치)도 다시 얹는다
    $("regions")?.addEventListener?.("scroll", () => { if (bar.hidden || !query.value) return; clearTimeout(repaint); repaint = setTimeout(() => { if (senseMode) senseMarked?.classList.add("find-sense-current"); else { marked?.classList.add("find-current"); paint(hits[index], false); } }, 120); }, { passive: true });
    query.oninput = () => { refresh(); if (!composing) askSense(); };
    query.addEventListener("compositionstart", () => { composing = true; });
    query.addEventListener("compositionend", () => { composing = false; askSense(); });
    for (const id of ["find-case", "find-word", "find-sub"]) $(id).onchange = refresh;
    $("find-next").onclick = () => step(1);
    $("find-prev").onclick = () => step(-1);
    if (senseRow) { $("find-sense-next").onclick = () => showSense(senseIdx < 0 ? 0 : (senseIdx + 1) % senseHits.length); $("find-sense-prev").onclick = () => showSense(senseIdx < 0 ? senseHits.length - 1 : (senseIdx - 1 + senseHits.length) % senseHits.length); }
    $("find-one").onclick = () => replace(false);
    $("find-all").onclick = () => replace(true);
    $("find-close").onclick = close;
    bar.addEventListener("keydown", (e) => {
      if (isImeKeyEvent(e)) {
        if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); }
        return;
      }
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
      if (e.key === "Enter" && e.target === query) { e.preventDefault(); (e.shiftKey ? $("find-prev") : $("find-next")).click(); }
    });
    return { open, close, refresh };
  }
  const api = { DEFAULTS, spans, blocks, find, senseUnits, replaceOps, replacementPlan, nextIndex, create };
  if (typeof module !== "undefined") module.exports = api;
  else root.padFind = api;
})(globalThis);
