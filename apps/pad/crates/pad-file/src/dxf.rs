//! DXF 가져오기·내보내기(P3-W3, 계획 W5-5). 도면 영역의 `shapes`(line·circle·arc·dim)와 AC1015(AutoCAD 2000)를 오간다.
//!
//! 옮기는 것은 왕복 시험이 있는 LINE·CIRCLE·ARC·LWPOLYLINE(선·호로 분해)뿐이다. 나머지는 조용히 버리지 않고
//! [`DxfReport`] 의 `lost` 로 알린다. 내보내기는 새 파일만 만들고 있는 파일은 덮어쓰지 않는다.
//! 판독·기록은 `dxf` 0.6.2(MIT) 크레이트. 가져오기는 모델 공간 2D 만 다룬다(Z·기울어진 법선·블록 삽입은 lost).
use ::dxf::{
    Drawing, Point,
    entities::{Arc, Circle, Entity, EntityType, Line},
    enums::AcadVersion,
};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt, fs, io, io::Read, io::Write, panic, path::Path, sync::atomic::{AtomicU64, Ordering}};

const EPS: f64 = 1e-9;
/// 가져올 DXF 파일 크기 상한. [AI 제안 2026-11-10, 사용자 "답변 없는 건 권장대로"]
pub const MAX_IMPORT_BYTES: u64 = 64 << 20;
/// 확장 데이터 그룹(102/{…}) 중첩 상한 — 크레이트가 깊이 제한 없이 재귀해 스택이 다한다. [AI 제안 2026-11-10, "권장대로"]
const MAX_NEST: usize = 16;
/// ENTITIES 구역의 서로 다른 요소 이름 수 상한(이름마다 판독기 지원 여부를 한 번씩 시험하므로). [AI 제안 2026-11-10, "권장대로"]
const MAX_KINDS: usize = 256;

#[derive(Debug)]
pub enum DxfError {
    Io(io::Error),
    /// 읽을 수 없는 DXF(문법 오류·EOF 없음·지원하지 않는 형식).
    Parse(String),
    /// 내보낼 도형 JSON 이 배열이 아니다.
    BadShapes(String),
    /// 내보내기 대상이 이미 있다(덮어쓰기 금지).
    DestExists,
    /// 내보내기 대상이 원본(열린 문서·가져온 파일)과 같은 파일이다.
    SameAsSource,
    /// 대상 확장자가 `.dxf` 가 아니다.
    BadExtension,
}

impl fmt::Display for DxfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DxfError::Io(e) => write!(f, "파일 입출력 오류: {e}"),
            DxfError::Parse(why) => write!(f, "DXF 를 읽을 수 없습니다: {why}"),
            DxfError::BadShapes(why) => write!(f, "도형 목록 오류: {why}"),
            DxfError::DestExists => write!(f, "같은 이름의 파일이 이미 있어 내보내지 않았습니다(덮어쓰기 금지). 새 이름을 고르세요"),
            DxfError::SameAsSource => write!(f, "원본과 같은 파일에는 내보낼 수 없습니다(덮어쓰기 금지). 새 이름을 고르세요"),
            DxfError::BadExtension => write!(f, "내보내기 파일 확장자는 .dxf 여야 합니다"),
        }
    }
}

impl std::error::Error for DxfError {}

impl From<io::Error> for DxfError {
    fn from(e: io::Error) -> Self {
        DxfError::Io(e)
    }
}

/// 같은 (종류, 사유) 묶음의 개수.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportItem {
    pub kind: String,
    pub count: u32,
    pub reason: String,
}

/// 가져오기·내보내기 결과 보고서: 옮긴 도형 수, 모양이 바뀐 것, 못 옮긴 것(잃은 요소).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DxfReport {
    /// 가져오기는 원본 파일의 판(`AC1015` 꼴), 내보내기는 쓴 판.
    pub version: String,
    /// 옮긴 도형 수(`line`·`circle`·`arc`).
    pub counts: BTreeMap<String, u32>,
    pub converted: Vec<ReportItem>,
    pub lost: Vec<ReportItem>,
    pub notes: Vec<String>,
}

