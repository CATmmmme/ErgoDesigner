// '속성 추가' 명령 고리 — / 메뉴(blocks/slashmenu.js)가 DOM 없이 불러도 되게 따로 둔다(노드 시험에서도 읽힘).
let run = null;
/** panel.js 가 지금 노트 칸 열기 함수를 넘긴다 */
export function setPropsCommand(fn) { run = fn; }
/** 지금 노트 속성 칸에 '속성 추가' — 칸이 없으면 false */
export function runPropsCommand() { return run ? run() : false; }
/** / 메뉴 항목 */
export const PROPS_SLASH = { id: "props", ko: "속성", en: "Properties", keys: "property properties frontmatter yaml metadata 머리말 메타", kind: "props", icon: "≔", props: true };
