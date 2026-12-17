// 빈 화면 안내 카드(R0746 가6, 사용자 2026-12-10 "패드 빈 화면 안내 카드", 판 5단계에서 '판' 말로) — 열린 판이 없을 때 본문 자리에 [새 판]·[열기]·[설계북 열기]와
// 볼트 패드 폴더의 최근 판(.odboard) 목록을 보인다. 옛 .odpad 는 열 길이 없어 목록에서 뺀다(보드 설계서 15.4). 목록은 껍데기 명령 `ergo_pad_recent` 가 주고(패드 폴더 훑기·링크 글자는 껍데기 몫),
// 항목을 누르면 `ergo_open` 으로 연다 — 패드는 경로 글자를 만들거나 해석하지 않는다.
// 고전 스크립트: 브라우저에서는 window.padEmptyStart, node 시험에서는 require() 가 같은 객체를 준다.
(function (root) {
  const el = (document, tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const two = (n) => String(n).padStart(2, "0");
  /** 수정 시각(ms) → 'YYYY-MM-DD'(오늘이면 '오늘'). now 는 시험용 */
  function dateText(ms, now = new Date()) {
    const d = new Date(ms);
    if (!Number.isFinite(d.getTime())) return "";
    if (d.getFullYear() === now.getFullYear() && d.getMonth() === now.getMonth() && d.getDate() === now.getDate()) return "오늘";
    return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
  }
  const FOLDER_UNSET_MSG = "패드 폴더를 아직 정하지 않았어요 — 디자이너 설정 탭에서 한 볼트를 고르면 볼트 패드 폴더의 판이 여기 보여요.";
  const NONE_MSG = "패드 폴더에 판이 아직 없어요.";
  // 껍데기는 옛 .mdproj 도 섞어 주므로(최근순) 넉넉히 받아(껍데기 상한 30, shell/src/pad_docs.rs RECENT_MAX) .odboard 만 거른 뒤 8개를 보인다 — 8개만 받으면 옛 계산서에 밀려 판이 줄어 보인다.
  const RECENT_ASK = 30;
  const SHOWN_MAX = 8;

  /**
   * host: 카드를 넣을 요소(빈 곳에 보일 때만 hidden 이 풀린다).
   * ctx: { document, invoke(cmd,args) → Promise, newBoard(), phone()?, open(), book(), say(text, level) } — phone() 이 참이면 [새 판]을 숨긴다
   * 돌려주는 sync(on) 은 '지금 빈 화면인가'가 바뀔 때마다(paintHeader) 부른다 — 켜질 때마다 최근 목록을 새로 읽는다(늦게 온 옛 답은 버린다).
   */
  function create(ctx, host) {
    const { document } = ctx;
    const card = el(document, "div", "es-card");
    card.setAttribute("role", "group");
    card.setAttribute("aria-label", "판 시작");
    const btn = (label, cls, fn) => {
      const b = el(document, "button", `es-btn ${cls}`, label);
      b.setAttribute("type", "button");
      b.onclick = fn;
      return b;
    };
    const actions = el(document, "div", "es-actions");
    const newBtn = btn("새 판", "primary", () => ctx.newBoard());
    newBtn.id = "es-new";
    actions.append(newBtn, btn("열기…", "", () => ctx.open()), btn("설계북 열기", "", () => ctx.book()));
    const recentHead = el(document, "h3", "es-sub", "볼트 패드 폴더의 최근 판");
    const list = el(document, "ul", "es-recent");
    const note = el(document, "p", "es-note");
    card.append(el(document, "h2", "es-title", "열어 둔 판이 없어요"), actions);
    card.append(recentHead, list, note);
    host.append(card);
    host.hidden = true;

    let visible = false;
    let seq = 0;
    function paintDocs(docs, now) {
      list.replaceChildren();
      for (const d of docs) {
        const li = el(document, "li", "");
        const b = el(document, "button", "es-doc");
        b.setAttribute("type", "button");
        b.title = d.rel;
        const name = el(document, "span", "es-doc-name", d.name);
        const meta = el(document, "span", "es-doc-meta", `${d.rel.includes("/") ? d.rel.slice(0, d.rel.lastIndexOf("/")) + " · " : ""}${dateText(d.modified, now)}`);
        b.append(name, meta);
        b.onclick = () => Promise.resolve(ctx.invoke("ergo_open", { uri: d.uri })).catch((e) => ctx.say(`열지 못했어요: ${(e && e.message) || e}`, true));
        li.append(b);
        list.append(li);
      }
    }
    async function refresh(now) {
      const mine = ++seq;
      // 껍데기(window.__ergo)가 없으면 최근 목록을 줄 곳이 없다 — 목록 칸을 숨기고 단추 셋만 보인다(영문 오류 대신)
      recentHead.hidden = typeof ctx.invoke !== "function";
      if (recentHead.hidden) { list.replaceChildren(); note.textContent = ""; return; }
      let r;
      try { r = await ctx.invoke("ergo_pad_recent", { limit: RECENT_ASK }); }
      catch (e) { if (mine === seq) { list.replaceChildren(); note.textContent = String((e && e.message) || e); } return; }
      if (mine !== seq || !visible) return; // 그 사이 문서가 열렸거나 더 새 요청이 있다
      if (!r || r.folder_set === false) { list.replaceChildren(); note.textContent = FOLDER_UNSET_MSG; return; }
      const all = Array.isArray(r.docs) ? r.docs : [];
      const boards = all.filter((d) => /\.odboard$/i.test(d.rel || d.name || "")); // 옛 .odpad·.mdproj 는 열지 않는다
      const docs = boards.slice(0, SHOWN_MAX);
      paintDocs(docs, now);
      note.textContent = docs.length ? (boards.length > docs.length || r.total > all.length ? `최근 ${docs.length}개만 보여요 — 나머지는 [열기…] 로.` : "") : NONE_MSG;
    }
    function sync(on, now) {
      const phone = typeof ctx.phone === "function" && ctx.phone() === true;
      newBtn.hidden = phone; // 폰은 판을 만들지 않는다(보기만) — [새 판]을 숨긴다
      card.setAttribute("data-phone", String(phone)); // 폰은 누를 곳을 44px 이상으로(emptystart.css)
      const was = visible;
      visible = !!on;
      host.hidden = !visible;
      document.body?.toggleAttribute?.("data-empty", visible); // CSS 가 이때 빈 #regions 를 접는다
      if (visible && !was) return refresh(now);
      if (!visible) seq++; // 숨는 순간 늦게 오는 답을 버린다
      return Promise.resolve();
    }
    return { sync, refresh, card, list, note };
  }

  const api = { create, dateText, FOLDER_UNSET_MSG, NONE_MSG };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padEmptyStart = api;
})(typeof window !== "undefined" ? window : globalThis);
