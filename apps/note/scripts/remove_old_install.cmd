@echo off
chcp 65001 >nul
title ErgoNote 옛 설치본 지우기
powershell -NoProfile -ExecutionPolicy Bypass -Command "$s=[IO.File]::ReadAllText('%~f0',[Text.Encoding]::UTF8); $i=$s.LastIndexOf('#PS1'+'BEGIN'); Invoke-Expression $s.Substring($i)"
echo.
pause
exit /b
#PS1BEGIN
# ErgoNote(옛 이름 오디세이노트) 옛 설치본(설치 파일로 깐 판) 지우기 — 2026-11-22
# 하는 일: 설치본에 딸린 제거 프로그램(uninstall.exe)을 조용히 돌린다. 그 밖의 파일은 지우지 않는다.
# 안 건드리는 것: 노트 파일(볼트), 설정·기기 기억(%APPDATA%·%LOCALAPPDATA%\app.odyssey.notes), 새 실행 파일(ergo-note.exe).
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$names = @('오디세이노트', 'Odyssey Notes')  # 옛 이름 — 기존 설치 호환(R0656). 새 이름(ErgoNote) 설치는 지우지 않는다
$found = @($names | Where-Object { Test-Path -LiteralPath ("HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\" + $_) })
if ($found.Count -eq 0) { Write-Host '옛 설치본이 없습니다(이미 지워졌거나 설치한 적이 없음). 할 일이 없어요.'; return }
$run = Get-Process -Name 'odyssey-notes','odyssey-note','ergo-note' -ErrorAction SilentlyContinue
if ($run) { Write-Host 'ErgoNote 가 켜져 있습니다. 노트를 모두 닫고 이 파일을 다시 실행해 주세요.'; return }
foreach ($name in $found) {
  $key = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\" + $name
  $p = Get-ItemProperty -LiteralPath $key
  $dir = [string]$p.InstallLocation; if ($dir) { $dir = $dir.Trim('"') }
  $un = $null
  if ($dir) { $un = Join-Path $dir 'uninstall.exe' }
  if (-not $un -or -not (Test-Path -LiteralPath $un)) {
    $u = [string]$p.UninstallString
    if ($u -match '^"([^"]+)"') { $un = $Matches[1] } elseif ($u) { $un = $u }
  }
  if (-not $un -or -not (Test-Path -LiteralPath $un)) { Write-Host "[$name] 제거 프로그램을 찾지 못했습니다. 설정 > 앱 > 설치된 앱에서 지워 주세요."; continue }
  if (-not $dir) { $dir = Split-Path -Parent $un }
  Write-Host "옛 설치본: $name — $dir (판 $($p.DisplayVersion))"
  $ans = Read-Host '이 설치본을 지울까요? 노트 파일과 설정은 그대로 둡니다. (Y 를 누르고 Enter)'
  if ($ans -notmatch '^[Yy]') { Write-Host '건너뛰었습니다.'; continue }
  Start-Process -FilePath $un -ArgumentList '/S' | Out-Null
  $ok = $false
  for ($i = 0; $i -lt 60; $i++) { Start-Sleep -Seconds 1; if (-not (Test-Path -LiteralPath $key)) { $ok = $true; break } }
  if ($ok) {
    Start-Sleep -Seconds 2
    Write-Host '지웠습니다.'
    if (Test-Path -LiteralPath $dir) { Write-Host "폴더가 남아 있습니다(직접 확인해 주세요): $dir" }
  } else {
    Write-Host "60초 안에 끝나지 않았습니다. 설정 > 앱 > 설치된 앱에서 '$name' 을 확인해 주세요."
  }
}
Write-Host '새 판은 받은 ergo-note.exe 를 그대로 실행하면 됩니다. 노트와 설정은 그대로입니다.'
