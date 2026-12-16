// 줄 단위 비교. 알고리즘은 Rust 크레이트(core/, WASM)가 돌고 옛 판과 출력이 같다(R0625 3단계). 옛 JS 구현은 tests/js/legacy/diff.js.
import { core, wtfIn } from "./core.js";

export function splitLines(text) {
  return text === "" ? [] : String(text).split("\n");
}

/** 두 줄 목록의 차이:[{type:'eq'|'del'|'add', a, b, line}] (a·b 는 각 쪽 줄 번호) */
export function diffLines(aLines, bLines) {
  const flat = core.diff_lines(aLines.map(wtfIn), bLines.map(wtfIn));
  const ops = new Array(flat.length / 3);
  for (let i = 0, k = 0; i < flat.length; i += 3, k++) {
    const t = flat[i], a = flat[i + 1], b = flat[i + 2];
    ops[k] = t === 0 ? { type: "eq", a, b, line: aLines[a] } : t === 1 ? { type: "del", a, b, line: aLines[a] } : { type: "add", a, b, line: bLines[b] };
  }
  return ops;
}
