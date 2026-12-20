// 작업대 순수 논리 시험(R0716 ②-C): 상태 전이·0건 힌트·조건 밖·표 가르기·증빙 모델·150 ms 동기 제어기·책 찾기·단축키.
// 실행: node --test crates/pad-app/tests/workbench_state.test.js   (DOM 없음 — 화면은 wb_shots.mjs 가 실제 브라우저로 본다)
// 자료는 지어낸 것이다: 형번·수치는 시험용 값이고 카탈로그가 아니다.
const test = require("node:test");
const assert = require("node:assert/strict");
const wb = require("../web/workbench/state.js");

const TOOL = {
  id: "demo", title: "데모 가이드", maker: "시험",
  inputs: [
    { key: "mass", kind: "number", label: "질량", unit: "kg", value: 500 },
    { key: "mode", kind: "choice", label: "방식", unit: "", value: "a", options: [{ value: "a", label: "가로" }, { value: "b", label: "세로" }] },
    { key: "stroke", kind: "number", label: "행정", unit: "mm", value: 1500 },
    { key: "life_h", kind: "number", label: "요구 수명", unit: "h", value: 20000 },
  ],
  workbench: {
    kind: "pick", family: "직선 안내", pick_key: "model",
    facets: [{ key: "series", label: "시리즈", type: "enum" }, { key: "W", label: "레일 폭", type: "range", unit: "mm" }, { key: "C", label: "정격하중", type: "min", unit: "kN" }],
    groups: [
      { id: "load", label: "설치·하중", level: "basic", keys: ["mass", "mode"], enables: ["fs"] },
      { id: "life", label: "수명", level: "more", keys: ["stroke", "life_h"], needs: ["load"], enables: ["life"] },
    ],
    checks: [{ id: "fs", label: "정적 안전율" }, { id: "life", label: "정격수명" }],
    near_by: ["series", "W"],
  },
};
const spec = wb.specOf(TOOL);

test("작업대 절: 있는 도구만 읽는다(없으면 null — 갈림은 자료의 있고 없음)", () => {
  assert.equal(wb.specOf({ id: "x", inputs: [] }), null);
  assert.equal(wb.specOf(null), null);
  assert.equal(spec.kind, "pick");
  assert.equal(spec.family, "직선 안내");
  assert.deepEqual(spec.facets.map((f) => [f.key, f.type, f.unit]), [["series", "enum", ""], ["W", "range", "mm"], ["C", "min", "kN"]]);
  assert.deepEqual(spec.groups.map((g) => [g.id, g.level, g.needs, g.enables]), [["load", "basic", [], ["fs"]], ["life", "more", ["load"], ["life"]]]);
});

test("조건 전이: enum 칩 켜고 끄기·수 칩 바꾸기·지우기, 모르는 키는 지닌다", () => {
  let s = { facets: [], checks: [], groups: [], snapshot: { total: 9 }, extra: 1 };
  s = wb.toggleEnum(s, "series", "SHS");
  s = wb.toggleEnum(s, "series", "HSR");
  assert.deepEqual(s.facets, [{ key: "series", op: "in", values: ["SHS", "HSR"] }]);
  s = wb.toggleEnum(s, "series", "SHS");
  assert.deepEqual(s.facets[0].values, ["HSR"]);
  s = wb.setNumber(s, "W", "le", "34 mm", "mm");
  s = wb.setNumber(s, "W", "ge", "20 mm", "mm"); // 같은 키의 최소·최대는 따로 센다(AND)
  assert.equal(s.facets.length, 3);
  s = wb.setNumber(s, "W", "le", "30 mm", "mm");
  assert.deepEqual(s.facets.filter((f) => f.key === "W").map((f) => [f.op, f.text]), [["le", "30 mm"], ["ge", "20 mm"]]);
  s = wb.setNumber(s, "W", "ge", "  ", "mm"); // 비우면 칩이 빠진다
  assert.equal(s.facets.filter((f) => f.key === "W").length, 1);
  s = wb.toggleEnum(s, "series", "HSR"); // 값이 없어지면 칩이 빠진다(엔진은 빈 values 를 거절)
  assert.deepEqual(s.facets.map((f) => f.key), ["W"]);
  assert.deepEqual(s.snapshot, { total: 9 });
  assert.equal(s.extra, 1);
  assert.deepEqual(wb.removeFacetAt(s, 0).facets, []);
  assert.deepEqual(wb.removeFacetAt(s, 9).facets, s.facets);
  assert.deepEqual(wb.normalize(null), { facets: [], checks: [], groups: [] });
});

test("조건 전이는 원본을 바꾸지 않는다(불변)", () => {
  const before = { facets: [{ key: "series", op: "in", values: ["SHS"] }], checks: [], groups: [] };
  const copy = JSON.stringify(before);
  wb.toggleEnum(before, "series", "HSR");
  wb.setNumber(before, "W", "le", "5 mm", "mm");
  wb.toggleGroup(before, spec, "load", true);
  assert.equal(JSON.stringify(before), copy);
});

test("묶음: 켜면 검토가 켜지고, 먼저 채울 묶음도 따라 켜며, 끄면 기대는 묶음·검토가 걷힌다", () => {
  let s = wb.toggleGroup(wb.empty(), spec, "life", true);
  assert.deepEqual(s.groups, ["load", "life"]);
  assert.deepEqual(s.checks, ["fs", "life"]);
  s = wb.toggleGroup(s, spec, "load", false);
  assert.deepEqual(s.groups, []);
  assert.deepEqual(s.checks, []);
  s = wb.toggleGroup(s, spec, "load", true);
  assert.deepEqual(s.checks, ["fs"]);
  s = wb.toggleGroup(s, spec, "nope", true); // 모르는 묶음은 무시
  assert.deepEqual(s.groups, ["load"]);
  assert.ok(wb.groupOn(s, "load") && !wb.groupOn(s, "life"));
});

test("조건 칩 글: 수 칩은 연산 기호, enum 은 값 목록", () => {
  let s = wb.toggleEnum(wb.empty(), "series", "SHS");
  s = wb.toggleEnum(s, "series", "HSR");
  s = wb.setNumber(s, "W", "le", "34 mm", "mm");
  assert.deepEqual(wb.facetChips(s, spec).map((c) => [c.label, c.text, c.kind]), [["시리즈", "SHS·HSR", "enum"], ["레일 폭", "≤ 34 mm", "number"]]);
});

test("입력 칩: 문서에 직접 넣은 값과 기본값을 가르고, 켠 묶음만 보인다", () => {
  const s = wb.toggleGroup(wb.empty(), spec, "load", true);
  const chips = wb.inputChips(s, spec, [{ pin: "mass", text: "200 kg" }, { pin: "stroke", text: "10 mm" }], TOOL);
  assert.deepEqual(chips.map((c) => [c.key, c.text, c.origin]), [["mass", "200 kg", "direct"], ["mode", "가로", "default"]]); // 수명 묶음은 안 켜서 행정 칩이 없다
  assert.deepEqual(wb.inputChips(wb.empty(), spec, [], TOOL), []);
});

