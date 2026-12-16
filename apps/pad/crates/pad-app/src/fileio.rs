//! 파일 읽기·쓰기 함수(`readcsv`·`writecsv` …, W7-6 P5-IO2)의 호스트 쪽 + csv 를 표로 열기. pad-core 는 파일을 열지 않는다 —
//! 엔진이 식에서 뽑은 경로 목록(`Engine::file_requests`)을 여기서 읽어 해독해 넣고(`set_files`), 평가가 남긴 '쓸 것'(`pending_writes`)은
//! 쓰기 승인(`take_write_approval`, 한 번 쓰면 소비)을 통과한 경로에만 쓴다. 승인 한 번 = 쓰기 한 번: 끝난 쓰기의 지문을 엔진이 쥐어(`mark_written`) 같은 내용은 다시 쓰이지 않는다.
//! 승인은 쓸 내용의 지문에 묶이고(`approve_write` — 대상이 식이 쓰려는 파일과 같을 때만), 이미 있는 파일은 지금 내용이 우리가 마지막에 쓴 것과 같을 때만 덮는다.
//! 경로 규칙은 include 와 같은 함수다: 글자 검사 `check_rel`(`..`·절대·드라이브·UNC·장치 이름·대체 스트림 거절) + 한 번 연 핸들의 최종 경로가 문서 폴더 아래인지(`registry::open_as`).
//! 쓰기 대상은 아직 없을 수 있어 핸들을 못 연다 — 부모 폴더의 실제 경로가 문서 폴더(또는 그 아래)이고 대상이 링크가 아닌지 본다(`write_target`). 신뢰하지 않은 문서는 아무것도 읽거나 쓰지 않는다.
//! 한계: 읽기는 `Docs` 잠금을 쥔 채 한다(파일 상한 32 MiB, include 처럼 잠금 밖 단계로 나누지 않았다). 한 번에 읽는 파일은 `MAX_FILES` 개까지.
use crate::{Docs, fresh_id, lex_key, not_open, real_path, registry::{below, canon, open_as, read_bytes, read_bytes_upto}};
use pad_core::{
    EditOp, Region, RegionBody,
    regions::table::Spec,
    files::{FileKey, FileKind, FileRequest, FileValue, LoadedFile, MAX_FILES, MAX_FILE_BYTES, MAX_PY_BYTES, MAX_WASM_BYTES, PendingWrite, fingerprint},
};
use pad_file::{csvio, export, xlsx};
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

/// 읽기 함수가 받는 확장자(소문자). 쓰기는 `write_exts`.
fn read_exts(kind: FileKind) -> &'static [&'static str] {
    match kind {
        FileKind::Csv => &["csv", "txt"],
        FileKind::Text => &["txt", "csv", "md"],
        FileKind::Json => &["json"],
        FileKind::Wav => &["wav"],
        FileKind::Table => &["csv"],
        FileKind::Wasm => &["wasm"],
        FileKind::Py => &["py"],
    }
}

fn write_exts(kind: FileKind) -> &'static [&'static str] {
    match kind {
        FileKind::Csv => &["csv"],
        FileKind::Text => &["txt"],
        FileKind::Json | FileKind::Wav | FileKind::Table | FileKind::Wasm | FileKind::Py => &[],
    }
}

fn failed(message: impl Into<String>) -> LoadedFile {
    let message = message.into();
    LoadedFile { fingerprint: fingerprint(message.as_bytes()), value: Err(message) }
}

