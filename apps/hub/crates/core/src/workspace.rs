//! 작업 공간(열린 도구 탭) 상태 — 파이썬 판 `drawbom/ui/workspace.py` 를 옮긴 것(원본 work-drawbom aaf5608).
//!
//! 열린 탭 하나 = **인스턴스**. 같은 도구를 여러 번 열 수 있고 번호로 가른다. 인스턴스 id 는 1번이면 도구 키 그대로
//! (`"bom_compare"`), 2번부터 `"bom_compare#2"`. 설정 섹션·화면 키도 이 id 를 쓴다.
//!
//! 저장 형식은 파이썬 판과 같다(설정 `ui` 섹션 `workspace`) — 두 판이 같은 `settings.json` 을 오가도 깨지지 않게:
//! `{"version":1,"split":{"on","ratio"},"panes":{"left":[id…],"right":[id…]},"active":{"left","right"},"focus",
//!   "instances":{id:{tool,num,label,hide_paren,color,pinned}},"split_memory":{…}(분할을 끈 동안만)}`.
//! 읽기는 [`norm_workspace`] 가 파이썬 판과 같은 규칙으로 다듬는다(없는 도구·겹친 id·범위 밖 비율은 버림).
//!
//! 표시 이름 규칙([`display_name`]): ① 사용자 글자 = `label` 이 비어 있지 않고 번호와 다르면 그 글자 ② 괄호 숨김이면 `도구`
//! (글자가 있으면 `도구 글자`) ③ 글자가 있으면 `도구 (글자)` ④ 같은 도구가 둘 이상이면 `도구 (번호)`, 하나면 `도구`.
//!
//! 설정 파일 읽고 쓰기는 이 모듈이 하지 않는다 — `settings`(잠금·`.prev`·schema)가 한 길로 한다. 작업 공간·프리셋은 `ui` 섹션의 키를
//! **통째로 바꿔** 저장한다([`crate::settings::replace_in_section`] — 원본 `save_workspace`).

use std::collections::BTreeMap;

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::py::truthy;

pub const VERSION: u32 = 1;
/// 설정 `ui` 섹션 키(원본 `WS_KEY`·`OLD_KEY`·`SPLIT_MEMORY_KEY`)
pub const WS_KEY: &str = "workspace";
pub const OLD_KEY: &str = "tab_split";
pub const SPLIT_MEMORY_KEY: &str = "split_memory";
pub const PRESETS_KEY: &str = "layout_presets";
pub const LABEL_MAX: usize = 30;
pub const PRESET_MAX: usize = 20; // [사용자 2026-10-02] 프리셋 최대 수(원본 workspace.py)
pub const PRESET_NAME_MAX: usize = 30; // [사용자 2026-10-02] 프리셋 이름 최대 글자 수
/// 분할 비율 기본·범위(원본 `ui/theme.py` 125–126줄)
pub const TAB_SPLIT_RATIO: f64 = 0.5;
// 저장 비율의 바깥 한계(R0705, 사용자 2026-11-26 "화면 나누기 … 더 줄일 수 있게"): 0.2~0.8 → 0.05~0.95. 칸이 실제로 얼마까지 좁아지는지는 비율이 아니라 칸의 최소 폭(px, web/js/panes.js `PANE_MIN`)이 정하고,
// 이 값은 저장값이 엉뚱한 곳에 가지 않게 하는 안전 한계다(최소 폭 112px ÷ 가장 넓은 화면 2240px = 0.05). 옛 저장값(0.2~0.8 안)은 그대로 읽힌다.
pub const TAB_SPLIT_MIN: f64 = 0.05;
pub const TAB_SPLIT_MAX: f64 = 0.95;
/// 옛 저장 칸이 비었을 때 다시 세우는 첫 도구(원본 `DEFAULT_TOOLS`) — 이미 쓰던 사람의 모습을 바꾸지 않는다
pub const DEFAULT_TOOLS: [&str; 1] = ["shortcuts"];
/// 아무 자료도 없는 새 설치(`Source::New`)가 처음 여는 도구 — 바로가기는 빈 칸 셋이라 첫 화면에 보일 것이 없다(R0746 가9, 사용자 2026-12-10). [+] 도구 모음에는 그대로 있다
pub const NEW_INSTALL_TOOLS: [&str; 1] = ["todo"];
/// 0.3.x 때 탭 순서(원본 `OLD_ORDER`)
const OLD_ORDER: [&str; 5] = ["shortcuts", "drawing_path", "drawing_index", "bom_compare", "todo"];
/// 탭 색상 라벨 기본 8색(원본 `core/labeltags.py` `BUILTIN` — W1 이 labeltags 를 가져오면 그쪽으로)
pub const BUILTIN_COLORS: [&str; 8] = ["red", "orange", "yellow", "green", "teal", "blue", "purple", "pink"];

/// 도구 목록(순서 = 도구 모음·명령 찾기·탭 기본 순서) — 원본 `ui/app.py` 109줄 `TOOLS`: (키, 이름, 짧은 설명, 아이콘 글자)에 분류를 더했다.
/// 분류(`cat`)는 기본 · 도면 · BOM · 설계 계산(아직 도구 없음) 순서이고 여기에만 적는다. 같은 분류는 붙여 둔다 — 화면은 분류가 바뀌는 자리에 제목을 그린다(사용자 2026-12-15).
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Tool {
    pub key: &'static str,
    pub cat: &'static str,
    pub name: &'static str,
    pub desc: &'static str,
    pub icon: &'static str,
}
pub const TOOLS: [Tool; 7] = [
    Tool { key: "shortcuts", cat: "기본", name: "바로가기", desc: "자주 여는 파일·폴더·프로그램 버튼", icon: "바" },
    Tool { key: "todo", cat: "기본", name: "할 일 관리", desc: "칸반·달력으로 할 일 정리", icon: "할" },
    Tool { key: "drawing_index", cat: "도면", name: "도면 검색", desc: "제품명·업체·경로로 도면 폴더 찾기", icon: "검" },
    Tool { key: "drawing_path", cat: "도면", name: "도면 복사", desc: "BOM 엑셀 도면번호로 도면 파일 찾아 복사·분류 배포", icon: "복" },
    Tool { key: "dwg_edit", cat: "도면", name: "도면 수정", desc: "폴더의 도면을 한꺼번에 고침(저장 형식·레이어·글자)", icon: "수" },
    Tool { key: "bom_compare", cat: "BOM", name: "BOM 비교", desc: "두 BOM의 추가·삭제·변경", icon: "비" },
    Tool { key: "bom_check", cat: "BOM", name: "BOM 검사", desc: "BOM검사", icon: "대" },
];

/// 이 실행에서 열 수 있는 도구 키(원본 `tool_catalog` — 프로필 없는 DrawBOM 기준)
pub fn tool_keys() -> Vec<String> {
    TOOLS.iter().map(|t| t.key.to_string()).collect()
}

/// 도구 키 → 이름(원본 `tab_label`)
pub fn tool_names() -> BTreeMap<String, String> {
    TOOLS.iter().map(|t| (t.key.to_string(), t.name.to_string())).collect()
}

// ════════════════════════════════════════════════════════════════════════
//  자료 꼴
// ════════════════════════════════════════════════════════════════════════
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
}
pub const SIDES: [Side; 2] = [Side::Left, Side::Right];

