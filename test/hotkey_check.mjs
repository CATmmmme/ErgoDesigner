// 찾기 단축키가 세 앱(노트·패드·허브)의 키 표와 겹치지 않는지 정적으로 본다(R0726 연동 3단계, 설계 연동.md §4 · 사용자 2026-12-04 '시험으로 고름').
// 쓰는 법: node test/hotkey_check.mjs [노트 폴더] [패드 폴더] [허브 폴더]   (없으면 ERGO_NOTE_DIR·ERGO_PAD_DIR·ERGO_HUB_DIR, 그것도 없으면 이 저장소 apps/note·apps/pad·apps/hub)
// 찾는 것: 앱 화면 소스(벤더 번들 포함 — CodeMirror 키맵·MathLive)에서 Ctrl/Mod/Cmd/Meta 와 함께 쓰는 조합을 (Shift 여부, 키)로 모은다
//  (a) 키 비교(`key === "g"`·`code === "KeyG"`·`case " ":`) 둘레 ±3줄에 Ctrl·Meta·Shift·mod 말이 있는 곳 — 손으로 쓴 핸들러(그 줄의 `!e.shiftKey`/`shiftKey` 로 Shift 상태를 가리고, 말이 없으면 둘 다)
//  (b) 따옴표 안 조합 글(`Shift-Mod-k`·`Ctrl+Shift+F`·`Mod-/`·`Ctrl-Space`…) — CodeMirror·MathLive·메뉴 글
//  (c) `{key:"Mod-g", run:…, shift:…}` 처럼 `shift` 속성이 달린 키맵 항목 — Shift 판(앞 찾기)을 따로 단 것(결함 찾기 1회차 2)
// 후보를 CANDIDATES 순서로 보고 '쓰는 키'와 브라우저 예약 조합을 뺀 첫 빈 것이 page_init.js 의 SEARCH_CHORD 와 같아야 통과한다. 쓰는 조합의 출처를 보려면 HOTKEY_WHY="shift:g,plain:k" 환경 변수.
// 스캐너가 눈이 멀지 않았음을 확인하는 대조도 함께 한다: 알려진 쓰는 키(Ctrl+Shift+F 노트 전체 찾기, CodeMirror Shift-Mod-k, `shift:` 속성 꼴 Mod-g)를 실제로 찾아내야 한다.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, "..");
const arg = (i, env, name) => path.resolve(process.argv[2 + i] || process.env[env] || path.join(root, "apps", name));
const APPS = {
  note: path.join(arg(0, "ERGO_NOTE_DIR", "note"), "web"),
  pad: path.join(arg(1, "ERGO_PAD_DIR", "pad"), "crates", "pad-app", "web"),
  hub: path.join(arg(2, "ERGO_HUB_DIR", "hub"), "web"),
};
const SKIP = new Set(["node_modules", ".git", "target", "tests", "test"]);

function files(dir, out = []) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    if (SKIP.has(e.name)) continue;
    const p = path.join(dir, e.name);
    if (e.isDirectory()) files(p, out);
    else if (/\.(m?js|html)$/.test(e.name)) out.push(p);
  }
  return out;
}