/// `dir`(문서 폴더, 표는 라이브러리 폴더) 아래 `key.path` 를 한 번만 열어 읽고 해독한다. 어떤 실패도 그 파일의 오류 값이다(문서는 그대로 열려 있다).
/// 표의 `key.path` 는 확장자 없는 표 이름이라 `.csv` 를 호스트가 붙인다(글자 검사는 붙인 경로에 한다).
fn read_file(dir: &Path, key: &FileKey) -> LoadedFile {
    let rel = if key.kind == FileKind::Table { format!("{}.csv", key.path) } else { key.path.clone() };
    let bytes = canon(dir).and_then(|root| {
        let o = open_as(&root, &root, &rel, read_exts(key.kind), "파일")?;
        // `.wasm` 은 1 MiB 상한을 읽기 전에 크기로 보고 읽을 때도 거기서 끊는다(32 MiB 를 다 읽고 거절하지 않게, 검토 pad-uf2-1 ③).
        if key.kind == FileKind::Wasm { read_bytes_upto(&o, MAX_WASM_BYTES as u64) } else { read_bytes(&o) }
    });
    let bytes = match bytes {
        Ok(b) => b,
        Err(e) => return failed(e),
    };
    if key.kind == FileKind::Py && bytes.len() > MAX_PY_BYTES {
        return failed(format!("Python 파일은 {MAX_PY_BYTES}바이트까지입니다"));
    }
    let value = match key.kind {
        FileKind::Wasm => Ok(FileValue::Bytes(bytes.clone())),
        FileKind::Csv => csvio::parse_matrix(&bytes),
        FileKind::Text => csvio::parse_text(&bytes),
        FileKind::Json => csvio::parse_json(&bytes),
        FileKind::Wav => csvio::parse_wav(&bytes),
        FileKind::Py => csvio::parse_text(&bytes),
        FileKind::Table => csvio::table_of(&bytes).map(FileValue::Table),
    };
    LoadedFile { value, fingerprint: fingerprint(&bytes) }
}

/// 쓰기 대상의 실제 경로. 글자 규칙은 읽기와 같고(`check_rel`), 부모 폴더가 문서 폴더(또는 그 아래)에 실제로 있어야 하며 대상이 링크·정션이면 거절한다.
/// `.odpad`·저널·백업은 확장자 목록(csv·txt)에 없어 거절된다.
fn write_target(dir: &Path, key: &FileKey) -> Result<PathBuf, String> {
    write_path(dir, &key.path, write_exts(key.kind))
}

/// 내보내기 대상이 이미 있고 `overwrite` 가 거짓일 때 오류 글의 고정 앞머리 — `web/xlsxview.js` 의 `EXISTS_PREFIX` 와 같아야 한다(오류 글 속 낱말을 찾지 않는다).
pub const EXISTS_PREFIX: &str = "파일이 이미 있습니다: ";

/// [`write_target`] 의 검사를 경로·확장자 목록으로 다시 쓴다 — xlsx 내보내기도 같은 쓰기 범위(문서 폴더 아래, 링크 아님)를 지킨다.
fn write_path(dir: &Path, rel: &str, exts: &[&str]) -> Result<PathBuf, String> {
    pad_core::regions::include::check_rel(rel, exts, "파일")?;
    let root = canon(dir)?;
    let target = root.join(rel);
    let parent = canon(target.parent().ok_or("부모 폴더를 알 수 없습니다")?)?;
    if parent != root && !below(&parent, &root) {
        return Err(format!("파일 경로 '{}' 가 문서 폴더 밖을 가리킵니다", rel));
    }
    let name = target.file_name().ok_or("파일 이름이 없습니다")?;
    let real = parent.join(name);
    match fs::symlink_metadata(&real) {
        Ok(meta) if !meta.is_file() || meta.file_type().is_symlink() => return Err(format!("'{}' 는 일반 파일이 아닙니다(링크·폴더는 쓰지 않습니다)", rel)),
        Ok(_) if !canon(&real).is_ok_and(|r| below(&r, &root)) => return Err(format!("파일 경로 '{}' 가 문서 폴더 밖을 가리킵니다", rel)),
        _ => {}
    }
    Ok(real)
}

/// 대상의 지금 내용 지문(없거나 못 읽거나 32 MiB 를 넘으면 None — shortcut: 큰 파일의 바깥 변경은 못 본다, xlsx 내보내기 대상은 작다).
fn snapshot(path: &Path) -> Option<u64> {
    fs::metadata(path).ok().filter(|m| m.len() <= MAX_FILE_BYTES as u64)?;
    fs::read(path).ok().map(|b| fingerprint(&b))
}

