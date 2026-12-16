// 바로가기 — 화면 쪽 순수 함수(글·배율·말풍선·색·줄이기·아이콘 요약). 원본: drawbom/ui/tabs/shortcuts.py 의 같은 이름 함수들(줄 번호는 주석).
// 규칙(저장 형식·편집·거르기·배치)은 Rust(drawbom-core)에 있고 여기는 그리는 데 필요한 글만 만든다. 값은 tests/web/shortcuts_check.mjs 가 원본 시험 값으로 맞춘다.

export const TITLE = "바로가기";
export const HINT = "버튼을 누르면 실행, 오른쪽 클릭은 메뉴, 휠 클릭은 색상 라벨. 버튼을 끌어 다른 버튼 앞·뒤나 카테고리 빈 곳에 놓으면 순서와 카테고리가 바뀝니다. "
  + "카테고리 제목도 끌어 순서를 바꿀 수 있습니다. 파일·폴더를 끌어놓으면 버튼이 생깁니다. 추가·카테고리 관리는 [편집].";
export const SEARCH_HINT = "이름·경로 검색";
export const SC_SCALE_DEFAULT = 1.0, SC_SCALE_MIN = 0.7, SC_SCALE_MAX = 1.8, SC_SCALE_STEP = 0.1;   // 원본 SC_SCALE_*
export const POLL_MS = 2000;      // 원본 POLL_SEC — 파일 바뀜 살피기
export const ICON_MAX = 400;      // 셸 아이콘 캐시 상한
export const ICON_GRID_MAX = 240; // 아이콘 고르기 격자 상한
export const LABEL_ALL = "라벨 전체";
export const MANAGE_TEXT = "태그 관리…";
export const KIND_HINTS = {
  folder: "예)  D:\\자료\\도면   또는   \\\\서버\\공유폴더",
  file: "예)  C:\\Program Files\\프로그램\\app.exe   또는   목록.xlsx   (작업 폴더를 비우면 그 파일이 있는 폴더)",
  url: "예)  intranet.example.com   (https:// 는 없어도 됩니다)",
  cmd: "예)  tool.exe --옵션   또는   python C:\\tool\\run.py",
};
const WHEEL_TIP = "휠 클릭: 색상 라벨 선택";

/** 파이썬 round — 반올림이 .5 일 때 짝수 쪽(원본 `round()`) */
function pyRound(x) {
  const f = Math.floor(x), d = x - f;
  if (d < 0.5) return f;
  if (d > 0.5) return f + 1;
  return f % 2 === 0 ? f : f + 1;
}

/** 저장값 → 버튼 글자 배율(0.7~1.8, 0.1 단위). 숫자가 아니면 1.0 (원본 clamp_sc_scale 86줄) */
export function clampScale(v) {
  let f;
  if (typeof v === "number") f = v;
  else if (typeof v === "string") {
    const t = v.trim();
    if (!t) return SC_SCALE_DEFAULT;
    f = /^[+-]?(\d+\.?\d*|\.\d+)([eE][+-]?\d+)?$/.test(t) ? Number(t) : NaN;
  } else return SC_SCALE_DEFAULT;
  if (!Number.isFinite(f)) return SC_SCALE_DEFAULT;
  f = Math.min(SC_SCALE_MAX, Math.max(SC_SCALE_MIN, f));
  return Math.round(pyRound(f / SC_SCALE_STEP) * SC_SCALE_STEP * 100) / 100;
}

/** 이름·경로가 넘치면 뒤를 "…" 로 줄인다(원본 elide_tail 109줄) — measure(글) → 폭 */
export function elideTail(text, maxW, measure) {
  const s = String(text ?? "");
  const first = s.split(/\r\n|\r|\n/)[0] ?? "";
  if (maxW <= 0 || (first === s && measure(s) <= maxW)) return s;
  const chars = [...first];
  let lo = 0, hi = chars.length;
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (measure(chars.slice(0, mid).join("") + "…") <= maxW) lo = mid; else hi = mid - 1;
  }
  return chars.slice(0, lo).join("") + "…";
}

