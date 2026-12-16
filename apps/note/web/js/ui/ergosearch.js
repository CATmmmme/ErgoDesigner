// 한 곳에서 찾기의 노트 몫(R0726 연동 3단계, ErgoDesigner docs/연동.md §4): 껍데기(`ergo_search`)가 이 탭에 `window.__ergoSearch(q, token, limit)` 로 묻고,
// 이 탭은 이미 메모리에 있는 `VaultIndex.search`(낱말 모두·"구절"·-빼기·tag:·path:·file:)를 돌려 `__ergo.report("search_hits", {token, …})` 로 답한다. 색인을 따로 만들지 않는다.
// 링크 글자(`ergo://note/…?vault=…`)는 껍데기가 만든다 — 여기는 경로·제목·잘라 본 줄·수정일만 낸다(링크 글자 규칙이 껍데기 한 곳이게). ErgoDesigner 탭 안(`window.__ergo`)에서만 일한다.
import { embedded } from "../host.js";
import { noteLabel } from "./ergolink.js";

/** 껍데기가 limit 을 안 주었을 때 · 줄 한 칸에 보일 글자 수 */
export const DEFAULT_LIMIT = 50;
const SNIPPET_BEFORE = 30;
const SNIPPET_AFTER = 60;
const MAX_QUERY = 200;

/** 수정 시각(밀리초 또는 초) → YYYY-MM-DD, 모르면 "" */
export function whenOf(mtime) {
  const n = Number(mtime);
  if (!Number.isFinite(n) || n <= 0) return "";
  const ms = n < 1e11 ? n * 1000 : n;
  const d = new Date(ms);
  return Number.isNaN(d.getTime()) ? "" : d.toISOString().slice(0, 10);
}

/** 찾은 줄에서 낱말 둘레만 잘라 한 줄로(앞뒤가 잘리면 …) */
export function snippetOf(m) {
  if (!m || typeof m.text !== "string") return "";
  const s = Math.max(0, m.start - SNIPPET_BEFORE), e = Math.min(m.text.length, m.end + SNIPPET_AFTER);
  return (s > 0 ? "…" : "") + m.text.slice(s, e).replace(/\s+/g, " ").trim() + (e < m.text.length ? "…" : "");
}

/** 색인에서 찾아 껍데기가 받을 줄로 바꾼다: [{path, title, snippet, when}] — 노트(.md)·캔버스 모두 `VaultIndex.search` 가 정한 순서 그대로 */
export function noteHits(index, query, limit = DEFAULT_LIMIT) {
  const q = String(query ?? "").slice(0, MAX_QUERY).trim();
  const n = Math.max(0, Math.min(Number(limit) || DEFAULT_LIMIT, 200));
  if (!q || !n) return [];
  // 앱이 색인에 안 넣는 꾸미는 홈 노트(.odyssey/)·휴지통(.trash/)은 혹시 들어 있어도 뺀다 — 걸러내는 만큼 여유로 더 받는다
  return index.search(q, n + 8).filter((r) => !r.path.startsWith(".odyssey/") && !r.path.startsWith(".trash/") && !r.path.startsWith(".ergo/")).slice(0, n).map((r) => ({
    path: r.path,
    title: noteLabel(r.path),
    snippet: snippetOf(r.matches && r.matches[0]),
    when: whenOf(index.files.get(r.path)?.mtime),
  }));
}

/** `window.__ergoSearch(q, token, limit)` 를 세운다. 단독판(`window.__ergo` 없음)이면 아무것도 안 하고 false.
 *  `__ergoLink` 와 달리 대기열이 없다 — 껍데기는 이 탭이 '준비'(앱 첫 화면이 그려진 뒤, tabs.json `ready_selector`)를 알린 뒤에만 묻고, 그때는 볼트·색인이 서 있다. 그 전에 오면 "볼트가 열려 있지 않아요" 로 답한다. */
export function installErgoSearch(w, state) {
  if (!embedded(w)) return false;
  w.__ergoSearch = (q, token, limit) => answerErgoSearch(w, state, q, token, limit);
  return true;
}

/** 껍데기에 답한다. 볼트가 없거나 색인이 없으면 빈 답과 까닭, 오류도 답으로(껍데기가 '응답 없음' 이 아니라 오류 글을 보이게). */
export function answerErgoSearch(w, state, q, token, limit) {
  let out;
  try {
    out = state.vault && state.index ? { items: noteHits(state.index, q, limit), vault: state.meta?.name ?? null } : { items: [], note: "볼트가 열려 있지 않아요" };
  } catch (e) {
    out = { items: [], error: String((e && e.message) || e) };
  }
  return Promise.resolve(w.__ergo.report("search_hits", { token, ...out })).catch(() => {});
}
