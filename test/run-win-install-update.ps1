# 묶음 설치본과 자기 업데이트 맞물림 시험(R0714, 윈도 가상 머신): 설치 → 업데이트 → 다시 설치/제거 뒤 남은 파일을 센다.
#   업데이트 단계만 로그인된 화면이 필요하다: powershell -Command '& C:\ednotice\edn.ps1 -Phase update -Case A -Zip C:\ednotice\zips\full\ErgoDesigner-0.1.1.zip'
#   나머지는 ssh 로:   powershell -NoProfile -ExecutionPolicy Bypass -File C:\ednotice\edn.ps1 -Phase install -Case A -Setup C:\ednotice\setup.exe
# 단계: install(조용한 설치 /S /D=<폴더>) · update(설치본 exe 의 --smoke-update, 결과·표식 대기) · snap(<Tag>.txt 에 상대경로|크기|sha256) · uninstall(/S _?= 제자리 실행) · diff(두 스냅샷 비교)
# 모든 자료는 C:\ednotice\<Case>\ 아래 — 설치 폴더 Ergo\, 앱 상태 state\(ERGODESIGNER_STATE_DIR), 앱 자료 prof·hub·scope. 이 밖은 건드리지 않는다.
param([Parameter(Mandatory = $true)][ValidateSet('install', 'update', 'snap', 'uninstall', 'diff')][string]$Phase, [Parameter(Mandatory = $true)][string]$Case,
      [string]$Setup, [string]$Zip, [string]$Tag = 'snap', [string]$A, [string]$B, [int]$LimitSec = 240)
$base = 'C:\ednotice'
$w = "$base\$Case"
$root = "$w\Ergo"
function Mine { Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith("$w\", [StringComparison]::OrdinalIgnoreCase) } }
function ReadJson($f) { if (Test-Path -LiteralPath $f) { try { return ((Get-Content -LiteralPath $f -Raw -Encoding UTF8) | ConvertFrom-Json) } catch {} }; return $null }
function Snap($tag) {
    $rows = New-Object System.Collections.Generic.List[string]
    if (Test-Path -LiteralPath $root) {
        $n = $root.Length + 1
        foreach ($it in (Get-ChildItem -LiteralPath $root -Recurse -Force)) {
            $rel = $it.FullName.Substring($n)
            if ($it.PSIsContainer) { $rows.Add("$rel\|dir|") } else { $rows.Add("$rel|$($it.Length)|$((Get-FileHash -LiteralPath $it.FullName -Algorithm SHA256).Hash.ToLower())") }
        }
    }
    $rows.Sort([StringComparer]::Ordinal)
    [IO.File]::WriteAllLines("$w\$tag.txt", $rows)
    "snap $tag : $($rows.Count) entries"
}
New-Item -ItemType Directory -Force $w | Out-Null
switch ($Phase) {
    'install' {
        Mine | Stop-Process -Force -ErrorAction SilentlyContinue
        $p = Start-Process $Setup -ArgumentList @('/S', "/D=$root") -Wait -PassThru
        "install exit code: $($p.ExitCode)"
        Snap $Tag
    }
    'update' {
        New-Item -ItemType Directory -Force "$w\state", "$w\hub", "$w\prof", "$w\scope" | Out-Null
        $env:ERGODESIGNER_STATE_DIR = "$w\state"
        Remove-Item Env:ERGODESIGNER_SMOKE_START_MARK -ErrorAction SilentlyContinue
        $t0 = Get-Date
        $p = Start-Process "$root\designer\ergo-designer.exe" -WorkingDirectory $w -PassThru -ArgumentList @('--profile', "$w\prof", '--hub-data', "$w\hub", '--scope-from', "$w\scope", '--smoke-update', $Zip)
        $resFile = "$w\state\update\last_result.json"; $sf = "$w\state\update\started.json"
        $res = $null
        while (((Get-Date) - $t0).TotalSeconds -lt $LimitSec) {
            Start-Sleep -Milliseconds 500
            $r = ReadJson $resFile
            if (-not $r -or -not $r.status -or $r.status -eq 'pending') { continue }
            if ($r.status -eq 'fail') { $res = $r; break }
            $m = ReadJson $sf
            if ($m -and $m.stamp -eq $r.stamp) { $res = $r; break }
        }
        Start-Sleep -Seconds 8
        $log = if (Test-Path "$w\state\update\update.log") { @(Get-Content "$w\state\update\update.log" -Encoding UTF8 | Select-Object -Last 12 | ForEach-Object { [string]$_ }) } else { @() }
        [ordered]@{ seconds = [math]::Round(((Get-Date) - $t0).TotalSeconds, 1); result = (ReadJson $resFile); started = (ReadJson $sf); log_tail = $log } | ConvertTo-Json -Depth 6 | Set-Content -Encoding UTF8 "$w\update-summary.json"
        Mine | Stop-Process -Force -ErrorAction SilentlyContinue
        Start-Sleep -Seconds 2
        Set-Content "$w\update-done.txt" 'done'
    }
    'snap' { Snap $Tag }
    'uninstall' {
        Mine | Stop-Process -Force -ErrorAction SilentlyContinue
        $p = Start-Process "$root\uninstall.exe" -ArgumentList @('/S', "_?=$root") -Wait -PassThru
        "uninstall exit code: $($p.ExitCode)"
        Snap $Tag
    }
    'diff' {
        $a = @(Get-Content "$w\$A.txt" -Encoding UTF8); $b = @(Get-Content "$w\$B.txt" -Encoding UTF8)
        $sa = New-Object System.Collections.Generic.HashSet[string]; $a | ForEach-Object { [void]$sa.Add($_) }
        $sb = New-Object System.Collections.Generic.HashSet[string]; $b | ForEach-Object { [void]$sb.Add($_) }
        $onlyA = @($a | Where-Object { -not $sb.Contains($_) }); $onlyB = @($b | Where-Object { -not $sa.Contains($_) })
        "$A : $($a.Count) entries, $B : $($b.Count) entries, only in ${A}: $($onlyA.Count), only in ${B}: $($onlyB.Count)"
        "--- only in $A (first 15)"; $onlyA | Select-Object -First 15
        "--- only in $B (first 15)"; $onlyB | Select-Object -First 15
    }
}
