// 만든 것: orca-ui tools/vendor_web.py — 고치지 않는다. 원본 web/toast.js sha256 083f8bcf67979879
// orca-ui 공용 알림(R0721). 의존성 없음. 정책: 오른쪽 아래 한 자리 · 한 번에 하나(나머지 줄 서기) · 5초(오류는 닫을 때까지)
// · 마우스·초점 올리면 멈춤 · 놓친 것(시간이 다 돼 사라진 것)은 목록에 쌓음 · 글은 textContent 만.
// 짝: toast.css, motion.css(data-motion="rise" 들어옴·나감). 사용법 docs/motion.md.
const DEFAULT_MS = 5000;
const EXIT_MS = 120; // 나감 애니메이션(base 150 × .66 ≈ 100) 뒤 치우는 여유
const LEVELS = {
  info: { sym: "i", word: "알림" },
  ok: { sym: "✓", word: "완료" },
  warn: { sym: "!", word: "경고" },
  error: { sym: "✕", word: "오류" },
};

const queue = [];
const history = []; // {id, text, level, time, missed}
let seq = 0;
let cur = null; // {id, el, remaining, started, timer, entry, opts}
let root = null, slot = null, badge = null, panel = null, list = null;

function mk(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function ensureRoot() {
  if (root) return;
  root = mk("div", "otoast-root");
  panel = mk("div", "otoast-panel");
  panel.hidden = true;
  panel.setAttribute("role", "region");
  panel.setAttribute("aria-label", "놓친 알림");
  list = mk("ul", "otoast-list");
  const clear = mk("button", "otoast-clear", "비우기");
  clear.setAttribute("type", "button");
  clear.addEventListener("click", () => { history.length = 0; render(); });
  panel.append(list, clear);
  slot = mk("div", "otoast-slot");
  badge = mk("button", "otoast-badge");
  badge.setAttribute("type", "button");
  badge.setAttribute("aria-expanded", "false");
  badge.hidden = true;
  badge.addEventListener("click", () => {
    panel.hidden = !panel.hidden;
    badge.setAttribute("aria-expanded", String(!panel.hidden));
    if (!panel.hidden) for (const h of history) h.seen = true;
    render();
  });
  root.append(panel, slot, badge);
  document.body.append(root);
}

function unseen() { return history.filter((h) => h.missed && !h.seen).length; }

function render() {
  if (!root) return;
  const missed = history.filter((h) => h.missed);
  const n = unseen();
  badge.hidden = missed.length === 0;
  badge.textContent = n > 0 ? `놓친 알림 ${n}` : `알림 기록 ${missed.length}`;
  list.textContent = "";
  for (const h of missed.slice().reverse()) {
    const li = mk("li", "otoast-item otoast-" + h.level);
    li.append(mk("span", "otoast-sym", LEVELS[h.level].sym), mk("span", "otoast-sr", LEVELS[h.level].word + ": "), mk("span", "otoast-text", h.text));
    list.append(li);
  }
  if (missed.length === 0) panel.hidden = true;
}

function showNext() {
  if (cur || queue.length === 0) return;
  ensureRoot();
  const { entry, opts } = queue.shift();
  const lv = LEVELS[entry.level];
  const el = mk("div", "otoast otoast-" + entry.level);
  el.setAttribute("data-motion", "rise");
  el.setAttribute("role", entry.level === "error" ? "alert" : "status");
  el.append(mk("span", "otoast-sym", lv.sym), mk("span", "otoast-sr", lv.word + ": "), mk("span", "otoast-text", entry.text));
  cur = { id: entry.id, el, remaining: opts.timeout, started: 0, timer: null, entry };
  if (opts.action && opts.action.label) {
    const a = mk("button", "otoast-action", opts.action.label);
    a.setAttribute("type", "button");
    a.addEventListener("click", () => { try { opts.action.onClick && opts.action.onClick(); } finally { dismiss(entry.id, false); } });
    el.append(a);
  }
  const x = mk("button", "otoast-x", "×");
  x.setAttribute("type", "button");
  x.setAttribute("aria-label", "닫기");
  x.addEventListener("click", () => dismiss(entry.id, false));
  el.append(x);
  const pause = () => { if (cur && cur.id === entry.id && cur.timer != null) { clearTimeout(cur.timer); cur.timer = null; cur.remaining -= Date.now() - cur.started; } };
  const resume = () => { if (cur && cur.id === entry.id && cur.timer == null) arm(); };
  el.addEventListener("mouseenter", pause);
  el.addEventListener("mouseleave", resume);
  el.addEventListener("focusin", pause);
  el.addEventListener("focusout", resume);
  slot.append(el);
  arm();
}

function arm() {
  if (!cur || !(cur.remaining > 0)) return; // 0 이하 = 닫을 때까지
  cur.started = Date.now();
  const id = cur.id;
  cur.timer = setTimeout(() => dismiss(id, true), cur.remaining);
}

// byTimeout=true 면 사용자가 못 본 것으로 보고 놓친 목록에 쌓는다.
function dismiss(id, byTimeout) {
  if (!cur || cur.id !== id) return;
  const c = cur;
  cur = null;
  if (c.timer != null) clearTimeout(c.timer);
  if (byTimeout) c.entry.missed = true;
  c.el.setAttribute("data-state", "leaving");
  setTimeout(() => { c.el.remove(); render(); showNext(); }, EXIT_MS);
  render();
}

/** 알림 하나를 줄에 세운다. 돌려주는 값은 id. level: info|ok|warn|error. timeout: ms, 0 = 닫을 때까지(오류 기본). */
export function toast(text, { level = "info", action = null, timeout } = {}) {
  if (!LEVELS[level]) level = "info";
  const ms = timeout != null ? timeout : level === "error" ? 0 : DEFAULT_MS;
  const entry = { id: ++seq, text: String(text), level, time: Date.now(), missed: false, seen: false };
  history.push(entry);
  queue.push({ entry, opts: { action, timeout: ms } });
  showNext();
  return entry.id;
}

/** 지금까지의 알림 사본(오래된 것부터). missed = 시간이 다 돼 사라진 것. */
export function toastHistory() { return history.map(({ id, text, level, time, missed }) => ({ id, text, level, time, missed })); }

/** 떠 있는 것·줄·기록을 모두 비운다(앱 종료·시험용). */
export function toastClear() {
  if (cur && cur.timer != null) clearTimeout(cur.timer);
  if (cur) cur.el.remove();
  cur = null; queue.length = 0; history.length = 0;
  if (root) { root.remove(); root = slot = badge = panel = list = null; }
}
