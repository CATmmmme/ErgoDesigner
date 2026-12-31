//! 계산기 팩이 만든 카드·계산서 영역 `calcdoc`(파일 판 1.13, R0768): 계산에 들지 않는 정적 영역이다 — 이름을 정의하지도 읽지도 않는다.
//! 설계 원본: Odyssey `work/engineer/ergodesigner/팩-화면-설계.md` 4단계. 팩이 조각(`card`·`report`)을 완성해 주고 앱은 그리기만 하므로 팩이 없어도 보인다.
//!
//! 영역 객체의 키: `v`(1) · `title`(계산 이름) · `label`(계산기 이름) · `source`(`{tool, calc_id, format, state}` — `state` 는 앱이 해석하지 않는다) ·
//! `card`·`report`(조각 배열) · `pack`(팩 이름과 판) · `saved_at`. 조각의 모르는 칸은 무시하고, 모르는 종류는 `alt` 글로 보인다.
use super::RawSpec;
use serde_json::{Map, Value as Json};

pub type Spec = RawSpec;

/// 영역 객체에서 이 종류가 가져가는 키(순서 = 새 영역을 쓸 때의 순서).
pub const KEYS: &[&str] = &["v", "title", "label", "source", "card", "report", "pack", "saved_at"];

/// 영역 하나의 값(JSON 글) 합계 상한.
pub const MAX_BYTES: usize = 512 * 1024;
/// 제목·이름표 글자 수. 계산 파일의 이름 상한(200자)과 같다.
const MAX_SHORT: usize = 200;
/// 아래 다섯은 제안값(설계 4단계 '한도').
pub const MAX_CARD: usize = 30;
pub const MAX_REPORT: usize = 1000;
pub const MAX_TEXT: usize = 20_000;
pub const MAX_COLS: usize = 12;
pub const MAX_ROWS: usize = 500;
pub const MAX_SVG: usize = 200 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Ok,
    Warn,
    Error,
    /// 확정 전
    Draft,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub sup: bool,
    pub sub: bool,
}

/// 글: 문자열 하나 또는 토막 배열 `[{t, b, sup, sub}]`.
pub type Rich = Vec<Run>;