/// `path` 의 지금 내용이 지문 `fingerprint` 의 것인가(32 MiB 를 넘는 파일은 우리가 쓴 것이 아니다).
fn is_content(path: &Path, expected: u64) -> bool {
    fs::metadata(path).is_ok_and(|m| m.len() <= MAX_FILE_BYTES as u64) && fs::read(path).is_ok_and(|b| fingerprint(&b) == expected)
}

fn bytes_of(data: &FileValue) -> Result<Vec<u8>, String> {
    let bytes = match data {
        FileValue::Matrix { rows, cols, data } => csvio::write_matrix(*rows, *cols, data)?,
        FileValue::Text(s) => s.clone().into_bytes(),
        _ => return Err("이 갈래는 쓰지 않습니다".into()),
    };
    if bytes.len() > MAX_FILE_BYTES {
        return Err(format!("쓸 내용이 너무 큽니다({MAX_FILE_BYTES}바이트까지)"));
    }
    Ok(bytes)
}

impl Docs {
    /// 파일 함수 새로고침: 식이 가리키는 파일을 다시 읽어 엔진에 넣고(내용이 바뀐 영역만 다시 계산), 쓰기 승인을 받은 '쓸 것'을 한 번씩 쓴다.
    /// 응답: `{status, reads, writes: [{path, status: written|approval_needed|error, message}], updates: [갱신…]}`. 신뢰하지 않은 문서는 `{status: "untrusted"}` 로 아무것도 하지 않는다.
    pub fn files_sync(&mut self, id: &str) -> Result<Json, String> {
        if !self.is_trusted(id)? {
            return Ok(json!({ "status": "untrusted", "message": "신뢰하지 않은 문서의 파일 함수는 실행하지 않습니다" }));
        }
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        let dir = open.path.as_deref().and_then(Path::parent).map(Path::to_path_buf);
        let reads: Vec<FileKey> = open.engine.file_requests().into_iter().filter_map(|r| if let FileRequest::Read(k) = r { Some(k) } else { None }).collect();
        let loaded: BTreeMap<FileKey, LoadedFile> = reads
            .iter()
            .enumerate()
            .map(|(n, key)| {
                let file = match (&dir, &self.library_dir) {
                    _ if n >= MAX_FILES => failed(format!("한 문서에서 읽는 파일은 {MAX_FILES}개까지입니다")),
                    // 표는 문서 폴더가 아니라 라이브러리 폴더에서만 읽는다 — 저장 안 한 문서에서도 읽힌다.
                    (_, None) if key.kind == FileKind::Table => failed("라이브러리 폴더가 설정되지 않았습니다"),
                    (_, Some(lib)) if key.kind == FileKind::Table => read_file(lib, key),
                    (None, _) => failed("파일을 읽으려면 먼저 문서를 저장해야 합니다(문서 폴더 기준)"),
                    (Some(d), _) => read_file(d, key),
                };
                (key.clone(), file)
            })
            .collect();
        let mut updates = vec![self.calc_run(id, move |engine, env, units| {
            if engine.set_files(loaded) {
                engine.calculate_now(env, units);
            }
        })?];
        let pending = self.open.get(id).ok_or_else(|| not_open(id))?.engine.pending_writes();
        let mut writes = Vec::new();
        for p in &pending {
            writes.push(self.write_one(id, dir.as_deref(), p));
        }
        if writes.iter().any(|w| w["status"] == "written") {
            updates.push(self.calc_run(id, |engine, env, units| {
                engine.calculate_now(env, units);
            })?);
        }
        Ok(json!({ "status": "ok", "reads": reads.len(), "writes": writes, "updates": updates }))
    }

