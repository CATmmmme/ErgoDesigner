// BOM 비교 모의 — 화면 시험용으로 `bom_compare_*` 명령만 같은 모양으로 흉내 낸다. 규칙(머리글 찾기·짝짓기·엑셀)은 Rust(drawbom-core)가 진짜고
// 여기는 탭 구분 글 → 품목 → 비교 줄의 가장 단순한 꼴만 만든다. 진짜와의 일치는 Rust 시험(원본 기대값 이식)과 윈도 실기 시험이 본다.
(() => {
  const H = window.__mock.handlers;
  const FIELDS = [["rev", "Rev"], ["name", "Part Name"], ["desc", "Description"], ["asset", "분류"], ["material", "재질/후처리"], ["qty", "소요량"], ["unit", "단위"], ["maker", "메이커"], ["remark", "비고"]];
  const FILTERS = ["전체", "차이만", "추가", "삭제", "변경"];
  window.__clip = window.__clip ?? null;      // 시험이 클립보드 글을 넣는다
  window.__exports = [];                       // 내보내기 호출 기록
  H.bom_compare_meta = () => ({ filters: FILTERS, columns: ["상태", "A순서", "B순서", "P/N", "Rev", "Part Name", "규격", "소요량", "바뀐 항목"], fields: FIELDS });
  H.bom_compare_clipboard = () => (window.__clip && window.__clip.trim() ? window.__clip : null);
  H.bom_compare_parse = ({ text }) => {
    if (text === "열이름파일오류") throw "ERP 열 이름 파일을 읽지 못했습니다: C:\\가짜\\bomcheck\\ERP열.json — JSON 이 아닙니다";
    const lines = text.split(/\r?\n/).map((l) => l.split("\t"));
    const header = { 품번: "", 품명: "", 규격: "", 날짜: "" };
    const items = []; const warnings = []; let notes = ""; let cols = null;
    lines.forEach((c, n) => {
      if (c[0] in header && c.length > 1 && !cols) { header[c[0]] = c[1]; return; }
      if (c.includes("P/N")) { cols = c; return; }
      if (c[0] === "비고") { notes = c[1] || ""; return; }
      if (c[0] === "경고시험") { warnings.push("시험용 경고 — 머리글보다 칸이 많은 줄이 있습니다"); return; }
      if (!cols || c.length < 3) return;
      const get = (k) => (c[cols.indexOf(k)] || "").trim();
      const pn = get("P/N"); if (!pn) return;
      items.push({ seq: get("No"), pn, base: pn, rev: get("Rev"), name: get("Part Name"), desc: get("Description"), asset: "", material: "", qty: get("소요량"), unit: get("단위"), maker: "", remark: "", row: n + 1 });
    });
    const parsed = { header, items, fields: ["rev", "name", "desc", "qty", "unit"], notes, warnings, source_items: [], swallowed_rows: [] };
    return { info: `${items.length}품목 읽음${warnings.length ? `  [경고 ${warnings.length}건]` : ""}`, error: warnings.join("\n"), parsed };
  };
  H.bom_compare_compare = ({ a, b }) => {
    const rows = [];
    const am = new Map(a.items.map((i) => [i.base, i])), bm = new Map(b.items.map((i) => [i.base, i]));
    const pairs = (x, y) => FIELDS.map(([k]) => ({ key: k, a: x ? x[k] ?? "" : null, b: y ? y[k] ?? "" : null }));
    for (const bi of b.items) {
      const ai = am.get(bi.base);
      const changed = ai ? FIELDS.filter(([k]) => (ai[k] || "") !== (bi[k] || "")).map(([k]) => k) : [];
      rows.push({ status: !ai ? "추가" : changed.length ? "변경" : "동일", base: bi.base, changed, fields: pairs(ai, bi), a_seq: ai?.seq ?? null, b_seq: bi.seq, a_row: ai?.row ?? null, b_row: bi.row, a: ai ?? null, b: bi });
    }
    for (const ai of a.items) if (!bm.has(ai.base)) rows.push({ status: "삭제", base: ai.base, changed: [], fields: pairs(ai, null), a_seq: ai.seq, b_seq: null, a_row: ai.row, b_row: null, a: ai, b: null });
    const n = (s) => rows.filter((r) => r.status === s).length;
    const hd = ["품번", "품명", "규격"].filter((k) => (a.header[k] || "").trim() !== (b.header[k] || "").trim()).map((k) => ({ key: k, a: a.header[k], b: b.header[k] }));
    const summary = { added: n("추가"), removed: n("삭제"), changed: n("변경"), same: n("동일"), header_diff: hd, notes_diff: a.notes !== b.notes ? [a.notes, b.notes] : null, warnings: [...a.warnings.map((w) => "A: " + w), ...b.warnings.map((w) => "B: " + w)] };
    const text = [`추가 ${summary.added}`, `삭제 ${summary.removed}`, `변경 ${summary.changed}`, `동일 ${summary.same}`].join(" · ") + (hd.length ? "  |  머리정보 차이: " + hd.map((d) => d.key).join(", ") : "") + (summary.notes_diff ? "  |  꼬리 비고 다름" : "");
    return { summary: text, warn: summary.warnings.length ? `경고 ${summary.warnings.length}건 — ` + summary.warnings.join(" / ") : "", result: { rows, summary } };
  };
  H.bom_compare_view = ({ result, filter }) => {
    const color = { 추가: "추가", 삭제: "삭제", 변경: "변경", 동일: "흐림" };
    const rows = [];
    result.rows.forEach((r, i) => {
      if (filter === "차이만" && r.status === "동일") return;
      if (["추가", "삭제", "변경"].includes(filter) && r.status !== filter) return;
      const f = (k) => r.fields.find((x) => x.key === k) || { a: "", b: "" };
      const disp = (k) => (r.changed.includes(k) ? `${f(k).a || "-"} → ${f(k).b || "-"}` : f(k).b || f(k).a || "-");
      const spec = r.changed.includes("desc") ? `${f("desc").a || "-"} → ${f("desc").b || "-"}` : f("desc").b || f("desc").a || "";   // 규격 칸(1.46.0) — 소요량·Rev 와 달리 비면 빈칸
      rows.push({ i, values: [r.status, r.a_seq || "", r.b_seq || "", r.base, disp("rev"), f("name").b || f("name").a || "", spec, disp("qty"), r.changed.map((k) => FIELDS.find((x) => x[0] === k)[1]).join(", ")], color: color[r.status] });
    });
    return { rows };
  };
  H.bom_compare_export = ({ a, b, result, path }) => {
    if (String(path).includes("읽기전용")) throw "파일을 쓸 수 없습니다: " + path;
    window.__exports.push({ path, a: a.items.length, b: b.items.length, rows: result.rows.length });
    return path;
  };
})();
