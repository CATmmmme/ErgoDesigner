// ErgoDesigner 탭 안 종료·업데이트 신호(web/shellquit.js, ergo-shell 결함 찾기 2회차 지적 5·3): 편집 줄이 밀려 있어도 껍데기가 기다리는 5초 안에 답이 간다.
// 실행: node --test crates/pad-app/tests/shellquit.test.js
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const { create, BUSY_MS, MSG_BUSY, MSG_FAILED } = require("../web/shellquit.js");

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const mk = (flush, busyMs = 80) => {
  const reports = [], said = [];
  const quit = create({ flush, report: (k, d) => reports.push([k, d]), say: (t, e) => said.push([t, e]), busyMs });
  return { quit, reports, said };
};

test("golden: 확정이 끝나면 dirty:false 를 답하고 알리지 않는다", async () => {
  const { quit, reports, said } = mk(async () => true);
  await quit();
  assert.deepEqual(reports, [["quit_flush", { dirty: false }]]);
  assert.deepEqual(said, []);
});

test("확정 못 한 글(flush 거짓·예외)은 dirty:true + 이유 + 알림", async () => {
  for (const flush of [async () => false, async () => { throw new Error("boom"); }]) {
    const { quit, reports, said } = mk(flush);
    await quit();
    assert.deepEqual(reports, [["quit_flush", { dirty: true, reason: MSG_FAILED }]]);
    assert.deepEqual(said, [[MSG_FAILED, true]]);
  }
});

test("지적 5: 편집 줄이 밀려 끝나지 않으면 한도에 '처리 중' 으로 dirty:true 를 답한다(말없이 시간 초과되지 않음)", async () => {
  let release;
  const { quit, reports } = mk(() => new Promise((r) => { release = r; }), 60);
  const t0 = Date.now();
  await quit();
  const ms = Date.now() - t0;
  assert.ok(ms >= 50 && ms < 400, `${ms}ms`);
  assert.deepEqual(reports, [["quit_flush", { dirty: true, reason: MSG_BUSY }]]);
  release(true); // 뒤늦게 끝나도 두 번째 답은 없다
  await sleep(30);
  assert.equal(reports.length, 1);
});

test("이유 글은 종료·업데이트 둘 다 맞는다('끝내지 않았습니다' 같은 한쪽 말이 없다)", () => {
  for (const m of [MSG_BUSY, MSG_FAILED]) assert.ok(!/끝내지|종료|업데이트/.test(m), m);
});

test("한도는 껍데기의 답 대기 상한(tray.rs FLUSH_WAIT_MAX_MS)보다 짧다", () => {
  const f = path.join(__dirname, "../../../../../shell/src/tray.rs");
  const m = fs.existsSync(f) ? /FLUSH_WAIT_MAX_MS: u64 = (\d+)/.exec(fs.readFileSync(f, "utf8")) : null;
  if (m) assert.ok(BUSY_MS < Number(m[1]), `${BUSY_MS} < ${m[1]}`); // apps/pad 가 ErgoDesigner 저장소 안에 있을 때(R0738) 껍데기 소스는 저장소 루트 shell/ — 없으면(앱만 내보낸 사본) 건너뜀
  assert.ok(BUSY_MS < 5000);
});

test("지적 3: 겹친 호출은 진행 중인 같은 약속 — flush 한 번·답 한 번, 끝난 뒤 부르면 새로", async () => {
  let n = 0;
  const { quit, reports } = mk(async () => { n++; await sleep(30); return true; });
  const a = quit(), b = quit();
  assert.equal(a, b);
  await Promise.all([a, b]);
  assert.equal(n, 1);
  assert.equal(reports.length, 1);
  await quit();
  assert.equal(n, 2);
});

test("contract: index.html 이 app.js 보다 먼저 shellquit.js 를 불러오고, app.js 의 __ergoQuit 은 이 모듈로 만든다", () => {
  const html = fs.readFileSync(path.join(__dirname, "../web/index.html"), "utf8");
  const i = html.indexOf('src="shellquit.js"'), j = html.indexOf('src="app.js"');
  assert.ok(i > 0 && j > i, "shellquit.js 는 app.js 앞");
  const app = fs.readFileSync(path.join(__dirname, "../web/app.js"), "utf8");
  assert.match(app, /window\.__ergoQuit = padShellQuit\.create\(\{ flush: async \(\) => \{[^}]*padCalcShell\?\.flush\(\)[^}]*flushBoard\(\)/); // 판은 확정 뒤 저장까지(보드 1단계 결함 찾기 1회차 1) · LM 계산 파일도(R0762)
  assert.ok(!/window\.__ergoQuit = async/.test(app), "옛 인라인 처리기(편집 줄 전체를 기다림)가 남았다");
});
