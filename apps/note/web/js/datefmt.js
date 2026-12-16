// 지역 시각을 글로 — 여러 곳이 손으로 조립하던 YYYY-MM-DD·HH:MM 을 한 곳에(R0446). 구분 글만 부른 쪽이 고른다.
export const pad2 = (n) => String(n).padStart(2, "0");
/** YYYY-MM-DD(sep 로 구분) */
export const ymd = (d, sep = "-") => `${String(d.getFullYear()).padStart(4, "0")}${sep}${pad2(d.getMonth() + 1)}${sep}${pad2(d.getDate())}`;
/** HH:MM(sep 로 구분) */
export const hm = (d, sep = ":") => `${pad2(d.getHours())}${sep}${pad2(d.getMinutes())}`;
