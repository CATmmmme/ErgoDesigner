//! 정적 문서 모델. 저장 형식·편집 op는 이 계층에 포함하지 않는다.

use crate::regions;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Document {
    pub id: String,
    pub meta: DocMeta,
    pub sections: Vec<Section>,
    /// 프로젝트 보드 배치 층(파일 판 1.10 `board` 키)의 JSON 원문(정규형, 빈 글 = 보드 없음). 계산에는 쓰지 않는다 — 편집은 `EditOp::SetBoard`.
    pub board: String,
}

/// 용지 방향 `[사용자 2026-11-08]`: 용지는 A4 하나, 방향만 문서마다 고른다. 기본은 세로.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Portrait,
    Landscape,
}

impl Orientation {
    /// 파일·화면 명령에서 쓰는 이름(`meta.page.orientation`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Portrait => "portrait",
            Self::Landscape => "landscape",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "portrait" => Some(Self::Portrait),
            "landscape" => Some(Self::Landscape),
            _ => None,
        }
    }

    /// A4 쪽 크기(mm) `(폭, 높이)`: ISO 216 A4 = 210 × 297 mm, 가로는 맞바꾼 297 × 210 [사용자 2026-11-08].
    pub fn a4_mm(self) -> (f64, f64) {
        match self {
            Self::Portrait => (210.0, 297.0),
            Self::Landscape => (297.0, 210.0),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocMeta {
    pub title: String,
    pub format_version: (u32, u32),
    pub units_system: String,
    /// 용지 방향(`meta.page.orientation`, 파일 판 1.1~). 없으면 세로.
    pub orientation: Orientation,
    /// `meta.page.size` 가 없거나 "A4" 가 아니면 그 JSON 원문(문자열이면 따옴표 포함, 숫자 등도 그대로. 빈 문자열 = 없음·A4).
    /// 이 앱은 A4 만 알아 쪽 크기는 A4 로 다루고, 저장 때 원문을 되쓴다.
    pub page_size: String,
    /// 모르는 크기(`page_size` 가 있음)일 때 파일에 적혀 있던 `orientation` 의 JSON 원문(없으면 빈 문자열). 이 경우 `orientation` 은 세로로 다루고,
    /// 저장 때 사용자가 가로로 바꾸지 않았으면(세로 그대로면) 이 원문을 되쓴다.
    pub page_orientation_raw: String,
    /// `meta.page` 안의 모르는 키(JSON 객체 원문, 빈 문자열 = 없음).
    pub page_extra: String,
    /// 파일 판 1.3 의 meta 키들(JSON 값 원문, 빈 문자열 = 없음). C1 은 저장만 하고 계산에는 쓰지 않는다 — 뜻은 해당 단계가 채운다.
    pub calc_options: String,
    pub currency: String,
    pub styles: String,
    pub header_footer: String,
    /// 배포용 저장 표지(`meta.protected: true`, 파일 판 1.5): 보호 구역의 영역이 정적 영역(`frozen`)으로 바뀐 사본이다. 꺼져 있으면 파일에 쓰지 않는다.
    pub protected: bool,
    /// 파일 계층(pad-file)이 보관하는 모르는 키의 JSON 객체 원문(계산에는 쓰지 않음, 빈 문자열 = 없음).
    /// design-plan 2.2 전방 호환 읽기: 최상위·meta·format_version 객체 각각.
    pub root_extra: String,
    pub extra: String,
    pub version_extra: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Section {
    pub id: String,
    pub name: Option<String>,
    pub kind: SectionKind,
    pub regions: Vec<Region>,
    pub children: Vec<Section>,
    /// 구역 상태(파일 판 1.3 `area`): 접힘·보호·계산 끄기. 모두 꺼져 있으면 파일에 쓰지 않는다.
    pub area: Area,
    /// 모르는 키의 JSON 객체 원문(빈 문자열 = 없음). 이 구역과 함께 이동·삭제된다.
    pub extra: String,
}

/// 구역 상태 `area{collapsed, protected, calc_off}` (파일 판 1.3). C1 은 저장만 한다 — 효과와 편집 op 는 A2 몫.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub collapsed: bool,
    pub protected: bool,
    pub calc_off: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SectionKind {
    #[default]
    Flow,
    Canvas,
    Sequential,
    Solve,
    HiddenIf(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Region {
    pub id: String,
    pub calc_on: bool,
    /// 대입값 보이기(format 1.2, 수식 영역만 뜻이 있다): 결과 앞에 변수 자리에 값을 넣은 줄을 보인다. 계산 값에는 영향이 없다.
    pub show_steps: bool,
    /// 기호 키워드 숨김(파일 판 1.4 `show{keywords:false}`, 수식 영역만 뜻이 있다): 화면·인쇄에서 `->` 의 키워드를 그리지 않는다(편집 중에는 보임). 계산 값에는 영향이 없다.
    pub hide_keywords: bool,
    pub body: RegionBody,
    /// 공통 키 `tags`(파일 판 1.3, 문자열 배열). 비면 쓰지 않는다.
    pub tags: Vec<String>,
    /// 공통 키 `memo`(파일 판 1.3). 비면 쓰지 않는다.
    pub memo: String,
    /// 캔버스 구역 안 배치 `canvas{x,y,w,h}`(파일 판 1.3). 없으면 흐름 배치.
    pub canvas: Option<Canvas>,
    /// 모르는 키의 JSON 객체 원문(빈 문자열 = 없음). `Unknown` 본문은 객체 전체를 가지므로 쓰지 않는다.
    pub extra: String,
}

impl Default for Region {
    fn default() -> Self {
        Region {
            id: String::new(),
            calc_on: true,
            show_steps: false,
            hide_keywords: false,
            body: RegionBody::Text(String::new()),
            tags: Vec::new(),
            memo: String::new(),
            canvas: None,
            extra: String::new(),
        }
    }
}

/// 캔버스 배치 사각형. 단위 mm, 쪽 왼쪽 위가 원점(x 오른쪽·y 아래) `[사용자 2026-11-09]` — 화면 배치 값이라 계산 결과와 무관.
/// 값은 유한하고 폭·높이는 0 이상이어야 한다(`is_valid`, 디코드·`SetLayout` 이 거른다) — 그래서 `Eq` 가 성립한다.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canvas {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Eq for Canvas {}

impl Canvas {
    pub fn is_valid(&self) -> bool {
        [self.x, self.y, self.w, self.h].iter().all(|v| v.is_finite()) && self.w >= 0.0 && self.h >= 0.0
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RegionBody {
    Math { source: String },
    /// ProseMirror JSON 원문(없으면 빈 문자열).
    Text(String),
    /// 셀렉터 영역(design-plan 2.1·5절). 결과 이름은 영역 id 다(`selector.rs`).
    Selector(SelectorSpec),
    /// 표 영역(파일 판 1.3, `regions/table.rs`).
    Table(regions::table::Spec),
    /// 이하 P2 새 종류. 본문은 종류별 알려진 키의 JSON 원문 그대로(`regions/<종류>.rs` 의 `KEYS`), 평가는 unsupported.
    Image(regions::RawSpec),
    Control(regions::RawSpec),
    Include(regions::RawSpec),
    Drawing(regions::RawSpec),
    Mechanism(regions::RawSpec),
    Verify(regions::RawSpec),
    Block(regions::RawSpec),
    /// 이하 P3 새 종류(파일 판 1.4, `regions/<종류>.rs`). P2 종류와 같은 꼴 — 원문 보존, 평가는 unsupported.
    Program(regions::RawSpec),
    Solve(regions::RawSpec),
    Plot(regions::RawSpec),
    Analysis(regions::RawSpec),
    /// 배포용 저장의 정적 영역(파일 판 1.5, `regions/frozen.rs`): 식·입력 대신 원래 종류·sha256·저장 시점 결과·이름별 값만 쥔다. 편집 op 는 모두 거부한다.
    Frozen(regions::RawSpec),
    /// 시트(파일 판 1.6, `regions/sheet.rs`): 칸·이름 범위·열행 크기를 원문 보존. 셀 엔진은 W8-1 — 그때까지 평가는 unsupported.
    Sheet(regions::RawSpec),
    /// 교재 인용(파일 판 1.9, `regions/cite.rs`): 책·장·판 핀, 인용한 글·식·그림, 그때 값, 출처를 문서 안에 복사해 둔 정적 영역. 평가·계산에 들지 않는다.
    Cite(regions::RawSpec),
    /// LM 가이드 계산 요약(파일 판 1.11, `regions/lmcalc.rs`, R0762): 입력·요약·계산서 자료를 문서 안에 복사해 둔 정적 영역. 평가·계산에 들지 않는다.
    LmCalc(regions::RawSpec),
    /// 모르는 영역 종류: 영역 객체 전체의 JSON 원문.
    Unknown(String),
}

/// 셀렉터 영역의 저장 필드(design-plan 2.1 표: tool_id·inputs·options·selection·pins).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectorSpec {
    /// 셀렉터 다리 이름(엔진 init `tools` 키, design-plan 5절).
    pub tool_id: String,
    /// 입력 핀 → 패드 식 글, 파일 순서 그대로. 빈 글은 "미입력"(엔진 기본값)이 아니라 JSON null 로 보낸다.
    pub inputs: Vec<(String, String)>,
    /// `options`·`selection` 의 JSON 값 원문(빈 문자열 = 없음). P1 은 계산에 쓰지 않고 그대로 되쓴다.
    pub options: String,
    pub selection: String,
    pub pins: Option<SelectorPins>,
    /// 설계자가 쓴 표 줄의 스냅숏(파일 판 1.7, R0685). 카드 표에서 어느 줄을 썼는지의 증빙이라 팩이 바뀌어도 '그때 쓴 값'이 남는다.
    /// 계산에는 들지 않는다. 비면 파일에 키를 쓰지 않는다.
    pub used: Vec<UsedRow>,
    /// 선정 이유 글 한 줄(파일 판 1.7, R0685). 영역 공통 `memo` 와 따로 두고 내보내기에서 카드 머리 아래에 나간다. 비면 파일에 키를 쓰지 않는다.
    pub reason: String,
    /// 넓은 작업대 상태(파일 판 1.8, R0716 ②-B) JSON 객체 원문(빈 문자열 = 없음, 없으면 파일에 키를 쓰지 않는다): 조건 칩 `facets`·켠 검토 `checks`·켠 묶음 `groups`·닫을 때 찍은 `snapshot`.
    /// 패드 코어가 읽는 것은 `facets`(`text` 식이 있으면 평가해 `value` 로)와 `checks` 뿐이고 나머지는 원문 그대로 보존한다. 도구에 `workbench` 절이 있을 때만 엔진에 보낸다(`crate::selector`).
    pub workbench: String,
}

/// 표 하나에서 쓴 줄 하나의 스냅숏(`SelectorSpec::used` 한 칸). 칸 값은 글 그대로이며 계산·환산하지 않는다.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UsedRow {
    /// 표 제목(카드 표의 `title`, 없으면 빈 글).
    pub table: String,
    /// 카드 안 표 순번(0부터).
    pub table_index: usize,
    /// 표 안 줄 번호(0부터, 머리 줄 제외).
    pub row: usize,
    /// 그때의 열 이름들.
    pub columns: Vec<String>,
    /// 그 줄의 칸 값들(`columns` 와 같은 순서).
    pub cells: Vec<String>,
}

/// 영역이 마지막으로 계산된 엔진의 지문(design-plan 5절 핀 고정).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SelectorPins {
    pub selector_version: String,
    pub catalog_sha256: String,
    /// `pins` 객체 안의 모르는 키 JSON 객체 원문(빈 문자열 = 없음).
    pub extra: String,
}
