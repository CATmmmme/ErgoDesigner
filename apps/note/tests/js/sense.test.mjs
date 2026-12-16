// 뜻 찾기를 노트 안 찾기에 붙이는 순수 규칙(R0747): 껍데기 호출 껍질(sense.js — 못 쓰면 null·던지지 않음), 글자·뜻 줄 섞기, Ctrl+P 항목(finderItems 의 sense), 문단 끝 줄(sensefind.js).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
import { EditorState, search, SearchQuery, setSearchQuery } from "../../web/vendor/codemirror/codemirror-6.bundle.js";
import { senseNotes, senseDoc, mergeNoteHits, SENSE_ROWS } from "../../web/js/sense.js";
import { finderItems } from "../../web/js/pages/core.js";
import { paragraphEnd, textMatchStarts } from "../../web/js/sensefind.js";

const win = (invoke) => ({ __ergo: { invoke } });

test("단독판(__ergo 없음)·모델 없음·오류·늦은 오류는 모두 null — 던지지 않는다", async () => {
  assert.equal(await senseNotes("축 공진", { w: {} }), null);
  assert.equal(await senseDoc("축 공진", "글", { w: {} }), null);
  assert.equal(await senseNotes("축", { w: win(async () => ({ sense: { status: "off", message: "모델 없음" }, hits: [] })) }), null);
  assert.equal(await senseNotes("축", { w: win(async () => { throw new Error("x"); }) }), null);
  assert.equal(await senseDoc("축", "글", { w: win(async () => ({ status: "off", hits: [] })) }), null);
  assert.equal(await senseDoc("축", "글", { w: win(async () => { throw new Error("x"); }) }), null);
  assert.equal(await senseNotes("  ", { w: win(async () => { throw new Error("부르면 안 됨"); }) }), null);
});

test("ergo_sense_notes: 명령 이름·질문·limit 을 넘기고 partial 도 줄을 쓴다", async () => {
  let got;
  const w = win(async (cmd, args) => { got = [cmd, args]; return { sense: { status: "partial" }, hits: [{ path: "a.md", line: 3, snippet: "s" }, { nope: 1 }] }; });
  const r = await senseNotes("  축 진동 ", { w });
  assert.deepEqual(got, ["ergo_sense_notes", { q: "축 진동", limit: SENSE_ROWS }]);
  assert.deepEqual([...r], [{ path: "a.md", line: 3, snippet: "s" }]);
  assert.equal(r.partial, true, "색인이 도는 중이면 표시를 위해 partial");
});

test("ergo_sense_doc: 글을 보내고 줄 번호가 정수인 것만, 줄 순서로", async () => {
  let got;
  const w = win(async (cmd, args) => { got = [cmd, args]; return { status: "ok", hits: [{ line: 9, snippet: "b" }, { line: 2, snippet: "a" }, { line: null, snippet: "x" }] }; });
  const r = await senseDoc("질문", "본문", { w });
  assert.deepEqual(got, ["ergo_sense_doc", { q: "질문", text: "본문", limit: 20 }]);
  assert.deepEqual(r.map((x) => x.line), [2, 9]);
});

test("mergeNoteHits: 글자 줄은 그대로 '글자'·'글자·뜻', 뜻만 맞은 노트는 덧붙임(중복 없이, 최대 SENSE_ROWS)", () => {
  const sense = [{ path: "b.md" }, { path: "c.md" }, { path: "c.md" }, ...Array.from({ length: 20 }, (_, i) => ({ path: `n${i}.md` }))];
  const { textKinds, extra } = mergeNoteHits(["a.md", "b.md"], sense);
  assert.deepEqual([...textKinds], [["a.md", "글자"], ["b.md", "글자·뜻"]]);
  assert.equal(extra.length, SENSE_ROWS);
  assert.deepEqual(extra.slice(0, 2).map((x) => x.path), ["c.md", "n0.md"]);
  assert.ok(!extra.some((x) => x.path === "b.md"));
});

const src = (sense) => ({
  recent: [], suggest: () => [{ path: "제목.md", name: "제목" }],
  search: () => [{ path: "본문.md", matches: [{ text: "본문 줄", line: 4 }] }],
  fuzzy: () => 0, exists: () => true, sense,
});

test("finderItems: sense 가 null 이면 이전 그대로 — 표시 없음", () => {
  const items = finderItems("축", src(() => null));
  assert.ok(items.every((x) => x.tag === undefined && !x.sense));
  assert.deepEqual(items.map((x) => x.kind), ["page", "page", "create"]);
});