impl Side {
    pub fn parse(s: &str) -> Option<Side> {
        match s {
            "left" => Some(Side::Left),
            "right" => Some(Side::Right),
            _ => None,
        }
    }
    pub fn other(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

/// 칸(왼쪽·오른쪽)마다 하나씩
#[derive(Clone, Debug, PartialEq, Serialize, Default)]
pub struct PerSide<T> {
    pub left: T,
    pub right: T,
}
impl<T> PerSide<T> {
    pub fn get(&self, s: Side) -> &T {
        match s {
            Side::Left => &self.left,
            Side::Right => &self.right,
        }
    }
    pub fn get_mut(&mut self, s: Side) -> &mut T {
        match s {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
        }
    }
}

/// 인스턴스 정보(원본 `norm_meta`)
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Meta {
    pub tool: String,
    pub num: u32,
    pub label: String,
    pub hide_paren: bool,
    pub color: Option<String>,
    pub pinned: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Split {
    pub on: bool,
    pub ratio: f64,
}

/// 분할을 끄기 전 오른쪽 칸 기억(원본 1.7.0 `split_memory`)
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SplitMemory {
    pub right: Vec<String>,
    pub active_right: String,
    pub active_left: Option<String>,
    pub focus: Side,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Workspace {
    pub version: u32,
    pub split: Split,
    pub panes: PerSide<Vec<String>>,
    pub active: PerSide<Option<String>>,
    pub focus: Side,
    pub instances: BTreeMap<String, Meta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_memory: Option<SplitMemory>,
}

/// 시작 상태의 출처(원본 `initial`)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Saved,
    Upgraded,
    New,
}

// ════════════════════════════════════════════════════════════════════════
//  id·이름
// ════════════════════════════════════════════════════════════════════════
pub fn inst_id(tool: &str, num: u32) -> String {
    if num <= 1 {
        tool.to_string()
    } else {
        format!("{tool}#{num}")
    }
}

/// `"bom_compare#2"` → (`"bom_compare"`, 2). 번호가 없거나 틀리면 1번.
pub fn parse_id(iid: &str) -> (String, u32) {
    if let Some((tool, n)) = iid.rsplit_once('#') {
        if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(num) = n.parse::<u32>() {
                if num >= 2 {
                    return (tool.to_string(), num);
                }
            }
        }
        return (tool.to_string(), 1);
    }
    (iid.to_string(), 1)
}

/// 설정 섹션 이름 — 1번은 `base` 그대로(0.3.x 호환), n 번은 `base#n`
pub fn section_name(base: &str, num: u32) -> String {
    inst_id(base, num)
}

/// 공백 정리 + 최대 `LABEL_MAX` 글자(원본 `norm_label`). 문자열·0 아닌 숫자만 글자로 본다.
pub fn norm_label(v: Option<&Value>) -> String {
    let s = match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) if n.as_f64() != Some(0.0) => n.to_string(),
        _ => String::new(),
    };
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(LABEL_MAX).collect()
}

/// 색상 라벨 키인가 — 기본 8색 또는 사용자 색 `#rrggbb`(원본 `labeltags.is_label`)
pub fn is_label(s: &str) -> bool {
    BUILTIN_COLORS.contains(&s) || (s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()))
}

pub fn norm_meta(v: Option<&Value>, iid: &str) -> Meta {
    let (tool, num) = parse_id(iid);
    let obj = v.and_then(Value::as_object);
    let get = |k: &str| obj.and_then(|o| o.get(k));
    let color = get("color").and_then(Value::as_str).filter(|c| is_label(c)).map(str::to_string);
    Meta {
        tool,
        num,
        label: norm_label(get("label")),
        hide_paren: get("hide_paren").is_some_and(truthy),
        color,
        pinned: get("pinned") == Some(&Value::Bool(true)),
    }
}

fn custom_label(meta: &Meta) -> String {
    let lb = norm_label(Some(&Value::String(meta.label.clone())));
    if !lb.is_empty() && lb != meta.num.to_string() {
        lb
    } else {
        String::new()
    }
}

/// 탭 제목. `count` = 같은 도구가 열린 수.
pub fn display_name(meta: &Meta, tool_name: &str, count: usize) -> String {
    let custom = custom_label(meta);
    if meta.hide_paren {
        return if custom.is_empty() { tool_name.to_string() } else { format!("{tool_name} {custom}") };
    }
    if !custom.is_empty() {
        return format!("{tool_name} ({custom})");
    }
    if count > 1 {
        return format!("{tool_name} ({})", meta.num);
    }
    tool_name.to_string()
}

/// 괄호 안 글자(이름 바꾸기 창의 기본값) — 사용자 글자 또는 번호
pub fn paren_text(meta: &Meta) -> String {
    let c = custom_label(meta);
    if c.is_empty() {
        meta.num.to_string()
    } else {
        c
    }
}

// ════════════════════════════════════════════════════════════════════════
//  상태 다듬기
// ════════════════════════════════════════════════════════════════════════
/// 비율 다듬기(원본 `norm_ratio`): 숫자(또는 숫자 글자)만, 아니면 기본값. 0.05~0.95(R0705 — 옛 0.2~0.8), 소수 셋째 자리.
pub fn norm_ratio(v: Option<&Value>) -> f64 {
    let r = match v {
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        _ => None,
    };
    let r = r.filter(|x| x.is_finite()).unwrap_or(TAB_SPLIT_RATIO);
    (r.clamp(TAB_SPLIT_MIN, TAB_SPLIT_MAX) * 1000.0).round() / 1000.0
}

fn str_list(v: Option<&Value>) -> Vec<&str> {
    v.and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default()
}

impl Workspace {
    pub fn empty() -> Workspace {
        Workspace {
            version: VERSION,
            split: Split { on: false, ratio: TAB_SPLIT_RATIO },
            panes: PerSide::default(),
            active: PerSide { left: None, right: None },
            focus: Side::Left,
            instances: BTreeMap::new(),
            split_memory: None,
        }
    }

    /// 설정에 쓸 JSON
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("Workspace 는 늘 JSON 이 된다")
    }

    pub fn all_ids(&self) -> Vec<String> {
        self.panes.left.iter().chain(self.panes.right.iter()).cloned().collect()
    }

    pub fn side_of(&self, iid: &str) -> Option<Side> {
        SIDES.into_iter().find(|s| self.panes.get(*s).iter().any(|i| i == iid))
    }

    pub fn count_open(&self, tool: &str) -> usize {
        self.all_ids().iter().filter(|i| parse_id(i).0 == tool).count()
    }

    pub fn is_pinned(&self, iid: &str) -> bool {
        self.instances.get(iid).is_some_and(|m| m.pinned)
    }

    /// {id: 표시 이름}(원본 `labels`)
    pub fn labels(&self, tool_names: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        for iid in self.all_ids() {
            let meta = self.instances.get(&iid).cloned().unwrap_or_else(|| norm_meta(None, &iid));
            let name = tool_names.get(&meta.tool).cloned().unwrap_or_else(|| meta.tool.clone());
            out.insert(iid, display_name(&meta, &name, self.count_open(&meta.tool)));
        }
        out
    }

    /// 열린 것 중 비어 있는 가장 작은 번호(원본 `free_num`)
    pub fn free_num(&self, tool: &str) -> u32 {
        let used: Vec<u32> = self.all_ids().iter().map(|i| parse_id(i)).filter(|(t, _)| t == tool).map(|(_, n)| n).collect();
        (1..).find(|n| !used.contains(n)).unwrap_or(1)
    }

    fn fix_active(&mut self, side: Side, removed_index: Option<usize>) {
        let lst = self.panes.get(side).clone();
        if self.active.get(side).as_ref().is_some_and(|a| lst.contains(a)) {
            return;
        }
        *self.active.get_mut(side) = if lst.is_empty() {
            None
        } else {
            let i = removed_index.map_or(0, |r| r.min(lst.len() - 1));
            Some(lst[i].clone())
        };
    }
}

/// 새 설치 — `tools` 를 왼쪽 칸에 하나씩(원본 `new_workspace`)
pub fn new_workspace(tools: &[&str], available: &[String]) -> Workspace {
    let mut ws = Workspace::empty();
    for t in tools {
        if available.iter().any(|a| a == t) {
            let iid = inst_id(t, 1);
            ws.panes.left.push(iid.clone());
            ws.instances.insert(iid.clone(), norm_meta(None, &iid));
        }
    }
    ws.active.left = ws.panes.left.first().cloned();
    ws
}

