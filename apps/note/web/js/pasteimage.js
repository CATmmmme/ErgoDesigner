// 그림 붙여넣기·끌어 놓기(사용자 2026-10-24): 클립보드·끌어 놓은 그림을 볼트에 파일로 저장하고 ![[파일명]] 을 넣는다.
// 저장 위치: 앱 설정 attachmentFolder → 볼트의 .obsidian/app.json attachmentFolderPath → 노트 옆 attachments/.
//  규칙 글: "/" = 볼트 맨 위, "./" = 노트와 같은 폴더, "./아래" = 노트 폴더 기준, 그 밖 = 볼트 기준 폴더.
// 이름: "붙여넣은 그림 YYYYMMDDHHmmss.png"(같은 이름이 있으면 ' 1' …).

// 자기 키만: constructor 같은 상속 속성은 그림 MIME 이 아니다
const EXT = { __proto__: null, "image/png": "png", "image/jpeg": "jpg", "image/gif": "gif", "image/webp": "webp", "image/bmp": "bmp", "image/svg+xml": "svg", "image/avif": "avif" };

/** DataTransfer(클립보드·끌어 놓기)의 그림 파일들 */
export function imageFiles(dt) {
  if (!dt) return [];
  const out = [];
  for (const f of dt.files || []) if (f && EXT[f.type]) out.push(f);
  if (!out.length) for (const it of dt.items || []) {
    if (it.kind === "file" && EXT[it.type]) { const f = it.getAsFile(); if (f) out.push(f); }
  }
  return out;
}

import { ymd, hm, pad2 } from "./datefmt.js";
import { inCreateQueue } from "./vaultfs.js";
/** "붙여넣은 그림 20261024153012.png" */
export function pastedName(date = new Date(), type = "image/png") {
  const s = `${ymd(date, "")}${hm(date, "")}${pad2(date.getSeconds())}`;
  return `붙여넣은 그림 ${s}.${EXT[type] || "png"}`;
}

const dirOf = (p) => { const i = p.lastIndexOf("/"); return i < 0 ? "" : p.slice(0, i); };
const join = (a, b) => [a, b].filter(Boolean).join("/").replace(/\/+/g, "/").replace(/^\/|\/$/g, "");

/** 첨부 폴더(볼트 기준 경로, "" = 맨 위) */
export function attachmentDir(notePath, rule) {
  const noteDir = dirOf(notePath || "");
  if (rule === undefined || rule === null || rule === "") return join(noteDir, "attachments");
  const r = String(rule).trim().replace(/\\/g, "/");
  if (r === "/") return "";
  if (r === "." || r === "./") return noteDir;
  if (r.startsWith("./")) return join(noteDir, r.slice(2));
  return join("", r);
}

async function obsidianRule(vault) {
  try {
    if (!(await vault.exists(".obsidian/app.json"))) return undefined;
    const j = JSON.parse(await vault.readText(".obsidian/app.json"));
    return typeof j.attachmentFolderPath === "string" ? j.attachmentFolderPath : undefined;
  } catch { return undefined; }
}

async function uniq(vault, path) {
  if (!(await vault.exists(path))) return path;
  const dot = path.lastIndexOf(".");
  for (let n = 1; ; n++) { const c = `${path.slice(0, dot)} ${n}${path.slice(dot)}`; if (!(await vault.exists(c))) return c; }
}

/**
 * 그림 하나 저장. 돌려줌 {path, link}(link = ![[ ]] 안에 넣을 글)
 * env: {vault, notePath, rule(앱 설정, 없으면 undefined), refresh(), linkText(path)}
 */
// 이름 고르기~쓰기는 볼트별 만들기 대기열(가져오기·새 노트와 같은 줄)에서, 바이트 읽기는 그 밖에서 — 오래 읽는 동안 다른 만들기를 막지 않게
export async function saveImage(file, env) {
  const bytes = new Uint8Array(await file.arrayBuffer());
  return inCreateQueue(env.vault, () => saveOne(file, bytes, env));
}

async function saveOne(file, bytes, env) {
  return place(bytes, pastedName(env.now ? env.now() : new Date(), file.type), env);
}

/** 이미 만든 바이트를 같은 첨부 폴더 규칙으로 저장(필기 칸 SVG, 사용자 2026-12-01). 같은 이름이 있으면 ' 1' … — 돌려줌 {path, link} */
export function saveAttachment(bytes, name, env) {
  return inCreateQueue(env.vault, () => place(bytes, name, env));
}

async function place(bytes, name, env) {
  const rule = env.rule !== undefined && env.rule !== "" ? env.rule : await obsidianRule(env.vault);
  const dir = attachmentDir(env.notePath, rule);
  if (dir && !(await env.vault.exists(dir))) await env.vault.mkdir(dir);
  const path = await uniq(env.vault, join(dir, name));
  await env.vault.write(path, bytes);
  if (env.refresh) await env.refresh();
  const link = env.linkText ? env.linkText(path) : path.split("/").pop();
  return { path, link };
}
