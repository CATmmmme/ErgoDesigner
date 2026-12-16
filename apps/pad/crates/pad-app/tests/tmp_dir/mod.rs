//! 시험 임시 폴더 도우미(`fn dir` 사본을 한 곳으로 모음, 슬롭 정리 8). `CARGO_TARGET_TMPDIR/<머리>-<이름>` 을 비우고 다시 만든다.
#![allow(dead_code)] // 시험 파일마다 쓰는 도우미가 다르다
use std::{error::Error, fs, path::PathBuf};

/// 폴더를 비우고 새로 만들어 돌려준다.
pub fn temp_dir(prefix: &str, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("{prefix}-{name}"));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d)?;
    Ok(d)
}

/// `temp_dir` + 정규화한 경로.
pub fn temp_dir_real(prefix: &str, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    Ok(fs::canonicalize(temp_dir(prefix, name)?)?)
}

/// `temp_dir_real` + Windows 의 `\\?\` 접두어를 뗀다(앱이 돌려주는 정규화 경로가 평범한 꼴이다).
pub fn temp_dir_real_plain(prefix: &str, name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let real = temp_dir_real(prefix, name)?;
    Ok(PathBuf::from(real.to_string_lossy().trim_start_matches(r"\\?\")))
}
