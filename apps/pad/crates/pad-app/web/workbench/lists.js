// 팩 목록 표 판(설계안 6.4 #1): 겹침 판 틀에 팩마다 한 줄 — 칸 고르기·제목·판·도구 수·상태·서명·대신한 팩. 위쪽 단추로 팩을 여러 개 한 번에 넣고(파일 골라 넣기·폴더에서 넣기),
// 칸을 고른 팩은 [고른 것 빼기] 한 번 + 한 번 더 눌러 확인으로 한꺼번에 뺀다(질문 창을 판 위에 겹치지 않는다). 부르는 명령은 pack_list·pack_import_many·pack_remove_many 뿐이다.
// '대신한 팩'은 pack_list 에 없어, 이 실행 중 가져오기 응답(superseded)에서 기억한 것만 보인다. 가져오기 결과는 openPackResult 가 한 목록으로 보여 준다.
// 고전 스크립트: window.padWbLists.
(function (root) {
  const P = root.padPanel;
  const ce = (document, tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const toolCount = (p) => (Array.isArray(p.tools) ? p.tools.length : Number(p.tools) || 0);

  /** @param {{document, packs: object[], superseded: Map<string,string[]>, remove(names: string[]): Promise<object[]>, importFiles?(): void, importFolder?(): void, returnFocus}} o */
  function openPacks({ document, packs, superseded = new Map(), remove, importFiles = null, importFolder = null, returnFocus = null }) {
    const panel = P.open({ document, title: "팩 목록", label: "팩 목록 — 넣은 팩 표", className: "wb-packs", returnFocus });
    const btn = (label, onClick, fk) => {
      const b = ce(document, "button", "wb-btn", label);
      b.type = "button";
      if (fk) b.dataset.fk = fk;
      b.addEventListener("click", onClick);
      return b;
    };
    if (importFiles) panel.head.append(btn("파일 골라 넣기", () => importFiles(), "import-files"));
    if (importFolder) panel.head.append(btn("폴더에서 넣기", () => importFolder(), "import-folder"));
    panel.head.append(ce(document, "span", "wb-grow"));
    panel.head.append(btn("닫기", () => panel.close("close")));
    const box = ce(document, "div", "wb-ptable-box");
    panel.body.append(box);
    let list = packs;
    const picked = new Set();
    let confirming = false;
    let note = "";
    const label = (p) => String(p.title || p.name);
    function draw() {
      for (const n of [...picked]) if (!list.some((p) => p.name === n)) picked.delete(n);
      if (!list.length) {
        box.replaceChildren(ce(document, "p", "wb-empty", "넣은 팩이 없습니다. 위의 파일 골라 넣기·폴더에서 넣기 단추나 띠의 팩 가져오기 단추로 .odpack 파일을 넣으세요."), ce(document, "p", "wb-note", note));
        return;
      }
      const t = ce(document, "table", "wb-table wb-packtable");
      const head = ce(document, "tr");
      const all = ce(document, "input");
      all.type = "checkbox";
      all.checked = picked.size === list.length;
      all.indeterminate = picked.size > 0 && picked.size < list.length;
      all.dataset.fk = "pick-all";
      all.setAttribute("aria-label", "팩 모두 고르기");
      all.addEventListener("change", () => {
        picked.clear();
        if (all.checked) for (const p of list) picked.add(p.name);
        confirming = false;
        note = "";
        draw();
      });
      const th0 = ce(document, "th");
      th0.append(all);
      head.append(th0);
      // 서명은 필요 없다 — 서명이 있는 팩이 하나라도 있을 때만 열을 둔다(서명 없는 팩은 표시하지 않는다).
      const anySigner = list.some((p) => p.signer);
      for (const h of ["제목", "판", "계산 항목", "상태", ...(anySigner ? ["서명"] : []), "대신한 팩"]) head.append(ce(document, "th", "", h));
      const thead = ce(document, "thead");
      thead.append(head);
      const body = ce(document, "tbody");
      for (const p of list) {
        const tr = ce(document, "tr");
        const bad = !/^정상/.test(String(p.state));
        const state = ce(document, "span", `chip ${bad ? "c-error" : "c-ok"}`, String(p.state));
        const sup = (superseded.get(p.name) || []).join("·") || "—";
        const box1 = ce(document, "input");
        box1.type = "checkbox";
        box1.checked = picked.has(p.name);
        box1.dataset.fk = `pick:${p.name}`;
        box1.setAttribute("aria-label", `${label(p)} 팩 고르기`);
        box1.addEventListener("change", () => {
          if (box1.checked) picked.add(p.name); else picked.delete(p.name);
          confirming = false;
          note = "";
          draw();
        });
        const c0 = ce(document, "td");
        c0.append(box1);
        tr.append(c0, ce(document, "th", "", label(p)), ce(document, "td", "", String(p.version)), ce(document, "td", "wb-num", `${toolCount(p)}개`), ce(document, "td"), ...(anySigner ? [ce(document, "td", "", String(p.signer || ""))] : []), ce(document, "td", "wb-dim", sup));
        tr.children[4].append(state);
        body.append(tr);
      }
      t.append(thead, body);
      const wrap = ce(document, "div", "wb-scroll");
      wrap.append(t);
      const n = picked.size;
      const rm = btn(confirming ? `정말 빼기 (${n}개)` : n ? `고른 것 빼기 (${n}개)` : "고른 것 빼기", async () => {
        if (!n) return;
        if (!confirming) { confirming = true; note = `한 번 더 누르면 고른 ${n}개 팩을 뺍니다 — 이 팩들의 계산 항목을 쓴 영역은 '지원 안 함'이 됩니다.`; draw(); return; }
        confirming = false;
        const names = [...picked];
        try { list = await remove(names); picked.clear(); note = `${names.length}개 팩을 뺐습니다`; } catch (e) { note = String(e); }
        draw();
      }, "remove-picked");
      rm.disabled = !n;
      rm.setAttribute("aria-label", confirming ? `고른 ${n}개 팩 빼기 확인 — 이 팩들의 계산 항목을 쓴 영역은 '지원 안 함'이 됩니다` : n ? `고른 ${n}개 팩 빼기` : "고른 팩 빼기 — 먼저 팩을 고르세요");
      const foot = ce(document, "div", "wb-foot");
      foot.append(rm);
      const note1 = ce(document, "p", "wb-note", note);
      note1.setAttribute("role", "status");
      box.replaceChildren(wrap, foot, note1);
    }
    draw();
    panel.focusFirst();
    return panel;
  }

  const STATUS = { installed: ["넣음", "c-ok"], unchanged: ["그대로", ""], failed: ["못 넣음", "c-error"] };

  /** 팩 여러 개를 한 번에 넣은 결과: 파일마다 한 줄(넣음·그대로·못 넣음과 까닭) + 같이 뺀 옛 팩. @param {{document, result, returnFocus}} o */
  function openPackResult({ document, result, returnFocus = null }) {
    const c = result.counts || {};
    const panel = P.open({ document, title: "팩 넣기 결과", label: "팩 넣기 결과 — 파일마다 한 줄", className: "wb-packs", returnFocus });
    panel.head.append(ce(document, "span", "wb-grow"));
    const close = ce(document, "button", "wb-btn", "닫기");
    close.type = "button";
    close.addEventListener("click", () => panel.close("close"));
    panel.head.append(close);
    const parts = [`${c.installed || 0}개 넣음`];
    if (c.unchanged) parts.push(`${c.unchanged}개 그대로`);
    if (c.failed) parts.push(`${c.failed}개 못 넣음`);
    if (c.removed) parts.push(`옛 팩 ${c.removed}개 뺌`);
    const box = ce(document, "div", "wb-ptable-box");
    panel.body.append(box);
    const sum = ce(document, "p", "wb-note" + (c.failed ? " error" : ""), parts.join(" · "));
    sum.setAttribute("role", "status");
    const t = ce(document, "table", "wb-table wb-packtable wb-packresult");
    const head = ce(document, "tr");
    for (const h of ["파일", "결과", "팩", "계산 항목", "비고"]) head.append(ce(document, "th", "", h));
    const thead = ce(document, "thead");
    thead.append(head);
    const body = ce(document, "tbody");
    for (const l of result.lines || []) {
      const [text, cls] = STATUS[l.status] || [String(l.status), ""];
      const tr = ce(document, "tr");
      tr.dataset.status = String(l.status);
      const st = ce(document, "td");
      st.append(ce(document, "span", `chip ${cls}`, text));
      const note = l.status === "installed"
        ? [l.replaced ? "같은 이름의 옛 판을 바꿈" : "", (l.superseded || []).length ? `${l.superseded.join("·")} 팩을 대신함` : ""].filter(Boolean).join(" · ") || "—"
        : String(l.reason || "—");
      tr.append(ce(document, "th", "", String(l.file)), st, ce(document, "td", "", String(l.title || l.name || "—")), ce(document, "td", "wb-num", l.status === "installed" ? `${l.tools}개` : "—"), ce(document, "td", "wb-dim wb-wrap", note));
      if (l.detail) {   // 쉬운 말 까닭 아래 원인(영어일 수 있음)은 접어 둔다
        const d = ce(document, "details", "wb-detail");
        d.append(ce(document, "summary", "", "자세히"), ce(document, "code", "wb-wrap", String(l.detail)));
        tr.lastElementChild.append(d);
      }
      body.append(tr);
    }
    for (const r of result.removed || []) {
      const tr = ce(document, "tr");
      tr.dataset.status = "removed";
      const st = ce(document, "td");
      st.append(ce(document, "span", "chip", "뺌"));
      tr.append(ce(document, "th", "", `${r.title || r.name} (옛 팩)`), st, ce(document, "td", "", String(r.name)), ce(document, "td", "wb-num", `${r.tools}개`), ce(document, "td", "wb-dim wb-wrap", "새 팩이 이 팩의 계산 항목을 모두 이어받아 같이 뺌"));
      body.append(tr);
    }
    t.append(thead, body);
    const wrap = ce(document, "div", "wb-scroll");
    wrap.append(t);
    box.append(sum, wrap);
    panel.focusFirst();
    return panel;
  }

  const api = { openPacks, openPackResult };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padWbLists = api;
})(typeof window !== "undefined" ? window : globalThis);