impl DxfReport {
    /// 화면(crates/pad-app/web/dxfview.js)이 받는 JSON.
    pub fn to_json(&self) -> Value {
        let items = |v: &[ReportItem]| -> Vec<Value> {
            v.iter().map(|i| json!({"kind": i.kind, "count": i.count, "reason": i.reason})).collect()
        };
        json!({
            "version": self.version, "counts": self.counts,
            "converted": items(&self.converted), "lost": items(&self.lost), "notes": self.notes,
        })
    }
}

#[derive(Default)]
struct Tally {
    counts: BTreeMap<String, u32>,
    converted: BTreeMap<(String, String), u32>,
    lost: BTreeMap<(String, String), u32>,
    notes: Vec<String>,
}

impl Tally {
    fn lose(&mut self, kind: &str, reason: &str) {
        self.lose_n(kind, reason, 1);
    }
    fn lose_n(&mut self, kind: &str, reason: &str, n: u32) {
        *self.lost.entry((kind.into(), reason.into())).or_default() += n;
    }
    fn convert(&mut self, kind: &str, reason: &str) {
        *self.converted.entry((kind.into(), reason.into())).or_default() += 1;
    }
    fn report(self, version: String) -> DxfReport {
        let items = |m: BTreeMap<(String, String), u32>| {
            m.into_iter().map(|((kind, reason), count)| ReportItem { kind, count, reason }).collect()
        };
        DxfReport { version, counts: self.counts, converted: items(self.converted), lost: items(self.lost), notes: self.notes }
    }
}

pub struct DxfImport {
    /// 도면 영역 `shapes` 에 그대로 넣을 수 있는 도형(id `S<n>`).
    pub shapes: Vec<Value>,
    pub report: DxfReport,
}

fn finite(vals: &[f64]) -> bool {
    vals.iter().all(|v| v.is_finite())
}

/// 법선이 +Z 면 `Some(false)`, -Z 면 거울(x 부호 반전) `Some(true)`, 기울었으면 None.
fn flip_of(nx: f64, ny: f64, nz: f64) -> Option<bool> {
    (finite(&[nx, ny, nz]) && nx.abs() < EPS && ny.abs() < EPS && nz.abs() > EPS).then_some(nz < 0.0)
}

/// 읽기 전에 파일이 끝까지 있는지 본다 — 크레이트는 EOF 없이 끊긴 파일도 성공으로 읽어 요소를 조용히 잃는다.
fn check_complete(bytes: &[u8]) -> Result<(), DxfError> {
    if bytes.len() as u64 > MAX_IMPORT_BYTES {
        return Err(DxfError::Parse(format!("파일이 너무 큽니다(상한 {} MiB)", MAX_IMPORT_BYTES >> 20)));
    }
    if bytes.starts_with(b"AutoCAD DXB") || bytes.starts_with(b"AutoCAD Binary DXF") {
        return Err(DxfError::Parse("DXB·바이너리 DXF 는 지원하지 않습니다 — ASCII DXF 로 저장해 가져오세요".into()));
    }
    let end = bytes.iter().rposition(|b| !b.is_ascii_whitespace() && *b != 0).map_or(0, |i| i + 1);
    let Some(body) = bytes[..end].strip_suffix(b"EOF") else {
        return Err(DxfError::Parse("끝(0/EOF)이 없습니다 — 파일이 잘렸거나 DXF 가 아닙니다".into()));
    };
    // EOF 바로 앞 줄이 그룹 코드 0 이어야 한다.
    if body.rsplit(|b| *b == b'\n').nth(1).is_some_and(|l| l.trim_ascii() == b"0") {
        Ok(())
    } else {
        Err(DxfError::Parse("끝의 0/EOF 짝이 맞지 않습니다".into()))
    }
}

