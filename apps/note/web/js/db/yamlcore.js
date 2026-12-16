// YAML·머리말·속성 Rust 핵심(core/ → web/core/ 의 WASM)과 JS 사이 경계 — 값 넘기기·오류 되살리기. R0625 3단계 둘째 묶음.
// 화면 코드는 이 파일을 직접 가져오지 말고 옛 모듈 이름(yaml.js·frontmatter.js·props/propyaml.js)을 쓴다.
// 글은 core.js 의 wtfIn/wtfOut 약속(짝 없는 서로게이트·U+FFFE)으로 넘기고, 큰 값은 JSON 글로 주고받는다.
import { core, wtfIn, wtfOut } from "../core.js";

export { core, wtfIn, wtfOut };

export class YamlError extends Error {
  constructor(message, line) {
    super(`${line ? `${line}행: ` : ''}${message}`);
    this.name = 'YamlError';
    this.line = line;
  }
}

/** Rust 가 준 JSON 글(글 경계 부호 포함) → 값 */
export const fromJson = (text) => JSON.parse(wtfOut(text));

/** JSON.parse 가 만든 객체(보통 객체)를 옛 판처럼 `Object.create(null)` 객체로 — 중첩까지 */
export function revive(v) {
  if (Array.isArray(v)) { for (let i = 0; i < v.length; i++) v[i] = revive(v[i]); return v; }
  if (v !== null && typeof v === 'object') {
    const o = Object.create(null);
    for (const k of Object.keys(v)) o[k] = revive(v[k]);
    return o;
  }
  return v;
}

/**
 * JS 값 → Rust 로 넘길 값 글: 표준 JSON 에 `-0`·`undefined`·`NaN`·`Infinity`·`-Infinity`·`opaque`(함수·심볼·BigInt 같은 못 옮기는 값) 낱말을 더한 꼴.
 * 옛 판이 `Object.is`·`typeof` 로 가리던 값의 구별을 그대로 지닌다.
 */
export function valueJson(v, depth = 0) {
  switch (typeof v) {
    case 'string': return JSON.stringify(v);
    case 'number': return Object.is(v, -0) ? '-0' : Number.isNaN(v) ? 'NaN' : v === Infinity ? 'Infinity' : v === -Infinity ? '-Infinity' : String(v);
    case 'boolean': return v ? 'true' : 'false';
    case 'undefined': return 'undefined';
    case 'object': {
      if (v === null) return 'null';
      // 너무 깊은 값은 저장할 수도 읽은 값과 같을 수도 없다(목록 안 목록만 돼도 이미 저장 불가) — 깊이 재귀·Rust 쪽 깊이 상한에 걸리지 않게 못 옮기는 값으로 대신한다
      if (depth >= 60) return 'opaque';
      // 구멍 난 배열의 빈 자리는 `hole` — 옛 every·map 이 건너뛴 자리(명시한 undefined 와 다르다)
      if (Array.isArray(v)) { const parts = new Array(v.length); for (let i = 0; i < v.length; i++) parts[i] = i in v ? valueJson(v[i], depth + 1) : 'hole'; return `[${parts.join(',')}]`; }
      // 옛 equalValue 는 프로토타입을 안 본다(Date·정규식·클래스 객체도 자기 키만 같으면 같은 객체) — 모두 객체로 넘긴다
      return `{${Object.keys(v).map((k) => `${JSON.stringify(k)}:${valueJson(v[k], depth + 1)}`).join(',')}}`;
    }
    default: return 'opaque';
  }
}

/**
 * wasm 이 던진 JsError(메시지가 JSON) → 옛 판이 던지던 Error·YamlError·TypeError. 우리 오류가 아니면(로드 실패·트랩) 그대로 다시 던진다.
 * 머리말을 읽다 난 오류에는 옛 판처럼 `.frontmatter`(자리)를 붙인다. head 만 보낸 읽기(readFrontmatter)는 ctx.bom 길이만큼 자리를 민다.
 */
export function rethrow(e, ctx) {
  let info;
  try { info = JSON.parse(wtfOut(e?.message)); } catch { throw e; }
  if (info === null || typeof info !== 'object' || typeof info.k !== 'number') throw e;
  const err = info.k === 1 ? new YamlError(info.m, info.l ?? undefined) : info.k === 2 ? new TypeError(info.m) : new Error(info.m);
  if (info.f) {
    const n = ctx ? ctx.bom.length : 0;
    err.frontmatter = { present: true, data: Object.create(null), unsupported: Object.create(null), eol: info.f[3] ? '\r\n' : '\n', bom: ctx ? ctx.bom : info.f[4] ? '\uFEFF' : '', end: info.f[0] + n, closeStart: info.f[1] + n, openEnd: info.f[2] + n };
  }
  throw err;
}

/** 키 인수가 글이 아니면 옛 판처럼 assertKey 가 차례로 YamlError 를 던진다(Rust 에는 글만 넘긴다) */
export function guardKeys(assertKey, ...keys) {
  if (keys.some(k => typeof k !== 'string')) for (const k of keys) assertKey(k);
}

/** 글 → 글 wasm 함수를 부르고 오류를 되살린다 */
export function viaCore(fn, ...args) {
  try { return wtfOut(core[fn](...args)); } catch (e) { return rethrow(e); }
}
