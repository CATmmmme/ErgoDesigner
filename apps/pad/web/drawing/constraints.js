// 구속 UI 모델(순수 JS, 화면 없음): 고른 것 → 쓸 수 있는 구속 종류, 구속 추가·삭제, 풀이 보고 → 한국어 안내.
// 구속 JSON 모양과 풀이는 Rust `pad-core regions/drawing/solve.rs` 가 맡는다(여기서는 만들고 보여주기만).
// 참조: 선·원·호·치수는 도형 id("S1"), 점·숫자 슬롯은 "S1.p2"·"S3.c"·"S3.r".

/** 구속 종류: 고른 항목 유형 목록(순서 무관, `|` 는 택일)과 이름. */
export const KINDS = {
  coincident: { label: '일치', needs: ['point', 'point'] },
  fix: { label: '고정', needs: ['point'] },
  horizontal: { label: '수평', needs: ['line'], alt: ['point', 'point'] },
  vertical: { label: '수직', needs: ['line'], alt: ['point', 'point'] },
  parallel: { label: '평행', needs: ['line', 'line'] },
  perpendicular: { label: '직교', needs: ['line', 'line'] },
  equal: { label: '같은 길이', needs: ['line', 'line'] },
  radius: { label: '반지름', needs: ['round'], value: true },
};

const asType = (t) => (t === 'circle' || t === 'arc' ? 'round' : t === 'dim' ? 'line' : t);
const key = (types) => types.map(asType).sort().join(',');

/** 고른 항목들({ref, type: point|line|circle|arc|dim})에 걸 수 있는 구속 종류 이름들. */
export function applicable(selection) {
  const k = key(selection.map((s) => s.type));
  return Object.entries(KINDS)
    .filter(([, d]) => key(d.needs) === k || (d.alt && key(d.alt) === k))
    .map(([name]) => name);
}

/** 새 구속 id: 쓰인 K<n> 의 최댓값 + 1 (지운 id 를 다시 쓰지 않으려면 호출 쪽이 지운 목록을 같이 넘긴다). */
export function nextId(constraints, retired = []) {
  const used = [...constraints.map((c) => c.id), ...retired];
  const max = used.map((id) => /^K(\d+)$/.exec(id ?? '')).filter(Boolean).reduce((m, r) => Math.max(m, +r[1]), 0);
  return `K${max + 1}`;
}

/** 구속을 더한 새 목록. 종류와 고른 항목이 안 맞거나 값이 필요한데 없으면 던진다. */
export function addConstraint(constraints, kind, selection, { value, at } = {}, retired = []) {
  if (!applicable(selection).includes(kind)) throw new Error(`'${kind}' 구속은 고른 항목에 걸 수 없습니다`);
  if (KINDS[kind].value && !(Number.isFinite(value) && value > 0)) throw new Error('값은 양수여야 합니다');
  const c = { id: nextId(constraints, retired), kind, of: selection.map((s) => s.ref) };
  if (KINDS[kind].value) c.value = value;
  if (kind === 'fix' && at) c.at = at;
  return [...constraints, c];
}

export function removeConstraint(constraints, id) {
  return constraints.filter((c) => c.id !== id);
}

/** 치수의 두 끝점을 도형 점에 붙이는 일치 구속 둘(치수 값은 구동 식 또는 참조로 따로). */
export function attachDimension(constraints, dimId, p1Ref, p2Ref, retired = []) {
  let list = constraints;
  for (const [end, ref] of [['p1', p1Ref], ['p2', p2Ref]]) {
    list = addConstraint(list, 'coincident', [{ ref: `${dimId}.${end}`, type: 'point' }, { ref, type: 'point' }], {}, retired);
  }
  return list;
}

const names = (v) => v.join(', ');

/** Rust `Report::to_json()` → 화면에 띄울 {level: ok|warn|error, text, partial}. */
export function diagnosisText(report) {
  const issues = (report.issues ?? []).length ? ` (건너뜀 ${report.issues.length}건)` : '';
  const partial = (report.exports ?? []).filter((e) => e.partial).map((e) => e.name);
  const base = {
    solved: ['ok', '완전 구속'],
    under: ['warn', `구속 부족: 자유도 ${report.dof}`],
    redundant: ['warn', `과잉 구속(겹침): ${names(report.involved ?? [])}`],
    conflict: ['error', `구속 충돌: ${names(report.involved ?? [])} — 마지막 해를 유지합니다`],
    no_convergence: ['error', '수렴하지 않음 — 마지막 해를 유지합니다'],
  }[report.status] ?? ['error', '알 수 없는 상태'];
  return { level: base[0], text: base[1] + issues, partial };
}

/** 풀이가 실패(충돌·미수렴)했는가: 이 때는 화면 좌표를 마지막 해로 두고 내보내기 값을 흐리게 보인다. */
export const failed = (report) => report.status === 'conflict' || report.status === 'no_convergence';
