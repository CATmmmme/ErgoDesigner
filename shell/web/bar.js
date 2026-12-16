// 탭 줄 + 제목 줄: 탭 목록은 껍데기(tabs.json)에서 받고, 누르면 껍데기에 탭 바꾸기를 부탁한다.
// 창 끌기·두 번 누르기 최대화는 허브 windrag.js 와 같은 규칙(Tauri data-tauri-drag-region 은 쓰지 않는다 — tao 의 끌기 표시가 남으면 끌기가 죽는다, 허브 R0664):
// 왼쪽 단추 · 표식(data-drag)을 단 그 요소를 직접 눌렀을 때만, 첫 누름 = 끌기·두 번째 누름 = 최대화↔이전 크기. 전체화면 중에는 껍데기(Rust)가 무시한다.
// 탭을 누르면 선택 표시는 그 순간 바꾼다(껍데기 답을 기다리지 않는다 — R0721). 탭 바꿈 자체에는 전이를 넣지 않는다.
//  · 답이 늦거나 순서가 뒤섞여도 마지막으로 누른 탭이 이긴다: 누른 것의 답이 올 때까지 껍데기가 알리는 다른 탭(`__barActive`)은 칠하지 않고 `confirmed` 에만 적는다.
//  · 마지막 누름이 실패하면 껍데기가 마지막으로 알린 탭으로 되돌리고 오류 알림(공용 토스트)을 띄운다.
//  · 탭을 처음 여는 동안(껍데기가 `__barLoading` 으로 알린다) 1초가 넘으면 그 탭 단추에 불러오는 표시를 단다 — 1초 미만은 표시 없음.
import { toast } from "./ui/toast.js";
const box = document.getElementById("tabs");
const statusBtn = document.getElementById("status"); // 상태 점(R0746 가10)
const tools = document.getElementById("tools"); // tabs.json 의 `tool` 탭 — 오른쪽 순서 찾기(여기) · 상태 점 · 설정 톱니(아래 toolsEnd) · 창 단추, 아이콘만(R0746 나1)
const toolsEnd = document.getElementById("tools-end");
// 알림(toast)이 오른쪽 모음(찾기·상태·설정·창 단추)을 덮지 않게 — 그 모음 왼쪽 가장자리에 맞춘다(R0746 결함 찾기 15, 원래 있던 결함)
function placeToast() {
  const left = tools.getBoundingClientRect().left;
  document.documentElement.style.setProperty("--bar-right", `${Math.max(16, Math.round(innerWidth - left + 8))}px`);
}
if (typeof ResizeObserver === "function") { const ro = new ResizeObserver(placeToast); ro.observe(document.getElementById("bar")); ro.observe(tools); ro.observe(toolsEnd); }
const buttons = () => [...box.children, ...tools.children, ...toolsEnd.children];
const invoke = (cmd, args) => window.__ergo.invoke(cmd, args);
const LOAD_SHOW_MS = 1000; // 이보다 오래 걸릴 때만 불러오는 표시
const LOAD_MAX_MS = 20000; // 준비 신호가 영영 없으면(원격 화면 등) 이때 표시를 거둔다 — 페이지 시작 스크립트의 READY_MAX_MS 와 같다

let confirmed = null; // 껍데기가 알려 준 보이는 탭
let latest = null; // 마지막으로 누른 탭
let inflight = 0; // 답을 기다리는 누름 수
let press = 0; // 누름 번호 — 늦은 답을 가른다
const loading = new Map(); // 탭 id → {show, stop, spin}

