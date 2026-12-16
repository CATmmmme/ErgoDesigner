//! ErgoNote 순수 논리 — 화면·입출력 없이 글과 바이트만 다루는 부분의 Rust 판(R0625 3단계).
//! 옛 `web/js/*.js` 구현과 같은 입력에 같은 출력을 내는 것이 계약이다(차이 시험 `tests/js/core_parity.test.mjs`).
//! 웹 판·설치형은 `core/wasm` 껍데기로 WASM 에 올려 쓴다.

use std::fmt;

pub mod blocks;
pub mod bridge;
pub mod diff;
pub mod frontmatter;
pub mod layered;
pub mod merge3;
pub mod notes;
pub mod propyaml;
pub mod scrypt;
pub mod yaml;

mod jsstr;
mod unicode_tables;

#[cfg(feature = "aead")]
pub mod crypto;


// ---------- 글 경계 부호화 ----------
// Rust 의 글(&str)은 UTF-16 의 짝 없는 서로게이트(U+D800~DFFF 낱개)를 담지 못한다. JS 글은 담을 수 있어서 껍데기가 그냥 넘기면 U+FFFD 로 바뀌어
// 글이 조용히 달라지고 서로 다른 두 글이 같다고 판정된다(R0625 결함 찾기 I). 그래서 글을 주고받을 때 짝 없는 서로게이트를 둘로 쓰는 부호를 쓴다(껍데기 `web/js/core.js` 의 `wtfIn`·`wtfOut`):
//   짝 없는 서로게이트 하나(U+D800+k, k<0x800) → ESC, U+E000+k   ·   글자 U+FFFE 자체 → ESC ESC   ·   그 밖은 그대로
// 부호는 글자 단위로 이어 붙여지고 서로 겹치지 않으므로(ESC 는 늘 쌍의 앞) 같은 글만 같게 부호화되고, 줄바꿈·줄 비교·병합은 그대로 맞는다.
// 이 크레이트의 글 입출력은 모두 부호화된 글이다. JSON 병합만 부호를 알아서, `\ud83d` 이스케이프를 읽어 같은 부호로 담고 다시 `\ud83d` 로 쓴다.
pub(crate) const ESC: char = '\u{FFFE}';
pub(crate) const MARK_BASE: u32 = 0xE000;
pub(crate) const MARK_END: u32 = 0xE7FF;

/// 사용자에게 보일 수 있는 한국어 오류 글(옛 JS 판이 던지던 메시지와 같다)
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreError(pub String);

impl CoreError {
    pub fn new(msg: impl Into<String>) -> Self {
        CoreError(msg.into())
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CoreError {}