/// 저장된 workspace 를 다듬는다(원본 `norm_workspace`). `available` = 이 실행에서 열 수 있는 도구 키 — 없는 도구·배포판에서 뺀
/// 도구의 인스턴스는 건너뛴다(그 설정 섹션은 그대로 둔다).
pub fn norm_workspace(v: &Value, available: &[String]) -> Workspace {
    let empty = Map::new();
    let obj = v.as_object().unwrap_or(&empty);
    let split = obj.get("split").and_then(Value::as_object);
    let on = split.and_then(|s| s.get("on")).is_some_and(truthy);
    let ratio = norm_ratio(split.and_then(|s| s.get("ratio")));
    let raw_inst = obj.get("instances").and_then(Value::as_object);
    let raw_panes = obj.get("panes").and_then(Value::as_object);

    let mut seen: Vec<String> = Vec::new();
    let mut ws = Workspace::empty();
    for side in SIDES {
        let key = if side == Side::Left { "left" } else { "right" };
        for raw in str_list(raw_panes.and_then(|p| p.get(key))) {
            if seen.iter().any(|s| s == raw) {
                continue;
            }
            let (tool, num) = parse_id(raw);
            let iid = inst_id(&tool, num);
            if !available.contains(&tool) || seen.contains(&iid) {
                continue;
            }
            seen.push(iid.clone());
            ws.panes.get_mut(side).push(iid.clone());
            ws.instances.insert(iid.clone(), norm_meta(raw_inst.and_then(|m| m.get(&iid)), &iid));
        }
    }
    if !on {
        let right = std::mem::take(&mut ws.panes.right);
        ws.panes.left.extend(right);
    }
    ws.split = Split { on, ratio };
    let act = obj.get("active").and_then(Value::as_object);
    for side in SIDES {
        let key = if side == Side::Left { "left" } else { "right" };
        let a = act.and_then(|m| m.get(key)).and_then(Value::as_str);
        let lst = ws.panes.get(side);
        *ws.active.get_mut(side) = match a {
            Some(a) if lst.iter().any(|i| i == a) => Some(a.to_string()),
            _ => lst.first().cloned(),
        };
    }
    let act_right = act.and_then(|m| m.get("right")).and_then(Value::as_str);
    let focus_raw = obj.get("focus").and_then(Value::as_str).and_then(Side::parse);
    if !on && act_right.is_some_and(|a| ws.panes.left.iter().any(|i| i == a)) && focus_raw == Some(Side::Right) {
        ws.active.left = act_right.map(str::to_string); // 분할이 꺼진 채 저장됐으면 보던 탭
    }
    ws.focus = if on { focus_raw.unwrap_or(Side::Left) } else { Side::Left };
    if !on {
        // 1.7.0 — 분할 기억(꺼져 있을 때만 뜻이 있다)
        ws.split_memory = norm_split_memory(obj.get(SPLIT_MEMORY_KEY), &ws.panes.left);
    }
    ws
}

/// 분할을 끌 때 기억한 오른쪽 칸 다듬기(원본 `norm_split_memory`) — 지금 열린 탭(`ids`)만 남기고, 남은 것이 없으면 None
pub fn norm_split_memory(v: Option<&Value>, ids: &[String]) -> Option<SplitMemory> {
    let obj = v?.as_object()?;
    let mut right: Vec<String> = Vec::new();
    for iid in str_list(obj.get("right")) {
        if ids.iter().any(|i| i == iid) && !right.iter().any(|r| r == iid) {
            right.push(iid.to_string());
        }
    }
    if right.is_empty() {
        return None;
    }
    let active_right = obj
        .get("active_right")
        .and_then(Value::as_str)
        .filter(|a| right.iter().any(|r| r == a))
        .map_or_else(|| right[0].clone(), str::to_string);
    let active_left = obj
        .get("active_left")
        .and_then(Value::as_str)
        .filter(|a| ids.iter().any(|i| i == a) && !right.iter().any(|r| r == a))
        .map(str::to_string);
    let focus = obj.get("focus").and_then(Value::as_str).and_then(Side::parse).unwrap_or(Side::Left);
    Some(SplitMemory { right, active_right, active_left, focus })
}

/// 0.3.x `tab_split` 다듬기(원본 `_old_norm`) → (on, ratio 원값, left, right, active_left, active_right, focus)
struct OldSplit {
    on: bool,
    ratio: Value,
    left: Vec<String>,
    right: Vec<String>,
    active_left: Option<String>,
    active_right: Option<String>,
    focus: Side,
}

fn old_norm(v: Option<&Value>, last_tab: Option<&str>) -> OldSplit {
    let empty = Map::new();
    let obj = v.and_then(Value::as_object).unwrap_or(&empty);
    let mut seen: Vec<String> = Vec::new();
    let mut pick = |lst: Option<&Value>| -> Vec<String> {
        let mut out = Vec::new();
        for k in str_list(lst) {
            if OLD_ORDER.contains(&k) && !seen.iter().any(|s| s == k) {
                out.push(k.to_string());
                seen.push(k.to_string());
            }
        }
        out
    };
    let mut left = pick(obj.get("left"));
    let mut right = pick(obj.get("right"));
    left.extend(OLD_ORDER.iter().filter(|k| !seen.iter().any(|s| s == *k)).map(|k| k.to_string()));
    let on = obj.get("on").is_some_and(truthy);
    if !on {
        left.extend(std::mem::take(&mut right));
    }
    let mut al = obj.get("active_left").and_then(Value::as_str).map(str::to_string);
    if !al.as_ref().is_some_and(|a| left.contains(a)) {
        al = match last_tab {
            Some(t) if left.iter().any(|l| l == t) => Some(t.to_string()),
            _ => left.first().cloned(),
        };
    }
    let mut ar = obj.get("active_right").and_then(Value::as_str).map(str::to_string);
    if !ar.as_ref().is_some_and(|a| right.contains(a)) {
        ar = right.first().cloned();
    }
    let focus = match obj.get("focus").and_then(Value::as_str).and_then(Side::parse) {
        Some(f) if on => f,
        _ => Side::Left,
    };
    OldSplit {
        on,
        ratio: obj.get("ratio").cloned().unwrap_or(Value::Null),
        left,
        right,
        active_left: al,
        active_right: ar,
        focus,
    }
}

/// 0.3.x 화면 설정(`tab_split`·`last_tab`) → workspace(원본 `from_old`). 그때 열려 있던 탭(0.3.x 는 늘 전부)과 칸·순서·활성 탭을
/// 이어받고 사용할 수 없는 도구는 뺀다.
pub fn from_old(ui_sec: &Value, available: &[String]) -> Workspace {
    let sec = ui_sec.as_object();
    let old = old_norm(sec.and_then(|s| s.get(OLD_KEY)), sec.and_then(|s| s.get("last_tab")).and_then(Value::as_str));
    let v = json!({
        "split": {"on": old.on, "ratio": old.ratio},
        "panes": {"left": old.left, "right": old.right},
        "active": {"left": old.active_left, "right": old.active_right},
        "focus": old.focus,
    });
    let ws = norm_workspace(&v, available);
    if ws.panes.left.is_empty() && ws.panes.right.is_empty() {
        return new_workspace(&DEFAULT_TOOLS, available);
    }
    ws
}

/// 이 사용자 자리에 이미 쓰던 자료가 있나 — 설정 파일·바로가기·할 일 자료 중 하나. 배치(workspace)를 한 번도 안 바꾼 기존 사용자를 새 설치로 오판하지 않으려는 것(R0746 결함 찾기 1회차 3번).
pub fn has_existing_data(user_root: &std::path::Path) -> bool {
    ["settings.json", "data/shortcuts.json", "data/todo"].iter().any(|rel| user_root.join(rel).exists())
}

/// 시작 상태와 출처(원본 `initial`). `existing_data` 는 [`has_existing_data`] — 저장된 배치가 없어도 쓰던 자료가 있으면 옛 기본(바로가기 먼저)을 그대로 둔다.
pub fn initial(ui_sec: &Value, available: &[String], existing_data: bool) -> (Workspace, Source) {
    let sec = ui_sec.as_object();
    if let Some(saved) = sec.and_then(|s| s.get(WS_KEY)).filter(|w| w.is_object()) {
        return (norm_workspace(saved, available), Source::Saved);
    }
    let has_old = sec.is_some_and(|s| s.get(OLD_KEY).is_some_and(Value::is_object) || s.get("last_tab").is_some_and(truthy));
    if has_old {
        return (from_old(ui_sec, available), Source::Upgraded);
    }
    let first: &[&str] = if existing_data { &DEFAULT_TOOLS } else { &NEW_INSTALL_TOOLS };
    (new_workspace(first, available), Source::New)
}

// ════════════════════════════════════════════════════════════════════════
//  조작 — 모두 새 Workspace 를 돌려준다(원본은 그대로)
// ════════════════════════════════════════════════════════════════════════
fn at_or_end(lst: &mut Vec<String>, index: Option<i64>, iid: String) {
    match index {
        Some(i) if i >= 0 && (i as usize) <= lst.len() => lst.insert(i as usize, iid),
        _ => lst.push(iid),
    }
}

/// 도구 `tool` 의 새 인스턴스를 `side` 칸(기본 활성 칸) `index` 자리(기본 끝)에. (새 상태, id).
/// 번호 = 열린 것 중 비어 있는 가장 작은 번호(닫았던 번호면 그 설정 섹션을 다시 쓴다). 오른쪽 칸에 열면 분할을 켠다.
pub fn open_instance(ws: &Workspace, tool: &str, side: Option<Side>, index: Option<i64>, meta: Option<&Value>) -> (Workspace, String) {
    let mut out = ws.clone();
    let side = side.unwrap_or(out.focus);
    if side == Side::Right && !out.split.on {
        out.split.on = true;
    }
    let iid = inst_id(tool, out.free_num(tool));
    out.instances.insert(iid.clone(), norm_meta(meta, &iid));
    at_or_end(out.panes.get_mut(side), index, iid.clone());
    *out.active.get_mut(side) = Some(iid.clone());
    out.focus = side;
    (out, iid)
}

