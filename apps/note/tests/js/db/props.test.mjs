// 3차 C: 속성 종류·관계 값·계산 속성·설정 파일·인라인 YAML 되쓰기 — 잘못된 입력과 XSS.
import test from 'node:test';
import assert from 'node:assert/strict';
import { parseLinkList, formatLinkList, coerceValue, safeUrl, computeRows, computedError, parseDateValue, formatDateValue, normalizeProperty, guessType, autoColor, COLORS } from '../../../web/js/db/props.js';
import { normalizeConfig, parseConfig, stringifyConfig, inferConfig, viewSpec, starterConfig, schemaOf, configPath, CONFIG_NAME } from '../../../web/js/db/dbconfig.js';
import { parseDBSpec, stringifyDBSpec } from '../../../web/js/db/dbspec.js';
import { renameFrontmatterKey, readFrontmatterKey } from '../../../web/js/db/frontmatter.js';
import { replaceOdbSource } from '../../../web/js/db/mount.js';

const payload = '<script>alert("XSS")</script><img src=x onerror=alert(1)>';

test('relation values: parseLinkList keeps names, drops broken entries', () => {
  assert.deepEqual(parseLinkList('[[가을]]'), ['가을']);
  assert.deepEqual(parseLinkList(['[[가을|별칭]]', '[[폴더/겨울#제목]]', '봄', '![[그림.png]]']), ['가을', '폴더/겨울', '봄', '그림.png']);
  assert.deepEqual(parseLinkList([`[[${payload}]]`]), [payload], 'XSS 는 이름 글자 그대로(화면은 textContent)');
  const bad = ['[[a]]]]', '[[[[a]]', '[[a\nb]]', 'a\nb', '[[]]', '[[ ]]', '', '   ', 'a|b', '[x]', '\u0000', 'x'.repeat(301), 1, true, null, {}, ['[[a]]'], { toString: () => '[[a]]' }];
  assert.deepEqual(parseLinkList(bad), []);
  assert.deepEqual(parseLinkList(null), []);
  assert.deepEqual(parseLinkList(42), []);
  assert.equal(parseLinkList(Array(900).fill('[[a]]')).length, 500, '목록은 500개까지');
});

test('relation values: formatLinkList refuses link-breaking names', () => {
  assert.deepEqual(formatLinkList(['가을', ' 폴더/겨울 ']), ['[[가을]]', '[[폴더/겨울]]']);
  assert.deepEqual(formatLinkList([payload]), [`[[${payload}]]`]);
  for (const bad of ['', ' ', 'a]]b', '[[a', 'a|b', 'a#b', 'a^b', 'a\nb', 'a\u0007b']) assert.throws(() => formatLinkList([bad]), /링크로 쓸 수 없는/u);
  assert.deepEqual(coerceValue('relation', '[[가]]'), ['[[가]]']);
  assert.throws(() => coerceValue('relation', ['a]]\n---\nx: [[b']), /링크로/u);
});

test('coerceValue and safeUrl per type', () => {
  assert.equal(coerceValue('number', ' 3.5 '), 3.5);
  assert.throws(() => coerceValue('number', '3원'), /숫자/u);
  assert.throws(() => coerceValue('number', '9007199254740993'), /숫자/u);
  assert.equal(coerceValue('checkbox', 'true'), true);
  assert.deepEqual(coerceValue('multi', 'a, b, a,'), ['a', 'b']);
  assert.throws(() => coerceValue('select', 'a\nb'), /한 줄/u);
  assert.equal(coerceValue('date', '2026-10-24/2026-10-30'), '2026-10-24/2026-10-30');
  assert.throws(() => coerceValue('date', '내일'), /YYYY/u);
  assert.throws(() => coerceValue('formula', 1), /계산 값/u);
  assert.equal(formatDateValue('2026-10-24', '2026-10-24'), '2026-10-24');
  assert.deepEqual(parseDateValue('2026-10-24/2026-10-30'), { start: '2026-10-24', end: '2026-10-30' });
  assert.equal(parseDateValue('<b>2026</b>'), null);
  assert.equal(safeUrl('https://example.com/a?b=1'), 'https://example.com/a?b=1');
  assert.equal(safeUrl('mailto:a@b.c'), 'mailto:a@b.c');
  for (const u of ['javascript:alert(1)', 'JAVASCRIPT:alert(1)', ' javascript:alert(1)', 'data:text/html,<script>', 'vbscript:x', 'https://a.b/"onmouseover=alert(1)', 'https://a.b/<script>', '//evil.example', 'file:///C:/x', null, 1])
    assert.equal(safeUrl(u), null, String(u));
});

