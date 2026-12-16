//! 셀렉터 계산서 임시 파일을 '연 핸들'로 쥐고 그 파일만 지우는 부분(P1 G6 Codex 2차 1·2·3).
//! 경로로 지우거나 이름을 바꿔 차지하면 검사와 변경 사이에 남이 경로를 바꿀 수 있다. 쥔 핸들은 읽기만 공유하므로(`FILE_SHARE_READ`)
//! 쥐고 있는 동안 남이 그 파일을 바꾸거나 지우거나 이름을 바꿀 수 없고, 지우기도 그 핸들의 처분 표시로 한다.
//! 이 앱은 Windows 전용 배포다: 다른 OS 에서는 쥘 수 없으므로(`open` 이 None) 보통 열기만 한다.
#![allow(unsafe_code)]

use std::{
    fs::File,
    io::{self, Read},
    path::{Path, PathBuf},
};

/// 지워도 되는 후보로 쥔 파일. 쥐고 있는 동안은 남이 바꾸거나 지울 수 없다.
pub struct Held {
    file: File,
    key: PathBuf,
}

impl Held {
    /// `path` 를 쥔다. 일반 파일(재분석 지점·폴더 아님)이고 실제 경로의 부모가 `dir`(같은 방식으로 얻은 실제 경로)과 글자 그대로 같을 때만 Some.
    /// 두 쪽 모두 `FILE_NAME_NORMALIZED` 로 얻은 디스크 위 실제 이름이라 대소문자 합침이 필요 없다(합치면 `calc-ſheets` 가 `calc-sheets` 로 보인다).
    /// 열 수 없으면(남이 쓰는 중 등) None — 호출자는 보통 열기로 간다.
    pub fn open(path: &Path, dir: &Path) -> Option<Held> {
        let file = sys::open_held(path).ok()?;
        if !sys::is_plain_file(&file) {
            return None;
        }
        let real = sys::final_path(&file).ok()?;
        let want = sys::final_path(&sys::open_dir(dir).ok()?).ok()?;
        (real.parent()? == want).then_some(Held { file, key: real })
    }

    /// 같은 파일이 또 오면 같은 값: 실제 경로 글자 그대로. 파일이 이미 지워졌어도 부모 폴더의 실제 경로 + 받은 이름으로 얻는다
    /// (받은 이름의 대소문자는 디스크 표기가 아닐 수 있다 - 비교는 호출자가 ASCII 대소문자만 무시한다).
    pub fn key_of(path: &Path) -> Option<PathBuf> {
        let parent = sys::final_path(&sys::open_dir(path.parent()?).ok()?).ok()?;
        Some(parent.join(path.file_name()?))
    }

    pub fn key(&self) -> PathBuf {
        self.key.clone()
    }

    /// 열린 핸들이 가리키는 실제 경로(링크·정션·8.3 풀림, `\\?\` 포함). Windows 만 — 다른 OS 는 Err(Unsupported).
    /// include(registry.rs)가 '검증한 파일 = 읽은 파일'을 이 핸들 경로로 보장한다.
    pub fn final_path_of(file: &File) -> io::Result<PathBuf> {
        sys::final_path(file)
    }

    /// 열린 핸들의 파일 식별자(볼륨 일련번호 + 128 비트 파일 ID). 하드 링크 별칭은 같은 값. 얻지 못하면 None.
    pub fn id_of(file: &File) -> Option<String> {
        sys::file_id(file)
    }

    pub fn read_text(&mut self) -> io::Result<String> {
        let mut text = String::new();
        self.file.read_to_string(&mut text)?;
        Ok(text)
    }

    /// 쥔 핸들로 이 파일만 지운다(핸들을 닫을 때 지워짐). 실패하면 파일은 그대로.
    pub fn delete(self) -> io::Result<()> {
        sys::mark_delete(&self.file)
    }
}

#[cfg(windows)]
mod sys {
    use super::{File, Path, PathBuf};
    use std::{
        ffi::OsString,
        io,
        os::windows::{
            ffi::OsStringExt,
            fs::{MetadataExt, OpenOptionsExt},
            io::AsRawHandle,
        },
    };
    use windows_sys::Win32::{
        Foundation::{GENERIC_READ, HANDLE},
        Storage::FileSystem::{
            DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_FLAG_BACKUP_SEMANTICS,
            FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_NAME_NORMALIZED, FILE_SHARE_READ, FileDispositionInfo, FileIdInfo, GetFileInformationByHandleEx,
            GetFinalPathNameByHandleW, SetFileInformationByHandle, VOLUME_NAME_DOS,
        },
    };

