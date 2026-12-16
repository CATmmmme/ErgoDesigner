// 영역 종류 등록표(P2-C2): 영역 종류마다 그리기·편집·확정·인쇄·머리띠·＋ 메뉴 항목을 한 곳에 건다.
// 편집 화면(app.js)과 인쇄 화면(print.js)은 종류를 이름으로 분기하지 않고 이 표에서 찾는다. 두 화면이 서로 다른 조각을 같은 종류에 합쳐 등록한다.
// 종류 스크립트(web/regions/*.js)는 app.js·print.js 보다 먼저 올라와 register 만 부른다. 표에 없는 종류는 unsupported 상자(내용은 보존, 편집·인쇄 안 함).
//
// 종류 정의(def)의 칸(모두 선택):
//   order   ＋ 메뉴 순서(작은 것이 앞, 기본 100)
//   label   영역 이름 앞부분("수식" → "수식 영역 3", 화면 낭독기가 읽는다)
//   menu    ＋ 메뉴 항목 {id, label, icon, kind: "button"|"select", title, placeholder, enabled(doc), insert(value) → 추가 op 칸}
//   tools   (view) → 머리줄 단추 목록 [[class, icon, 안내글], …]. 없으면 기본 단추
//   draw    (row) → 편집 본문을 row.body 에 만든다. false 를 돌려주면 이 화면이 못 읽는 영역이라 보존 상자로 둔다
//   band    (row) → 영역 머리띠 요소 또는 null(도구 이름·판정 칩 등 종류가 쓰는 자리, 머리줄 아래에 붙는다)
//   name    (row) → 영역 이름 뒤에 붙일 말(예: ": 도구 이름") 또는 ""
//   commit  (row, text, ack) → 확정 op 를 보낸다
//   drop    (row) → 영역이 화면에서 사라질 때(문서 바꿈·닫기·가상화 접기·영역 지움) 종류가 쥔 관찰자·프레임을 놓는다. 여러 번 불려도 안전해야 한다
//   print   (document, region, ctx) → 인쇄 요소(.pregion). ctx = {results, markup, serializer, selView, tools, mechInfo}
(function (root) {
  const defs = new Map();
  // Rust 가 주는 영역 종류 키: 지금은 kind, 병렬 갈래가 type 으로 줄 수 있어 둘 다 읽는다.
  const kindOf = (view) => (view && (view.kind ?? view.type)) || "";
  const register = (kind, def) => {
    if (!kind || typeof kind !== "string") throw new Error("영역 종류 이름이 필요합니다");
    defs.set(kind, { ...(defs.get(kind) || {}), ...def, kind });
  };
  const get = (kind) => defs.get(kind) || null;
  // ＋ 메뉴 항목 목록(order 순서). 각 항목에 등록한 종류(of)를 붙여 돌려준다.
  const menuItems = () =>
    [...defs.values()]
      .filter((d) => d.menu)
      .sort((a, b) => (a.order ?? 100) - (b.order ?? 100))
      .flatMap((d) => [].concat(d.menu).map((m) => ({ ...m, kind: m.kind === "select" ? "select" : "button", of: d.kind }))); // menu 는 항목 하나 또는 배열(메커니즘북 선정·펼쳐보기처럼 한 종류가 항목 둘)
  // 등록표에 없는 종류의 자리 상자. where: "edit" | "print"
  const unsupported = (document, where) => {
    const box = document.createElement("div");
    box.className = where === "print" ? "keep" : "static";
    box.textContent = where === "print" ? "(지원 전 영역 — 인쇄하지 않음)" : "(지원 전 영역 — 그대로 보존)";
    return box;
  };
  const api = { register, get, kindOf, menuItems, unsupported };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padKinds = root.padKinds || api;
})(typeof window !== "undefined" ? window : globalThis);
