// 창 끌기 — 틀 없는 창(`decorations:false`)의 제목 줄·손잡이(R0664). 허브가 직접 한다: Tauri 의 `data-tauri-drag-region`(→ tao `start_dragging`)은 쓰지 않는다.
// tao 는 자기 '끌기 중' 표시가 한 번 참으로 남으면 그 뒤 끌기 요청을 모두 무시한다 — 왜 안 쓰는지는 docs/설계도.md 끌기 절, Rust 쪽은 걷은 단독판 `src-tauri/src/windrag.rs`(걷음 R0748, cc4a4294 — 지금 이 끌기는 디자이너의 떠 있는 창이 쓴다).
// 규칙(Tauri `drag.js` 와 같다): 왼쪽 단추 · 표식(`data-drag`)을 단 **그 요소를 직접** 눌렀을 때만(자식 단추·입력은 아님) ·
//   첫 누름(detail 1) = 끌기 시작(`win_drag`) · 두 번째 누름(detail 2) = 최대화 ↔ 이전 크기(`win_toggle_max`, 크기를 못 바꾸는 창은 Rust 가 무시).
// 전체화면(F11) 중에는 둘 다 안 한다 — 표식 `data-fullscreen`(문서 뿌리)은 머리 줄의 `syncWindow` 가 맞춘다. 떠 있는 창은 전체화면이 없다.
import { invoke } from "./api.js";

/** 끌기 자리 표식 — `h("div", { ...DRAG })` 꼴로 펼쳐 쓴다 */
export const DRAG = Object.freeze({ "data-drag": "" });

/** 창 시작 때 한 번 건다 — 문서의 `mousedown` 하나가 모든 끌기 자리를 맡는다 */
export function installWindowDrag() {
  document.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || (e.detail !== 1 && e.detail !== 2)) return;
    if (!(e.target instanceof Element) || !e.target.hasAttribute("data-drag")) return;
    e.preventDefault();                 // 글자 선택·텍스트 커서를 막는다(Tauri `drag.js` 와 같다)
    e.stopImmediatePropagation();       // 가장자리 두 번 누름이 화면만 늘리는 결함 방지(Tauri #2549 와 같은 이유)
    if (document.documentElement.hasAttribute("data-fullscreen")) return;
    invoke(e.detail === 2 ? "win_toggle_max" : "win_drag").catch(() => {});
  });
}
