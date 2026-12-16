//! `.mcdx`(Mathcad Prime) 안전 열기 → 단계 섹션 하나·참조 묶기·변환 보고서(W7-7 P5-MC1, 규칙서 docs/mcdx-import.md).
//!
//! - 파일을 쓰지 않고 임시 폴더에 풀지 않는다. zip·XML 한도는 `safe`(§8, 모두 `[AI 제안]`).
//! - 영역을 `(top, left, 파일 순서)` 로 정렬해 단계 섹션(`sequential`) 하나에 넣는다. 결과(`result.xml`)는 읽지 않는다 — 패드가 다시 계산한다.
//! - 못 옮기는 영역은 글 영역으로 대체하고 손실 코드(§6)를 보고서에 올린다. 참조 묶음 `binds` 는 보고서에만 싣는다(문서 모델·`.odpad` 불변, MC2 가 정함).
//! - 원본 좌표는 문서에 넣지 않는다(문서 모델에 칸이 없다) — 순서는 정렬 결과로만 남는다 `[AI 제안]`.
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fmt,
};

use pad_core::{Document, Region, RegionBody, Section, SectionKind};
use pad_parse::{Kind, Name, Source, Stmt, Target};
use pad_units::UnitTable;
use serde_json::json;

mod convert;
mod safe;

use convert::{Cx, NS_WS};
use safe::{El, Kid, Package, parse_xml};

pub use safe::{MAX_ATTRS, MAX_DEPTH, MAX_ELEMENTS, MAX_ENTRIES, MAX_ENTRY_BYTES, MAX_NS, MAX_RATIO, MAX_TEXT, MAX_TOTAL_BYTES, RATIO_FLOOR};

/// 열기 오류. 코드: `mcdx_unsafe_zip`·`mcdx_unsafe_xml`·`mcdx_no_worksheet`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct McdxError {
    pub code: &'static str,
    pub message: String,
}

impl fmt::Display for McdxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for McdxError {}

/// 변환 보고서 한 줄(§6): 코드·영역 id·원본 위치(left, top)·설명. 문서 전체 항목은 영역 id 가 빈 글, 위치 0.
#[derive(Clone, Debug, PartialEq)]
pub struct Loss {
    pub code: &'static str,
    pub region: String,
    pub left: f64,
    pub top: f64,
    pub message: String,
}

/// 변환 보고서. 손실이 0건이어도 만든다.
/// `regions` = 가져온 문서 영역 수(설정 영역 제외), `definitions` = `:=`·`≡` 정의 영역 수, `redefinitions` = 이미 지역 정의된 이름을 다시 정의한 영역 수,
/// `globals` = `≡` 영역 수. `binds[영역 id][이름]` = 그 이름이 묶인 정의 영역 id(§3.1).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub regions: usize,
    pub definitions: usize,
    pub redefinitions: usize,
    pub globals: usize,
    pub items: Vec<Loss>,
    pub binds: BTreeMap<String, BTreeMap<String, String>>,
}

#[derive(Clone, Debug)]
pub struct Imported {
    pub doc: Document,
    pub report: Report,
}

const NS_CALC: &str = "http://schemas.ptc.com/mathcad/settings/calculation10";
const WORKSHEET_PART: &str = "mathcad/worksheet.xml";
const CALC_PART: &str = "mathcad/settings/calculation.xml";

fn no_worksheet(message: &str) -> McdxError {
    McdxError { code: "mcdx_no_worksheet", message: message.into() }
}

/// `.mcdx` 바이트를 안전하게 열어 패드 문서와 변환 보고서로 바꾼다. 어떤 입력에도 panic 하지 않는다.
pub fn import(bytes: &[u8]) -> Result<Imported, McdxError> {
    let mut pkg = Package::open(bytes)?;
    let part = worksheet_part(&mut pkg)?;
    let data = pkg.read(&part)?.ok_or_else(|| no_worksheet("worksheet 부품을 읽을 수 없음"))?;
    let root = parse_xml(&data)?;
    if !root.is(NS_WS, "worksheet") {
        return Err(no_worksheet("worksheet 루트(worksheet50)가 아님"));
    }
    let settings = pkg.read(CALC_PART)?.map(|d| parse_xml(&d)).transpose()?;
    Ok(build(&root, settings.as_ref()))
}