test('normalizeProperty and guessType', () => {
  assert.equal(normalizeProperty({ name: '@name', type: 'text' }), null);
  assert.equal(normalizeProperty({ name: '', type: 'text' }), null);
  assert.equal(normalizeProperty('x'), null);
  assert.deepEqual(normalizeProperty({ name: '상태', type: 'status' }).options.map((o) => o.group), ['todo', 'doing', 'done']);
  assert.equal(normalizeProperty({ name: 'a', type: 'evil' }).type, 'text');
  assert.equal(normalizeProperty({ name: 'r', type: 'relation', folder: '\\a\\b\\' }).folder, 'a/b');
  const opt = normalizeProperty({ name: 's', type: 'select', options: [{ name: payload, color: 'url(javascript:1)' }, { name: 1 }, 'x', null] });
  assert.ok(opt.options.every((o) => COLORS.includes(o.color)), '색은 10색 이름만');
  assert.equal(guessType([1, 2]), 'number');
  assert.equal(guessType([true, false]), 'checkbox');
  assert.equal(guessType(['2026-10-24', '2026-10-25/2026-10-26']), 'date');
  assert.equal(guessType([['[[a]]'], ['[[b]]']]), 'relation');
  assert.equal(guessType([['a'], ['b']]), 'multi');
  assert.ok(COLORS.includes(autoColor(payload)));
});

test('computeRows: formula, rollup, created/edited, cycles and errors', () => {
  const schema = schemaOf(normalizeConfig({ properties: [
    { name: '점수', type: 'number' },
    { name: '두배', type: 'formula', formula: 'prop("점수") * 2' },
    { name: '네배', type: 'formula', formula: 'prop("두배") * 2' },
    { name: '고리A', type: 'formula', formula: 'prop("고리B")' },
    { name: '고리B', type: 'formula', formula: 'prop("고리A")' },
    { name: '틀림', type: 'formula', formula: 'nope(' },
    { name: '나눔', type: 'formula', formula: '1 / prop("영")' },
    { name: '과목', type: 'relation', folder: '과목' },
    { name: '과목수', type: 'rollup', rollup: { relation: '과목', target: '학점', fn: 'sum' } },
    { name: '과목들', type: 'rollup', rollup: { relation: '과목', target: '@name', fn: 'show' } },
    { name: '만듦', type: 'created' },
    { name: '고침', type: 'edited' },
  ] }));
  const linked = new Map([['과목/수학.md', { path: '과목/수학.md', frontmatter: { 학점: 3 } }], ['과목/국어.md', { path: '과목/국어.md', frontmatter: { 학점: '2' } }]]);
  const rows = [{ path: '학생/가.md', frontmatter: { 점수: 5, 영: 0, 과목: ['[[수학]]', '[[국어]]', '[[없음]]', payload], created: '2026-10-01T08:30' } }];
  const env = { schema, resolve: (t) => ({ 수학: '과목/수학.md', 국어: '과목/국어.md' })[t] ?? null, lookup: (p) => linked.get(p) ?? null, fileMeta: () => ({ mtime: new Date(2026, 9, 24, 10, 5).getTime() }) };
  const [r] = computeRows(rows, env);
  assert.equal(r.computed.두배, 10);
  assert.equal(r.computed.네배, 20);
  assert.equal(r.computed.고리A, '#오류');
  assert.match(computedError(r, '고리A'), /서로를 부르고/u);
  assert.equal(r.computed.틀림, '#오류');
  assert.match(computedError(r, '틀림'), /[가-힣]/u);
  assert.equal(r.computed.나눔, '#오류');
  assert.equal(r.computed.과목수, 5);
  assert.deepEqual(r.computed.과목들, ['수학', '국어']);
  assert.equal(r.computed.만듦, '2026-10-01 08:30');
  assert.equal(r.computed.고침, '2026-10-24 10:05');
  assert.equal(rows[0].computed, undefined, '원본은 그대로');
  assert.equal(computeRows(rows, { schema: new Map() }), rows, '계산 속성이 없으면 그대로');
  // 롤업 대상 관계가 없으면 오류 문구
  const s2 = schemaOf(normalizeConfig({ properties: [{ name: 'x', type: 'rollup', rollup: { relation: '없음', fn: 'count' } }] }));
  assert.match(computedError(computeRows(rows, { schema: s2 })[0], 'x'), /관계/u);
});