/// 닫기 — 칸과 인스턴스 목록에서 뺀다. 없으면 None. 마지막 탭도 닫는다(빈 칸은 안내). 고정된 탭은 `force` 가 아니면 닫지 않는다(None).
pub fn close_instance(ws: &Workspace, iid: &str, force: bool) -> Option<Workspace> {
    let side = ws.side_of(iid)?;
    if ws.is_pinned(iid) && !force {
        return None;
    }
    let mut out = ws.clone();
    let i = out.panes.get(side).iter().position(|x| x == iid)?;
    out.panes.get_mut(side).remove(i);
    out.fix_active(side, Some(i));
    out.instances.remove(iid);
    Some(out)
}

/// `iid` 를 `to` 칸 `index` 자리(기본 끝)로. 같은 칸·같은 자리면 None. 오른쪽으로 옮기면 분할을 켠다. 칸이 비어도 분할은 그대로.
pub fn move_instance(ws: &Workspace, iid: &str, to: Side, index: Option<i64>) -> Option<Workspace> {
    let frm = ws.side_of(iid)?;
    let mut out = ws.clone();
    let i = out.panes.get(frm).iter().position(|x| x == iid)?;
    if frm == to {
        let index = index?;
        let len = out.panes.get(frm).len() as i64;
        let j = index.clamp(0, len) as usize;
        if j == i || j == i + 1 {
            return None;
        }
        let src = out.panes.get_mut(frm);
        src.remove(i);
        src.insert(if j > i { j - 1 } else { j }, iid.to_string());
        *out.active.get_mut(to) = Some(iid.to_string());
        return Some(out);
    }
    out.panes.get_mut(frm).remove(i);
    at_or_end(out.panes.get_mut(to), index, iid.to_string());
    out.fix_active(frm, Some(i));
    *out.active.get_mut(to) = Some(iid.to_string());
    if to == Side::Right {
        out.split.on = true;
    }
    out.focus = if out.split.on { to } else { Side::Left };
    Some(out)
}

/// 분할을 켤 때 오른쪽 칸에 둘 탭 — 지금 탭 다음 탭(끝이면 앞 탭). 왼쪽에 하나 이하면 None.
fn pick_right(left: &[String], active: Option<&str>) -> Option<String> {
    if left.len() < 2 {
        return None;
    }
    let i = active.and_then(|a| left.iter().position(|l| l == a)).unwrap_or(0);
    // 파이썬 `left[i - 1]` — i 가 0 이면 마지막이지만, 끝 탭일 때만 이 갈래라 i ≥ 1
    Some(if i + 1 < left.len() { left[i + 1].clone() } else { left[i - 1].clone() })
}

/// 분할 켜기·끄기(원본 `set_split`).
/// - 끄기: 오른쪽 탭들을 왼쪽 끝으로, 보던 탭을 그대로. 끄기 전 오른쪽 칸·왼쪽 고른 탭·활성 칸을 `split_memory` 에 기억한다.
/// - 켜기: 기억이 있으면 그 탭들(지금도 열려 있는 것만, 기억한 순서)을 오른쪽으로 돌린다. 기억이 없거나 기억한 탭이 다 닫혔거나 왼쪽이 비게 되면
///   옛 규칙(오른쪽이 비었으면 왼쪽 지금 탭의 다음 탭 — 왼쪽에 하나면 빈 칸). 고정 탭도 같은 규칙으로 옮긴다(고정은 닫기만 막는다).
pub fn set_split(ws: &Workspace, on: bool) -> Workspace {
    let mut out = ws.clone();
    if on == out.split.on {
        return out;
    }
    if on {
        out.split.on = true;
        let raw = out.split_memory.take().map(|m| serde_json::to_value(m).expect("기억은 JSON"));
        let mem = norm_split_memory(raw.as_ref(), &out.panes.left);
        if let Some(mem) = mem {
            if out.panes.right.is_empty() && out.panes.left.iter().any(|i| !mem.right.contains(i)) {
                out.panes.left.retain(|i| !mem.right.contains(i));
                out.panes.right = mem.right.clone();
                out.active.right = Some(mem.active_right.clone());
                if mem.active_left.as_ref().is_some_and(|a| out.panes.left.contains(a)) {
                    out.active.left = mem.active_left.clone();
                }
                out.fix_active(Side::Left, None);
                out.focus = mem.focus;
                return out;
            }
        }
        if out.panes.right.is_empty() {
            if let Some(p) = pick_right(&out.panes.left, out.active.left.as_deref()) {
                out.panes.left.retain(|i| *i != p);
                out.panes.right = vec![p.clone()];
                out.active.right = Some(p);
            }
        }
        return out;
    }
    out.split_memory = if out.panes.right.is_empty() {
        None
    } else {
        Some(SplitMemory {
            right: out.panes.right.clone(),
            active_right: out.active.right.clone().unwrap_or_else(|| out.panes.right[0].clone()),
            active_left: out.active.left.clone(),
            focus: out.focus,
        })
    };
    let shown = out.active.get(out.focus).clone().or_else(|| out.active.left.clone());
    let right = std::mem::take(&mut out.panes.right);
    out.panes.left.extend(right);
    let keep = shown.filter(|s| out.panes.left.contains(s)).or_else(|| out.panes.left.first().cloned());
    out.active = PerSide { left: keep, right: None };
    out.split.on = false;
    out.focus = Side::Left;
    out
}

/// 칸 `side` 의 탭 순서를 `order` 로(같은 탭 묶음일 때만). 바뀌지 않았으면 None.
pub fn set_order(ws: &Workspace, side: Side, order: &[String]) -> Option<Workspace> {
    let mut a = order.to_vec();
    let mut b = ws.panes.get(side).clone();
    a.sort();
    b.sort();
    if a != b || order == ws.panes.get(side).as_slice() {
        return None;
    }
    let mut out = ws.clone();
    *out.panes.get_mut(side) = order.to_vec();
    Some(out)
}

/// 탭 순서를 도구 기본 순서(같은 도구는 번호 순)로 — 칸 배정은 그대로
pub fn reset_order(ws: &Workspace, tool_order: &[String]) -> Workspace {
    let mut out = ws.clone();
    for s in SIDES {
        out.panes.get_mut(s).sort_by_key(|i| {
            let (t, n) = parse_id(i);
            (tool_order.iter().position(|k| *k == t).unwrap_or(tool_order.len()), n)
        });
    }
    out
}

/// 인스턴스 정보(label·hide_paren·color·pinned) 바꾸기. 없는 id 면 None.
pub fn update_meta(ws: &Workspace, iid: &str, patch: &Value) -> Option<Workspace> {
    let cur = ws.instances.get(iid)?;
    let mut m = serde_json::to_value(cur).expect("Meta 는 JSON").as_object().cloned().unwrap_or_default();
    if let Some(p) = patch.as_object() {
        for k in ["label", "hide_paren", "color", "pinned"] {
            if let Some(v) = p.get(k) {
                m.insert(k.to_string(), v.clone());
            }
        }
    }
    let mut out = ws.clone();
    out.instances.insert(iid.to_string(), norm_meta(Some(&Value::Object(m)), iid));
    Some(out)
}

pub fn set_active(ws: &Workspace, iid: &str) -> Option<Workspace> {
    let side = ws.side_of(iid)?;
    let mut out = ws.clone();
    *out.active.get_mut(side) = Some(iid.to_string());
    out.focus = if out.split.on { side } else { Side::Left };
    Some(out)
}

/// 분할 비율 바꾸기(경계를 놓을 때 — 원본 `panes` 의 경계 저장). 0.05~0.95(R0705)
pub fn set_ratio(ws: &Workspace, ratio: f64) -> Workspace {
    let mut out = ws.clone();
    out.split.ratio = norm_ratio(serde_json::Number::from_f64(ratio).map(Value::Number).as_ref());
    out
}

// ════════════════════════════════════════════════════════════════════════
//  작업 화면 구성 프로필(프리셋, 원본 1.5.0 — 사용자 요청·결정 2026-10-02)
// ════════════════════════════════════════════════════════════════════════
// 저장: 설정 `ui` 섹션 `layout_presets` = [{"name", "layout"}…]. 담는 것: 칸 분할·비율, 칸별 탭(순서·인스턴스 정보), 고른 탭·활성 칸.
// 도구 안 내용·창 크기·별도 창은 담지 않는다. 이름 바꾸기·덮어쓰기·지우기는 원본 1.6.1 규칙 그대로.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Preset {
    pub name: String,
    pub layout: Workspace,
}

