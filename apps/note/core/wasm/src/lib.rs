//! ergo-note-core 의 wasm-bindgen 얇은 껍데기. 논리는 모두 core 에 있고, 여기는 JS 값 ↔ Rust 값 바꿈만 한다.
//! JS 쪽 이름·내보내기 꼴은 `web/js/{scrypt,diff,merge3}.js` 가 옛 판 그대로 지킨다(이 파일의 함수는 그 안에서만 부른다).

#[cfg(target_arch = "wasm32")]
mod zeroing_alloc;

/// 방금 끝난 비밀 다루는 호출이 스택에 남긴 값을 덮는다(WASM 에서만 — 할당기가 못 지우는 칸)
fn wipe_stack() {
    #[cfg(target_arch = "wasm32")]
    zeroing_alloc::wipe_stack();
}

use ergo_note_core as core;
use wasm_bindgen::prelude::*;

fn err(e: core::CoreError) -> JsError {
    JsError::new(&e.0)
}

// ---------- scrypt ----------

#[wasm_bindgen]
pub fn sha256(data: &[u8]) -> Vec<u8> {
    let out = core::scrypt::sha256(data).to_vec();
    wipe_stack();
    out
}

#[wasm_bindgen]
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> Vec<u8> {
    let out = core::scrypt::hmac_sha256(key, data).to_vec();
    wipe_stack();
    out
}

/// 인자는 JS 숫자 그대로 받아 core 가 옛 판처럼 다룬다(32비트로 접히지 않고 범위 밖은 거절 — JS 쪽이 RangeError 로 바꾼다)
#[wasm_bindgen]
pub fn pbkdf2_sha256(password: &[u8], salt: &[u8], iterations: f64, dk_len: f64) -> Result<Vec<u8>, JsError> {
    let out = core::scrypt::pbkdf2_sha256_checked(password, salt, iterations, dk_len).map_err(err);
    wipe_stack();
    out
}

/// 인자는 JS 숫자 그대로 받아 core 가 옛 판과 같은 검사를 한다
#[wasm_bindgen]
pub fn scrypt(password: &[u8], salt: &[u8], n: f64, r: f64, p: f64, dk_len: f64) -> Result<Vec<u8>, JsError> {
    let out = core::scrypt::scrypt(password, salt, n, r, p, dk_len).map_err(err);
    wipe_stack();
    out
}

// ---------- diff ----------

/// 줄 목록 둘의 차이를 `[종류(0 같음·1 지움·2 더함), a 줄, b 줄]` 을 이어 붙인 배열로
#[wasm_bindgen]
pub fn diff_lines(a: Vec<String>, b: Vec<String>) -> Vec<i32> {
    let ar: Vec<&str> = a.iter().map(String::as_str).collect();
    let br: Vec<&str> = b.iter().map(String::as_str).collect();
    let mut out = Vec::new();
    for op in core::diff::diff_lines(&ar, &br) {
        out.extend_from_slice(&[op.kind as i32, op.a, op.b]);
    }
    out
}

// ---------- merge3 ----------

/// 합친 글, 겹침이면 undefined(JS 쪽에서 null 로 바꾼다)
#[wasm_bindgen]
pub fn merge3_lines(base: &str, mine: &str, theirs: &str, resolve: bool) -> Option<String> {
    core::merge3::merge3(base, mine, theirs, resolve)
}

/// 합친 글 · 겹침이면 null · JSON 이 아니면 undefined
#[wasm_bindgen]
pub fn merge_json(base: &str, mine: &str, theirs: &str, resolve: bool) -> JsValue {
    match core::merge3::merge_json(base, mine, theirs, resolve) {
        core::merge3::JsonMerge::Merged(s) => JsValue::from_str(&s),
        // 깊이 상한을 넘은 JSON 은 줄 병합으로 내려가면 깨진 JSON 을 저장하므로 충돌(null)로 보낸다
        core::merge3::JsonMerge::Conflict | core::merge3::JsonMerge::TooDeep => JsValue::NULL,
        core::merge3::JsonMerge::NotJson => JsValue::UNDEFINED,
    }
}

/// 합친 글, 겹침이면 undefined(JS 쪽에서 null 로 바꾼다)
#[wasm_bindgen]
pub fn merge_text(path: &str, base: &str, mine: &str, theirs: &str, resolve: bool) -> Option<String> {
    core::merge3::merge_text(path, base, mine, theirs, resolve)
}

// ---------- YAML·머리말·속성(글 → 글, 큰 값은 JSON 글) ----------
// 오류는 JSON 글을 메시지로 지닌 JsError — `web/js/db/yamlcore.js` 가 옛 판이 던지던 Error·YamlError·TypeError 로 되살린다

