//! # pack-template — 빈 팩 틀
//!
//! 지어낸 제조사 `ACME` 의 계산 도구 하나(`acme_life`)로 팩 크레이트의 뼈대를 보인다. 복사해 쓰는 법은 packkit `SKILL.md` 5단계.
//! 같은 소스를 네이티브 rlib(시험)와 `wasm32-unknown-unknown` cdylib(팩 WASM) 둘로 쓴다. 의존은 `pycompat`·`pack-core` 뿐이다.
//!
//! 자료는 크레이트에 넣지 않는다. 호스트(패드)가 팩 안 `app/` 에서 [`DATA_GLOBS`] 를 펼쳐 파일마다 [`Pack::load_catalog`] 로 넘긴다.
//! 숫자는 모두 지어낸 것이다(`example/catalog/ACME/XG.json`).

#![deny(unsafe_code)]

#[cfg(all(target_arch = "wasm32", not(feature = "no-abi")))]
#[allow(unsafe_code)]
mod abi;
pub mod life;

use pack_core::bridge::{calc_result, error_result, not_ready, run_json};
use pycompat::json::{self, LoadOptions, Value};

pub use pack_core::ABI_VERSION;

/// 도구 id — `<maker 소문자>_<기능>` (PACK_RULES.md '이름').
pub const TOOLS: [&str; 1] = [life::TOOL];

/// 호스트가 넘길 자료(팩 안 `app/` 기준 글로브. `*` 는 마지막 조각 `*.확장자` 에만).
pub const DATA_GLOBS: [&str; 1] = ["catalog/ACME/*.json"];

/// 도구가 쓰는 카탈로그(시리즈 이름 = 파일 이름). 다 올라와야 계산한다.
const NEEDED: [&str; 1] = [life::SERIES];

/// 팩 인스턴스 한 개의 상태 — 읽어 둔 카탈로그.
#[derive(Default)]
pub struct Pack {
    cats: Vec<(String, Value)>,
}

impl Pack {
    /// 자료 파일 하나(이름 = `catalog/ACME/<시리즈>.json`). 같은 이름을 다시 받으면 바꿔 끼운다.
    pub fn load_catalog(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        let series = name
            .strip_prefix("catalog/ACME/")
            .and_then(|r| r.strip_suffix(".json"))
            .filter(|s| !s.contains('/'))
            .ok_or_else(|| format!("이 팩이 모르는 자료입니다: {name}"))?;
        let text = std::str::from_utf8(bytes).map_err(|e| format!("{name}: {e}"))?;
        let v = json::loads(text, LoadOptions::default()).map_err(|e| format!("{name}: {}", e.message))?;
        self.cats.retain(|(s, _)| s != series);
        self.cats.push((series.to_string(), v));
        Ok(())
    }

    /// 읽어 둔 카탈로그 하나.
    pub fn catalog(&self, series: &str) -> Option<&Value> {
        self.cats.iter().find(|(s, _)| s == series).map(|(_, v)| v)
    }

    pub fn ready(&self) -> bool {
        NEEDED.iter().all(|s| self.catalog(s).is_some())
    }

    /// 요청 한 번 — 글자 입력 → 글자 결과. 어떤 실패도 `{"ok": false, "error": …}` 로 답한다.
    pub fn call(&self, tool: &str, input_json: &str) -> String {
        if TOOLS.contains(&tool) && !self.ready() {
            return not_ready(tool);
        }
        run_json(tool, input_json, |inp| match tool {
            life::TOOL => calc_result(tool, life::calc(self, inp)),
            _ => error_result(tool, "unsupported", &format!("이 팩이 모르는 도구입니다: {tool:?}")),
        })
    }

    /// 팩 소개 JSON — ABI 버전·도구·필요한 자료.
    pub fn info() -> String {
        pack_core::Info { pack: "acme", tools: &TOOLS, catalog_files: &[], data_globs: &DATA_GLOBS }.json()
    }
}

impl pack_core::PackApi for Pack {
    fn info() -> String {
        Pack::info()
    }
    fn load_catalog(&mut self, name: &str, bytes: &[u8]) -> Result<(), String> {
        Pack::load_catalog(self, name, bytes)
    }
    fn call(&self, tool: &str, input_json: &str) -> String {
        Pack::call(self, tool, input_json)
    }
}
