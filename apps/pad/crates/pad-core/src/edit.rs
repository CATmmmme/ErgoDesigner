//! 편집 op와 역 op(design-plan §1.3). 적용은 원자적이다 — 오류면 문서를 바꾸지 않는다.

use crate::{
    Area, Canvas, DocSetting, Document, KindOp, Orientation, Region, RegionBody, Section, SectionKind, regions,
};
use std::{collections::BTreeSet, fmt};

// InsertRegion 이 Region(공통 키 tags·memo·canvas 포함)을 통째로 싣는다 — 상자에 담으면 모든 호출처가 바뀌어, 크기 차이는 받아들인다.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditOp {
    /// 섹션의 표시·보호·계산 상태. 자기 보호를 푸는 것은 허용하되 보호된 조상은 거부한다.
    SetArea {
        section: String,
        area: Area,
    },
    SetSectionKind {
        section: String,
        kind: SectionKind,
    },
    /// 섹션 끝의 연속 영역을 빈 wrapper 안에 감싼다. 영역 다음 자손인 모델 순서를 보존한다.
    WrapSection {
        section: String,
        first: String,
        last: String,
        wrapper: Section,
    },
    /// 첫 자손 섹션을 풀어 그 영역을 부모 영역 뒤로, 자손을 원래 자손 위치로 올린다.
    UnwrapSection {
        section: String,
    },
    /// 구조 편집의 역 op. 섹션 id는 유지하고 원문·자손까지 복구한다.
    ReplaceSection {
        section: String,
        replacement: Section,
    },
    /// 새 id·정의 이름을 배정하고 묶음 내부 참조를 조정한다. 외부 참조와 문자열은 그대로다.
    PasteRegions {
        section: String,
        after: Option<String>,
        regions: Vec<Region>,
    },
    /// 역: 이전 source 로 SetSource.
    SetSource {
        region: String,
        source: String,
    },
    /// 글 영역의 body(ProseMirror JSON 원문, 빈 문자열 = 빈 글). 역: 이전 body 로 SetBody.
    /// JSON 객체인지는 경계(저널 읽기·앱 명령)가 `pad_file::check_body` 로 거른다 — 여기서는 Text 영역과 길이만 본다.
    SetBody {
        region: String,
        body: String,
    },
    /// 셀렉터 영역의 입력 핀 식(핀 이름 → 패드 식 글, 순서 그대로)과 `selection` JSON 원문(빈 문자열 = 없음)을 한 번에 바꾼다
    /// (design-plan 5절). 역: 이전 값으로 SetSelector. 핀이 없는 칸은 엔진 기본값이다(빈 글은 null 로 가 엔진이 거절하므로 핀 자체를 뺀다).
    /// `selection` 이 JSON 인지는 경계(저널 읽기·앱 명령)가 거르고, 여기서는 Selector 영역·핀 이름 중복·길이만 본다.
    /// `workbench`(파일 판 1.8): `None` = 그대로 둔다, `Some(글)` = 작업대 상태 JSON 객체 원문으로 바꾼다(빈 글 = 지움). 역 op 는 바꾼 경우에만 이전 값을 `Some` 으로 싣는다.
    SetSelector {
        region: String,
        inputs: Vec<(String, String)>,
        selection: String,
        workbench: Option<String>,
    },
    /// 셀렉터 영역의 '쓴 줄' 스냅숏 목록과 선정 이유 한 줄(파일 판 1.7, R0685)을 통째 바꾼다. 계산에는 들지 않는다. 역: 이전 값으로 SetSelectorEvidence.
    /// 새 편집은 줄 수·열 수가 표 영역 상한(`regions::table::MAX_ROWS`·`MAX_COLUMNS`) 안이고 글이 `MAX_STRING_BYTES` 이하여야 한다(`BodyTooLong`).
    SetSelectorEvidence {
        region: String,
        used: Vec<crate::UsedRow>,
        reason: String,
    },
    /// 수식 영역의 대입값 보이기 켜고 끄기(format 1.2). 값은 바뀌지 않는다. 역: 이전 값으로 SetShowSteps.
    SetShowSteps {
        region: String,
        on: bool,
    },
    /// 문서의 용지 방향(`meta.page.orientation`). 계산에는 들지 않는다. 역: 이전 방향으로 SetPage.
    SetPage {
        orientation: Orientation,
    },
    /// 영역의 캔버스 배치(`None` = 흐름 배치로). 계산에는 들지 않는다. 역: 이전 배치로 SetLayout.
    /// 좌표는 유한해야 하고(`EditError::BadLayout`), 폭·높이는 0 이상이다.
    SetLayout {
        region: String,
        canvas: Option<Canvas>,
    },
    /// 수식 영역의 기호 키워드 숨김 켜고 끄기(파일 판 1.4 `show{keywords:false}`, W6-9 S7). 계산에는 들지 않는다. 역: 이전 값으로 SetHideKeywords.
    SetHideKeywords {
        region: String,
        on: bool,
    },
    /// 영역의 태그·메모를 통째 바꾼다(W6-8 X5, 어떤 종류의 영역에든). 계산에는 들지 않는다. 역: 이전 태그·메모로 SetMetadata.
    SetMetadata {
        region: String,
        tags: Vec<String>,
        memo: String,
    },
    /// 문서의 글·라벨 스타일(`meta.styles` JSON 원문, W7-10 X4b)을 통째 바꾼다. 빈 글 = 없음. 계산에는 들지 않는다. 역: 이전 원문으로 SetStyles.
    /// 새 편집은 JSON 객체(또는 빈 글)이고 `MAX_STYLES_BYTES` 이하여야 한다.
    SetStyles {
        styles: String,
    },
    /// 문서 설정 한 칸(`DocSetting`: 단위계·계산 옵션·머리글/바닥글)을 통째 바꾼다. 값은 그 칸의 원문(`DocSetting::check` 가 새 편집만 검사).
    /// 계산 옵션만 계산에 든다(TOL·CTOL). 역: 이전 원문으로 같은 칸 SetDocSetting.
    SetDocSetting {
        setting: DocSetting,
        value: String,
    },
    /// 프로젝트 보드 배치 층(`Document.board`, 파일 판 1.10)에 조각(JSON 객체 글 — `board::apply_patch` 의 꼴)을 입힌다. 카드 옮기기·크기·거르기·접힘·선이 모두 이것이다. 계산에는 들지 않는다.
    /// 역: 바뀐 것의 옛 값을 담은 조각(지움이나 빈 보드에서 시작했으면 `whole` 통째 교체). 새 편집은 조각·결과 모양과 `MAX_BOARD_BYTES` 를 검사한다.
    SetBoard {
        patch: String,
    },
    /// 수식 영역 하나의 결과 서식(영역 `result_format` 키 원문, 빈 글 = 서식 없음)을 바꾼다. 표시 전용이라 값은 안 바뀐다. 역: 이전 원문으로 SetResultFormat.
    SetResultFormat {
        region: String,
        format: String,
    },
    /// P2 새 종류(표·그림·컨트롤…)의 종류별 op. 역: 같은 종류의 이전 본문. 종류가 다르면 `EditError::KindMismatch`.
    Kind {
        region: String,
        op: KindOp,
    },
    /// `after: None` 은 섹션 맨 앞, `Some(id)` 는 그 영역 뒤. 역: DeleteRegion.
    InsertRegion {
        section: String,
        after: Option<String>,
        region: Region,
    },
    /// 역: 원래 섹션·원래 앞 영역에 지운 영역을 InsertRegion.
    DeleteRegion {
        region: String,
    },
    /// 역: 원래 섹션·원래 앞 영역으로 MoveRegion.
    MoveRegion {
        region: String,
        to_section: String,
        after: Option<String>,
    },
    /// 여러 op 를 차례로 적용하고 undo·redo·저널 한 줄로 묶는다(파일 판 1.6, W7-1 C5 — 변환 명령 하나 = undo 한 번).
    /// 한 op 라도 실패하면 문서는 그대로다. 빈 묶음·묶음 안의 묶음·`MAX_BATCH_OPS` 초과는 `EditError::KindMismatch`.
    /// 새 편집이면 op 마다 앞선 op 가 바꾼 문서 상태에서 보호·깊이·종류 검사를 한다. 역: 역 op 들을 거꾸로 담은 Batch.
    Batch {
        ops: Vec<EditOp>,
    },
}

/// 한 묶음에 담을 수 있는 op 수 상한 `[AI 제안]` — 저널 한 줄이 끝없이 커지지 않게.
pub const MAX_BATCH_OPS: usize = 10_000;
/// `SetStyles` 새 편집의 글 상한(바이트) `[AI 제안]` — 스타일 수십 개와 영역별 규칙에 넉넉하고 문서·저널을 부풀리지 않는 값.
pub const MAX_STYLES_BYTES: usize = 64 * 1024;

/// `EditOp::asset_ids` 가 이력에 선택식(어느 자산을 고를지 모름)이 있을 때 넣는 표지. 받은 쪽은 자산 정리를 건너뛴다.
pub const ANY_ASSET: &str = "*";

