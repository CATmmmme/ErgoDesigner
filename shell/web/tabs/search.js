// 찾기 탭(R0726 연동 3단계, 설계 docs/연동.md §4) — 한 칸에 쓰면 노트·패드·허브에서 한꺼번에 찾고, 누르면 `ergo_open` 으로 건너간다.
// 찾는 일은 모두 껍데기(`ergo_search`)가 한다: 공급자마다 1.5초까지 기다리고, 도착한 대로 `window.__searchPart(token, 공급자)` 로 밀어 준다. 늦은 공급자는 '응답 없음'.
// 글은 늘 textContent(패드·허브·노트 글이 HTML 로 읽히지 않게). 링크 글자는 껍데기가 만든 것을 그대로 쓴다. R0739: 요청함·자료실 공급자와 '사내' 칩은 걷었다.
import { toast } from "../ui/toast.js";
import { el, fill, $ } from "../ui/dom.js";

const api = (cmd, args) => window.__ergo.invoke(cmd, args);
const APPS = [["note", "노트"], ["pad", "패드"], ["hub", "허브"]];
const DEBOUNCE_MS = 220;
const PER_PROVIDER = 30;
// 공급자(노트 제외)가 보는 낱말·글자 수 — 넘는 뒷부분은 말없이 버려지므로 화면이 알린다(결함 찾기 1회차 12). 값은 패드·허브 공급자 상수와 같다(`search.rs`).
const MAX_TERMS = 8;
const MAX_QUERY_CHARS = 200;

const S = { token: null, q: "", seq: 0, parts: new Map(), only: null, done: false, ms: 0, timer: null, sense: null };

// 뜻으로 찾기(R0740) 표지 — 줄이 어떻게 찾아졌는지: 글자가 맞았나·뜻이 가깝나
const VIA = { text: "글자", sense: "뜻", both: "글자·뜻" };

const newToken = () => `s${Date.now().toString(36)}${(++S.seq).toString(36)}`;

/** 걸린 시간 글: 1초 안은 ms(50ms 미만이 '0.0초' 로 보이던 것 — 결함 찾기 1회차 13), 그 뒤는 초 */
export function tookText(ms) {
  return ms < 1000 ? `${Math.max(0, Math.round(ms))}ms` : `${(ms / 1000).toFixed(1)}초`;
}

/** 쓴 말이 상한을 넘으면 알리는 글(아니면 빈 글) */
export function limitHint(q) {
  const words = q.trim().split(/\s+/).filter(Boolean).length;
  if (words > MAX_TERMS) return `낱말은 ${MAX_TERMS}개까지만 봐요 — ${MAX_TERMS + 1}번째부터는 뺐어요`;
  if ([...q].length > MAX_QUERY_CHARS) return `${MAX_QUERY_CHARS}자까지만 봐요 — 뒷부분은 뺐어요`;
  return "";
}

/** 공급자 한 칸의 상태 한 줄(칩 안 글) */
export function stateWord(p) {
  if (!p) return "찾는 중…";
  if (p.status === "timeout") return p.message || "응답 없음";
  if (p.status === "unset") return "자리 미설정";
  if (p.status === "error") return "오류";
  if (p.status === "partial") return `${p.items.length}건 · 일부만`;
  return `${p.items.length}건`;
}

function chips() {
  fill($("chips"), APPS.map(([app, label]) => {
    const p = S.parts.get(app);
    const cls = !p ? "chip busy" : `chip ${p.status}`;
    return el("button", { type: "button", class: cls, "aria-pressed": String(S.only === app), title: p && p.message ? p.message : "", onclick: () => { S.only = S.only === app ? null : app; render(); } }, `${label} `, el("b", {}, stateWord(p)));
  }));
}

/** 뜻으로 찾기가 켜져 있나(모델이 없거나 늦으면 표지를 안 단다 — 모두 '글자'라 알릴 것이 없다) */
export function senseOn(sense) {
  return !!sense && (sense.status === "ok" || sense.status === "partial");
}

/** 뜻으로 찾기 상태 한 줄(끝난 답에서만, 문제가 있을 때만 — 잘 되면 빈 글) */
export function senseHint(sense) {
  if (!sense) return "";
  if (sense.status === "ok") return sense.message || "";
  if (sense.status === "off") return "뜻으로 찾기는 쓸 수 없어요 — " + (sense.message || "모델 파일이 없어요");
  return sense.message || "";
}

function row(it) {
  const t = el("span", { class: "t" }, el("b", {}, it.title || "(제목 없음)"), senseOn(S.sense) && VIA[it.via] ? el("span", { class: `via ${it.via}`, title: it.via === "sense" ? "낱말은 다르지만 뜻이 가까워요" : it.via === "both" ? "낱말도 맞고 뜻도 가까워요" : "낱말이 들어 있어요" }, VIA[it.via]) : null, it.when ? el("span", { class: "when" }, it.when) : null);
  const b = el("button", { type: "button", class: "item", "data-uri": it.uri }, t, el("span", { class: "s" }, it.snippet || ""));
  b.addEventListener("click", () => open(it));
  return b;
}

