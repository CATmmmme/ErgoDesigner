// 문서 영역의 증빙 표시(R0716 ②-C, 설계안 3.4·6.3 #3·#6): 작업대 절이 있는 도구의 셀렉터 영역은 고르는 일을 작업대에 넘기고 문서에는 증빙만 남긴다 —
// 조건 칩 → 고른 것·판정 칩 → '안 봄' 줄 → (선정 이유는 selectorview 의 증빙 칸이 이어서) · `바꾸기` 단추. 인쇄는 같은 모델을 표로 찍는다(후보를 다시 부르지 않는다 — 숫자는 닫을 때의 snapshot).
// 모델은 state.js evidenceOf 가 만든다. 이 파일은 그리기만 한다. 고전 스크립트: window.padWbEvidence.
(function (root) {
  const S = root.padWbState || (typeof require === "function" ? require("./state.js") : null);
  const ce = (document, tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const STATUS_CHIP = { pass: "chip c-ok", fail: "chip c-error", pending: "chip c-warn", error: "chip c-error", info: "chip", skipped: "chip wb-skip" };
  const STATUS_WORD = { pass: "충족", fail: "미달", pending: "대기", error: "오류", info: "참고" };

  const chip = (document, key, value, extra = "") => {
    const c = ce(document, "span", `wb-chip${extra ? ` ${extra}` : ""}`);
    c.append(ce(document, "span", "wb-chip-k", key), ce(document, "span", "wb-chip-v", value));
    return c;
  };

  const tag = (c) => (c.variable ? ` ← 문서 변수 ${c.variable}` : "");
  /**
   * 화면용 한눈 증빙(설계안 3.1·3.4): 영역 폭 전체를 쓰는 흐름 — 조건 칩(작업대 조건과 직접 넣은 입력만) → 고른 것·판정 칩 → '안 봄' → 후보 수(snapshot).
   * 기본값 그대로인 입력은 칩으로 늘어놓지 않고 접힘 하나('입력 N개(기본값) 보기', 펼치면 표)에 둔다. onChange 가 있으면 `바꾸기` 단추를 붙인다(인쇄는 단추 없음).
   * fields: 영역이 입력칸을 바로 보인다(R0752 2차 — 계산·고르기 도구 모두) — 칸이 기본값을 안내글로 이미 보이므로 '입력 N개(기본값) 보기' 접힘은 뺀다(인쇄 drawPrint 는 그대로 전부).
   */
  function drawLive(document, ev, { onChange = null, onBook = null, fields = false } = {}) {
    if (ev.kind) return drawToolLive(document, ev, { onChange, onBook, fields });
    const box = ce(document, "div", "wb-ev");
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", "선정 증빙");
    const direct = ev.inputs.filter((c) => c.origin === "direct");
    const defaults = fields ? [] : ev.inputs.filter((c) => c.origin !== "direct");
    const top = ce(document, "div", "wb-ev-row");
    top.append(ce(document, "span", "wb-ev-k", "조건"));
    const chips = ce(document, "span", "wb-ev-chips");
    if (!ev.conditions.length && !direct.length) chips.append(ce(document, "span", "wb-dim", "조건 없음"));
    for (const c of ev.conditions) {
      const ch = chip(document, c.label, c.text);
      if (c.variable) ch.title = `문서 변수 ${c.variable}`;
      chips.append(ch);
    }
    for (const c of direct) {
      const ch = chip(document, c.label, c.text, "direct");
      ch.title = `직접 넣은 값${tag(c)}`;
      chips.append(ch);
    }
    top.append(chips);
    if (onChange) {
      const b = ce(document, "button", "wb-btn wb-change", "바꾸기");
      b.type = "button";
      b.setAttribute("aria-label", "작업대 열기 — 조건·고른 부품 바꾸기");
      b.setAttribute("aria-keyshortcuts", "Enter");
      b.title = "작업대 열기 (Enter)";
      b.addEventListener("click", onChange);
      top.append(b);
    }
    box.append(top);

    const pick = ce(document, "div", "wb-ev-row");
    pick.append(ce(document, "span", "wb-ev-k", "고른 것"));
    const body = ce(document, "span", "wb-ev-chips");
    if (!ev.model) body.append(ce(document, "span", "wb-dim", "아직 고르지 않음"));
    else {
      body.append(ce(document, "b", "wb-ev-model", ev.model));
      for (const j of ev.judged) {
        const c = ce(document, "span", STATUS_CHIP[j.status] || "chip", `${j.label} ${STATUS_WORD[j.status] || j.status}`);
        if (j.text) c.title = j.text;
        body.append(c);
      }
      if (ev.outside.length) {
        const c = ce(document, "span", "chip c-warn", "조건 밖");
        c.title = `지금 조건을 어김 — ${ev.outside.join("·")}`;
        body.append(c, ce(document, "span", "wb-dim", ev.outside.join("·")));
      }
    }
    pick.append(body);
    box.append(pick);

    if (ev.unseen.length) {
      const row = ce(document, "div", "wb-ev-row wb-unseen");
      row.append(ce(document, "span", "wb-ev-k", "안 봄"), ce(document, "span", "wb-dim", ev.unseen.map((l) => `${l}(조건 없음)`).join(" · ")));
      box.append(row);
    }
    const snap = S.snapshotLine(ev.snapshot, ev.outside);
    if (snap) box.append(ce(document, "div", "wb-ev-row wb-snap", snap));
    if (defaults.length || ev.reads.length) {
      const det = ce(document, "details", "wb-ev-more");
      det.append(ce(document, "summary", "wb-more-s", `${defaults.length ? `입력 ${defaults.length}개(기본값) 보기` : "결과 읽는 이름"}`));
      if (defaults.length) det.append(table(document, ["입력", "값"], defaults.map((c) => [c.label, c.text]), "wb-ev-table"));
      if (ev.reads.length) {
        const r = ce(document, "div", "wb-ev-row");
        r.append(ce(document, "span", "wb-ev-k", "읽기"));
        const names = ce(document, "span", "wb-ev-chips");
        for (const n of ev.reads) names.append(ce(document, "code", "wb-read", n));
        r.append(names);
        det.append(r);
      }
      box.append(det);
    }
    return box;
  }

  /**
   * 계산·조회 도구의 한눈 증빙(R0716 ③-1): 넣은 입력 칩 한 줄(직접 넣은 값만) + `바꾸기`, 기본값 그대로인 입력은 접힘 하나. 결론은 영역 결과 그리기가 이어서 그리고,
   * 조회 도구의 쓴 줄·선정 이유도 그쪽(selectorview 증빙 칸)이 그린다 — 여기에는 후보·검토·'안 봄'이 없다.
   */
  function drawToolLive(document, ev, { onChange, onBook = null, fields = false }) {
    const box = ce(document, "div", "wb-ev");
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", ev.kind === "lookup" ? "조회 입력" : "계산 입력");
    const direct = ev.inputs.filter((c) => c.origin === "direct");
    const defaults = fields ? [] : ev.inputs.filter((c) => c.origin !== "direct"); // 입력칸이 보이면 칸과 겹치는 기본값 목록은 뺀다
    const top = ce(document, "div", "wb-ev-row");
    top.append(ce(document, "span", "wb-ev-k", "입력"));
    const chips = ce(document, "span", "wb-ev-chips");
    if (!direct.length) chips.append(ce(document, "span", "wb-dim", "넣은 값 없음 — 계산 항목 기본값"));
    for (const c of direct) {
      const ch = chip(document, c.label, c.text, "direct");
      ch.title = `직접 넣은 값${tag(c)}`;
      chips.append(ch);
    }
    top.append(chips);
    if (onChange) {
      const b = ce(document, "button", "wb-btn wb-change", "바꾸기");
      b.type = "button";
      b.setAttribute("aria-label", `작업대 열기 — ${ev.kind === "lookup" ? "찾기·쓴 줄" : "입력"} 바꾸기`);
      b.setAttribute("aria-keyshortcuts", "Enter");
      b.title = "작업대 열기 (Enter)";
      b.addEventListener("click", onChange);
      top.append(b);
    }
    if (onBook) top.append(bookButton(document, onBook, !onChange));
    box.append(top);
    if (defaults.length || ev.reads.length) {
      const det = ce(document, "details", "wb-ev-more");
      det.append(ce(document, "summary", "wb-more-s", defaults.length ? `입력 ${defaults.length}개(기본값) 보기` : "결과 읽는 이름"));
      if (defaults.length) det.append(table(document, ["입력", "값"], defaults.map((c) => [c.label, c.text]), "wb-ev-table"));
      if (ev.reads.length) {
        const r = ce(document, "div", "wb-ev-row");
        r.append(ce(document, "span", "wb-ev-k", "읽기"));
        const names = ce(document, "span", "wb-ev-chips");
        for (const n of ev.reads) names.append(ce(document, "code", "wb-read", n));
        r.append(names);
        det.append(r);
      }
      box.append(det);
    }
    return box;
  }

  /** 설계북 영역 머리(R0716 ③-6): 책 창이 넣은 영역은 작업대 절이 없어 증빙 줄 대신 '책에서 열기' 한 줄을 단다. 바꾸기 단추와 같은 자리·모양(줄 끝). */
  function drawBookHead(document, { onBook, title = "설계북" }) {
    const box = ce(document, "div", "wb-ev wb-ev-book");
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", "설계북 영역");
    const top = ce(document, "div", "wb-ev-row");
    top.append(ce(document, "span", "wb-ev-k", title), ce(document, "span", "wb-ev-chips"), bookButton(document, onBook, true));
    box.append(top);
    return box;
  }
  const bookButton = (document, onBook, withEnter) => {
    const b = ce(document, "button", "wb-btn wb-change wb-book-open", "책에서 열기");
    b.type = "button";
    b.setAttribute("aria-label", "설계북 열기 — 이 영역의 장·값으로");
    if (withEnter) { b.setAttribute("aria-keyshortcuts", "Enter"); b.title = "설계북에서 열기 (Enter)"; } else b.title = "설계북에서 열기";
    b.addEventListener("click", onBook);
    return b;
  };

  const table = (document, head, rows, cls = "") => {
    const t = ce(document, "table", `wb-ptable${cls ? ` ${cls}` : ""}`);
    const hr = ce(document, "tr");
    for (const h of head) hr.append(ce(document, "th", "", h));
    const thead = ce(document, "thead");
    thead.append(hr);
    const tbody = ce(document, "tbody");
    for (const r of rows) {
      const tr = ce(document, "tr");
      for (const c of r) tr.append(ce(document, "td", "", c));
      tbody.append(tr);
    }
    t.append(thead, tbody);
    return t;
  };

  /**
   * 인쇄·내보내기용: 조건 표 → 검토 표('안 봄' 포함) → 후보 수 줄 → 고른 형번·조건 밖 줄. 선정 이유는 selectorview 증빙 칸이 찍는다.
   * 인쇄 때 후보를 다시 부르지 않으므로 숫자는 `snapshot`(닫을 때 찍힌 것)만 쓴다 — 없으면 줄을 건너뛴다.
   */
  function drawPrint(document, ev) {
    const out = [];
    const shown = (c) => (c.evaluated ? `${c.text} = ${c.evaluated}` : c.text); // 식 글에는 평가한 값을 같이(예 `m = 4,000 kg`)
    if (ev.kind) return drawToolPrint(document, ev, shown);
    const condRows = [
      ...ev.conditions.map((c) => [c.label, shown(c), "조건"]),
      ...ev.inputs.filter((c) => c.origin === "direct").map((c) => [c.label, shown(c), "직접 넣음"]),
    ];
    out.push(ce(document, "div", "wb-ptitle", "조건"));
    out.push(condRows.length ? table(document, ["항목", "값", "구분"], condRows) : ce(document, "p", "wb-dim", "조건 없음"));
    // 기본값 그대로인 입력은 길어서 쪽을 다 차지하므로 두 줄 나란히 한 표로 줄인다(쪽 안에 들어가게).
    const defaults = ev.inputs.filter((c) => c.origin !== "direct").map((c) => [c.label, shown(c)]);
    if (defaults.length) {
      out.push(ce(document, "div", "wb-ptitle", `입력 ${defaults.length}개(기본값)`));
      const half = Math.ceil(defaults.length / 2), cols = ce(document, "div", "wb-pcols");
      for (const part of [defaults.slice(0, half), defaults.slice(half)]) if (part.length) cols.append(table(document, ["항목", "값"], part));
      out.push(cols);
    }
    const judged = new Map(ev.judged.map((j) => [j.label, j]));
    const reviewRows = [
      ...ev.judged.map((j) => [j.label, STATUS_WORD[j.status] || j.status, j.text]),
      ...ev.unseen.filter((l) => !judged.has(l)).map((l) => [l, "안 봄", "조건 없음"]),
    ];
    out.push(ce(document, "div", "wb-ptitle", "검토"));
    out.push(table(document, ["검토", "결과", "값·기준"], reviewRows));
    const snap = S.snapshotLine(ev.snapshot, ev.outside);
    if (snap) out.push(ce(document, "p", "wb-snap", snap));
    if (ev.model) out.push(ce(document, "p", "wb-picked-line", `고른 형번: ${ev.model}${ev.outside.length ? ` — 지금 조건 밖(${ev.outside.join("·")})` : ""}`));
    return out;
  }

  /** 계산·조회 도구 인쇄: 직접 넣은 입력 표와 기본값 입력 두 줄 나란히 표. 검토 표·후보 수·고른 형번은 없다(쓴 줄·선정 이유는 영역 결과가 찍는다). */
  function drawToolPrint(document, ev, shown) {
    const out = [];
    const direct = ev.inputs.filter((c) => c.origin === "direct").map((c) => [c.label, shown(c), "직접 넣음"]);
    out.push(ce(document, "div", "wb-ptitle", "입력"));
    out.push(direct.length ? table(document, ["항목", "값", "구분"], direct) : ce(document, "p", "wb-dim", "넣은 값 없음 — 계산 항목 기본값"));
    const defaults = ev.inputs.filter((c) => c.origin !== "direct").map((c) => [c.label, shown(c)]);
    if (defaults.length) {
      out.push(ce(document, "div", "wb-ptitle", `입력 ${defaults.length}개(기본값)`));
      const half = Math.ceil(defaults.length / 2), cols = ce(document, "div", "wb-pcols");
      for (const part of [defaults.slice(0, half), defaults.slice(half)]) if (part.length) cols.append(table(document, ["항목", "값"], part));
      out.push(cols);
    }
    return out;
  }

  const api = { drawLive, drawPrint, drawBookHead };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padWbEvidence = api;
})(typeof window !== "undefined" ? window : globalThis);
