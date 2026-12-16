// 창 틀의 순수 논리(DOM 없음): 문서 탭·탭 모음 상태, 명령 막대 넘침 계산, 테마 고르기, 키 단축. frame.js 가 그리고 app.js 가 문서와 이어 준다.
// 시험: tests/tabs.test.js. 참고처 Fluent 2(PC 프로그램).
(() => {
  // 탭 모음 색 이름: 밝게 청록·갈색, 어둡게 #5fbfc4·#d09a62 [사용자 2026-11-08]. 나머지 넷은 같은 방식(밝게 진한 색+흰 글,
  // 어둡게 밝은 색+#131416 글, 대비 4.5:1 이상)으로 더했다 [사용자 2026-11-08 — 승인한 방식으로 더함]. 실제 색값은 app.css 의 --g-<이름>.
  const COLORS = ["teal", "brown", "rose", "olive", "slate", "ochre"];
  const COLOR_LABEL = { teal: "청록", brown: "갈색", rose: "자홍", olive: "올리브", slate: "석판", ochre: "황토" };
  const MAX_NAME = 40;
  const MAX_TABS = 200; // 저장 상태를 읽을 때의 상한(손상된 파일이 앱을 멈추지 않게)
  const MAX_PATH = 1024;

  const baseName = (p) => (p || "").split(/[\\/]/).pop().replace(/\.(odpad|odboard)$/i, "");

  // 앱 설정 파일 글 → 정리된 상태. 못 읽으면 빈 상태(탭 모음 없음). 옛 파일의 theme 값은 읽지 않는다(어두운 판 하나, R0620).
  function parse(text) {
    const empty = { groups: [], tabs: [], active: null };
    let raw;
    try {
      raw = JSON.parse(text);
    } catch {
      return empty;
    }
    if (!raw || raw.v !== 1) return empty;
    const groups = [];
    for (const g of Array.isArray(raw.groups) ? raw.groups : []) {
      if (!g || typeof g.id !== "string" || groups.some((x) => x.id === g.id)) continue;
      groups.push({ id: g.id, name: typeof g.name === "string" ? g.name.slice(0, MAX_NAME) : "", color: COLORS.includes(g.color) ? g.color : COLORS[0], collapsed: g.collapsed === true });
    }
    const tabs = [];
    for (const t of Array.isArray(raw.tabs) ? raw.tabs.slice(0, MAX_TABS) : []) {
      if (!t || typeof t.path !== "string" || !t.path || t.path.length > MAX_PATH || tabs.some((x) => x.path === t.path)) continue;
      tabs.push({ path: t.path, group: groups.some((g) => g.id === t.group) ? t.group : null });
    }
    return { groups, tabs, active: typeof raw.active === "string" ? raw.active : null };
  }

  // saved: parse() 의 결과. 모음은 미리 깔고, 탭의 모음 소속은 경로로 기억해 두었다가 그 문서가 열릴 때(upsert) 붙인다.
  function create(saved = parse("")) {
    const tabs = []; // { id, path, title, dirty, group, no }
    const groups = saved.groups.map((g) => ({ ...g }));
    const hint = new Map(saved.tabs.map((t) => [t.path, t.group]));
    let active = null;
    let untitled = 0;
    let seq = groups.reduce((n, g) => Math.max(n, Number(g.id.replace(/^g/, "")) || 0), 0);
    const tab = (id) => tabs.find((t) => t.id === id);
    const group = (gid) => groups.find((g) => g.id === gid);
    const members = (gid) => tabs.filter((t) => t.group === gid);
    const lastOf = (gid) => tabs.lastIndexOf(members(gid).at(-1));
    // 모음에 탭이 하나도 없으면 모음도 사라진다(크롬과 같다).
    const prune = (gid) => {
      if (gid && !members(gid).length) groups.splice(groups.findIndex((g) => g.id === gid), 1);
    };
    // t 를 목록에서 빼고(있으면) 뺀 목록의 at 자리에 끼운다.
    const place = (t, at) => {
      const i = tabs.indexOf(t);
      if (i >= 0) tabs.splice(i, 1);
      tabs.splice(at, 0, t);
    };

    return {
      tabs,
      groups,
      get active() {
        return active;
      },
      tab,
      group,
      members,
      // 문서가 열렸거나 바뀌었다: 없으면 맨 뒤에 더하고(저장 때 정한 모음 소속을 경로로 되살림), 있으면 이름·저장 상태만 고친다.
      // restored: 시작 복원이 연 탭의 저장된 경로 글자 - 앱이 돌려준 path 글자가 달라도(정규화 등) 모음 소속은 이 글자로 찾는다.
      upsert({ id, path, title, dirty, restored, kind }) {
        let t = tab(id);
        if (!t) {
          const key = restored ?? path;
          const g = hint.get(key);
          hint.delete(key);
          t = { id, path: null, title: "", dirty: false, group: group(g) ? g : null, no: 0, kind: kind || "" };
          place(t, t.group && lastOf(t.group) >= 0 ? lastOf(t.group) + 1 : tabs.length);
        }
        t.path = path || null;
        t.title = title || "";
        t.dirty = !!dirty;
        if (!t.path && !t.title.trim() && !t.no) t.no = ++untitled;
        return t;
      },
      activate(id) {
        active = id && tab(id) ? id : null;
      },
      // 탭을 닫는다. 닫힌 탭이 현재였으면 다음에 보일 탭 id(오른쪽 이웃, 없으면 왼쪽)를, 아니면 null.
      remove(id) {
        const i = tabs.findIndex((t) => t.id === id);
        if (i < 0) return null;
        const [t] = tabs.splice(i, 1);
        prune(t.group);
        if (active !== id) return null;
        active = (tabs[i] || tabs[i - 1] || { id: null }).id;
        return active;
      },
      // 탭을 index(자기를 뺀 목록 기준)로 옮긴다. 두 이웃이 같은 모음이면 그 모음에 들어가고, 원래 모음 끝에 붙어 있으면 남고, 아니면 모음 밖이다.
      move(id, index) {
        const t = tab(id);
        if (!t) return;
        const before = tabs.indexOf(t);
        const rest = tabs.filter((x) => x !== t);
        const at = Math.max(0, Math.min(index, rest.length));
        if (at === before) return;
        const prev = rest[at - 1];
        const next = rest[at];
        const old = t.group;
        t.group = prev && next && prev.group === next.group ? prev.group : old && (prev?.group === old || next?.group === old) ? old : null;
        place(t, at);
        if (old !== t.group) prune(old);
      },
      newGroup(id) {
        const t = tab(id);
        if (!t) return null;
        const old = t.group;
        const g = { id: `g${++seq}`, name: "", color: COLORS[(seq - 1) % COLORS.length], collapsed: false };
        groups.push(g);
        t.group = g.id;
        prune(old);
        return g.id;
      },
      addToGroup(id, gid) {
        const t = tab(id);
        if (!t || !group(gid) || t.group === gid) return;
        const old = t.group;
        tabs.splice(tabs.indexOf(t), 1);
        t.group = gid;
        place(t, lastOf(gid) + 1);
        prune(old);
      },
      // 모음에서 뺀다: 모음 바로 오른쪽으로 나와 모음이 끊기지 않는다.
      ungroup(id) {
        const t = tab(id);
        if (!t || !t.group) return;
        const old = t.group;
        const i = tabs.indexOf(t);
        tabs.splice(i, 1);
        t.group = null;
        place(t, lastOf(old) >= 0 ? lastOf(old) + 1 : i); // 마지막 한 탭이면 제자리
        prune(old);
      },
      toggle(gid) {
        const g = group(gid);
        if (g) g.collapsed = !g.collapsed;
      },
      rename(gid, name) {
        const g = group(gid);
        if (g) g.name = String(name).slice(0, MAX_NAME);
      },
      recolor(gid, color) {
        const g = group(gid);
        if (g && COLORS.includes(color)) g.color = color;
      },
      // 탭 이름: 제목, 없으면 파일 이름(.odpad 뺌), 없으면 '새 문서'(둘째부터 번호).
      label(t) {
        return t.title.trim() || baseName(t.path) || (t.no > 1 ? `새 계산서 ${t.no}` : "새 계산서");
      },
      // 그릴 목록: 모음 이름표와 탭을 순서대로. 접힌 모음은 현재 탭만 남긴다(현재 탭을 숨기지 않는다).
      items() {
        const out = [];
        let last = null;
        for (const t of tabs) {
          if (t.group !== last && t.group) out.push({ chip: group(t.group), count: members(t.group).length });
          last = t.group;
          out.push({ tab: t, hidden: !!t.group && group(t.group).collapsed && t.id !== active });
        }
        return out;
      },
      // 앱 설정에 넣을 상태: 경로 있는 탭만(경로 없는 새 문서는 저널 복구가 맡는다).
      snapshot(activeId = active) {
        const saved = tabs.filter((t) => t.path);
        const used = new Set(saved.map((t) => t.group));
        return {
          v: 1,
          groups: groups.filter((g) => used.has(g.id)).map((g) => ({ ...g })),
          tabs: saved.map((t) => ({ path: t.path, group: t.group })),
          active: saved.find((t) => t.id === activeId)?.path ?? null,
        };
      },
    };
  }


  const LETTER_ACT = { n: "new", o: "open", s: "save", w: "close" };
  // 키 단축 → 동작. Ctrl+Tab·Ctrl+Shift+Tab 탭 전환, Ctrl+1~8 n 번째 탭·Ctrl+9 마지막 탭(크롬과 같다), Ctrl+N·O·S·W.
  function shortcut(e) {
    if (!e.ctrlKey || e.altKey || e.metaKey) return null;
    const k = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    if (k === "Tab") return { act: e.shiftKey ? "prev" : "next" };
    if (e.shiftKey) return null;
    if (/^[1-9]$/.test(k)) return { act: "nth", n: Number(k) };
    return LETTER_ACT[k] ? { act: LETTER_ACT[k] } : null;
  }

  // 현재 탭에서 step 칸 옮긴 탭 id(끝에서 돌아온다). 보이는 탭만 센다.
  function cycle(visibleIds, current, step) {
    if (!visibleIds.length) return null;
    const i = visibleIds.indexOf(current);
    if (i < 0) return step > 0 ? visibleIds[0] : visibleIds.at(-1);
    return visibleIds[(i + step + visibleIds.length) % visibleIds.length];
  }

  // 메뉴 안 키가 가려는 정지점 번호(없으면 null). ↑↓ 는 돌아가고, Home/End 는 메뉴 항목 위(onItem)에서만 — select·input 은 제 Home/End 를 쓴다.
  function menuStep(key, index, count, onItem) {
    if (!count) return null;
    if (key === "ArrowDown" || key === "ArrowUp") return (index + (key === "ArrowDown" ? 1 : -1) + count) % count;
    if (onItem && key === "Home") return 0;
    if (onItem && key === "End") return count - 1;
    return null;
  }

  window.padTabs = { menuStep, COLORS, COLOR_LABEL, parse, create, shortcut, cycle, baseName };
})();
