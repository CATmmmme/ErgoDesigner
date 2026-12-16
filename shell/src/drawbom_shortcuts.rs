//! DrawBOM 바로 가기·자동 시작을 ErgoDesigner 로 돌린다(통합 6단계) — DrawBOM 자료를 복사해 온 실행에서 한 번(`main.rs` 시작 스레드). DrawBOM 프로그램과 자료는 그대로 둔다.
//!
//! 이 사용자의 바탕 화면·시작 메뉴·시작프로그램·작업표시줄 고정 폴더에 있는 `.lnk` 와 `HKCU` 의 Run 값 중 실행 파일 이름이 정확히 `DrawBOM.exe` 인 것만 바꾼다. 없으면 만들지 않는다.
//! 원래 것은 먼저 `<상태 폴더>/drawbom-shortcuts/<자리>/` 와 `run.txt`(이름·종류·값)에 남기고, 남기지 못한 것은 바꾸지 않는다.
#[cfg(windows)]
use crate::{taskbar_icon, update};
#[cfg(windows)]
use std::path::Path;

/// 찾을 자리(이름·폴더·하위 폴더까지 보나)와 Run 키. 시험은 이 부분만 바꿔 끼운다. 시작프로그램은 시작 메뉴 안에 있어 먼저 본다.
/// `APPDATA` 만 시험 폴더로 돌린 실행은 그만둔다 — 자료는 가짜여도 아래 자리와 Run 은 진짜가 잡힌다.
#[cfg(windows)]
const PLACES: &str = r#"if ([Environment]::GetFolderPath('ApplicationData').TrimEnd('\') -ne "$env:APPDATA".TrimEnd('\')) { 'APPDATA mismatch'; exit }
$places = @(
  @('desktop', [Environment]::GetFolderPath('DesktopDirectory'), $false),
  @('startup', [Environment]::GetFolderPath('Startup'), $false),
  @('programs', [Environment]::GetFolderPath('Programs'), $true),
  @('taskbar', (Join-Path $env:APPDATA 'Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar'), $false)
)
$openRun = { [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Run', $true) }
"#;

/// `$env:ERGO_EXE` 로 돌리고 원래 것을 `$env:ERGO_BACKUP` 에 남긴다. 실패한 것만 한 줄씩 내보낸다.
/// Run 값과 시작프로그램 바로 가기의 이름은 그대로 둔다 — 작업 관리자에서 꺼 둔 상태가 그 이름에 걸려 있다. 작업표시줄도 그대로(이름이 바뀌면 고정이 풀릴 수 있다).
#[cfg(windows)]
const SCRIPT: &str = r#"$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false
$exe = $env:ERGO_EXE
$bak = $env:ERGO_BACKUP
function IsDrawBom([string]$path) { ($path -split '[\\/]')[-1] -ieq 'DrawBOM.exe' }
function RunExe([string]$cmd) {
  if ($cmd -match '^\s*(?:"([^"]+)"|((?:[a-z]:\\|\\\\|%)[^":*?<>|/]*?\.exe|[^\s":\\/]+\.exe)(?=\s|$))') {
    $p = $matches[1] + $matches[2]
    # 따옴표가 없으면 다른 프로그램의 인자에 든 DrawBOM.exe 까지 한 경로로 잡힐 수 있다 — 그런 꼴은 버린다
    if ($matches[1] -or $p.Substring(2) -notmatch '\\\\|\s-\S|\.(bat|cmd|com|vbs|js|ps1|py)\s') { $p }
  }
}
function BackupPath($place, $rel) {
  $p = [IO.Path]::Combine($bak, $place, $rel)
  [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($p))
  $free = $p
  for ($n = 2; Test-Path -LiteralPath $free; $n++) { $free = $p -replace '\.lnk$', " ($n).lnk" }
  $free
}
$sh = New-Object -ComObject WScript.Shell
$seen = @()
foreach ($pl in $places) {
  $place, $dir, $deep = $pl
  if (-not $dir -or -not (Test-Path -LiteralPath $dir -ErrorAction SilentlyContinue)) { continue }
  $links = @(Get-ChildItem -LiteralPath $dir -Filter *.lnk -File -Recurse:$deep -ErrorAction SilentlyContinue -ErrorVariable unread)
  $unread | ForEach-Object { "$_" }
  foreach ($f in $links) {
    if ($seen -contains $f.FullName) { continue }
    $seen += $f.FullName
    try {
      $l = $sh.CreateShortcut($f.FullName)
      if (-not (IsDrawBom $l.TargetPath)) { continue }
      $new = if ($f.Name -like 'DrawBOM*') { Join-Path $f.DirectoryName 'ErgoDesigner.lnk' }
      $to = BackupPath $place $f.FullName.Substring($dir.TrimEnd('\').Length + 1)
      if ($new -and (Test-Path -LiteralPath $new)) {
        if ($sh.CreateShortcut($new).TargetPath -ieq $exe) { [IO.File]::Move($f.FullName, $to); continue }
        $new = $null
      }
      [IO.File]::Copy($f.FullName, $to)
      $l.TargetPath = $exe
      $l.Arguments = ''
      $l.WorkingDirectory = [IO.Path]::GetDirectoryName($exe)
      $l.IconLocation = "$exe,0"
      $l.Save()
      if ($new -and $place -notin 'startup', 'taskbar') { [IO.File]::Move($f.FullName, $new) }
    } catch { "$($f.FullName): $($_.Exception.Message)" }
  }
}
try {
  $run = & $openRun
  if ($run) {
    foreach ($n in $run.GetValueNames()) {
      $v = $run.GetValue($n, $null, 'DoNotExpandEnvironmentNames')
      if (-not (IsDrawBom (RunExe $v))) { continue }
      try {
        [void][IO.Directory]::CreateDirectory($bak)
        [IO.File]::AppendAllText((Join-Path $bak 'run.txt'), "$n`t$($run.GetValueKind($n))`t$v`r`n")
        $run.SetValue($n, '"' + $exe + '"', 'String')
      } catch { "Run ${n}: $($_.Exception.Message)" }
    }
  }
} catch { "Run: $($_.Exception.Message)" }
"#;

/// 설치 파일이 깐 프로그램인가(설치 폴더에 그 목록이 있다) — 빌드 폴더에서 켠 것이 사용자의 바로 가기를 가져가지 않게
#[cfg(windows)]
fn installed(exe: &Path) -> bool {
    exe.ancestors().nth(2).is_some_and(|d| d.join("files.lst").is_file())
}

/// 설치된 프로그램을 제자리 자료로 켰을 때만. 못 바꾼 것은 `drawbom-shortcuts-failed.txt` 에 남긴다(다음 실행에 다시 하지 않는다). 윈도가 아니면 아무것도 하지 않는다.
pub fn startup() {
    #[cfg(windows)]
    {
        let Ok(exe) = std::env::current_exe() else { return };
        if std::env::var_os(update::ENV_STATE_DIR).is_some() || !installed(&exe) {
            return;
        }
        let dir = update::state_dir();
        let failed = switch(PLACES, &exe, &dir.join("drawbom-shortcuts"));
        if !failed.is_empty() {
            let _ = std::fs::write(dir.join("drawbom-shortcuts-failed.txt"), failed.join("\r\n"));
        }
        taskbar_icon::refresh_shell();
    }
}

/// 돌려주는 것은 실패한 것들(한 줄에 하나)
#[cfg(windows)]
fn switch(places: &str, exe: &Path, backup: &Path) -> Vec<String> {
    match taskbar_icon::powershell(&format!("{places}{SCRIPT}"), &[("ERGO_EXE", exe), ("ERGO_BACKUP", backup)]) {
        Ok(o) => {
            let mut out: Vec<String> = String::from_utf8_lossy(&o.stdout).lines().map(str::to_owned).collect();
            if !o.status.success() {
                out.push(format!("{} {}", o.status, String::from_utf8_lossy(&o.stderr).trim()));
            }
            out
        }
        Err(e) => vec![e.to_string()],
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf};

    const DRAWBOM: &str = r"C:\도구 모음\DrawBOM\DrawBOM.exe";

    fn q(s: impl AsRef<Path>) -> String {
        format!("'{}'", s.as_ref().display().to_string().replace('\'', "''"))
    }

    /// 임시 폴더 하나에 네 자리를 만든다 — 진짜 자리와 레지스트리는 읽지도 쓰지도 않는다
    struct Pc {
        _t: tempfile::TempDir,
        root: PathBuf,
        exe: PathBuf,
    }

    impl Pc {
        fn new() -> Self {
            let t = tempfile::tempdir().unwrap();
            let root = drawbom_core::update::resolve_path(t.path()).join("내 '자리' [1]");
            let exe = root.join("설치 '폴더'").join("ergo-designer.exe");
            let pc = Pc { _t: t, root, exe };
            for d in ["desktop", "programs/Startup", "taskbar", "설치 '폴더'"] {
                fs::create_dir_all(pc.at(d)).unwrap();
            }
            fs::write(&pc.exe, "x").unwrap();
            pc
        }
        fn at(&self, rel: &str) -> PathBuf {
            rel.split('/').fold(self.root.clone(), |p, part| p.join(part))
        }
        fn read(&self, rel: &str) -> Vec<u8> {
            fs::read(self.at(rel)).unwrap()
        }
        fn link(&self, rel: &str, target: &str) -> Vec<u8> {
            let make = format!("$l = (New-Object -ComObject WScript.Shell).CreateShortcut({}); $l.TargetPath = {}; $l.Arguments = '--old'; $l.Save()", q(self.at(rel)), q(target));
            assert!(taskbar_icon::powershell(&make, &[]).unwrap().status.success());
            self.read(rel)
        }
        /// 바로 가기가 정해진 결과(대상·인자 없음·작업 폴더·아이콘)인가
        fn assert_ours(&self, rel: &str) {
            let show = format!(
                "[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false; $l = (New-Object -ComObject WScript.Shell).CreateShortcut({}); ($l.TargetPath, $l.Arguments, $l.WorkingDirectory, $l.IconLocation) -join '|'",
                q(self.at(rel))
            );
            let out = taskbar_icon::powershell(&show, &[]).unwrap().stdout;
            let exe = self.exe.display();
            assert_eq!(String::from_utf8(out).unwrap().trim(), format!("{exe}||{}|{exe},0", self.exe.parent().unwrap().display()), "{rel}");
        }
        /// `run` 은 가짜 Run 값(이름, 값) — 바꾼 값은 `set.txt` 에 `이름=값` 으로 남는다
        fn switch(&self, run: &[(&str, &str)]) -> Vec<String> {
            let d = |rel: &str| q(self.at(rel));
            let vals: String = run.iter().map(|(n, v)| format!("{}={};", q(n), q(v))).collect();
            let places = format!(
                "$places = @(@('desktop', {}, $false), @('startup', {}, $false), @('programs', {}, $true), @('taskbar', {}, $false))
$vals = @{{{vals}}}
$fake = New-Object PSObject
$fake | Add-Member ScriptMethod GetValueNames {{ @($vals.Keys) }}
$fake | Add-Member ScriptMethod GetValue {{ param($n) $vals[$n] }}
$fake | Add-Member ScriptMethod GetValueKind {{ 'String' }}
$fake | Add-Member ScriptMethod SetValue {{ param($n, $v) [IO.File]::AppendAllText({}, \"$n=$v`n\") }}
$openRun = {{ $fake }}
",
                d("desktop"),
                d("programs/Startup"),
                d("programs"),
                d("taskbar"),
                d("set.txt")
            );
            switch(&places, &self.exe, &self.at("backup"))
        }
        fn names(&self, rel: &str) -> Vec<String> {
            let mut v: Vec<String> = fs::read_dir(self.at(rel)).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
            v.sort();
            v
        }
    }

    /// 다른 프로그램·FILER·이름만 DrawBOM 인 것은 바이트까지 그대로이고, 바꿀 것이 없으면 아무것도 만들지 않는다
    #[test]
    fn regression_other_shortcuts_are_untouched_and_nothing_is_created() {
        let pc = Pc::new();
        let links = [
            ("desktop/DrawBOM.lnk", r"C:\도구\other.exe"),
            ("desktop/FILER.lnk", r"C:\도구\DrawBOM\DrawBOM_filer.exe"),
            ("programs/DrawBOM 폴더.lnk", r"C:\도구\DrawBOM"),
            ("programs/Startup/메모.lnk", r"C:\Windows\notepad.exe"),
            ("taskbar/DrawBOM.lnk", r"C:\도구\MyDrawBOM.exe"),
        ];
        let before: Vec<Vec<u8>> = links.iter().map(|(rel, target)| pc.link(rel, target)).collect();
        fs::write(pc.at("desktop/DrawBOM.url"), "[InternetShortcut]\r\nURL=file:///C:/DrawBOM.exe\r\n").unwrap();
        let run = [("DrawBOM", r"C:\도구\DrawBOM\DrawBOM_filer.exe"), ("a", r"cmd.exe /c start C:\x\DrawBOM.exe"), ("b", r#""C:\x\other.exe" "C:\x\DrawBOM.exe""#), ("c", ""),
            ("d", r"C:\t\run.bat \\srv\s\DrawBOM.exe"), ("e", r"C:\t\run.vbs D\DrawBOM.exe"), ("f", r"C:\t\hide -run bin\DrawBOM.exe")];
        assert_eq!(pc.switch(&run), [""; 0]);
        for ((rel, _), was) in links.iter().zip(before) {
            assert_eq!(pc.read(rel), was, "{rel}");
        }
        assert_eq!(pc.names("desktop"), ["DrawBOM.lnk", "DrawBOM.url", "FILER.lnk"]);
        assert!(!pc.at("backup").exists() && !pc.at("set.txt").exists());
    }

    /// 바꾼 것의 원본은 자리마다 따로 백업에 바이트까지 남고, 다시 돌아도 앞선 백업을 덮지 않는다
    #[test]
    fn regression_originals_stay_in_the_backup() {
        let pc = Pc::new();
        let a = pc.link("desktop/DrawBOM.lnk", DRAWBOM);
        let b = pc.link("programs/DrawBOM.lnk", r"D:\DrawBOM.exe");
        assert_eq!(pc.switch(&[]), [""; 0]);
        assert_eq!((pc.read("backup/desktop/DrawBOM.lnk"), pc.read("backup/programs/DrawBOM.lnk")), (a.clone(), b));
        let again = pc.link("desktop/DrawBOM.lnk", r"E:\DrawBOM.exe");
        assert_eq!(pc.switch(&[]), [""; 0]);
        assert_eq!((pc.read("backup/desktop/DrawBOM.lnk"), pc.read("backup/desktop/DrawBOM (2).lnk")), (a, again));
    }

    /// 설치 파일이 깐 자리에서 켠 것만 바로 가기를 바꾼다 — 빌드 폴더의 같은 이름은 아니다
    #[test]
    fn regression_a_build_folder_is_not_an_install() {
        let t = tempfile::tempdir().unwrap();
        let exe = t.path().join("designer").join("ergo-designer.exe");
        assert!(!installed(&exe));
        fs::write(t.path().join("files.lst"), "x").unwrap();
        assert!(installed(&exe));
    }

    /// 이 프로그램을 여는 `ErgoDesigner.lnk` 가 이미 있으면 그것을 두고 DrawBOM 것만 백업으로 옮긴다. 다른 것을 여는 것이면 건드리지 않고 DrawBOM 것을 제자리에서 바꾼다
    #[test]
    fn edge_an_existing_ergodesigner_shortcut_is_kept() {
        let pc = Pc::new();
        let ours = pc.link("desktop/ErgoDesigner.lnk", &pc.exe.display().to_string());
        let other = pc.link("programs/ErgoDesigner.lnk", r"C:\x\other.exe");
        pc.link("programs/DrawBOM.lnk", DRAWBOM);
        let old = pc.link("desktop/DrawBOM - 바로 가기.lnk", DRAWBOM);
        assert_eq!(pc.switch(&[]), [""; 0]);
        assert_eq!(pc.names("desktop"), ["ErgoDesigner.lnk"]);
        assert_eq!((pc.read("desktop/ErgoDesigner.lnk"), pc.read("backup/desktop/DrawBOM - 바로 가기.lnk")), (ours, old));
        assert_eq!(pc.read("programs/ErgoDesigner.lnk"), other);
        pc.assert_ours("programs/DrawBOM.lnk");
    }

    /// 사용자가 붙인 이름(한글·빈칸·작은따옴표·대괄호)과 작업표시줄의 이름은 그대로 두고 대상만 바꾼다
    #[test]
    fn edge_custom_and_taskbar_names_are_kept() {
        let pc = Pc::new();
        fs::create_dir_all(pc.at("programs/내 '묶음'")).unwrap();
        let links = ["desktop/우리 '도면' [2].lnk", "programs/내 '묶음'/도면 열기.lnk", "taskbar/DrawBOM.lnk"].map(|rel| (rel, pc.link(rel, r"C:\도구 '모음'\drawbom.EXE")));
        assert_eq!(pc.switch(&[]), [""; 0]);
        for (rel, was) in links {
            pc.assert_ours(rel);
            assert_eq!(pc.read(&format!("backup/{rel}")), was, "{rel}");
        }
        assert_eq!(pc.names("taskbar"), ["DrawBOM.lnk"]);
    }

    /// 백업 자리를 못 만들면 바꾸지 않고 하나에 한 줄씩 알린다
    #[test]
    fn edge_without_a_backup_nothing_changes() {
        let pc = Pc::new();
        let old = ["desktop/DrawBOM.lnk", "programs/Startup/DrawBOM.lnk"].map(|rel| (rel, pc.link(rel, DRAWBOM)));
        fs::write(pc.at("backup"), "x").unwrap();
        let out = pc.switch(&[("DrawBOM", DRAWBOM)]);
        assert_eq!(out.len(), 3, "{out:?}");
        for (rel, was) in old {
            assert_eq!(pc.read(rel), was, "{rel}");
        }
        assert!(!pc.at("set.txt").exists());
    }

    /// 빈 폴더·없는 폴더는 그냥 지나간다
    #[test]
    fn edge_empty_and_missing_folders_pass() {
        let pc = Pc::new();
        fs::remove_dir(pc.at("taskbar")).unwrap();
        assert_eq!(pc.switch(&[]), [""; 0]);
        assert!(!pc.at("backup").exists() && !pc.at("taskbar").exists() && pc.names("desktop").is_empty());
    }

    /// 바탕 화면·시작프로그램 바로 가기와 Run 값이 정해진 결과로 바뀐다
    #[test]
    fn golden_desktop_startup_and_run_open_ergodesigner() {
        let pc = Pc::new();
        pc.link("desktop/DrawBOM.lnk", DRAWBOM);
        pc.link("programs/Startup/DrawBOM - 바로 가기.lnk", DRAWBOM);
        let (quoted, plain) = (format!("\"{DRAWBOM}\" --tray"), format!("{DRAWBOM} --tray"));
        assert_eq!(pc.switch(&[("DrawBOM", &quoted), ("내 도구", &plain)]), [""; 0]);
        for (dir, name) in [("desktop", "ErgoDesigner.lnk"), ("programs/Startup", "DrawBOM - 바로 가기.lnk")] {
            assert_eq!(pc.names(dir), [name]);
            pc.assert_ours(&format!("{dir}/{name}"));
        }
        let lines = |rel: &str| {
            let mut v: Vec<String> = String::from_utf8(pc.read(rel)).unwrap().lines().map(str::to_owned).collect();
            v.sort();
            v
        };
        let exe = pc.exe.display();
        assert_eq!(lines("set.txt"), [format!("DrawBOM=\"{exe}\""), format!("내 도구=\"{exe}\"")]);
        assert_eq!(lines("backup/run.txt"), [format!("DrawBOM\tString\t{quoted}"), format!("내 도구\tString\t{plain}")]);
    }
}