test("0건: 남은 것이 0 일 때만 '이 조건을 빼면 N개' 를 많이 살아나는 차례로, 회색 값은 개수 0", () => {
  const w = { total: 199, left: 0, hints: [{ drop: "facet:W", left: 12 }, { drop: "facet:series", left: 40 }], facet_counts: { series: { SHS: 0, HSR: 7, SR: 0 } } };
  assert.deepEqual(wb.zeroHints(w, spec).map((h) => h.text), ["시리즈 조건을 빼면 40개", "레일 폭 조건을 빼면 12개"]);
  assert.deepEqual(wb.zeroHints({ ...w, left: 5 }, spec), []);
  assert.deepEqual(wb.zeroHints(null, spec), []);
  assert.deepEqual(wb.enumValues(w, "series", ["HSR"]).map((v) => [v.value, v.zero, v.on]), [["SHS", true, false], ["HSR", false, true], ["SR", true, false]]);
  assert.deepEqual(wb.enumValues(w, "nothing", []), []);
  const s = wb.setNumber(wb.toggleEnum(wb.empty(), "series", "SHS"), "W", "le", "5 mm", "mm");
  assert.deepEqual(wb.facetChips(wb.dropKey(s, wb.hintKey(w.hints[0])), spec).map((c) => c.key), ["series"]);
  assert.equal(wb.hintKey({ drop: "other" }), null);
});

test("후보 표: 켠 검토가 있으면 미달은 접고 개수만, 없으면 전부", () => {
  const rows = [{ model: "A", state: "pass" }, { model: "B", state: "fail" }, { model: "C", state: "error" }, { model: "D", state: "none" }, { model: "E", state: "fail" }];
  assert.deepEqual(wb.splitRows({ rows }, ["fs"]).shown.map((r) => r.model), ["A", "C", "D"]);
  assert.equal(wb.splitRows({ rows }, ["fs"]).folded.length, 2);
  assert.equal(wb.splitRows({ rows }, []).shown.length, 5);
  assert.equal(wb.splitRows({ rows }, []).folded.length, 0);
  assert.equal(wb.leftText({ left: 12, pass: 7 }, ["fs"]), "12개 남음 · 충족 7");
  assert.equal(wb.leftText({ left: 199 }, []), "199개 남음");
  assert.equal(wb.leftText(null, []), "");
});

test("칸: 켜지 않은 검토는 skipped(안 봄), 없는 칸도 안 봄", () => {
  const row = { checks: { fs: { status: "pass", text: "6.1 ≥ 2" }, life: { status: "skipped" } } };
  assert.deepEqual(wb.cellOf(row, "fs"), { status: "pass", text: "6.1 ≥ 2" });
  assert.equal(wb.cellOf(row, "life").status, "skipped");
  assert.equal(wb.cellOf({}, "fs").status, "skipped");
});

test("고른 것: 조건 밖이면 어느 조건 때문인지와 가까운 대안, 목록에 없으면 unknown", () => {
  const w = { pick: { model: "M1", state: "out", why: ["facet:W"], near: ["M2", "M3"], row: { model: "M1" } } };
  assert.deepEqual(wb.pickInfo(w, "M1"), { state: "out", why: ["W"], near: ["M2", "M3"], row: { model: "M1" } });
  assert.equal(wb.pickInfo({}, "M1").state, "unknown");
  assert.equal(wb.pickInfo(w, "").state, "none");
});

test("snapshot: 닫을 때의 개수와 안 본 검토만 남기고, 같으면 다시 쓰지 않는다", () => {
  const s = wb.toggleGroup(wb.empty(), spec, "load", true);
  const snap = wb.snapshotOf({ total: 199, left: 12, pass: 7 }, spec, s, "2026-12-02T09:00");
  assert.deepEqual(snap, { total: 199, left: 12, pass: 7, skipped: ["life"], at: "2026-12-02T09:00" });
  assert.equal(wb.needsSnapshot(s, snap), true);
  assert.equal(wb.needsSnapshot({ ...s, snapshot: snap }, { ...snap, at: "later" }), false);
  assert.equal(wb.needsSnapshot({ ...s, snapshot: snap }, { ...snap, left: 11 }), true);
  assert.equal(wb.snapshotText(snap), "후보 199개 가운데 조건에 맞는 12개, 충족 7개");
  assert.equal(wb.snapshotText(null), "");
});

const SEL = (over = {}) => ({ tool_id: "demo", inputs: [{ pin: "mass", text: "200 kg" }], selection: { model: "M1" }, reason: "정적 안전율 여유", workbench: { facets: [{ key: "W", op: "le", text: "30 mm", unit: "mm" }], checks: ["fs"], groups: ["load"], snapshot: { total: 9, left: 4, pass: 3, skipped: ["life"] } }, ...over });
const RES = (calc, items = []) => ({ text: "ok", selector: { validity: "complete", report: { items, ...(calc ? { workbench: calc } : {}) } } });

test("증빙: 조건 칩·고른 것·판정 칩·안 봄·선정 이유, 작업대 절 없는 도구는 null", () => {
  const ev = wb.evidenceOf(SEL(), TOOL, RES({ attrs: { W: 23 }, state: "pass", checks: { fs: { status: "pass", text: "6.1 ≥ 2" }, life: { status: "skipped" } }, skipped: ["life"], outside: [] }));
  assert.equal(ev.model, "M1");
  assert.deepEqual(ev.conditions.map((c) => c.text), ["≤ 30 mm"]);
  assert.deepEqual(ev.judged, [{ id: "fs", label: "정적 안전율", status: "pass", text: "6.1 ≥ 2" }]);
  assert.deepEqual(ev.unseen, ["정격수명"]);
  assert.deepEqual(ev.outside, []);
  assert.equal(ev.reason, "정적 안전율 여유");
  assert.deepEqual(ev.inputs.map((c) => [c.key, c.origin]), [["mass", "direct"], ["mode", "default"]]);
  assert.equal(wb.evidenceOf(SEL(), { id: "plain", inputs: [] }, RES()), null);
});

test("증빙: 위쪽 변수가 바뀌어 고른 것이 조건 밖이 되면 어긴 조건 이름이 나온다", () => {
  const ev = wb.evidenceOf(SEL(), TOOL, RES({ attrs: { W: 40 }, state: "pass", checks: { fs: { status: "pass", text: "x" } }, skipped: ["life"], outside: ["facet:W"] }));
  assert.deepEqual(ev.outside, ["레일 폭"]);
});

