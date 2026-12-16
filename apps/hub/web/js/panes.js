// 작업 영역 — 왼쪽·오른쪽 두 칸과 그 사이 경계. 각 칸은 탭 줄 + 도구 본체 자리. 도구 본체는 한 번 세우면 탭을 바꿔도 지우지 않고 숨기기만 한다(입력·상태 유지) —
// 닫을 때만 dispose 를 부르고 없앤다. 분할 비율은 경계를 끌어 바꾸고 놓을 때 저장한다(ws_set_ratio).
// 칸이 얼마까지 좁아지는지는 비율이 아니라 칸의 최소 폭(px)이 정한다(R0705): 끌 때는 `paneMinRatio`, 그릴 때는 loop.css 의 clamp 가 같은 폭으로 다듬는다.
import { h } from "./dom.js";
import { act } from "./api.js";
import { DRAG } from "./windrag.js";
import { S } from "./state.js";
import { makeTabs } from "./tabs.js";
import { layoutMenu } from "./layouts.js";
import { openToolbox, closeToolbox, toolboxOpen } from "./toolbox.js";
import { buildTool } from "./tools/index.js";
import { makeCtx, showStatusOf } from "./tools/ctx.js";
import { watchTab } from "./autosave.js";
import { moreButton } from "./head.js";
import { embedded } from "./host.js";

const SIDES = ["left", "right"];
// 저장 비율의 바깥 한계는 Rust `workspace.rs` TAB_SPLIT_MIN·MAX 와 같다(0.05~0.95). 칸의 최소 폭 112px(--k 배율 반영)은 theme.css `--pane-min` 과 같은 값 —
// 근거: 바로가기 '아이콘' 보기 한 칸(타일 40 × k) + 도구 본체 좌우 여백 32 + 칸 테두리 2 = 74·k, 칸 머리 줄(▦ 단추 + 탭 줄 + [+] + 좌우 여백 24)이 겹치지 않는 폭 ≈ 112·k.
const RATIO_MIN = 0.05, RATIO_MAX = 0.95;
export const PANE_MIN = 112;

/** 끌 때의 비율 범위 [lo, hi] — 좁은 쪽이 최소 폭(px)보다 작아지지 않게. 쓸 수 있는 폭(avail = 칸 둘의 폭 합)이 최소 폭의 둘보다 작으면 가운데로 */
export function paneRatioRange(avail, k) {
  const m = (PANE_MIN * k) / avail;
  if (!(m > 0) || m >= 0.5) return [0.5, 0.5];
  return [Math.max(RATIO_MIN, m), Math.min(RATIO_MAX, 1 - m)];
}

// 좁은 칸 표지 기준(CSS 기준 px, 글자 배율 k 를 곱해 쓴다) — loop.css 머리 주석. 560 = 도구 일곱이 굴림 없이 들어가는 가장 넓은 폭 근처(시험 pane_min_check 의 폭 훑기로 잰 값), 240 = 칸 머리를 줄이는 폭
export const NARROW_SCROLL = 560, NARROW_TIGHT = 240;
const kOf = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--k")) || 1;

const hosts = new Map();   // 인스턴스 id → { el, ctx, inst: Promise<{dispose?}> }
let frontId = null;        // 지금 앞(포커스 칸의 활성 탭)
let root, gutter;
const side = {};           // { left: { pane, tabs, stage, empty, sync }, … }

/** 칸 폭에 따라 data-narrow·data-tight 표지를 단다(글자 배율이 바뀌어도 다시 단다 — 아래 buildPanes) */
function markNarrow(pane) {
  if (document.documentElement.hasAttribute("data-mobile")) return;   // 폰 화면은 mobile.css 가 맡는다 — 바꾸지 않는다
  const w = pane.getBoundingClientRect().width, k = kOf();
  pane.toggleAttribute("data-narrow", w <= NARROW_SCROLL * k);
  pane.toggleAttribute("data-tight", w <= NARROW_TIGHT * k);
}

