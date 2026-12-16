// 꾸미는 홈(사용자 2026-10-25 "홈도 꾸밀 수 있게 해줘 내가 편집가능하게" → '홈을 노트처럼 편집')과 표지 색('노트 속성에 저장').
// 순수 함수만(node 시험). 홈 = 볼트 안 노트 .odyssey/home.md(동기화됨). 처음 '홈 꾸미기'를 누를 때만 만든다(열기만으로는 안 만듦).
// 살아 있는 블록은 펜스 ```home-recent 처럼 — 다른 앱에선 코드 블록으로 보인다. 몸통은 `이름: 값` 줄(count·cols·folder·greet).
import { NC_COLORS } from "../blocks/notion.js";

export const HOME_PATH = ".odyssey/home.md";

/** 펜스 언어 → 블록 종류 */
export const HOME_LANGS = {
  "home-today": "today",
  "home-recent": "recent",
  "home-favorites": "favorites",
  "home-changed": "changed",
  "home-pages": "pages",
};
export const isHomeLang = (lang) => Object.prototype.hasOwnProperty.call(HOME_LANGS, String(lang || ""));

const DEFAULTS = {
  today: { count: 1, view: "pills" },
  recent: { count: 8, view: "cards" },
  favorites: { count: 12, view: "list" },
  changed: { count: 8, view: "cards" },
  pages: { count: 20, view: "list" },
};
export const HOME_TITLES = { today: "오늘", recent: "최근 본 페이지", favorites: "즐겨찾기", changed: "최근 바뀐 페이지", pages: "페이지 목록" };

const KEY_ALIAS = { count: "count", "개수": "count", cols: "cols", columns: "cols", "열": "cols", folder: "folder", "폴더": "folder", greet: "greet", "인사": "greet", view: "view", "보기": "view" };
const YES = new Set(["yes", "true", "on", "1", "예", "네", "켬"]);
const NO = new Set(["no", "false", "off", "0", "아니오", "끔"]);

/** 폴더 값: 앞뒤 / 와 [[ ]] 를 떼고, .. ·절대 경로·드라이브는 거절(빈 값 = 볼트 맨 위) */
export function cleanFolder(v) {
  const s = String(v ?? "").trim().replace(/^!?\[\[/, "").replace(/\]\]$/, "").replace(/\\/g, "/").replace(/^\/+|\/+$/g, "");
  if (!s) return "";
  if (/^[a-z]:/i.test(s) || s.split("/").some((p) => p === ".." || p === ".")) return null;
  return s;
}

/**
 * 펜스 몸통 → {kind, count, cols, folder, view, greet, errors[]}. 모르는 줄·틀린 값은 기본값으로 두고 errors 에만 적는다(홈이 깨지지 않게).
 */
