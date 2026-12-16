// 3차 C: 수식 파서·계산기 — 정상 식, 잘못된 입력, XSS 문자열, 한도(길이·토큰·깊이·걸음·글 결과).
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { compileFormula, parseFormula, evaluateFormula, tokenize, referencedProps, FormulaError, LIMITS, FUNCTION_NAMES } from '../../../web/js/db/formula.js';

const run = (src, props = {}, now = new Date(2026, 9, 24, 9, 0)) => {
  const c = compileFormula(src);
  if (c.error) throw new FormulaError(c.error);
  return evaluateFormula(c.ast, { prop: (n) => props[n] ?? null, now: () => now });
};
const payload = '<script>alert("XSS")</script><img src=x onerror=alert(1)>';

test('arithmetic, precedence, comparison and logic', () => {
  assert.equal(run('1 + 2 * 3'), 7);
  assert.equal(run('(1 + 2) * 3'), 9);
  assert.equal(run('10 % 4 - -1'), 3);
  assert.equal(run('2 > 1 && !(1 == 2)'), true);
  assert.equal(run('1 = 1 and not false'), true);
  assert.equal(run('true ? "가" : "나"'), '가');
  assert.equal(run('null || "기본"'), '기본');
  assert.equal(run('.5 + 1e2'), 100.5);
});

test('prop, if, text and list functions', () => {
  const p = { 상태: '완료', 점수: '7', 태그: ['a', 'b'], 이름: '가을' };
  assert.equal(run('if(prop("상태") == "완료", "✓", "")', p), '✓');
  assert.equal(run('prop("점수") * 2', p), 14);
  assert.equal(run('length(prop("태그"))', p), 2);
  assert.equal(run('contains(prop("태그"), "b")', p), true);
  assert.equal(run('join(prop("태그"), "/")', p), 'a/b');
  assert.equal(run('concat(prop("이름"), "-", 1)', p), '가을-1');
  assert.equal(run('upper("abc") + lower("DEF")'), 'ABCdef');
  assert.equal(run('replace("a-b-c", "-", "+")'), 'a+b+c');
  assert.equal(run('slice("가나다라", 1, 3)'), '나다');
  assert.equal(run('round(3.14159, 2)'), 3.14);
  assert.equal(run('sum(1, 2, prop("점수"))', p), 10);
  assert.equal(run('empty(prop("없음"))', p), true);
  assert.equal(run('prop("없음")', p), null);
  assert.equal(run('toNumber("abc")'), null);
});

test('date functions', () => {
  assert.equal(run('dateBetween("2026-10-30", "2026-10-24", "days")'), 6);
  assert.equal(run('dateAdd("2026-01-31", 1, "months")'), '2026-02-28');
  assert.equal(run('dateAdd("2026-10-24", 2, "weeks")'), '2026-11-07');
  assert.equal(run('year("2026-10-24") * 100 + month("2026-10-24")'), 202610);
  assert.equal(run('dateEnd("2026-10-24/2026-10-30")'), '2026-10-30');
  assert.equal(run('dateStart(prop("기간"))', { 기간: '2026-10-24/2026-10-30' }), '2026-10-24');
  assert.equal(run('today()'), '2026-10-24');
  assert.throws(() => run('dateAdd("어제", 1, "days")'), /날짜/u);
  assert.throws(() => run('dateAdd("2026-10-24", 1, "eons")'), /단위/u);
});

test('결함 찾기 2026-11-19: 달 끝 넘침·현지 now·온 달/해 세기·소수 반올림 경계', () => {
  // 달·해를 더해 없는 날이 되면 그 달 말일(1월 31일 + 1달 = 2월 말일)
  assert.equal(run('dateAdd("2024-01-31", 1, "months")'), '2024-02-29');
  assert.equal(run('dateAdd("2026-03-31", -1, "months")'), '2026-02-28');
  assert.equal(run('dateAdd("2026-08-31", 1, "달")'), '2026-09-30');
  assert.equal(run('dateAdd("2024-02-29", 1, "years")'), '2025-02-28');
  assert.equal(run('dateAdd("2026-01-15", 13, "months")'), '2027-02-15');
  // now() 는 today() 와 같은 현지 날짜 — 현지 00:30 이면 UTC 로는 전날일 수 있다
  const early = new Date(2026, 9, 24, 0, 30);
  assert.equal(run('dateStart(now())', {}, early), '2026-10-24');
  assert.equal(run('dateBetween(now(), today(), "days")', {}, early), 0);
  assert.equal(Date.parse(run('now()', {}, early)), early.getTime());
  // 온 달·온 해만 센다(경계만 넘은 것은 0)
  assert.equal(run('dateBetween("2026-01-01", "2025-12-31", "years")'), 0);
  assert.equal(run('dateBetween("2026-01-01", "2025-12-31", "months")'), 0);
  assert.equal(run('dateBetween("2025-12-31", "2026-01-01", "years")'), 0);
  assert.equal(run('dateBetween("2025-12-31", "2026-01-01", "months")'), 0);
  assert.equal(run('dateBetween("2026-03-15", "2026-01-20", "months")'), 1);
  assert.equal(run('dateBetween("2026-01-20", "2026-03-15", "months")'), -1);
  assert.equal(run('dateBetween("2026-03-20", "2026-01-20", "months")'), 2);
  assert.equal(run('dateBetween("2027-01-01", "2025-06-30", "years")'), 1);
  assert.equal(run('dateBetween("2026-02-28", "2026-01-31", "months")'), 1); // 1월 31일 + 1달 = 2월 28일
  // 소수로 쓴 값 그대로 반올림(1.005 의 둘째 자리 = 1.01)
  assert.equal(run('round(1.005, 2)'), 1.01);
  assert.equal(run('round(2.675, 2)'), 2.68);
  assert.equal(run('round(1.45, 1)'), 1.5);
  assert.equal(run('round(2.5)'), 3);
  assert.equal(run('round(1234.5678, 2)'), 1234.57);
});

