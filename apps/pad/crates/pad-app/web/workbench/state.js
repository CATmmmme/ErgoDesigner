// 넓은 작업대(R0716 ②-C)의 순수 논리 — DOM 없이 도는 부분: 도구 작업대 절 읽기, 조건 칩·묶음·검토 상태 바꾸기(불변), 0건 힌트·회색 값, 후보 표 가르기,
// 문서 영역 증빙 모델, 닫을 때 찍는 snapshot, 150 ms 쉼 동기 제어기, 책 찾기, 단축키 풀이. 화면 그리기는 parts_view.js·book_view.js·evidence.js 가 한다.
// 모양의 원본: ErgoPad docs/pack-rework.md 3.2(도구 `workbench` 절)·3.3(엔진 응답)·3.4(저장 꼴), 선정기 webapp/py/tools/_workbench.py 머리말.
// 고전 스크립트: 브라우저에서는 window.padWbState, node 시험에서는 require() 가 같은 객체를 준다.
(function (root) {
  const arr = (x) => (Array.isArray(x) ? x : []);
  const isObj = (x) => !!x && typeof x === "object" && !Array.isArray(x);
  const txt = (v) => (typeof v === "string" || typeof v === "number" ? String(v) : "");
  const NS = root.padNumShow || (typeof require === "function" ? require("../numshow.js") : null); // 숫자 꼴 한 벌(판정 칩·후보 표·도식이 같은 꼴)

  // ---- 도구의 작업대 절(selector_tools 항목의 `workbench`, 글자 그대로 실린다) ----
  /** 작업대 절이 있는 도구만 정규화해 돌려준다(없으면 null — 갈림은 도구 이름이 아니라 자료의 있고 없음). */
  function specOf(tool) {
    const w = tool && tool.workbench;
    if (!isObj(w)) return null;
    return {
      kind: txt(w.kind) || "pick",
      family: txt(w.family),
      pickKey: txt(w.pick_key) || "model",
      facets: arr(w.facets).filter((f) => isObj(f) && txt(f.key)).map((f) => ({ key: txt(f.key), label: txt(f.label) || txt(f.key), type: txt(f.type) || "enum", unit: txt(f.unit) })),
      groups: arr(w.groups).filter((g) => isObj(g) && txt(g.id)).map((g) => ({ id: txt(g.id), label: txt(g.label) || txt(g.id), level: txt(g.level) === "more" ? "more" : "basic", keys: arr(g.keys).map(txt), needs: arr(g.needs).map(txt), enables: arr(g.enables).map(txt) })),
      checks: arr(w.checks).filter((c) => isObj(c) && txt(c.id)).map((c) => ({ id: txt(c.id), label: txt(c.label) || txt(c.id) })),
      nearBy: arr(w.near_by).map(txt),
      // 형번을 고르면 함께 맞출 입력 {입력 key: 속성 key}(R0752 — 계열이 다른 형번을 계산이 거절하는 도구)
      pickSets: isObj(w.pick_sets) ? Object.fromEntries(Object.entries(w.pick_sets).filter(([k, v]) => txt(k) && typeof v === "string" && txt(v)).map(([k, v]) => [k, txt(v)])) : {},
      table: isObj(w.table) && txt(w.table.path) ? { path: txt(w.table.path), title: txt(w.table.title), columns: arr(w.table.columns).filter((c) => isObj(c) && txt(c.key)).map((c) => ({ key: txt(c.key), label: txt(c.label) || txt(c.key) })) } : null,
    };
  }
  /** 고르는 도구(pick)인가 — 아니면 계산(calc)·조회(lookup)이고 작업대는 입력 묶음과 결과를 보인다(검토·조건 칩·후보 표가 없다). */
  const isPick = (spec) => !!spec && spec.kind === "pick";
  const KIND_WORD = { pick: "고르기", calc: "계산", lookup: "조회" };
  const facetOf = (spec, key) => spec.facets.find((f) => f.key === key) || null;
  const checkLabel = (spec, id) => (spec.checks.find((c) => c.id === id) || { label: id }).label;

  // ---- 작업대 상태(SelectorSpec.workbench) — 불변으로 바꾼다. 해석하는 키는 facets·checks 뿐이고 groups·snapshot·모르는 키는 그대로 지닌다 ----
  const empty = () => ({ facets: [], checks: [], groups: [] });
  function normalize(raw) {
    const s = isObj(raw) ? { ...raw } : {};
    s.facets = arr(s.facets).filter(isObj).map((f) => ({ ...f }));
    s.checks = arr(s.checks).filter((c) => typeof c === "string");
    s.groups = arr(s.groups).filter((g) => typeof g === "string");
    return s;
  }
  const sameState = (a, b) => JSON.stringify(normalize(a)) === JSON.stringify(normalize(b));
  /**
   * 검토를 정한 적이 있는가 — 묶음·검토가 하나라도 켜졌거나 작업대를 닫을 때 찍은 snapshot 이 있으면(검토를 모두 끄고 닫은 것도 사용자의 상태다).
   * 조건(facets)만 있는 상태(판 카드에서 시리즈 칩만 고른 것)는 검토를 정한 것이 아니다 — 조건은 두고 검토를 켠다.
   */
  const hasSaved = (raw) => isObj(raw) && (isObj(raw.snapshot) || ["groups", "checks"].some((k) => arr(raw[k]).length > 0));
  /**
   * 작업대를 열 때의 상태(사용자 2026-12-20 — 감사 질문 1 권장안 '켬'): 검토를 정한 적이 있으면(hasSaved) 그대로, 없으면 고르는 도구가 선언한 검토를 켠 채 시작한다
   * (검토를 켜는 묶음과 그 묶음이 먼저 채울 묶음). 반환 {state, defaulted} — defaulted 면 화면이 이 상태를 문서에 넣고 '기본값 가정'을 보인다.
   */
  function startState(raw, spec) {
    if (!isPick(spec) || hasSaved(raw)) return { state: normalize(raw), defaulted: false };
    const state = spec.groups.filter((g) => g.enables.length).reduce((s, g) => toggleGroup(s, spec, g.id, true), normalize(raw));
    return { state, defaulted: state.checks.length > 0 };
  }
  /**
   * 문서 영역·판 카드에 칸으로 보일 고르는 도구의 입력 키(R0752 2차, [사용자 2026-12-20] '입력칸은 늘 보이기'): 작업대가 칸을 보이는 묶음의 키 —
   * 켠 묶음, 검토를 정한 적이 없으면 작업대를 열 때 켜는 묶음(startState). 묶음 밖 입력(형번을 고르면 맞추는 계열 pick_sets 등)과 끈 묶음의 칸은 작업대처럼 보이지 않는다.
   * 계산·조회 도구(작업대 절이 없거나 kind ≠ pick)는 null — 모든 입력을 보인다.
   */
  function docInputKeys(spec, raw) {
    if (!isPick(spec)) return null;
    const on = new Set(startState(raw, spec).state.groups);
    return new Set(spec.groups.filter((g) => on.has(g.id)).flatMap((g) => g.keys));
  }
  const chipIndex = (s, key, op) => s.facets.findIndex((f) => f.key === key && (op === undefined || f.op === op));

  /** 글자 속성(enum) 조건: values 가 비면 칩을 지운다. */
  function setEnum(state, key, values) {
    const s = normalize(state);
    const vals = [...new Set(arr(values).map(txt).filter(Boolean))];
    const at = chipIndex(s, key);
    if (!vals.length) {
      if (at >= 0) s.facets.splice(at, 1);
    } else if (at >= 0) s.facets[at] = { ...s.facets[at], key, op: "in", values: vals };
    else s.facets.push({ key, op: "in", values: vals });
    return s;
  }
  function toggleEnum(state, key, value) {
    const s = normalize(state);
    const cur = arr((s.facets.find((f) => f.key === key) || {}).values);
    return setEnum(s, key, cur.includes(value) ? cur.filter((v) => v !== value) : [...cur, value]);
  }
  /** 수 속성 조건: 같은 키·같은 연산의 칩 하나를 바꾼다(글이 비면 지운다). text 는 패드 식(단위 포함), unit 은 도구 단위 글 — Rust 가 영역 환경에서 평가해 도구 단위 value 로 바꾼다. */
  function setNumber(state, key, op, text, unit) {
    const s = normalize(state);
    const at = chipIndex(s, key, op);
    const t = txt(text).trim();
    if (!t) {
      if (at >= 0) s.facets.splice(at, 1);
    } else if (at >= 0) s.facets[at] = { ...s.facets[at], key, op, text: t, unit: txt(unit) };
    else s.facets.push({ key, op, text: t, unit: txt(unit) });
    return s;
  }
  function removeFacetAt(state, index) {
    const s = normalize(state);
    if (index >= 0 && index < s.facets.length) s.facets.splice(index, 1);
    return s;
  }
  /** 힌트("이 조건을 빼면 N개")의 `drop: "facet:<키>"` — 그 키의 조건을 모두 뺀다. */
  function dropKey(state, key) {
    const s = normalize(state);
    s.facets = s.facets.filter((f) => f.key !== key);
    return s;
  }
  const hintKey = (hint) => (isObj(hint) && /^facet:(.+)$/.exec(txt(hint.drop)) ? /^facet:(.+)$/.exec(txt(hint.drop))[1] : null);

  /** 묶음 켜기·끄기. 켜면 먼저 채울 묶음(needs)도 켜고 그 묶음이 켜는 검토(enables)를 켠다. 끄면 그 묶음에 기대는 묶음도 끄고 검토를 거둔다. checks 는 spec 선언 순서. */
  function toggleGroup(state, spec, id, on) {
    const s = normalize(state);
    const known = new Set(spec.groups.map((g) => g.id));
    let groups = new Set(s.groups.filter((g) => known.has(g)));
    const turnOn = (gid) => {
      const g = spec.groups.find((x) => x.id === gid);
      if (!g || groups.has(gid)) return;
      groups.add(gid);
      g.needs.forEach(turnOn);
    };
    if (on) turnOn(id);
    else {
      const off = (gid) => {
        groups.delete(gid);
        spec.groups.filter((g) => g.needs.includes(gid) && groups.has(g.id)).forEach((g) => off(g.id));
      };
      off(id);
    }
    const enabled = new Set(spec.groups.filter((g) => groups.has(g.id)).flatMap((g) => g.enables));
    s.groups = spec.groups.filter((g) => groups.has(g.id)).map((g) => g.id);
    s.checks = spec.checks.filter((c) => enabled.has(c.id)).map((c) => c.id);
    return s;
  }
  const groupOn = (state, id) => normalize(state).groups.includes(id);

  // ---- 화면용 칩 모델 ----
  const OP_TEXT = { le: "≤", lt: "<", ge: "≥", gt: ">", eq: "=", between: "~" };
  /** 조건 칩 줄: [{index, key, label, text, kind}] — 칩의 글은 "레일 폭 W1 ≤ 34 mm", "시리즈 SHS·HSR". */
  function facetChips(state, spec) {
    return normalize(state).facets.map((f, index) => {
      const def = facetOf(spec, f.key) || { label: f.key, type: "enum", unit: "" };
      if (f.op === "in" || Array.isArray(f.values)) return { index, key: f.key, label: def.label, text: arr(f.values).join("·"), kind: "enum" };
      const body = f.text !== undefined ? txt(f.text) : txt(f.value);
      return { index, key: f.key, label: def.label, text: `${OP_TEXT[f.op] || f.op || ""} ${body}`.trim(), kind: "number", variable: variableOf(f.text) };
    });
  }
  /**
   * 켠 묶음의 입력 칩. 문서 핀에 글이 있으면 'direct'(사용자가 직접 넣은 값), 없으면 도구 기본값을 'default' 로 보인다(엔진 기본값이 조건처럼 보이지 않게 색을 가른다 — 설계안 7절).
   * pins: 영역의 입력 핀 [{pin, text}], tool: selector_tools 항목(inputs[key,label,unit,value,kind,options]).
   */
  /** 칸 글이 문서 변수 이름 하나(식·수·단위 글이 아님)이면 그 이름 — 증빙에 '어느 문서 변수에서 왔는지'를 보인다(설계안 6.4 #5). */
  const variableOf = (text) => (/^[A-Za-z_\u3131-\uD7A3][\w\u3131-\uD7A3]*(\.[A-Za-z_][\w]*)?$/.test(txt(text).trim()) && !/^\d/.test(txt(text).trim()) ? txt(text).trim() : "");
  function inputChips(state, spec, pins, tool) {
    const direct = new Map(arr(pins).filter((p) => isObj(p) && txt(p.text).trim()).map((p) => [p.pin, txt(p.text).trim()]));
    const out = [];
    for (const g of spec.groups) {
      if (isPick(spec) && !groupOn(state, g.id)) continue; // 계산·조회는 묶음을 끄고 켜지 않는다 — 모든 묶음의 입력이 쓰인다
      for (const key of g.keys) {
        const input = arr(tool && tool.inputs).find((i) => i.key === key);
        if (!input) continue;
        const label = txt(input.label) || key;
        if (direct.has(key)) out.push({ group: g.id, key, label, text: direct.get(key), origin: "direct", variable: variableOf(direct.get(key)) });
        else if (input.value !== null && input.value !== undefined) {
          const opt = arr(input.options).find((o) => o.value === input.value);
          out.push({ group: g.id, key, label, text: opt && opt.label ? txt(opt.label) : `${typeof input.value === "boolean" ? (input.value ? "예" : "아니오") : input.value}${input.unit ? ` ${input.unit}` : ""}`, origin: "default" });
        }
      }
    }
    return out;
  }

  /**
   * 입력 칸이 지금 보일 때인가(도구 명세의 show_when: {다른 입력 키: 값 또는 값 목록} 이 모두 맞을 때). 기준 입력의 지금 값은 핀 글이 고를 수 있는 보기 중 어느 것인지로 읽는다(choiceText = app.js 가
   * 핀에 쓰는 보기 글 만들기). 핀이 비었으면 도구 기본값. 명세에 없는 키(`case_field` 처럼 이 화면이 풀 수 없는 짝 표지)는 조건에서 빼고 보인다.
   */
  /** 입력 보기 한 개가 핀에 쓰이는 글 — app.js choiceText 와 같은 식(고른 보기를 핀 글에서 되찾는 데 쓴다). */
  const choiceText = (v, unit) => (v === null ? "" : typeof v === "boolean" ? (v ? "1 < 2" : "2 < 1") : typeof v === "string" ? JSON.stringify(v) : unit ? `${v} ${unit}` : String(v));
  function inputVisible(tool, pins, input, choiceTextOf = choiceText) {
    const cond = isObj(input && input.show_when) ? input.show_when : null;
    if (!cond) return true;
    const inputs = arr(tool && tool.inputs);
    const text = new Map(arr(pins).filter((p) => isObj(p)).map((p) => [p.pin, txt(p.text).trim()]));
    return Object.entries(cond).every(([key, want]) => {
      const dep = inputs.find((i) => i.key === key);
      if (!dep) return true;
      const t = text.get(key) || "";
      const have = !t ? dep.value : (arr(dep.options).find((o) => choiceTextOf(o.value, dep.unit) === t) || {}).value;
      return (Array.isArray(want) ? want : [want]).some((w) => w === have);
    });
  }

  // ---- 엔진 응답 `workbench` 절 읽기 ----
  /** enum 속성의 값별 남은 개수 [{value, count, zero}] — 개수 0 이면 화면이 회색으로 막는다(그 키의 조건만 빼고 센 값, 3.3). */
  function enumValues(wb, key, chosen) {
    const counts = isObj(wb && wb.facet_counts) && isObj(wb.facet_counts[key]) ? wb.facet_counts[key] : {};
    return Object.entries(counts).map(([value, count]) => ({ value, count: Number(count) || 0, zero: !(Number(count) > 0), on: arr(chosen).includes(value) }));
  }
  /** 0건 안내: 남은 것이 없을 때만, 힌트마다 "<조건 이름> 조건을 빼면 N개"(많이 살아나는 차례). 힌트가 없으면 빈 목록. */
  function zeroHints(wb, spec) {
    if (!wb || wb.left !== 0) return [];
    return arr(wb.hints).map((h) => ({ key: hintKey(h), left: Number(h && h.left) || 0 })).filter((h) => h.key).sort((a, b) => b.left - a.left)
      .map((h) => ({ ...h, label: (facetOf(spec, h.key) || { label: h.key }).label })).map((h) => ({ ...h, text: `${h.label} 조건을 빼면 ${h.left}개` }));
  }
  /** 표에 보일 줄: 켠 검토가 있으면 미달(fail)은 접고 개수만 센다. 켠 검토가 없으면 모두 보인다. */
  function splitRows(wb, checksOn) {
    const rows = arr(wb && wb.rows).filter(isObj);
    if (!arr(checksOn).length) return { shown: rows, folded: [] };
    return { shown: rows.filter((r) => r.state !== "fail"), folded: rows.filter((r) => r.state === "fail") };
  }
  /** 머리의 'N개 남음' 글. */
  function leftText(wb, checksOn) {
    if (!wb) return "";
    const base = `${wb.left}개 남음`;
    return arr(checksOn).length ? `${base} · 충족 ${wb.pass ?? 0}` : base;
  }
  /** 칸 하나의 판정 칩 {status, text}: 켜지 않은 검토는 'skipped'(= 안 봄). */
  function cellOf(row, id) {
    const c = isObj(row && row.checks) && isObj(row.checks[id]) ? row.checks[id] : { status: "skipped" };
    return { status: txt(c.status) || "skipped", text: groupBig(txt(c.text)) };
  }
  /**
   * 판정 칸에 보일 값 꼴(감사 질문 4 권장안 '값+색'): {status, text, margin}. text 는 엔진 글('16.35 ≥ 2')이고, 엔진 글에 비교 기호가 없으면('1.68 2' — 볼나사 팩)
   * 판정과 값·한계의 크기로 방향을 읽어 기호를 넣는다(통과인데 값 ≥ 한계면 '≥', 미달인데 값 > 한계면 '≤' …). margin = 여유 배수(≥ 검토는 값/한계, ≤ 검토는 한계/값,
   * 1 이상이면 통과 쪽) — 값·한계가 양의 수가 아니거나 방향을 모르면 null. 엔진 값을 새로 계산하지 않는다(나누기 하나로 줄 세우기·딱 맞는 형번 고르기에만 쓴다).
   * 값 = 한계('500 500')는 그 줄만으로 방향을 모른다 — dirHint(같은 열의 다른 줄에서 읽은 방향, checkDirs)를 쓴다.
   */
  function verdictOf(row, id, dirHint) {
    const raw = isObj(row && row.checks) && isObj(row.checks[id]) ? row.checks[id] : { status: "skipped" };
    const status = txt(raw.status) || "skipped";
    const v = typeof raw.value === "number" && Number.isFinite(raw.value) ? raw.value : null;
    const l = typeof raw.limit === "number" && Number.isFinite(raw.limit) ? raw.limit : null;
    let text = groupBig(txt(raw.text).trim());
    const has = /[≥≤<>=]/.exec(text);
    let dir = has ? (/[≥>]/.test(has[0]) ? "ge" : /[≤<]/.test(has[0]) ? "le" : null) : null;
    if (!dir && v !== null && l !== null && v !== l && (status === "pass" || status === "fail")) dir = (status === "pass") === v > l ? "ge" : "le";
    if (!dir && (dirHint === "ge" || dirHint === "le")) dir = dirHint;
    if (!has && dir) {
      const parts = text.split(/\s+/);
      if (parts.length === 2) text = `${parts[0]} ${dir === "ge" ? "≥" : "≤"} ${parts[1]}`;
    }
    const margin = dir && v !== null && l !== null && v > 0 && l > 0 ? (dir === "ge" ? v / l : l / v) : null;
    return { status, text, margin };
  }
  /** 형번 한 줄의 여유: 켠 검토 가운데 여유 배수가 가장 작은 것(그 형번을 가르는 검토) {margin, id} — 배수를 아는 검토가 없으면 null. */
  function rowMargin(row, checks, dirs) {
    let best = null;
    for (const id of arr(checks)) {
      const m = verdictOf(row, id, isObj(dirs) ? dirs[id] : undefined).margin;
      if (m !== null && (!best || m < best.margin)) best = { margin: m, id };
    }
    return best;
  }
  /** 검토 열마다 비교 방향 {id: "ge"|"le"} — 그 열에서 방향을 읽을 수 있는 첫 줄의 것(값 = 한계인 줄을 돕는다). 못 읽은 열은 키가 없다. */
  function checkDirs(rows, checks) {
    const out = {};
    for (const id of arr(checks)) {
      for (const r of arr(rows)) {
        const v = verdictOf(r, id);
        if (v.margin !== null || /[≥≤]/.test(v.text)) { out[id] = /≥/.test(v.text) ? "ge" : "le"; break; }
      }
    }
    return out;
  }
  /** 딱 맞는 형번: 켠 검토를 모두 통과한 줄(state pass) 가운데 여유가 가장 작은 것 {model, margin, id} — 켠 검토가 없거나 통과한 줄이 없으면 null. */
  function tightest(rows, checks) {
    if (!arr(checks).length) return null;
    const dirs = checkDirs(rows, checks);
    let best = null;
    for (const r of arr(rows)) {
      if (!isObj(r) || r.state !== "pass") continue;
      const m = rowMargin(r, checks, dirs);
      if (m && (!best || m.margin < best.margin)) best = { model: txt(r.model), ...m };
    }
    return best;
  }
  /**
   * 후보 줄 정렬(열 머리 누름): sort = {by: "model"|"facet:<키>"|"check:<검토 id>", dir: 1|-1}. 형번은 글(숫자는 수로), 속성은 수(없으면 끝), 검토는 여유 배수
   * (오름차순 = 딱 맞는 것 먼저, 배수를 모르는 칸은 끝). 같은 값은 엔진 차례를 지킨다. sort 가 없으면 엔진 차례 그대로.
   */
  const MODEL_CMP = new Intl.Collator("ko", { numeric: true });
  function sortRows(rows, sort) {
    const list = arr(rows).filter(isObj);
    if (!isObj(sort) || !txt(sort.by)) return list;
    const dir = sort.dir === -1 ? -1 : 1;
    const [kind, key] = [txt(sort.by).split(":")[0], txt(sort.by).split(":").slice(1).join(":")];
    const hint = kind === "check" ? checkDirs(list, [key])[key] : undefined;
    const val = (r) => (kind === "check" ? verdictOf(r, key, hint).margin : kind === "facet" ? (isObj(r.attrs) ? r.attrs[key] : null) : txt(r.model));
    const empty = (x) => x === null || x === undefined || x === "";
    return list.map((r, i) => ({ r, i, v: val(r) })).sort((a, b) => {
      if (empty(a.v) || empty(b.v)) return empty(a.v) === empty(b.v) ? a.i - b.i : empty(a.v) ? 1 : -1;
      const c = typeof a.v === "number" && typeof b.v === "number" ? a.v - b.v : MODEL_CMP.compare(String(a.v), String(b.v));
      return c ? c * dir : a.i - b.i;
    }).map((x) => x.r);
  }
  /** 다음 정렬: 같은 열을 다시 누르면 오름 → 내림 → 엔진 차례. */
  const nextSort = (sort, by) => (!isObj(sort) || sort.by !== by ? { by, dir: 1 } : sort.dir === 1 ? { by, dir: -1 } : null);
  /** 기본값 가정: 켠 묶음의 입력 가운데 넣지 않아 도구 기본값으로 판정하는 것(지금 보이는 칸만 — show_when 으로 가려진 칸은 뺀다). */
  function assumedInputs(state, spec, pins, tool, choiceTextOf = choiceText) {
    return inputChips(state, spec, pins, tool).filter((c) => c.origin === "default" && inputVisible(tool, pins, arr(tool && tool.inputs).find((i) => i.key === c.key) || {}, choiceTextOf));
  }
  /**
   * 먼저 물을 조건: 수 조건(range·min) 가운데 near_by 차례로 첫째(없으면 선언 차례 첫째) — 그 키의 수 조건을 아직 넣지 않았을 때만. 넣었거나 수 조건이 없으면 null.
   * NSK 베어링은 안지름 d — 977개 후보를 카탈로그 차례로 내보이기보다 그 칸을 먼저 채우게 안내한다(감사 지적 20).
   */
  function leadFacet(state, spec) {
    const nums = spec.facets.filter((f) => f.type !== "enum");
    if (!nums.length || normalize(state).facets.some((f) => nums.some((n) => n.key === f.key))) return null;
    return spec.nearBy.map((k) => nums.find((f) => f.key === k)).find(Boolean) || nums[0];
  }

  // ---- 제조사 표지 ----
  /** 도구 목록의 maker 가운데 제조사가 아닌 팩 묶음 표지(CYL·LINK·HANDBOOK)를 사람 말로. 제조사 이름(THK·IKO·MISUMI…)은 그대로. */
  const MAKER_WORD = { CYL: "공용", LINK: "공용", HANDBOOK: "공용" };
  const makerName = (maker) => MAKER_WORD[txt(maker)] || txt(maker);
  /** 목록 한 줄의 {title, maker}: 제목이 이미 제조사로 시작하면('IKO LM 가이드 선정기') 그 머리를 떼어 표지와 겹치지 않게 한다. */
  function titleParts(title, maker) {
    const t = txt(title), m = makerName(maker);
    if (!m) return { title: t, maker: "" };
    const head = new RegExp(`^${m.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}(?:\\s*[·:—-]\\s*|\\s+)`, "i");
    const rest = t.replace(head, "");
    return { title: rest && rest !== t ? rest : t, maker: m };
  }
  /** 고른 것의 상태 {state: in|out|unknown|none, why:[키], near:[형번], row}. */
  function pickInfo(wb, model) {
    const p = wb && isObj(wb.pick) ? wb.pick : null;
    if (!model) return { state: "none", why: [], near: [], row: null };
    if (!p) return { state: "unknown", why: [], near: [], row: null };
    return { state: txt(p.state) || "unknown", why: arr(p.why).map((w) => txt(w).replace(/^facet:/, "")), near: arr(p.near).map(txt), row: isObj(p.row) ? p.row : null };
  }
  /** 닫을 때 문서에 남기는 숫자(인쇄·내보내기가 후보를 다시 부르지 않고 쓴다): {total, left, pass, skipped:[검토 id], at}. */
  function snapshotOf(wb, spec, state, now) {
    const on = new Set(normalize(state).checks);
    return { total: wb.total, left: wb.left, pass: wb.pass ?? 0, skipped: spec.checks.filter((c) => !on.has(c.id)).map((c) => c.id), at: now };
  }
  const needsSnapshot = (state, snap) => !isObj(normalize(state).snapshot) || ["total", "left", "pass"].some((k) => normalize(state).snapshot[k] !== snap[k]) || JSON.stringify(normalize(state).snapshot.skipped) !== JSON.stringify(snap.skipped);

  // ---- 문서 영역의 증빙(조건 칩 → 고른 것·판정 칩 → '안 봄' 줄 → 선정 이유) ----
  const STATUS_TEXT = { pass: "충족", fail: "미달", info: "참고", pending: "대기", error: "오류" };
  const NUM_FORMAT = new Intl.NumberFormat("en-US", { maximumSignificantDigits: 6 });
  /** 판정 칸 글("15855044 ≥ 30000", "6.444e+09 ≥ 20000")의 낱개 수를 표·도식과 같은 꼴로("1.586×10⁷ ≥ 30,000", numshow.js numsIn — R0737 polish 의 쉼표를 R0752 2차에 한 벌로). 형번·식 안의 수는 건드리지 않는다. */
  const groupBig = (text) => NS.numsIn(text);
  /** 칸 글이 수(와 단위)뿐이면 식이 아니라 그대로의 값이다 — 평가한 값을 덧붙일 까닭이 없다. */
  const isLiteral = (text, unit) => {
    const t = txt(text).trim();
    const bare = unit && t.endsWith(unit) ? t.slice(0, -unit.length).trim() : t;
    return /^-?[\d.,\s]+(e[+-]?\d+)?$/i.test(bare);
  };
  /**
   * 식 글로만 적힌 조건·입력 칩에 엔진에 보낸 평가값(`result.selector.sent`, 도구 단위 숫자)을 `evaluated` 로 덧붙인다 — 인쇄 표가 `m = 4,000 kg`·`≥ Creq = 400 kN` 으로 찍는다.
   * 조건 칩은 key·op 가 같은 보낸 칸을 차례로 맞춘다(보낼 때 빈 칸은 빠지므로 자리 번호로는 못 맞춘다).
   */
  function withEvaluated(conditions, inputs, state, sent, tool) {
    if (!sent) return;
    const fmt = (v, unit) => (typeof v === "number" && Number.isFinite(v) ? `${NUM_FORMAT.format(v)}${unit ? ` ${unit}` : ""}` : "");
    const facets = arr(sent.facets).filter(isObj), used = new Set();
    for (const c of conditions) {
      if (c.kind !== "number") continue;
      const f = state.facets[c.index];
      const at = facets.findIndex((x, i) => !used.has(i) && x.key === c.key && x.op === f.op);
      if (at < 0) continue;
      used.add(at);
      const unit = txt(f.unit);
      if (!isLiteral(f.text !== undefined ? f.text : f.value, unit)) c.evaluated = fmt(facets[at].value, unit);
    }
    const pins = isObj(sent.inputs) ? sent.inputs : {};
    for (const c of inputs) {
      if (c.origin !== "direct") continue;
      const unit = txt((arr(tool && tool.inputs).find((i) => i.key === c.key) || {}).unit);
      if (!isLiteral(c.text, unit)) c.evaluated = fmt(pins[c.key], unit);
    }
  }
  /**
   * 영역 한 개의 증빙 모델. sel: 영역 view.selector(tool_id·inputs·selection·reason·workbench), tool, result: 영역 결과(result.selector.report 에 calc 의 workbench 절).
   * judged: 켠 검토마다 {id, label, status, text} — 엔진 `report.workbench.checks` 를 읽고, 없으면 항목 key 가 `<검토 id>_` 로 시작하는 것으로 가른다.
   * unseen: 켜지 않은 검토 라벨. outside: 어긴 조건 라벨. 작업대 절이 없는 도구는 null(영역은 지금 화면 그대로).
   */
  function evidenceOf(sel, tool, result) {
    const spec = specOf(tool);
    if (!spec || !sel) return null;
    const state = normalize(sel.workbench);
    if (!isPick(spec)) return toolEvidenceOf(sel, tool, result, spec, state);
    const report = isObj(result && result.selector && result.selector.report) ? result.selector.report : {};
    const calc = isObj(report.workbench) ? report.workbench : null;
    const items = arr(report.items).filter(isObj);
    const judged = state.checks.map((id) => {
      const c = calc && isObj(calc.checks) && isObj(calc.checks[id]) ? calc.checks[id] : null;
      if (c && c.status !== "skipped") return { id, label: checkLabel(spec, id), status: txt(c.status), text: groupBig(txt(c.text)) };
      const mine = items.filter((i) => txt(i.key).startsWith(`${id}_`));
      const bad = mine.find((i) => i.status === "fail");
      const any = bad || mine[0];
      return { id, label: checkLabel(spec, id), status: any ? txt(any.status) : "pending", text: any ? groupBig([txt(any.value_text), txt(any.allowed_text)].filter(Boolean).join(" ")) : "" };
    });
    const on = new Set(state.checks);
    const sent = result && result.selector && isObj(result.selector.sent) ? result.selector.sent : null;
    const conditions = facetChips(state, spec), inputs = inputChips(state, spec, sel.inputs, tool);
    withEvaluated(conditions, inputs, state, sent, tool);
    const model = isObj(sel.selection) && typeof sel.selection.model === "string" ? sel.selection.model : "";
    return {
      spec, state, model,
      conditions,
      inputs,
      judged,
      unseen: spec.checks.filter((c) => !on.has(c.id)).map((c) => c.label),
      outside: calc ? arr(calc.outside).map((o) => (facetOf(spec, txt(o).replace(/^facet:/, "")) || { label: txt(o) }).label) : [],
      attrs: calc && isObj(calc.attrs) ? calc.attrs : null,
      reads: items.map((i) => txt(i.key)).filter(Boolean).map((k) => `R.${k}`), // 영역 아래 수식에서 결과를 읽는 이름(설계안 6.4 #5)
      reason: txt(sel.reason),
      snapshot: isObj(state.snapshot) ? state.snapshot : null,
    };
  }
  /** 계산·조회 도구의 영역 증빙 모델: 넣은 입력 칩(직접 넣은 값·도구 기본값)과 결과를 읽는 이름. 검토·조건·고른 것·후보 수는 없다. 조회는 쓴 줄(`used`)도 싣는다. */
  function toolEvidenceOf(sel, tool, result, spec, state) {
    const report = isObj(result && result.selector && result.selector.report) ? result.selector.report : {};
    const sent = result && result.selector && isObj(result.selector.sent) ? result.selector.sent : null;
    const shown = (c) => c.origin === "direct" || inputVisible(tool, sel.inputs, arr(tool && tool.inputs).find((i) => i.key === c.key) || {});
    const inputs = inputChips(state, spec, sel.inputs, tool).filter(shown); // 기본값 줄은 지금 보이는 입력만(show_when 으로 가려진 칸은 뺀다)
    withEvaluated([], inputs, state, sent, tool);
    return {
      spec, kind: spec.kind, state, model: "", conditions: [], inputs, judged: [], unseen: [], outside: [], attrs: null,
      reads: arr(report.items).filter(isObj).map((i) => txt(i.key)).filter(Boolean).map((k) => `R.${k}`),
      reason: txt(sel.reason), snapshot: null, used: arr(sel.used).filter(isObj),
    };
  }
  /**
   * 영역의 판정 한 줄 — '쓴 부품'·찾기·트리·문서 증빙이 같은 함수를 쓴다(R0716 ②-C).
   * 작업대 도구는 켠 검토만(안 본 검토는 넣지 않음) '<검토> <충족|미달…>' 을 모으고, 켠 검토가 없으면 '검토 안 함'.
   * 작업대 없는 도구는 엔진 판정 라벨 그대로(없으면 '판정 전').
   */
  function verdictText(sel, tool, result) {
    const ev = evidenceOf(sel, tool, result);
    if (!ev || ev.kind) return txt(result && result.selector && result.selector.verdict_label) || "판정 전"; // 작업대 없는 도구·계산·조회 도구는 엔진 판정 라벨 그대로
    return ev.judged.length ? ev.judged.map((j) => `${j.label} ${STATUS_TEXT[j.status] || j.status}`).join(", ") : "검토 안 함";
  }
  /** 증빙의 '고른 시점' 줄: 작업대를 닫을 때 찍은 값이라고 시각과 함께 밝히고, 지금 조건 밖이면 낡았을 수 있다고 덧붙인다(설계안 3.4 — 증빙은 닫을 때의 값). */
  const snapshotLine = (snap, outside) => (isObj(snap) ? `닫을 때 기준${txt(snap.at) ? ` ${txt(snap.at).replace("T", " ")}` : ""} · ${snapshotText(snap)}${arr(outside).length ? " — 그 뒤 조건이 바뀌어 지금과 다를 수 있음" : ""}` : "");
  const snapshotText = (snap) => (isObj(snap) ? `후보 ${snap.total}개 가운데 조건에 맞는 ${snap.left}개, 충족 ${snap.pass ?? 0}개` : "");

  // ---- 조회 도구(lookup): 결과 표와 쓴 줄 ----
  const cellText = (v) => (typeof v === "number" ? (Number.isFinite(v) ? NUM_FORMAT.format(v) : "") : v === null || v === undefined ? "" : txt(v) || (typeof v === "boolean" ? (v ? "예" : "아니오") : ""));
  /**
   * 도구 명세의 `table` 선언이 가리키는 결과 표 → {title, columns:[글], rows:[[글]]}. path 의 값이 {title, columns, rows} 객체이면 그대로(기술자료 표),
   * 객체 목록이면 선언한 columns[{key, label}] 로 칸을 뽑는다(환산 결과). 선언이 없거나 결과에 없으면 null.
   */
  function lookupTable(spec, report) {
    const d = spec && spec.table;
    const src = d && isObj(report) ? report[d.path] : null;
    if (Array.isArray(src)) {
      if (!d.columns.length) return null;
      return { title: d.title || (spec.family || ""), columns: d.columns.map((c) => c.label), rows: src.filter(isObj).map((r) => d.columns.map((c) => cellText(r[c.key]))) };
    }
    if (isObj(src) && Array.isArray(src.columns) && Array.isArray(src.rows)) {
      return { title: txt(src.title) || d.title || (spec.family || ""), columns: src.columns.map(txt), rows: src.rows.filter(Array.isArray).map((r) => r.map(cellText)) };
    }
    return null;
  }
  const sameCells = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
  const usedIs = (u, table, cells) => isObj(u) && txt(u.table) === table.title && Array.isArray(u.cells) && sameCells(u.cells.map(txt), cells);
  /** 지금 표에서 쓴 줄로 체크된 줄 번호 집합(표 제목과 칸 글이 같은 쓴 줄). */
  const usedRows = (used, table) => new Set(table.rows.map((r, i) => (arr(used).some((u) => usedIs(u, table, r)) ? i : -1)).filter((i) => i >= 0));
  /** i 번째 줄을 쓴 줄에 더하거나(on) 뺀 새 목록 — 스냅숏 꼴 `{table, table_index, row, columns, cells}`(set_selector_evidence 의 used, 칸은 글 그대로). */
  function toggleUsedRow(used, table, i, on) {
    const row = table.rows[i];
    if (!row) return arr(used);
    const rest = arr(used).filter((u) => !usedIs(u, table, row));
    return on ? [...rest, { table: table.title, table_index: 0, row: i, columns: [...table.columns], cells: [...row] }] : rest;
  }

  // ---- 150 ms 쉼 동기 제어기: 변경 → 쉼 → save(set_selector) → fetch(selector_workbench) ----
  /**
   * 한 번에 하나만 날아가고, 날아가는 동안 온 변경은 끝난 뒤 한 번 더 보낸다. 늦게 온 응답은 최신 변경이 아니면 버린다.
   * save(state) → Promise<boolean>, fetch() → Promise<wb>, emit({busy, wb, error, stale}).
   */
  function createSync({ delay = 150, setTimer, clearTimer, save, fetch, emit }) {
    const set = setTimer || ((f, ms) => setTimeout(f, ms));
    const clear = clearTimer || ((t) => clearTimeout(t));
    let timer = null, want = null, running = false, gen = 0, dead = false;
    async function run() {
      if (running || dead) return;
      running = true;
      try {
        while (want !== null && !dead) {
          const mine = want, g = gen;
          want = null;
          emit({ busy: true });
          let ok = false;
          try { ok = await save(mine); } catch (e) { emit({ busy: false, error: String(e) }); }
          if (dead) break;
          if (!ok) { emit({ busy: false, error: "save", failed: true }); continue; }
          if (want !== null) continue; // 그 사이 더 바뀌었다 — 이 응답은 건너뛰고 최신을 보낸다
          await pull(g);
        }
        if (!dead && want === null) emit({ busy: false });
      } finally {
        running = false;
      }
    }
    async function pull(g) {
      try {
        const wb = await fetch();
        if (dead || g !== gen || want !== null) return; // 늦게 온 응답
        emit({ wb });
      } catch (e) {
        if (dead || g !== gen) return;
        const m = String(e);
        emit(/^(?:Error: )?stale_input:/.test(m) ? { stale: true, error: m.replace(/^(?:Error: )?stale_input:\s*/, "") } : { error: m });
      }
    }
    return {
      /** 새 상태를 쉼 뒤 보낸다(그 사이 또 부르면 센다). */
      edit(state) {
        gen += 1;
        want = state;
        if (timer !== null) clear(timer);
        timer = set(() => { timer = null; run(); }, delay);
        emit({ busy: true });
      },
      /** 쉼 없이 지금 보낸다(닫기·넣기 전). */
      flush() {
        if (timer !== null) { clear(timer); timer = null; }
        return want !== null ? run() : Promise.resolve();
      },
      /** 저장 없이 후보만 다시 구한다(비교 바뀜·되돌리기 뒤). */
      async refetch() {
        gen += 1;
        await pull(gen);
      },
      get idle() { return timer === null && want === null && !running; },
      dispose() { dead = true; if (timer !== null) clear(timer); timer = null; want = null; },
    };
  }

  // ---- 책 창 찾기(부를 넘나든다) ----
  /** 부 목록 [{id, title, tool, key, entries:[{value, title, summary}]}] → 찾기용 색인. */
  function bookIndex(parts) {
    const rows = [];
    for (const p of arr(parts)) for (const e of arr(p.entries)) rows.push({ part: p.id, partTitle: p.title, value: e.value, title: txt(e.title), summary: txt(e.summary), hay: `${txt(e.title)} ${txt(e.summary)} ${p.title}`.toLowerCase() });
    return rows;
  }
  /** 낱말마다 모두 들어 있는 항목(공백으로 가른 AND). 제목에 든 것을 앞에 세운다. 빈 글은 전부. */
  /** 장(章)이 나뉜 도구(물리역학 책)의 입력 중 지금 장의 것만: `chapters` 가 없거나 비면 모든 장의 공통, 있으면 장 id 가 든 것만. 장을 모르면(null) 거르지 않는다. */
  function chapterInputs(inputs, chapter) {
    return (Array.isArray(inputs) ? inputs : []).filter((i) => !(Array.isArray(i.chapters) && i.chapters.length) || chapter == null || i.chapters.includes(String(chapter)));
  }
  function bookSearch(index, query) {
    const words = txt(query).toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return arr(index);
    const hit = arr(index).filter((r) => words.every((w) => r.hay.includes(w)));
    const inTitle = (r) => words.every((w) => r.title.toLowerCase().includes(w));
    return [...hit.filter(inTitle), ...hit.filter((r) => !inTitle(r))];
  }
  /** 찾기 결과를 부별로 묶는다 [{part, partTitle, items}] — 부 순서는 색인에 든 순서. */
  function groupByPart(rows) {
    const out = new Map();
    for (const r of arr(rows)) {
      if (!out.has(r.part)) out.set(r.part, { part: r.part, partTitle: r.partTitle, items: [] });
      out.get(r.part).items.push(r);
    }
    return [...out.values()];
  }

  // ---- 단축키: Enter 로 작업대(셀렉터 영역에서), Ctrl+Alt+P 부품 넣기, Ctrl+Alt+B 설계북 열기 ----
  /** 키 이벤트 → "parts"|"book"|"workbench"|null. ctx: {inSelectorRegion, inTextField, panelOpen, hasDoc}. 글 입력 중의 Enter 는 칸의 확정이라 가로채지 않는다. */
  function shortcutOf(e, ctx) {
    if (!ctx || !ctx.hasDoc || ctx.panelOpen) return null;
    const key = String(e.key || "").toLowerCase();
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.altKey && !e.shiftKey && key === "p") return "parts";
    if (mod && e.altKey && !e.shiftKey && key === "b") return "book";
    if (key === "enter" && !mod && !e.altKey && !e.shiftKey && ctx.inSelectorRegion && !ctx.inTextField) return "workbench";
    return null;
  }

  const api = {
    specOf, isPick, KIND_WORD, choiceText, inputVisible, facetOf, checkLabel, empty, normalize, sameState, setEnum, toggleEnum, setNumber, removeFacetAt, dropKey, hintKey, toggleGroup, groupOn,
    facetChips, inputChips, variableOf, enumValues, zeroHints, splitRows, leftText, cellOf, pickInfo, snapshotOf, needsSnapshot, evidenceOf, verdictText, snapshotText, snapshotLine, STATUS_TEXT, OP_TEXT,
    lookupTable, usedRows, toggleUsedRow, createSync, bookIndex, bookSearch, groupByPart, chapterInputs, shortcutOf,
    hasSaved, startState, docInputKeys, verdictOf, checkDirs, rowMargin, tightest, sortRows, nextSort, assumedInputs, leadFacet, makerName, titleParts,
  };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padWbState = api;
})(typeof window !== "undefined" ? window : globalThis);