/// 관계(`_rels/.rels`)에서 Target 이 worksheet 인 것을 찾고(같은 Type 이 header·footer 와 셋이라 Type 으로는 못 고른다 — 노트 §1), 못 찾으면 알려진 이름을 한 번 더 본다.
/// 외부 관계(`TargetMode="External"`)는 따라가지 않는다.
fn worksheet_part(pkg: &mut Package) -> Result<String, McdxError> {
    if let Some(rels) = pkg.read("_rels/.rels")? {
        let rels = parse_xml(&rels)?;
        for r in rels.els().filter(|r| r.name == "Relationship" && r.attr("TargetMode") != Some("External")) {
            let target = r.attr("Target").unwrap_or("").trim_start_matches('/');
            if (target == "worksheet.xml" || target.ends_with("/worksheet.xml")) && pkg.has(target) {
                return Ok(target.to_owned());
            }
        }
    }
    if pkg.has(WORKSHEET_PART) { Ok(WORKSHEET_PART.into()) } else { Err(no_worksheet("worksheet.xml 부품이 없음")) }
}

/// 영역 하나(정렬 전). `body: None` = 영역을 만들지 않고 보고만 한다(쪽 나눔·Area 껍데기).
struct Built {
    top: f64,
    left: f64,
    order: usize,
    rid: String,
    body: Option<RegionBody>,
    calc_on: bool,
    stmt: Option<Source>,
    losses: Vec<(&'static str, String)>,
    unknown_units: Vec<String>,
    unit_labels: Vec<String>,
    settings: bool,
}

fn num(r: &El, key: &str) -> f64 {
    r.attr(key).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(0.0)
}

/// 못 옮긴 영역 대신 두는 글 영역(§6): '가져오지 못함' 표지 + 원문 요약.
fn replaced(code: &str, label: &str, detail: &str) -> RegionBody {
    let mut text = format!("[가져오지 못함 {code}] {label}");
    if !detail.is_empty() {
        text.push_str(": ");
        text.extend(detail.chars().take(200));
    }
    RegionBody::Text(prose(&[text]))
}

/// ProseMirror JSON(문단만).
fn prose(paragraphs: &[String]) -> String {
    let content: Vec<_> = paragraphs
        .iter()
        .map(|p| if p.is_empty() { json!({"type": "paragraph"}) } else { json!({"type": "paragraph", "content": [{"type": "text", "text": p}]}) })
        .collect();
    json!({"type": "doc", "content": content}).to_string()
}

/// 인라인 `FlowDocument`(XAML) 글만 문단으로 모은다. 글 말고 서식이 있었으면 두 번째 값이 참.
fn flow_paragraphs(fd: &El) -> (Vec<String>, bool) {
    fn walk(e: &El, cur: &mut String, paras: &mut Vec<String>, formatted: &mut bool) {
        let flush = |cur: &mut String, paras: &mut Vec<String>| {
            if !cur.trim().is_empty() {
                paras.push(std::mem::take(cur));
            }
            cur.clear();
        };
        for k in &e.kids {
            match k {
                Kid::Text(t) => cur.push_str(t),
                Kid::El(c) => match c.name.as_str() {
                    "Paragraph" => {
                        flush(cur, paras);
                        *formatted |= !c.attrs.is_empty();
                        walk(c, cur, paras, formatted);
                        flush(cur, paras);
                    }
                    "LineBreak" => flush(cur, paras),
                    "Run" | "Span" | "Section" => {
                        *formatted |= c.attrs.iter().any(|(k, _)| k != "space");
                        walk(c, cur, paras, formatted);
                    }
                    _ => {
                        *formatted = true;
                        walk(c, cur, paras, formatted);
                    }
                },
            }
        }
    }
    let (mut cur, mut paras, mut formatted) = (String::new(), Vec::new(), false);
    walk(fd, &mut cur, &mut paras, &mut formatted);
    if !cur.trim().is_empty() {
        paras.push(cur);
    }
    (paras, formatted)
}

fn collect(regions: &El, dx: f64, dy: f64, out: &mut Vec<Built>, cx: &mut Cx) {
    for r in regions.els().filter(|r| r.is(NS_WS, "region")) {
        let (top, left) = (num(r, "top") + dy, num(r, "left") + dx);
        let mut b = Built {
            top,
            left,
            order: out.len(),
            rid: r.attr("region-id").map_or_else(|| format!("_{}", out.len()), |v| v.to_owned()),
            body: None,
            calc_on: true,
            stmt: None,
            losses: Vec::new(),
            unknown_units: Vec::new(),
            unit_labels: Vec::new(),
            settings: false,
        };
        let Some(c) = r.els().next() else { continue };
        // 영역 본문은 첫 자식 하나만 읽는다 — 남는 요소를 말없이 버리지 않는다(Z1).
        let extra = r.els().nth(1).map(|x| x.name.clone());
        let known = &*c.ns == NS_WS;
        match (known, c.name.as_str()) {
            (true, "math") => {
                cx.notes.clear();
                cx.unknown_units.clear();
                cx.unit_labels.clear();
                let converted = match &extra {
                    Some(x) => Err(convert::Fail { code: "Z1", msg: format!("영역 본문의 안 쓴 자식 {x}") }),
                    None => convert::statement(c, cx),
                };
                match converted {
                    Ok(None) => continue,
                    Ok(Some(text)) => match pad_parse::parse(&text, Kind::Statement) {
                        Ok(src) => {
                            b.body = Some(RegionBody::Math { source: text });
                            b.stmt = Some(src);
                            b.losses = std::mem::take(&mut cx.notes);
                            b.unknown_units = std::mem::take(&mut cx.unknown_units);
                            b.unit_labels = std::mem::take(&mut cx.unit_labels);
                        }
                        Err(e) => {
                            b.calc_on = false;
                            b.losses.push(("Z1", format!("패드 문법으로 읽히지 않음: {}", e.msg)));
                            b.body = Some(replaced("Z1", "수식 영역", &text));
                        }
                    },
                    Err(f) => {
                        b.calc_on = false;
                        b.body = Some(replaced(f.code, "수식 영역", &f.msg));
                        b.losses.push((f.code, f.msg));
                    }
                }
            }
            (true, "text") => {
                let (paras, formatted) = c.els().find(|e| e.name == "FlowDocument").map(flow_paragraphs).unwrap_or_default();
                if paras.is_empty() && c.attr("item-idref").is_some() {
                    b.losses.push(("X1", "글 본문이 xamlpackage 안에 있어 열지 않음".into()));
                }
                if formatted {
                    b.losses.push(("V1", "글 서식(굵게·기울임·글꼴 등)은 옮기지 않음".into()));
                }
                b.calc_on = false;
                b.body = Some(RegionBody::Text(if paras.is_empty() { String::new() } else { prose(&paras) }));
            }
            (true, kind @ ("solveblock" | "plot" | "picture" | "spec-table")) => {
                let (code, label) = match kind {
                    "solveblock" => ("S1", "솔브 블록"),
                    "plot" => ("X1", "그래프"),
                    "picture" => ("X1", "그림(자산은 열지 않음)"),
                    _ => ("X1", "표"),
                };
                b.calc_on = false;
                b.body = Some(replaced(code, label, ""));
                b.losses.push((code, label.into()));
            }
            (true, "pageBreak") => b.losses.push(("V1", "쪽 나눔은 옮기지 않음".into())),
            (true, "Area") => {
                b.losses.push(("V1", "접이식 영역(Area)을 풀어 안쪽 영역을 이어 둠(좌표는 Area 기준 상대로 가정)".into()));
                let inner = c.els().find(|e| e.is(NS_WS, "regions"));
                out.push(b);
                if let Some(inner) = inner {
                    collect(inner, left, top, out, cx);
                }
                continue;
            }
            _ => {
                b.calc_on = false;
                b.body = Some(replaced("Z1", "알 수 없는 영역", &c.name));
                b.losses.push(("Z1", format!("알 수 없는 영역 요소: {}", c.name)));
            }
        }
        if let Some(x) = extra.filter(|_| !matches!((known, c.name.as_str()), (true, "math"))) {
            b.losses.push(("Z1", format!("영역 본문의 안 쓴 자식 {x}")));
        }
        out.push(b);
    }
}

fn find<'a>(e: &'a El, name: &str) -> Option<&'a El> {
    e.els().find_map(|c| if c.is(NS_CALC, name) { Some(c) } else { find(c, name) })
}

