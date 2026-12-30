// 할 일 탭 안 시계(R0707) — 원본 ui/clock.py `Clock` + ui/tabs/todo.py 의 시계 자리(`apply_clock_pos`·`set_clock_pos`·`clock_menu`·`clock_right_menu`·`_clock_place`·`_clock_layout`).
// 자리: tr(머리 오른쪽 위, 기본) · tl·br·bl·free(탭 본문 위에 떠 있는 작은 판) · float(앱 안 떠 있는 창 — 모든 탭 위에 보임) · desktop(바탕화면 시계 창이 맡고 탭엔 단추 줄만).
// 값(글자·바늘·메뉴·자리 px·칸이 좁을 때 줄이는 배율)은 모두 Rust(`todo_call` clock_*, core `float::desk`)가 계산하고 여기는 그리기·끌기·저장만 한다.
// 저장 키는 원본과 같다(설정 `todo` 섹션): clock·clock_size·clock_scale·clock_pos·clock_xy·clock_float{x,y,bg}·clock_controls_hidden·clock_controls_moved·clock_locked.
// 시계 모양(표시 항목·글꼴·눈금·바늘)은 설정 `clock.style` 하나를 모든 시계가 같이 쓴다. 색은 테마 토큰만(딥 테마 R0645 — 시계만의 색·[색] 단추·bg_alpha 그리기는 옮기지 않았다).
import { h } from "../../dom.js";
import { invoke } from "../../api.js";
import { openMenu } from "../../menu.js";
import { floatFail } from "../../status.js";
import { openSettingsWindow } from "../../conf/win.js";
import { svg, drawFace, styleTime } from "../../clockface.js";
import { rpc } from "./rpc.js";

const TICK_MS = 1000;
const NEXT_MS = 30000;   // 원본 `Clock.next_line` — 다음 알람·할 일 줄은 30초마다 다시 셈
const OVERLAY = ["tl", "br", "bl", "free"];
const MOVED = 4;         // 끌기로 보는 최소 거리(px) — 눌렀다 떼기만 하면 자리를 바꾸지 않는다