// 키 이름을 한 꼴로 — 글자는 소문자, 이름 있는 키는 `space`·`/` 같은 한 낱말
const NAMES = { " ": "space", space: "space", spacebar: "space", slash: "/", backslash: "\\", period: ".", comma: ",", semicolon: ";", quote: "'", backquote: "`", minus: "-", equal: "=", bracketleft: "[", bracketright: "]", enter: "enter", return: "enter", esc: "escape", escape: "escape", del: "delete", delete: "delete", backspace: "backspace", tab: "tab" };
function normKey(raw) {
  let k = String(raw);
  if (k !== " ") k = k.trim();
  const low = k.toLowerCase();
  if (low in NAMES) return NAMES[low];
  const m = /^(?:key|digit|numpad)(.+)$/i.exec(k);
  if (m) return normKey(m[1]);
  return low;
}
// 자판 Shift 판 글자 → 바탕 키(미국 배열): 앱이 `e.key === ">"` 로 비교하면 Ctrl+Shift+. 을 쓴 것이다
const SHIFTED = { "?": "/", ">": ".", "<": ",", ":": ";", "|": "\\", "{": "[", "}": "]", "!": "1", "@": "2", "#": "3", "$": "4", "%": "5", "^": "6", "&": "7", "*": "8", "(": "9" };
const MODS = new Set(["ctrl", "control", "mod", "cmd", "command", "meta", "shift", "alt", "option"]);
const CTRLISH = new Set(["ctrl", "control", "mod", "cmd", "command", "meta"]);
/** "Shift-Mod-k"·"Ctrl+Shift+F"·"Mod-/"·"Ctrl-Space" → {shift, key} (Ctrl/Mod/Cmd/Meta 가 든 것만, 아니면 null). 끝 글자가 `-`·`+` 자체인 꼴도 읽는다 */
function parseChord(text) {
  const m = /^((?:(?:ctrl|control|mod|cmd|command|meta|shift|alt|option)[-+])+)(.+)$/i.exec(text.trim());
  if (!m) return null;
  const mods = m[1].toLowerCase().split(/[-+]/).filter(Boolean);
  if (!mods.some((t) => CTRLISH.has(t)) || mods.some((t) => !MODS.has(t))) return null;
  return { shift: mods.includes("shift"), alt: mods.includes("alt") || mods.includes("option"), key: normKey(m[2]) };
}

