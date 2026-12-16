// 앱별 설정 구역 그리기(R0746 나2 2단계, 설계 연동.md §20) — 노트·패드·허브 탭이 알린 줄을 갈래마다 한 구역으로 그린다. 데스크톱 설정 탭(`tabs/settings.js`)과 폰 설정 화면(`phone-settings.js`, R0748 폰 2단계)이 같이 쓴다.
// 값은 앱이 쓴다: 여기서는 칸을 바꾼 순간에만 `app_setting_set` 을 부른다. 앱이 준비됐다고 알리기 전(탭이 안 열림·볼트 없음·읽는 중)에는 줄을 그리지 않고 까닭만 보인다 — 값을 못 본 채 보내는 길이 없다.
// 명령 셋(`app_settings_state`·`app_settings_open`·`app_setting_set`)은 `invoke` 가 부른다 — 데스크톱은 껍데기 Rust, 폰은 껍데기 웹(`window.__phone.commands`)이 같은 이름·같은 모양으로 답한다.
import { buildRow, groupRows } from "./approws.js";

/**
 * 옵션
 *  - titles: {앱 id: 이름} — 이 순서·이 앱들이 갈래다 · invoke(cmd, args) · tell(글, level) · holderOf(id) 그 앱 구역을 담을 요소 · secs 갈래·찾기가 보는 구역 배열(같은 배열에 넣고 빼므로 nav 가 그대로 쓴다)
 *  - changed(): 구역이 만들어지거나 바뀐 뒤 부른다(갈래 보이기 다시) · curApp(): 지금 보는 앱 갈래 id(없으면 null) · goTo(tab): 앱 안 창을 여는 줄을 누른 뒤 그 앱으로 간다
 *  - adjust(id, rows): 화면이 줄을 고친다 → {rows, notes[]} — 폰이 뜻 없는 줄을 빼고 까닭을 한 줄로 알린다(데스크톱은 안 쓴다)
 */
export function mountAppSettings({ titles, invoke, tell, holderOf, secs, changed = () => {}, curApp = () => null, goTo = () => {}, adjust = null }) {
  const ids = Object.keys(titles);
  const appUi = {};
  const asked = new Set();
  function appOf(id) {
    if (appUi[id]) return appUi[id];
    const holder = holderOf(id);
    const status = document.createElement("section");
    status.dataset.cat = id;
    status.className = "app-status";
    status.setAttribute("aria-label", `${titles[id]} 설정 상태`);
    const text = document.createElement("p");
    text.className = "muted";
    text.setAttribute("role", "status");
    const open = document.createElement("button");
    open.type = "button"; open.textContent = "탭을 열어 설정 불러오기";
    open.addEventListener("click", () => ask(id, true));
    status.append(text, open);
    holder.append(status);
    secs.push({ cat: id, el: status });
    return (appUi[id] = { holder, status, text, open, groups: [], sig: "", rows: new Map(), seq: undefined });
  }
  function render(info) {
    const a = appOf(info.id);
    const st = info.state;
    let rows = st && st.ready ? st.rows : [];
    let notes = [];
    if (adjust && rows.length) ({ rows, notes } = adjust(info.id, rows));
    // 상태 줄: 줄이 있으면 숨기고, 없으면 까닭(안 열림·불러오는 중·앱이 준 까닭)을 보인다
    a.status.hidden = rows.length > 0;
    a.open.hidden = info.open;
    a.text.textContent = !info.open ? `${titles[info.id]} 탭이 아직 열리지 않았어요 — 이 갈래를 보면 탭을 보이지 않게 열어 설정을 불러와요.`
      : !st ? `${titles[info.id]} 설정을 불러오는 중이에요…`
      : st.ready ? "" : st.why || `${titles[info.id]}가 아직 준비되지 않았어요 — 준비되면 설정이 여기 떠요.`;
    // 앱이 보낸 안내(저장 실패·거절 등)는 새로 온 것만 한 번 알린다 — 처음 읽을 때는 옛 안내를 되풀이하지 않는다
    if (st && st.notice) { if (a.seq !== undefined && st.notice.seq !== a.seq) tell(st.notice.text, st.notice.level); a.seq = st.notice.seq; }
    else if (a.seq === undefined) a.seq = 0;
    const sig = JSON.stringify([rows.map((r) => [r.group, r.id, r.type, r.options ? r.options.map((o) => o.value) : r.swatches || null, r.min, r.max, r.step, r.reset]), notes]);
    if (sig !== a.sig) {
      a.sig = sig;
      for (const g of a.groups) { g.el.remove(); const i = secs.findIndex((x) => x.el === g.el); if (i >= 0) secs.splice(i, 1); }
      a.groups = []; a.rows = new Map();
      const add = (el) => { a.holder.append(el); a.groups.push({ el }); secs.push({ cat: info.id, el }); };
      for (const g of groupRows(rows)) {
        const el = document.createElement("section");
        el.dataset.cat = info.id;
        const h2 = document.createElement("h2");
        h2.textContent = g.name;
        el.append(h2);
        for (const r of g.rows) {
          const built = buildRow(r, (id, value) => send(info.id, id, value, r.type === "action" && !r.stay));
          a.rows.set(r.id, built);
          el.append(built.el);
        }
        add(el);
      }
      if (notes.length) {
        const el = document.createElement("section");
        el.dataset.cat = info.id;
        el.className = "app-notes";
        for (const n of notes) { const p = document.createElement("p"); p.className = "muted"; p.textContent = n; el.append(p); }
        add(el);
      }
    } else {
      for (const r of rows) a.rows.get(r.id)?.update(r);
    }
    changed();
  }
  async function refresh() {
    const { apps } = await invoke("app_settings_state");
    for (const info of apps) if (ids.includes(info.id)) render(info);
  }
  /** 값을 앱에 보낸다 — 돌려줌: 받아들여졌나(false 면 줄이 칸을 앱이 알린 값으로 되돌려 다시 그린다) */
  async function send(tab, id, value, go = false) {
    try {
      await invoke("app_setting_set", { tab, id, value });
    } catch (e) {
      tell(String(e), "error");
      await refresh().catch(() => {}); // 거절되면 칸을 앱이 알린 값으로 되돌린다
      return false;
    }
    if (go) await goTo(tab); // 앱 안 창을 여는 줄 — 그 창이 보이게 앱 탭으로 간다
    return true;
  }
  /** 그 앱 탭을 (안 열렸으면 보이지 않게 만들어) 두고 줄을 다시 알리게 한다. 갈래마다 처음 한 번 — 다시 보일 때는 force */
  async function ask(id, force = false) {
    const tab = id || curApp();
    if (!ids.includes(tab) || (asked.has(tab) && !force)) return;
    asked.add(tab);
    try { await invoke("app_settings_open", { tab }); } catch (e) { asked.delete(tab); tell(String(e), "error"); }
  }
  return { appOf, refresh, ask, asked, ids };
}
