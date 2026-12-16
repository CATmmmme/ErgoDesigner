// 문서 설정 대화상자(web/docopts.js)의 순수 부분: 설정 읽기·칸 → 편집 변환·바뀐 칸만 편집. 실행: node --test crates/pad-app/tests/docopts.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");

const web = path.join(__dirname, "..", "web");
let D;
test.before(async () => {
  D = await import(`file:///${path.join(web, "docopts.js").replaceAll("\\", "/")}`);
});

test("regression: 설정이 비면 인쇄가 쓰는 기본 머리글·바닥글과 SI 를 보이고, 안 건드리면 편집이 없다", () => {
  const m = D.read({ units_system: "", tol: null, ctol: null, result_format: null, region_formats: {}, header_footer: "" });
  assert.equal(m.units, "SI");
  assert.deepEqual(m.hf.header, { left: "{title}", center: "", right: "쪽 {page} / {pages}" });
  assert.equal(m.hf.footer.left, "{saved}");
  assert.equal(m.fmt.notation, "auto");
  assert.deepEqual(D.toOps(m, JSON.parse(JSON.stringify(m))), []);
});

test("regression: 바뀐 칸마다 편집 하나, 안 준 키는 그대로(tol 만 바꾸면 ctol 키 없음)", () => {
  const a = D.read({ units_system: "SI", tol: null, ctol: 0.01, result_format: { notation: "sci", digits: 3 }, header_footer: "" });
  const b = JSON.parse(JSON.stringify(a));
  b.units = "CGS"; b.tol = "0.0001";
  b.fmt = { notation: "fraction", digits: "", base: "16", max_den: "64", zero_below: "1e-9" };
  b.hf.header.center = "초안";
  const ops = D.toOps(a, b);
  assert.deepEqual(ops.map((o) => o.op), ["set_units_system", "set_calc_options", "set_result_format", "set_header_footer"]);
  assert.deepEqual(ops[1], { op: "set_calc_options", tol: 0.0001 });
  assert.deepEqual(ops[2].format, { notation: "fraction", max_den: 64, zero_below: 1e-9 });
  assert.equal(ops[3].header_footer.header.center, "초안");
});

test("regression: 칸을 비우면 지움(null), 수가 아닌 글은 글 그대로 보내 Rust 검사가 거절하게 한다", () => {
  const a = D.read({ tol: 0.01, result_format: { notation: "eng", digits: 4 } });
  const b = JSON.parse(JSON.stringify(a));
  b.tol = ""; b.fmt = { notation: "auto", digits: "", base: "16", max_den: "", zero_below: "" };
  assert.deepEqual(D.toOps(a, b), [{ op: "set_calc_options", tol: null }, { op: "set_result_format", format: null }]);
  b.tol = "abc";
  assert.equal(D.toOps(a, b)[0].tol, "abc");
});

test("regression: 진법은 radix 일 때만 base 를 쓴다", () => {
  assert.deepEqual(D.formatOf({ notation: "radix", digits: "", base: "8", max_den: "", zero_below: "" }), { notation: "radix", base: 8 });
  assert.deepEqual(D.formatOf({ notation: "fixed", digits: "2", base: "8", max_den: "9", zero_below: "" }), { notation: "fixed", digits: 2 });
});

test("regression: 머리글·바닥글은 모르는 키를 되쓰고, 첫 쪽 다르게는 참일 때만 first 를 쓴다", () => {
  const raw = JSON.stringify({ header: "제목", future: { x: 1 }, first: { header: "표지", note: 1 }, first_page_different: true });
  const a = D.read({ header_footer: raw });
  assert.equal(a.hf.header.left, "제목", "글 하나는 왼쪽 칸");
  assert.equal(a.hf.firstHeader.left, "표지");
  const b = JSON.parse(JSON.stringify(a));
  b.hf.footer.right = "{page}";
  const [op] = D.toOps(a, b);
  assert.deepEqual(op.header_footer.future, { x: 1 });
  assert.equal(op.header_footer.first.note, 1);
  assert.equal(op.header_footer.first_page_different, true);
  b.hf.first_page_different = false; b.hf.enabled = false;
  const hf = D.toOps(a, b)[0].header_footer;
  assert.deepEqual(hf.first, { header: "표지", note: 1 }, "꺼 둔 first 는 원문 그대로 남는다");
  assert.equal(hf.first_page_different, undefined, "꺼진 첫 쪽 다르게는 키를 지운다");
  assert.equal(hf.enabled, false);
});

