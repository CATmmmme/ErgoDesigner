// 도구 본체 목록 — 도구마다 파일이 하나씩 있어 도구 일은 자기 파일만 고치고 이 표는 건드리지 않는다. 목록에 없는 키는 자리표시(placeholder.js).
// 도구 쪽 약속(설계도 5.3절): `web/js/tools/<키>.js` 가 `export function build(parent, ctx)` 를 내보낸다. ctx 는 tools/ctx.js. 새 도구가 생길 때만 한 줄을 더한다.
import { h } from "../dom.js";
import { placeholder } from "./placeholder.js";

const LOADERS = {
  shortcuts: () => import("./shortcuts.js"),
  drawing_path: () => import("./drawing_path.js"),
  drawing_index: () => import("./drawing_index.js"),
  bom_compare: () => import("./bom_compare.js"),
  bom_check: () => import("./bom_check.js"),
  dwg_edit: () => import("./dwg_edit.js"),
  todo: () => import("./todo.js"),
};

/** 도구 본체를 `parent` 안에 세운다 → { dispose?() } . 불러오지 못하면 오류 글을 그 자리에 보인다 */
export async function buildTool(parent, ctx) {
  const load = LOADERS[ctx.tool.key];
  if (!load) return placeholder(parent, ctx);
  try {
    const mod = await load();
    return (await mod.build(parent, ctx)) || {};
  } catch (e) {
    parent.append(h("div", { class: "pane-empty", text: `${ctx.tool.name} 을(를) 열지 못했습니다 — ${e}` }));
    return {};
  }
}
