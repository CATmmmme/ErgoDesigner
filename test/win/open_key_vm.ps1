# 조합키로 디자이너 바로 열기(R0758) 실제 키 시험 — 윈도에 로그인된 바탕 화면에서 돌린다(가상 머신용). 진짜 키 입력(SendInput)을 보내므로 도는 동안 만지지 않는다.
#   powershell -ExecutionPolicy Bypass -File open_key_vm.ps1 -Exe <설치된 ErgoDesigner exe> -ProfileDir <시험용 프로필 폴더> -Out <결과.json>
# -ProfileDir 는 앱 인자 --profile 로 넘긴다(shell-state.json 이 여기 생긴다). 허브·패드·범위·상태·APPDATA 도 그 아래 하위 폴더를 쓴다 — 진짜 자료 폴더는 안 건드린다.
# ErgoDesigner 가 이미 켜져 있으면(단일 실행이라 시험이 섞인다) 아무것도 하지 않고 끝낸다. 종료 코드: 모두 통과 0, 그 밖 1.
param(
  [Parameter(Mandatory = $true)][string]$Exe,
  [Parameter(Mandatory = $true)][string]$ProfileDir,
  [Parameter(Mandatory = $true)][string]$Out
)
$ErrorActionPreference = 'Stop'

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class OK {
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx; public int dy; public uint mouseData; public uint dwFlags; public uint time; public IntPtr extra; }
  [StructLayout(LayoutKind.Sequential)] public struct KEYBDINPUT { public ushort vk; public ushort scan; public uint flags; public uint time; public IntPtr extra; }
  [StructLayout(LayoutKind.Explicit)] public struct UNION { [FieldOffset(0)] public MOUSEINPUT mi; [FieldOffset(0)] public KEYBDINPUT ki; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public UNION u; }
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct PLACEMENT { public int length; public int flags; public int showCmd; public int minX, minY, maxX, maxY; public RECT normal; }
  delegate bool EnumProc(IntPtr h, IntPtr l);
  [DllImport("user32.dll", SetLastError = true)] static extern uint SendInput(uint n, INPUT[] p, int size);
  [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint type);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc f, IntPtr l);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] static extern bool GetWindowPlacement(IntPtr h, ref PLACEMENT p);
  [DllImport("user32.dll", SetLastError = true)] public static extern bool RegisterHotKey(IntPtr h, int id, uint mods, uint vk);
  [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr h, int id);

  public static uint PidOf(IntPtr h) { uint p; GetWindowThreadProcessId(h, out p); return p; }
  static INPUT Key(ushort vk, bool up) {
    INPUT i = new INPUT(); i.type = 1; i.u.ki.vk = vk; i.u.ki.scan = (ushort)MapVirtualKey(vk, 0); i.u.ki.flags = up ? 2u : 0u; return i;
  }
  // 차례로 누르고 거꾸로 뗀다. 넣은 사건 수가 맞아야 true
  public static bool Chord(ushort[] keys) {
    List<INPUT> a = new List<INPUT>();
    foreach (ushort k in keys) a.Add(Key(k, false));
    for (int i = keys.Length - 1; i >= 0; i--) a.Add(Key(keys[i], true));
    return SendInput((uint)a.Count, a.ToArray(), Marshal.SizeOf(typeof(INPUT))) == a.Count;
  }
  // 제목(또는 클래스)이 같은 최상위 창 — pid 0 이면 아무 프로세스. 보통 크기가 가장 큰 것(숨은 창도 센다)
  public static IntPtr Find(uint pid, string title, string cls) {
    IntPtr best = IntPtr.Zero; long area = -1;
    EnumWindows(delegate(IntPtr h, IntPtr l) {
      if (pid != 0 && PidOf(h) != pid) return true;
      StringBuilder s = new StringBuilder(256);
      if (!String.IsNullOrEmpty(title)) { GetWindowText(h, s, 256); if (s.ToString() != title) return true; }
      if (!String.IsNullOrEmpty(cls)) { GetClassName(h, s, 256); if (s.ToString() != cls || !IsWindowVisible(h)) return true; }
      PLACEMENT p = new PLACEMENT(); p.length = Marshal.SizeOf(typeof(PLACEMENT)); GetWindowPlacement(h, ref p);
      long v = (long)(p.normal.R - p.normal.L) * (p.normal.B - p.normal.T);
      if (v > area) { area = v; best = h; }
      return true;
    }, IntPtr.Zero);
    return best;
  }
}
'@

