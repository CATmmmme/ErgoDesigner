// 윈도 실기 시험 — ErgoDesigner 허브 탭의 도구 모음 새 창·탭 새 창(R0748). 윈도에서만 나던 '떠 있는 창이 뜨면 UI 가 멈춤'(플러그인 저장소 잠금 되잡기, docs/연동.md §22)이 이 두 창에서도 없는지 본다.
// 윈도 가상 머신(WINVM 도우미, winvm.mjs)에 교차 빌드한 ergo-designer.exe 를 올려 띄우고, WebView2 디버깅 포트(ssh 터널)로 허브 탭 화면을 실제로 누르며,
// 창 목록·`IsHungAppWindow`·`SendMessageTimeout(WM_NULL)` 은 가상 머신 안(로그인된 화면, PowerShell·user32)에서 읽는다.
// 사용: node tests/web/e2e_win_toolbox.mjs <ergo-designer.exe> <WebView2Loader.dll> <캡처 폴더>
//   가상 머신은 미리 켜 두고(메모리 4G), 끝나면 부른 쪽이 stop. 시험 폴더는 C:\hx\tb 하나(앱·자료·APPDATA·LOCALAPPDATA 모두 그 안 — 진짜 자료·잠금 자리를 안 쓴다). 자료는 모두 지어낸 것.
//   SECTIONS=A,B,C,D,E 로 일부만 돌릴 수 있다. KEEP=1 이면 끝에 시험 폴더를 두고, 아니면 C:\hx\tb 만 지운다.
// 실패는 누그러뜨리지 않는다. 확인 못 한 것은 '# 못 함:' 줄로 따로 찍는다.
import { createWinvm, report, openTunnel, waitPage, pageTargets, WORK, VM_HOME } from "./winvm.mjs";
import { mkdirSync } from "node:fs";
import { connect, sleep } from "./cdp.mjs";

const [exe, dll, outDir] = process.argv.slice(2);
if (!exe || !dll || !outDir) { console.log("사용: node tests/web/e2e_win_toolbox.mjs <ergo-designer.exe> <WebView2Loader.dll> <캡처 폴더>"); process.exit(2); }
mkdirSync(outDir, { recursive: true }); mkdirSync(WORK, { recursive: true });
const { vm, ps, gui, winq } = createWinvm({ ps1: "e2e_tb.ps1" });
const { check, note, nope, results } = report();
const SEC = (process.env.SECTIONS || "A,B,C,D,E").split(",");
const ROOT = "C:\\hx\\tb";
const P = (s) => `plugin:hub|${s}`;

/** 로그인된 바탕 화면 안에서 PowerShell 본문을 돌린다(창 목록·메시지 보내기는 이쪽에서만 된다) — 결과는 `$r` → JSON */
async function guiq(body, waitMs = 40000) {
  ps(`Remove-Item ${VM_HOME}\\gq.json -ErrorAction SilentlyContinue`);
  gui(`$ErrorActionPreference='Continue'\ntry {\n${body}\n} catch { $r = @{ err = $_.Exception.Message } }\n[IO.File]::WriteAllText('${VM_HOME}\\gq.tmp', (ConvertTo-Json -InputObject $r -Compress -Depth 6), (New-Object Text.UTF8Encoding $false)); Move-Item ${VM_HOME}\\gq.tmp ${VM_HOME}\\gq.json -Force`);
  const t0 = Date.now();
  while (Date.now() - t0 < waitMs) {
    await sleep(500);
    const got = ps(`if (Test-Path ${VM_HOME}\\gq.json) { [Convert]::ToBase64String([IO.File]::ReadAllBytes('${VM_HOME}\\gq.json')) }`);
    if (got && /^[A-Za-z0-9+/=]+$/.test(got)) { try { return JSON.parse(Buffer.from(got, "base64").toString("utf8")); } catch { return { _raw: got.slice(0, 200) }; } }
  }
  return { _timeout: true };
}

const U32 = `
Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public class W9 {
  public delegate bool EP(IntPtr h, IntPtr l);
  [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
  [DllImport("user32.dll")] public static extern bool EnumWindows(EP p, IntPtr l);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsHungAppWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h, out int pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int ht, bool r);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", SetLastError=true)] public static extern IntPtr SendMessageTimeout(IntPtr h, uint m, IntPtr w, IntPtr l, uint f, uint t, out IntPtr res);
  public static List<string> List(int[] pids) {
    var o = new List<string>(); var set = new HashSet<int>(pids);
    EnumWindows((h, l) => {
      int pid; GetWindowThreadProcessId(h, out pid);
      if (!set.Contains(pid)) return true;
      var t = new StringBuilder(256); GetWindowText(h, t, 256); var c = new StringBuilder(128); GetClassName(h, c, 128);
      R r; GetWindowRect(h, out r);
      IntPtr res; IntPtr ok = SendMessageTimeout(h, 0, IntPtr.Zero, IntPtr.Zero, 0x3, 2000, out res);   // SMTO_BLOCK|SMTO_ABORTIFHUNG, 2초
      o.Add(h.ToInt64() + "|" + t + "|" + c + "|" + r.L + "|" + r.T + "|" + r.Rt + "|" + r.B + "|" + (IsWindowVisible(h) ? 1 : 0) + "|" + (IsHungAppWindow(h) ? 1 : 0) + "|" + (ok != IntPtr.Zero ? 1 : 0));
      return true; }, IntPtr.Zero);
    return o;
  }
}
'@
`;
/** 껍데기 프로세스(ergo-designer.exe)의 보이는 최상위 창 — { h, title, cls, l, t, w, hh, hung(IsHungAppWindow), resp(WM_NULL 2초 안에 답함) } + 프로세스 Responding */
async function wins() {
  const j = await guiq(`${U32}
$ps = @(Get-Process ergo-designer -ErrorAction SilentlyContinue); $pids = @($ps | ForEach-Object Id); if (-not $pids) { $pids = @(0) }
$r = @{ rows = @([W9]::List([int[]]$pids)); procResp = @($ps | ForEach-Object { [bool]$_.Responding }); n = $ps.Count }`);
  if (j._timeout || j.err || !j.rows) return { rows: [], procResp: [], n: 0, err: j };
  const rows = [].concat(j.rows).map((s) => { const a = s.split("|"); return { h: Number(a[0]), title: a[1], cls: a[2], l: +a[3], t: +a[4], w: +a[5] - +a[3], hh: +a[6] - +a[4], vis: a[7] === "1", hung: a[8] === "1", resp: a[9] === "1" }; })
    .filter((w) => w.vis && w.w > 20 && w.hh > 20 && !/^(IME|MSCTFIME|Default IME)/.test(w.cls) && !/^(tao_|Winit|TrayIconClass|WRY)/.test(w.cls));
  return { rows, procResp: [].concat(j.procResp ?? []), n: j.n };
}
const closeWin = (h) => guiq(`${U32}\n$r = @{ ok = [W9]::PostMessage([IntPtr]${h}, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }`);   // WM_CLOSE — 창의 [X] 와 같다
const moveWin = (h, x, y, w, hh) => guiq(`${U32}\n$r = @{ ok = [W9]::MoveWindow([IntPtr]${h}, ${x}, ${y}, ${w}, ${hh}, $true) }`);
/** 모든 창이 멈추지 않았는지 — 한 줄 요약과 참거짓 */
const sane = (w) => ({ ok: w.rows.length > 0 && w.rows.every((r) => !r.hung && r.resp) && w.procResp.every(Boolean), why: JSON.stringify({ n: w.n, procResp: w.procResp, rows: w.rows.map((r) => [r.title, r.hung ? "HUNG" : "", r.resp ? "" : "NORESP"].join("|")) }) });