impl EditOp {
    /// 계산 값에 들지 않는 편집(글 body·용지·스타일·메모·키워드 접기·표시 서식·단위계·사용자 단위계·머리글): 엔진이 풀이·그래프·결과를 그대로 둔다.
    /// 계산 옵션 편집은 TOL·CTOL·환율표가 `current`(해소된 문서의 지금 값)와 달라질 때만 값에 닿는다 — 문서 기본 결과 서식·모르는 키만 바꾸면 표시 전용이다. `current` 를 모르면(아직 해소 전) 닿는 것으로 본다.
    pub(crate) fn leaves_results(&self, current: Option<&crate::CalcOptions>) -> bool {
        match self {
            Self::SetBody { .. } | Self::SetPage { .. } | Self::SetStyles { .. } | Self::SetBoard { .. } | Self::SetMetadata { .. } | Self::SetHideKeywords { .. } | Self::SetResultFormat { .. } | Self::SetSelectorEvidence { .. } => true,
            Self::SetDocSetting { setting: DocSetting::CalcOptions, value } => current == Some(&crate::CalcOptions::parse(value)),
            Self::SetDocSetting { .. } => true,
            // 묶음은 안쪽 op 가 하나라도 계산 편집일 때만 계산 편집이다(문서 설정 대화상자는 저장을 묶음 하나로 보낸다).
            Self::Batch { ops } => ops.iter().all(|op| op.leaves_results(current)),
            _ => false,
        }
    }

    /// 이 op 가 품은 그림 영역의 `asset_id`. undo·redo 로 되살아날 그림을 자산 정리가 지우지 않게 호스트가 모은다.
    /// 선택식(`select`)이 있으면 고를 자산을 알 수 없어 `ANY_ASSET` 을 넣는다.
    pub fn asset_ids(&self, out: &mut BTreeSet<String>) {
        fn spec(s: &regions::RawSpec, out: &mut BTreeSet<String>) {
            out.extend(regions::image::string(s, "asset_id").ok().flatten());
            if regions::image::string(s, "select").ok().flatten().is_some_and(|e| !e.trim().is_empty()) {
                out.insert(ANY_ASSET.into());
            }
        }
        fn region(r: &Region, out: &mut BTreeSet<String>) {
            if let RegionBody::Image(s) = &r.body {
                spec(s, out);
            }
        }
        fn section(s: &Section, out: &mut BTreeSet<String>) {
            s.regions.iter().for_each(|r| region(r, out));
            s.children.iter().for_each(|c| section(c, out));
        }
        match self {
            Self::InsertRegion { region: r, .. } => region(r, out),
            Self::PasteRegions { regions: rs, .. } => rs.iter().for_each(|r| region(r, out)),
            Self::WrapSection { wrapper: s, .. } | Self::ReplaceSection { replacement: s, .. } => section(s, out),
            Self::Kind { op: KindOp::Image(regions::SetSpec(s)), .. } => spec(s, out),
            Self::Batch { ops } => ops.iter().for_each(|op| op.asset_ids(out)),
            _ => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditError {
    RegionNotFound(String),
    SectionNotFound(String),
    DuplicateRegionId(String),
    /// SetSource 는 Math 영역에만 적용한다.
    NotMath(String),
    /// SetBody 는 Text 영역에만 적용한다.
    NotText(String),
    /// SetSelector 는 Selector 영역에만 적용한다.
    NotSelector(String),
    /// SetSelector 의 입력 핀 이름이 겹친다(영역 id, 핀).
    DuplicatePin(String, String),
    /// body 가 `MAX_STRING_BYTES`(기존 문자열 상한과 같은 값)를 넘는다.
    BodyTooLong(String),
    /// SetLayout 의 좌표가 유한하지 않거나 폭·높이가 음수다.
    BadLayout(String),
    /// 종류 op 가 영역 종류와 맞지 않거나 새 본문이 그 종류의 모양에 어긋난다(영역 id, 이유).
    KindMismatch(String, String),
}

impl fmt::Display for EditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RegionNotFound(id) => write!(f, "영역 {id}이 없습니다"),
            Self::SectionNotFound(id) => write!(f, "섹션 {id}이 없습니다"),
            Self::DuplicateRegionId(id) => write!(f, "영역 id {id}이 이미 있습니다"),
            Self::NotMath(id) => write!(f, "영역 {id}은 수식 영역이 아닙니다"),
            Self::NotText(id) => write!(f, "영역 {id}은 글 영역이 아닙니다"),
            Self::NotSelector(id) => write!(f, "영역 {id}은 셀렉터 영역이 아닙니다"),
            Self::DuplicatePin(id, pin) => write!(f, "영역 {id}의 입력 핀 {pin}이 두 번 나옵니다"),
            Self::BodyTooLong(id) => write!(
                f,
                "영역 {id}의 글이 너무 깁니다 (상한 {} 바이트)",
                crate::MAX_STRING_BYTES
            ),
            Self::BadLayout(id) => write!(
                f,
                "영역 {id}의 배치 좌표가 올바르지 않습니다 (유한한 수, 폭·높이는 0 이상)"
            ),
            Self::KindMismatch(id, why) => write!(f, "영역 {id}: {why}"),
        }
    }
}

impl std::error::Error for EditError {}

impl EditError {
    // CLI의 기존 오류 분류 계약을 유지한다. 새 섹션 오류도 종류 불일치로 알린다.
    fn invalid_section(why: String) -> Self {
        Self::KindMismatch("section".into(), why)
    }

    fn protected(id: String) -> Self {
        Self::invalid_section(format!("섹션 {id}은 보호되어 있습니다"))
    }
}

/// 영역 extra(JSON 객체 원문)의 `result_format` 키를 `format`(JSON 원문, 빈 글 = 지움)으로 바꾸고 이전 원문(없으면 빈 글)을 돌려준다.
fn swap_result_format(extra: &mut String, format: &str) -> Result<String, String> {
    let mut map = match extra.as_str() {
        "" => serde_json::Map::new(),
        text => match serde_json::from_str::<serde_json::Value>(text) {
            Ok(serde_json::Value::Object(m)) => m,
            _ => return Err("영역의 모르는 키 원문이 JSON 객체가 아니라 서식을 쓸 수 없습니다".into()),
        },
    };
    let new = if format.is_empty() { None } else { Some(serde_json::from_str(format).map_err(|e| e.to_string())?) };
    let old = map.remove("result_format").map(|v| v.to_string()).unwrap_or_default();
    if let Some(v) = new {
        map.insert("result_format".into(), v);
    }
    *extra = if map.is_empty() { String::new() } else { serde_json::Value::Object(map).to_string() };
    Ok(old)
}

fn parent_mut<'a>(sections: &'a mut [Section], id: &str) -> Option<&'a mut Section> {
    for section in sections {
        if section.children.iter().any(|s| s.id == id) {
            return Some(section);
        }
        if let Some(parent) = parent_mut(&mut section.children, id) {
            return Some(parent);
        }
    }
    None
}

/// 읽기 쪽 serde_json 은 재귀 한도 128 로 컨테이너(`{`·`[`)에 들어갈 때마다 1 씩 줄이고 0 이 되면
/// 거부한다 → 파일에 담을 수 있는 최대 JSON 중첩은 127단. 쓰기(pad-file `encode`)와 편집(아래 `check_depth`)이
/// 이 한 수를 같이 쓴다 — 편집이 받아들인 문서는 저장된다.
/// 섹션 한 단 = 객체 1 + `children` 배열 1 = 2단: 루트 객체 1, `sections` 배열 2, 섹션 n(0부터)은
/// 객체 3+2n, 그 `regions`·`children` 배열 4+2n, 영역 객체 5+2n, 글 영역 본문은 그 아래 본문 중첩만큼 더.
pub const MAX_JSON_DEPTH: usize = 127;

fn too_deep() -> EditError {
    EditError::invalid_section(format!(
        "섹션 중첩이 너무 깊음 (JSON 중첩 {MAX_JSON_DEPTH}단 초과라 저장할 수 없음)"
    ))
}

