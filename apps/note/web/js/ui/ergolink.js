// 앱 사이 링크(R0726 연동 1단계, ErgoDesigner docs/연동.md §1·§2): `ergo://note|pad|hub/…` 를 누르면 껍데기가 그 탭의 원래 자리로 건너가게 하고(`ergo_open`),
// 껍데기가 이 탭으로 링크를 건네면(`window.__ergoLink({path, heading})`) 그 노트·제목을 연다. ErgoDesigner 탭 안(`window.__ergo` 가 있을 때)에서만 일한다 —
// 단독판에서는 링크가 그냥 글자이고 [링크 복사] 도 없다. 링크 글자는 껍데기의 `ergo_link_of` 만 만든다(여기서 퍼센트 부호화·정규화를 되풀이하지 않는다).
import { embedded } from "../host.js";

const ERGO_A = "a.ergo-link, a[href^='ergo:' i]";

/** 마크다운 링크 한 줄: `[이름](링크)` 또는 이름표가 있으면 `[이름](링크 "이름표")`. 이름의 마크다운 기호(`\ [ ] * ` $ = ~ _`)는 이스케이프한다 */
export function mdLink(label, uri, title) {
  const esc = String(label).replace(/[\\[\]*`$=~_]/g, "\\$&").replace(/\s+/g, " ").trim() || "링크";
  const t = title ? ` "${String(title).replace(/["\\]/g, "\\$&")}"` : "";
  return `[${esc}](${uri}${t})`;
}

