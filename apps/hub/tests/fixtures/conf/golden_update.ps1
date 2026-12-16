# DrawBOM 업데이트 스크립트 — drawbom/core/update.py 가 만든다. 한 번 쓰고 버린다.
$ErrorActionPreference = 'Stop'
$Mode        = 'update'
$AppPid      = 4242
$Install     = '/srv/inst/DrawBOM'
$Staged      = '/srv/upd/update/2.0.0_20261028-140301/DrawBOM'
$StageRoot   = '/srv/upd/update/2.0.0_20261028-140301'
$Exe         = '/srv/inst/DrawBOM/DrawBOM.exe'
$FromVer     = '1.43.2'
$ToVer       = '2.0.0'
$Stamp       = '20261028-140301'
$LogFile     = '/srv/upd/update/update.log'
$ResultFile  = '/srv/upd/update/last_result.json'
$MarkFile    = '/srv/upd/update/started.json'
$WaitSec     = 60
$OthersSec   = 30
$Retries     = 20
$CheckSec    = 5
$MarkSec     = 60
$Expected    = 7
$KeepBak     = 2
$Bak         = '/srv/inst/DrawBOM.bak_20261028-140301'
$Failed      = '/srv/inst/DrawBOM.failed_20261028-140301'
# 업데이트: $Staged = 푼 새 판, $Bak = 지금 판의 백업 자리(.bak_), $Failed = 실패한 새 판을 치울 자리(.failed_).
# 되돌리기(rollback): $Staged = 고른 백업(.bak_), $Bak = 지금 판을 비켜 둘 자리(.rollback_), $Failed = 그 백업의 제 이름.

