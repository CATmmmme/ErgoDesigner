//! 안전 열기(docs/mcdx-import.md §8): 신뢰 안 된 zip 을 메모리에서만 읽고, XML 을 한도 안에서 나무(DOM)로 바꾼다.
//! 모든 한도 수치는 `[AI 제안]`. 헤더 값을 믿지 않고 실제로 읽은 바이트로 센다. 파일·임시 폴더를 쓰지 않는다.
use std::{
    collections::HashSet,
    io::{Cursor, Read},
    sync::Arc,
};

use quick_xml::{NsReader, XmlVersion, escape::resolve_predefined_entity, events::Event, name::ResolveResult};
use zip::ZipArchive;

use super::McdxError;

/// zip 항목 수 상한 `[AI 제안]`.
pub const MAX_ENTRIES: usize = 2_000;
/// 항목 하나의 풀린 크기 상한 `[AI 제안]`.
pub const MAX_ENTRY_BYTES: u64 = 64 * 1024 * 1024;
/// 읽은 항목 전체의 풀린 크기 상한 `[AI 제안]`.
pub const MAX_TOTAL_BYTES: u64 = 256 * 1024 * 1024;
/// 압축비 상한(풀림/압축) — 풀림이 `RATIO_FLOOR` 를 넘을 때만 본다 `[AI 제안]`.
pub const MAX_RATIO: u64 = 100;
pub const RATIO_FLOOR: u64 = 1024 * 1024;
/// XML 깊이·요소 수·텍스트 하나·요소당 속성 수 상한 `[AI 제안]`.
pub const MAX_DEPTH: usize = 256;
pub const MAX_ELEMENTS: usize = 2_000_000;
pub const MAX_TEXT: usize = 16 * 1024 * 1024;
pub const MAX_ATTRS: usize = 64;
/// xmlns 주소 하나의 길이 상한(바이트) `[AI 제안]` — 상속된 긴 주소가 요소마다 복제되는 증폭을 막는다.
pub const MAX_NS: usize = 4096;

pub const NS_XAML: &str = "http://schemas.microsoft.com/winfx/2006/xaml/presentation";

fn zip_err(message: impl Into<String>) -> McdxError {
    McdxError { code: "mcdx_unsafe_zip", message: message.into() }
}

fn xml_err(message: impl Into<String>) -> McdxError {
    McdxError { code: "mcdx_unsafe_xml", message: message.into() }
}

/// 항목 이름이 경로를 벗어나는가: `/`·`\` 로 시작, `..` 조각, 드라이브 문자(`C:`), NUL.
fn unsafe_name(name: &str) -> bool {
    let b = name.as_bytes();
    name.is_empty()
        || name.contains('\0')
        || name.starts_with(['/', '\\'])
        || name.split(['/', '\\']).any(|part| part == "..")
        || (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':')
}

/// 읽는 중인 `.mcdx`(zip). 항목 이름·수·선언 크기는 열 때 한 번 검사하고, 읽을 때 실제 바이트로 다시 센다.
pub struct Package<'a> {
    zip: ZipArchive<Cursor<&'a [u8]>>,
    names: Vec<String>,
    read_total: u64,
}

