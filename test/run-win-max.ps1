# 윈도 최대화 틀 시험(R0714, 사용자 2026-11-30 "전체화면 하면 좌측 아래 틀이 남음"): 탭마다 최대화한 채 처음 여는 경우와 열어 둔 뒤 최대화하는 경우, 복원까지 화면을 찍는다.
#   powershell -Command "& C:\edmax\run-win-max.ps1 -Dir C:\edmax -Tabs 'note,pad,hub,settings'"     결과: <Dir>\out-max\<모양>-<탭>.png·max.json (끝나면 done.txt)
# 모양: open-then-max(탭을 먼저 모두 열고 최대화 — 숨은 탭도 최대화 신호를 받는지) · restored(복원 → 둥근 모서리 그대로) · max-then-open(최대화한 뒤 탭을 처음 연다 — 만들 때 이미 최대화).
# 분석은 test/max_check.py(그림 → 창 사각 안에 바탕색이 비친 칸·네 귀퉁이). 자료 폴더·색 파일 자리는 <Dir> 안 임시 폴더만. 함께 둘 것: win-shot.ps1.
param([string]$Dir = 'C:\edmax', [string]$Tabs = 'note,pad,hub,settings', [string]$Exe = '')
. "$PSScriptRoot\win-shot.ps1"
$out = "$Dir\out-max"
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item "$out\done.txt" -ErrorAction SilentlyContinue
$exe = if ($Exe) { $Exe } else { "$Dir\ergo-designer.exe" }
$exeDir = Split-Path $exe
Get-Process ergo-designer -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$exeDir\*" } | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
$list = $Tabs -split ','
$bgProc = Start-Backdrop
$meta = [ordered]@{ screen = @([W]::GetSystemMetrics(0), [W]::GetSystemMetrics(1)); shots = @() }
function Run-Case($case, $first) {
  $data = "$Dir\max-data-$case"
  $ad = "$Dir\colors-test\max-$case"
  $env:ERGODESIGNER_STATE_DIR = "$Dir\state-$case"
  New-Item -ItemType Directory -Force "$ad\Ergo", "$data\web", "$data\hub", "$data\scope", "$data\pad" | Out-Null
  [IO.File]::WriteAllText("$ad\Ergo\app-colors.txt", "# ergo app colors v1`nlauncher.theme=dark`n")
  $env:APPDATA = $ad
  $p = Start-Process $exe -PassThru -ArgumentList @('--profile', "$data\web", '--hub-data', "$data\hub", '--pad-data', "$data\pad", '--scope-from', "$data\scope", '--first', $first)
  $h = Wait-Window $p
  [void][W]::SetWindowPos($h, [IntPtr]::Zero, 100, 60, 1000, 640, 0x0040)
  Start-Sleep -Seconds 5
  return @{ p = $p; h = $h }
}
function Go($tab) { Start-Process $exe -ArgumentList @('--tab', $tab) -Wait; Start-Sleep -Seconds 6 }
# 1) 탭을 먼저 모두 연 뒤 최대화 → 탭마다 보기 → 복원 → 탭마다 보기
$r = Run-Case 'a' $list[0]; $h = $r.h
foreach ($t in $list) { Go $t }
[void][W]::ShowWindowAsync($h, 3); Start-Sleep -Seconds 5
foreach ($t in $list) { Go $t; $meta.shots += Snap-Window $out "open-then-max-$t" $h 'open-then-max' $t }
[void][W]::ShowWindowAsync($h, 9); Start-Sleep -Seconds 5
foreach ($t in $list) { Go $t; $meta.shots += Snap-Window $out "restored-$t" $h 'restored' $t }
Stop-Process -Id $r.p.Id -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
# 2) 최대화한 채 탭을 처음 연다
$r = Run-Case 'b' $list[0]; $h = $r.h
[void][W]::ShowWindowAsync($h, 3); Start-Sleep -Seconds 5
foreach ($t in $list) { Go $t; $meta.shots += Snap-Window $out "max-then-open-$t" $h 'max-then-open' $t }
Stop-Process -Id $r.p.Id -Force -ErrorAction SilentlyContinue
$meta | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 "$out\max.json"
Get-Process ergo-designer -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$exeDir\*" } | Stop-Process -Force -ErrorAction SilentlyContinue
if ($bgProc) { Stop-Process -Id $bgProc.Id -Force -ErrorAction SilentlyContinue }
Set-Content "$out\done.txt" 'done'