test("regression: 꺼 둔 first(표지 글)와 모르는 하위 키(header.futureStyle)는 일반 칸을 고쳐도 지워지지 않는다", () => {
  const raw = { header: { left: "제목", futureStyle: { bold: 1 } }, footer: "쪽", future: [1], first: { header: { left: "표지", extra: 2 }, footer: { right: "비밀" }, note: 1 }, first_page_different: false };
  const a = D.read({ header_footer: JSON.stringify(raw) });
  const b = JSON.parse(JSON.stringify(a));
  b.hf.footer.right = "{page}";
  const hf = D.toOps(a, b)[0].header_footer;
  assert.deepEqual(hf.first, raw.first, "first 는 원문 그대로");
  assert.deepEqual(hf.header, { left: "제목", futureStyle: { bold: 1 }, center: "", right: "" });
  assert.deepEqual(hf.footer, { left: "쪽", center: "", right: "{page}" });
  assert.deepEqual(hf.future, [1]);
  assert.equal(hf.first_page_different, false, "안 건드린 키는 원문 그대로");
  // 꺼 둔 채로 첫 쪽 칸만 고치면 그 고친 칸은 저장된다.
  const c = JSON.parse(JSON.stringify(a));
  c.hf.firstFooter.right = "수정";
  const hf2 = D.toOps(a, c)[0].header_footer;
  assert.deepEqual(hf2.first.footer, { right: "수정", left: "", center: "" });
  assert.equal(hf2.first.header.extra, 2);
});

test("regression: header_footer 가 끔(false·null·\"false\"·enabled:false)이면 끈 채로 읽고, 다른 칸을 고쳐 저장해도 켜지지 않는다", () => {
  for (const raw of ["false", "null", false, null, "0", JSON.stringify({ enabled: false, header: "x" })]) {
    const a = D.read({ header_footer: raw });
    assert.equal(a.hf.enabled, false, `끈 상태로 읽는다: ${JSON.stringify(raw)}`);
    assert.deepEqual(D.toOps(a, JSON.parse(JSON.stringify(a))), [], "안 건드리면 편집 없음");
    const b = JSON.parse(JSON.stringify(a));
    b.hf.footer.left = "수정";
    const [op] = D.toOps(a, b);
    assert.equal(op.header_footer.enabled, false, `저장해도 꺼진 채: ${JSON.stringify(raw)} → ${JSON.stringify(op.header_footer)}`);
  }
  // 사용자가 다시 켜면 enabled 키가 없어진다.
  const a = D.read({ header_footer: JSON.stringify({ enabled: false, header: "x" }) });
  const b = JSON.parse(JSON.stringify(a));
  b.hf.enabled = true;
  assert.equal("enabled" in D.toOps(a, b)[0].header_footer, false);
  // 없음·빈 글은 기본(켜짐), JSON 이 아닌 글은 머리글 한 칸 — 인쇄(resolveHF)와 같은 뜻.
  assert.equal(D.read({}).hf.enabled, true);
  assert.equal(D.read({ header_footer: "" }).hf.enabled, true);
  assert.equal(D.read({ header_footer: "그냥 제목" }).hf.header.left, "그냥 제목");
});

