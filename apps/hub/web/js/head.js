// 머리 줄(탭 안에서는 걷고 탭 줄 끝 [⋯] 가 대신한다, R0746 나4) — 제목 · 버전 · 글자 크기 · 도구 모음 · 화면 분할 · 전체화면 · 설정 · 플로팅 · 창 단추.
// 창 틀이 없는 창이라 이 줄이 제목 줄이다: 빈 곳을 끌면 창이 움직이고 두 번 누르면 최대화(허브 자체 끌기 windrag.js, data-drag). 좁아지면 덜 중요한 단추부터 [⋯] 메뉴로 접는다.
import { h, icon, ICON } from "./dom.js";
import { act, appWindow, invoke } from "./api.js";
import { S } from "./state.js";
import { say } from "./status.js";
import { openMenu } from "./menu.js";
import { aboutBox } from "./dialog.js";
import { toggleToolbox, choose as chooseTool } from "./toolbox.js";
import { openSettings } from "./settings.js";
import { openFloatMenu } from "./float/menu.js";
import { DRAG } from "./windrag.js";
import { embedded } from "./host.js";

const FONT_STEPS = [0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6];
const VERSION_NAME = "프로그램 정보";   // 접힘 목록에서 버전 단추를 알아보는 이름
let head, splitBtn, fullBtn, over, wc, maxBtn, collapsible, folded = [];

function applyFont(scale) {
  S.info.font_scale = scale;
  document.documentElement.style.setProperty("--k", String(scale));
  requestAnimationFrame(fit);
}

function fontMenu(anchor) {
  openMenu(anchor, [{ head: "글자 크기" }, ...FONT_STEPS.map((v) => ({
    text: `${Math.round(v * 100)}%`, hint: v === 1 ? "기본" : "", mark: Math.abs(v - S.info.font_scale) < 0.01,
    onClick: () => { applyFont(v); invoke("ui_set", { key: "font_scale", value: v }).catch((e) => say("글자 크기를 저장하지 못했습니다 — " + e, "error")); },
  }))]);
}

function floatMenu(anchor) {
  openFloatMenu(anchor);   // 떠 있는 창(W8) — web/js/float/menu.js
}

function versionBox() {
  const i = S.info;
  const from = { saved: "저장된 화면 구성을 이어받음", upgraded: "이전 판의 탭 구성을 옮겨 받음", new: "새로 시작" }[i.ws_from] || "";
  return aboutBox(`${i.title} ${i.version}`, [`Rust 이전판 — 파이썬 판과 같은 자료 형식을 읽고 씁니다.`, `종류: ${i.portable ? "시연판(자료는 exe 옆 ErgoHub_data 에만 둡니다)" : "설치판(자료는 사용자 설정 폴더)"}`, `화면 구성: ${from}`].join("\n"));
}

/** 전체화면 켜기/끄기 — 머리 줄 단추·설정 [창·알림]·F11 이 모두 이것을 부른다. 안내 글은 원본 `toggle_fullscreen` 그대로 */
async function toggleFullscreen() {
  if (embedded) { say("전체화면은 ErgoDesigner 창에서 바꾸세요 — 허브 탭은 창 틀이 없습니다", "warn"); return; }
  const w = appWindow();
  try {
    const on = !(await w.isFullscreen());
    await w.setFullscreen(on);
    syncWindow();
    say(on ? "전체화면 — F11 로 끝내기" : "전체화면을 끝냈습니다");
  } catch (e) { say("전체화면을 바꾸지 못했습니다 — " + e, "error"); }
}

/** F11 = 전체화면(원본 `ui/app.py` 의 F11 키 처리기 — 조건 없음: 입력 칸·대화 상자가 떠 있어도 같다). 꾹 눌러 반복되는 키는 한 번만 친다. 시작 때 한 번 건다 */
export function installFullscreenKey() {
  document.addEventListener("keydown", (e) => {
    if (e.key !== "F11") return;
    e.preventDefault();
    if (!e.repeat) toggleFullscreen();
  });
}

/** 최대화·전체화면 상태 → 화면 표식(둥근 틀 해제·단추 모양) */
export async function syncWindow() {
  if (S.info.mobile || embedded) return;   // 안드로이드: 창 하나가 화면 전체 · 탭 안: 창 틀은 껍데기 — 최대화·전체화면 표식이 없다
  const w = appWindow();
  let max = false, full = false;
  try { [max, full] = await Promise.all([w.isMaximized(), w.isFullscreen()]); } catch { /* 모르면 보통 창 */ }
  document.documentElement.toggleAttribute("data-maximized", max || full);
  document.documentElement.toggleAttribute("data-fullscreen", full);   // 전체화면 중에는 끌기·두 번 누르기 최대화를 막는다(windrag.js)
  maxBtn.title = max ? "이전 크기로" : "최대화";
  fullBtn.classList.toggle("on", full);
}

