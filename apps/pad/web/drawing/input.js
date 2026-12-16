// 좌표·동적 입력 해석. 명령줄과 커서 옆 입력칸이 같은 함수를 쓴다.
// 형식 근거: AutoCAD 공개 도움말 '좌표 입력'(절대 x,y / 상대 @x,y / 극 d<a / 강제 절대 #).
import { add, angleOf, dist, polar, sub } from './geom.js';

export class InputError extends Error {}

const NUM = /^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i;
const num = (s, what) => {
  const t = s.trim();
  if (!NUM.test(t)) throw new InputError(`입력 오류: ${what} '${s}'`);
  return Number(t);
};

/**
 * 좌표 글 → 점.
 *  "x,y" 절대(relative=true 이면 base 기준 상대), "@x,y" 상대, "#x,y" 절대 강제,
 *  "d<a" 극(relative 이면 base 기준), "@d<a" 상대 극. 접두 # @ 는 relative 기본값보다 우선.
 *  cursor 를 주면 "12," 처럼 한쪽을 비운 칸을 커서 값으로 채운다.
 */
export function parseCoordinate(text, base = [0, 0], { relative = false, cursor = null } = {}) {
  let t = String(text).trim();
  let rel = relative;
  if (t.startsWith('@')) { rel = true; t = t.slice(1); } else if (t.startsWith('#')) { rel = false; t = t.slice(1); }
  const origin = rel ? base : [0, 0];
  if (t.includes('<')) {
    const [d, a] = t.split('<');
    return add(origin, polar(num(d, '길이'), num(a, '각도')));
  }
  if (t.includes(',')) {
    const parts = t.split(',');
    if (parts.length !== 2) throw new InputError(`입력 오류: '${text}'`);
    const [xs, ys] = parts;
    const x = xs.trim() === '' && cursor ? cursor[0] - origin[0] : num(xs, 'x');
    const y = ys.trim() === '' && cursor ? cursor[1] - origin[1] : num(ys, 'y');
    return add(origin, [x, y]);
  }
  throw new InputError(`입력 오류: '${text}'`);
}

/** 글이 좌표형(쉼표 또는 <)인가 — 아니면 길이·옵션·명령. */
export const looksLikeCoordinate = (t) => /[,<]/.test(t);

/**
 * 동적 입력 칸(길이·각도). 잠근 칸은 입력값, 안 잠근 칸은 커서에서 얻는다.
 * lock: {length?: number, angle?: number(도)}. base 에서의 점을 돌려준다.
 */
export function dynamicPoint(base, cursor, lock = {}) {
  const len = lock.length ?? dist(base, cursor);
  const ang = lock.angle ?? angleOf(sub(cursor, base));
  return add(base, polar(len, ang));
}
