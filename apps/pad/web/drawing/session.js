// 명령 진행기: LINE · CIRCLE · ARC · DIMENSION. 입력은 글(명령줄·동적 입력칸) 또는 {point}(클릭, 스냅·추적 적용 뒤).
// 같은 feed 하나를 명령줄과 커서 옆 입력칸이 함께 쓴다(결과 동일).
import { dist, polar, add } from './geom.js';
import { resolveCommand } from './hangul.js';
import { InputError, looksLikeCoordinate, parseCoordinate } from './input.js';
import { arcFromPoints, circle, dimension, line } from './shapes.js';

const PROMPTS = {
  line: ['첫 점', '다음 점 (Enter 로 끝)'],
  circle: ['중심', '반지름 또는 원 위의 점'],
  arc: ['중심', '시작점', '끝점 (반시계)'],
  dimension: ['첫 치수 위치', '둘째 치수 위치', '치수선 위치'],
};

export class Session {
  /** relativeDefault: 동적 입력처럼 둘째 점부터 상대가 기본인가. */
  constructor(drawing, { relativeDefault = false } = {}) {
    this.drawing = drawing;
    this.relativeDefault = relativeDefault;
    this.command = null;
    this.points = [];
    this.lastPoint = null;
    this.lastCommand = null;
    this.trackAngle = null; // 추적 중인 방향(도). 길이만 입력하면 이 방향으로 간다.
    this.message = '';
    this.created = []; // 이번 명령 안에서 만든 도형 id
  }
  get prompt() { return this.command ? PROMPTS[this.command][Math.min(this.points.length, PROMPTS[this.command].length - 1)] : '명령'; }
  get active() { return this.command !== null; }

  cancel() { this.command = null; this.points = []; this.trackAngle = null; this.created = []; this.message = ''; }

  feed(input) {
    try {
      this.message = '';
      if (typeof input === 'string') return this.#text(input);
      return this.#point(input.point);
    } catch (err) {
      if (!(err instanceof InputError)) throw err;
      this.message = err.message; // 상태·도형은 바뀌지 않는다
      return null;
    }
  }

  #text(raw) {
    const t = raw.trim();
    if (!this.command) {
      if (t === '') return this.lastCommand ? this.#start(this.lastCommand) : null; // 빈 Enter = 직전 명령 반복
      const [head, ...rest] = t.split(/\s+/);
      const name = resolveCommand(head);
      if (!name) throw new InputError(`모르는 명령: ${head}`);
      if (name === 'undo') { this.drawing.undo(); return name; }
      this.#start(name);
      for (const tok of rest) this.feed(tok); // 한 줄에 이어 친 입력은 차례로
      return name;
    }
    if (t === '') return this.#finish();
    if (looksLikeCoordinate(t)) return this.#point(parseCoordinate(t, this.lastPoint ?? [0, 0], { relative: this.relativeDefault && this.lastPoint !== null }));
    const n = Number(t);
    if (!Number.isFinite(n) || n <= 0) throw new InputError(`입력 오류: '${raw}'`);
    // 숫자 하나: 원은 반지름, 선은 추적 방향으로 길이
    if (this.command === 'circle' && this.points.length === 1) return this.#commit(circle(this.points[0], n));
    if (this.command === 'line' && this.lastPoint && this.trackAngle !== null) return this.#point(add(this.lastPoint, polar(n, this.trackAngle)));
    throw new InputError(`입력 오류: '${raw}'`);
  }

  #start(name) { this.command = name; this.points = []; this.created = []; this.lastCommand = name; return name; }

  #finish() {
    const done = this.created;
    this.command = null; this.points = []; this.trackAngle = null; this.created = [];
    return done;
  }

  #commit(shape) {
    const id = this.drawing.add(shape);
    this.created.push(id);
    if (this.command !== 'line') this.#finish();
    return id;
  }

  #point(p) {
    if (!this.command) throw new InputError('명령을 먼저 입력하세요');
    const pts = this.points;
    if (this.command === 'circle' && pts.length === 1) this.#radius(pts[0], p); // 검증 먼저, 실패하면 상태 그대로
    this.lastPoint = p;
    if (this.command === 'line') {
      const id = pts.length ? this.#commit(line(pts[pts.length - 1], p)) : null;
      pts.push(p);
      return id;
    }
    if (this.command === 'circle' && pts.length === 1) return this.#commit(circle(pts[0], this.#radius(pts[0], p)));
    pts.push(p);
    if (this.command === 'arc' && pts.length === 3) return this.#commit(arcFromPoints(...pts));
    if (this.command === 'dimension' && pts.length === 3) return this.#commit(dimension(...pts));
    return null;
  }

  #radius(c, p) {
    const r = dist(c, p);
    if (!(r > 0)) throw new InputError('반지름은 0 보다 커야 합니다');
    return r;
  }
}