    /// '쓸 것' 하나: 경로 검사 → 기존 파일 확인 → 쓰기 승인 소비 → 원자적 쓰기 → 엔진에 알림. 승인이 없으면 파일을 만들지 않는다.
    /// 이미 있는 파일은 **지금 내용이 우리가 마지막에 쓴 것과 같을 때만** 덮는다(이름이 아니라 내용 지문으로 가린다 — 다른 폴더의 같은 이름·밖에서 바뀐 파일·경로 별칭을 모두 막는다).
    /// 거절은 승인을 쓰기 전에 하므로 승인은 남는다. 승인은 쓸 내용의 지문에 묶여 있어 승인한 뒤 내용이 바뀌면 쓰지 않는다.
    fn write_one(&mut self, id: &str, dir: Option<&Path>, p: &PendingWrite) -> Json {
        let path = &p.key.path;
        let report = |status: &str, message: &str| json!({ "path": path, "region": p.region, "status": status, "message": message });
        let Some(dir) = dir else { return report("error", "파일을 쓰려면 먼저 문서를 저장해야 합니다") };
        let (target, bytes) = match write_target(dir, &p.key).and_then(|t| Ok((t, bytes_of(&p.data)?))) {
            Ok(x) => x,
            Err(e) => return report("error", &e),
        };
        let exists = target.exists();
        if exists {
            // shortcut: 확인과 쓰기 사이에 다른 프로그램이 바꾸는 틈은 남는다(파일 잠금 없이는 못 막음), 잠금이 필요해지면 고친다.
            let ours = self.open.get(id).and_then(|o| o.engine.written_fingerprint(path));
            if !ours.is_some_and(|fp| is_content(&target, fp)) {
                return report("error", "이미 있는 파일입니다 — 덮어쓰지 않습니다. 새 파일 이름을 쓰세요");
            }
        }
        let Some(text) = target.to_str() else { return report("error", "경로를 글로 바꿀 수 없습니다") };
        if let Err(e) = self.take_write_approval(id, text, p.digest) {
            return report("approval_needed", &e);
        }
        if let Err(e) = xlsx::save(&target, &bytes, exists) {
            return report("error", &e);
        }
        if let Some(open) = self.open.get_mut(id) {
            open.engine.mark_written(path, p.digest, fingerprint(&bytes));
        }
        report("written", "")
    }

    /// 이 문서의 상대 경로 `rel` 쓰기가 실제로 쓸 대상 경로와 쓸 내용의 지문(승인 대화상자의 기본 위치·이름과 승인 확인용). 지금 쓸 것이 없으면 오류.
    pub fn write_target_of(&self, id: &str, rel: &str) -> Result<(PathBuf, u64), String> {
        let (p, target) = self.pending_target(id, rel)?;
        Ok((target, p.digest))
    }

    /// 파일 쓰기 승인 진입점: 고른 경로 `picked` 가 이 문서의 `rel` 쓰기 대상과 같을 때만 그 쓸 내용(지문)에 묶어 승인을 넣는다. 취소(None)는 None.
    /// 다른 파일을 고르면 오류. 돌려주는 글은 고른 경로 표시 경로.
    pub fn approve_write(&mut self, id: &str, rel: &str, picked: Option<PathBuf>) -> Result<Option<String>, String> {
        let (p, target) = self.pending_target(id, rel)?;
        let Some(picked) = picked else { return Ok(None) };
        if lex_key(&real_path(&picked)) != lex_key(&real_path(&target)) {
            return Err(format!("식이 쓰려는 파일과 다릅니다: {}", target.display()));
        }
        self.approve_code_write(id, Some(picked), write_exts(p.key.kind), p.digest)
    }

    fn pending_target(&self, id: &str, rel: &str) -> Result<(PendingWrite, PathBuf), String> {
        self.require_trusted(id)?;
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        let dir = open.path.as_deref().and_then(Path::parent).ok_or("파일을 쓰려면 먼저 문서를 저장해야 합니다")?;
        let p = open.engine.pending_writes().into_iter().find(|p| p.key.path == rel).ok_or_else(|| format!("'{rel}' 에 쓸 내용이 없습니다(식이 이 경로를 쓰지 않거나 이미 썼습니다)"))?;
        let target = write_target(dir, &p.key)?;
        Ok((p, target))
    }

