//! 프로젝트 보드(파일 판 1.10 `board` 키, `.odboard`)의 파일 층: 열 때 불변식 고침·검사, 옛 `.odpad` 가져오기, 내보내기 읽는 순서.
//! 설계: apps/pad/docs/보드-설계.md 2(형식)·5(가져오기)·6(내보내기 순서). 편집 op 의 몸(`SetBoard`)은 `pad_core::board`.
//!
//! 보드 JSON 은 `Document.board` 에 정규형 글로 든다. 카드 `{id, type:"card", kind, x, y, width, height, regions[], title?, color?, view?}`,
//! 묶음 틀 `{id, type:"group", kind:"group", section, label, title?, x, y, width, height}` (설계서 5절 '묶음' — 틀의 `section` 이 가리키는 구역의 영역을 가진 카드는 그 틀 안에 있다),
//! 선 `{id, fromNode, toNode, …}`. 불변식: 영역 하나는 카드 하나에만 든다 · 카드가 가리키는 영역은 문서에 있다 · 문서의 영역은 모두 어느 카드에 든다 · 선 끝은 있는 카드다.
use crate::Warning;
use pad_core::{Area, Document, Region, RegionBody, Section, SectionKind, regions::drawing};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};

/// 가져오기 배치 상수(설계서 5절 '배치 규칙' `[AI 제안]`): 열 폭·열 사이·카드 사이·바깥 여백·묶음 안쪽 여백.
const COL_WIDTH: i64 = 340;
const COL_GAP: i64 = 40;
const CARD_GAP: i64 = 16;
const MARGIN: i64 = 40;
const GROUP_PAD: i64 = 16;
const GROUP_HEAD: i64 = 48;
/// 계산 카드 한 장의 수식 줄 상한(설계서 5절 `[AI 제안]`) — 넘으면 카드를 나눈다.
pub const CALC_LINES_MAX: usize = 20;

/// 이 앱이 아는 보드 `v`(`board.v`). 더 큰 값의 보드는 고치지도 편집하지도 않고 그대로 되쓴다.
pub const BOARD_V: u64 = 1;

fn newer_than_known(board: &Map<String, Value>) -> Option<String> {
    match board.get("v") {
        Some(Value::Number(n)) if n.as_f64().is_some_and(|v| v > BOARD_V as f64) => Some(n.to_string()),
        _ => None,
    }
}

/// 보드가 이 앱이 아는 것보다 새 판이면 그 `v`(글). 이때는 고침·카드 편집을 하지 않는다.
pub fn newer_board(doc: &Document) -> Option<String> {
    newer_than_known(&parse(&doc.board)?)
}

fn parse(board: &str) -> Option<Map<String, Value>> {
    match serde_json::from_str::<Value>(board) {
        Ok(Value::Object(m)) => Some(m),
        _ => None,
    }
}

fn str_of<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(Value::as_str)
}

fn int_of(v: &Value, key: &str, default: i64) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(default)
}

/// 문서의 영역을 문서 순서(구역 영역 먼저, 그다음 자식 구역)로: (영역, 든 구역 id).
fn each_region<'a>(sections: &'a [Section], out: &mut Vec<(&'a Region, &'a str)>) {
    for s in sections {
        out.extend(s.regions.iter().map(|r| (r, s.id.as_str())));
        each_region(&s.children, out);
    }
}

fn region_list(doc: &Document) -> Vec<(&Region, &str)> {
    let mut out = Vec::new();
    each_region(&doc.sections, &mut out);
    out
}

/// 영역 하나를 보여 줄 카드 종류(설계서 2.4). 셀렉터는 `card` 입력 핀이 있으면 편람, 아니면 선정기다 — 부품 카드는 팩의 도구 정보 없이는 가려낼 수 없어 가져오기는 만들지 않는다.
pub fn card_kind(region: &Region) -> &'static str {
    match &region.body {
        RegionBody::Math { .. } => "calc",
        RegionBody::Text(_) => "memo",
        RegionBody::Selector(spec) if spec.inputs.iter().any(|(pin, _)| pin == "card") => "handbook",
        RegionBody::Selector(_) => "selector",
        RegionBody::Table(_) => "table",
        RegionBody::Sheet(_) => "sheet",
        RegionBody::Image(_) => "image",
        RegionBody::Cite(_) => "cite",
        RegionBody::Drawing(_) => "drawing",
        _ => "region",
    }
}

/// 카드 높이 어림(화면이 첫 열기에 실제 크기로 맞춘다 — 설계서 5절).
fn card_height(kind: &str, lines: usize) -> i64 {
    match kind {
        "calc" => 36 + 30 * i64::try_from(lines).unwrap_or(1),
        "memo" => 120,
        "handbook" => 280,
        "selector" | "parts" => 240,
        "table" => 220,
        "sheet" => 260,
        "image" => 240,
        "cite" => 180,
        _ => 200,
    }
}