test("regression: 저장은 batch 하나로 보내고, 앞 저장의 응답이 오기 전에는 대화상자를 열지 않는다(응답 뒤 새 값으로 연다)", async () => {
  const made = [];
  const document = {
    createElement(tag) {
      const e = { tag, attrs: {}, kids: [], setAttribute(k, v) { this.attrs[k] = v; }, append(...k) { this.kids.push(...k); }, value: "", checked: false, disabled: false };
      made.push(e);
      return e;
    },
  };
  const last = (label) => made.filter((e) => e.attrs["aria-label"] === label).at(-1);
  let settings = { units_system: "SI", tol: null, ctol: null, result_format: null, header_footer: "" };
  const sent = [];
  let release;
  const edit = (op) => { sent.push(op); return new Promise((r) => { release = () => { settings = { ...settings, units_system: "CGS", tol: 0.01 }; r(true); }; }); };
  const seen = [];
  const open = D.flow({
    document, settings: () => settings, edit,
    ask: async () => {
      seen.push(last("단위계").value);
      if (seen.length > 1) return "취소";
      last("단위계").value = "CGS"; last("단위계").onchange();
      last("TOL 허용오차").value = "0.01"; last("TOL 허용오차").onchange();
      return "저장";
    },
  });
  const tick = () => new Promise((r) => setTimeout(r, 0));
  const first = open();
  await tick();
  assert.equal(sent.length, 1);
  assert.equal(sent[0].op, "batch");
  assert.deepEqual(sent[0].ops.map((o) => o.op), ["set_units_system", "set_calc_options"]);
  const second = open(); // 저장 응답 전에 다시 연다
  await tick();
  assert.deepEqual(seen, ["SI"], "응답 전에는 두 번째 대화상자를 만들지 않았다");
  release();
  assert.equal(await first, "saved");
  assert.equal(await second, "cancel");
  assert.deepEqual(seen, ["SI", "CGS"], "응답 뒤 새 값으로 열렸다");
});

test("regression: 대화상자 칸이 모델을 고치고 ops() 가 그것만 낸다(가짜 DOM)", () => {
  const made = [];
  const document = {
    createElement(tag) {
      const e = { tag, attrs: {}, kids: [], setAttribute(k, v) { this.attrs[k] = v; }, append(...k) { this.kids.push(...k); }, value: "", checked: false, disabled: false };
      made.push(e);
      return e;
    },
  };
  const d = D.dialog(document, { units_system: "SI", tol: null, ctol: null, result_format: null, header_footer: "" });
  assert.deepEqual(d.ops(), []);
  const by = (label) => made.find((e) => e.attrs["aria-label"] === label);
  by("단위계").value = "USCS"; by("단위계").onchange();
  by("TOL 허용오차").value = "1e-6"; by("TOL 허용오차").onchange();
  by("결과 표기").value = "radix"; by("결과 표기").onchange();
  assert.equal(by("진법").disabled, false);
  assert.equal(by("분모 상한").disabled, true);
  by("머리글 가운데").value = "기밀"; by("머리글 가운데").onchange();
  assert.deepEqual(d.ops().map((o) => o.op), ["set_units_system", "set_calc_options", "set_result_format", "set_header_footer"]);
  assert.deepEqual(d.ops()[2].format, { notation: "radix", base: 16 });
});

test("regression: 영역 서식 — 영역에 저장된 서식이 문서 기본을 이기고, 없으면 문서 기본을 따른다(칸은 문서 기본으로 채움)", () => {
  const settings = { result_format: { notation: "fixed", digits: 4 }, region_formats: { m1: { notation: "sig", digits: 3, zero_below: 1e-9 } } };
  const own = D.readRegion(settings, "m1");
  assert.equal(own.useDefault, false);
  assert.deepEqual(own.fmt, { notation: "sig", digits: "3", base: "16", max_den: "", zero_below: "1e-9" });
  const inherit = D.readRegion(settings, "m2");
  assert.equal(inherit.useDefault, true);
  assert.equal(inherit.fmt.notation, "fixed");
  assert.equal(inherit.fmt.digits, "4");
});