impl<'a> Package<'a> {
    pub fn open(bytes: &'a [u8]) -> Result<Self, McdxError> {
        let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|e| zip_err(format!("zip 이 아니거나 손상됨: {e}")))?;
        if zip.len() > MAX_ENTRIES {
            return Err(zip_err(format!("항목이 {MAX_ENTRIES}개를 넘음")));
        }
        let mut names = Vec::with_capacity(zip.len());
        let mut seen = HashSet::new();
        let mut declared_total = 0u64;
        for i in 0..zip.len() {
            let f = zip.by_index_raw(i).map_err(|e| zip_err(format!("항목 {i} 를 읽을 수 없음: {e}")))?;
            let name = f.name().map_err(|e| zip_err(format!("항목 {i} 이름을 읽을 수 없음: {e}")))?.into_owned();
            if unsafe_name(&name) {
                return Err(zip_err("항목 이름이 경로를 벗어남"));
            }
            if f.encrypted() {
                return Err(zip_err("암호화된 항목"));
            }
            if !seen.insert(name.clone()) {
                return Err(zip_err("같은 이름의 항목이 둘 이상"));
            }
            // 헤더 선언값 검사는 읽지 않을 항목까지 막는 1차 거름이다. 실제 읽는 항목은 `read` 가 다시 센다.
            let (size, packed) = (f.size(), f.compressed_size());
            declared_total = declared_total.saturating_add(size);
            if size > MAX_ENTRY_BYTES || declared_total > MAX_TOTAL_BYTES {
                return Err(zip_err("풀린 크기 상한 초과"));
            }
            if size > RATIO_FLOOR && size / packed.max(1) > MAX_RATIO {
                return Err(zip_err("압축비 상한 초과"));
            }
            names.push(name);
        }
        Ok(Package { zip, names, read_total: 0 })
    }

    pub fn has(&self, name: &str) -> bool {
        self.names.iter().any(|n| n == name)
    }

    /// 정확히 같은 이름의 항목을 읽는다(없으면 `None`). 선언 크기를 믿지 않고 `MAX_ENTRY_BYTES + 1` 에서 끊어 센다.
    pub fn read(&mut self, name: &str) -> Result<Option<Vec<u8>>, McdxError> {
        let Some(index) = self.names.iter().position(|n| n == name) else { return Ok(None) };
        let file = self.zip.by_index(index).map_err(|e| zip_err(format!("{name} 를 열 수 없음: {e}")))?;
        let packed = file.compressed_size();
        let mut data = Vec::new();
        file.take(MAX_ENTRY_BYTES + 1).read_to_end(&mut data).map_err(|e| zip_err(format!("{name} 를 풀 수 없음: {e}")))?;
        let size = data.len() as u64;
        self.read_total = self.read_total.saturating_add(size);
        if size > MAX_ENTRY_BYTES || self.read_total > MAX_TOTAL_BYTES {
            return Err(zip_err("풀린 크기 상한 초과"));
        }
        if size > RATIO_FLOOR && size / packed.max(1) > MAX_RATIO {
            return Err(zip_err("압축비 상한 초과"));
        }
        Ok(Some(data))
    }
}

/// XML 요소. `ns` 는 네임스페이스 주소(접두가 아님), 없으면 빈 글. 속성 이름은 접두를 뗀 이름.
#[derive(Clone, Debug, Default)]
pub struct El {
    pub ns: Arc<str>,
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<Kid>,
}

#[derive(Clone, Debug)]
pub enum Kid {
    El(El),
    Text(String),
}

impl El {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// 자식 요소들(글 제외).
    pub fn els(&self) -> impl Iterator<Item = &El> {
        self.kids.iter().filter_map(|k| if let Kid::El(e) = k { Some(e) } else { None })
    }

    pub fn is(&self, ns: &str, name: &str) -> bool {
        &*self.ns == ns && self.name == name
    }

    /// 자손 글을 이어 붙인 것.
    pub fn text(&self) -> String {
        let mut out = String::new();
        self.push_text(&mut out);
        out
    }

    fn push_text(&self, out: &mut String) {
        for k in &self.kids {
            match k {
                Kid::Text(t) => out.push_str(t),
                Kid::El(e) => e.push_text(out),
            }
        }
    }
}

/// 같은 주소 글은 한 번만 두고 요소끼리 공유한다.
fn start_el(ns: &ResolveResult<'_>, e: &quick_xml::events::BytesStart<'_>, interned: &mut HashSet<Arc<str>>) -> Result<El, McdxError> {
    let ns: Arc<str> = match ns {
        ResolveResult::Bound(n) => {
            let n: &str = n.as_ref();
            if n.len() > MAX_NS {
                return Err(xml_err(format!("네임스페이스 주소가 {MAX_NS} 바이트를 넘음")));
            }
            match interned.get(n) {
                Some(shared) => Arc::clone(shared),
                None => {
                    let shared: Arc<str> = Arc::from(n);
                    interned.insert(Arc::clone(&shared));
                    shared
                }
            }
        }
        ResolveResult::Unbound => Arc::from(""),
        ResolveResult::Unknown(p) => return Err(xml_err(format!("선언되지 않은 접두 {p}"))),
    };
    let mut attrs = Vec::new();
    let mut count = 0usize;
    for a in e.attributes() {
        count += 1;
        if count > MAX_ATTRS {
            return Err(xml_err(format!("요소당 속성이 {MAX_ATTRS}개를 넘음")));
        }
        let a = a.map_err(|e| xml_err(format!("속성 오류: {e}")))?;
        let key: &str = a.key.as_ref();
        if key == "xmlns" || key.starts_with("xmlns:") {
            continue;
        }
        let value = a.normalized_value(XmlVersion::Implicit1_0).map_err(|e| xml_err(format!("속성 값 오류: {e}")))?;
        attrs.push((key.rsplit(':').next().unwrap_or(key).to_owned(), value.into_owned()));
    }
    Ok(El { ns, name: AsRef::<str>::as_ref(&e.local_name()).to_owned(), attrs, kids: Vec::new() })
}