// ---------- 앱 띄우기·붙기
const tunnel = openTunnel();
const conns = [];
let A = null;                                            // 허브 탭 화면(CDP)
const killApp = async () => { for (const c of conns) c.close(); conns.length = 0; A = null; ps("Get-Process ergo-designer -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1"); await sleep(800); };
const launch = () => gui(`$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9222'; $env:APPDATA='${ROOT}\\appdata'; $env:LOCALAPPDATA='${ROOT}\\local'; Start-Process '${ROOT}\\app\\ergo-designer.exe' -ArgumentList '--tab','hub','--profile','${ROOT}\\profile','--hub-data','${ROOT}\\hub','--pad-data','${ROOT}\\pad','--scope-from','${ROOT}\\scope'`);
const targets = pageTargets;
const floatUrls = async () => (await targets()).filter((x) => /float\//.test(x.url)).map((x) => x.url);
async function attachHub(timeoutS = 60) {
  const t0 = Date.now();
  while (Date.now() - t0 < timeoutS * 1000) {
    for (const t of (await targets()).filter((x) => !/float\//.test(x.url))) {
      let c; try { c = await connect(t.webSocketDebuggerUrl, outDir); } catch { continue; }
      const isHub = await c.ev("!!document.querySelector('.pane') && !!window.__ergo && !!window.__TAURI__").catch(() => false);
      if (isHub) { A = c; conns.push(c); return c; }
      c.close();
    }
    await sleep(1000);
  }
  throw new Error("허브 탭 WebView2 페이지에 못 붙음 — 페이지: " + JSON.stringify((await targets()).map((x) => x.url)));
}
async function attachFloat(kind, ms = 15000) {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) {
    const t = (await targets()).find((x) => x.url.includes(`float/${kind}.html`));
    if (t) { const c = await connect(t.webSocketDebuggerUrl, outDir); conns.push(c); await sleep(500); return c; }
    await sleep(500);
  }
  return null;
}
const waitFloats = async (pred, ms = 12000) => { const t0 = Date.now(); let u = []; while (Date.now() - t0 < ms) { u = await floatUrls(); if (pred(u)) return u; await sleep(400); } return u; };
const respondsIn = async (ms = 5000) => (await Promise.race([A.ev("1 + 1"), sleep(ms).then(() => "멈춤")])) === 2;
const inv = (cmd, args = {}) => A.ev(`window.__TAURI__.core.invoke(${JSON.stringify(P(cmd))}, ${JSON.stringify(args)}).then((v) => ({ ok: true, v }), (e) => ({ ok: false, e: String(e) }))`);
const stateTabs = () => A.ev("import(new URL('js/state.js', document.baseURI).href).then((m) => Object.entries(m.S.view.ws.instances).map(([id, i]) => ({ id, tool: i.tool })))");
const settingsFind = () => winq({}, `$f = Get-ChildItem '${ROOT}\\hub' -Recurse -Filter settings.json -ErrorAction SilentlyContinue | Select-Object -First 1; if ($f) { $r = @{ p = $f.FullName; b = [Convert]::ToBase64String([IO.File]::ReadAllBytes($f.FullName)) } } else { $r = @{ p = $null } }`);
const readWindowMemory = () => { const j = settingsFind(); try { const s = JSON.parse(Buffer.from(j.b, "base64").toString("utf8").replace(/^\uFEFF/, "")); return { path: j.p, uw: s.ui_window ?? null }; } catch { return { path: j && j.p, uw: null }; } };

/** 도구 모음 팝업 → [새 창] — 실제 단추를 누른다 */
async function clickToolboxWindowButton() {
  await A.click(".pane.left .tabbar [data-opener]");
  if (!(await A.waitFor("!!document.querySelector('.toolbox button[aria-label=\"새 창\"]')", 4000))) return false;
  await A.click('.toolbox button[aria-label="새 창"]');
  return true;
}
/** 탭이 n 개 이상 되게 도구 모음 팝업으로 연다(바로가기·할 일 번갈아) */
async function ensureTabs(n) {
  for (let i = 0; i < 4 && (await stateTabs()).length < n; i++) {
    await A.click(".pane.left .tabbar [data-opener]"); await A.clickText(".toolbox .tool-it", i % 2 ? "바로가기" : "할 일"); await sleep(700);
  }
}
/** 탭을 우클릭해 [새 창으로 열기] */
async function floatTabByMenu(nth) {
  await A.click(`.pane.left .tab:nth-child(${nth})`, 0, "right");
  await A.clickText(".menu .mi", "새 창으로 열기");
}

try {
  // ───────── 준비 — 가상 머신에 시험 폴더·앱을 둔다
  const pre = winq({}, `$r = @{ hx = (Test-Path 'C:\\hx'); tb = @(Get-ChildItem 'C:\\hx' -Filter 'tb*' -ErrorAction SilentlyContinue | ForEach-Object Name); keep = (Test-Path 'C:\\keep-toolbox') }`);
  note("준비 전 가상 머신: " + JSON.stringify(pre));
  if (pre.tb && [].concat(pre.tb).length) {
    ps(`New-Item -ItemType Directory -Force C:\\keep-toolbox | Out-Null; Get-ChildItem C:\\hx -Filter 'tb*' | ForEach-Object { Move-Item $_.FullName ('C:\\keep-toolbox\\' + $_.Name + '-' + (Get-Date -Format yyyyMMddHHmmss)) }`);
    note("옛 C:\\hx\\tb* 는 C:\\keep-toolbox\\ 로 옮김");
  }
  ps(`Get-Process ergo-designer -ErrorAction SilentlyContinue | Stop-Process -Force; New-Item -ItemType Directory -Force '${ROOT}\\app','${ROOT}\\appdata','${ROOT}\\local','${ROOT}\\profile','${ROOT}\\hub','${ROOT}\\pad','${ROOT}\\scope' | Out-Null`);
  vm("put", exe, "C:/hx/tb/app/ergo-designer.exe");
  vm("put", dll, "C:/hx/tb/app/WebView2Loader.dll");
  note("올림: " + ps(`(Get-Item '${ROOT}\\app\\ergo-designer.exe').Length`) + " B");

  launch();
  await attachHub();
  await A.waitFor("document.querySelector('.pane') && window.__TAURI__", 20000);
  await sleep(1500);
  if (await A.ev("!!document.querySelector('.fb-hint')")) { await A.click(".fb-hint"); await sleep(300); }
  note("허브 탭 embedded=" + (await A.ev("document.documentElement.dataset.frame")));
  let w0 = await wins();
  check("시작: 껍데기 창이 멈추지 않음(IsHungAppWindow·WM_NULL)", sane(w0).ok, sane(w0).why);
  const baseHandles = new Set(w0.rows.map((r) => r.h));
  const newWins = (w) => w.rows.filter((r) => !baseHandles.has(r.h));
  const hungNone = async (label) => { const w = await wins(); const s = sane(w); check(`${label}: 모든 창이 멈추지 않음(IsHungAppWindow false·WM_NULL 답함)`, s.ok, s.why); return w; };

  // ───────── A. 도구 모음 새 창 — 열기·닫기(X 와 같은 WM_CLOSE)·다시 열기, 자리 기억
  if (SEC.includes("A")) {
    const t0 = Date.now();
    check("A1. 허브 탭 [도구 모음] 팝업의 [새 창] 단추를 누를 수 있음(탭 안에서도 그려짐)", await clickToolboxWindowButton());
    check("A1. 누른 뒤 허브 탭이 멈추지 않음(5초 안 응답)", await respondsIn());
    let u = await waitFloats((x) => x.some((s) => s.includes("float/toolbox.html")));
    check(`A1. 도구 모음 창 페이지(float/toolbox.html)가 뜸 (${Date.now() - t0}ms)`, u.some((s) => s.includes("float/toolbox.html")), JSON.stringify(u));
    let w = await hungNone("A1 도구 모음 창이 뜬 뒤");
    const tbw = newWins(w).find((r) => /도구 모음/.test(r.title));
    check("A1. 실제 최상위 창이 생김(제목에 '도구 모음')", !!tbw && tbw.w > 150 && tbw.hh > 150, JSON.stringify(newWins(w).map((r) => r.title)));
    const tb = await attachFloat("toolbox", 8000);
    if (tb) {
      await tb.shot("a1-toolbox-cdp");
      check("A1. 새 창 안에 도구 일곱이 보임", (await tb.ev("document.querySelectorAll('.tool-it').length")) === 7, String(await tb.ev("document.querySelectorAll('.tool-it').length")));
    } else nope("도구 모음 창 CDP 붙기");
    // 같은 창을 한 번 더 누르면 새로 안 만들고 앞으로
    await clickToolboxWindowButton().catch(() => {}); await sleep(1500);
    u = await floatUrls();
    check("A2. [새 창]을 한 번 더 눌러도 도구 모음 창은 하나뿐", u.filter((s) => s.includes("float/toolbox.html")).length === 1, JSON.stringify(u));
    // 옮기고(자리 기억) → X 로 닫기
    if (tbw) {
      await moveWin(tbw.h, 420, 130, tbw.w, tbw.hh);
      let m = readWindowMemory();
      for (let i = 0; i < 5 && !(m.uw && m.uw.toolbox_window && m.uw.toolbox_window.x === 420); i++) { await sleep(2000); m = readWindowMemory(); }
      note("A3 설정 ui_window: " + JSON.stringify(m));
      check("A3. 옮긴 자리가 허브 설정 ui_window.toolbox_window 에 기억됨(단독판과 같은 자리·형식)", !!(m.uw && m.uw.toolbox_window && m.uw.toolbox_window.x === 420 && m.uw.toolbox_window.y === 130), JSON.stringify(m.uw));
      await closeWin(tbw.h);
      u = await waitFloats((x) => !x.some((s) => s.includes("float/toolbox.html")), 10000);
      check("A4. [X](WM_CLOSE)로 도구 모음 창이 닫힘", !u.some((s) => s.includes("float/toolbox.html")), JSON.stringify(u));
      await hungNone("A4 닫은 뒤");
      check("A4. 닫은 뒤 허브 탭이 멈추지 않음", await respondsIn());
      await clickToolboxWindowButton(); await waitFloats((x) => x.some((s) => s.includes("float/toolbox.html")));
      w = await wins();
      const again = newWins(w).find((r) => /도구 모음/.test(r.title));
      check("A5. 다시 열면 기억한 자리(420,130)", !!again && Math.abs(again.l - 420) <= 4 && Math.abs(again.t - 130) <= 4, again && [again.l, again.t].join(","));
      await hungNone("A5 다시 연 뒤");
    }
    // 열고 닫기 반복 — 5번(닫기는 창 안 float_close_me 와 X 를 번갈아)
    for (let i = 1; i <= 5; i++) {
      u = await floatUrls();
      if (!u.some((s) => s.includes("float/toolbox.html"))) { await clickToolboxWindowButton(); await waitFloats((x) => x.some((s) => s.includes("float/toolbox.html"))); }
      const wt = newWins(await wins()).find((r) => /도구 모음/.test(r.title));
      if (!wt) { check(`A6.${i} 도구 모음 창이 있음`, false); continue; }
      if (i % 2) await closeWin(wt.h); else { const c = await attachFloat("toolbox", 4000); if (c) await c.ev(`window.__TAURI__.core.invoke(${JSON.stringify(P("float_close_me"))})`).catch(() => {}); }
      await waitFloats((x) => !x.some((s) => s.includes("float/toolbox.html")), 8000);
    }
    check("A6. 열고 닫기 5번 뒤 허브 탭이 멈추지 않음", await respondsIn());
    await hungNone("A6 열고 닫기 5번 뒤");
    if ((await floatUrls()).some((s) => s.includes("float/toolbox.html"))) { const wt = newWins(await wins()).find((r) => /도구 모음/.test(r.title)); if (wt) await closeWin(wt.h); await waitFloats((x) => !x.some((s) => s.includes("float/toolbox.html")), 8000); }
  }

  // ───────── B. 탭 새 창 — 우클릭 [새 창으로 열기] → 닫기 → 다시 열기
  if (SEC.includes("B")) {
    await A.click(".pane.left .tabbar [data-opener]"); await A.clickText(".toolbox .tool-it", "바로가기"); await sleep(600);
    await A.click(".pane.left .tabbar [data-opener]"); await A.clickText(".toolbox .tool-it", "할 일"); await sleep(800);
    const tabsNow = await A.tabs("left");
    note("B 탭 줄: " + JSON.stringify(tabsNow));
    for (let i = 1; i <= 3; i++) {
      const t0 = Date.now();
      await floatTabByMenu(1);
      const u = await waitFloats((x) => x.some((s) => /float\/tab\.html/.test(s)), 12000);
      check(`B${i}. 탭 [새 창으로 열기] → 탭 창 페이지(float/tab.html)가 뜸 (${Date.now() - t0}ms)`, u.some((s) => /float\/tab\.html/.test(s)), JSON.stringify(u));
      check(`B${i}. 열린 뒤 허브 탭이 멈추지 않음`, await respondsIn());
      const w = await hungNone(`B${i} 탭 창이 뜬 뒤`);
      const tw = newWins(w).find((r) => !/도구 모음/.test(r.title));
      check(`B${i}. 실제 최상위 창이 생김`, !!tw, JSON.stringify(newWins(w).map((r) => r.title)));
      check(`B${i}. 본 칸에 '새 창에서 열려 있습니다' 자리표시`, await A.waitFor("!!document.querySelector('.fl-place')", 4000));
      if (i === 1) { const c = await attachFloat("tab", 4000); if (c) await c.shot("b1-tab-cdp"); await A.shot("b1-hub-placeholder"); }
      if (tw) await closeWin(tw.h);
      const u2 = await waitFloats((x) => !x.some((s) => /float\/tab\.html/.test(s)), 10000);
      check(`B${i}. [X](WM_CLOSE)로 닫으면 창이 사라지고 자리표시도 사라짐(float:tab-closed)`, !u2.some((s) => /float\/tab\.html/.test(s)) && (await A.waitFor("!document.querySelector('.fl-place')", 5000)), JSON.stringify(u2));
      await hungNone(`B${i} 닫은 뒤`);
    }
  }

  // ───────── C. 탭 창을 닫는 것과 다른 탭 창을 여는 것이 겹쳐도 — 시간차를 쓸어 가며 반복
  if (SEC.includes("C")) {
    await ensureTabs(2);
    const tabs = await stateTabs();
    check("C0. 시험에 쓸 탭이 둘 이상", tabs.length >= 2, JSON.stringify(tabs));
    if (tabs.length >= 2) {
      let X = tabs[0].id, Y = tabs[1].id;
      let r0 = await inv("float_tab_open", { id: X });
      check("C0. 첫 탭 창을 연다", r0.ok, JSON.stringify(r0));
      await waitFloats((x) => x.filter((s) => /float\/tab\.html/.test(s)).length === 1);
      // 닫기를 두 갈래로: CDP(창 안 float_close_me — 같은 순간) · WM_CLOSE(가상 머신 쪽 — offsets ms 만큼 늦게 연다)
      const offsets = [0, 0, 300, 700, 1000, 1400, 1800, 2200];
      for (let i = 0; i < offsets.length; i++) {
        const xUrl = (await floatUrls()).find((s) => /float\/tab\.html/.test(s));
        const closeInPage = i < 2;
        let race;
        if (closeInPage) {
          const px = await attachFloat("tab", 4000);
          race = await Promise.all([inv("float_tab_open", { id: Y }), px ? px.ev(`window.__TAURI__.core.invoke(${JSON.stringify(P("float_close_me"))})`).then(() => "closed", (e) => "err " + e) : "no-page"]);
        } else {
          const xw = newWins(await wins()).find((r) => !/도구 모음/.test(r.title));
          const closing = xw ? closeWin(xw.h) : Promise.resolve({ no: 1 });
          await sleep(offsets[i]);
          const opened = inv("float_tab_open", { id: Y });
          race = await Promise.all([opened, closing]);
        }
        const u = await waitFloats((x) => x.filter((s) => /float\/tab\.html/.test(s)).length >= 1, 12000);
        await sleep(1200);
        const alive = await respondsIn(6000);
        const w = await wins(); const s = sane(w);
        check(`C${i + 1}. 닫기·열기가 겹침(${closeInPage ? "창 안 close_me 동시" : "WM_CLOSE +" + offsets[i] + "ms"}) → 허브 탭 응답·창 멈춤 없음`, alive && s.ok, `alive=${alive} ${s.why} race=${JSON.stringify(race[0])} 창페이지=${u.length}`);
        const tabWins = (await floatUrls()).filter((x) => /float\/tab\.html/.test(x)).length;
        check(`C${i + 1}. 탭 창은 많아야 둘(닫히는 중인 것까지)`, tabWins <= 2, String(tabWins));
        if (tabWins > 1) await sleep(2500);
        // 다음 판은 반대 탭을 닫고 이쪽을 연다 — 남은 창이 없으면 Y 를 다시 연다
        if ((await floatUrls()).filter((x) => /float\/tab\.html/.test(x)).length === 0) { await inv("float_tab_open", { id: Y }); await waitFloats((x) => x.some((s) => /float\/tab\.html/.test(s))); }
        [X, Y] = [Y, X];
        void xUrl;
      }
      // 마무리 — 남은 탭 창 모두 닫기
      for (const wt of newWins(await wins()).filter((r) => !/도구 모음/.test(r.title))) await closeWin(wt.h);
      await waitFloats((x) => !x.some((s) => /float\/tab\.html/.test(s)), 12000);
      await hungNone("C 끝");
    }
  }

  // ───────── D. 시계·알람 창이 떠 있는 채로 — 도구 모음·탭 창 열고 닫기
  if (SEC.includes("D")) {
    const rc = await inv("float_clock_set_on", { on: true });
    check("D0. 바탕화면 시계를 켠다", rc.ok, JSON.stringify(rc));
    const ck = await attachFloat("clock", 12000);
    check("D0. 시계 창 페이지가 뜸", !!ck);
    // 알람: 곧 울릴 할 일 하나(지어낸 것)
    const vmNow = () => { const t = ps("Get-Date -Format 'yyyy-MM-dd HH:mm:ss'").split(/[ :-]/).map(Number); return new Date(t[0], t[1] - 1, t[2], t[3], t[4], t[5]); };
    const two = (n) => String(n).padStart(2, "0");
    const at = new Date(vmNow().getTime() + 80000);
    const st = await inv("todo_call", { name: "state", args: {} });
    const cid = st.ok && st.v && st.v.board && st.v.board.columns[0].id;
    const mk = await inv("todo_call", { name: "save_form", args: { form: { title: "알람 시험(지어낸 것)", cid, priority: "normal", start: "", due: "", note: "", label: "", alarm_on: true, alarm_date: `${at.getFullYear()}-${two(at.getMonth() + 1)}-${two(at.getDate())}`, alarm_time: `${two(at.getHours())}:${two(at.getMinutes())}` } } });
    check("D0. 곧 울릴 알람 할 일을 만든다", mk.ok, JSON.stringify(mk).slice(0, 200));
    let al = null;
    for (let i = 0; i < 100 && !al; i++) { al = (await floatUrls()).find((s) => s.includes("float/alarm.html")); if (!al) await sleep(2000); }
    check("D0. 알람 창이 뜸(울릴 시각 뒤 20초 주기 안)", !!al);
    let w = await hungNone("D0 시계·알람 창이 뜬 뒤");
    note("D0 창 목록: " + JSON.stringify(w.rows.map((r) => r.title)));
    // 도구 모음 + 탭 창을 그 위에서 열고 닫는다
    for (let i = 1; i <= 3; i++) {
      await clickToolboxWindowButton(); await waitFloats((x) => x.some((s) => s.includes("float/toolbox.html")));
      await hungNone(`D${i} 도구 모음 창을 더한 뒤`);
      await ensureTabs(2);
      const tabs = await stateTabs();
      check(`D${i}. 도구 모음 창 페이지가 떠 있음`, (await floatUrls()).some((s) => s.includes("float/toolbox.html")));
      const ro = await inv("float_tab_open", { id: tabs[i % 2 ? 0 : tabs.length - 1].id });
      check(`D${i}. 시계·알람 창이 떠 있는 채로 탭 새 창을 연다`, ro.ok && ro.v === "opened", JSON.stringify(ro));
      check(`D${i}. 탭 창 페이지가 뜸`, (await waitFloats((x) => x.some((s) => /float\/tab\.html/.test(s)))).some((s) => /float\/tab\.html/.test(s)));
      await sleep(800);
      await hungNone(`D${i} 탭 창까지 더한 뒤`);
      for (const wt of newWins(await wins()).filter((r) => /도구 모음/.test(r.title) || !/알람|시계/.test(r.title))) { if (/알람|시계/.test(wt.title)) continue; await closeWin(wt.h); await sleep(400); }
      await waitFloats((x) => !x.some((s) => s.includes("float/toolbox.html")) && !x.some((s) => /float\/tab\.html/.test(s)), 12000);
      check(`D${i}. 닫은 뒤 허브 탭 응답`, await respondsIn());
      const fl = await floatUrls();
      check(`D${i}. 시계·알람 창은 그대로 떠 있음`, fl.some((s) => s.includes("float/clock.html")) && fl.some((s) => s.includes("float/alarm.html")), JSON.stringify(fl));
      await hungNone(`D${i} 닫은 뒤`);
    }
    await A.shot("d-final-hub");
  }

  // ───────── E. 결함 찾기 1회차 반영(R0748) — 권한 나누기·허브 탭 새로 읽기·새 창 저장 실패·이벤트(Rust 가 내는 float:ws·float:action)
  if (SEC.includes("E")) {
    const call = (c, cmd, args = {}) => c.ev(`window.__TAURI__.core.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)}).then((v) => ({ ok: true, v }), (e) => ({ ok: false, e: String(e) }))`);
    const denied = (r) => !r.ok && /not allowed/i.test(r.e);
    const NOTICE = "import(new URL('vendor/toast.js', document.baseURI).href).then((m) => m.toastHistory().at(-1)?.text ?? '')";   // 가장 최근 알림 글(cdp.mjs NOTICE 와 같고, 껍데기 전용 출처라 절대 경로 대신 문서 기준 주소)
    // float_close_me 는 창을 부수므로 답이 안 올 수 있다(CDP 시간 초과) — 오류는 삼킨다
    const closeTabWins = async () => {
      for (let k = 0; k < 4; k++) { const c = await attachFloat("tab", 1500); if (!c) break; await call(c, P("float_close_me")).catch(() => {}); await sleep(1000); }
      await waitFloats((x) => !x.some((s) => /float\/tab\.html/.test(s)), 12000);
    };
    const todoNth = async () => (await A.tabs("left")).findIndex((t) => t.includes("할 일")) + 1;
    const dismissDialog = async () => { await A.ev("document.querySelector('.dialog button')?.click()"); await sleep(300); };
    await ensureTabs(2);
    await closeTabWins();
    const n0 = await todoNth();
    check("E0. 할 일 탭이 있음", n0 > 0, JSON.stringify(await A.tabs("left")));
    await floatTabByMenu(n0);
    const F = await attachFloat("tab", 15000);
    check("E0. 할 일 탭 새 창이 뜨고 화면에 붙음", !!F);
    if (F) {
      await F.waitFor("!!document.querySelector('.tool-host > *')", 15000);
      // E1 — 탭 새 창 권한(capabilities/float-tab.json): 화면이 부르는 낱개만. 새 창 열기·닫기·목록·저장 시키기·도구 모음·모두 끄기 같은 것은 ACL 이 거절한다(몸체가 돌지 않게 틀린 인자도 같이)
      const probes = [["float_toolbox_open", { side: 1 }], ["float_tab_open", {}], ["float_tab_forget", {}], ["float_flush_all", { saveOnly: "x" }], ["float_can_open", {}], ["float_tab_list", {}], ["float_task_edit", {}], ["float_toolbox_choose", {}], ["float_all_off", {}], ["float_all_on", {}], ["float_actions_take", {}], ["float_show_main", {}], ["float_clock_tick", {}]];
      const got = {};
      for (const [c, a] of probes) got[c] = await call(F, P(c), a);
      check("E1. 탭 새 창은 열기·닫기·목록·저장 시키기·일 맡기기·도구 모음 선택·모두 끄기·쌓인 일·시계 전용 명령을 못 부름(not allowed)", probes.every(([c]) => denied(got[c])), JSON.stringify(Object.fromEntries(Object.entries(got).filter(([, r]) => !denied(r)))));
      const info = await call(F, P("float_info"));
      check("E1. 탭 새 창이 자기 창 정보(float_info)는 부름", info.ok && info.v.kind === "tab", JSON.stringify(info).slice(0, 200));
      const hubDenied = {};
      for (const c of ["float_info", "float_flush_done", "float_toolbox_choose", "float_ready"]) hubDenied[c] = await call(A, P(c), c === "float_flush_done" ? { id: 1 } : {});
      check("E1. 허브 탭은 창 쪽 명령(float_info·float_flush_done·float_toolbox_choose·float_ready)을 못 부름", Object.values(hubDenied).every(denied), JSON.stringify(hubDenied).slice(0, 300));
      // E2 — 허브 탭은 이벤트를 내보내지 못한다(듣기만) · 새 창을 여는 쪽 명령은 부를 수 있다
      const em = await A.ev("window.__TAURI__.event.emit('probe:e2e', {}).then(() => 'ok', (e) => String(e))");
      check("E2. 허브 탭이 이벤트를 내보내려 하면 거절(core:event:allow-emit 없음)", /not allowed/i.test(String(em)), String(em));
      const can = await inv("float_can_open"), lst = await inv("float_tab_list");
      check("E2. 허브 탭은 float_can_open(주인 확인)·float_tab_list(열린 새 창 목록)를 부름 — 목록에 방금 연 탭이 있음", can.ok && lst.ok && Array.isArray(lst.v) && lst.v.length === 1, JSON.stringify({ can, lst }));
      // E3 — 동기화가 설정을 바꿨다는 알림을 새 창도 받는다(껍데기가 보내는 hub:settings-changed — 여기서는 같은 이벤트를 새 창 쪽에서 내보내 본다)
      const countDoc = "window.__sc = 0; document.addEventListener('hub:settings-changed', () => { window.__sc++; });";
      await F.ev(countDoc); await A.ev(countDoc);
      // 허브 탭·새 창은 이벤트를 내보내지 못하므로(emit 권한 없음) 진짜 길로 보낸다: 설정 탭이 `prefs_set tray_close`(현재 값 그대로) → Rust `settings_changed` → `hub:settings-changed` 방송.
      // 설정 탭은 막대(bar) 웹뷰의 `shell_switch_tab` 으로 연다 — 열려 있는 웹뷰 가운데 `prefs_state` 가 되는 것이 설정 탭이다. 끝나면 허브 탭으로 되돌린다
      let sentSettings = false;
      {
        const tryOn = async (pred, expr, accept) => { for (const t of await targets()) { if (/float\//.test(t.url)) continue; let c; try { c = await connect(t.webSocketDebuggerUrl, outDir); } catch { continue; } conns.push(c); if (await c.ev(pred).catch(() => false)) { const r = await c.ev(expr).catch((e) => ({ err: String(e) })); if (accept(r)) return { c, r }; } } return null; };
        const switchTo = (id) => tryOn("!!window.__ergo", `window.__ergo.invoke('shell_switch_tab', { id: '${id}' }).then(() => 'ok', (e) => 'err ' + e)`, (r) => r === 'ok');
        for (let k = 0; k < 6 && !sentSettings; k++) {
          const sw = await switchTo("settings"); await sleep(1500);
          const hit = await tryOn("!!window.__ergo", "window.__ergo.invoke('prefs_state', {}).then((v) => v, () => null)", (r) => r && typeof r === "object" && "tray_close" in r);   // 설정 탭만 받는다
          if (hit && hit.r && typeof hit.r === "object") {
            const cur = hit.r.tray_close;
            sentSettings = !!(await hit.c.ev(`window.__ergo.invoke('prefs_set', { key: 'tray_close', value: ${JSON.stringify(cur !== false)} }).then(() => true, () => false)`));
          }
          if (sw === null) await sleep(1000);
        }
        await switchTo("hub"); await sleep(800);
      }
      note("E3 설정 탭이 prefs_set 으로 hub:settings-changed 를 보냄: " + sentSettings);
      await sleep(1200);
      check("E3. hub:settings-changed(Rust 가 방송) → 허브 탭·탭 새 창 모두 문서 이벤트를 받음", sentSettings && (await A.ev("window.__sc")) >= 1 && (await F.ev("window.__sc")) >= 1, `보냄 ${sentSettings} · 허브 탭 ${await A.ev("window.__sc")} · 새 창 ${await F.ev("window.__sc")}`);
      // E4 — 찾기 탭의 할 일 링크(find 포함)가 새 창에 닿는다: 허브 탭 → float_task_edit → Rust 가 float:action 을 냄
      await F.ev("window.__fa = []; window.__TAURI__.event.listen('float:action', (e) => { window.__fa.push(e.payload); })"); await sleep(300);
      await A.ev("window.__ergoLink({ kind: 'task', id: 'ZZ-1', find: '탐색어' })"); await sleep(1500);
      const fa = await F.ev("window.__fa");
      check("E4. 허브 탭의 할 일 링크(find) → 새 창이 float:action edit_task 를 find 와 함께 받음", fa.some((p) => p.action === "edit_task" && p.id === "ZZ-1" && p.find === "탐색어"), JSON.stringify(fa));
      await dismissDialog();
      // E5 — 허브 탭을 새로 읽어도(껍데기 안 허브 탭 다시 읽기) 새 창에 있는 탭이 자리표시로 시작한다
      await A.send("Page.reload");
      await sleep(1500);
      const back = await A.waitFor("!!document.querySelector('.pane') && !!window.__TAURI__ && !!window.__ergo", 30000);
      await sleep(1500);
      check("E5. 새로 읽은 허브 탭이 돌아옴", back);
      const ph = await A.waitFor("!!document.querySelector('.fl-place')", 8000);
      check("E5. 새로 읽은 뒤에도 새 창에 있는 탭은 본 칸에서 자리표시(본문이 두 곳에 살지 않음)", ph);
      await A.click(`.pane.left .tab:nth-child(${await todoNth()})`, 0, "right");
      check("E5. 그 탭 메뉴는 [새 창 앞으로 가져오기]", (await A.texts(".menu .mi")).includes("새 창 앞으로 가져오기"), (await A.texts(".menu .mi")).join("|"));
      await A.ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))");
      // E6 — 새 창 탭 저장이 실패하면 종료 준비가 '저장 못 함'(dirty)으로 답한다(껍데기가 끝내지 않는다)
      const spy = await A.ev("(() => { window.__reportOrig = window.__ergo.report; window.__reps = []; window.__ergo.report = (k, d) => { window.__reps.push([k, d]); }; window.__ergo.report('probe', 1); return window.__reps.length; })()");
      check("E6. 시험용 보고 가로채기(준비 답을 읽으려고)", spy === 1);
      await F.ev("import(new URL('../js/exit.js', document.baseURI).href).then((m) => { window.__rmFail = m.addExitHook('e:fail', '시험 저장', () => { throw '디스크 가득'; }, { save: true }); })"); await sleep(300);
      let t0 = Date.now();
      await A.ev("window.__reps.length = 0; window.__ergoQuit()");
      let ms = Date.now() - t0;
      let rep = await A.ev("window.__reps.filter(([k]) => k === 'quit_flush').map(([, d]) => d)");
      check(`E6. 새 창 저장 실패 → 종료 준비가 dirty 로 답하고 이유에 새 창·실패 글이 있음 (${ms}ms)`, rep.length === 1 && rep[0].dirty === true && /새 창/.test(rep[0].reason) && /디스크 가득/.test(rep[0].reason), JSON.stringify(rep));
      await dismissDialog();
      await F.ev("window.__rmFail()"); await sleep(300);
      await A.ev("window.__reps.length = 0; window.__ergoQuit()");
      rep = await A.ev("window.__reps.filter(([k]) => k === 'quit_flush').map(([, d]) => d)");
      check("E6. 실패한 저장을 풀면 준비가 깨끗이(dirty 아님) 답함", rep.length === 1 && rep[0].dirty === false, JSON.stringify(rep));
      // E7 — 새 창이 저장을 끝내지 못해도 껍데기 준비 한계(5초) 안에 답이 온다(기다림 3.5초)
      await F.ev("import(new URL('../js/exit.js', document.baseURI).href).then((m) => { window.__rmHang = m.addExitHook('e:hang', '멈춘 저장', () => new Promise(() => {}), { save: true }); })"); await sleep(300);
      t0 = Date.now();
      await A.ev("window.__reps.length = 0; window.__ergoQuit()");
      ms = Date.now() - t0;
      rep = await A.ev("window.__reps.filter(([k]) => k === 'quit_flush').map(([, d]) => d)");
      check(`E7. 새 창이 저장을 끝내지 못해도 준비 답이 껍데기 한계(5초) 안에(${ms}ms) {dirty, timeout:true}(저장 실패가 아니라 답 없음)로 옴`, rep.length === 1 && rep[0].dirty === true && rep[0].timeout === true && /마치지 못했습니다/.test(rep[0].reason) && ms < 5000 && ms > 2500, `${ms}ms ${JSON.stringify(rep)}`);
      await dismissDialog();
      await F.ev("window.__rmHang()"); await sleep(300);
      // E8 — 본 칸에서 새 창에 있는 탭을 닫을 때 그 창이 저장하지 못하면 창을 닫지 않고 알린다(저장 못 한 내용을 잃지 않게)
      await F.ev("import(new URL('../js/exit.js', document.baseURI).href).then((m) => { window.__rmFail = m.addExitHook('e:fail2', '시험 저장', () => { throw '디스크 가득'; }); })"); await sleep(300);
      await A.click(`.pane.left .tab:nth-child(${await todoNth()}) .tc`); await sleep(2500);
      const still = (await floatUrls()).some((s) => /float\/tab\.html/.test(s));
      check("E8. 저장 못 하는 새 창의 탭을 본 칸에서 닫아도 새 창은 닫히지 않음", still, JSON.stringify(await floatUrls()));
      check("E8. 닫지 않은 까닭을 알림('새 창은 닫지 않았습니다 … 디스크 가득')", /새 창은 닫지 않았습니다/.test(await A.ev(NOTICE)) && /디스크 가득/.test(await A.ev(NOTICE)), await A.ev(NOTICE));
      await F.ev("window.__rmFail()"); await sleep(300);
      await closeTabWins();
      check("E8. 풀고 새 창을 닫으면 닫힘", !(await floatUrls()).some((s) => /float\/tab\.html/.test(s)));
      await hungNone("E 앞 절 끝");
      // E9 — 저장이 되면 본 칸에서 탭을 닫을 때 새 창도 같이 닫힌다
      await ensureTabs(2);
      await floatTabByMenu(await todoNth());
      const F2 = await attachFloat("tab", 12000);
      check("E9. 탭 새 창을 다시 열 수 있음", !!F2);
      await A.click(`.pane.left .tab:nth-child(${await todoNth()}) .tc`); await sleep(500);
      const gone = await waitFloats((x) => !x.some((s) => /float\/tab\.html/.test(s)), 12000);
      check("E9. 저장이 되면 본 칸에서 탭을 닫을 때 새 창도 닫힘", !gone.some((s) => /float\/tab\.html/.test(s)), JSON.stringify(gone));
      await hungNone("E9 뒤");
      // E10 — 작업 공간이 바뀌면 Rust 가 float:ws 를 새 창 도구 모음에 낸다(허브 탭은 내보내지 않는다)
      await ensureTabs(1);
      check("E10. 도구 모음 새 창을 연다", await clickToolboxWindowButton());
      const TB = await attachFloat("toolbox", 15000);
      check("E10. 도구 모음 창이 뜨고 화면에 붙음", !!TB);
      if (TB) {
        await TB.ev("window.__ws = []; window.__TAURI__.event.listen('float:ws', (e) => { window.__ws.push(e.payload); })"); await sleep(500);
        await inv("ws_set_split", { on: true }); await sleep(1500);
        const got1 = await TB.ev("window.__ws.map((v) => v && v.ws && v.ws.split && v.ws.split.on)");
        await inv("ws_set_split", { on: false }); await sleep(1200);
        const got2 = await TB.ev("window.__ws.map((v) => v && v.ws && v.ws.split && v.ws.split.on)");
        check("E10. 분할을 켜고 끄면 도구 모음 창이 float:ws 를 차례로 받음(켜짐 → 꺼짐)", got1.includes(true) && got2.length >= 2 && got2.at(-1) === false, JSON.stringify({ got1, got2 }));
        // E11a — 도구 모음 새 창도 이벤트를 내보내지 못한다(float.json: core:default 대신 듣기·듣기 해제만)
        const emTB = await TB.ev("window.__TAURI__.event.emit('float:tab-closed', { id: 'x' }).then(() => 'ok', (e) => String(e))");
        check("E11. 도구 모음 새 창은 이벤트를 내보내지 못함(emit 거절)", /not allowed/i.test(emTB), emTB);
        check("E11. 도구 모음 새 창은 듣기는 됨", (await TB.ev("window.__TAURI__.event.listen('probe:tb', () => {}).then(() => 'ok', (e) => String(e))")) === "ok");
        await call(TB, P("float_close_me")).catch(() => {});
        await waitFloats((x) => !x.some((s) => s.includes("float/toolbox.html")), 10000);
      }
      await hungNone("E 끝");

      // E11 — 탭 새 창도 이벤트는 듣기만(float-tab.json) — 새 창 스크립트가 float:tab-closed·float:flush 같은 앱 알림을 위조하지 못한다(결함 찾기 2회차 5). 창 동작(끌기·저장·닫기)은 앞 절이 이미 본다
      await ensureTabs(2);
      await floatTabByMenu(await todoNth());
      const F3 = await attachFloat("tab", 15000);
      check("E11. 탭 새 창이 다시 뜸", !!F3);
      if (F3) {
        await F3.waitFor("!!document.querySelector('.tool-host > *')", 15000);
        const emT = await F3.ev("window.__TAURI__.event.emit('float:tab-closed', { id: 'x' }).then(() => 'ok', (e) => String(e))");
        check("E11. 탭 새 창은 이벤트를 내보내지 못함(emit 거절)", /not allowed/i.test(emT), emT);
        const emT2 = await F3.ev("window.__TAURI__.event.emitTo('main', 'float:flush', {}).then(() => 'ok', (e) => String(e))");
        check("E11. 탭 새 창은 emit_to 도 못함", /not allowed/i.test(emT2), emT2);
        check("E11. 탭 새 창은 듣기는 됨", (await F3.ev("window.__TAURI__.event.listen('probe:tab', () => {}).then(() => 'ok', (e) => String(e))")) === "ok");

        // E12 — 저장 훅이 멈춘 새 창을 X 로 닫을 때도 영영 막히지 않는다: 10초 뒤 [그래도 닫기] 를 묻고, 누르면 닫힌다(결함 찾기 2회차 1)
        await F3.ev("import(new URL('../js/exit.js', document.baseURI).href).then((m) => { window.__rmHang2 = m.addExitHook('e:hang2', '멈춘 저장', () => new Promise(() => {})); })"); await sleep(300);
        const tw3 = newWins(await wins()).find((r) => !/도구 모음|알람|시계/.test(r.title));
        check("E12. 닫을 새 창이 보임", !!tw3, JSON.stringify(newWins(await wins()).map((r) => r.title)));
        if (tw3) try {
          const tClose = Date.now();
          await closeWin(tw3.h);
          const asked = await F3.waitFor("!!document.querySelector('.dialog')", 16000);
          const askMs = Date.now() - tClose;
          check(`E12. 저장 훅이 멈춰도 닫기가 막히지 않고 약 10초 뒤 [그래도 닫기] 를 물음(${askMs}ms)`, asked && askMs > 8000 && askMs < 15000, String(askMs));
          if (asked) {
            check("E12. 묻는 글에 '끝나지 않았습니다'", /끝나지 않았습니다/.test(await F3.ev("document.querySelector('.dialog')?.textContent || ''")));
            await F3.clickText(".dialog button", "그래도 닫기"); await sleep(500);
            const gone3 = await waitFloats((x) => !x.some((s) => /float\/tab\.html/.test(s)), 10000);
            check("E12. [그래도 닫기] 로 창이 닫힘", !gone3.some((s) => /float\/tab\.html/.test(s)), JSON.stringify(gone3));
          }
        } catch (e) { check("E12. 시험 중 예외(창이 부서지며 답이 끊김 등)", false, String(e).slice(0, 160)); }
        await hungNone("E12 뒤");
        await closeTabWins();
      }

      // E13 — 새 창이 저장 훅에서 멈춘 채 껍데기 종료(주 창 [X], 설정 ui.tray_close=꺼짐 → 진짜 끝내기): 첫 종료는 막혀 앱이 남고, 30초 안 두 번째 종료로 끝난다(결함 찾기 2회차 1 — 전엔 새 창이 3.5초 안에 답하지 못하면 매번 막혔다)
      // 이 시험은 앱을 끝내므로 맨 뒤에 둔다
      await A.ev("window.__ergo.report = window.__reportOrig");   // E6 의 보고 가로채기를 풀어 껍데기가 진짜 답을 받게 한다
      await ensureTabs(2);
      const sv = await inv("conf_window_set", { key: "tray_close", value: false }); await sleep(500);
      check("E13. 설정 '창 닫기(X) 는 끝내기'(ui.tray_close 끔)로 바꿈 — 주 창 [X] 가 진짜 끝내기 길을 탐", sv.ok, JSON.stringify(sv));
      await floatTabByMenu(await todoNth());
      const F4 = await attachFloat("tab", 15000);
      check("E13. 탭 새 창이 뜸", !!F4);
      if (F4) {
        await F4.waitFor("!!document.querySelector('.tool-host > *')", 15000);
        await F4.ev("import(new URL('../js/exit.js', document.baseURI).href).then((m) => { window.__rmHang3 = m.addExitHook('e:hang3', '멈춘 저장', () => new Promise(() => {}), { save: true }); })"); await sleep(300);
        const mainW = () => wins().then((w) => w.rows.find((r) => r.title === "ErgoDesigner"));
        const alive = () => winq({}, "$r = @{ n = @(Get-Process ergo-designer -ErrorAction SilentlyContinue).Count }").n;
        const m1 = await mainW();
        check("E13. 주 창이 보임", !!m1, "");
        if (m1) {
          const t1 = Date.now();
          await closeWin(m1.h);
          await sleep(9000);   // 준비는 새 창 3.5초 + 껍데기 한계 안
          const n1 = await alive();
          check(`E13. 첫 종료(새 창 응답 없음): 앱이 끝나지 않고 남음(프로세스 ${n1}개, ${Date.now() - t1}ms 뒤)`, n1 >= 1, String(n1));
          const m2 = await mainW();
          check("E13. 첫 종료 뒤 주 창이 다시 보임(저장 안 된 것을 알리려고 앞에 냄)", !!m2, "");
          if (m2) {
            const t2 = Date.now();
            await closeWin(m2.h);
            let n2 = n1;
            for (let i = 0; i < 20 && n2 > 0; i++) { await sleep(1000); n2 = await alive(); }
            check(`E13. 30초 안 두 번째 종료로 강제 종료됨(프로세스 ${n2}개, ${Date.now() - t2}ms)`, n2 === 0, String(n2));
          }
        }
      }
    }
  }

  const wEnd = await wins();
  note("끝 창 목록: " + JSON.stringify(wEnd.rows.map((r) => [r.title, r.hung ? "HUNG" : "ok"])));
} catch (e) {
  check("시험 중 예외", false, e && e.stack || e);
}
await killApp();
if (!process.env.KEEP) ps(`Remove-Item -Recurse -Force '${ROOT}' -ErrorAction SilentlyContinue`);
tunnel.kill();
const { pass, fail } = results();
console.log(`\n${pass} 통과, ${fail} 실패`);
process.exit(fail ? 1 : 0);
