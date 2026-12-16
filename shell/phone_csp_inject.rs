//! 폰(안드로이드) 앱 화면 HTML 에 문서별 CSP `<meta>` 를 넣는 순수 함수(R0748 결함 찾기 1회차) — build.rs 와 lib.rs 시험이 같은 파일을 쓴다(`#[path]`).
//! 안드로이드 앱 프로토콜은 모든 문서에 헤더 CSP(합집합) 하나만 주므로, 앱 화면마다 meta 로 좁힌다. 주석 안의 `<head>`·`<meta` 글자는 세지 않는다.

/// 주석(`<!-- … -->`)을 같은 바이트 길이의 공백으로 바꾼 사본 — 글자 위치가 원본과 같아 찾은 자리를 그대로 쓸 수 있다
fn blank_comments(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(s) = rest.find("<!--") {
        out.push_str(&rest[..s]);
        let after = &rest[s..];
        let end = after.find("-->").map_or(after.len(), |e| e + 3);
        for c in after[..end].chars() {
            out.extend(std::iter::repeat_n(if c == '\n' { '\n' } else { ' ' }, c.len_utf8())); // 바이트 수를 지켜야 찾은 자리를 원본에 그대로 쓴다
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// 주석 밖에 CSP `<meta http-equiv>` 태그가 있나(태그 단위로 본다 — 속성 순서·따옴표·대소문자 무관)
pub fn has_csp_meta(html: &str) -> bool {
    let plain = blank_comments(html).to_ascii_lowercase();
    plain.match_indices("<meta").any(|(i, _)| {
        let tag = &plain[i..plain[i..].find('>').map_or(plain.len(), |e| i + e)];
        tag.contains("http-equiv") && tag.contains("content-security-policy")
    })
}

/// CSP meta 를 `<head>` 바로 뒤에 넣은 새 글. 이미 있으면 `Ok(None)`, `<head>` 가 없으면 `Err`.
pub fn with_csp_meta(html: &str, csp: &str) -> Result<Option<String>, String> {
    if has_csp_meta(html) {
        return Ok(None);
    }
    let plain = blank_comments(html).to_ascii_lowercase();
    let open = plain.match_indices("<head").map(|(i, _)| i).find(|&i| matches!(plain.as_bytes().get(i + 5), Some(b'>' | b' ' | b'\t' | b'\r' | b'\n'))).ok_or("<head> 없음")?;
    let at = open + plain[open..].find('>').ok_or("<head> 태그가 닫히지 않음")? + 1;
    let meta = format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{csp}\">");
    Ok(Some(format!("{}\n{meta}{}", &html[..at], &html[at..])))
}
