// 화면 → 규칙(Rust) — 명령은 `todo_call {name, args}` 하나. 이름 목록은 crates/core/src/tools/todo/api.rs 의 dispatch.
import { invoke } from "../../api.js";

/** 규칙 호출. 오류는 글(String)로 던져진다 */
export const rpc = (name, args = {}) => invoke("todo_call", { name, args });