test("증빙: 엔진 작업대 절이 없으면 항목 key 의 앞머리로 검토를 가른다(없으면 대기)", () => {
  const items = [{ key: "fs_radial", status: "pass", value_text: "55.8", allowed_text: "≥ 2" }, { key: "fs_axial", status: "fail", value_text: "1.1", allowed_text: "≥ 2" }];
  const ev = wb.evidenceOf(SEL({ workbench: { checks: ["fs", "life"], groups: ["load", "life"], facets: [] } }), TOOL, RES(null, items));
  assert.deepEqual(ev.judged.map((j) => [j.id, j.status]), [["fs", "fail"], ["life", "pending"]]);
  assert.deepEqual(ev.unseen, []);
});

test("증빙: 고른 형번·작업대 상태가 없는 영역도 깨지지 않는다", () => {
  const ev = wb.evidenceOf({ tool_id: "demo", inputs: [], selection: null }, TOOL, null);
  assert.equal(ev.model, "");
  assert.deepEqual(ev.judged, []);
  assert.deepEqual(ev.unseen, ["정적 안전율", "정격수명"]); // 아무 검토도 안 켰다 = 둘 다 안 봄
});

// ---- 150 ms 동기 제어기(가짜 타이머) ----
function rig(over = {}) {
  const timers = [];
  const log = [];
  const emits = [];
  const sync = wb.createSync({
    delay: 150,
    setTimer: (f, ms) => { timers.push({ f, ms, live: true }); return timers.length - 1; },
    clearTimer: (i) => { timers[i].live = false; },
    save: async (s) => { log.push(["save", s]); return true; },
    fetch: async () => { log.push(["fetch"]); return { left: log.length }; },
    emit: (e) => emits.push(e),
    ...over,
  });
  const fire = async () => { const t = timers.filter((x) => x.live).pop(); if (t) { t.live = false; t.f(); } for (let i = 0; i < 6; i++) await new Promise((r) => setImmediate(r)); };
  return { sync, timers, log, emits, fire };
}

test("동기: 150 ms 안의 변경은 하나로 합쳐 save 한 번 뒤 fetch 한 번", async () => {
  const { sync, timers, log, emits, fire } = rig();
  sync.edit({ n: 1 });
  sync.edit({ n: 2 });
  sync.edit({ n: 3 });
  assert.equal(timers.filter((t) => t.live).length, 1);
  assert.equal(timers[0].ms, 150);
  assert.equal(sync.idle, false);
  await fire();
  assert.deepEqual(log, [["save", { n: 3 }], ["fetch"]]);
  assert.ok(emits.some((e) => e.wb));
  assert.equal(emits.at(-1).busy, false);
  assert.equal(sync.idle, true);
});

test("동기: 날아가는 중 온 변경은 끝난 뒤 한 번 더 보내고 낡은 응답은 버린다", async () => {
  let release;
  const gate = new Promise((r) => { release = r; });
  const { sync, log, emits, fire } = rig({
    save: async (s) => { log.push(["save", s]); if (s.n === 1) await gate; return true; },
  });
  sync.edit({ n: 1 });
  const first = fire();
  await new Promise((r) => setImmediate(r));
  sync.edit({ n: 2 }); // 첫 save 가 아직 안 끝났다
  release();
  await first;
  await fire();
  assert.deepEqual(log.filter((l) => l[0] === "save").map((l) => l[1].n), [1, 2]);
  assert.equal(emits.filter((e) => e.wb).length, 1, "첫 저장의 후보 응답은 버려지고 마지막 것만 반영");
});

test("동기: 저장이 실패하면 오류를 알리고 후보를 부르지 않는다", async () => {
  const { sync, log, emits, fire } = rig({ save: async () => false });
  sync.edit({ n: 1 });
  await fire();
  assert.deepEqual(log, []);
  assert.ok(emits.some((e) => e.failed));
});

test("동기: stale_input 은 오류가 아니라 '입력이 바뀜' 표지", async () => {
  const { sync, emits, fire } = rig({ fetch: async () => { throw new Error("stale_input: 입력이 바뀜 — 먼저 계산하세요"); } });
  sync.edit({ n: 1 });
  await fire();
  assert.ok(emits.some((e) => e.stale && /먼저 계산/.test(e.error)));
});

test("동기: flush 는 쉼 없이 보내고 dispose 뒤에는 아무것도 안 낸다", async () => {
  const { sync, log, emits, fire } = rig();
  sync.edit({ n: 1 });
  await sync.flush();
  assert.deepEqual(log, [["save", { n: 1 }], ["fetch"]]);
  const n = emits.length;
  sync.edit({ n: 2 });
  sync.dispose();
  await fire();
  assert.equal(emits.length, n + 1); // edit 가 낸 busy 하나뿐
  assert.deepEqual(log.length, 2);
});

test("동기: refetch 는 저장 없이 후보만 다시 구한다", async () => {
  const { sync, log, emits } = rig();
  await sync.refetch();
  assert.deepEqual(log, [["fetch"]]);
  assert.ok(emits.some((e) => e.wb));
});

// ---- 책 찾기 ----
const PARTS = [
  { id: "mat", title: "재료", entries: [{ value: "ss400", title: "SS400 일반 구조용 강", summary: "가장 흔한 구조용 탄소강" }, { value: "sus304", title: "SUS304", summary: "내식성 오스테나이트 스테인리스" }] },
  { id: "proc", title: "가공", entries: [{ value: "anod", title: "알루미늄 아노다이징", summary: "표면 경화·내식 피막" }] },
  { id: "phys", title: "물리역학", entries: [{ value: "hertz", title: "헤르츠 접촉", summary: "구·원통 접촉 압력과 표면 아래 응력" }] },
];
test("책 찾기: 부를 넘나들고, 낱말은 AND, 제목에 든 것이 앞", () => {
  const idx = wb.bookIndex(PARTS);
  assert.equal(idx.length, 4);
  assert.equal(wb.bookSearch(idx, "").length, 4);
  assert.deepEqual(wb.bookSearch(idx, "내식").map((r) => r.value), ["sus304", "anod"]);
  assert.deepEqual(wb.bookSearch(idx, "내식 스테인리스").map((r) => r.value), ["sus304"]);
  assert.deepEqual(wb.bookSearch(idx, "접촉 응력").map((r) => r.value), ["hertz"]);
  assert.deepEqual(wb.bookSearch(idx, "SUS").map((r) => r.value), ["sus304"]); // 대소문자 무시
  assert.deepEqual(wb.bookSearch(idx, "물리").map((r) => r.value), ["hertz"]); // 부 이름도 찾는다
  assert.deepEqual(wb.bookSearch(idx, "없는말"), []);
  assert.deepEqual(wb.bookSearch(idx, "구조용").map((r) => r.value), ["ss400"]);
  assert.deepEqual(wb.groupByPart(wb.bookSearch(idx, "내식")).map((g) => [g.part, g.items.length]), [["mat", 1], ["proc", 1]]);
  const titleFirst = wb.bookSearch(wb.bookIndex([{ id: "p", title: "부", entries: [{ value: "a", title: "가", summary: "열처리" }, { value: "b", title: "열처리 개요", summary: "" }] }]), "열처리");
  assert.deepEqual(titleFirst.map((r) => r.value), ["b", "a"]);
});