test('XSS strings stay plain values (no evaluation, no markup)', () => {
  assert.equal(run('prop("x")', { x: payload }), payload);
  assert.equal(run(JSON.stringify(payload)), payload);
  assert.equal(run('concat(prop("x"), "!")', { x: payload }), `${payload}!`);
  const c = compileFormula(`"${'<img src=x onerror=alert(1)>'}" + prop("javascript:alert(1)")`);
  assert.ok(c.ast);
  assert.equal(evaluateFormula(c.ast, { prop: () => null }), '<img src=x onerror=alert(1)>');
});

test('malformed input returns a Korean error and never throws from compileFormula', () => {
  const bad = ['', '   ', '1 +', '(1', '1)', '"닫히지 않음', "'a", 'prop(', 'prop()', 'prop("a", "b")', 'prop(1)', 'prop(prop("a"))',
    'foo(1)', 'abc', '1 ? 2', '1 2', ',', '@', '#', '$', '`x`', '{}', '[1]', 'a.b', '\\', '=>', '1 +* 2', 'if()', 'if(1)', 'sum()', '1e999',
    'constructor("x")', '__proto__(1)', 'eval("1")', 'Function("return 1")', 'toString()', 'hasOwnProperty("a")', 'this', 'globalThis', 'window.alert(1)',
    'prop("a")["constructor"]', 'process.exit()', 'import("x")', 'new Date()', '1; 2', '/* */ 1', '// 1', '\u0000', '‮1'];
  for (const src of bad) {
    const c = compileFormula(src);
    assert.ok(c.error, `잘못된 식이 통과함: ${JSON.stringify(src)}`);
    assert.equal(c.ast, undefined);
    assert.equal(typeof c.error, 'string');
    assert.match(c.error, /[가-힣]/u, `한국어 오류가 아님: ${c.error}`);
  }
  for (const v of [null, undefined, 1, {}, [], () => 1]) assert.ok(compileFormula(v).error);
});

test('function table is a Map: prototype names are unknown functions', () => {
  for (const name of ['constructor', '__proto__', 'toString', 'valueOf', 'hasOwnProperty', 'eval', 'Function']) {
    assert.ok(!FUNCTION_NAMES.includes(name));
    assert.match(compileFormula(`${name}(1)`).error, /모르는 함수/u);
  }
  // 손으로 만든 나무도 모르는 함수는 거절
  assert.throws(() => evaluateFormula({ k: 'call', f: 'constructor', args: [] }), /모르는 함수/u);
  assert.throws(() => evaluateFormula({ k: 'weird' }), /잘못된 식/u);
});

test('limits: length, tokens, depth, steps, text size, division by zero, non-finite', () => {
  assert.match(compileFormula('1'.repeat(LIMITS.source + 1)).error, /너무 길/u);
  assert.match(compileFormula(Array(LIMITS.tokens).fill('1').join('+')).error, /토큰/u);
  assert.match(compileFormula('('.repeat(LIMITS.depth + 1) + '1' + ')'.repeat(LIMITS.depth + 1)).error, /깊/u);
  assert.match(compileFormula('-'.repeat(60) + '1').error, /깊/u);
  assert.match(compileFormula('if('.repeat(45) + '1' + ', 1)'.repeat(45)).error, /깊/u);
  assert.ok(compileFormula('('.repeat(30) + '1' + ')'.repeat(30)).ast, '보통 깊이는 받아야 함');
  assert.equal(run(Array(200).fill('1').join(' + ')), 200, '긴 덧셈 줄은 깊이로 세지 않음');
  const big = 'x'.repeat(6000);
  assert.throws(() => run('prop("a") + prop("a")', { a: big }), /너무 길/u);
  assert.throws(() => run('replace(prop("a"), "x", "xxxxxxxx")', { a: big }), /너무 길/u);
  assert.throws(() => run('concat(prop("a"), prop("a"))', { a: big }), /너무 길/u);
  assert.throws(() => run('1 / 0'), /0으로/u);
  assert.throws(() => run('1 % 0'), /0으로/u);
  assert.throws(() => run('1e308 * 10'), /숫자 범위/u);
  assert.throws(() => run('"가" * 2'), /숫자가 아닌/u);
  assert.throws(() => run('prop("a") * 2', { a: { toString() { return '1'; } } }), FormulaError);
  // 계산 걸음 한도: 목록이 큰 sum 은 걸음이 아니라 값 개수라 끝난다, 깊게 반복되는 if 는 한도로 끊긴다
  assert.equal(run('sum(prop("l"))', { l: Array(1000).fill(1) }), 1000);
  const many = Array(LIMITS.tokens / 2 - 1).fill('1').join('+');
  assert.equal(run(many), LIMITS.tokens / 2 - 1);
});

test('referencedProps and tokenize positions', () => {
  assert.deepEqual([...referencedProps(parseFormula('prop("a") + if(prop("b"), prop("c"), 1)'))].sort(), ['a', 'b', 'c']);
  assert.throws(() => tokenize('1 @ 2'), /2번째 글자|3번째 글자/u);
  assert.equal(compileFormula('1+1'), compileFormula('1+1'), '같은 식은 캐시');
});

test('formula module does not use eval, Function or dynamic import', async () => {
  const src = await readFile(new URL('../../../web/js/db/formula.js', import.meta.url), 'utf8');
  const code = src.replace(/\/\/.*$/gmu, '');
  assert.doesNotMatch(code, /\beval\s*\(|new\s+Function|\bFunction\s*\(|import\s*\(|setTimeout\s*\(\s*['"`]/u);
});
