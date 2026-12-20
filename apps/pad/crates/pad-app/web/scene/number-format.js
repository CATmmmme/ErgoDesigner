// 원본: OdysseySelector 2973f202 webapp/scene/number-format.js — 패드에서 더한 곳: formatShown(읽기 전용 값, 감사 2612 지적 21)
// 숫자 표시·증감·입력 확정의 한 계약(순수 함수, DOM 없음 — node 에서도 돈다). md-number 와 scene/core.js 가 같이 쓴다.
//  - 값은 그대로 보인다: 칸의 기본 자릿수(decimals 또는 step 의 자리)와 '값 자신이 필요로 하는 자리' 중 큰 쪽(학술 N1: s=41.5 가 42 로 보이던 것).
//  - ± 는 값 + step(격자에 강제로 맞추지 않는다). 입력 확정은 글자를 그대로 읽는다(반올림 없음, 부동소수 잡음만 정리).
//  - 정리(cleanNumber)는 유효숫자 15자리: 0.1+0.2 → 0.3.  표시 자릿수 상한 MAX_DECIMALS, step 하한 MIN_STEP(= 그 상한보다 두 자리 위, 단계 맞춤 보정 두 자리 몫).

import "../numshow.js"; // 읽는 숫자의 한 꼴(globalThis.padNumShow) — 판정 표·결론과 같은 꼴(R0752 2차)

/** 소수 자리 상한. toFixed 는 100 까지 받지만 표시·반올림에는 20 이면 충분하다. */
export const MAX_DECIMALS = 20;
/** step 의 하한. 이보다 작은 단계는 표시·단계 맞춤(소수 MAX_DECIMALS 자리)에서 0 으로 사라진다(학술 E3 잔여). */
export const MIN_STEP = 1e-18;

/** 숫자 하나가 필요로 하는 소수 자리(지수 표기 포함: 1e-7 → 7, 2.5e-7 → 8). 0..MAX_DECIMALS. */
export function decimalsOfNumber(x) {
  const m = /^(\d+)(?:\.(\d+))?(?:e([+-]?\d+))?$/i.exec(String(Math.abs(x)));
  if (!m) { return 0; }
  const frac = m[2] ? m[2].length : 0;
  const exp = m[3] ? parseInt(m[3], 10) : 0;
  return Math.min(MAX_DECIMALS, Math.max(0, frac - exp));
}

/** 부동소수 잡음 정리(유효숫자 15자리). 유한하지 않으면 그대로. */
export function cleanNumber(v) {
  return Number.isFinite(v) ? Number(v.toPrecision(15)) : v;
}

/** 값 자신이 필요로 하는 소수 자리(잡음 정리 뒤). */
export function valueDecimals(v) {
  return Number.isFinite(v) ? decimalsOfNumber(cleanNumber(v)) : 0;
}

/** 표시 자릿수 = max(칸 기본 자릿수, 값이 필요로 하는 자릿수), 0..MAX_DECIMALS. */
export function displayDecimals(baseDecimals, v) {
  return Math.min(MAX_DECIMALS, Math.max(baseDecimals, valueDecimals(v)));
}

/** 값을 글자로. 고정 소수점으로 값을 보존할 수 없으면 지수 표기를 허용한다. */
export function formatNumber(baseDecimals, v) {
  if (!Number.isFinite(v)) { return ""; }
  const n = cleanNumber(v);
  const text = n.toFixed(displayDecimals(baseDecimals, n));
  return Number(text) === n ? text : String(n);
}

/**
 * 읽기 전용 값(계산 결과·카탈로그 치수 — 사용자가 친 값이 아님)을 글자로: 판정 표·결론 큰 수와 같은 꼴(numshow.js numShow — 천 단위 쉼표, 1000 이상은 정수·그 밑은 소수 셋).
 * 친 값을 잃지 않으려고 자리를 늘리는 formatNumber 규칙(학술 N1)은 계산 결과에는 잡음 자리만 늘린다 — 도식 '체결 토크 137.77344' 와 결과 '137.773'(감사 2612 지적 21),
 * 도식 '축력 1575.840' 과 표 '1,576'(R0752 2차)처럼 같은 값이 다른 자릿수로 보이던 것. 칸 자릿수(baseDecimals)는 끊어서 0 이 되는 0 아닌 값(0.00012)만 formatNumber 로 둘 때 쓴다.
 */
export function formatShown(baseDecimals, v) {
  if (!Number.isFinite(v)) { return ""; }
  const n = cleanNumber(v);
  const text = globalThis.padNumShow.numShow(n);
  return Number(text.replace(/,/g, "")) === 0 && n !== 0 ? formatNumber(baseDecimals, v) : text;
}

/** ± 단추: 값 + dir × step(격자 강제 없음), 잡음만 정리. 값이 없으면 0 에서 시작. */
export function stepBy(spec, v, dir) {
  const base = Number.isFinite(v) ? v : 0;
  return cleanNumber(base + dir * (spec.step ?? 1));
}

/** 입력 글자를 숫자로(반올림 없음). 숫자가 아니면 null. 유니코드 마이너스·천 단위 쉼표 허용. */
export function parseEntry(text) {
  let t = String(text).trim().replace(/−/g, "-");
  if (t.includes(",")) {
    // 쉼표는 정수부 3자리 묶음일 때만(데스크톱 parse_number_text 의 _THOUSANDS_RE 와 같게, 학술 143회 6)
    if (!/^[+-]?\d{1,3}(,\d{3})+(\.\d+)?$/.test(t)) { return null; }
    t = t.replace(/,/g, "");
  }
  if (t === "") { return null; }
  const n = Number(t);
  return Number.isFinite(n) ? cleanNumber(n) : null;
}
