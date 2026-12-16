// 노트 속성 칸이 앱에 부탁하는 고리 + 볼트 공용 종류 기록(.odyssey/types.json).
// app.js 가 setPropsHost 로 한 번 넘긴다. 고리(모두 고를 수 있음):
//  notes() → Map(경로 → {text, parsed}) · tags() → [{tag, count}] · suggestNotes(q) → [{label, detail, link}]
//  readFile(path) → 글|null · writeFile(path, text) · rawMode() 원문 보기로 · openLink(target, fromPath)
//  confirm(title, text, ok) → bool · toast(msg, kind) · busy() → 대화 창이 떠 있나
import { TYPES_PATH, parseTypes, typesText, renameTypeText, vaultPropNames, typeOf } from "./proptypes.js";
import { readFrontmatter } from "../db/frontmatter.js";

let host = {};
let cache = null; // {types, rest} — 처음 쓸 때 읽는다(노트를 여는 것만으로 파일을 쓰지 않음)
let loading = null;
let gen = 0; // 볼트 바뀜·다시 읽기마다 늘린다 — 그 전에 시작한 읽기·쓰기 결과는 캐시에 넣지 않는다
const listeners = new Set();

export function setPropsHost(h) { host = h || {}; cache = null; loading = null; gen++; }
export function propsHost() { return host; }
/** 종류 기록이 바뀌면 부를 함수(열린 속성 칸 다시 그리기) */
export function onTypesChange(fn) { listeners.add(fn); return () => listeners.delete(fn); }

export async function loadTypes() {
  if (cache) return cache;
  if (loading) return loading;
  const g = gen;
  const p = (async () => {
    // readFile 의 null 만 '파일 없음' — 읽기 실패·손상 JSON 을 빈 기록으로 바꾸면 다음 저장이 기존 종류를 지운다
    const text = host.readFile ? await host.readFile(TYPES_PATH) : null;
    if (g !== gen) return loadTypes(); // 읽는 사이 볼트가 바뀌었으면 옛 결과는 버리고 지금 볼트를 읽는다
    if (text) try { JSON.parse(text); } catch { throw new Error(`${TYPES_PATH} 이 올바른 JSON 이 아니에요. 원문을 확인해 주세요.`); }
    cache = parseTypes(text);
    return cache;
  })().finally(() => { if (loading === p) loading = null; });
  loading = p;
  return p;
}
/** 다른 기기에서 동기화로 바뀌었을 수 있으니 다시 읽게(볼트를 바꿀 때도) */
export function forgetTypes() { cache = null; loading = null; gen++; }
export const typesNow = () => (cache ? cache.types : {});

async function write(text) {
  if (!host.writeFile) return;
  // 쓰기 대상은 지금 부른 writeFile 의 볼트로 고정 — 쓰는 사이 볼트가 바뀌면 그 기록을 새 볼트 캐시로 두지 않는다
  const g = gen;
  await host.writeFile(TYPES_PATH, text);
  if (g !== gen) return;
  cache = parseTypes(text);
  for (const fn of listeners) { try { fn(); } catch { /* 칸 하나 실패는 무시 */ } }
}
// 종류 바꾸기를 한 줄로 세워 각자 앞 작업이 쓴 최신 기록 위에 고친다(동시 저장 시 한쪽이 사라지지 않게)
let queue = Promise.resolve();
const queued = (fn) => { const p = queue.then(fn); queue = p.catch(() => {}); return p; };
/** 이름 하나의 종류를 기록(같으면 쓰지 않음) */
export const saveType = (name, type) => queued(async () => {
  const c = await loadTypes();
  if (c.types[name] === type) return;
  await write(typesText(c, name, type));
});
export const renameType = (from, to) => queued(async () => {
  const c = await loadTypes();
  if (!Object.hasOwn(c.types, from)) return;
  await write(renameTypeText(c, from, to));
});

/** 볼트 안 노트 머리말들(읽지 못하는 노트는 건너뜀) — 최대 limit 개 */
export function vaultFrontmatters(limit = 5000) {
  const out = [];
  const notes = host.notes ? host.notes() : null;
  if (!notes) return out;
  for (const [p, n] of notes) {
    if (!/\.md$/iu.test(p) || p.startsWith(".trash/")) continue;
    const data = n?.parsed?.frontmatter?.data;
    if (data && typeof data === "object") out.push(data);
    else if (typeof n?.text === "string" && n.text.startsWith("---")) { try { out.push(readFrontmatter(n.text).data); } catch { /* 깨진 머리말 */ } }
    if (out.length >= limit) break;
  }
  return out;
}
/** 볼트 속성 이름(자동 완성) — [{name, count, type}] */
let namesMemo = null, namesAt = 0, namesTypes = null;
export function vaultNames() {
  // 표 칸마다 부르므로 잠깐(0.5초) 기억 — 종류 기록이 바뀌면 바로 다시
  const now = Date.now();
  if (!namesMemo || now - namesAt > 500 || namesTypes !== typesNow()) { namesMemo = vaultPropNames(vaultFrontmatters(), typesNow()); namesAt = now; namesTypes = typesNow(); }
  return namesMemo;
}
/** 이 이름이 볼트에서 쓰는 종류(기록 → 볼트 값 짐작) 또는 null(처음 보는 이름) */
export function knownType(name) {
  if (Object.hasOwn(typesNow(), name)) return typeOf(name, null, typesNow());
  return vaultNames().find((n) => n.name === name)?.type ?? null;
}
/** 볼트 태그(자동 완성) */
export function vaultTags() { return host.tags ? host.tags().map((t) => t.tag.replace(/^#/u, "")) : []; }
