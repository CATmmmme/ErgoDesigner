// 우클릭 메뉴(사용자 2026-10-25 "마우스 우클릭으로도 이것저것 가능하게 해줘(노션처럼)"): 링크 찾기·키보드 이동·기본 메뉴 판단·항목 목록.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const M = await import(web("ctxmenu.js"));

const labels = (items) => items.filter((i) => i && i.label).map((i) => i.label);
const spy = () => {
  const calls = [];
  return { calls, a: new Proxy({}, { get: (_, k) => (...args) => { calls.push([k, ...args]); } }) };
};

// ---------- 링크 찾기 ----------
test("linkAt: [[위키]] 별명·#제목·끼움, 바깥은 null", () => {
  const t = "앞 [[가 노트|별명]] 뒤 ![[그림.png]] [[나#제목]]";
  assert.deepEqual(M.linkAt(t, 4), { kind: "wiki", target: "가 노트", embed: false });
  assert.equal(M.linkAt(t, 0), null);
  assert.equal(M.linkAt(t, t.indexOf("그림") + 1).embed, true);
  assert.equal(M.linkAt(t, t.indexOf("나#") + 1).target, "나#제목");
});
test("linkAt: [글](주소) 는 웹 주소, [글](노트.md) 는 노트, javascript: 는 null", () => {
  assert.deepEqual(M.linkAt("[홈](https://ex.com/a)", 2), { kind: "url", url: "https://ex.com/a" });
  assert.equal(M.linkAt("[가](폴더/가%20나.md)", 1).target, "폴더/가 나");
  assert.equal(M.linkAt("[x](javascript:alert(1))", 1), null);
});
test("linkAt: 맨 주소, 끝 문장부호는 뺀다", () => {
  assert.deepEqual(M.linkAt("보기: https://ex.com/p?q=1.", 8), { kind: "url", url: "https://ex.com/p?q=1" });
});
test("linkCopyText: 위키는 [[ ]], 주소는 그대로", () => {
  assert.equal(M.linkCopyText({ kind: "wiki", target: "가" }), "[[가]]");
  assert.equal(M.linkCopyText({ kind: "url", url: "https://a.b" }), "https://a.b");
  assert.equal(M.linkCopyText(null), "");
});

// ---------- 키보드 ----------
test("navIndex: 아래·위로 돌고 끈 항목은 건너뜀, Home·End", () => {
  const dis = [false, true, false, false];
  assert.equal(M.navIndex(4, 0, "ArrowDown", dis), 2);
  assert.equal(M.navIndex(4, 3, "ArrowDown", dis), 0);
  assert.equal(M.navIndex(4, 0, "ArrowUp", dis), 3);
  assert.equal(M.navIndex(4, 2, "ArrowUp", dis), 0);
  assert.equal(M.navIndex(4, -1, "ArrowDown", dis), 0);
  assert.equal(M.navIndex(4, -1, "ArrowUp", dis), 3);
  assert.equal(M.navIndex(4, 2, "Home", [true, false, false, false]), 1);
  assert.equal(M.navIndex(4, 0, "End", [false, false, false, true]), 2);
  assert.equal(M.navIndex(0, 0, "ArrowDown"), -1);
  assert.equal(M.navIndex(2, 0, "ArrowDown", [false, true]), 0);
});

// ---------- 기본 메뉴 ----------
test("nativeMenuPolicy: Shift 는 늘 기본 메뉴, Tauri 는 글 칸 밖 막음, 브라우저는 그대로", () => {
  assert.equal(M.nativeMenuPolicy({ shift: true, handled: true, tauri: true }), "native");
  assert.equal(M.nativeMenuPolicy({ handled: true }), "block");
  assert.equal(M.nativeMenuPolicy({ tauri: true }), "block");
  assert.equal(M.nativeMenuPolicy({ tauri: true, editable: true }), "pass");
  assert.equal(M.nativeMenuPolicy({}), "pass");
});