    /// csv 를 표로 열기: 문서 폴더 아래 csv 를 같은 경로 검사로 읽어 새 표 영역 하나를 넣는 편집(`InsertRegion`, 되돌리기 한 번)을 적용한다.
    /// 규칙은 `xlsx::to_table` 하나(1행 이름, 2행이 모두 글이면 단위 줄). `after`(고른 영역)가 있으면 그 아래, 없으면 문서 맨 뒤에 넣는다(R0716, 모든 넣기 공통). 사용자가 부르는 명령이라 문서 신뢰는 요구하지 않는다(코드를 돌리지 않는다).
    pub fn csv_to_table(&mut self, id: &str, rel: &str, after: Option<&str>) -> Result<Json, String> {
        self.csv_to_table_at(id, rel, after, None)
    }

    /// `csv_to_table` 인데 `card` 를 주면 판(`.odboard`)에는 그 자리에 표 카드로 넣는다(영역과 카드가 한 묶음 — 되돌리기 한 번, 보드 설계서 15.3). 판이 아니면 `card` 는 무시한다.
    pub fn csv_to_table_at(&mut self, id: &str, rel: &str, after: Option<&str>, card: Option<(i64, i64)>) -> Result<Json, String> {
        let root = canon(&self.doc_dir(id, "csv 를 열려면")?)?;
        let spec = csvio::table_of(&read_bytes(&open_as(&root, &root, &under(&root, rel), &["csv", "txt"], "csv")?)?)?;
        self.insert_table(id, spec, after, card)
    }

    /// xlsx 한 시트를 표로 열기(P6b): `csv_to_table` 과 같은 경로 검사·같은 편집(`InsertRegion`, 되돌리기 한 번). `sheet` 가 없으면 첫 시트, 이름이 있으면 그 시트(없으면 오류).
    /// 수식 칸은 파일에 저장된 캐시값이 들어가고 응답의 `notice` 에 그 수를 알린다(문구 `[AI 제안]`). 크기 상한은 읽기 상한(`registry::MAX_BYTES`)과 `xlsx::MAX_INPUT_BYTES`(32 MiB) 가 맡는다.
    pub fn xlsx_to_table(&mut self, id: &str, rel: &str, sheet: Option<&str>, after: Option<&str>) -> Result<Json, String> {
        self.xlsx_to_table_at(id, rel, sheet, after, None)
    }

    /// `xlsx_to_table` 인데 `card` 를 주면 판에는 표 카드로 넣는다(`csv_to_table_at` 과 같다).
    pub fn xlsx_to_table_at(&mut self, id: &str, rel: &str, sheet: Option<&str>, after: Option<&str>, card: Option<(i64, i64)>) -> Result<Json, String> {
        let root = canon(&self.doc_dir(id, "xlsx 를 열려면")?)?;
        let book = xlsx::read(&read_bytes(&open_as(&root, &root, &under(&root, rel), &["xlsx"], "xlsx")?)?)?;
        let found = match sheet {
            Some(name) => book.sheets.iter().find(|s| s.name == name).ok_or_else(|| format!("시트 '{name}' 가 없습니다"))?,
            None => book.sheets.first().ok_or("시트가 없는 xlsx 입니다")?,
        };
        let notice = import_notice(sheet.is_none(), book.sheets.len(), &found.name, found.uncertain_count());
        let mut update = self.insert_table(id, xlsx::to_table(found)?, after, card)?;
        if let Some(text) = notice {
            update["notice"] = json!(text);
        }
        Ok(update)
    }

    /// 표 영역 하나를 xlsx 로 내보내기(P6b): 문서 폴더 아래 `rel`(.xlsx)에 `xlsx::write_table` → `save` 로 쓴다. 파일이 이미 있으면 `overwrite` 가 참일 때만 덮는다(거절은 파일을 건드리지 않는다).
    /// 칸 값은 `=` 식 칸만 계산 결과(열 단위로 나타낸 수·글·참거짓·오류 글), 나머지는 입력 글(`values_of_text`) — 왕복(`xlsx_to_table`)에서 같은 입력이 된다. 문서를 바꾸지 않는다.
    pub fn table_to_xlsx(&mut self, id: &str, region: &str, rel: &str, overwrite: bool) -> Result<Json, String> {
        self.export_table(id, region, rel, overwrite, "xlsx", |spec, cols| xlsx::write_table(spec, &xlsx::shown_values(spec, cols)))
    }

