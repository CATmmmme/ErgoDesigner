// 앱 사이 링크 웹 쪽(R0726): 링크 글자 조립·`__ergoLink` 대기열·본문 클릭 → `ergo_open`. 단독판(껍데기 없음)에서는 아무것도 하지 않는다.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { mdLink, noteLabel, headingOf, installErgoLinkQueue, installErgoLinkClicks, linkOf, sameVault, findNote, ergoOutcome, openPadFile, openErgoUri, unescapeLabel } = await import(web("ui/ergolink.js"));

/** 작은 가짜 창: document 는 click 귀 하나와 documentElement.dataset 만 안다 */
function fakeWin(embedded) {
  const calls = [];
  let click = null;
  const w = {
    document: { documentElement: { dataset: {} }, addEventListener: (t, fn, cap) => { if (t === "click") click = { fn, cap }; } },
    fire(target) {
      const ev = { target, prevented: false, stopped: false, preventDefault() { this.prevented = true; }, stopPropagation() { this.stopped = true; } };
      click.fn(ev);
      return ev;
    },
    calls,
  };
  if (embedded) w.__ergo = { invoke: (cmd, args) => { calls.push([cmd, args]); return w.reply ? w.reply(cmd, args) : Promise.resolve(null); } };
  return w;
}
const anchor = (dataset, href = "#") => ({ closest: (sel) => (/ergo-link/.test(sel) ? { dataset, getAttribute: () => href } : null) });

test("mdLink: 이름의 괄호·줄바꿈을 정리하고 이름표는 따옴표 안", () => {
  assert.equal(mdLink("축", "ergo://note/a.md"), "[축](ergo://note/a.md)");
  assert.equal(mdLink("a [b] \\c\n d", "ergo://x/y"), "[a \\[b\\] \\\\c d](ergo://x/y)");
  assert.equal(mdLink("d = 42.3 mm", "ergo://pad/a.odpad#r1", '패드 "2026-12-04"'), '[d \\= 42.3 mm](ergo://pad/a.odpad#r1 "패드 \\"2026-12-04\\"")');
  assert.equal(mdLink("  ", "ergo://x/y"), "[링크](ergo://x/y)");
});

test("noteLabel·headingOf", () => {
  assert.equal(noteLabel("설계/축.md"), "축");
  assert.equal(noteLabel("a.MD"), "a");
  assert.equal(noteLabel("메모"), "메모");
  assert.equal(headingOf("## 하중 조건"), "하중 조건");
  assert.equal(headingOf("# 끝 #"), "끝");
  assert.equal(headingOf("   ### 들여쓴 제목  "), "들여쓴 제목");
  for (const no of ["본문", "#해시태그", "####### 일곱", "    # 코드", "#", "## "]) assert.equal(headingOf(no), null, no);
});

test("__ergoLink 대기열: 준비 전에 온 링크는 쌓았다가 순서대로, 그 뒤는 바로", () => {
  const w = fakeWin(true);
  const q = installErgoLinkQueue(w);
  w.__ergoLink({ path: "a.md" });
  w.__ergoLink({ path: "b.md", heading: "h" });
  const got = [];
  q.ready((v) => got.push(v));
  assert.deepEqual(got, [{ path: "a.md" }, { path: "b.md", heading: "h" }]);
  w.__ergoLink({ path: "c.md" });
  assert.equal(got.length, 3);
  assert.deepEqual(got[2], { path: "c.md" });
});

test("단독판(__ergo 없음): 대기열도 표시도 [링크 복사] 도 없다", async () => {
  const w = fakeWin(false);
  assert.equal(installErgoLinkQueue(w), null);
  assert.equal(w.__ergoLink, undefined);
  installErgoLinkClicks(w, () => assert.fail("알림 없음"));
  assert.equal(w.document.documentElement.dataset.ergoEmbedded, undefined);
  const ev = w.fire(anchor({ ergo: "ergo://note/a.md" }));
  assert.ok(ev.prevented && ev.stopped, "단독판에서도 새 창·이동은 막는다");
  assert.equal(w.calls.length, 0);
  assert.equal(await linkOf(w, "a.md", null), null);
});

