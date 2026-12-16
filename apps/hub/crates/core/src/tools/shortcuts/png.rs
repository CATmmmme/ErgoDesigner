//! PNG 쓰기·읽기 — 원본 `drawbom/core/pngio.py`(표준 라이브러리 zlib·struct 만 쓰는 판). 바로가기 아이콘 사본(`shortcuts/icons/<id>.png`)과
//! 셸 아이콘 미리 보기가 쓴다. 클립보드 그림(`dib_to_rgba`·`make_dib`)은 바로가기가 안 써서 옮기지 않았다.
//!
//! - [`encode_png`] / [`write_png`]: 8bit RGBA, 줄 필터 0(없음), zlib. 원자적 쓰기(원본 `write_png`).
//! - [`decode_png`] / [`read_png`]: 비월 8bit PNG — 회색(0)·RGB(2)·팔레트(3)·회색+알파(4)·RGBA(6), 줄 필터 0~4. 16bit·비트 깊이 1/2/4·인터레이스는
//!   [`PngError`]. 결과는 늘 `(w, h, RGBA)`.
//! - [`fit_size`]·[`scale_rgba`]·[`fit_rgba`]: 큰 그림 줄이기(최근접).
//!
//! 압축은 `miniz_oxide`(MIT OR Zlib OR Apache-2.0 — zlib 와 같은 deflate 의 Rust 판) — 원본의 `zlib.compress(level 6)`·`zlib.decompress` 몫.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n'];
/// 표시용으로 줄일 때 최대 변(px) — 원본 `DISPLAY_MAX`.
pub const DISPLAY_MAX: u32 = 1600;
/// 읽기 상한(가로×세로) — 이상한 파일이 메모리를 다 먹지 않게(원본 `MAX_PIXELS`).
pub const MAX_PIXELS: u64 = 40_000_000;

/// PNG 를 해석하지 못함(형식 밖·손상) — 원본 `PngError`. 글은 원본과 같다.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PngError(pub String);

impl fmt::Display for PngError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for PngError {}

fn err<T>(s: impl Into<String>) -> Result<T, PngError> {
    Err(PngError(s.into()))
}

// ════════════════════════════════════════════════════════════════════════
//  쓰기
// ════════════════════════════════════════════════════════════════════════
fn crc32(data: &[u8]) -> u32 {
    // 표준 CRC-32(IEEE) — 표를 한 번만 만든다
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (n, slot) in t.iter_mut().enumerate() {
            let mut c = n as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *slot = c;
        }
        t
    });
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c = table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

pub(super) fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let mut body = kind.to_vec();
    body.extend_from_slice(data);
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
}

/// 8bit RGBA PNG 바이트. `rgba` = 위에서 아래 줄 순서 `w*h*4` 바이트(원본 `encode_png`).
pub fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Result<Vec<u8>, PngError> {
    if w == 0 || h == 0 {
        return err("크기가 0 입니다");
    }
    let stride = w as usize * 4;
    if rgba.len() != stride * h as usize {
        return err(format!("픽셀 길이가 맞지 않습니다({} != {})", rgba.len(), stride * h as usize));
    }
    let mut raw = Vec::with_capacity((stride + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * stride..(y + 1) * stride]);
    }
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut out = SIGNATURE.to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 6));
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

/// 원자적으로 PNG 파일을 쓴다(같은 폴더 임시파일 + 바꿔 끼움 — `settings::atomic_write_text` 와 같은 방식, 바이트판). 원본 `write_png`.
pub fn write_png(path: &Path, w: u32, h: u32, rgba: &[u8]) -> io::Result<PathBuf> {
    let data = encode_png(w, h, rgba).map_err(io::Error::other)?;
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut tries = 0u32;
    let tmp = loop {
        let tmp = parent.join(format!("{name}.{:08x}.tmp", random_u32().wrapping_add(tries)));
        match fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(mut f) => {
                use std::io::Write;
                let res = f.write_all(&data).and_then(|_| f.flush()).and_then(|_| f.sync_all());
                drop(f);
                if let Err(e) = res {
                    let _ = fs::remove_file(&tmp);
                    return Err(e);
                }
                break tmp;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 100 => tries += 1,
            Err(e) => return Err(e),
        }
    };
    if let Err(e) = crate::settings::replace_retry(&tmp, path, None) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(path.to_path_buf())
}

// ════════════════════════════════════════════════════════════════════════
//  읽기
// ════════════════════════════════════════════════════════════════════════
fn channels(ctype: u8) -> Option<usize> {
    match ctype {
        0 => Some(1),
        2 => Some(3),
        3 => Some(1),
        4 => Some(2),
        6 => Some(4),
        _ => None,
    }
}