/** 앞을 "…" 로 줄여 끝(파일 이름)이 보이게(원본 elide_head 124줄) */
export function elideHead(text, maxW, measure) {
  const chars = [...String(text ?? "")];
  const s = chars.join("");
  if (maxW <= 0 || measure(s) <= maxW) return s;
  let lo = 0, hi = chars.length;
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (measure("…" + chars.slice(chars.length - mid).join("")) <= maxW) lo = mid; else hi = mid - 1;
  }
  return lo ? "…" + chars.slice(chars.length - lo).join("") : "…";
}

/** 배지 바탕색에 잘 보이는 글자색(밝으면 검정, 어두우면 흰색) — 원본 contrast_text 141줄. [r,g,b,a] */
export function contrastText(hex) {
  const m = /^#?([0-9a-fA-F]{2})([0-9a-fA-F]{2})([0-9a-fA-F]{2})/.exec(String(hex ?? "").replace(/^#+/, "#"));
  if (!m) return [255, 255, 255, 255];
  const [r, g, b] = [1, 2, 3].map((i) => parseInt(m[i], 16));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b > 150 ? [20, 20, 20, 255] : [255, 255, 255, 255];
}

const KIND_NAME = { folder: "폴더 열기", file: "프로그램 / 파일", url: "웹주소", cmd: "명령어 / 배치" };
const kindName = (k) => KIND_NAME[k] ?? k ?? "";

const asText = (v) => (v === null || v === undefined ? "" : String(v));

/** 큰 버튼 말풍선(원본 tooltip_lines 169줄) — labelTip: 그 라벨의 설명(`labels_get` choice.tip, 없으면 null) */
export function tooltipLines(item, status, labelTip = null) {
  const out = [asText(item.name), "종류: " + kindName(item.kind), "대상: " + (item.target || "(비어 있음)")];
  if (item.label && labelTip) out.push(labelTip);
  if (item.args) out.push("인수: " + item.args);
  if (item.workdir) out.push("작업 폴더: " + item.workdir);
  if (item.note) out.push("메모: " + item.note);
  out.push(WHEEL_TIP);
  if (status && (status.state === "bad" || status.state === "warn")) out.push("상태: " + (status.text ?? ""));
  return out;
}

/** 작은 보기(아이콘·목록) 말풍선(원본 small_tooltip 150줄) */
export function smallTooltip(item, status, labelTip = null) {
  const out = [asText(item.name), item.target || "(대상 비어 있음)"];
  if (item.note) out.push("설명: " + item.note);
  if (item.label && labelTip) out.push(labelTip);
  out.push(WHEEL_TIP);
  if (status && (status.state === "bad" || status.state === "warn")) out.push("상태: " + (status.text ?? ""));
  return out;
}

/** 편집 창 아이콘 줄 글(원본 icon_summary 2319줄) — labelName(키) → 이름|null */
export function iconSummary(icon, labelName = () => null) {
  if (!icon || typeof icon !== "object") return "기본(셸 아이콘)";
  if (icon.kind === "badge") {
    const c = asText(icon.color);
    return `글자 배지 '${asText(icon.text)}' (${labelName(c) ?? c})`;
  }
  if (icon.kind === "file") {
    const path = asText(icon.path);
    const base = path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || "";
    const png = path.toLowerCase().endsWith(".png");
    return `파일 아이콘: ${base || "(사본)"}${png ? "" : " #" + (Number.isInteger(icon.index) ? icon.index : 0)}`;
  }
  return "기본(셸 아이콘)";
}

/** 항목의 아이콘 그림 — 우선순위: PNG 사본 > 색 배지 > 글자 배지 > 셸 아이콘 > 종류 그림(원본 _icon 847줄). 돌려주는 값은 그리는 종류만 알린다 */
export function iconPlan(item, shell, copyUrl) {
  const ic = item.icon && typeof item.icon === "object" ? item.icon : null;
  if (ic && ic.kind === "file" && ic.copy && copyUrl) return { type: "image", url: copyUrl };
  let badge = null;   // 원본 core.badge_of — 새 icon 배지 또는 옛 badge 필드
  if (ic && ic.kind === "badge") badge = { text: asText(ic.text).slice(0, 2), color: ic.color || null };
  else if (!(ic && ic.kind === "file") && asText(item.badge).trim()) badge = { text: [...asText(item.badge).trim()].slice(0, 2).join(""), color: null };
  if (badge && badge.color) return { type: "badge", ...badge };
  if (badge) return { type: "text", text: badge.text };
  if (shell) return { type: "image", url: shell };
  return { type: "kind", kind: item.kind || "folder" };
}