pub fn norm_preset_name(v: &str) -> String {
    v.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(PRESET_NAME_MAX).collect()
}

/// layout 안 칸 목록에 나오는 도구 키(저장할 때는 이 실행에 없는 도구도 그대로 둔다)
fn layout_tools(v: &Value) -> Vec<String> {
    let panes = v.get("panes").and_then(Value::as_object);
    let mut out: Vec<String> = Vec::new();
    for key in ["left", "right"] {
        for iid in str_list(panes.and_then(|p| p.get(key))) {
            if !iid.is_empty() {
                let t = parse_id(iid).0;
                if !out.contains(&t) {
                    out.push(t);
                }
            }
        }
    }
    out
}

/// 작업 공간 → 프리셋에 담을 모양(다듬은 것, 분할 기억은 이 PC 화면 상태라 뺀다)
pub fn preset_layout(v: &Value, available: Option<&[String]>) -> Workspace {
    let tools;
    let avail = match available {
        Some(a) => a,
        None => {
            tools = layout_tools(v);
            &tools
        }
    };
    let mut ws = norm_workspace(v, avail);
    ws.split_memory = None;
    ws
}

/// 저장된 프리셋 목록 다듬기 — 이름 없는 것·layout 이 객체가 아닌 것은 건너뛰고, 같은 이름은 앞의 것만, 최대 `PRESET_MAX`
pub fn norm_presets(v: &Value) -> Vec<Preset> {
    let mut out: Vec<Preset> = Vec::new();
    for p in v.as_array().map(Vec::as_slice).unwrap_or_default() {
        let Some(layout) = p.get("layout").filter(|l| l.is_object()) else { continue };
        let name = norm_preset_name(p.get("name").and_then(Value::as_str).unwrap_or(""));
        if name.is_empty() || out.iter().any(|x| x.name == name) {
            continue;
        }
        out.push(Preset { name, layout: preset_layout(layout, None) });
        if out.len() >= PRESET_MAX {
            break;
        }
    }
    out
}

pub fn find_preset<'a>(presets: &'a [Preset], name: &str) -> Option<&'a Preset> {
    let name = norm_preset_name(name);
    presets.iter().find(|p| p.name == name)
}

/// `ws` 를 이름 `name` 프리셋으로. 같은 이름이 있으면 그 자리에서 바꾼다(덮어쓰기). (새 목록, 덮었나). 이름이 비었거나 최대 수를 넘으면 None.
pub fn save_preset(presets: &[Preset], name: &str, ws: &Workspace) -> Option<(Vec<Preset>, bool)> {
    let name = norm_preset_name(name);
    if name.is_empty() {
        return None;
    }
    let mut out = presets.to_vec();
    let entry = Preset { name: name.clone(), layout: preset_layout(&ws.to_value(), None) };
    if let Some(slot) = out.iter_mut().find(|p| p.name == name) {
        *slot = entry;
        return Some((out, true));
    }
    if out.len() >= PRESET_MAX {
        return None;
    }
    out.push(entry);
    Some((out, false))
}

/// 이름 바꾸기. 없는 이름·빈 새 이름·다른 프리셋과 같은 이름이면 None.
pub fn rename_preset(presets: &[Preset], old: &str, new: &str) -> Option<Vec<Preset>> {
    let (old, new) = (norm_preset_name(old), norm_preset_name(new));
    if new.is_empty() || !presets.iter().any(|p| p.name == old) {
        return None;
    }
    if new != old && presets.iter().any(|p| p.name == new) {
        return None;
    }
    Some(presets.iter().map(|p| if p.name == old { Preset { name: new.clone(), layout: p.layout.clone() } } else { p.clone() }).collect())
}

pub fn delete_preset(presets: &[Preset], name: &str) -> Option<Vec<Preset>> {
    let name = norm_preset_name(name);
    if !presets.iter().any(|p| p.name == name) {
        return None;
    }
    Some(presets.iter().filter(|p| p.name != name).cloned().collect())
}

/// 프리셋 순서 바꾸기(관리 창에서 끌어 놓기, 원본 1.6.1 `move_preset`): `name` 을 `to_index` 자리로(나머지 순서 그대로, 범위 밖은 양 끝). 없는 이름이면 None.
pub fn move_preset(presets: &[Preset], name: &str, to_index: i64) -> Option<Vec<Preset>> {
    let name = norm_preset_name(name);
    let mut out = presets.to_vec();
    let i = out.iter().position(|p| p.name == name)?;
    let item = out.remove(i);
    let j = to_index.clamp(0, out.len() as i64) as usize;
    out.insert(j, item);
    Some(out)
}

/// 있는 프리셋 `name` 을 지금 화면(`ws`)으로 덮어쓰기(이름·순서 그대로, 다른 프리셋 그대로). 없으면 None.
pub fn overwrite_preset(presets: &[Preset], name: &str, ws: &Workspace) -> Option<Vec<Preset>> {
    let name = norm_preset_name(name);
    if !presets.iter().any(|p| p.name == name) {
        return None;
    }
    Some(
        presets
            .iter()
            .map(|p| if p.name == name { Preset { name: name.clone(), layout: preset_layout(&ws.to_value(), None) } } else { p.clone() })
            .collect(),
    )
}

/// 프리셋 `layout` 으로 바꾼 새 작업 공간. 프리셋 탭은 그 칸·순서·탭 머리 상태로, 고른 탭·활성 칸·분할·비율도 프리셋대로.
/// `keep` = 프리셋에 없지만 남는 지금 탭(고정 탭) — 원래 칸 끝에(분할이 꺼지면 왼쪽 끝에), 탭 머리 상태 그대로.
pub fn apply_layout(ws: &Workspace, layout: &Workspace, available: &[String], keep: &[String]) -> Workspace {
    let target = norm_workspace(&layout.to_value(), available);
    let mut out = target.clone();
    let want = target.all_ids();
    for side in SIDES {
        for iid in ws.panes.get(side) {
            if keep.contains(iid) && !want.contains(iid) {
                let to = if side == Side::Left || out.split.on { side } else { Side::Left };
                out.panes.get_mut(to).push(iid.clone());
                let meta = ws.instances.get(iid).and_then(|m| serde_json::to_value(m).ok());
                out.instances.insert(iid.clone(), norm_meta(meta.as_ref(), iid));
            }
        }
    }
    for side in SIDES {
        out.fix_active(side, None);
    }
    out
}

#[cfg(test)]
mod tests {
    //! 원본 시험의 기대값을 옮긴 것: `tests/test_drawbom_workspace.py`(NameRuleTest·OpsTest·NormAndMigrationTest)·
    //! `test_drawbom_v150.py`(프리셋)·`test_drawbom_v170.py`(SplitMemoryTest). 표본은 지어낸 것.
    use super::*;

