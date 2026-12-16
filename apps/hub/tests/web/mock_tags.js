// 태그 관리(web/js/tags.js) 가짜 명령 — 화면만 헤드리스 크롬에서 돌릴 때 `labels_tags_*`·`labels_usage`·`labels_clear_usage` 를 대신하고 `labels_get` 을 태그 따라가게 바꾼다. mock_tauri.js 다음에 실린다.
// 진짜 규칙은 Rust(crates/core/src/labeltags.rs)가 시험한다 — 여기는 같은 모양으로 정리(키 소문자·겹침 제거·이름 길이)만 흉내 낸다.
// 시험이 쓰는 손잡이: window.__tg.tags(지금 저장된 태그) · __tg.saves(저장 호출 인자 목록) · __tg.use({키:{todo,shortcuts,tabs}}) · __tg.failSave(참이면 저장이 실패) · __tg.cleared(지운 키 목록).
(() => {
  const M = window.__mock;
  if (!M) return;
  const BUILTIN = [["red", "빨강", "#ef4444"], ["orange", "주황", "#f97316"], ["yellow", "노랑", "#eab308"], ["green", "초록", "#22c55e"], ["teal", "청록", "#14b8a6"], ["blue", "파랑", "#3b82f6"], ["purple", "보라", "#a855f7"], ["pink", "분홍", "#ec4899"]];
  const SCOPES = [["tabs", "탭"], ["shortcuts", "바로가기"], ["todo", "할 일 관리"]];
  const T = window.__tg = { tags: { global: [], local: { tabs: [], shortcuts: [], todo: [] } }, saves: [], usage: {}, failSave: false, cleared: [], use: (u) => { T.usage = u; } };
  const hexOf = (k) => BUILTIN.find((b) => b[0] === k)?.[2] ?? (/^#[0-9a-f]{6}$/i.test(k) ? k.toLowerCase() : null);
  const norm = (list) => {
    const seen = new Set(), out = [];
    for (const e of Array.isArray(list) ? list : []) {
      const key = String(e.key ?? "").toLowerCase();
      if (!hexOf(key) || seen.has(key)) continue;
      seen.add(key);
      out.push({ key, name: [...String(e.name ?? "").trim()].slice(0, 30).join(""), desc: [...String(e.desc ?? "").trim()].slice(0, 200).join("") });
    }
    return out.slice(0, 60);
  };
  const withHex = (list) => list.map((e) => ({ ...e, hex: hexOf(e.key) }));
  const view = () => ({
    global: withHex(T.tags.global), local: Object.fromEntries(SCOPES.map(([k]) => [k, withHex(T.tags.local[k] || [])])),
    scopes: SCOPES.map(([key, label]) => ({ key, label })), builtin: BUILTIN.map(([key, name, hex]) => ({ key, name, hex })), limits: { name: 30, desc: 200, entries: 60 },
  });
  const H = M.handlers;
  H.labels_tags_get = () => M.clone(view());
  H.labels_tags_save = ({ tags }) => {
    if (T.failSave) throw "설정 파일을 쓰지 못했습니다(시험용)";
    T.saves.push(M.clone(tags));
    T.tags = { global: norm(tags.global), local: Object.fromEntries(SCOPES.map(([k]) => [k, norm(tags.local?.[k])])) };
    return M.clone(view());
  };
  H.labels_usage = ({ key }) => { const u = T.usage[key] || {}; const o = { todo: u.todo || 0, shortcuts: u.shortcuts || 0, tabs: u.tabs || 0 }; return { ...o, total: o.todo + o.shortcuts + o.tabs }; };
  H.labels_clear_usage = ({ key }) => {
    const usage = H.labels_usage({ key });
    T.cleared.push(key);
    delete T.usage[key];
    const ws = H.app_info({}).view.ws;
    for (const [id, m] of Object.entries(ws.instances)) if (m.color === key) H.ws_update_meta({ id, patch: { color: null } });
    return { usage, view: H.app_info({}).view };
  };
  H.labels_get = ({ scope }) => {
    const local = SCOPES.some(([k]) => k === scope) ? T.tags.local[scope] : [];
    const seen = new Set(), choices = [];
    const put = (key, group) => { if (seen.has(key)) return; seen.add(key); const e = [...local, ...T.tags.global].find((x) => x.key === key); const text = e?.name || BUILTIN.find((b) => b[0] === key)?.[1] || key; choices.push({ key, hex: hexOf(key), text, group, tip: e?.desc || `색상 라벨: ${text}` }); };
    local.forEach((e) => put(e.key, "local"));
    T.tags.global.forEach((e) => put(e.key, "global"));
    BUILTIN.forEach(([k]) => put(k, "color"));
    return { scope, choices };
  };
})();
