// 명령 팔레트 탭(R0746 나3, 설계 docs/연동.md §18) — 앱 탭이 껍데기에 알린 명령과 탭 이동을 한 목록으로 보이고, 고르면 껍데기가 그 앱 탭에서 실행한다.
// 목록은 `palette_state`(껍데기가 모아 둔 것)에서 열 때마다 읽는다. 글은 늘 textContent. 찾기 탭(내용 찾기)과 달리 여기는 '하는 일'을 찾는다.
import { toast } from "../ui/toast.js";
import { el, fill, $ } from "../ui/dom.js";
import { buildRows } from "../ui/paletterows.js";

const api = (cmd, args) => window.__ergo.invoke(cmd, args);
const S = { tabs: [], commands: [], q: "", rows: [], cur: 0 };

function render() {
  S.rows = buildRows(S.tabs, S.commands, S.q);
  S.cur = Math.min(S.cur, Math.max(0, S.rows.length - 1));
  const groups = [];
  for (const [i, r] of S.rows.entries()) {
    let g = groups.find((x) => x.name === r.group);
    if (!g) groups.push((g = { name: r.group, rows: [] }));
    g.rows.push([i, r]);
  }
  // listbox 구조: 입력칸(combobox)이 초점을 쥔 채 aria-activedescendant 로 강조 줄을 가리킨다 — 줄은 초점을 받지 않고(tabindex -1) 마우스·읽기 도구만 쓴다
  const item = ([i, r]) => el("button", { type: "button", class: "item", id: `opt-${i}`, role: "option", tabindex: "-1", "aria-selected": String(i === S.cur), "data-i": i, onmousedown: (e) => e.preventDefault(), onclick: () => { run(r); $("q").focus(); } },
    el("div", { class: "t" }, el("b", {}, r.title), r.key ? el("span", { class: "key" }, r.key) : null));
  const empty = el("div", { class: "empty" }, el("p", {}, S.q ? "맞는 명령이 없어요." : "알려진 명령이 아직 없어요."), el("p", { class: "muted" }, "노트·패드·허브 탭을 한 번 열면 그 앱의 명령이 여기에 나와요."));
  fill($("results"), groups.length ? groups.map((g, n) => el("div", { class: "grp", role: "group", "aria-labelledby": `grp-${n}` }, el("h2", { id: `grp-${n}` }, g.name), g.rows.map(item))) : empty);
  $("status").textContent = S.q ? `${S.rows.length}건` : "";
  const on = document.querySelector('.item[aria-selected="true"]');
  if (on) $("q").setAttribute("aria-activedescendant", on.id); else $("q").removeAttribute("aria-activedescendant");
  if (on && on.scrollIntoView) on.scrollIntoView({ block: "nearest" });
}

async function run(r) {
  try {
    await api("palette_run", r.kind === "tab" ? { tab: r.tab } : { tab: r.tab, id: r.id }); // id 가 없으면 탭으로 가기
  } catch (e) { toast(`실행하지 못했어요 — ${String(e && e.message ? e.message : e)}`, { level: "error", timeout: 6000 }); }
}

async function load() {
  try {
    const st = await api("palette_state");
    S.tabs = st.tabs || [];
    S.commands = st.commands || [];
  } catch (e) { toast(`명령 목록을 읽지 못했어요 — ${String(e && e.message ? e.message : e)}`, { level: "error", timeout: 6000 }); }
  render();
}

window.__paletteFocus = () => {
  load();
  setTimeout(load, 250); // 앱 탭들이 명령 목록을 다시 알린 뒤(껍데기가 열기 직전에 부탁한다) 한 번 더 읽는다
  const q = $("q");
  q.focus();
  q.select();
};
$("q").addEventListener("input", (e) => { S.q = e.target.value; S.cur = 0; render(); });
const back = () => api("palette_back").catch(() => {});
$("back").addEventListener("click", back);
document.addEventListener("keydown", (e) => {
  if (e.isComposing || e.keyCode === 229) return; // 한글 입력기 조합 중 Enter·화살표는 입력기 몫
  if (e.key === "Escape") { e.preventDefault(); back(); return; }
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    if (S.rows.length) S.cur = (S.cur + (e.key === "ArrowDown" ? 1 : -1) + S.rows.length) % S.rows.length;
    render();
  } else if (e.key === "Enter" && S.rows[S.cur]) {
    // Enter 는 늘 강조 줄을 실행한다 — 단 [닫기] 같은 목록 밖 단추에서는 그 단추가 받는다(결함 찾기 3). 줄 단추는 마우스로 눌러도 초점을 입력칸에 둔다
    if (!e.target.closest || !e.target.closest("button:not(.item)")) { e.preventDefault(); run(S.rows[S.cur]); }
  }
});
load();
$("q").focus();
