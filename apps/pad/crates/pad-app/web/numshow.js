// 읽는 숫자의 한 꼴(R0737 polish → R0752 2차 '숫자 꼴 통일'): 판정 표·결론 큰 수·판정 요약·도식 읽기 전용 값·작업대 판정 칩과 후보 표가 이 파일 하나를 쓴다.
//  - 천 단위 쉼표, 1000 이상은 정수·그 밑은 소수 셋까지(끝의 0 은 뺀다) — 결론 줄 "24,329" 와 같은 꼴.
//  - |x| ≥ 1e7 은 팩 엔진(선정기 tools.exp_text(f"{x:.4g}"), R0752)과 같은 '2.095×10¹⁰' 꼴: 가수 유효 숫자 넷(끝의 0·소수점 뺌), 반올림은 정확한 십진 전개에서
//    반 짝수(파이썬 %.4g 와 같게), 가수가 10 이 되면 지수를 올린다. 엔진 글의 지수꼴('2.095e+10')도 수로 읽어 같은 꼴로.
//    음의 지수(1.2e-05)는 소수 셋에서 0 이 되므로 그대로 둔다. 이미 '×10ⁿ' 꼴인 글은 numsIn 이 건드리지 않는다(앞뒤 글자 조건).
// Rust 짝: pad-file export/selector.rs num_show·is_bare_num(공용 사례 표 tests/fixtures/board_filter_cases.json num_show_cases 가 같은 답을 본다).
// 고전 스크립트이자 CommonJS: 브라우저는 window.padNumShow, node 는 require(), 장면 모듈(scene/number-format.js)은 import 로 실행해 globalThis 에서 받는다.
(function () {
  const GROUP = new Intl.NumberFormat("en-US", { maximumFractionDigits: 3 });
  const GROUP_INT = new Intl.NumberFormat("en-US", { maximumFractionDigits: 0 });
  const SUP = "⁰¹²³⁴⁵⁶⁷⁸⁹";
  /** |n| ≥ 1e7 의 '2.095×10¹⁰'. 정확한 십진 전개(1e21 밑은 toFixed(30) — 2²³ 이상이라 소수 29자리면 정확, 그 위는 정수라 BigInt)에서 유효 넷으로 반 짝수 반올림. */
  const sci = (n) => {
    const a = Math.abs(n);
    const [int, frac = ""] = (a < 1e21 ? a.toFixed(30) : BigInt(a).toString()).split(".");
    const digits = int + frac;
    let m = Number(digits.slice(0, 4));
    const rest = digits.slice(4).replace(/0+$/, "");
    if (rest > "5" || (rest === "5" && m % 2 === 1)) m += 1;
    let e = int.length - 1;
    if (m === 10000) [m, e] = [1000, e + 1];
    const sup = String(e).replace(/\d/g, (d) => SUP[d]);
    return `${n < 0 ? "-" : ""}${m / 1000}×10${sup}`;
  };
  /** 수 하나를 읽는 꼴로. 유한하지 않으면 String(n). */
  const numShow = (n) => (!Number.isFinite(n) ? String(n) : Math.abs(n) >= 1e7 ? sci(n) : (Math.abs(n) >= 1000 ? GROUP_INT : GROUP).format(n));
  /** 맨 숫자 글(부호·소수점·양의 지수만): '1575.840', '2.095e+10'. 단위·식·0 으로 시작하는 정수('007')는 아니다. */
  const BARE_NUM = /^-?(0|[1-9]\d*)(\.\d+)?([eE]\+?\d+)?$/;
  /** 글이 맨 숫자면 numShow, 아니면 그대로. */
  const bareNum = (s) => (BARE_NUM.test(s) ? numShow(Number(s)) : s);
  /**
   * 글 속 낱개 수를 numShow 로("15855044 ≥ 30000" → "15,855,044 ≥ 30,000", "6.444e+09 ≥ 20000" → "6.444×10⁹ ≥ 20,000").
   * 앞이 글 처음·공백·비교 기호·여는 괄호이고 뒤가 글 끝·공백·닫는 괄호일 때만 — 형번('SR 25V')·식·날짜 안의 수는 건드리지 않는다.
   */
  const numsIn = (text) => String(text).replace(/(^|[\s≥≤<>=(])(-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE]\+?\d+)?)(?=$|[\s)])/g, (_, pre, n) => `${pre}${numShow(Number(n))}`);
  const api = { numShow, bareNum, numsIn, BARE_NUM };
  if (typeof window !== "undefined") window.padNumShow = api; // 시험의 vm 판은 window 가 전역과 다른 객체일 수 있다 — 고전 스크립트들은 window 에서 찾는다
  globalThis.padNumShow = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})();
