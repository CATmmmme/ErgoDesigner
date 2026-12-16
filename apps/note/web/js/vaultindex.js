// 볼트 색인: 링크·백링크·태그·검색·그래프 입력. 노트 글은 메모리에 둔다(1차).
import { parseNote, makeResolver, findMentions, noteName, extname, basename, maskCode } from "./links.js";
import { parseCanvas, canvasFileRefs } from "./jsoncanvas.js";

export const TEXT_EXT = new Set(["md", "canvas", "txt", "json", "css", "csv"]);

export function isNote(p) { return extname(p) === "md"; }
export function isCanvas(p) { return extname(p) === "canvas"; }

/** 퍼지 맞추기: 순서대로 다 나오면 점수(클수록 잘 맞음), 아니면 -1 */
export function fuzzyScore(query, text) {
  const q = query.toLowerCase().replace(/\s+/g, "");
  const t = text.toLowerCase();
  if (!q) return 0;
  const direct = t.indexOf(q);
  if (direct >= 0) return 1000 - direct * 2 - t.length * 0.1 + (direct === 0 || /[\s/_-]/.test(t[direct - 1]) ? 200 : 0);
  let ti = 0, score = 0, run = 0;
  for (const ch of q) {
    const f = t.indexOf(ch, ti);
    if (f < 0) return -1;
    run = f === ti ? run + 1 : 0;
    score += 10 + run * 5 - Math.min(9, f - ti);
    ti = f + 1;
  }
  return score - t.length * 0.1;
}

/** 꾸미는 홈 노트(사용자 2026-10-25, pages/homespec.js HOME_PATH) — 앱 화면 전용이라 찾기·링크·그래프에서 뺀다 */
const APP_HOME = ".odyssey/home.md";

/** 검색어를 갈래별로 나눈다(소문자): 낱말·"구절"(모두 들어 있어야), -빼기, tag:#이름 또는 #이름, path:폴더, file:이름.
 *  찾기와 찾은 글 강조(`findterms.js`)가 같은 규칙을 쓰도록 한 곳에 둔다(R0745). */