/// 글 영역 본문(JSON 원문)의 `[`·`{` 중첩 깊이. 문자열 안의 괄호는 세지 않는다.
fn text_depth(raw: &str) -> usize {
    let (mut depth, mut max, mut in_str, mut esc) = (0usize, 0usize, false, false);
    for b in raw.bytes() {
        if in_str {
            match (esc, b) {
                (true, _) => esc = false,
                (false, b'\\') => esc = true,
                (false, b'"') => in_str = false,
                _ => {}
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'[' | b'{' => {
                    depth += 1;
                    max = max.max(depth);
                }
                b']' | b'}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    max
}

/// `regions` 가 level 단(0 시작) 섹션에 들어가도 저장 한도 안인지.
/// shortcut: 글 영역 본문만 센다 — 모르는 영역(Unknown)·extra 원문의 깊이는 세지 않는다(그 깊이가 한도에 닿는 편집은 못 막음).
fn check_depth(level: usize, regions: &[Region]) -> Result<(), EditError> {
    if 4 + 2 * level > MAX_JSON_DEPTH {
        return Err(too_deep());
    }
    for r in regions {
        if let RegionBody::Text(body) = &r.body
            && 5 + 2 * level + text_depth(body) > MAX_JSON_DEPTH
        {
            return Err(too_deep());
        }
    }
    Ok(())
}

fn check_subtree(s: &Section, level: usize) -> Result<(), EditError> {
    check_depth(level, &s.regions)?;
    s.children.iter().try_for_each(|c| check_subtree(c, level + 1))
}

fn section_level(sections: &[Section], id: &str, level: usize) -> Option<usize> {
    sections.iter().find_map(|s| {
        if s.id == id {
            Some(level)
        } else {
            section_level(&s.children, id, level + 1)
        }
    })
}

/// 영역이 들어 있는 섹션의 단(0 시작).
fn region_level(sections: &[Section], id: &str, level: usize) -> Option<usize> {
    sections.iter().find_map(|s| {
        if s.regions.iter().any(|r| r.id == id) {
            Some(level)
        } else {
            region_level(&s.children, id, level + 1)
        }
    })
}

pub(crate) fn region_ref<'a>(sections: &'a [Section], id: &str) -> Option<&'a Region> {
    sections.iter().find_map(|s| {
        s.regions
            .iter()
            .find(|r| r.id == id)
            .or_else(|| region_ref(&s.children, id))
    })
}

fn check_ids(sections: &[Section]) -> Result<(), EditError> {
    let mut section_ids = std::collections::BTreeSet::new();
    let mut region_ids = std::collections::BTreeSet::new();
    let mut pending: Vec<_> = sections.iter().collect();
    while let Some(s) = pending.pop() {
        if !section_ids.insert(&s.id) {
            return Err(EditError::invalid_section(format!(
                "섹션 id 중복: {}",
                s.id
            )));
        }
        for r in &s.regions {
            if !region_ids.insert(&r.id) {
                return Err(EditError::DuplicateRegionId(r.id.clone()));
            }
        }
        pending.extend(&s.children);
    }
    Ok(())
}

fn check_protection(doc: &Document, op: &EditOp) -> Result<(), EditError> {
    let (section, region, target, own_area) = match op {
        EditOp::SetArea { section, .. } => (Some(section), None, None, true),
        EditOp::SetSectionKind { section, .. }
        | EditOp::WrapSection { section, .. }
        | EditOp::UnwrapSection { section }
        | EditOp::ReplaceSection { section, .. }
        | EditOp::PasteRegions { section, .. }
        | EditOp::InsertRegion { section, .. } => (Some(section), None, None, false),
        EditOp::MoveRegion {
            region, to_section, ..
        } => (None, Some(region), Some(to_section), false),
        EditOp::SetSource { region, .. }
        | EditOp::SetBody { region, .. }
        | EditOp::SetSelector { region, .. }
        | EditOp::SetSelectorEvidence { region, .. }
        | EditOp::SetShowSteps { region, .. }
        | EditOp::SetLayout { region, .. }
        | EditOp::SetMetadata { region, .. }
        | EditOp::SetHideKeywords { region, .. }
        | EditOp::SetResultFormat { region, .. }
        | EditOp::Kind { region, .. }
        | EditOp::DeleteRegion { region } => (None, Some(region), None, false),
        // 묶음은 apply_batch 가 op 마다 이 검사를 부른다.
        EditOp::SetPage { .. } | EditOp::SetStyles { .. } | EditOp::SetBoard { .. } | EditOp::SetDocSetting { .. } | EditOp::Batch { .. } => return Ok(()),
    };
    let mut pending: Vec<_> = doc.sections.iter().map(|s| (s, None)).collect();
    while let Some((s, protected)) = pending.pop() {
        let inherited = protected;
        let protected = protected.or(s.area.protected.then_some(s.id.as_str()));
        let selected = section.is_some_and(|id| *id == s.id)
            || target.is_some_and(|id| *id == s.id)
            || region.is_some_and(|id| s.regions.iter().any(|r| r.id == *id));
        if selected && let Some(id) = if own_area { inherited } else { protected } {
            return Err(EditError::protected(id.into()));
        }
        // 배포용 저장의 정적 영역은 구역 보호를 풀어도 고칠 수 없다(식이 없어 되살릴 것도 없다) — 영역을 겨냥하는 편집은 모두 거부.
        if let Some(id) = region
            && s.regions.iter().any(|r| r.id == *id && is_frozen(r))
        {
            return Err(EditError::KindMismatch(id.clone(), FROZEN_LOCKED.into()));
        }
        if section.is_some_and(|id| *id == s.id) && matches!(op, EditOp::ReplaceSection { .. }) && frozen_inside(s) {
            return Err(EditError::KindMismatch(s.id.clone(), FROZEN_LOCKED.into()));
        }
        // 감싸기·풀기는 영역을 다른 구역으로 옮긴다 — 직접 `MoveRegion` 처럼 정적 영역이 끼면 거부(rv1-w6-x6 결함 6).
        if section.is_some_and(|id| *id == s.id)
            && let Some(r) = moved_regions(op, s).iter().find(|r| is_frozen(r))
        {
            return Err(EditError::KindMismatch(r.id.clone(), FROZEN_LOCKED.into()));
        }
        // 구조 통째 교체·감싸기·풀기는 보호된 자손도 바꿀 수 없다.
        if section.is_some_and(|id| *id == s.id)
            && matches!(
                op,
                EditOp::ReplaceSection { .. } | EditOp::UnwrapSection { .. }
            )
            && let Some(id) = protected_descendant(&s.children)
        {
            return Err(EditError::protected(id));
        }
        pending.extend(s.children.iter().map(|child| (child, protected)));
    }
    Ok(())
}

const FROZEN_LOCKED: &str = "배포용으로 저장된 정적 영역은 고칠 수 없습니다";

/// 이 op 가 구역 `s` 에서 다른 구역으로 옮기는 영역: 감싸기는 `first..=last`, 풀기는 그 구역의 직접 영역 전부.
fn moved_regions<'a>(op: &EditOp, s: &'a Section) -> &'a [Region] {
    let at = |id: &str| s.regions.iter().position(|r| r.id == id);
    match op {
        EditOp::WrapSection { first, last, .. } => match (at(first), at(last)) {
            (Some(a), Some(b)) if a <= b => &s.regions[a..=b],
            _ => &[],
        },
        EditOp::UnwrapSection { .. } => &s.regions,
        _ => &[],
    }
}

/// 정적 영역인가 — 직접 영역 겨냥 편집·감싸기·풀기·구역 통째 교체가 모두 이 판정 하나를 쓴다.
fn is_frozen(r: &Region) -> bool {
    matches!(r.body, RegionBody::Frozen(_))
}

fn frozen_inside(section: &Section) -> bool {
    section.regions.iter().any(is_frozen) || section.children.iter().any(frozen_inside)
}

fn protected_descendant(sections: &[Section]) -> Option<String> {
    sections.iter().find_map(|s| {
        if s.area.protected {
            Some(s.id.clone())
        } else {
            protected_descendant(&s.children)
        }
    })
}

fn fresh_name(used: &mut std::collections::BTreeSet<String>, old: &str, reserved: &str) -> String {
    let base = format!("{old}_copy");
    let mut candidate = base.clone();
    let mut n = 2;
    // 지역 매개변수·바인더와 미해소 외부 참조까지 피한다. 부분 문자열도 피하는 보수적 검사다.
    while reserved.contains(&candidate) || !used.insert(candidate.clone()) {
        candidate = format!("{base}{n}");
        n += 1;
    }
    candidate
}

fn parsed_name(text: &str) -> Option<pad_parse::Name> {
    match pad_parse::parse(text, pad_parse::Kind::Fragment).ok()? {
        pad_parse::Source::Fragment(pad_parse::Expr::Ident(name)) => Some(name),
        _ => None,
    }
}

/// 식의 AST만 고친다. 문자열·필드 키·묶인 변수·함수 매개변수는 이름 참조가 아니다.
fn rename_expr(
    expr: &mut pad_parse::Expr,
    names: &[(pad_parse::Name, pad_parse::Name)],
    bound: &[pad_parse::Name],
) {
    use pad_parse::Expr;
    match expr {
        Expr::Ident(name) => rename_name(name, names, bound),
        Expr::Paren(e) | Expr::Unary(_, e) | Expr::Fact(e) => rename_expr(e, names, bound),
        Expr::Conv(e, unit) => {
            rename_expr(e, names, bound);
            rename_unit(unit, names, bound);
        }
        Expr::Field(e, _) => rename_expr(e, names, bound),
        Expr::Binary(_, a, b) => {
            rename_expr(a, names, bound);
            rename_expr(b, names, bound);
        }
        Expr::Call(e, args) | Expr::Index(e, args) => {
            rename_expr(e, names, bound);
            for arg in args {
                rename_expr(arg, names, bound);
            }
        }
        Expr::Matrix(rows) => {
            for e in rows.iter_mut().flatten() {
                rename_expr(e, names, bound);
            }
        }
        Expr::Binder(_, args) => {
            let mut local = bound.to_vec();
            if let Some(Expr::Ident(name)) = args.get(1) {
                local.push(name.clone());
            }
            if let Some(e) = args.first_mut() {
                rename_expr(e, names, &local);
            }
            for arg in args.iter_mut().skip(2) {
                rename_expr(arg, names, bound);
            }
        }
        _ => {}
    }
}