/** 탭 하나의 시계를 만든다. 규칙 서버를 못 부르면 조용히 null(할 일 화면이 같은 실패를 상태 줄에 알린다) */
export async function createClock(app, { head, body }) {
  let cfg;
  try { cfg = await rpc("clock_state", { set: app.set }); } catch { return null; }
  let shown = cfg.scale;          // 칸이 좁을 때 한 단계씩 줄여 보이는 배율(저장 안 함 — 원본 `shown_scale`)
  let fitKey = "", view = null, nextAt = 0, nextText = "", last = "", disposed = false, placeSeq = 0, placed = "";
  const k = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--k")) || 1;
  const say = (text, level = "") => app.say(text, level);

  // ───── 요소 ─────
  const time = h("div", { class: "ck-time" }), date = h("div", { class: "ck-date" });
  const digital = h("div", { class: "td-ck-digital" }, time, date);
  const face = svg("svg", { class: "ck-face", role: "img", "aria-label": "아날로그 시계" });
  const aDate = h("div", { class: "ck-ad" }), aDay = h("div", { class: "ck-ad" });
  const analog = h("div", { class: "td-ck-analog" }, face, h("div", { class: "td-ck-adt" }, aDate, aDay));
  const faceBox = h("div", { class: "td-ck-face" }, digital, analog);
  const minus = h("button", { type: "button", class: "btn ghost sm sq", "aria-label": "시계 작게", title: "시계 작게(10%씩)", onclick: () => stepScale(-1) }, "−");
  const pct = h("button", { type: "button", class: "btn ghost sm ck-pct", title: "시계 크기(배율) — 누르면 100%. [−]·[+]·우클릭 메뉴·설정 [시계] 에서 바꾸기", onclick: () => setScale({ scale: 1 }) });
  const plus = h("button", { type: "button", class: "btn ghost sm sq", "aria-label": "시계 크게", title: "시계 크게(10%씩)", onclick: () => stepScale(1) }, "+");
  const posBtn = h("button", { type: "button", class: "btn ghost sm", title: "시계 자리: 탭 안 네 모서리·끌어 놓기 / 앱 안 떠 있는 창 / 바탕화면 시계", "aria-haspopup": "menu", onclick: (e) => openPosMenu(e.currentTarget) });
  const grip = h("button", { type: "button", class: "btn ghost sm sq td-ck-grip", "aria-label": "시계 옮기기", title: "끌어서 시계를 옮기기" }, "✥");
  const btns = h("div", { class: "td-ck-btns" }, minus, pct, plus, posBtn, grip);
  const nextEl = h("div", { class: "ck-next td-ck-next" });
  const el = h("div", { class: "td-ck", "aria-label": "시계", hidden: true }, h("div", { class: "td-ck-row" }, faceBox, btns), nextEl);

  // ───── 저장 — 원본 `_save_state` 의 시계 키 전부(옛 판 호환: clock_controls_moved 는 늘 참) ─────
  const persist = () => app.save({
    clock: cfg.mode, clock_size: cfg.size, clock_scale: cfg.scale, clock_pos: cfg.pos, clock_xy: [...cfg.xy], clock_float: { ...cfg.float },
    clock_controls_hidden: cfg.controls_hidden, clock_controls_moved: true, clock_locked: !!cfg.locked,
  });

  // ───── 자리 붙이기 — tr·desktop = 머리, 모서리·끌어 놓은 자리 = 본문 위, float = 앱 맨 위 ─────
  const overlay = () => OVERLAY.includes(cfg.pos);
  function mount() {
    const pos = cfg.pos, parent = pos === "float" ? document.body : overlay() ? body : head;
    if (el.parentElement !== parent) parent.append(el);
    el.dataset.pos = pos;
    el.classList.toggle("clear", pos === "float" && cfg.float.bg === "clear");
    el.classList.toggle("locked", !!cfg.locked);
    if (pos !== "float" && !overlay()) { el.style.left = ""; el.style.top = ""; }
    placed = "";
    if (overlay()) el.style.visibility = "";   // 다시 잰 뒤에 보인다(스타일시트의 hidden — 잰 자리로 가기 전 (4,4) 깜빡임 방지, R0707)
    paint();
    layout();
  }

  /** 단추 줄·시각 칸·✥ 보임(원본 `apply_clock_pos` 끝부분) */
  function paint() {
    const pos = cfg.pos;
    faceBox.hidden = pos === "desktop";
    btns.hidden = cfg.controls_hidden && pos !== "desktop";
    grip.hidden = !overlay();
    grip.disabled = !!cfg.locked;
    grip.title = cfg.locked ? "위치 고정 중 — 우클릭 메뉴에서 풀면 끌어 옮길 수 있습니다" : "끌어서 시계를 옮기기";
    posBtn.textContent = pos === "desktop" ? "위치: 바탕화면" : "위치";
    pct.textContent = cfg.scale_label;
    digital.hidden = cfg.mode !== "digital";
    analog.hidden = cfg.mode !== "analog";
    el.hidden = !view && pos !== "desktop";
  }

  // ───── 그리기 ─────
  function render(v) {
    view = v;
    const style = v.style, kk = k();
    const key = JSON.stringify([v.time, v.date, v.a_date, v.a_day, v.hands, style, v.diam, nextText, kk, cfg.mode, cfg.pos, cfg.scale_label]);
    if (key === last) return;
    last = key;
    el.style.setProperty("--ck-r", style.rounding + "px");
    time.textContent = v.time;
    styleTime(time, v, style, kk);
    date.textContent = v.date; date.hidden = !v.date;
    aDate.textContent = v.a_date; aDate.hidden = !v.a_date;
    aDay.textContent = v.a_day; aDay.hidden = !v.a_day;
    if (cfg.mode === "analog") drawFace(face, v, kk, style);
    nextEl.textContent = nextText; nextEl.hidden = !(style.show_next && nextText);
    paint();
  }

  /** 1초마다 — 이 탭이 어느 칸에든 보일 때만(떠 있는 창은 늘 돈다) */
  async function tick(force = false) {
    if (disposed || cfg.pos === "desktop") return;
    if (!force && cfg.pos !== "float" && !body.getClientRects().length) return;   // 화면을 나눠도 칸마다 자기 탭이 보이는지는 DOM 이 안다(숨긴 도구 칸은 display:none)
    const wantNext = Date.now() >= nextAt;
    let v;
    try { v = await rpc("clock_view", { mode: cfg.mode, scale: shown, next: wantNext }); } catch { return; }   // 1초마다 다시 부르니 실패는 조용히(할 일 화면이 상태 줄에 알린다)
    if (disposed) return;
    if (!v.style.show_next) nextText = "";
    else if (v.next !== null) { nextAt = Date.now() + NEXT_MS; nextText = v.next; }
    render(v);
    layout();
  }

  // ───── 자리·크기 맞춤 — 규칙은 Rust(`clock_place`·`clock_fit`) ─────
  let laying = false, again = false;
  async function layout() {
    if (disposed) return;
    if (laying) { again = true; return; }
    laying = true;
    try { do { again = false; await fit(); await place(); } while (again && !disposed); tellBar(); } catch (e) { console.error(e); } finally { laying = false; }
  }

  let told = "";
  /** 시계 크기가 달라졌으면 탭 줄의 자리를 다시 맞춘다 */
  function tellBar() {
    const r = el.getBoundingClientRect(), key = [cfg.pos, el.hidden, r.width, r.height, tooTall].join();
    if (key !== told) { told = key; app.bar.arrange(); }
  }

  /** 칸이 좁아 머리에 안 들어가면 한 단계 작게, 넉넉해지면 저장한 크기 쪽으로(저장 값은 그대로) — 머리 오른쪽 위·바탕화면 자리만(원본 `_clock_layout`).
   *  폭은 줄바꿈 없이 놓았을 때의 내용 폭(`.td-ck-row` scrollWidth)으로 잰다 — 상자 폭은 머리가 이미 줄여 놓은 값이라 좁아져도 안 줄었다. 가장 작은 배율로도 넘치면 날짜를 시각 아래로 접는다(잘림 방지) */
  let wrapped = false;
  let lined = false;   // 탭 줄에 있었나 — 메뉴 줄에서 막 올라왔으면 거기서 줄인 크기를 다시 키워 본다
  let tall = "", tooTall = false;   // 탭 줄에 올라간 자리(bar.js)에서 저장한 크기가 줄보다 높았던 시계 모양 · 가장 작게 해도 높은지(그러면 메뉴 줄로 내려온다)
  const look = () => JSON.stringify([cfg.mode, cfg.size, cfg.scale, cfg.pos, cfg.controls_hidden, k(), view?.style, !!nextText]);
  /** 탭 줄 — 폭은 bar.js 가 맞추니 여기는 높이만 줄에 맞게 줄인다. 한 번 높았던 모양은 다시 키워 보지 않는다(줄임↔키움 되풀이 방지) */
  async function fitLine() {
    wrapped = false; fitKey = ""; el.classList.remove("wrap");
    if (!lined) { lined = true; tall = ""; }
    const over = el.offsetHeight > head.clientHeight, now = look();
    if (over) tall = now;
    if (!over && (tall === now || shown >= cfg.scale)) return;
    const r = await rpc("clock_fit", { shown, saved: cfg.scale, too_wide: over, roomy: !over });
    if (r.scale !== null && r.scale !== shown) { shown = r.scale; last = ""; await tick(true); } else if (over) tooTall = true;
  }
  async function fit() {
    if (tooTall && tall !== look()) tooTall = false;
    if (!el.hidden && el.parentElement === head && head.classList.contains("line")) return fitLine();
    lined = false;
    if (el.hidden || (cfg.pos !== "tr" && cfg.pos !== "desktop")) {
      wrapped = false; el.classList.remove("wrap");
      if (shown !== cfg.scale && cfg.pos !== "tr") { shown = cfg.scale; last = ""; await tick(true); }
      return;
    }
    const row = el.firstElementChild;
    el.classList.remove("wrap");   // 같은 작업 안에서 다시 놓으니 그 사이 화면이 그려지지 않는다
    const line = el.parentElement === head ? head.parentElement : el.parentElement, lp = line && getComputedStyle(line);   // 시계 자리는 시계만큼만 넓다 — 메뉴 줄 전체 폭으로 본다
    const avail = line ? line.clientWidth - parseFloat(lp.paddingLeft) - parseFloat(lp.paddingRight) : 0, w = row.scrollWidth;
    const key = [shown, cfg.scale, avail, w].join();
    if (avail <= 0 || !w || key === fitKey) { el.classList.toggle("wrap", wrapped); return; }   // 같은 폭이면 다시 묻지 않는다
    fitKey = key;
    const r = await rpc("clock_fit", { shown, saved: cfg.scale, too_wide: w > avail, roomy: w * Math.max(1.8, cfg.scale / shown) < avail });   // 원본은 1.8 배만 본다 — 저장 크기로 한 번에 돌아가면 그 비율만큼 넓어지니 그만큼 남을 때만 키운다(안 그러면 줄임↔키움이 끝없이 되풀이, 결함 1회차)
    if (r.scale !== null && r.scale !== shown) { shown = r.scale; last = ""; fitKey = ""; wrapped = false; await tick(true); return; }
    wrapped = w > avail && r.scale === null;
    el.classList.toggle("wrap", wrapped);
  }

  /** 탭 안 떠 있는 판의 자리(상대 좌표 → px, 본문 밖으로 안 나가게) · 앱 안 떠 있는 창은 화면 안으로 */
  async function place() {
    if (el.hidden || drag) return;   // 끄는 중에는 되돌리지 않는다 — 1초 tick 이 저장된 자리로 끌어다 놓아 옮긴 자리가 사라졌다(결함 1회차)
    if (cfg.pos === "float") {
      const r = el.getBoundingClientRect();
      const x = Math.min(Math.max(0, cfg.float.x), Math.max(0, innerWidth - r.width)), y = Math.min(Math.max(0, cfg.float.y), Math.max(0, innerHeight - r.height));
      el.style.left = x + "px"; el.style.top = y + "px";
      return;
    }
    if (!overlay()) return;
    const bw = body.clientWidth, bh = body.clientHeight, cw = el.offsetWidth, ch = el.offsetHeight;
    if (!bw || !cw) return;   // 이 탭이 안 보이는 중 — 보일 때 다시 잰다
    const key = [cfg.xy, bw, bh, cw, ch].join();
    if (key === placed) return;
    const seq = ++placeSeq;
    const xy = await rpc("clock_place", { frac: cfg.xy, box: [bw, bh], clock: [cw, ch] });
    if (seq !== placeSeq || disposed) return;
    placed = key;
    el.style.left = xy[0] + "px"; el.style.top = xy[1] + "px"; el.style.visibility = "visible";   // 인라인 visible — 스타일시트의 hidden 을 이긴다
  }

  // ───── 끌기 — 모서리·끌어 놓은 자리는 [✥], 앱 안 떠 있는 창은 시계 어디든(단추 빼고) ─────
  let drag = null;
  const startDrag = (e, how) => {
    if (e.button !== 0 || cfg.locked || drag) return;
    const r = el.getBoundingClientRect(), pr = el.offsetParent ? el.offsetParent.getBoundingClientRect() : { left: 0, top: 0 };
    drag = { how, sx: e.clientX, sy: e.clientY, ox: r.left - pr.left, oy: r.top - pr.top, moved: false };
    e.preventDefault();
    document.addEventListener("pointermove", onMove);   // 포인터 붙잡기(setPointerCapture)에 기대지 않고 문서에서 받는다 — 단추 위에서 시작해도, 시계 밖으로 나가도 끊기지 않는다
    document.addEventListener("pointerup", endDrag);
    document.addEventListener("pointercancel", endDrag);
  };
  grip.addEventListener("pointerdown", (e) => { if (overlay()) startDrag(e, "overlay"); });
  el.addEventListener("pointerdown", (e) => { if (cfg.pos === "float" && !e.target.closest("button")) startDrag(e, "float"); });
  function onMove(e) {
    if (!drag) return;
    const dx = e.clientX - drag.sx, dy = e.clientY - drag.sy;
    if (!drag.moved && Math.hypot(dx, dy) < MOVED) return;
    drag.moved = true;
    const lim = drag.how === "float" ? [innerWidth, innerHeight] : [body.clientWidth, body.clientHeight];
    const x = Math.min(Math.max(0, drag.ox + dx), Math.max(0, lim[0] - el.offsetWidth)), y = Math.min(Math.max(0, drag.oy + dy), Math.max(0, lim[1] - el.offsetHeight));
    el.style.left = x + "px"; el.style.top = y + "px";
    if (drag.how === "overlay" && cfg.pos !== "free") { cfg.pos = "free"; el.dataset.pos = "free"; }   // 끌면 '끌어 놓은 자리'(원본 `_clock_place`)
  }
  async function endDrag() {
    document.removeEventListener("pointermove", onMove); document.removeEventListener("pointerup", endDrag); document.removeEventListener("pointercancel", endDrag);
    const d = drag; drag = null;
    if (!d || !d.moved) return;
    const x = parseFloat(el.style.left) || 0, y = parseFloat(el.style.top) || 0;
    try {
      if (d.how === "float") cfg.float = { ...cfg.float, x: Math.round(x), y: Math.round(y) };
      else {
        cfg.xy = await rpc("clock_frac", { px: [x, y], box: [body.clientWidth, body.clientHeight], clock: [el.offsetWidth, el.offsetHeight] });
        cfg.pos = "free"; placed = "";
      }
    } catch (e) { console.error(e); }
    await persist();
    layout();
  }

  // ───── 바꾸기 ─────
  async function setPos(pos, xy = null) {
    let r;
    try { r = await rpc("clock_set_pos", { pos, cur_xy: cfg.xy, xy }); } catch (e) { say(String(e), "warn"); return cfg.pos; }
    const old = cfg.pos;
    cfg.pos = r.pos; cfg.xy = r.xy; shown = cfg.scale; last = "";
    mount();
    if (cfg.pos === "desktop") await deskOn(true);   // 바탕화면 시계 창이 맡는다(원본 `apply_clock_pos` → `_desk_on(True)`)
    await persist();
    if (old === "desktop" && cfg.pos !== "desktop") await deskOn(false);   // 탭에서 끄면 바탕화면 시계도 닫힘
    if (cfg.pos !== "desktop") await tick(true);
    say(`시계 자리: ${r.label}`);
    return cfg.pos;
  }

  /** 바탕화면 시계 켜기·끄기 — 지금과 다를 때만 이 탭 시계의 모양·크기 이름을 이어 준다(원본 `TodoTab._desk_on` todo.py:1147–1155, 배율 scale 은 건드리지 않는다) */
  async function deskOn(on) {
    try { await invoke("float_clock_set_on", { on, mode: cfg.mode, size: cfg.size }); } catch (e) { floatFail(`바탕화면 시계를 ${on ? "띄우지" : "끄지"} 못했습니다`, e); }
  }

  async function setScale(args) {
    let r;
    try { r = await rpc("clock_scale", { cur: cfg.scale, ...args }); } catch (e) { say(String(e), "error"); return; }
    cfg.scale = r.scale; cfg.size = r.size; cfg.scale_label = r.label; shown = r.scale; last = "";
    paint();   // 바탕화면 자리는 tick 이 바로 돌아가니 [NN%] 글자를 여기서 바꾼다
    await persist();
    await tick(true);
  }
  const stepScale = (delta) => setScale({ delta });

  async function setMode(mode) {
    cfg.mode = mode; last = "";
    await persist();
    paint();
    await tick(true);
  }

  async function setLocked(on) {
    cfg.locked = !!on; drag = null;
    el.classList.toggle("locked", cfg.locked);
    paint();
    await persist();
    say(`시계 위치 고정: ${cfg.locked ? "켬" : "끔"}`);
  }

  async function setControlsHidden(hidden) {
    cfg.controls_hidden = !!hidden;
    paint();
    await persist();
    layout();
  }

  async function setFloatBg(bg) {
    cfg.float = { ...cfg.float, bg: bg === "clear" ? "clear" : "solid" };
    el.classList.toggle("clear", cfg.pos === "float" && cfg.float.bg === "clear");
    await persist();
  }

  /** 모양 값 하나(표시 항목·글꼴·눈금·바늘) — 설정 `clock.style` 에 저장해 모든 시계가 따른다 */
  async function setStyle(values) {
    try { await rpc("clock_style_set", { values }); } catch (e) { say(`시계 모양을 저장하지 못했습니다 — ${e}`, "error"); return; }
    nextAt = 0; last = "";
    await tick(true);
  }

  // ───── 메뉴 ─────
  async function choose(id) {
    const st = view?.style || {};
    if (id.startsWith("mode_")) return setMode(id.slice(5));
    if (id.startsWith("pos_")) return setPos(id.slice(4));
    if (id === "float_bg") return setFloatBg(cfg.float.bg === "clear" ? "solid" : "clear");
    if (id === "lock") return setLocked(!cfg.locked);
    if (id === "bigger") return stepScale(1);
    if (id === "smaller") return stepScale(-1);
    if (id === "scale_100") return setScale({ scale: 1 });
    if (id.startsWith("size_")) return setScale({ size: id.slice(5) });
    if (id.startsWith("show_")) { const key = id.slice(5); return setStyle({ [key]: !st[key] }); }
    if (id === "bold") return setStyle({ bold: !st.bold });
    if (id.startsWith("font_")) return setStyle({ font: id.slice(5) });
    if (id.startsWith("ticks_")) return setStyle({ ticks: id.slice(6) });
    if (id.startsWith("hands_")) return setStyle({ hands: id.slice(6) });
    if (id === "settings") return openSettingsWindow("clock").catch((e) => say(`설정 창을 열지 못했습니다 — ${e}`, "error"));
    if (id === "controls") return setControlsHidden(!cfg.controls_hidden);
  }

  /** Rust 가 준 메뉴 나무 → 떠 있는 메뉴. 떠 있는 메뉴는 한 겹이라 하위 메뉴는 같은 자리에 새로 띄우고 [‹ 뒤로] 로 돌아온다. 돌려주는 것 = 이 겹을 띄우는 함수 */
  function level(nodes, at, back, title) {
    const open = () => openMenu(at, [
      ...(back ? [{ text: "‹ 뒤로", onClick: back }, "-"] : []),
      ...(title ? [{ head: title }] : []),
      ...nodes.map((n) => {
        if (n === "-") return "-";
        if (n.head) return { head: n.head };
        if (n.sub) return { text: n.sub, hint: "▸", onClick: level(n.items, at, open, n.sub) };
        return { text: n.text, mark: n.checked, onClick: () => choose(n.id) };
      }),
    ]);
    return open;
  }

  async function menus() {
    if (!view) { try { view = await rpc("clock_view", { mode: cfg.mode, scale: shown, next: false }); } catch (e) { console.error(e); } }   // 바탕화면 자리일 때도 모양 값을 알아야 항목이 맞다
    return rpc("clock_menu", { mode: cfg.mode, scale: cfg.scale, pos: cfg.pos, locked: !!cfg.locked, controls_hidden: !!cfg.controls_hidden, float_bg: cfg.float.bg });
  }
  async function openRight(e) {
    e.preventDefault();
    const at = { x: e.clientX, y: e.clientY };
    let m; try { m = await menus(); } catch (err) { say(String(err), "error"); return; }
    level(m.menu, at, null, "")();
  }
  async function openPosMenu(anchor) {
    let m; try { m = await menus(); } catch (err) { say(String(err), "error"); return; }
    level(m.pos_menu, anchor, null, "")();
  }
  el.addEventListener("contextmenu", (e) => { if (!e.target.closest("button")) openRight(e); else e.preventDefault(); });

  // ───── 시작·정리 ─────
  const ro = new ResizeObserver(() => layout());
  ro.observe(body); ro.observe(head); ro.observe(el);
  const onResize = () => { placed = ""; layout(); };
  addEventListener("resize", onResize);
  const timer = setInterval(() => tick(), TICK_MS);
  mount();
  if (cfg.pos !== "desktop") await tick(true);
  else { if (!el.hidden) paint(); await deskOn(true); }   // 탭을 만들 때 자리가 바탕화면이면 바탕화면 시계를 띄운다(원본 todo.py:1651 `apply_clock_pos(save=False)`)

  return {
    /** 지금 자리(바탕화면 시계 메뉴의 [위치] 가 어느 탭을 고를지 정할 때) */
    pos: () => cfg.pos,
    setPos,
    /** 시계의 폭을 잴 사본(머리에 없으면 null) — ratio = 메뉴 줄에서 좁아 줄여 보이던 것이 탭 줄에서 돌아올 비율 */
    copy() {
      if (el.hidden || el.parentElement !== head) return null;
      const c = el.cloneNode(true); c.classList.remove("wrap");
      return { el: c, ratio: head.classList.contains("line") ? 1 : Math.max(1, cfg.scale / shown) };
    },
    tooTall: () => tooTall,
    /** 껍데기가 설정을 바꿨다(`hub:settings-changed`) — 메모리의 시계 설정을 새 값으로 바꾼다. 안 그러면 다음 [−]·[+]·끌기 저장(`persist`)이 옛 값 전부를 다시 써서 바뀐 값을 덮는다.
     *  바탕화면 시계로 가고 오는 것은 이 PC 에서만 정하는 일이라 따르지 않는다 */
    async reload() {
      let n;
      try { n = await rpc("clock_state", { set: app.set }); } catch { return; }
      if ((cfg.pos === "desktop") !== (n.pos === "desktop")) n.pos = cfg.pos;
      if (JSON.stringify(n) === JSON.stringify(cfg)) return;
      cfg = n; shown = cfg.scale; fitKey = "";
      mount();
    },
    dispose() { disposed = true; clearInterval(timer); document.removeEventListener("pointermove", onMove); document.removeEventListener("pointerup", endDrag); document.removeEventListener("pointercancel", endDrag); ro.disconnect(); removeEventListener("resize", onResize); el.remove(); },
  };
}
