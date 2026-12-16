# 윈도 창 틀 시험(가상 머신 안, 로그인된 화면 — 진짜 마우스 입력을 쓴다): OS 제목 표시줄이 없고, 가장자리 끌기로 크기가 바뀌고, 막대 빈 곳 끌기로 창이 움직이고,
# 두 번 누르면 최대화·복원되고, 창 단추(최소화·최대화·닫기)가 동작하고, 닫기(X)가 창을 숨기되 프로세스는 살아 있고 두 번째 실행(--tab)이 다시 보이는지.
#   powershell -Command '& C:\ergo-designer\run-win-frame.ps1'      결과: C:\ergo-designer\out-frame\frame.json (끝나면 done.txt)
# 폴더 C:\ergo-designer 에 ergo-designer.exe·WebView2Loader.dll 이 있어야 한다. 자료 폴더는 시험용 임시 폴더(--profile·--pad-data·--hub-data)만 쓴다.
param([string]$Dir = 'C:\ergo-designer', [string]$OutName = 'out-frame')
$out = "$Dir\$OutName"
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item "$out\done.txt" -ErrorAction SilentlyContinue
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int cmd);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
  [DllImport("user32.dll")] public static extern int GetDpiForWindow(IntPtr h);
}
"@
[void][W]::SetProcessDPIAware()
function Rect($h) { $r = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$r); return $r }
function Click($x, $y, $n = 1) { [void][W]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 150; foreach ($i in 1..$n) { [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60 }; Start-Sleep -Milliseconds 500 }
function Drag($x0, $y0, $x1, $y1) {
  [void][W]::SetCursorPos($x0, $y0); Start-Sleep -Milliseconds 300
  [W]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 200
  foreach ($i in 1..10) { [void][W]::SetCursorPos([int]($x0 + ($x1 - $x0) * $i / 10), [int]($y0 + ($y1 - $y0) * $i / 10)); Start-Sleep -Milliseconds 60 }
  Start-Sleep -Milliseconds 200; [W]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 800
}
function HitAt($h, $x, $y) { $p = New-Object W+POINT; $p.X = $x; $p.Y = $y; $top = [W]::WindowFromPoint($p); $lp = [IntPtr](($y -shl 16) -bor ($x -band 0xFFFF)); return @{ same_top = ($top -eq $h); hit = [int][W]::SendMessage($h, 0x84, [IntPtr]::Zero, $lp) } }

Get-Process ergo-designer -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 3
$data = "$Dir\frame-data"
$exe = "$Dir\ergo-designer.exe"
$sargs = @('--profile', "$data\web", '--pad-data', "$data\pad", '--hub-data', "$data\hub", '--first', 'note')
$proc = Start-Process $exe -ArgumentList $sargs -PassThru
$h = [IntPtr]::Zero
foreach ($i in 1..60) { Start-Sleep -Milliseconds 500; $proc.Refresh(); $h = $proc.MainWindowHandle; if ($h -ne [IntPtr]::Zero -and [W]::IsWindowVisible($h)) { break } }
Start-Sleep -Seconds 6
$res = [ordered]@{}
$res.window_found = ($h -ne [IntPtr]::Zero)
$style = [W]::GetWindowLong($h, -16)
$res.style_hex = ('{0:X}' -f $style)
# tao 는 꾸밈 없는 창에도 WS_CAPTION 비트를 남기고 WM_NCCALCSIZE 로 제목 줄을 없앤다 — 그래서 비트가 아니라 '클라이언트 영역 = 창 전체'로 본다
$res.dpi = [W]::GetDpiForWindow($h)
# 작업 표시줄 위에 겹치지 않게 창을 (40,20) 1000x700 으로 둔다(기본 크기는 화면 아래를 넘는다)
[void][W]::SetWindowPos($h, [IntPtr]::Zero, 40, 20, 1000, 700, 0x44); Start-Sleep -Seconds 2
$r = Rect $h
$res.rect = @($r.L, $r.T, $r.R, $r.B)
$cr = New-Object W+RECT; [void][W]::GetClientRect($h, [ref]$cr)
$res.client = @($cr.R - $cr.L, $cr.B - $cr.T)
$res.no_caption = (($cr.R - $cr.L) -eq ($r.R - $r.L)) -and (($cr.B - $cr.T) -eq ($r.B - $r.T))
$w = $r.R - $r.L; $ht = $r.B - $r.T
$mx = $r.L + [int]($w / 2); $my = $r.T + [int]($ht / 2)
# 1) 가장자리 띠: 창이 직접 받고(자식 웹뷰가 덮지 않음) 크기 조절 코드(HTLEFT 10·HTRIGHT 11·HTTOP 12·HTTOPLEFT 13·HTBOTTOM 15·HTBOTTOMRIGHT 17)가 나와야 한다
$res.hit = [ordered]@{
  left = (HitAt $h ($r.L + 2) $my); right = (HitAt $h ($r.R - 3) $my); top = (HitAt $h $mx ($r.T + 2)); bottom = (HitAt $h $mx ($r.B - 3))
  top_left = (HitAt $h ($r.L + 2) ($r.T + 2)); bottom_right = (HitAt $h ($r.R - 3) ($r.B - 3)); inside = (HitAt $h $mx $my)
}
# 2) 진짜 끌기로 크기 바꾸기: 오른쪽 아래 모서리를 (-100,-80) 끌기
Drag ($r.R - 3) ($r.B - 3) ($r.R - 103) ($r.B - 83)
$r2 = Rect $h
$res.resize = @{ before = @($w, $ht); after = @(($r2.R - $r2.L), ($r2.B - $r2.T)); ok = ((($w - ($r2.R - $r2.L)) -ge 90) -and (($ht - ($r2.B - $r2.T)) -ge 70)) }
# 3) 막대 빈 곳 끌기로 창 이동(+60,+40). 막대 = 창 위 가장자리(5) 아래 40px, 빈 곳은 탭 오른쪽
$bx = $r2.L + 700; $by = $r2.T + 5 + 20
$before = Rect $h
Drag $bx $by ($bx + 60) ($by + 40)
$r3 = Rect $h
$res.drag_move = @{ dx = ($r3.L - $before.L); dy = ($r3.T - $before.T); ok = ((($r3.L - $before.L) -ge 50) -and (($r3.T - $before.T) -ge 30)) }
# 4) 두 번 누르기 = 최대화 ↔ 복원
$bx = $r3.L + 700; $by = $r3.T + 5 + 20
Click $bx $by 2
$res.dbl_maximize = [W]::IsZoomed($h)
$r4 = Rect $h
$res.maximized_rect = @($r4.L, $r4.T, $r4.R, $r4.B)
Click ($r4.L + 700) ($r4.T + 20) 2
$res.dbl_restore = (-not [W]::IsZoomed($h))
# 5) 창 단추 — 막대 오른쪽 끝 셋(46px 폭): 최소화·최대화·닫기. 막대는 창 안쪽에서 가장자리 5px 들어와 있다
$r5 = Rect $h
$edge = 5; $by = $r5.T + $edge + 20
$cx = $r5.R - $edge - 23; $mxb = $r5.R - $edge - 69; $mnb = $r5.R - $edge - 115
Click $mxb $by
$res.btn_max = [W]::IsZoomed($h)
$rz = Rect $h
$ov = 8   # 최대화 상태: 창 사각형이 화면 밖으로 8px(SM_CXFRAME+패딩 @96dpi) 넘치고 웹뷰는 보이는 영역 전체 — 단추는 화면 오른쪽 끝에 붙는다
Click ($rz.R - $ov - 69) ($rz.T + $ov + 20)   # 가운데 단추(최대화/복원)를 한 번 더 = 복원
$res.btn_restore = (-not [W]::IsZoomed($h))
$r5 = Rect $h; $cx = $r5.R - $edge - 23; $mnb = $r5.R - $edge - 115; $by = $r5.T + $edge + 20
Click $mnb $by
$res.btn_min = [W]::IsIconic($h)
[void][W]::ShowWindowAsync($h, 9); Start-Sleep -Seconds 1
$r5 = Rect $h; $cx = $r5.R - $edge - 23; $by = $r5.T + $edge + 20
# 6) 닫기(X) = 트레이로 숨김: 창은 안 보이고 프로세스는 산다
Click $cx $by
$proc.Refresh()
$res.btn_close_hides = (-not [W]::IsWindowVisible($h)) -and (-not $proc.HasExited)
# 7) 두 번째 실행 --tab hub: 새 프로세스는 곧 끝나고 첫 창이 다시 보인다
$p2 = Start-Process $exe -ArgumentList @('--profile', "$data\web", '--pad-data', "$data\pad", '--hub-data', "$data\hub", '--tab', 'hub') -PassThru
[void]$p2.WaitForExit(30000)
Start-Sleep -Seconds 3
$res.second_exit = if ($p2.HasExited) { $p2.ExitCode } else { 'running' }
$res.second_shows_window = [W]::IsWindowVisible($h)
$res.pass = $res.no_caption -and $res.resize.ok -and $res.drag_move.ok -and $res.dbl_maximize -and $res.dbl_restore -and $res.btn_max -and $res.btn_restore -and $res.btn_min -and $res.btn_close_hides -and $res.second_shows_window -and ($res.second_exit -eq 0)
$res | ConvertTo-Json -Depth 6 | Out-File "$out\frame.json" -Encoding utf8
Get-Process ergo-designer -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
'done' | Out-File "$out\done.txt"
