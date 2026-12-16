// 긴 문서의 편집 본문만 가상화한다. View·결과·자리 요소는 문서 순서대로 남는다.
// [사용자 2026-11-09] 창 앞뒤 2화면, 본문 120개, DOM 20,000노드(Q-D), 초기 높이 6rem.
// px 값은 측정 좌표/캐시이며 화면 치수의 정본은 아래 CSS 토큰이다.
// 판 화면(보드 1단계, board/board.js): planar() 가 참이면 행이 판 위 카드 몸에 흩어져 있다 — 가로도 재고(앞뒤·좌우 2화면), 판 배율(scale())로 높이를 판 px 로 되돌린다.
// 판은 스크롤 대신 옮겨 보므로 '보이는 행'은 판이 움직일 때 부르는 sync() 가 정하고, 관찰 API 는 새로 보인 행을 더하기만 한다(판 틀의 clip 때문에 여백 안 행도 안 보임으로 알린다).
(function (root) {
  const LIMITS = Object.freeze({ screens: 2, rows: 120, nodes: 20000 });
  function create({ document, host, getDoc, mount, unmount, protectedRow = () => false, changed = () => {}, focus = () => {}, env = root, limits = LIMITS, planar = () => false, scale = () => 1 }) {
    if (!env.IntersectionObserver) return null; // 관찰 API가 없는 계약 시험/구형 환경
    const heights = new Map();
    const tracked = new Set();
    const near = new Set();
    const live = new Set();
    const owners = new WeakMap();
    let doc = null, observer = null, frame = null, target = null, running = false;
    let viewport = 0, width = host.clientWidth, orientation = host.dataset.orient;
    host.style.setProperty("--virtual-estimate", "6rem");
    const probe = document.createElement("div");
    probe.style.blockSize = "var(--virtual-estimate)";
    host.append(probe);
    const estimate = probe.getBoundingClientRect().height || host.clientHeight / 8 || 1;
    probe.remove();
    const height = (row) => heights.get(row) || estimate;
    const rect = (row) => row.el.getBoundingClientRect();
    const bounds = () => {
      const r = host.getBoundingClientRect();
      const top = r.top + (host.clientTop || 0), left = r.left + (host.clientLeft || 0);
      return { top, bottom: top + host.clientHeight, left, right: left + host.clientWidth };
    };
    const pinned = (row) => protectedRow(row) || row.el === document.activeElement || row.el.contains(document.activeElement) || (pointer !== null && [row.sectionHandle, ...(row.grips ?? [])].some((h) => h?.hasPointerCapture?.(pointer)));
    let pointer = null;
    function placeholder(row) {
      row.el.dataset.virtual = "placeholder";
      row.el.style.boxSizing = "border-box";
      row.el.style.blockSize = `${height(row)}px`;
      row.el.style.contentVisibility = "auto";
      row.el.style.containIntrinsicSize = `auto ${height(row)}px`;
      row.el.tabIndex = 0; // Tab으로 도달해도 본문을 만든 뒤 입력칸으로 넘긴다.
    }
    function measure(row) {
      // content-visibilityが描画を飛ばしたときの推定値で実測を上書きしない。
      if (row.el.checkVisibility && !row.el.checkVisibility({ contentVisibilityAuto: true })) return;
      const value = rect(row).height / (planar() ? scale() || 1 : 1); // 판 배율로 줄어 보인 높이는 판 px 로
      if (value > 0 && Number.isFinite(value)) heights.set(row, value);
      row.el.style.containIntrinsicSize = `auto ${height(row)}px`;
    }
    function drop(row) {
      if (!live.has(row) || pinned(row)) return false;
      measure(row);
      resize?.unobserve(row.el);
      unmount(row);
      live.delete(row);
      placeholder(row);
      return true;
    }
    function draw(row) {
      row.el.style.blockSize = "";
      row.el.style.contentVisibility = "auto";
      row.el.tabIndex = -1;
      mount(row);
      row.el.dataset.virtual = "live";
      live.add(row);
      measure(row);
      resize?.observe(row.el);
    }
    // 텍스트 노드도 센다. 트리/자리 상자/공용 도구를 포함한 연결 DOM 예산이다.
    function nodes(top = document.body || host) {
      let count = 0;
      const stack = [top];
      while (stack.length) {
        const el = stack.pop();
        count += 1;
        for (const child of el.childNodes || el.children || []) stack.push(child);
      }
      return count;
    }
    const fat = new WeakMap(); // 예산을 넘겨 되돌린 줄 → 그때 노드 수
    function refresh() {
      if (frame !== null) env.cancelAnimationFrame?.(frame);
      frame = null;
      if (running || !doc) return;
      running = true;
      try {
        const b = bounds();
        const flat = planar();
        const distance = (r) => Math.max(b.top - r.bottom, r.top - b.bottom, flat ? b.left - r.right : 0, flat ? r.left - b.right : 0, 0);
        const ranked = [...near].filter((row) => tracked.has(row)).map((row) => ({ row, rect: rect(row) }));
        ranked.sort((a, z) => distance(a.rect) - distance(z.rect) || a.rect.top - z.rect.top);
        // 실제 화면 안 결과가 ±2화면 미리 그리기보다 먼저 생성된다.
        const wanted = new Set([...live].filter(pinned));
        if (target && tracked.has(target)) wanted.add(target);
        for (const { row } of ranked) { if (wanted.size >= limits.rows) break; wanted.add(row); }
        for (const row of live) if (!wanted.has(row)) drop(row);
        const candidates = [...wanted].filter((row) => !live.has(row));
        let used = candidates.length ? nodes() : 0; // 새로 그릴 줄이 없으면 전체 세기를 건너뛴다
        let stopped = false;
        for (const row of candidates) {
          if (used >= limits.nodes && row !== target) continue;
          // 예산을 넘겨 되돌린 적 있는 줄은 그때 노드 수만큼 더해 또 넘으면 다시 그려 보지 않는다 — 노드 상한 근처에서 후보 줄마다 그렸다 되돌리기를
          // 되풀이하면 휠 한 번이 프레임 수십 개를 먹는다(보드 3단계 결함 찾기 1회차 4: 200장 판 휠 p95 83.3 → 33.4ms)
          if (row !== target && used + (fat.get(row) ?? 0) > limits.nodes) continue;
          // 문서 전체를 다시 세지 않고 그 줄 안에서 늘고 준 수만 더한다(전체 세기는 그릴 줄이 있을 때 refresh 머리에서 한 번) — 줄마다 전체를 세면
          // 카드 200장 판 옮기기에서 이 세기가 휠 시간의 대부분이었다(보드 1단계 실측)
          let before = nodes(row.el);
          draw(row);
          const size = nodes(row.el) - before;
          used += size;
          // 크기가 큰 개별 영역은 그려 본 뒤 예산 초과를 확인한다. 편집/탐색 대상은 보존한다.
          if (used > limits.nodes && row !== target && !pinned(row)) {
            before = nodes(row.el);
            drop(row);
            used += nodes(row.el) - before;
            fat.set(row, size);
            stopped = true; // 후보는 가까운 순이라 이 차례는 여기서 멈춘다(상한 20,000 은 그대로) — 이어서 그릴 줄은 다음 프레임에
            break;
          }
          fat.delete(row);
        }
        if (stopped) schedule();
        changed();
      } finally { running = false; }
    }
    function schedule() {
      if (frame === null) frame = env.requestAnimationFrame(refresh);
    }
    function observe() {
      const size = host.clientHeight;
      if (observer && size === viewport) return;
      viewport = size;
      observer?.disconnect();
      const margin = size * limits.screens;
      observer = new env.IntersectionObserver((entries) => {
        for (const entry of entries) {
          const row = owners.get(entry.target);
          if (!tracked.has(row)) continue;
          if (entry.isIntersecting) near.add(row);
          else if (!planar()) near.delete(row); // 판: 빼기는 sync() 의 여백 재기가 한다
        }
        schedule();
      }, { root: host, rootMargin: `${margin}px 0px ${margin}px 0px` });
      for (const row of tracked) observer.observe(row.el);
    }
    function prepare(row) {
      owners.set(row.el, row);
      placeholder(row);
      // A1 탐색의 안정된 row.el 계약. 브라우저 기본 호출 전에 본문을 만든다.
      const scroll = row.el.scrollIntoView.bind(row.el);
      row.el.scrollIntoView = (options) => { reveal(row.view.id, { scroll: false }); scroll(options); };
      return row;
    }
    function sync() {
      const next = getDoc();
      if (next !== doc) {
        observer?.disconnect();
        observer = null;
        tracked.clear(); near.clear(); live.clear(); heights.clear(); target = null;
        resize?.disconnect();
        resize?.observe(host);
        doc = next;
      }
      const rows = new Set(doc ? doc.rows.values() : []);
      for (const row of tracked) if (!rows.has(row)) {
        observer?.unobserve(row.el); resize?.unobserve(row.el);
        tracked.delete(row); near.delete(row); live.delete(row); heights.delete(row);
        if (target === row) target = null;
      }
      if (!doc) return;
      if (orientation !== host.dataset.orient) {
        orientation = host.dataset.orient;
        heights.clear();
        for (const row of rows) if (!live.has(row)) placeholder(row);
      }
      for (const row of rows) if (!tracked.has(row)) {
        tracked.add(row);
        observer?.observe(row.el);
      }
      observe();
      // 첫 IO 알림 전에도 현재 화면을 그린다. 섹션/자유 배치의 실제 위치를 읽는다.
      const b = bounds(), margin = host.clientHeight * limits.screens, side = planar() ? host.clientWidth * limits.screens : Infinity;
      near.clear();
      for (const row of tracked) {
        const r = rect(row);
        if (r.bottom >= b.top - margin && r.top <= b.bottom + margin && (side === Infinity || (r.right >= b.left - side && r.left <= b.right + side))) near.add(row);
      }
      refresh();
    }
    function reveal(id, { scroll = true, focus: takeFocus = false } = {}) {
      const row = getDoc()?.rows.get(id);
      if (!row) return null;
      target = row;
      refresh();
      if (scroll) row.el.scrollIntoView({ block: "nearest" });
      if (takeFocus) focus(row);
      return row;
    }
    function invalidate(row) {
      heights.delete(row);
      fat.delete(row); // 줄 내용이 바뀌었으니 예전 노드 수로 자리를 잡아 두지 않는다(보드 3단계 결함 찾기 2회차 4)
      if (!live.has(row)) placeholder(row);
    }
    const resize = env.ResizeObserver ? new env.ResizeObserver((entries) => {
      if (entries.some((entry) => entry.target === host)) {
        if (width !== host.clientWidth) {
          width = host.clientWidth;
          heights.clear();
          for (const row of tracked) if (!live.has(row)) placeholder(row);
        }
        observe();
      }
      for (const entry of entries) {
        const row = owners.get(entry.target);
        if (live.has(row)) measure(row);
      }
      schedule();
    }) : null;
    resize?.observe(host);
    host.addEventListener("scroll", () => { target = null; schedule(); }, { passive: true });
    host.addEventListener("focusin", (event) => {
      const row = owners.get(event.target);
      if (row && !live.has(row)) reveal(row.view.id, { scroll: false, focus: true });
    });
    host.addEventListener("focusout", schedule);
    host.addEventListener("pointerdown", (event) => { pointer = event.pointerId; });
    for (const type of ["pointerup", "pointercancel", "lostpointercapture"]) host.addEventListener(type, () => { pointer = null; schedule(); });
    const visible = (row) => { const r = rect(row), b = bounds(); return r.bottom >= b.top && r.top <= b.bottom && (!planar() || (r.right >= b.left && r.left <= b.right)); };
    return { prepare, sync, reveal, invalidate, refresh, height, visible, liveCount: () => live.size, nodeCount: nodes };
  }
  const api = { create, LIMITS };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padVirtual = api;
})(typeof window !== "undefined" ? window : globalThis);
