//! 그림 영역 명령: 고른 그림 파일 → 문서 옆 `<이름>.assets/<sha256>` 자산(`pad_file::assets` 의 길 그대로) → 화면이 그림 영역 op 를 보낸다.
//! 경로는 열기 대화상자(`dialog_pick`, 그림 확장자)가 고른 것만 한 번 받는다. 이름 없는(저장 전) 문서는 자산 폴더를 둘 곳이 없어 거절한다.
//! 자산은 형식(PNG·JPEG·GIF·WebP 첫 바이트)·한 장 크기 상한(`MAX_PRINT_IMAGE`)을 지킨 것만 받고, 링크·특수 파일은 `assets` 가 거절한다.
use crate::{Docs, MAX_PRINT_IMAGE, Resolved, doc_name_ok, lex_key, not_open};
use pad_file::assets;
use serde_json::{Value as Json, json};
use std::{fs, path::{Path, PathBuf}};

/// 대화상자 확장자 묶음(화면 `image.js` 호스트가 `dialog_pick` 에 준다).
const EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp"];

const NEED_SAVE: &str = "저장하지 않은 문서입니다 — 그림은 문서 옆 .assets 폴더에 들어가므로 먼저 문서를 저장하세요";

impl Docs {
    fn image_doc(&self, id: &str) -> Result<PathBuf, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        open.path.clone().ok_or_else(|| NEED_SAVE.to_owned())
    }

    /// 대화상자가 고른 그림 파일을 읽는다(승인 한 번 소모). 형식·크기를 확인한 바이트만 돌려준다.
    fn image_pick_bytes(&mut self, path: Resolved) -> Result<Vec<u8>, String> {
        if !path.real.is_absolute() || !EXTS.iter().any(|e| doc_name_ok(Path::new(&path.text), e)) {
            return Err(format!("{}: 절대 경로의 그림 파일(png·jpg·gif·webp)이 아닙니다", path.text));
        }
        if !self.open_ok.remove(&lex_key(&path.real)) {
            return Err(format!("{}: 열기 대화상자에서 고른 경로가 아니라 거절했습니다", path.text));
        }
        let meta = fs::symlink_metadata(&path.real).map_err(|e| format!("{}: {e}", path.text))?;
        if !meta.file_type().is_file() {
            return Err(format!("{}: 일반 그림 파일이 아닙니다", path.text));
        }
        if meta.len() > MAX_PRINT_IMAGE as u64 {
            return Err(format!("그림이 {} MiB 를 넘습니다 — 저장 최대 너비·높이를 적어 줄여 넣으세요", MAX_PRINT_IMAGE >> 20));
        }
        let bytes = fs::read(&path.real).map_err(|e| format!("{}: {e}", path.text))?;
        checked(bytes)
    }

    /// 고른 그림을 그대로 문서 자산으로 넣는다. 응답 `{asset_id}`.
    pub fn image_import(&mut self, id: &str, path: impl Into<Resolved>) -> Result<Json, String> {
        let odpad = self.image_doc(id)?;
        let bytes = self.image_pick_bytes(path.into())?;
        Ok(json!({ "asset_id": assets::put(&odpad, &bytes).map_err(|e| e.to_string())? }))
    }

    /// 고른 그림의 바이트(화면이 축소해 `image_put` 으로 넣을 때). 문서는 바뀌지 않는다.
    pub fn image_read(&mut self, id: &str, path: impl Into<Resolved>) -> Result<Vec<u8>, String> {
        self.image_doc(id)?;
        self.image_pick_bytes(path.into())
    }

    /// 화면이 축소해 보낸 그림 바이트를 문서 자산으로 넣는다. 응답 `{asset_id}`.
    pub fn image_put(&mut self, id: &str, bytes: Vec<u8>) -> Result<Json, String> {
        let odpad = self.image_doc(id)?;
        let bytes = checked(bytes)?;
        Ok(json!({ "asset_id": assets::put(&odpad, &bytes).map_err(|e| e.to_string())? }))
    }

    /// 문서 자산 한 장의 바이트(해시·형식·상한 확인). 문서 밖 경로는 읽지 않는다.
    pub fn image_load(&self, id: &str, asset: &str) -> Result<Vec<u8>, String> {
        let odpad = self.image_doc(id)?;
        let bytes = assets::read_max(&odpad, asset, MAX_PRINT_IMAGE as u64).map_err(|e| e.to_string())?;
        checked(bytes)
    }
}

fn checked(bytes: Vec<u8>) -> Result<Vec<u8>, String> {
    if bytes.len() > MAX_PRINT_IMAGE {
        return Err(format!("그림이 {} MiB 를 넘습니다", MAX_PRINT_IMAGE >> 20));
    }
    assets::mime(&bytes).ok_or("지원하지 않는 그림 형식입니다(PNG·JPEG·GIF·WebP 만)")?;
    Ok(bytes)
}