function M([string]$upd, [string]$rb) { if ($Mode -eq 'rollback') { $rb } else { $upd } }
function Log([string]$m) {
    $line = (Get-Date -Format 'yyyy-MM-ddTHH:mm:ss') + ' [' + $Stamp + '] ' + $m
    try { [IO.File]::AppendAllText($LogFile, $line + "`r`n", (New-Object Text.UTF8Encoding $false)) } catch {}
}
function Result([string]$status, [string]$msg, [string]$running) {
    $o = [ordered]@{ status = $status; mode = $Mode; from = $FromVer; to = $ToVer; install_dir = $Install;
                     backup = (M $Bak $Staged); message = $msg; running = $running; stamp = $Stamp;
                     time = (Get-Date -Format 'yyyy-MM-ddTHH:mm:ss'); reported = $false }
    try { [IO.File]::WriteAllText($ResultFile, ($o | ConvertTo-Json), (New-Object Text.UTF8Encoding $false)) } catch { Log ('결과 파일 쓰기 실패: ' + $_) }
}
function Launch([string]$why) {
    $sp = @{ FilePath = $Exe; WorkingDirectory = [IO.Path]::GetTempPath(); PassThru = $true }   # 1.25.0 — 설치 폴더를 붙잡지 않게
    if ($Exe -match '\.(cmd|bat)$') { $sp['WindowStyle'] = 'Hidden' }
    $p = Start-Process @sp
    $null = $p.Handle
    Log ('실행(' + $why + '): ' + $Exe + ' pid=' + $p.Id)
    return $p
}
function MoveDir([string]$src, [string]$dst) {
    for ($i = 1; $i -le $Retries; $i++) {
        try { [IO.Directory]::Move($src, $dst); return $true }
        catch { if ($i -eq $Retries) { Log ('이름 바꾸기 실패 ' + $src + ' -> ' + $dst + ': ' + $_.Exception.Message); return $false }; Start-Sleep -Milliseconds 500 }
    }
    return $false
}
function Others {
    $pre = $Install.TrimEnd('\') + '\'
    try { @(Get-CimInstance Win32_Process -ErrorAction Stop | Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($pre, [StringComparison]::OrdinalIgnoreCase) }) }
    catch { Log ('프로세스 목록을 읽지 못함: ' + $_.Exception.Message) }
}
function Describe($procs) {
    ($procs | ForEach-Object {
        $a = ([string]$_.CommandLine) -replace '^\s*("[^"]*"|\S+)\s*', ''
        if ($a.Length -gt 80) { $a = $a.Substring(0, 80) + '…' }
        ('pid ' + $_.ProcessId + ' ' + $_.Name + ' ' + $a).Trim()
    }) -join '; '
}
function Restore([string]$why) {
    Log ('되돌리기: ' + $why)
    if (Test-Path -LiteralPath $Install) {
        if (-not (MoveDir $Install $Failed)) { Log '새 폴더를 치우지 못해 되돌리지 못했습니다'; return $false }
    }
    if (-not (MoveDir $Bak $Install)) { Log '백업을 되돌리지 못했습니다'; return $false }
    if ($Mode -ne 'rollback' -and (Test-Path -LiteralPath $Failed)) { try { Remove-Item -LiteralPath $Failed -Recurse -Force } catch { Log ('실패한 새 폴더를 지우지 못함: ' + $Failed) } }
    Log ('되돌림 완료 — ' + $FromVer + ' 그대로')
    return $true
}
function Started {
    # 새 판이 첫 화면을 띄운 뒤 남기는 '정상 시작' 표식(update.py write_started) — 이 업데이트의 stamp 여야 한다.
    # 읽기·쓰기·지우기를 함께 허락하는 공유 모드로 읽고 곧바로 닫은 뒤 해석한다(1.26.3 — 해석 동안 파일을 잡지 않게).
    # 열어 둔 사이에는 새 판의 바꿔 끼우기(os.replace)가 막힌다 — 새 판이 몇 프레임마다 다시 쓰고, 여기는 못 읽으면 0.5초 뒤 다시 본다.
    if (-not (Test-Path -LiteralPath $MarkFile)) { return $false }
    $fs = $null
    try {
        $fs = [IO.File]::Open($MarkFile, 'Open', 'Read', 'ReadWrite, Delete')
        $text = (New-Object IO.StreamReader($fs, (New-Object Text.UTF8Encoding $false), $true)).ReadToEnd()
    } catch { return $false }
    finally { if ($fs) { $fs.Dispose() } }
    try {
        $m = $text | ConvertFrom-Json
        return ([string]$m.stamp -eq $Stamp)
    } catch { return $false }
}
function StopNew($proc) {
    # 표식 없이 멈춘 새 판과 그 판이 띄운 설치 폴더 프로세스(떠 있는 창 등)를 끝낸다 — 그래야 폴더를 되돌릴 수 있다
    if ($proc -and -not $proc.HasExited) {
        try { $proc.Kill(); $null = $proc.WaitForExit(10000); Log ('새 프로그램을 끝냄 pid=' + $proc.Id) }
        catch { Log ('새 프로그램을 끝내지 못함: ' + $_.Exception.Message) }
    }
    $left = @(Others)
    if ($left.Count) {
        Log ('설치 폴더 프로그램을 끝냄: ' + (Describe $left))
        foreach ($o in $left) { try { Stop-Process -Id $o.ProcessId -Force -ErrorAction Stop } catch { Log ('끝내지 못함 pid ' + $o.ProcessId + ': ' + $_.Exception.Message) } }
        Start-Sleep -Milliseconds 500
    }
}

Remove-Item Env:ERGOHUB_SMOKE_UPDATE_ZIP -ErrorAction SilentlyContinue
Log ((M '시작 ' '이전 판으로 되돌리기 시작 ') + $FromVer + ' -> ' + $ToVer + ' 설치=' + $Install + (M ' 새=' ' 백업=') + $Staged)

# 1) 앱 종료 대기
$deadline = (Get-Date).AddSeconds($WaitSec)
while (Get-Process -Id $AppPid -ErrorAction SilentlyContinue) {
    if ((Get-Date) -gt $deadline) {
        Log ('실패: 앱(pid ' + $AppPid + ')이 ' + $WaitSec + '초 안에 끝나지 않음 — 아무것도 바꾸지 않음')
        Result 'fail' ('앱이 ' + $WaitSec + '초 안에 끝나지 않아 ' + (M '업데이트하지' '이전 판으로 되돌리지') + ' 않았습니다.') $FromVer
        exit 2
    }
    Start-Sleep -Milliseconds 250
}
Log '앱 종료 확인'

# 1-2) 설치 폴더 exe 로 도는 다른 프로세스(떠 있는 창·도구 모음·시계·회의·감독) — 앱이 묶음에 닫기를 요청했고 떠 있는
#      창은 본 창이 끝나면 저장하고 닫힌다. 강제로 끝내지 않는다(저장 중일 수 있다 — 끝내 안 끝나면 2)에서 기록).
$others = @(Others)
if ($others.Count) {
    Log ('설치 폴더 프로그램이 끝나길 기다림: ' + (Describe $others))
    $deadline = (Get-Date).AddSeconds($OthersSec)
    while ($others.Count -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 500; $others = @(Others) }
    if ($others.Count) { Log ('설치 폴더 프로그램이 ' + $OthersSec + '초 안에 끝나지 않음') } else { Log '설치 폴더 프로그램 모두 끝남' }
}