/** 좁은 폭: 접을 수 있는 단추를 차례로 [⋯] 메뉴로 보낸다(다 보이면 [⋯] 없음) */
function fit() {
  if (!head) return;
  collapsible.forEach((c) => { c.el.hidden = false; });
  over.hidden = true;
  folded = [];
  // 안드로이드는 창 단추(wc)가 없다 — 머리 줄 안쪽이 넘치는지로 본다(데스크톱은 그대로 창 단추의 오른쪽 끝)
  const tooWide = wc ? () => wc.getBoundingClientRect().right > head.getBoundingClientRect().right - 7 : () => head.scrollWidth > head.clientWidth;
  for (const c of collapsible) {
    if (!tooWide()) break;
    c.el.hidden = true;
    over.hidden = false;
    folded.push(c);
  }
  // 앞의 것이 접힌 뒤 뒤의 것이 자리를 더 만들어 줬을 수 있다 — 접은 것을 우선순위대로 다시 펴 보고 넘치면 도로 접는다
  for (const c of [...folded]) {
    c.el.hidden = false;
    if (tooWide()) c.el.hidden = true;
    else folded.splice(folded.indexOf(c), 1);
  }
  over.hidden = folded.length === 0;
}

export function buildHead() {
  const i = S.info;
  const ver = h("button", { type: "button", class: "btn ghost sm", text: `v${i.version}`, title: "프로그램 정보", onclick: versionBox });
  const font = h("button", { type: "button", class: "btn ghost", text: "글자 크기 ▾", onclick: (e) => fontMenu(font.hidden ? over : e.currentTarget) });
  const tb = h("button", { type: "button", class: "btn", text: "도구 모음", "data-opener": "", onclick: (e) => toggleToolbox(e.currentTarget) });
  splitBtn = h("button", { type: "button", class: "btn", text: "화면 분할", title: "탭을 왼쪽·오른쪽 두 칸으로 나누기", onclick: () => act("ws_set_split", { on: !S.view.ws.split.on }) });
  fullBtn = h("button", { type: "button", class: "btn ghost", text: "전체화면", onclick: toggleFullscreen });
  const settings = h("button", { type: "button", class: "btn ghost", text: "설정…", onclick: openSettings });
  const flo = h("button", { type: "button", class: "btn ghost", text: "플로팅 ▾", onclick: (e) => floatMenu(flo.hidden ? over : e.currentTarget) });
  over = h("button", { type: "button", class: "btn ghost sq", text: "⋯", title: "더 보기", "aria-label": "더 보기", hidden: "",
    onclick: (e) => openMenu(e.currentTarget, folded.map((c) => ({ text: c.name, onClick: () => c.run(over) })), { right: true }) });
  collapsible = [
    { el: ver, name: VERSION_NAME, run: versionBox },
    { el: flo, name: "플로팅", run: floatMenu },
    { el: fullBtn, name: "전체화면", run: toggleFullscreen },
    { el: font, name: "글자 크기", run: fontMenu },
    { el: settings, name: "설정…", run: openSettings },
  ];
  const win = embedded ? null : appWindow();   // 탭 안에는 창 단추가 없다(아래 embedded 갈래)
  const toggleMax = () => win.toggleMaximize().then(syncWindow).catch(() => {}); // 이벤트(onResized)가 늦거나 없어도 단추 모양이 바로 따라오게
  maxBtn = h("button", { type: "button", class: "wc-max", "aria-label": "최대화", onclick: toggleMax }, icon(ICON.max));
  const restoreIc = h("button", { type: "button", class: "wc-restore", "aria-label": "이전 크기로", onclick: toggleMax }, icon(ICON.restore));
  wc = h("span", { class: "wc keep", role: "group", "aria-label": "창 단추" },
    h("button", { type: "button", class: "wc-min", title: "최소화", "aria-label": "최소화", onclick: () => win.minimize().catch(() => {}) }, icon(ICON.min)),
    maxBtn, restoreIc,
    h("button", { type: "button", class: "wc-close", title: "닫기", "aria-label": "닫기", onclick: () => win.close().catch(() => {}) }, icon(ICON.close)));
  // 최대화 단추는 상태에 따라 둘 중 하나만 보인다(loop.css) — 이름표도 맞춘다
  maxBtn.title = "최대화";
  restoreIc.title = "이전 크기로";

  if (i.mobile) {
    // 폰·탭(R0688): 제목 · 버전 · 글자 크기 · 설정 — 도구 모음·화면 분할·전체화면·플로팅·창 단추는 만들지 않는다(창 하나 · 할 일 도구 하나 · 런처 없음)
    collapsible = [{ el: ver, name: VERSION_NAME, run: versionBox }, { el: font, name: "글자 크기", run: fontMenu }, { el: settings, name: "설정…", run: openSettings }];
    wc = null;
    head = h("header", { class: "head" }, h("h1", { text: i.title }), h("span", { class: "grow keep" }), ver, font, settings, over);
    new ResizeObserver(fit).observe(head);
    return head;
  }
  if (embedded) {
    // ErgoDesigner 의 허브 탭(R0746 나4): 머리 줄을 걷었다 — 글자 크기·도구 모음·화면 분할·설정은 칸 탭 줄 끝의 [⋯](`moreButton`)로 간다.
    // 창 틀(끌기·최소화·최대화·닫기·전체화면)은 껍데기가 맡고, 떠 있는 창(플로팅)은 단독판 몫이라 만들지 않는다. 제목·버전 단추도 없다(R0746 가1).
    collapsible = [];
    wc = null;
    return null;
  }
  head = h("header", { class: "head", ...DRAG },
    h("h1", { text: i.title, ...DRAG }), ver, h("span", { class: "sep" }), font, h("span", { class: "sep" }), tb, splitBtn,
    h("span", { class: "sep" }), fullBtn, settings, flo,
    h("span", { class: "grow keep", ...DRAG }), over, wc);
  new ResizeObserver(fit).observe(head);
  Promise.resolve(win.onResized(() => syncWindow())).catch(() => {});
  return head;
}