// ---- 단축키 ----
test("단축키: Ctrl+Alt+P 부품 넣기, Ctrl+Alt+B 설계북 열기, 셀렉터 영역의 Enter 는 작업대(글 입력 중이면 아님)", () => {
  const ctx = { hasDoc: true, panelOpen: false, inSelectorRegion: false, inTextField: false };
  const ev = (key, extra = {}) => ({ key, ctrlKey: false, altKey: false, shiftKey: false, metaKey: false, ...extra });
  assert.equal(wb.shortcutOf(ev("p", { ctrlKey: true, altKey: true }), ctx), "parts");
  assert.equal(wb.shortcutOf(ev("B", { ctrlKey: true, altKey: true }), ctx), "book");
  assert.equal(wb.shortcutOf(ev("b", { metaKey: true, altKey: true }), ctx), "book");
  assert.equal(wb.shortcutOf(ev("p", { ctrlKey: true, altKey: true, shiftKey: true }), ctx), null);
  assert.equal(wb.shortcutOf(ev("p", { ctrlKey: true }), ctx), null);
  assert.equal(wb.shortcutOf(ev("Enter"), ctx), null);
  assert.equal(wb.shortcutOf(ev("Enter"), { ...ctx, inSelectorRegion: true }), "workbench");
  assert.equal(wb.shortcutOf(ev("Enter"), { ...ctx, inSelectorRegion: true, inTextField: true }), null);
  assert.equal(wb.shortcutOf(ev("Enter", { ctrlKey: true }), { ...ctx, inSelectorRegion: true }), null);
  assert.equal(wb.shortcutOf(ev("p", { ctrlKey: true, altKey: true }), { ...ctx, hasDoc: false }), null);
  assert.equal(wb.shortcutOf(ev("p", { ctrlKey: true, altKey: true }), { ...ctx, panelOpen: true }), null);
});

test("판정 한 줄: 작업대 영역은 켠 검토만 증빙과 같게, 작업대 없는 도구는 엔진 판정 라벨 그대로", () => {
  const res = RES({ attrs: {}, state: "pass", checks: { fs: { status: "pass", text: "6.1 ≥ 2" }, life: { status: "fail", text: "x" } }, skipped: [], outside: [] });
  res.selector.verdict_label = "부적합"; // 엔진 전체 판정에는 안 본 검토(life)의 미달이 섞여 있다
  const ev = wb.evidenceOf(SEL(), TOOL, res);
  assert.equal(wb.verdictText(SEL(), TOOL, res), ev.judged.map((j) => `${j.label} ${wb.STATUS_TEXT[j.status]}`).join(", "));
  assert.equal(wb.verdictText(SEL(), TOOL, res), "정적 안전율 충족");
  assert.equal(wb.verdictText(SEL({ workbench: { checks: [], facets: [] } }), TOOL, res), "검토 안 함");
  assert.equal(wb.verdictText(SEL(), { id: "plain", inputs: [] }, res), "부적합");
  assert.equal(wb.verdictText(SEL(), { id: "plain", inputs: [] }, null), "판정 전");
});

test("증빙 인쇄: 식 글 조건·입력에는 엔진에 보낸 평가값을 같이 낸다, 수 그대로인 칸은 그대로", () => {
  const sel = SEL({ inputs: [{ pin: "mass", text: "m" }, { pin: "life", text: "30000 h" }], workbench: { facets: [{ key: "W", op: "ge", text: "Creq", unit: "kN" }, { key: "W", op: "le", text: "30 mm", unit: "mm" }], checks: ["fs"], groups: ["load"] } });
  const res = RES({ attrs: {}, state: "pass", checks: {}, skipped: [], outside: [] });
  res.selector.sent = { inputs: { mass: 4000, life: 30000 }, facets: [{ key: "W", op: "ge", value: 400 }, { key: "W", op: "le", value: 30 }] };
  const ev = wb.evidenceOf(sel, TOOL, res);
  assert.deepEqual(ev.conditions.map((c) => c.evaluated), ["400 kN", undefined]);
  assert.equal(ev.inputs.find((c) => c.key === "mass").evaluated, "4,000 kg");
  assert.equal(wb.evidenceOf(sel, TOOL, RES({ attrs: {}, state: "pass", checks: {}, skipped: [], outside: [] })).conditions[0].evaluated, undefined, "보낸 값이 없으면 덧붙이지 않는다");
});

test("증빙 '고른 시점' 줄: 닫을 때 기준·시각을 밝히고 조건 밖이면 낡았을 수 있다고 덧붙인다", () => {
  const snap = { total: 199, left: 10, pass: 7, skipped: [], at: "2026-12-01T15:33" };
  assert.equal(wb.snapshotLine(snap, []), "닫을 때 기준 2026-12-01 15:33 · 후보 199개 가운데 조건에 맞는 10개, 충족 7개");
  assert.match(wb.snapshotLine(snap, ["정격하중"]), /조건이 바뀌어 지금과 다를 수 있음$/);
  assert.equal(wb.snapshotLine(null, []), "");
});

// ---- 계산·조회 도구(③-1) — 자료는 지어낸 것 ----
const CALC = {
  id: "calc_demo", title: "계산 데모", maker: "시험",
  inputs: [
    { key: "d", kind: "number", label: "선경", unit: "mm", value: 2 },
    { key: "kind", kind: "choice", label: "종류", unit: "", value: "a", options: [{ value: "a", label: "가" }, { value: "b", label: "나" }] },
    { key: "extra", kind: "number", label: "추가", unit: "mm", value: 1, show_when: { kind: "b" } },
    { key: "pair", kind: "number", label: "짝", unit: "", value: 1, show_when: { case_field: "x" } },
  ],
  workbench: { kind: "calc", family: "스프링", groups: [{ id: "g1", label: "치수", level: "basic", keys: ["d", "kind"] }, { id: "g2", label: "더", level: "more", keys: ["extra", "pair"] }] },
};
const LOOK = {
  id: "look_demo", title: "조회 데모", inputs: [],
  workbench: { kind: "lookup", family: "기술자료 조회", groups: [], table: { path: "all_rows", title: "환산 결과", columns: [{ key: "unit", label: "단위" }, { key: "value", label: "값" }] } },
};

test("계산·조회: specOf 가 kind 와 table 을 읽고 isPick 은 pick 만 참", () => {
  assert.equal(wb.specOf(CALC).kind, "calc");
  assert.equal(wb.isPick(wb.specOf(CALC)), false);
  assert.equal(wb.isPick(wb.specOf(TOOL)), true);
  assert.deepEqual(wb.specOf(LOOK).table.columns.map((c) => c.key), ["unit", "value"]);
  assert.equal(wb.specOf(CALC).table, null);
});

