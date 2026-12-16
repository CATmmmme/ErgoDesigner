//! 창을 모니터 작업 영역 안에(원본 core/screen.py, 1.6.0) — 화면 없는 계산. 모니터 목록은 인자로 받는다(운영체제에서 읽는 일은 `src-tauri/src/float.rs`) —
//! 리눅스에서는 가짜 목록(`Monitors`)으로 시험한다. 좌표는 물리 px.

/// (왼, 위, 오른, 아래)
pub type Rect = (i64, i64, i64, i64);

pub const MARGIN: i64 = 8; // 작업 영역 가장자리 여유(px) — 원본 MARGIN
/// 시험: "왼,위,오른,아래" — 진짜 모니터 대신 이 작업 영역(원본 ENV_WORK)
pub const ENV_WORK: &str = "ERGOHUB_SMOKE_WORKAREA";

#[derive(Debug, Clone, PartialEq)]
pub struct Fitted {
    pub x: Option<i64>,
    pub y: Option<i64>,
    pub w: i64,
    pub h: i64,
    pub min_w: i64,
    pub min_h: i64,
    pub moved: bool,
    pub shrunk: bool,
    /// `place_window` 가 쓴 작업 영역
    pub work: Option<Rect>,
}

/// 작업 영역 `work` 안에 맞춘 창. `pos` = 기억한 (x, y) 또는 None(가운데). `work` 가 없으면 크기·자리를 그대로 — 원본 `fit_window`
pub fn fit_window(want_w: i64, want_h: i64, min_w: i64, min_h: i64, work: Option<Rect>, pos: Option<(i64, i64)>, margin: i64) -> Fitted {
    let (want_w, want_h, min_w, min_h) = (want_w.max(1), want_h.max(1), min_w.max(1), min_h.max(1));
    let Some((left, top, right, bottom)) = work else {
        return Fitted { x: pos.map(|p| p.0), y: pos.map(|p| p.1), w: want_w, h: want_h, min_w, min_h, moved: false, shrunk: false, work: None };
    };
    let aw = (right - left - 2 * margin).max(1);
    let ah = (bottom - top - 2 * margin).max(1);
    let (mw, mh) = (min_w.min(aw), min_h.min(ah));
    let w = mw.max(want_w.min(aw));
    let h = mh.max(want_h.min(ah));
    let shrunk = (w, h) != (want_w, want_h);
    let (x, y, moved) = match pos {
        None => (left + (right - left - w).div_euclid(2), top + (bottom - top - h).div_euclid(2), false),
        Some((px, py)) => {
            let x = px.max(left + margin).min(right - margin - w);
            let y = py.max(top + margin).min(bottom - margin - h);
            let (x, y) = (x.max(left), y.max(top));
            (x, y, (x, y) != (px, py))
        }
    };
    Fitted { x: Some(x), y: Some(y), w, h, min_w: mw, min_h: mh, moved, shrunk, work: Some((left, top, right, bottom)) }
}

/// 창 (x, y, w, h)의 제목 줄 부근이 작업 영역들 중 하나에 들어 있나(모니터를 뺐으면 거짓) — 원본 `inside`
pub fn inside(pos: Option<(i64, i64)>, size: (i64, i64), rects: &[Rect]) -> bool {
    let Some((x, y)) = pos else { return false };
    let w = size.0;
    rects.iter().any(|&(l, t, r, b)| x + w > l + 40 && x < r - 40 && y >= t - 10 && y < b - 30)
}

/// 모니터 목록(가짜로 만들 수 있다) + 마우스 자리
#[derive(Debug, Clone, Default)]
pub struct Monitors {
    pub areas: Vec<Rect>,
    pub cursor: Option<(i64, i64)>,
}

impl Monitors {
    /// `ERGOHUB_SMOKE_WORKAREA` 꼴 글("왼,위,오른,아래") → 모니터 하나. 틀리면 None — 원본 `_env_work`
    pub fn from_env_text(raw: &str) -> Option<Monitors> {
        let v: Vec<i64> = raw.trim().split(',').map(|x| x.trim().parse()).collect::<Result<_, _>>().ok()?;
        (v.len() == 4 && v[2] > v[0] && v[3] > v[1]).then(|| Monitors { areas: vec![(v[0], v[1], v[2], v[3])], cursor: None })
    }

    /// `point`(없으면 마우스)가 든 모니터의 작업 영역 — 어디에도 없으면 가장 가까운 모니터(`MONITOR_DEFAULTTONEAREST`). 목록이 비면 None — 원본 `monitor_work_area`
    pub fn work_area(&self, point: Option<(i64, i64)>) -> Option<Rect> {
        let (px, py) = point.or(self.cursor).unwrap_or((0, 0));
        let dist = |&(l, t, r, b): &Rect| {
            let dx = if px < l { l - px } else if px >= r { px - r + 1 } else { 0 };
            let dy = if py < t { t - py } else if py >= b { py - b + 1 } else { 0 };
            dx * dx + dy * dy
        };
        self.areas.iter().min_by_key(|r| dist(r)).copied()
    }
}

/// 시작 때 창 자리·크기 — 기억한 자리가 보이는 모니터 안이면 그 모니터, 아니면 마우스가 있는 모니터에 맞춘다. 기억한 자리가 모니터 밖이면 버리고 가운데 — 원본 `place_window`
pub fn place_window(m: &Monitors, want_w: i64, want_h: i64, min_w: i64, min_h: i64, saved_pos: Option<(i64, i64)>) -> Fitted {
    let (pos, work) = match saved_pos {
        Some(p) if inside(Some(p), (want_w, want_h), &m.areas) => (Some(p), m.work_area(Some((p.0 + 40, p.1 + 10)))),
        _ => (None, m.work_area(None)),
    };
    let mut out = fit_window(want_w, want_h, min_w, min_h, work, pos, MARGIN);
    out.work = work;
    out
}
