// 명령 팔레트(tabs/palette.js)의 줄 만들기·찾기 — DOM 이 없는 순수 함수라 node 시험이 읽는다(R0746 나3).

/** 낱말마다 이름·앱 이름 어딘가에 있으면 맞음(대소문자 무시, 낱말 순서 무관) */
export function matches(row, q) {
  const words = String(q || "").toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const hay = `${row.title} ${row.group}`.toLowerCase();
  return words.every((w) => hay.includes(w));
}

/** 보일 줄: 탭 이동 + 앱 명령(앱마다 묶음) — 찾는 말에 맞는 것만 */
export function buildRows(tabs, commands, q) {
  const rows = [
    ...tabs.map((t) => ({ kind: "tab", group: "이동", title: `${t.title} 탭으로 가기`, tab: t.id })),
    ...commands.map((c) => ({ kind: "cmd", group: c.app_title, title: c.title, key: c.key || "", tab: c.app, id: c.id })),
  ];
  return rows.filter((r) => matches(r, q));
}
