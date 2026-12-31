// 자동 연결·자동 분류의 제안 규칙(web/js/suggest.js, 사용자 2026-12-30) — 지어낸 노트로: 비슷한 노트 섞기, 폴더·태그 표, 미리 고르는 기준, 이름 찾기(조사·겹침·표), 관련 노트 절, 태그 더하기·되돌리기
import assert from "node:assert/strict";
import { test, run } from "./harness.mjs";
import { wordIndex, nearest, sortOne, commonTags, namedIn, applyLinks, addTags, dropTags, plainBody, RELATED } from "../../web/js/suggest.js";
import { findMentions, parseNote } from "../../web/js/links.js";

const PUMP = "유압 펌프 압력 배관 누유 점검 오일 온도", GAUGE = "게이지 영점 교정 시편 측정 성적서 표준기";
const notes = new Map([
  ...[1, 2, 3, 4].map((i) => [`설비/펌프 ${i}.md`, `---\ntags: [유압]\n---\n${PUMP} ${i}호기 기록`]),
  ...[1, 2, 3, 4].map((i) => [`시험/교정 ${i}.md`, `---\ntags: [교정, 시험]\n---\n${GAUGE} ${i}회차 기록`]),
  ["새 메모.md", "유압 펌프 배관 누유 점검, 오일 온도 확인"],
  ["짧은 것.md", "펌프"],
  ["딴 이야기.md", "점심 식당 목록과 예약"],
]);
const tagsOf = (p) => parseNote(notes.get(p)).tags.map((t) => t.tag);
const env = { tagsOf, tags: commonTags(tagsOf, notes.keys()), canMove: () => true };
const index = wordIndex(notes);

test("비슷한 노트: 낱말이 겹치는 것만, 자기 자신은 없음", () => {
  const near = nearest(index, "새 메모.md", null);
  assert.equal(near.length, 5);
  assert.ok(near.every((n) => /펌프|짧은/.test(n.path)) && near[0].score === 1, JSON.stringify(near));
  assert.deepEqual(nearest(index, "딴 이야기.md", null), []);
});
test("비슷한 노트: 뜻을 섞으면 낱말이 안 겹치는 노트도 나오고, 볼트에 없는 경로는 버린다", () => {
  const near = nearest(index, "딴 이야기.md", [["시험/교정 1.md", 0.7], ["사라진.md", 0.9], ["설비/펌프 1.md", 0.2]]);
  assert.deepEqual(near.map((n) => n.path), ["시험/교정 1.md", "설비/펌프 1.md"]);
  assert.ok(near[0].score <= 0.3 + 1e-9, "뜻은 0.3 까지만 보탠다");
});
test("분류: 폴더·태그를 표의 몫과 까닭으로, 확실하면 미리 고름", () => {
  const s = sortOne(index, "새 메모.md", null, env);
  assert.equal(s.folders[0].folder, "설비"); assert.ok(s.folderSure);
  assert.deepEqual(s.tags.map((t) => [t.tag, t.sure]), [["유압", true]]);
  assert.ok(s.like.length && s.like.every((p) => p.startsWith("설비/")));
});
test("분류: 글이 거의 없으면 고르지 않은 채, 비슷한 것이 없으면 제안 없음, 이미 맞는 자리면 폴더 제안 없음", () => {
  const s = sortOne(index, "짧은 것.md", null, env);
  assert.ok(s.folders.length && !s.folderSure && s.tags.every((t) => !t.sure));
  assert.equal(sortOne(index, "딴 이야기.md", null, env), null);
  assert.equal(sortOne(index, "설비/펌프 1.md", null, env), null, "폴더도 태그도 그대로면 줄이 없다");
});
test("분류: 옮길 수 없는 폴더는 빼고, 첫째가 빠졌으면 미리 고르지 않는다", () => {
  const s = sortOne(index, "새 메모.md", null, { ...env, canMove: (f) => f !== "설비" });
  assert.ok(!s.folders.some((f) => f.folder === "설비") && !s.folderSure);
});
test("견줄 글: 머리말·태그 글자·링크 폴더는 뺀다", () => {
  assert.equal(plainBody("---\ntags: [유압]\n---\n본문 #유압 [[설비/펌프 1|보기]]").trim().split(/\s+/).join(" "), "본문 펌프 1");
});