test("regression: 영역 서식 편집 — 바뀐 것만 op 하나, 지우면 format null, 영역에서 고른 자동은 null 이 아니라 notation:auto", () => {
  const a = D.readRegion({ result_format: { notation: "fixed", digits: 4 } }, "m2");
  const same = JSON.parse(JSON.stringify(a));
  assert.deepEqual(D.regionOps("m2", a, same), [], "안 건드리면 op 없음");
  const eng = JSON.parse(JSON.stringify(a)); eng.useDefault = false; eng.fmt.notation = "eng"; eng.fmt.digits = "";
  assert.deepEqual(D.regionOps("m2", a, eng), [{ op: "set_result_format", region: "m2", format: { notation: "eng" } }]);
  const auto = JSON.parse(JSON.stringify(a)); auto.useDefault = false; auto.fmt = { notation: "auto", digits: "", base: "16", max_den: "", zero_below: "" };
  assert.deepEqual(D.regionOps("m2", a, auto)[0].format, { notation: "auto" }, "문서 기본 fixed 를 자동으로 덮는다");
  const frac = JSON.parse(JSON.stringify(a)); frac.useDefault = false; frac.fmt = { notation: "fraction", digits: "", base: "16", max_den: "64", zero_below: "" };
  assert.deepEqual(D.regionOps("m2", a, frac)[0].format, { notation: "fraction", max_den: 64 });
  const rad = JSON.parse(JSON.stringify(a)); rad.useDefault = false; rad.fmt = { notation: "radix", digits: "", base: "8", max_den: "", zero_below: "" };
  assert.deepEqual(D.regionOps("m2", a, rad)[0].format, { notation: "radix", base: 8 });
  // 이미 영역 서식이 있을 때: 문서 기본 따르기로 되돌리면 format null, 같은 값을 다시 저장하면 op 없음
  const had = D.readRegion({ region_formats: { m1: { notation: "sci", digits: 3 } } }, "m1");
  const back = JSON.parse(JSON.stringify(had)); back.useDefault = true;
  assert.deepEqual(D.regionOps("m1", had, back), [{ op: "set_result_format", region: "m1", format: null }]);
  assert.deepEqual(D.regionOps("m1", had, JSON.parse(JSON.stringify(had))), []);
});

test("regression: 영역 서식 대화상자 — 문서 기본 따르기를 켜면 칸이 잠기고 끄면 풀리며, 저장 op 는 region 을 단다", () => {
  const made = [];
  const document = {
    createElement(tag) {
      const e = { tag, attrs: {}, kids: [], setAttribute(k, v) { this.attrs[k] = v; }, append(...k) { this.kids.push(...k); }, value: "", checked: false, disabled: false };
      made.push(e);
      return e;
    },
  };
  const d = D.regionDialog(document, { result_format: { notation: "fixed", digits: 2 }, region_formats: {} }, "m1");
  const by = (label) => made.find((e) => e.attrs["aria-label"] === label);
  assert.equal(by("문서 기본 따르기").checked, true);
  assert.equal(by("결과 표기").disabled, true, "따를 때는 칸이 잠긴다");
  assert.deepEqual(d.ops(), []);
  by("문서 기본 따르기").checked = false; by("문서 기본 따르기").onchange();
  assert.equal(by("결과 표기").disabled, false);
  assert.equal(by("진법").disabled, true, "진법 칸은 radix 일 때만");
  by("결과 표기").value = "sig"; by("결과 표기").onchange();
  by("자리 수(유효 숫자·소수 자리)").value = "5"; by("자리 수(유효 숫자·소수 자리)").onchange();
  assert.deepEqual(d.ops(), [{ op: "set_result_format", region: "m1", format: { notation: "sig", digits: 5 } }]);
});

test("regression: flow(region) 는 op 하나(batch 아님)를 보내고, 안 바꾸면 same", async () => {
  const sent = [];
  const document = { createElement: (tag) => ({ tag, attrs: {}, setAttribute() {}, append() {}, value: "", checked: false, disabled: false }) };
  const open = D.flow({ document, settings: () => ({ region_formats: {} }), edit: async (op) => { sent.push(op); }, ask: async () => "저장" });
  assert.equal(await open("m1"), "same");
  assert.deepEqual(sent, []);
});

test("regression: Tab 순환 목록에서 꺼진 칸(문서 기본 따르기·진법 잠금)은 빠진다", () => {
  const mk = (name, disabled = false) => ({ name, disabled });
  const content = { querySelectorAll: () => [mk("체크"), mk("표기", true), mk("진법", true), mk("자리")] };
  const names = D.tabStops(content, [mk("저장"), mk("취소")]).map((e) => e.name);
  assert.deepEqual(names, ["체크", "자리", "저장", "취소"]);
  assert.deepEqual(D.tabStops(null, [mk("확인")]).map((e) => e.name), ["확인"]);
});

