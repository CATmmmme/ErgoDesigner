# 윈도 창 모서리 시험(R0714 3차, 가상 머신 안 로그인된 화면): 창 바깥 네 모서리가 R(=8px, 사용자 2026-12-05 — 바깥·칸 사이·칸 모두 8)로 둥근지, 모서리 밖이 바탕화면인지(비침·번짐 없음)를 화면 차이로 잰다.
#   powershell -Command '& C:\ergo-designer\ed3c\run-win-corners.ps1 -Dir C:\ergo-designer\ed3c -Theme dark'     결과: <Dir>\out-corners\corners-<Theme>.json·.png (끝나면 done-<Theme>.txt)
# 방법: 먼저 단색 전체 화면 창(바탕, 별도 프로세스)을 깔고 화면을 찍은 뒤(바탕), 앱 창을 (100,60) 1000×640 에 놓고 다시 찍어 바탕과 다른 칸 = 창이 그린 칸(분석은 test/corners_check.py). 시험용 색 파일(%APPDATA%\Ergo, 경로에 colors-test)로 테마를 정한다. 자료 폴더는 시험용 임시 폴더만.
param([string]$Dir = 'C:\ergo-designer', [ValidateSet('dark', 'light')][string]$Theme = 'dark', [int]$R = 8, [int]$Edge = 5, [string]$Tab = 'note', [switch]$Max)   # -Max: 최대화한 모습(모서리 R 0 확인 — 그림의 네 귀퉁이가 바탕색이 아니어야 함)
$out = "$Dir\out-corners"
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item "$out\done-$Theme.txt" -ErrorAction SilentlyContinue
Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
  [DllImport("user32.dll")] public static extern bool ShowWindowAsync(IntPtr h, int cmd);
}
"@
[void][W]::SetProcessDPIAware()
function Shot() {
  $w = [W]::GetSystemMetrics(0); $h = [W]::GetSystemMetrics(1)
  $b = New-Object Drawing.Bitmap $w, $h
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose()
  return $b
}
Get-Process ergo-designer -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$Dir\*" } | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
$data = "$Dir\corner-data-$Theme"
$ad = "$Dir\colors-test\corner-$Theme"
New-Item -ItemType Directory -Force "$ad\Ergo", "$data\web", "$data\hub", "$data\scope" | Out-Null
[IO.File]::WriteAllText("$ad\Ergo\app-colors.txt", "# ergo app colors v1`nlauncher.theme=$Theme`n")
# 바탕: 단색(황록) 전체 화면 창 — 뒤에 쌓인 다른 창·그림자가 차이로 잡히지 않게
$bgCode = 'Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; $f = New-Object Windows.Forms.Form; $f.FormBorderStyle = "None"; $f.WindowState = "Maximized"; $f.ShowInTaskbar = $false; $f.BackColor = [Drawing.Color]::FromArgb(122, 154, 58); [Windows.Forms.Application]::Run($f)'
$bgEnc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($bgCode))   # 따옴표가 겹치지 않게 인코딩해 넘긴다
$bgProc = Start-Process powershell -ArgumentList @('-NoProfile', '-EncodedCommand', $bgEnc) -PassThru
Start-Sleep -Seconds 4
[void][W]::SetCursorPos(5, 5)
Start-Sleep -Seconds 1
$A = Shot   # 바탕만 찍은 그림(바탕이 단색인지 확인용 — 가운데 한 칸)
$bgPixel = $A.GetPixel(640, 400); $bgOk = ($bgPixel.R -eq 122 -and $bgPixel.G -eq 154 -and $bgPixel.B -eq 58)
$env:APPDATA = $ad
$p = Start-Process "$Dir\ergo-designer.exe" -PassThru -ArgumentList @('--profile', "$data\web", '--hub-data', "$data\hub", '--scope-from', "$data\scope", '--first', $Tab)
$h = [IntPtr]::Zero
foreach ($i in 1..60) { Start-Sleep -Milliseconds 500; $p.Refresh(); $h = $p.MainWindowHandle; if ($h -ne [IntPtr]::Zero -and [W]::IsWindowVisible($h)) { break } }
[void][W]::SetWindowPos($h, [IntPtr]::Zero, 100, 60, 1000, 640, 0x0040)
if ($Max) { [void][W]::ShowWindowAsync($h, 3) }
Start-Sleep -Seconds 7
[void][W]::SetCursorPos(5, 5)
Start-Sleep -Milliseconds 500
$B = Shot
$rc = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$rc)
$suffix = if ($Max) { "-max" } else { "" }
$B.Save("$out\corners-$Theme$suffix.png", [Drawing.Imaging.ImageFormat]::Png)
# 모서리 모양 분석은 그림 한 장으로 리눅스에서 한다(test/corners_check.py — PowerShell 의 GetPixel 반복보다 믿을 만하고 빠르다)
$res = [ordered]@{ backdrop_ok = $bgOk; theme = $Theme; tab = $Tab; r_px = $R; edge_px = $Edge; window_rect = @($rc.L, $rc.T, $rc.R, $rc.B); png = "$out\corners-$Theme.png" }
$res | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 "$out\corners-$Theme.json"
Get-Process ergo-designer -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$Dir\*" } | Stop-Process -Force -ErrorAction SilentlyContinue
if ($bgProc) { Stop-Process -Id $bgProc.Id -Force -ErrorAction SilentlyContinue }
Set-Content "$out\done-$Theme.txt" 'done'
