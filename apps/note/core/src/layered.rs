//! 도식 층 배치 엔진 — `web/js/blocks/diagram-layout.js` 의 `layered`(와 `diagram-geom.js` 의 `cleanPts`·`isotonic`) Rust 판(R0625 3단계 넷째 묶음).
//! 옛 JS 와 같은 계산 순서·같은 수식 모양을 그대로 따라 실수까지 비트가 같게 나오게 했다(JS `Math.round`·`Math.min/max` 의 반올림·NaN·±0 규칙은 아래 도우미로 맞춤).
//! 수와 배열만 주고받는다: 입력은 노드 크기·모양 코드·변(노드 번호 짝), 출력은 `Vec<f64>` 하나(아래 `layered` 설명).
//! 외부 배치 크레이트(rust-sugiyama·layout-rs)는 쓰지 않는다 — 배치 결과가 달라지므로 이 코드를 그대로 옮겼다.

const GAP_X: f64 = 40.0; // 같은 층 상자 사이
const GAP_DUMMY: f64 = 16.0; // 긴 화살표가 지나는 자리 사이
const TRACK: f64 = 12.0; // 나란한 선 사이(규칙: 12 이상)

/// 모양 코드(JS 쪽 `SHAPE_CODE` 와 같다)
pub const SHAPE_DIAMOND: u8 = 1;
pub const SHAPE_ROUND: u8 = 2;
pub const SHAPE_STADIUM: u8 = 3;
pub const SHAPE_CIRCLE: u8 = 4;
pub const SHAPE_CHOICE: u8 = 5;

// ---------- JS 수 규칙 ----------

/// `Math.round`: 반은 +무한대 쪽으로, -0 은 -0 으로 돌려준다
fn js_round(x: f64) -> f64 {
    if !x.is_finite() {
        return x;
    }
    let f = x.floor();
    let r = if x - f >= 0.5 { f + 1.0 } else { f };
    if r == 0.0 && x.is_sign_negative() {
        -0.0
    } else {
        r
    }
}

/// `Math.max(a, b)`: NaN 이 하나라도 있으면 NaN, +0 이 -0 보다 크다
fn jmax(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a > b {
        a
    } else if b > a || a.is_sign_negative() {
        b
    } else {
        a
    }
}

/// `Math.min(a, b)`
fn jmin(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a < b {
        a
    } else if b < a {
        b
    } else if a.is_sign_negative() {
        a
    } else {
        b
    }
}

fn r4(v: f64) -> f64 {
    (v / 4.0 - 1e-9).ceil() * 4.0
}

fn g4(v: f64) -> f64 {
    js_round(v / 4.0) * 4.0
}

/// `Array.prototype.sort` 의 비교 함수가 돌려주는 수(NaN 은 0 취급)를 `Ordering` 으로
fn ord(d: f64) -> std::cmp::Ordering {
    if d < 0.0 {
        std::cmp::Ordering::Less
    } else if d > 0.0 {
        std::cmp::Ordering::Greater
    } else {
        std::cmp::Ordering::Equal
    }
}

/// 안정 정렬(같으면 앞 순서 유지, JS `Array.prototype.sort` 와 같은 약속). 표준 `sort_by` 는 호출마다 코드가 새로 찍혀 wasm 이 커져, 비교 함수를 `dyn` 으로 받는 병합 정렬 하나를 돌려 쓴다
fn stable_sort(v: &mut [usize], cmp: &dyn Fn(usize, usize) -> std::cmp::Ordering) {
    let n = v.len();
    let mut buf = v.to_vec();
    let mut width = 1;
    while width < n {
        let mut i = 0;
        while i < n {
            let mid = (i + width).min(n);
            let hi = (i + 2 * width).min(n);
            let (mut a, mut b, mut k) = (i, mid, i);
            while a < mid && b < hi {
                if cmp(v[b], v[a]) == std::cmp::Ordering::Less {
                    buf[k] = v[b];
                    b += 1;
                } else {
                    buf[k] = v[a];
                    a += 1;
                }
                k += 1;
            }
            while a < mid {
                buf[k] = v[a];
                a += 1;
                k += 1;
            }
            while b < hi {
                buf[k] = v[b];
                b += 1;
                k += 1;
            }
            i += 2 * width;
        }
        v.copy_from_slice(&buf);
        width *= 2;
    }
}

// ---------- 옛 diagram-geom.js 의 도우미 ----------

type Pt = [f64; 2];

