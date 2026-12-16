// 디자이너 안에서의 노트 동기화(R0739 4c, `docs/연동.md` §5.1·§5.4·§23) — 순수 규칙만 둔다(DOM·전역 없음, 시험이 가짜 저장소·가짜 `invoke` 로 돌린다).
// 노트 영역(`note/`)은 이 노트 웹의 `SyncClient`(`area: "note"`)가 맞추고, 접속 정보(서버·기기 키·64바이트 열쇠)는 껍데기 명령 `sync_link` 가 노트 탭에만 준다.
//  · 열쇠는 꺼낼 수 없는(non-extractable) CryptoKey 로만 들이고 바로 지운다 — 옛 노트 동기화(`vaultcrypto.deriveKeys`)와 같은 모양.
//  · 옛 노트 동기화 설정(IndexedDB `sync` 의 `<볼트>:conf`)은 지우지 않는다. 디자이너가 맡으면 그 안의 `deviceKey` 를 `movedToDesigner {deviceKey, at}` 아래로 **옮겨** 두고
//    (옛 판 노트 코드는 `deviceKey` 가 없으면 동기화 안 함으로 본다 — `syncReady`), 되돌릴 때는 다시 옮긴다. 그래서 같은 PC·같은 출처에 남은 옛 단독판도 옛 서버로 올리지 않는다.
//  · 디자이너 동기화의 상태·기준본은 새 열쇠 이름(`state-designer`·`base-designer:`)에 둬서 옛 상태와 섞이지 않는다.
import { b64decode, pathId } from "./vaultcrypto.js";

/** 노트 영역 이름 — 선 위 경로 앞머리 `note/` */
export const DESIGNER_AREA = "note";

/** 옛 노트 동기화가 붙을 수 있는 설정인가 — 서버 등록(`deviceKey`)이 있는 것만(옛 Drive 설정·옮긴 설정은 아님). app.js 와 시험이 같은 함수를 쓴다 */
export const syncReady = (conf) => !!conf && !!conf.deviceKey;

/** 디자이너 동기화 상태·기준본의 저장 열쇠(`V.key` 로 볼트마다) */
export const designerStateKey = (V) => V.key("state-designer");
export const designerBaseKey = (V, id) => V.key("base-designer:" + id);

/** 노트가 맞추던 연결의 정체 기록(이 볼트 세션의 저장소 칸) — 상태·기준본이 어느 연결의 것인지 */
export const designerIdentityKey = (V) => V.key("state-designer-id");

/** 연결 정체 = 서버 주소 + 이 기기의 등록 id + 볼트 지문(열쇠로 만든 고정 글의 HMAC — 같은 주소라도 볼트가 다르면 달라진다, 열쇠는 안 드러난다).
 *  디자이너가 [연결 끊기] 뒤 다시 연결하면 기기 id 가 새로 생긴다 — 허브 엔진이 연결 때 `env.forget()` 으로 상태를 버리는 것과 대칭 */
export async function connectionIdentity(link, keys) {
  // 기기 id 는 넣지 않는다 — [연결 끊기] 뒤 같은 서버·같은 볼트에 다시 연결하면 기기 id 만 새로 나오는데, 그때 상태·기준본·첫 연결 승인을 버리면
  // 지운 노트가 되살아나고 줄 합치기가 마지막 편집 우선으로 바뀐다
  return `${link.server}|${await pathId(keys, ".designer-connection")}`;
}

/** 저장된 연결 정체가 지금과 다르면(없으면 이어받은 출처를 모르니 같은 취급) 이 볼트의 디자이너 노트 상태·기준본을 버리고 새 정체를 적는다 — 쓴 것이 있으면 true.
 *  옛 노트 동기화의 상태·기준본(`state`·`base:`)은 건드리지 않는다. 안 버리면 다른 서버·볼트의 커서·파일 id 를 이어 써서 올리지도 받지도 못하고 같은 경로 항목이 둘 생긴다 */
export async function dropStaleDesignerState(kv, V, identity) {
  const stored = await kv.get("sync", designerIdentityKey(V)).catch(() => null);
  if (stored === identity) return false;
  const state = await kv.get("sync", designerStateKey(V)).catch(() => null);
  for (const rec of Object.values(state?.files || {})) if (rec?.id) await kv.del("sync", designerBaseKey(V, rec.id)).catch(() => {});
  await kv.del("sync", designerStateKey(V)).catch(() => {});
  await kv.set("sync", designerIdentityKey(V), identity);
  V.syncGen = (V.syncGen || 0) + 1; // 옛 클라이언트의 늦은 saveState 가 버린 상태를 되살리지 못하게(dropSyncState 와 같게)
  return true;
}

/** 디자이너 안에서 껍데기 명령을 부를 수 있나 */
export const designerSyncOn = (w = globalThis) => !!w.__ergo && typeof w.__ergo.invoke === "function";

