// 프로젝트 보드 3단계 계산 카드와 값 칩(보드 설계서 2.4 calc·3.3·3.4·7.1 3단계 줄).
// 계산 카드 = 수식 영역 여러 줄(줄마다 영역 하나 — 줄마다 결과·오류·대입값). 문법·엔진은 그대로 쓰고 이 파일은 카드 쪽 논리만 맡는다:
//  · 값 칩(손잡이) — 카드의 값마다 참조 글자(계산 줄이 정의한 이름 `F_b`, 셀렉터 결과 `<영역 id>.<키>`)를 만들어 끌어 놓게 한다.
//  · 줄 순서 — 카드 `regions[]` 순서(영역 순서와 상관없이 의존 순서로 계산하므로 카드 순서만 바꾼다).
//  · 오류 안내 — 엔진이 영역 결과에 주는 오류(문법·순환·같은 이름 두 번 정의)를 줄 옆에 쉬운 말로 한 줄 더한다.
//  · 대입값 접힘 `view.fold.steps`.
// DOM 은 `strip` 하나만 만든다(순수 논리는 DOM 을 모른다 — node 시험 tests/board_calc.test.js). 고전 스크립트: window.padBoardCalc.
(function (root) {
  const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
  const arr = (v) => (Array.isArray(v) ? v : []);
  const MAX_HANDLES = 8; // 셀렉터 카드에 보이는 값 칩 수(나머지는 '+n') [AI 제안]
  const NOTE_ERR = 80; // 문법 오류 안내에 싣는 엔진 글 길이 [AI 제안]

  // ---- 참조 글자 ----
  /** 결과 키 → 필드 경로. Rust `pad_core::selector::key_path` 와 같다: 점은 중첩, 숫자로 시작하는 조각은 앞 조각의 첨자(`lead.0` → `lead_0`) */
  function keyPath(key) {
    const path = [];
    for (const seg of String(key).split(".")) {
      if (path.length && /^[0-9]/.test(seg)) path[path.length - 1] += `_${seg}`;
      else path.push(seg);
    }
    return path;
  }
  /** 셀렉터 영역 `region` 의 결과 `key` 를 읽는 식 조각(`r3.C`, `lmguide1.C`) */
  const refOf = (region, key) => [region, ...keyPath(key)].join(".");
  /** 참조 글자 → 수식칸(MathLive)에 넣을 LaTeX: 점으로 나눈 이름마다 첨자(`F_b` → `F_{b}`, 첨자 안 밑줄은 글자 `\_`). 못 읽는 글자는 그대로 */
  function refLatex(text) {
    return String(text).split(".").map((name) => {
      const [base, ...subs] = name.split("_");
      return subs.length ? `${base}_{${subs.join("\\_")}}` : base;
    }).join(".");
  }

  // ---- 값 칩 ----
  /** 셀렉터 결과가 완전하지 않은가('확인 필요' — `selector.complete === false`, validity `partial`). 그러면 이 결과의 값은 산술식에 쓰면 엔진이 `incomplete_input` 으로 거절한다.
   *  완전하지 않으면 사람이 읽는 까닭 글(판정 라벨 + 안내)을, 아니면 null. */
  function incompleteOf(row) {
    const sel = row?.result?.selector;
    if (!isObj(sel) || (sel.complete !== false && sel.report?.complete !== false)) return null;
    return `${typeof sel.verdict_label === "string" && sel.verdict_label ? sel.verdict_label : "확인 필요"} — 선정이 끝나지 않았습니다(입력·조건이 모자랍니다)`;
  }
  /** 카드의 값 칩들 [{text, label, region, kind}]. 계산·표·시트 카드 = 영역이 정의한 이름(defines), 셀렉터 카드 = 결과 항목 중 수치(`<영역 id>.<키>`).
   *  rowOf(영역 id) → 행({view, result}) 또는 null. 같은 글자는 한 번. */
  function handlesOf(card, rowOf) {
    const out = [], seen = new Set();
    const put = (h) => { if (!seen.has(h.text)) { seen.add(h.text); out.push(h); } };
    for (const id of arr(card?.regions)) {
      const row = rowOf(id);
      if (!row?.view) continue;
      if (row.view.kind === "selector") {
        const incomplete = incompleteOf(row);
        for (const item of arr(row.result?.selector?.report?.items)) {
          if (!isObj(item) || typeof item.key !== "string" || typeof item.value !== "number" || item.value_state !== "finite") continue;
          put({ text: refOf(id, item.key), label: String(item.name || item.key), region: id, kind: "item", unit: typeof item.unit === "string" ? item.unit : "", ...(incomplete ? { incomplete } : {}) });
        }
      } else {
        for (const name of arr(row.view.defines)) if (typeof name === "string" && name) put({ text: name, label: name, region: id, kind: "name", unit: "" });
      }
    }
    return out;
  }

  // ---- 줄 순서 ----
  /** 카드 영역 줄 `regions` 에서 `id` 를 위(-1)·아래(+1)로 한 칸. 끝이거나 없으면 null(옮길 것 없음) */
  function reorder(regions, id, dir) {
    const list = arr(regions);
    const i = list.indexOf(id);
    const j = i + (dir < 0 ? -1 : 1);
    if (i < 0 || j < 0 || j >= list.length) return null;
    const next = [...list];
    [next[i], next[j]] = [next[j], next[i]];
    return next;
  }

  // ---- 오류 안내 ----
  /** 영역 id → 사람이 읽는 자리. model = padBoardModel.read 결과. 같은 카드 안이면 '줄 n', 다른 카드면 '<카드 이름> n째 줄', 카드 밖이면 '카드 밖 영역' */
  function whereOf(model, titleOf) {
    return (id, here) => {
      const cardId = model?.owner.get(id);
      const card = cardId && model.cards.find((c) => c.id === cardId);
      if (!card) return { label: "카드 밖 영역", same: false, card: null };
      const n = card.regions.indexOf(id) + 1;
      const same = card.id === here;
      return { label: same ? `줄 ${n}` : `${titleOf(card)}(${card.id}) ${n}번째 줄`, same, card: card.id, n, title: `${titleOf(card)}(${card.id})` };
    };
  }
  const idsAfterColon = (msg) => String(msg).split(": ").slice(1).join(": ").split(",").map((s) => s.trim()).filter(Boolean);
  /** 줄 하나의 오류 결과(엔진 `{error, code, origin}`)를 쉬운 말 한 줄로. 안내할 것이 없으면 null.
   *  own = 이 줄의 영역 id, here = 이 줄이 든 카드 id, where(id, here) = whereOf 의 함수. 반환 {kind, text}.
   *  kind: syntax(문법) · cycle(순환) · duplicate(같은 이름 두 번) · ambiguous(모호한 이름) */
  function lineNote(result, own, here, where, sources = []) {
    if (!isObj(result) || typeof result.error !== "string" || !result.code) return null;
    const from = result.origin && result.origin !== own ? `${where(result.origin, here).label} 의 오류를 읽는 중 — ` : "";
    const labels = (ids) => [...new Set(ids.map((id) => where(id, here).label))].join(" · ");
    switch (result.code) {
      case "parse_error": {
        const why = result.error.replace(/\s+/g, " ").trim();
        return { kind: "syntax", text: `${from}문법 오류${why ? ` — ${why.length > NOTE_ERR ? `${why.slice(0, NOTE_ERR)}…` : why}` : ""}. 식을 고치거나 원문 보기(</>)로 확인하세요.` };
      }
      case "cycle": {
        const ids = idsAfterColon(result.error);
        const self = ids.length === 1 && ids[0] === own;
        return { kind: "cycle", text: self ? `${from}순환 참조 — 이 줄이 자기 자신의 이름을 읽습니다. 식에서 자기 이름을 빼세요.` : `${from}순환 참조 — ${labels(ids)} 이(가) 서로를 읽습니다. 한쪽 식에서 다른 줄의 이름을 빼 순환을 끊으세요.` };
      }
      case "duplicate_name": {
        const m = /이름 (.+?)이 중복됩니다: (.+)$/.exec(result.error);
        const name = m ? m[1] : "";
        const ids = m ? m[2].split(",").map((s) => s.trim()).filter(Boolean) : [];
        return { kind: "duplicate", text: `${from}이름 ${name || "하나"}을(를) ${ids.length ? `${labels(ids)} 에서 ` : ""}두 번 정의했습니다. 한 곳만 남기고 다른 줄은 이름을 바꾸세요.` };
      }
      case "incomplete_input": {
        // 이 줄이 읽는 선정기 결과가 '확인 필요' 라 값을 계산에 못 쓴다. sources = 그 선정기 카드들의 이름(`incompleteSources`)
        const by = sources.length ? `${sources.join(" · ")} 의 선정이 '확인 필요'(완전하지 않음)라서` : "읽는 값이 완전하지 않아서";
        return { kind: "incomplete", text: `${from}불완전한 값 — ${by} 계산에 쓸 수 없습니다. 그 선정기의 입력·조건을 채워 '확인 필요'를 풀거나, 이 값을 쓰지 마세요.` };
      }
      case "ambiguous_name": {
        const m = /이름 (.+?)이 모호합니다/.exec(result.error);
        return { kind: "ambiguous", text: `${from}이름 ${m ? m[1] : "하나"}이(가) 형제 단계 구역에 둘 이상 있어 어느 것인지 모릅니다. 하나만 두세요.` };
      }
      default:
        return null;
    }
  }

  /** 줄이 읽는 이름(`reads` — `actuator1.fs_LM` 이면 `actuator1`)이 가리키는 셀렉터 영역 가운데 결과가 불완전한 것의 카드 이름들(오류 안내용). rowOf(id) → 행 */
  function incompleteSources(reads, rowOf, where, here) {
    const out = [];
    for (const name of arr(reads)) {
      const id = String(name).split(".")[0];
      const row = rowOf(id);
      if (row?.view?.kind === "selector" && incompleteOf(row)) {
        const w = where(id, here);
        const label = w.same ? w.label : w.title ?? w.label;
        if (!out.includes(label)) out.push(label);
      }
    }
    return out;
  }

  // ---- 대입값 접힘 ----
  /** 대입값(show_steps)을 접었는가: 계산 카드 view.fold.steps === true. 기본은 펼침 — 줄마다 켠 대입값은 켠 대로 보인다 [AI 제안] */
  const stepsFolded = (view) => isObj(view?.fold) && view.fold.steps === true;
  function setStepsFolded(view, on) {
    const next = isObj(view) ? { ...view } : {};
    const fold = { ...(isObj(view?.fold) ? view.fold : {}) };
    if (on) fold.steps = true; else delete fold.steps;
    if (Object.keys(fold).length) next.fold = fold; else delete next.fold;
    return next;
  }
  /** 카드 줄 가운데 대입값을 켠 줄 수 */
  const stepsOn = (card, rowOf) => arr(card?.regions).filter((id) => rowOf(id)?.view?.show_steps).length;

  // ---- 글 끼우기 ----
  /** value 의 [start, end) 를 text 로 바꾼 새 글과 그 뒤 커서 자리. 범위가 없거나 벗어나면 끝에 붙인다 */
  function spliceText(value, start, end, text) {
    const v = String(value ?? "");
    const ok = Number.isInteger(start) && Number.isInteger(end) && start >= 0 && end >= start && end <= v.length;
    const [a, b] = ok ? [start, end] : [v.length, v.length];
    return { value: v.slice(0, a) + text + v.slice(b), caret: a + text.length };
  }

  // ---- DOM: 줄 옆 띠(.bd-vals) ----
  /** 줄 하나의 띠: 줄 번호(줄이 둘 이상일 때) · 값 칩들 · 오류 안내. 아무것도 없으면 null */
  function strip(document, { n = 0, handles = [], note = null, more = 0, open = false }) {
    if (!handles.length && !note && !n) return null;
    const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text !== undefined) e.textContent = text; return e; };
    const box = el("div", "bd-vals");
    if (n) { const ln = el("span", "bd-ln", String(n)); ln.setAttribute("aria-hidden", "true"); box.append(ln); }
    for (const h of handles) {
      const b = el("button", h.incomplete ? "bd-handle incomplete" : "bd-handle", h.label === h.text ? h.text : `${h.label}`);
      b.type = "button";
      b.dataset.ref = h.text;
      b.title = `${h.text}${h.unit ? ` (${h.unit})` : ""} — 끌어서 계산 줄·입력 칸에 놓기 (누르면 마지막으로 고른 칸에 넣기)${h.incomplete ? `\n흐린 값: ${h.incomplete}. 산술식에 쓰면 '완전하지 않은 값은 계산에 쓸 수 없습니다' 오류가 납니다.` : ""}`;
      b.setAttribute("aria-label", `값 ${h.text}${h.incomplete ? " (확인 필요 — 불완전한 값)" : ""} — 끌어서 놓기, 누르면 마지막으로 고른 칸에 넣기`);
      box.append(b);
    }
    if (more > 0 || open) { // '+n' 은 누르면 나머지 칩을 펼친다(펼친 뒤에는 '접기') — 화면 상태, 저장 안 함
      const m = el("button", "bd-more", open ? "접기" : `+${more}`);
      m.type = "button";
      m.title = open ? "값 칩을 처음 몇 개만 보이기" : `값 칩 ${more}개 더 보이기`;
      m.setAttribute("aria-expanded", String(open));
      box.append(m);
    }
    if (note) { const t = el("span", `bd-note ${note.kind}`, note.text); t.setAttribute("role", "note"); box.append(t); }
    return box;
  }

  const api = { MAX_HANDLES, keyPath, refOf, refLatex, handlesOf, incompleteOf, incompleteSources, reorder, whereOf, lineNote, stepsFolded, setStepsFolded, stepsOn, spliceText, strip };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padBoardCalc = api;
})(typeof window !== "undefined" ? window : globalThis);
