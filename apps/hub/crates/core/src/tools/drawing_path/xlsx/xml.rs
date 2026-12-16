//! 아주 작은 XML 트리 — xlsx 안의 파일을 읽고 다시 쓰는 데만 쓴다(새 의존성을 늘리지 않으려고 직접 짠다).
//! 글자·속성 값은 **이스케이프된 원문 그대로** 들고 있어 고치지 않은 부분은 한 글자도 바뀌지 않는다.
//! 지원: 요소·속성·글자·주석·처리 명령(`<?…?>`)·CDATA·DOCTYPE(원문 보존). 이름공간은 이름 문자열 그대로 둔다.

#[derive(Debug, Clone, PartialEq)]
pub enum XNode {
    El(El),
    /// 이스케이프된 원문 글자
    Text(String),
    /// 주석·CDATA·처리 명령처럼 해석하지 않고 그대로 되쓰는 조각
    Raw(String),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct El {
    pub name: String,
    /// (이름, 이스케이프된 원문 값)
    pub attrs: Vec<(String, String)>,
    pub kids: Vec<XNode>,
}

/// `x:row` → `row`
pub fn local(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

pub fn escape(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            _ => o.push(c),
        }
    }
    o
}

/// 이스케이프된 원문 → 글자(`&amp;` `&#N;` `&#xN;` …).
pub fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        o.push_str(&rest[..p]);
        rest = &rest[p..];
        if let Some(e) = rest.find(';') {
            let ent = &rest[1..e];
            let rep = match ent {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
                _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                _ => None,
            };
            if let Some(c) = rep {
                o.push(c);
                rest = &rest[e + 1..];
                continue;
            }
        }
        o.push('&');
        rest = &rest[1..];
    }
    o.push_str(rest);
    o
}

impl El {
    pub fn new(name: &str) -> El {
        El { name: name.to_string(), attrs: vec![], kids: vec![] }
    }

    pub fn with_attr(mut self, k: &str, v: &str) -> El {
        self.set_attr(k, v);
        self
    }

    /// 값은 글자(이스케이프 전)로 준다.
    pub fn set_attr(&mut self, k: &str, v: &str) {
        let raw = escape(v);
        match self.attrs.iter_mut().find(|(n, _)| n == k) {
            Some(a) => a.1 = raw,
            None => self.attrs.push((k.to_string(), raw)),
        }
    }

    pub fn remove_attr(&mut self, k: &str) {
        self.attrs.retain(|(n, _)| n != k);
    }

    /// 속성 값(이스케이프를 푼 글자)
    pub fn attr(&self, k: &str) -> Option<String> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| unescape(v))
    }

    pub fn attr_raw(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    pub fn is(&self, name: &str) -> bool {
        local(&self.name) == name
    }

    pub fn child(&self, name: &str) -> Option<&El> {
        self.kids.iter().find_map(|k| match k {
            XNode::El(e) if e.is(name) => Some(e),
            _ => None,
        })
    }

    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a El> + 'a {
        self.kids.iter().filter_map(move |k| match k {
            XNode::El(e) if e.is(name) => Some(e),
            _ => None,
        })
    }

    /// 글자 자식들을 이어 붙인 글자(이스케이프 푼 것). 요소 안 요소는 따라가지 않는다.
    pub fn text(&self) -> String {
        let mut raw = String::new();
        for k in &self.kids {
            if let XNode::Text(t) = k {
                raw.push_str(t);
            }
        }
        unescape(&raw)
    }

    pub fn set_text(&mut self, text: &str) {
        self.kids = vec![XNode::Text(escape(text))];
    }

    pub fn push(&mut self, e: El) {
        self.kids.push(XNode::El(e));
    }

    pub fn write(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for (k, v) in &self.attrs {
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            out.push_str(v);
            out.push('"');
        }
        if self.kids.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        for k in &self.kids {
            match k {
                XNode::El(e) => e.write(out),
                XNode::Text(t) | XNode::Raw(t) => out.push_str(t),
            }
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }
}

/// 문서 하나 — 머리(`<?xml …?>` 같은 것)와 뿌리 요소. 뿌리 뒤 주석은 끝에 붙인다.
#[derive(Debug, Clone)]
pub struct Doc {
    pub prolog: String,
    pub root: El,
    pub epilog: String,
}

impl std::fmt::Display for Doc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut o = String::new();
        o.push_str(&self.prolog);
        self.root.write(&mut o);
        o.push_str(&self.epilog);
        f.write_str(&o)
    }
}