export function parseHomeSpec(lang, source) {
  const kind = HOME_LANGS[lang] || null;
  const d = DEFAULTS[kind] || DEFAULTS.recent;
  const spec = { kind, count: d.count, cols: 0, folder: "", view: d.view, greet: kind === "today", errors: [] };
  if (!kind) spec.errors.push(`모르는 홈 블록: ${lang}`);
  for (const raw of String(source ?? "").split(/\r?\n/)) {
    const line = raw.replace(/^((?:"[^"]*"|'[^']*'|[^"'])*?)\s+#.*$/, "$1").trim(); // 따옴표 밖 ' #' 부터만 주석
    if (!line || line.startsWith("#")) continue;
    const m = /^([^:：]+)[:：]\s*(.*)$/.exec(line);
    if (!m) { spec.errors.push(`읽지 못한 줄: ${line}`); continue; }
    const key = KEY_ALIAS[m[1].trim().toLowerCase()];
    const val = m[2].trim().replace(/^["']|["']$/g, "");
    if (!key) { spec.errors.push(`모르는 설정: ${m[1].trim()}`); continue; }
    if (key === "count" || key === "cols") {
      const n = Number(val);
      const [lo, hi] = key === "count" ? [1, 48] : [1, 6];
      if (!Number.isInteger(n) || n < lo || n > hi) { spec.errors.push(`${key} 는 ${lo}~${hi} 사이 정수예요.`); continue; }
      spec[key] = n;
    } else if (key === "folder") {
      const f = cleanFolder(val);
      if (f === null) { spec.errors.push("folder 에는 볼트 안 폴더만 써요."); continue; }
      spec.folder = f;
    } else if (key === "greet") {
      const v = val.toLowerCase();
      if (YES.has(v)) spec.greet = true; else if (NO.has(v)) spec.greet = false; else spec.errors.push("greet 는 yes 또는 no 예요.");
    } else if (key === "view") {
      const v = val.toLowerCase();
      if (v === "cards" || v === "카드") spec.view = "cards"; else if (v === "list" || v === "목록") spec.view = "list"; else spec.errors.push("view 는 cards 또는 list 예요.");
    }
  }
  return spec;
}

const PAGE_EXT = /\.(md|canvas)$/i;
const dirOf = (p) => { const i = p.lastIndexOf("/"); return i < 0 ? "" : p.slice(0, i); };
const nameOf = (p) => p.slice(p.lastIndexOf("/") + 1).replace(/\.md$/i, "");

/**
 * 블록에 보일 경로 목록. src = {recent(), favorites(), files(), mtime(p), hasFile(p), isHidden(p) 목록에서 숨김, hiddenTop(p) .odyssey 같은 앱 폴더, todayPath()}
 * 숨긴 페이지(하위 포함)·앱 폴더·홈 노트 자신은 뺀다.
 */
export function homeItems(spec, src) {
  const shown = (p) => p !== HOME_PATH && src.hasFile(p) && !(src.isHidden && src.isHidden(p)) && !(src.hiddenTop && src.hiddenTop(p));
  const uniq = (list) => [...new Set(list)];
  switch (spec.kind) {
    case "recent": return uniq(src.recent() || []).filter(shown).slice(0, spec.count);
    case "favorites": return uniq(src.favorites() || []).filter(shown).slice(0, spec.count);
    case "changed": {
      const list = (src.files() || []).filter((p) => PAGE_EXT.test(p) && shown(p));
      return list.map((p) => [p, Number(src.mtime(p)) || 0]).sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1)).slice(0, spec.count).map((x) => x[0]);
    }
    case "pages": {
      const list = (src.files() || []).filter((p) => PAGE_EXT.test(p) && dirOf(p) === spec.folder && shown(p));
      return list.sort((a, b) => nameOf(a).localeCompare(nameOf(b), "ko")).slice(0, spec.count);
    }
    case "today": { const p = src.todayPath ? src.todayPath() : null; return p && shown(p) ? [p] : []; }
    default: return [];
  }
}

/** 처음 '홈 꾸미기' 때 만드는 홈 — 지금 기본 홈 모양(인사·오늘·새 페이지·찾기 / 최근 본 페이지 카드 / 즐겨찾기) */
export const DEFAULT_HOME = [
  "```home-today",
  "greet: yes",
  "```",
  "",
  "## 최근 본 페이지",
  "",
  "```home-recent",
  "count: 8",
  "```",
  "",
  "## 즐겨찾기",
  "",
  "```home-favorites",
  "```",
  "",
].join("\n");

/** / 메뉴(모든 노트 — 홈 노트에선 맨 위, 사용자 2026-10-25) — 펜스를 통째로 넣고 커서는 아래 줄 */
export const HOME_SLASH = [
  { id: "home-recent", ko: "최근 본 페이지", en: "Recent pages", keys: "home recent 홈 최근 카드", kind: "block", before: "```home-recent\ncount: 8\ncols: 4\n```\n", after: "", icon: "🕘" },
  { id: "home-favorites", ko: "즐겨찾기 목록", en: "Favorites", keys: "home favorites bookmark 홈 즐겨찾기 책갈피", kind: "block", before: "```home-favorites\n```\n", after: "", icon: "★" },
  { id: "home-today", ko: "오늘 노트", en: "Today", keys: "home today daily 홈 오늘 일일", kind: "block", before: "```home-today\ngreet: no\n```\n", after: "", icon: "📅" },
  { id: "home-changed", ko: "최근 바뀐 페이지", en: "Recently changed", keys: "home changed modified 홈 최근 바뀐 고친", kind: "block", before: "```home-changed\ncount: 6\ncols: 3\n```\n", after: "", icon: "✎" },
  { id: "home-pages", ko: "페이지 목록(폴더)", en: "Pages in folder", keys: "home pages folder list 홈 페이지 목록 폴더", kind: "block", before: "```home-pages\nfolder: \ncount: 20\n```\n", after: "", icon: "📁" },
];

// ---------- 표지 색(노트 속성 cover) ----------
/** 표지 색 = 노션 10색에서 '기본'을 뺀 9색(블록 색과 같은 이름) */
export const COVER_COLORS = NC_COLORS.filter((c) => c.id !== "default");
const COVER_IDS = new Set(COVER_COLORS.map((c) => c.id));

/** 머리말 cover 값 → 색 이름 | null(그림 경로·바깥 주소·빈 값) */
export function coverColorOf(value) {
  if (typeof value !== "string") return null;
  const v = value.trim().toLowerCase();
  return COVER_IDS.has(v) ? v : null;
}