function buildSide(name) {
  const tabsEl = h("div", { class: "tabs", role: "tablist" });
  const plus = h("button", { type: "button", class: "btn ghost sm sq", "data-opener": "", title: "도구 모음 — 도구를 이 칸에 열기", "aria-label": "도구 모음", text: "+" });
  const bar = h("div", { class: "tabbar", ...DRAG },
    name === "left" ? h("button", { type: "button", class: "btn ghost sm", "aria-label": "화면 구성", title: "화면 구성 — 저장해 둔 탭 배치", onclick: (e) => layoutMenu(e.currentTarget) }, h("span", {}, "▦", h("span", { class: "lbl", text: " 화면" }))) : null,
    tabsEl, plus, h("span", { class: "grow", ...DRAG }), ...(embedded ? [moreButton()] : []));
  const empty = h("div", { class: "pane-empty" }, "열린 도구가 없습니다\n위의 + 를 눌러 도구를 여세요");
  const stage = h("div", { class: "stage" }, empty);
  const pane = h("section", { class: "pane " + name, "data-side": name }, bar, stage);
  plus.addEventListener("click", () => { if (toolboxOpen() && S.toolbox.side === name) closeToolbox(); else openToolbox(plus, name); });
  // 칸 빈 곳을 누르면 그 칸이 '지금 칸'(탭·단추를 누른 것은 그쪽이 알아서)
  pane.addEventListener("pointerdown", (e) => {
    const ws = S.view.ws;
    if (e.target.closest(".tab, .btn")) return;
    if (ws.split.on && ws.focus !== name && ws.active[name]) act("ws_set_active", { id: ws.active[name] });
  }, true);
  new ResizeObserver(() => markNarrow(pane)).observe(pane);
  side[name] = { pane, tabsEl, stage, empty, sync: makeTabs(name, tabsEl) };
  return pane;
}

function ensureHost(id) {
  let hs = hosts.get(id);
  if (hs) return hs;
  const m = S.view.ws.instances[id];
  const tool = S.info.tools.find((t) => t.key === m.tool);
  const el = h("div", { class: "tool-host", "data-id": id, hidden: "" });
  const ctx = makeCtx(id, tool, m.num);
  watchTab(el, id); // 입력이 멎으면 도구 설정을 저장해 둔다(R0714)
  const place = hooks.floated?.(id);   // 이미 새 창에 있는 탭(허브 탭을 다시 읽었다) — 본문을 짓지 않고 자리표시만(본문이 두 곳에 살아 서로 덮어쓰지 않게)
  if (place) {
    ctx.dispose();
    el.append(place);
    hs = { el, ctx, inst: Promise.resolve(null), float: true };
  } else hs = { el, ctx, inst: buildTool(el, ctx) };
  hosts.set(id, hs);
  return hs;
}

function dropGone(live) {
  for (const [id, hs] of hosts) {
    if (live.has(id)) continue;
    hosts.delete(id);
    if (hs.float && hooks.gone) hooks.gone(id);
    hs.el.remove();
    hs.ctx.dispose();   // 종료 훅·정리 함수를 먼저 푼다
    hs.inst.then((i) => { if (i && i.dispose) i.dispose(); });
  }
}

// ---- 새 창(W8, web/js/float/main.js) — 탭을 새 창으로 보내면 본문을 정리하고 자리표시를 두었다가, 새 창이 닫히면 본문을 새로 만든다
export const hooks = { gone: null, floated: null };   // gone(id) — 새 창에 있던 탭이 본 창에서 닫혔을 때 · floated(id) — 그 탭이 이미 새 창에 있으면 자리표시 요소(없으면 null)

/** 본문을 정리하고(저장은 부른 쪽이 먼저) `placeholder` 를 그 자리에 둔다 */
export function releaseHost(id, placeholder) {
  const hs = hosts.get(id);
  if (!hs) return;
  hs.ctx.dispose();
  hs.inst.then((i) => { if (i && i.dispose) i.dispose(); });
  hs.inst = Promise.resolve(null);
  hs.float = true;
  hs.el.replaceChildren(placeholder);
}

