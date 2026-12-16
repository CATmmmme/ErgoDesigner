# 윈도 시험(가상 머신 안, 로그인된 화면에서 돈다 — 창이 필요함): test\run-linux.sh 와 같은 모양(bench·note-first·pad·pad-first·note-pad·hub-first·note-pad-hub·control·share-w2s·share-s2w·concurrent — 뜻은 run-linux.sh 머리말)을 N 번.
#   powershell -Command '& C:\ergo-designer\run-win.ps1 -N 3'      결과: C:\ergo-designer\out\*.json, 끝나면 out\done.txt
# 폴더 C:\ergo-designer 에 ergo-designer.exe·share_probe.exe(ErgoNote 예제, 노트 단독판과 같은 식별자)·WebView2Loader.dll(윈도 GNU 빌드는 옆에 있어야 뜸)·pad_board.odboard(이 파일 옆 test\pad_board.odboard, bench 의 패드 문서)가 있어야 한다.
# 자료 폴더: -Data 를 주면 껍데기(--profile <폴더>, 막대·모든 탭이 그 폴더 하나를 씀)와 share_probe(--data-dir <폴더>)가 그 폴더를 함께 쓴다 — 진짜 %LOCALAPPDATA%\app.odyssey.notes 에 이미 자료가 있을 때(윈도 웹뷰는 환경 변수로 폴더를 못 돌린다).
# 안 주면 진짜 단독판 폴더(껍데기 data_of 기본값·share_probe 기본값)를 쓴다 — 시험 전에 비어 있는지 본다. 시험 값은 지어낸 ergo-share-probe 뿐이며 지우지 않는다.
# 남은 ergo-designer·share_probe 프로세스만 끝낸다(다른 앱의 WebView2 는 건드리지 않는다).
param([int]$N = 3, [string]$Dir = 'C:\ergo-designer', [string]$Data = '', [string]$OutName = 'out-note', [string[]]$Variants = @('bench', 'note-first', 'pad', 'pad-first', 'note-pad', 'hub-first', 'note-pad-hub', 'control', 'share-w2s', 'share-s2w', 'concurrent'))
$out = "$Dir\$OutName"
New-Item -ItemType Directory -Force $out, "$Dir\scope-src" | Out-Null
function Clean {
  # 이 폴더($Dir) 안의 실행 파일만 끝낸다 — 같은 가상 머신을 다른 시험이 쓰는 중이어도 그 프로세스는 건드리지 않는다(R0714)
  Get-Process ergo-designer, share_probe -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($Dir, [StringComparison]::OrdinalIgnoreCase) } | Stop-Process -Force -ErrorAction SilentlyContinue
  Start-Sleep -Seconds 3
}
function Run($exe, $argList, $limitMs) {
  $p = Start-Process "$Dir\$exe" -ArgumentList $argList -PassThru
  if (-not $p.WaitForExit($limitMs)) { $p.Kill(); return 'timeout' }
  return $p.ExitCode
}
$rc = @()
$realAppData = $env:APPDATA
foreach ($i in 1..$N) {
  foreach ($v in $Variants) {
    Clean
    $tok = "share-$i-$(Get-Random)"
    $vault = "$Dir\vault-$v-$i"
    New-Item -ItemType Directory -Force "$vault\하위" | Out-Null
    [IO.File]::WriteAllText("$vault\가.md", "# 시험 노트 1`n본문 가나다`n")
    [IO.File]::WriteAllText("$vault\하위\나.md", "# 시험 노트 2`n[[가]] 링크`n")
    [IO.File]::WriteAllText("$vault\그림.bin", 'x')
    $sargs = @('--bench', "$out\$v-$i.json", '--vault', $vault)
    $pdata = @()
    # 진짜 노트 단독판의 범위 파일(%APPDATA%\app.odyssey.notes)을 안 읽게 가져오기 원본을 빈 폴더로 돌린다
    $sargs += @('--scope-from', "$Dir\scope-src")
    # 패드 플러그인의 자료 폴더(%APPDATA%·%LOCALAPPDATA% 의 app.odyssey.pad)는 진짜 패드 단독판 폴더다 — 시험은 늘 따로 둔 폴더를 쓴다
    $sargs += @('--pad-data', "$Dir\pad-data")
    # 허브 플러그인의 자료 폴더(%APPDATA%\ErgoHub)는 진짜 허브 단독판 폴더다 — 시험은 실행마다 새 폴더를 쓴다(허브 탭의 윈도 전용 기능 시험도 그 안의 지어낸 파일만)
    $sargs += @('--hub-data', "$Dir\hub-data-$v-$i")
    # 패드 폴더(--pad-folder)와 그 안의 시험 문서 — 링크로 패드 탭에 문서가 열리는지(pad_arrival, run-linux.sh 의 bench 와 같다)
    if ($v -eq 'bench') {
      New-Item -ItemType Directory -Force "$Dir\padfolder-$i\축" | Out-Null
      Copy-Item "$PSScriptRoot\pad_board.odboard" "$Dir\padfolder-$i\축\a.odboard" -Force -ErrorAction Stop
      $sargs += @('--pad-folder', "$Dir\padfolder-$i")
    }
    if ($Data) { $sargs += @('--profile', $Data); $pdata = @('--data-dir', $Data) }
    if ($v -eq 'control') { $sargs += @('--shared-origin') }
    $r1 = '-'
    if ($v -eq 'note-first') { $sargs += @('--first', 'note') }
    if ($v -eq 'pad') { $sargs += @('--pad-pdf', "$out\pad-$i.pdf") }
    if ($v -eq 'tab-arg') { $sargs += @('--tab', 'pad', '--bench-tabs', 'pad,note') }   # 첫 실행의 --tab (R0714 2차)
    if ($v -eq 'pad-sym') { $sargs += @('--first', 'pad', '--bench-tabs', 'pad', '--pad-sym') }   # 패드 기호 계산 한 번 — C:\ergo-designer\sympy-runtime\ 이 exe 옆에 있어야 한다(test/pack-win.sh)
    if ($v -eq 'pad-first') { $sargs += @('--first', 'pad', '--bench-tabs', 'pad') }
    if ($v -eq 'hub-first') { $sargs += @('--first', 'hub', '--bench-tabs', 'hub') }
    if ($v -eq 'note-pad-hub') { $sargs += @('--first', 'note', '--bench-tabs', 'note,pad,hub') }
    if ($v -eq 'note-pad') { $sargs += @('--first', 'note', '--bench-tabs', 'note,pad') }
    $pargs = @('--write', $tok, '--out', "$out\probe-$v-$i.json") + $pdata
    if ($v -eq 'share-w2s' -or $v -eq 'control') { $sargs += @('--share-write', $tok) }
    if ($v -eq 'share-s2w') { $r1 = Run 'share_probe.exe' $pargs 60000; $sargs += @('--share-read', $tok) }
    if ($v -eq 'concurrent') {
      $pp = Start-Process "$Dir\share_probe.exe" -ArgumentList ($pargs + '--hold') -PassThru
      $r1 = 'hold'
      foreach ($k in 1..100) { if ((Test-Path "$out\probe-$v-$i.json") -and (Get-Item "$out\probe-$v-$i.json").Length -gt 0) { break }; Start-Sleep -Milliseconds 300 }
      $sargs += @('--share-read', $tok)
    }
    # 색 파일 `launcher` 줄 연결(R0714 3차): 색 파일 자리(%APPDATA%\Ergo)를 시험 폴더(경로에 colors-test)로 돌리고 밝게로 시작
    if ($v -eq 'colors') {
      $env:APPDATA = "$Dir\colors-test\appdata-$i"
      New-Item -ItemType Directory -Force "$env:APPDATA\Ergo" | Out-Null
      [IO.File]::WriteAllText("$env:APPDATA\Ergo\app-colors.txt", "# ergo app colors v1`nlauncher.theme=light`n")
      $sargs += @('--bench-colors')
    }
    # 자기 업데이트 확인(R0714 3차): 지어낸 폴더 $Dir\upd-src(높은 판 zip·깨진 더 높은 판·낮은 판, test/pack_update.py)와 시험 설정 자리
    if ($v -eq 'update') {
      $env:ERGODESIGNER_STATE_DIR = "$Dir\update-state-$i"
      $sargs += @('--bench-update', "$Dir\upd-src")
    }
    Start-Sleep -Seconds 3
    $r2 = Run 'ergo-designer.exe' $sargs 180000
    if ($v -eq 'concurrent') { Stop-Process -Id $pp.Id -Force -ErrorAction SilentlyContinue }
    if ($v -eq 'share-w2s') { $r1 = Run 'share_probe.exe' (@('--read', $tok, '--out', "$out\probe-$v-$i.json") + $pdata) 60000 }
    if ($v -eq 'colors') { $env:APPDATA = $realAppData }
    if ($v -eq 'update') { Remove-Item Env:ERGODESIGNER_STATE_DIR -ErrorAction SilentlyContinue }
    $rc += "$v-$i probe=$r1 bench=$r2"
  }
}
Clean
$rc | Out-File -Append -Encoding utf8 "$out\rc.txt"
Get-Date -Format 'yyyy-MM-dd HH:mm:ss' | Out-File "$out\done.txt"
