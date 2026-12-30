// 바로가기(W2) 가짜 명령 — 화면(web/js/tools/shortcuts.js)만 헤드리스 크롬에서 돌릴 때 `shortcuts_*` 명령을 대신한다. mock_tauri.js 다음에 실린다.
// 진짜 규칙은 Rust(crates/core/src/tools/shortcuts)가 가지고 시험한다 — 여기는 같은 모양으로 필요한 만큼만 흉내 낸다(편집 동작·거르기·배치 식).
// 시험이 쓰는 손잡이: window.__scSeed(처음 데이터) · __sc.file(지금 "파일") · __sc.external(data)(밖에서 파일 바꿈) · __sc.launched(실행한 항목) · __sc.reveals.
(() => {
  const M = window.__mock;
  const clone = M.clone;
  const COLS = ["자동", "1", "2", "3", "4", "5", "6", "7", "8"];
  const SIZES = { "작게": [132, 74, 9, 15], "보통": [164, 92, 10, 19], "크게": [206, 112, 11, 24] };
  const KINDS = [["folder", "폴더 열기", "폴더"], ["file", "프로그램 / 파일", "파일"], ["url", "웹주소", "웹"], ["cmd", "명령어 / 배치", "명령"]];
  const VIEWS = [["buttons", "버튼"], ["icons", "아이콘만"], ["icon_names", "아이콘+이름"], ["list", "목록"]];
  const consts = () => ({
    kinds: KINDS.map(([key, name, short]) => ({ key, name, short })), sizes: ["작게", "보통", "크게"], columns: COLS,
    views: VIEWS.map(([key, label]) => ({ key, label })), name_max: 60, cat_max: 40, badge_max: 2, new_cat_name: "분류 1",
  });
  const png = (c) => { const cv = document.createElement("canvas"); cv.width = cv.height = 8; const g = cv.getContext("2d"); g.fillStyle = c; g.fillRect(0, 0, 8, 8); return cv.toDataURL(); };
  const labelKeys = ["red", "orange", "yellow", "green", "teal", "blue", "purple", "pink"];
  const isLabel = (k) => labelKeys.includes(k) || /^#[0-9a-fA-F]{6}$/.test(k);
  const clip = (s, n) => [...String(s ?? "")].slice(0, n).join("");

  let counter = 0;
  const S = window.__sc = { file: null, mtime: null, warning: "", launched: [], reveals: [], copies: new Set(), ids: 0 };
  const newId = (data) => { const taken = new Set(allIds(data)); let id; do { S.ids++; id = "s" + ("0000000" + (S.ids * 2654435761 >>> 0).toString(16)).slice(-8); } while (taken.has(id)); return id; };
  const allIds = (d) => d.categories.flatMap((c) => c.items.map((i) => i.id).filter(Boolean));
  const touch = () => { S.mtime = Date.now() / 1000 + ++counter / 1e3; };
  const normItem = (it) => {
    const out = { name: clip(it.name, 60) || "이름없음", kind: KINDS.some((k) => k[0] === it.kind) ? it.kind : "folder", target: String(it.target ?? ""), args: String(it.args ?? ""), workdir: String(it.workdir ?? ""), badge: clip(it.badge, 2) };
    if (it.note) out.note = String(it.note);
    if (typeof it.id === "string" && /^s[0-9a-f]{8}$/.test(it.id)) out.id = it.id;
    if (typeof it.label === "string" && isLabel(it.label)) out.label = it.label;
    if (it.icon && typeof it.icon === "object" && (it.icon.kind === "file" || (it.icon.kind === "badge" && it.icon.text))) out.icon = clone(it.icon);
    return out;
  };
  const seed = () => {
    const d = clone(window.__scSeed || { version: 1, columns: "자동", size: "보통", categories: [{ name: "자주 쓰는 것", items: [] }] });
    for (const c of d.categories) c.items = c.items.map((it) => { const n = normItem(it); if (!n.id) n.id = newId(d); return n; });
    return d;
  };
  S.file = seed(); touch();
  S.external = (d) => { S.file = clone(d); touch(); };

  const cats = (d) => d.categories;
  const at = (d, ci, ii) => d.categories[ci]?.items?.[ii] ?? null;
  const ensureCat = (d, ci) => { if (!d.categories.length) { d.categories.push({ name: "분류 1", items: [] }); return 0; } return ci != null && ci < d.categories.length ? ci : 0; };
  const OPS = {
    set_option: (d, o) => { if (o.key === "size" && SIZES[o.value]) { d.size = o.value; return true; } if (o.key === "columns") { d.columns = COLS.includes(String(o.value)) ? String(o.value) : "자동"; return true; } return false; },
    add_item: (d, o) => {
      const ci = ensureCat(d, o.ci), it = normItem(o.item);
      if (!it.id || allIds(d).includes(it.id)) it.id = newId(d);
      const items = d.categories[ci].items;
      const i = o.index != null && o.index <= items.length ? o.index : items.length;
      items.splice(i, 0, it);
      return { ci, ii: i };
    },
    update_item: (d, o) => {
      const old = at(d, o.ci, o.ii); if (!old) return null;
      const nu = normItem(o.item); if (old.id) nu.id = old.id;
      for (const k of ["label", "icon"]) if (!(k in o.item) && k in old) nu[k] = old[k];
      const to = o.to_ci != null && o.to_ci < d.categories.length ? o.to_ci : o.ci;
      d.categories[o.ci].items.splice(o.ii, 1);
      if (to === o.ci) { d.categories[o.ci].items.splice(o.ii, 0, nu); return { ci: o.ci, ii: o.ii }; }
      d.categories[to].items.push(nu); return { ci: to, ii: d.categories[to].items.length - 1 };
    },
    delete_item: (d, o) => (at(d, o.ci, o.ii) ? d.categories[o.ci].items.splice(o.ii, 1)[0] : null),
    duplicate_item: (d, o) => {
      const it = at(d, o.ci, o.ii); if (!it) return null;
      const c = clone(it); c.name = clip(it.name + " 사본", 60); c.id = newId(d);
      d.categories[o.ci].items.splice(o.ii + 1, 0, c); return o.ii + 1;
    },
    move_item: (d, o) => {
      if (!at(d, o.ci, o.ii)) return null;
      const items = d.categories[o.ci].items, j = Math.max(0, Math.min(items.length - 1, o.ii + o.delta));
      if (j !== o.ii) items.splice(j, 0, items.splice(o.ii, 1)[0]); return j;
    },
    move_item_to: (d, o) => {
      if (!at(d, o.ci, o.ii)) return null;
      if (o.cj === o.ci || o.cj >= d.categories.length) return { ci: o.ci, ii: o.ii };
      const it = d.categories[o.ci].items.splice(o.ii, 1)[0]; d.categories[o.cj].items.push(it);
      return { ci: o.cj, ii: d.categories[o.cj].items.length - 1 };
    },
    move_ids: (d, o) => {
      if (o.cj >= d.categories.length) return 0;
      const want = o.ids.filter(Boolean), objs = [];
      for (const c of d.categories) for (const it of c.items) if (want.includes(it.id) && !objs.includes(it)) objs.push(it);
      if (!objs.length) return 0;
      objs.sort((a, b) => want.indexOf(a.id) - want.indexOf(b.id));
      const target = o.before_id && !want.includes(o.before_id) ? d.categories[o.cj].items.find((it) => it.id === o.before_id) : null;
      for (const c of d.categories) c.items = c.items.filter((it) => !objs.includes(it));
      const dest = d.categories[o.cj].items;
      const k = target ? dest.indexOf(target) : -1;
      dest.splice(k < 0 ? dest.length : k, 0, ...objs);
      return objs.length;
    },
    move_category_to: (d, o) => { const c = cats(d); if (o.ci >= c.length || o.cj >= c.length || o.ci === o.cj) return o.ci; c.splice(o.cj, 0, c.splice(o.ci, 1)[0]); return o.cj; },
    add_category: (d, o) => { const n = o.name.trim() || "분류 1"; d.categories.push({ name: clip(n, 40), items: [] }); return d.categories.length - 1; },
    rename_category: (d, o) => { const n = clip(o.name.trim(), 40); if (!n || o.ci >= d.categories.length) return false; d.categories[o.ci].name = n; return true; },
    move_category: (d, o) => { const j = o.ci + o.delta; if (o.ci >= d.categories.length || j < 0 || j >= d.categories.length) return o.ci; const c = d.categories; [c[o.ci], c[j]] = [c[j], c[o.ci]]; return j; },
    delete_category: (d, o) => (o.ci < d.categories.length ? d.categories.splice(o.ci, 1)[0] : null),
    set_labels: (d, o) => {
      let n = 0;
      for (const [ci, ii] of o.keys) {
        const it = at(d, ci, ii); if (!it) continue;
        if (o.label && isLabel(o.label)) { if (it.label !== o.label) { it.label = o.label; n++; } } else if ("label" in it) { delete it.label; n++; }
      }
      return n;
    },
    add_paths: (d, o) => {
      const ci = ensureCat(d, o.ci); let n = 0;
      for (const raw of o.paths) {
        const p = raw.trim().replace(/^"|"$/g, ""); if (!p) continue;
        const base = p.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || p;
        const kind = /^[a-zA-Z][a-zA-Z0-9+.-]*:\/\//.test(p) ? "url" : /\.[A-Za-z0-9]+$/.test(base) ? "file" : "folder";
        const it = normItem({ name: base, kind, target: p }); it.id = newId(d);
        d.categories[ci].items.push(it); n++;
      }
      return { ci, n };
    },
    set_icon: (d, o) => {
      const it = at(d, o.ci, o.ii); if (!it) return false;
      const ic = o.icon && normItem({ icon: o.icon }).icon;
      if (ic) it.icon = ic; else delete it.icon; return true;
    },
    none: () => null,
  };
  const status = (it) => {
    const t = it.target || "";
    if ((it.kind === "folder" || it.kind === "file") && t.includes("없는")) return { state: "bad", text: "대상을 찾을 수 없습니다: " + t, workdir: null };
    if (t.includes("경고")) return { state: "warn", text: "확인이 필요합니다: " + t, workdir: null };
    return { state: it.kind === "url" || it.kind === "cmd" ? "na" : "ok", text: "", workdir: null };
  };
  const viewTile = (view, size, k) => {
    const sz = size === "작게" ? 0.85 : size === "크게" ? 1.2 : 1.0, s = sz * Math.max(k, 0.5), t = (v) => Math.trunc(v * s);
    if (view === "icons") return [t(40), t(40), t(24)];
    if (view === "icon_names") return [t(64), t(66), t(28)];
    if (view === "list") return [t(170), t(24), t(16)];
    const [w, h, , ics] = SIZES[size] || SIZES["보통"], kk = Math.max(k, 0.5);
    return [Math.trunc(w * kk), Math.trunc(h * kk), Math.trunc(ics * kk)];
  };
  Object.assign(M.handlers, {
    shortcuts_load: () => ({ data: clone(S.file), warning: S.warning, mtime: S.mtime, consts: consts() }),
    shortcuts_stat: () => S.mtime,
    shortcuts_apply: ({ args }) => {
      if (S.failSave) throw "디스크가 가득 찼습니다(가짜)";
      const d = clone(args.data), ret = OPS[args.op.op](d, args.op);
      S.file = d; touch(); S.warning = ""; S.lastKeepBroken = !!args.keep_broken;
      return { data: clone(d), ret: ret ?? null, mtime: S.mtime };
    },
    shortcuts_launch: ({ item }) => { S.launched.push(clone(item)); const ok = !(item.target || "").includes("실패"); return { ok, msg: ok ? "열었습니다" : "열지 못했습니다(가짜)" }; },
    shortcuts_can_reveal: ({ item }) => (item.kind === "folder" || item.kind === "file") && !!item.target,
    shortcuts_reveal: ({ item }) => { S.reveals.push(clone(item)); return { ok: true, msg: "폴더 위치를 열었습니다" }; },
    shortcuts_scan: ({ entries, icons }) => entries.map((e) => ({ key: e.key, status: status(e.item), icon: icons && (e.item.target || "").includes("셸아이콘") ? png("#d6a14a") : null })),
    shortcuts_filter: ({ data, query, label }) => {
      const q = query.trim().toLowerCase(), out = [];
      data.categories.forEach((c, ci) => c.items.forEach((it, ii) => {
        if (q && !`${it.name} ${it.target}`.toLowerCase().includes(q)) return;
        if (label && it.label !== label) return;
        out.push([ci, ii]);
      }));
      return out;
    },
    shortcuts_layout: ({ view, size, k, columns, avail }) => {
      const [w, h, icon] = viewTile(view, size, k), gap = view === "icons" || view === "icon_names" ? 6 : 10;
      const col = COLS.includes(columns) ? columns : "자동";
      const cols = col === "자동" ? Math.max(1, Math.floor((avail - 0) / (w + gap))) : +col;
      return { w, h, icon, cols, gap };
    },
    shortcuts_icon_data: ({ copies }) => Object.fromEntries(copies.filter((c) => S.copies.has(c)).map((c) => [c, png("#9b5cff")])),
    shortcuts_icon_info: ({ path }) => {
      if (path.toLowerCase().endsWith(".png")) return path.includes("bad") ? { kind: "png_bad", msg: "PNG 가 아닙니다(가짜)" } : { kind: "png", w: 48, h: 48 };
      return { kind: "count", n: path.includes("none") ? 0 : path.includes("shell32") ? 300 : 12 };
    },
    shortcuts_icon_thumbs: ({ path, start, n }) => Array.from({ length: Math.max(0, Math.min(start + n, 240) - start) }, (_, k) => ((start + k) % 7 === 6 ? null : png(`hsl(${(start + k) * 37 % 360} 60% 55%)`))),
    shortcuts_icon_apply: ({ data, id, path, index }) => {
      if (path.includes("fail")) throw "이 번호의 아이콘을 꺼내지 못했습니다";
      const sid = id || newId(data);
      S.copies.add(sid + ".png");
      return { icon: { kind: "file", path, index, copy: sid + ".png" }, id: sid };
    },
    shortcuts_system_libs: () => ["C:\\Windows\\System32\\shell32.dll", "C:\\Windows\\System32\\imageres.dll"],
    shortcuts_path_exists: ({ path }) => !path.includes("없는"),
    // 허브가 시작할 때 떠 있는 창이 쌓아 둔 일을 가져간다(host.js TAB_FLOAT) — 이 모의만 싣는 시험에는 쌓인 일이 없다. 떠 있는 창 모의(mock_float.js)를 같이 실으면 그쪽이 덮는다
    float_actions_take: () => [],
  });
  // 시험이 저장돼 있던 화면 설정을 심는 길: ?scsettings=<JSON>
  const seeded = new URLSearchParams(location.search).get("scsettings");
  if (seeded) M.settings.shortcuts = JSON.parse(seeded);
})();