fn rename_name(
    name: &mut pad_parse::Name,
    names: &[(pad_parse::Name, pad_parse::Name)],
    bound: &[pad_parse::Name],
) {
    if !bound.contains(name)
        && let Some((_, new)) = names.iter().find(|(old, _)| old == name)
    {
        *name = new.clone();
    }
}

fn rename_unit(
    unit: &mut pad_parse::UnitExpr,
    names: &[(pad_parse::Name, pad_parse::Name)],
    bound: &[pad_parse::Name],
) {
    use pad_parse::{UName, UTerm};
    for term in std::iter::once(&mut unit.first).chain(unit.rest.iter_mut().map(|(_, t)| t)) {
        match term {
            UTerm::Name(UName::Ident(name), _) => rename_name(name, names, bound),
            UTerm::Group(unit) => rename_unit(unit, names, bound),
            _ => {}
        }
    }
}

fn rename_source(text: &mut String, names: &[(pad_parse::Name, pad_parse::Name)]) {
    use pad_parse::{Kind, Rhs, Source, Stmt, Target, parse};
    let Ok(mut source) = parse(text, Kind::Statement).or_else(|_| parse(text, Kind::Fragment))
    else {
        return;
    };
    let mut bound = Vec::new();
    match &mut source {
        Source::Fragment(e) => rename_expr(e, names, &bound),
        Source::Statement(Stmt::Eval { expr, unit }) => {
            rename_expr(expr, names, &bound);
            if let Some(unit) = unit {
                rename_unit(unit, names, &bound);
            }
        }
        Source::Statement(Stmt::Def { target, rhs, show }) => {
            match target {
                Target::Name(name) => rename_name(name, names, &[]),
                Target::Func(name, params) => {
                    rename_name(name, names, &[]);
                    bound = params.clone();
                }
                Target::Index(name, args) => {
                    rename_name(name, names, &[]);
                    for e in args {
                        rename_expr(e, names, &[]);
                    }
                }
            }
            rename_rhs(rhs, names, &bound);
            if let Some(Some(unit)) = show {
                rename_unit(unit, names, &bound);
            }
        }
        Source::Statement(Stmt::Global { name, rhs, show }) => {
            rename_name(name, names, &[]);
            rename_rhs(rhs, names, &[]);
            if let Some(Some(unit)) = show {
                rename_unit(unit, names, &[]);
            }
        }
        Source::Statement(Stmt::Clear(name)) => rename_name(name, names, &[]),
        Source::Statement(Stmt::UnitDef { name, unit }) => {
            rename_name(name, names, &[]);
            rename_unit(unit, names, &[]);
        }
        Source::Statement(Stmt::Symbolic {
            target, expr, args, ..
        }) => {
            if let Some(target) = target {
                match target {
                    Target::Name(name) => rename_name(name, names, &[]),
                    Target::Func(name, params) => {
                        rename_name(name, names, &[]);
                        bound = params.clone();
                    }
                    Target::Index(name, indexes) => {
                        rename_name(name, names, &[]);
                        for e in indexes {
                            rename_expr(e, names, &[]);
                        }
                    }
                }
            }
            rename_expr(expr, names, &bound);
            for e in args {
                rename_expr(e, names, &bound);
            }
        }
    }
    fn rename_rhs(
        rhs: &mut Rhs,
        names: &[(pad_parse::Name, pad_parse::Name)],
        bound: &[pad_parse::Name],
    ) {
        match rhs {
            Rhs::Expr(e) => rename_expr(e, names, bound),
            Rhs::Range { start, next, end } => {
                rename_expr(start, names, bound);
                rename_expr(end, names, bound);
                if let Some(next) = next {
                    rename_expr(next, names, bound);
                }
            }
        }
    }
    *text = pad_parse::print(&source);
}

fn prepare_paste(doc: &Document, mut copied: Vec<Region>) -> Result<Vec<Region>, EditError> {
    let mut ids = std::collections::BTreeSet::new();
    let mut used = std::collections::BTreeSet::new();
    let mut reserved = String::new();
    let reserve = |r: &Region, reserved: &mut String| match &r.body {
        RegionBody::Math { source } => {
            reserved.push_str(source);
            reserved.push('\n');
        }
        RegionBody::Selector(spec) => {
            for (_, text) in &spec.inputs {
                reserved.push_str(text);
                reserved.push('\n');
            }
        }
        _ => {}
    };
    for r in &copied {
        reserve(r, &mut reserved);
    }
    let mut pending: Vec<_> = doc.sections.iter().collect();
    while let Some(s) = pending.pop() {
        for r in &s.regions {
            reserve(r, &mut reserved);
            ids.insert(r.id.clone());
            used.extend(regions::defines(r, &|_| false));
        }
        pending.extend(&s.children);
    }
    let mut originals = std::collections::BTreeSet::new();
    let mut names = Vec::new();
    for r in &mut copied {
        if !originals.insert(r.id.clone()) {
            return Err(EditError::DuplicateRegionId(r.id.clone()));
        }
        if !matches!(
            r.body,
            RegionBody::Math { .. } | RegionBody::Selector(_) | RegionBody::Text(_)
        ) {
            return Err(EditError::invalid_section(
                "이 종류는 아직 참조를 조정해 붙여넣을 수 없습니다".into(),
            ));
        }
        let definitions = regions::defines(r, &|_| false);
        let id = fresh_name(&mut ids, &r.id, &reserved);
        for old in definitions {
            let Some(old_name) = parsed_name(&old) else {
                continue;
            };
            if names.iter().any(|(name, _)| name == &old_name) {
                continue;
            }
            let new = if matches!(r.body, RegionBody::Selector(_)) {
                if !used.insert(id.clone()) {
                    return Err(EditError::invalid_section(
                        "새 셀렉터 id가 기존 정의와 겹칩니다".into(),
                    ));
                }
                id.clone()
            } else {
                fresh_name(&mut used, &old, &reserved)
            };
            let new_name = parsed_name(&new).ok_or_else(|| {
                EditError::invalid_section("새 정의 이름을 읽을 수 없습니다".into())
            })?;
            names.push((old_name, new_name));
        }
        r.id = id;
    }
    for r in &mut copied {
        match &mut r.body {
            RegionBody::Math { source } => rename_source(source, &names),
            RegionBody::Selector(spec) => {
                for (_, text) in &mut spec.inputs {
                    rename_source(text, &names);
                }
            }
            _ => {}
        }
    }
    Ok(copied)
}

fn section_mut<'a>(sections: &'a mut [Section], id: &str) -> Option<&'a mut Section> {
    for section in sections {
        if section.id == id {
            return Some(section);
        }
        if let Some(found) = section_mut(&mut section.children, id) {
            return Some(found);
        }
    }
    None
}

fn section_ref<'a>(sections: &'a [Section], id: &str) -> Option<&'a Section> {
    sections.iter().find_map(|s| {
        if s.id == id {
            Some(s)
        } else {
            section_ref(&s.children, id)
        }
    })
}

/// 영역을 직접 가진 섹션(깊이 우선).
fn owner_mut<'a>(sections: &'a mut [Section], region: &str) -> Option<&'a mut Section> {
    for section in sections {
        if section.regions.iter().any(|r| r.id == region) {
            return Some(section);
        }
        if let Some(found) = owner_mut(&mut section.children, region) {
            return Some(found);
        }
    }
    None
}

fn has_region(sections: &[Section], region: &str) -> bool {
    sections
        .iter()
        .any(|s| s.regions.iter().any(|r| r.id == region) || has_region(&s.children, region))
}

/// `after` 뒤의 삽입 위치. `skip` 영역은 없는 것으로 센다(같은 섹션 이동용).
fn position(
    section: &Section,
    after: Option<&str>,
    skip: Option<&str>,
) -> Result<usize, EditError> {
    let Some(after) = after else { return Ok(0) };
    section
        .regions
        .iter()
        .filter(|r| Some(r.id.as_str()) != skip)
        .position(|r| r.id == after)
        .map(|i| i + 1)
        .ok_or_else(|| EditError::RegionNotFound(after.to_owned()))
}

/// 영역 뒤쪽 위치 계산용: 섹션 안에서 바로 앞 영역 id.
fn previous(section: &Section, region: &str) -> Option<String> {
    let index = section.regions.iter().position(|r| r.id == region)?;
    index
        .checked_sub(1)
        .and_then(|i| section.regions.get(i))
        .map(|r| r.id.clone())
}

fn body_mut<'a>(doc: &'a mut Document, region: &str) -> Result<&'a mut RegionBody, EditError> {
    owner_mut(&mut doc.sections, region)
        .and_then(|owner| owner.regions.iter_mut().find(|r| r.id == region))
        .map(|r| &mut r.body)
        .ok_or_else(|| EditError::RegionNotFound(region.to_owned()))
}