/// `settings/calculation.xml` → 패드 기본(ORIGIN 0·TOL 0.001·CTOL 0.001)과 다르면 문서 맨 앞 정의 영역(§7). 값은 `1E-06` 같은 지수 글일 수 있다.
fn settings(el: &El, out: &mut Vec<Built>, doc_losses: &mut Vec<(&'static str, String)>) {
    if let Some(vars) = find(el, "builtInVariables") {
        for (attr, name, default) in [("array-origin", "ORIGIN", 0.0), ("convergence-tolerance", "TOL", 0.001), ("constraint-tolerance", "CTOL", 0.001)] {
            let Some(raw) = vars.attr(attr) else { continue };
            match raw.trim().parse::<f64>().ok().filter(|v| v.is_finite()) {
                Some(v) if v != default => out.push(Built {
                    top: f64::NEG_INFINITY,
                    left: 0.0,
                    order: out.len(),
                    rid: format!("set_{}", name.to_lowercase()),
                    body: Some(RegionBody::Math { source: format!("{name} := {v}") }),
                    calc_on: true,
                    stmt: pad_parse::parse(&format!("{name} := {v}"), Kind::Statement).ok(),
                    losses: Vec::new(),
                    unknown_units: Vec::new(),
                    unit_labels: Vec::new(),
                    settings: true,
                }),
                Some(_) => {}
                None => doc_losses.push(("Z1", format!("설정 {attr} 값을 읽을 수 없음"))),
            }
        }
    }
    if find(el, "calculationBehavior").and_then(|c| c.attr("automatic-recalculation")).is_some_and(|v| v.trim().eq_ignore_ascii_case("false")) {
        doc_losses.push(("S1", "수동 계산 설정은 옮기지 않음".into()));
    }
    if let Some(unit) = find(el, "currentUnitSystem").and_then(|u| u.attr("name")).filter(|n| !n.eq_ignore_ascii_case("si")) {
        doc_losses.push(("V1", format!("단위계 {unit} 는 SI 로 열림")));
    }
}

fn names(v: &[Name]) -> Vec<String> {
    v.iter().map(ToString::to_string).collect()
}

/// 참조 묶기(§3.1, 전역 패스 → 지역 패스)와 `G1`·`G2`. 항목은 문서 순서의 수식 영역만 받는다.
struct Ent {
    id: String,
    left: f64,
    top: f64,
    global: bool,
    defs: Vec<String>,
    uses: Vec<String>,
    calls: Vec<String>,
    /// 단위 이름으로 알렸으나 단위 표에 없는 이름(`U1`) — `G1` 로 또 알리지 않는다.
    unit_names: Vec<String>,
}

/// 내장 이름(grammar.md §1 '내장 이름', 엔진의 시스템 변수).
const BUILTIN_NAMES: [&str; 6] = ["π", "e", "TOL", "CTOL", "ORIGIN", "PRNCOLWIDTH"];

/// 참조 묶기. 돌려주는 값 = 계산을 꺼야 하는 영역 id(`G2` 지역 정의, 파일 함수 호출).
fn bind(ents: &[Ent], report: &mut Report) -> HashSet<String> {
    let positions = |pred: &dyn Fn(&Ent) -> bool| {
        let mut m: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, e) in ents.iter().enumerate().filter(|(_, e)| pred(e)) {
            for d in &e.defs {
                m.entry(d.as_str()).or_default().push(i);
            }
        }
        m
    };
    let globals = positions(&|e| e.global);
    let locals = positions(&|e| !e.global);
    // 목록은 오름차순 — k 보다 앞선 마지막 위치를 이분 탐색으로 찾는다.
    let before = |list: Option<&Vec<usize>>, k: usize| list.and_then(|l| l.partition_point(|&j| j < k).checked_sub(1).map(|p| l[p]));
    let mut loss = |e: &Ent, code: &'static str, message: String| {
        report.items.push(Loss { code, region: e.id.clone(), left: e.left, top: e.top, message });
    };
    let mut binds: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut g1: Vec<(usize, String)> = Vec::new();
    let mut f1: Vec<(usize, String, bool)> = Vec::new();
    let mut off: HashSet<String> = HashSet::new();
    for (k, e) in ents.iter().enumerate() {
        let used = e.uses.iter().map(|n| (n, false)).chain(e.calls.iter().map(|n| (n, true)));
        for (n, is_call) in used {
            let defined = globals.contains_key(n.as_str()) || locals.contains_key(n.as_str());
            let target = if e.global {
                // 전역 패스: 앞에 나온 전역 정의에만 묶는다.
                before(globals.get(n.as_str()), k)
            } else {
                // (가) 전역 정의가 있으면 그것(문서 어디든), (나) 앞의 가장 가까운 같은 이름 지역 정의(자기 영역 제외).
                globals.get(n.as_str()).and_then(|l| l.first().copied()).or_else(|| before(locals.get(n.as_str()), k))
            };
            match target {
                Some(j) => {
                    binds.entry(e.id.clone()).or_default().insert(n.clone(), ents[j].id.clone());
                }
                // (다) 단위 표 이름은 deps 가 이미 뺐고, (라) 내장 이름·내장 함수 호출은 묶지 않는다.
                None if BUILTIN_NAMES.contains(&n.as_str()) || e.unit_names.contains(n) => {}
                // 정의 없는 호출: 패드 내장 함수일 때만 내장으로 본다. 파일 함수는 원본 Mathcad 의 같은 철자 함수가 아니므로 내장으로 보지 않는다.
                None if is_call && !defined => {
                    let file = pad_core::files::is_file_function(n);
                    if file || !pad_core::is_builtin_function(n) {
                        f1.push((k, n.clone(), file));
                    }
                }
                None => g1.push((k, n.clone())),
            }
        }
    }
    for (k, n) in g1 {
        let e = &ents[k];
        let why = if e.global { "전역 정의 우변이 앞선 전역 정의에 없는 이름" } else { "정의 없음" };
        loss(e, "G1", format!("참조 미해소({why}): {n}"));
    }
    for (k, n, file) in f1 {
        let e = &ents[k];
        if file {
            off.insert(e.id.clone());
            loss(e, "F1", format!("원본 Mathcad 에 없는 파일 함수 이름이라 계산을 끔: {n}"));
        } else {
            loss(e, "F1", format!("패드에 없는 함수 호출(호출 그대로): {n}"));
        }
    }
    // 전역 정의는 지역 정의로 덮어쓸 수 없다(§3.1, PTC §10-I) — 가려진 지역 정의는 계산을 꺼서 전역이 실제로도 이기게 한다.
    for e in ents.iter().filter(|e| !e.global) {
        for d in e.defs.iter().filter(|d| globals.contains_key(d.as_str())) {
            off.insert(e.id.clone());
            loss(e, "G2", format!("전역 정의에 가려진 지역 정의라 계산을 끔: {d}"));
        }
    }
    report.binds = binds;
    off
}