test("계산: inputVisible 은 show_when 값·모르는 짝 표지(case_field)를 다룬다", () => {
  const [d, kind, extra, pair] = CALC.inputs;
  assert.equal(wb.inputVisible(CALC, [], d), true);
  assert.equal(wb.inputVisible(CALC, [], extra), false);
  assert.equal(wb.inputVisible(CALC, [{ pin: "kind", text: '"b"' }], extra), true);
  assert.equal(wb.inputVisible(CALC, [], pair), true);
  assert.equal(kind.key, "kind");
});

test("계산: 증빙은 kind 를 싣고 보이는 입력 칩만, 영역 판정은 엔진 라벨", () => {
  const sel = { tool_id: "calc_demo", inputs: [{ pin: "d", text: "3 mm" }], selection: null };
  const res = { text: "ok", selector: { verdict_label: "계산됨", report: { items: [{ key: "k1" }] } } };
  const ev = wb.evidenceOf(sel, CALC, res);
  assert.equal(ev.kind, "calc");
  assert.deepEqual(ev.inputs.map((c) => c.key), ["d", "kind", "pair"]);
  assert.deepEqual(ev.reads, ["R.k1"]);
  assert.deepEqual([ev.judged, ev.conditions, ev.model], [[], [], ""]);
  assert.equal(wb.verdictText(sel, CALC, res), "계산됨");
});

test("조회: lookupTable 두 모양(객체 목록·{columns,rows})과 없음", () => {
  const spec = wb.specOf(LOOK);
  const t = wb.lookupTable(spec, { all_rows: [{ unit: "N", value: 9.5 }, { unit: "kgf", value: 1 }] });
  assert.deepEqual(t.columns, ["단위", "값"]);
  assert.equal(t.title, "환산 결과");
  assert.equal(t.rows.length, 2);
  assert.equal(t.rows[1][0], "kgf");
  const spec2 = { ...spec, table: { path: "table", title: "", columns: [] } };
  const t2 = wb.lookupTable(spec2, { table: { title: "표 A", columns: ["a", "b"], rows: [[1, "x"], [2, "y"]] } });
  assert.equal(t2.title, "표 A");
  assert.deepEqual(t2.rows[0], ["1", "x"]);
  assert.equal(wb.lookupTable(spec, {}), null);
  assert.equal(wb.lookupTable(wb.specOf(CALC), { all_rows: [] }), null);
});

test("조회: 쓴 줄 넣고 빼기 — 같은 줄은 겹치지 않고 usedRows 가 되찾는다", () => {
  const table = { title: "표 A", columns: ["a", "b"], rows: [["1", "x"], ["2", "y"]] };
  let used = wb.toggleUsedRow([], table, 1, true);
  used = wb.toggleUsedRow(used, table, 1, true);
  assert.equal(used.length, 1);
  assert.deepEqual(used[0], { table: "표 A", table_index: 0, row: 1, columns: ["a", "b"], cells: ["2", "y"] });
  assert.deepEqual([...wb.usedRows(used, table)], [1]);
  assert.deepEqual(wb.toggleUsedRow(used, table, 1, false), []);
  assert.deepEqual(wb.toggleUsedRow(used, table, 9, true), used);
  const ev = wb.evidenceOf({ tool_id: "look_demo", inputs: [], used }, LOOK, null);
  assert.equal(ev.kind, "lookup");
  assert.equal(ev.used.length, 1);
});

test("작업대 절 없는 도구·pick 도구 증빙은 kind 없이 그대로(키 없는 사례 불변)", () => {
  assert.equal(wb.evidenceOf(SEL(), TOOL, RES({ attrs: {}, state: "pass", checks: {}, skipped: [], outside: [] })).kind, undefined);
});

test("물리역학 장 거르기: chapters 가 든 입력은 그 장에서만, 없으면 모든 장 공통(R0716 ③-3b)", () => {
  const inputs = [
    { key: "chapter" }, { key: "view" },
    { key: "F_N", chapters: ["hertz"] }, { key: "bm_W_N", chapters: ["beam"] }, { key: "bm_L_mm", chapters: ["beam"] },
    { key: "shared", chapters: ["beam", "hertz"] }, { key: "empty", chapters: [] },
  ];
  const keys = (ch) => wb.chapterInputs(inputs, ch).map((i) => i.key);
  assert.deepEqual(keys("beam"), ["chapter", "view", "bm_W_N", "bm_L_mm", "shared", "empty"]);
  assert.deepEqual(keys("hertz"), ["chapter", "view", "F_N", "shared", "empty"]);
  assert.deepEqual(keys("critical"), ["chapter", "view", "empty"], "아무도 안 가진 장은 공통 칸만");
  assert.equal(keys(null).length, inputs.length, "장을 모르면 거르지 않는다");
  assert.deepEqual(wb.chapterInputs(undefined, "beam"), []);
  // 장 없는 도구(카드 도구)의 항목 값이 장 자리에 와도 그대로
  assert.deepEqual(wb.chapterInputs([{ key: "a" }, { key: "b" }], "sus304").map((i) => i.key), ["a", "b"]);
});

test("물리역학 목차: 열 장이 항목으로 찾힌다 — 장 이름·부 이름으로", () => {
  const chapters = ["① 헤르츠 접촉", "② 보 굽힘·처짐", "③ 기둥 좌굴(오일러·존슨)", "⑥ 볼트 체결 토크–축력"].map((title, n) => ({ value: ["hertz", "beam", "buckling", "bolt"][n], title, summary: "" }));
  const idx = wb.bookIndex([{ id: "phys", title: "물리역학", entries: chapters }]);
  assert.deepEqual(wb.bookSearch(idx, "좌굴").map((r) => r.value), ["buckling"]);
  assert.deepEqual(wb.bookSearch(idx, "볼트").map((r) => r.value), ["bolt"]);
  assert.deepEqual(wb.bookSearch(idx, "물리").map((r) => r.value), ["hertz", "beam", "buckling", "bolt"]);
});