/// 같은 점·한 줄 위 가운데 점 빼기(옛 `cleanPts`)
fn clean_pts(pts: &[Pt]) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(pts.len());
    for &p in pts {
        if let Some(q) = out.last() {
            if (q[0] - p[0]).abs() < 0.01 && (q[1] - p[1]).abs() < 0.01 {
                continue;
            }
        }
        out.push(p);
    }
    let mut i = out.len() as isize - 2;
    while i > 0 {
        let u = i as usize;
        let (a, b, c) = (out[u - 1], out[u], out[u + 1]);
        let between = |k: usize| (b[k] - a[k]) * (b[k] - c[k]) <= 0.0; // 되돌아오는 꼭짓점은 남긴다
        if ((a[0] - b[0]).abs() < 0.01 && (b[0] - c[0]).abs() < 0.01 && between(1))
            || ((a[1] - b[1]).abs() < 0.01 && (b[1] - c[1]).abs() < 0.01 && between(0))
        {
            out.remove(u);
        }
        i -= 1;
    }
    out
}

/// 단조 회귀(PAV): t 에 가장 가깝게, 앞보다 작지 않게(옛 `isotonic`)
fn isotonic(t: &[f64]) -> Vec<f64> {
    let mut blocks: Vec<(f64, usize)> = Vec::new(); // (합, 개수)
    for &v in t {
        blocks.push((v, 1));
        while blocks.len() > 1 {
            let n = blocks.len();
            let (s1, n1) = blocks[n - 2];
            let (s2, n2) = blocks[n - 1];
            if s1 / n1 as f64 > s2 / n2 as f64 {
                blocks.pop();
                blocks[n - 2] = (s1 + s2, n1 + n2);
            } else {
                break;
            }
        }
    }
    let mut out = Vec::with_capacity(t.len());
    for (s, n) in blocks {
        for _ in 0..n {
            out.push(s / n as f64);
        }
    }
    out
}

/// 모양 가장자리 위 연결점(옛 `edgeDepth`)
fn edge_depth(shape: u8, dx: f64, cs: f64, ms: f64) -> f64 {
    let hc = cs / 2.0;
    let hm = ms / 2.0;
    if shape == SHAPE_DIAMOND || shape == SHAPE_CHOICE {
        return jmax(0.0, hm * (1.0 - dx.abs() / hc));
    }
    if shape == SHAPE_CIRCLE {
        let q = dx / hc;
        return hm * jmax(0.0, 1.0 - q * q).sqrt();
    }
    hm
}

// ---------- 층 배치 ----------

struct Vtx {
    real: bool,
    cs: f64,
    ms: f64,
    shape: u8,
    rank: usize,
    x: f64,
}

struct Edge {
    i: usize,
    a: usize,
    b: usize,
    rev: bool,
    chain: Vec<usize>,
}

#[derive(Clone, Copy)]
struct Port {
    x: f64,
    side: i8,
}

struct Leg {
    x1: f64,
    x2: f64,
    t: usize,
}

/// 층 배치. 입력은 노드마다 크기 `w`·`h`·모양 코드 `shape`, 변마다 노드 번호 `ea`→`eb`(없는 노드는 -1)와 이름표 유무 `label`, 방향 `dir`(0 TB·1 BT·2 LR·3 RL·그 밖은 옛 JS 처럼 가로로 안 보지만 RL 꼴로 뒤집음),
/// 이름표 채널 크기 `label_w`·`label_h`(JS 의 `opt.labelW||0`·`opt.labelH||12` 를 계산한 값).
/// 돌려주는 `Vec<f64>`: `[W, H, N, M, 되돌린 변 수]` + 노드마다 왼쪽 위 `x, y`(N 쌍) + 변마다 `-1`(길 없음) 또는 `점 수, x1, y1, x2, y2…`(M 개) + 되돌린 변 번호들.
#[allow(clippy::too_many_arguments)]
pub fn layered(
    w: &[f64],
    h: &[f64],
    shape: &[u8],
    ea: &[i32],
    eb: &[i32],
    label: &[u8],
    dir: u8,
    label_w: f64,
    label_h: f64,
) -> Result<Vec<f64>, crate::CoreError> {
    let (n, m) = (w.len(), ea.len());
    if h.len() != n || shape.len() != n || eb.len() != m || label.len() != m {
        return Err(crate::CoreError::new(format!(
            "도식 배치 입력의 길이가 서로 달라요(노드 크기 {n}·높이 {}·모양 {}, 변 {m}·끝 {}·이름표 {})",
            h.len(),
            shape.len(),
            eb.len(),
            label.len()
        )));
    }
    if let Some(&bad) = ea.iter().chain(eb).find(|&&x| i64::from(x) >= n as i64) {
        return Err(crate::CoreError::new(format!(
            "도식 배치 입력의 변이 없는 노드({bad}번)를 가리켜요(노드는 {n}개)"
        )));
    }
    Ok(layered_checked(
        w, h, shape, ea, eb, label, dir, label_w, label_h,
    ))
}