/// 줄 필터 풀기(원본 `_unfilter`) — 필터 0 없음·1 Sub·2 Up·3 Average·4 Paeth.
fn unfilter(raw: &[u8], w: usize, h: usize, bpp: usize) -> Result<Vec<u8>, PngError> {
    let stride = w * bpp;
    let mut out: Vec<u8> = Vec::with_capacity(stride * h);
    let mut prev = vec![0u8; stride];
    let mut pos = 0usize;
    for _ in 0..h {
        if pos + 1 + stride > raw.len() {
            return err("그림 데이터가 모자랍니다");
        }
        let ft = raw[pos];
        let mut line = raw[pos + 1..pos + 1 + stride].to_vec();
        pos += 1 + stride;
        match ft {
            0 => {}
            1 => {
                for x in bpp..stride {
                    line[x] = line[x].wrapping_add(line[x - bpp]);
                }
            }
            2 => {
                for x in 0..stride {
                    line[x] = line[x].wrapping_add(prev[x]);
                }
            }
            3 => {
                for x in 0..stride {
                    let left = if x >= bpp { line[x - bpp] as u16 } else { 0 };
                    line[x] = line[x].wrapping_add(((left + prev[x] as u16) >> 1) as u8);
                }
            }
            4 => {
                for x in 0..stride {
                    let a = if x >= bpp { line[x - bpp] as i32 } else { 0 };
                    let b = prev[x] as i32;
                    let c = if x >= bpp { prev[x - bpp] as i32 } else { 0 };
                    let p = a + b - c;
                    let (pa, pb, pc) = ((p - a).abs(), (p - b).abs(), (p - c).abs());
                    let pred = if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    };
                    line[x] = line[x].wrapping_add(pred as u8);
                }
            }
            n => return err(format!("모르는 줄 필터 {n}")),
        }
        out.extend_from_slice(&line);
        prev = line;
    }
    Ok(out)
}

/// PNG 바이트 → `(w, h, RGBA)`. 해석 못 하면 [`PngError`](원본 `decode_png`).
pub fn decode_png(data: &[u8]) -> Result<(u32, u32, Vec<u8>), PngError> {
    if data.len() < 8 || data[..8] != SIGNATURE {
        return err("PNG 파일이 아닙니다");
    }
    let mut pos = 8usize;
    let mut ihdr: Option<[u8; 13]> = None;
    let mut idat: Vec<u8> = Vec::new();
    let mut have_idat = false;
    let mut plte: Option<Vec<u8>> = None;
    let mut trns: Option<Vec<u8>> = None;
    while pos + 8 <= data.len() {
        let n = u32::from_be_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]) as usize;
        let kind = &data[pos + 4..pos + 8];
        let end = pos + 8 + n;
        if end > data.len() {
            return err("잘린 PNG 입니다");
        }
        let body = &data[pos + 8..end];
        pos += 12 + n;
        match kind {
            b"IHDR" => {
                if body.len() >= 13 {
                    let mut a = [0u8; 13];
                    a.copy_from_slice(&body[..13]);
                    ihdr = Some(a);
                }
            }
            b"PLTE" => plte = Some(body.to_vec()),
            b"tRNS" => trns = Some(body.to_vec()),
            b"IDAT" => {
                idat.extend_from_slice(body);
                have_idat = true;
            }
            b"IEND" => break,
            _ => {}
        }
    }
    let Some(ih) = ihdr else { return err("PNG 머리(IHDR)·그림(IDAT)이 없습니다") };
    if !have_idat {
        return err("PNG 머리(IHDR)·그림(IDAT)이 없습니다");
    }
    let w = u32::from_be_bytes([ih[0], ih[1], ih[2], ih[3]]);
    let h = u32::from_be_bytes([ih[4], ih[5], ih[6], ih[7]]);
    let (depth, ctype, inter) = (ih[8], ih[9], ih[12]);
    if w == 0 || h == 0 || w as u64 * h as u64 > MAX_PIXELS {
        return err(format!("크기가 이상합니다({w}x{h})"));
    }
    let Some(ch) = (if depth == 8 { channels(ctype) } else { None }) else {
        return err(format!("지원하지 않는 PNG 형식(비트 깊이 {depth} · 색 형식 {ctype})"));
    };
    if inter != 0 {
        return err("인터레이스 PNG 는 지원하지 않습니다");
    }
    let raw = match miniz_oxide::inflate::decompress_to_vec_zlib(&idat) {
        Ok(r) => r,
        Err(e) => return err(format!("압축을 풀지 못했습니다: {:?}", e.status)),
    };
    let px = unfilter(&raw, w as usize, h as usize, ch)?;
    let n = w as usize * h as usize;
    if ctype == 6 {
        return Ok((w, h, px));
    }
    let mut out = vec![0u8; n * 4];
    match ctype {
        2 => {
            let key = trns.as_ref().filter(|t| t.len() >= 6).map(|t| [t[1], t[3], t[5]]);
            for i in 0..n {
                out[i * 4..i * 4 + 3].copy_from_slice(&px[i * 3..i * 3 + 3]);
                out[i * 4 + 3] = if key.is_some_and(|k| px[i * 3..i * 3 + 3] == k) { 0 } else { 255 };
            }
        }
        0 => {
            for i in 0..n {
                out[i * 4] = px[i];
                out[i * 4 + 1] = px[i];
                out[i * 4 + 2] = px[i];
                out[i * 4 + 3] = 255;
            }
        }
        4 => {
            for i in 0..n {
                out[i * 4] = px[i * 2];
                out[i * 4 + 1] = px[i * 2];
                out[i * 4 + 2] = px[i * 2];
                out[i * 4 + 3] = px[i * 2 + 1];
            }
        }
        _ => {
            // 팔레트
            let Some(plte) = plte else { return err("팔레트가 없습니다") };
            let mut pal: Vec<[u8; 4]> = (0..plte.len() / 3)
                .map(|i| [plte[i * 3], plte[i * 3 + 1], plte[i * 3 + 2], trns.as_ref().and_then(|t| t.get(i).copied()).unwrap_or(255)])
                .collect();
            while pal.len() < 256 {
                pal.push([0, 0, 0, 255]);
            }
            for i in 0..n {
                out[i * 4..i * 4 + 4].copy_from_slice(&pal[px[i] as usize]);
            }
        }
    }
    Ok((w, h, out))
}

