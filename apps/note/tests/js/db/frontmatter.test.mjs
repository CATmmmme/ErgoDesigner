import test from 'node:test';
import assert from 'node:assert/strict';
import { readFrontmatter, readFrontmatterKey, updateFrontmatter, createVaultEditor } from '../../../web/js/db/frontmatter.js';

const original = '\uFEFF---\r\n# 앞 주석\r\n제목: \'가을 # 1\' # 제목 주석\r\n상태: "진행 중"\r\ntags:\r\n  - 작업 # 목록 주석\r\n  - 중요\r\n\r\n# 다음 속성 설명\r\n점수: 2\r\n---\r\n# 본문\r\n<script>원문</script>\r\n';
test('reads scalar, quoted strings and block list with BOM/CRLF', () => {
  const fm = readFrontmatter(original);
  assert.equal(fm.data.제목, '가을 # 1'); assert.deepEqual(fm.data.tags, ['작업', '중요']); assert.equal(fm.data.점수, 2);
  assert.equal(fm.bom, '\uFEFF'); assert.equal(fm.eol, '\r\n');
});
for (const [key, value] of [['제목', '가을 # 1'], ['상태', '진행 중'], ['tags', ['작업', '중요']], ['점수', 2]]) {
  test(`unchanged ${key}: byte-identical round trip`, () => assert.deepEqual(Buffer.from(updateFrontmatter(original, key, value)), Buffer.from(original)));
}
test('updates only selected scalar; unrelated keys/comments/order/body unchanged', () => {
  const changed = updateFrontmatter(original, '상태', '완료');
  assert.equal(changed, original.replace('상태: "진행 중"', '상태: "완료"'));
});
test('single quote style and inline comment preserved', () => {
  const changed = updateFrontmatter(original, '제목', "새 ' 제목");
  assert.equal(changed, original.replace("제목: '가을 # 1'", "제목: '새 '' 제목'"));
  assert.equal(readFrontmatterKey(changed, '제목'), "새 ' 제목");
});
test('updates block list, retaining comment and all other text', () => {
  const changed = updateFrontmatter(original, 'tags', ['새 값', '#해시', 'a,b']);
  assert.deepEqual(readFrontmatterKey(changed, 'tags'), ['새 값', '#해시', 'a,b']);
  assert.ok(changed.includes('# 목록 주석')); assert.ok(changed.includes('\r\n# 다음 속성 설명\r\n점수: 2\r\n---\r\n# 본문'));
});
test('creates frontmatter when absent, preserving original body and BOM', () => {
  for (const text of ['# 노트\n본문', '\uFEFF본문\r\n', '']) {
    const changed = updateFrontmatter(text, '상태', '할 일');
    assert.equal(readFrontmatterKey(changed, '상태'), '할 일');
    assert.ok(changed.endsWith(text.replace(/^\uFEFF/u, ''))); assert.equal(changed.startsWith('\uFEFF'), text.startsWith('\uFEFF'));
  }
});
test('append key before closing fence without moving existing entries', () => {
  const text = '---\na: 1 # 값\n# 설명\n---\n본문';
  assert.equal(updateFrontmatter(text, '새 값', false), '---\na: 1 # 값\n# 설명\n새 값: false\n---\n본문');
});
test('quoted keys containing colon and escaped apostrophe', () => {
  const text = '---\n"a:b": "이전" # 주석\n\'it\'\'s:key\': 1\n---';
  assert.equal(readFrontmatterKey(updateFrontmatter(text, 'a:b', '다음'), 'a:b'), '다음');
  assert.equal(readFrontmatterKey(updateFrontmatter(text, "it's:key", 2), "it's:key"), 2);
});
test('multiline strings are escaped, not interpreted as YAML structure', () => {
  const value = '줄1\n---\n새키: true\n<script>alert(1)</script>';
  const text = updateFrontmatter('본문', '내용', value);
  assert.equal(readFrontmatterKey(text, '내용'), value); assert.equal(Object.keys(readFrontmatter(text).data).length, 1);
});
test('indentless Obsidian list reads and unchanged output is identical', () => {
  const text = '---\ntags:\n- a\n- b # 주석\n상태: 완료\n---\n내용';
  assert.deepEqual(readFrontmatterKey(text, 'tags'), ['a', 'b']); assert.equal(updateFrontmatter(text, 'tags', ['a', 'b']), text);
});
test('unsupported block scalar/nested object survives editing another key', () => {
  const text = '---\n설명: |\n  여러 줄\n  본문 # 문자\n객체:\n  a: 1\n상태: 이전\n---\n본문';
  assert.ok(readFrontmatter(text).unsupported.설명);
  assert.equal(updateFrontmatter(text, '상태', '새 값'), text.replace('상태: 이전', '상태: "새 값"'));
  assert.throws(() => updateFrontmatter(text, '설명', '대체'), /지원하지/u);
});
test('no frontmatter detected after normal body begins', () => {
  const text = '# 제목\n---\n상태: 본문'; assert.equal(readFrontmatter(text).present, false);
  assert.ok(updateFrontmatter(text, '상태', '메타').endsWith(text));
});
for (const [label, text] of [['duplicate', '---\na: 1\na: 2\n---'], ['unclosed', '---\na: 1'], ['prototype', '---\n__proto__: 1\n---']]) {
  test(`reject ambiguous frontmatter: ${label}`, () => assert.throws(() => updateFrontmatter(text, 'a', 3)));
}
test('reject unsafe values and reserved keys', () => {
  for (const v of [undefined, Infinity, NaN, 9007199254740992, { a: 1 }, [[1]]]) assert.throws(() => updateFrontmatter('', 'a', v));
  assert.throws(() => updateFrontmatter('', '@path', 'x')); assert.throws(() => updateFrontmatter('', '__proto__', 'x'));
});
test('vault editor serializes per-note writes and preserves concurrent unrelated edits', async () => {
  let text = '---\na: 1\nb: 1\n---\n본문'; let writes = 0;
  const edit = createVaultEditor({ async read() { return text; }, async write(_, next) { await new Promise(r => setImmediate(r)); text = next; writes++; } });
  await Promise.all([edit('a.md', 'a', 2, 1), edit('a.md', 'b', 3, 1)]);
  assert.equal(readFrontmatterKey(text, 'a'), 2); assert.equal(readFrontmatterKey(text, 'b'), 3); assert.equal(writes, 2);
});
test('target conflict rejects, then queue recovers', async () => {
  let text = '---\na: 2\n---';
  const edit = createVaultEditor({ async read() { return text; }, async write(_, next) { text = next; } });
  await assert.rejects(edit('a.md', 'a', 3, 1), /다른 편집/u);
  await edit('a.md', 'a', 3, 2); assert.equal(readFrontmatterKey(text, 'a'), 3);
});
test('failed writes do not trigger saved notification; unchanged does not write', async () => {
  let writes = 0, saved = 0;
  const edit = createVaultEditor({ async read() { return '---\na: 1\n---'; }, async write() { writes++; throw new Error('disk full'); } }, { onSaved: () => saved++ });
  await assert.rejects(edit('a.md', 'a', 2, 1), /disk full/u); assert.equal(saved, 0);
  await edit('a.md', 'a', 1, 1); assert.equal(writes, 1); assert.equal(saved, 1);
});
test('vault editor rejects paths outside Markdown vault', async () => {
  const edit = createVaultEditor({ read: () => '', write: () => assert.fail('should not write') });
  for (const path of ['../a.md', 'a/../b.md', '/a.md', 'C:\\a.md', 'a:stream.md', 'a.json']) await assert.rejects(edit(path, 'a', 'x'), /Markdown/u);
});
test('path aliases use the same per-note write queue', async () => {
  let text = '---\na: 1\nb: 1\n---'; const paths = [];
  const edit = createVaultEditor({ async read(path) { paths.push(path); return text; }, async write(_, next) { await new Promise(r => setImmediate(r)); text = next; } });
  await Promise.all([edit('./폴더/a.md', 'a', 2, 1), edit('폴더\\a.md', 'b', 3, 1)]);
  assert.deepEqual(paths, ['폴더/a.md', '폴더/a.md']);
  assert.equal(readFrontmatterKey(text, 'a'), 2); assert.equal(readFrontmatterKey(text, 'b'), 3);
});
