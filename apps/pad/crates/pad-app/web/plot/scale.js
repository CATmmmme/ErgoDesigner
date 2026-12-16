// 축 눈금·범위·좌표 변환(순수 계산, DOM 없음).
// 눈금 간격: Paul Heckbert, "Nice Numbers for Graph Labels", Graphics Gems (1990) — 1·2·5·10 배 간격.
// 로그 축: 상용로그(log10) 변환, 0 이하 값은 NaN(선이 끊김) [AI 제안: 계획서 8.3 '로그 축·NaN 끊김'의 해석].

export function niceNum(range, round) {
  const exp = Math.floor(Math.log10(range));
  const f = range / 10 ** exp;
  const nf = round ? (f < 1.5 ? 1 : f < 3 ? 2 : f < 7 ? 5 : 10) : (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10);
  return nf * 10 ** exp;
}

export function fmtTick(v, step) {
  if (v === 0) return "0";
  const a = Math.abs(v);
  if (a >= 1e6 || a < 1e-4) return v.toExponential(0).replace("e+", "e");
  const dec = Math.min(10, Math.max(0, -Math.floor(Math.log10(step))));
  return v.toFixed(dec);
}

// 선형 축 눈금: [min,max] 안의 값만.
export function linearTicks(min, max, count = 6) {
  const range = max - min;
  if (!(range > 0) || !Number.isFinite(range)) return { major: [], minor: [] };
  const step = niceNum(niceNum(range, false) / (count - 1), true);
  const first = Math.ceil(min / step - 1e-9);
  const major = [];
  for (let i = first; i * step <= max + step * 1e-9; i++) {
    if (!(Math.abs(i) < 2 ** 53)) return { major: [], minor: [] }; // 눈금 간격이 축 값의 해상도보다 작아 i++ 가 나아가지 않음(옛 판은 끝없이 돌았다) → 눈금 없음 [R0625]
    const v = Number((i * step).toPrecision(12)); // 부동소수 누적 오차 제거
    major.push({ v, label: fmtTick(v, step) });
  }
  return { major, minor: [] };
}

// 로그 축 눈금: 10^k 는 주눈금(라벨), 2..9 ×10^k 는 보조눈금. 10 데카드를 넘으면 보조눈금 생략.
export function logTicks(min, max) {
  if (!(min > 0) || !(max > min)) return { major: [], minor: [] };
  const k0 = Math.floor(Math.log10(min)), k1 = Math.ceil(Math.log10(max));
  if (!Number.isFinite(k1)) return { major: [], minor: [] }; // max = ∞ 이면 k 반복이 끝나지 않고 메모리를 채웠다 → 눈금 없음 [R0625]
  const major = [], minor = [];
  for (let k = k0; k <= k1; k++) {
    const d = 10 ** k;
    if (d >= min * (1 - 1e-12) && d <= max * (1 + 1e-12)) major.push({ v: d, label: fmtTick(d, d) });
    if (k1 - k0 <= 10) for (let m = 2; m <= 9; m++) if (m * d >= min && m * d <= max) minor.push(m * d);
  }
  return { major, minor };
}

// 보이는 값 모음에서 자동 범위. 값이 없으면 [0,1](로그는 [1,10]), 한 점이면 ±1(로그는 ×/÷10). 여백 5 %.
export function autoRange(arrays, log) {
  let lo = Infinity, hi = -Infinity;
  for (const a of arrays) for (let i = 0; i < a.length; i++) {
    const v = a[i];
    if (Number.isFinite(v) && (!log || v > 0)) { if (v < lo) lo = v; if (v > hi) hi = v; }
  }
  if (lo > hi) return log ? [1, 10] : [0, 1];
  if (log) return lo === hi ? [lo / 10, hi * 10] : [lo / 10 ** (0.05 * Math.log10(hi / lo)), hi * 10 ** (0.05 * Math.log10(hi / lo))];
  if (lo === hi) return [lo - 1, hi + 1];
  const pad = (hi - lo) * 0.05;
  return [lo - pad, hi + pad];
}

// 숫자 서식(차트 꾸미기): fixed = 고정 소수 자릿수, sci = 지수 표기. 그 밖(auto)은 null → fmtTick 그대로.
export function formatTick(v, fmt, digits = 2) {
  if (fmt === "fixed") return v.toFixed(digits);
  if (fmt === "sci") return v.toExponential(digits);
  return null;
}

// 선형 축 부 눈금: 주눈금 간격을 4(간격 가수 2) 또는 5 등분. 주눈금이 둘 미만이면 간격을 몰라 없음.
export function subdivide(major, min, max) {
  if (major.length < 2) return [];
  const step = major[1].v - major[0].v, n = Math.round(step / 10 ** Math.floor(Math.log10(step))) === 2 ? 4 : 5, sub = step / n, out = [];
  for (let k = Math.ceil(min / sub - 1e-9); k * sub <= max + sub * 1e-9; k++) {
    if (!(Math.abs(k) < 2 ** 53)) return []; // linearTicks 와 같은 까닭 [R0625]
    if (k % n !== 0) out.push(Number((k * sub).toPrecision(12)));
  }
  return out;
}

// 축 = 보이는 범위 + 변환. t(v): 데이터 값 → 선형화된 값(로그면 log10, 0 이하는 NaN).
// minor: true 면 부 격자 켬(선형도 나눔), false 면 끔(로그의 기본 보조눈금도), 없으면 옛 동작. fmt·digits: 눈금 숫자 서식.
export function makeAxis({ min, max, log = false, minor, fmt, digits }) {
  const t = log ? (v) => (v > 0 ? Math.log10(v) : NaN) : (v) => v;
  const tmin = t(min), tmax = t(max);
  const ticks = () => {
    const k = log ? logTicks(min, max) : linearTicks(min, max);
    if (fmt === "fixed" || fmt === "sci") k.major = k.major.map(({ v }) => ({ v, label: formatTick(v, fmt, digits) }));
    if (minor === false) k.minor = [];
    else if (minor === true && !log) k.minor = subdivide(k.major, min, max);
    return k;
  };
  return { min, max, log, t, tmin, tmax, minorOn: minor === true, ticks };
}
