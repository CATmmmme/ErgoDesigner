// 한글 자판 상태로 친 명령을 두벌식 자판 위치의 영문으로 되돌린다(ㅣㅑㅜㄷ → line).
// 배열 근거: 두벌식 표준 배열(KS X 5002). 유니코드 한글 음절 = 0xAC00 + (초성×21 + 중성)×28 + 종성.
const INITIAL = 'r R s e E f a q Q t T d w W c z x v g'.split(' ');
const MEDIAL = 'k o i O j p u P h hk ho hl y n nj np nl b m ml l'.split(' ');
const FINAL = ['', ...'r R rt s sw sg e f fr fa fq ft fx fv fg a q qt t T d w c z x v g'.split(' ')];
const JAMO = new Map();
[...'ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ'].forEach((c, i) => JAMO.set(c, INITIAL[i]));
[...'ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ'].forEach((c, i) => JAMO.set(c, MEDIAL[i]));
Object.entries({ ㄳ: 'rt', ㄵ: 'sw', ㄶ: 'sg', ㄺ: 'fr', ㄻ: 'fa', ㄼ: 'fq', ㄽ: 'ft', ㄾ: 'fx', ㄿ: 'fv', ㅀ: 'fg', ㅄ: 'qt' })
  .forEach(([k, v]) => JAMO.set(k, v));

export const hasHangul = (text) => [...text].some((ch) => JAMO.has(ch) || (ch >= '가' && ch <= '힣'));

export function toLatin(text) {
  let out = '';
  for (const ch of text) {
    const code = ch.codePointAt(0) - 0xac00;
    if (code >= 0 && code < 11172) out += INITIAL[Math.floor(code / 588)] + MEDIAL[Math.floor((code % 588) / 28)] + FINAL[code % 28];
    else out += JAMO.get(ch) ?? ch;
  }
  return out.toLowerCase();
}

/** 명령 이름·별칭 표. 한글 동의어(선·원·호·치수 …)는 그대로 둔다. */
export const COMMANDS = {
  line: { aliases: ['l'], ko: ['선'] },
  circle: { aliases: ['c'], ko: ['원'] },
  arc: { aliases: ['a'], ko: ['호'] },
  dimension: { aliases: ['dim', 'dimaligned', 'dal'], ko: ['치수'] },
  undo: { aliases: ['u'], ko: ['취소'] },
};

/** 글 → 명령 이름(없으면 null). 영문·별칭·한글 동의어 → 한글 자판 상태 영문 순으로 찾는다. */
export function resolveCommand(text) {
  const t = text.trim();
  const find = (w) => Object.entries(COMMANDS).find(([name, c]) => name === w || c.aliases.includes(w) || c.ko.includes(w))?.[0] ?? null;
  return find(t.toLowerCase()) ?? (hasHangul(t) ? find(toLatin(t)) : null);
}

/** 옵션 입력(예: 한글 자판으로 친 'c' 'ㅊ')을 현재 프롬프트 옵션에 맞을 때만 영문으로 바꾼다. */
export function latinOption(text, options) {
  if (!hasHangul(text)) return text;
  const latin = toLatin(text.trim());
  return latin && options.some((o) => String(o).toLowerCase().startsWith(latin)) ? latin : text;
}