test("부품 종류 타일 순서: 고르기 있는 종류 → 도구 많은 종류 → 이름, 종류 안은 고르기 먼저 → 제목", () => {
  globalThis.padWbState = wb;
  delete require.cache[require.resolve("../web/workbench/parts_view.js")];
  const { familiesOf } = require("../web/workbench/parts_view.js");
  const t = (id, title, kind, family, maker = "THK") => ({ id, title, maker, workbench: { kind, family } });
  const fams = familiesOf([
    t("tech", "기술자료 조회", "lookup", "기술자료 조회", "MISUMI"), t("unit", "SI 단위 환산", "lookup", "기술자료 조회", "MISUMI"),
    t("spring_calc", "코일 스프링 설계 계산", "calc", "스프링", "MISUMI"), t("spring", "스프링 선정기", "pick", "스프링", "MISUMI"),
    t("life", "리니어 시스템 수명·하중 계산", "calc", "직선 안내", "MISUMI"), t("lmroller", "LM 롤러 선정기", "pick", "직선 안내"),
    t("lmguide", "LM가이드 선정기", "pick", "직선 안내"), t("rod", "링크볼·로드엔드 선정기", "pick", "링크볼·로드엔드"),
    t("phys", "물리역학", "book", "설계북"),
  ]);
  assert.deepEqual(fams.map((f) => f.family), ["직선 안내", "스프링", "링크볼·로드엔드", "기술자료 조회"]);
  assert.deepEqual(fams[0].tools.map((x) => x.id), ["lmroller", "lmguide", "life"]);
  assert.deepEqual(fams[1].tools.map((x) => x.id), ["spring", "spring_calc"]);
  assert.deepEqual(fams[0].makers, ["MISUMI", "THK"]);
});

// 책에서 열기(R0716 ③-6): 영역 핀 글 → 책 창 값 칸 값, 책 창이 넣는 도구 판별, 단축키는 설계북 영역에서도 같은 Enter. 자료는 지어낸 것.
test("책에서 열기: 책 창 도구 판별과 영역 핀 글 읽기(식·변수 글은 읽지 않음)", () => {
  globalThis.padWbState = wb;
  const book = require("../web/workbench/book_view.js");
  assert.equal(book.partOfTool("physbook").id, "phys");
  assert.equal(book.partOfTool("matbook").key, "card");
  assert.equal(book.partOfTool("lmguide"), null);
  const choiceText = (v, unit) => (v === null ? "" : typeof v === "string" ? JSON.stringify(v) : unit ? `${v} ${unit}` : String(v));
  const num = { key: "bm_W_N", kind: "number", unit: "N" };
  assert.equal(book.valueOfPin(num, "4321 N", choiceText), 4321);
  assert.equal(book.valueOfPin(num, "4321", choiceText), 4321);
  assert.equal(book.valueOfPin(num, "1.5e3 N", choiceText), 1500);
  assert.equal(book.valueOfPin(num, "m*g", choiceText), null, "변수·식 글은 책 창이 건드리지 않는다");
  assert.equal(book.valueOfPin(num, "m*9.8 N", choiceText), null);
  assert.equal(book.valueOfPin(num, "", choiceText), null);
  const ch = { key: "mode", kind: "choice", unit: "", options: [{ value: "a" }, { value: "b" }] };
  assert.equal(book.valueOfPin(ch, '"b"', choiceText), "b");
  assert.equal(book.valueOfPin(ch, '"zz"', choiceText), null);
});

test("책에서 열기: 영역 머리 단추(Enter 표시)와 작업대 증빙 옆 단추", () => {
  const ev = require("../web/workbench/evidence.js");
  const mk = (tag) => ({ tag, className: "", children: [], attrs: {}, listeners: {}, textContent: "", type: "", title: "", append(...k) { this.children.push(...k); }, setAttribute(k, v) { this.attrs[k] = v; }, addEventListener(t, f) { this.listeners[t] = f; } });
  const doc = { createElement: mk };
  const all = (e) => [e, ...e.children.flatMap((c) => (typeof c === "string" ? [] : all(c)))];
  let opened = 0;
  const head = ev.drawBookHead(doc, { onBook: () => { opened += 1; } });
  const btn = all(head).find((e) => e.className.includes("wb-book-open"));
  assert.equal(btn.textContent, "책에서 열기");
  assert.equal(btn.attrs["aria-keyshortcuts"], "Enter");
  btn.listeners.click();
  assert.equal(opened, 1);
  assert.ok(all(head).some((e) => e.textContent === "설계북"));
});

test("pick_sets: 형번을 고를 때 맞출 입력 선언을 읽고, 없거나 틀린 꼴이면 빈 것(R0752)", () => {
  assert.deepEqual(spec.pickSets, {});
  const w = { ...TOOL.workbench, pick_sets: { series: "series", bad: 3, "": "x" } };
  assert.deepEqual(wb.specOf({ ...TOOL, workbench: w }).pickSets, { series: "series" });
  assert.deepEqual(wb.specOf({ ...TOOL, workbench: { ...TOOL.workbench, pick_sets: ["series"] } }).pickSets, {});
});

// ---- 사용성 묶음 C(R0752, 감사 지적 3·4·6·19·20 + 제조사 표지) — 자료는 지어낸 것 ----
test("검토 처음부터 켬: 검토를 정한 적이 없으면 검토를 켜는 묶음을 모두 켜고, 정한 상태(모두 끄고 닫은 것 포함)는 그대로", () => {
  const fresh = wb.startState(undefined, spec);
  assert.equal(fresh.defaulted, true);
  assert.deepEqual(fresh.state.groups, ["load", "life"]);
  assert.deepEqual(fresh.state.checks, ["fs", "life"]);
  assert.deepEqual(wb.startState(null, spec).state.checks, ["fs", "life"]);
  assert.deepEqual(wb.startState({ facets: [], checks: [], groups: [] }, spec).state.checks, ["fs", "life"], "빈 꼴은 저장된 상태가 아니다(카드가 쓴 빈 칸)");
  const off = wb.startState({ facets: [], checks: [], groups: [], snapshot: { total: 9, left: 9, pass: 0, skipped: ["fs", "life"], at: "2026-12-20T10:00" } }, spec);
  assert.equal(off.defaulted, false, "검토를 모두 끄고 닫은 상태(snapshot)는 사용자의 상태");
  assert.deepEqual(off.state.checks, []);
  const card = wb.startState({ facets: [{ key: "series", op: "in", values: ["A"] }], groups: [], checks: [] }, spec);
  assert.equal(card.defaulted, true, "판 카드에서 조건만 고른 상태는 검토를 정한 것이 아니다");
  assert.deepEqual(card.state.facets, [{ key: "series", op: "in", values: ["A"] }], "조건은 그대로");
  assert.deepEqual(card.state.checks, ["fs", "life"]);
  const mine = wb.startState({ facets: [], groups: ["load"], checks: ["fs"] }, spec);
  assert.equal(mine.defaulted, false, "묶음을 고른 상태는 그대로");
  assert.deepEqual(mine.state.checks, ["fs"]);
  assert.equal(wb.startState(undefined, wb.specOf({ ...TOOL, workbench: { ...TOOL.workbench, kind: "calc" } })).defaulted, false, "계산 도구는 묶음을 켜고 끄지 않는다");
  const noChecks = wb.specOf({ ...TOOL, workbench: { ...TOOL.workbench, groups: [{ id: "filter", keys: ["mode"] }], checks: [] } });
  assert.deepEqual(wb.startState(undefined, noChecks), { state: wb.normalize(undefined), defaulted: false }, "검토를 켜는 묶음이 없으면 그대로");
});

