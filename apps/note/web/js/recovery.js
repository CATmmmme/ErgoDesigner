// 끊긴 원자 저장 복구. 저장소만 받는 순수 로직이며, 후보를 찾는 동안 파일을 바꾸지 않는다.
import { isTempName, normPath, parentOf } from "./vaultfs.js";

const nameOf = (p) => p.slice(p.lastIndexOf("/") + 1);
// 임시 이름 접두사: 코드 포인트 80 개(vault-tauri _writeAtomic 과 같게, 서로게이트 쌍을 가르지 않음)
const stemOf = (n) => Array.from(n).slice(0, 80).join("");
const ignored = (p) => p.split("/").some((s) => [".trash", ".git", "node_modules", ".ergo"].includes(s)) || p.startsWith(".odyssey/local/");
const equal = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);
const CHUNK = 1024 * 1024;

async function sameBytes(vault, a, b) {
  if (a.size !== b.size) return false;
  for (let at = 0; at < a.size; at += CHUNK) {
    const end = Math.min(at + CHUNK, a.size);
    if (!equal(await vault.readRange(a.path, at, end), await vault.readRange(b.path, at, end))) return false;
  }
  return true;
}

export async function collectRecovery(vault, entries = null) {
  const files = (entries || await vault.list()).filter((f) => f.kind === "file" && !ignored(f.path));
  const candidates = [];
  for (const temp of files.filter((f) => isTempName(f.path))) {
    const dir = parentOf(temp.path), stem = nameOf(temp.path).slice(1, -43); // .UUID.odtmp
    const targets = files.filter((f) => !isTempName(f.path) && parentOf(f.path) === dir && stemOf(nameOf(f.path)) === stem);
    const fallback = (dir ? dir + "/" : "") + stem;
    if ([...(vault._writing?.keys() || [])].some((p) => parentOf(p) === dir && stemOf(nameOf(p)) === stem)) continue;
    // 대상이 하나로 정해질 때만 같은 내용이면 뺀다 — 여럿이면 다른 대상의 복구본일 수 있다
    if (targets.length === 1 && await sameBytes(vault, temp, targets[0])) continue;
    candidates.push({ tempPath: temp.path, stem, mtime: temp.mtime, size: temp.size,
      targetPaths: targets.map((f) => f.path),
      targetPath: targets.length === 1 ? targets[0].path : !targets.length && Array.from(stem).length < 80 ? fallback : null });
  }
  return candidates.sort((a, b) => b.mtime - a.mtime || a.tempPath.localeCompare(b.tempPath));
}

export function recoveryTarget(candidate, path = candidate.targetPath) {
  if (!path) throw new Error("복구할 대상 이름을 골라 주세요.");
  const p = normPath(path);
  if (parentOf(p) !== parentOf(candidate.tempPath) || stemOf(nameOf(p)) !== candidate.stem || isTempName(p)) throw new Error("임시본과 같은 폴더의 원래 이름을 써 주세요.");
  return p;
}

// 작은 글은 바이트까지 기억해 비교 후 바뀜을 막는다. 큰 파일은 크기·수정 시각으로 검사하고 미리보기만 제한한다.
export async function inspectRecovery(vault, candidate, path = candidate.targetPath) {
  const targetPath = recoveryTarget(candidate, path);
  const read = async (p) => {
    const stat = await vault.stat(p);
    if (!stat) return null;
    if (stat.kind !== "file") throw new Error("같은 이름의 폴더가 있어요: " + p);
    const bytes = stat.size <= 2 * CHUNK ? await vault.read(p) : null;
    const preview = bytes || await vault.readRange(p, 0, 256 * 1024);
    return { stat, bytes, preview };
  };
  const temp = await read(candidate.tempPath);
  if (!temp) throw new Error("임시본이 없어졌어요. 후보를 다시 열어 주세요.");
  return { targetPath, temp, target: await read(targetPath) };
}

async function unchanged(vault, path, snapshot) {
  const stat = await vault.stat(path);
  if (!snapshot) return stat === null;
  return stat?.kind === "file" && stat.size === snapshot.stat.size && stat.mtime === snapshot.stat.mtime &&
    (!snapshot.bytes || equal(snapshot.bytes, await vault.read(path)));
}

export async function discardRecovery(vault, candidate, snapshot = null) {
  if (!isTempName(candidate.tempPath) || ignored(candidate.tempPath)) throw new Error("복구 임시본이 아니에요.");
  if (snapshot && !await unchanged(vault, candidate.tempPath, snapshot.temp)) throw new Error("임시본이 바뀌었어요. 후보를 다시 열어 주세요.");
  return vault.trash(candidate.tempPath);
}

export async function restoreRecovery(vault, candidate, snapshot, write = (p, b) => vault.write(p, b)) {
  const path = recoveryTarget(candidate, snapshot.targetPath);
  if (!isTempName(candidate.tempPath) || ignored(candidate.tempPath)) throw new Error("복구 임시본이 아니에요.");
  if (!await unchanged(vault, candidate.tempPath, snapshot.temp) || !await unchanged(vault, path, snapshot.target)) throw new Error("비교한 뒤 파일이 바뀌었어요. 후보를 다시 열어 주세요.");
  const bytes = await vault.read(candidate.tempPath);
  let backup = null;
  if (snapshot.target) backup = await vault.trash(path);
  try { await write(path, bytes); }
  catch (e) {
    // 원자 저장 실패면 옛 대상을 되돌린다. 되돌리기까지 실패해도 두 판은 휴지통·임시본에 남는다.
    if (backup && !await vault.exists(path)) {
      try { await vault.rename(backup, path); }
      catch { throw new Error("복구 저장에 실패했어요. 옛 판은 " + backup + "에, 임시본은 원래 자리에 있어요: " + e.message); }
    }
    throw e;
  }
  const archived = await discardRecovery(vault, candidate, snapshot);
  return { path, backup, archived };
}
