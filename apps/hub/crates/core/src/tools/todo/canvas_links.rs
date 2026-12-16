//! 사각형 연결 점·직선 히트 판정. 메모판과 화면 스케치 공용 — 원본 core/canvas_links.py(18줄).

pub type Rect = (f64, f64, f64, f64);
pub type Pt = (f64, f64);

/// 원본 `ports` — 카드 `(x, y, w, h)` 의 왼·위·오른·아래 변 중앙(원본 순서)
pub fn ports(g: Rect) -> [Pt; 4] {
    let (x, y, w, h) = g;
    [(x, y + h / 2.0), (x + w / 2.0, y), (x + w, y + h / 2.0), (x + w / 2.0, y + h)]
}

fn dist(a: Pt, b: Pt) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// 원본 `endpoints` — 두 카드를 잇는 가장 가까운 연결 지점 쌍(같으면 먼저 나온 쌍)
pub fn endpoints(a: Rect, b: Rect) -> (Pt, Pt) {
    let (pa, pb) = (ports(a), ports(b));
    let mut best = (pa[0], pb[0]);
    let mut d = f64::INFINITY;
    for p in pa {
        for q in pb {
            let dd = dist(p, q);
            if dd < d {
                d = dd;
                best = (p, q);
            }
        }
    }
    best
}

/// 원본 `distance` — 점 `pos` 에서 선분 `a`~`b` 까지의 거리
pub fn distance(pos: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length = dx * dx + dy * dy;
    let t = if length != 0.0 { (((pos.0 - a.0) * dx + (pos.1 - a.1) * dy) / length).clamp(0.0, 1.0) } else { 0.0 };
    dist(pos, (a.0 + t * dx, a.1 + t * dy))
}
