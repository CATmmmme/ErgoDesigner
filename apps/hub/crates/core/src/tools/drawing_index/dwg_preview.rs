//! DWG 저장 썸네일만 제한해서 읽는다. 도면 본문과 화면은 다루지 않는다. 원본: core/dwg_preview.py.
//!
//! 구조(ODA Open Design Specification for .dwg files §3.2.2·§14.2): 머리 17바이트(앞 6글자 버전 AC1015/1018/1021/1024/1027/1032,
//! 오프셋 13 에 그림 영역 주소 u32) → 주소의 21바이트(센티널 16 + 크기 u32 + 개수 u8) → (종류 u8, 절대 위치 u32, 길이 u32)×개수 →
//! 끝 센티널(센티널의 각 바이트 XOR 255). 종류 2 = BMP(DIB, 8·24비트 무압축), 6 = PNG.
//!
//! 원본과 다른 점: PNG 는 PIL 로 풀어 RGBA 로 바꿨지만 이 판은 PNG 머리·크기만 확인하고 **원본 PNG 바이트**를 그대로 돌려준다
//! (화면이 그대로 그린다 — png 크레이트를 새로 들이지 않으려고). 청크 줄(길이·CRC·IDAT·IEND)은 훑어 잘린 PNG 는 걸러내지만, 압축 자료 속 손상은 화면에서 그림이 안 뜨는 것으로 나타난다.
//! BMP 는 원본처럼 RGBA 로 바꾼다. 화면에 넘길 때는 [`Preview::to_png`] 로 PNG 바이트 하나로 맞춘다.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;

pub const SENTINEL: [u8; 16] = [0x1F, 0x25, 0x6D, 0x07, 0xD4, 0x36, 0x28, 0x28, 0x9D, 0x57, 0xCA, 0x3F, 0x9D, 0x44, 0x10, 0x2B];
pub const VERSIONS: [&[u8; 6]; 6] = [b"AC1015", b"AC1018", b"AC1021", b"AC1024", b"AC1027", b"AC1032"];
pub const MAX_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_PIXELS: u64 = 1024 * 1024;

pub fn end_sentinel() -> [u8; 16] {
    let mut e = SENTINEL;
    for b in e.iter_mut() {
        *b ^= 255;
    }
    e
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pixels {
    Rgba(Vec<u8>),
    Png(Vec<u8>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Preview {
    pub width: u32,
    pub height: u32,
    pub pixels: Pixels,
}

fn dimensions(w: i64, h: i64) -> bool {
    w > 0 && w <= 4096 && h > 0 && h <= 4096 && (w * h) as u64 <= MAX_PIXELS
}

fn u32le(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

fn i32le(b: &[u8], at: usize) -> i32 {
    u32le(b, at) as i32
}

/// DIB(파일 머리 없는 BMP) → RGBA. 모양이 틀리면 None.
fn bmp(dib: &[u8]) -> Option<Preview> {
    if dib.len() < 40 {
        return None;
    }
    let header = u32le(dib, 0);
    let width = i32le(dib, 4) as i64;
    let signed_height = i32le(dib, 8) as i64;
    let planes = u16::from_le_bytes([dib[12], dib[13]]);
    let bits = u16::from_le_bytes([dib[14], dib[15]]);
    let compression = u32le(dib, 16);
    let height = signed_height.abs();
    if header != 40 || planes != 1 || !matches!(bits, 8 | 24) || compression != 0 || !dimensions(width, height) {
        return None;
    }
    let colors = if bits == 8 {
        match u32le(dib, 32) {
            0 => 256,
            n => n as usize,
        }
    } else {
        0
    };
    if colors > 256 {
        return None;
    }
    let offset = 40 + colors * 4;
    let (w, h) = (width as usize, height as usize);
    let stride = (w * bits as usize).div_ceil(32) * 4;
    if offset + stride * h > dib.len() {
        return None;
    }
    let mut rgba = vec![0u8; w * h * 4];
    for y in 0..h {
        let row = offset + if signed_height > 0 { h - 1 - y } else { y } * stride;
        for x in 0..w {
            let pos = if bits == 8 {
                let index = dib[row + x] as usize;
                if index >= colors {
                    return None;
                }
                40 + index * 4
            } else {
                row + x * 3
            };
            let (b, g, r) = (dib[pos], dib[pos + 1], dib[pos + 2]);
            let s = (y * w + x) * 4;
            rgba[s..s + 4].copy_from_slice(&[r, g, b, 255]);
        }
    }
    Some(Preview { width: w as u32, height: h as u32, pixels: Pixels::Rgba(rgba) })
}

fn png(data: &[u8]) -> Option<Preview> {
    if data.len() < 33 || data[..8] != *b"\x89PNG\r\n\x1a\n" || data[12..16] != *b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]) as i64;
    let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]) as i64;
    if !dimensions(w, h) {
        return None;
    }
    // 압축은 풀지 않지만 청크 줄(길이·CRC·IDAT 있음·IEND 로 끝남)은 훑어 잘린·깨진 PNG 를 걸러낸다 — 원본은 PIL 이 풀다가 실패했다.
    let (mut at, mut idat, mut iend) = (8usize, false, false);
    while at + 12 <= data.len() {
        let len = u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
        let end = at.checked_add(12)?.checked_add(len)?;
        if end > data.len() {
            return None;
        }
        let crc = u32::from_be_bytes([data[end - 4], data[end - 3], data[end - 2], data[end - 1]]);
        if crc32(&data[at + 4..end - 4]) != crc {
            return None;
        }
        idat |= &data[at + 4..at + 8] == b"IDAT";
        iend = &data[at + 4..at + 8] == b"IEND";
        at = end;
        if iend {
            break;
        }
    }
    if !idat || !iend {
        return None;
    }
    Some(Preview { width: w as u32, height: h as u32, pixels: Pixels::Png(data.to_vec()) })
}