fn build(root: &El, settings_xml: Option<&El>) -> Imported {
    let units = UnitTable::builtin();
    let mut cx = Cx { units: &units, notes: Vec::new(), unknown_units: Vec::new(), unit_labels: Vec::new() };
    let mut built = Vec::new();
    if let Some(rs) = root.els().find(|e| e.is(NS_WS, "regions")) {
        collect(rs, 0.0, 0.0, &mut built, &mut cx);
    }
    let mut report = Report::default();
    let mut doc_losses = Vec::new();
    if let Some(s) = settings_xml {
        settings(s, &mut built, &mut doc_losses);
    }
    built.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.left.total_cmp(&b.left)).then(a.order.cmp(&b.order)));

    // 영역 id: `r<region-id>`, 겹치면 `_2`… 를 붙인다. 설정 영역은 `set_*`.
    let mut used: HashSet<String> = HashSet::new();
    let mut next_n: HashMap<String, usize> = HashMap::new(); // 이름별 다음 번호 — 같은 id 가 많아도 제곱 시간이 되지 않게
    let mut ids = Vec::with_capacity(built.len());
    for b in &built {
        let base = if b.settings { b.rid.clone() } else { format!("r{}", b.rid) };
        let mut id = base.clone();
        let n = next_n.entry(base.clone()).or_insert(2);
        while !used.insert(id.clone()) {
            id = format!("{base}_{n}");
            *n += 1;
        }
        ids.push(id);
    }

    let mut regions = Vec::new();
    let mut ents = Vec::new();
    let mut defined: HashSet<String> = HashSet::new();
    // 변수·함수·함수 매개변수로 정의된 이름 — 같은 철자의 UNIT 라벨은 패드가 변수로 읽는다(U1).
    let mut shadowing: HashSet<String> = HashSet::new();
    for b in &built {
        if let Some(src) = &b.stmt {
            defined.extend(names(&pad_parse::deps(src, &|_| false).defines));
            if let Source::Statement(Stmt::Def { target: Target::Func(_, params), .. }) = src {
                shadowing.extend(names(params));
            }
        }
    }
    shadowing.extend(defined.iter().cloned());
    let mut off: HashSet<String> = HashSet::new();
    let mut seen_local: HashSet<String> = HashSet::new();
    for (i, b) in built.iter().enumerate() {
        let id = &ids[i];
        if i > 0 && !b.settings && !built[i - 1].settings && built[i - 1].top == b.top && built[i - 1].left == b.left {
            report.items.push(Loss { code: "O1", region: id.clone(), left: b.left, top: b.top, message: "같은 좌표의 영역 — 파일 순서를 적용".into() });
        }
        for (code, message) in &b.losses {
            report.items.push(Loss { code, region: id.clone(), left: b.left, top: b.top, message: message.clone() });
        }
        let Some(body) = &b.body else { continue };
        regions.push(Region { id: id.clone(), calc_on: b.calc_on, body: body.clone(), ..Region::default() });
        if !b.settings {
            report.regions += 1;
        }
        let Some(src) = &b.stmt else { continue };
        let d = pad_parse::deps(src, &|n| units.lookup(n).is_ok() && !defined.contains(&n.to_string()));
        let global = matches!(src, Source::Statement(Stmt::Global { .. }));
        for u in b.unit_labels.iter().filter(|u| shadowing.contains(*u)) {
            off.insert(id.clone());
            report.items.push(Loss { code: "U1", region: id.clone(), left: b.left, top: b.top, message: format!("단위 {u} 가 같은 이름 변수에 가려짐 — 계산을 끔") });
        }
        if !b.settings {
            match src {
                Source::Statement(Stmt::Global { .. }) => {
                    report.definitions += 1;
                    report.globals += 1;
                }
                Source::Statement(Stmt::Def { target, .. }) => {
                    report.definitions += 1;
                    if let Target::Name(n) | Target::Func(n, _) = target {
                        report.redefinitions += usize::from(!seen_local.insert(n.to_string()));
                    }
                }
                _ => {}
            }
        }
        ents.push(Ent { id: id.clone(), left: b.left, top: b.top, global, defs: names(&d.defines), uses: names(&d.uses), calls: names(&d.calls), unit_names: b.unknown_units.clone() });
    }
    off.extend(bind(&ents, &mut report));
    for r in regions.iter_mut().filter(|r| off.contains(&r.id)) {
        r.calc_on = false;
    }
    for (code, message) in doc_losses {
        report.items.push(Loss { code, region: String::new(), left: 0.0, top: 0.0, message });
    }

    let section = Section { id: "s1".into(), kind: SectionKind::Sequential, regions, ..Section::default() };
    let mut doc = Document { id: "mcdx-import".into(), sections: vec![section], ..Document::default() };
    doc.meta.format_version = crate::FORMAT_VERSION;
    doc.meta.units_system = "SI".into();
    Imported { doc, report }
}