const T = (path, ...names) => ({ path, names: names.length ? names : [path.split("/").pop().replace(/\.md$/, "")] });
test("이름: 조사가 붙은 것은 미리 고르고, 긴 낱말 속은 고르지 않으며, 두 글자가 낱말 속이면 버린다", () => {
  const text = "시편 준비를 먼저 하고 펌프장치 옆에서 공구 목록표를 본다. 배관공사";
  const got = namedIn(text, [T("시편 준비.md"), T("공구 목록.md"), T("배관.md"), T("펌프장.md")]);
  assert.deepEqual(got.map((x) => [x.path, x.sure]), [["시편 준비.md", true], ["펌프장.md", false], ["공구 목록.md", false]]);
});
test("이름: 겹치면 긴 이름, 이미 이어진 노트·코드·링크 속은 빼고, 같은 이름이 둘이면 고르지 않음", () => {
  const got = namedIn("펌프 점검표 확인. `교정 기록` [[게이지 표]] 교정 기록", [T("펌프 점검.md"), T("펌프 점검표.md"), T("게이지 표.md"), T("가/교정 기록.md"), T("나/교정 기록.md")], new Set());
  assert.deepEqual(got.map((x) => [x.path, x.sure]), [["펌프 점검표.md", true], ["가/교정 기록.md", false]]);
  assert.deepEqual(namedIn("펌프 점검표", [T("펌프 점검표.md")], new Set(["펌프 점검표.md"])), []);
});
test("이름: 노트마다 첫 자리 하나와 나온 횟수", () => {
  const [m] = namedIn("토크 렌치 · 토크 렌치는 · 토크 렌치", [T("토크 렌치.md")]);
  assert.deepEqual([m.start, m.count], [0, 3]);
});
test("넣기: 그 자리를 링크로, 표 안은 \\|, 별칭은 | 뒤에, 자리가 바뀐 것은 건너뜀", () => {
  const text = "토크 렌치 확인\n\n| 도구 | 렌치표 |\n|---|---|\n";
  const named = namedIn(text, [T("도구/토크 렌치.md"), T("렌치 목록.md", "렌치 목록", "렌치표")]);
  const link = (p) => p.split("/").pop().replace(/\.md$/, "");
  const r = applyLinks(text, named, [], link);
  assert.equal(r.text, "[[토크 렌치]] 확인\n\n| 도구 | [[렌치 목록\\|렌치표]] |\n|---|---|\n");
  assert.deepEqual(parseNote(r.text).links.map((l) => l.target), ["토크 렌치", "렌치 목록"]);
  assert.deepEqual(applyLinks("딴 글", named, [], link), { text: "딴 글", done: [] });
});
test("관련 노트: 없으면 끝에 절을 만들고, 있으면 그 절 끝에 — 코드 속 같은 글은 절로 안 본다", () => {
  const link = (p) => p.replace(/\.md$/, "");
  const one = applyLinks("본문\n", [], ["가.md"], link).text;
  assert.equal(one, `본문\n\n## ${RELATED}\n\n- [[가]]\n`);
  assert.equal(applyLinks(one, [], ["나.md"], link).text, `본문\n\n## ${RELATED}\n\n- [[가]]\n- [[나]]\n`);
  assert.equal(applyLinks(`# ${RELATED}\n\n- [[가]]\n\n# 다음\n글\n`, [], ["나.md"], link).text, `# ${RELATED}\n\n- [[가]]\n- [[나]]\n\n# 다음\n글\n`);
  assert.equal(applyLinks(`본문\r\n`, [], ["가.md"], link).text, `본문\r\n\r\n## ${RELATED}\r\n\r\n- [[가]]\r\n`);
  assert.ok(applyLinks("```\n## " + RELATED + "\n```\n", [], ["가.md"], link).text.endsWith(`\`\`\`\n\n## ${RELATED}\n\n- [[가]]\n`));
});
test("태그: 머리말에 더하고 그대로 되돌림, 본문은 안 건드림", () => {
  for (const text of ["본문\n", "---\ntags: [가]\nicon: 별\n---\n본문\n", "---\ntag: 가\n---\n본문\n", "---\nicon: 별\n---\n본문\n"]) {
    const on = addTags(text, ["유압", "가"]);
    const tags = parseNote(on).tags.map((t) => t.tag);
    assert.ok(tags.includes("유압") && tags.filter((t) => t === "가").length === 1 && on.endsWith("본문\n"), on);
    assert.equal(addTags(on, ["유압"]), on, "이미 있으면 그대로");
    assert.ok(!parseNote(dropTags(on, ["유압"])).tags.some((t) => t.tag === "유압"));
  }
});
test("findMentions 는 나눈 뒤에도 같다", () => {
  assert.deepEqual(findMentions("가나 표\n가나 표", ["가나 표"]), [{ start: 0, end: 4, line: 0 }, { start: 5, end: 9, line: 1 }]);
});

await run();