/// 이어 붙인 글(꾸밈 없이).
pub fn plain(rich: &[Run]) -> String {
    rich.iter().map(|r| r.text.as_str()).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    pub text: Rich,
    pub tone: Tone,
    pub strong: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    pub label: Rich,
    pub text: Rich,
    pub note: Rich,
    pub tone: Tone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Piece {
    Head { text: Rich, level: u8 },
    Text { text: Rich, tone: Tone },
    Key { label: Rich, text: Rich, badge: Option<(Rich, Tone)>, note: Rich },
    Facts(Vec<Fact>),
    /// `cols` = 열 이름과 오른쪽 맞춤.
    Table { cols: Vec<(Rich, bool)>, rows: Vec<Vec<Cell>> },
    List { title: Rich, items: Vec<Rich>, fold: bool },
    Step { name: Rich, reference: String, expr: String, result: Rich, tone: Tone },
    Fig { svg: String, caption: Rich },
    Page,
    /// 이 앱이 모르는 종류 — `alt` 글로 보이고 그렇다는 표시를 남긴다.
    Other { kind: String, alt: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalcDoc {
    pub title: String,
    pub label: String,
    pub source: Map<String, Json>,
    pub card: Vec<Piece>,
    pub report: Vec<Piece>,
    pub pack: String,
    pub saved_at: String,
}

impl CalcDoc {
    /// 이 앱이 못 그리는 조각의 수(카드·계산서 가운데 하나).
    pub fn unknown(pieces: &[Piece]) -> usize {
        pieces.iter().filter(|p| matches!(p, Piece::Other { .. })).count()
    }
}

pub fn signature(spec: &Spec) -> String {
    format!("{spec:?}")
}

pub fn defines(_: &Spec) -> Vec<String> {
    Vec::new()
}

pub fn reads(_: &Spec) -> Vec<String> {
    Vec::new()
}

fn string(v: &Json, what: &str) -> Result<String, String> {
    match v {
        Json::Null => Ok(String::new()),
        Json::String(s) if s.chars().count() <= MAX_TEXT => Ok(s.clone()),
        Json::String(_) => Err(format!("{what} 이 너무 깁니다(최대 {MAX_TEXT}자)")),
        _ => Err(format!("{what} 은 글이어야 합니다")),
    }
}

fn rich(v: &Json, what: &str) -> Result<Rich, String> {
    let Json::Array(runs) = v else {
        let text = string(v, what)?;
        return Ok(if text.is_empty() { Vec::new() } else { vec![Run { text, ..Run::default() }] });
    };
    let mut out = Vec::with_capacity(runs.len());
    let mut size = 0;
    for r in runs {
        if !r.is_object() {
            return Err(format!("{what} 의 토막은 {{t}} 객체여야 합니다"));
        }
        let text = string(&r["t"], what)?;
        size += text.chars().count();
        if size > MAX_TEXT {
            return Err(format!("{what} 이 너무 깁니다(최대 {MAX_TEXT}자)"));
        }
        let on = |k: &str| r[k] == true;
        out.push(Run { text, bold: on("b"), sup: on("sup"), sub: on("sub") });
    }
    Ok(out)
}

/// 비면 안 되는 글.
fn needed(v: &Json, what: &str) -> Result<Rich, String> {
    let r = rich(v, what)?;
    if plain(&r).trim().is_empty() { Err(format!("{what} 이 비었습니다")) } else { Ok(r) }
}

/// 모르는 값은 색 없이 그린다 — 뜻은 글에도 적히므로 잃는 것이 없다.
fn tone(v: &Json) -> Tone {
    match v.as_str() {
        Some("ok") => Tone::Ok,
        Some("warn") => Tone::Warn,
        Some("error") => Tone::Error,
        Some("draft") => Tone::Draft,
        _ => Tone::Plain,
    }
}

fn array<'a>(v: &'a Json, what: &str, max: usize) -> Result<&'a [Json], String> {
    let a = v.as_array().ok_or_else(|| format!("{what} 은 배열이어야 합니다"))?;
    if a.len() > max {
        return Err(format!("{what} 이 너무 많습니다({}개, 최대 {max}개)", a.len()));
    }
    Ok(a)
}

fn piece(p: &Json) -> Result<Piece, String> {
    let kind = p["k"].as_str().ok_or("조각에 종류 'k' 가 없습니다")?;
    Ok(match kind {
        "head" => Piece::Head { text: needed(&p["text"], "제목")?, level: if p["level"] == 2 { 2 } else { 1 } },
        "text" => Piece::Text { text: needed(&p["text"], "글")?, tone: tone(&p["tone"]) },
        "key" => Piece::Key {
            label: rich(&p["label"], "이름표")?,
            text: needed(&p["text"], "큰 값")?,
            badge: match &p["badge"] {
                Json::Null => None,
                b => Some((needed(&b["text"], "표시")?, tone(&b["tone"]))),
            },
            note: rich(&p["note"], "덧글")?,
        },
        "facts" => Piece::Facts(
            array(&p["items"], "항목", MAX_ROWS)?
                .iter()
                .map(|f| Ok(Fact { label: needed(&f["label"], "항목 이름")?, text: rich(&f["text"], "항목 값")?, note: rich(&f["note"], "덧글")?, tone: tone(&f["tone"]) }))
                .collect::<Result<_, String>>()?,
        ),
        "table" => {
            let cols = array(&p["cols"], "표의 열", MAX_COLS)?
                .iter()
                .map(|c| if c.is_object() { Ok((rich(&c["text"], "열 이름")?, c["align"] == "right")) } else { Ok((rich(c, "열 이름")?, false)) })
                .collect::<Result<Vec<_>, String>>()?;
            if cols.is_empty() {
                return Err("표에 열이 없습니다".into());
            }
            let mut rows = Vec::new();
            for (i, r) in array(&p["rows"], "표의 줄", MAX_ROWS)?.iter().enumerate() {
                let cells = array(r, "표의 칸", MAX_COLS)?;
                if cells.len() != cols.len() {
                    return Err(format!("표의 {}번째 줄이 {}칸입니다(열 {}개)", i + 1, cells.len(), cols.len()));
                }
                rows.push(
                    cells
                        .iter()
                        .map(|c| if c.is_object() { Ok(Cell { text: rich(&c["text"], "표의 칸")?, tone: tone(&c["tone"]), strong: c["strong"] == true }) } else { Ok(Cell { text: rich(c, "표의 칸")?, ..Cell::default() }) })
                        .collect::<Result<Vec<_>, String>>()?,
                );
            }
            Piece::Table { cols, rows }
        }
        "list" => Piece::List {
            title: rich(&p["title"], "목록 제목")?,
            items: array(&p["items"], "목록", MAX_ROWS)?.iter().map(|t| needed(t, "목록의 글")).collect::<Result<_, String>>()?,
            fold: p["fold"] == true,
        },
        "step" => Piece::Step {
            name: needed(&p["name"], "단계 이름")?,
            reference: string(&p["ref"], "근거")?,
            expr: string(&p["expr"], "식")?,
            result: rich(&p["result"], "결과")?,
            tone: tone(&p["tone"]),
        },
        "fig" => {
            let svg = p["svg"].as_str().ok_or("그림에 svg 가 없습니다")?;
            if svg.len() > MAX_SVG {
                return Err(format!("그림이 너무 큽니다(최대 {MAX_SVG} 바이트)"));
            }
            Piece::Fig { svg: svg.into(), caption: needed(&p["caption"], "그림 설명")? }
        }
        "page" => Piece::Page,
        other => {
            let alt = string(&p["alt"], "대신 보일 글")?;
            if alt.trim().is_empty() {
                return Err(format!("이 앱이 모르는 조각 '{other}' 에 대신 보일 글이 없습니다"));
            }
            Piece::Other { kind: other.into(), alt }
        }
    })
}

/// 모양·크기 검사를 하며 읽는다.
pub fn parse(spec: &Spec) -> Result<CalcDoc, String> {
    spec.check(KEYS)?;
    if spec.fields.iter().map(|(_, v)| v.len()).sum::<usize>() > MAX_BYTES {
        return Err(format!("계산서가 너무 큽니다(최대 {MAX_BYTES} 바이트)"));
    }
    let value = |key: &str| spec.get(key).and_then(|v| serde_json::from_str::<Json>(v).ok()).unwrap_or(Json::Null);
    if value("v") != 1 {
        return Err("계산서의 'v' 는 1 이어야 합니다".into());
    }
    let text = |key: &str| match value(key) {
        Json::String(s) if s.chars().count() <= MAX_SHORT => Ok(s),
        _ => Err(format!("계산서의 '{key}' 는 {MAX_SHORT}자 이하 글이어야 합니다")),
    };
    let pieces = |key: &str, max: usize| -> Result<Vec<Piece>, String> {
        let v = value(key);
        let list = array(&v, key, max)?;
        if list.is_empty() {
            return Err(format!("계산서의 '{key}' 가 비었습니다"));
        }
        list.iter().enumerate().map(|(i, p)| piece(p).map_err(|e| format!("{key} {}번째 조각: {e}", i + 1))).collect()
    };
    let Json::Object(source) = value("source") else { return Err("계산서의 'source' 는 객체여야 합니다".into()) };
    if source.get("tool").and_then(Json::as_str).is_none_or(str::is_empty) || source.get("format").and_then(Json::as_u64).is_none() {
        return Err("계산서의 'source' 에 도구(tool)와 자료 판(format)이 있어야 합니다".into());
    }
    Ok(CalcDoc {
        title: text("title")?,
        label: text("label")?,
        source,
        card: pieces("card", MAX_CARD)?,
        report: pieces("report", MAX_REPORT)?,
        pack: text("pack")?,
        saved_at: text("saved_at")?,
    })
}

/// 새로 쓰는 편집의 검사. 그림은 화면·내보내기가 똑같이 보이도록 문서 그림과 같은 검사(`svg_check`)를 지난 것만 받는다.
pub fn check(spec: &Spec) -> Result<(), String> {
    let c = parse(spec)?;
    for p in c.card.iter().chain(&c.report) {
        if let Piece::Fig { svg, .. } = p {
            super::cite::svg_check(svg).map_err(|e| format!("그림: {e}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn spec(change: impl FnOnce(&mut Json)) -> Spec {
        let mut v = json!({
            "v": 1, "title": "표본", "label": "표본 계산기", "pack": "PACK v0", "saved_at": "2026-12-30 09:00",
            "source": {"tool": "sample", "calc_id": "", "format": 1, "state": {"x": 1}},
            "card": [{"k": "key", "text": "표본 15", "badge": {"text": "합격", "tone": "ok"}}],
            "report": [{"k": "head", "text": "계산서"}],
        });
        change(&mut v);
        let Json::Object(o) = v else { return Spec::default() };
        Spec { fields: o.into_iter().map(|(k, v)| (k, v.to_string())).collect() }
    }

    fn report(p: Json) -> Result<Vec<Piece>, String> {
        parse(&spec(|v| v["report"] = json!([p]))).map(|c| c.report)
    }

    #[test]
    fn all_nine_pieces_are_read_and_unknown_fields_are_ignored() {
        let all = json!([
            {"k": "head", "text": "제목", "level": 2, "나중칸": 1},
            {"k": "text", "text": [{"t": "C"}, {"t": "0", "sub": true}], "tone": "warn"},
            {"k": "key", "label": "주문 형번", "text": "A15", "note": "2세트"},
            {"k": "facts", "items": [{"label": "수명", "text": "10 h", "note": "기준 없음", "tone": "draft"}]},
            {"k": "table", "cols": ["블록", {"text": "가속", "align": "right"}], "rows": [["P1", {"text": "80.9", "strong": true}]]},
            {"k": "list", "title": "주의", "items": ["하나"], "fold": true},
            {"k": "step", "name": "가속도", "ref": "A1-0", "expr": "a = V / t", "result": "5"},
            {"k": "fig", "svg": "<svg/>", "caption": "배치"},
            {"k": "page"},
        ]);
        let got = parse(&spec(|v| v["report"] = all)).map(|c| c.report).unwrap_or_default();
        assert_eq!(got.len(), 9);
        assert_eq!(CalcDoc::unknown(&got), 0);
        assert!(matches!(&got[1], Piece::Text { text, tone: Tone::Warn } if plain(text) == "C0" && text[1].sub));
        assert!(matches!(&got[4], Piece::Table { cols, rows } if cols[1].1 && rows[0][1].strong));
    }

    #[test]
    fn a_later_kind_is_kept_as_its_alt_text_and_refused_without_one() {
        let got = report(json!({"k": "model3d", "alt": "3D 그림 자리"})).unwrap_or_default();
        assert_eq!(got, vec![Piece::Other { kind: "model3d".into(), alt: "3D 그림 자리".into() }]);
        assert!(report(json!({"k": "model3d"})).is_err_and(|e| e.contains("model3d")));
    }

    #[test]
    fn regression_a_200_letter_name_fits_and_new_figures_pass_the_document_check() {
        assert!(parse(&spec(|v| v["title"] = json!("가".repeat(200)))).is_ok());
        assert!(parse(&spec(|v| v["title"] = json!("가".repeat(201)))).is_err());
        let fig = |svg: &str| spec(|v| v["report"] = json!([{"k": "fig", "svg": svg, "caption": "배치"}]));
        assert!(check(&fig(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1 1"><path d="M0 0L1 1"/></svg>"#)).is_ok());
        assert!(check(&fig("<svg><script>1</script></svg>")).is_err_and(|e| e.contains("그림")));
        assert!(parse(&fig("<svg><style/></svg>")).is_ok(), "이미 든 문서는 연다");
    }

    #[test]
    fn shapes_and_limits_are_checked_with_a_reason() {
        for (name, p) in [
            ("종류 없음", json!({"text": "글"})),
            ("빈 글", json!({"k": "text", "text": " "})),
            ("긴 글", json!({"k": "text", "text": "가".repeat(MAX_TEXT + 1)})),
            ("칸 수", json!({"k": "table", "cols": ["a", "b"], "rows": [["1"]]})),
            ("열 많음", json!({"k": "table", "cols": vec!["a"; MAX_COLS + 1], "rows": []})),
            ("줄 많음", json!({"k": "table", "cols": ["a"], "rows": vec![["1"]; MAX_ROWS + 1]})),
            ("그림 큼", json!({"k": "fig", "caption": "c", "svg": "a".repeat(MAX_SVG + 1)})),
            ("글이 수", json!({"k": "text", "text": 3})),
        ] {
            assert!(report(p).is_err(), "{name}");
        }
        assert!(parse(&spec(|v| v["card"] = json!(vec![json!({"k": "page"}); MAX_CARD + 1]))).is_err());
        assert!(parse(&spec(|v| v["report"] = json!(vec![json!({"k": "page"}); MAX_REPORT + 1]))).is_err());
        assert!(parse(&spec(|v| v["card"] = json!([]))).is_err());
        assert!(parse(&spec(|v| v["source"] = json!({"tool": "sample"}))).is_err());
        assert!(parse(&spec(|v| v["source"]["state"] = json!("a".repeat(MAX_BYTES)))).is_err());
        assert!(parse(&spec(|v| v["v"] = json!(2))).is_err());
    }
}