/// 판독기를 부르기 전에 원문 그룹 코드 쌍을 직접 훑는다: 102 중첩 깊이 검사(크레이트의 재귀가 스택을 다 쓰지 않게)와
/// ENTITIES 구역 최상위 요소의 이름별 개수(판독기가 조용히 버린 요소를 찾는 기준).
fn prescan(bytes: &[u8]) -> Result<BTreeMap<String, (u32, bool)>, DxfError> {
    let bad = |line: usize, why: &str| DxfError::Parse(format!("{line}번째 줄 근처: {why}"));
    let mut lines = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes).split(|b| *b == b'\n').map(<[u8]>::trim_ascii);
    let (mut n, mut depth, mut in_entities, mut expect_name) = (0usize, 0usize, false, false);
    let mut kinds: BTreeMap<String, (u32, bool)> = BTreeMap::new();
    let mut prev: Option<String> = None;
    while let Some(code) = lines.next() {
        let Some(value) = lines.next() else { break };
        n += 2;
        let code: i32 = std::str::from_utf8(code).ok().and_then(|c| c.parse().ok()).ok_or_else(|| bad(n - 1, "그룹 코드가 숫자가 아닙니다"))?;
        let section_name = std::mem::take(&mut expect_name);
        match code {
            0 if value == b"EOF" => break,
            0 => {
                expect_name = value == b"SECTION";
                if expect_name {
                    prev = None;
                }
                if value == b"ENDSEC" {
                    in_entities = false;
                } else if in_entities && depth == 0 {
                    let name = String::from_utf8_lossy(value).into_owned();
                    if matches!(value, b"VERTEX" | b"SEQEND" | b"ATTRIB") {
                        prev = Some(name); // 판독기가 딸린 것으로 흡수하는 요소: 세지 않는다
                        continue;
                    }
                    // 이름마다 판독기 지원 여부를 한 번씩 시험하므로 종류 수를 제한한다.
                    if kinds.len() >= MAX_KINDS && !kinds.contains_key(&name) {
                        return Err(bad(n - 1, "서로 다른 요소 종류가 너무 많습니다"));
                    }
                    let entry = kinds.entry(name.clone()).or_insert_with(|| (0, reader_knows(&name)));
                    // 판독기(collect_entities)는 ATTDEF 바로 다음 요소가 MTEXT 면 ATTDEF 에 합쳐 하나로 만든다.
                    // 판독기가 버리는(모르는) 요소는 그 "다음 요소"에서 빠지므로 prev 는 아는 요소만 갱신한다.
                    let merged = value == b"MTEXT" && prev.as_deref() == Some("ATTDEF");
                    if !merged {
                        entry.0 += 1;
                    }
                    if entry.1 {
                        prev = Some(if merged { "MTEXT".into() } else { name });
                    }
                }
            }
            2 if section_name => in_entities = value == b"ENTITIES",
            102 if value.starts_with(b"{") => {
                depth += 1;
                if depth > MAX_NEST {
                    return Err(bad(n - 1, &format!("확장 데이터 그룹(102) 중첩이 {MAX_NEST}단계를 넘습니다")));
                }
            }
            102 if value == b"}" => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    Ok(kinds)
}

/// 판독기가 이 이름의 요소를 읽는가 — 이름 하나만 든 작은 DXF 를 실제로 읽혀 본다(모르는 요소는 조용히 버려진다).
/// POLYLINE 처럼 뒤따르는 SEQEND 가 있어야 읽히는 것을 위해 SEQEND 를 붙이고, 그 SEQEND 자체는 세지 않는다.
fn reader_knows(name: &str) -> bool {
    // DIMENSION 은 100/AcDb…Dimension 하위 클래스 표지가 있어야 읽혀 작은 시험 파일로는 알 수 없다 — load 가 따로 센다.
    if name == "DIMENSION" {
        return true;
    }
    if !name.bytes().all(|b| b.is_ascii_graphic()) {
        return false;
    }
    let probe = format!("0\nSECTION\n2\nENTITIES\n0\n{name}\n0\nSEQEND\n0\nENDSEC\n0\nEOF\n");
    panic::catch_unwind(|| Drawing::load(&mut probe.as_bytes()))
        .is_ok_and(|d| d.is_ok_and(|d| d.entities().any(|e| !matches!(e.specific, EntityType::Seqend(_)))))
}

/// 읽은 그림과, 판독기가 모르는 요소라 읽지도 못한 것(이름, 개수).
fn load(bytes: &[u8]) -> Result<(Drawing, Vec<(String, u32)>), DxfError> {
    check_complete(bytes)?;
    let raw = prescan(bytes)?;
    // shortcut: 크레이트가 깨진 입력에 패닉할 수 있어 오류로 바꾼다. 패닉 메시지는 stderr 에 남는다.
    let drawing = match panic::catch_unwind(|| Drawing::load(&mut &bytes[..])) {
        Ok(Ok(d)) => d,
        Ok(Err(e)) => return Err(DxfError::Parse(e.to_string())),
        Err(_) => return Err(DxfError::Parse("DXF 내용이 올바르지 않습니다(판독기 오류)".into())),
    };
    let mut unknown: Vec<(String, u32)> = raw.iter().filter(|(_, (_, known))| !known).map(|(k, (n, _))| (k.clone(), *n)).collect();
    // 치수는 종류별 하위 클래스로 갈라 읽히고(읽힌 것은 아래 루프가 RotatedDimension 등 이름으로 보고) 모르는 하위 클래스는 말없이 버려진다.
    let dims_got = drawing.entities().filter(|e| entity_name(&e.specific).ends_with("DIMENSION")).count() as u32;
    let dims_raw = raw.get("DIMENSION").map_or(0, |k| k.0);
    if dims_raw > dims_got {
        unknown.push(("DIMENSION".into(), dims_raw - dims_got));
    }
    // 크레이트는 깨진 요소를 만나면 오류 대신 반복을 끝내 뒤쪽 요소를 말없이 잃는다 — 원문 개수보다 적게 읽혔으면 실패로 본다.
    let expected = raw.iter().filter(|(k, (_, known))| *known && *k != "DIMENSION").map(|(_, (n, _))| n).sum::<u32>();
    let got = drawing.entities().count() - dims_got as usize;
    if (got as u64) < u64::from(expected) {
        return Err(DxfError::Parse(format!("ENTITIES 구역의 요소 {expected}개 중 {got}개만 읽혔습니다 — 깨진 요소가 있습니다")));
    }
    Ok((drawing, unknown))
}

/// 변형 이름(`Line`, `Text`…)을 대문자로. 크레이트의 DXF 이름 함수가 비공개라 Debug 첫 낱말을 쓴다.
fn entity_name(e: &EntityType) -> String {
    format!("{e:?}").split(['(', ' ']).next().unwrap_or("?").to_uppercase()
}

fn version_name(v: &AcadVersion) -> String {
    match v {
        AcadVersion::R12 => "AC1009".into(),
        AcadVersion::R13 => "AC1012".into(),
        AcadVersion::R14 => "AC1014".into(),
        AcadVersion::R2000 => "AC1015".into(),
        AcadVersion::R2004 => "AC1018".into(),
        AcadVersion::R2007 => "AC1021".into(),
        AcadVersion::R2010 => "AC1024".into(),
        AcadVersion::R2013 => "AC1027".into(),
        AcadVersion::R2018 => "AC1032".into(),
        other => format!("{other:?}"),
    }
}

struct Shapes {
    out: Vec<Value>,
    next: u32,
}

impl Shapes {
    fn push(&mut self, t: &mut Tally, kind: &str, mut shape: Value) {
        shape["id"] = format!("S{}", self.next).into();
        self.next += 1;
        *t.counts.entry(kind.into()).or_default() += 1;
        self.out.push(shape);
    }
    fn line(&mut self, t: &mut Tally, p1: [f64; 2], p2: [f64; 2]) {
        self.push(t, "line", json!({"id": "", "type": "line", "p1": p1, "p2": p2}));
    }
    fn arc(&mut self, t: &mut Tally, c: [f64; 2], r: f64, start: f64, sweep: f64) {
        self.push(t, "arc", json!({"id": "", "type": "arc", "c": c, "r": r, "start": start.rem_euclid(360.0), "sweep": sweep}));
    }
}

fn import_line(l: &Line, s: &mut Shapes, t: &mut Tally) {
    let (p1, p2) = ([l.p1.x, l.p1.y], [l.p2.x, l.p2.y]);
    if !finite(&[l.p1.x, l.p1.y, l.p1.z, l.p2.x, l.p2.y, l.p2.z]) {
        t.lose("LINE", "유한하지 않은 좌표");
    } else if l.p1.z.abs() > EPS || l.p2.z.abs() > EPS {
        t.lose("LINE", "Z 좌표가 0 이 아님(3차원)");
    } else if (p1[0] - p2[0]).hypot(p1[1] - p2[1]) < EPS {
        t.lose("LINE", "길이 0");
    } else {
        s.line(t, p1, p2);
    }
}

fn import_circle(c: &Circle, s: &mut Shapes, t: &mut Tally) {
    let n = &c.normal;
    let Some(flip) = flip_of(n.x, n.y, n.z) else { return t.lose("CIRCLE", "법선이 기울어짐(3차원 평면)") };
    let p = &c.center;
    if !finite(&[p.x, p.y, p.z, c.radius]) || c.radius <= 0.0 {
        t.lose("CIRCLE", "반지름이 0 이하이거나 유한하지 않음");
    } else if p.z.abs() > EPS {
        t.lose("CIRCLE", "Z 좌표가 0 이 아님(3차원)");
    } else {
        let x = if flip { -p.x } else { p.x };
        s.push(t, "circle", json!({"id": "", "type": "circle", "c": [x, p.y], "r": c.radius}));
    }
}

fn import_arc(a: &Arc, s: &mut Shapes, t: &mut Tally) {
    let n = &a.normal;
    let Some(flip) = flip_of(n.x, n.y, n.z) else { return t.lose("ARC", "법선이 기울어짐(3차원 평면)") };
    let p = &a.center;
    if !finite(&[p.x, p.y, p.z, a.radius, a.start_angle, a.end_angle]) || a.radius <= 0.0 {
        return t.lose("ARC", "반지름이 0 이하이거나 유한하지 않음");
    }
    if p.z.abs() > EPS {
        return t.lose("ARC", "Z 좌표가 0 이 아님(3차원)");
    }
    // 거울(법선 -Z)이면 x 를 뒤집고 각도는 180-θ 로, 반시계 방향이라 시작·끝이 서로 바뀐다.
    let (start, end, x) = if flip { (180.0 - a.end_angle, 180.0 - a.start_angle, -p.x) } else { (a.start_angle, a.end_angle, p.x) };
    let sweep = (end - start).rem_euclid(360.0);
    if sweep < EPS || 360.0 - sweep < EPS {
        t.lose("ARC", "시작각과 끝각이 같음");
    } else {
        s.arc(t, [x, p.y], a.radius, start, sweep);
    }
}

/// 꼭짓점 사이 한 구간: bulge = tan(θ/4), θ 는 부호 있는 포함각(반시계 +). 중심은 현의 왼쪽으로 (d/2)/tan(θ/2).
fn polyline_segment(p1: [f64; 2], p2: [f64; 2], bulge: f64, s: &mut Shapes, t: &mut Tally) {
    let (dx, dy) = (p2[0] - p1[0], p2[1] - p1[1]);
    let d = dx.hypot(dy);
    if d < EPS {
        return t.lose("LWPOLYLINE", "길이 0 구간");
    }
    if bulge.abs() < EPS {
        return s.line(t, p1, p2);
    }
    let theta = 4.0 * bulge.atan();
    let h = (d / 2.0) / (theta / 2.0).tan();
    let c = [(p1[0] + p2[0]) / 2.0 - dy / d * h, (p1[1] + p2[1]) / 2.0 + dx / d * h];
    let r = ((p1[0] - c[0]).hypot(p1[1] - c[1]) + (p2[0] - c[0]).hypot(p2[1] - c[1])) / 2.0;
    let start = (p1[1] - c[1]).atan2(p1[0] - c[0]).to_degrees();
    // 큰 좌표에서 중간 계산이 넘치면 NaN·Inf 가 JSON null 로 바뀌어 멀쩡한 호처럼 저장되므로 결과를 확인한다.
    if !finite(&[d, theta, h, c[0], c[1], r, start]) || r <= 0.0 {
        return t.lose("LWPOLYLINE", "호 계산 결과가 유한하지 않음(좌표가 너무 큼)");
    }
    s.arc(t, c, r, start, theta.to_degrees());
}

fn import_lwpolyline(pl: &::dxf::entities::LwPolyline, elevation: f64, s: &mut Shapes, t: &mut Tally) {
    let n = &pl.extrusion_direction;
    let Some(flip) = flip_of(n.x, n.y, n.z) else { return t.lose("LWPOLYLINE", "법선이 기울어짐(3차원 평면)") };
    if !finite(&[elevation]) || elevation.abs() > EPS {
        return t.lose("LWPOLYLINE", "고도(Z)가 0 이 아님(3차원)");
    }
    let sign = if flip { -1.0 } else { 1.0 };
    let v: Vec<([f64; 2], f64)> = pl.vertices.iter().map(|v| ([sign * v.x, v.y], sign * v.bulge)).collect();
    if v.len() < 2 || v.iter().any(|(p, b)| !finite(&[p[0], p[1], *b])) {
        return t.lose("LWPOLYLINE", "꼭짓점이 2개 미만이거나 유한하지 않음");
    }
    t.convert("LWPOLYLINE", "선·호로 분해(폴리선 연결 정보는 남기지 않음)");
    if pl.constant_width != 0.0 || pl.vertices.iter().any(|v| v.starting_width != 0.0 || v.ending_width != 0.0) {
        t.notes.push("LWPOLYLINE 의 선 폭은 옮기지 않았습니다".into());
    }
    for w in v.windows(2) {
        polyline_segment(w[0].0, w[1].0, w[0].1, s, t);
    }
    if pl.flags & 1 != 0 {
        polyline_segment(v[v.len() - 1].0, v[0].0, v[v.len() - 1].1, s, t);
    }
}

/// DXF 바이트(ASCII)에서 도형을 읽는다. `next_id` 는 새 도형 id `S<n>` 의 시작 번호(이미 있는 도형과 겹치지 않게 호출자가 정한다).
pub fn import_bytes(bytes: &[u8], next_id: u32) -> Result<DxfImport, DxfError> {
    let (drawing, unknown) = load(bytes)?;
    let mut s = Shapes { out: Vec::new(), next: next_id };
    let mut t = Tally::default();
    let mut styled = false;
    for (name, n) in unknown {
        t.lose_n(&name, "지원하지 않는 요소(판독기가 읽지 못함)", n);
    }
    let mut layers = std::collections::BTreeSet::new();
    for e in drawing.entities() {
        layers.insert(e.common.layer.clone());
        if e.common.is_in_paper_space {
            t.lose(&entity_name(&e.specific), "도면 공간(배치) 요소 — 모델 공간만 가져옴");
            continue;
        }
        if !e.common.color.is_by_layer() || !(e.common.line_type_name.is_empty() || e.common.line_type_name.eq_ignore_ascii_case("BYLAYER")) {
            styled = true;
        }
        let made = s.out.len();
        let thickness = match &e.specific {
            EntityType::Line(l) => {
                import_line(l, &mut s, &mut t);
                l.thickness
            }
            EntityType::Circle(c) => {
                import_circle(c, &mut s, &mut t);
                c.thickness
            }
            EntityType::Arc(a) => {
                import_arc(a, &mut s, &mut t);
                a.thickness
            }
            EntityType::LwPolyline(p) => {
                import_lwpolyline(p, e.common.elevation, &mut s, &mut t);
                p.thickness
            }
            other => {
                t.lose(&entity_name(other), "지원하지 않는 요소");
                0.0
            }
        };
        // 두께(39)는 3차원 돌출이라 평면 도형에 담을 수 없다 — 옮긴 요소에 한해 변환으로 알린다.
        if s.out.len() > made && thickness != 0.0 {
            t.convert(&entity_name(&e.specific), "두께(39)는 옮기지 않고 평면으로 가져옴");
        }
    }
    if layers.len() > 1 {
        t.notes.push(format!("레이어 {}개의 구분·색·선 종류는 옮기지 않았습니다", layers.len()));
    } else if styled {
        t.notes.push("기본값(레이어에 따름)이 아닌 색 또는 선 종류는 옮기지 않았습니다".into());
    }
    if drawing.header.default_drawing_units != ::dxf::enums::Units::Unitless {
        t.notes.push("DXF 의 도면 단위는 변환하지 않고 숫자 그대로 가져왔습니다".into());
    }
    Ok(DxfImport { shapes: s.out, report: t.report(version_name(&drawing.header.version)) })
}

pub fn import_file(path: impl AsRef<Path>, next_id: u32) -> Result<DxfImport, DxfError> {
    // 상한 +1 바이트까지만 읽어, 거대한 파일을 통째로 올리기 전에 거절한다.
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(MAX_IMPORT_BYTES + 1).read_to_end(&mut bytes)?;
    import_bytes(&bytes, next_id)
}

fn point(shape: &Value, key: &str) -> Option<[f64; 2]> {
    let a = shape[key].as_array()?;
    let (x, y) = (a.first()?.as_f64()?, a.get(1)?.as_f64()?);
    (a.len() == 2 && finite(&[x, y])).then_some([x, y])
}

fn num(shape: &Value, key: &str) -> Option<f64> {
    shape[key].as_f64().filter(|v| v.is_finite())
}

fn p3(p: [f64; 2]) -> Point {
    Point::new(p[0], p[1], 0.0)
}

fn circle(c: [f64; 2], r: f64) -> EntityType {
    EntityType::Circle(Circle { center: p3(c), radius: r, ..Default::default() })
}

/// 도형 JSON 배열(도면 영역 `shapes`)을 AC1015 ASCII DXF 바이트로 만든다.
pub fn export_bytes(shapes_json: &str) -> Result<(Vec<u8>, DxfReport), DxfError> {
    let shapes: Value = serde_json::from_str(shapes_json).map_err(|e| DxfError::BadShapes(e.to_string()))?;
    let Some(shapes) = shapes.as_array() else { return Err(DxfError::BadShapes("shapes 는 배열이어야 합니다".into())) };
    let mut drawing = Drawing::new();
    drawing.header.version = AcadVersion::R2000;
    let mut t = Tally::default();
    for sh in shapes {
        let ty = sh["type"].as_str().unwrap_or("?");
        let specific = match ty {
            "line" => match (point(sh, "p1"), point(sh, "p2")) {
                (Some(a), Some(b)) => Some(EntityType::Line(Line { p1: p3(a), p2: p3(b), ..Default::default() })),
                _ => None,
            },
            "circle" => match (point(sh, "c"), num(sh, "r")) {
                (Some(c), Some(r)) if r > 0.0 => Some(circle(c, r)),
                _ => None,
            },
            "arc" => match (point(sh, "c"), num(sh, "r"), num(sh, "start"), num(sh, "sweep")) {
                (Some(c), Some(r), Some(start), Some(sweep)) if r > 0.0 && sweep.abs() > EPS => {
                    if sweep.abs() >= 360.0 - EPS {
                        t.convert("arc", "한 바퀴 이상의 호는 원으로 내보냄");
                        Some(circle(c, r))
                    } else {
                        let (a, b) = if sweep > 0.0 { (start, start + sweep) } else { (start + sweep, start) };
                        Some(EntityType::Arc(Arc { center: p3(c), radius: r, start_angle: a.rem_euclid(360.0), end_angle: b.rem_euclid(360.0), ..Default::default() }))
                    }
                }
                _ => None,
            },
            "dim" => {
                t.lose("dim", "치수는 DXF 로 내보내지 않음(DIMENSION 왕복 시험 없음)");
                continue;
            }
            other => {
                t.lose(other, "내보낼 수 없는 도형 종류");
                continue;
            }
        };
        match specific {
            Some(s) => {
                *t.counts.entry(ty.into()).or_default() += 1;
                drawing.add_entity(Entity::new(s));
            }
            None => t.lose(ty, "도형 모양이 올바르지 않음(좌표·반지름·각도)"),
        }
    }
    let mut bytes = Vec::new();
    drawing.save(&mut bytes).map_err(|e| DxfError::Parse(e.to_string()))?;
    Ok((bytes, t.report(version_name(&AcadVersion::R2000))))
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// 새 DXF 파일로 내보낸다. `dest` 가 이미 있으면(원본이든 아니든) 거절하고, `source`(열린 문서·가져온 DXF)와 같은 파일이어도 거절한다.
pub fn export_file(dest: impl AsRef<Path>, shapes_json: &str, source: Option<&Path>) -> Result<DxfReport, DxfError> {
    let dest = dest.as_ref();
    if !dest.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf")) {
        return Err(DxfError::BadExtension);
    }
    if source.is_some_and(|s| same_file(s, dest)) {
        return Err(DxfError::SameAsSource);
    }
    let (bytes, mut report) = export_bytes(shapes_json)?;
    if dest.file_name().is_none() {
        return Err(DxfError::BadExtension);
    }
    // 같은 폴더 임시 파일(create_new, 우리가 만든 것)에 다 쓰고 sync 한 뒤 하드링크로 새 이름을 붙인다 —
    // 링크는 이미 있는 대상을 덮어쓰지 않고 실패하며, 실패해도 지우는 것은 우리 임시 파일뿐이다.
    // 임시 이름은 대상 이름과 무관한 짧은 고정 꼴이라 긴 대상 이름도 내보낼 수 있고, 겹치면 다음 번호로 다시 시도한다.
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let (tmp, mut file) = create_tmp(dest, &SEQ)?;
    let written = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    let placed = match written {
        Err(e) => Err(e.into()),
        Ok(()) => match fs::hard_link(&tmp, dest) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(DxfError::DestExists),
            Err(_) => place_by_create(dest, &bytes), // 하드링크가 안 되는 파일 시스템(FAT 등)
        },
    };
    let cleanup = fs::remove_file(&tmp);
    placed?;
    note_cleanup(&mut report, &tmp, cleanup);
    Ok(report)
}