/** 쓰는 조합 "shift:키"/"plain:키" → [{app, file, line, how}] — Ctrl/Mod/Cmd/Meta 와 함께 쓰이는 것만 */
function scan() {
  const used = new Map();
  const add = (shift, key, hit) => {
    if (key in SHIFTED) { key = SHIFTED[key]; shift = true; }
    for (const s of shift === "both" ? [true, false] : [shift]) {
      const k = (s ? "shift:" : "plain:") + normKey(key);
      if (!used.has(k)) used.set(k, []);
      used.get(k).push(hit);
    }
  };
  // (a) 손으로 쓴 핸들러: `e.key === "g"`·`code === "KeyG"`·`case " ":` 둘레 ±3줄에 Ctrl·Meta·Shift·mod 말이 있으면 — 어느 Shift 상태인지 모르니 둘 다 쓴 것으로 센다
  const cmp = /(?:\.key|\bkey|\bk|\.code|\bcode)(?:\.toLowerCase\(\)|\.toUpperCase\(\))?\s*[=!]==?\s*["']([^"'\n]{1,12})["']|case\s+["']([^"'\n]{1,12})["']\s*:/gi;
  const mods = /ctrlKey|metaKey|shiftKey|\bmod\b|isMod|ctrl\b/i;
  const str = /["'`]([^"'`\n]{1,40})["'`]/g;
  // (c) CodeMirror 꼴 키맵 항목 `{key:"Mod-g", run:…, shift:…}` — `shift` 속성은 같은 키의 Shift 판(앞 찾기)을 따로 단다. 항목 {} 안을 찾아 shift 속성이 있으면 Shift 판도 쓴 것
  const entry = /\b(?:key|mac|win|linux)\s*:\s*["']([^"'\n]{1,40})["']/g;
  let n = 0;
  for (const [app, dir] of Object.entries(APPS)) {
    if (!fs.existsSync(dir)) throw new Error(`${app} 화면 폴더가 없다: ${dir} — 시험이 조용히 통과하지 않게 막는다`);
    for (const f of files(dir)) {
      n++;
      const text = fs.readFileSync(f, "utf8");
      const lines = text.split("\n");
      const rel = path.relative(dir, f);
      lines.forEach((ln, i) => {
        if (ln.length > 20000) return; // 한 줄짜리 번들은 아래 (b)·(c)가 줄 전체를 훑는다
        for (const m of ln.matchAll(cmp)) {
          const ctx = lines.slice(Math.max(0, i - 3), i + 4).join(" ");
          // Shift 상태는 그 줄에서 읽는다: `!e.shiftKey` 는 Shift 없는 판만, `shiftKey` 만 있으면 Shift 판만, 아무 말도 없으면 둘 다(보수적)
          const sh = /!\s*(?:\w+\.)?shiftKey/.test(ln) ? false : /shiftKey/.test(ln) ? true : "both";
          if (mods.test(ctx)) add(sh, m[1] ?? m[2], { app, file: rel, line: i + 1, how: "key 비교" });
        }
      });
      const lineOf = (idx) => text.slice(0, idx).split("\n").length;
      // (b) 따옴표 안 조합 글 — 줄이 길어도 된다(번들)
      for (const m of text.matchAll(str)) {
        const c = parseChord(m[1]);
        if (c && !c.alt) add(c.shift, c.key, { app, file: rel, line: lineOf(m.index), how: `조합 글 "${m[1]}"` });
      }
      // (c) shift 속성이 달린 키맵 항목
      for (const m of text.matchAll(entry)) {
        const c = parseChord(m[1]);
        if (!c || c.alt || c.shift) continue;
        let depth = 0, j = m.index;
        for (; j < Math.min(text.length, m.index + 400); j++) {
          if (text[j] === "{") depth++;
          else if (text[j] === "}" && depth-- === 0) break;
        }
        if (/[{,]\s*shift\s*:/.test(text.slice(m.index, j))) add(true, c.key, { app, file: rel, line: lineOf(m.index), how: `shift 속성이 달린 항목 "${m[1]}"` });
      }
    }
  }
  return { used, scanned: n };
}

// 브라우저·WebView 가 먼저 가져가는 Ctrl+Shift+<글자>(크롬·엣지 기준) — 열고 닫기·개발자 도구·다운로드·다시 읽기·인쇄·북마크. wry 는 WebView2 기본대로 브라우저 단축키를 켜 둔다(vendor/wry `browser_accelerator_keys: true`)
const BROWSER = new Set(["i", "j", "c", "n", "t", "w", "r", "b", "o", "p", "q", "d", "m", "a", "e", "s", "v", "z", "delete"]); // v·z 는 편집 상자의 서식 없이 붙이기·다시 하기
// 후보 순서(앞이 먼저): Ctrl+Shift+글자 가나다순 → Ctrl+Shift+Space → Ctrl+Shift+/ → Ctrl+K. 사용자 2026-12-04 '겹치지 않는 키' — 첫 빈 것을 쓴다. Alt 는 입력기·자판 전환과 겹쳐 안 쓴다
const CANDIDATES = [..."abcdefghijklmnopqrstuvwxyz"]
  .map((c) => ({ shift: true, key: c }))
  .concat([{ shift: true, key: "space" }, { shift: true, key: "/" }, { shift: false, key: "k" }])
  // 글자·위 셋이 다 찼을 때(2026-12-08 실측: 노트가 Ctrl+Shift+Space·Ctrl+Shift+/·Ctrl+K 를 모두 쓴다) 이어서 보는 부호·숫자 조합. Shift 판 부호는 키 값이 자판마다 달라(`.` → `>`) `e.code` 로 맞춘다
  .concat([".", ";", ",", "\\", "[", "]", "1", "2", "3", "4", "5", "6", "7", "8", "9"].map((k) => ({ shift: true, key: k })))
  .concat([".", ";", ",", "\\", "`"].map((k) => ({ shift: false, key: k })));
const id = (c) => `${c.shift ? "ctrl+shift" : "ctrl"}+${c.key}`;
const blocked = (c) => c.shift && BROWSER.has(c.key);

const src = fs.readFileSync(path.join(root, "shell", "src", "page_init.js"), "utf8");
const m = src.match(/const SEARCH_CHORD = "([^"]+)";/);
if (!m) throw new Error("page_init.js 에서 SEARCH_CHORD 를 못 찾았다");
const written = m[1].toLowerCase();

const { used, scanned } = scan();
const isUsed = (c) => used.has((c.shift ? "shift:" : "plain:") + c.key);
const free = CANDIDATES.filter((c) => !isUsed(c) && !blocked(c));
const first = free[0] ? id(free[0]) : null;
const hit = (k, how) => (used.get(k) || []).some((h) => h.how.includes(how));
// 전역 조합키(R0758)가 거절할 표(shell/src/open_key_taken.txt)가 앱 코드와 어긋나지 않는지: 코드에서 보이는 Ctrl·Alt 조합이 표에 모두 있어야 한다.
// 보는 것: 조합 글(`Ctrl+Alt+Y`·`Mod-Shift-ArrowUp`·`alt+[KeyT]`·`Alt+←`, 벤더는 따옴표로 시작하는 것만)과 한 줄에서 누름쇠와 키를 견주는 손 핸들러. 글을 만들어 쓰는 조합(`Ctrl+Alt+${n}`)은 안 보여 표에 손으로 적는다.
const CODE_OF = { "←": "ArrowLeft", "→": "ArrowRight", "↑": "ArrowUp", "↓": "ArrowDown", " ": "Space", "/": "Slash", "?": "Slash", "\\": "Backslash", "|": "Backslash", ".": "Period", ">": "Period", ",": "Comma", "<": "Comma", ";": "Semicolon", ":": "Semicolon", "'": "Quote", '"': "Quote", "`": "Backquote", "~": "Backquote", "-": "Minus", "_": "Minus", "=": "Equal", "+": "Equal", "[": "BracketLeft", "{": "BracketLeft", "]": "BracketRight", "}": "BracketRight" };
[..."!@#$%^&*()"].forEach((c, i) => { CODE_OF[c] = "Digit" + ((i + 1) % 10); });
const NAMED_CODES = ["Space", "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "PageUp", "PageDown", "Home", "End", "Insert", "Minus", "Equal", "BracketLeft", "BracketRight", "Backslash", "Semicolon", "Quote", "Comma", "Period", "Slash", "Backquote"];
/** 키 글 → `KeyboardEvent.code`(전역 조합키가 받는 것만, 아니면 null) */
function codeOf(raw) {
  const k = raw.replace(/^\[(.+)\]$/, "$1");
  if (/^(Key[A-Z]|Digit\d|Numpad\d)$/.test(k)) return k;
  if (/^[a-z]$/i.test(k)) return "Key" + k.toUpperCase();
  if (/^\d$/.test(k)) return "Digit" + k;
  if (/^f([1-9]|1[0-2])$/i.test(k)) return k.toUpperCase();
  return NAMED_CODES.find((n) => n.toLowerCase() === k.toLowerCase()) || CODE_OF[k] || null;
}
function appChords() {
  const found = new Map();
  const add = (mods, key, where) => {
    const has = (re) => mods.some((m) => re.test(m));
    const ctrl = has(/^(ctrl|control|mod)$/), alt = has(/^(alt|option)$/);
    const shift = mods.includes("shift") || /^[?|>:~_+{}<!@#$%^&*()"]$/.test(key);
    const code = codeOf(key);
    if (code && (ctrl || alt) && !(has(/^(cmd|command|meta)$/) && !ctrl)) found.set([ctrl && "Ctrl", alt && "Alt", shift && "Shift", code].filter(Boolean).join("+"), where);
  };
  const M = "(?:ctrl|control|mod|cmd|command|meta|shift|alt|option)";
  const anywhere = new RegExp(`(?<![\\w-])((?:${M}[-+])+)(\\[\\w+\\]|[←→↑↓](?:·?[←→↑↓])*|arrow(?:up|down|left|right)|page(?:up|down)|home|end|insert|space|f\\d{1,2}(?!\\w)|[a-z0-9](?![\\w가-힣])|[^\\w\\s"'\`)가-힣…])`, "gi");
  const quoted = new RegExp(`(?<=["'\`])((?:${M}[-+])+)([^"'\`\\n]{1,14}?)(?=["'\`])`, "gi"); // 압축된 벤더 번들은 조합 글만
  const compared = /(?:\.key|\bkey|\bk|\.code|\bcode)(?:\.toLowerCase\(\)|\.toUpperCase\(\))?\s*===?\s*["']([^"'\n]{1,12})["']/g;
  const shell = path.join(root, "shell", "web");
  const sources = [...Object.values(APPS).flatMap((d) => files(d)), ...files(shell).filter((f) => !/^(note|pad|hub)[\\/]/.test(path.relative(shell, f))), path.join(root, "shell", "src", "page_init.js")];
  for (const f of sources) {
    const text = fs.readFileSync(f, "utf8");
    const vendor = /[\\/]vendor[\\/]|\.min\.js$/.test(f);
    const rel = path.relative(root, f);
    for (const m of text.matchAll(vendor ? quoted : anywhere)) {
      const mods = m[1].toLowerCase().split(/[-+]/).filter(Boolean);
      for (const key of /^[←→↑↓·]+$/.test(m[2]) ? m[2].replace(/·/g, "") : [m[2]]) add(mods, key, rel);
    }
    if (!vendor) text.split("\n").forEach((ln, i) => {
      const held = (names) => new RegExp(`(?<![!\\w.])(?:\\w+\\.)?(?:${names})\\b`).test(ln); // `!e.altKey` 는 안 누른 것
      const mods = [held("mod|ctrlKey|metaKey") && "ctrl", held("altKey") && "alt", held("shiftKey") && "shift"].filter(Boolean);
      if (mods.includes("ctrl") || mods.includes("alt")) for (const m of ln.matchAll(compared)) add(mods, m[1], `${rel}:${i + 1}`);
    });
  }
  return found;
}
const table = new Set(fs.readFileSync(path.join(root, "shell", "src", "open_key_taken.txt"), "utf8").split("\n").filter((l) => !l.startsWith("#")).flatMap((l) => l.split(/\s+/)).filter(Boolean));
const chords = appChords();
const missing = [...chords].filter(([c]) => !table.has(c) && c !== "Alt+F4" && c !== "Alt+Space").map(([c, where]) => `${c} (${where})`); // 둘은 윈도 것이라 따로 거절한다
const out = {
  missing_in_taken_table: missing,
  written,
  first_free: first,
  scanned_files: scanned,
  used: Object.fromEntries([...used].map(([k, v]) => [k, v.length]).sort()),
  browser_reserved: [...BROWSER],
  candidates_in_order: CANDIDATES.map((c) => ({ chord: id(c), status: blocked(c) ? "브라우저 예약" : isUsed(c) ? "앱이 씀: " + (used.get((c.shift ? "shift:" : "plain:") + c.key)[0].file + ":" + used.get((c.shift ? "shift:" : "plain:") + c.key)[0].line) : "비어 있음" })),
};
const checks = {
  // 대조: 스캐너가 알려진 쓰는 키를 찾아야 한다 — 노트 전체 찾기(Ctrl+Shift+F)·CodeMirror 줄 지우기(Shift-Mod-k)·CodeMirror 앞 찾기(`{key:"Mod-g", shift:…}` 속성 꼴, 결함 찾기 1회차 2)
  scanner_sees_ctrl_shift_f: (used.get("shift:f") || []).length > 0,
  scanner_sees_codemirror_shift_mod_k: hit("shift:k", "조합 글"),
  scanner_sees_codemirror_shift_property_mod_g: hit("shift:g", "shift 속성"),
  scanner_sees_plain_ctrl_k_or_ctrl_p: (used.get("plain:p") || []).length > 0,
  written_is_the_first_free_candidate: written === first,
  written_is_not_used_by_any_app: !CANDIDATES.some((c) => id(c) === written && isUsed(c)),
  written_is_not_browser_reserved: !CANDIDATES.some((c) => id(c) === written && blocked(c)),
  handler_ignores_alt_and_requires_ctrl_or_meta: /e\.altKey \|\| !\(e\.ctrlKey \|\| e\.metaKey\)/.test(src),
  handler_matches_shift_state_of_the_chord: /e\.shiftKey !== CHORD\.shift/.test(src),
  taken_table_covers_app_chords: missing.length === 0,
  // 대조: 수집기가 눈이 멀지 않았는지 — 조합 글·손 핸들러·화살표 글·키맵 항목
  taken_scanner_sees_app_chords: ["Ctrl+Alt+KeyY", "Ctrl+Alt+KeyM", "Alt+ArrowLeft", "Ctrl+KeyD", "Ctrl+Shift+ArrowUp"].every((c) => chords.has(c)),
};
const pass = Object.values(checks).every(Boolean);
console.log(JSON.stringify({ pass, checks, ...out }, null, 1));
if (process.env.HOTKEY_WHY) for (const k of process.env.HOTKEY_WHY.split(",")) console.log(k, JSON.stringify(used.get(k) || []));
if (!pass) {
  const c = CANDIDATES.find((x) => id(x) === written);
  if (c && isUsed(c)) console.log("겹치는 곳:", JSON.stringify(used.get((c.shift ? "shift:" : "plain:") + c.key).slice(0, 5)));
  process.exit(1);
}