test("껍데기 안: 링크를 누르면 ergo_open, 실패는 알림", async () => {
  const w = fakeWin(true);
  const toasts = [];
  installErgoLinkClicks(w, (t, kind) => toasts.push([t, kind]));
  assert.equal(w.document.documentElement.dataset.ergoEmbedded, "1");
  const ev = w.fire(anchor({ ergo: "ergo://hub/task/t-1" }));
  assert.ok(ev.prevented && ev.stopped);
  assert.deepEqual(w.calls, [["ergo_open", { uri: "ergo://hub/task/t-1" }]]);
  // data-ergo 가 없는 카드형 앵커는 href 를 쓴다
  w.fire(anchor({}, "ergo://note/b.md"));
  assert.deepEqual(w.calls[1], ["ergo_open", { uri: "ergo://note/b.md" }]);
  // 링크가 아닌 것을 눌러도 아무 일 없다
  const plain = w.fire({ closest: () => null });
  assert.equal(plain.prevented, false);
  assert.equal(w.calls.length, 2);
  // 거절되면 알림
  w.reply = () => Promise.reject(new Error("패드 폴더 설정 뒤에 쓸 수 있어요"));
  w.fire(anchor({ ergo: "ergo://pad/a.odpad" }));
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(toasts.length, 1);
  assert.match(toasts[0][0], /패드 폴더 설정 뒤에 쓸 수 있어요/);
});

test("linkOf: 껍데기의 ergo_link_of 로만 글자를 만든다(제목은 region)", async () => {
  const w = fakeWin(true);
  w.reply = () => Promise.resolve("ergo://note/a.md");
  assert.equal(await linkOf(w, "a.md", "제목"), "ergo://note/a.md");
  assert.deepEqual(w.calls[0], ["ergo_link_of", { path: "a.md", region: "제목", vault: null }]);
  await linkOf(w, "a.md", "");
  assert.deepEqual(w.calls[1], ["ergo_link_of", { path: "a.md", region: null, vault: null }]);
  await linkOf(w, "a.md", null, "내 볼트"); // 결함 찾기 1회차 1: 볼트 이름을 껍데기에 줘 링크에 싣는다
  assert.deepEqual(w.calls[2], ["ergo_link_of", { path: "a.md", region: null, vault: "내 볼트" }]);
});

test("볼트 확인: 이름이 다르면 거절, 이름 없는 옛 링크는 지금 볼트로(NFC·NFD 무관)", () => {
  assert.equal(sameVault(undefined, "내 볼트"), true);
  assert.equal(sameVault(null, "내 볼트"), true);
  assert.equal(sameVault("", "내 볼트"), true);
  assert.equal(sameVault("내 볼트", "내 볼트"), true);
  assert.equal(sameVault("다른 볼트", "내 볼트"), false);
  assert.equal(sameVault("한글".normalize("NFC"), "한글".normalize("NFD")), true);
  assert.equal(sameVault("a", undefined), false);
  assert.equal(sameVault("  내 볼트 ", "내 볼트"), true, "앞뒤 공백은 무시(2회차 2)");
  assert.equal(sameVault("내 볼트", " 내 볼트\t"), true);
});

test("열기 판정(2회차 2): 이름이 달라도 지금 볼트에 경로가 있으면 열고 알림, 없을 때만 '다른 볼트'", () => {
  assert.deepEqual(ergoOutcome("내 볼트", "내 볼트", true), { open: true, note: null });
  assert.deepEqual(ergoOutcome(undefined, "내 볼트", true), { open: true, note: null }, "옛 링크");
  assert.deepEqual(ergoOutcome("동기화 볼트", "노트 폴더", true), { open: true, note: "링크를 만든 볼트(동기화 볼트)와 지금 볼트 이름이 달라요" });
  assert.deepEqual(ergoOutcome("동기화 볼트", "노트 폴더", false), { open: false, note: "다른 볼트(동기화 볼트)의 노트예요. 그 볼트를 연 뒤에 다시 눌러 주세요." });
  assert.deepEqual(ergoOutcome("내 볼트", "내 볼트", false), { open: false, note: null }, "같은 볼트에 없으면 '없는 노트'(호출자가 알림)");
  assert.deepEqual(ergoOutcome(undefined, "내 볼트", false), { open: false, note: null });
});

