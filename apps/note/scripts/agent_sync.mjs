#!/usr/bin/env node
// 화면 없는 동기화 도구 — 서버 PC 같은 기기를 '열쇠를 가진 기기 하나'로 붙인다. 볼트를 평문 폴더로 받아 오고, 그 폴더에서 고친 것을 다시 올린다.
// 쓰는 법: node scripts/agent_sync.mjs enroll --server <주소> --name <기기 이름> [--home <상태 폴더>] [--vault <볼트 폴더>]
//          node scripts/agent_sync.mjs sync [--pull-only] [--home <상태 폴더>]
//          node scripts/agent_sync.mjs status [--home <상태 폴더>]
// 디자이너 동기화 볼트(R0739 4c): `enroll --area note` — 볼트가 디자이너의 것(확인문 ergo-designer-vault-check-v1)이어야 하고, 이 도구는 그 볼트의 **노트 영역(`note/`)만** 평문 폴더로 받고 올린다
//   (허브·패드 영역은 쓰지 않는다 — 열쇠는 하나라서 서버 PC 가 풀 수는 있지만 이 도구는 노트 몫만 다룬다). `--area` 는 등록 때 conf.json 에 적히고, sync·status 에서는 맞는지 확인하는 인자다.
// 상태 폴더: conf.json(서버·기기 키·기기 이름·볼트 폴더) · key(도출 키 64바이트) · state.json · base/(기준본 암호문) · lock.
// 볼트 암호는 enroll 때 터미널에서 글자가 안 보이게 받아 키만 남긴다. 암호를 인자·환경변수·파일로 받는 길은 없다(함수 enroll 은 시험이 askPassword 로 넣는다).
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";
import { parseArgs } from "node:util";
import { pathToFileURL } from "node:url";
import { SyncApi, SyncClient, syncIgnoredIn } from "../web/js/sync.js";
import { verifyKeys, b64decode, KDF, WrongPasswordError, DESIGNER_CHECK_TEXT } from "../web/js/vaultcrypto.js";
import { scrypt } from "../web/js/scrypt.js";
import { ymd, hm } from "../web/js/datefmt.js";
import { DiskVault } from "./vault_disk.mjs";

export const DEFAULT_HOME = path.join(os.homedir(), ".local", "state", "orca-note-agent");
export const DEFAULT_VAULT = path.join(os.homedir(), "ergo-vault", "note");
const TRIES = 3;
const ID = /^[0-9a-f]{64}$/;
export const AREAS = ["note"]; // 디자이너 영역 — 지금 노트뿐(허브는 껍데기의 Rust 엔진, 패드는 4d)
const checkArea = (area) => { if (area != null && !AREAS.includes(area)) throw new Error(`--area 는 ${AREAS.join("·")} 만 쓸 수 있어요: ${area}`); return area || null; };
const enc = new TextEncoder();

const mkdir700 = (dir) => fs.mkdir(dir, { recursive: true, mode: 0o700 });
const readJson = (file) => fs.readFile(file, "utf8").then(JSON.parse, (e) => { if (e.code === "ENOENT") return null; throw e; });

/** 임시 파일에 다 쓰고 바꿔치기 — 도중에 끊겨도 옛 파일 그대로. 처음부터 600 으로 만든다 */
async function writeAtomic(file, data) {
  const tmp = `${file}.${process.pid}.tmp`;
  try {
    const fh = await fs.open(tmp, "w", 0o600);
    try { await fh.writeFile(data); await fh.sync(); } finally { await fh.close(); }
    await fs.rename(tmp, file);
  } catch (e) {
    await fs.rm(tmp, { force: true });
    throw e;
  }
}

const alive = (pid) => { try { process.kill(pid, 0); return true; } catch (e) { return e.code === "EPERM"; } };

/** 같은 상태 폴더로 둘이 돌지 않게 잠금 파일(pid). 죽은 프로세스가 남긴 것은 치운다.
 *  shortcut: 낡은 잠금을 치우는 사이의 경쟁·pid 재사용은 막지 않는다 — 한 기기에서 사람이 한두 개 돌리는 도구 */
