// 즐겨찾기·최근(SPEC 5절). 즐겨찾기 = 1차 책갈피와 같은 목록 — `.odyssey/app.json` 의 `bookmarks`(기기끼리 동기화),
// 최근 = `.odyssey/workspace.json` 의 `recent`(이 기기만, 동기화 안 함). 순수 함수만(node 시험).
export const FAVORITES_FILE = ".odyssey/app.json";
export const FAVORITES_KEY = "bookmarks"; // 1차 책갈피 키 그대로 — 옛 볼트도 그대로 읽힌다
export const RECENT_FILE = ".odyssey/workspace.json";
export const RECENT_KEY = "recent";
export const RECENT_MAX = 20;

/** 즐겨찾기 넣기·빼기 → 새 목록 */
export function toggleFavorite(list, path) {
  const cur = Array.isArray(list) ? list : [];
  return cur.includes(path) ? cur.filter((p) => p !== path) : [...cur, path];
}

/** 최근 맨 앞에 넣기(겹치면 앞으로, 최대 RECENT_MAX) → 새 목록 */
export function pushRecent(list, path, max = RECENT_MAX) {
  const cur = Array.isArray(list) ? list.filter((p) => typeof p === "string" && p !== path) : [];
  return [path, ...cur].slice(0, max);
}

/** 이름 바꾸기·지우기 반영(re: 옛 경로 → 새 경로, 지운 것은 null) */
export function remapPaths(list, re) {
  if (!Array.isArray(list)) return [];
  const out = [];
  for (const p of list) { const n = re(p); if (n && !out.includes(n)) out.push(n); }
  return out;
}
