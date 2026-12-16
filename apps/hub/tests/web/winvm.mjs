// 윈도 실기 시험(지금은 디자이너용 e2e_win_toolbox.mjs — 단독판 zip 용 셋은 걷음 R0748)이 쓰는 가상 머신 도우미 — 윈도 가상 머신에 ssh·gui 로 명령을 보내고,
// WebView2 디버깅 포트(9222)를 ssh 터널(19222)로 받아 앱을 띄우고 붙는다. WINVM=<ssh·gui·put 을 받는 가상 머신 도우미 명령> · WINVM_DIR=<key/ 폴더가 든 자리> · WINVM_USER=<가상 머신 계정>. 가상 머신 없이는 돌릴 수 없다 — 시험 본문(구역 A·B·C…)은 각 `e2e_win*.mjs`.
import { spawn, spawnSync } from "node:child_process";
import { wire } from "../../web/js/host.js";
import { writeFileSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { sleep } from "./cdp.mjs";

export const WINVM = process.env.WINVM || "winvm.sh";
export const D = process.env.WINVM_DIR || join(homedir(), ".local/opt/win-vm");
export const VM_USER = process.env.WINVM_USER || "tester";
export const VM_HOME = `C:\\Users\\${VM_USER}`;
export const WORK = join(process.env.ERGO_TMP || join(homedir(), "ergo-tmp"), "ErgoHub/e2e-work");
export const b64 = (o) => Buffer.from(JSON.stringify(o), "utf8").toString("base64");

/** 시험 결과 세기 — check(이름, 참거짓, 덧말) 는 한 줄 찍고, note·nope 는 '# ' 줄. results() → { pass, fail } */
export function report() {
  let pass = 0, fail = 0;
  const check = (name, ok, detail = "") => { if (ok) { pass++; console.log("ok - " + name); } else { fail++; console.log("not ok - " + name + (detail ? " — " + detail : "")); } };
  const note = (s) => console.log("# " + s);
  const nope = (s) => console.log("# 못 함: " + s);
  return { check, note, nope, results: () => ({ pass, fail }) };
}

/**
 * 가상 머신 도우미 한 벌. timeoutMs = vm 한 번의 시간 상한 · bom = gui 명령에 UTF-8 BOM 을 붙임(gui.ps1 은 BOM 이 있어야 한글이 안 깨진다) ·
 * ps1 = winq 가 가상 머신에 놓는 임시 스크립트 이름 · dumpFail = winq 가 못 읽은 출력을 WORK/winq_fail.txt 에 통째로 남김
 */
export function createWinvm({ timeoutMs = 240000, bom = true, ps1 = "e2e_s.ps1", dumpFail = false } = {}) {
  const vm = (...a) => { const r = spawnSync(WINVM, a, { encoding: "utf8", timeout: timeoutMs, maxBuffer: 64 * 1024 * 1024 })   /* 기본 1MB 면 큰 엑셀 내용이 잘린다 */; return (r.stdout || "") + (r.stderr || ""); };
  const ps = (cmd) => vm("ssh", cmd).trim();
  const gui = (cmd) => vm("gui", (bom ? "\uFEFF" : "") + cmd);
  /** 가상 머신 안(ssh 세션)에서 PowerShell 본문을 돌린다(UTF-8 BOM 파일이라 한글 가능). 본문은 `$in`(넘긴 객체)을 읽고 `$r` 에 결과를 둔다 → $r 의 JSON 을 받아 돌려준다 */
  function winq(input, body) {
    const f = join(WORK, ps1);
    writeFileSync(f, "\uFEFF" + `$ErrorActionPreference='Continue'; $in = [Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('${b64(input ?? {})}')) | ConvertFrom-Json\n${body}\n[Console]::Out.Write('@@' + [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -InputObject $r -Compress -Depth 8))) + '@@')\n`);
    vm("put", f, ps1);
    const out = vm("ssh", `powershell -NoProfile -ExecutionPolicy Bypass -File ${VM_HOME}\\${ps1}`);
    const m = out.replace(/\s+/g, "").match(/@@([A-Za-z0-9+/=]*)@@/);
    const raw = () => { if (dumpFail) writeFileSync(join(WORK, "winq_fail.txt"), out); return { _raw: out.slice(0, 300) + " … " + out.slice(-300) }; };
    if (!m) return raw();
    try { return JSON.parse(Buffer.from(m[1], "base64").toString("utf8")); } catch { return raw(); }
  }
  /** 파일 한 개를 바이트째 읽어 글로(없으면 null) */
  const readText = (p) => { const j = winq({ p }, `if (Test-Path -LiteralPath $in.p) { $r = @{ b64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($in.p)) } } else { $r = @{ b64 = $null } }`); return j.b64 == null ? null : Buffer.from(j.b64, "base64").toString("utf8").replace(/^\uFEFF/, ""); };
  return { vm, ps, gui, winq, readText };
}

/** WebView2 디버깅 포트 9222 를 이 PC 19222 로 받는 ssh 터널 */
export const openTunnel = () => spawn("ssh", ["-i", join(D, "key/id_ed25519"), "-o", "StrictHostKeyChecking=accept-new", "-o", `UserKnownHostsFile=${join(D, "key/known_hosts")}`, "-o", "BatchMode=yes", "-o", "LogLevel=ERROR", "-N", "-L", "19222:127.0.0.1:9222", "-p", "2222", `${VM_USER}@127.0.0.1`], { stdio: "ignore" });

/** 로그인된 화면에서 앱을 디버깅 포트를 열어 띄운다. env = 앱 앞에 붙일 PowerShell 환경변수 설정 글(`$env:X='1'; `) */
export const launchApp = (gui, exe, env = "") => gui(`$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'; ${env}Start-Process '${exe}'`);

/** 터널로 보이는 WebView2 페이지 목록(닿지 않으면 빈 목록) */
export const pageTargets = async () => { try { return (await (await fetch("http://127.0.0.1:19222/json/list")).json()).filter((t) => t.type === "page"); } catch { return []; } };

/** 페이지가 뜰 때까지 1초마다 최대 timeoutS 번 본다 → pick 에 맞는 첫 페이지 또는 undefined */
export async function waitPage(timeoutS, pick = () => true) {
  let t;
  for (let i = 0; i < timeoutS && !t; i++) { await sleep(1000); t = (await pageTargets()).find(pick); }
  return t;
}

/** 앱 안에서 Tauri 명령 하나를 부른다 → { ok, v } | { ok: false, e } */
// 화면과 같은 길로 부른다 — 허브 web/js/host.js 의 wire(플러그인 접두 `plugin:hub|`, 단독판 명령·float_* 은 그대로, R0714)
export const invoke = (A, cmd, args) => A.ev(`window.__TAURI__.core.invoke(${JSON.stringify(wire(cmd))}, ${JSON.stringify(args || {})}).then((v) => ({ ok: true, v }), (e) => ({ ok: false, e: String(e) }))`);
