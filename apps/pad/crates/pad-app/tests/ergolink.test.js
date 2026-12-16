// R0726 연동 1단계: 영역 [링크 복사] 글 만들기(ergolink.js) — 링크 글자는 껍데기가 만들고 여기는 감싸기만 한다.
const test = require('node:test');
const assert = require('node:assert/strict');
const L = require('../web/ergolink.js');

test('이름표는 결과 첫 줄(길면 자름), 없으면 영역 이름', () => {
  assert.equal(L.labelOf('\n  d = 42.3 mm \nx', '수식 영역 1'), 'd = 42.3 mm');
  assert.equal(L.labelOf('', '수식 영역 1'), '수식 영역 1');
  assert.equal(L.labelOf(undefined, undefined), '패드 영역');
  const long = L.labelOf('가'.repeat(100), 'x');
  assert.equal([...long].length, 60);
  assert.ok(long.endsWith('…'));
});
test('마크다운 링크: 이름의 대괄호·역슬래시와 제목의 따옴표를 이스케이프한다', () => {
  assert.equal(L.mdLink('a [b] \\ c', 'ergo://pad/a.odpad#r1', '패드 "x"'), '[a \\[b\\] \\\\ c](ergo://pad/a.odpad#r1 "패드 \\"x\\"")');
  assert.equal(L.mdLink('   ', 'ergo://pad/a.odpad'), '[링크](ergo://pad/a.odpad)');
  // 값에 든 마크다운 기호도 이스케이프(수식·굵게·밑줄·취소선으로 읽히지 않게)
  assert.equal(L.mdLink('d = 50 mm a_b *c* `x` $y$ ~z~', 'ergo://pad/a.odpad#r1'), '[d \\= 50 mm a\\_b \\*c\\* \\`x\\` \\$y\\$ \\~z\\~](ergo://pad/a.odpad#r1)');
});
test('영역 링크: 껍데기 명령에 문서 경로·영역 id 를 주고 이름표 + 날짜 제목으로 감싼다', async () => {
  const calls = [];
  const invoke = async (cmd, args) => { calls.push([cmd, args]); return 'ergo://pad/%EC%B6%95/a.odpad#r12'; };
  const text = await L.regionLink({ invoke, path: '/sync/pad/축/a.odpad', region: 'r12', label: 'd = 42.3 mm', now: new Date(2026, 11, 4, 9, 0) });
  assert.equal(text, '[d \\= 42.3 mm](ergo://pad/%EC%B6%95/a.odpad#r12 "패드 2026-12-04")');
  assert.deepEqual(calls, [['ergo_link_of', { path: '/sync/pad/축/a.odpad', region: 'r12' }]]);
  await assert.rejects(L.regionLink({ invoke: async () => { throw '패드 폴더 밖 계산서에는 링크를 만들 수 없어요'; }, path: 'x', region: 'r1', label: 'a' }), /밖/);
});
test('패드 폴더를 안 정했으면 [링크 복사] 를 끈다(이유 글 그대로)', async () => {
  assert.equal(await L.probeOff(async () => { throw L.FOLDER_UNSET; }), '패드 폴더 설정 뒤에 쓸 수 있어요');
  assert.equal(await L.probeOff(async () => { throw '패드 폴더 밖 계산서에는 링크를 만들 수 없어요'; }), null, '폴더는 정해져 있다');
  assert.equal(await L.probeOff(async () => 'ergo://pad/probe.odpad'), null);
});

// R0726 연동 2단계 — 이름표 규칙은 Rust `peek_label` 과 같은 입력으로 맞댄다(노트 카드가 두 글자를 맞대 '값 바뀜' 을 가린다)
test('이름표 규칙은 Rust peek_label 과 공용 시험 입력이 같은 답을 낸다', () => {
  const rows = JSON.parse(require('node:fs').readFileSync(require('node:path').join(__dirname, 'peek_label_vectors.json'), 'utf8'));
  assert.ok(rows.length >= 10);
  for (const r of rows) assert.equal(L.labelOf(r.text, 'NAME'), r.label ?? 'NAME', JSON.stringify(r.text));
});
test('[허브 할 일 만들기]: 링크는 ergo_link_of 가 만들고 ergo_task_new 에 제목·링크(이름표)를 준다', async () => {
  const calls = [];
  const invoke = async (cmd, args) => { calls.push([cmd, args]); return cmd === 'ergo_link_of' ? 'ergo://pad/a.odpad#r1' : 'tabc12345'; };
  const id = await L.hubTask({ invoke, path: '/p/a.odpad', region: 'r1', label: 'd = 42.3 mm', title: '  축 지름 확인  ' });
  assert.equal(id, 'tabc12345');
  assert.deepEqual(calls, [['ergo_link_of', { path: '/p/a.odpad', region: 'r1' }], ['ergo_task_new', { title: '축 지름 확인', note: '', links: [{ uri: 'ergo://pad/a.odpad#r1', title: 'd = 42.3 mm' }] }]]);
  calls.length = 0;
  await L.hubTask({ invoke, path: '/p/a.odpad', region: 'r1', label: 'd = 42.3 mm', title: '   ' });
  assert.equal(calls[1][1].title, 'd = 42.3 mm', '제목을 비우면 이름표가 제목');
  await assert.rejects(L.hubTask({ invoke: async () => { throw '패드 폴더 밖'; }, path: 'x', region: 'r', label: 'a', title: 't' }), /밖/);
});