/** 새 창이 닫혔다 — 본문을 처음부터 다시 만든다(새 창이 저장한 내용을 다시 읽는다) */
export function rebuildHost(id) {
  const hs = hosts.get(id);
  if (!hs) return;
  const m = S.view.ws.instances[id];
  hs.float = false;
  hs.el.replaceChildren();
  hs.ctx = makeCtx(id, S.info.tools.find((t) => t.key === m.tool), m.num);
  hs.inst = buildTool(hs.el, hs.ctx);
  return hs.inst;   // 도구가 처음 알림을 낸 뒤에 새 창 알림을 띄우려고(W8)
}

/** 그 탭의 도구 인스턴스(없으면 undefined) — 알람 [열기](web/js/float/main.js)가 할 일 관리 탭의 `editTask` 를 부른다 */
export const instanceOf = (id) => hosts.get(id)?.inst;

/** 서버 모양(S.view)대로 탭 줄·본체·분할을 맞춘다 */
export function renderPanes() {
  const ws = S.view.ws;
  root.classList.toggle("split", ws.split.on);
  root.style.setProperty("--ratio", String(ws.split.ratio));
  side.right.pane.hidden = gutter.hidden = !ws.split.on;
  const live = new Set(ws.panes.left.concat(ws.panes.right));
  for (const name of SIDES) {
    const s = side[name];
    s.pane.classList.toggle("focus", ws.focus === name);
    s.sync();
    for (const id of ws.panes[name]) {
      const hs = ensureHost(id);
      if (hs.el.parentNode !== s.stage) s.stage.append(hs.el);
      hs.el.hidden = id !== ws.active[name];
    }
    s.empty.hidden = !!ws.active[name] && ws.panes[name].includes(ws.active[name]);
  }
  dropGone(live);
  const front = ws.active[ws.focus] || null;
  if (front !== frontId) { frontId = front; if (front) showStatusOf(front); }   // 앞에 온 탭이 기억해 둔 알림을 보인다(원본 on_focus)
}

/** 경계 끌기 — 놓을 때 저장. 끄는 동안은 CSS 변수만 바꾸고, 움직임이 몰려도 한 프레임에 한 번만 잰다(rAF 묶음, R0721) */
function dragGutter(e) {
  if (e.button !== 0) return;
  e.preventDefault();
  gutter.classList.add("drag");
  document.body.classList.add("col-resizing");
  let ratio = S.view.ws.split.ratio, x = null, frame = 0;
  const apply = () => {
    frame = 0;
    if (x === null) return;
    const r = root.getBoundingClientRect(), gap = gutter.getBoundingClientRect().width;
    const [lo, hi] = paneRatioRange(r.width - gap, kOf());
    ratio = Math.min(hi, Math.max(lo, (x - r.left - gap / 2) / (r.width - gap)));
    root.style.setProperty("--ratio", ratio.toFixed(3));
  };
  const move = (ev) => { x = ev.clientX; if (!frame) frame = requestAnimationFrame(apply); };
  const up = () => {
    cancelAnimationFrame(frame);
    apply();   // 놓는 자리는 마지막 움직임 그대로 — 한 프레임을 기다리지 않는다
    removeEventListener("pointermove", move);
    removeEventListener("pointerup", up);
    removeEventListener("pointercancel", up);
    gutter.classList.remove("drag");
    document.body.classList.remove("col-resizing");
    act("ws_set_ratio", { ratio });
  };
  // 창 전체에서 듣는다 — 칸 안의 도구 본체 위로 지나가도 끌기가 끊기지 않게(포인터 붙잡기에 기대지 않는다)
  addEventListener("pointermove", move);
  addEventListener("pointerup", up);
  addEventListener("pointercancel", up);
}

export function buildPanes() {
  gutter = h("div", { class: "gutter", role: "separator", "aria-orientation": "vertical", "aria-label": "칸 경계 — 끌어서 비율 조절", hidden: "" });
  gutter.addEventListener("pointerdown", dragGutter);
  root = h("main", { class: "panes" }, buildSide("left"), gutter, buildSide("right"));
  // 글자 배율(--k, 문서 뿌리의 style)이 바뀌면 기준 폭도 같이 움직인다
  new MutationObserver(() => SIDES.forEach((n) => markNarrow(side[n].pane))).observe(document.documentElement, { attributes: true, attributeFilter: ["style"] });
  return root;
}