# 2) 설치 폴더 -> $Bak (같은 드라이브 이름 바꾸기 — 업데이트는 .bak_, 되돌리기는 .rollback_)
if (-not (MoveDir $Install $Bak)) {
    $held = @(Others)
    Log ('실패: 설치 폴더 이름을 바꾸지 못함 — 아무것도 바꾸지 않음. 붙잡은 것으로 보이는 프로세스: ' +
         $(if ($held.Count) { Describe $held } else { '설치 폴더 exe 로 도는 것 없음(폴더를 연 탐색기·명령 창일 수 있음)' }))
    Result 'fail' (M '설치 폴더를 백업 이름으로 바꾸지 못했습니다(폴더 안 파일을 다른 프로그램이 쓰는 중일 수 있음). 떠 있는 창·탁상 시계와 설치 폴더를 연 탐색기 창을 닫고 다시 업데이트하세요. 기존 버전 그대로입니다.' '설치 폴더 이름을 바꾸지 못해 이전 판으로 되돌리지 않았습니다(폴더 안 파일을 다른 프로그램이 쓰는 중일 수 있음). 떠 있는 창·탁상 시계와 설치 폴더를 연 탐색기 창을 닫고 다시 하세요. 지금 판 그대로입니다.') $FromVer
    try { Launch '기존' | Out-Null } catch { Log ('기존 실행 실패: ' + $_) }
    exit 3
}
Log ((M '백업: ' '지금 판 비켜 둠: ') + $Bak)

# 3) 새 폴더(되돌리기는 고른 백업) 놓기 — 되돌리기는 이름 바꾸기만(복사하면 백업이 그대로 남아 다음 [이전 판으로]가 같은 판을 고른다)
try {
    $sameRoot = ([IO.Path]::GetPathRoot($Staged).ToLower() -eq [IO.Path]::GetPathRoot($Install).ToLower())
    $moved = $false
    if ($sameRoot) { $moved = MoveDir $Staged $Install }
    if (-not $moved) {
        if ($Mode -eq 'rollback') { throw ('백업 폴더 이름을 바꾸지 못함: ' + $Staged) }
        Log '복사로 놓기'
        Copy-Item -LiteralPath $Staged -Destination $Install -Recurse -Force
    }
    $n = @(Get-ChildItem -LiteralPath $Install -Recurse -File -Force).Count
    if (-not (Test-Path -LiteralPath $Exe)) { throw ('새 폴더에 실행 파일이 없음: ' + $Exe) }
    if ($n -ne $Expected) { throw ('파일 수가 다름: ' + $n + ' / 기대 ' + $Expected) }
    Log ((M '새 폴더 놓음: 파일 ' '이전 판 놓음: 파일 ') + $n + '개' + $(if ($moved) { ' (이동)' } else { ' (복사)' }))
} catch {
    $err = $_.Exception.Message
    Log ('실패: ' + (M '새 폴더' '이전 판') + ' 놓기 — ' + $err)
    $ok = Restore (M '새 폴더 놓기 실패' '이전 판 놓기 실패')
    Result 'fail' ((M '새 버전을 놓지 못해 되돌렸습니다: ' '이전 판을 놓지 못해 지금 판으로 돌아왔습니다: ') + $err) $(if ($ok) { $FromVer } else { '' })
    if ($ok) { try { Launch '기존' | Out-Null } catch { Log ('기존 실행 실패: ' + $_) } }
    exit 4
}

