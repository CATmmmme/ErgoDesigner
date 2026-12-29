// LM 가이드 계산 파일(R0762 7·8단계: 한 건 = 파일 하나, 그 PC 에만)의 화면 없는 논리: 자동 저장 순서 · 비교 줄. 파일은 Rust 명령 lmcalc_*. 고전 스크립트: window.padLmFiles.
(function (root) {
  const SAVE_DELAY_MS = 800;
  const UNNAMED = "이름 없는 계산";

  /** 파일이 없다는 답인가(Rust lmcalc.rs 의 글). */
  const isGone = (why) => String(why).includes("계산 파일이 없습니다");

  const fmt = (n, k = 0) => n.toLocaleString("ko-KR", { maximumFractionDigits: k, minimumFractionDigits: 0 });
  const fmtS = (n) => fmt(n, n < 20 ? 2 : n < 100 ? 1 : 0);
  const lifeShort = (c) => (c.life_h === null || c.life_h === undefined ? "–" : c.life_over_100k ? "10만 h 넘음" : `${fmt(c.life_h)} h`);

  /** 창구 답 → 파일에 함께 적는 요약(목록에 보일 것). */
  const summaryOf = (out) => ({ model: out?.focus?.model ?? "", verdict: out?.focus?.verdict?.text ?? "", order: out?.order?.text ?? "", complete: out?.order?.complete === true });

  /**
   * 계산 한 건의 저장. write({id,name,data,baseRev}) → {id,rev}. 바뀐 뒤 SAVE_DELAY_MS 에 한 번, 쓰기는 한 번에 하나(새 파일의 id 를 받은 뒤 다음 쓰기).
   * draft: 입력 JSON 에 안 남는 미완성 칸(logic.toDraft) — data.draft 로 함께 적는다. freeName(base) → 겹치지 않는 이름: 이름을 안 고친 새 계산의 첫 저장 이름.
   * blankInput 그대로이고 이름도 안 고친 새 계산은 파일을 만들지 않는다. "changed:" 오류(다른 곳에서 바뀜)면 더 쓰지 않고 status "conflict".
   * status: "clean"|"pending"|"saving"|"saved"|"error"|"conflict".
   */
  function createEntry({ write, blankInput, record = null, input, draft = undefined, name = "새 계산", freeName = null, summary = null, delay = SAVE_DELAY_MS, timers = root, onStatus = () => {} }) {
    const blankText = JSON.stringify(blankInput);
    // version·saved: 내용(입력·이름·draft)의 판. refresh: 내용은 그대로이고 파일의 요약만 지금 답과 다르다.
    let version = 0, saved = 0, refresh = false, timer = null, writing = null, dead = false, named = false;
    // summaryFor: e.summary 가 답인 입력. stored: 파일에 적힌 요약(글). 답을 못 받은 입력을 쓸 때는 요약을 비운다.
    let summaryFor = record || summary ? JSON.stringify(input) : null;
    let stored = JSON.stringify(record?.data?.summary ?? null);
    const e = {
      id: record?.id ?? null, rev: record?.rev ?? null, name: record?.name ?? name, input, draft, summary: record?.data?.summary ?? summary,
      status: record ? "saved" : "clean", error: "",
      get dirty() { return version > saved; },
      /** 내용이 바뀐 횟수(끝내기 경고 뒤 더 고쳤는지 본다). */
      get version() { return version; },
      /** 계산 파일이 없어진 충돌인가(다시 읽을 것이 없다). */
      get missing() { return e.status === "conflict" && isGone(e.error); },
      /** 지금 입력의 답인 요약, 아니면 null. */
      get current() { return summaryFor === JSON.stringify(e.input) ? e.summary : null; },
      /** 고친 뒤 지금 입력의 답을 아직 못 받았다(떠나기 전에 한 번 더 셈해 요약을 맞춘다). */
      get summaryStale() { return version > 0 && summaryFor !== JSON.stringify(e.input); },
      edit(change) {
        const { input: next = e.input, name: nextName = e.name } = change;
        const nextDraft = "draft" in change ? change.draft : e.draft;
        if (nextName === e.name && JSON.stringify(next) === JSON.stringify(e.input) && JSON.stringify(nextDraft) === JSON.stringify(e.draft)) return;
        if (nextName !== e.name) named = true;
        e.draft = nextDraft;
        e.input = next;
        e.name = nextName;
        version += 1;
        schedule();
      },
      /** 창구 답이 왔다. 지금 입력의 답이면 요약을 바꾸고, 파일에 적힌 것과 다르면 다시 쓴다(연 파일은 요약만 고쳐진다). 손대지 않은 새 계산은 파일을 만들지 않는다. */
      result(forInput, next) {
        if (JSON.stringify(forInput) !== JSON.stringify(e.input)) return;
        summaryFor = JSON.stringify(forInput);
        e.summary = next;
        if (JSON.stringify(next) !== stored && (version > 0 || e.id !== null)) {
          refresh = true;
          schedule();
        }
      },
      /** 파일이 다른 곳에서 바뀐 것을 알았다: 더 쓰지 않고 '다시 읽기 / 사본으로 저장' 을 묻게 한다. */
      conflict(why) {
        timers.clearTimeout(timer);
        e.error = why;
        set("conflict");
      },
      /** 아직 파일이 없고 이름을 안 고쳤으면 저장해 둔 계산과 겹치지 않는 이름으로. */
      async suggest() {
        if (!freeName) return;
        const free = await freeName(name);
        if (e.id !== null || named || e.name === free) return;
        e.name = free;
        onStatus(e);
      },
      /** 남은 것을 지금 쓴다. force 는 손대지 않은 것도 파일로. 참 = 잃을 것이 없다(요약만 고쳐 쓰다 못 한 것은 잃는 것이 아니다 — '저장 실패' 로 치지 않고 다음 답·저장 때 함께 간다). */
      async flush({ force = false, now = false } = {}) {
        timers.clearTimeout(timer);
        while (writing) await writing;
        if (dead) return true;
        if (e.status === "conflict") return false;
        if (!force && version === saved && !refresh) return true;
        if (!force && e.id === null && !named && JSON.stringify(e.input) === blankText) { saved = version; refresh = false; set("clean"); return true; }
        const at = version;
        const summaryOnly = !force && version === saved;
        refresh = false;
        const data = { version: 1, input: e.input, summary: e.current ?? summaryOf(null), ...(e.draft ? { draft: e.draft } : {}) };
        set("saving");
        writing = (async () => {
          if (e.id === null && !named && !now) await e.suggest(); // now: 화면이 사라지는 중 — 기다리지 않고 쓴다
          return write({ id: e.id, name: e.name.trim() || UNNAMED, data, baseRev: e.rev });
        })().then(
          (r) => {
            e.id = r.id; e.rev = r.rev; saved = at; stored = JSON.stringify(data.summary); e.error = "";
            if (e.current && JSON.stringify(e.current) === stored) refresh = false;
            set(version === saved && !refresh ? "saved" : "pending");
            return true;
          },
          (err) => {
            if (summaryOnly) { set(version === saved ? "saved" : "pending"); return true; }
            e.error = String(err?.message || err);
            set(/(^|\s)changed:/.test(e.error) ? "conflict" : "error");
            return false;
          },
        ).finally(() => { writing = null; });
        const ok = await writing;
        return ok && (version > saved || refresh) ? e.flush() : ok;
      },
      /** 충돌 뒤 "사본으로 저장": 원본은 두고 새 파일로. 파일이 없어진 것이면 suffix "" 로 지금 이름 그대로 새로 저장한다. */
      saveCopy(suffix = " 사본") {
        e.id = null;
        e.rev = null;
        e.name = `${e.name}${suffix}`;
        named = true;
        set("pending");
        return e.flush({ force: true });
      },
      /** 버린다(지우기·다시 읽기): 더 쓰지 않는다. 쓰는 중이면 끝난 뒤 풀린다. */
      async discard() {
        dead = true;
        timers.clearTimeout(timer);
        while (writing) await writing;
      },
    };
    function set(status) { e.status = status; onStatus(e); }
    function schedule() {
      if (dead) return;
      timers.clearTimeout(timer);
      if (e.status !== "conflict") {
        timer = timers.setTimeout(() => e.flush(), delay);
        if (!writing) set("pending");
      }
    }
    return e;
  }

  // ---- 비교 ----
  const KEYS = {
    layout: "배치", rails: "레일 수", blocks_per_rail: "레일당 블록", rail_span_mm: "레일 간격 (mm)", block_span_mm: "블록 간격 (mm)",
    posture: "장착 자세", kind: "종류", angle_deg: "각도 (°)",
    motion: "운전", stroke_mm: "행정 (mm)", speed_m_s: "속도 (m/s)", accel_time_s: "가속 시간 (s)", decel_time_s: "감속 시간 (s)",
    usage: "왕복", cycles_per_hour: "회/시간", cycles_per_day: "회/일",
    masses: "질량", forces: "외력", name: "이름", mass_kg: "무게 (kg)", size_mm: "크기 (mm)", material: "재질", density_kg_m3: "밀도 (kg/m³)",
    fx_N: "Fx (N)", fy_N: "Fy (N)", fz_N: "Fz (N)", x_mm: "x (mm)", y_mm: "y (mm)", z_mm: "z (mm)", carried: "실리는 때", phase: "작용 구간",
    drive: "구동 위치", space: "치수 제한", max_height_mm: "높이 이하 (mm)", max_block_width_mm: "블록 폭 이하 (mm)", max_rail_width_mm: "레일 폭 이하 (mm)",
    series_priority: "계열 우선순위", machine: "기계 종류", criteria: "판정 기준", fS_min: "안전계수 하한", fS_reason: "낮추는 사유", life_h: "수명 기준 (h)",
    fW: "하중계수 fW", vibration_or_impact: "진동·충격", rail: "레일", end_margin_mm: "끝 여유 (mm)", length_mm: "길이 지정 (mm)", tapped: "탭 타입",
    selected: "고른 형번", model: "형번", series: "계열", preload: "예압", preload_reason: "예압 사유", accuracy: "정도", accuracy_reason: "정도 사유",
  };

  /** 입력 JSON → [경로 글, 값 글] 줄. words: 코드값 → 화면 글. */
  function flatten(value, path, words, into) {
    if (Array.isArray(value) && value.some((v) => v && typeof v === "object")) value.forEach((v, i) => flatten(v, [...path.slice(0, -1), `${path.at(-1)} ${i + 1}`], words, into));
    else if (value && typeof value === "object" && !Array.isArray(value)) for (const [k, v] of Object.entries(value)) flatten(v, [...path, KEYS[k] || k], words, into);
    else {
      const text = Array.isArray(value) ? value.join(" · ") : value === true ? "예" : words[value] ?? String(value);
      into.set(path.join(" · "), text);
    }
    return into;
  }

  /** 다른 입력만 [{label, a, b}]. 한쪽에 없으면 "–". */
  function diffInputs(a, b, words = {}) {
    const x = flatten(a, [], words, new Map());
    const y = flatten(b, [], words, new Map());
    return [...new Set([...x.keys(), ...y.keys()])].filter((k) => x.get(k) !== y.get(k)).map((label) => ({ label, a: x.get(label) ?? "–", b: y.get(label) ?? "–" }));
  }

  function peakLoad(rows) {
    let top = null;
    for (const r of rows || []) {
      for (const [key, name] of [["radial_N", "레이디얼"], ["reverse_radial_N", "역레이디얼"], ["transverse_N", "횡"]]) {
        if (Number.isFinite(r[key]) && (!top || r[key] > top.v)) top = { v: r[key], at: `${r.block} ${r.phase_label} ${name}` };
      }
    }
    return top ? `${fmt(top.v, 1)} N (${top.at})` : "–";
  }
  const gradeText = (g) => (g?.chosen ? `${g.chosen}${g.chosen_source === "user" ? " 확정" : " (추천값)"}` : "–");

  /** 창구 답 하나의 결과 칸. */
  function resultCells(out) {
    const v = out?.focus?.verdict;
    const need = out?.report?.summary?.required_life_h;
    const life = out?.report?.summary?.conditions?.find((c) => c.label === "수명 기준")?.value ?? (need ? `${fmt(need)} h 이상` : "–");
    return [
      ["형번", out?.focus?.model ?? "–"],
      ["판정", !v ? "–" : v.ok === true ? "합격" : v.ok === false ? "불합격" : "판정 안 함"],
      ["까닭", v?.reasons?.join(" / ") || "–"],
      ["수명 기준", life],
      ["정적안전계수", v && v.fS !== null ? fmtS(v.fS) : "–"],
      ["수명", v ? lifeShort(v) : "–"],
      ["예압", out?.focus ? gradeText(out.preload) : "–"],
      ["정도", out?.focus ? gradeText(out.accuracy) : "–"],
      ["레일 길이", out?.rail ? `${fmt(out.rail.length_mm, 12)} mm` : "–"],
      ["주문 형번", out?.order?.text ? `${out.order.text}${out.order.complete ? "" : " (미완성)"}` : "–"],
      ["가장 큰 블록 하중", peakLoad(out?.report?.load_table)],
      ["입력 오류", out?.errors?.length ? out.errors[0].message : "–"],
      ["계산 오류", out?.error?.message || "–"],
    ];
  }
  /** 두 답의 결과 줄 [{label, a, b}]. 입력 오류 줄은 있을 때만. */
  function resultRows(a, b) {
    const y = resultCells(b);
    return resultCells(a).map(([label, x], i) => ({ label, a: x, b: y[i][1] })).filter((r) => !r.label.endsWith(" 오류") || r.a !== "–" || r.b !== "–");
  }

  const api = { SAVE_DELAY_MS, UNNAMED, isGone, fmt, fmtS, lifeShort, summaryOf, createEntry, diffInputs, resultRows };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padLmFiles = api;
})(typeof window !== "undefined" ? window : globalThis);