/** `mdLink` 가 붙인 이스케이프를 되돌린다 — 링크 이름 속 `\\ [ ] * ` $ = ~ _` 앞의 `\\` 만 걷는다(그 밖의 `\\` 는 글자 그대로) */
export function unescapeLabel(escaped) {
  return String(escaped).replace(/\\([\\[\]*`$=~_])/g, "$1");
}

/** 노트 경로의 이름(폴더·.md 뺀 것) */
export function noteLabel(path) {
  return String(path).split("/").pop().replace(/\.md$/i, "");
}

/** 줄이 제목 줄이면 그 제목 글(앞 `#`·뒤 `#` 뺌), 아니면 null */
export function headingOf(line) {
  const m = /^\s{0,3}#{1,6}[ \t]+(.*?)(?:[ \t]+#+)?[ \t]*$/.exec(String(line));
  return m && m[1] ? m[1] : null;
}

/** `__ergoLink` 를 부팅 전에 세워 두고(껍데기가 탭이 '준비'를 알리기 전에 보낼 수도 있다) 앱이 준비되면 쌓인 것을 한꺼번에 처리한다.
 *  단독판(`embedded` 아님)이면 null. 돌려주는 `ready(fn)` 이후로는 바로 처리한다. */
export function installErgoLinkQueue(w = globalThis) {
  if (!embedded(w)) return null;
  const queue = [];
  let handler = null;
  w.__ergoLink = (v) => { if (handler) handler(v); else queue.push(v); };
  return { ready(fn) { handler = fn; for (const v of queue.splice(0)) fn(v); } };
}

/** 문서 전체에서 `ergo://` 링크 누름을 받는다(새 창으로 열리지 않게 늘 막는다). 껍데기 안이면 `ergo_open`, 아니면 아무 일도 안 한다. toast(글, 종류) 로 실패를 알린다.
 *  `card`(2단계)가 있으면 패드·허브 조각은 바로 건너가지 않고 `card(a, uri, app)` 로 값 카드를 먼저 띄운다 — 카드의 [열기] 가 건너간다. 노트 조각은 늘 바로 건너간다. */
export function installErgoLinkClicks(w, toast, { card } = {}) {
  const doc = w.document;
  if (embedded(w)) doc.documentElement.dataset.ergoEmbedded = "1"; // CSS 가 링크 조각 모양을 이 표시 아래에서만 건다
  doc.addEventListener("click", (e) => {
    const a = e.target && e.target.closest ? e.target.closest(ERGO_A) : null;
    if (!a) return;
    e.preventDefault();
    e.stopPropagation();
    if (!embedded(w)) return;
    openErgoUri(w, toast, a.dataset.ergo || a.getAttribute("href"), a, card);
  }, true);
}

/** 링크 하나를 연다(단독판이면 false 로 조용히 그만둔다) — 패드·허브 조각은 `card` 가 있으면 값 카드를 먼저, 그 밖은 바로 `ergo_open`. `a` 는 카드를 놓을 자리(요소 또는 {dataset, getAttribute, textContent, getBoundingClientRect}) */
export function openErgoUri(w, toast, uri, a, card) {
  if (!embedded(w)) return false; // 단독판(폰 노트 등)에는 껍데기가 없다 — 던지지 않고 아무것도 안 한다(R0746 결함 찾기 1회차 4번)
  const app = a.dataset?.ergoApp || (/^ergo:\/\/(\w+)\//i.exec(uri) || [])[1]?.toLowerCase();
  if (card && (app === "pad" || app === "hub")) { card(a, uri, app); return true; }
  Promise.resolve(w.__ergo.invoke("ergo_open", { uri })).catch((err) => toast(`링크를 열지 못했어요: ${(err && err.message) || err}`, "warn", 6000));
  return true;
}

/** 편집기 안의 `[이름](ergo://…)` 글자를 눌렀을 때(R0746 가8): 글 속 링크는 요소가 없어 카드 자리용 가짜 앵커를 만든다. rect() 는 글자 자리의 화면 좌표 */
export function ergoTextAnchor(uri, label, rect) {
  return { dataset: { ergo: uri }, getAttribute: () => uri, textContent: label, getBoundingClientRect: rect, focus() {}, isConnected: false };
}

/** 나무·빠른 열기에서 `.odpad`·`.odboard` 를 눌렀을 때(R0746 가7): 그 파일이 볼트 패드 폴더 안이면 껍데기가 패드 탭에서 열게 하고 true.
 *  폴더 밖 파일·패드 폴더 미설정이면 false(노트가 지금처럼 파일 카드를 보인다). 진짜 실패는 toast 로 알리고 false — 파일 카드로 되돌아간다. 경로는 껍데기가 패드 폴더와 견주므로 전체 경로(vault._abs)를 준다. */
export async function openPadFile(w, vault, path, toast) {
  if (!/\.(odpad|odboard)$/i.test(String(path)) || typeof vault?._abs !== "function") return false;
  try {
    return (await w.__ergo.invoke("ergo_open_pad_file", { path: vault._abs(path) })) === true;
  } catch (err) {
    toast?.(`패드 탭에서 열지 못했어요: ${(err && err.message) || err}`, "warn", 6000);
    return false;
  }
}

/** [링크 복사] 에 쓸 링크 글자를 껍데기에서 받는다. 단독판이면 null */
export async function linkOf(w, path, heading, vault) {
  if (!embedded(w)) return null;
  return w.__ergo.invoke("ergo_link_of", { path, region: heading || null, vault: vault || null });
}

/** 링크의 볼트 이름이 지금 볼트와 맞는가 — 이름 없는 옛 꼴 링크는 맞는 것으로 본다(지금 볼트로 연다, 연동.md §11). 앞뒤 공백을 떼고 NFC·NFD 구별 없이 견준다 */
export const sameVault = (want, have) => !want || String(want).trim().normalize("NFC") === String(have ?? "").trim().normalize("NFC");

/** 링크를 열지 정한다. 볼트 이름은 기기마다·폴더 이름 따라 바뀌는 불안정한 이름이라, 이름이 달라도 지금 볼트에 그 경로가 있으면 열고 작게 알린다. 경로가 없을 때만 다른 볼트로 안내한다 */
export function ergoOutcome(want, have, found) {
  const same = sameVault(want, have);
  if (found) return { open: true, note: same ? null : `링크를 만든 볼트(${want})와 지금 볼트 이름이 달라요` };
  return { open: false, note: same ? null : `다른 볼트(${want})의 노트예요. 그 볼트를 연 뒤에 다시 눌러 주세요.` };
}

/** 볼트 안 경로를 NFC·NFD 구별 없이 찾아 실제 이름을 돌려준다(없으면 null). files 는 경로를 키로 하는 Map */
export function findNote(files, path) {
  if (files.has(path)) return path;
  const nfc = path.normalize("NFC");
  for (const f of files.keys()) if (f.normalize("NFC") === nfc) return f;
  return null;
}
