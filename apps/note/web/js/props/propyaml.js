// 노트 속성(머리말 YAML) 왕복 보존 고치기(사용자 2026-10-24 "노트 속성도 간편하게 추가할 수 있게").
// 논리는 Rust 크레이트(core/, WASM)가 하고 옛 판과 출력(바이트 단위)·오류 글이 같다(R0625 3단계 둘째 묶음). 옛 JS 구현은 tests/js/legacy/propyaml.js. 여기는 값 넘기기·오류 되살리기·입력 검사 차례만 맡는다.
// 지키는 것: 다른 키·주석·빈 줄·순서·줄바꿈(CRLF)·BOM·모르는 형식(앵커·여러 줄 값 등)은 글자 하나 안 바뀜.
// 바꾼 키도 원래 모양을 따른다: 따옴표 종류, 목록의 블록(- 가)/흐름([가, 나]) 모양, 들여쓰기, 줄 끝 주석, 안 바뀐 항목 줄.
// 순수 함수만(DOM 없음) — tests/js/props.test.mjs.
import { assertKey } from "../db/yaml.js";
import { core, wtfIn, wtfOut, fromJson, revive, valueJson, rethrow, guardKeys } from "../db/yamlcore.js";

const needText = () => new TypeError("노트 원문 문자열이 필요해요.");
const call = (fn, ...args) => { try { return wtfOut(core[fn](...args)); } catch (e) { return rethrow(e); } };

/** 머리말 속성 목록(파일 순서). 읽지 못하면 error. */
export function listProps(text) {
  if (typeof text !== "string") return { present: /^﻿?---[ \t]*\r?\n/u.test(text), error: needText().message, items: [] };
  const r = fromJson(core.props_list(wtfIn(text)));
  const items = r.i.map((it) => ({
    key: it.k,
    value: "v" in it ? (r.m ? revive(it.v) : it.v) : undefined,
    unsupported: it.s,
  }));
  return { present: !!r.p, error: r.e, items };
}

/** 값 하나 → YAML 글(prev = 원래 값 글: 따옴표 종류를 따른다) */
export function encodeScalar(v, prev = "", flow = false) {
  // 옛 판은 null·undefined·참거짓·수 말고는 모두 String(v) 글로 다뤘다 — 그 글을 여기서 만들어 넘긴다(배열·객체의 toString 도 JS 그대로)
  const t = typeof v;
  const send = v === null || t === "undefined" || t === "boolean" || t === "number" ? v : String(v);
  return call("props_encode_scalar", wtfIn(valueJson(send)), wtfIn(String(prev)), !!flow);
}

/** 키 하나 넣기·바꾸기. 값이 같으면 원문 그대로 돌려준다(BOM·줄바꿈 포함). */
export function setProp(text, key, value) {
  if (typeof text !== "string") {
    // 글이 아니면 옛 판처럼 키·값 검사 뒤에 TypeError
    assertKey(key);
    if (key.startsWith("@")) throw new Error("@ 로 시작하는 이름은 쓸 수 없어요.");
    const ok = (x) => x === null || ["string", "boolean"].includes(typeof x) || (typeof x === "number" && Number.isFinite(x));
    if (value === undefined || !(ok(value) || (Array.isArray(value) && value.every(ok)))) throw new Error("속성 값은 글·숫자·참/거짓·빈 값 또는 그 목록이어야 해요.");
    throw needText();
  }
  guardKeys(assertKey, key);
  return call("props_set", wtfIn(text), wtfIn(key), wtfIn(valueJson(value)));
}

/** 키 하나 빼기. 마지막 키를 빼서 머리말이 비면(주석도 없으면) 머리말째 뺀다. */
export function removeProp(text, key) {
  if (typeof text !== "string") throw needText();
  // 글이 아닌 키는 어느 항목과도 안 맞는다(항목 이름은 빈 글·줄바꿈 글자를 못 쓴다) — 읽기 오류는 그대로 앞서 난다
  return call("props_remove", wtfIn(text), typeof key === "string" ? wtfIn(key) : "");
}

/** 키 하나를 target 키 앞(after=false)·뒤(after=true)로 옮긴다. 줄은 글자 그대로. */
export function moveProp(text, key, target, after = false) {
  if (key === target) return text;
  if (typeof text !== "string") throw needText();
  return call("props_move", wtfIn(text), typeof key === "string" ? wtfIn(key) : "\r", typeof target === "string" ? wtfIn(target) : "\n", !!after);
}

/** 키 이름 바꾸기(값·주석·줄 모양 그대로) — db/frontmatter.js 와 같은 규칙 */
export { renameFrontmatterKey as renameProp } from "../db/frontmatter.js";
