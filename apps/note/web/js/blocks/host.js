// 3차 B 블록 위젯이 앱에 부탁하는 고리. app.js 가 setBlockHost 로 한 번 넘긴다(없으면 위젯은 글만 보인다).
// 고리(모두 고를 수 있음):
//  currentPath() → 지금 노트 경로
//  renderInto(el, md, fromPath) → Promise — md(끼움·그림 한 줄)를 읽기 화면처럼 그려 el 에 넣는다(정화된 HTML)
//  pageInfo(target, fromPath) → {path, title, icon}|null — 페이지 카드
//  fileInfo(target, fromPath) → Promise<{path, name, size}|null> — 파일 카드
//  openLink(target, fromPath, newTab) — 페이지·파일 열기
let host = {};

export function setBlockHost(h) { host = h || {}; }
export function blockHost() { return host; }