test("regression: 대화상자가 떠 있는 사이 문서가 바뀌면 저장해도 보내지 않고 stale", async () => {
  for (const region of ["m1", undefined]) {
    const sent = [];
    const document = { createElement: (tag) => ({ tag, attrs: {}, setAttribute() {}, append() {}, value: "", checked: false, disabled: false }) };
    let doc = "d1";
    const open = D.flow({
      document, settings: () => ({ region_formats: {}, units_system: "SI" }), docId: () => doc, edit: async (op) => { sent.push(op); },
      ask: async (el) => { doc = "d2"; el.__changed = true; return "저장"; },
    });
    assert.equal(await open(region), "stale");
    assert.deepEqual(sent, []);
  }
});

test("regression: 사용자 단위계·환율표 칸 읽기 — 없으면 비고, 저장된 이름과 같은 단위계는 '사용자 단위계' 보기로 읽는다", () => {
  const none = D.read({ units_system: "SI" });
  assert.deepEqual(none.custom, { name: "", parent: "SI", picks: "" });
  assert.deepEqual(none.currency, { base: "", rates: { KRW: "", USD: "", EUR: "", JPY: "" } });
  const m = D.read({ units_system: "구조", custom_units: { name: "구조", parent: "USCS", picks: ["mm", "kN"] }, currency: { base: "KRW", rates: { USD: 1350, JPY: 9 } } });
  assert.equal(m.units, D.CUSTOM);
  assert.deepEqual(m.custom, { name: "구조", parent: "USCS", picks: "mm, kN" });
  assert.deepEqual(m.currency, { base: "KRW", rates: { KRW: "", USD: "1350", EUR: "", JPY: "9" } });
  // 정의 없는 이름(옛 값·어긋난 값)은 SI 로 읽는다
  assert.equal(D.read({ units_system: "구조" }).units, "SI");
  assert.deepEqual(D.toOps(m, JSON.parse(JSON.stringify(m))), [], "안 건드리면 편집 없음");
});

test("regression: 사용자 단위계·환율표 편집 — 정의가 이름 고르기보다 앞, 빈 칸은 안 보냄, 지우면 null", () => {
  const a = D.read({ units_system: "SI" });
  const b = JSON.parse(JSON.stringify(a));
  b.units = D.CUSTOM;
  b.custom = { name: " 구조 ", parent: "SI", picks: "mm, kN;MPa,, " };
  b.currency = { base: "KRW", rates: { KRW: "5", USD: "1350", EUR: "", JPY: "9" } };
  const ops = D.toOps(a, b);
  assert.deepEqual(ops.map((o) => o.op), ["set_custom_units", "set_units_system", "set_currency"]);
  assert.deepEqual(ops[0].custom_units, { name: "구조", parent: "SI", picks: ["mm", "kN", "MPa"] });
  assert.equal(ops[1].system, "구조");
  assert.deepEqual(ops[2].currency, { base: "KRW", rates: { USD: 1350, JPY: 9 } }, "기준 화폐 칸·빈 칸은 보내지 않는다");
  // 환율에 수가 아닌 글을 적으면 글 그대로 보내 Rust 검사가 이유를 말한다
  b.currency.rates.USD = "abc";
  assert.equal(D.toOps(a, b)[2].currency.rates.USD, "abc");
  // 단위 목록만 고치면 정의 편집 하나(이름은 그대로라 단위계 편집 없음)
  const c = JSON.parse(JSON.stringify(b));
  c.units = D.CUSTOM;
  const base = D.read({ units_system: "구조", custom_units: { name: "구조", picks: ["mm"] } });
  const edited = JSON.parse(JSON.stringify(base));
  edited.custom.picks = "mm, kN";
  assert.deepEqual(D.toOps(base, edited), [{ op: "set_custom_units", custom_units: { name: "구조", parent: "SI", picks: ["mm", "kN"] } }]);
  // 선택 중인 사용자 단위계를 지우면 단위계도 SI 로 되돌린다 — 단위계가 먼저(Rust 가 선택 중인 정의를 지우는 편집을 거절한다, L1)
  const gone = JSON.parse(JSON.stringify(base));
  gone.custom.name = "";
  assert.deepEqual(D.toOps(base, gone), [{ op: "set_units_system", system: "SI" }, { op: "set_custom_units", custom_units: null }]);
  // 환율표를 끄면(기준 화폐 없음) null
  const withRates = D.read({ currency: { base: "USD", rates: { KRW: 0.0007 } } });
  const off = JSON.parse(JSON.stringify(withRates));
  off.currency.base = "";
  assert.deepEqual(D.toOps(withRates, off), [{ op: "set_currency", currency: null }]);
});