    fn keys() -> Vec<String> {
        tool_keys()
    }
    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }
    fn meta(iid: &str, v: Value) -> Meta {
        norm_meta(Some(&v), iid)
    }
    fn ws3() -> Workspace {
        new_workspace(&["shortcuts", "bom_compare", "todo"], &keys())
    }

    // ---- NameRuleTest
    #[test]
    fn ids() {
        assert_eq!(inst_id("bom_compare", 1), "bom_compare");
        assert_eq!(inst_id("bom_compare", 3), "bom_compare#3");
        assert_eq!(parse_id("bom_compare#3"), ("bom_compare".into(), 3));
        assert_eq!(parse_id("bom_compare"), ("bom_compare".into(), 1));
        assert_eq!(parse_id("bom_compare#x"), ("bom_compare".into(), 1));
        assert_eq!(parse_id("bom_compare#1"), ("bom_compare".into(), 1));
        assert_eq!(section_name("classify", 2), "classify#2");
        assert_eq!(section_name("classify", 1), "classify");
    }

    #[test]
    fn display_name_rules() {
        let m1 = meta("bom_compare", json!({}));
        let m2 = meta("bom_compare#2", json!({}));
        assert_eq!(display_name(&m1, "BOM 비교", 1), "BOM 비교"); // 하나뿐
        assert_eq!(display_name(&m1, "BOM 비교", 2), "BOM 비교 (1)"); // 둘 이상 — 번호
        assert_eq!(display_name(&m2, "BOM 비교", 2), "BOM 비교 (2)");
        let lab = meta("bom_compare#2", json!({"label": "  A사   도면 "}));
        assert_eq!(lab.label, "A사 도면"); // 공백 정리
        assert_eq!(display_name(&lab, "BOM 비교", 1), "BOM 비교 (A사 도면)"); // 글자는 하나여도
        assert_eq!(display_name(&meta("bom_compare#2", json!({"label": "2"})), "BOM 비교", 2), "BOM 비교 (2)");
        let hid = meta("bom_compare#2", json!({"hide_paren": true}));
        assert_eq!(display_name(&hid, "BOM 비교", 2), "BOM 비교"); // 괄호·번호 숨김
        let hid2 = meta("bom_compare#2", json!({"hide_paren": true, "label": "A사"}));
        assert_eq!(display_name(&hid2, "BOM 비교", 2), "BOM 비교 A사"); // 괄호만 숨김
        assert_eq!(paren_text(&m2), "2");
        assert_eq!(paren_text(&lab), "A사 도면");
        assert_eq!(norm_meta(Some(&json!({"label": "가".repeat(99)})), "todo").label.chars().count(), LABEL_MAX);
        assert_eq!(display_name(&meta("todo", json!({"label": "A"})), "할 일 관리", 1), "할 일 관리 (A)");
    }

    #[test]
    fn colors() {
        assert_eq!(BUILTIN_COLORS.len(), 8);
        assert_eq!(meta("todo", json!({"color": "보라색"})).color, None);
        assert_eq!(meta("todo", json!({"color": "purple"})).color.as_deref(), Some("purple"));
        assert_eq!(meta("todo", json!({"color": "#12ab9f"})).color.as_deref(), Some("#12ab9f")); // 사용자 색
        assert_eq!(meta("todo", json!({"color": "#12ab9"})).color, None);
        assert!(!meta("todo", json!({"pinned": 1})).pinned); // 고정은 참(true)일 때만
        assert!(meta("todo", json!({"pinned": true})).pinned);
    }

    // ---- OpsTest
    #[test]
    fn open_numbers_fill_gaps() {
        let ws = new_workspace(&["bom_compare"], &keys());
        let (ws, a) = open_instance(&ws, "bom_compare", None, None, None);
        let (ws, b) = open_instance(&ws, "bom_compare", None, None, None);
        assert_eq!((a.as_str(), b.as_str()), ("bom_compare#2", "bom_compare#3"));
        let ws = close_instance(&ws, "bom_compare#2", false).unwrap();
        let (ws, c) = open_instance(&ws, "bom_compare", None, None, None);
        assert_eq!(c, "bom_compare#2"); // 빈 번호부터
        assert_eq!(ws.active.left.as_deref(), Some("bom_compare#2"));
    }

    #[test]
    fn close_discards_meta_and_fills_number() {
        let ws = new_workspace(&["todo", "bom_compare"], &keys());
        let (ws, iid) = open_instance(&ws, "todo", None, Some(1), None);
        let ws = update_meta(&ws, &iid, &json!({"label": "개인", "color": "green", "hide_paren": true})).unwrap();
        let ws = close_instance(&ws, &iid, false).unwrap();
        assert_eq!(ws.active.left.as_deref(), Some("bom_compare"));
        let (ws, again) = open_instance(&ws, "todo", None, None, None);
        assert_eq!(again, iid);
        assert_eq!(ws.instances[&iid].label, "");
        assert_eq!(ws.instances[&iid].color, None);
        assert!(close_instance(&ws, "없음", false).is_none());
    }

    #[test]
    fn pinned_tab_does_not_close() {
        let ws = update_meta(&ws3(), "todo", &json!({"pinned": true})).unwrap();
        assert!(close_instance(&ws, "todo", false).is_none());
        assert!(close_instance(&ws, "todo", true).is_some());
    }

    #[test]
    fn move_positions_and_split() {
        let ws = ws3();
        let m = move_instance(&ws, "todo", Side::Right, None).unwrap();
        assert!(m.split.on); // 오른쪽으로 옮기면 분할 켜짐
        assert_eq!((m.panes.right.clone(), m.focus), (s(&["todo"]), Side::Right));
        let m2 = move_instance(&m, "shortcuts", Side::Right, Some(0)).unwrap(); // 놓은 자리
        assert_eq!(m2.panes.right, s(&["shortcuts", "todo"]));
        let m3 = move_instance(&m2, "todo", Side::Left, None).unwrap();
        let m3 = move_instance(&m3, "shortcuts", Side::Left, None).unwrap();
        assert!(m3.split.on); // 비어도 분할 유지(빈 칸 안내)
        assert!(m3.panes.right.is_empty());
        assert_eq!(m3.active.right, None);
        // 같은 칸 안 자리 바꾸기
        let m4 = move_instance(&m3, "todo", Side::Left, Some(0)).unwrap();
        assert_eq!(m4.panes.left[0], "todo");
        assert!(move_instance(&m4, "todo", Side::Left, Some(0)).is_none()); // 그 자리 그대로
        assert!(move_instance(&m4, "todo", Side::Left, None).is_none());
        assert_eq!(ws.panes.left, s(&["shortcuts", "bom_compare", "todo"])); // 원본 그대로
    }

    #[test]
    fn split_on_off() {
        let ws = set_active(&ws3(), "todo").unwrap();
        let on = set_split(&ws, true);
        assert_eq!(on.panes.right, s(&["bom_compare"])); // 끝 탭이면 앞 탭
        let one = set_split(&new_workspace(&DEFAULT_TOOLS, &keys()), true);
        assert!(one.split.on); // 하나뿐이어도 켜진다(오른쪽 빈 칸)
        assert!(one.panes.right.is_empty());
        let on = set_active(&on, "bom_compare").unwrap();
        let off = set_split(&on, false);
        assert_eq!(off.panes.left, s(&["shortcuts", "todo", "bom_compare"]));
        assert_eq!(off.active.left.as_deref(), Some("bom_compare")); // 보던 탭 그대로
    }

    #[test]
    fn order() {
        let ws = norm_workspace(&json!({"panes": {"left": ["todo", "bom_compare#2", "shortcuts", "bom_compare"]}}), &keys());
        let r = reset_order(&ws, &keys());
        assert_eq!(r.panes.left, s(&["shortcuts", "todo", "bom_compare", "bom_compare#2"]));
        assert!(set_order(&ws, Side::Left, &s(&["todo"])).is_none());
        assert!(set_order(&ws, Side::Left, &ws.panes.left.clone()).is_none());
        let swapped = set_order(&ws, Side::Left, &s(&["shortcuts", "todo", "bom_compare#2", "bom_compare"])).unwrap();
        assert_eq!(swapped.panes.left[0], "shortcuts");
    }

    #[test]
    fn golden_tools_by_category() {
        let got: Vec<_> = TOOLS.iter().map(|t| (t.cat, t.key)).collect();
        assert_eq!(
            got,
            [("기본", "shortcuts"), ("기본", "todo"), ("도면", "drawing_index"), ("도면", "drawing_path"), ("도면", "dwg_edit"), ("BOM", "bom_compare"), ("BOM", "bom_check")]
        );
    }

    /// 도구 목록 순서가 바뀌어도 저장한 탭 순서·프리셋은 그대로
    #[test]
    fn regression_saved_order_survives_tool_order() {
        let saved = json!({"version": 1, "split": {"on": true, "ratio": 0.4},
            "panes": {"left": ["shortcuts", "drawing_path", "drawing_index", "bom_compare"], "right": ["bom_check", "dwg_edit", "todo"]},
            "active": {"left": "drawing_index", "right": "todo"}, "focus": "right"});
        let (ws, src) = initial(&json!({"workspace": saved}), &keys(), true);
        assert_eq!(src, Source::Saved);
        for side in ["left", "right"] {
            assert_eq!(ws.to_value()["panes"][side], saved["panes"][side]);
            assert_eq!(ws.to_value()["active"][side], saved["active"][side]);
        }
        let (presets, _) = save_preset(&[], "화면", &ws).unwrap();
        let back = norm_presets(&serde_json::to_value(&presets).unwrap());
        assert_eq!(apply_layout(&ws3(), &back[0].layout, &keys(), &[]).panes, ws.panes);
    }

    // ---- NormAndMigrationTest
    #[test]
    fn norm_skips_unavailable_tools() {
        let v = json!({"version": 1, "split": {"on": true, "ratio": 3},
            "panes": {"left": ["shortcuts", "bom_drawing", "없는도구", "shortcuts", 5], "right": ["todo#2"]},
            "active": {"left": "bom_drawing", "right": "todo#2"}, "focus": "right",
            "instances": {"todo#2": {"label": "개인", "color": "pink"}, "bom_drawing": {"color": "red"}},
            "closed_recent": [{"id": "bom_compare#4", "label": "B"}, {"id": "bom_drawing"}, "x"]});
        let ws = norm_workspace(&v, &keys());
        assert_eq!(ws.panes.left, s(&["shortcuts"]));
        assert_eq!(ws.panes.right, s(&["todo#2"]));
        assert_eq!(ws.split.ratio, 0.95); // R0705: 3 은 새 위쪽 한계로(옛 0.8)
        assert_eq!(ws.active, PerSide { left: Some("shortcuts".into()), right: Some("todo#2".into()) });
        assert_eq!(ws.instances["todo#2"].label, "개인");
        assert!(ws.to_value().get("closed_recent").is_none());
        let mut off_v = v.clone();
        off_v["split"] = json!({"on": false});
        let off = norm_workspace(&off_v, &keys());
        assert_eq!(off.panes.left, s(&["shortcuts", "todo#2"])); // 꺼져 있으면 한 칸
        assert_eq!(off.active.left.as_deref(), Some("todo#2")); // 보던 탭(오른쪽 활성)
    }

    #[test]
    fn ratio_edges() {
        assert_eq!(norm_ratio(Some(&json!(0.4567))), 0.457);
        assert_eq!(norm_ratio(Some(&json!(0.01))), 0.05); // R0705: 옛 0.2
        assert_eq!(norm_ratio(Some(&json!(0.99))), 0.95);
        assert_eq!(norm_ratio(Some(&json!(0.05))), 0.05);
        assert_eq!(norm_ratio(Some(&json!(0.2))), 0.2); // 옛 저장값(0.2~0.8 안)은 그대로
        assert_eq!(norm_ratio(Some(&json!(0.8))), 0.8);
        assert_eq!(norm_ratio(Some(&json!("0.6"))), 0.6); // 파이썬 float("0.6") 와 같게
        assert_eq!(norm_ratio(Some(&json!(true))), 0.5); // 불리언은 기본값
        assert_eq!(norm_ratio(Some(&json!("abc"))), 0.5);
        assert_eq!(norm_ratio(None), 0.5);
    }

    #[test]
    fn from_03x_split() {
        let ui = json!({"tab_split": {"on": true, "ratio": 0.62, "left": ["todo", "shortcuts", "legacy"],
            "right": ["bom_compare", "drawing_index"], "active_left": "legacy", "active_right": "drawing_index", "focus": "right"},
            "last_tab": "drawing_index", "width": 1400});
        let (ws, src) = initial(&ui, &keys(), false);
        assert_eq!(src, Source::Upgraded);
        assert_eq!(ws.panes.left, s(&["todo", "shortcuts", "drawing_path"])); // 빠진 탭 끝에
        assert_eq!(ws.panes.right, s(&["bom_compare", "drawing_index"]));
        assert_eq!(ws.active, PerSide { left: Some("todo".into()), right: Some("drawing_index".into()) });
        assert_eq!((ws.split.on, ws.split.ratio, ws.focus), (true, 0.62, Side::Right));
        let (rel, _) = initial(&ui, &keys(), false);
        assert_eq!(rel.panes.left, s(&["todo", "shortcuts", "drawing_path"]));
        assert_eq!(rel.active.left.as_deref(), Some("todo"));
    }

    #[test]
    fn from_03x_old_key_and_no_split() {
        let (ws, src) = initial(&json!({"last_tab": "bom_drawing"}), &keys(), false); // 0.2.x — 분할 없음·옛 키
        assert_eq!(src, Source::Upgraded);
        assert_eq!(ws.panes.left, s(&["shortcuts", "drawing_path", "drawing_index", "bom_compare", "todo"]));
        assert_eq!(ws.active.left.as_deref(), Some("shortcuts"));
        assert!(!ws.split.on);
    }

    #[test]
    fn new_install_and_saved() {
        let (ws, src) = initial(&json!({}), &keys(), false);
        assert_eq!((src, ws.panes.left.clone(), ws.panes.right.clone()), (Source::New, s(&["todo"]), vec![])); // 새 설치는 할 일부터(R0746 가9)
        // 배치를 한 번도 안 바꾼 기존 사용자(자료는 있고 저장된 배치가 없음)는 옛 기본 그대로(R0746 결함 찾기 1회차 3번)
        let (old_user, src) = initial(&json!({}), &keys(), true);
        assert_eq!((src, old_user.panes.left), (Source::New, s(&["shortcuts"])));
        // 이미 쓰던 사람: 저장된 칸은 그대로, 옛 저장이 비었을 때 다시 세우는 첫 도구도 그대로 바로가기
        let (kept, src) = initial(&json!({"workspace": {"panes": {"left": ["shortcuts", "bom_compare"], "right": []}}}), &keys(), false);
        assert_eq!((src, kept.panes.left), (Source::Saved, s(&["shortcuts", "bom_compare"])));
        assert_eq!(DEFAULT_TOOLS, ["shortcuts"]);
        let (ws2, src2) = initial(&json!({"workspace": ws.to_value(), "tab_split": {"on": true}}), &keys(), false);
        assert_eq!(src2, Source::Saved); // workspace 가 있으면 옛 값은 안 본다
        assert_eq!(ws2, ws);
    }

    #[test]
    fn existing_data_is_any_of_settings_shortcuts_or_todo() {
        let d = tempfile::tempdir().unwrap();
        assert!(!has_existing_data(d.path()), "빈 자리는 새 설치");
        std::fs::create_dir_all(d.path().join("data/todo")).unwrap();
        assert!(has_existing_data(d.path()), "할 일 자료");
        let e = tempfile::tempdir().unwrap();
        std::fs::write(e.path().join("settings.json"), "{}").unwrap();
        assert!(has_existing_data(e.path()), "설정 파일");
    }

    #[test]
    fn json_roundtrip() {
        let ws = new_workspace(&["bom_compare"], &keys());
        let (ws, i) = open_instance(&ws, "bom_compare", Some(Side::Right), None, None);
        let ws = update_meta(&ws, &i, &json!({"label": "A사", "color": "blue"})).unwrap();
        let text = serde_json::to_string(&ws.to_value()).unwrap();
        let again = norm_workspace(&serde_json::from_str(&text).unwrap(), &keys());
        assert_eq!(again, ws);
    }

    // ---- 파이썬 판이 쓴 그대로의 저장 형식(표본)을 읽고, 이 판이 쓴 것이 같은 키를 가진다
    #[test]
    fn reads_python_written_shape_and_writes_same_keys() {
        let py = json!({"version": 1, "split": {"on": true, "ratio": 0.3},
            "panes": {"left": ["shortcuts", "drawing_index"], "right": ["todo", "todo#2"]},
            "active": {"left": "drawing_index", "right": "todo#2"}, "focus": "right",
            "instances": {"shortcuts": {"tool": "shortcuts", "num": 1, "label": "", "hide_paren": false, "color": null, "pinned": true},
                          "drawing_index": {"tool": "drawing_index", "num": 1, "label": "", "hide_paren": false, "color": "teal", "pinned": false},
                          "todo": {"tool": "todo", "num": 1, "label": "개인", "hide_paren": false, "color": null, "pinned": false},
                          "todo#2": {"tool": "todo", "num": 2, "label": "", "hide_paren": true, "color": "#f97316", "pinned": false}}});
        let ws = norm_workspace(&py, &keys());
        assert_eq!(ws.to_value(), py);
        let names = ws.labels(&tool_names());
        assert_eq!(names["todo"], "할 일 관리 (개인)");
        assert_eq!(names["todo#2"], "할 일 관리");
        assert_eq!(names["shortcuts"], "바로가기");
    }

    // ---- SplitMemoryTest(원본 test_drawbom_v170.py)
    fn ws_split() -> Workspace {
        norm_workspace(
            &json!({"split": {"on": true, "ratio": 0.3},
                "panes": {"left": ["shortcuts", "drawing_path", "drawing_index"], "right": ["bom_compare", "todo"]},
                "active": {"left": "drawing_path", "right": "todo"}, "focus": "right"}),
            &keys(),
        )
    }

    #[test]
    fn split_memory_off_on_restores() {
        let off = set_split(&ws_split(), false);
        assert_eq!(off.panes.left, s(&["shortcuts", "drawing_path", "drawing_index", "bom_compare", "todo"]));
        assert_eq!(off.active.left.as_deref(), Some("todo")); // 보던 탭 그대로(옛 규칙)
        let on = set_split(&off, true);
        assert_eq!(on.panes.left, s(&["shortcuts", "drawing_path", "drawing_index"]));
        assert_eq!(on.panes.right, s(&["bom_compare", "todo"]));
        assert_eq!(on.active, PerSide { left: Some("drawing_path".into()), right: Some("todo".into()) });
        assert_eq!((on.focus, on.split.ratio), (Side::Right, 0.3));
        assert!(on.split_memory.is_none());
    }

    #[test]
    fn split_memory_survives_save_and_load() {
        let off = set_split(&ws_split(), false);
        let loaded = norm_workspace(&serde_json::from_str(&serde_json::to_string(&off.to_value()).unwrap()).unwrap(), &keys()); // 설정에 저장 → 다시 읽기
        let on = set_split(&loaded, true);
        assert_eq!(on.panes.right, s(&["bom_compare", "todo"]));
        assert!(preset_layout(&off.to_value(), Some(&keys())).split_memory.is_none()); // 프리셋에는 넣지 않음
    }

    #[test]
    fn split_memory_closed_or_new_tabs_while_off() {
        let off = set_split(&ws_split(), false);
        let off2 = close_instance(&off, "todo", false).unwrap();
        let (off2, new) = open_instance(&off2, "bom_compare", None, None, None); // 끈 동안 연 탭은 왼쪽에 남음
        let on = set_split(&off2, true);
        assert_eq!(on.panes.right, s(&["bom_compare"]));
        assert_eq!(on.active.right.as_deref(), Some("bom_compare")); // 고른 탭이 닫혔으면 첫 탭
        assert!(on.panes.left.contains(&new));
        let off3 = close_instance(&set_split(&ws_split(), false), "bom_compare", false).unwrap();
        let off3 = close_instance(&off3, "todo", false).unwrap();
        let on3 = set_split(&off3, true); // 기억한 탭이 다 닫힘 — 옛 규칙
        assert_eq!(on3.panes.right.len(), 1);
    }

    #[test]
    fn split_memory_left_would_be_empty_and_pinned() {
        let ws = norm_workspace(
            &json!({"split": {"on": true}, "panes": {"left": ["shortcuts"], "right": ["todo"]}, "instances": {"todo": {"pinned": true}}}),
            &keys(),
        );
        let off = set_split(&ws, false);
        let on = set_split(&off, true);
        assert_eq!((on.panes.left.clone(), on.panes.right.clone()), (s(&["shortcuts"]), s(&["todo"])));
        assert!(on.is_pinned("todo")); // 고정 탭도 돌아감(고정은 닫기만 막음)
        let only = close_instance(&off, "shortcuts", false).unwrap();
        let on2 = set_split(&only, true); // 왼쪽이 비게 되면 옛 규칙
        assert_eq!(on2.panes.left, s(&["todo"]));
        assert!(on2.panes.right.is_empty());
    }

    #[test]
    fn split_memory_old_rule_without_memory() {
        let ws = set_active(&ws3(), "todo").unwrap();
        assert_eq!(set_split(&ws, true).panes.right, s(&["bom_compare"])); // 기억 없으면 1.6 규칙 그대로
    }

    // ---- 프리셋(원본 test_drawbom_v150.py)
    fn ws_of(left: &[&str], right: &[&str], on: bool, ratio: f64, extra: Value) -> Workspace {
        let mut v = json!({"split": {"on": on, "ratio": ratio}, "panes": {"left": left, "right": right}});
        if let Some(o) = extra.as_object() {
            for (k, x) in o {
                v[k] = x.clone();
            }
        }
        norm_workspace(&v, &keys())
    }

    #[test]
    fn preset_pure_and_limits() {
        assert!(norm_presets(&Value::Null).is_empty()); // 옛 설정(키 없음) — 빈 목록
        assert!(norm_presets(&json!({"a": 1})).is_empty());
        let ws = ws_of(&["todo", "shortcuts"], &[], false, 0.5, json!({}));
        let raw = json!([{"name": "  가  나 ", "layout": ws.to_value()}, {"name": "가 나", "layout": ws.to_value()}, {"name": "", "layout": ws.to_value()},
            {"name": "x", "layout": "틀림"}, "틀림", {"name": "긴".repeat(50), "layout": ws.to_value()}]);
        let got = norm_presets(&raw);
        assert_eq!(got.iter().map(|p| p.name.clone()).collect::<Vec<_>>(), vec!["가 나".to_string(), "긴".repeat(PRESET_NAME_MAX)]); // 같은 이름은 앞의 것만
        assert!(save_preset(&got, "   ", &ws).is_none()); // 빈 이름
        let (new, replaced) = save_preset(&got, "가 나", &ws_of(&["shortcuts"], &[], false, 0.5, json!({}))).unwrap();
        assert!(replaced);
        assert_eq!(find_preset(&new, "가 나").unwrap().layout.panes.left, s(&["shortcuts"]));
        let mut full: Vec<Preset> = vec![];
        for i in 0..PRESET_MAX {
            full = save_preset(&full, &format!("p{i}"), &ws).unwrap().0;
        }
        assert!(save_preset(&full, "넘침", &ws).is_none()); // 최대 수
        assert!(rename_preset(&full, "p1", "p2").is_none()); // 다른 프리셋 이름과 겹침
        assert!(rename_preset(&full, "없음", "z").is_none());
        assert!(rename_preset(&full, "p1", " ").is_none());
        assert!(delete_preset(&full, "없음").is_none());
        assert_eq!(delete_preset(&full, "p0").unwrap().len(), PRESET_MAX - 1);
        assert_eq!(rename_preset(&full, "p1", "새").unwrap()[1].name, "새");
        assert_eq!(overwrite_preset(&full, "p3", &ws_of(&["todo"], &[], false, 0.5, json!({}))).unwrap()[3].layout.panes.left, s(&["todo"]));
    }

    #[test]
    fn apply_layout_keeps_pinned_and_state() {
        let saved = ws_of(
            &["todo", "bom_compare"],
            &["drawing_index"],
            true,
            0.3,
            json!({"active": {"left": "bom_compare", "right": "drawing_index"}, "focus": "right",
                "instances": {"todo": {"color": "red", "label": "개인", "pinned": true}, "bom_compare": {"hide_paren": true}}}),
        );
        let (presets, _) = save_preset(&[], "설계 검토", &saved).unwrap();
        let presets = norm_presets(&serde_json::from_str(&serde_json::to_string(&presets).unwrap()).unwrap()); // 설정 파일처럼 JSON 왕복
        let now = ws_of(&["shortcuts", "drawing_path"], &[], false, 0.5, json!({"instances": {"drawing_path": {"pinned": true}}}));
        let out = apply_layout(&now, &find_preset(&presets, "설계 검토").unwrap().layout, &keys(), &s(&["drawing_path"]));
        assert_eq!(out.panes.left, s(&["todo", "bom_compare", "drawing_path"])); // 남긴 고정 탭은 칸 끝
        assert_eq!(out.panes.right, s(&["drawing_index"]));
        assert_eq!((out.split.on, out.split.ratio, out.focus), (true, 0.3, Side::Right));
        assert_eq!(out.active, PerSide { left: Some("bom_compare".into()), right: Some("drawing_index".into()) });
        assert_eq!(
            out.instances["todo"],
            Meta { tool: "todo".into(), num: 1, label: "개인".into(), hide_paren: false, color: Some("red".into()), pinned: true }
        );
        assert!(out.instances["bom_compare"].hide_paren);
        assert!(out.instances["drawing_path"].pinned);
        assert!(!out.all_ids().contains(&"shortcuts".to_string()));
    }

    #[test]
    fn preset_apply_drops_memory() {
        let off = set_split(&ws_split(), false);
        let layout = preset_layout(&ws_split().to_value(), Some(&keys()));
        let new = apply_layout(&off, &layout, &keys(), &[]);
        assert!(new.split_memory.is_none());
        assert!(new.split.on);
    }

    #[test]
    fn saved_through_settings_comes_back_saved() {
        // 설정 파일(잠금·schema 를 지키는 settings)로 저장했다가 읽으면 '저장된 화면 구성'으로 이어진다. 닫은 탭은 합쳐지지 않고 사라진다.
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        let ws = ws3();
        crate::settings::replace_in_section("ui", &json!({WS_KEY: ws.to_value()}), Some(&p)).unwrap();
        let closed = close_instance(&ws, "todo", false).unwrap();
        crate::settings::replace_in_section("ui", &json!({WS_KEY: closed.to_value()}), Some(&p)).unwrap();
        let ui = crate::settings::get_section("ui", Some(&p));
        let (back, from) = initial(&ui, &keys(), false);
        assert_eq!(from, Source::Saved);
        assert_eq!(back, closed);
        assert!(!back.instances.contains_key("todo"));
    }
}
