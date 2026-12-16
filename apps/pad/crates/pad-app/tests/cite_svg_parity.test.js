// 교재 인용 그림: 웹 정화(books/state.js sanitizeSvg)와 코어 검사(Rust pad-core regions::cite svg_check)가 같은 표본 묶음에서 같은 판정을 내는지(S4 결함 찾기 보안2).
// 표본 `crates/pad-core/tests/svg_samples.json` 은 Rust 시험(crates/pad-core/tests/cite_svg.rs)도 읽는다. ok=true 는 '거절·삭제 없이 그대로 통과', false 는 '거절(Rust)·삭제 또는 null(웹)'.
// 실행: node --test crates/pad-app/tests/cite_svg_parity.test.js — 진짜 DOMParser 판정은 books_screen.mjs 가 같은 표본으로 크롬에서 다시 본다.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const S = require("../web/books/state.js");
const { MiniDOMParser } = require("./common/mini_xml.cjs");

const samples = JSON.parse(fs.readFileSync(path.join(__dirname, "../../pad-core/tests/svg_samples.json"), "utf8"));

test("같은 표본 묶음: 웹 정화가 하나도 안 지우면 ok, 지우거나 못 읽으면 not ok — Rust 시험과 같은 정답", () => {
  assert.ok(samples.length > 40);
  const wrong = [];
  for (const s of samples) {
    const j = S.svgJudge(s.svg, MiniDOMParser);
    const clean = j.out !== null && j.dropped === 0;
    if (clean !== s.ok) wrong.push(`${s.name}: 기대 ok=${s.ok}, 실제 out=${j.out === null ? "null" : "있음"} dropped=${j.dropped}`);
    if (!s.ok && j.out !== null) {
      // 거절할 표본이 정화로 살아남아도 위험한 것은 남지 않아야 한다
      assert.doesNotMatch(j.out, /javascript:|\son\w+=|href=|\ssrc=|url\((?!#)|\\|<(script|foreignobject|image|use|a)[\s>/]/i, `${s.name}: 위험한 글이 남음`);
    }
  }
  assert.deepEqual(wrong, [], "판정이 다른 표본");
});

test("ok 표본은 정화한 글도 코어가 쓰는 속성 모양을 그대로 지닌다(국지 확인: url(#id)·style·따옴표)", () => {
  const out = S.sanitizeSvg('<svg xmlns="http://www.w3.org/2000/svg"><rect style="fill:red" fill="url(#g)" title="a&amp;b"/></svg>', MiniDOMParser);
  assert.match(out, /style="fill:red"/);
  assert.match(out, /fill="url\(#g\)"/);
  assert.match(out, /title="a&amp;b"/);
});

// ── 웹 정화 출력 → 코어 검사 길(S4 결함 찾기 2회차 1번) ──
// 성질: 웹 정화(svgJudge)가 내는 글은 늘 Rust svg_check 를 통과한다(웹이 그림을 정화해 보내고 코어가 그 글을 다시 검사하므로, 어긋나면 정상 그림이 열 때 지워진다).
// 입력 = 공용 표본 전부 + 고정 시드 퍼징(common/svg_fuzz.cjs). 출력 묶음은 `crates/pad-core/tests/svg_web_out.json` 에 두고 Rust 시험이 읽는다.
// 웹 코드를 고쳐 출력이 바뀌면 이 시험이 실패한다 — `UPDATE_SVG_WEB_OUT=1 node --test …` 로 다시 만들고 Rust 시험(cargo test -p pad-core --test cite_svg)을 돌린다.
const { fuzzInputs } = require("./common/svg_fuzz.cjs");
const FUZZ_RUNS = [[7, 3000], [11, 2000]];
const OUT_FILE = path.join(__dirname, "../../pad-core/tests/svg_web_out.json");
function webOutputs() {
  const inputs = samples.map((s) => s.svg);
  for (const [seed, n] of FUZZ_RUNS) inputs.push(...fuzzInputs(seed, n));
  const outs = new Set();
  let nulls = 0;
  for (const s of inputs) {
    const o = S.sanitizeSvg(s, MiniDOMParser);
    if (typeof o === "string") outs.add(o); else nulls += 1;
  }
  return { outs: [...outs].sort(), total: inputs.length, nulls };
}

test("웹 정화 출력 묶음이 코어 시험이 읽는 파일과 같다(고정 시드 퍼징 + 공용 표본)", () => {
  const { outs, total, nulls } = webOutputs();
  assert.ok(outs.length > 800 && total >= 5000, `출력이 너무 적다: ${outs.length}/${total}`);
  console.log(`  웹 정화 입력 ${total}개 → 출력 ${outs.length}개(null ${nulls})`);
  if (process.env.UPDATE_SVG_WEB_OUT) fs.writeFileSync(OUT_FILE, JSON.stringify(outs) + "\n");
  assert.deepEqual(JSON.parse(fs.readFileSync(OUT_FILE, "utf8")), outs, "svg_web_out.json 이 옛 것 — UPDATE_SVG_WEB_OUT=1 로 다시 만든 뒤 cargo 시험을 돌리세요");
});

test("웹 정화 출력은 다시 정화해도 같고 하나도 안 지운다(멱등)", () => {
  const bad = [];
  for (const o of webOutputs().outs) {
    const j = S.svgJudge(o, MiniDOMParser);
    if (j.out !== o || j.dropped !== 0) bad.push(o.slice(0, 120));
  }
  assert.deepEqual(bad.slice(0, 5), [], `다시 정화하면 달라지는 출력 ${bad.length}개`);
});
