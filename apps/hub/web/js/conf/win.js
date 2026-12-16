// 설정 창 틀(원본 SettingsDialog) — 왼쪽 쪽 목록 + 오른쪽 항목, 떠 있는 불투명한 창. 쪽 순서는 원본 그대로: 내보내기·가져오기 · 저장 위치 · 업데이트 · 창·알림 · 시계 · 태그 · 할 일 동기화(R0688).
// 대부분의 쪽은 바꾸는 즉시 저장한다. 저장 단추를 눌러야 하는 값만 있으면 아래 단추가 [취소]·[저장] 으로 바뀌고, 없으면 [닫기] 하나다.
import { h } from "../dom.js";
import { S } from "../state.js";
import { embedded } from "../host.js";
import { btn, modal } from "./kit.js";
import { buildClock } from "./p_clock.js";
import { buildIo } from "./p_io.js";
import { buildLocation } from "./p_location.js";
import { buildSync } from "./p_sync.js";
import { buildTags } from "./p_tags.js";
import { buildUpdate } from "./p_update.js";
import { buildWindow } from "./p_window.js";

export const PAGES = [
  { key: "io", label: "내보내기·가져오기", build: buildIo },
  { key: "location", label: "저장 위치", build: buildLocation },
  { key: "update", label: "업데이트", build: buildUpdate },
  { key: "window", label: "창·알림", build: buildWindow },
  { key: "clock", label: "시계", build: buildClock },
  { key: "tags", label: "태그", build: buildTags },
  { key: "sync", label: "할 일 동기화", build: buildSync }, // R0688 — 맨 뒤에 더한다(앞 여섯의 순서·첫 쪽은 그대로)
];
const DEFAULT_PAGE = "io"; // 원본 첫 쪽 — 딥 테마(R0645)로 [테마] 쪽이 없어졌다

/** 안드로이드(R0688): 쪽은 [화면·색](대표색·테마·라벨 띠 굵기)·[태그]·[할 일 동기화](R0688 동기화 갈래 — 폰이 이 기능의 주 사용처) 셋 — 저장 위치·업데이트·내보내기·시계·알림 영역은 윈도 PC 에서만 뜻이 있다 */
export const MOBILE_PAGES = ["window", "tags", "sync"];
/** 디자이너 탭 안에서 이 창에 남는 쪽 — 한 틀(껍데기 설정 탭 허브 갈래)로 못 옮긴 것: 내보내기·가져오기·저장 위치·태그. 창·알림·시계는 그 틀로 갔다 */
export const EMBEDDED_PAGES = ["io", "location", "tags"];
/** 폰 껍데기(ErgoDesigner 안드로이드, shell/web/phone-ipc-shim.js 가 `__ergo.phone` 표시)에서 빼는 쪽 — 폴더·zip 고르는 창이 폰에 없다(설정 탭 허브 갈래도 같은 줄을 뺀다: phone-settings-rules.js, R0748) */
export const PHONE_HIDDEN = ["io", "location"];
const phoneShell = () => !!(window.__ergo && window.__ergo.phone);
const pagesFor = (mobile) => (embedded ? PAGES.filter((p) => EMBEDDED_PAGES.includes(p.key) && !(phoneShell() && PHONE_HIDDEN.includes(p.key))) /* 동기화는 껍데기 설정 탭의 [동기화]·창·시계는 설정 탭 허브 갈래(R0746 나2 2단계)가 맡는다 */ : mobile ? PAGES.filter((p) => MOBILE_PAGES.includes(p.key)).map((p) => (p.key === "window" ? { ...p, label: "화면·색" } : p)) : PAGES);

let current = null; // 떠 있는 설정 창 { go(key), close() }

/** 설정 창을 연다(이미 떠 있으면 그 쪽으로 옮긴다) — 닫힐 때까지 기다린다 */
export async function openSettingsWindow(page) {
  // 디자이너 안에서 창·시계 쪽을 달라는 옛 부름(시계 [설정]·떠 있는 시계)은 설정 탭 허브 갈래로 돌린다
  if (embedded && (page === "window" || page === "clock") && window.__ergo?.report) { window.__ergo.report("settings_open"); return; }
  if (current) { current.go(page); return; }
  const pages = pagesFor(!!S.info.mobile), firstKey = S.info.mobile ? "window" : pages.some((p) => p.key === DEFAULT_PAGE) ? DEFAULT_PAGE : pages[0].key;
  const m = modal({ title: "설정", cls: "set-win", onEsc: () => finish(false) });
  const built = new Map(); // key → { page, el }
  const nav = h("nav", { class: "set-nav", "aria-label": "설정 쪽" });
  const pane = h("div", { class: "set-pane", role: "region", "aria-label": "설정 항목" });
  m.body.append(nav, pane);
  const items = pages.map((p) => {
    const b = h("button", { type: "button", class: "set-nav-i", text: p.label, onclick: () => go(p.key) });
    nav.append(b);
    return { p, b };
  });
  const pending = () => [...built.values()].some((x) => x.page.dirty && x.page.dirty());
  const foot = () => {
    const dirty = pending();
    m.foot.replaceChildren(...(dirty ? [btn("취소", () => finish(false)), btn("저장", () => finish(true), { pri: true })] : [btn("닫기", () => finish(false), { pri: true })]));
  };
  let key = "";
  let seq = 0;
  async function go(k) {
    const target = pages.find((p) => p.key === k) || pages.find((p) => p.key === firstKey);
    key = target.key;
    const mine = ++seq;
    for (const it of items) it.b.setAttribute("aria-current", it.p.key === key ? "page" : "false");
    let entry = built.get(key);
    // 쪽을 다시 열 때는 새로 읽는다(다른 곳에서 바뀐 값이 반영되게) — 저장하지 않은 값이 있는 쪽만 그대로 둔다
    if (entry && !(entry.page.dirty && entry.page.dirty())) { if (entry.page.destroy) entry.page.destroy(); built.delete(key); entry = null; }
    if (!entry) {
      pane.replaceChildren(h("div", { class: "set-what", text: "불러오는 중…" }));
      let page;
      try { page = await target.build(); } catch (e) { page = { el: h("div", { class: "set-warn", text: `이 쪽을 불러오지 못했습니다 — ${e}` }) }; }
      entry = { page };
      built.set(key, entry);
      if (page.el) page.el.addEventListener("input", foot);
      if (page.el) page.el.addEventListener("click", () => setTimeout(foot, 0));
    }
    if (mine !== seq) return; // 그 사이 다른 쪽을 골랐다
    pane.replaceChildren(entry.page.el);
    pane.scrollTop = 0;
    foot();
  }
  function finish(save) {
    for (const { page } of built.values()) {
      if (save) { if (page.save && page.dirty && page.dirty()) page.save(); } else if (page.revert && page.dirty && page.dirty()) page.revert();
      if (page.destroy) page.destroy();
    }
    current = null;
    m.close(save);
  }
  current = { go, close: () => finish(false) };
  await go(page);
  const first = items.find((it) => it.p.key === key);
  if (first) first.b.focus();
  await m.done;
}
