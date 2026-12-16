//! 내 선정기(W7-12 P2-L5a): 사용자가 만든 선정기 정의(`.mdsel`, 코드 없는 JSON)를 앱 폴더에 들이고·내보내고·원본 PDF 를 붙이고, 설치한 `MYSEL` 팩의 `mysel` 도구로 검사·계산한다(팩이 없으면 목록·내보내기만 된다).
//! 저장 배치·묶음(`.mdpack`) 규칙의 원본은 셀렉터 `mdesign/selector/store.py`(PDF 첨부 205-348, 내보내기 349-380, 가져오기 393-500)이고 여기서 그대로 옮겼다.
//! 폴더: `<dir>/<id>.mdsel`, 첨부 `<dir>/<id>/pdf/<이름>.pdf`, 밀려난 것 `<dir>/replaced/<id>_<번호>.mdsel`·`<dir>/<id>/pdf_replaced/<번호>_<이름>`. **아무것도 지우지 않는다**(임시 파일 이름 바꾸기만).
//! 정의는 코드가 아니다(엔진 식 평가기는 허용 목록 방식) — 신뢰 승인 없이 계산한다. 문서 상태(`Docs`)를 쥐지 않고, 엔진 호출은 문서 잠금 밖에서 한다.
use crate::{Docs, Resolved, doc_name_ok, has_ext, lex_key};
use pad_core::SelectorEngine;
use pad_sel::bound::MYSEL_TOOL as TOOL;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};

/// `mysel` 도구를 가진 정상 팩이 없을 때의 안내(단추 이름은 index.html `pack-import`).
const NO_PACK: &str = "내 선정기 계산 팩(MYSEL)이 없거나 손상됐습니다. '팩 가져오기' 단추로 MYSEL 팩(.odpack)을 설치하세요.";
const PACK_DEFINITION: &str = "definition.mdsel";
const PACK_PDF_PREFIX: &str = "pdf/";
/// 묶음 항목 수 상한(디렉터리 항목 포함) `[AI 제안]`.
const MAX_PACK_ENTRIES: usize = 1000;
/// 저장 폴더를 바꾸는 길(들이기·첨부)을 한 번에 하나만 — 읽기→검사→저장 전체. 엔진 호출이 안에 들어가도 되며 문서 잠금과는 별개다.
static STORE_LOCK: Mutex<()> = Mutex::new(());

fn store_lock() -> MutexGuard<'static, ()> {
    STORE_LOCK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// 크기 상한(store.py `MAX_FILE_BYTES`·`MAX_PACK_BYTES`). 시험이 낮출 수 있게 값으로 둔다.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// 정의 한 개(UTF-8 바이트).
    pub definition: u64,
    /// 묶음 안 풀린 크기 합계·첨부 PDF 한 개.
    pub pack: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { definition: 2 << 20, pack: 400 << 20 }
    }
}

/// 저장 폴더·엔진·상한. 호출마다 만든다(상태 없음).
pub struct MySel<'a> {
    pub dir: &'a Path,
    pub engine: Option<&'a dyn SelectorEngine>,
    pub limits: Limits,
}

/// `schema.ID_RE` = `^[A-Za-z0-9][A-Za-z0-9_.\-]{0,63}$` (파일 이름이 된다).
pub fn id_ok(id: &str) -> bool {
    id.len() <= 64 && id.chars().next().is_some_and(|c| c.is_ascii_alphanumeric()) && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')) && windows_name_ok(id)
}

/// Windows 에서 파일 이름으로 못 쓰는 것을 거른다(교환 형식이라 모든 OS 에서 같은 규칙): 금지 문자·제어 문자·끝 점·끝 공백·장치 이름(`CON`·`PRN`·`AUX`·`NUL`·`COM1`~`COM9`·`LPT1`~`LPT9`, 첫 점 앞부분 기준·대소문자 무시).
fn windows_name_ok(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    !name.is_empty() && !device && !name.ends_with(['.', ' ']) && !name.chars().any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
}

/// 첨부 PDF 파일 이름(store.py `_safe_pdf_name` 의 이름 쪽 + Windows 이름 검사): 경로 구분자·`:`·맨 앞 `.`·제어 문자·Windows 금지 이름 없고 `.pdf` 로 끝난다.
fn pdf_name_ok(name: &str) -> bool {
    windows_name_ok(name) && !name.starts_with('.') && name.to_lowercase().ends_with(".pdf")
}

fn io_err(path: &Path, e: &io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// 상한까지만 읽는다(넘으면 오류).
fn read_capped(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path).map_err(|e| io_err(path, &e))?.take(limit.saturating_add(1)).read_to_end(&mut bytes).map_err(|e| io_err(path, &e))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{}: 너무 큽니다(상한 {limit} 바이트)", path.display()));
    }
    Ok(bytes)
}

/// UTF-8 글(BOM 은 뗀다).
fn decode(bytes: &[u8]) -> Result<String, String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    std::str::from_utf8(bytes).map(str::to_owned).map_err(|_| "글자 인코딩이 UTF-8 이 아닙니다".to_owned())
}

