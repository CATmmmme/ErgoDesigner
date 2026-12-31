// 자동 연결·자동 분류의 제안 규칙(사용자 2026-12-30 "자동 백링크 기능도"·"버튼을 누르면 자동분류"·"뜻찾기 기능도 활용하면 좋겠네") — 화면·디스크를 모르는 순수 모듈.
//   · 비슷한 노트 = 낱말(BM25) 0.7 + 뜻(껍데기 `ergo_note_near`) 0.3. 뜻을 못 쓰는 곳(단독판·모델 없음)은 낱말만. 비율·기준은 노트 664개로 재서 정했다(허브·노트 설계도).
//   · 폴더·태그 제안 = 비슷한 노트 K 개가 점수²만큼 표를 던진 것. 노트 글은 이 기기 밖으로 나가지 않는다.
import { parseFrontmatter, mentionFinder, maskCode, noteName, dirname, basename } from "./links.js";
import { updateFrontmatter } from "./db/frontmatter.js";

export const SENSE_PART = 0.3, NEAR_K = 12, NEAR_POOL = 50;
/** 미리 고르는 기준(표의 몫) — 폴더 0.6 에서 90~94%, 태그 0.8 에서 89~94% 맞았다. TAG_SHOW 아래는 보이지도 않는다 */
export const FOLDER_SURE = 0.6, TAG_SURE = 0.8, TAG_SHOW = 0.4;
const K1 = 1.2, B = 0.75, TITLE_TIMES = 3, FEW_WORDS = 5, FEW_NEAR = 3, TAG_MIN_NOTES = 3;
const WORD = /[a-z]+[a-z0-9]*|[0-9]+(?:\.[0-9]+)?|[가-힣]+/g;
export const RELATED = "관련 노트";

