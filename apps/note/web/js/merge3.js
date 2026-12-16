// 3방향 병합(동기화 2단계, R0455): 기준본·내 판·서버 판에서 겹치지 않는 수정만 합친다.
// 겹치면 null — 부르는 쪽이 충돌 사본을 남긴다. 병합 기호(<<<<)는 본문에 넣지 않는다.
// 계산은 Rust 크레이트(core/, WASM)가 하고 옛 판과 출력이 같다(R0625 3단계). 옛 JS 구현은 tests/js/legacy/merge3.js.
import { core, wtfIn, wtfOut } from "./core.js";

/** 줄 단위 3방향 병합. 겹침(같은 자리를 서로 다르게 고침, 같은 자리에 서로 다른 끼워 넣기)이면 null */
export function merge3(base, mine, theirs, resolve = false) {
  return wtfOut(core.merge3_lines(wtfIn(base), wtfIn(mine), wtfIn(theirs), !!resolve)) ?? null;
}

/** json 키 단위 3방향 병합(.canvas·설정). 겹침이면 null, 셋 중 하나라도 json 이 아니면 undefined(줄 병합으로). JSON 이어도 중첩이 512단을 넘으면 null(충돌) */
export function mergeJson(base, mine, theirs, resolve = false) {
  return wtfOut(core.merge_json(wtfIn(base), wtfIn(mine), wtfIn(theirs), !!resolve));
}

/** 경로 종류에 맞게 병합: .canvas·.json 은 키 단위(json 이 아니면 줄 단위), 그 밖은 줄 단위. 겹침이면 null */
export function mergeText(path, base, mine, theirs, resolve = false) {
  return wtfOut(core.merge_text(String(path), wtfIn(base), wtfIn(mine), wtfIn(theirs), !!resolve)) ?? null;
}