/// 파일의 sha256(소문자 16진)과 앞 1024 바이트에 `%PDF-` 가 있는지.
fn hash_file(path: &Path) -> Result<(String, bool), String> {
    let mut file = File::open(path).map_err(|e| io_err(path, &e))?;
    let (mut hasher, mut head, mut buf) = (Sha256::new(), Vec::new(), vec![0u8; 1 << 16]);
    loop {
        let n = file.read(&mut buf).map_err(|e| io_err(path, &e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        head.extend_from_slice(&buf[..n.min(1024 - head.len())]);
    }
    Ok((format!("{:x}", hasher.finalize()), has_pdf_mark(&head)))
}

fn has_pdf_mark(data: &[u8]) -> bool {
    data[..data.len().min(1024)].windows(5).any(|w| w == b"%PDF-")
}

/// 임시 파일에 쓰고 이름을 바꾼다(원자 저장).
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = write_tmp(path, bytes)?;
    fs::rename(&tmp, path).map_err(|e| io_err(path, &e))
}

/// `<path>.tmp` 에 쓰고 동기화한다(이름 바꾸기는 호출자가). 임시 파일 경로를 돌려준다.
fn write_tmp(path: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut file = File::create(&tmp).map_err(|e| io_err(&tmp, &e))?;
    file.write_all(bytes).and_then(|()| file.sync_all()).map_err(|e| io_err(&tmp, &e))?;
    Ok(tmp)
}

/// 정의의 `sources` 항목(객체만).
fn sources_of(def: &Value) -> impl Iterator<Item = &Map<String, Value>> {
    def["sources"].as_array().into_iter().flatten().filter_map(Value::as_object)
}

/// 두 정의가 같은가(`base_hash` 는 뺀다).
fn same_definition(a: &Value, b: &Value) -> bool {
    let strip = |v: &Value| {
        let mut v = v.clone();
        if let Some(o) = v.as_object_mut() {
            o.remove("base_hash");
        }
        v
    };
    strip(a) == strip(b)
}

/// `schema.dumps` 모양: 들여쓰기 한 칸·끝 줄바꿈. serde_json 은 두 칸이라 줄머리 공백을 반으로 줄인다(JSON 글자 안의 줄바꿈은 `\n` 로 이스케이프되어 줄머리는 순수 들여쓰기다).
fn dumps(def: &Value) -> Result<String, String> {
    let pretty = serde_json::to_string_pretty(def).map_err(|e| e.to_string())?;
    let mut out = String::with_capacity(pretty.len());
    for line in pretty.lines() {
        let indent = line.len() - line.trim_start_matches(' ').len();
        out.push_str(&" ".repeat(indent / 2));
        out.push_str(&line[indent..]);
        out.push('\n');
    }
    Ok(out)
}

/// 묶음(`.mdpack`)을 연 것. 검사는 `open` 안에서 끝낸다(`store.py` `_pack_check`·`_read_limited`).
struct Pack {
    zip: ZipArchive<File>,
    /// (항목 번호, `pdf/` 뒤 이름, 알린 크기)
    pdfs: Vec<(usize, String, u64)>,
}

impl Pack {
    /// 허용 항목(`definition.mdsel`·`pdf/<이름>.pdf`)만, 이름 중복(대소문자 무시)·암호·심볼릭 링크 거절, 크기 합계 상한, 알린 크기보다 더 풀리면 거절. 디렉터리 항목은 건너뛴다.
    /// 정의 바이트를 함께 돌려준다. 아무것도 쓰지 않는다.
    fn open(path: &Path, limits: &Limits) -> Result<(Pack, Vec<u8>), String> {
        let file = File::open(path).map_err(|e| io_err(path, &e))?;
        let mut zip = ZipArchive::new(file).map_err(|_| format!("묶음 파일을 열지 못했습니다: {}", path.display()))?;
        if zip.len() > MAX_PACK_ENTRIES {
            return Err(format!("묶음 항목이 너무 많습니다(상한 {MAX_PACK_ENTRIES} 개)"));
        }
        if zip.has_duplicate_names() {
            return Err("묶음에 같은 항목이 두 번 있습니다".into());
        }
        let (mut seen, mut pdfs, mut definition, mut total) = (HashSet::new(), Vec::new(), None, 0u64);
        for i in 0..zip.len() {
            let entry = zip.by_index_raw(i).map_err(|e| format!("묶음 항목을 읽지 못했습니다: {e}"))?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().map_err(|e| format!("묶음 항목 이름을 읽지 못했습니다: {e}"))?.into_owned();
            if entry.encrypted() || entry.is_symlink() {
                return Err(format!("묶음에 허용되지 않는 항목이 있습니다(암호·링크): {name:?}"));
            }
            let pdf = name.strip_prefix(PACK_PDF_PREFIX).filter(|n| pdf_name_ok(n));
            if name != PACK_DEFINITION && pdf.is_none() {
                return Err(format!("묶음에 허용되지 않는 항목이 있습니다: {name:?}"));
            }
            if !seen.insert(name.to_lowercase()) {
                return Err(format!("묶음에 같은 항목이 두 번 있습니다: {name:?}"));
            }
            total = total.saturating_add(entry.size());
            match pdf {
                Some(pdf) => pdfs.push((i, pdf.to_owned(), entry.size())),
                None => definition = Some((i, entry.size())),
            }
        }
        let (index, size) = definition.ok_or_else(|| format!("묶음에 {PACK_DEFINITION} 이 없습니다"))?;
        if size > limits.definition {
            return Err(format!("묶음 안 정의가 너무 큽니다(상한 {} 바이트)", limits.definition));
        }
        if total > limits.pack {
            return Err(format!("묶음이 너무 큽니다(풀면 {total} 바이트 > {} 바이트)", limits.pack));
        }
        let mut pack = Pack { zip, pdfs };
        let definition = pack.read(index, size)?;
        // 쓰기 전에 모든 항목이 알린 크기 안에서 끝나는지 훑는다(그래야 거절이 폴더에 아무 흔적도 남기지 않는다).
        for (index, _, size) in pack.pdfs.clone() {
            let mut entry = pack.zip.by_index(index).map_err(|e| format!("묶음 항목을 읽지 못했습니다: {e}"))?;
            let n = io::copy(&mut entry.by_ref().take(size.saturating_add(1)), &mut io::sink()).map_err(|e| format!("묶음 항목을 읽지 못했습니다: {e}"))?;
            if n > size {
                return Err("묶음 항목이 알린 것보다 큽니다".into());
            }
        }
        Ok((pack, definition))
    }

    /// 항목 하나를 `limit` 바이트까지만 읽는다(넘으면 거절).
    fn read(&mut self, index: usize, limit: u64) -> Result<Vec<u8>, String> {
        let mut data = Vec::new();
        self.zip.by_index(index).map_err(|e| e.to_string()).and_then(|e| e.take(limit.saturating_add(1)).read_to_end(&mut data).map_err(|e| e.to_string())).map_err(|e| format!("묶음 항목을 읽지 못했습니다: {e}"))?;
        if data.len() as u64 > limit {
            return Err("묶음 항목이 알린 것보다 큽니다".into());
        }
        Ok(data)
    }
}

/// 묶음 가져오기에서 검증을 마치고 임시 파일로 써 둔 PDF.
#[derive(Default)]
struct Staged {
    /// 이미 같은 파일이 있어 그대로 둔 개수.
    kept: usize,
    warnings: Vec<String>,
    /// (이름, 임시 파일, 놓을 자리)
    tmps: Vec<(String, PathBuf, PathBuf)>,
}

impl Staged {
    /// 임시 파일을 이름 바꾸기로 놓는다. 못 놓은 것은 경고(이름·까닭·남은 임시 파일 경로)로 싣고 지우지 않는다. (놓인·그대로 둔 개수, 경고)
    fn place(self) -> (usize, Vec<String>) {
        let (mut n, mut warnings) = (self.kept, self.warnings);
        for (name, tmp, dst) in self.tmps {
            match fs::rename(&tmp, &dst) {
                Ok(()) => n += 1,
                Err(e) => warnings.push(format!("{name}: 놓지 못했습니다({e}). 임시 파일 {} 가 남아 있습니다", tmp.display())),
            }
        }
        (n, warnings)
    }
}

impl<'a> MySel<'a> {
    pub fn new(dir: &'a Path, engine: Option<&'a dyn SelectorEngine>) -> Self {
        MySel { dir, engine, limits: Limits::default() }
    }

    fn def_path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.mdsel"))
    }

    fn pdf_dir(&self, id: &str) -> PathBuf {
        self.dir.join(id).join("pdf")
    }

    fn check_id(id: &str) -> Result<(), String> {
        if id_ok(id) { Ok(()) } else { Err(format!("id '{id}' 는 영문·숫자·밑줄·점·하이픈만, 64자 이하로 쓰세요(파일 이름이 됩니다)")) }
    }

    fn read_definition(&self, id: &str) -> Result<String, String> {
        Ok(self.read_stored(id)?.0)
    }

    /// 저장된 정의 글과 그 지문(저장 파일 바이트의 sha256 소문자 16진 — `save` 의 `expected`).
    fn read_stored(&self, id: &str) -> Result<(String, String), String> {
        Self::check_id(id)?;
        let path = self.def_path(id);
        let bytes = read_capped(&path, self.limits.definition)?;
        Ok((decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))?, format!("{:x}", Sha256::digest(&bytes))))
    }

    /// 엔진이 있고 `mysel` 도구가 있는가.
    fn ready(&self) -> Result<&'a dyn SelectorEngine, String> {
        let engine = self.engine.ok_or(NO_PACK)?;
        engine.tool(TOOL).ok_or(NO_PACK)?;
        Ok(engine)
    }

    /// 엔진 `mysel` 한 번. 응답 글과 읽은 값. 도구가 없다는 응답(`unknown_tool`)은 `NO_PACK` 오류.
    fn call(&self, body: &Value) -> Result<(String, Value), String> {
        let text = self.ready()?.calc(TOOL, &body.to_string())?;
        let reply: Value = serde_json::from_str(&text).map_err(|e| format!("내 선정기 엔진 응답을 읽지 못했습니다: {e}"))?;
        if reply["error"]["code"] == "unknown_tool" {
            return Err(NO_PACK.into());
        }
        Ok((text, reply))
    }

    /// `check` 응답(ok 가 참인 것만). 엔진 오류는 `Err`.
    fn check(&self, definition: &str) -> Result<Value, String> {
        let (_, reply) = self.call(&json!({ "op": "check", "definition": definition }))?;
        if reply["ok"] != true {
            return Err(format!("내 선정기 엔진 오류 {}: {}", reply["error"]["code"].as_str().unwrap_or("?"), reply["error"]["message"].as_str().unwrap_or("")));
        }
        Ok(reply)
    }

    fn problems(reply: &Value) -> Vec<String> {
        reply["problems"].as_array().into_iter().flatten().map(|p| p.as_str().map_or_else(|| p.to_string(), str::to_owned)).collect()
    }

    /// 저장된 정의 목록: `{items:[{id, name, pdfs:[{id, pdf, present}]}], errors:[{file, error}]}`(파일 이름 순). 엔진을 부르지 않는다. 폴더가 없으면 빈 목록.
    pub fn list(&self) -> Result<Value, String> {
        let mut files: Vec<(String, PathBuf)> = match fs::read_dir(self.dir) {
            Ok(rd) => rd
                .flatten()
                .filter(|e| has_ext(&e.path(), "mdsel") && e.path().is_file())
                .filter_map(|e| Some((e.file_name().into_string().ok()?, e.path())))
                .collect(),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            Err(e) => return Err(io_err(self.dir, &e)),
        };
        files.sort_by_key(|(name, _)| name.to_lowercase());
        let (mut items, mut errors) = (Vec::new(), Vec::new());
        for (file, path) in files {
            let read = || -> Result<Value, String> {
                let def: Value = serde_json::from_str(&decode(&read_capped(&path, self.limits.definition)?)?).map_err(|e| format!("JSON 이 아닙니다: {e}"))?;
                let id = def["id"].as_str().unwrap_or_default();
                if !id_ok(id) || format!("{id}.mdsel") != file {
                    return Err(format!("정의 id '{id}' 가 파일 이름과 맞지 않습니다"));
                }
                let folder = self.pdf_dir(id);
                let pdfs: Vec<Value> = sources_of(&def)
                    .filter_map(|s| {
                        let pdf = s.get("pdf")?.as_str().filter(|p| !p.is_empty())?;
                        Some(json!({ "id": s.get("id"), "pdf": pdf, "present": pdf_name_ok(pdf) && folder.join(pdf).is_file() }))
                    })
                    .collect();
                Ok(json!({ "id": id, "name": def["name"].as_str().unwrap_or_default(), "pdfs": pdfs }))
            };
            match read() {
                Ok(item) => items.push(item),
                Err(error) => errors.push(json!({ "file": file, "error": error })),
            }
        }
        Ok(json!({ "items": items, "errors": errors }))
    }

    /// 정의를 열어 엔진 `check` 응답(`ok`·`definition`·`initial`·`problems`)에 저장본 지문 `hash` 를 더해 돌려준다(응답이 객체가 아니면 엔진 글 그대로).
    pub fn open(&self, id: &str) -> Result<String, String> {
        self.ready()?;
        let (text, hash) = self.read_stored(id)?;
        let (raw, mut reply) = self.call(&json!({ "op": "check", "definition": text }))?;
        Ok(match reply.as_object_mut() {
            Some(object) => {
                object.insert("hash".into(), json!(hash));
                object.insert("text".into(), json!(text)); // 저장된 원본 글 — 화면 편집 모델(정규화본 definition 은 기본값 키를 생략한다)
                reply.to_string()
            }
            None => raw,
        })
    }

    /// 계산: 엔진 `run` 응답 글을 그대로 돌려준다. `values`(입력 객체의 JSON 글)가 없으면 엔진이 초기값으로 계산한다.
    pub fn run(&self, id: &str, values: Option<&str>) -> Result<String, String> {
        self.ready()?;
        let text = self.read_definition(id)?;
        Ok(self.call(&json!({ "op": "run", "definition": text, "values": values }))?.0)
    }

    /// `.mdsel`·`.mdpack` 가져오기. 응답 `{status: imported|same|conflict|invalid, id, name, pdf_count, warnings, problems}`.
    /// 내용 문제는 `invalid` 로 돌려주고(폴더에 아무것도 만들지 않는다), 엔진 없음·입출력 오류는 `Err`.
    pub fn import(&self, src: &Path, replace: bool) -> Result<Value, String> {
        let _guard = store_lock();
        self.ready()?;
        let reply = |status: &str, id: &str, name: &str, pdf_count: usize, warnings: Vec<String>, problems: Vec<String>| {
            json!({ "status": status, "id": id, "name": name, "pdf_count": pdf_count, "warnings": warnings, "problems": problems })
        };
        let invalid = |problems: Vec<String>| -> Result<Value, String> { Ok(reply("invalid", "", "", 0, Vec::new(), problems)) };
        let (mut pack, bytes) = if has_ext(src, "mdpack") {
            match Pack::open(src, &self.limits) {
                Ok((pack, bytes)) => (Some(pack), bytes),
                Err(e) => return invalid(vec![e]),
            }
        } else if has_ext(src, "mdsel") {
            match read_capped(src, self.limits.definition) {
                Ok(bytes) => (None, bytes),
                Err(e) => return invalid(vec![e]),
            }
        } else {
            return Err(format!("{}: .mdsel·.mdpack 파일이 아닙니다", src.display()));
        };
        let text = match decode(&bytes) {
            Ok(text) => text,
            Err(e) => return invalid(vec![e]),
        };
        let checked = self.check(&text)?;
        let mut problems = Self::problems(&checked);
        let incoming = checked["definition"].clone();
        if incoming.is_null() && problems.is_empty() {
            problems.push("정의를 읽지 못했습니다".into());
        }
        let id = incoming["id"].as_str().unwrap_or_default().to_owned();
        if problems.is_empty() && !id_ok(&id) {
            problems.push(format!("정의: id '{id}' 는 영문·숫자·밑줄·점·하이픈만, 64자 이하로 쓰세요(파일 이름이 됩니다)"));
        }
        if !problems.is_empty() {
            return invalid(problems);
        }
        let name = incoming["name"].as_str().unwrap_or_default().to_owned();
        let path = self.def_path(&id);
        let existed = path.exists();
        let status = if existed {
            let old = decode(&read_capped(&path, self.limits.definition)?).map_err(|e| format!("{}: {e}", path.display()))?;
            let old_def = self.check(&old)?["definition"].clone();
            // 대소문자 구분 없는 폴더에선 `t.CASE` 가 `t.case` 정의 파일 자리다 — 바꾸기로도 다른 id 의 정의를 덮지 않는다.
            if let Some(other) = old_def["id"].as_str().filter(|o| *o != id) {
                return invalid(vec![format!("같은 경로에 id '{other}' 정의가 이미 있어 대소문자만 다른 id '{id}' 는 들일 수 없습니다")]);
            }
            if same_definition(&old_def, &incoming) {
                "same" // 정의는 같아도 빠진 첨부는 아래에서 채운다(store.py import_file)
            } else if replace {
                "imported"
            } else {
                return Ok(reply("conflict", &id, &name, 0, Vec::new(), Vec::new()));
            }
        } else {
            "imported"
        };
        // PDF 를 모두 검증해 임시 파일로 써 둔 다음 정의를 바꾸고, 마지막에 이름 바꾸기로 놓는다(중간에 실패해도 정의는 옛것 그대로).
        let staged = match pack.as_mut() {
            Some(pack) => self.stage(pack, &id, &text)?,
            None => Staged::default(),
        };
        if status == "imported" {
            if existed {
                self.backup(&id)?;
            } else {
                fs::create_dir_all(self.dir).map_err(|e| io_err(self.dir, &e))?;
            }
            write_atomic(&path, text.as_bytes())?;
        }
        let (pdf_count, warnings) = staged.place();
        Ok(reply(status, &id, &name, pdf_count, warnings, Vec::new()))
    }

    /// 정의 저장(내 선정기 편집, W8-10 L6). `text` 는 `.mdsel` 글 전체(그대로 저장), 엔진 `check` 가 문제를 찾으면 쓰지 않는다. 지우기는 없다.
    /// - `id` 없음 = 새로 만들기: 글 안 id 로 저장, 같은 경로에 이미 있으면 덮지 않고 `conflict`. 글에 id 가 없거나 못 쓰는 id 면 `invalid`(id 를 지어내지 않는다).
    /// - `id` 있음 = 고치기: 그 정의가 있어야 하고(없으면 `Err`), 글 안 id 가 다르면 `invalid`, `expected`(`open` 응답의 `hash`)가 없으면 `Err`·지금 저장본과 다르면 덮지 않고 `stale`.
    ///   고치면 옛 글을 `replaced/` 에 복사하고 원자적으로 쓴다. 첨부 PDF·다른 파일은 건드리지 않는다.
    ///
    /// 응답: `saved {id, name, hash, created, problems:[]}` · `invalid {problems}` · `conflict {id, name}` · `stale {id, hash(지금 저장본)}`.
    pub fn save(&self, id: Option<&str>, text: &str, expected: Option<&str>) -> Result<Value, String> {
        let _guard = store_lock();
        self.ready()?;
        if let Some(id) = id {
            Self::check_id(id)?;
            if !self.def_path(id).is_file() {
                return Err(format!("id '{id}' 정의가 없습니다"));
            }
            if expected.is_none() {
                return Err("고치려면 열 때 받은 지문(expected)이 필요합니다".into());
            }
        }
        let invalid = |problems: Vec<String>| Ok(json!({ "status": "invalid", "problems": problems }));
        if text.len() as u64 > self.limits.definition {
            return invalid(vec![format!("정의가 너무 큽니다(상한 {} 바이트)", self.limits.definition)]);
        }
        let checked = self.check(text)?;
        let mut problems = Self::problems(&checked);
        let incoming = &checked["definition"];
        if incoming.is_null() && problems.is_empty() {
            problems.push("정의를 읽지 못했습니다".into());
        }
        let new_id = incoming["id"].as_str().unwrap_or_default();
        if problems.is_empty() && !id_ok(new_id) {
            problems.push(format!("정의: id '{new_id}' 는 영문·숫자·밑줄·점·하이픈만, 64자 이하로 쓰세요(파일 이름이 됩니다)"));
        }
        if problems.is_empty() && id.is_some_and(|id| id != new_id) {
            problems.push(format!("정의 안 id '{new_id}' 가 고치는 정의 id '{}' 와 다릅니다", id.unwrap_or_default()));
        }
        if !problems.is_empty() {
            return invalid(problems);
        }
        let path = self.def_path(new_id);
        let name = incoming["name"].as_str().unwrap_or_default();
        let hash = format!("{:x}", Sha256::digest(text.as_bytes()));
        if id.is_none() {
            if path.exists() {
                return Ok(json!({ "status": "conflict", "id": new_id, "name": name }));
            }
            fs::create_dir_all(self.dir).map_err(|e| io_err(self.dir, &e))?;
        } else {
            let current = self.read_stored(new_id)?.1;
            if expected != Some(current.as_str()) {
                return Ok(json!({ "status": "stale", "id": new_id, "hash": current }));
            }
            if current != hash {
                self.backup(new_id)?;
            }
        }
        if id.is_none() || !fs::read(&path).is_ok_and(|b| b == text.as_bytes()) {
            write_atomic(&path, text.as_bytes())?;
        }
        Ok(json!({ "status": "saved", "id": new_id, "name": name, "hash": hash, "created": id.is_none(), "problems": [] }))
    }

    /// 지금 저장된 정의를 `replaced/<id>_<번호>.mdsel` 로 복사해 둔다(지우지 않는다).
    fn backup(&self, id: &str) -> Result<(), String> {
        let folder = self.dir.join("replaced");
        fs::create_dir_all(&folder).map_err(|e| io_err(&folder, &e))?;
        let mut n = 1;
        while folder.join(format!("{id}_{n}.mdsel")).exists() {
            n += 1;
        }
        let to = folder.join(format!("{id}_{n}.mdsel"));
        fs::copy(self.def_path(id), &to).map(drop).map_err(|e| io_err(&to, &e))
    }

    /// 묶음의 PDF 를 검증해 임시 파일로 써 둔다(store.py `_extract_pack_pdfs`): 앞 1024 바이트에 `%PDF-` 가 없거나, 정의 `sources` 의 sha256 과 다르거나,
    /// 같은 이름의 다른 파일이 있으면 풀지 않고 경고. 놓는 것은 `Staged::place`. 임시 파일을 쓰다 실패하면 먼저 쓴 임시 파일은 지우지 않고 오류 글에 적는다.
    fn stage(&self, pack: &mut Pack, id: &str, text: &str) -> Result<Staged, String> {
        let def: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let want: BTreeMap<String, String> = sources_of(&def)
            .filter_map(|s| Some((s.get("pdf")?.as_str()?.to_lowercase(), s.get("sha256").and_then(Value::as_str).unwrap_or_default().to_owned())))
            .collect();
        let folder = self.pdf_dir(id);
        let (mut staged, mut budget) = (Staged::default(), self.limits.pack);
        for (index, name, size) in pack.pdfs.clone() {
            let data = pack.read(index, budget.min(size))?;
            budget -= data.len() as u64;
            let sha = format!("{:x}", Sha256::digest(&data));
            if !has_pdf_mark(&data) {
                staged.warnings.push(format!("{name}: PDF 가 아니라 풀지 않았습니다"));
                continue;
            }
            if want.get(&name.to_lowercase()).is_some_and(|w| !w.is_empty() && *w != sha) {
                staged.warnings.push(format!("{name}: 지문이 정의와 달라 풀지 않았습니다"));
                continue;
            }
            let dst = folder.join(&name);
            if dst.exists() {
                if hash_file(&dst)?.0 != sha {
                    staged.warnings.push(format!("{name}: 같은 이름의 다른 파일이 있어 풀지 않았습니다"));
                    continue;
                }
                staged.kept += 1;
            } else {
                match fs::create_dir_all(&folder).map_err(|e| io_err(&folder, &e)).and_then(|()| write_tmp(&dst, &data)) {
                    Ok(tmp) => staged.tmps.push((name, tmp, dst)),
                    Err(e) if staged.tmps.is_empty() => return Err(e),
                    Err(e) => return Err(format!("{e} (먼저 써 둔 임시 파일은 지우지 않았습니다: {})", staged.tmps.iter().map(|t| t.1.display().to_string()).collect::<Vec<_>>().join(", "))),
                }
            }
        }
        Ok(staged)
    }

    /// `dst` 에 있는 PDF 를 `<id>/pdf_replaced/<번호>_<이름>` 으로 옮기고(지우지 않는다) 그 경로를 돌려준다.
    fn park(&self, id: &str, dst: &Path, name: &str) -> Result<PathBuf, String> {
        let folder = self.dir.join(id).join("pdf_replaced");
        fs::create_dir_all(&folder).map_err(|e| io_err(&folder, &e))?;
        let mut n = 1;
        while folder.join(format!("{n}_{name}")).exists() {
            n += 1;
        }
        let to = folder.join(format!("{n}_{name}"));
        fs::rename(dst, &to).map_err(|e| io_err(dst, &e))?;
        Ok(to)
    }

    /// 원본 PDF 첨부(store.py `attach_pdf`): 정의의 `sources` 에 `{id:"P<n>", pdf, desc:"첨부한 원본 PDF", sha256}` 를 더하거나(같은 이름은 대소문자 무시로 갱신) 고치고,
    /// 같은 이름의 다른 PDF 는 `<id>/pdf_replaced/<번호>_<이름>` 으로 옮긴다. 정의의 다른 키·키 순서는 그대로 두고 다시 쓴다(옛 글은 `replaced/` 에 복사).
    /// 엔진 `check` 가 문제를 찾으면 아무것도 쓰지 않고 오류. 응답 `{id, source, moved_old}`.
    pub fn attach_pdf(&self, id: &str, src: &Path) -> Result<Value, String> {
        let _guard = store_lock();
        self.ready()?;
        let old = self.read_definition(id)?;
        let name = src.file_name().and_then(|n| n.to_str()).filter(|n| pdf_name_ok(n)).ok_or_else(|| format!("PDF 파일이 아닙니다: {}", src.display()))?;
        // 고른 PDF 는 한 번만 읽고(상한 안에서) 그 바이트로 검증하고 그 바이트를 쓴다 — 엔진 왕복 중 원본이 바뀌어도 검증한 것만 설치된다.
        let data = read_capped(src, self.limits.pack)?;
        let sha = format!("{:x}", Sha256::digest(&data));
        if !has_pdf_mark(&data) {
            return Err(format!("PDF 파일이 아닙니다: {name}"));
        }
        let mut def: Value = serde_json::from_str(&old).map_err(|e| format!("정의가 JSON 이 아닙니다: {e}"))?;
        let object = def.as_object_mut().ok_or("정의가 객체가 아닙니다")?;
        if !object.contains_key("sources") {
            // schema.to_dict 순서: format·id·name·group·status·description·base_hash 다음이 sources
            let at = object.keys().take_while(|k| matches!(k.as_str(), "format" | "id" | "name" | "group" | "status" | "description" | "base_hash")).count();
            let mut entries: Vec<(String, Value)> = std::mem::take(object).into_iter().collect();
            entries.insert(at, ("sources".into(), json!([])));
            *object = entries.into_iter().collect();
        }
        let sources = object.get_mut("sources").and_then(Value::as_array_mut).ok_or("sources 가 목록이 아닙니다")?;
        let key = name.to_lowercase();
        let found = sources.iter().position(|s| s["pdf"].as_str().is_some_and(|p| p.to_lowercase() == key));
        let entry = match found {
            Some(i) => &mut sources[i],
            None => {
                let used: HashSet<String> = sources.iter().map(|s| s["id"].as_str().unwrap_or_default().to_owned()).collect();
                let n = (1..).find(|n| !used.contains(&format!("P{n}"))).unwrap_or(1);
                sources.push(json!({ "id": format!("P{n}"), "pdf": name, "desc": "첨부한 원본 PDF" }));
                sources.last_mut().ok_or("sources 가 비었습니다")?
            }
        };
        let entry_object = entry.as_object_mut().ok_or("sources 항목이 객체가 아닙니다")?;
        entry_object.insert("pdf".into(), json!(name));
        entry_object.insert("sha256".into(), json!(sha));
        let source = entry.clone();
        let text = dumps(&def)?;
        if text.len() as u64 > self.limits.definition {
            return Err(format!("정의가 너무 큽니다(상한 {} 바이트)", self.limits.definition));
        }
        let checked = self.check(&text)?;
        let problems = Self::problems(&checked);
        if !problems.is_empty() || checked["definition"].is_null() {
            return Err(format!("첨부 뒤 정의에 문제가 있어 붙이지 않았습니다: {}", problems.join(" / ")));
        }
        let folder = self.pdf_dir(id);
        fs::create_dir_all(&folder).map_err(|e| io_err(&folder, &e))?;
        let dst = folder.join(name);
        let moved_old = dst.exists() && hash_file(&dst)?.0 != sha;
        let parked = if moved_old { Some(self.park(id, &dst, name)?) } else { None };
        let placed = !dst.exists();
        // PDF 를 놓은 뒤 어느 단계가 실패해도 PDF 상태를 되돌린다(정의는 마지막에야 바뀐다).
        let installed = (|| {
            if placed {
                write_atomic(&dst, &data)?;
            }
            if text != old {
                self.backup(id)?;
                write_atomic(&self.def_path(id), text.as_bytes())?;
            }
            Ok::<(), String>(())
        })();
        if let Err(cause) = installed {
            let undone = (|| {
                if placed && dst.exists() {
                    self.park(id, &dst, name)?;
                }
                match &parked {
                    Some(old_pdf) => fs::rename(old_pdf, &dst).map_err(|e| io_err(old_pdf, &e)),
                    None => Ok(()),
                }
            })();
            return Err(match undone {
                Ok(()) => format!("{cause} (PDF 첨부를 되돌렸습니다)"),
                Err(e) => format!("{cause} (PDF 를 되돌리지 못했습니다: {e}. 옛 PDF: {}, 놓을 자리: {})", parked.as_deref().map_or_else(|| "없음".into(), |p| p.display().to_string()), dst.display()),
            });
        }
        Ok(json!({ "id": id, "source": source, "moved_old": moved_old }))
    }

    /// 내보내기: 저장된 글 그대로 `.mdsel`, 또는 `include_pdf` 이고 실제로 있는 첨부가 있으면 `definition.mdsel` + `pdf/<이름>` 의 `.mdpack`.
    /// `dest` 의 확장자가 그 모양과 맞아야 하고, 있는 파일은 덮어쓰지 않는다. 응답 `{format, pdf_count}`.
    pub fn export(&self, id: &str, dest: &Path, include_pdf: bool) -> Result<Value, String> {
        let text = self.read_definition(id)?;
        let def: Value = serde_json::from_str(&text).map_err(|e| format!("정의가 JSON 이 아닙니다: {e}"))?;
        let folder = self.pdf_dir(id);
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        if include_pdf {
            for pdf in sources_of(&def).filter_map(|s| s.get("pdf")?.as_str()).filter(|p| pdf_name_ok(p)) {
                let path = folder.join(pdf);
                if path.is_file() && !files.iter().any(|(n, _)| n == pdf) {
                    files.push((pdf.to_owned(), path));
                }
            }
        }
        if files.iter().map(|(n, _)| n.to_lowercase()).collect::<HashSet<_>>().len() != files.len() {
            return Err("첨부 PDF 이름이 대소문자만 달라 Windows 에선 같은 파일이 됩니다. 한쪽 이름을 바꾸세요.".into());
        }
        // 가져오기와 같은 합계(정의 바이트 포함)를 목적 파일을 만들기 전에 검사한다.
        let mut total = if files.is_empty() { 0 } else { text.len() as u64 };
        for (_, path) in &files {
            total = total.saturating_add(fs::metadata(path).map_err(|e| io_err(path, &e))?.len());
        }
        if total > self.limits.pack {
            return Err(format!("첨부 PDF 가 너무 큽니다(상한 {} 바이트)", self.limits.pack));
        }
        let ext = if files.is_empty() { "mdsel" } else { "mdpack" };
        if !has_ext(dest, ext) {
            return Err(format!("{}: 이 내보내기는 .{ext} 로 저장해야 합니다", dest.display()));
        }
        let file = OpenOptions::new().write(true).create_new(true).open(dest).map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists { format!("{}: 이미 있는 파일이라 덮어쓰지 않습니다", dest.display()) } else { io_err(dest, &e) }
        })?;
        let fail = |e: &dyn std::fmt::Display| format!("{}: 쓰지 못했습니다(일부만 써진 파일이 남았을 수 있습니다): {e}", dest.display());
        if files.is_empty() {
            let mut file = file;
            file.write_all(text.as_bytes()).map_err(|e| fail(&e))?;
        } else {
            let mut zip = ZipWriter::new(file);
            let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            zip.start_file(PACK_DEFINITION, options).map_err(|e| fail(&e))?;
            zip.write_all(text.as_bytes()).map_err(|e| fail(&e))?;
            for (name, path) in &files {
                zip.start_file(format!("{PACK_PDF_PREFIX}{name}"), options).map_err(|e| fail(&e))?;
                io::copy(&mut File::open(path).map_err(|e| io_err(path, &e))?, &mut zip).map_err(|e| fail(&e))?;
            }
            zip.finish().map_err(|e| fail(&e))?;
        }
        Ok(json!({ "format": ext, "pdf_count": files.len() }))
    }
}