pub fn parse(src: &str) -> Result<Doc, String> {
    let b = src.as_bytes();
    let mut i = 0;
    // 선택적 BOM
    if src.starts_with('\u{feff}') {
        i = 3;
    }
    let mut prolog = String::new();
    let mut stack: Vec<El> = Vec::new();
    let mut root: Option<El> = None;
    let mut epilog = String::new();
    let n = b.len();
    while i < n {
        if b[i] == b'<' {
            let rest = &src[i..];
            if rest.starts_with("<!--") {
                let e = rest.find("-->").ok_or("주석이 닫히지 않음")? + 3;
                push_raw(&mut stack, &root, &mut prolog, &mut epilog, &rest[..e]);
                i += e;
            } else if rest.starts_with("<![CDATA[") {
                let e = rest.find("]]>").ok_or("CDATA 가 닫히지 않음")? + 3;
                push_raw(&mut stack, &root, &mut prolog, &mut epilog, &rest[..e]);
                i += e;
            } else if rest.starts_with("<?") {
                let e = rest.find("?>").ok_or("처리 명령이 닫히지 않음")? + 2;
                push_raw(&mut stack, &root, &mut prolog, &mut epilog, &rest[..e]);
                i += e;
            } else if rest.starts_with("<!") {
                // DOCTYPE — 대괄호 안 내부 부분이 있어도 닫는 `>` 까지(대괄호 균형)
                let mut depth = 0i32;
                let mut e = 0;
                for (k, c) in rest.char_indices() {
                    match c {
                        '[' => depth += 1,
                        ']' => depth -= 1,
                        '>' if depth <= 0 => {
                            e = k + 1;
                            break;
                        }
                        _ => {}
                    }
                }
                if e == 0 {
                    return Err("DOCTYPE 이 닫히지 않음".into());
                }
                push_raw(&mut stack, &root, &mut prolog, &mut epilog, &rest[..e]);
                i += e;
            } else if rest.starts_with("</") {
                let e = rest.find('>').ok_or("닫는 태그가 닫히지 않음")?;
                let name = rest[2..e].trim();
                let el = stack.pop().ok_or("짝 없는 닫는 태그")?;
                if el.name != name {
                    return Err(format!("태그 짝이 안 맞음: <{}> … </{}>", el.name, name));
                }
                match stack.last_mut() {
                    Some(p) => p.kids.push(XNode::El(el)),
                    None => root = Some(el),
                }
                i += e + 1;
            } else {
                // 여는 태그 — 속성 값 안의 `>` 를 건너뛰며 끝을 찾는다
                let (el, self_close, used) = parse_open(rest)?;
                i += used;
                if self_close {
                    match stack.last_mut() {
                        Some(p) => p.kids.push(XNode::El(el)),
                        None => root = Some(el),
                    }
                } else {
                    stack.push(el);
                }
            }
        } else {
            let e = src[i..].find('<').map(|p| i + p).unwrap_or(n);
            let text = &src[i..e];
            if let Some(p) = stack.last_mut() {
                p.kids.push(XNode::Text(text.to_string()));
            } else if root.is_none() {
                prolog.push_str(text);
            } else {
                epilog.push_str(text);
            }
            i = e;
        }
    }
    if !stack.is_empty() {
        return Err("닫히지 않은 태그가 있음".into());
    }
    Ok(Doc { prolog, root: root.ok_or("뿌리 요소가 없음")?, epilog })
}

fn push_raw(stack: &mut [El], root: &Option<El>, prolog: &mut String, epilog: &mut String, raw: &str) {
    if let Some(p) = stack.last_mut() {
        p.kids.push(XNode::Raw(raw.to_string()));
    } else if root.is_none() {
        prolog.push_str(raw);
    } else {
        epilog.push_str(raw);
    }
}

/// `<name a="v" …>` 또는 `<name …/>` 한 개 → (요소, 자기 닫힘?, 쓴 바이트 수)
fn parse_open(rest: &str) -> Result<(El, bool, usize), String> {
    let b = rest.as_bytes();
    let mut i = 1;
    let start = i;
    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    let mut el = El::new(&rest[start..i]);
    loop {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= b.len() {
            return Err("여는 태그가 닫히지 않음".into());
        }
        if b[i] == b'>' {
            return Ok((el, false, i + 1));
        }
        if b[i] == b'/' {
            if b.get(i + 1) == Some(&b'>') {
                return Ok((el, true, i + 2));
            }
            return Err("태그 모양이 이상함".into());
        }
        let ks = i;
        while i < b.len() && b[i] != b'=' && !b[i].is_ascii_whitespace() && b[i] != b'>' {
            i += 1;
        }
        let key = rest[ks..i].to_string();
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if b.get(i) != Some(&b'=') {
            return Err(format!("속성 {key} 에 값이 없음"));
        }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        let q = *b.get(i).ok_or("속성 값이 끊김")?;
        if q != b'"' && q != b'\'' {
            return Err(format!("속성 {key} 값에 따옴표가 없음"));
        }
        i += 1;
        let vs = i;
        while i < b.len() && b[i] != q {
            i += 1;
        }
        if i >= b.len() {
            return Err("속성 값이 닫히지 않음".into());
        }
        let val = &rest[vs..i];
        // 작은따옴표로 적힌 값은 큰따옴표 값으로 바꿔 담는다(`"` 가 들어 있으면 이스케이프)
        let raw = if q == b'"' { val.to_string() } else { val.replace('"', "&quot;") };
        el.attrs.push((key, raw));
        i += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_keeps_text_and_attrs() {
        let src = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n<a x=\"1&amp;2\"><b/><c> 가 &lt; 나 </c><!-- 주석 --></a>";
        let d = parse(src).unwrap();
        assert_eq!(d.to_string(), src);
        assert_eq!(d.root.attr("x").unwrap(), "1&2");
        assert_eq!(d.root.child("c").unwrap().text(), " 가 < 나 ");
    }

    #[test]
    fn single_quote_attr_and_errors() {
        let d = parse("<a k='v\"w'/>").unwrap();
        assert_eq!(d.root.attr("k").unwrap(), "v\"w");
        assert!(parse("<a><b></a>").is_err());
        assert!(parse("<a>").is_err());
    }

    #[test]
    fn unescape_numeric() {
        assert_eq!(unescape("a&#65;&#x42;&bogus;"), "aAB&bogus;");
    }
}
