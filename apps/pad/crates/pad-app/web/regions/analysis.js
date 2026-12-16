// 해석 영역(옛 문서 호환, 2026-11-25 사용자 '솔버는 전부 빼'로 해석 기능을 걷었다): 실행·입력 칸·새로 만들기 없이, 문서에 저장돼 있던 결과 요약을 읽기 전용으로만 보인다.
// 파일의 `kind`·`engine`·`model`·`options`·`result`·`pins` 는 Rust 가 그대로 쥐고 다시 저장해도 지우지 않는다(pad-core regions/analysis.rs). 이 화면은 spec 을 읽기만 한다 — 고치는 op 를 보내지 않는다.
// 결과 요약 이름표(NAMES)는 걷기 전 해석 보조(ErgoSolver 저장소 docs/sidecar.md '결과', 틀 넓히기)의 결과 키 이름 그대로다 — 저장된 옛 결과를 읽는 데만 쓴다.
(function (root) {
  "use strict";
  const LABELS = { beam: "보", plate: "판", pipe: "원관", closed_hertz: "닫힌 식: 헤르츠 점접촉", closed_cantilever: "닫힌 식: 외팔보", closed_lame: "닫힌 식: 두꺼운 원통 (Lamé)", cfd: "유동", system: "회로", frame: "프레임", thermal: "열" };
  const isObj = (x) => x && typeof x === "object" && !Array.isArray(x);
  const num = (x) => (typeof x === "number" && Number.isFinite(x) ? Number(x.toPrecision(5)).toString() : String(x));
  // 결과 요약 줄: [[이름, 값 글]]. 값은 보조 result(ErgoSolver 저장소 docs/sidecar.md '결과')의 summary·observables·mesh.
  // 새 틀의 결과 키 이름(보조 계약 '틀 넓히기'). 보·판·원관의 관측값 키(uz_mean_mm 등)는 키 그대로 보인다.
  const NAMES = {
    max_displacement_mm: "최대 변위", max_von_mises_MPa: "최대 von Mises 응력",
    contact_radius_mm: "접촉 반경 a", max_pressure_MPa: "최대 접촉 압력 p0", approach_mm: "접근량 δ", effective_modulus_MPa: "등가 탄성계수 E*",
    tip_deflection_mm: "끝 처짐", bending_deflection_mm: "굽힘 처짐", shear_deflection_mm: "전단 처짐", shear_coefficient: "전단 보정계수 κ",
    inner_hoop_stress_MPa: "안쪽 원주 응력", inner_radial_displacement_mm: "안쪽 반경 변위", outer_hoop_stress_MPa: "바깥쪽 원주 응력",
    pressure_drop_Pa: "압력 강하 · 완전발달 × 관 길이 (계산)", reference_pressure_drop_Pa: "압력 강하 · 완전발달 × 관 길이 (해석해)", reynolds: "레이놀즈 수", profile_max_err_over_U: "속도 분포 최대 오차 / U",
    final_time_s: "끝 시각", samples: "표본 수",
  };
  const unitOf = (k) => (/_mm$/.test(k) ? "mm" : /_MPa$/.test(k) ? "MPa" : /_Pa$/.test(k) ? "Pa" : /_s$/.test(k) ? "s" : "");
  function summarize(result) {
    const data = isObj(result) && isObj(result.data) ? result.data : null;
    if (!data) return [];
    const rows = [];
    const add = (name, v, unit = "") => { if (v !== undefined && v !== null) rows.push([name, `${num(v)}${unit ? ` ${unit}` : ""}`]); };
    const sum = isObj(data.summary) ? data.summary : {};
    for (const [k, v] of Object.entries(sum)) add(NAMES[k] ?? k, v, unitOf(k));
    for (const [k, v] of Object.entries(isObj(data.observables) ? data.observables : {})) add(NAMES[k] ?? k, v, unitOf(k));
    // 회로 틀: 모델 변수의 마지막 값(이름·단위는 Hopsan 결과 CSV 그대로).
    for (const v of Array.isArray(data.variables) ? data.variables : []) if (isObj(v) && typeof v.name === "string") add(v.name, v.final, typeof v.unit === "string" ? v.unit : "");
    if (isObj(data.mesh)) rows.push(["메시", `${data.mesh.element ?? "?"} · 절점 ${data.mesh.nodes ?? "?"} · 요소 ${data.mesh.elements ?? "?"}`]);
    return rows;
  }
  const notesOf = (result) => (Array.isArray(result?.data?.notes) ? result.data.notes.filter((n) => typeof n === "string") : []);

  const el = (doc, tag, text) => {
    const node = doc.createElement(tag);
    if (text !== undefined) node.textContent = text;
    return node;
  };
  const labelOf = (kind) => LABELS[kind] ?? (typeof kind === "string" ? kind : "");
  function resultBox(doc, spec) {
    const box = el(doc, "div");
    box.className = "analysis-result";
    box.setAttribute("role", "group");
    box.setAttribute("aria-label", "해석 결과");
    const rows = summarize(spec?.result);
    if (!rows.length) box.append(el(doc, "div", "저장된 해석 결과 없음"));
    for (const [name, value] of rows) box.append(el(doc, "div", `${name}: ${value}`));
    for (const n of notesOf(spec?.result)) box.append(el(doc, "div", n));
    return box;
  }
  const def = {
    label: "해석",
    // 고치는 단추가 없고 ＋ 메뉴에도 없다(만드는 길이 없다).
    tools: () => [],
    draw(row) {
      row.mode = "keep";
      const doc = row.body.ownerDocument || root.document;
      const band = el(doc, "p", `해석 기능은 뺐습니다(2026-11-25) — 저장돼 있던 ${labelOf(row.view.spec?.kind)} 해석 결과만 읽기 전용으로 보입니다`);
      band.className = "static analysis-removed";
      band.setAttribute("role", "note");
      row.body.append(band, resultBox(doc, row.view.spec));
    },
    // 인쇄: 종류·저장된 결과 요약만.
    print(doc, region) {
      const box = el(doc, "div");
      box.className = "pregion analysis";
      box.append(el(doc, "div", `해석: ${labelOf(region.spec?.kind)}`), resultBox(doc, region.spec));
      return box;
    },
  };
  if (root.padKinds) root.padKinds.register("analysis", def);
  if (typeof module === "object" && module.exports) module.exports = { summarize, def };
})(typeof window !== "undefined" ? window : globalThis);