test("regression: 대화상자의 사용자 단위계·환율표 칸이 모델을 고치고 기준 화폐 칸은 잠긴다(가짜 DOM)", () => {
  const made = [];
  const document = {
    createElement(tag) {
      const e = { tag, attrs: {}, kids: [], setAttribute(k, v) { this.attrs[k] = v; }, append(...k) { this.kids.push(...k); }, value: "", checked: false, disabled: false };
      made.push(e);
      return e;
    },
  };
  const d = D.dialog(document, { units_system: "SI" });
  const by = (label) => made.find((e) => e.attrs["aria-label"] === label);
  assert.equal(by("환율 USD").disabled, true, "기준 화폐가 없으면 환율 칸이 잠긴다");
  by("기준 화폐").value = "KRW"; by("기준 화폐").onchange();
  assert.deepEqual(["KRW", "USD", "EUR", "JPY"].map((c) => by(`환율 ${c}`).disabled), [true, false, false, false]);
  by("환율 USD").value = "1350"; by("환율 USD").onchange();
  by("사용자 단위계 이름").value = "구조"; by("사용자 단위계 이름").onchange();
  by("사용자 단위계 단위 목록").value = "mm, kN, MPa"; by("사용자 단위계 단위 목록").onchange();
  by("단위계").value = D.CUSTOM; by("단위계").onchange();
  assert.deepEqual(d.ops().map((o) => o.op), ["set_custom_units", "set_units_system", "set_currency"]);
  assert.deepEqual(d.ops()[2].currency, { base: "KRW", rates: { USD: 1350 } });
});

const fakeDom = () => {
  const made = [];
  const document = {
    createElement(tag) {
      const e = { tag, attrs: {}, kids: [], setAttribute(k, v) { this.attrs[k] = v; }, append(...k) { this.kids.push(...k); }, value: "", checked: false, disabled: false, hidden: false, textContent: "" };
      made.push(e);
      return e;
    },
  };
  return { document, by: (label) => made.findLast((e) => e.attrs["aria-label"] === label) };
};

test("regression: M4 기준 화폐를 바꾸면 다른 환율을 새 기준으로 다시 계산한다(1 USD = 1350 KRW, 1 JPY = 9 KRW 시험용 값)", () => {
  const cur = { base: "KRW", rates: { KRW: "", USD: "1350", EUR: "", JPY: "9" } };
  const r = D.rebase(cur, "USD");
  assert.equal(r.base, "USD");
  assert.deepEqual(r.rates, { KRW: String(Number((1 / 1350).toPrecision(12))), USD: "", EUR: "", JPY: String(Number((9 / 1350).toPrecision(12))) });
  assert.equal(r.cleared, false);
  // 새 기준 환율이 비어 있으면 계산할 수 없어 모두 지우고 알린다(값이 있었을 때만 cleared)
  assert.deepEqual(D.rebase(cur, "EUR"), { base: "EUR", rates: { KRW: "", USD: "", EUR: "", JPY: "" }, cleared: true, rebased: false });
  assert.equal(D.rebase({ base: "KRW", rates: { KRW: "", USD: "", EUR: "", JPY: "" } }, "EUR").cleared, false);
  // 끄거나 처음 고르면 칸을 그대로 둔다
  assert.deepEqual(D.rebase(cur, "").rates, cur.rates);
  assert.deepEqual(D.rebase({ base: "", rates: { KRW: "", USD: "5", EUR: "", JPY: "" } }, "KRW").rates.USD, "5");
  // 되돌아가면 원래 값(12자리 반올림 안에서)
  const back = D.rebase({ base: r.base, rates: r.rates }, "KRW");
  assert.equal(back.base, "KRW");
  assert.deepEqual([back.rates.USD, back.rates.JPY], ["1350", "9"]);
});

