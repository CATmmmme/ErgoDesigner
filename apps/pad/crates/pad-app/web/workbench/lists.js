// 팩 목록 표 판(R0716 ②-C, 설계안 6.4 #1): 겹침 판 틀에 팩마다 한 줄 — 제목·판·도구 수·상태·서명·대신한 팩·지우기. 기존 팩 명령(pack_list·pack_remove)만 쓴다.
// 지우기는 같은 줄에서 한 번 더 눌러 확인한다(질문 창을 판 위에 겹치지 않는다). '대신한 팩'은 pack_list 에 없어, 이 실행 중 가져오기 응답(superseded)에서 기억한 것만 보인다.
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

  /** @param {{document, packs: object[], superseded: Map<string,string[]>, remove(name): Promise<object[]>, returnFocus}} o */
  function openPacks({ document, packs, superseded = new Map(), remove, returnFocus = null }) {
    const panel = P.open({ document, title: "팩 목록", label: "팩 목록 — 넣은 팩 표", className: "wb-packs", returnFocus });
    panel.head.append(ce(document, "span", "wb-grow"));
    const close = ce(document, "button", "wb-btn", "닫기");
    close.type = "button";
    close.addEventListener("click", () => panel.close("close"));
    panel.head.append(close);
    const box = ce(document, "div", "wb-ptable-box");
    panel.body.append(box);
    let list = packs;
    let confirming = null;
    let note = "";
    function draw() {
      if (!list.length) {
        box.replaceChildren(ce(document, "p", "wb-empty", "넣은 팩이 없습니다. 팩 가져오기 단추로 .odpack 파일을 넣으세요."));
        return;
      }
      const t = ce(document, "table", "wb-table wb-packtable");
      const head = ce(document, "tr");
      for (const h of ["제목", "판", "계산 항목", "상태", "서명", "대신한 팩", ""]) head.append(ce(document, "th", "", h));
      const thead = ce(document, "thead");
      thead.append(head);
      const body = ce(document, "tbody");
      for (const p of list) {
        const tr = ce(document, "tr");
        const bad = !/^정상/.test(String(p.state));
        const state = ce(document, "span", `chip ${bad ? "c-error" : "c-ok"}`, String(p.state));
        const sup = (superseded.get(p.name) || []).join("·") || "—";
        tr.append(ce(document, "th", "", String(p.title || p.name)), ce(document, "td", "", String(p.version)), ce(document, "td", "wb-num", `${toolCount(p)}개`), ce(document, "td"), ce(document, "td", "", String(p.signer)), ce(document, "td", "wb-dim", sup), ce(document, "td"));
        tr.children[3].append(state);
        const b = ce(document, "button", "wb-btn", confirming === p.name ? "정말 지우기" : "지우기");
        b.type = "button";
        b.dataset.fk = `remove:${p.name}`;
        b.setAttribute("aria-label", confirming === p.name ? `${p.title || p.name} 팩 지우기 확인 — 이 팩의 계산 항목을 쓴 영역은 '지원 안 함'이 됩니다` : `${p.title || p.name} 팩 지우기`);
        b.addEventListener("click", async () => {
          if (confirming !== p.name) { confirming = p.name; note = "한 번 더 누르면 지웁니다 — 이 팩의 계산 항목을 쓴 영역은 '지원 안 함'이 됩니다."; draw(); return; }
          confirming = null;
          try { list = await remove(p.name); note = `${p.title || p.name} 팩을 지웠습니다`; } catch (e) { note = String(e); }
          draw();
        });
        tr.lastChild.append(b);
        body.append(tr);
      }
      t.append(thead, body);
      const wrap = ce(document, "div", "wb-scroll");
      wrap.append(t);
      const n = ce(document, "p", "wb-note", note);
      n.setAttribute("role", "status");
      box.replaceChildren(wrap, n);
    }
    draw();
    panel.focusFirst();
    return panel;
  }

  const api = { openPacks };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padWbLists = api;
})(typeof window !== "undefined" ? window : globalThis);