    /// 표 영역 하나를 csv 로 내보내기(W7-8 잇기): `table_to_xlsx` 와 같은 경로 검사·덮어쓰기 규칙·바깥 변경 확인. 글은 `export::table_csv`(1행 이름, 단위가 있으면 2행 단위)다.
    /// `=` 식 칸은 계산 결과(글 결과는 `"ab"` 글 상수), 나머지 칸은 입력한 글 그대로라 `csv_to_table` 로 수 칸·글 칸은 같은 값으로 되읽힌다(식 칸은 값이 된다; 참거짓·오류 결과 칸과, 단위 없는 표의 첫 행이 모두 글인 경우는 아니다).
    /// 계산하지 않은 식 칸(계산을 끈 구역)이 있으면 거절한다. 문서를 바꾸지 않는다.
    pub fn table_to_csv(&mut self, id: &str, region: &str, rel: &str, overwrite: bool) -> Result<Json, String> {
        self.export_table(id, region, rel, overwrite, "csv", export::table_csv_shown)
    }

    /// 표 내보내기 공통: 대상 경로 검사 → 칸 값(식 칸은 계산 결과) → `make` 가 만든 바이트를 `ext` 파일로 안전하게 쓴다.
    fn export_table(&mut self, id: &str, region: &str, rel: &str, overwrite: bool, ext: &str, make: impl Fn(&Spec, Option<&[pad_core::Evaluation]>) -> Result<Vec<u8>, String>) -> Result<Json, String> {
        let dir = self.doc_dir(id, &format!("{ext} 를 내보내려면"))?;
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        if open.engine.stale() {
            return Err("계산하지 않은 편집이 있습니다 — 먼저 계산(F9)한 뒤 내보내세요".into()); // [AI 제안] 문구
        }
        let rel = &under(&canon(&dir)?, rel);
        let target = write_path(&dir, rel, &[ext])?;
        let first = snapshot(&target);
        let mut spec = None;
        crate::each_region(&open.engine.document().sections, &mut |_, r| {
            if let (true, RegionBody::Table(s)) = (r.id == region, &r.body) {
                spec = Some(s.clone());
            }
        });
        let spec = spec.ok_or_else(|| format!("표 영역 {region} 이 없습니다"))?;
        let bytes = make(&spec, open.engine.results().regions.get(region).and_then(|e| e.cells.as_deref()))?;
        let replaced = target.exists();
        // `overwrite=false` 의 거절은 미리 보지 않고 `save` 의 거절을 바꿔 적는다 — 확인과 쓰기 사이에 생긴 파일도 같은 오류가 된다.
        // 덮어쓸 때는 교체 직전에 대상이 처음 본 내용 그대로인지 다시 본다 — 그 사이 다른 프로그램이 저장했으면 덮지 않는다. `overwrite=false` 는 `save` 가 잡은 자리가 지킨다.
        let changed = std::cell::Cell::new(false);
        let guard = || {
            crate::hook("xlsx_commit", &target);
            if overwrite && snapshot(&target) != first {
                changed.set(true);
                return Err(std::io::Error::other("바깥 변경"));
            }
            Ok(())
        };
        xlsx::save_guarded(&target, &bytes, overwrite, &guard).map_err(|e| {
            if changed.get() {
                format!("저장하는 사이 다른 프로그램이 '{rel}' 을 바꿔 덮어쓰지 않았습니다 — 다시 내보내세요") // [AI 제안] 문구
            } else if !overwrite && target.exists() {
                format!("{EXISTS_PREFIX}'{rel}'")
            } else {
                e
            }
        })?;
        Ok(json!({ "path": rel, "rows": spec.cells.len(), "columns": spec.columns.len(), "replaced": replaced }))
    }