/// 사용자의 새 편집만 거치는 경계 검증 한 자리(보호·저장 한도 깊이, 앞으로 종류별 검사도 여기). 적용 전에 문서를 읽기만 한다.
/// 조회가 실패하는 op 는 여기서 넘기고 적용 단계가 그 오류를 낸다. 재생·역 op(직전 상태 복원)는 이 길을 타지 않는다.
fn check_new_edit(doc: &Document, op: &EditOp) -> Result<(), EditError> {
    check_protection(doc, op)?;
    let level_of = |id: &str| section_level(&doc.sections, id, 0);
    match op {
        EditOp::ReplaceSection { section, replacement } => {
            level_of(section).map_or(Ok(()), |level| check_subtree(replacement, level))
        }
        EditOp::WrapSection { section, first, last, .. } => {
            let Some((level, s)) = level_of(section).zip(section_ref(&doc.sections, section)) else { return Ok(()) };
            let at = |id: &String| s.regions.iter().position(|r| &r.id == id);
            match at(first).zip(at(last)) {
                Some((begin, end)) if begin <= end => check_depth(level + 1, &s.regions[begin..=end]),
                _ => Ok(()),
            }
        }
        EditOp::PasteRegions { section, regions, .. } => level_of(section).map_or(Ok(()), |level| check_depth(level, regions)),
        EditOp::SetBody { region, body } => match region_level(&doc.sections, region, 0) {
            Some(level) if 5 + 2 * level + text_depth(body) > MAX_JSON_DEPTH => Err(too_deep()),
            _ => Ok(()),
        },
        // plot 의 종류 이름 검사는 파일을 열 때 허용한 값(polar·future)으로 되돌리는 undo·replay 를 막지 않게 새 편집에만 건다.
        EditOp::Kind { region, op: KindOp::Plot(regions::SetSpec(spec)) } => {
            regions::plot::check(spec).map_err(|why| EditError::KindMismatch(region.clone(), why))
        }
        // 해석 영역은 읽기 전용이다(2026-11-25 해석 기능을 걷음) — 새 편집은 모두 거절하고 열기·되돌리기·재생은 막지 않는다.
        EditOp::Kind { region, op: KindOp::Analysis(_) } => Err(EditError::KindMismatch(region.clone(), regions::analysis::REMOVED.into())),
        EditOp::Kind { region, op: KindOp::Sheet(regions::SetSpec(spec)) } => {
            regions::sheet::check(spec).map_err(|why| EditError::KindMismatch(region.clone(), why))
        }
        // include 의 xref 모양 검사도 새 편집에만: 파일에서 읽은 모르는 모양 xref 를 되돌리는 undo·replay 를 막지 않는다.
        EditOp::Kind { region, op: KindOp::Include(regions::SetSpec(spec)) } => {
            regions::include::check(spec).map_err(|why| EditError::KindMismatch(region.clone(), why))
        }
        EditOp::InsertRegion { section, region, .. } => {
            level_of(section).map_or(Ok(()), |level| check_depth(level, std::slice::from_ref(region)))
        }
        EditOp::MoveRegion { region, to_section, .. } => match (level_of(to_section), region_ref(&doc.sections, region)) {
            (Some(level), Some(moving)) => check_depth(level, std::slice::from_ref(moving)),
            _ => Ok(()),
        },
        _ => Ok(()),
    }
}

/// 밖에서 들어온 새 op 를 적용하고 역 op 를 돌려준다(경계 검증 + body 길이 상한 검사). 오류면 문서는 그대로다.
pub fn apply_op(doc: &mut Document, op: EditOp) -> Result<EditOp, EditError> {
    if let EditOp::Batch { ops } = op {
        return apply_batch(doc, ops, true, true);
    }
    check_new_edit(doc, &op)?;
    apply_inner(doc, op, true)
}

/// 묶음 적용: 사본에서 차례로 적용해 모두 되면 문서를 바꾼다. `check` 면 op 마다 새 편집 검사를 건다(재생·undo 는 건너뜀).
fn apply_batch(doc: &mut Document, ops: Vec<EditOp>, check: bool, limit_body: bool) -> Result<EditOp, EditError> {
    let bad = |why: &str| EditError::KindMismatch("batch".into(), why.into());
    if ops.is_empty() {
        return Err(bad("빈 묶음입니다"));
    }
    if ops.len() > MAX_BATCH_OPS {
        return Err(bad("묶음이 너무 큽니다"));
    }
    let mut candidate = doc.clone();
    let mut inverses = Vec::with_capacity(ops.len());
    for op in ops {
        if matches!(op, EditOp::Batch { .. }) {
            return Err(bad("묶음 안에 묶음을 둘 수 없습니다"));
        }
        if check {
            check_new_edit(&candidate, &op)?;
        }
        inverses.push(apply_inner(&mut candidate, op, limit_body)?);
    }
    *doc = candidate;
    inverses.reverse();
    Ok(EditOp::Batch { ops: inverses })
}

/// 엔진이 undo·redo 로 문서에 이미 있던 값을 되돌리는 길: body 길이 상한을 걸지 않는다.
/// 파일에서 읽은 상한 넘는 body 도 줄여 확정한 뒤 되돌릴 수 있어야 하고, 그 때문에 스택이 비면 안 된다.
pub(crate) fn replay_op(doc: &mut Document, op: EditOp) -> Result<EditOp, EditError> {
    apply_inner(doc, op, false)
}

impl EditOp {
    /// 이미 적용되었던 저널 op·역 op 복구(보호·깊이 검사는 건너뛰고 body 길이 상한은 그대로 건다).
    /// 중간 상태만 깊이 한도를 넘는 정상 저널도 끝까지 복구한다 — 최종 상태는 저장 때 인코더가 지킨다.
    /// 사용자의 새 편집은 반드시 apply_op를 거친다.
    pub fn replay(self, doc: &mut Document) -> Result<EditOp, EditError> {
        apply_inner(doc, self, true)
    }
}

