# 윈도 마지막 상태 기억 시험(R0714): 껐다 켜서 창 자리·크기·최대화·열어 둔 탭·마지막 탭이 돌아오는지(src/state_probe.rs) + 최대화로 되살아난 창의 틀이 없는지(화면).
#   powershell -Command "& C:\edmax\run-win-state.ps1 -Dir C:\edmax"     결과: <Dir>\out-state\*.json·*.png·state.json(= max_check.py 입력) (끝나면 done.txt)
# 단계(모두 --profile <Dir>\state-prof-<단계> 임시 폴더, 진짜 자료 폴더는 안 건드림):
#   n  보통: set(탭 셋 열고 창 (130,90) 960x620 → 끝) → check(되살아난 모습) → 화면(활성 탭)
#   m  최대화: set-max(+최대화 → 끝) → check → 화면(최대화로 되살아난 창, 틀 없음) → 숨어 있던 탭들을 차례로 보며 화면
#   k  강제 종료: 평소처럼 켜고 창을 옮겨 놓고 1.5초 뒤 프로세스를 죽인다(끝낼 때 쓰기가 없다) → check
#   o  화면 밖: 모니터 밖 자리·큰 크기·없는 탭을 적어 두고 → check(안쪽으로 되돌림)
param([string]$Dir = 'C:\edmax', [string]$Exe = '')
. "$PSScriptRoot\win-shot.ps1"
$out = "$Dir\out-state"
New-Item -ItemType Directory -Force $out | Out-Null
Remove-Item "$out\done.txt" -ErrorAction SilentlyContinue
$exe = if ($Exe) { $Exe } else { "$Dir\ergo-designer.exe" }
$exeDir = Split-Path $exe
Get-Process ergo-designer -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$exeDir\*" } | Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
$bgProc = Start-Backdrop
$meta = [ordered]@{ screen = @([W]::GetSystemMetrics(0), [W]::GetSystemMetrics(1)); shots = @() }
$env:ERGODESIGNER_STATE_DIR = "$Dir\state-dir"
function Prof($n) {
  $p = "$Dir\state-prof-$n"
  New-Item -ItemType Directory -Force "$p\web", "$p\hub", "$p\pad", "$p\scope" | Out-Null
  $ad = "$Dir\colors-test\state-$n"
  New-Item -ItemType Directory -Force "$ad\Ergo" | Out-Null
  [IO.File]::WriteAllText("$ad\Ergo\app-colors.txt", "# ergo app colors v1`nlauncher.theme=dark`n")
  $env:APPDATA = $ad
  return $p
}
function Args-Of($p) { return @('--profile', "$p\web", '--hub-data', "$p\hub", '--pad-data', "$p\pad", '--scope-from', "$p\scope") }
# 한 단계를 돌리고 끝나길 기다린다(끝날 때 상태가 쓰인다)
function Probe($p, $phase, $name) {
  $a = (Args-Of $p) + @('--state-probe', $phase, "$out\$name.json")
  $pr = Start-Process $exe -ArgumentList $a -PassThru
  if (-not $pr.WaitForExit(150000)) { Stop-Process -Id $pr.Id -Force }
}
# check 를 띄워 두고(끝나기 전에) 화면을 찍는다. $hold 밀리초 동안 살려 둔다(환경변수 ERGO_STATE_PROBE_HOLD_MS)
function Probe-Hold($p, $name, $hold) {
  $env:ERGO_STATE_PROBE_HOLD_MS = "$hold"
  Remove-Item "$out\$name.json" -ErrorAction SilentlyContinue
  $a = (Args-Of $p) + @('--state-probe', 'check', "$out\$name.json")
  $pr = Start-Process $exe -ArgumentList $a -PassThru
  foreach ($i in 1..300) { Start-Sleep -Milliseconds 500; if (Test-Path "$out\$name.json") { break } }
  Remove-Item Env:\ERGO_STATE_PROBE_HOLD_MS
  return $pr
}
function Shell-State($p) { return "$p\web\shell-state.json" }   # 상태 파일은 --profile 폴더(= <p>\web)에 있다

# n: 보통 크기
$p = Prof 'n'
Probe $p 'set' 'n-set'
Copy-Item (Shell-State $p) "$out\n-state-file.json"
$pr = Probe-Hold $p 'n-check' 20000
$h = Wait-Window $pr; Raise-Window $h; Start-Sleep -Seconds 2
$meta.shots += Snap-Window $out 'n-restored' $h 'restored' 'pad'
Stop-Process -Id $pr.Id -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 2

# m: 최대화 상태로 되살림
$p = Prof 'm'
Probe $p 'set-max' 'm-set'
Copy-Item (Shell-State $p) "$out\m-state-file.json"
$pr = Probe-Hold $p 'm-check' 120000
$h = Wait-Window $pr; Raise-Window $h
Start-Sleep -Seconds 3
foreach ($t in @('note', 'pad', 'hub')) {   # 되살아나며 숨은 채 만들어진 탭들 — 최대화 신호를 받았는지
  Start-Process $exe -ArgumentList @('--tab', $t) -Wait; Start-Sleep -Seconds 5
  $meta.shots += Snap-Window $out "m-restored-max-$t" $h 'max-then-open' $t
}
Start-Process $exe -ArgumentList @('--tab', 'pad') -Wait; Start-Sleep -Seconds 5   # 처음 보이던 탭으로 돌아와 한 번 더(맨 위로 올라온 뒤 찍는다)
$meta.shots += Snap-Window $out 'm-restored-max-pad' $h 'max-then-open' 'pad'
Stop-Process -Id $pr.Id -Force -ErrorAction SilentlyContinue; Start-Sleep -Seconds 2

# k: 강제 종료
$p = Prof 'k'
$pr = Start-Process $exe -ArgumentList ((Args-Of $p) + @('--first', 'pad')) -PassThru
$h = Wait-Window $pr
[void][W]::SetWindowPos($h, [IntPtr]::Zero, 150, 100, 900, 600, 0x0040)
Start-Sleep -Seconds 2
Start-Process $exe -ArgumentList @('--tab', 'note') -Wait; Start-Sleep -Seconds 4
Stop-Process -Id $pr.Id -Force
Start-Sleep -Seconds 2
Copy-Item (Shell-State $p) "$out\k-state-file.json"
Probe $p 'check' 'k-check'

# o: 화면 밖
$p = Prof 'o'
[IO.File]::WriteAllText((Shell-State $p), '{"window":{"x":9000,"y":-4000,"w":5000,"h":3000,"maximized":false},"tabs":{"open":["pad","nonexistent","search"],"active":"search"}}')
Probe $p 'check' 'o-check'

$meta | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 "$out\state.json"
Get-Process ergo-designer -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$exeDir\*" } | Stop-Process -Force -ErrorAction SilentlyContinue
if ($bgProc) { Stop-Process -Id $bgProc.Id -Force -ErrorAction SilentlyContinue }
Set-Content "$out\done.txt" 'done'
