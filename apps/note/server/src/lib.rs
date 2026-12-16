//! ErgoNote 동기화 서버(Rust 판) — `sync_server.py` 와 같은 계약(경로·상태 코드·머리글·본문·디스크 모양)을 지킨다.
//!
//! - `format`: 저장·응답 형식(파이썬 `json.dumps` 와 같은 출력, 값 검사, 해시·무작위)
//! - `store`: 암호문 저장소(`SyncStore`)
//! - `pairing`: 등록 코드·속도 제한
//! - `http`: 요청 머리 읽기·답 쓰기, `handler`: 경로별 처리
//! - `server`: 설정·바인딩·수락 루프

pub mod format;
pub mod handler;
pub mod http;
pub mod pairing;
pub mod server;
pub mod store;
