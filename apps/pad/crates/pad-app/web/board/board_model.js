// 프로젝트 보드의 순수 논리(보드 설계서 2.2·2.4·3.2·3.4): 판(`board` JSON) 읽기·불변식 살피기·`board_patch` 만들기·읽는 순서·보는 자리 계산,
// 2단계부터 선(값 선 = 영역 defines/reads 로 그림·저장 안 함, `pick` 선 = board.edges)과 그 끝점 계산.
// DOM 을 모른다 — board.js(화면)·library.js(라이브러리)가 이것을 부르고, node 시험(tests/board_model.test.js)이 그대로 읽는다.
// 판의 정본은 Rust(pad_file::board)다: 고침(heal)·검사는 열 때 Rust 가 하고, 여기는 화면이 그릴 꼴로 읽고 Rust 에 보낼 op 를 만들 뿐이다.
(function (root) {
  // 카드 종류 — Rust `pad_file::board::CARD_KINDS` 와 같은 목록(opjson add_card 가 이 밖의 종류를 거절한다)
  const CARD_KINDS = Object.freeze(["handbook", "parts", "selector", "calc", "table", "sheet", "memo", "image", "cite", "region"]);
  // 카드 머리의 종류 이름(제목이 비면 이것) — 시안 `docs/시안/팩보드-시안.html` 의 머리 글과 같은 말
  const KIND_LABEL = Object.freeze({ handbook: "편람", parts: "부품", selector: "선정기", calc: "계산", table: "표", sheet: "시트", memo: "메모", image: "그림", cite: "인용", region: "영역" });
  // 새 카드 기본 크기(배율 1 의 px) [AI 제안] — 시안 카드 크기에 맞춤, 사용자가 정하지 않음(3단계: 표 380×240·시트 480×300 은 열 서넛·줄 대여섯이 보이는 크기)
  // 선정기·부품은 접힌 채로도 도식(≥72px)이 보이는 높이 — 도식이 있는 도구(선정기 8·부품 22개, 실제 팩)를 폭 340·420 에서 재어 가장 큰 필요 높이 420·430 에 10px 여유를 더했다 [사용자 2026-12-19]. 기존 카드의 저장 높이는 그대로다.
  const DEFAULT_SIZE = Object.freeze({ handbook: [360, 300], parts: [420, 440], selector: [340, 430], calcdoc: [420, 440], memo: [260, 160], calc: [300, 180], table: [380, 240], sheet: [480, 300] });
  // 크기 바꾸기 하한 [AI 제안] — 머리 줄과 한두 줄이 보이는 크기
  const MIN_W = 200, MIN_H = 120;
  // 배율 범위 [AI 제안]
  const MIN_SCALE = 0.2, MAX_SCALE = 2;

  const int = (v, d = 0) => (Number.isFinite(v) ? Math.round(v) : d);
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);

  /** 판 JSON(요약·갱신의 `board`) → 화면이 쓸 꼴. 원본 노드는 `raw` 로 지닌다(board_patch 는 노드를 통째로 바꾸므로 모르는 키까지 되보낸다).
   *  반환 { v, cards: [...], groups: [...], edges: [...], owner: Map(영역 id → 카드 id), problems: [글] } — 판이 없으면 null */
  function read(board) {
    if (!isObj(board)) return null;
    const problems = [];
    const cards = [], groups = [], owner = new Map(), ids = new Set();
    for (const raw of Array.isArray(board.nodes) ? board.nodes : []) {
      if (!isObj(raw) || typeof raw.id !== "string" || !raw.id) { problems.push("id 없는 노드"); continue; }
      if (ids.has(raw.id)) { problems.push(`겹친 노드 id ${raw.id}`); continue; }
      ids.add(raw.id);
      const box = { id: raw.id, x: int(raw.x), y: int(raw.y), width: Math.max(1, int(raw.width, MIN_W)), height: Math.max(1, int(raw.height, MIN_H)), raw };
      if (raw.type === "group") { groups.push({ ...box, label: typeof raw.label === "string" ? raw.label : "" }); continue; }
      if (raw.type !== "card") continue; // 모르는 노드 종류는 원문 보존(Rust 몫) — 화면은 그리지 않는다
      const regions = [];
      for (const r of Array.isArray(raw.regions) ? raw.regions : []) {
        if (typeof r !== "string") continue;
        if (owner.has(r)) { problems.push(`영역 ${r} 이 카드 둘에 듦`); continue; } // 불변식: 영역 하나는 카드 하나에만(먼저 온 카드가 가진다 — Rust 고침과 같은 쪽)
        owner.set(r, raw.id);
        regions.push(r);
      }
      const kind = CARD_KINDS.includes(raw.kind) ? raw.kind : "region";
      cards.push({ ...box, kind, regions, title: typeof raw.title === "string" ? raw.title : "", color: typeof raw.color === "string" ? raw.color : "", view: isObj(raw.view) ? raw.view : {} });
    }
    const edges = (Array.isArray(board.edges) ? board.edges : []).filter((e) => isObj(e) && typeof e.id === "string");
    return { v: int(board.v, 1), cards, groups, edges, owner, problems };
  }

  /** 카드 머리에 보일 이름: 제목이 있으면 그것, 없으면 종류 이름 */
  const titleOf = (card) => card.title || KIND_LABEL[card.kind] || "카드";

  /** 영역 id 목록 가운데 어느 카드에도 안 든 것(Rust 가 열 때 감싸므로 보통 없다 — 있으면 화면이 따로 모아 보인다) */
  const loose = (model, regionIds) => regionIds.filter((id) => !model?.owner.has(id));

  const sizeOf = (kind) => DEFAULT_SIZE[kind] ?? [300, 200];

  /** 카드 하나를 바꾸는 board_patch. 원본 노드를 복사해 준 필드만 덮는다(좌표·크기는 정수). */
  function patchCard(card, fields) {
    const node = { ...card.raw };
    for (const [k, v] of Object.entries(fields)) node[k] = ["x", "y", "width", "height"].includes(k) ? int(v) : v;
    return { op: "board_patch", nodes: { [card.id]: node } };
  }
  /** 여러 카드를 한 번에 옮기는 board_patch(되돌리기 한 번) — moves: [{card, x, y}] */
  function patchMoves(moves) {
    const nodes = {};
    for (const { card, x, y } of moves) nodes[card.id] = { ...card.raw, x: int(x), y: int(y) };
    return { op: "board_patch", nodes };
  }
  const clampSize = (w, h) => [Math.max(MIN_W, int(w)), Math.max(MIN_H, int(h))];

  /** 읽는 순서(설계서 2.2·9 '판의 자리대로'): Rust `pad_file::board::band_order` 와 같은 규칙.
   *  위→아래로 정렬하고, 앞 띠의 첫 카드 높이 절반보다 덜 내려온 카드는 같은 띠(같은 높이)로 보아 왼쪽부터. 같으면 id. */
  function readingOrder(cards) {
    const cmp = (a, b) => (a < b ? -1 : a > b ? 1 : 0);
    const sorted = [...cards].sort((a, b) => a.y - b.y || a.x - b.x || cmp(a.id, b.id));
    let top = null, height = 0, band = 0;
    const keyed = sorted.map((c) => {
      if (top === null || c.y - top >= Math.max(Math.trunc(height / 2), 1)) { band += 1; top = c.y; height = c.height; }
      return { band, c };
    });
    keyed.sort((a, b) => a.band - b.band || a.c.x - b.c.x || cmp(a.c.id, b.c.id));
    return keyed.map((k) => k.c);
  }

  const overlap = (a, b, gap = 0) => a.x < b.x + b.width + gap && b.x < a.x + a.width + gap && a.y < b.y + b.height + gap && b.y < a.y + a.height + gap;
  /** 서로 겹친 카드 짝 [[id, id], …] — 화면 시험과 새 카드 자리 찾기가 쓴다 */
  function overlaps(cards) {
    const out = [];
    for (let i = 0; i < cards.length; i++) for (let j = i + 1; j < cards.length; j++) if (overlap(cards[i], cards[j])) out.push([cards[i].id, cards[j].id]);
    return out;
  }

  /** 새 카드(w×h)를 둘 자리: 바라는 자리(want)에서 시작해 다른 카드와 gap 만큼 떨어질 때까지 오른쪽·아래로 비킨다.
   *  shortcut: 격자 훑기(카드 수 × 시도 수) — 카드 수천 장이면 느리다, 그때 공간 색인으로 올린다 */
  function freeSpot(cards, w, h, want, gap = 24) {
    const step = 40;
    for (let ring = 0; ring < 60; ring++) {
      for (let k = 0; k <= ring; k++) {
        const box = { x: int(want.x + (ring - k) * step), y: int(want.y + k * step), width: w, height: h };
        if (!cards.some((c) => overlap(box, c, gap))) return { x: box.x, y: box.y };
      }
    }
    const bottom = cards.reduce((m, c) => Math.max(m, c.y + c.height), 0);
    return { x: int(want.x), y: bottom + gap };
  }

  /** 카드 전체를 감싸는 상자(없으면 null) */
  function bounds(boxes) {
    if (!boxes.length) return null;
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const b of boxes) { x0 = Math.min(x0, b.x); y0 = Math.min(y0, b.y); x1 = Math.max(x1, b.x + b.width); y1 = Math.max(y1, b.y + b.height); }
    return { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
  }
  const clampScale = (s) => Math.min(MAX_SCALE, Math.max(MIN_SCALE, Number.isFinite(s) ? s : 1));

  /** 보는 자리 {x, y, scale}: 화면 점 = (판 점 − (x, y)) × scale. 판 전체가 w×h 화면에 들게(배율은 1 이하로만 줄인다) */
  function fit(boxes, w, h, pad = 24) {
    const b = bounds(boxes);
    if (!b || w <= 0 || h <= 0) return { x: 0, y: 0, scale: 1 };
    const scale = clampScale(Math.min(1, (w - 2 * pad) / b.width, (h - 2 * pad) / b.height));
    return { x: b.x - (w / scale - b.width) / 2, y: b.y - Math.min(pad / scale, (h / scale - b.height) / 2), scale };
  }
  const toWorld = (view, sx, sy) => ({ x: view.x + sx / view.scale, y: view.y + sy / view.scale });
  /** 화면 점(sx, sy)을 고정하고 배율을 바꾼 보는 자리 */
  function zoomAt(view, sx, sy, scale) {
    const s = clampScale(scale);
    const p = toWorld(view, sx, sy);
    return { x: p.x - sx / s, y: p.y - sy / s, scale: s };
  }
  /** 보는 자리에서 margin(화면 px)만큼 넓힌 판 영역에 걸친 카드 */
  function visible(cards, view, w, h, margin = 0) {
    const m = margin / view.scale;
    const area = { x: view.x - m, y: view.y - m, width: w / view.scale + 2 * m, height: h / view.scale + 2 * m };
    return cards.filter((c) => overlap(c, area));
  }

  /** add_card op(설계서 2.6) — 편람·부품·선정기는 셀렉터 영역 하나를 준다. 편람은 카드 열쇠 핀에 항목 id 를 든다(설계서 3.3). */
  function addCardOp(kind, at, { tool = null, pin = null, entry = null, title = "" } = {}) {
    const [width, height] = sizeOf(kind);
    const op = { op: "add_card", kind, x: int(at.x), y: int(at.y), width, height };
    if (title) op.title = title;
    if (kind === "handbook" || kind === "parts" || kind === "selector") {
      if (!tool) throw new Error(`${KIND_LABEL[kind]} 카드에는 도구가 있어야 합니다`);
      const inputs = kind === "handbook" && pin && entry != null ? [{ pin, text: JSON.stringify(String(entry)) }] : [];
      op.regions = [{ kind: "selector", tool_id: tool, inputs }];
    }
    return op;
  }

  /** 넣을 영역의 종류 → 새 카드 종류(판 밖 넣기 길 — 부품·설계북·교재 창). pick 도구 = 부품, 책 창 도구 = 편람, 그 밖 선정기 */
  function cardKindOf(op, { isPick = () => false, isBook = () => false } = {}) {
    const kind = op.kind ?? "math";
    if (kind === "selector") return isPick(op.tool_id) ? "parts" : isBook(op.tool_id) ? "handbook" : "selector";
    return { math: "calc", text: "memo", table: "table", sheet: "sheet", image: "image", cite: "cite" }[kind] ?? "region";
  }

  /** 판에서 영역 넣기(결함 찾기 1회차 4): 판에는 카드 밖 영역을 만들지 않는다.
   *  `after`·`below` 가 카드에 든 영역이면 그 카드 줄에 붙이는 `insert_region`(+`card`), 아니면 그 영역 하나를 지닌 새 카드(`add_card`, spot 자리).
   *  둘 다 Rust 에서 한 묶음이라 되돌리기 한 번이다. kind = 새 카드 종류(cardKindOf). */
  function routeInsert(model, op, spot, kind) {
    const target = typeof op.after === "string" ? op.after : typeof op.below === "string" ? op.below : null;
    const card = target ? model?.owner.get(target) : null;
    if (card) return { ...op, card };
    const { op: _op, after: _a, below: _b, section: _s, card: _c, ...region } = op;
    const [width, height] = sizeOf(op.kind === "calcdoc" ? "calcdoc" : kind); // 계산기 카드는 카드 종류는 region, 크기만 제 것(화면은 내용 높이)
    return { op: "add_card", kind, x: int(spot.x), y: int(spot.y), width, height, regions: [region] };
  }

  // ---- 선(보드 설계서 2.4 edges·3.3 선정기·3.4 값 선) ----
  /** 값 선: 영역이 읽는 이름(reads)을 정의한(defines) 영역의 카드 → 읽는 카드. 셀렉터 결과 `r3.C` 는 이름 `r3` 를 읽는다(엔진 View 가 그렇게 준다).
   *  names: Map(영역 id → {defines[], reads[]}). 같은 카드 안·카드 밖 영역은 선이 없다. 반환 [{from, to, names[]}] (같은 짝은 하나로, 이름은 정렬) */
  function valueLinks(model, names) {
    if (!model) return [];
    const definer = new Map(); // 이름 → 정의한 카드(둘 이상이면 엔진의 '두 번 정의' 오류라 선을 긋지 않는다)
    for (const [id, n] of names) {
      const card = model.owner.get(id);
      if (!card) continue;
      for (const d of Array.isArray(n?.defines) ? n.defines : []) definer.set(d, definer.has(d) && definer.get(d) !== card ? null : card);
    }
    const links = new Map();
    for (const [id, n] of names) {
      const to = model.owner.get(id);
      if (!to) continue;
      for (const r of Array.isArray(n?.reads) ? n.reads : []) {
        const from = definer.get(r);
        if (!from || from === to) continue;
        const k = `${from}\u0000${to}`;
        if (!links.has(k)) links.set(k, { from, to, names: new Set() });
        links.get(k).names.add(r);
      }
    }
    return [...links.values()].map((l) => ({ ...l, names: [...l.names].sort() })).sort((a, b) => (a.from + a.to < b.from + b.to ? -1 : 1));
  }
  /** pick 선(선정기 카드 → 부품 카드). 양 끝 카드가 판에 있는 것만. 반환 [{id, from, to}] */
  function pickLinks(model) {
    if (!model) return [];
    const has = new Set(model.cards.map((c) => c.id));
    return model.edges.filter((e) => e.kind === "pick" && has.has(e.fromNode) && has.has(e.toNode)).map((e) => ({ id: e.id, from: e.fromNode, to: e.toNode }));
  }
  /** 선정기 카드 하나에 이을 수 있는 같은 도구 부품 카드(아직 안 이은 것, 가까운 차례). toolOf(카드) → 도구 id */
  function pickTargets(model, card, toolOf) {
    if (!model || card?.kind !== "selector") return [];
    const tool = toolOf(card);
    if (!tool) return [];
    const linked = new Set(pickLinks(model).filter((l) => l.from === card.id).map((l) => l.to));
    const mid = (c) => [c.x + c.width / 2, c.y + c.height / 2];
    const [cx, cy] = mid(card);
    return model.cards.filter((c) => c.kind === "parts" && !linked.has(c.id) && toolOf(c) === tool)
      .sort((a, b) => Math.hypot(...mid(a).map((v, i) => v - [cx, cy][i])) - Math.hypot(...mid(b).map((v, i) => v - [cx, cy][i])) || (a.id < b.id ? -1 : 1));
  }
  /** 새 선 id: e<가장 큰 번호 + 1> */
  function edgeId(model) {
    let max = 0;
    for (const e of model?.edges ?? []) { const m = /^e(\d+)$/.exec(e.id); if (m) max = Math.max(max, Number(m[1])); }
    return `e${max + 1}`;
  }
  /** pick 선을 더하는 board_patch(되돌리기 한 번). 변은 두 카드 자리로 고른다(autoSides) */
  function linkOp(model, from, to) {
    const [fromSide, toSide] = autoSides(from, to);
    return { op: "board_patch", edges: { [edgeId(model)]: { id: edgeId(model), fromNode: from.id, toNode: to.id, fromSide, toSide, kind: "pick" } } };
  }
  /** pick 선들을 지우는 board_patch(되돌리기 한 번) */
  const unlinkOp = (ids) => ({ op: "board_patch", edges: Object.fromEntries(ids.map((id) => [id, null])) });

  // 끝점·변 — 노트 캔버스 apps/note/web/js/jsoncanvas.js 의 anchor·nearestSide·autoSides 와 같은 꼴(설계서 2.3: 패드는 고전 스크립트라 ES 모듈을 못 읽어 여기 한 벌)
  /** 상자 변의 가운데 점(y 를 주면 그 높이 — 표의 고른 줄에 선을 댈 때) */
  function anchor(box, side, y = null) {
    const my = y === null ? box.y + box.height / 2 : Math.min(box.y + box.height, Math.max(box.y, y));
    if (side === "left") return { x: box.x, y: my };
    if (side === "right") return { x: box.x + box.width, y: my };
    if (side === "top") return { x: box.x + box.width / 2, y: box.y };
    return { x: box.x + box.width / 2, y: box.y + box.height };
  }
  /** 점에서 가장 가까운 변(노트 nearestSide 와 같음) */
  function nearestSide(box, p) {
    let best = "right", bd = Infinity;
    for (const s of ["top", "right", "bottom", "left"]) {
      const a = anchor(box, s);
      const d = (a.x - p.x) ** 2 + (a.y - p.y) ** 2;
      if (d < bd) { bd = d; best = s; }
    }
    return best;
  }
  /** 두 상자를 잇는 변 [a 쪽, b 쪽] — 서로 상대 가운데에 가장 가까운 변(노트 autoSides 와 같음) */
  const autoSides = (a, b) => [nearestSide(a, { x: b.x + b.width / 2, y: b.y + b.height / 2 }), nearestSide(b, { x: a.x + a.width / 2, y: a.y + a.height / 2 })];
  /** 두 끝점을 잇는 SVG 길(3차 곡선, 변이 향한 쪽으로 휘어 나간다) */
  function wirePath(p, ps, q, qs) {
    const d = Math.max(40, Math.hypot(q.x - p.x, q.y - p.y) / 3);
    const out = { left: [-1, 0], right: [1, 0], top: [0, -1], bottom: [0, 1] };
    const [ax, ay] = out[ps] ?? [0, 0], [bx, by] = out[qs] ?? [0, 0];
    const r = (v) => Math.round(v * 10) / 10;
    return `M${r(p.x)} ${r(p.y)} C ${r(p.x + ax * d)} ${r(p.y + ay * d)}, ${r(q.x + bx * d)} ${r(q.y + by * d)}, ${r(q.x)} ${r(q.y)}`;
  }

  const api = { CARD_KINDS, KIND_LABEL, DEFAULT_SIZE, MIN_W, MIN_H, MIN_SCALE, MAX_SCALE, read, titleOf, loose, sizeOf, patchCard, patchMoves, clampSize, readingOrder, overlaps, freeSpot, bounds, clampScale, fit, toWorld, zoomAt, visible, addCardOp, cardKindOf, routeInsert, valueLinks, pickLinks, pickTargets, edgeId, linkOp, unlinkOp, anchor, nearestSide, autoSides, wirePath };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padBoardModel = api;
})(typeof window !== "undefined" ? window : globalThis);