let off = new Set(); // 꺼 둔 탭(설정 [화면·창]) — 링크·파일로 열어 보고 있는 동안만 단추가 나온다
const paint = (id) => {
  for (const b of buttons()) {
    b.setAttribute("aria-selected", String(b.dataset.tab === id));
    b.hidden = off.has(b.dataset.tab) && b.dataset.tab !== id;
  }
};
/** 껍데기가 꺼 둔 탭 목록을 알린다(`tabs::bar_off`) */
window.__barOff = (ids) => {
  off = new Set(ids);
  paint(inflight ? latest : confirmed);
};
window.__barActive = (id) => {
  confirmed = id;
  if (inflight === 0 || id === latest) paint(id);
};
const tabButton = (id) => buttons().find((b) => b.dataset.tab === id);
/** 껍데기가 탭을 처음 만들 때 켜고(`tabs::open_or_show`) 그 화면이 준비를 알리면(`page_report`) 끈다 */
window.__barLoading = (id, on) => {
  const old = loading.get(id);
  if (old) {
    clearTimeout(old.show);
    clearTimeout(old.stop);
    if (old.spin) old.spin.remove();
    const ob = tabButton(id);
    if (ob) ob.removeAttribute("aria-busy");
    loading.delete(id);
  }
  const b = tabButton(id);
  if (!on || !b) return;
  const t = { show: null, stop: null, spin: null };
  t.show = setTimeout(() => {
    b.setAttribute("aria-busy", "true");
    t.spin = document.createElement("span");
    t.spin.className = "busy";
    t.spin.setAttribute("aria-hidden", "true");
    b.append(t.spin);
  }, LOAD_SHOW_MS);
  t.stop = setTimeout(() => window.__barLoading(id, false), LOAD_MAX_MS);
  loading.set(id, t);
};
/** 도구 탭의 선 아이콘(글자 색을 따른다 — 어둡게·밝게 둘 다). 찾기(돋보기)·설정(톱니) */
function glyph(id) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 20 20");
  svg.setAttribute("class", "tool-glyph");
  svg.setAttribute("aria-hidden", "true");
  if (id === "settings") {
    // 톱니 — Feather `settings`(MIT, feathericons.com, 24×24 선 그림) 그대로. 20 칸 안에서 같은 크기로 보이게 viewBox 만 24
    svg.setAttribute("viewBox", "0 0 24 24");
    svg.classList.add("gear");
    const c = document.createElementNS(ns, "circle");
    c.setAttribute("cx", "12"); c.setAttribute("cy", "12"); c.setAttribute("r", "3");
    const g = document.createElementNS(ns, "path");
    g.setAttribute("d", "M19.4 15a1.65 1.65 0 00.33 1.82l.06.06a2 2 0 010 2.83 2 2 0 01-2.83 0l-.06-.06a1.65 1.65 0 00-1.82-.33 1.65 1.65 0 00-1 1.51V21a2 2 0 01-2 2 2 2 0 01-2-2v-.09A1.65 1.65 0 009 19.4a1.65 1.65 0 00-1.82.33l-.06.06a2 2 0 01-2.83 0 2 2 0 010-2.83l.06-.06a1.65 1.65 0 00.33-1.82 1.65 1.65 0 00-1.51-1H3a2 2 0 01-2-2 2 2 0 012-2h.09A1.65 1.65 0 004.6 9a1.65 1.65 0 00-.33-1.82l-.06-.06a2 2 0 010-2.83 2 2 0 012.83 0l.06.06a1.65 1.65 0 001.82.33H9a1.65 1.65 0 001-1.51V3a2 2 0 012-2 2 2 0 012 2v.09a1.65 1.65 0 001 1.51 1.65 1.65 0 001.82-.33l.06-.06a2 2 0 012.83 0 2 2 0 010 2.83l-.06.06a1.65 1.65 0 00-.33 1.82V9a1.65 1.65 0 001.51 1H21a2 2 0 012 2 2 2 0 01-2 2h-.09a1.65 1.65 0 00-1.51 1z");
    svg.append(c, g);
  } else if (id === "search") {
    const c = document.createElementNS(ns, "circle");
    c.setAttribute("cx", "8.5"); c.setAttribute("cy", "8.5"); c.setAttribute("r", "5.5");
    const l = document.createElementNS(ns, "path");
    l.setAttribute("d", "M12.6 12.6L17 17");
    svg.append(c, l);
  }
  return svg;
}
/** 탭 아이콘 — 그림 파일(icons/*.svg)을 인라인으로 넣어 고리·띠 색을 CSS 변수가 칠한다(bar.css `.ic-<탭 id>`, R0737): 앱 탭은 자기 대표색(색 파일 자기 줄).
 *  `<img>` 로 넣으면 문서의 변수가 안 닿아 고정 색이었다. 같은 문서 안에서 gradient id 가 겹치면 첫 것이 모두 쓰이므로(앱마다 색이 다르다) 탭 id 를 앞에 붙인다. 파일을 받기 전에도 자리(20px)는 잡혀 있다. */