test("finderItems: sense 배열이면 글자 줄에 표시, 뜻만 맞은 줄은 '뜻' 그룹으로 새 페이지 앞에", () => {
  const items = finderItems("축", src(() => [{ path: "본문.md", line: 4 }, { path: "뜻만.md", line: 7, snippet: "축이 떨리는 문단" }, { path: "제목.md", line: 1 }]));
  assert.deepEqual(items.map((x) => [x.path || x.kind, x.tag || ""]), [["제목.md", "글자·뜻"], ["본문.md", "글자·뜻"], ["뜻만.md", "뜻"], ["create", ""]]);
  const s = items.find((x) => x.sense);
  assert.equal(s.line, 7); assert.equal(s.group, "뜻"); assert.equal(s.sub, "축이 떨리는 문단");
  const only = finderItems("축", src(() => [{ path: "뜻만.md", line: 7 }]));
  assert.deepEqual(only.map((x) => x.tag || ""), ["글자", "글자", "뜻", ""]);
  assert.equal(finderItems("축", src(() => [])).filter((x) => x.sense).length, 0);
});

test("finderItems: 빈 질문·> 명령에는 뜻 줄이 끼지 않는다", () => {
  let called = 0;
  finderItems("", { ...src(() => { called++; return []; }), recent: [] });
  finderItems(">정렬", { ...src(() => { called++; return []; }), commands: () => [] });
  assert.equal(called, 0);
});

test("paragraphEnd: 시작 줄에서 빈 줄 앞까지, 문서 끝이면 끝 줄", () => {
  const doc = EditorState.create({ doc: "가\n나\n\n다\n라" }).doc;
  assert.equal(paragraphEnd(doc, 1), 2);
  assert.equal(paragraphEnd(doc, 4), 5);
  assert.equal(paragraphEnd(doc, 3), 3, "빈 줄에서 시작하면 그 줄만");
  assert.equal(paragraphEnd(doc, 99), 5, "범위 밖은 끝 줄로 모은다");
});


const starts = (doc, q, o = {}) => textMatchStarts(EditorState.create({ doc, extensions: [search()] }).update({ effects: setSearchQuery.of(new SearchQuery({ search: q, caseSensitive: !!o.cs, wholeWord: !!o.word, regexp: !!o.re, literal: !!o.literal })) }).state);

test("textMatchStarts: CodeMirror 찾기 질문의 커서로 센다 — 대소문자·낱말·정규식 옵션이 찾기 패널과 같다(Ctrl+F 의 '다 돌았다' 판단)", () => {
  const t = "Foo foo FOO food 비틀림강성 비틀림강성이";
  assert.deepEqual(starts(t, "foo"), [0, 4, 8, 12]);
  assert.deepEqual(starts(t, "foo", { cs: true }), [4, 12]);
  assert.deepEqual(starts(t, "foo", { word: true }), [0, 4, 8]);
  assert.deepEqual(starts(t, "fo+d", { re: true }), [12]);
  assert.deepEqual(starts(t, "비틀림강성", { word: true }), [17], "낱말 단위: '비틀림강성이' 는 빠진다");
  assert.deepEqual(starts(t, "a.(", { re: true }), [], "잘못된 정규식은 일치 없음");
  assert.deepEqual(starts(t, ""), []);
  assert.deepEqual(starts("a.b a-b", "a.b"), [0], "정규식이 아니면 점은 글자 그대로");
});

test("textMatchStarts: CodeMirror 와 같은 표기 — 백슬래시 표기(\\t)와 낱말 상자 경계(R0747 2회차 2·3)", () => {
  const p = "경로 C:\\temp 에 둔 파일\n다른 경로 C:\\temp 도";
  assert.deepEqual(starts(p, "C:\\temp"), [], "CodeMirror 는 \\t 를 탭으로 읽어 이 글에서는 0곳이다");
  assert.deepEqual(starts(p, "C:\\temp", { literal: true }).length, 2, "글자 그대로 상자를 켜면 2곳");
  assert.deepEqual(starts("a\tb", "a\\tb"), [0], "\\t 는 탭 한 칸");
  const m = "M8-1 볼트\nM8-1 다시\n-1 혼자";
  assert.deepEqual(starts(m, "-1", { word: true }), [2, 10, 16], "CodeMirror 는 'M8-1' 안의 '-1' 도 낱말 일치로 센다(예전 자체 셈은 0곳)");
});

await run();
