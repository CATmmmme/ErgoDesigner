// 앱 사이 링크(R0726 연동 1단계, ErgoDesigner docs/연동.md §1·§2) — ErgoDesigner 안(`embedded`)에서만 일한다. 단독판·안드로이드에서는 링크가 그냥 글자이고 [링크 복사] 도 없다.
//   · `window.__ergoLink({kind, id})` — 껍데기가 `ergo://hub/<종류>/<id>` 를 건넬 때. 부팅 전에도 올 수 있어(탭 '준비'가 화면 틀만 보고 알려진다) 일찍 세워 대기열에 쌓고 부팅이 끝나면 처리한다.
//   · 메모 카드의 `[이름](ergo://…)` 를 누르면 `ergo_open`. · 할 일 메뉴 [링크 복사] 는 `ergo_link_of` 가 만든 글자를 `[할 일: 제목](링크)` 로 복사한다. 링크 글자 규칙은 껍데기만 안다.
import { copyText } from "./api.js";
import { embedded, shellInvoke } from "./host.js";
import { say } from "./status.js";

export const HUB_KINDS = { task: "할 일", memo: "메모", meeting: "회의", schedule: "일정" };

/** `ergo://app/…` 링크의 앱(note|pad|hub), 아니면 null */
export const ergoApp = (uri) => (/^ergo:\/\/(note|pad|hub)\//i.exec(String(uri)) || [])[1]?.toLowerCase() ?? null;

/** `__ergoLink` 대기열을 세운다 — 단독판이면 null. 돌려주는 `ready(fn)` 이후로는 바로 처리 */
export function installErgoLink(w = window) {
  if (!embedded) return null;
  const queue = [];
  let handler = null;
  w.__ergoLink = (v) => { if (handler) handler(v); else queue.push(v); };
  return { ready(fn) { handler = fn; for (const v of queue.splice(0)) fn(v); } };
}

/** 마크다운 링크 한 줄 `[이름](링크)` — 이름의 `[ ] \` 는 이스케이프, 줄바꿈은 공백 */
export function mdLink(label, uri) {
  const esc = String(label).replace(/[\\[\]]/g, "\\$&").replace(/\s+/g, " ").trim() || "링크";
  return `[${esc}](${uri})`;
}

/** 링크를 눌렀을 때 — 껍데기가 그 탭으로 건너간다. 실패(껍데기가 거절·패드 폴더 미설정 …)는 상태 줄에 알린다 */
export function openErgoUri(uri) {
  return shellInvoke("ergo_open", { uri }).catch((e) => say(`링크를 열지 못했습니다 — ${(e && e.message) || e}`, "warn"));
}

/** 허브 항목 하나의 링크를 복사한다(할 일 메뉴 [링크 복사]). 항목 종류·id·이름표를 받는다 */
export async function copyHubLink(kind, id, title) {
  let uri;
  try { uri = await shellInvoke("ergo_link_of", { path: `${kind}/${id}`, region: null }); }
  catch (e) { say(`링크를 만들지 못했습니다 — ${(e && e.message) || e}`, "warn"); return false; }
  const md = mdLink(`${HUB_KINDS[kind] || kind}: ${title || id}`, uri);
  if (await copyText(md)) { say(`링크를 복사했습니다 — 노트·패드에 붙여 넣으면 이 ${HUB_KINDS[kind] || "항목"}으로 돌아옵니다`, "ok"); return true; }
  return false;
}

/** 앱 이름표(할 일 붙임 목록의 앞 글자) */
export const linkAppName = (uri) => ({ note: "노트", pad: "패드", hub: "허브" }[ergoApp(uri)] || "링크");

/** 붙여넣은 글에서 링크를 읽는다 — `[이름](ergo://… "이름표")` 또는 날 `ergo://…` 한 줄. 모양이 아니면 null. 끝까지 검사하는 곳은 껍데기(`ergo_open`)이고 여기는 모양만 본다 */
export function parseLinkText(text) {
  const t = String(text ?? "").trim();
  const m = /^\[((?:\\.|[^\]\\])*)\]\((ergo:\/\/(?:note|pad|hub)\/[^\s)]+)(?:\s+"(?:\\.|[^"\\])*")?\)$/i.exec(t);
  const uri = m ? m[2] : /^ergo:\/\/(?:note|pad|hub)\/\S+$/i.test(t) ? t : null;
  if (!uri || /[\u0000-\u001f\u007f]/.test(uri)) return null;
  const label = m ? m[1].replace(/\\(.)/g, "$1").replace(/\s+/g, " ").trim() : "";
  let name = label;
  if (!name) { try { name = decodeURIComponent(uri.replace(/^ergo:\/\/\w+\//i, "").split("#")[0].split("/").pop()).replace(/\.(md|odpad|odboard|mdproj)$/i, ""); } catch { name = ""; } }
  return { uri, title: name.slice(0, 200) };
}
