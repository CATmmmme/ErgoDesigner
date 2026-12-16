// 도구 키에 맞는 화면 파일이 `tools/index.js` 의 LOADERS 에 없을 때의 대비 자리표시. 도구 일곱이 모두 옮겨져 지금은 닿지 않는다
// (저장된 탭의 모르는 도구 키는 불러올 때 걸러지고 `ctx.tool` 은 Rust 도구 목록에서만 온다 — 목록에 새 도구를 넣고 LOADERS 를 빠뜨렸을 때만 보인다).
import { h } from "../dom.js";
import { toolGlyph } from "../tool_icons.js";

export function placeholder(parent, ctx) {
  parent.append(h("div", { class: "todo-card" },
    toolGlyph(ctx.tool),
    h("b", { text: ctx.tool.name }),
    h("span", { class: "chip", text: "준비 중" }),
    h("p", { text: ctx.tool.desc }),
    h("p", { text: "이 판에는 이 도구의 화면이 아직 들어 있지 않습니다." })));
  return {};
}