function tabIcon(t) {
  const span = document.createElement("span");
  span.className = `ic ic-${t.id}`;
  span.setAttribute("aria-hidden", "true");
  fetch(t.icon).then((r) => r.text()).then((text) => {
    span.innerHTML = text.replace(/id="([\w-]+)"/g, `id="${t.id}-$1"`).replace(/url\(#([\w-]+)\)/g, `url(#${t.id}-$1)`);
  }).catch(() => span.remove());   // 그림을 못 읽으면 글자만(아이콘 없는 탭과 같다)
  return span;
}
function pick(b) {
  const id = b.dataset.tab;
  const n = ++press;
  latest = id;
  inflight++;
  paint(id);
  invoke("shell_switch_tab", { id }).then(
    () => {
      inflight--;
      confirmed = id;
      if (n === press) paint(id);
    },
    (e) => {
      inflight--;
      window.__barLoading(id, false);
      if (n !== press) return; // 그 뒤에 다른 탭을 눌렀다 — 늦은 실패는 버린다
      paint(confirmed);
      toast(`${b.title} 탭을 열지 못했습니다 — ${String(e)}`, { level: "error", timeout: 6000 });
    },
  );
}
/** 껍데기가 창이 최대화됐는지 알린다 — 단추 모양·이름 */
window.__barMax = (on) => {
  document.documentElement.toggleAttribute("data-maximized", !!on);
  const b = document.getElementById("wc-max");
  b.title = on ? "이전 크기로" : "최대화";
  b.setAttribute("aria-label", b.title);
};
// 최대화로 시작하면 이 웹뷰가 생기기 전이라 껍데기가 아직 못 알렸다 — 시작 스크립트가 넣어 준 처음 상태(`__ergo.max`)로 맞춘다
window.__barMax(window.__ergo.max);

/** 탭에 작은 점(새 판이 있거나 안 알린 업데이트 결과가 있을 때) — 껍데기 `update.rs` 가 부른다 */
window.__barBadge = (id, on) => { for (const b of buttons()) if (b.dataset.tab === id) b.toggleAttribute("data-badge", !!on); };

document.addEventListener("mousedown", (e) => {
  if (e.button !== 0 || (e.detail !== 1 && e.detail !== 2)) return;
  if (!(e.target instanceof Element) || !e.target.hasAttribute("data-drag")) return;
  e.preventDefault();
  e.stopImmediatePropagation();
  invoke(e.detail === 2 ? "win_toggle_max" : "win_drag").catch(() => {});
});
document.getElementById("wc-min").addEventListener("click", () => invoke("win_minimize").catch(() => {}));
document.getElementById("wc-max").addEventListener("click", () => invoke("win_toggle_max").catch(() => {}));
document.getElementById("wc-close").addEventListener("click", () => invoke("win_close").catch(() => {}));

invoke("shell_tabs").then(({ tabs, active, off: ids }) => {
  off = new Set(ids);
  for (const t of tabs) {
    if (t.hidden) continue; // 단축키로만 여는 탭(명령 팔레트) — 막대에 단추가 없다
    const b = document.createElement("button");
    b.setAttribute("role", "tab");
    b.dataset.tab = t.id;
    if (t.icon) b.append(tabIcon(t));
    if (t.tool) b.append(glyph(t.id));
    else {
      const name = document.createElement("span");
      name.className = "name";
      name.textContent = t.title;
      b.append(name);
    }
    b.title = t.title;   // 좁은 창에서는 아이콘 탭의 이름을 숨긴다(bar.css) — 이름은 도움말·aria-label 로 남는다
    b.setAttribute("aria-label", t.title);
    b.addEventListener("click", () => pick(b));
    (t.tool ? (t.id === "settings" ? toolsEnd : tools) : box).append(b);
  }
  window.__barActive(active);
});

// ---- 상태 점(R0746 가10) — 값은 껍데기 `shell_status`, 판단(점 색·글)은 여기서 한다. 볼트·동기화가 바뀌면 껍데기가 `__barStatusChanged` 로 알리고, 창이 다시 보일 때도 한 번 읽는다.
const pad2 = (n) => String(n).padStart(2, "0");
const clock = (ms) => { const d = new Date(ms); return `${d.getMonth() + 1}/${d.getDate()} ${pad2(d.getHours())}:${pad2(d.getMinutes())}`; };
/** 점의 상태: level(ok·warn·error·off)·label(막대에 보이는 볼트 이름)·lines(도움말·aria 글, 줄마다 한 가지) */
function statusView(st) {
  const v = (st && st.vault) || {};
  const s = (st && st.sync) || {};
  const lines = [];
  let level = "ok";
  const raise = (to) => { if (to === "error" || (to === "warn" && level === "ok")) level = to; };
  if (!v.name) { level = "off"; lines.push("볼트: 정하지 않았어요 — 눌러서 설정 탭에서 고르세요"); }
  else {
    lines.push(`볼트: ${v.name}`);
    if (v.missing) { raise("error"); lines.push("볼트 폴더를 찾을 수 없어요"); }
    if (v.pending) {
      raise("warn");
      const now = v.active_name ? `(지금은 '${v.active_name}')` : "";
      // 설정에서 볼트를 지운 뒤(saved_name 없음)에는 다시 켜도 볼트를 쓰지 않는다 — name 은 지금 쓰는 볼트라 '에 모아요' 라고 하면 반대 말이 된다
      lines.push(v.saved_name === null || v.saved_name === "" ? `대기 중: 다시 시작하면 볼트를 쓰지 않아요${now}` : `대기 중: 다시 시작하면 '${v.name}' 에 패드·허브 자료를 모아요${now}`);
    }
  }
  // 설정 보류(R0743): 볼트 설정 파일이 아직 안 내려왔거나 깨져 이번 실행은 그 영역을 건드리지 않는다 — 내려오면 다시 켤 때 이어진다
  const appName = (a) => (a === "note" ? "노트" : a === "pad" ? "패드" : a);
  const held = ((st && st.held) || []).map(appName);
  if (held.length) { raise("warn"); lines.push(`설정 보류: ${held.join("·")} — 볼트의 설정 파일을 아직 못 읽어서 이번에는 건드리지 않아요(동기화가 끝나면 다시 켜세요)`); }
  // 파일이 그 뒤 내려왔다 — 열려 있는 탭은 아직 이전 설정 그대로이니 점은 남기고 할 일만 바꿔 알린다
  const arrived = ((st && st.held_arrived) || []).map(appName);
  if (arrived.length) { raise("warn"); lines.push(`설정 보류: ${arrived.join("·")} — 다시 시작하면 동기화 값이 적용돼요`); }
  // 동기화가 다른 기기의 볼트 설정을 받아 파일을 바꿨다(R0746 나5) — 열려 있는 탭은 시작 때 읽은 값 그대로라 다시 시작하면 적용된다(보류 줄과 겹치는 영역은 한 번만)
  const synced = ((st && st.settings_arrived) || []).filter((a) => !((st && st.held_arrived) || []).includes(a)).map(appName);
  if (synced.length) { raise("warn"); lines.push(`설정 동기화: ${synced.join("·")} — 다른 기기의 설정을 받았어요. 다시 시작하면 적용돼요`); }
  if (!s.on) lines.push("동기화: 연결하지 않았어요");
  else if (s.folder_changed) { raise("error"); lines.push("동기화: 자료 폴더가 바뀌어 멈췄어요"); }
  else if (!s.last || !s.last.at) lines.push("동기화: 아직 맞춘 적이 없어요");
  else if (!s.last.ok) { raise("error"); lines.push(`동기화: ${clock(s.last.at)} ${s.last.halt ? "멈춤" : "실패"}${s.last.error ? ` — ${s.last.error}` : ""}`); }
  else if (s.last.conflicts) { raise("warn"); lines.push(`동기화: ${clock(s.last.at)} 맞춤 — 충돌 ${s.last.conflicts}건`); }
  else lines.push(`동기화: ${clock(s.last.at)} 맞춤`);
  return { level, label: v.name || "", lines };
}
function paintStatus(st) {
  const { level, label, lines } = statusView(st);
  statusBtn.dataset.level = level;
  statusBtn.querySelector(".label").textContent = label;
  statusBtn.title = `${lines.join("\n")}\n눌러서 설정 탭 열기`;
  statusBtn.setAttribute("aria-label", `상태: ${lines.join(". ")}`);
}
window.__barStatus = paintStatus; // 시험이 값을 직접 넣는다
const readStatus = () => invoke("shell_status").then(paintStatus, () => {}); // 못 읽으면 지난 모양 그대로
window.__barStatusChanged = readStatus;
statusBtn.addEventListener("click", () => { const b = tabButton("settings"); if (b) pick(b); });
document.addEventListener("visibilitychange", () => { if (document.visibilityState === "visible") readStatus(); });
readStatus();