/// 적용만 한다 — 편집 경계 검증(보호·깊이)은 하지 않는다. `limit_body`: body 길이 상한.
fn apply_inner(doc: &mut Document, op: EditOp, limit_body: bool) -> Result<EditOp, EditError> {
    match op {
        EditOp::Batch { ops } => apply_batch(doc, ops, false, limit_body),
        EditOp::SetArea { section, area } => {
            let target = section_mut(&mut doc.sections, &section)
                .ok_or_else(|| EditError::SectionNotFound(section.clone()))?;
            let old = std::mem::replace(&mut target.area, area);
            Ok(EditOp::SetArea { section, area: old })
        }
        EditOp::SetSectionKind { section, kind } => {
            let target = section_mut(&mut doc.sections, &section)
                .ok_or_else(|| EditError::SectionNotFound(section.clone()))?;
            let old = std::mem::replace(&mut target.kind, kind);
            Ok(EditOp::SetSectionKind { section, kind: old })
        }
        EditOp::ReplaceSection {
            section,
            replacement,
        } => {
            if replacement.id != section {
                return Err(EditError::invalid_section("복구 섹션 id가 다릅니다".into()));
            }
            let mut candidate = doc.clone();
            let target = section_mut(&mut candidate.sections, &section)
                .ok_or_else(|| EditError::SectionNotFound(section.clone()))?;
            let old = std::mem::replace(target, replacement);
            check_ids(&candidate.sections)?;
            *doc = candidate;
            Ok(EditOp::ReplaceSection {
                section,
                replacement: old,
            })
        }
        EditOp::WrapSection {
            section,
            first,
            last,
            mut wrapper,
        } => {
            if wrapper.id.is_empty()
                || !wrapper.regions.is_empty()
                || !wrapper.children.is_empty()
                || section_ref(&doc.sections, &wrapper.id).is_some()
            {
                return Err(EditError::invalid_section(
                    "감쌀 섹션은 새 id를 가진 빈 섹션이어야 합니다".into(),
                ));
            }
            let target = section_mut(&mut doc.sections, &section)
                .ok_or_else(|| EditError::SectionNotFound(section.clone()))?;
            let begin = target
                .regions
                .iter()
                .position(|r| r.id == first)
                .ok_or(EditError::RegionNotFound(first))?;
            let end = target
                .regions
                .iter()
                .position(|r| r.id == last)
                .ok_or(EditError::RegionNotFound(last))?;
            if begin > end || end + 1 != target.regions.len() {
                return Err(EditError::invalid_section(
                    "평가 순서를 보존하려면 섹션 끝의 연속 영역을 감싸야 합니다".into(),
                ));
            }
            let old = target.clone();
            wrapper.regions =target.regions.drain(begin..=end).collect();
            target.children.insert(0, wrapper);
            Ok(EditOp::ReplaceSection {
                section,
                replacement: old,
            })
        }
        EditOp::UnwrapSection { section } => {
            let parent = parent_mut(&mut doc.sections, &section)
                .ok_or_else(|| EditError::invalid_section("풀 섹션의 부모가 없습니다".into()))?;
            let old = parent.clone();
            let at = parent
                .children
                .iter()
                .position(|s| s.id == section)
                .ok_or_else(|| EditError::SectionNotFound(section.clone()))?;
            if at != 0 {
                return Err(EditError::invalid_section(
                    "평가 순서를 보존하려면 첫 자손 섹션만 풀 수 있습니다".into(),
                ));
            }
            let unwrapped = parent.children.remove(at);
            parent.regions.extend(unwrapped.regions);
            parent.children.splice(at..at, unwrapped.children);
            Ok(EditOp::ReplaceSection {
                section: parent.id.clone(),
                replacement: old,
            })
        }
        EditOp::PasteRegions {
            section,
            after,
            regions: copied,
        } => {
            let target = section_ref(&doc.sections, &section)
                .ok_or_else(|| EditError::SectionNotFound(section.clone()))?;
            let at = position(target, after.as_deref(), None)?;
            let pasted = prepare_paste(doc, copied)?;
            let target = section_mut(&mut doc.sections, &section)
                .ok_or_else(|| EditError::SectionNotFound(section.clone()))?;
            let old = target.clone();
            target.regions.splice(at..at, pasted);
            Ok(EditOp::ReplaceSection {
                section,
                replacement: old,
            })
        }
        EditOp::SetSource { region, source } => {
            let RegionBody::Math { source: current } = body_mut(doc, &region)? else {
                return Err(EditError::NotMath(region));
            };
            let old = std::mem::replace(current, source);
            Ok(EditOp::SetSource {
                region,
                source: old,
            })
        }
        EditOp::SetShowSteps { region, on } => {
            let found = owner_mut(&mut doc.sections, &region)
                .and_then(|owner| owner.regions.iter_mut().find(|r| r.id == region))
                .ok_or_else(|| EditError::RegionNotFound(region.clone()))?;
            if !matches!(found.body, RegionBody::Math { .. }) {
                return Err(EditError::NotMath(region));
            }
            let old = std::mem::replace(&mut found.show_steps, on);
            Ok(EditOp::SetShowSteps { region, on: old })
        }
        EditOp::SetHideKeywords { region, on } => {
            let found = owner_mut(&mut doc.sections, &region)
                .and_then(|owner| owner.regions.iter_mut().find(|r| r.id == region))
                .ok_or_else(|| EditError::RegionNotFound(region.clone()))?;
            if !matches!(found.body, RegionBody::Math { .. }) {
                return Err(EditError::NotMath(region));
            }
            let old = std::mem::replace(&mut found.hide_keywords, on);
            Ok(EditOp::SetHideKeywords { region, on: old })
        }
        EditOp::SetBody { region, body } => {
            let RegionBody::Text(current) = body_mut(doc, &region)? else {
                return Err(EditError::NotText(region));
            };
            if limit_body && body.len() > crate::MAX_STRING_BYTES {
                return Err(EditError::BodyTooLong(region));
            }
            let old = std::mem::replace(current, body);
            Ok(EditOp::SetBody { region, body: old })
        }
        EditOp::SetSelector {
            region,
            inputs,
            selection,
            workbench,
        } => {
            let RegionBody::Selector(spec) = body_mut(doc, &region)? else {
                return Err(EditError::NotSelector(region));
            };
            if let Some(pin) = inputs
                .iter()
                .enumerate()
                .find(|(i, (pin, _))| inputs[..*i].iter().any(|(p, _)| p == pin))
                .map(|(_, (pin, _))| pin)
            {
                return Err(EditError::DuplicatePin(region, pin.clone()));
            }
            let long = |s: &String| s.len() > crate::MAX_STRING_BYTES;
            if limit_body
                && (long(&selection) || workbench.as_ref().is_some_and(long) || inputs.iter().any(|(pin, text)| long(pin) || long(text)))
            {
                return Err(EditError::BodyTooLong(region));
            }
            // 작업대 상태는 JSON 객체(또는 빈 글)여야 한다 — 되돌리기·재실행은 limit_body=false 라 파일에서 온 옛 원문도 되돌릴 수 있다.
            if limit_body
                && let Some(w) = workbench.as_deref().filter(|w| !w.is_empty())
                && !matches!(serde_json::from_str::<serde_json::Value>(w), Ok(serde_json::Value::Object(_)))
            {
                return Err(EditError::KindMismatch(region, "workbench 는 JSON 객체여야 합니다".into()));
            }
            let old_inputs = std::mem::replace(&mut spec.inputs, inputs);
            let old_selection = std::mem::replace(&mut spec.selection, selection);
            let old_workbench = workbench.map(|w| std::mem::replace(&mut spec.workbench, w));
            Ok(EditOp::SetSelector {
                region,
                inputs: old_inputs,
                selection: old_selection,
                workbench: old_workbench,
            })
        }
        EditOp::SetSelectorEvidence { region, used, reason } => {
            let RegionBody::Selector(spec) = body_mut(doc, &region)? else {
                return Err(EditError::NotSelector(region));
            };
            let long = |s: &String| s.len() > crate::MAX_STRING_BYTES;
            if limit_body
                && (long(&reason)
                    || used.len() > regions::table::MAX_ROWS
                    || used.iter().any(|u| {
                        u.columns.len() > regions::table::MAX_COLUMNS
                            || u.cells.len() > regions::table::MAX_COLUMNS
                            || long(&u.table)
                            || u.columns.iter().chain(&u.cells).any(long)
                    }))
            {
                return Err(EditError::BodyTooLong(region));
            }
            let old_used = std::mem::replace(&mut spec.used, used);
            let old_reason = std::mem::replace(&mut spec.reason, reason);
            Ok(EditOp::SetSelectorEvidence {
                region,
                used: old_used,
                reason: old_reason,
            })
        }
        EditOp::SetLayout { region, canvas } => {
            if canvas.is_some_and(|c| !c.is_valid()) {
                return Err(EditError::BadLayout(region));
            }
            let found = owner_mut(&mut doc.sections, &region)
                .and_then(|owner| owner.regions.iter_mut().find(|r| r.id == region))
                .ok_or_else(|| EditError::RegionNotFound(region.clone()))?;
            let old = std::mem::replace(&mut found.canvas, canvas);
            Ok(EditOp::SetLayout {
                region,
                canvas: old,
            })
        }
        EditOp::SetMetadata { region, tags, memo } => {
            let long = |s: &String| s.len() > crate::MAX_STRING_BYTES;
            if limit_body && (long(&memo) || tags.iter().any(long)) {
                return Err(EditError::BodyTooLong(region));
            }
            let found = owner_mut(&mut doc.sections, &region)
                .and_then(|owner| owner.regions.iter_mut().find(|r| r.id == region))
                .ok_or_else(|| EditError::RegionNotFound(region.clone()))?;
            let old_tags = std::mem::replace(&mut found.tags, tags);
            let old_memo = std::mem::replace(&mut found.memo, memo);
            Ok(EditOp::SetMetadata {
                region,
                tags: old_tags,
                memo: old_memo,
            })
        }
        EditOp::Kind { region, op } => {
            let body = body_mut(doc, &region)?;
            match regions::apply(body, op) {
                Ok(inverse) => Ok(EditOp::Kind {
                    region,
                    op: inverse,
                }),
                Err(why) => Err(EditError::KindMismatch(region, why)),
            }
        }
        EditOp::SetPage { orientation } => {
            let old = std::mem::replace(&mut doc.meta.orientation, orientation);
            Ok(EditOp::SetPage { orientation: old })
        }
        EditOp::SetStyles { styles } => {
            // 되돌리기·재실행은 limit_body=false 라 파일에서 온 옛 원문도 되돌릴 수 있다.
            if limit_body {
                let bad = |why: &str| EditError::KindMismatch("styles".into(), why.into());
                if styles.len() > MAX_STYLES_BYTES {
                    return Err(bad("스타일 글이 너무 깁니다"));
                }
                if !styles.is_empty() && !matches!(serde_json::from_str::<serde_json::Value>(&styles), Ok(serde_json::Value::Object(_))) {
                    return Err(bad("스타일은 JSON 객체여야 합니다"));
                }
            }
            Ok(EditOp::SetStyles { styles: std::mem::replace(&mut doc.meta.styles, styles) })
        }
        EditOp::SetBoard { patch } => {
            let (board, inverse) = crate::board::apply_patch(&doc.board, &patch, limit_body)
                .map_err(|why| EditError::KindMismatch("board".into(), why))?;
            doc.board = board;
            Ok(EditOp::SetBoard { patch: inverse })
        }
        EditOp::SetDocSetting { setting, value } => {
            // 되돌리기·재실행은 limit_body=false 라 파일에서 온 옛 원문도 되돌릴 수 있다.
            if limit_body {
                // 사용자 단위계 이름은 이 문서의 `custom_units` 로 검사한다(묶음에서는 앞 편집이 정의를 먼저 넣는다).
                setting.check(&value, doc).map_err(|why| EditError::KindMismatch(setting.name().into(), why))?;
            }
            let slot = match setting {
                DocSetting::UnitsSystem => &mut doc.meta.units_system,
                DocSetting::CalcOptions => &mut doc.meta.calc_options,
                DocSetting::HeaderFooter => &mut doc.meta.header_footer,
            };
            Ok(EditOp::SetDocSetting { setting, value: std::mem::replace(slot, value) })
        }
        EditOp::SetResultFormat { region, format } => {
            if limit_body {
                crate::settings::check_result_format(&format).map_err(|why| EditError::KindMismatch(region.clone(), why))?;
            }
            let found = owner_mut(&mut doc.sections, &region)
                .and_then(|owner| owner.regions.iter_mut().find(|r| r.id == region))
                .ok_or_else(|| EditError::RegionNotFound(region.clone()))?;
            if !matches!(found.body, RegionBody::Math { .. }) {
                return Err(EditError::NotMath(region));
            }
            let old = swap_result_format(&mut found.extra, &format).map_err(|why| EditError::KindMismatch(region.clone(), why))?;
            Ok(EditOp::SetResultFormat { region, format: old })
        }
        EditOp::InsertRegion {
            section,
            after,
            region,
        } => {
            if has_region(&doc.sections, &region.id) {
                return Err(EditError::DuplicateRegionId(region.id));
            }
            let target = section_mut(&mut doc.sections, &section)
                .ok_or_else(|| EditError::SectionNotFound(section.clone()))?;
            let at = position(target, after.as_deref(), None)?;
            let id = region.id.clone();
            target.regions.insert(at, region);
            Ok(EditOp::DeleteRegion { region: id })
        }
        EditOp::DeleteRegion { region } => {
            let owner = owner_mut(&mut doc.sections, &region)
                .ok_or_else(|| EditError::RegionNotFound(region.clone()))?;
            let after = previous(owner, &region);
            let at = owner
                .regions
                .iter()
                .position(|r| r.id == region)
                .ok_or(EditError::RegionNotFound(region))?;
            Ok(EditOp::InsertRegion {
                section: owner.id.clone(),
                after,
                region: owner.regions.remove(at),
            })
        }
        EditOp::MoveRegion {
            region,
            to_section,
            after,
        } => {
            // 실패할 수 있는 조회를 모두 먼저 끝내 변경 전에 오류를 낸다.
            let target = section_ref(&doc.sections, &to_section)
                .ok_or_else(|| EditError::SectionNotFound(to_section.clone()))?;
            let at = position(target, after.as_deref(), Some(&region))?;
            let owner =owner_mut(&mut doc.sections, &region)
                .ok_or_else(|| EditError::RegionNotFound(region.clone()))?;
            let back_after = previous(owner, &region);
            let back_section = owner.id.clone();
            let index = owner
                .regions
                .iter()
                .position(|r| r.id == region)
                .ok_or_else(|| EditError::RegionNotFound(region.clone()))?;
            let moved = owner.regions.remove(index);
            let Some(target) = section_mut(&mut doc.sections, &to_section) else {
                // 위 조회로 존재가 확인돼 닿지 않는 경로. 그래도 영역을 잃지 않게 되돌린다.
                if let Some(origin) = section_mut(&mut doc.sections, &back_section) {
                    origin.regions.insert(index, moved);
                }
                return Err(EditError::SectionNotFound(to_section));
            };
            target.regions.insert(at, moved);
            Ok(EditOp::MoveRegion {
                region,
                to_section: back_section,
                after: back_after,
            })
        }
    }
}

