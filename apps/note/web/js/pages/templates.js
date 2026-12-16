// 틀(템플릿) — SPEC 3차 19. 새 페이지의 빈 화면 아래 '틀' 목록, 기본 틀(회의록·할 일·일기), 틀 폴더(설정, 기본 '틀/').
// 묶음 C(DB 기본 틀)도 이 두 함수를 쓴다: listTemplates() · applyTemplate(path, tpl).
// 틀 글의 {{title}}·{{date}}·{{time}} 은 notebutton.js 의 fillTemplate 와 같은 규칙으로 채운다. 파일은 그대로 md.
import { parseFrontmatter, noteName, extname } from "../links.js";
import { fillTemplate } from "../notebutton.js";
import { pagesHost } from "./host.js";
import { parseScalar, assertKey, splitMapping, stripComment } from "../db/yaml.js";

// 머리말 키 원문 → 해석된 키('"status"' 와 'status' 는 같은 키, frontmatter.js readEntries 와 같은 규칙). 못 읽으면 원문 그대로
const keyOf = (s) => { try { return assertKey(parseScalar(s)); } catch { return s; } };

export const DEFAULT_TEMPLATE_FOLDER = "틀";

export const BUILTIN_TEMPLATES = [
  { id: "builtin:meeting", name: "회의록", icon: "🗓️", builtin: true,
    text: "---\nicon: 🗓️\n---\n일시: {{date}} {{time}}\n\n## 참석\n- \n\n## 안건\n1. \n\n## 결정\n- \n\n## 할 일\n- [ ] \n" },
  { id: "builtin:todo", name: "할 일", icon: "✅", builtin: true,
    text: "---\nicon: ✅\n---\n## 오늘\n- [ ] \n\n## 이번 주\n- [ ] \n\n## 언젠가\n- [ ] \n" },
  { id: "builtin:journal", name: "일기", icon: "📔", builtin: true,
    text: "---\nicon: 📔\n---\n{{date}}\n\n## 오늘 있었던 일\n\n\n## 느낀 점\n\n\n## 내일 할 일\n- [ ] \n" },
];

/** 설정의 틀 폴더(앞뒤 / 빼기). 비면 기본 '틀' */
export function templateFolder(settings = {}) {
  const f = String(settings.templateFolder ?? DEFAULT_TEMPLATE_FOLDER).replace(/\\/g, "/").replace(/^\/+|\/+$/g, "").trim();
  return f || DEFAULT_TEMPLATE_FOLDER;
}

/** 머리말 위쪽 키 줄 묶음(뒤따르는 들여쓴 줄 포함) → [[키, [줄…]]] */
function fmGroups(raw) {
  const groups = [];
  for (const line of raw ? raw.split(/\r?\n/) : []) {
    // 따옴표 밖 구분자로 키를 가른다(frontmatter.js readEntries 와 같은 줄 판정)
    const m = /^[\s#]|^-(?:\s|$)/u.test(line) ? null : splitMapping(stripComment(line));
    if (m) groups.push([keyOf(m[0]), [line]]);
    else if (groups.length) groups[groups.length - 1][1].push(line);
    else if (line.trim()) groups.push(["", [line]]);
  }
  return groups;
}

/**
 * 지금 글 + 틀 글 → 새 글(순수 함수). 머리말은 지금 키를 두고 틀에만 있는 키를 더하고, 본문은 지금 본문 뒤에 틀 본문을 잇는다.
 * 빈 새 페이지면 결과는 채운 틀 글 그대로다.
 */
export function mergeTemplate(current, templateText, { title = "", now = new Date() } = {}) {
  const filled = fillTemplate(String(templateText ?? ""), { title, now });
  const cur = String(current ?? "");
  const cfm = parseFrontmatter(cur);
  const tfm = parseFrontmatter(filled);
  const curBody = cur.slice(cfm.end);
  const tplBody = filled.slice(tfm.end);
  const have = new Set(fmGroups(cfm.raw).map(([k]) => k));
  const lines = [...fmGroups(cfm.raw), ...fmGroups(tfm.raw).filter(([k]) => k && !have.has(k))].flatMap(([, l]) => l);
  const body = curBody.trim() ? curBody.replace(/\s*$/, "\n\n") + tplBody : tplBody;
  return lines.length ? `---\n${lines.join("\n")}\n---\n${body}` : body;
}

/** 틀 목록: 기본 틀 셋 + 틀 폴더의 .md(이름순). [{id, name, icon, builtin, text?, path?}] */
export async function listTemplates() {
  const H = pagesHost();
  const folder = templateFolder(H.settings());
  const out = BUILTIN_TEMPLATES.map((t) => ({ ...t }));
  const files = H.files().filter((p) => p.startsWith(folder + "/") && extname(p) === "md").sort((a, b) => a.localeCompare(b));
  for (const p of files) {
    let icon = "";
    try { const fm = parseFrontmatter(await H.readNote(p)).data; icon = fm.icon ? String(fm.icon) : ""; } catch { /* 아이콘 없이 */ }
    out.push({ id: "file:" + p, name: noteName(p), icon, builtin: false, path: p });
  }
  return out;
}

/** path 페이지에 틀 tpl 을 입혀 저장 → 새 글. tpl 은 listTemplates() 항목(또는 {text}·{path}) */
// 같은 노트의 읽기→병합→쓰기를 차례로(동시에 입히면 뒤 쓰기가 앞 결과를 덮는다)
const queues = new Map();
export function applyTemplate(path, tpl) {
  // 부른 때의 볼트로 고정 — 대기열에서 기다리는 사이 볼트가 바뀌어도 새 볼트 같은 경로에 쓰지 않게 멈춘다
  const vault = pagesHost().vault?.();
  const job = (queues.get(path) || Promise.resolve()).then(() => applyNow(path, tpl, vault));
  const tail = job.catch(() => {});
  queues.set(path, tail);
  tail.then(() => { if (queues.get(path) === tail) queues.delete(path); });
  return job;
}
async function applyNow(path, tpl, vault) {
  const H = pagesHost();
  if (!tpl) throw new Error("틀이 없어요.");
  // 읽는 사이 볼트가 바뀌면 옛 볼트 글을 새 볼트 같은 경로에 쓰지 않게 멈춘다
  const same = () => { if (H.vault?.() !== vault) throw new Error("볼트가 바뀌어 틀을 입히지 않았어요."); };
  const raw = typeof tpl.text === "string" ? tpl.text : await H.readNote(tpl.path);
  same();
  if (raw === null || raw === undefined) throw new Error(`틀 '${tpl.name || tpl.path}' 을(를) 읽지 못했어요.`);
  const cur = await H.readNote(path); // 부르는 곳은 모두 있는 노트 — 못 읽으면 덮어쓰지 않고 멈춘다
  same();
  if (cur === null || cur === undefined) throw new Error(`'${noteName(path)}' 을(를) 읽지 못해 틀을 입히지 않았어요.`);
  const next = mergeTemplate(cur, raw, { title: noteName(path), now: new Date() });
  await H.writeNote(path, next);
  return next;
}

/** 본문(머리말 뺀)이 비었는지 — 빈 새 페이지에만 틀 목록을 보인다 */
export function isBlankPage(text) {
  const s = String(text ?? "");
  return !s.slice(parseFrontmatter(s).end).trim();
}