# 조합키 Ctrl+Alt+Shift+F9 (VK: Ctrl 0x11, Alt 0x12, Shift 0x10, F9 0x78)
$Chord = 'Ctrl+Alt+Shift+F9'
$Keys = [uint16[]](0x11, 0x12, 0x10, 0x78)

$Exe = (Resolve-Path $Exe).Path
New-Item -ItemType Directory -Force $ProfileDir | Out-Null
$ProfileDir = (Resolve-Path $ProfileDir).Path
$Out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Out)
foreach ($d in 'hub', 'pad', 'scope', 'state', 'appdata') { New-Item -ItemType Directory -Force (Join-Path $ProfileDir $d) | Out-Null }
$stateFile = Join-Path $ProfileDir 'shell-state.json'
$cases = New-Object System.Collections.ArrayList
$script:app = $null
$script:hwnd = [IntPtr]::Zero
$script:notepad = [IntPtr]::Zero
$script:ownNotepad = $false
$fatal = $null

function Save-Result {
  $ok = ($null -eq $fatal) -and ($cases.Count -gt 0) -and (@($cases | Where-Object { -not $_.pass }).Count -eq 0)
  $r = [ordered]@{ ok = $ok; exe = $Exe; chord = $Chord; time = (Get-Date -Format 's'); error = $fatal; cases = @($cases) }
  [IO.File]::WriteAllText($Out, (ConvertTo-Json $r -Depth 5), (New-Object Text.UTF8Encoding($false)))
  return $ok
}
function Add-Case($id, $name, $pass, $ms, $detail) {
  [void]$cases.Add([ordered]@{ id = $id; name = $name; pass = [bool]$pass; ms = [int]$ms; detail = $detail })
  Write-Host ("{0} {1} {2}ms {3}" -f $(if ($pass) { '통과' } else { '실패' }), $id, [int]$ms, $name)
}
function Wait-Until([scriptblock]$cond, [int]$ms) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  while ($sw.ElapsedMilliseconds -lt $ms) { if (& $cond) { return $true }; Start-Sleep -Milliseconds 20 }
  return [bool](& $cond)
}
function Fg-IsApp { return [OK]::PidOf([OK]::GetForegroundWindow()) -eq $script:app.Id }
function App-State {
  return "앞 창 pid $([OK]::PidOf([OK]::GetForegroundWindow())) · 앱 pid $($script:app.Id) · 보임 $([OK]::IsWindowVisible($script:hwnd)) · 최소화 $([OK]::IsIconic($script:hwnd)) · 최대화 $([OK]::IsZoomed($script:hwnd))"
}
function Iso-Args {
  $a = @('--profile', $ProfileDir, '--hub-data', (Join-Path $ProfileDir 'hub'), '--pad-data', (Join-Path $ProfileDir 'pad'), '--scope-from', (Join-Path $ProfileDir 'scope'))
  return @($a | ForEach-Object { if ($_ -like '--*') { $_ } else { '"' + $_ + '"' } })
}
function Stop-App {
  if ($script:app -and -not $script:app.HasExited) { Stop-Process -Id $script:app.Id -Force; [void]$script:app.WaitForExit(10000) }
  $script:app = $null; $script:hwnd = [IntPtr]::Zero
  Start-Sleep -Seconds 2
}
# 상태 파일에 open_key 를 써 두고 띄운다. 창(숨어 있어도)이 생길 때까지 기다린 뒤 등록이 끝나도록 잠깐 더 둔다
function Start-App([switch]$Tray) {
  [IO.File]::WriteAllText($stateFile, "{`"open_key`":`"$Chord`"}", (New-Object Text.UTF8Encoding($false)))
  $a = @(Iso-Args)
  if ($Tray) { $a += '--tray' }
  $script:app = Start-Process $Exe -ArgumentList $a -PassThru
  $found = Wait-Until { $script:hwnd = [OK]::Find([uint32]$script:app.Id, 'ErgoDesigner', $null); $script:hwnd -ne [IntPtr]::Zero } 60000
  if (-not $found) { throw "앱 창을 찾지 못함(끝남 $($script:app.HasExited))" }
  $script:hwnd = [OK]::Find([uint32]$script:app.Id, 'ErgoDesigner', $null)
  if (-not $Tray) { [void](Wait-Until { [OK]::IsWindowVisible($script:hwnd) } 30000) }
  Start-Sleep -Seconds 6
}
# 상대 창을 앞에 둔다. 앱이 아닌 창이 앞이어야 다음 누름이 뜻이 있다
function Front-Other {
  if ($script:notepad -eq [IntPtr]::Zero -or -not [OK]::IsWindowVisible($script:notepad)) { throw '상대 창이 없음' }
  foreach ($i in 1..10) {
    [void][OK]::Chord([uint16[]](0x12))   # Alt 한 번 — SetForegroundWindow 제한을 푼다
    [void][OK]::ShowWindow($script:notepad, 6)
    [void][OK]::ShowWindow($script:notepad, 9)
    [void][OK]::SetForegroundWindow($script:notepad)
    Start-Sleep -Milliseconds 300
    if ([OK]::GetForegroundWindow() -eq $script:notepad) { return }
  }
  throw '상대 창을 앞에 두지 못함'
}
# 조합키를 누르고 $cond 가 참이 될 때까지 걸린 ms
function Press-Wait([scriptblock]$cond) {
  $sw = [Diagnostics.Stopwatch]::StartNew()
  if (-not [OK]::Chord($Keys)) { throw "SendInput 실패 $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
  $ok = Wait-Until $cond 5000
  return @{ ok = $ok; ms = $sw.ElapsedMilliseconds }
}
function Shown-Front { return [OK]::IsWindowVisible($script:hwnd) -and -not [OK]::IsIconic($script:hwnd) -and (Fg-IsApp) }
function Close-ToTray {
  [void][OK]::PostMessage($script:hwnd, 0x10, [IntPtr]::Zero, [IntPtr]::Zero)   # WM_CLOSE
  if (-not (Wait-Until { -not [OK]::IsWindowVisible($script:hwnd) } 5000)) { throw 'WM_CLOSE 뒤에도 창이 보임' }
  if ($script:app.HasExited) { throw 'WM_CLOSE 로 앱이 끝남(트레이로 안 감)' }
}
# 한 항목이 던져도 다음 항목은 돈다
function Run-Case($id, $name, [scriptblock]$body) {
  try { & $body } catch { Add-Case $id $name $false 0 "$($_.Exception.Message)" }
}

$oldAppData = $env:APPDATA
$oldStateDir = $env:ERGODESIGNER_STATE_DIR
try {
  if (-not [Environment]::UserInteractive) { throw '로그인된 바탕 화면이 아니다' }
  $names = @([IO.Path]::GetFileNameWithoutExtension($Exe), 'ErgoDesigner', 'ergo-designer') | Select-Object -Unique
  if (Get-Process -Name $names -ErrorAction SilentlyContinue) { throw 'ErgoDesigner 가 이미 켜져 있다 — 끝낸 뒤 다시 돌린다' }

  # 윈도 11 의 상대 창은 스토어 앱이라 창이 늦거나 앞 실행에 합쳐진다 — 다른 프로세스의 작은 창으로 대신한다
  $form = 'Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = "okother"; $f.Width = 400; $f.Height = 300; [Windows.Forms.Application]::Run($f)'
  $script:other = Start-Process powershell.exe -WindowStyle Hidden -PassThru -ArgumentList '-NoProfile', '-EncodedCommand', ([Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($form)))
  $script:ownNotepad = $true
  [void](Wait-Until { [OK]::Find(0, 'okother', $null) -ne [IntPtr]::Zero } 40000)
  $script:notepad = [OK]::Find(0, 'okother', $null)
  [void][OK]::ShowWindow($script:notepad, 5)
  if ($script:notepad -eq [IntPtr]::Zero) { throw '상대 창을 찾지 못함' }

  $env:APPDATA = Join-Path $ProfileDir 'appdata'
  $env:ERGODESIGNER_STATE_DIR = Join-Path $ProfileDir 'state'

  try {
    Start-App
    Run-Case '1' '다른 창(상대 창)이 앞일 때' {
      Front-Other
      $r = Press-Wait { Shown-Front }
      Add-Case '1' '다른 창(상대 창)이 앞일 때' $r.ok $r.ms (App-State)
    }
    Run-Case '2' '최소화 뒤' {
      [void][OK]::ShowWindow($script:hwnd, 6)
      Front-Other
      if (-not [OK]::IsIconic($script:hwnd)) { throw '최소화되지 않음' }
      $r = Press-Wait { Shown-Front }
      Add-Case '2' '최소화 뒤' $r.ok $r.ms (App-State)
    }
    Run-Case '3' '닫기(트레이로 숨김) 뒤' {
      Close-ToTray
      Front-Other
      $r = Press-Wait { Shown-Front }
      Add-Case '3' '닫기(트레이로 숨김) 뒤' $r.ok $r.ms (App-State)
    }
    Run-Case '4' '최대화에서 숨긴 뒤 최대화 유지' {
      [void][OK]::ShowWindow($script:hwnd, 3)
      if (-not (Wait-Until { [OK]::IsZoomed($script:hwnd) } 5000)) { throw '최대화되지 않음' }
      Start-Sleep -Seconds 1
      Close-ToTray
      Front-Other
      $r = Press-Wait { Shown-Front }
      Start-Sleep -Milliseconds 700
      Add-Case '4' '최대화에서 숨긴 뒤 최대화 유지' ($r.ok -and [OK]::IsZoomed($script:hwnd)) $r.ms (App-State)
    }
    Run-Case '5' '이미 앞에 있으면 그대로' {
      if (-not (Fg-IsApp)) { [void][OK]::Chord($Keys); if (-not (Wait-Until { Shown-Front } 5000)) { throw '앱을 앞에 두지 못함' } }
      Start-Sleep -Seconds 1
      $a = New-Object OK+RECT; [void][OK]::GetWindowRect($script:hwnd, [ref]$a)
      $z = [OK]::IsZoomed($script:hwnd)
      $sw = [Diagnostics.Stopwatch]::StartNew()
      if (-not [OK]::Chord($Keys)) { throw 'SendInput 실패' }
      # 1.5초 동안 한 번이라도 숨거나 최소화되거나 앞을 잃으면 실패
      $gone = Wait-Until { -not (Shown-Front) } 1500
      $b = New-Object OK+RECT; [void][OK]::GetWindowRect($script:hwnd, [ref]$b)
      $same = ($a.L -eq $b.L) -and ($a.T -eq $b.T) -and ($a.R -eq $b.R) -and ($a.B -eq $b.B) -and ($z -eq [OK]::IsZoomed($script:hwnd))
      Add-Case '5' '이미 앞에 있으면 그대로' ((-not $gone) -and $same) $sw.ElapsedMilliseconds "$(App-State) · 자리·크기 같음 $same"
    }
  } catch { Add-Case '1-5' '앱 띄우기' $false 0 "$($_.Exception.Message)" } finally { Stop-App }

  Run-Case '6' '다른 프로세스가 먼저 등록해 둔 조합' {
    # MOD_ALT 1 | MOD_CONTROL 2 | MOD_SHIFT 4
    if (-not [OK]::RegisterHotKey([IntPtr]::Zero, 1, 7, 0x78)) { throw "시험 쪽 등록 실패 $([Runtime.InteropServices.Marshal]::GetLastWin32Error())" }
    try {
      $sw = [Diagnostics.Stopwatch]::StartNew()
      Start-App
      $ms = $sw.ElapsedMilliseconds
      $alive = -not $script:app.HasExited
      $vis = [OK]::IsWindowVisible($script:hwnd)
      $kept = [IO.File]::ReadAllText($stateFile).Contains($Chord)
      Add-Case '6' '다른 프로세스가 먼저 등록해 둔 조합: 앱은 뜨고 값은 남음' ($alive -and $vis -and $kept) $ms "살아 있음 $alive · 보임 $vis · 상태 파일에 값 남음 $kept · ms 는 띄우기+6초 대기"
    } finally { [void][OK]::UnregisterHotKey([IntPtr]::Zero, 1); Stop-App }
  }

  try {
    Start-App -Tray
    Run-Case '7' '--tray 로 띄우면 숨어 있다가 조합키로 보임' {
      $hidden = -not [OK]::IsWindowVisible($script:hwnd)
      Front-Other
      $r = Press-Wait { Shown-Front }
      Add-Case '7' '--tray 로 띄우면 숨어 있다가 조합키로 보임' ($hidden -and $r.ok) $r.ms "처음 숨음 $hidden · $(App-State)"
    }
    Run-Case '8a' '--tray 가 붙은 두 번째 실행은 앞으로 안 가져옴(숨은 창)' {
      Close-ToTray
      Front-Other
      $sw = [Diagnostics.Stopwatch]::StartNew()
      $p = Start-Process $Exe -ArgumentList (@(Iso-Args) + '--tray') -PassThru
      if (-not $p.WaitForExit(30000)) { Stop-Process -Id $p.Id -Force; throw '두 번째 실행이 끝나지 않음' }
      $ms = $sw.ElapsedMilliseconds
      $came = Wait-Until { [OK]::IsWindowVisible($script:hwnd) -or (Fg-IsApp) } 3000
      Add-Case '8a' '--tray 가 붙은 두 번째 실행은 앞으로 안 가져옴(숨은 창)' (-not $came) $ms (App-State)
    }
    Run-Case '8b' '--tray 가 붙은 두 번째 실행은 앞으로 안 가져옴(다른 창 뒤)' {
      if (-not [OK]::Chord($Keys)) { throw 'SendInput 실패' }
      if (-not (Wait-Until { Shown-Front } 5000)) { throw '앱 창을 띄우지 못함' }
      Front-Other
      $sw = [Diagnostics.Stopwatch]::StartNew()
      $p = Start-Process $Exe -ArgumentList (@(Iso-Args) + '--tray') -PassThru
      if (-not $p.WaitForExit(30000)) { Stop-Process -Id $p.Id -Force; throw '두 번째 실행이 끝나지 않음' }
      $ms = $sw.ElapsedMilliseconds
      $came = Wait-Until { Fg-IsApp } 3000
      Add-Case '8b' '--tray 가 붙은 두 번째 실행은 앞으로 안 가져옴(다른 창 뒤)' (-not $came) $ms (App-State)
    }
    Run-Case '8c' '인자 없는 두 번째 실행은 앞으로 가져옴' {
      if ([OK]::IsWindowVisible($script:hwnd)) { Close-ToTray }
      Front-Other
      $sw = [Diagnostics.Stopwatch]::StartNew()
      $p = Start-Process $Exe -PassThru
      $front = Wait-Until { Shown-Front } 15000
      $ms = $sw.ElapsedMilliseconds
      if (-not $p.WaitForExit(30000)) { Stop-Process -Id $p.Id -Force; throw '두 번째 실행이 끝나지 않음' }
      Add-Case '8c' '인자 없는 두 번째 실행은 앞으로 가져옴' $front $ms (App-State)
    }
  } catch { Add-Case '7-8' '--tray 로 띄우기' $false 0 "$($_.Exception.Message)" } finally { Stop-App }
} catch {
  $fatal = "$($_.Exception.Message)"
  Write-Host "중단: $fatal"
} finally {
  if ($script:app) { Stop-App }
  if ($script:ownNotepad -and $script:notepad -ne [IntPtr]::Zero) { [void][OK]::PostMessage($script:notepad, 0x10, [IntPtr]::Zero, [IntPtr]::Zero) }
  $env:APPDATA = $oldAppData
  $env:ERGODESIGNER_STATE_DIR = $oldStateDir
}
if (Save-Result) { exit 0 } else { exit 1 }