    /// 저장된 문서의 폴더(문서 폴더). 저장 안 한 문서는 `what` 으로 시작하는 오류.
    pub(crate) fn doc_dir(&self, id: &str, what: &str) -> Result<PathBuf, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        open.path.as_deref().and_then(Path::parent).map(Path::to_path_buf).ok_or_else(|| format!("{what} 먼저 문서를 저장해야 합니다(문서 폴더 기준)"))
    }

    /// 표 명세 하나를 새 표 영역으로 넣는 편집 한 건. 자리는 모든 넣기와 같다(`insertion_point`, R0716): `chosen`(고른 영역)이 있으면 그 아래, 없거나 문서에 없으면 문서 맨 뒤.
    /// 판이면 `card`(판 점)에 표 카드로 — 카드가 없는 자리 지정이 오면 영역만 들어가 '카드 밖 영역'이 되므로 판에서는 늘 카드를 만든다(없으면 맨 아래 카드 밑).
    fn insert_table(&mut self, id: &str, spec: pad_core::regions::table::Spec, chosen: Option<&str>, card: Option<(i64, i64)>) -> Result<Json, String> {
        let open = self.open.get(id).ok_or_else(|| not_open(id))?;
        let doc = open.engine.document();
        let (section, after) = pad_file::opjson::insertion_point(doc, chosen).map_err(|e| e.msg)?;
        let new_id = fresh_id(doc);
        let region = Region { id: new_id.clone(), body: RegionBody::Table(spec), ..Default::default() };
        let op = if doc.board.is_empty() {
            EditOp::InsertRegion { section, after, region }
        } else {
            let at = card.unwrap_or_else(|| pad_file::opjson::free_card_spot(doc));
            pad_file::opjson::card_with_region(doc, "table", at, TABLE_CARD_SIZE, section, after, region).map_err(|e| e.msg)?
        };
        self.apply_edit(id, op, Some(new_id))
    }
}

/// 대화상자가 돌려준 절대 경로가 문서 폴더 `root`(정규화된) 아래면 폴더 기준 상대 경로로 바꾼다(`/` 구분). 아니면 그대로 — 뒤따르는 경로 검사(`check_rel`)가 절대·폴더 밖을 거절한다.
/// xlsx 가져오기 알림(문구 `[AI 제안]`): 시트를 고르지 않았는데 여럿이면 첫 시트만 왔다고 알리고(말없이 빠지는 자료가 없게), 수식 칸이 있으면 그 수를 알린다.
fn import_notice(first_by_default: bool, sheets: usize, name: &str, formulas: usize) -> Option<String> {
    let mut parts = Vec::new();
    if first_by_default && sheets > 1 {
        parts.push(format!("시트 {sheets}개 중 첫 시트 '{name}' 만 가져옴"));
    }
    if formulas > 0 {
        parts.push(format!("수식 칸 {formulas}개는 값으로 가져옴"));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// 표 카드 기본 크기(너비, 높이) — 웹 `board_model.DEFAULT_SIZE.table` 과 같다.
const TABLE_CARD_SIZE: (i64, i64) = (380, 240);

fn under(root: &Path, p: &str) -> String {
    let path = Path::new(p);
    if !path.is_absolute() {
        return p.to_owned();
    }
    // 부모 폴더만 풀고 파일 이름은 그대로 붙인다 — 이름이 링크여도 상대 경로 입력처럼 뒤따르는 링크 검사가 거절한다.
    let resolved = path.parent().zip(path.file_name()).map(|(dir, name)| real_path(dir).join(name));
    resolved.as_deref().and_then(|r| r.strip_prefix(root).ok()).and_then(Path::to_str).map_or_else(|| p.to_owned(), |r| r.replace('\\', "/"))
}

#[cfg(test)]
mod tests {
    use super::import_notice;

    #[test]
    fn edge_import_notice_names_the_sheet_only_when_others_are_left_out() {
        assert_eq!(import_notice(true, 1, "가", 0), None);
        assert_eq!(import_notice(false, 3, "나", 0), None);
        assert_eq!(import_notice(true, 3, "가", 0).as_deref(), Some("시트 3개 중 첫 시트 '가' 만 가져옴"));
        assert_eq!(import_notice(true, 1, "가", 2).as_deref(), Some("수식 칸 2개는 값으로 가져옴"));
        assert_eq!(import_notice(true, 2, "가", 1).as_deref(), Some("시트 2개 중 첫 시트 '가' 만 가져옴 · 수식 칸 1개는 값으로 가져옴"));
    }
}