// 껍데기 명령 팔레트(R0746 나3): 도구 열기·화면 분할·설정을 명령으로 알린다. 이름표(id): `tool:<키>`·`split`·`settings`.
window.__ergoCommands = () => !S.ready || !S.info?.tools ? [] : [
  ...S.info.tools.map((t) => ({ id: "tool:" + t.key, title: `${t.name} 열기` })),
  { id: "split", title: "화면 분할 켜기·끄기" },
  { id: "settings", title: "설정…" },
];
window.__ergoRun = (id) => {
  if (!S.ready) return;
  if (id.startsWith("tool:")) chooseTool(id.slice(5));
  else if (id === "split") act("ws_set_split", { on: !S.view.ws.split.on });
  else if (id === "settings") openSettings();
};

/** 작업 공간이 바뀌었을 때 — 화면 분할 단추 표시 */
export function syncHead() {
  if (!splitBtn) return;   // 안드로이드 머리 줄에는 화면 분할 단추가 없다
  splitBtn.classList.toggle("on", S.view.ws.split.on);
}

export { toggleFullscreen }; // W9 설정 창의 [창·알림] 쪽이 같은 동작을 부른다

/** 탭 줄 끝 [⋯] 메뉴에 더해진 항목 — 머리 줄이 없는 탭 안(embedded)에서 `addHeadButton` 이 여기에 쌓는다 */
const extraItems = [];

/** 머리 줄 맨 오른쪽(빈 자리 바로 뒤)에 단추 하나를 더한다 — 좁아지면 [⋯] 메뉴로 접힌다(W9 [개선 요청 쓰기]). 탭 안에는 머리 줄이 없어 탭 줄 [⋯] 메뉴 항목이 된다 */
export function addHeadButton(el, name, run) {
  if (embedded) { extraItems.push({ text: name, onClick: run }); return; }
  head.querySelector(".grow").after(el);
  collapsible.splice(1, 0, { el, name, run });   // 버전 단추 다음 — 원본 우선순위(설정보다 먼저 접힘)
  requestAnimationFrame(fit);
}

/** 탭 줄 끝의 [⋯] — 머리 줄에 있던 글자 크기·도구 모음·화면 분할·설정을 한 메뉴로(R0746 나4). 칸마다 하나씩 만들고 분할 여부에 따라 CSS 가 하나만 보인다 */
export function moreButton() {
  const b = h("button", { type: "button", class: "btn ghost sm sq tabbar-more", text: "⋯", title: "더 보기 — 도구 모음·화면 분할·글자 크기·설정", "aria-label": "더 보기" });
  b.addEventListener("click", () => {
    const later = (fn) => () => setTimeout(fn, 0);   // 메뉴가 닫힌 뒤에 다음 메뉴·창을 연다
    openMenu(b, [
      { text: "도구 모음", hint: "+", onClick: later(() => toggleToolbox(b)) },
      { text: "화면 분할", mark: !!S.view?.ws?.split?.on, onClick: () => act("ws_set_split", { on: !S.view.ws.split.on }) },
      { text: "글자 크기 ▸", onClick: later(() => fontMenu(b)) },
      { text: "설정…", onClick: later(openSettings) },
      ...(extraItems.length ? ["-", ...extraItems.map((x) => ({ ...x, onClick: later(x.onClick) }))] : []),
    ], { right: true });
  });
  return b;
}

/** 버전 단추의 눌림·툴팁을 바꾼다(W9 업데이트 내역 창). 새 단추로 갈아 끼워 옛 눌림 처리를 없앤다 */
export function rebindVersion(run, tip) {
  const i = collapsible.findIndex((c) => c.name === VERSION_NAME);   // 이름으로 찾는다 — 탭 안(embedded)에는 버전 단추가 없어 맨 앞 칸이 글자 크기다(R0746)
  if (i < 0) return;
  const old = collapsible[i], el = old.el.cloneNode(true);
  el.title = tip;
  el.addEventListener("click", run);
  old.el.replaceWith(el);
  collapsible[i] = { el, name: old.name, run };
  requestAnimationFrame(fit);
}
