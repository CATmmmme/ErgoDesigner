// 화면 구성 관리 창(원본 1.6.1 `open_preset_manager`) — 줄마다 [≡ 이름](끌어서 순서) [적용] [덮어쓰기] [이름] [지우기], 아래에 [지금 화면 저장] [닫기].
// 끌기는 포인터 이벤트로 직접 한다(WebView2 의 HTML5 끌어놓기는 창 파일 끌어놓기 설정에 막힐 수 있음) — 키보드·터치용으로 ▲▼ 도 둔다. 순서 규칙(move_preset)은 Rust.
import { act } from "../api.js";
import { h } from "../dom.js";
import { S, onChange } from "../state.js";
import { say } from "../status.js";
import { overwrite, remove, renameIt, saveNew } from "../layouts.js";
import { btn, hint, modal } from "./kit.js";

const EMPTY = "(저장한 화면 구성 없음)";   // 원본 LAYOUT_EMPTY
let openOne = null;   // 한 번에 하나

export function openPresetManager() {
  if (openOne) return openOne.done;
  const m = modal({ title: "작업 화면 구성 관리", cls: "pm-win" });
  openOne = m;
  const list = h("div", { class: "pm-list" });
  m.body.append(hint("[≡ 이름] 을 끌어 다른 줄에 놓으면 순서가 바뀝니다(▲▼ 로도 됩니다) — [▦ 화면] 메뉴 순서"), list);
  m.foot.append(btn("지금 화면 저장", () => saveNew()), btn("닫기", () => m.close(null), { pri: true }));

  async function move(name, to) {
    const i = S.view.presets.indexOf(name);
    if (i < 0 || to === i || to < 0 || to >= S.view.presets.length) return;
    if (await act("preset_move", { name, to })) say(`'${name}' 을(를) ${to + 1}번째로 옮겼습니다`, "ok");
  }

  /** 끌기 — 놓은 곳 위의 줄 수가 새 자리(끌고 있는 줄은 빼고 센다) */
  function startDrag(e, name, row) {
    if (e.button !== 0) return;
    e.preventDefault();
    const rows = [...list.children];
    const others = rows.filter((r) => r !== row);
    const slot = (y) => others.filter((r) => { const b = r.getBoundingClientRect(); return y > b.top + b.height / 2; }).length;
    const mark = (to) => {
      others.forEach((r, k) => { r.classList.toggle("pm-before", k === to); r.classList.toggle("pm-after", to === others.length && k === others.length - 1); });
    };
    row.classList.add("pm-drag");
    document.body.classList.add("dragging-tab");
    let to = slot(e.clientY);
    mark(to);
    const onMove = (ev) => { to = slot(ev.clientY); mark(to); };
    const end = (ev) => {
      document.removeEventListener("pointermove", onMove, true);
      document.removeEventListener("pointerup", end, true);
      document.removeEventListener("pointercancel", end, true);
      document.body.classList.remove("dragging-tab");
      row.classList.remove("pm-drag");
      others.forEach((r) => r.classList.remove("pm-before", "pm-after"));
      if (ev.type === "pointerup") move(name, to);
    };
    document.addEventListener("pointermove", onMove, true);
    document.addEventListener("pointerup", end, true);
    document.addEventListener("pointercancel", end, true);
  }

  function draw() {
    const names = S.view.presets;
    list.replaceChildren();
    if (!names.length) list.append(h("div", { class: "set-note", text: EMPTY }));
    names.forEach((name, i) => {
      const row = h("div", { class: "pm-row", "data-name": name });
      const grip = h("button", { type: "button", class: "btn pm-grip", "aria-label": `${name} 순서 — 끌어서 옮기기`, title: "끌어서 순서 바꾸기", text: `≡ ${name}` });
      grip.addEventListener("pointerdown", (e) => startDrag(e, name, row));
      const up = h("button", { type: "button", class: "btn pm-step", "aria-label": `${name} 위로`, title: "한 칸 위로", text: "▲", onclick: () => move(name, i - 1) });
      const down = h("button", { type: "button", class: "btn pm-step", "aria-label": `${name} 아래로`, title: "한 칸 아래로", text: "▼", onclick: () => move(name, i + 1) });
      up.disabled = i === 0;
      down.disabled = i === names.length - 1;
      row.append(grip, up, down,
        btn("적용", async () => { if (await act("preset_apply", { name })) say(`화면 구성 '${name}' 을(를) 불러왔습니다`, "ok"); }),
        btn("덮어쓰기", () => overwrite(name)), btn("이름", () => renameIt(name)), btn("지우기", () => remove(name)));
      list.append(row);
    });
  }
  draw();
  const off = onChange(draw);   // 저장·이름·지우기·순서가 바뀌면 줄을 다시 그린다
  m.done.then(() => { off(); openOne = null; });
  return m.done;
}