/// 대상과 같은 폴더에 `.odpad-<pid>-<번호>.tmp` 를 새로 만든다(이미 있으면 다음 번호로 8번까지 다시).
fn create_tmp(dest: &Path, seq: &AtomicU64) -> io::Result<(std::path::PathBuf, fs::File)> {
    let mut tries = 0;
    loop {
        let tmp = dest.with_file_name(format!(".odpad-{}-{}.tmp", std::process::id(), seq.fetch_add(1, Ordering::Relaxed)));
        match fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => return Ok((tmp, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && tries < 8 => tries += 1,
            Err(e) => return Err(e),
        }
    }
}

/// 내보내기는 끝났는데 임시 파일을 못 지웠으면 보고서 알림으로 남긴다.
fn note_cleanup(report: &mut DxfReport, tmp: &Path, cleanup: io::Result<()>) {
    if let Err(e) = cleanup {
        report.notes.push(format!("내보내기는 끝났지만 임시 파일 {} 을(를) 지우지 못했습니다({e}). 직접 지워도 됩니다", tmp.display()));
    }
}

/// 하드링크를 못 쓸 때의 대안: 새 파일로 바로 쓴다(create_new 라 덮어쓰지 않음). 쓰다 실패하면 경로로 지우면
/// 그새 바뀐 남의 파일을 지울 수 있어 지우지 않고, 일부만 쓰인 파일이 남았다고 알린다.
fn place_by_create(dest: &Path, bytes: &[u8]) -> Result<(), DxfError> {
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(dest).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists { DxfError::DestExists } else { e.into() }
    })?;
    file.write_all(bytes).and_then(|()| file.sync_all()).map_err(|e| {
        DxfError::Io(io::Error::new(e.kind(), format!("{} 에 일부만 쓰였을 수 있습니다(지우고 다시 내보내세요): {e}", dest.display())))
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn tmp_name_collision_retries_with_next_number_then_gives_up() {
        let dir = std::env::temp_dir().join(format!("pad_dxf_tmp_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("x.dxf");
        let pid = std::process::id();
        for n in 0..2 {
            fs::write(dir.join(format!(".odpad-{pid}-{n}.tmp")), b"theirs").unwrap();
        }
        let (tmp, _f) = create_tmp(&dest, &AtomicU64::new(0)).unwrap();
        assert_eq!(tmp.file_name().unwrap().to_string_lossy(), format!(".odpad-{pid}-2.tmp"));
        assert_eq!(fs::read(dir.join(format!(".odpad-{pid}-0.tmp"))).unwrap(), b"theirs");
        // 계속 겹치면 무한 반복하지 않고 AlreadyExists 로 끝낸다
        for n in 2..20 {
            let _ = fs::write(dir.join(format!(".odpad-{pid}-{n}.tmp")), b"theirs");
        }
        assert_eq!(create_tmp(&dest, &AtomicU64::new(0)).err().unwrap().kind(), io::ErrorKind::AlreadyExists);
    }

    #[test]
    fn failed_temp_cleanup_becomes_a_report_note() {
        let mut r = DxfReport::default();
        note_cleanup(&mut r, Path::new("d.tmp"), Ok(()));
        assert!(r.notes.is_empty());
        note_cleanup(&mut r, Path::new("d.tmp"), Err(io::Error::new(io::ErrorKind::PermissionDenied, "거부")));
        assert!(r.notes[0].contains("d.tmp") && r.notes[0].contains("거부"), "{:?}", r.notes);
    }
}