test("기본값 가정: 켠 묶음에서 넣지 않은 보이는 입력만 센다", () => {
  const s = wb.startState(undefined, spec).state;
  assert.deepEqual(wb.assumedInputs(s, spec, [], TOOL).map((c) => c.key), ["mass", "mode", "stroke", "life_h"]);
  assert.deepEqual(wb.assumedInputs(s, spec, [{ pin: "mass", text: "800 kg" }], TOOL).map((c) => c.key), ["mode", "stroke", "life_h"]);
  const hidden = { ...TOOL, inputs: TOOL.inputs.map((i) => (i.key === "stroke" ? { ...i, show_when: { mode: "b" } } : i)) };
  assert.deepEqual(wb.assumedInputs(s, wb.specOf(hidden), [], hidden).map((c) => c.key), ["mass", "mode", "life_h"], "show_when 으로 가려진 칸은 가정이 아니다");
  assert.deepEqual(wb.assumedInputs(wb.empty(), spec, [], TOOL), [], "검토를 켜지 않으면 없음");
});

test("판정 칸 값: 엔진 글 그대로(기호 있음), 기호 없는 글은 판정·값·한계로 방향을 넣고, 여유 배수를 낸다", () => {
  const row = { checks: {
    fs: { status: "pass", value: 16.354924578527065, limit: 2, text: "16.35 ≥ 2" },
    life: { status: "fail", value: 7112.1, limit: 20000, text: "7112 ≥ 20000" },
    speed: { status: "fail", value: 30000, limit: 1424.9, text: "30000 1424.9" },
    shaft: { status: "pass", value: 100, limit: 400, text: "100 400" },
    fs2: { status: "fail", value: 1.68, limit: 2, text: "1.68 2" },
    note: { status: "info", value: 15.4, limit: null, text: "15.416" },
  } };
  const v = (id) => wb.verdictOf(row, id);
  assert.equal(v("fs").text, "16.35 ≥ 2");
  assert.ok(Math.abs(v("fs").margin - 8.1775) < 1e-3);
  assert.equal(v("life").text, "7,112 ≥ 20,000", "큰 수는 쉼표(groupBig)");
  assert.ok(v("life").margin < 1);
  assert.equal(v("speed").text, "30,000 ≤ 1,425", "미달인데 값 > 한계 → ≤ (수 꼴은 표 규칙 — 1000 이상은 정수, R0752 2차)");
  assert.ok(Math.abs(v("speed").margin - 1424.9 / 30000) < 1e-9);
  assert.equal(v("shaft").text, "100 ≤ 400", "통과인데 값 < 한계 → ≤");
  assert.equal(v("fs2").text, "1.68 ≥ 2", "미달인데 값 < 한계 → ≥");
  assert.deepEqual(v("note"), { status: "info", text: "15.416", margin: null });
  assert.deepEqual(v("none"), { status: "skipped", text: "", margin: null });
  assert.deepEqual(wb.rowMargin(row, ["fs", "shaft"]), { margin: 4, id: "shaft" }, "켠 검토 가운데 여유가 가장 작은 것");
  assert.equal(wb.rowMargin(row, ["note"]), null);
});

test("값 = 한계인 줄('500 500')은 같은 열 다른 줄의 방향으로 기호·여유(1)를 낸다", () => {
  const st = (v, l, status) => ({ checks: { stroke: { status, value: v, limit: l, text: `${v} ${l}` } } });
  const rows = [st(500, 500, "pass"), st(500, 550, "pass"), st(600, 550, "fail")];
  assert.deepEqual(wb.verdictOf(rows[0], "stroke"), { status: "pass", text: "500 500", margin: null }, "한 줄만으로는 방향을 모른다");
  assert.deepEqual(wb.checkDirs(rows, ["stroke", "none"]), { stroke: "le" }, "못 읽은 열은 키가 없다");
  assert.deepEqual(wb.verdictOf(rows[0], "stroke", "le"), { status: "pass", text: "500 ≤ 500", margin: 1 });
  assert.deepEqual(wb.tightest(rows.map((r) => ({ ...r, model: `M${r.checks.stroke.limit}`, state: r.checks.stroke.status })), ["stroke"]), { model: "M500", margin: 1, id: "stroke" }, "딱 맞음은 값 = 한계 줄");
  assert.deepEqual(wb.sortRows(rows.map((r, i) => ({ ...r, model: `R${i}` })), { by: "check:stroke", dir: 1 }).map((x) => x.model), ["R2", "R0", "R1"]);
});

test("딱 맞는 형번·줄 세우기: 통과한 줄 가운데 여유가 가장 작은 것, 열 머리는 오름 → 내림 → 엔진 차례", () => {
  const r = (model, W, fs, life, state) => ({ model, state, attrs: { W }, checks: { fs: { status: fs >= 2 ? "pass" : "fail", value: fs, limit: 2, text: `${fs} ≥ 2` }, life: { status: life >= 100 ? "pass" : "fail", value: life, limit: 100, text: `${life} ≥ 100` } } });
  const rows = [r("B 20", 20, 6, 300, "pass"), r("A 15", 15, 1.5, 90, "fail"), r("C 25", 25, 3, 130, "pass"), r("D 30", 30, 9, 900, "pass"), { model: "E 10", attrs: {}, state: "pass", checks: {} }];
  assert.deepEqual(wb.tightest(rows, ["fs", "life"]), { model: "C 25", margin: 1.3, id: "life" });
  assert.deepEqual(wb.tightest(rows, ["fs"]), { model: "C 25", margin: 1.5, id: "fs" });
  assert.equal(wb.tightest(rows, []), null, "검토를 켜지 않으면 없음");
  assert.equal(wb.tightest([rows[1]], ["fs"]), null, "통과한 줄이 없으면 없음");
  assert.deepEqual(wb.sortRows(rows, null).map((x) => x.model), ["B 20", "A 15", "C 25", "D 30", "E 10"]);
  assert.deepEqual(wb.sortRows(rows, { by: "check:life", dir: 1 }).map((x) => x.model), ["A 15", "C 25", "B 20", "D 30", "E 10"], "여유 오름차순, 모르는 칸은 끝");
  assert.deepEqual(wb.sortRows(rows, { by: "check:life", dir: -1 }).map((x) => x.model), ["D 30", "B 20", "C 25", "A 15", "E 10"], "내림차순에도 모르는 칸은 끝");
  assert.deepEqual(wb.sortRows(rows, { by: "facet:W", dir: 1 }).map((x) => x.model), ["A 15", "B 20", "C 25", "D 30", "E 10"]);
  assert.deepEqual(wb.sortRows([{ model: "HSR 100" }, { model: "HSR 25" }, { model: "HSR 9" }], { by: "model", dir: 1 }).map((x) => x.model), ["HSR 9", "HSR 25", "HSR 100"], "형번 속 숫자는 수로");
  let s = wb.nextSort(null, "check:fs");
  assert.deepEqual(s, { by: "check:fs", dir: 1 });
  s = wb.nextSort(s, "check:fs");
  assert.deepEqual(s, { by: "check:fs", dir: -1 });
  assert.equal(wb.nextSort(s, "check:fs"), null);
  assert.deepEqual(wb.nextSort(s, "model"), { by: "model", dir: 1 }, "다른 열은 오름부터");
});

