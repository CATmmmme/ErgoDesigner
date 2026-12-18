// 충돌 사본 이름 — 바깥 프로그램이 고친 파일과 앱의 저장이 부딪칠 때(docdisk.js) 글을 `이름 (충돌 기기명 날짜 시각).md` 로 남긴다.
import { ymd, hm } from "./datefmt.js";

// 이보다 큰 파일은 통째로 읽지 않는다 — 186MB PDF 를 통째로 읽다 창이 하얗게 멈춤(사용자 2026-10-25).
export const BIG_FILE = 20 * 1024 * 1024;
export const isBig = (size) => size > BIG_FILE;

/** `폴더/이름 (충돌 기기명 YYYY-MM-DD HH-MM).md` — 이미 있으면 뒤에 2, 3… */
export function conflictName(path, device, when, exists) {
  const slash = path.lastIndexOf("/");
  const folder = slash >= 0 ? path.slice(0, slash + 1) : "";
  const base = path.slice(slash + 1);
  const dot = base.lastIndexOf(".");
  const stem = dot > 0 ? base.slice(0, dot) : base;
  const ext = dot > 0 ? base.slice(dot) : "";
  const dev = Array.from(String(device || "기기").replace(/[<>:"|?*\\/()[\]#^\u0000-\u001f]/g, "").trim()).slice(0, 32).join("") || "기기";
  const stamp = `${ymd(when)} ${hm(when, "-")}`;
  for (let n = 1; ; n++) {
    const cand = `${folder}${stem} (충돌 ${dev} ${stamp}${n > 1 ? " " + n : ""})${ext}`;
    if (!exists(cand)) return cand;
  }
}

const reservedCopies = new Map(); // 저장소 식별 → 이름을 받아 쓰는 중인 사본 경로(앱의 충돌 사본 저장). 같은 저장소를 가리키는 다른 볼트 객체도 한 집합
export const vaultKey = (v) => `${v.kind}:${typeof v.root === "string" ? v.root : v.id ?? v.name}`;
/** 충돌 사본 이름 할당기 — 앱(reloadDoc)이 쓴다. 볼트별 예약 집합 + 쓰기 직전 exists 로 같은 이름을 둘이 덮지 않게 하고, write(경로) 가 끝나면 예약을 푼다. taken(경로): 호출 쪽이 아는 이미 쓴 이름 */
export async function copyNamed(vault, path, device, when, taken, write) {
  const key = vaultKey(vault);
  let held = reservedCopies.get(key);
  if (!held) reservedCopies.set(key, held = new Set());
  const seen = new Set();
  for (;;) {
    const cpath = conflictName(path, device, when, (p) => held.has(p) || seen.has(p) || taken(p));
    held.add(cpath); // 이름 고르기와 예약 사이에 await 가 없다
    try {
      if (await vault.exists(cpath)) { seen.add(cpath); continue; }
      await write(cpath);
      return cpath;
    } finally { held.delete(cpath); }
  }
}
