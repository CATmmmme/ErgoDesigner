// 도형 저장소: 선·호·원·치수. 도형마다 안정 id(한 번 준 id 는 되돌리기로 지워져도 다시 쓰지 않는다).
import { add, angleOf, dist, polar, sub } from './geom.js';

export const line = (p1, p2) => ({ type: 'line', p1, p2 });
/** 호: 중심, 반지름, 시작각(도), 부호 있는 sweep(도, 반시계 +). */
export const arc = (c, r, start, sweep) => ({ type: 'arc', c, r, start, sweep });
export const circle = (c, r) => ({ type: 'circle', c, r });
/** 정렬 치수: 잰 두 점 p1,p2 와 치수선이 지나는 점 at. */
export const dimension = (p1, p2, at) => ({ type: 'dim', p1, p2, at });

export const arcEnds = (s) => [add(s.c, polar(s.r, s.start)), add(s.c, polar(s.r, s.start + s.sweep))];
/** 치수 값 = 잰 두 점 사이 거리(참조 치수의 측정값). */
export const dimValue = (s) => dist(s.p1, s.p2);
/** 호 세 점(중심, 시작점, 끝점; 반시계)으로 만든 호. */
export function arcFromPoints(c, s, e) {
  const a1 = angleOf(sub(s, c));
  let sweep = angleOf(sub(e, c)) - a1;
  if (sweep <= 0) sweep += 360;
  return arc(c, dist(c, s), a1, sweep);
}

export class Drawing {
  constructor() {
    this.shapes = new Map();
    this.counter = 0;
    this.undoStack = [];
  }
  add(shape) {
    this.undoStack.push(new Map(this.shapes));
    const id = `S${++this.counter}`;
    this.shapes.set(id, Object.freeze({ ...shape }));
    return id;
  }
  remove(id) {
    if (!this.shapes.has(id)) return false;
    this.undoStack.push(new Map(this.shapes));
    this.shapes.delete(id);
    return true;
  }
  undo() {
    const prev = this.undoStack.pop();
    if (!prev) return false;
    this.shapes = prev;
    return true;
  }
  list() {
    return [...this.shapes.entries()].map(([id, shape]) => ({ id, ...shape }));
  }
}
