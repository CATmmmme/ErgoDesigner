//! 수식 영역: 지문 = source, 이름 = 문장·조각 의존 추출(grammar.md §7 같은 추출 계약).
use pad_parse::{Kind, Name, deps, parse};
use std::borrow::Cow;

pub fn signature(source: &str) -> Cow<'_, str> {
    Cow::Borrowed(source)
}

/// `(정의, 읽음)`. 문장 먼저, 안 되면 식 조각(resolve 와 같은 순서). 못 읽는 글은 둘 다 빈 목록. 읽음 = 사용 이름 + 호출 이름.
pub fn names(source: &str, is_unit: &dyn Fn(&str) -> bool) -> (Vec<String>, Vec<String>) {
    let Ok(parsed) = parse(source, Kind::Statement).or_else(|e| parse(source, Kind::Fragment).map_err(|_| e)) else {
        return Default::default();
    };
    let d = deps(&parsed, &|n: &Name| is_unit(&n.to_string()));
    let text = |names: &[Name]| names.iter().map(Name::to_string).collect::<Vec<_>>();
    let mut reads = text(&d.uses);
    for call in text(&d.calls) {
        if !reads.contains(&call) {
            reads.push(call);
        }
    }
    (text(&d.defines), reads)
}