fn read_exact_at(f: &mut File, at: u64, n: usize) -> Option<Vec<u8>> {
    f.seek(SeekFrom::Start(at)).ok()?;
    let mut buf = vec![0u8; n];
    f.read_exact(&mut buf).ok()?;
    Some(buf)
}

/// 머리·미리보기 목록·선택한 그림만 읽고, 없거나 손상되면 None.
pub fn read_preview(path: &Path) -> Option<Preview> {
    let mut f = File::open(path).ok()?;
    let file_size = f.metadata().ok()?.len();
    let header = read_exact_at(&mut f, 0, 17)?;
    if !VERSIONS.iter().any(|v| header[..6] == v[..]) {
        return None;
    }
    let address = u32le(&header, 13) as u64;
    if address < 17 || address + 21 > file_size {
        return None;
    }
    let area = read_exact_at(&mut f, address, 21)?;
    if area[..16] != SENTINEL {
        return None;
    }
    let total = u32le(&area, 16) as u64;
    let count = area[20] as u64;
    let table_end = address + 21 + count * 9;
    let area_end = address + 20 + total;
    if total > MAX_BYTES || area_end + 16 > file_size || table_end > area_end {
        return None;
    }
    let entries = read_exact_at(&mut f, address + 21, (count * 9) as usize)?;
    if read_exact_at(&mut f, area_end, 16)?[..] != end_sentinel() {
        return None;
    }
    let descriptors: Vec<(u8, u64, u64)> = entries.as_chunks::<9>().0.iter().map(|c| (c[0], u32le(c, 1) as u64, u32le(c, 5) as u64)).collect();
    if descriptors.iter().any(|&(_, start, size)| start < table_end || start + size > area_end) {
        return None;
    }
    for (kind, start, size) in descriptors {
        if !matches!(kind, 2 | 6) || size == 0 {
            continue;
        }
        let data = read_exact_at(&mut f, start, size as usize)?;
        let r = if kind == 2 { bmp(&data) } else { png(&data) };
        if r.is_some() {
            return r;
        }
    }
    None
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    let mut c = kind.to_vec();
    c.extend_from_slice(body);
    out.extend_from_slice(&c);
    out.extend_from_slice(&crc32(&c).to_be_bytes());
}

impl Preview {
    /// 화면에 넘길 PNG 바이트 — PNG 는 그대로, RGBA 는 압축 없는(stored) PNG 로 감싼다.
    pub fn to_png(&self) -> Vec<u8> {
        let rgba = match &self.pixels {
            Pixels::Png(b) => return b.clone(),
            Pixels::Rgba(p) => p,
        };
        let (w, h) = (self.width as usize, self.height as usize);
        let mut raw = Vec::with_capacity((w * 4 + 1) * h);
        for y in 0..h {
            raw.push(0);
            raw.extend_from_slice(&rgba[y * w * 4..(y + 1) * w * 4]);
        }
        let mut z = vec![0x78, 0x01];
        let mut it = raw.chunks(65535).peekable();
        while let Some(c) = it.next() {
            z.push(if it.peek().is_none() { 1 } else { 0 });
            z.extend_from_slice(&(c.len() as u16).to_le_bytes());
            z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
            z.extend_from_slice(c);
        }
        z.extend_from_slice(&adler32(&raw).to_be_bytes());
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&self.width.to_be_bytes());
        ihdr.extend_from_slice(&self.height.to_be_bytes());
        ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        out
    }
}

/// base64(표준, 채움 `=`) — 화면 `<img src="data:image/png;base64,…">` 에 넘긴다. base64 크레이트를 더하지 않으려 손으로 쓴다.
pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

type Key = (String, u128, u64);

/// 작업 스레드용 작은 LRU. 파일 정보(stat)도 화면 스레드에서는 부르지 않는다.
pub struct PreviewCache {
    capacity: usize,
    items: Mutex<VecDeque<(Key, Option<Preview>)>>,
}

impl PreviewCache {
    pub fn new(capacity: usize) -> PreviewCache {
        PreviewCache { capacity: capacity.max(1), items: Mutex::new(VecDeque::new()) }
    }

    pub fn get(&self, path: &Path) -> Option<Preview> {
        let md = std::fs::metadata(path).ok()?;
        let mt = md.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
        let key: Key = (path.to_string_lossy().to_lowercase(), mt, md.len());
        {
            let mut q = self.items.lock().ok()?;
            if let Some(i) = q.iter().position(|(k, _)| *k == key) {
                let it = q.remove(i)?;
                let r = it.1.clone();
                q.push_back(it);
                return r;
            }
        }
        let r = read_preview(path);
        let mut q = self.items.lock().ok()?;
        q.push_back((key, r.clone()));
        while q.len() > self.capacity {
            q.pop_front();
        }
        r
    }
}
