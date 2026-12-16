// 폰에서 뜻이 없는 설정 줄을 거른다(R0748 폰 2단계, 순수) — 앱이 알린 줄(`__ergoSettings()`)은 데스크톱·폰이 같고, 폰 설정 화면이 그 가운데 폰에 없는 기능의 줄을 빼고 까닭을 한 줄로 알린다.
// 줄을 끄는 게 아니라 뺀다: 끄면 꺼진 칸 수십 개가 한 화면을 채운다(허브 시계 줄 열여섯). 빠진 줄은 갈래 맨 아래 한 줄이 이름과 까닭을 말한다. 앱에는 아무 것도 보내지 않는다 — 앱 쪽 값은 그대로다.
// 기기에만 있는 값(글자 크기 `ui.font_scale`·분할·열)은 앱이 줄로 알리지 않는다(연동.md §20) — 여기서 볼트에 쓰는 길을 만들지 않는다.

/** 앱 id → 규칙 [{label(빠진 것 이름), why(까닭), test(줄)}] — 줄이 하나라도 맞아야 그 규칙의 안내가 뜬다 */
export const PHONE_OFF = {
  note: [
    // 노트의 옛 동기화 칸(옛 서버 연결·기기 목록)은 폰에서 뜻이 없다 — 폰의 동기화는 설정의 '동기화' 갈래 하나(디자이너 동기화, 연동.md §25). 줄을 눌러 열면 그 칸이 폰에서 뜻 없는 곳으로 간다
    { label: "노트 동기화", why: "폰의 동기화는 '동기화' 갈래 하나예요(노트는 거기서 켜면 맞춰져요)", test: (r) => r.id === "syncpane" },
  ],
  hub: [
    { label: "시계 색·시계 모양·바탕화면 시계 크기", why: "폰 허브에는 시계가 없어요(바탕화면 시계는 데스크톱 몫)", test: (r) => /^clock_/.test(r.id) || r.id === "desk_scale" },
    { label: "전체화면", why: "창은 데스크톱에만 있어요", test: (r) => r.id === "act_fullscreen" },
    { label: "내보내기·가져오기·저장 위치", why: "폴더·zip 파일을 고르는 창이 폰에는 아직 없어요(폰 볼트는 앱 전용 폴더 하나)", test: (r) => r.id === "act_io" || r.id === "act_location" },
  ],
};

/** 한 앱의 줄을 거른다 → {rows: 남는 줄, notes: ["빠진 것 — 까닭", …]} */
export function phoneAdjust(app, rows) {
  const rules = PHONE_OFF[app] || [];
  if (!rules.length) return { rows, notes: [] };
  const notes = [];
  let keep = rows;
  for (const rule of rules) {
    const out = keep.filter((r) => rule.test(r));
    if (!out.length) continue;
    keep = keep.filter((r) => !rule.test(r));
    notes.push(`폰에서 뺀 줄 — ${rule.label}: ${rule.why}.`);
  }
  return { rows: keep, notes };
}
