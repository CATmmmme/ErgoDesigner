// 뜻 찾기(R0740)를 노트 안 찾기에 붙이는 얇은 층(R0747, ErgoDesigner docs/연동.md §19).
// 껍데기 명령 `ergo_sense_notes`(볼트 전체)·`ergo_sense_doc`(이 노트 안)를 부르고, 어떤 경우에도 던지지 않는다 — 단독판(`window.__ergo` 없음)·모델 없음·오류·늦음은 모두 "뜻 줄 없음"(null)이라 글자 결과만 보인다.
import { embedded } from "./host.js";

/** 뜻 줄 최대 수 — 글자 결과는 줄이지 않고, 뜻만 맞은 줄은 이만큼만 덧붙인다 */
export const SENSE_ROWS = 8;
const MAX_QUERY = 200;

const call = async (w, cmd, args) => {
  if (!embedded(w) || typeof w.__ergo?.invoke !== "function") return null;
  try { return await w.__ergo.invoke(cmd, args); } catch { return null; }
};

/** 볼트 전체: 질문과 뜻이 가까운 노트 줄 [{path, title, snippet, line, cos}] — 뜻 찾기를 못 쓰면 null(까닭을 알릴 일이 아니다) */
export async function senseNotes(q, { limit = SENSE_ROWS, w = globalThis } = {}) {
  const s = String(q ?? "").trim().slice(0, MAX_QUERY);
  if (!s) return null;
  const r = await call(w, "ergo_sense_notes", { q: s, limit });
  const st = r && r.sense && r.sense.status;
  if (!r || (st !== "ok" && st !== "partial") || !Array.isArray(r.hits)) return null;
  const hits = r.hits.filter((h) => h && typeof h.path === "string");
  hits.partial = st === "partial"; // 뜻 색인이 아직 도는 중 — 화면이 '뜻 색인 중' 작은 표시를 보인다(R0747 결함 15)
  return hits;
}

/** 노트마다 뜻이 가까운 노트 {경로: [[경로, 코사인], …]} — 못 쓰면 null(자동 연결·자동 분류가 낱말만으로 제안한다) */
export async function nearNotes(paths, { limit = 50, w = globalThis } = {}) {
  const r = await call(w, "ergo_note_near", { paths, limit });
  return r && r.status === "ok" && r.near && typeof r.near === "object" ? r.near : null;
}

/** 이 노트 안: 뜻이 가까운 문단 [{line, snippet, cos}](line 은 0 부터 센 줄) — 못 쓰면 null */
export async function senseDoc(q, text, { limit = 20, w = globalThis } = {}) {
  const s = String(q ?? "").trim().slice(0, MAX_QUERY);
  if (!s || typeof text !== "string") return null;
  const r = await call(w, "ergo_sense_doc", { q: s, text, limit });
  if (!r || r.status !== "ok" || !Array.isArray(r.hits)) return null;
  return r.hits.filter((h) => h && Number.isInteger(h.line)).sort((a, b) => a.line - b.line);
}

/** 글자 결과(경로 목록)에 뜻 줄을 섞는다: 글자 줄은 그대로 두고 뜻으로도 맞은 노트에는 '글자·뜻', 뜻만 맞은 노트는 뒤에 '뜻' 으로. → {textKinds:Map(path→'글자'|'글자·뜻'), extra:[sense hit]} */
export function mergeNoteHits(textPaths, senseHits) {
  const set = new Set(senseHits.map((h) => h.path));
  const textKinds = new Map(textPaths.map((p) => [p, set.has(p) ? "글자·뜻" : "글자"]));
  const seen = new Set(textPaths), extra = [];
  for (const h of senseHits) if (!seen.has(h.path)) { seen.add(h.path); extra.push(h); }
  return { textKinds, extra: extra.slice(0, SENSE_ROWS) };
}