#[cfg(test)]
mod section_tests {
    use super::*;

    fn math(id: &str, source: &str) -> Region {
        Region {
            id: id.into(),
            body: RegionBody::Math {
                source: source.into(),
            },
            ..Region::default()
        }
    }

    fn document() -> Document {
        Document {
            sections: vec![Section {
                id: "s".into(),
                regions: vec![
                    math("a", "x := 2"),
                    math("b", "y := x + outside"),
                    math("c", "y ="),
                ],
                extra: r#"{"future":true}"#.into(),
                ..Section::default()
            }],
            ..Document::default()
        }
    }

    #[test]
    fn regression_wrap_unwrap_and_kind_inverse_preserve_subtree() -> Result<(), EditError> {
        let mut doc = document();
        let original = doc.clone();
        let inverse = apply_op(
            &mut doc,
            EditOp::WrapSection {
                section: "s".into(),
                first: "b".into(),
                last: "c".into(),
                wrapper: Section {
                    id: "step".into(),
                    kind: SectionKind::Sequential,
                    name: Some("단계".into()),
                    ..Section::default()
                },
            },
        )?;
        assert_eq!(doc.sections[0].children[0].regions.len(), 2);
        let wrapped = doc.clone();
        let undo_kind = apply_op(
            &mut doc,
            EditOp::SetSectionKind {
                section: "step".into(),
                kind: SectionKind::HiddenIf("x > 0".into()),
            },
        )?;
        undo_kind.replay(&mut doc)?;
        assert_eq!(doc, wrapped);
        let undo_unwrap = apply_op(
            &mut doc,
            EditOp::UnwrapSection {
                section: "step".into(),
            },
        )?;
        assert!(doc.sections[0].children.is_empty());
        undo_unwrap.replay(&mut doc)?;
        assert_eq!(doc, wrapped);
        inverse.replay(&mut doc)?;
        assert_eq!(doc, original);
        Ok(())
    }

    #[test]
    fn edge_invalid_wrap_replace_and_unwrap_are_atomic() {
        let mut doc = document();
        let original = doc.clone();
        let ops = [
            EditOp::WrapSection {
                section: "s".into(),
                first: "c".into(),
                last: "a".into(),
                wrapper: Section {
                    id: "new".into(),
                    ..Section::default()
                },
            },
            EditOp::WrapSection {
                section: "s".into(),
                first: "a".into(),
                last: "c".into(),
                wrapper: Section {
                    id: "s".into(),
                    ..Section::default()
                },
            },
            EditOp::UnwrapSection {
                section: "s".into(),
            },
            EditOp::SetSectionKind {
                section: "missing".into(),
                kind: SectionKind::Canvas,
            },
            EditOp::ReplaceSection {
                section: "s".into(),
                replacement: Section {
                    id: "other".into(),
                    ..Section::default()
                },
            },
        ];
        for op in ops {
            assert!(apply_op(&mut doc, op).is_err());
            assert_eq!(doc, original);
        }
    }

    #[test]
    fn regression_paste_adjusts_internal_definitions_and_preserves_external_reads()
    -> Result<(), EditError> {
        let mut doc = document();
        let original = doc.clone();
        let copied = doc.sections[0].regions[..2].to_vec();
        let inverse = apply_op(
            &mut doc,
            EditOp::PasteRegions {
                section: "s".into(),
                after: Some("c".into()),
                regions: copied.clone(),
            },
        )?;
        assert_eq!(doc.sections[0].regions[3].id, "a_copy");
        assert_eq!(
            doc.sections[0].regions[4].body,
            math("", "y_copy := x_copy + outside").body
        );
        apply_op(
            &mut doc,
            EditOp::PasteRegions {
                section: "s".into(),
                after: None,
                regions: copied,
            },
        )?;
        assert_eq!(doc.sections[0].regions[0].id, "a_copy2");
        inverse.replay(&mut doc)?;
        assert_eq!(doc, original);
        Ok(())
    }

    #[test]
    fn edge_paste_preserves_bound_names_strings_and_field_keys() -> Result<(), EditError> {
        let mut doc = document();
        let copied = vec![
            math("p", "x := 1"),
            math("f", "f(x) := x + outside"),
            math("q", "sum(x, x, 1, 3) + R.x"),
            math("text", "\"x\""),
            math("unknown", "("),
        ];
        apply_op(
            &mut doc,
            EditOp::PasteRegions {
                section: "s".into(),
                after: None,
                regions: copied,
            },
        )?;
        let bodies: Vec<_> = doc.sections[0]
            .regions
            .iter()
            .map(|r| r.body.clone())
            .collect();
        assert_eq!(bodies[1], math("", "f_copy(x) := x + outside").body);
        assert_eq!(bodies[2], math("", "sum(x, x, 1, 3) + R.x").body);
        assert_eq!(bodies[3], math("", "\"x\"").body);
        assert_eq!(bodies[4], math("", "(").body);
        let before = doc.clone();
        assert!(
            apply_op(
                &mut doc,
                EditOp::PasteRegions {
                    section: "s".into(),
                    after: None,
                    regions: vec![math("same", "1"), math("same", "2")]
                }
            )
            .is_err()
        );
        assert_eq!(doc, before);
        Ok(())
    }

    #[test]
    fn edge_paste_does_not_capture_a_function_parameter() -> Result<(), EditError> {
        let mut doc = document();
        apply_op(
            &mut doc,
            EditOp::PasteRegions {
                section: "s".into(),
                after: None,
                regions: vec![math("p", "x := 1"), math("f", "f(x_copy) := x + x_copy")],
            },
        )?;
        assert_eq!(
            doc.sections[0].regions[1].body,
            math("", "f_copy(x_copy) := x_copy2 + x_copy").body
        );
        Ok(())
    }

