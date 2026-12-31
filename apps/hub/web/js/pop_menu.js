// 뜨는 메뉴 — 도구 위쪽 한 줄에는 늘 쓰는 것만 두고, 나머지는 줄 오른쪽 단추([보기 ▾]·[필터 ▾]·[파일 ▾] …)로 본문 위에 띄운다. 본문은 밀리지 않는다.
//   사라지는 때: 바깥 누르기 · Esc · [×] · Ctrl+H · 단추 다시 누르기. [고정] 을 켜면 바깥을 눌러도 남고, 띄운 채 끝내면 다음에도 떠 있다(설정 `menu_pinned`).
//   창은 도구 뿌리 안에 붙는다 — 도구 CSS(`.t-…` 아래 규칙)가 그대로 먹고, 탭을 옮기면 함께 가려진다. 탭 우클릭·Ctrl+H 는 틀(`ctx.setFold`)이 듣고 이것을 부른다.
//   이 창 안에서 띄운 메뉴(.menu)·대화 상자(.scrim)를 누르는 것은 바깥이 아니다.
import { h, icon, ICON, modalOpen, isImeKeyEvent } from "./dom.js";

const GAP = 6, EDGE = 8, ROOM = 360;   // ROOM = 칸이 이보다 좁으면(화면 분할) 옆 칸 위로 이만큼까지 넓게 뜬다(px × 글자 배율)

/**
 * makePop(ctx, { root, title, text, tip, body, head, pinned, open, cls })
 *   root = 도구 뿌리 · title = 창 제목 · text = 단추 글자(뒤에 ▾ 를 붙인다) · tip = 단추 설명 · body = 창 안 요소들 · head = 제목 줄에 더 둘 요소들([?] 등)
 *   pinned = 저장해 둔 `menu_pinned` · open = 처음부터 띄울지(입력이 비었을 때 등)
 *   plain = 한 줄에서 접힌 것만 담는 [⋯](one_line.js) — 고정·Ctrl+H 가 없고 틀에 등록하지 않는다
 * → { btn(한 줄에 둘 단추), el, open(), close(), toggle(), pin()(저장해 둔 고정을 늦게 되살린다), done()(할 일이 끝났다 — 고정이면 남긴다), setText(글자), place()(단추가 옮겨졌다 — 따라간다), isOpen, pinned }
 */
export function makePop(ctx, { root, title, text, tip = "", body = [], head = [], pinned = false, open = false, plain = false, cls = "" }) {
  let pin = !!pinned, saved = !!pinned;
  const btn = h("button", { type: "button", class: plain ? "btn sq row-more" : "btn pop-btn", title: plain ? title : `${tip ? tip + " " : ""}(Ctrl+H)`, "aria-haspopup": "dialog", "aria-expanded": "false", onclick: () => toggle() });
  const pinBtn = h("button", { type: "button", class: "btn ghost sm sq", "aria-label": "메뉴 고정", onclick: () => { pin = !pin; sync(); } }, icon(ICON.pin));
  const closeBtn = h("button", { type: "button", class: "btn ghost sm sq pop-x", title: "닫기(Esc)", "aria-label": "메뉴 닫기", onclick: () => close() }, icon(ICON.close));
  const el = h("div", { class: `${plain ? "row-pop" : "pop"} ${cls}`.trim(), role: "dialog", "aria-label": title, "data-motion": "menu", hidden: true },
    h("header", {}, h("span", { text: title }), h("span", { class: "grow" }), ...head, plain ? null : pinBtn, closeBtn),
    h("div", { class: "pop-body" }, ...body));
  root.append(el);

  const isOpen = () => !el.hidden;
  const shown = () => isOpen() && el.getClientRects().length > 0;   // 다른 탭 뒤에 가려진 창은 바깥 누르기·Esc 를 받지 않는다

  /** 단추 아래, 오른쪽 끝을 맞춰 — 도구 칸 안에(칸이 좁으면 옆 칸 위로), 창 밖으로는 나가지 않게 */
  function place() {
    if (!shown()) return;
    const r = root.getBoundingClientRect(), a = btn.getBoundingClientRect();
    const k = parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--k")) || 1;
    el.style.maxWidth = Math.max(0, Math.min(Math.max(r.width, ROOM * k), innerWidth - 2 * EDGE)) + "px";
    const w = el.offsetWidth, below = innerHeight - a.bottom, up = a.top > below && below < Math.min(el.scrollHeight, 160) + GAP + EDGE;   // 아래 줄에 있는 단추는 위로 띄운다
    el.style.maxHeight = Math.max(80, (up ? a.top : below) - GAP - EDGE) + "px";
    el.style.left = Math.max(EDGE, Math.min(Math.max(r.left, a.right - w), innerWidth - w - EDGE)) + "px";
    el.style.top = (up ? a.top - GAP - el.offsetHeight : a.bottom + GAP) + "px";
  }

  function sync() {
    pinBtn.classList.toggle("on", pin);
    pinBtn.setAttribute("aria-pressed", String(pin));
    pinBtn.title = pin ? "고정됨 — 바깥을 눌러도 남습니다. 누르면 풀기" : "고정 — 바깥을 눌러도 이 창이 남습니다";
    btn.classList.toggle("on", isOpen());
    btn.setAttribute("aria-expanded", String(isOpen()));
    if (plain) return;
    const want = pin && isOpen();
    if (want === saved) return;
    saved = want;
    ctx.save({ menu_pinned: want }).catch((e) => ctx.say(`설정을 저장하지 못했습니다 — ${e}`, "error"));
  }
  function show() { if (isOpen()) return; el.hidden = false; sync(); place(); }
  function close() {
    if (!isOpen()) return;
    const back = el.contains(document.activeElement);
    el.hidden = true;
    sync();
    if (back) btn.focus({ preventScroll: true });
  }
  const toggle = () => (isOpen() ? close() : show());
  const setText = (t) => { btn.textContent = plain ? t : `${t} ▾`; place(); };

  const mine = (t) => el.contains(t) || btn.contains(t) || !!t.closest?.(".menu, .menu-out, .scrim, .scrim-out, .otoast-root");
  const onDown = (e) => { if (!pin && shown() && e.target instanceof Element && !mine(e.target)) close(); };
  const onKey = (e) => {
    if (e.key !== "Escape" || isImeKeyEvent(e) || !shown() || modalOpen() || document.querySelector(".menu, .toolbox")) return;
    if (pin && !el.contains(document.activeElement)) return;   // 고정했으면 본문에서 누른 Esc 는 본문 몫
    e.preventDefault(); e.stopPropagation();
    close();
  };
  document.addEventListener("pointerdown", onDown, true);
  document.addEventListener("keydown", onKey, true);
  addEventListener("resize", place);
  const ro = new ResizeObserver(place);   // 분할·탭 앞으로·한 줄이 두 줄로 바뀜·창 안 내용이 늘어남
  for (const x of [root, btn, el]) ro.observe(x);
  ctx.onDispose(() => { document.removeEventListener("pointerdown", onDown, true); document.removeEventListener("keydown", onKey, true); removeEventListener("resize", place); ro.disconnect(); });
  if (!plain) ctx.setFold({ hidden: () => !isOpen(), set: (v) => (v ? close() : show()) });

  setText(text);
  if (pin || open) el.hidden = false;
  sync();
  return { btn, el, open: show, close, toggle, setText, place, pin() { pin = saved = true; if (isOpen()) sync(); else show(); }, done: () => { if (!pin) close(); }, get isOpen() { return isOpen(); }, get pinned() { return pin; } };
}
