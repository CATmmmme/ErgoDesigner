// 도구 아이콘(R0704, 사용자 2026-11-26 "허브는 도구들 아이콘을 따로 만들어줘. 아이콘들도 테마따라 색상이 따라가게") — 도구 모음·자리표시 카드가 같이 쓴다.
// 직접 그린 그림이다(남의 아이콘 묶음을 가져오지 않았다 — 고지 불필요). 24 눈금·선 1.8·둥근 끝/이음·채움 없음.
// 색은 `currentColor` 하나 — 판 색(`--acc-mid`)과 도형 색(`--on-primary`)은 CSS(app.css `.tool-it u`·`.todo-card u`)가 테마·대표색 변수로 정한다. 이 파일에는 색 값이 없다.
// 설계도 5.3 의 `icon` 글자 칸은 그대로 남는다 — 표에 없는 도구 키(새로 끼운 도구)는 그 글자를 그린다.
import { h } from "./dom.js";

const SVG = (body) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${body}</svg>`;

/** 도구 키 → 그림 속살. 뜻은 각 줄 끝 */
export const TOOL_ICONS = Object.freeze({
  shortcuts: SVG('<rect x="4" y="4" width="6.5" height="6.5" rx="1.6"/><rect x="13.5" y="4" width="6.5" height="6.5" rx="1.6"/><rect x="4" y="13.5" width="6.5" height="6.5" rx="1.6"/><rect x="13.5" y="13.5" width="6.5" height="6.5" rx="1.6"/>'),   // 바로가기: 단추 격자
  drawing_path: SVG('<rect x="8.5" y="8.5" width="11.5" height="11.5" rx="2"/><path d="M15.5 8.5V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7.5a2 2 0 0 0 2 2h2.5"/>'),   // 도면 복사: 겹친 두 장
  drawing_index: SVG('<circle cx="10.5" cy="10.5" r="6"/><path d="m15 15 5 5"/>'),   // 도면 검색: 돋보기
  bom_compare: SVG('<path d="M4 8h14M14 4l4 4-4 4"/><path d="M20 16H6M10 12l-4 4 4 4"/>'),   // BOM 비교: 엇갈린 두 화살표
  bom_check: SVG('<rect x="5" y="4.5" width="14" height="16.5" rx="2"/><path d="M9.5 4.5v-1h5v1M8.5 13.5l2.5 2.5 4.5-5"/>'),   // BOM 검사: 점검표에 확인 표시
  dwg_edit: SVG('<path d="M4 20l1-4L16.5 4.5a2.1 2.1 0 0 1 3 3L8 19z"/><path d="m14 7 3 3"/>'),   // 도면 수정: 연필
  todo: SVG('<path d="m4 6.5 1.5 1.5L8 5M4 12.5 5.5 14 8 11M4 18.5 5.5 20 8 17"/><path d="M12 6.5h8M12 12.5h8M12 18.5h8"/>'),   // 할 일 관리: 점검 목록
});

/** 도구 하나의 판 — `<u>`(판 CSS 가 그대로 쓰인다). 표에 있으면 그림, 없으면 계약의 글자 칸. 이름 글은 옆 줄이 말하므로 그림은 보조기기에서 숨긴다 */
export function toolGlyph(tool) {
  const u = h("u", { "aria-hidden": "true", "data-glyph": Object.hasOwn(TOOL_ICONS, tool.key) ? "svg" : "text" });
  if (Object.hasOwn(TOOL_ICONS, tool.key)) u.innerHTML = TOOL_ICONS[tool.key];   // 위 상수만 — 사용자 글자는 절대 넣지 않는다
  else u.textContent = tool.icon;
  return u;
}

/** 도구 모음 목록(본 창의 떠 있는 창·새 창이 함께 쓴다) — 순서·분류는 Rust `TOOLS` 그대로이고, 분류가 바뀌는 자리에 작은 제목을 넣는다(도구 없는 분류는 제목도 없다) */
export function toolRows(tools, ws, choose) {
  return tools.flatMap((t, i) => {
    const open = [...ws.panes.left, ...ws.panes.right].filter((x) => ws.instances[x].tool === t.key).length;
    const row = h("button", { type: "button", class: "tool-it", title: t.desc + (open ? ` · 열림 ${open}` : ""), "data-tool": t.key, onclick: () => choose(t.key) },
      toolGlyph(t), h("span", { text: t.name }), open ? h("small", { text: `열림 ${open}` }) : null);
    return t.cat === tools[i - 1]?.cat ? [row] : [h("h3", { class: "tool-cat", text: t.cat }), row];
  });
}
