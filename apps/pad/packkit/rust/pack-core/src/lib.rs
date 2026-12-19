//! # pack-core — 팩 공용 틀
//!
//! 팩 크레이트(`pack-<이름>`)가 같은 모양으로 갖는 것을 한 곳에 둔다. 도구 계산은 들어 있지 않다.
//!
//! | 모듈 | 내용 | 파이썬 |
//! |---|---|---|
//! | [`util`] | 예외 꼴(`E`·`Fail`)·`{:g}` 서식·`strip`·`**` | 계산 코드가 쓰는 말씨 |
//! | [`bridge`] | 오류 결과 꼴·`run_json` 뼈대·카탈로그 전 호출 | 파이썬 원본의 `run_json`·`error_result` |
//! | [`abi`] | WASM ABI v1 껍데기(`export_pack!`) — `unsafe` 는 여기뿐 | – |
//! | [`pyval`] | JSON 값의 파이썬 `repr`·`str`·참거짓·크기 비교 | `f"{v!r}"`·`bool(v)`·`<=` |
//!
//! 팩은 [`PackApi`] 를 구현하고 `export_pack!` 로 내보낸다. 호스트가 읽을 자료는 [`info`]([`Info`])가 알린다.

#![deny(unsafe_code)]

#[allow(unsafe_code)]
pub mod abi;
pub mod bridge;
pub mod pyval;
pub mod util;

/// ABI 버전 — 내보내기 이름·인자·반환 꼴이 바뀌면 올린다.
pub const ABI_VERSION: u32 = 1;

/// 팩 한 개가 지키는 약속. 상태는 인스턴스 안에 있다.
pub trait PackApi: Default {
    /// 소개 JSON(`pack_info`) — [`Info::json`] 으로 만든다.
    fn info() -> String;
    /// 자료 파일 하나를 올린다. `name` 은 호스트가 정한 이름(소개의 `catalog_files` 이름 또는 `data_globs` 로 찾은 저장소 상대 경로).
    fn load_catalog(&mut self, name: &str, bytes: &[u8]) -> Result<(), String>;
    /// 요청 한 번 — `bridge.run_json(tool, input_json)` 과 같은 글자 입출력.
    fn call(&self, tool: &str, input_json: &str) -> String;
}

/// 팩 소개 — 호스트가 어떤 자료를 읽어 넘길지 안다.
pub struct Info<'a> {
    pub pack: &'a str,
    pub tools: &'a [&'a str],
    /// 자료 폴더 안의 파일 이름(확장자 없음, `<이름>.json`). 호스트가 `--catalog` 폴더에서 읽는다.
    pub catalog_files: &'a [&'a str],
    /// 저장소 상대 글로브(`폴더/*.확장자`). 호스트가 `--catalog`(자료 뿌리) 아래에서 펼쳐 이름순으로 넘긴다.
    pub data_globs: &'a [&'a str],
}

impl Info<'_> {
    pub fn json(&self) -> String {
        let q = |items: &[&str]| items.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(", ");
        let mut s = format!(
            "{{\"abi\": {ABI_VERSION}, \"pack\": \"{}\", \"tools\": [{}], \"catalog_files\": [{}]",
            self.pack,
            q(self.tools),
            q(self.catalog_files)
        );
        if !self.data_globs.is_empty() {
            s.push_str(&format!(", \"data_globs\": [{}]", q(self.data_globs)));
        }
        s.push('}');
        s
    }
}
