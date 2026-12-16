# 윈도 화면 시험 공용(R0714) — `. $PSScriptRoot\win-shot.ps1` 로 불러 쓴다: 창 다루기(W)·화면 찍기·단색 바탕 창·사각 재기.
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
  [DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
}
"@
[void][W]::SetProcessDPIAware()
function Shot() {
  $w = [W]::GetSystemMetrics(0); $h = [W]::GetSystemMetrics(1)
  $b = New-Object Drawing.Bitmap $w, $h
  $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen(0, 0, 0, 0, $b.Size); $g.Dispose()
  return $b
}
# 단색(황록 122,154,58) 전체 화면 창을 뒤에 깐다 — 창이 투명으로 비친 곳이 바탕색으로 드러난다. 끝나면 Stop-Process 로 닫는다.
function Start-Backdrop() {
  $bgCode = 'Add-Type -AssemblyName System.Windows.Forms; Add-Type -AssemblyName System.Drawing; $f = New-Object Windows.Forms.Form; $f.FormBorderStyle = "None"; $f.WindowState = "Maximized"; $f.ShowInTaskbar = $false; $f.BackColor = [Drawing.Color]::FromArgb(122, 154, 58); [Windows.Forms.Application]::Run($f)'
  $bgEnc = [Convert]::ToBase64String([Text.Encoding]::Unicode.GetBytes($bgCode))
  $p = Start-Process powershell -ArgumentList @('-NoProfile', '-EncodedCommand', $bgEnc) -PassThru
  Start-Sleep -Seconds 4
  return $p
}
# 보이는 주 창 손잡이를 기다린다
function Wait-Window($p) {
  $h = [IntPtr]::Zero
  foreach ($i in 1..60) { Start-Sleep -Milliseconds 500; $p.Refresh(); $h = $p.MainWindowHandle; if ($h -ne [IntPtr]::Zero -and [W]::IsWindowVisible($h)) { break } }
  return $h
}
# 창을 맨 위로(자리·크기는 그대로) — 단색 바탕 창 뒤에 가려진 채 찍히지 않게
function Raise-Window($h) { [void][W]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 0, 0, 0x0043) }
# 화면을 찍어 <out>\<name>.png 로 저장하고 창 사각·최대화 여부를 돌려 준다
function Snap-Window($out, $name, $h, $case, $tab) {
  [void][W]::SetCursorPos(5, 5)
  Start-Sleep -Milliseconds 800
  $b = Shot
  $rc = New-Object W+RECT; [void][W]::GetWindowRect($h, [ref]$rc)
  $b.Save("$out\$name.png", [Drawing.Imaging.ImageFormat]::Png); $b.Dispose()
  return [ordered]@{ name = $name; case = $case; tab = $tab; zoomed = [W]::IsZoomed($h); rect = @($rc.L, $rc.T, $rc.R, $rc.B) }
}
