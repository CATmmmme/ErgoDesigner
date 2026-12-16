// 할 일 관리 — 화면 본체(W7). 이 파일과 `todo/`·`css/tools/todo.css`·`crates/hub-plugin/src/tools/todo.rs`·`crates/core/src/tools/todo/` 만 고친다(틀·공통 파일은 건드리지 않는다).
// 약속: `build(parent, ctx)` — ctx 는 tools/ctx.js 머리말. 규칙은 Rust `todo_call` 하나(`todo/rpc.js`), 화면 틀은 `todo/app.js`.
import { buildTodo } from "./todo/app.js";

export function build(parent, ctx) {
  return buildTodo(parent, ctx);
}