/// 파일을 읽어 해석(원본 `read_png`) — 읽기 실패도 [`PngError`] 로 한 겹 싼다.
pub fn read_png(path: &Path) -> Result<(u32, u32, Vec<u8>), PngError> {
    match fs::read(path) {
        Ok(d) => decode_png(&d),
        Err(e) => err(format!("파일을 읽지 못했습니다: {e}")),
    }
}

// ════════════════════════════════════════════════════════════════════════
//  크기
// ════════════════════════════════════════════════════════════════════════
/// 비율을 지켜 긴 변이 `max_side` 이하가 되는 크기(작으면 그대로) — 원본 `fit_size`(파이썬 `round` 는 짝수 쪽 반올림).
pub fn fit_size(w: u32, h: u32, max_side: u32) -> (u32, u32) {
    let m = w.max(h);
    if m <= max_side {
        return (w, h);
    }
    let k = max_side as f64 / m as f64;
    let r = |v: f64| (round_half_even(v) as i64).max(1) as u32;
    (r(w as f64 * k), r(h as f64 * k))
}

fn round_half_even(v: f64) -> f64 {
    let f = v.floor();
    let d = v - f;
    if (d - 0.5).abs() < 1e-12 {
        if f % 2.0 == 0.0 {
            f
        } else {
            f + 1.0
        }
    } else {
        v.round()
    }
}

/// 최근접 이웃으로 크기 바꾸기(표시용) — 원본 `scale_rgba`.
pub fn scale_rgba(w: u32, h: u32, rgba: &[u8], nw: u32, nh: u32) -> Vec<u8> {
    if (nw, nh) == (w, h) {
        return rgba.to_vec();
    }
    let (w, h, nw, nh) = (w as usize, h as usize, nw as usize, nh as usize);
    let cols: Vec<usize> = (0..nw).map(|x| (((x as f64 + 0.5) * w as f64 / nw as f64) as usize).min(w - 1)).collect();
    let mut out = Vec::with_capacity(nw * nh * 4);
    for y in 0..nh {
        let sy = (((y as f64 + 0.5) * h as f64 / nh as f64) as usize).min(h - 1);
        let base = sy * w;
        for &c in &cols {
            let i = (base + c) * 4;
            out.extend_from_slice(&rgba[i..i + 4]);
        }
    }
    out
}

/// 줄여서 `(w, h, RGBA)` — 원본 `fit_rgba`.
pub fn fit_rgba(w: u32, h: u32, rgba: &[u8], max_side: u32) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = fit_size(w, h, max_side);
    (nw, nh, scale_rgba(w, h, rgba, nw, nh))
}

/// 임시 파일 이름에 붙일 값 — 시각·프로세스·호출 순서를 섞는다(같은 이름이 겹쳐도 `create_new` 가 다시 고른다).
pub fn random_u32() -> u32 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(std::process::id());
    h.finish() as u32
}

/// 표준 base64(패딩 있음) — 화면 `data:` 주소용(작은 그림만 — 의존성 없이 손으로).
pub fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// `data:image/png;base64,…`
pub fn data_url(png: &[u8]) -> String {
    format!("data:image/png;base64,{}", base64(png))
}