async function withLock(home, fn) {
  const lock = path.join(home, "lock");
  for (let tries = 0; ; tries++) {
    try {
      const fh = await fs.open(lock, "wx", 0o600);
      try { await fh.writeFile(String(process.pid)); } finally { await fh.close(); }
      break;
    } catch (e) {
      if (e.code !== "EEXIST") throw e;
      const pid = Number(await fs.readFile(lock, "utf8").catch(() => "x"));
      if (tries || !(pid > 0) || alive(pid)) throw new Error(`같은 상태 폴더로 다른 동기화가 돌고 있어요(잠금 ${lock}). 돌고 있지 않다면 그 파일을 지우고 다시 해 주세요.`);
      await fs.rm(lock, { force: true });
    }
  }
  try { return await fn(); } finally { await fs.rm(lock, { force: true }); }
}

/** 64바이트(앞 32 내용 키 · 뒤 32 이름 키) → vaultcrypto 가 쓰는 CryptoKey 둘. deriveKeys 와 같은 가져오기 */
async function keysFromRaw(raw) {
  const s = globalThis.crypto.subtle;
  return {
    encKey: await s.importKey("raw", raw.slice(0, 32), { name: "AES-GCM" }, false, ["encrypt", "decrypt"]),
    macKey: await s.importKey("raw", raw.slice(32, 64), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]),
  };
}

async function pairCode(server) {
  const res = await fetch(server + "/api/pair-code", { method: "POST" }).catch(() => { throw new Error("동기화 서버에 닿지 못했어요: " + server); });
  if (res.status === 403) throw new Error("서버가 이 주소로는 새 등록 코드를 주지 않아요. 서버 PC 안의 루프백 주소(예: http://127.0.0.1:포트)를 --server 로 주세요.");
  if (!res.ok) throw new Error(`등록 코드를 받지 못했어요(${res.status})`);
  return (await res.json()).code;
}

/** 기기 등록(없을 때만) + 볼트 암호로 키 도출 → 볼트 머리와 맞을 때만 key 를 쓴다. askPassword() 는 암호 문자열을 돌려주는 함수 — 틀리면 TRIES 번까지 다시 부른다.
 *  암호 문자열은 저장·출력하지 않는다. 서버에 볼트 머리가 없으면(새 볼트) 만들지 않고 오류. */
export async function enroll({ server, name, home, vault, area = null, askPassword, log = (m) => console.error(m) }) {
  if (!server || !name) throw new Error("--server 와 --name 이 필요해요.");
  area = checkArea(area);
  // 디자이너 영역은 볼트 폴더를 꼭 받는다 — 옛 노트 동기화의 기본 폴더(~/ergo-vault/note)를 같이 쓰면 두 동기화가 한 폴더를 서로 다른 서버로 맞춘다
  if (area && !vault) throw new Error("--area 를 쓸 때는 --vault <볼트 폴더> 를 꼭 줘야 해요(옛 노트 동기화의 기본 폴더와 섞이지 않게).");
  vault ||= DEFAULT_VAULT;
  await mkdir700(home);
  return withLock(home, async () => {
    const confFile = path.join(home, "conf.json");
    let conf = await readJson(confFile);
    const registered = !conf;
    if (conf && (conf.area || null) !== area) throw new Error(`이 상태 폴더는 ${conf.area ? `디자이너 영역(${conf.area})` : "옛 노트 동기화"}로 등록돼 있어요 — ${area ? `--area ${area}` : "--area 없이"} 쓰려면 다른 --home 으로 새로 등록해 주세요.`);
    // 새 등록은 메모리에만 둔다 — 암호·확인문 검사를 통과한 뒤에야 conf.json 을 쓰고, 통과 못 하면 방금 등록한 기기를 서버에서 도로 지운다(볼트 머리를 읽으려면 기기 키가 먼저 필요하다)
    let fresh = null;
    if (!conf) {
      const base = String(server).replace(/\/+$/, "");
      const r = await SyncApi.pair(base, await pairCode(base), name);
      fresh = { server: base, deviceKey: r.device_key, deviceId: r.device_id, deviceName: r.name, vault: path.resolve(vault), ...(area ? { area } : {}) };
      conf = fresh;
    }
    const undo = async () => { if (fresh) await new SyncApi(fresh.server, fresh.deviceKey).revokeDevice(fresh.deviceId).catch(() => {}); };
    try {
      const header = await new SyncApi(conf.server, conf.deviceKey).getVaultHeader();
      if (!header) throw new Error("서버에 볼트가 아직 없어요. 앱에서 볼트 암호를 먼저 정해 주세요(이 도구는 새 볼트를 만들지 않아요).");
      const k = header.kdf || KDF;
      if (k.name !== "scrypt" || ![k.N, k.r, k.p].every((v) => Number.isInteger(v) && v > 0)) throw new Error("볼트 머리가 손상되었습니다");
      for (let i = 1; i <= TRIES; i++) {
        const raw = await scrypt(enc.encode(String(await askPassword()).normalize("NFKC")), b64decode(header.salt), k.N, k.r, k.p, 64);
        try {
          await verifyKeys(await keysFromRaw(raw), header, area ? DESIGNER_CHECK_TEXT : undefined); // 옛 확인문의 볼트(`--area` 인데 옛 노트 볼트·허브 볼트)는 OtherAppError 로 거절 — 틀린 암호가 아니라 다시 묻지 않는다
          // conf.json 은 맨 마지막에 쓴다 — 볼트 폴더 만들기나 열쇠 쓰기가 실패하면 conf 가 없어 '등록됨' 으로 보이지 않고, 아래 catch 가 방금 등록한 기기를 서버에서 지운다
          await mkdir700(conf.vault);
          await writeAtomic(path.join(home, "key"), raw);
          if (fresh) {
            try { await writeAtomic(confFile, JSON.stringify(fresh, null, 2) + "\n"); }
            catch (e) { await fs.unlink(path.join(home, "key")).catch(() => {}); throw e; }
          }
          return { registered, deviceName: conf.deviceName, vault: conf.vault, area };
        } catch (e) {
          if (!(e instanceof WrongPasswordError)) throw e; // OtherAppError 는 여기서 그대로 올라간다
          if (i === TRIES) throw new Error(`볼트 암호가 ${TRIES}번 틀렸어요. 열쇠를 만들지 않았어요.`);
          log("볼트 암호가 맞지 않아요. 다시 넣어 주세요.");
        } finally { raw.fill(0); }
      }
    } catch (e) {
      await undo();
      throw e;
    }
  });
}