    #[test]
    fn edge_structure_ops_reject_order_changes_without_mutation() {
        let mut doc = document();
        let before = doc.clone();
        assert!(
            apply_op(
                &mut doc,
                EditOp::WrapSection {
                    section: "s".into(),
                    first: "a".into(),
                    last: "b".into(),
                    wrapper: Section {
                        id: "middle".into(),
                        ..Section::default()
                    }
                }
            )
            .is_err()
        );
        assert_eq!(doc, before);
        doc.sections[0].children = vec![
            Section {
                id: "first".into(),
                ..Section::default()
            },
            Section {
                id: "second".into(),
                ..Section::default()
            },
        ];
        let before = doc.clone();
        assert!(
            apply_op(
                &mut doc,
                EditOp::UnwrapSection {
                    section: "second".into()
                }
            )
            .is_err()
        );
        assert_eq!(doc, before);
    }

    #[test]
    fn regression_selector_id_references_follow_paste() -> Result<(), EditError> {
        let mut doc = document();
        let selector = Region {
            id: "R".into(),
            body: RegionBody::Selector(crate::SelectorSpec::default()),
            ..Region::default()
        };
        apply_op(
            &mut doc,
            EditOp::PasteRegions {
                section: "s".into(),
                after: None,
                regions: vec![selector, math("read", "R.load + external.load")],
            },
        )?;
        assert_eq!(doc.sections[0].regions[0].id, "R_copy");
        assert_eq!(
            doc.sections[0].regions[1].body,
            math("", "R_copy.load + external.load").body
        );
        Ok(())
    }

    #[test]
    fn regression_protection_and_area_inverse() -> Result<(), EditError> {
        let mut doc = document();
        let inverse = apply_op(
            &mut doc,
            EditOp::SetArea {
                section: "s".into(),
                area: Area {
                    protected: true,
                    ..Area::default()
                },
            },
        )?;
        let protected = doc.clone();
        assert!(
            apply_op(
                &mut doc,
                EditOp::SetSource {
                    region: "a".into(),
                    source: "x := 9".into()
                }
            )
            .is_err()
        );
        assert_eq!(doc, protected);
        inverse.replay(&mut doc)?;
        assert!(!doc.sections[0].area.protected);
        Ok(())
    }

    #[test]
    fn edge_protected_ancestor_and_move_destination_are_rejected() {
        let mut doc = document();
        doc.sections[0].children.push(Section {
            id: "child".into(),
            ..Section::default()
        });
        doc.sections[0].area.protected = true;
        let original = doc.clone();
        assert!(
            apply_op(
                &mut doc,
                EditOp::SetArea {
                    section: "child".into(),
                    area: Area::default()
                }
            )
            .is_err()
        );
        assert!(
            apply_op(
                &mut doc,
                EditOp::MoveRegion {
                    region: "a".into(),
                    to_section: "child".into(),
                    after: None
                }
            )
            .is_err()
        );
        assert_eq!(doc, original);
    }

    /// 잠금(W6-3 P2-X6): 보호 구역 안의 영역을 고치는 편집 변종 전부가 거부되고 문서는 그대로다.
    #[test]
    fn edge_protected_section_rejects_every_edit_op() {
        let mut doc = document();
        doc.sections[0].area.protected = true;
        doc.sections.push(Section {
            id: "t".into(),
            regions: vec![math("d", "z := 1")],
            ..Section::default()
        });
        let original = doc.clone();
        let (s, a, d) = (String::from("s"), String::from("a"), String::from("d"));
        let ops = vec![
            EditOp::SetSectionKind { section: s.clone(), kind: SectionKind::Canvas },
            EditOp::WrapSection {
                section: s.clone(),
                first: a.clone(),
                last: "b".into(),
                wrapper: Section { id: "w".into(), ..Section::default() },
            },
            EditOp::UnwrapSection { section: s.clone() },
            EditOp::ReplaceSection { section: s.clone(), replacement: Section { id: s.clone(), ..Section::default() } },
            EditOp::PasteRegions { section: s.clone(), after: Some(a.clone()), regions: vec![math("p", "q := 1")] },
            EditOp::SetSource { region: a.clone(), source: "x := 9".into() },
            EditOp::SetBody { region: a.clone(), body: String::new() },
            EditOp::SetSelector { region: a.clone(), inputs: vec![], selection: String::new(), workbench: None },
            EditOp::SetShowSteps { region: a.clone(), on: true },
            EditOp::SetLayout { region: a.clone(), canvas: None },
            EditOp::SetMetadata { region: a.clone(), tags: vec!["검토".into()], memo: "메모".into() },
            EditOp::SetHideKeywords { region: a.clone(), on: true },
            EditOp::Kind { region: a.clone(), op: KindOp::Table(regions::SetSpec(Default::default())) },
            EditOp::InsertRegion { section: s.clone(), after: None, region: math("n", "n := 1") },
            EditOp::DeleteRegion { region: a.clone() },
            EditOp::MoveRegion { region: a.clone(), to_section: "t".into(), after: None },
            EditOp::MoveRegion { region: d, to_section: s, after: None },
        ];
        for op in ops {
            let shown = format!("{op:?}");
            assert!(apply_op(&mut doc, op).is_err(), "거부돼야 함: {shown}");
            assert_eq!(doc, original, "문서가 바뀜: {shown}");
        }
    }

    /// 정적 영역(W6-3 P2-X6): 구역이 보호가 아니어도 그 영역을 겨냥하는 편집은 모두 거부되고, 그 영역이 든 구역은 통째로 바꿀 수 없다.
    #[test]
    fn edge_frozen_region_rejects_every_edit_op() -> Result<(), EditError> {
        let mut doc = document();
        doc.sections[0].regions.push(Region { id: "f".into(), body: RegionBody::Frozen(Default::default()), ..Region::default() });
        doc.sections.push(Section { id: "t".into(), ..Section::default() });
        let original = doc.clone();
        let f = String::from("f");
        let ops = vec![
            EditOp::SetSource { region: f.clone(), source: "x := 9".into() },
            EditOp::SetBody { region: f.clone(), body: String::new() },
            EditOp::SetSelector { region: f.clone(), inputs: vec![], selection: String::new(), workbench: None },
            EditOp::SetShowSteps { region: f.clone(), on: true },
            EditOp::SetLayout { region: f.clone(), canvas: None },
            EditOp::SetMetadata { region: f.clone(), tags: vec!["검토".into()], memo: "메모".into() },
            EditOp::SetHideKeywords { region: f.clone(), on: true },
            EditOp::Kind { region: f.clone(), op: KindOp::Table(regions::SetSpec(Default::default())) },
            EditOp::DeleteRegion { region: f.clone() },
            EditOp::MoveRegion { region: f.clone(), to_section: "t".into(), after: None },
            EditOp::ReplaceSection { section: "s".into(), replacement: Section { id: "s".into(), ..Section::default() } },
        ];
        for op in ops {
            let shown = format!("{op:?}");
            assert!(apply_op(&mut doc, op).is_err(), "거부돼야 함: {shown}");
            assert_eq!(doc, original, "문서가 바뀜: {shown}");
        }
        // 같은 구역의 다른 영역과 구역 밖 편집은 그대로 된다.
        apply_op(&mut doc, EditOp::SetSource { region: "a".into(), source: "x := 3".into() })?;
        apply_op(&mut doc, EditOp::InsertRegion { section: "s".into(), after: Some("f".into()), region: math("n", "n := 1") })?;
        Ok(())
    }

    /// 결함 6(rv1-w6-x6): 구역 감싸기·풀기는 영역을 다른 구역으로 옮기므로 정적 영역이 끼면 직접 `MoveRegion` 처럼 거부된다.
    #[test]
    fn regression_wrap_and_unwrap_do_not_move_frozen_regions() -> Result<(), EditError> {
        let frozen = |id: &str| Region { id: id.into(), body: RegionBody::Frozen(Default::default()), ..Region::default() };
        let wrapper = || Section { id: "w".into(), ..Section::default() };
        let mut doc = document();
        doc.sections[0].regions.push(frozen("f"));
        doc.sections[0].children.push(Section { id: "c".into(), regions: vec![frozen("g")], ..Section::default() });
        let original = doc.clone();
        let ops = vec![
            EditOp::WrapSection { section: "s".into(), first: "f".into(), last: "f".into(), wrapper: wrapper() },
            EditOp::WrapSection { section: "s".into(), first: "b".into(), last: "f".into(), wrapper: wrapper() },
            EditOp::UnwrapSection { section: "c".into() },
        ];
        for op in ops {
            let shown = format!("{op:?}");
            assert!(apply_op(&mut doc, op).is_err(), "거부돼야 함: {shown}");
            assert_eq!(doc, original, "문서가 바뀜: {shown}");
        }
        // 정적 영역이 없는 문서의 감싸기는 그대로 된다.
        let mut plain = document();
        apply_op(&mut plain, EditOp::WrapSection { section: "s".into(), first: "b".into(), last: "c".into(), wrapper: wrapper() })?;
        Ok(())
    }
}