/// 영역들을 카드로 묶는 규칙: 잇달은 수식 영역은 계산 카드 하나(상한 [`CALC_LINES_MAX`]줄), 그 밖은 영역마다 카드 하나.
fn chunk<'a>(regions: &[&'a Region]) -> Vec<(&'static str, Vec<&'a Region>)> {
    let mut out: Vec<(&'static str, Vec<&Region>)> = Vec::new();
    for r in regions {
        let kind = card_kind(r);
        match out.last_mut() {
            Some((k, list)) if kind == "calc" && *k == "calc" && list.len() < CALC_LINES_MAX => list.push(r),
            _ => out.push((kind, vec![r])),
        }
    }
    out
}

fn card_node(id: &str, kind: &str, x: i64, y: i64, regions: &[&Region]) -> Value {
    json!({
        "id": id, "type": "card", "kind": kind, "x": x, "y": y, "width": COL_WIDTH, "height": card_height(kind, regions.len()),
        "regions": regions.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
    })
}

/// 새 카드·묶음·선 id(`<머리><번호>`)를 내는 것: 가장 큰 번호 + 1 부터, 이미 있는 번호는 건너뛴다. 끝값(u64::MAX)을 넘으면 1 로 돌아가 빈 번호를 찾는다 — 있는 id 와 겹치지 않는다.
pub(crate) struct IdGen {
    head: char,
    used: HashSet<u64>,
    next: u64,
}

impl IdGen {
    pub(crate) fn new(items: &[Value], head: char) -> Self {
        let used: HashSet<u64> = items.iter().filter_map(|n| str_of(n, "id")?.strip_prefix(head)?.parse::<u64>().ok()).collect();
        let next = used.iter().copied().max().unwrap_or(0).checked_add(1).unwrap_or(1);
        IdGen { head, used, next }
    }

    pub(crate) fn take(&mut self) -> String {
        loop {
            let n = self.next;
            self.next = n.checked_add(1).unwrap_or(1);
            if self.used.insert(n) {
                return format!("{}{n}", self.head);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// 열 때 고침·검사

/// 카드인가: `type:"card"`, 또는 `type` 이 없고 `regions` 배열을 가진 노드(`board_patch` 를 손으로 쓴 에이전트가 type 을 빼먹은 꼴). 묶음 틀 등 다른 type 은 카드가 아니다.
pub fn is_card(node: &Value) -> bool {
    match node.get("type") {
        None => node.get("regions").is_some_and(Value::is_array),
        Some(t) => t.as_str() == Some("card"),
    }
}

/// 열 때 불변식을 고친다. 고친 것을 한국어 한 줄씩 돌려준다(없으면 빈 목록 — 문서는 그대로).
/// 모양이 어긋난 칸(id 없는 항목·겹친 id)은 버리고, 없는 영역을 가리키는 카드 줄·다른 카드가 이미 가진 영역은 뺀다. 카드에 안 든 영역은 카드로 감싸 보드 아래에 놓는다. 끊긴 선은 지운다.
pub fn heal(doc: &mut Document) -> Vec<String> {
    if doc.board.is_empty() {
        return Vec::new();
    }
    let Some(mut board) = parse(&doc.board) else {
        return vec!["board 가 JSON 객체가 아니어서 고치지 못했습니다".into()];
    };
    // 이 앱이 아는 것보다 새 판의 보드는 불변식을 모르므로 고치지 않고 그대로 둔다(되쓰면 원문 그대로 나간다).
    if let Some(v) = newer_than_known(&board) {
        return vec![format!("보드 판 v={v} 는 이 앱이 아는 판(v={BOARD_V})보다 새로워 고치지 않고 그대로 둡니다 — 카드 편집은 할 수 없습니다")];
    }
    let mut said = Vec::new();
    // 1. nodes·edges: id 있는 객체만, 겹친 id 는 첫 것만.
    let mut dropped = 0;
    for key in ["nodes", "edges"] {
        let items = match board.remove(key) {
            Some(Value::Array(items)) => items,
            _ => Vec::new(),
        };
        let mut seen = HashSet::new();
        let kept: Vec<Value> = items
            .into_iter()
            .filter(|item| {
                let ok = item.is_object() && str_of(item, "id").is_some_and(|id| !id.is_empty() && seen.insert(id.to_owned()));
                dropped += usize::from(!ok);
                ok
            })
            .collect();
        board.insert(key.into(), Value::Array(kept));
    }
    if dropped > 0 {
        said.push(format!("id 가 없거나 겹친 카드·선 {dropped}개를 뺐습니다"));
    }
    // 1a. type 없는 카드에 type:"card" 를 채운다(저장 파일에는 늘 type 이 있게).
    if let Some(Value::Array(nodes)) = board.get_mut("nodes") {
        let mut filled = 0;
        for node in nodes.iter_mut().filter(|n| is_card(n) && n.get("type").is_none()) {
            if let Some(m) = node.as_object_mut() {
                m.insert("type".into(), Value::String("card".into()));
                filled += 1;
            }
        }
        if filled > 0 {
            said.push(format!("type 이 없는 카드 {filled}개에 type:card 를 채웠습니다"));
        }
    }
    // 1b. 같은 구역을 가리키는 묶음 틀은 첫 것만(둘째부터는 읽는 순서 계산을 곱절로 늘린다).
    if let Some(Value::Array(nodes)) = board.get_mut("nodes") {
        let mut frames: HashSet<String> = HashSet::new();
        let before = nodes.len();
        nodes.retain(|n| str_of(n, "type") != Some("group") || str_of(n, "section").is_none_or(|s| frames.insert(s.to_owned())));
        if nodes.len() < before {
            said.push(format!("같은 구역을 가리키는 묶음 틀 {}개를 첫 것만 남기고 뺐습니다", before - nodes.len()));
        }
    }
    // 2. 카드 줄: 문서에 있고 아직 아무도 안 가진 영역만(영역 줄을 가질 수 있는 것은 `type:"card"` 뿐).
    let in_doc: HashSet<&str> = region_list(doc).iter().map(|(r, _)| r.id.as_str()).collect();
    let mut claimed: HashSet<String> = HashSet::new();
    let (mut missing, mut twice) = (0, 0);
    let Some(Value::Array(nodes)) = board.get_mut("nodes") else { return said };
    for node in nodes.iter_mut().filter(|n| is_card(n)) {
        let Some(Value::Array(list)) = node.get_mut("regions") else { continue };
        list.retain(|v| match v.as_str() {
            Some(id) if !in_doc.contains(id) => {
                missing += 1;
                false
            }
            Some(id) => {
                let fresh = claimed.insert(id.to_owned());
                twice += usize::from(!fresh);
                fresh
            }
            None => {
                missing += 1;
                false
            }
        });
    }
    if missing > 0 {
        said.push(format!("없는 영역을 가리키는 카드 줄 {missing}개를 뺐습니다"));
    }
    if twice > 0 {
        said.push(format!("두 카드에 든 영역 {twice}개를 첫 카드에만 남겼습니다"));
    }
    // 3. 카드에 안 든 영역은 카드로 감싼다(보드 아래, 한 열).
    // 구역이 다르면 카드도 나눈다(한 카드가 두 구역에 걸치면 읽는 순서·내보내기의 구역이 흐려진다).
    let orphans: Vec<(&Region, &str)> = region_list(doc).into_iter().filter(|(r, _)| !claimed.contains(&r.id)).collect();
    if !orphans.is_empty() {
        let mut y = nodes.iter().map(|n| int_of(n, "y", 0).saturating_add(int_of(n, "height", 0))).max().map_or(MARGIN, |b| b.saturating_add(CARD_GAP));
        let mut ids = IdGen::new(nodes, 'c');
        for run in orphans.chunk_by(|a, b| a.1 == b.1) {
            let regions: Vec<&Region> = run.iter().map(|(r, _)| *r).collect();
            for (kind, group) in chunk(&regions) {
                let card = card_node(&ids.take(), kind, MARGIN, y, &group);
                y = y.saturating_add(int_of(&card, "height", 0)).saturating_add(CARD_GAP);
                nodes.push(card);
            }
        }
        said.push(format!("카드에 안 든 영역 {}개를 카드로 감쌌습니다", orphans.len()));
    }
    // 4. 끊긴 선.
    let ids: HashSet<String> = nodes.iter().filter_map(|n| str_of(n, "id").map(str::to_owned)).collect();
    if let Some(Value::Array(edges)) = board.get_mut("edges") {
        let before = edges.len();
        edges.retain(|e| str_of(e, "fromNode").is_some_and(|f| ids.contains(f)) && str_of(e, "toNode").is_some_and(|t| ids.contains(t)));
        if edges.len() < before {
            said.push(format!("끝이 없는 선 {}개를 지웠습니다", before - edges.len()));
        }
    }
    if !said.is_empty() {
        doc.board = Value::Object(board).to_string();
    }
    said
}

/// `heal` 이 고칠 것(문서는 안 바꿈). 비어 있으면 불변식이 모두 맞다.
pub fn check(doc: &Document) -> Vec<String> {
    heal(&mut doc.clone())
}

/// `show` 에 싣는 보드 요약: 카드·묶음·선 수, 종류별 카드 수, 가져온 기록.
pub fn summary(doc: &Document) -> Option<Value> {
    let board = parse(&doc.board)?;
    let nodes = board.get("nodes").and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
    let mut kinds: BTreeMap<String, u64> = BTreeMap::new();
    for n in nodes {
        *kinds.entry(str_of(n, "kind").unwrap_or("?").to_owned()).or_insert(0) += 1;
    }
    let cards: Vec<Value> = nodes
        .iter()
        .map(|n| {
            json!({
                "id": n.get("id"), "type": n.get("type"), "kind": n.get("kind"), "title": n.get("title"),
                "x": n.get("x"), "y": n.get("y"), "width": n.get("width"), "height": n.get("height"),
                "regions": n.get("regions"), "section": n.get("section"),
            })
        })
        .collect();
    Some(json!({
        "v": board.get("v"),
        "cards": nodes.iter().filter(|n| is_card(n)).count(),
        "groups": nodes.iter().filter(|n| str_of(n, "type") == Some("group")).count(),
        "edges": board.get("edges").and_then(Value::as_array).map_or(0, Vec::len),
        "kinds": kinds,
        "imported": board.get("imported").cloned().unwrap_or_else(|| json!([])),
        "nodes": cards,
    }))
}

// ---------------------------------------------------------------------------------------------------------------------
// 가져오기

/// 가져오는 옛 파일의 출처 기록(`board.imported[]`). 시각·해시는 호출자가 정한다 — `import` 는 시계·파일을 읽지 않는 순수 함수다.
#[derive(Clone, Debug, Default)]
pub struct ImportFrom {
    /// 옛 파일 경로(보이는 글, 폴더 구분은 `/`).
    pub path: String,
    pub sha256: String,
    /// `YYYY-MM-DDTHH:MM:SSZ`
    pub at: String,
}

/// 가져오기에서 빠진 도면 하나(구속 스케치 — 사용자 2026-12-12: 가져오지 않음).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DroppedDrawing {
    pub region: String,
    /// 이 도면이 내보내던 이름들(그 이름을 읽던 식은 오류가 된다).
    pub names: Vec<String>,
}

/// 가져오기 보고(설계서 5절: 카드 수·묶음 수·못 옮긴 것).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub cards: usize,
    pub groups: usize,
    /// 풀어서 보드 뿌리에 놓은 최상위 구역 수.
    pub flattened_sections: usize,
    /// `flatten`(가능한 구역을 풀음) · `groups`(풀면 결과가 달라져 모두 묶음으로 둠).
    pub strategy: String,
    pub dropped_drawings: Vec<DroppedDrawing>,
    /// 도면이 빠져 결과 글이 달라진(오류가 된) 영역 id — 도면 값을 읽던 식.
    pub changed_regions: Vec<String>,
    /// 도면과 상관없이 가져온 뒤 결과 글이 가져오기 전과 달라진 영역 id(정답지 기준으로 비어야 한다).
    pub mismatched_regions: Vec<String>,
    /// 결과 글을 비교한 영역 수와 그중 같은 수.
    pub compared: usize,
    pub same: usize,
    pub notes: Vec<String>,
}

impl Report {
    pub fn to_json(&self) -> Value {
        json!({
            "cards": self.cards, "groups": self.groups, "flattened_sections": self.flattened_sections, "strategy": self.strategy,
            "dropped_drawings": self.dropped_drawings.iter().map(|d| json!({"region": d.region, "names": d.names})).collect::<Vec<_>>(),
            "changed_regions": self.changed_regions, "mismatched_regions": self.mismatched_regions,
            "compared": self.compared, "same": self.same, "notes": self.notes,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Strategy {
    Flatten,
    Groups,
}

fn drop_drawings(sections: &[Section], dropped: &mut Vec<DroppedDrawing>) -> Vec<Section> {
    sections
        .iter()
        .map(|s| {
            let mut s = s.clone();
            s.regions.retain(|r| match &r.body {
                RegionBody::Drawing(spec) => {
                    dropped.push(DroppedDrawing { region: r.id.clone(), names: drawing::defines(spec) });
                    false
                }
                _ => true,
            });
            s.children = drop_drawings(&s.children, dropped);
            s
        })
        .collect()
}

fn clear_canvas(s: &mut Section) {
    s.regions.iter_mut().for_each(|r| r.canvas = None);
    s.children.iter_mut().for_each(clear_canvas);
}

fn kind_label(kind: &SectionKind) -> &'static str {
    match kind {
        SectionKind::Flow => "구역",
        SectionKind::Canvas => "자유 배치 구역",
        SectionKind::Sequential => "단계",
        SectionKind::Solve => "풀이",
        SectionKind::HiddenIf(_) => "숨김 조건",
    }
}

/// 풀어서 보드 뿌리에 놓을 수 있는 구역: 영역이 있고(없으면 이름·자리가 사라진다) 모르는 키(`extra`)가 없는(있으면 뿌리 구역에 못 실어 사라진다) 평평한 구역.
fn can_flatten(s: &Section) -> bool {
    matches!(s.kind, SectionKind::Flow | SectionKind::Canvas) && s.children.is_empty() && s.area == Area::default() && !s.regions.is_empty() && s.extra.is_empty()
}

struct Builder {
    nodes: Vec<Value>,
    cards: usize,
    groups: usize,
}

impl Builder {
    fn card(&mut self, kind: &str, x: i64, y: i64, regions: &[&Region], title: Option<&str>) -> i64 {
        self.cards += 1;
        let mut node = card_node(&format!("c{}", self.cards), kind, x, y, regions);
        if let (Some(t), Value::Object(m)) = (title.filter(|t| !t.is_empty()), &mut node) {
            m.insert("title".into(), json!(t));
        }
        let h = int_of(&node, "height", 0);
        self.nodes.push(node);
        h
    }

    /// 영역들을 `x` 열에 `y` 부터 카드로 쌓고 아래 끝 y 를 돌려준다(첫 카드에 `title`).
    /// (영역이 없는 구역은 풀지 않고 묶음으로 둔다 — `can_flatten`.)
    fn stack(&mut self, regions: &[&Region], x: i64, mut y: i64, title: Option<&str>) -> i64 {
        let mut title = title;
        for (kind, group) in chunk(regions) {
            y += self.card(kind, x, y, &group, title.take()) + CARD_GAP;
        }
        y
    }

    /// 구역 하나를 묶음 틀 + 안의 카드·자식 묶음으로 놓고 틀 높이를 돌려준다.
    fn group(&mut self, s: &Section, x: i64, y: i64) -> i64 {
        self.groups += 1;
        let at = self.nodes.len();
        let mut node = json!({
            "id": format!("g{}", self.groups), "type": "group", "kind": "group", "section": s.id, "label": s.name.as_deref().filter(|n| !n.is_empty()).unwrap_or_else(|| kind_label(&s.kind)),
            "x": x, "y": y, "width": COL_WIDTH + 2 * GROUP_PAD, "height": 0,
        });
        if let (Some(name), Value::Object(m)) = (s.name.as_deref().filter(|n| !n.is_empty()), &mut node) {
            m.insert("title".into(), json!(name));
        }
        self.nodes.push(node);
        let regions: Vec<&Region> = s.regions.iter().collect();
        let mut bottom = self.stack(&regions, x + GROUP_PAD, y + GROUP_HEAD, None);
        for child in &s.children {
            bottom += self.group(child, x + GROUP_PAD, bottom);
            bottom += CARD_GAP;
        }
        let height = bottom - y + GROUP_PAD - CARD_GAP;
        if let Some(Value::Object(m)) = self.nodes.get_mut(at) {
            m.insert("height".into(), json!(height));
        }
        height
    }
}

/// 가져온 문서 한 벌(보드 층 포함)을 만든다. `old` 는 도면이 이미 빠진 문서.
fn convert(old: &Document, strategy: Strategy, from: &ImportFrom) -> (Document, Builder, usize) {
    let mut b = Builder { nodes: Vec::new(), cards: 0, groups: 0 };
    let mut root = Section { id: "board".into(), kind: SectionKind::Flow, ..Section::default() };
    let mut sections = old.sections.clone();
    sections.iter_mut().for_each(clear_canvas);
    // 보드 뿌리 구역 id 와 겹치는 옛 구역은 이름을 바꾼다(구역 id 는 표시용이다). 새 이름은 옛 문서의 어느 구역 id 와도 겹치지 않게 고른다.
    fn ids(sections: &[Section], out: &mut HashSet<String>) {
        for s in sections {
            out.insert(s.id.clone());
            ids(&s.children, out);
        }
    }
    fn rename(sections: &mut [Section], to: &str) {
        for s in sections {
            if s.id == "board" {
                s.id = to.into();
            }
            rename(&mut s.children, to);
        }
    }
    let mut taken = HashSet::new();
    ids(&sections, &mut taken);
    if taken.contains("board") {
        let fresh = std::iter::once("board.old".to_owned()).chain((2..).map(|n| format!("board.old.{n}"))).find(|id| !taken.contains(id)).unwrap_or_default();
        rename(&mut sections, &fresh);
    }
    let (mut col, mut flattened) = (0_i64, 0);
    for s in &sections {
        let x = MARGIN + col * (COL_WIDTH + 2 * GROUP_PAD + COL_GAP);
        if strategy == Strategy::Flatten && can_flatten(s) {
            let regions: Vec<&Region> = s.regions.iter().collect();
            b.stack(&regions, x, MARGIN, s.name.as_deref());
            root.regions.extend(s.regions.iter().cloned());
            flattened += 1;
        } else {
            b.group(s, x, MARGIN);
            root.children.push(s.clone());
        }
        col += 1;
    }
    let mut board = Map::new();
    board.insert("v".into(), json!(1));
    board.insert("nodes".into(), Value::Array(b.nodes.clone()));
    board.insert("edges".into(), json!([]));
    board.insert("imported".into(), json!([{"from": from.path, "sha256": from.sha256, "at": from.at, "ids": {}}]));
    let doc = Document { id: format!("b-{}", from.sha256.chars().take(12).collect::<String>()), meta: old.meta.clone(), sections: vec![root], board: Value::Object(board).to_string() };
    (doc, b, flattened)
}

fn results_of(doc: &Document) -> BTreeMap<String, pad_core::Evaluation> {
    pad_core::evaluate_document(doc, &(), &pad_units::UnitTable::builtin()).regions
}

/// 옛 `.odpad` 문서를 보드로 가져온다(설계서 5절). 순수 함수 — 파일·시계를 읽지 않는다(`from` 이 출처 기록).
/// 도면(구속 스케치)은 빠지고(사용자 2026-12-12) 그 값을 읽던 식은 오류로 남으며 `Report` 에 적는다.
/// 최상위 구역은 풀 수 있으면 풀어 보드 뿌리에 놓고, 풀면 영역 결과 글이 달라지면(설계서 7.2 '범위가 달라져 값이 바뀜') 풀지 않고 모두 묶음으로 둔다 — 판정은 도면을 뺀 문서와 결과 글을 직접 견줘 한다.
pub fn import(old: &Document, from: &ImportFrom) -> (Document, Report) {
    let mut report = Report::default();
    let stripped = Document { sections: drop_drawings(&old.sections, &mut report.dropped_drawings), ..old.clone() };
    let want = results_of(&stripped);
    let mismatches = |doc: &Document| -> Vec<String> {
        let got = results_of(doc);
        want.iter().filter(|(id, e)| got.get(*id) != Some(*e)).map(|(id, _)| id.clone()).chain(got.keys().filter(|id| !want.contains_key(*id)).cloned()).collect()
    };
    let (mut doc, mut b, mut flattened) = convert(&stripped, Strategy::Flatten, from);
    report.strategy = "flatten".into();
    let mut bad = mismatches(&doc);
    if !bad.is_empty() {
        let (d, bb, f) = convert(&stripped, Strategy::Groups, from);
        let bad2 = mismatches(&d);
        if bad2.len() <= bad.len() {
            (doc, b, flattened, bad) = (d, bb, f, bad2);
            report.strategy = "groups".into();
            report.notes.push("구역을 풀면 영역 결과가 달라져 모두 묶음으로 두었습니다".into());
        } else {
            report.notes.push("구역을 풀면 영역 결과가 달라지지만 묶음은 더 달라져 풀어 두었습니다".into());
        }
    }
    report.cards = b.cards;
    report.groups = b.groups;
    report.flattened_sections = flattened;
    report.compared = want.len();
    report.same = want.len() - bad.iter().filter(|id| want.contains_key(*id)).count();
    report.mismatched_regions = bad;
    if !report.dropped_drawings.is_empty() {
        let was = results_of(old);
        let now = results_of(&doc);
        let gone: HashSet<&str> = report.dropped_drawings.iter().map(|d| d.region.as_str()).collect();
        report.changed_regions = was.iter().filter(|(id, e)| !gone.contains(id.as_str()) && now.get(*id) != Some(*e) && !report.mismatched_regions.contains(id)).map(|(id, _)| id.clone()).collect();
        report.notes.push(format!("도면 {}개는 가져오지 않았습니다 — 그 값을 읽던 식 {}개는 오류로 보입니다", report.dropped_drawings.len(), report.changed_regions.len()));
    }
    if old.meta.protected {
        report.notes.push("보호 사본입니다 — 정적 영역은 고칠 수 없는 카드로 들어옵니다".into());
    }
    (doc, report)
}

// ---------------------------------------------------------------------------------------------------------------------
// 내보내기 읽는 순서

/// 카드·묶음을 읽는 순서로 줄 세울 때 쓰는 한 칸.
struct Unit<'a> {
    node: &'a Value,
    y: i64,
    x: i64,
}

/// 윗변 y 로 띠를 나누고 띠 안에서는 x 순(설계서 6절 `[AI 제안]`): 띠의 첫 카드 높이의 절반 안에 윗변이 드는 카드는 같은 띠다.
fn band_order(mut units: Vec<Unit<'_>>) -> Vec<Unit<'_>> {
    let id = |u: &Unit<'_>| str_of(u.node, "id").unwrap_or("").to_owned();
    units.sort_by_cached_key(|u| (u.y, u.x, id(u)));
    let (mut top, mut height, mut band) = (None::<i64>, 0_i64, 0_i64);
    let mut keyed: Vec<(i64, Unit<'_>)> = Vec::with_capacity(units.len());
    for u in units {
        if top.is_none_or(|t| u.y.saturating_sub(t) >= (height / 2).max(1)) {
            band += 1;
            top = Some(u.y);
            height = int_of(u.node, "height", 0);
        }
        keyed.push((band, u));
    }
    keyed.sort_by_cached_key(|(band, u)| (*band, u.x, id(u)));
    keyed.into_iter().map(|(_, u)| u).collect()
}

struct Order<'a> {
    by_id: HashMap<&'a str, &'a Region>,
    /// 영역 id → 든 구역 id.
    home: HashMap<&'a str, &'a str>,
    /// 구역 id → 구역(자식 포함 전부).
    section: HashMap<&'a str, &'a Section>,
    /// 구역 id → 부모 구역 id(최상위는 없음).
    parent: HashMap<&'a str, &'a str>,
    nodes: Vec<&'a Value>,
    used: HashSet<String>,
    /// 이미 낸 구역 id — 같은 구역을 가리키는 틀이 여럿이거나 같은 id 구역이 겹쳐 있어도 구역은 한 번만 낸다(곱절 늘어남·무한 재귀 방지).
    emitted: HashSet<String>,
}

impl<'a> Order<'a> {
    fn new(doc: &'a Document, nodes: Vec<&'a Value>) -> Self {
        let list = region_list(doc);
        fn walk<'a>(sections: &'a [Section], parent: Option<&'a str>, map: &mut HashMap<&'a str, &'a Section>, up: &mut HashMap<&'a str, &'a str>) {
            for s in sections {
                map.insert(s.id.as_str(), s);
                if let Some(p) = parent {
                    up.insert(s.id.as_str(), p);
                }
                walk(&s.children, Some(s.id.as_str()), map, up);
            }
        }
        let (mut section, mut parent) = (HashMap::new(), HashMap::new());
        walk(&doc.sections, None, &mut section, &mut parent);
        Order {
            by_id: list.iter().map(|(r, _)| (r.id.as_str(), *r)).collect(),
            home: list.iter().map(|(r, s)| (r.id.as_str(), *s)).collect(),
            section,
            parent,
            nodes,
            used: HashSet::new(),
            emitted: HashSet::new(),
        }
    }

    /// 카드가 속한 구역: 첫 영역이 든 구역(영역이 없으면 None).
    fn card_home(&self, node: &Value) -> Option<&'a str> {
        node.get("regions")?.as_array()?.iter().filter_map(Value::as_str).find_map(|id| self.home.get(id).copied())
    }

    /// 구역 `sec` 안을 읽는 수준: 최상위 구역(보드 뿌리)이나 그 바로 아래는 뿌리 수준(None), 더 깊으면 그 구역.
    fn level(&self, sec: &'a str) -> Option<&'a str> {
        match self.parent.get(sec) {
            None => None,
            Some(_) => Some(sec),
        }
    }

    /// 묶음 틀(그 구역이 `sec`)이 놓이는 수준: 부모 구역 쪽 수준.
    fn group_level(&self, sec: &'a str) -> Option<&'a str> {
        self.parent.get(sec).copied().and_then(|p| self.level(p))
    }

    /// 수준 `at`(None = 뿌리 수준) 바로 안의 카드·묶음, 읽는 순서로.
    fn units(&self, at: Option<&str>) -> Vec<Unit<'a>> {
        let out: Vec<Unit<'a>> = self
            .nodes
            .iter()
            .copied()
            .filter(|n| match str_of(n, "type") {
                Some("group") => str_of(n, "section").and_then(|id| self.section.get_key_value(id)).is_some_and(|(sec, _)| self.group_level(sec) == at),
                None | Some("card") if is_card(n) => self.card_home(n).map_or(at.is_none(), |h| self.level(h) == at),
                _ => false,
            })
            .map(|node| Unit { node, y: int_of(node, "y", 0), x: int_of(node, "x", 0) })
            .collect();
        band_order(out)
    }

    fn regions_of(&mut self, node: &Value) -> Vec<Region> {
        let ids = node.get("regions").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        let mut out = Vec::new();
        for id in ids {
            if let (Some(r), true) = (self.by_id.get(id), self.used.insert(id.to_owned())) {
                out.push((*r).clone());
            }
        }
        out
    }

    /// `at` 수준의 조각들을 순서대로 구역으로 낸다. 이름 없는 영역 줄은 이어 붙여 한 구역으로 묶는다.
    fn pieces(&mut self, at: Option<&str>, tag: &str) -> Vec<Section> {
        let mut out: Vec<Section> = Vec::new();
        let mut run: Vec<Region> = Vec::new();
        let mut runs = 0;
        let flush = |run: &mut Vec<Region>, out: &mut Vec<Section>, runs: &mut usize| {
            if !run.is_empty() {
                *runs += 1;
                out.push(Section { id: format!("{tag}#{runs}"), regions: std::mem::take(run), ..Section::default() });
            }
        };
        for unit in self.units(at) {
            let node = unit.node;
            if str_of(node, "type") == Some("group") {
                flush(&mut run, &mut out, &mut runs);
                let Some(sec) = str_of(node, "section").and_then(|id| self.section.get(id).copied()) else { continue };
                if !self.emitted.insert(sec.id.clone()) {
                    continue;
                }
                let mut inner = self.pieces(Some(sec.id.as_str()), &sec.id);
                let name = str_of(node, "title").map(str::to_owned).filter(|t| !t.is_empty()).or_else(|| sec.name.clone());
                // 안쪽 첫 이름 없는 줄은 묶음 구역의 영역이 되고, 나머지는 그 자식이다.
                let run_head = format!("{}#", sec.id);
                let regions = if inner.first().is_some_and(|s| s.name.is_none() && s.id.starts_with(&run_head)) { inner.remove(0).regions } else { Vec::new() };
                out.push(Section { id: sec.id.clone(), name, kind: sec.kind.clone(), area: sec.area, regions, children: inner, extra: sec.extra.clone() });
                continue;
            }
            let regions = self.regions_of(node);
            // 영역이 없는 카드는 내보내기 순서에서 뺀다(제목이 있어도) — 화면 번호(`card_order`)가 영역 없는 카드를 세지 않는 것과 같은 목록(결함 찾기 1회차 8).
            if regions.is_empty() {
                continue;
            }
            match str_of(node, "title").filter(|t| !t.is_empty()) {
                Some(title) => {
                    flush(&mut run, &mut out, &mut runs);
                    out.push(Section { id: format!("{}#t", str_of(node, "id").unwrap_or("")), name: Some(title.to_owned()), regions, ..Section::default() });
                }
                None => run.extend(regions),
            }
        }
        flush(&mut run, &mut out, &mut runs);
        out
    }
}

/// 내보내기용 읽는 순서 사본(설계서 6절): 카드를 윗변 y 로 띠를 나눠 띠 안에서는 x 순으로, 묶음은 그 틀의 자리에서 한 덩어리로, 카드 안 줄은 `regions[]` 순서로 영역을 다시 줄 세운다.
/// 제목이 있는 카드는 이름 붙은 구역(내보내기에서 제목 줄)이 된다. 보드가 없으면 문서 그대로의 사본이다. 계산하지 않는 복사본 — 영역 id 는 그대로라 결과는 원본 문서에서 가져온다.
/// 어느 카드에도 안 든 영역은 맨 뒤에 문서 순서로 붙여 내보내기에서 사라지지 않게 한다.
pub fn reading_order(doc: &Document) -> Document {
    let Some(board) = parse(&doc.board) else { return doc.clone() };
    let nodes: Vec<&Value> = board.get("nodes").and_then(Value::as_array).into_iter().flatten().collect();
    let mut order = Order::new(doc, nodes);
    let mut sections = order.pieces(None, "board");
    let rest: Vec<Region> = region_list(doc).into_iter().map(|(r, _)| r).filter(|r| !order.used.contains(&r.id)).cloned().collect();
    if !rest.is_empty() {
        sections.push(Section { id: "board#rest".into(), regions: rest, ..Section::default() });
    }
    Document { sections, ..doc.clone() }
}

/// 영역이 든 카드의 내보내기용 정보(설계서 6절): 카드 종류·보기 상태(`view`)·이 카드로 `pick` 선을 긋는 카드들의 첫 영역 id.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CardInfo {
    pub id: String,
    pub kind: String,
    pub view: Value,
    /// `kind:"pick"` 선의 `fromNode` 카드(선정기)의 첫 영역 id들 — 부품 카드가 '선정기가 고른 줄'을 찾는 데 쓴다.
    pub pick_from: Vec<String>,
}

/// 영역 id → 그 영역이 든 카드 정보. 보드가 없으면 빈 표. 카드 `kind` 가 없으면 영역 종류로 정한다(`card_kind`).
pub fn region_cards(doc: &Document) -> HashMap<String, CardInfo> {
    let Some(board) = parse(&doc.board) else { return HashMap::new() };
    let nodes: Vec<&Value> = board.get("nodes").and_then(Value::as_array).into_iter().flatten().filter(|n| is_card(n)).collect();
    let by_id: HashMap<&str, &Region> = region_list(doc).into_iter().map(|(r, _)| (r.id.as_str(), r)).collect();
    let first_region = |node: &Value| node.get("regions").and_then(Value::as_array).and_then(|a| a.iter().find_map(Value::as_str)).map(str::to_owned);
    let edges: Vec<&Value> = board.get("edges").and_then(Value::as_array).into_iter().flatten().collect();
    let mut out = HashMap::new();
    for node in &nodes {
        let Some(id) = str_of(node, "id") else { continue };
        let regions: Vec<&str> = node.get("regions").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let kind = str_of(node, "kind").map(str::to_owned).or_else(|| regions.iter().find_map(|r| by_id.get(r)).map(|r| card_kind(r).to_owned())).unwrap_or_default();
        let pick_from: Vec<String> = edges
            .iter()
            .filter(|e| str_of(e, "kind") == Some("pick") && str_of(e, "toNode") == Some(id))
            .filter_map(|e| nodes.iter().find(|n| str_of(n, "id") == str_of(e, "fromNode")).and_then(|n| first_region(n)))
            .collect();
        let info = CardInfo { id: id.to_owned(), kind, view: node.get("view").filter(|v| v.is_object()).cloned().unwrap_or(Value::Null), pick_from };
        for r in regions {
            out.entry(r.to_owned()).or_insert_with(|| info.clone());
        }
    }
    out
}

/// 내보내기 순서(`reading_order`)에 나오는 카드 id들 — 화면 '읽는 순서 미리 보기'의 번호가 이 목록의 자리다(영역이 없는 카드는 내보내기에 나오지 않으므로 빠진다).
pub fn card_order(doc: &Document) -> Vec<String> {
    let owner = region_cards(doc);
    let ordered = reading_order(doc);
    let mut seen = HashSet::new();
    region_list(&ordered).into_iter().filter_map(|(r, _)| owner.get(&r.id)).filter(|c| seen.insert(c.id.clone())).map(|c| c.id.clone()).collect()
}

/// 보드 경고를 한 글로 합친다(CLI 응답용).
pub fn warnings_text(warnings: &[Warning]) -> Vec<String> {
    warnings.iter().filter(|w| matches!(w, Warning::BoardHealed { .. })).map(ToString::to_string).collect()
}