/** 기준본(글 파일의 마지막으로 맞춘 내용, 암호문)을 <상태 폴더>/base/<id> 에. id 는 서버가 준 값이라 16진 64자일 때만 파일 이름으로 쓴다 */
function diskBase(dir) {
  const file = (id) => { if (!ID.test(id)) throw new Error("기준본 이름이 맞지 않아요"); return path.join(dir, id); };
  return {
    get: (id) => fs.readFile(file(id)).then((b) => new Uint8Array(b.buffer, b.byteOffset, b.length), (e) => { if (e.code === "ENOENT") return null; throw e; }),
    put: async (id, bytes) => { await mkdir700(dir); await writeAtomic(file(id), bytes); },
    del: (id) => fs.rm(file(id), { force: true }),
  };
}

const WIN_BAD = /[<>:"|?*\\\x00-\x1f]|[ .]$/;
const WIN_RESERVED = /^(con|prn|aux|nul|com[1-9¹²³]|lpt[1-9¹²³])(\.|$)/i;
/** 윈도 기기가 못 받는 이름(금지 글자·끝의 점/공백·예약어)과 대소문자만 다른 짝 — 올라가면 윈도 기기의 동기화가 그 자리에서 계속 실패하거나 한쪽을 조용히 빠뜨린다 */
export function windowsUnsafe(paths, area = null) {
  const bad = [], seen = new Map();
  for (const p of paths) {
    if (syncIgnoredIn(area, p)) continue; // 올라가지 않는 경로(휴지통·기기 전용)는 윈도 기기에 닿지 않는다
    if (p.split("/").some((s) => WIN_BAD.test(s) || WIN_RESERVED.test(s))) bad.push(p);
    const k = p.normalize("NFC").toLowerCase();
    if (seen.has(k)) bad.push(`${seen.get(k)} ↔ ${p}`); else seen.set(k, p);
  }
  return bad;
}

/** 한 번 맞추기. pullOnly 면 로컬 변경을 올리지 않는다(내 수정은 충돌 사본으로 남기고 서버 판을 받음) */
export async function syncOnce({ home, pullOnly = false, area, confirmDeletes = false }) {
  const confFile = path.join(home, "conf.json");
  const conf = await readJson(confFile);
  if (!conf) throw new Error("등록되지 않았어요. 먼저 enroll 을 해 주세요.");
  const myArea = checkArea(conf.area);
  if (area !== undefined && (checkArea(area) || null) !== myArea) throw new Error(`이 상태 폴더는 ${myArea ? `디자이너 영역(${myArea})` : "옛 노트 동기화"}로 등록돼 있어요 — --area 가 맞지 않아요.`);
  await mkdir700(home);
  return withLock(home, async () => {
    const raw = await fs.readFile(path.join(home, "key")).catch((e) => { if (e.code === "ENOENT") throw new Error("열쇠가 없어요. enroll 을 다시 해 주세요."); throw e; });
    if (raw.length !== 64) throw new Error("열쇠 파일이 망가졌어요. enroll 을 다시 해 주세요.");
    const keys = await keysFromRaw(raw);
    raw.fill(0);
    await mkdir700(conf.vault);
    const stateFile = path.join(home, "state.json");
    const saveState = (st) => writeAtomic(stateFile, JSON.stringify(st));
    const vault = new DiskVault(conf.vault);
    const state = (await readJson(stateFile)) || undefined;
    const all = (await vault.list()).map((f) => f.kind === "file" ? f.path : f.path + "/");
    const local = all.filter((p) => !p.endsWith("/") && !syncIgnoredIn(myArea, p));
    // 폴더가 옮겨지거나 지워진 채로 돌면 '전부 지움'으로 읽혀 서버 파일까지 지운다
    if (!local.length && Object.keys(state?.files || {}).length) throw new Error(`볼트 폴더가 비어 있어요(${conf.vault}) — 기록에는 파일이 있어 멈췄어요. 폴더를 되돌리거나, 처음부터 다시 받으려면 ${stateFile} 을 지우고 다시 해 주세요.`);
    if (!pullOnly) {
      const bad = windowsUnsafe(all.map((p) => p.replace(/\/$/, "")), myArea);
      if (bad.length) throw new Error(`윈도 기기가 못 받는 이름이 있어 올리지 않았어요(${bad.length}개). 이름을 고친 뒤 다시 해 주세요:\n  ` + bad.slice(0, 20).join("\n  "));
    }
    const client = new SyncClient({ vault, api: new SyncApi(conf.server, conf.deviceKey), keys, deviceName: conf.deviceName,
      state, saveState, baseStore: diskBase(path.join(home, baseDirName(myArea))), area: myArea });
    if (confirmDeletes) client.confirmMassDelete(); // 이번 한 번만 '볼트가 비어 보임' 멈춤을 건너뛴다
    const r = await client.sync({ pullOnly });
    client.state.lastSyncAt = Date.now();
    await saveState(client.state);
    return { pulled: r.pulled.length, pushed: r.pushed.length, conflicts: r.conflicts.length, skipped: r.skipped.length, undecryptable: r.undecryptable.length, report: r };
  });
}

export const syncLine = (s) => `받음 ${s.pulled} · 올림 ${s.pushed} · 충돌 ${s.conflicts} · 건너뜀 ${s.skipped}` + (s.undecryptable ? ` · 오류 ${s.undecryptable}(풀지 못한 항목)` : "");

/** 기준본 폴더 이름 — 디자이너 영역은 새 이름(옛 노트 동기화의 base/ 와 섞이지 않게) */
const baseDirName = (a) => (a ? `base-${a}` : "base");

/** 등록 여부·열쇠·마지막 동기화·기록된 파일 수 */
export async function status({ home }) {
  const conf = await readJson(path.join(home, "conf.json"));
  const key = await fs.stat(path.join(home, "key")).then((s) => s.size === 64, () => false);
  const state = await readJson(path.join(home, "state.json"));
  return { registered: !!conf, area: conf?.area || null, deviceName: conf?.deviceName || null, server: conf?.server || null, vault: conf?.vault || null, key, lastSyncAt: state?.lastSyncAt || null, files: state ? Object.keys(state.files || {}).length : 0 };
}

/** 터미널에서 글자가 안 보이게 한 줄 받기(Ctrl-C·Ctrl-D 는 취소) */
export function readHidden(prompt) {
  return new Promise((resolve, reject) => {
    const { stdin, stderr } = process;
    let pw = "";
    const finish = (fn, v) => { stdin.off("data", onData); stdin.setRawMode(false); stdin.pause(); stderr.write("\n"); fn(v); };
    const onData = (chunk) => {
      if (chunk.startsWith("\x1b")) return; // 화살표 같은 이스케이프 열은 글자로 치지 않는다
      for (const c of chunk) {
        if (c === "\r" || c === "\n") return finish(resolve, pw);
        if (c === "\x03" || c === "\x04") return finish(reject, new Error("취소했어요."));
        if (c === "\x7f" || c === "\b") pw = Array.from(pw).slice(0, -1).join("");
        else if (c >= " ") pw += c;
      }
    };
    stderr.write(prompt);
    stdin.setRawMode(true);
    stdin.setEncoding("utf8");
    stdin.on("data", onData);
    stdin.resume();
  });
}

const OPTIONS = { server: { type: "string" }, name: { type: "string" }, home: { type: "string" }, vault: { type: "string" }, area: { type: "string" }, "pull-only": { type: "boolean" }, "confirm-deletes": { type: "boolean" } };
const ALLOWED = { enroll: ["server", "name", "home", "vault", "area"], sync: ["pull-only", "home", "area", "confirm-deletes"], status: ["home"] };
const USAGE = `사용:
  node scripts/agent_sync.mjs enroll --server <주소> --name <기기 이름> [--home <상태 폴더>] [--vault <볼트 폴더>] [--area note]
  node scripts/agent_sync.mjs sync [--pull-only] [--confirm-deletes] [--home <상태 폴더>] [--area note]
  node scripts/agent_sync.mjs status [--home <상태 폴더>]
기본값: --home ${DEFAULT_HOME} · --vault ${DEFAULT_VAULT}(옛 노트 동기화만 — --area 는 --vault 를 꼭 줘야 해요)`;

async function main(argv) {
  const cmd = argv[0];
  let v;
  try {
    if (!ALLOWED[cmd]) throw new Error("명령을 골라 주세요.");
    v = parseArgs({ args: argv.slice(1), options: OPTIONS, allowPositionals: false }).values;
    for (const o of Object.keys(v)) if (!ALLOWED[cmd].includes(o)) throw new Error(`${cmd} 에 없는 옵션이에요: --${o}`);
    if (cmd === "enroll" && v.area && !v.vault) throw new Error("--area 를 쓸 때는 --vault <볼트 폴더> 를 꼭 줘야 해요(옛 노트 동기화의 기본 폴더와 섞이지 않게).");
  } catch (e) {
    console.error(e.message + "\n" + USAGE);
    return 2;
  }
  const home = path.resolve(v.home || DEFAULT_HOME);
  try {
    if (cmd === "enroll") {
      if (!process.stdin.isTTY) throw new Error("볼트 암호는 터미널에서만 받아요(글자가 안 보이게). 터미널에서 직접 실행해 주세요.");
      const r = await enroll({ server: v.server, name: v.name, home, vault: v.vault, area: v.area, askPassword: () => readHidden("볼트 암호: ") });
      console.log(`${r.registered ? "기기를 등록하고" : "이미 등록돼 있어서 그 등록으로"} 열쇠를 만들었어요(${r.deviceName}, 볼트 폴더 ${r.vault}${r.area ? `, 디자이너 영역 ${r.area}` : ""}).`);
    } else if (cmd === "sync") {
      const s = await syncOnce({ home, pullOnly: !!v["pull-only"], area: v.area, confirmDeletes: !!v["confirm-deletes"] });
      console.log(syncLine(s));
      return s.undecryptable ? 1 : 0;
    } else {
      const s = await status({ home });
      const t = s.lastSyncAt && new Date(s.lastSyncAt);
      console.log([`등록: ${s.registered ? `예(${s.deviceName}, ${s.server}${s.area ? `, 디자이너 영역 ${s.area}` : ""})` : "아니요"}`, `열쇠: ${s.key ? "있음" : "없음"}`,
        `마지막 동기화: ${t ? `${ymd(t)} ${hm(t)}` : "없음"}`, `기록된 파일: ${s.files}`].join("\n"));
    }
    return 0;
  } catch (e) {
    console.error("실패: " + (e && e.message || e));
    if (e && e.massDelete) console.error("정말 지운 것이면 같은 명령에 --confirm-deletes 를 붙여 한 번만 다시 실행해 주세요(서버와 다른 기기에서도 지워져요).");
    return 1;
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) process.exitCode = await main(process.argv.slice(2));