    /// 읽기+지우기 권한으로, 읽기만 공유해 연다(쥐는 동안 남의 쓰기·지우기·이름 바꾸기 거부). 재분석 지점은 따라가지 않고 그 자체를 연다.
    pub fn open_held(path: &Path) -> io::Result<File> {
        File::options()
            .access_mode(GENERIC_READ | DELETE)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)
    }

    /// 폴더의 실제 경로를 얻으려고 연다(폴더 열기는 BACKUP_SEMANTICS 필요). 재분석 지점(정션·링크)은 따라가지 않고 거부한다 - 검사와 열기 사이에
    /// 폴더를 정션으로 바꿔치기해도 바깥 폴더가 '임시 폴더'로 보이지 않게.
    pub fn open_dir(path: &Path) -> io::Result<File> {
        let dir = File::options().read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
        if dir.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "재분석 지점 폴더"));
        }
        Ok(dir)
    }

    pub fn is_plain_file(file: &File) -> bool {
        file.metadata().is_ok_and(|m| m.file_attributes() & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) == 0)
    }

    /// 핸들이 가리키는 실제 경로(`\\?\C:\…`, 8.3·정션·심볼릭 풀림).
    pub fn final_path(file: &File) -> io::Result<PathBuf> {
        let handle = file.as_raw_handle() as HANDLE;
        let mut buf = vec![0u16; 1024];
        loop {
            // SAFETY: `handle` 는 `file` 이 소유한 살아 있는 핸들이고, `buf` 는 길이 `buf.len()` 인 쓰기 가능 버퍼다.
            let n = unsafe { GetFinalPathNameByHandleW(handle, buf.as_mut_ptr(), buf.len() as u32, FILE_NAME_NORMALIZED | VOLUME_NAME_DOS) } as usize;
            match n {
                0 => return Err(io::Error::last_os_error()),
                n if n > buf.len() => buf.resize(n, 0), // 모자라면 필요한 길이(끝 0 포함)로 다시
                n => return Ok(PathBuf::from(OsString::from_wide(&buf[..n]))),
            }
        }
    }

    /// `GetFileInformationByHandleEx(FileIdInfo)`: 볼륨 일련번호와 128 비트 파일 ID(ReFS 도 겹치지 않는다).
    pub fn file_id(file: &File) -> Option<String> {
        let mut info = FILE_ID_INFO::default();
        // SAFETY: 핸들은 `file` 이 소유한 살아 있는 것이고, `info` 는 `FileIdInfo` 가 요구하는 `FILE_ID_INFO` 하나(크기를 그대로 넘김)다.
        let ok = unsafe { GetFileInformationByHandleEx(file.as_raw_handle() as HANDLE, FileIdInfo, (&raw mut info).cast(), size_of::<FILE_ID_INFO>() as u32) };
        let id: String = info.FileId.Identifier.iter().map(|b| format!("{b:02x}")).collect();
        (ok != 0).then(|| format!("{:x}:{id}", info.VolumeSerialNumber))
    }

    pub fn mark_delete(file: &File) -> io::Result<()> {
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        // SAFETY: 핸들은 DELETE 권한으로 연 살아 있는 것이고, `info` 는 `FileDispositionInfo` 가 요구하는 `FILE_DISPOSITION_INFO` 하나(크기를 그대로 넘김)다.
        let ok = unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle() as HANDLE,
                FileDispositionInfo,
                (&raw const info).cast(),
                size_of::<FILE_DISPOSITION_INFO>() as u32,
            )
        };
        if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
}

#[cfg(not(windows))]
mod sys {
    use super::{File, Path, PathBuf};
    use std::io;

    fn unsupported<T>() -> io::Result<T> {
        Err(io::ErrorKind::Unsupported.into())
    }
    pub fn open_held(_: &Path) -> io::Result<File> {
        unsupported()
    }
    pub fn open_dir(_: &Path) -> io::Result<File> {
        unsupported()
    }
    pub fn is_plain_file(_: &File) -> bool {
        false
    }
    pub fn final_path(_: &File) -> io::Result<PathBuf> {
        unsupported()
    }
    /// 하드 링크 별칭은 같은 (장치, inode). 리눅스 전용 대응(윈도는 볼륨 일련번호 + 파일 ID).
    pub fn file_id(file: &File) -> Option<String> {
        use std::os::unix::fs::MetadataExt;
        let m = file.metadata().ok()?;
        Some(format!("{}:{}", m.dev(), m.ino()))
    }
    pub fn mark_delete(_: &File) -> io::Result<()> {
        unsupported()
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::Held;
    use std::{fs, path::Path, process::Command};

    fn win(p: &Path) -> String {
        p.to_string_lossy().replace('/', "\\")
    }

    /// 검토 4(낮음): 폴더 자리에 정션이 오면 따라가지 않고 거부한다(검사와 열기 사이 정션 바꿔치기 차단) - 키도 파일 쥐기도 None.
    #[test]
    fn edge_a_junction_given_as_a_folder_is_not_followed() -> Result<(), Box<dyn std::error::Error>> {
        let root = std::env::temp_dir().join(format!("pad-held-junction-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let real = root.join("real");
        fs::create_dir_all(&real)?;
        let file = real.join("a.odpad");
        fs::write(&file, "{}")?;
        let link = root.join("link");
        let made = Command::new("cmd").args(["/c", "mklink", "/J", &win(&link), &win(&real)]).output()?;
        let no_key = Held::key_of(&link.join("a.odpad")).is_none();
        let refused = Held::open(&file, &link).is_none(); // 따로 계산: 쥔 핸들이 임시값으로 남으면 다음 열기가 공유 위반이 된다
        let plain = Held::key_of(&file).is_some() && Held::open(&file, &real).is_some();
        let seen = (made.status.success(), no_key, refused, plain);
        // 정션은 rmdir 로 연결만 뗀다(대상은 그대로). 그 뒤에 이 시험이 만든 폴더만 지운다.
        let _ = Command::new("cmd").args(["/c", "rmdir", &win(&link)]).output();
        fs::remove_dir_all(&root)?;
        assert_eq!(seen, (true, true, true, true), "(mklink 성공, 정션 아래 키 없음, 정션을 임시 폴더로 안 받음, 보통 폴더는 됨)");
        Ok(())
    }
}