async function open(it) {
  try {
    // 검색어는 링크 글자와 따로(R0745) — 받은 탭이 찾은 글을 강조하고 첫 일치를 가운데로. 뜻만 맞은 줄('sense', R0740)은 글자 일치가 없어 검색어를 안 넘긴다 — 링크가 가리키는 자리를 그대로 연다.
    // title: 고르기 모드(R0746 나6)에서는 껍데기가 열지 않고 불러 온 탭에 uri·이름표를 건넨다
    await api("ergo_open", it.via === "sense" ? { uri: it.uri, title: it.title } : { uri: it.uri, find: S.q, title: it.title });
  } catch (e) {
    toast(`열지 못했어요 — ${String(e && e.message ? e.message : e)}`, { level: "error", timeout: 6000 });
  }
}

function group(app, label) {
  const p = S.parts.get(app);
  const g = el("section", { class: "grp", "data-app": app });
  g.append(el("h2", {}, label, p ? el("span", { class: "n" }, stateWord(p)) : el("span", { class: "n" }, "찾는 중…")));
  if (p && p.message && p.status !== "ok") g.append(el("p", { class: `why ${p.status}` }, p.message));
  if (p && p.items.length) for (const it of p.items) g.append(row(it));
  if (p && p.more) g.append(el("p", { class: "muted more" }, `뜻으로 찾은 것이 ${p.more}건 더 있어요 — 낱말을 더 알려 주면 좁혀져요`));
  else if (p && p.status === "ok" && !p.items.length) g.append(el("p", { class: "muted" }, "맞는 것이 없어요"));
  return g;
}

function render() {
  chips();
  const box = $("results");
  if (!S.q) {
    fill(box, el("div", { class: "empty" }, el("p", {}, "찾고 싶은 낱말을 쓰세요."), el("p", { class: "muted" }, "낱말을 띄어 쓰면 모두 들어 있는 것이 먼저 보이고, 낱말은 달라도 뜻이 가까운 것도 '뜻' 표지로 보여요. 위쪽 이름을 누르면 그 앱 것만 봐요.")));
    $("status").textContent = "";
    return;
  }
  fill(box, APPS.filter(([a]) => !S.only || S.only === a).map(([a, l]) => group(a, l)));
  const total = [...S.parts.values()].reduce((n, p) => n + p.items.length, 0);
  const waiting = APPS.length - S.parts.size;
  const hint = limitHint(S.q);
  const sh = S.done ? senseHint(S.sense) : "";
  $("status").textContent = (S.done ? `${total}건 찾았어요 · ${tookText(S.ms)}` : waiting ? `${total}건 · 아직 ${waiting}곳에서 오는 중…` : `${total}건`) + (hint ? ` · ${hint}` : "") + (sh ? ` · ${sh}` : "");
}

async function search(q, retried = false) {
  q = q.trim();
  S.q = q;
  S.only = null;
  S.parts = new Map();
  S.done = false;
  S.token = null;
  S.sense = null;
  if (!q) return render();
  const token = (S.token = newToken());
  render();
  try {
    const r = await api("ergo_search", { token, q, limit: PER_PROVIDER });
    if (S.token !== token) return; // 그 사이 새 질문
    // 껍데기가 '더 새 질문이 있어 건너뜀'(superseded)으로 답했는데 이 질문이 아직 최신이면(요청이 거꾸로 닿은 드문 경우) 한 번 다시 묻는다(그래도 건너뛰면 빈 답 그대로)
    if (r.superseded && !retried) return search(q, true);
    for (const p of r.providers) S.parts.set(p.app, p); // 부분 결과를 못 받았어도 이 답으로 완성
    S.done = true;
    S.ms = r.ms;
    S.sense = r.sense || null;
  } catch (e) {
    if (S.token !== token) return;
    S.done = true;
    toast(`찾지 못했어요 — ${String(e && e.message ? e.message : e)}`, { level: "error", timeout: 6000 });
  }
  render();
}

/** 껍데기가 공급자 하나의 답이 올 때마다 부른다 — 옛 질문의 것은 버린다 */
window.__searchPart = (token, part) => {
  if (token !== S.token || !part || !part.app) return;
  S.parts.set(part.app, part);
  render();
};
// 고르기 모드 안내(R0746 나6) — 허브 [고르기]로 열렸을 때만 한 줄을 보인다. 껍데기가 열 때마다 알린다
window.__searchPick = (on) => { $("pick").hidden = !on; };
window.__searchFocus = () => {
  const q = $("q");
  q.focus();
  q.select();
};

$("q").addEventListener("input", (e) => {
  clearTimeout(S.timer);
  const v = e.target.value;
  S.timer = setTimeout(() => search(v), DEBOUNCE_MS);
});
$("q").addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    clearTimeout(S.timer);
    search(e.target.value);
  } else if (e.key === "ArrowDown") {
    const first = document.querySelector("#results .item");
    if (first) { e.preventDefault(); e.stopPropagation(); first.focus(); } // 문서 처리기가 같은 키를 또 받아 둘째 결과로 가지 않게
  }
});
const back = () => api("ergo_search_back").catch(() => {});
$("back").addEventListener("click", back);
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") { e.preventDefault(); back(); return; }
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  const items = [...document.querySelectorAll("#results .item")];
  const i = items.indexOf(e.target); // 키를 받은 칸 기준 — 입력칸 처리기가 초점을 옮긴 뒤의 activeElement 가 아니다
  if (i < 0) return;
  e.preventDefault();
  if (e.key === "ArrowDown") (items[i + 1] || items[i]).focus();
  else if (i === 0) $("q").focus();
  else items[i - 1].focus();
});

render();
$("q").focus();