test('config file: malicious JSON is normalized, prototype is not polluted', () => {
  const raw = `{"__proto__": {"polluted": 1}, "title": ${JSON.stringify(payload)}, "peek": "javascript:alert(1)", "template": 5,
    "properties": [{"name": "__proto__", "type": "text"}, {"name": "constructor", "type": "formula", "formula": "1"}, {"name": "@path"}, {"name": "a\\nb"}, {"name": "점수", "type": "number"}, {"name": "점수", "type": "text"}, 7, null],
    "views": [{"id": "<b>", "type": "map", "name": ${JSON.stringify(payload)}, "columns": ["점수", "없는열", 5, "__proto__"], "widths": {"점수": -5, "@name": 99999, "없는": 100, "x": "1"},
      "filter": [{"prop": "점수", "op": "eval", "value": 1}, {"prop": "점수", "op": ">", "value": {"$gt": 1}}, {"prop": "없는", "op": "="}], "sort": [{"prop": "점수", "dir": "sideways"}], "group": "없는"}, "x", null],
    "active": "nope"}`;
  const c = parseConfig(raw);
  assert.equal(({}).polluted, undefined);
  assert.equal(Object.prototype.polluted, undefined);
  assert.equal(c.title, payload.slice(0, 200));
  assert.equal(c.peek, 'side');
  assert.equal(c.template, null);
  assert.deepEqual(c.properties.map((p) => p.name).sort(), ['constructor', '점수'].sort().filter((n) => c.properties.some((p) => p.name === n)));
  assert.ok(!c.properties.some((p) => p.name === '__proto__' || p.name.startsWith('@') || p.name.includes('\n')));
  assert.equal(c.properties.filter((p) => p.name === '점수').length, 1);
  const v = c.views[0];
  assert.equal(c.views.length, 1);
  assert.equal(v.type, 'table');
  assert.notEqual(v.id, '<b>');
  assert.deepEqual(v.columns, ['@name', '점수']);
  assert.deepEqual({ ...v.widths }, { 점수: 40, '@name': 2000 });
  assert.deepEqual(v.filter, [{ prop: '점수', op: '>', value: '' }]);
  assert.deepEqual(v.sort, [{ prop: '점수', dir: 'asc' }]);
  assert.equal(v.group, undefined);
  assert.equal(c.active, v.id);
  assert.throws(() => parseConfig('{'), /올바른 JSON/u);
  assert.throws(() => parseConfig('x'.repeat(600 * 1024)), /너무 커요/u);
  assert.throws(() => parseConfig(null), /읽지 못했/u);
  for (const t of ['null', '[]', '1', '"x"', 'true']) assert.equal(parseConfig(t).views.length, 1, t);
  // 저장 → 다시 읽기 같음
  const again = parseConfig(stringifyConfig(c));
  assert.deepEqual(again, c);
  assert.equal(CONFIG_NAME, '_db.json');
  assert.equal(configPath('일/할일'), '일/할일/_db.json');
  assert.equal(configPath(''), '_db.json');
});