# 4) 새 exe 실행 — 새 앱이 시작하며 결과를 읽으므로 성공 기록을 먼저 쓰고, 실패하면 실패 기록으로 덮는다.
#    $MarkSec > 0(표식을 남기는 판으로 업데이트, 1.26.0): 같은 stamp 의 '정상 시작' 표식을 $MarkSec 초까지 기다린다 —
#    표식 없이 끝났거나(죽음) 시간 안에 표식이 없으면(빈 화면에서 멈춤 등) 새 판을 끝내고 되돌린다.
#    아니면(옛 판으로 업데이트·되돌리기): $CheckSec 초 안에 0 아닌 코드로 끝나면 실패.
Result 'ok' '' $ToVer
$p = $null
try {
    $p = Launch (M '새' '이전 판')
    if ($MarkSec -gt 0) {
        Log ('정상 시작 표식 기다림(최대 ' + $MarkSec + '초): ' + $MarkFile)
        $deadline = (Get-Date).AddSeconds($MarkSec)
        while (-not (Started)) {
            if ($p.HasExited) {
                if (Started) { break }
                throw ('새 프로그램이 정상 시작 표식을 남기기 전에 끝남(종료코드 ' + $p.ExitCode + ')')
            }
            if ((Get-Date) -gt $deadline) { throw ('새 프로그램이 ' + $MarkSec + '초 안에 정상 시작 표식을 남기지 않음(멈췄거나 첫 화면을 띄우지 못함)') }
            Start-Sleep -Milliseconds 500
        }
        Log '정상 시작 표식 확인'
    } elseif ($p.WaitForExit($CheckSec * 1000)) {
        if ($p.ExitCode -ne 0) { throw ((M '새' '이전 판') + ' 프로그램이 곧바로 끝남(종료코드 ' + $p.ExitCode + ')') }
        Log ((M '새' '이전 판') + ' 프로그램이 확인 시간 안에 정상 종료(0)')
    }
} catch {
    $err = $_.Exception.Message
    Log ('실패: ' + (M '새 버전' '이전 판') + ' 실행 — ' + $err)
    if ($MarkSec -gt 0) { StopNew $p }
    $ok = Restore (M '새 버전 실행 실패' '이전 판 실행 실패')
    Result 'fail' ((M '새 버전이 실행되지 않아 되돌렸습니다: ' '이전 판이 실행되지 않아 지금 판으로 돌아왔습니다: ') + $err) $(if ($ok) { $FromVer } else { '' })
    if ($ok) { try { Launch '기존' | Out-Null } catch { Log ('기존 실행 실패: ' + $_) } }
    exit 5
}

# 5) 성공 — 업데이트: 풀기 흔적·오래된 백업 정리(방금 만든 백업 포함 $KeepBak 개 유지). 되돌리기: 비켜 둔 지금 판 폴더를 지운다.
if ($Mode -eq 'rollback') {
    Log ('이전 판으로 되돌림 성공 ' + $FromVer + ' -> ' + $ToVer + ' (쓴 백업 ' + $Staged + ')')
    try { Remove-Item -LiteralPath $Bak -Recurse -Force; Log ('비켜 둔 판 지움: ' + $Bak) } catch { Log ('비켜 둔 판을 지우지 못함: ' + $Bak) }
    exit 0
}
Log ('성공 ' + $FromVer + ' -> ' + $ToVer + ' (백업 ' + $Bak + ')')
try { if ($StageRoot -and (Test-Path -LiteralPath $StageRoot)) { Remove-Item -LiteralPath $StageRoot -Recurse -Force } } catch { Log ('풀기 폴더를 지우지 못함: ' + $StageRoot) }
try {
    $parent = [IO.Path]::GetDirectoryName($Install)
    $leaf = [IO.Path]::GetFileName($Install)
    # 백업 모양(<설치 폴더>.bak_yyyymmdd-HHMMSS, 대소문자 그대로)이고 안에 실행 파일이 있는 폴더만 센다 — list_backups 와
    # 같은 규칙(손으로 만든 .bak_old·실행 파일 없는 폴더는 건드리지 않음, 1.26.2·1.26.3)
    $bakRe = '^' + [regex]::Escape($leaf + '.bak_') + '\d{8}-\d{6}$'
    $exeLeaf = [IO.Path]::GetFileName($Exe)
    $baks = @(Get-ChildItem -LiteralPath $parent -Directory -Force |
              Where-Object { $_.Name -cmatch $bakRe -and (Test-Path -LiteralPath (Join-Path $_.FullName $exeLeaf) -PathType Leaf) } |
              Sort-Object Name -Descending)
    foreach ($b in ($baks | Select-Object -Skip $KeepBak)) {
        try { Remove-Item -LiteralPath $b.FullName -Recurse -Force; Log ('오래된 백업 지움: ' + $b.FullName) } catch { Log ('오래된 백업을 지우지 못함: ' + $b.FullName) }
    }
} catch { Log ('백업 정리 실패: ' + $_) }
exit 0