// ---------- 편집기 본문 ----------
test("editorMenuItems: 고른 글 없음 → 잘라내기·복사 끔, 서식 없음, 블록 메뉴(손잡이와 같은 일)", () => {
  const { a } = spy();
  const it = M.editorMenuItems({ hasSel: false, link: null, widget: null, col: false, blocks: 1, canTurn: true }, a);
  const l = labels(it);
  assert.ok(it.find((i) => i.label === "잘라내기").disabled);
  assert.ok(it.find((i) => i.label === "복사").disabled);
  assert.ok(!it.find((i) => i.label === "붙여넣기").disabled);
  assert.ok(!l.includes("굵게"));
  for (const k of ["아래에 블록 넣기 (/)", "위에 블록 넣기", "다른 블록으로 바꾸기 ▸", "색 ▸", "복제", "위로", "아래로", "삭제"]) assert.ok(l.includes(k), k);
  assert.ok(it.find((i) => i.label === "삭제").danger);
});
test("editorMenuItems: 고른 글 → 서식(굵게·기울임·취소선·코드·링크) 이 wrap 을 부른다", () => {
  const { a, calls } = spy();
  const it = M.editorMenuItems({ hasSel: true, blocks: 1, canTurn: true }, a);
  for (const k of ["굵게", "기울임", "취소선", "코드", "링크"]) it.find((i) => i.label === k).run();
  assert.deepEqual(calls.map((c) => c[1]), ["bold", "italic", "strike", "code", "link"]);
});
test("editorMenuItems: 링크 위 → 열기·새 탭·복사가 맨 위, 주소는 새 창", () => {
  const { a, calls } = spy();
  const it = M.editorMenuItems({ hasSel: false, link: { kind: "wiki", target: "가" }, blocks: 1 }, a);
  assert.deepEqual(labels(it).slice(0, 3), ["링크 열기", "새 탭에서 열기", "링크 복사"]);
  it.find((i) => i.label === "새 탭에서 열기").run();
  assert.deepEqual(calls[0], ["open", true]);
  const u = M.editorMenuItems({ link: { kind: "url", url: "https://a.b" }, blocks: 1 }, a);
  assert.deepEqual(labels(u).slice(0, 2), ["새 창에서 열기", "링크 복사"]);
});
test("editorMenuItems: 위젯 → 그 위젯 단추·원문 복사, 잘라내기 없음, 블록 일은 그대로", () => {
  const { a } = spy();
  let hit = 0;
  const it = M.editorMenuItems({ widget: { label: "도식", buttons: [{ label: "도식 고치기", run: () => hit++ }] }, blocks: 1, canTurn: false }, a);
  const l = labels(it);
  assert.equal(it[0].header, "도식");
  assert.ok(l.includes("도식 고치기") && l.includes("원문 복사") && l.includes("복제") && l.includes("삭제"));
  assert.ok(!l.includes("잘라내기") && !l.includes("다른 블록으로 바꾸기 ▸"));
  it.find((i) => i.label === "도식 고치기").run();
  assert.equal(hit, 1);
});
test("editorMenuItems: 열 안 블록 → 열 밖으로 꺼내기·양옆 배치 풀기·삭제만", () => {
  const { a, calls } = spy();
  const it = M.editorMenuItems({ col: true, blocks: 0 }, a);
  assert.deepEqual(labels(it), ["열 밖으로 꺼내기", "양옆 배치 풀기", "삭제"]);
  it.find((i) => i.label === "열 밖으로 꺼내기").run();
  it.find((i) => i.label === "양옆 배치 풀기").run();
  it.find((i) => i.label === "삭제").run();
  assert.deepEqual(calls.map((c) => c[0]), ["colOut", "colUnfold", "colRemove"]);
});
test("editorMenuItems: 여러 블록이면 머리에 개수", () => {
  const it = M.editorMenuItems({ blocks: 3 }, spy().a);
  assert.ok(it.some((i) => i.header === "블록 (3개)"));
});

// ---------- 파일·캔버스 ----------
test("fileMenuItems: 열기·새 탭·옆 칸·즐겨찾기·이름·복제·링크·경로·탐색기·휴지통, 없는 동작은 빠짐", () => {
  const { a } = spy();
  const all = labels(M.fileMenuItems({ exists: true, bookmarked: true }, { open: a.open, openTab: a.openTab, openBeside: a.openBeside, bookmark: a.bookmark, rename: a.rename, duplicate: a.duplicate, copyLink: a.copyLink, copyPath: a.copyPath, reveal: a.reveal, trash: a.trash }));
  assert.deepEqual(all, ["열기", "새 탭에서 열기", "옆 칸에 열기", "즐겨찾기에서 빼기", "이름 바꾸기", "복제", "링크 복사", "경로 복사", "탐색기에서 보이기", "휴지통으로"]);
  const few = labels(M.fileMenuItems({ exists: true }, { open: a.open, openTab: a.openTab, copyPath: a.copyPath }));
  assert.deepEqual(few, ["열기", "새 탭에서 열기", "경로 복사"]);
  assert.deepEqual(labels(M.fileMenuItems({ exists: false }, a)), ["경로 복사"]);
});
test("canvasMenuItems: 노트 카드·글 카드·그룹·링크·빈 곳", () => {
  const { a, calls } = spy();
  assert.deepEqual(labels(M.canvasMenuItems({ type: "file" }, 1, a)).slice(0, 2), ["열기", "새 탭에서 열기"]);
  assert.equal(labels(M.canvasMenuItems({ type: "text" }, 1, a))[0], "글 고치기");
  assert.equal(labels(M.canvasMenuItems({ type: "group" }, 1, a))[0], "그룹 이름 바꾸기");
  assert.equal(labels(M.canvasMenuItems({ type: "link" }, 1, a))[0], "새 창에서 열기");
  const many = M.canvasMenuItems({ type: "text" }, 3, a);
  assert.ok(labels(many).includes("지우기 (3개)"));
  many.find((i) => i.label === "색 2").run();
  assert.deepEqual(calls.at(-1), ["color", "2"]);
  many.find((i) => i.label === "색 없음").run();
  assert.deepEqual(calls.at(-1), ["color", null]);
  assert.deepEqual(labels(M.canvasMenuItems(null, 0, a)), ["여기에 글 카드", "노트 카드 넣기", "전체 보기"]);
});

await run();