test("regression: M4 대화상자에서 기준 화폐를 바꾸면 환율 칸 글이 다시 계산되고 저장 편집도 그 값이다(가짜 DOM)", () => {
  const { document, by } = fakeDom();
  const d = D.dialog(document, { units_system: "SI", currency: { base: "KRW", rates: { USD: 1350, JPY: 9 } } });
  by("기준 화폐").value = "USD"; by("기준 화폐").onchange();
  assert.equal(by("환율 JPY").value, String(Number((9 / 1350).toPrecision(12))));
  assert.equal(by("환율 KRW").value, String(Number((1 / 1350).toPrecision(12))));
  assert.equal(by("환율 USD").value, "");
  assert.equal(by("환율표 안내").hidden, false);
  const ops = d.ops();
  assert.deepEqual(ops.map((o) => o.op), ["set_currency"]);
  assert.equal(ops[0].currency.base, "USD");
  assert.equal(ops[0].currency.rates.KRW, Number((1 / 1350).toPrecision(12)));
  assert.equal(ops[0].currency.rates.JPY, Number((9 / 1350).toPrecision(12)));
  // 새 기준 환율이 비어 있으면 칸을 비우고 안내
  const { document: doc2, by: by2 } = fakeDom();
  const d2 = D.dialog(doc2, { currency: { base: "KRW", rates: { USD: 1350 } } });
  by2("기준 화폐").value = "EUR"; by2("기준 화폐").onchange();
  assert.equal(by2("환율 USD").value, "");
  assert.match(by2("환율표 안내").textContent, /비웠습니다/);
  assert.deepEqual(d2.ops()[0].currency, { base: "EUR", rates: {} });
});

test("regression: L7 사용자 단위계를 골랐는데 이름이 비면 저장 대신 안내하고 고치던 칸 그대로 다시 연다", async () => {
  const { document, by } = fakeDom();
  const d = D.dialog(document, { units_system: "SI" });
  assert.equal(d.problem(), null);
  by("단위계").value = D.CUSTOM; by("단위계").onchange();
  assert.match(d.problem(), /이름이 비어/);
  assert.equal(by("단위계 안내").hidden, false);
  by("사용자 단위계 이름").value = "구조"; by("사용자 단위계 이름").onchange();
  assert.equal(d.problem(), null);
  assert.equal(by("단위계 안내").hidden, true);
  // flow: 첫 저장은 막혀 같은 칸으로 다시 열리고(편집 없음), 이름을 적으면 저장된다
  const sent = [];
  const seen = [];
  const { document: doc, by: by3 } = fakeDom();
  const open = D.flow({
    document: doc, settings: () => ({ units_system: "SI" }), edit: async (op) => { sent.push(op); return true; },
    ask: async () => {
      seen.push([by3("단위계").value, by3("단위계 안내")?.hidden]);
      if (seen.length === 1) { by3("단위계").value = D.CUSTOM; by3("단위계").onchange(); return "저장"; }
      by3("사용자 단위계 이름").value = "구조"; by3("사용자 단위계 이름").onchange();
      return "저장";
    },
  });
  assert.equal(await open(), "saved");
  assert.equal(seen.length, 2);
  assert.equal(seen[1][0], D.CUSTOM, "다시 열린 대화상자는 고르던 단위계를 그대로 보인다");
  assert.deepEqual(sent[0].ops.map((o) => o.op), ["set_custom_units", "set_units_system"]);
});

test("regression: L1 선택 중인 사용자 단위계의 이름을 바꾸면 단위계를 먼저 옮기고, 바꾼 이름을 고르면 정의 뒤에 다시 고른다", () => {
  const base = D.read({ units_system: "구조", custom_units: { name: "구조", picks: ["mm"] } });
  const renamed = JSON.parse(JSON.stringify(base));
  renamed.custom.name = "구조2";
  assert.deepEqual(D.toOps(base, renamed).map((o) => [o.op, o.system ?? o.custom_units?.name]), [["set_units_system", "SI"], ["set_custom_units", "구조2"], ["set_units_system", "구조2"]]);
  // 이름은 그대로 단위 목록만: 단위계 편집 없음. 다른 단위계로 옮기면서 정의를 지우면 옮기는 편집 하나로 끝
  const away = JSON.parse(JSON.stringify(base));
  away.units = "USCS"; away.custom.name = "";
  assert.deepEqual(D.toOps(base, away).map((o) => [o.op, o.system ?? null]), [["set_units_system", "USCS"], ["set_custom_units", null]]);
});
