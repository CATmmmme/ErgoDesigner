// BOM 검사 모의 — 화면 시험용으로 `bom_check_*` 명령만 같은 모양으로 흉내 낸다. 규칙(도면 글자 읽기·지시선 해석·판정표·ERP 읽기·엑셀)은 Rust(drawbom-core)가 진짜고
// 여기는 ERP 줄 ↔ 도면 파일 이름에서 정한 수량의 가장 단순한 판정만 만든다. 진짜와의 일치는 Rust 시험(원본 기대값 이식)과 윈도 실기 시험이 본다.
(() => {
  const H = window.__mock.handlers;
  const VERDICTS = ["맞음", "수량 다름", "도면에 없음", "ERP 에 없음", "수량 읽기 실패", "경고", "비교 안 함"];
  const OK = ["맞음", "비교 안 함"];
  window.__clip = window.__clip ?? null;
  window.__checks = [];        // 검사·내보내기 호출 기록
  window.__rules_warning = ""; // 시험이 넣는다 — 규칙 파일을 못 읽어 기본 규칙을 썼다는 글
  window.__check_delay = 0;    // 검사 지연(ms) — 입력이 바뀐 때 버리는 흐름 시험
  H.bom_check_meta = () => ({ filters: ["전체", "걸림만", ...VERDICTS], help_title: "BOM 검사 사용법", help: "1. 먼저 도면에 '검사영역' 레이어로 닫힌 사각형(폴리선)을 그립니다.\n2. [DWG 고르기]로 도면을 고릅니다.\n3. [BOM 붙여넣기] 또는 [엑셀 고르기].\n4. [검사]를 누릅니다.\n5. 거르기 칸.\n6. [규칙 폴더 열기]." });
  H.bom_check_paste = () => {
    if (!window.__clip) return null;
    if (window.__clip.includes("실패시험")) throw "BOM 머리글(P/N)을 찾지 못했습니다";
    const lines = window.__clip.split(/\r?\n/).map((l) => l.split("\t"));
    const head = lines.findIndex((c) => c.includes("P/N")); const cols = lines[head];
    const erp = lines.slice(head + 1).filter((c) => c[cols.indexOf("P/N")]).map((c, i) => ({ no: i + 1, pn: c[cols.indexOf("P/N")], name: c[cols.indexOf("Part Name")] || "", spec: c[cols.indexOf("규격")] || "", kind: "", material: "", qty: Number(c[cols.indexOf("소요량")]), unit: "EA", row: head + i + 2 }));
    const info = window.__clip.includes("경고시험") ? { "경고": ["시험용 경고 — 머리글보다 칸이 많은 줄이 있습니다"] } : {};
    return { erp, info, source: "붙여넣기 BOM" };
  };
  H.bom_check_read_excel = ({ path }) => {
    if (path.includes("망가진")) throw "엑셀을 읽지 못했습니다: " + path;
    return { erp: [{ no: 1, pn: "EXL-001", name: "엑셀 품목", spec: "", kind: "", material: "", qty: 2, unit: "EA", row: 2 }], info: {}, source: path };
  };
  H.bom_check_drop_kinds = ({ paths }) => paths.map((p) => { const e = (p.match(/\.([^.\\/]+)$/) || [])[1]?.toLowerCase(); return e === "dwg" || e === "dxf" ? "drawing" : e === "xls" || e === "xlsx" ? "erp" : null; });
  const rowsOf = (res) => (res ? res.rows : []);
  H.bom_check_view = ({ drawing, source, erpCount, result, filter }) => {
    const rows = rowsOf(result).map((r, i) => ({ r, i })).filter(({ r }) => filter === "전체" || (filter === "걸림만" ? r.bad : r.verdict === filter));
    const counts = result ? VERDICTS.map((v) => `${v} ${rowsOf(result).filter((r) => r.verdict === v).length}`).join(" · ") : "";
    return { input: `${drawing} · ${source} · ERP ${erpCount}품목`, rows: rows.map(({ r, i }) => ({ i, values: [r.verdict, r.pn, r.name, r.spec, r.erp == null ? "" : String(r.erp.toFixed ? r.erp.toFixed(1) : r.erp), r.drw == null ? "" : String(r.drw), r.note], bad: r.bad })), summary: result ? `${result.status} · ${counts}` : "" };
  };
  H.bom_check_run = async ({ drawing, erp, info }) => {
    window.__checks.push({ kind: "run", drawing, erp: erp.length });
    if (window.__check_delay) await new Promise((r) => setTimeout(r, window.__check_delay));
    if (drawing.includes("망가진")) throw "도면을 읽지 못했습니다: " + drawing;
    const rows = erp.map((e, i) => {
      const drw = i === 0 ? e.qty : i === 1 ? e.qty - 2 : i === 2 ? null : e.qty;
      const verdict = drw == null ? "도면에 없음" : drw === e.qty ? "맞음" : "수량 다름";
      return { no: e.no, pn: e.pn, name: e.name, spec: e.spec, erp: e.qty, drw, verdict, note: verdict === "맞음" ? "" : "시험 비고", bad: !OK.includes(verdict) };
    });
    rows.push({ no: null, pn: "ZZZ-999", name: "", spec: "", erp: null, drw: 1, verdict: "ERP 에 없음", note: "도면에만 있는 품번", bad: true });
    const result = { dwg: drawing, erp, info, areas: 1, status: "검사함", warnings: [], callouts: [], rules: {}, rows };
    const warning = window.__rules_warning;
    return { result, warning, status: warning || `검사함 · ${VERDICTS.map((v) => `${v} ${rows.filter((r) => r.verdict === v).length}`).join(" · ")}` };
  };
  H.bom_check_export = ({ result, path, source }) => {
    if (String(path).includes("읽기전용")) throw "파일을 쓸 수 없습니다: " + path;
    window.__checks.push({ kind: "export", path, source, rows: result.rows.length });
    return path;
  };
  H.bom_check_default_name = ({ drawing }) => { const m = drawing.replace(/\\/g, "/").split("/").pop().replace(/\.[^.]*$/, ""); return m ? `BOM검사_${m}.xlsx` : "BOM검사.xlsx"; };
  H.bom_check_rules_folder = () => "/work/rules";
})();