#[allow(clippy::too_many_arguments)]
fn layered_checked(
    w: &[f64],
    h: &[f64],
    shape: &[u8],
    ea: &[i32],
    eb: &[i32],
    label: &[u8],
    dir: u8,
    label_w: f64,
    label_h: f64,
) -> Vec<f64> {
    let horiz = dir == 2 || dir == 3;
    let n = w.len();
    let mut v: Vec<Vtx> = (0..n)
        .map(|i| Vtx {
            real: true,
            cs: if horiz { h[i] } else { w[i] },
            ms: if horiz { w[i] } else { h[i] },
            shape: shape[i],
            rank: 0,
            x: 0.0,
        })
        .collect();
    let mut es: Vec<Edge> = Vec::new();
    for i in 0..ea.len() {
        let (a, b) = (ea[i], eb[i]);
        if a >= 0 && b >= 0 && a != b {
            es.push(Edge {
                i,
                a: a as usize,
                b: b as usize,
                rev: false,
                chain: Vec::new(),
            });
        }
    }
    // 1) 되돌이 끊기(깊이 우선, 재귀 없이 같은 순서로)
    let mut outs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (k, e) in es.iter().enumerate() {
        outs[e.a].push(k);
    }
    let mut st = vec![0u8; n];
    let mut stack: Vec<(usize, usize)> = Vec::new();
    for s in 0..n {
        if st[s] != 0 {
            continue;
        }
        st[s] = 1;
        stack.push((s, 0));
        while let Some(top) = stack.last_mut() {
            let u = top.0;
            if top.1 < outs[u].len() {
                let k = outs[u][top.1];
                top.1 += 1;
                let t = es[k].b;
                if st[t] == 1 {
                    es[k].rev = true;
                } else if st[t] == 0 {
                    st[t] = 1;
                    stack.push((t, 0));
                }
            } else {
                st[u] = 2;
                stack.pop();
            }
        }
    }
    for e in es.iter_mut() {
        if e.rev {
            std::mem::swap(&mut e.a, &mut e.b);
        }
    }
    // 2) 층(가장 긴 길), 시작점은 다음 층 바로 위로 당김
    let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut succs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for e in &es {
        preds[e.b].push(e.a);
        succs[e.a].push(e.b);
    }
    let mut indeg: Vec<usize> = preds.iter().map(Vec::len).collect();
    let mut topo: Vec<usize> = Vec::with_capacity(n);
    let mut q: std::collections::VecDeque<usize> = (0..n).filter(|&u| indeg[u] == 0).collect();
    while let Some(u) = q.pop_front() {
        topo.push(u);
        for &t in &succs[u] {
            indeg[t] -= 1;
            if indeg[t] == 0 {
                q.push_back(t);
            }
        }
    }
    for &u in &topo {
        for &t in &succs[u] {
            v[t].rank = v[t].rank.max(v[u].rank + 1);
        }
    }
    for k in (0..topo.len()).rev() {
        let u = topo[k];
        if preds[u].is_empty() && !succs[u].is_empty() {
            v[u].rank = succs[u].iter().map(|&t| v[t].rank).min().unwrap_or(0) - 1;
        }
    }
    // 3) 긴 화살표는 층마다 빈 자리(dummy)
    let mut adj_up: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut adj_dn: Vec<Vec<usize>> = vec![Vec::new(); n];
    for e in es.iter_mut() {
        e.chain = vec![e.a];
        let mut prev = e.a;
        for r in v[e.a].rank + 1..v[e.b].rank {
            let d = v.len();
            v.push(Vtx {
                real: false,
                cs: 0.0,
                ms: 0.0,
                shape: 0,
                rank: r,
                x: 0.0,
            });
            adj_up.push(Vec::new());
            adj_dn.push(Vec::new());
            adj_dn[prev].push(d);
            adj_up[d].push(prev);
            e.chain.push(d);
            prev = d;
        }
        adj_dn[prev].push(e.b);
        adj_up[e.b].push(prev);
        e.chain.push(e.b);
    }
    let nv = v.len();
    let rn = v.iter().map(|t| t.rank).max().unwrap_or(0) + 1; // JS: Math.max(0, ...ranks) + 1
    let mut layers: Vec<Vec<usize>> = vec![Vec::new(); rn];
    for u in 0..n {
        layers[v[u].rank].push(u);
    }
    for d in n..nv {
        layers[v[d].rank].push(d);
    }
    let mut pos_in = vec![0usize; nv];
    let reindex = |layers: &Vec<Vec<usize>>, pos_in: &mut Vec<usize>| {
        for l in layers {
            for (i, &t) in l.iter().enumerate() {
                pos_in[t] = i;
            }
        }
    };
    reindex(&layers, &mut pos_in);
    // 4) 겹침 줄이기: 무게중심 왕복
    let crossings = |layers: &Vec<Vec<usize>>, pos_in: &Vec<usize>| -> u64 {
        let mut c = 0u64;
        for layer in layers.iter().take(rn.saturating_sub(1)) {
            let mut segs: Vec<(usize, usize)> = Vec::new();
            for &u in layer {
                for &t in &adj_dn[u] {
                    segs.push((pos_in[u], pos_in[t]));
                }
            }
            for i in 0..segs.len() {
                for j in i + 1..segs.len() {
                    let (a, b) = (segs[i], segs[j]);
                    if (a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1) {
                        c += 1;
                    }
                }
            }
        }
        c
    };
    let mut best = layers.clone();
    let mut best_c = crossings(&layers, &pos_in);
    let mut bc = vec![0.0f64; nv];
    let mut it = 0;
    while it < 12 && best_c > 0 {
        let down = it % 2 == 0;
        let order: Vec<usize> = if down {
            (1..rn).collect()
        } else {
            (0..rn.saturating_sub(1)).rev().collect()
        };
        for r in order {
            let nb = if down { &adj_up } else { &adj_dn };
            for &t in &layers[r] {
                let ns = &nb[t];
                bc[t] = if ns.is_empty() {
                    pos_in[t] as f64
                } else {
                    let mut s = 0.0;
                    for &w2 in ns {
                        s += pos_in[w2] as f64;
                    }
                    s / ns.len() as f64
                };
            }
            let pi = &pos_in;
            let bcr = &bc;
            stable_sort(&mut layers[r], &|a, b| {
                let d = bcr[a] - bcr[b];
                if d != 0.0 && !d.is_nan() {
                    ord(d)
                } else {
                    pi[a].cmp(&pi[b])
                }
            });
            for (i, &t) in layers[r].iter().enumerate() {
                pos_in[t] = i;
            }
        }
        let c = crossings(&layers, &pos_in);
        if c < best_c {
            best_c = c;
            best = layers.clone();
        }
        it += 1;
    }
    layers = best;
    reindex(&layers, &mut pos_in);
    // 5) 가로(교차축) 자리: 이웃 평균 + 최소 간격(단조 회귀)
    let sep = |v: &Vec<Vtx>, a: usize, b: usize| {
        (v[a].cs + v[b].cs) / 2.0
            + if v[a].real && v[b].real {
                GAP_X
            } else {
                GAP_DUMMY
            }
    };
    for l in &layers {
        let mut x = 0.0;
        for (i, &t) in l.iter().enumerate() {
            if i > 0 {
                x += sep(&v, l[i - 1], t);
            }
            v[t].x = x;
        }
    }
    // mode 0: 위 이웃, 1: 아래 이웃, 2: 위 다음 아래
    let place = |v: &mut Vec<Vtx>, l: &Vec<usize>, mode: u8| {
        if l.is_empty() {
            return;
        }
        let mut off = vec![0.0f64];
        for i in 1..l.len() {
            let o = off[i - 1] + sep(v, l[i - 1], l[i]);
            off.push(o);
        }
        let mut t: Vec<f64> = Vec::with_capacity(l.len());
        for &u in l {
            let mut s = 0.0;
            let mut cnt = 0usize;
            if mode == 0 || mode == 2 {
                for &w2 in &adj_up[u] {
                    s += v[w2].x;
                    cnt += 1;
                }
            }
            if mode == 1 || mode == 2 {
                for &w2 in &adj_dn[u] {
                    s += v[w2].x;
                    cnt += 1;
                }
            }
            t.push(if cnt > 0 { s / cnt as f64 } else { v[u].x });
        }
        let shifted: Vec<f64> = t.iter().enumerate().map(|(i, &x)| x - off[i]).collect();
        let z = isotonic(&shifted);
        for (i, &u) in l.iter().enumerate() {
            v[u].x = z[i] + off[i];
        }
    };
    for it in 0..10 {
        if it % 3 == 0 {
            for l in layers.iter().skip(1) {
                place(&mut v, l, 0);
            }
        } else if it % 3 == 1 {
            for r in (0..rn.saturating_sub(1)).rev() {
                place(&mut v, &layers[r], 1);
            }
        } else {
            for l in &layers {
                place(&mut v, l, 2);
            }
        }
    }
    let mut min_x = f64::INFINITY;
    for t in &v {
        min_x = jmin(min_x, t.x - t.cs / 2.0);
    }
    for t in v.iter_mut() {
        t.x = if t.real {
            g4(t.x - min_x - t.cs / 2.0) + t.cs / 2.0
        } else {
            g4(t.x - min_x)
        };
    }
    let mut cross_max = f64::NEG_INFINITY;
    for t in &v {
        cross_max = jmax(cross_max, t.x + t.cs / 2.0);
    }
    // 6) 연결점
    let m = es.len();
    let mut ports_out: Vec<Option<Port>> = vec![None; m];
    let mut ports_in: Vec<Option<Port>> = vec![None; m];
    let next_x = |v: &Vec<Vtx>, e: &Edge| v[e.chain[1]].x;
    let prev_x = |v: &Vec<Vtx>, e: &Edge| v[e.chain[e.chain.len() - 2]].x;
    let mut out_of: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut in_of: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (k, e) in es.iter().enumerate() {
        out_of[e.a].push(k);
        in_of[e.b].push(k);
    }
    for u in 0..n {
        let (ux, ucs, ushape, urank) = (v[u].x, v[u].cs, v[u].shape, v[u].rank);
        let mut out_e = out_of[u].clone();
        stable_sort(&mut out_e, &|p, q2| {
            ord(next_x(&v, &es[p]) - next_x(&v, &es[q2])).then(p.cmp(&q2))
        });
        let mut fan = out_e.clone();
        if ushape == SHAPE_DIAMOND && out_e.len() > 1 {
            let same_rank: Vec<usize> = layers[urank]
                .iter()
                .copied()
                .filter(|&w2| w2 != u && v[w2].real)
                .collect();
            let clear = |x1: f64, x2: f64| {
                same_rank.iter().all(|&w2| {
                    v[w2].x + v[w2].cs / 2.0 < jmin(x1, x2) - 4.0
                        || v[w2].x - v[w2].cs / 2.0 > jmax(x1, x2) + 4.0
                })
            };
            let l0 = out_e[0];
            let r0 = out_e[out_e.len() - 1];
            let mut side: Vec<usize> = Vec::new();
            if next_x(&v, &es[l0]) < ux - ucs / 2.0 - 8.0
                && clear(ux - ucs / 2.0, next_x(&v, &es[l0]))
            {
                ports_out[l0] = Some(Port {
                    x: ux - ucs / 2.0,
                    side: -1,
                });
                side.push(l0);
            }
            if r0 != l0
                && next_x(&v, &es[r0]) > ux + ucs / 2.0 + 8.0
                && clear(ux + ucs / 2.0, next_x(&v, &es[r0]))
            {
                ports_out[r0] = Some(Port {
                    x: ux + ucs / 2.0,
                    side: 1,
                });
                side.push(r0);
            }
            fan = out_e
                .iter()
                .copied()
                .filter(|k| !side.contains(k))
                .collect();
        }
        let span = if (ushape == SHAPE_ROUND || ushape == SHAPE_STADIUM) && fan.len() > 1 {
            ucs - 40.0
        } else {
            ucs
        };
        for (j, &k) in fan.iter().enumerate() {
            ports_out[k] = Some(Port {
                x: ux - span / 2.0 + (span * (j + 1) as f64) / (fan.len() + 1) as f64,
                side: 0,
            });
        }
    }
    let src_port_x = |v: &Vec<Vtx>, es: &Vec<Edge>, ports_out: &Vec<Option<Port>>, k: usize| {
        if es[k].chain.len() > 2 {
            v[es[k].chain[1]].x
        } else {
            ports_out[k].map_or(f64::NAN, |p| p.x)
        }
    };
    for u in 0..n {
        let (ux, ucs, ushape) = (v[u].x, v[u].cs, v[u].shape);
        let mut in_e = in_of[u].clone();
        let key = |k: usize| {
            if es[k].chain.len() > 2 {
                prev_x(&v, &es[k])
            } else {
                src_port_x(&v, &es, &ports_out, k)
            }
        };
        stable_sort(&mut in_e, &|p, q2| ord(key(p) - key(q2)).then(p.cmp(&q2)));
        let span = if (ushape == SHAPE_ROUND || ushape == SHAPE_STADIUM) && in_e.len() > 1 {
            ucs - 40.0
        } else {
            ucs
        };
        for (j, &k) in in_e.iter().enumerate() {
            ports_in[k] = Some(Port {
                x: ux - span / 2.0 + (span * (j + 1) as f64) / (in_e.len() + 1) as f64,
                side: 0,
            });
        }
    }
    // 곧게 갈 수 있으면 곧게
    for k in 0..m {
        if es[k].chain.len() != 2 {
            continue;
        }
        let po = ports_out[k].unwrap();
        if po.side != 0 {
            continue;
        }
        let (ia, ib) = (es[k].a, es[k].b);
        if out_of[ia].len() == 1 && in_of[ib].len() == 1 {
            let (a, b) = (&v[ia], &v[ib]);
            let lo = jmax(a.x - a.cs / 2.0 + 8.0, b.x - b.cs / 2.0 + 8.0);
            let hi = jmin(a.x + a.cs / 2.0 - 8.0, b.x + b.cs / 2.0 - 8.0);
            if lo <= hi && a.shape != SHAPE_DIAMOND && b.shape != SHAPE_DIAMOND {
                let x = jmin(hi, jmax(lo, (a.x + b.x) / 2.0));
                ports_out[k].as_mut().unwrap().x = x;
                ports_in[k].as_mut().unwrap().x = x;
            }
        }
    }
    // 7) 층 띠·채널
    let mm: Vec<f64> = (0..rn)
        .map(|r| layers[r].iter().fold(8.0, |acc, &t| jmax(acc, v[t].ms)))
        .collect();
    let mut segs_in: Vec<Vec<usize>> = vec![Vec::new(); rn];
    let mut legs: Vec<Leg> = Vec::new();
    let mut leg_of: Vec<Vec<Option<usize>>> = Vec::with_capacity(m);
    for (k, e) in es.iter().enumerate() {
        let mut row: Vec<Option<usize>> = vec![None; e.chain.len().saturating_sub(1)];
        let po = ports_out[k].unwrap();
        let pi = ports_in[k].unwrap();
        for j in 0..e.chain.len() - 1 {
            let (a, b) = (e.chain[j], e.chain[j + 1]);
            let x1 = if j == 0 {
                if po.side != 0 {
                    None
                } else {
                    Some(po.x)
                }
            } else {
                Some(v[a].x)
            };
            let x2 = if j == e.chain.len() - 2 { pi.x } else { v[b].x };
            let Some(x1) = x1 else { continue }; // 옆 꼭짓점에서 나가는 선은 층 안에서 꺾는다
            if (x1 - x2).abs() < 0.5 {
                continue;
            }
            legs.push(Leg { x1, x2, t: 0 });
            let li = legs.len() - 1;
            row[j] = Some(li);
            segs_in[v[a].rank].push(li);
        }
        leg_of.push(row);
    }
    let mut tracks = vec![0usize; rn];
    for r in 0..rn {
        let mut l = segs_in[r].clone();
        stable_sort(&mut l, &|a, b| {
            ord(jmin(legs[a].x1, legs[a].x2) - jmin(legs[b].x1, legs[b].x2))
        });
        let mut ends: Vec<f64> = Vec::new();
        for &g in &l {
            let lo = jmin(legs[g].x1, legs[g].x2);
            let hi = jmax(legs[g].x1, legs[g].x2);
            let t = match ends.iter().position(|&e| e < lo - TRACK) {
                Some(t) => {
                    ends[t] = hi;
                    t
                }
                None => {
                    ends.push(hi);
                    ends.len() - 1
                }
            };
            legs[g].t = t;
        }
        tracks[r] = ends.len();
    }
    let mut has_lab = vec![false; rn];
    for e in &es {
        if label[e.i] != 0 {
            for j in 0..e.chain.len() - 1 {
                has_lab[v[e.chain[j]].rank] = true;
            }
        }
    }
    let lab_main = if horiz {
        label_w + 32.0
    } else {
        label_h + 40.0
    };
    let gap_of = |r: usize| {
        r4(jmax(
            jmax(
                48.0,
                if has_lab[r] {
                    lab_main + jmax(0.0, tracks[r] as f64 - 1.0) * TRACK
                } else {
                    0.0
                },
            ),
            32.0 + tracks[r] as f64 * TRACK,
        ))
    };
    let mut yy = vec![0.0f64];
    for r in 1..rn {
        let y = yy[r - 1] + mm[r - 1] + gap_of(r - 1);
        yy.push(y);
    }
    let main_max = yy[rn - 1] + mm[rn - 1];
    let track_y = |r: usize, t: usize| {
        let top = yy[r] + mm[r];
        let g = gap_of(r);
        g4(top + g / 2.0 - ((tracks[r] as f64 - 1.0) * TRACK) / 2.0 + t as f64 * TRACK)
    };
    // 8) 길(논리 좌표)
    let center = |v: &Vec<Vtx>, t: usize| yy[v[t].rank] + mm[v[t].rank] / 2.0;
    let mut paths: Vec<Option<Vec<Pt>>> = vec![None; ea.len()];
    for (k, e) in es.iter().enumerate() {
        let (a, b) = (&v[e.a], &v[e.b]);
        let po = ports_out[k].unwrap();
        let pi = ports_in[k].unwrap();
        let mut pts: Vec<Pt> = Vec::new();
        let ca = center(&v, e.a);
        let cb = center(&v, e.b);
        if po.side != 0 {
            pts.push([po.x, ca]);
            let nx = if e.chain.len() > 2 {
                v[e.chain[1]].x
            } else {
                pi.x
            };
            pts.push([nx, ca]);
        } else {
            pts.push([po.x, ca + edge_depth(a.shape, po.x - a.x, a.cs, a.ms)]);
        }
        for j in 0..e.chain.len() - 1 {
            let (ca2, cb2) = (e.chain[j], e.chain[j + 1]);
            let bx = if j == e.chain.len() - 2 {
                pi.x
            } else {
                v[cb2].x
            };
            if j > 0 {
                pts.push([v[ca2].x, yy[v[ca2].rank] + mm[v[ca2].rank]]);
            }
            if let Some(li) = leg_of[k][j] {
                let ty = track_y(v[ca2].rank, legs[li].t);
                let lastx = pts[pts.len() - 1][0];
                pts.push([lastx, ty]);
                pts.push([bx, ty]);
            }
            if j + 2 < e.chain.len() {
                pts.push([bx, yy[v[cb2].rank]]);
            }
        }
        pts.push([pi.x, cb - edge_depth(b.shape, pi.x - b.x, b.cs, b.ms)]);
        let mut clean = clean_pts(&pts);
        if e.rev {
            clean.reverse();
        }
        paths[e.i] = Some(clean);
    }
    // 9) 논리 → 실제 좌표
    let tf = |x: f64, y: f64| -> Pt {
        match dir {
            0 => [x, y],
            1 => [x, main_max - y],
            2 => [y, x],
            _ => [main_max - y, x], // 3(RL) 와 모르는 방향(옛 JS 도 마지막 갈래가 RL 모양)
        }
    };
    let ww_out = if horiz { main_max } else { cross_max };
    let hh_out = if horiz { cross_max } else { main_max };
    let mut out: Vec<f64> = Vec::with_capacity(5 + 2 * n + ea.len() + 8 * m);
    let nrev = es.iter().filter(|e| e.rev).count();
    out.extend_from_slice(&[ww_out, hh_out, n as f64, ea.len() as f64, nrev as f64]);
    for u in 0..n {
        let [cx, cy] = tf(v[u].x, center(&v, u));
        out.push(cx - w[u] / 2.0);
        out.push(cy - h[u] / 2.0);
    }
    for p in &paths {
        match p {
            None => out.push(-1.0),
            Some(pts) => {
                out.push(pts.len() as f64);
                for &[x, y] in pts {
                    let [tx, ty] = tf(x, y);
                    out.push(tx);
                    out.push(ty);
                }
            }
        }
    }
    for e in &es {
        if e.rev {
            out.push(e.i as f64);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_round_follows_math_round() {
        assert_eq!(js_round(2.5), 3.0);
        assert_eq!(js_round(-2.5), -2.0);
        assert_eq!(js_round(0.499_999_999_999_999_94), 0.0);
        assert!(js_round(-0.5).is_sign_negative() && js_round(-0.5) == 0.0);
        assert!(js_round(f64::NAN).is_nan());
        assert!(!jmax(-0.0, 0.0).is_sign_negative());
        assert!(jmin(0.0, -0.0).is_sign_negative());
        assert!(jmax(1.0, f64::NAN).is_nan());
    }

    #[test]
    fn isotonic_pools_violators() {
        assert_eq!(isotonic(&[3.0, 1.0, 2.0]), vec![2.0, 2.0, 2.0]);
        assert_eq!(isotonic(&[1.0, 2.0, 3.0]), vec![1.0, 2.0, 3.0]);
        assert!(isotonic(&[]).is_empty());
    }

    #[test]
    fn stable_sort_keeps_ties_in_order() {
        let mut v: Vec<usize> = (0..10).collect();
        stable_sort(&mut v, &|a, b| (a % 3).cmp(&(b % 3)));
        assert_eq!(v, vec![0, 3, 6, 9, 1, 4, 7, 2, 5, 8]);
    }

    #[test]
    fn two_boxes_chain_top_to_bottom() {
        let o = layered(
            &[120.0, 120.0],
            &[48.0, 48.0],
            &[0, 0],
            &[0],
            &[1],
            &[0],
            0,
            0.0,
            12.0,
        )
        .unwrap();
        assert_eq!((o[2], o[3], o[4]), (2.0, 1.0, 0.0)); // 노드 2·변 1·되돌린 변 0
        let (y0, y1) = (o[6], o[8]);
        assert!(y1 > y0, "둘째 상자는 첫째 아래: {y0} {y1}");
        assert_eq!(o[9], 2.0); // 길은 두 점(곧은 선)
    }

    #[test]
    fn cycle_is_broken_and_self_loop_has_no_path() {
        let o = layered(
            &[100.0; 3],
            &[40.0; 3],
            &[0; 3],
            &[0, 1, 2, 2],
            &[1, 2, 0, 2],
            &[0; 4],
            0,
            0.0,
            12.0,
        )
        .unwrap();
        assert_eq!(o[4], 1.0); // 되돌린 변 하나
        assert_eq!(*o.last().unwrap(), 2.0); // 그 변 번호
        let after_pos = 5 + 6;
        assert!(o[after_pos..].contains(&-1.0)); // 자기 고리는 길이 없다
    }

    #[test]
    fn empty_graph_matches_js_infinities() {
        let o = layered(&[], &[], &[], &[], &[], &[], 0, 0.0, 12.0).unwrap();
        assert_eq!(o[0], f64::NEG_INFINITY); // JS: Math.max(...[]) 로 -Infinity
        assert_eq!(o[1], 8.0);
    }

    #[test]
    fn mismatched_lengths_and_bad_edge_ids_are_errors_not_panics() {
        let ok = |w: &[f64], h: &[f64], s: &[u8], a: &[i32], b: &[i32], l: &[u8]| {
            layered(w, h, s, a, b, l, 0, 0.0, 12.0)
        };
        let (w2, h2, s2) = (&[100.0, 100.0][..], &[40.0, 40.0][..], &[0u8, 0][..]);
        assert!(ok(w2, h2, s2, &[0], &[1], &[0]).is_ok());
        assert!(ok(w2, &[40.0], s2, &[0], &[1], &[0]).is_err()); // 높이가 짧음
        assert!(ok(w2, h2, &[0], &[0], &[1], &[0]).is_err()); // 모양이 짧음
        assert!(ok(w2, h2, s2, &[0], &[], &[0]).is_err()); // 변 끝이 짧음
        assert!(ok(w2, h2, s2, &[0], &[1], &[]).is_err()); // 이름표가 짧음
        assert!(ok(w2, h2, s2, &[0], &[1], &[0, 0]).is_err()); // 이름표가 김
        assert!(ok(w2, h2, s2, &[5], &[0], &[0]).is_err()); // 시작 번호가 노드 수 이상
        assert!(ok(w2, h2, s2, &[0], &[2], &[0]).is_err()); // 끝 번호가 노드 수 이상
        assert!(ok(w2, h2, s2, &[-1, -7], &[1, 0], &[0, 0]).is_ok()); // 음수는 없는 노드(건너뜀)
        assert!(ok(w2, h2, s2, &[2], &[-1], &[0]).is_err()); // 반대쪽이 -1 이어도 번호가 넘치면 오류
    }
}
