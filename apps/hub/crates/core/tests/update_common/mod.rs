//! 업데이트 시험 공용 — 가짜 설치 폴더(파이썬 판 `_internal/` 모양·이 판 모양)·가짜 배포 zip·리눅스 pwsh 찾기.
//! 가짜 exe 는 실행하면 `marker` 에 판을 적는(그리고 `started` 가 있으면 '정상 시작' 표식도 쓰는) 쉘 스크립트다(원본 시험의 `DrawBOM.cmd` 와 같은 구실).
#![allow(dead_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

pub fn hex_sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// 쉘 작은따옴표 문자열(경로에 `'` 가 있어도 깨지지 않게)
pub fn sq(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// 가짜 exe(쉘 스크립트) 본문 — 실행되면 marker 에 version 한 줄, started 가 있으면 표식 파일도 쓰고 `exit_code` 로 끝난다
pub fn fake_exe_text(version: &str, marker: Option<&Path>, exit_code: i32, started: Option<(&Path, &str)>) -> Vec<u8> {
    let mut t = String::from("#!/bin/sh\n");
    if let Some(m) = marker {
        t += &format!("echo '{version}' >> {}\n", sq(&m.display().to_string()));
    }
    if let Some((path, stamp)) = started {
        // `@<결과 파일>` 이면 실제 새 판처럼 교체 스크립트가 쓴 결과 파일(last_result.json)에서 stamp 를 가져온다(update_mark::write_started 와 같은 약속)
        match stamp.strip_prefix('@') {
            Some(res) => t += &format!("S=$(sed -n 's/.*\"stamp\": *\"\\([^\"]*\\)\".*/\\1/p' {})\n", sq(res)),
            None => t += &format!("S='{stamp}'\n"),
        }
        t += &format!("printf '%s' \"{{\\\"kind\\\":\\\"drawbom-started\\\",\\\"version\\\":\\\"{version}\\\",\\\"stamp\\\":\\\"$S\\\"}}\" > {}\n", sq(&path.display().to_string()));
    }
    t += &format!("exit {exit_code}\n");
    t.into_bytes()
}

pub fn write_exe(path: &Path, body: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

/// 폴더 모양: 파이썬 판(`_internal/` 아래 라이브러리 여럿) 또는 이 판(exe + 자료 폴더 하나)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Python,
    Rust,
}

/// `root/ErgoHub` — 가짜 설치 폴더. 안에 `ver.txt`(판 글자)가 있어 어느 판인지 읽을 수 있다.
pub fn make_app_folder(root: &Path, layout: Layout, version: &str, marker: Option<&Path>, exit_code: i32, started: Option<(&Path, &str)>) -> PathBuf {
    let d = root.join("ErgoHub");
    fs::create_dir_all(&d).unwrap();
    write_exe(&d.join("ergo-hub.exe"), &fake_exe_text(version, marker, exit_code, started));
    fs::write(d.join("ver.txt"), version).unwrap();
    match layout {
        Layout::Python => {
            fs::create_dir_all(d.join("_internal").join("sub")).unwrap();
            fs::write(d.join("_internal").join("lib.bin"), (0..3000u32).map(|i| (i * 7 % 251) as u8).collect::<Vec<u8>>()).unwrap();
            fs::write(d.join("_internal").join("sub").join("한글.txt"), format!("가나다 {version}")).unwrap();
        }
        Layout::Rust => {
            fs::create_dir_all(d.join("resources")).unwrap();
            fs::write(d.join("resources").join("site.json"), "{}").unwrap();
        }
    }
    d
}

/// 폴더 안 모든 파일의 상대 경로(/ 구분, 정렬)
pub fn listing(d: &Path) -> Vec<String> {
    fn walk(base: &Path, d: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = vec![];
    walk(d, d, &mut out);
    out.sort();
    out
}

/// update.json 본문(원본 `scripts/build_exe.py::build_manifest` 모양)
pub fn build_manifest(src: &Path, app: &str, version: &str) -> serde_json::Value {
    let files: Vec<serde_json::Value> = listing(src)
        .into_iter()
        .filter(|r| r != "update.json")
        .map(|rel| {
            let b = fs::read(src.join(&rel)).unwrap();
            serde_json::json!({"path": rel, "size": b.len(), "sha256": hex_sha(&b)})
        })
        .collect();
    serde_json::json!({"kind": "drawbom-update", "format": 1, "app": app, "version": version,
                       "built": "2026-11-22T10:00:00+0900", "commit": "abc1234", "files": files})
}

/// 이름→내용 목록으로 zip 을 쓴다(이름은 그대로 — 위험한 이름도 시험하려고)
pub fn write_zip(path: &Path, entries: &[(&str, Vec<u8>)]) -> PathBuf {
    let f = fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in entries {
        z.start_file(*name, opt).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap();
    path.to_path_buf()
}

/// 폴더 `src`(…/ErgoHub)에서 배포 zip 을 만든다 — `ErgoHub/<파일>` + `ErgoHub/update.json`
pub fn make_release_zip(src: &Path, out: &Path, version: &str) -> PathBuf {
    let man = build_manifest(src, "DrawBOM", version);
    make_zip_with(src, out, &man)
}

pub fn make_zip_with(src: &Path, out: &Path, man: &serde_json::Value) -> PathBuf {
    let mut entries: Vec<(String, Vec<u8>)> = listing(src).into_iter().filter(|r| r != "update.json").map(|r| (format!("ErgoHub/{r}"), fs::read(src.join(&r)).unwrap())).collect();
    entries.push(("ErgoHub/update.json".to_string(), serde_json::to_vec_pretty(man).unwrap()));
    let refs: Vec<(&str, Vec<u8>)> = entries.iter().map(|(n, d)| (n.as_str(), d.clone())).collect();
    write_zip(out, &refs)
}

/// 리눅스 PowerShell 7(`pwsh`) — `DRAWBOM_TEST_PWSH` > PATH. 없으면 None(교체 스크립트 시험은 건너뛴다).
pub fn find_pwsh() -> Option<String> {
    if let Ok(p) = std::env::var("DRAWBOM_TEST_PWSH") {
        if Path::new(&p).is_file() {
            return Some(p);
        }
    }
    if let Ok(path) = std::env::var("PATH") {
        for d in std::env::split_paths(&path) {
            let c = d.join("pwsh");
            if c.is_file() {
                return Some(c.display().to_string());
            }
        }
    }
    None
}