test('inferConfig and viewSpec pick sensible types and board/calendar props', () => {
  const notes = [
    { path: 'a.md', frontmatter: { 상태: '진행', 점수: 1, 마감: '2026-10-24', 완료: false, tags: ['x'], 링크: ['[[b]]'] } },
    { path: 'b.md', frontmatter: { 상태: '완료', 점수: 2, 마감: '2026-10-25', 완료: true } },
    { path: 'c.md', frontmatter: { 상태: '진행', 점수: 3, 마감: '2026-10-26', 완료: false } },
  ];
  const c = inferConfig(notes);
  const types = Object.fromEntries(c.properties.map((p) => [p.name, p.type]));
  assert.deepEqual(types, { 상태: 'status', 점수: 'number', 마감: 'date', 완료: 'checkbox', 링크: 'relation' });
  assert.equal(c.properties.find((p) => p.name === '상태').options.find((o) => o.name === '완료').group, 'done');
  const board = viewSpec(c, { ...c.views[0], type: 'board' }, '일');
  assert.equal(board.group, '상태');
  const cal = viewSpec(c, { ...c.views[0], type: 'calendar' }, '일');
  assert.equal(cal.date, '마감');
  const s = starterConfig('새 DB');
  assert.deepEqual(s.views.map((v) => v.type), ['table', 'board']);
  assert.deepEqual(s.properties.map((p) => p.type), ['status', 'date', 'multi']);
});

test('stringifyDBSpec round-trips through parseDBSpec (inline odb write-back)', () => {
  const specs = [
    "source: '일/할 일'\nview: board\ncolumns: ['@name', 상태, 점수]\ngroup: 상태\nfilter:\n  - { prop: 점수, op: '>', value: 1 }\nsort:\n  - { prop: '@name', dir: desc }",
    "source: { folder: '해시', tag: [a, '#b'] }\nview: table\ncolumns: ['@name', \"따옴'표\", '콜론: 값']\nwidths: { '@name': 200 }",
    'view: calendar\ndate: 날짜\ncolumns: [\'@name\']',
  ];
  for (const y of specs) {
    const a = parseDBSpec(y);
    const out = stringifyDBSpec(a);
    assert.deepEqual(parseDBSpec(out), a, out);
  }
  const x = parseDBSpec(`source: ''\nview: table\ncolumns: ['@name']\nfilter:\n  - { prop: '@name', op: contains, value: ${JSON.stringify(payload)} }`);
  const back = parseDBSpec(stringifyDBSpec(x));
  assert.equal(back.filter[0].value, payload);
  assert.doesNotMatch(stringifyDBSpec(x), /\n```/u, '펜스를 닫는 줄이 생기지 않음');
});

test('replaceOdbSource rewrites only the k-th matching fence body', () => {
  const doc = '# 제목\n\n```odb\nview: table\n```\n\n글\n\n```odb\nview: table\n```\n';
  const out = replaceOdbSource(doc, 1, 'view: table', 'view: board\ngroup: 상태');
  assert.equal(out, '# 제목\n\n```odb\nview: table\n```\n\n글\n\n```odb\nview: board\ngroup: 상태\n```\n');
  assert.equal(replaceOdbSource(doc, 0, '없는 원문', 'x'), null);
  const crlf = '```odb\r\nview: table\r\n```\r\n';
  assert.equal(replaceOdbSource(crlf, 0, 'view: table', 'view: list'), '```odb\r\nview: list\r\n```\r\n');
});

test('renameFrontmatterKey changes only the key', () => {
  const t = '---\n상태: 진행\n점수: 2\n---\n상태: 본문은 그대로\n';
  assert.equal(renameFrontmatterKey(t, '상태', '단계'), '---\n단계: 진행\n점수: 2\n---\n상태: 본문은 그대로\n');
  assert.equal(readFrontmatterKey(renameFrontmatterKey(t, '상태', '단계'), '단계'), '진행');
  assert.equal(renameFrontmatterKey(t, '없음', '단계'), t);
  assert.throws(() => renameFrontmatterKey(t, '상태', '점수'), /이미|있어요/u);
  assert.throws(() => renameFrontmatterKey(t, '상태', '@name'));
  assert.equal(renameFrontmatterKey('본문만\n', '상태', '단계'), '본문만\n');
});