test("노트 찾기: 링크는 NFC, 볼트 파일 이름이 NFD 여도 찾는다", () => {
  const nfd = "설계/축.md".normalize("NFD");
  const files = new Map([[nfd, {}], ["a.md", {}]]);
  assert.notEqual(nfd, "설계/축.md");
  assert.equal(findNote(files, "설계/축.md"), nfd);
  assert.equal(findNote(files, "a.md"), "a.md");
  assert.equal(findNote(files, "없음.md"), null);
  assert.equal(findNote(new Map([["설계/축.md", {}]]), nfd), "설계/축.md", "반대로 링크가 NFD 여도");
});

test("트리에서 .odpad 열기(R0746 가7): 탭 안이면 전체 경로로 ergo_open_pad_file, 폴더 밖·다른 확장자는 false", async () => {
  const vault = { _abs: (p) => "/vault/" + p };
  const toasts = [];
  const toast = (...a) => toasts.push(a);
  const w = fakeWin(true);
  w.reply = () => Promise.resolve(true);
  assert.equal(await openPadFile(w, vault, "패드/a.odpad", toast), true);
  assert.deepEqual(w.calls, [["ergo_open_pad_file", { path: "/vault/패드/a.odpad" }]]);
  assert.equal(await openPadFile(w, vault, "패드/A.ODPAD", toast), true, "확장자 대소문자 무관");
  assert.equal(await openPadFile(w, vault, "패드/보드.odboard", toast), true, "프로젝트 보드도 패드 탭에서 연다");
  w.calls.length = 0;
  assert.equal(await openPadFile(w, vault, "패드/a.md", toast), false);
  assert.equal(await openPadFile(w, vault, "패드/a.odpadx", toast), false);
  assert.equal(w.calls.length, 0, "다른 확장자는 껍데기를 부르지 않는다");
  w.reply = () => Promise.resolve(false); // 패드 폴더 밖·미설정
  assert.equal(await openPadFile(w, vault, "x/a.odpad", toast), false);
  w.reply = () => Promise.reject(new Error("탭 없음"));
  assert.equal(await openPadFile(w, vault, "x/a.odpad", toast), false);
  assert.equal(toasts.length, 1);
  assert.match(toasts[0][0], /패드 탭에서 열지 못했어요: 탭 없음/);
  assert.equal(await openPadFile(w, {}, "패드/a.odpad", toast), false, "볼트 경로를 모르면 하지 않는다");
});


test("openErgoUri: 단독판(껍데기 없음)은 던지지 않고 false — 폰 노트 앱(R0746 결함 찾기 1회차 4번)", () => {
  const w = fakeWin(false);
  const toasts = [];
  let carded = 0;
  assert.equal(openErgoUri(w, (t) => toasts.push(t), "ergo://pad/a.odpad", { dataset: {} }, () => { carded++; }), false);
  assert.equal(openErgoUri(w, (t) => toasts.push(t), "ergo://note/a.md", { dataset: {} }, null), false);
  assert.deepEqual([toasts, carded], [[], 0]);
});

test("openErgoUri: 탭 안은 패드·허브는 카드, 노트는 ergo_open", async () => {
  const w = fakeWin(true);
  let carded = 0;
  assert.equal(openErgoUri(w, () => {}, "ergo://pad/a.odpad", { dataset: {} }, () => { carded++; }), true);
  assert.equal(carded, 1);
  assert.equal(openErgoUri(w, () => {}, "ergo://note/a.md", { dataset: {} }, () => { carded++; }), true);
  assert.deepEqual(w.calls, [["ergo_open", { uri: "ergo://note/a.md" }]]);
});

test("unescapeLabel: mdLink 가 붙인 이스케이프를 모두 되돌린다(R0746 가 2회차)", () => {
  for (const name of ["a[b]c", "곱 * 합 _x_", "$5 = 오 ~ 개", "역슬래시 \\ 와 `코드`", "\\n 그대로"]) {
    const m = mdLink(name, "ergo://note/a.md").match(/^\[((?:\\.|[^\[\]\n\\])*)\]/);
    assert.equal(unescapeLabel(m[1]), name.replace(/\s+/g, " ").trim(), name);
  }
  assert.equal(unescapeLabel("a\\b"), "a\\b", "이스케이프가 아닌 \\ 는 건드리지 않는다");
});

await run();
