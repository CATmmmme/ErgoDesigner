// 꾸미는 홈의 살아 있는 블록(사용자 2026-10-25): ```home-recent·home-favorites·home-today·home-changed·home-pages 를 그린다.
// 편집기 위젯(livepreview.js → blockHost.renderHomeBlock)과 읽기 화면(markdown.js 자리 → mountHomeSlots) 둘 다 이 함수 하나로.
// 홈 노트만이 아니라 모든 노트·양옆 배치·끼운 노트에서 그린다(사용자 2026-10-25 "홈블록은 다른노트에서도 쓰자").
// 글은 textContent 로만 넣는다(카드·목록은 views.js 공용). 표지 색 고르기 칸도 여기.
import { h } from "../ui.js";
import { pagesHost } from "./host.js";
import { todayName } from "./core.js";
import { parseHomeSpec, homeItems, HOME_TITLES, COVER_COLORS } from "./homespec.js";
import { greeting, homeActions, homeCard, homeListRow } from "./views.js";
import { popover, closePopover } from "../blocks/emoji.js";

const EMPTY = {
  recent: "아직 연 페이지가 없어요. 페이지를 열면 여기에 카드로 모여요.",
  favorites: "즐겨찾기가 없어요. 페이지 ⋮ 메뉴나 나무의 ⋯ 에서 넣어요.",
  changed: "바뀐 페이지가 없어요.",
  pages: "이 폴더에 페이지가 없어요.",
};

/** 블록이 쓸 앱 자료(pagesHost) — 시험에서는 바꿔 끼울 수 있게 함수로 */
function source(H) {
  return {
    recent: () => H.recent(),
    favorites: () => H.favorites(),
    files: () => H.files(),
    mtime: (p) => (H.mtime ? H.mtime(p) : 0),
    hasFile: (p) => H.hasFile(p),
    isHidden: (p) => !!(H.isHidden && H.isHidden(p)),
    hiddenTop: (p) => !!(H.hidden && H.hidden(p)),
    todayPath: () => (H.todayPath ? H.todayPath() : null),
  };
}

/** box 안을 홈 블록으로 채운다. 돌려줌: 보인 경로 수 */
export function renderHomeBlock(box, lang, src) {
  const H = pagesHost();
  const spec = parseHomeSpec(lang, src);
  box.replaceChildren();
  box.classList.add("home-block", "home-block-" + (spec.kind || "bad"));
  box.dataset.homeKind = spec.kind || "";
  if (!spec.kind) { box.append(h("div", { class: "home-empty", text: spec.errors[0] })); return 0; }
  const items = homeItems(spec, source(H));
  if (spec.kind === "today") {
    const now = new Date();
    if (spec.greet) box.append(h("div", { class: "home-greet", role: "heading", "aria-level": "1", text: greeting(now) }));
    box.append(homeActions(now));
    if (items.length) { const g = h("div", { class: "home-cards" }); g.append(homeCard(items[0])); box.append(g); }
    else box.append(h("div", { class: "home-empty home-today-empty", text: `오늘(${todayName(now)}) 노트가 아직 없어요. '오늘 페이지'를 누르면 만들어요.` }));
  } else if (!items.length) box.append(h("div", { class: "home-empty", text: spec.kind === "pages" && spec.folder ? `'${spec.folder}' 폴더에 페이지가 없어요.` : EMPTY[spec.kind] }));
  else if (spec.view === "cards") {
    const grid = h("div", { class: "home-cards" + (spec.cols ? " home-cols-" + spec.cols : ""), "aria-label": HOME_TITLES[spec.kind] });
    for (const p of items) grid.append(homeCard(p));
    box.append(grid);
  } else {
    const list = h("div", { class: "home-favs", "aria-label": HOME_TITLES[spec.kind] });
    for (const p of items) list.append(homeListRow(p));
    box.append(list);
  }
  if (spec.errors.length) box.append(h("div", { class: "home-block-warn", text: "설정 확인: " + spec.errors.join(" · ") }));
  return items.length;
}

/** 읽기 화면: renderMarkdown 이 낸 home 자리를 그린다(자리 nonce 가 맞는 것만 — 노트 글로 흉내 못 냄) */
export function mountHomeSlots(root, result) {
  if (!result || !result.nonce || !result.home || !result.home.length) return 0;
  let n = 0;
  for (const slot of root.querySelectorAll(`.widget-slot[data-widget="home"][data-slot^="${result.nonce}:"]`)) {
    const k = Number(slot.dataset.slot.slice(result.nonce.length + 1));
    const it = result.home[k];
    if (!it) continue;
    try { renderHomeBlock(slot, it.lang, it.source); n++; } catch { /* 앱이 아직 안 이어짐: 원문 코드 그대로 */ }
  }
  return n;
}

/** 표지 색 고르기 칸(9색 + 없애기 + 그림 고르기). onPick(색 이름 | null) */
export function openCoverPalette(x, y, { current = null, onPick, onImage = null } = {}) {
  const pick = (c) => { closePopover(); onPick(c); };
  const grid = h("div", { class: "cover-swatches", role: "group", "aria-label": "표지 색" },
    ...COVER_COLORS.map((c) => h("button", {
      type: "button", class: `cover-swatch cover-color cover-${c.id}` + (current === c.id ? " on" : ""),
      title: "표지 " + c.ko, "aria-label": "표지 " + c.ko, "aria-pressed": String(current === c.id), data: { color: c.id }, on: { click: () => pick(c.id) },
    })));
  const foot = h("div", { class: "cover-pop-foot" });
  if (onImage) foot.append(h("button", { type: "button", class: "ghost-btn cover-pick-image", text: "그림 고르기…", on: { click: () => { closePopover(); onImage(); } } }));
  if (current) foot.append(h("button", { type: "button", class: "ghost-btn cover-remove", text: "표지 없애기", on: { click: () => pick(null) } }));
  const box = h("div", { class: "cover-pop" }, h("div", { class: "nb-pop-head", text: "표지 색" }), grid, foot.childNodes.length ? foot : null);
  const pop = popover(x, y, box, { className: "cover-pop-wrap" });
  pop.querySelector(".cover-swatch.on, .cover-swatch")?.focus();
  return pop;
}
