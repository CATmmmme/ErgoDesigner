# 윈도 자기 업데이트 시험(R0714 3차, 가상 머신 안 로그인된 화면에서 돈다): 교체 → 새 판 시작 → '정상 시작' 표식, 또는 표식이 없어 되돌림.
#   powershell -Command '& C:\ergo-designer\upd\run-win-update.ps1 -Mode success -Zip C:\ergo-designer\upd\zips\ErgoDesigner-0.1.1.zip'
#   powershell -Command '& C:\ergo-designer\upd\run-win-update.ps1 -Mode rollback -Zip C:\ergo-designer\upd\zips-rb\ErgoDesigner-0.1.1.zip'
# 미리 둘 것: $Dir\v-old\(지금 판 ergo-designer.exe + WebView2Loader.dll [+ sympy-runtime\]), $Dir\v-new\ergo-designer.exe(zip 에 든 새 판 exe — 해시 비교용), -Zip 이 가리키는 새 판 zip(test/pack-update.sh).
# 흐름: 시험 폴더 $Dir\run-<Mode>\inst 에 지금 판을 풀어 두고 → `--smoke-update <zip>` 으로 업데이트를 건다(폴더 확인은 --bench-update 가 따로 본다) → 교체 스크립트가 결과(last_result.json)를 쓸 때까지 기다린다.
#   success : 새 판이 '정상 시작' 표식(started.json, 판 0.1.1·stamp 일치)을 남기고 결과가 ok.   rollback : 환경변수 ERGODESIGNER_SMOKE_START_MARK=0 이라 표식이 없어 60초 뒤 이전 판으로 되돌림(깨진 새 판 흉내).
# 설정·풀기·결과 자리는 ERGODESIGNER_STATE_DIR(=$Dir\run-<Mode>\state)로 돌려 진짜 %LOCALAPPDATA% 를 안 쓴다. 이 폴더 밖은 건드리지 않고, 끝나면 시험 폴더의 ergo-designer 프로세스만 끝낸다. 결과 요약: run-<Mode>\summary.json
param([ValidateSet('success', 'rollback')][string]$Mode = 'success', [string]$Dir = 'C:\ergo-designer\upd', [Parameter(Mandatory = $true)][string]$Zip, [int]$LimitSec = 300)
$w = "$Dir\run-$Mode"
function Mine { Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith("$w\", [StringComparison]::OrdinalIgnoreCase) } }
function Hash($p) { if (Test-Path -LiteralPath $p) { (Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash.ToLower() } else { $null } }
Mine | Stop-Process -Force -ErrorAction SilentlyContinue
if (Test-Path -LiteralPath $w) { Remove-Item -LiteralPath $w -Recurse -Force }   # 자기 시험 폴더만
New-Item -ItemType Directory -Force "$w\inst", "$w\state", "$w\hub", "$w\prof", "$w\scope" | Out-Null
Copy-Item "$Dir\v-old\*" "$w\inst" -Recurse
$oldHash = Hash "$w\inst\ergo-designer.exe"
$newHash = Hash "$Dir\v-new\ergo-designer.exe"
$env:ERGODESIGNER_STATE_DIR = "$w\state"
if ($Mode -eq 'rollback') { $env:ERGODESIGNER_SMOKE_START_MARK = '0' } else { Remove-Item Env:ERGODESIGNER_SMOKE_START_MARK -ErrorAction SilentlyContinue }
$t0 = Get-Date
$p = Start-Process "$w\inst\ergo-designer.exe" -WorkingDirectory $w -PassThru -ArgumentList @('--profile', "$w\prof", '--hub-data', "$w\hub", '--scope-from', "$w\scope", '--smoke-update', $Zip)
$resFile = "$w\state\update\last_result.json"
$sf = "$w\state\update\started.json"
function ReadJson($f) { if (Test-Path -LiteralPath $f) { try { return ((Get-Content -LiteralPath $f -Raw -Encoding UTF8) | ConvertFrom-Json) } catch {} }; return $null }
# 교체 스크립트는 새 판을 띄우기 전에 status ok 를 먼저 쓰고 표식을 못 보면 fail 로 덮는다 — 그래서 끝 조건은 success: 새 판(0.1.1)이 이 업데이트의 stamp 로 표식을 남김 / rollback: status fail(되돌림 끝)
$res = $null
while (((Get-Date) - $t0).TotalSeconds -lt $LimitSec) {
    Start-Sleep -Milliseconds 500
    $r = ReadJson $resFile
    if (-not $r -or -not $r.status -or $r.status -eq 'pending') { continue }
    if ($Mode -eq 'rollback') { if ($r.status -eq 'fail') { $res = $r; break } }
    else {
        if ($r.status -eq 'fail') { $res = $r; break }
        $m = ReadJson $sf
        if ($m -and $m.version -eq $r.to -and $m.stamp -eq $r.stamp) { $res = $r; break }
    }
}
$tDone = ((Get-Date) - $t0).TotalSeconds
Start-Sleep -Seconds 8   # 스크립트의 뒷정리(성공)·이전 판 다시 띄우기(되돌림)를 기다림
$res = ReadJson $resFile
$started = ReadJson $sf
$instHash = Hash "$w\inst\ergo-designer.exe"
$running = @(Mine | ForEach-Object { $_.Path })
$log = if (Test-Path "$w\state\update\update.log") { @(Get-Content "$w\state\update\update.log" -Encoding UTF8 | Select-Object -Last 25 | ForEach-Object { [string]$_ }) } else { @() }
$smoke = if (Test-Path "$w\state\smoke-update.txt") { [string](Get-Content "$w\state\smoke-update.txt" -Raw -Encoding UTF8) } else { $null }
$summary = [ordered]@{
    mode = $Mode; seconds_to_result = [math]::Round($tDone, 1); zip = $Zip; smoke = $smoke
    result = $res; started = $started
    installed_is_old = ($instHash -eq $oldHash); installed_is_new = ($instHash -eq $newHash)
    baks = @(Get-ChildItem $w -Directory | Where-Object { $_.Name -like 'inst.*' } | ForEach-Object { $_.Name })
    running_from_test_folder = $running; log_tail = $log
}
$summary | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 "$w\summary.json"
Mine | Stop-Process -Force -ErrorAction SilentlyContinue
Set-Content "$w\done.txt" 'done'