fn push_text(parent: &mut El, text: &str) -> Result<(), McdxError> {
    // 공백만인 글은 `xml:space="preserve"` 요소와 XAML(글 영역 본문) 안에서만 남긴다(들여쓰기가 메모리를 먹지 않게).
    if text.trim().is_empty() && parent.attr("space") != Some("preserve") && &*parent.ns != NS_XAML {
        return Ok(());
    }
    if let Some(Kid::Text(last)) = parent.kids.last_mut() {
        if last.len() + text.len() > MAX_TEXT {
            return Err(xml_err("글 하나가 상한을 넘음"));
        }
        last.push_str(text);
    } else {
        if text.len() > MAX_TEXT {
            return Err(xml_err("글 하나가 상한을 넘음"));
        }
        parent.kids.push(Kid::Text(text.to_owned()));
    }
    Ok(())
}

/// XML 바이트 → 나무. `<!DOCTYPE`(엔티티 정의 포함)는 거부, 엔티티는 미리 정의된 5개와 숫자 참조만 푼다. 깊이·요소 수·글·속성 수 상한을 센다.
pub fn parse_xml(data: &[u8]) -> Result<El, McdxError> {
    let mut reader = NsReader::from_reader(data);
    let mut buf = Vec::new();
    let mut stack: Vec<El> = Vec::new();
    let mut root: Option<El> = None;
    let mut count = 0usize;
    let mut interned: HashSet<Arc<str>> = HashSet::new();
    loop {
        buf.clear();
        let (ns, event) = reader.read_resolved_event_into(&mut buf).map_err(|e| xml_err(format!("XML 오류: {e}")))?;
        match event {
            Event::Start(e) => {
                count += 1;
                check_open(count, stack.len())?;
                stack.push(start_el(&ns, &e, &mut interned)?);
            }
            Event::Empty(e) => {
                count += 1;
                check_open(count, stack.len())?;
                let el = start_el(&ns, &e, &mut interned)?;
                attach(&mut stack, &mut root, el)?;
            }
            Event::End(_) => {
                let el = stack.pop().ok_or_else(|| xml_err("짝이 맞지 않는 닫는 태그"))?;
                attach(&mut stack, &mut root, el)?;
            }
            Event::Text(t) => {
                if let Some(top) = stack.last_mut() {
                    push_text(top, &t.xml_content(XmlVersion::Implicit1_0))?;
                }
            }
            Event::CData(c) => {
                if let Some(top) = stack.last_mut() {
                    push_text(top, &c.into_inner())?;
                }
            }
            Event::GeneralRef(r) => {
                let resolved = match r.resolve_char_ref().map_err(|e| xml_err(format!("문자 참조 오류: {e}")))? {
                    Some(ch) => ch.to_string(),
                    None => resolve_predefined_entity(&r).ok_or_else(|| xml_err("정의되지 않은 엔티티"))?.to_owned(),
                };
                if let Some(top) = stack.last_mut() {
                    push_text(top, &resolved)?;
                }
            }
            Event::DocType(_) => return Err(xml_err("<!DOCTYPE 은 받지 않음")),
            Event::Comment(_) | Event::PI(_) | Event::Decl(_) => {}
            Event::Eof => break,
        }
    }
    if !stack.is_empty() {
        return Err(xml_err("닫히지 않은 요소"));
    }
    root.ok_or_else(|| xml_err("루트 요소가 없음"))
}

fn check_open(count: usize, depth: usize) -> Result<(), McdxError> {
    if count > MAX_ELEMENTS {
        return Err(xml_err(format!("요소가 {MAX_ELEMENTS}개를 넘음")));
    }
    if depth + 1 > MAX_DEPTH {
        return Err(xml_err(format!("깊이가 {MAX_DEPTH} 를 넘음")));
    }
    Ok(())
}

fn attach(stack: &mut [El], root: &mut Option<El>, el: El) -> Result<(), McdxError> {
    match stack.last_mut() {
        Some(parent) => parent.kids.push(Kid::El(el)),
        None if root.is_none() => *root = Some(el),
        None => return Err(xml_err("루트 요소가 둘 이상")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inherited_namespace_text_is_one_shared_allocation() -> Result<(), McdxError> {
        let root = parse_xml(br#"<a xmlns="urn:x"><b/><c><d/></c></a>"#)?;
        let kids: Vec<&El> = root.els().collect();
        let nested = kids[1].els().next().map(|d| Arc::clone(&d.ns));
        assert!(Arc::ptr_eq(&root.ns, &kids[0].ns));
        assert!(nested.is_some_and(|n| Arc::ptr_eq(&root.ns, &n)));
        Ok(())
    }
}