test("먼저 물을 조건: near_by 차례의 첫 수 조건, 수 조건을 넣었으면 없음", () => {
  assert.equal(wb.leadFacet(wb.empty(), spec).key, "W");
  assert.equal(wb.leadFacet(wb.setEnum(wb.empty(), "series", ["A"]), spec).key, "W", "글자 조건만으로는 안내를 거두지 않는다");
  assert.equal(wb.leadFacet(wb.setNumber(wb.empty(), "C", "ge", "10 kN", "kN"), spec), null);
  const noNear = wb.specOf({ ...TOOL, workbench: { ...TOOL.workbench, near_by: ["series"] } });
  assert.equal(wb.leadFacet(wb.empty(), noNear).key, "W", "near_by 에 수 조건이 없으면 선언 차례 첫째");
  assert.equal(wb.leadFacet(wb.empty(), wb.specOf({ ...TOOL, workbench: { ...TOOL.workbench, facets: [{ key: "series", type: "enum" }] } })), null);
});

test("제조사 표지: 팩 묶음 표지는 사람 말로, 제목 머리의 제조사는 떼어 표지와 겹치지 않게", () => {
  assert.equal(wb.makerName("CYL"), "공용");
  assert.equal(wb.makerName("LINK"), "공용");
  assert.equal(wb.makerName("THK"), "THK");
  assert.equal(wb.makerName(undefined), "");
  assert.deepEqual(wb.titleParts("IKO LM 가이드 선정기", "IKO"), { title: "LM 가이드 선정기", maker: "IKO" });
  assert.deepEqual(wb.titleParts("LM가이드 선정기", "THK"), { title: "LM가이드 선정기", maker: "THK" });
  assert.deepEqual(wb.titleParts("thk · 볼스크류", "THK"), { title: "볼스크류", maker: "THK" });
  assert.deepEqual(wb.titleParts("THKX 선정기", "THK"), { title: "THKX 선정기", maker: "THK" }, "낱말 일부는 떼지 않는다");
  assert.deepEqual(wb.titleParts("IKO", "IKO"), { title: "IKO", maker: "IKO" }, "떼면 빈 이름이 되는 제목은 그대로");
  assert.deepEqual(wb.titleParts("실린더 추력", "CYL"), { title: "실린더 추력", maker: "공용" });
  assert.deepEqual(wb.titleParts("볼트", ""), { title: "볼트", maker: "" });
});

test("부품 넣기 찾기: 이름·제조사(원래 이름과 표지)·부품 종류에 낱말이 모두 든 도구, 빈 글은 없음", () => {
  globalThis.padWbState = wb;
  delete require.cache[require.resolve("../web/workbench/parts_view.js")];
  const { familiesOf, searchTools } = require("../web/workbench/parts_view.js");
  const t = (id, title, kind, family, maker) => ({ id, title, maker, workbench: { kind, family } });
  const fams = familiesOf([t("lmguide", "LM가이드 선정기", "pick", "직선 안내", "THK"), t("iko", "IKO LM 가이드 선정기", "pick", "직선 안내", "IKO"),
    t("cyl_force", "실린더 추력", "calc", "실린더", "CYL"), t("bearing", "베어링 선정기", "pick", "베어링", "NSK")]);
  const ids = (q) => searchTools(fams, q).map((x) => x.tool.id);
  assert.deepEqual(ids("iko"), ["iko"]);
  assert.deepEqual(ids("직선"), ["iko", "lmguide"], "부품 종류 낱말 — 종류 안 차례(제목) 그대로");
  assert.deepEqual(ids("thk 선정기"), ["lmguide"]);
  assert.deepEqual(ids("공용"), ["cyl_force"], "팩 묶음 표지(CYL)의 사람 말로도 찾는다");
  assert.deepEqual(ids("CYL"), ["cyl_force"]);
  assert.deepEqual(ids("계산"), ["cyl_force"], "계산 종류 낱말");
  assert.deepEqual(ids("  "), []);
  assert.deepEqual(searchTools(fams, "베어링")[0].family, "베어링");
});

// R0752 2차 '숫자 꼴 통일': 판정 칩·후보 표·도식 읽기 값·판정 표가 numshow.js 한 벌 — |x| ≥ 1e7 과 엔진 지수꼴('2.095e+10', 파이썬 %.4g)은 팩 엔진 exp_text 와 같은 '2.095×10¹⁰'.
test("숫자 꼴 한 벌(numshow.js): 쉼표·1000 이상 정수·소수 셋, 1e7 이상은 ×10ⁿ, 음의 지수·형번·식·×10ⁿ 글 안의 수는 그대로", () => {
  const NS = require("../web/numshow.js");
  assert.equal(NS.numShow(1575.84), "1,576");
  assert.equal(NS.numShow(137.77344), "137.773");
  assert.equal(NS.numShow(9999999), "9,999,999", "1e7 밑은 쉼표 정수");
  assert.equal(NS.numShow(1e7), "1×10⁷");
  assert.equal(NS.numShow(9.9995e9), "1×10¹⁰", "가수가 10 으로 올라가면 지수를 올린다");
  assert.equal(NS.numShow(-2.5e7), "-2.5×10⁷");
  assert.equal(NS.bareNum("2.095e+10"), "2.095×10¹⁰");
  assert.equal(NS.bareNum("6.444E9"), "6.444×10⁹");
  assert.equal(NS.bareNum("1.2e-05"), "1.2e-05", "음의 지수는 소수 셋에서 0 이 되므로 그대로");
  assert.equal(NS.bareNum("007"), "007");
  assert.equal(NS.numsIn("6.444e+09 ≥ 20000"), "6.444×10⁹ ≥ 20,000");
  assert.equal(NS.numsIn("533846240 ≥ 20000"), "5.338×10⁸ ≥ 20,000");
  assert.equal(NS.numsIn("8.972×10⁶ ≥ 20000"), "8.972×10⁶ ≥ 20,000", "이미 ×10ⁿ 꼴인 엔진 글은 그대로");
  assert.equal(NS.numsIn("SR 25V M8 ×1.25 (1500)"), "SR 25V M8 ×1.25 (1,500)", "형번·식 안의 수는 그대로, 괄호 안 낱개 수는 편다");
  const row = { checks: { life: { status: "pass", value: 6.444e9, limit: 20000, text: "6.444e+09 ≥ 20000" } } };
  assert.equal(wb.verdictOf(row, "life").text, "6.444×10⁹ ≥ 20,000", "후보 표 판정 칸");
});