export function parseQuery(query) {
  const terms = [], neg = [], tags = [], paths = [], files = [];
  const re = /(-?)(?:(tag|path|file):)?("([^"]*)"|\S+)/gi;
  let m;
  while ((m = re.exec(query))) {
    const val = (m[4] !== undefined ? m[4] : m[3]).toLowerCase();
    if (!val) continue;
    const op = (m[2] || "").toLowerCase();
    if (op === "tag" || !op && val.startsWith("#") && val.length > 1 && m[4] === undefined) tags.push({ v: val.replace(/^#/, ""), neg: !!m[1] });
    else if (op === "path") paths.push({ v: val, neg: !!m[1] });
    else if (op === "file") files.push({ v: val, neg: !!m[1] });
    else if (m[1]) neg.push(val); else terms.push(val);
  }
  return { terms, neg, tags, paths, files };
}

export class VaultIndex {
  constructor() {
    this.files = new Map(); // 경로 → {path, kind, mtime, size}
    this.notes = new Map(); // 경로 → {text, parsed}
    this.resolver = makeResolver([]);
    this.version = 0;
    this._linkCache = new Map();
    this._back = null; // 역링크: 대상 경로 -> Map(출발 노트 -> 링크 목록)
    this._outTargets = new Map(); // 출발 노트 -> 이 노트가 넣은 대상 경로 Set
  }

  setFiles(list) {
    const next = new Map(list.filter((f) => f.kind === "file").map((f) => [f.path, f]));
    // 경로가 그대로면(수정 시각만 바뀜) 해석기·역링크를 다시 만들지 않는다 — 대형 볼트에서 동기화·감시마다 전체 다시 만들던 것
    const samePaths = next.size === this.files.size && [...next.keys()].every((p) => this.files.has(p));
    this.files = next;
    this.folders = list.filter((f) => f.kind === "folder").map((f) => f.path);
    for (const p of [...this.notes.keys()]) if (!this.files.has(p)) this.notes.delete(p);
    if (!samePaths) this._refreshResolver();
  }

  /** 감시가 알려 준 경로와 그 stat(없으면 null)으로 고칠 것만 — 폴더가 끼거나 새 폴더 안이면 null(전체 목록으로) */
  planWatch(paths, stats) {
    const folders = new Set(this.folders || []), up = [], gone = [];
    for (let i = 0; i < paths.length; i++) {
      const p = paths[i], st = stats[i];
      if (folders.has(p) || (st && st.kind !== "file")) return null;
      const dir = p.includes("/") ? p.slice(0, p.lastIndexOf("/")) : "";
      if (st) { if (dir && !folders.has(dir)) return null; up.push({ path: p, ...st }); }
      else if (this.files.has(p)) gone.push(p);
    }
    return { up, gone };
  }

  addFile(entry) { this.applyFiles([entry], []); }

  removeFile(path) { this.applyFiles([], [path]); }

  /** 지울 것·더할 것을 다 반영한 뒤 해석기는 한 번만 다시 만든다(감시 이벤트 묶음) */
  applyFiles(up, gone) {
    let changed = gone.length > 0;
    for (const p of gone) {
      this.files.delete(p);
      this.notes.delete(p);
      this._outTargets.delete(p);
    }
    for (const f of up) {
      if (!this.files.has(f.path)) changed = true;
      this.files.set(f.path, f);
    }
    if (changed) this._refreshResolver();
  }

  _refreshResolver() {
    this.resolver = makeResolver([...this.files.keys()].filter((p) => p !== APP_HOME)); // 홈 노트는 [[링크]]로 안 잡힘
    this.version++;
    this._linkCache.clear();
    this._nfc = null;
    this._back = null; // 파일 목록이 바뀌면 해석이 달라질 수 있어 다음 조회 때 다시 만든다
  }

  /** 볼트 기준 경로 그대로(NFC·NFD 구별 없이) 있는 파일의 실제 경로, 없으면 null — `[[이름]]` 해석과 달리 이름만 같은 다른 폴더 파일로 넘어가지 않는다 */
  _exactPath(path) {
    if (!this._nfc) { this._nfc = new Map(); for (const p of this.files.keys()) this._nfc.set(p.normalize("NFC"), p); }
    return this._nfc.get(String(path).normalize("NFC")) ?? null;
  }

  _backAdd(src) {
    const targets = new Set();
    const ergo = (this.notes.get(src)?.parsed.ergoLinks || []).map((l) => ({ ...l, resolved: this._exactPath(l.target) })); // ergo://note/ 링크도 백링크로 센다(R0746 가8)
    for (const l of [...this.links(src), ...ergo]) {
      if (!l.resolved || l.resolved === src) continue;
      let m = this._back.get(l.resolved);
      if (!m) this._back.set(l.resolved, (m = new Map()));
      let arr = m.get(src);
      if (!arr) m.set(src, (arr = []));
      arr.push(l);
      targets.add(l.resolved);
    }
    this._outTargets.set(src, targets);
  }

  _backRemove(src) {
    const targets = this._outTargets.get(src);
    if (!targets) return;
    for (const t of targets) {
      const m = this._back.get(t);
      if (m) { m.delete(src); if (!m.size) this._back.delete(t); }
    }
    this._outTargets.delete(src);
  }

  _ensureBack() {
    if (this._back) return this._back;
    this._back = new Map();
    this._outTargets = new Map();
    for (const src of this.notes.keys()) this._backAdd(src);
    return this._back;
  }

  setNote(path, text) {
    let parsed;
    if (isCanvas(path)) {
      let refs = [];
      try { refs = canvasFileRefs(parseCanvas(text)); } catch { /* 망가진 캔버스는 링크 없음 */ }
      parsed = { links: refs.map((r) => ({ kind: "canvas", target: r.file, subpath: r.subpath, embed: true })), tags: [], headings: [], aliases: [], frontmatter: { data: {} } };
    } else parsed = parseNote(text);
    if (this._back) this._backRemove(path);
    this.notes.set(path, { text, parsed, _low: null });
    this._linkCache.delete(path);
    if (this._back) this._backAdd(path); // 바뀐 노트분만 역링크를 고친다
  }

  /** 소문자 본문(검색용, 처음 쓸 때 만들고 노트가 바뀔 때까지 둔다) */
  lowText(path) {
    const n = this.notes.get(path);
    if (!n) return "";
    if (n._low === null || n._low === undefined) n._low = n.text.toLowerCase();
    return n._low;
  }

  resolve(target, from) {
    return this.resolver.resolve(target, from);
  }

  /** 이 노트의 링크를 해석한 결과(캐시) */
  links(path) {
    if (this._linkCache.has(path)) return this._linkCache.get(path);
    const n = this.notes.get(path);
    const out = n ? n.parsed.links.map((l) => ({ ...l, resolved: l.target ? this.resolve(l.target, path) : path })) : [];
    this._linkCache.set(path, out);
    return out;
  }

  outgoing(path) {
    const map = new Map();
    for (const l of this.links(path)) {
      if (!l.target) continue;
      const key = l.resolved || "?" + l.target.toLowerCase();
      if (!map.has(key)) map.set(key, { target: l.target, resolved: l.resolved, count: 0 });
      map.get(key).count++;
    }
    return [...map.values()].sort((a, b) => (!!b.resolved - !!a.resolved) || a.target.localeCompare(b.target));
  }

  lineAt(text, offset) {
    const s = text.lastIndexOf("\n", offset - 1) + 1;
    let e = text.indexOf("\n", offset);
    if (e < 0) e = text.length;
    return { line: text.slice(0, s).split("\n").length - 1, text: text.slice(s, e) };
  }

  backlinks(path) {
    const out = [];
    const m = this._ensureBack().get(path);
    if (!m) return out;
    for (const [src, hits] of m) {
      const n = this.notes.get(src);
      if (!n || src === path) continue;
      out.push({ source: src, count: hits.length, lines: hits.slice(0, 5).map((l) => (l.start >= 0 && l.start !== undefined ? this.lineAt(n.text, l.start) : { line: 0, text: "(캔버스 카드)" })) });
    }
    return out.sort((a, b) => a.source.localeCompare(b.source));
  }

  unlinkedMentions(path) {
    const n = this.notes.get(path);
    const names = [noteName(path), ...(n ? n.parsed.aliases : [])].filter((x) => x.length >= 2);
    const key = names.join("\0"), out = [];
    for (const [src, m] of this.notes) {
      if (src === path || isCanvas(src)) continue;
      // 노트 객체에 이름·별칭별 결과를 둔다 — setNote 는 새 객체를 넣고 removeFile 은 지우므로 본문·경로가 바뀌면 다시 센다
      const cache = m._mentions || (m._mentions = new Map());
      let hit = cache.get(key);
      if (hit === undefined) {
        const hits = findMentions(m.text, names);
        hit = hits.length ? { source: src, count: hits.length, lines: hits.slice(0, 5).map((h) => ({ ...this.lineAt(m.text, h.start), start: h.start, end: h.end })) } : null;
        if (cache.size >= 8) cache.delete(cache.keys().next().value); // 노트마다 최근 대상 8개만
        cache.set(key, hit);
      }
      if (hit) out.push(hit);
    }
    return out.sort((a, b) => a.source.localeCompare(b.source));
  }

  /** 태그 → 수 (중첩 태그 a/b 는 a 에도 센다) */
  tagCounts() {
    const counts = new Map();
    for (const [, n] of this.notes) {
      const seen = new Set();
      for (const t of n.parsed.tags) {
        const parts = t.tag.split("/");
        for (let i = 1; i <= parts.length; i++) {
          const key = parts.slice(0, i).join("/");
          const low = key.toLowerCase();
          if (seen.has(low)) continue;
          seen.add(low);
          const cur = counts.get(low) || { tag: key, count: 0 };
          cur.count++;
          counts.set(low, cur);
        }
      }
    }
    return [...counts.values()].sort((a, b) => a.tag.localeCompare(b.tag));
  }

  hasTag(path, tag) {
    const n = this.notes.get(path);
    if (!n) return false;
    const t = tag.toLowerCase().replace(/^#/, "");
    return n.parsed.tags.some((x) => { const l = x.tag.toLowerCase(); return l === t || l.startsWith(t + "/"); });
  }

  /** 검색어: 낱말(모두 들어 있어야), "구절", -빼기, tag:#이름 또는 #이름, path:폴더, file:이름 */
  search(query, limit = 200) {
    const { terms, neg, tags, paths, files } = parseQuery(query);
    if (!terms.length && !tags.length && !paths.length && !files.length && !neg.length) return [];
    const out = [];
    for (const [path, n] of this.notes) {
      const lowPath = path.toLowerCase();
      if (paths.some((p) => lowPath.includes(p.v) === p.neg)) continue;
      if (files.some((f) => basename(lowPath).includes(f.v) === f.neg)) continue;
      if (tags.some((t) => this.hasTag(path, t.v) === t.neg)) continue;
      const low = this.lowText(path);
      const name = noteName(path).toLowerCase();
      if (terms.some((t) => !low.includes(t) && !name.includes(t))) continue;
      if (neg.some((t) => low.includes(t) || name.includes(t))) continue;
      const matches = [];
      if (terms.length) {
        // 줄을 모두 나누지 않고 낱말이 나온 자리의 줄만 꺼낸다(소문자 본문과 원문 길이가 같을 때 자리 공유)
        const sameLen = low.length === n.text.length;
        const hitsAt = [];
        for (const t of terms) {
          let i = low.indexOf(t), c = 0;
          while (i >= 0 && c < 5) { hitsAt.push([i, t.length]); c++; i = low.indexOf(t, i + t.length); }
        }
        hitsAt.sort((x, y) => x[0] - y[0]);
        const seenLine = new Set();
        let lineNo = 0, scanned = 0;
        for (const [pos, len] of hitsAt) {
          if (matches.length >= 5) break;
          const s0 = low.lastIndexOf("\n", pos - 1) + 1;
          if (seenLine.has(s0)) continue;
          seenLine.add(s0);
          for (let k = low.indexOf("\n", scanned); k >= 0 && k < s0; k = low.indexOf("\n", k + 1)) { lineNo++; scanned = k + 1; }
          let e0 = low.indexOf("\n", pos);
          if (e0 < 0) e0 = low.length;
          if (sameLen) matches.push({ line: lineNo, text: n.text.slice(s0, e0), start: pos - s0, end: pos - s0 + len });
          else {
            const line = n.text.split("\n")[lineNo] || "";
            const i = Math.max(0, line.toLowerCase().indexOf(low.slice(pos, pos + len)));
            matches.push({ line: lineNo, text: line, start: i, end: i + len });
          }
        }
      }
      const score = (terms.some((t) => name.includes(t)) ? 100 : 0) + matches.length;
      out.push({ path, matches, score, total: terms.reduce((s, t) => s + countOf(low, t), 0) });
    }
    return out.sort((a, b) => b.score - a.score || a.path.localeCompare(b.path)).slice(0, limit);
  }

  /** 빠른 이동·[[ 자동 완성 후보 */
  suggest(query, limit = 50, kinds = "notes") {
    const out = [];
    for (const [path, f] of this.files) {
      if (kinds === "notes" && !isNote(path) && !isCanvas(path)) continue;
      if (path === APP_HOME) continue; // 꾸미는 홈 노트는 빠른 이동·자동 완성에 안 보임
      const name = isNote(path) ? noteName(path) : basename(path);
      let s = Math.max(fuzzyScore(query, name), fuzzyScore(query, path) - 50);
      let alias = null;
      const n = this.notes.get(path);
      if (n) for (const a of n.parsed.aliases) { const sa = fuzzyScore(query, a); if (sa > s) { s = sa; alias = a; } }
      if (s >= 0) out.push({ path, name, alias, score: s + (f.mtime || 0) / 1e13 });
    }
    return out.sort((a, b) => b.score - a.score).slice(0, limit);
  }

  graphInput() {
    const notes = new Map();
    for (const [p, n] of this.notes) notes.set(p, { links: this.links(p), tags: n.parsed.tags.map((t) => t.tag) });
    return { notes, files: [...this.files.keys()] };
  }

  /** 노트 이름이 바뀔 때 고칠 노트 목록 */
  notesLinkingTo(paths) {
    const set = new Set(paths);
    const out = [];
    const back = this._ensureBack();
    const seen = new Set();
    for (const p of set) for (const src of (back.get(p) || new Map()).keys()) if (!seen.has(src)) { seen.add(src); out.push(src); }
    return out;
  }
}

function countOf(hay, needle) {
  let c = 0;
  for (let i = hay.indexOf(needle); i >= 0; i = hay.indexOf(needle, i + needle.length)) c++;
  return c;
}

export { maskCode };