export const wordsOf = (s) => (String(s).toLowerCase().match(WORD) || []).filter((w) => w.length >= 2);
/** 견줄 글 — 머리말, 태그 글자, 링크의 폴더 경로는 뺀다(그 노트가 어디 있는지를 글이 아니라 표시로 알게 되므로) */
export function plainBody(text) {
  return text.slice(parseFrontmatter(text).end || 0).replace(/(^|\s)#[0-9A-Za-z_가-힣/-]+/g, "$1 ").replace(/\[\[([^\]|#]*\/)?([^\]|#]*)[^\]]*\]\]/g, "$2");
}

/** 노트 낱말 색인. notes = [경로, 글] 들 */
export function wordIndex(notes) {
  const docs = new Map(), posts = new Map();
  let total = 0;
  for (const [path, text] of notes) {
    const count = new Map(), title = wordsOf(noteName(path)), body = wordsOf(plainBody(text));
    for (let i = 0; i < TITLE_TIMES; i++) for (const w of title) count.set(w, (count.get(w) || 0) + 1);
    for (const w of body) count.set(w, (count.get(w) || 0) + 1);
    const len = title.length * TITLE_TIMES + body.length;
    docs.set(path, { count, len, words: body.length }); total += len;
    for (const [w, c] of count) { if (!posts.has(w)) posts.set(w, []); posts.get(w).push([path, c]); }
  }
  const avg = total / Math.max(docs.size, 1) || 1;
  const idf = (n) => Math.log(1 + (docs.size - n + 0.5) / (n + 0.5));
  return {
    size: docs.size,
    has: (path) => docs.has(path),
    words: (path) => docs.get(path)?.words || 0,
    /** 낱말이 겹치는 노트 → 점수(자기 자신을 1로) */
    scores(path) {
      const out = new Map();
      for (const w of docs.get(path)?.count.keys() || []) {
        const list = posts.get(w);
        if (list.length < 2) continue;
        for (const [p, c] of list) out.set(p, (out.get(p) || 0) + (idf(list.length) * c * (K1 + 1)) / (c + K1 * (1 - B + (B * docs.get(p).len) / avg)));
      }
      const self = Math.max(out.get(path) || 0, 1e-6);
      out.delete(path);
      for (const [p, v] of out) out.set(p, Math.min(1, v / self));
      return out;
    },
  };
}

/** 위 NEAR_POOL 개를 0~1 로 편다. size = 견준 노트 수(목록에 없는 노트는 0점) */
function spread(scores, size) {
  const all = [...scores].sort((a, b) => b[1] - a[1]), top = all.slice(0, NEAR_POOL);
  if (!top.length) return new Map();
  const hi = top[0][1], lo = all.length >= Math.min(NEAR_POOL, size - 1) ? top[top.length - 1][1] : 0;
  return new Map(top.map(([p, v]) => [p, Math.max(0, Math.min(1, (v - lo) / Math.max(hi - lo, 1e-9)))]));
}

/** 비슷한 노트 [{path, score}] 큰 순. sense = 껍데기가 준 [[경로, 코사인], …] 또는 null(낱말만) */
export function nearest(index, path, sense, k = NEAR_K) {
  const word = spread(index.scores(path), index.size), out = new Map();
  const mean = sense?.length ? spread(new Map(sense.filter(([p]) => p !== path && index.has(p))), index.size) : null;
  for (const [p, v] of word) out.set(p, mean ? (1 - SENSE_PART) * v : v);
  if (mean) for (const [p, v] of mean) out.set(p, (out.get(p) || 0) + SENSE_PART * v);
  return [...out].filter(([, v]) => v > 0).sort((a, b) => b[1] - a[1] || (a[0] < b[0] ? -1 : 1)).slice(0, k).map(([p, score]) => ({ path: p, score }));
}

/** 표 세기 → [{key, share, like:[경로]}] 큰 순. keysOf(경로) = 그 노트가 표를 던지는 것들 */
function vote(near, keysOf) {
  const total = near.reduce((a, n) => a + n.score ** 2, 0) || 1, got = new Map();
  for (const n of near) for (const key of keysOf(n.path)) {
    const g = got.get(key) || { key, share: 0, like: [] };
    g.share += n.score ** 2 / total; g.like.push(n.path); got.set(key, g);
  }
  return [...got.values()].sort((a, b) => b.share - a.share);
}

/** 볼트에서 TAG_MIN_NOTES 개 이상 쓴 태그: 소문자 → 보이는 글자 */
export function commonTags(tagsOf, paths) {
  const n = new Map(), shown = new Map();
  for (const p of paths) for (const low of new Set(tagsOf(p).map((t) => { const l = t.toLowerCase(); if (!shown.has(l)) shown.set(l, t); return l; }))) n.set(low, (n.get(low) || 0) + 1);
  return new Map([...shown].filter(([l]) => n.get(l) >= TAG_MIN_NOTES));
}

/**
 * 노트 하나의 분류 제안 — 없으면 null.
 *   folders = [{folder, share}] 셋까지(첫째가 권하는 것), folderSure·tag.sure = 미리 고를 만한가, like = 까닭으로 보일 비슷한 노트
 *   canMove(folder) = 그 폴더로 옮길 수 있나(같은 이름이 이미 있으면 못 옮긴다), tagsOf(경로) = 태그 글자들, tags = commonTags()
 */
export function sortOne(index, path, sense, { tagsOf, tags, canMove }) {
  const near = nearest(index, path, sense), here = dirname(path);
  if (!near.length) return null;
  const solid = near.length >= FEW_NEAR && index.words(path) >= FEW_WORDS; // 글이 거의 없는 노트는 표가 몰려도 믿지 않는다
  const all = vote(near, (p) => (dirname(p) ? [dirname(p)] : []));
  const folders = !all.length || all[0].key === here ? [] : all.filter((f) => f.key !== here && canMove(f.key)).slice(0, 3);
  const mine = new Set(tagsOf(path).map((t) => t.toLowerCase()));
  const tagVotes = vote(near, (p) => new Set(tagsOf(p).map((t) => t.toLowerCase()))).filter((t) => t.share >= TAG_SHOW && tags.has(t.key) && !mine.has(t.key));
  if (!folders.length && !tagVotes.length) return null;
  const like = (folders[0]?.key === all[0]?.key && folders[0]?.like) || tagVotes[0]?.like || near.map((n) => n.path);
  return {
    path, here,
    folders: folders.map((f) => ({ folder: f.key, share: f.share })),
    folderSure: solid && folders.length > 0 && folders[0].key === all[0].key && folders[0].share >= FOLDER_SURE,
    tags: tagVotes.map((t) => ({ tag: tags.get(t.key), share: t.share, sure: solid && t.share >= TAG_SURE })),
    like: like.slice(0, 3),
  };
}

const tagList = (data) => { const v = data.tags ?? data.tag; return Array.isArray(v) ? v.filter((x) => x !== null && x !== undefined).map(String) : typeof v === "string" ? v.split(/[,\s]+/).filter(Boolean) : v === undefined || v === null ? [] : [String(v)]; };
const tagKey = (data) => (data.tags === undefined && data.tag !== undefined ? "tag" : "tags");
const bare = (t) => t.replace(/^#/, "").toLowerCase();
/** 머리말 태그에 더하기 — 이미 있는 것은 그대로 */
export function addTags(text, add) {
  const { data } = parseFrontmatter(text), old = tagList(data), have = new Set(old.map(bare));
  const more = add.filter((t) => !have.has(bare(t)));
  return more.length ? updateFrontmatter(text, tagKey(data), [...old, ...more]) : text;
}
/** 더했던 태그만 빼기(그사이 고친 노트를 되돌릴 때) — 하나도 안 남으면 칸째 뺀다 */
export function dropTags(text, drop) {
  const { data } = parseFrontmatter(text), old = tagList(data), gone = new Set(drop.map(bare)), rest = old.filter((t) => !gone.has(bare(t)));
  return rest.length === old.length ? text : updateFrontmatter(text, tagKey(data), rest.length ? rest : undefined);
}

// ───── 자동 연결 ─────
const JOSA = new Set("은 는 이 가 을 를 의 에 에서 에게 에는 에도 에만 으로 로 으로는 로는 으로도 로도 와 과 와의 과의 도 만 까지 부터 처럼 보다 마다 이나 나 이라 라 이라는 라는 이란 란 이고 이며 이다 입니다".split(" "));
/** 이름 바로 뒤가 낱말의 끝인가 — 뒤에 붙은 한글이 조사면 끝으로 본다("시편 준비를") */
function wordEnds(text, end) {
  const next = text.slice(end, end + 12), run = /^[가-힣]+/.exec(next)?.[0] || "";
  return run ? JOSA.has(run) : !/^[\p{L}\p{N}_]/u.test(next);
}

/**
 * 글에 이름이 그대로 나온 노트 [{path, start, end, name, count, sure}] — 노트마다 한 곳(낱말로 딱 떨어지는 첫 자리)만, 겹치면 긴 이름이 이긴다.
 * targets = [{path, names}], skip = 이미 이어진 노트들
 */
export function namedIn(text, targets, skip = new Set()) {
  const find = mentionFinder(text), owners = new Map(), found = [];
  for (const t of targets) for (const n of t.names) owners.set(n.toLowerCase(), (owners.get(n.toLowerCase()) || 0) + 1);
  for (const t of targets) {
    if (skip.has(t.path)) continue;
    const hits = find(t.names).map((x) => ({ ...x, clean: wordEnds(text, x.end) })).filter((x) => x.clean || x.end - x.start >= 3); // 두 글자 이름이 긴 낱말 속에 든 것은 우연이다
    if (hits.length) found.push({ path: t.path, hits });
  }
  const size = (f) => Math.max(...f.hits.map((x) => x.end - x.start)), taken = [], out = [];
  for (const f of found.sort((a, b) => size(b) - size(a) || (a.path < b.path ? -1 : 1))) {
    const free = f.hits.filter((x) => !taken.some((t) => x.start < t.end && t.start < x.end)), hit = free.find((x) => x.clean) || free[0];
    if (!hit) continue;
    const name = text.slice(hit.start, hit.end);
    for (const x of free) taken.push(x);
    out.push({ path: f.path, start: hit.start, end: hit.end, name, count: free.length, sure: hit.clean && name.length >= 3 && /\p{L}/u.test(name) && owners.get(name.toLowerCase()) === 1 });
  }
  return out.sort((a, b) => a.start - b.start);
}

/** 고른 것을 글에 넣는다. named = namedIn 의 것들, related = 노트 끝 '관련 노트'에 넣을 경로들, linkText(경로) = 링크 글. 자리가 달라졌으면 그것은 건너뛴다 → {text, done:[경로]} */
export function applyLinks(text, named, related, linkText) {
  const done = [];
  let out = text;
  for (const m of [...named].sort((a, b) => b.start - a.start)) {
    if (text.slice(m.start, m.end) !== m.name) continue;
    const to = linkText(m.path), line = text.slice(text.lastIndexOf("\n", m.start - 1) + 1, m.start);
    out = out.slice(0, m.start) + "[[" + to + (to === m.name ? "" : (line.includes("|") ? "\\|" : "|") + m.name) + "]]" + out.slice(m.end); // 표 안에서는 | 가 칸을 나누므로 \|
    done.push(m.path);
  }
  if (related.length) { out = addRelated(out, related.map((p) => `- [[${linkText(p)}]]`)); done.push(...related); }
  return { text: out, done };
}
function addRelated(text, lines) {
  const nl = text.includes("\r\n") ? "\r\n" : "\n", masked = maskCode(text);
  const head = [...masked.matchAll(/^(#{1,6})[ \t]+(.*?)[ \t]*\r?$/gm)], at = head.findLastIndex((m) => m[2] === RELATED);
  if (at < 0) return text.trimEnd() + (text.trim() ? nl + nl : "") + `## ${RELATED}${nl}${nl}` + lines.join(nl) + nl;
  const end = head[at + 1]?.index ?? text.length, sect = text.slice(0, end).trimEnd(), rest = text.slice(end);
  const empty = sect.length <= head[at].index + head[at][0].trimEnd().length;
  return sect + (empty ? nl + nl : nl) + lines.join(nl) + nl + (rest ? nl + rest : "");
}

/** 되돌릴 때 옮긴 자리를 맞추는 데 쓴다 */
export const movedTo = (path, folder) => (folder ? folder + "/" : "") + basename(path);