impl Docs {
    /// 지금 설치된 팩으로 만든 셀렉터 엔진(없으면 None). 엔진 호출은 문서 잠금을 놓은 뒤에 한다.
    pub fn selector_engine(&self) -> Option<Arc<dyn SelectorEngine>> {
        self.selector.clone()
    }

    /// 내 선정기 명령이 받는 파일 경로: 열기·저장 대화상자(`dialog_pick`)가 고른 경로를 한 번만 인정한다(`saving` 이 참이면 저장 인정). 풀린 실제 경로를 돌려준다.
    pub fn mysel_pick(&mut self, path: impl Into<Resolved>, exts: &[&str], saving: bool) -> Result<PathBuf, String> {
        let path = path.into();
        if !exts.iter().any(|e| doc_name_ok(Path::new(&path.text), e)) {
            return Err(format!("{}: 절대 경로의 .{} 파일이 아닙니다", path.text, exts.join("·.")));
        }
        let key = lex_key(&path.real);
        if !(if saving { self.save_ok.remove(&key) } else { self.open_ok.remove(&key) }) {
            return Err(format!("{}: {} 대화상자에서 고른 경로가 아니라 거절했습니다", path.text, if saving { "저장" } else { "열기" }));
        }
        Ok(path.real)
    }

    /// 가져오기가 `conflict` 로 끝났을 때 같은 파일로 '바꾸기'를 이어 부를 수 있게 열기 인정을 되돌려 놓는다.
    pub fn mysel_keep(&mut self, real: &Path) {
        self.open_ok.insert(lex_key(real));
    }
}