/**
 * 껍데기에서 접속 정보를 받는다. 결과:
 *  · `{link}` — 연결돼 있고 노트 스위치가 켜 있고 이 볼트가 디자이너의 한 볼트다
 *  · `{link: null, reason}` — `not_connected`·`area_off`·`other_vault`·`unknown_area`(디자이너가 맡지 않는다)
 *  · `{error}` — 껍데기가 못 답했다(열쇠 파일 깨짐·시험 실행 등) — 호출한 쪽은 **아무것도 바꾸지 않는다**(옛 설정을 옮기거나 되돌리지 않는다)
 */
export async function fetchLink(w, vaultPath) {
  try {
    const r = await w.__ergo.invoke("sync_link", { area: DESIGNER_AREA, vault: vaultPath || null });
    if (r && r.linked === true && typeof r.server === "string" && r.server && r.device_key && r.keys) return { link: r };
    if (r && r.linked === false) return { link: null, reason: String(r.reason || "not_connected") };
    return { error: "껍데기 답을 알아볼 수 없어요" };
  } catch (e) {
    return { error: String((e && e.message) || e) };
  }
}

/** 접속 정보의 64바이트 열쇠(앞 32 내용 키 · 뒤 32 이름 키)를 꺼낼 수 없는 CryptoKey 둘로. 쓴 바이트는 지우고 `link.keys` 도 비운다 */
export async function keysFromLink(link, subtle = globalThis.crypto.subtle) {
  const raw = b64decode(String(link.keys || ""));
  link.keys = "";
  if (raw.length !== 64) { raw.fill(0); throw new Error("동기화 열쇠 모양이 맞지 않아요."); }
  const a = raw.slice(0, 32), b = raw.slice(32, 64);
  try {
    return {
      encKey: await subtle.importKey("raw", a, { name: "AES-GCM" }, false, ["encrypt", "decrypt"]),
      macKey: await subtle.importKey("raw", b, { name: "HMAC", hash: "SHA-256" }, false, ["sign"]),
    };
  } finally { raw.fill(0); a.fill(0); b.fill(0); }
}

/** 디자이너 동기화로 돌릴 `conf`(메모리) — 서버·기기 키는 접속 정보, 이 기기의 규칙(제외·충돌 처리)은 저장된 옛 설정에서(있으면) */
export function designerConf(link, stored) {
  return { server: link.server, deviceKey: link.device_key, deviceId: link.device_id, deviceName: link.device_name || "", auto: link.auto !== false,
    filter: stored?.filter, conflict: stored?.conflict, padSkip: link.pad_skip ?? null };
}

/** 같은 접속인가(다시 연결·열쇠 바뀜을 알아본다) */
export const sameLink = (a, b) => !!a && !!b && a.server === b.server && a.device_key === b.device_key;

/** 옮기기(순수): 옛 `deviceKey` 를 `movedToDesigner` 로. 옮길 것이 없으면 null(쓸 것 없음). 이미 옮겼으면 null */
export function movedConf(conf, now = Date.now()) {
  if (!conf || !conf.deviceKey) return null;
  const { deviceKey, ...rest } = conf;
  return { ...rest, movedToDesigner: { deviceKey, at: now } };
}

/** 되돌리기(순수): `movedToDesigner` 의 열쇠를 `deviceKey` 로 다시. 되돌릴 것이 없거나 이미 `deviceKey` 가 있으면 null */
export function restoredConf(conf) {
  if (!conf || conf.deviceKey || !conf.movedToDesigner?.deviceKey) return null;
  const { movedToDesigner, ...rest } = conf;
  return { ...rest, deviceKey: movedToDesigner.deviceKey };
}

/** 저장소 `kv`({get(store, key), set(store, key, v)})에 옮겨 쓴다 — 쓴 것이 있으면 true. 볼트 파일은 건드리지 않는다 */
export async function moveToDesigner(kv, V, now = Date.now()) {
  const conf = (await kv.get("sync", V.key("conf")).catch(() => null)) || null;
  const next = movedConf(conf, now);
  if (!next) return false;
  await kv.set("sync", V.key("conf"), next);
  return true;
}

export async function moveBackFromDesigner(kv, V) {
  const conf = (await kv.get("sync", V.key("conf")).catch(() => null)) || null;
  const next = restoredConf(conf);
  if (!next) return false;
  await kv.set("sync", V.key("conf"), next);
  return true;
}

const REASON = {
  not_connected: "디자이너 설정의 [동기화] 에서 연결하면 이 볼트의 노트가 같이 맞춰져요.",
  area_off: "디자이너 설정의 [동기화] 에서 노트 스위치가 꺼져 있어요.",
  other_vault: "디자이너의 한 볼트가 아니라서 디자이너 동기화에 올리지 않아요.",
  unknown_area: "디자이너가 이 영역을 몰라요.",
};
/** 디자이너 동기화를 못 쓰는 까닭을 사람 글로 */
export const reasonText = (reason) => REASON[reason] || REASON.not_connected;