/** 같은 항목이 같은 상태 줄·아이콘을 쓰는 열쇠 — 종류·대상·작업 폴더(원본 status_key) */
export const statusKey = (it) => JSON.stringify([it.kind ?? "", it.target ?? "", it.workdir ?? ""]);

/** 시프트 클릭 범위 — 보이는 순서(keys)에서 anchor~cur(원본 `_select_range`) */
export function rangeKeys(order, anchor, cur) {
  const a = order.findIndex(([c, i]) => c === anchor[0] && i === anchor[1]);
  const b = order.findIndex(([c, i]) => c === cur[0] && i === cur[1]);
  if (a < 0 || b < 0) return [cur];
  return order.slice(Math.min(a, b), Math.max(a, b) + 1);
}

/** 종류 그림(원본 draw_kind_icon 2561줄) — 폴더·종이·지구·명령창. SVG 요소 하나를 돌려준다(선 색은 currentColor) */
export function kindIcon(kind, size) {
  const NS = "http://www.w3.org/2000/svg";
  const s = size, c = s / 2, h = s * 0.9 / 2;
  const el = (tag, a) => { const e = document.createElementNS(NS, tag); for (const [k, v] of Object.entries(a)) e.setAttribute(k, String(v)); return e; };
  const svg = el("svg", { width: s, height: s, viewBox: `0 0 ${s} ${s}`, fill: "none", stroke: "currentColor", "stroke-width": Math.max(1.4, (s * 0.9) / 13), "stroke-linejoin": "round", "stroke-linecap": "round", "aria-hidden": "true" });
  const poly = (pts) => el("polyline", { points: pts.map(([x, y]) => `${(c + x * h).toFixed(2)},${(c + y * h).toFixed(2)}`).join(" ") });
  if (kind === "folder") svg.append(poly([[-1, 0.75], [-1, -0.55], [-0.15, -0.55], [0.02, -0.25], [1, -0.25], [1, 0.75], [-1, 0.75]]));
  else if (kind === "file") svg.append(poly([[-0.72, -1], [0.30, -1], [0.72, -0.55], [0.72, 1], [-0.72, 1], [-0.72, -1]]), poly([[0.30, -1], [0.30, -0.55], [0.72, -0.55]]));
  else if (kind === "url") svg.append(el("circle", { cx: c, cy: c, r: h }), el("line", { x1: c - h, y1: c, x2: c + h, y2: c }), el("ellipse", { cx: c, cy: c, rx: h * 0.45, ry: h }));
  else svg.append(el("rect", { x: c - h, y: c - h * 0.85, width: 2 * h, height: 1.7 * h }), poly([[-0.45, -0.28], [-0.05, 0], [-0.45, 0.28]]), el("line", { x1: c + h * 0.08, y1: c + h * 0.32, x2: c + h * 0.55, y2: c + h * 0.32 }));
  return svg;
}

/** 상태 알림 글(토스트) — 알릴 것(끊어진 대상·경고·방금 한 일)이 없으면 null. 개수만 있는 줄은 탭을 열 때마다 떠서 군더더기였고
 *  첫 실행에서 개선 요청 말풍선·'놓친 알림 1'과 겹쳤다(R0746 가9). warning 이 있거나 bad 가 있으면 level 은 "warn". */
export function statusNotice({ buttons, categories, bad = 0, warning = "", msg = "" }) {
  if (!bad && !warning && !msg) return null;
  const parts = [`바로가기 ${buttons}개, 카테고리 ${categories}개`];
  if (bad) parts.push(`대상 없음 ${bad}개`);
  if (warning) parts.push(warning);
  if (msg) parts.push(msg);
  return { text: parts.join(". "), level: warning || bad ? "warn" : "" };
}