fn bridge_err(json: String) -> JsError {
    JsError::new(&json)
}

#[wasm_bindgen]
pub fn yaml_parse(source: &str) -> Result<String, JsError> {
    core::bridge::yaml_parse(source).map_err(bridge_err)
}

#[wasm_bindgen]
pub fn yaml_parse_scalar(raw: &str, line: Option<u32>, depth: u32) -> Result<String, JsError> {
    core::bridge::yaml_parse_scalar(raw, line.map(|l| l as usize), depth).map_err(bridge_err)
}

#[wasm_bindgen]
pub fn yaml_strip_comment(text: &str) -> String {
    core::bridge::yaml_strip_comment(text)
}

#[wasm_bindgen]
pub fn yaml_split_mapping(text: &str, flow: bool) -> Option<String> {
    core::bridge::yaml_split_mapping(text, flow)
}

#[wasm_bindgen]
pub fn yaml_assert_key(key: &str, line: Option<u32>) -> Result<(), JsError> {
    core::bridge::yaml_assert_key(key, line.map(|l| l as usize)).map_err(bridge_err)
}

#[wasm_bindgen]
pub fn yaml_core_string(s: &str) -> bool {
    core::yaml::core_string(s)
}

#[wasm_bindgen]
pub fn yaml_key_text(k: &str) -> String {
    core::yaml::key_text(k)
}

#[wasm_bindgen]
pub fn fm_read(head: &str, crlf: bool, lenient: bool) -> Result<String, JsError> {
    core::bridge::fm_read(head, crlf, lenient).map_err(bridge_err)
}

#[wasm_bindgen]
pub fn fm_update(text: &str, key: &str, value_json: &str) -> Result<String, JsError> {
    core::bridge::fm_update(text, key, value_json).map_err(bridge_err)
}

#[wasm_bindgen]
pub fn fm_rename(text: &str, from: &str, to: &str) -> Result<String, JsError> {
    core::bridge::fm_rename(text, from, to).map_err(bridge_err)
}

#[wasm_bindgen]
pub fn props_list(text: &str) -> String {
    core::bridge::props_list(text)
}

#[wasm_bindgen]
pub fn props_set(text: &str, key: &str, value_json: &str) -> Result<String, JsError> {
    core::bridge::props_set(text, key, value_json).map_err(bridge_err)
}

#[wasm_bindgen]
pub fn props_remove(text: &str, key: &str) -> Result<String, JsError> {
    core::bridge::props_remove(text, key).map_err(bridge_err)
}

#[wasm_bindgen]
pub fn props_move(text: &str, key: &str, target: &str, after: bool) -> Result<String, JsError> {
    core::bridge::props_move(text, key, target, after).map_err(bridge_err)
}

#[wasm_bindgen]
pub fn props_encode_scalar(value_json: &str, prev: &str, flow: bool) -> Result<String, JsError> {
    core::bridge::props_encode_scalar(value_json, prev, flow).map_err(bridge_err)
}

// ---------- 노트 글자 수(R0625 셋째 묶음) ----------
// 글은 UTF-16 코드 단위 배열(Uint16Array)로 받아 짝 없는 서로게이트도 JS 와 같이 센다. `fm_end` 앞(머리말)은 세지 않는다.

/// `[단어 수, 글자 수]`
#[wasm_bindgen]
pub fn note_word_count(text: &[u16], fm_end: f64) -> Vec<f64> {
    let (w, c) = core::notes::word_count(text, fm_end.max(0.0) as usize);
    vec![w as f64, c as f64]
}

// ---------- 도식 층 배치(R0625 넷째 묶음) ----------
// 수와 배열만 주고받는다(글 없음). 입력·출력 꼴은 core::layered::layered 설명, JS 쪽은 web/js/blocks/diagram-layout.js 의 layered 래퍼.

#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn diagram_layered(
    w: &[f64],
    h: &[f64],
    shape: &[u8],
    ea: &[i32],
    eb: &[i32],
    label: &[u8],
    dir: u8,
    label_w: f64,
    label_h: f64,
) -> Result<Vec<f64>, JsError> {
    core::layered::layered(w, h, shape, ea, eb, label, dir, label_w, label_h).map_err(err)
}

// ---------- 블록 나무(R0625 다섯째 묶음) ----------
// 노트 글(UTF-16 코드 단위) → 블록 기록 정수 배열. 칸 구성은 core::blocks, JS 쪽은 web/js/blocks/model.js 의 parseBlocks.

#[wasm_bindgen]
pub fn blocks_parse(text: &[u16]) -> Vec<i32> {
    core::blocks::parse_blocks(text)
}
