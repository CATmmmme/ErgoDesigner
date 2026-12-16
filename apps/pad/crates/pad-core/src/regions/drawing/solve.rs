//! 도면 구속 풀이 연결 (W5-4 P3-W2). 도형 JSON ↔ pad-num 풀이기.
//!
//! 구속 JSON(`constraints` 배열의 항목, 모르는 종류는 보존만 하고 진단 `issues` 에 올림):
//! `{"id", "kind": coincident|fix|horizontal|vertical|parallel|perpendicular|equal|distance|radius, "of": [참조…], "at"?, "value"?}`.
//! 참조는 선·원·호·치수의 도형 id(`"S1"`, 선 전체) 또는 점/숫자 슬롯(`"S1.p2"`, `"S3.c"`, `"S3.r"`).
//! 구동 치수는 `driving` 식이 있는 `dim` 도형이고 값은 호출자가 패드 평가기로 구해 넘긴다(식을 여기서 풀지 않는다).
//! 참조 치수(`driving` 없음)는 측정값만 낸다. `exports` 는 `{이름: 치수 id}`(길이) 또는 `{이름: {"measure": length|area|angle, "of": [도형 id…]}}`:
//! length 는 선·치수의 길이·원의 둘레·호의 길이, area 는 원·호(부채꼴)의 넓이, angle 은 두 선(치수)이 이루는 각 0~180° 또는 호의 중심각.
//! 풀이에 쓰는 값은 선 p1·p2, 원·호 c·r, 치수 p1·p2 뿐이다(호의 start·sweep 와 치수 at 는 풀이 밖).
use super::Spec;
use pad_num::Cancel;
use pad_num::constraint::{Con, Diagnosis, Problem, Session, free_directions, is_determined};
use serde_json::{Value as Json, json};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct Export {
    pub name: String,
    /// 잰 도형 id(치수 id 이거나 `+` 로 이은 도형 id).
    pub dim: String,
    /// 값의 종류: length(mm)·area(mm²)·angle(deg). 값은 도면 좌표 단위 그대로(drawing.rs `UNIT`).
    pub measure: &'static str,
    /// 구동 치수이면 참, 참조(측정) 치수이면 거짓.
    pub driving: bool,
    pub value: f64,
    /// 자유도가 남아 측정값이 구속만으로 정해지지 않음(부족 구속의 partial).
    pub partial: bool,
    /// 이번 풀이가 실패해 마지막 해에서 잰 값.
    pub stale: bool,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub diagnosis: Diagnosis,
    /// 과잉·충돌에 얽힌 구속 id.
    pub involved: Vec<String>,
    pub dof: usize,
    pub exports: Vec<Export>,
    /// 읽지 못해 건너뛴 구속·내보내기 사유.
    pub issues: Vec<String>,
}

impl Report {
    /// 화면(web/drawing/constraints.js `diagnosisText`)이 읽는 모양. 상태는 solved·under·redundant·conflict·no_convergence.
    pub fn to_json(&self) -> Json {
        let status = match self.diagnosis {
            Diagnosis::Solved => "solved",
            Diagnosis::Under => "under",
            Diagnosis::Redundant(_) => "redundant",
            Diagnosis::Conflict(_) => "conflict",
            Diagnosis::NoConvergence => "no_convergence",
        };
        let exports: Vec<Json> = self
            .exports
            .iter()
            .map(|e| json!({"name": e.name, "dim": e.dim, "measure": e.measure, "driving": e.driving, "value": e.value, "partial": e.partial, "stale": e.stale}))
            .collect();
        json!({"status": status, "dof": self.dof, "involved": self.involved, "exports": exports, "issues": self.issues})
    }
}

struct Slot {
    shape: usize,
    field: &'static str,
    var: usize,
    point: bool,
}

/// 내보낼 측정값 하나: 좌표 벡터 `x` 에서 값을 읽는다. 첨자는 `Sketch::point`·`radius_slot` 의 변수 위치.
#[derive(Clone, Copy)]
enum Meas {
    Len(usize, usize),
    Circumference(usize),
    ArcLength(usize, f64),
    CircleArea(usize),
    SectorArea(usize, f64),
    /// 선 둘의 방향 벡터(a→b, c→d) 사이 각.
    Angle([usize; 4]),
    Sweep(f64),
}

impl Meas {
    fn kind(self) -> &'static str {
        match self {
            Meas::Len(..) | Meas::Circumference(_) | Meas::ArcLength(..) => "length",
            Meas::CircleArea(_) | Meas::SectorArea(..) => "area",
            Meas::Angle(_) | Meas::Sweep(_) => "angle",
        }
    }

    fn at(self, x: &[f64]) -> f64 {
        let v = |a: usize, b: usize| [x[b] - x[a], x[b + 1] - x[a + 1]];
        match self {
            Meas::Len(a, b) => v(a, b)[0].hypot(v(a, b)[1]),
            Meas::Circumference(r) => std::f64::consts::TAU * x[r],
            Meas::ArcLength(r, sweep) => x[r] * sweep.abs().min(360.0).to_radians(),
            Meas::CircleArea(r) => std::f64::consts::PI * x[r] * x[r],
            Meas::SectorArea(r, sweep) => 0.5 * x[r] * x[r] * sweep.abs().min(360.0).to_radians(),
            Meas::Angle([a, b, c, d]) => {
                let (u, w) = (v(a, b), v(c, d));
                (u[0] * w[1] - u[1] * w[0]).abs().atan2(u[0] * w[0] + u[1] * w[1]).to_degrees()
            }
            Meas::Sweep(sweep) => sweep.abs().min(360.0),
        }
    }

    /// 각은 두 선이 평행·반대 방향일 때 절댓값 꼭짓점이라 중앙 차분 기울기가 0 으로 나온다. 자유 방향으로 양쪽 모두 같은 쪽으로 변하면(짝 변화) 구속만으로는 정해지지 않은 값이다.
    /// 걸음은 짧은 선 길이의 1e-6 배, 기준은 1e-7 도 — 매끈한 곳의 2차 변화(1e-10 도 아래)와 꼭짓점의 1차 변화(1e-5 도 위)를 가른다.
    fn bends(self, x: &[f64], free: &[Vec<f64>]) -> bool {
        let Meas::Angle([a, b, c, d]) = self else { return false };
        let len = |p: usize, q: usize| (x[q] - x[p]).hypot(x[q + 1] - x[p + 1]);
        let shortest = len(a, b).min(len(c, d));
        let value = self.at(x);
        free.iter().any(|f| {
            let norm = f.iter().map(|v| v * v).sum::<f64>().sqrt();
            if norm == 0.0 || shortest <= 0.0 {
                return false;
            }
            let step = |sign: f64| {
                let y: Vec<f64> = x.iter().zip(f).map(|(p, q)| p + sign * 1e-6 * shortest * q / norm).collect();
                self.at(&y) - value
            };
            (step(1.0) + step(-1.0)).abs() > 1e-7
        })
    }

    /// 좌표에 대한 기울기(중앙 차분 — 구속만으로 정해지는 값인지 자유 방향에 수직인지 보는 데만 쓴다).
    fn gradient(self, x: &[f64]) -> Vec<f64> {
        let mut y = x.to_vec();
        (0..x.len())
            .map(|i| {
                let h = 1e-6 * x[i].abs().max(1.0);
                y[i] = x[i] + h;
                let hi = self.at(&y);
                y[i] = x[i] - h;
                let lo = self.at(&y);
                y[i] = x[i];
                (hi - lo) / (2.0 * h)
            })
            .collect()
    }
}

pub struct Sketch {
    spec: Spec,
    shapes: Vec<Json>,
    slots: Vec<Slot>,
    ids: Vec<String>,
    issues: Vec<String>,
    driving: HashMap<String, f64>,
    session: Session,
}

fn num(v: &Json, k: &str) -> f64 {
    v[k].as_f64().unwrap_or_default()
}

impl Sketch {
    /// `driving`: 구동 치수 id → 평가한 값(양수). 값이 없거나 양수가 아닌 치수는 건너뛰고 `issues` 에 적는다.
    pub fn new(spec: &Spec, driving: &HashMap<String, f64>) -> Result<Sketch, String> {
        super::check(spec)?;
        let shapes: Vec<Json> =
            serde_json::from_str(spec.get("shapes").unwrap_or("[]")).map_err(|e| e.to_string())?;
        let (mut slots, mut x0) = (Vec::new(), Vec::new());
        for (i, s) in shapes.iter().enumerate() {
            let fields: &[(&'static str, bool)] = match s["type"].as_str() {
                Some("line" | "dim") => &[("p1", true), ("p2", true)],
                Some("circle" | "arc") => &[("c", true), ("r", false)],
                _ => &[],
            };
            for &(field, point) in fields {
                slots.push(Slot { shape: i, field, var: x0.len(), point });
                if point {
                    x0.extend([s[field][0].as_f64().unwrap_or_default(), s[field][1].as_f64().unwrap_or_default()]);
                } else {
                    x0.push(num(s, field));
                }
            }
        }
        let mut sk = Sketch {
            spec: spec.clone(),
            shapes,
            slots,
            ids: Vec::new(),
            issues: Vec::new(),
            driving: driving.clone(),
            session: Session::new(Problem { n: x0.len(), cons: Vec::new() }, x0),
        };
        sk.build_constraints();
        Ok(sk)
    }

    fn slot(&self, r: &str) -> Option<&Slot> {
        let (id, field) = r.split_once('.')?;
        self.slots.iter().find(|s| s.field == field && self.shapes[s.shape]["id"] == id)
    }

    fn point(&self, r: &str) -> Option<usize> {
        self.slot(r).filter(|s| s.point).map(|s| s.var)
    }

    /// 선·치수 도형 id 이면 (p1, p2) 점 첨자.
    fn line(&self, id: &str) -> Option<(usize, usize)> {
        let shape = self.shapes.iter().find(|s| s["id"] == id)?;
        matches!(shape["type"].as_str(), Some("line" | "dim"))
            .then(|| Some((self.point(&format!("{id}.p1"))?, self.point(&format!("{id}.p2"))?)))
            .flatten()
    }

    fn radius_slot(&self, id: &str) -> Option<usize> {
        self.slot(&format!("{id}.r")).map(|s| s.var)
    }

    fn parse(&self, c: &Json) -> Result<Con, String> {
        let of: Vec<&str> = c["of"].as_array().map_or(Vec::new(), |a| a.iter().filter_map(Json::as_str).collect());
        let bad = || "참조를 찾지 못했거나 개수가 맞지 않습니다".to_string();
        let value = || c["value"].as_f64().filter(|v| v.is_finite() && *v > 0.0).ok_or("value 는 양수여야 합니다");
        // `of` 가 선 하나이거나 점 둘이면 두 점으로 푼다.
        let two_points = || match of.as_slice() {
            [l] => self.line(l),
            [a, b] => Some((self.point(a)?, self.point(b)?)),
            _ => None,
        };
        let two_lines = || match of.as_slice() {
            [a, b] => Some((self.line(a)?, self.line(b)?)),
            _ => None,
        };
        Ok(match c["kind"].as_str().unwrap_or_default() {
            "coincident" => match of.as_slice() {
                [a, b] => Con::Coincident(self.point(a).ok_or_else(bad)?, self.point(b).ok_or_else(bad)?),
                _ => return Err(bad()),
            },
            "fix" => {
                let [a] = of.as_slice() else { return Err(bad()) };
                let i = self.point(a).ok_or_else(bad)?;
                let at = match c["at"].as_array().map(|a| (a.first().and_then(Json::as_f64), a.get(1).and_then(Json::as_f64))) {
                    Some((Some(x), Some(y))) => [x, y],
                    Some(_) => return Err("at 은 [x, y] 여야 합니다".into()),
                    None => [self.session.last[i], self.session.last[i + 1]],
                };
                Con::Fix(i, at)
            }
            "horizontal" => two_points().map(|(a, b)| Con::Horizontal(a, b)).ok_or_else(bad)?,
            "vertical" => two_points().map(|(a, b)| Con::Vertical(a, b)).ok_or_else(bad)?,
            "parallel" => two_lines().map(|(a, b)| Con::Parallel(a, b)).ok_or_else(bad)?,
            "perpendicular" => two_lines().map(|(a, b)| Con::Perpendicular(a, b)).ok_or_else(bad)?,
            "equal" => two_lines().map(|(a, b)| Con::EqualLength(a, b)).ok_or_else(bad)?,
            "distance" => {
                let (a, b) = match of.as_slice() {
                    [a, b] => (self.point(a), self.point(b)),
                    _ => (None, None),
                };
                Con::Distance(a.ok_or_else(bad)?, b.ok_or_else(bad)?, value()?)
            }
            "radius" => {
                let [id] = of.as_slice() else { return Err(bad()) };
                Con::Radius(self.radius_slot(id).ok_or_else(bad)?, value()?)
            }
            other => return Err(format!("모르는 구속 종류 '{other}' (보존만 하고 풀지 않음)")),
        })
    }

    fn build_constraints(&mut self) {
        let list: Vec<Json> =
            self.spec.get("constraints").and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
        let mut cons = Vec::new();
        for (i, c) in list.iter().enumerate() {
            let id = c["id"].as_str().map_or_else(|| format!("C{}", i + 1), String::from);
            match self.parse(c) {
                Ok(con) => {
                    cons.push(con);
                    self.ids.push(id);
                }
                Err(e) => self.issues.push(format!("{id}: {e}")),
            }
        }
        // 구동 치수 = 두 끝점 거리 구속.
        for s in &self.shapes {
            if s["type"] != "dim" || s.get("driving").is_none() {
                continue;
            }
            let id = s["id"].as_str().unwrap_or_default();
            match self.driving.get(id).copied().filter(|v| v.is_finite() && *v > 0.0) {
                Some(v) => {
                    if let Some((a, b)) = self.line(id) {
                        cons.push(Con::Distance(a, b, v));
                        self.ids.push(id.into());
                    }
                }
                None => self.issues.push(format!("{id}: 구동 치수 값이 없거나 양수가 아닙니다")),
            }
        }
        self.session.problem.cons = cons;
    }

    /// 구속이 하나라도 읽혔는가(구동 치수 구속은 빼고 `constraints` 항목 기준).
    pub fn constrained(&self) -> bool {
        self.spec.get("constraints").and_then(|s| serde_json::from_str::<Vec<Json>>(s).ok()).is_some_and(|c| !c.is_empty())
    }

    /// 풀기 전(저장 본문) 도형 목록 — 풀이가 지금 저장 좌표에서 출발한 것인지 가리는 데 쓴다.
    pub fn given(&self) -> Vec<Json> {
        self.shapes.clone()
    }

    /// 지금 좌표(마지막 해)를 반영한 도형 목록.
    pub fn shapes(&self) -> Vec<Json> {
        let mut out = self.shapes.clone();
        for s in &self.slots {
            let x = &self.session.last;
            out[s.shape][s.field] = if s.point { json!([x[s.var], x[s.var + 1]]) } else { json!(x[s.var]) };
        }
        out
    }

    /// 마지막 해가 들어간 새 Spec(놓을 때 op 하나로 확정할 값). 다른 키는 그대로.
    pub fn spec(&self) -> Spec {
        let mut spec = self.spec.clone();
        let text = Json::Array(self.shapes()).to_string();
        match spec.fields.iter_mut().find(|(k, _)| k == "shapes") {
            Some(f) => f.1 = text,
            None => spec.fields.insert(0, ("shapes".into(), text)),
        }
        spec
    }

    pub fn solve(&mut self, cancel: Cancel<'_>) -> Result<Report, String> {
        let sol = self.session.solve(cancel).map_err(|e| e.to_string())?;
        self.report(&sol)
    }

    /// 점 참조(`"S1.p2"`)를 `target` 으로 끈다. 실패하면 마지막 해가 그대로다.
    pub fn drag(&mut self, point_ref: &str, target: [f64; 2], cancel: Cancel<'_>) -> Result<Report, String> {
        let i = self.point(point_ref).ok_or_else(|| format!("끌 점 '{point_ref}' 를 찾지 못했습니다"))?;
        let sol = self.session.drag(i, target, cancel).map_err(|e| e.to_string())?;
        self.report(&sol)
    }

    /// 내보내기 대상 하나 → (측정, 도형 id 글, 구동 치수 여부).
    fn measure(&self, target: &Json) -> Result<(Meas, String, bool), String> {
        let shape = |id: &str| self.shapes.iter().find(|s| s["id"] == id).ok_or_else(|| format!("도형 '{id}' 가 없습니다"));
        let kind = |id: &str| shape(id).map(|s| s["type"].as_str().unwrap_or_default().to_owned());
        let line = |id: &str| self.line(id).ok_or_else(|| format!("'{id}' 는 선·치수가 아닙니다"));
        if let Some(dim) = target.as_str() {
            let s = shape(dim).map_err(|_| format!("치수 '{dim}' 가 없습니다"))?;
            if s["type"] != "dim" {
                return Err(format!("치수 '{dim}' 가 없습니다"));
            }
            let (a, b) = line(dim)?;
            return Ok((Meas::Len(a, b), dim.into(), s.get("driving").is_some()));
        }
        let of: Vec<&str> = target["of"].as_array().map_or(Vec::new(), |a| a.iter().filter_map(Json::as_str).collect());
        let round = |id: &str| self.radius_slot(id).ok_or_else(|| format!("'{id}' 는 원·호가 아닙니다"));
        let sweep = |id: &str| shape(id).map(|s| num(s, "sweep"));
        let meas = match (target["measure"].as_str().unwrap_or_default(), of.as_slice()) {
            ("length", [id]) => match kind(id)?.as_str() {
                "line" | "dim" => line(id).map(|(a, b)| Meas::Len(a, b))?,
                "circle" => Meas::Circumference(round(id)?),
                "arc" => Meas::ArcLength(round(id)?, sweep(id)?),
                _ => return Err(format!("'{id}' 의 길이를 잴 수 없습니다")),
            },
            ("area", [id]) => match kind(id)?.as_str() {
                "circle" => Meas::CircleArea(round(id)?),
                "arc" => Meas::SectorArea(round(id)?, sweep(id)?),
                _ => return Err(format!("'{id}' 의 넓이를 잴 수 없습니다(원·호만)")),
            },
            ("angle", [id]) if kind(id)? == "arc" => Meas::Sweep(sweep(id)?),
            ("angle", [a, b]) => {
                let ((p, q), (r, s)) = (line(a)?, line(b)?);
                Meas::Angle([p, q, r, s])
            }
            (other, _) => return Err(format!("측정 '{other}' 와 대상 {of:?} 가 맞지 않습니다(length·area 는 도형 하나, angle 은 선 둘 또는 호 하나)")),
        };
        Ok((meas, of.join("+"), false))
    }

    fn report(&self, sol: &pad_num::constraint::Solution) -> Result<Report, String> {
        // 문제 밖 첨자는 끌기가 임시로 더한 구속.
        let name = |v: &[usize]| v.iter().map(|&i| self.ids.get(i).cloned().unwrap_or_else(|| "(끌기)".into())).collect();
        let involved = match &sol.diagnosis {
            Diagnosis::Redundant(v) | Diagnosis::Conflict(v) => name(v),
            _ => Vec::new(),
        };
        let mut issues = self.issues.clone();
        let stale = !sol.diagnosis.is_solved();
        let free = if sol.dof > 0 {
            free_directions(&self.session.problem, &self.session.last).map_err(|e| e.to_string())?
        } else {
            Vec::new()
        };
        let exports: Json = self.spec.get("exports").and_then(|s| serde_json::from_str(s).ok()).unwrap_or_default();
        let mut out = Vec::new();
        let x = &self.session.last;
        for (n, target) in exports.as_object().into_iter().flatten() {
            let (meas, dim, driving) = match self.measure(target) {
                Ok(m) => m,
                Err(e) => {
                    issues.push(format!("내보내기 '{n}': {e}"));
                    continue;
                }
            };
            let value = meas.at(x);
            let partial = !driving && !free.is_empty() && {
                let g = meas.gradient(x);
                (matches!(meas, Meas::Len(..)) && value <= 1e-12) || !is_determined(&g, &free) || meas.bends(x, &free)
            };
            let given = self.driving.get(&dim).copied();
            out.push(Export {
                name: n.clone(),
                dim,
                measure: meas.kind(),
                driving,
                value: if driving { given.unwrap_or(value) } else { value },
                partial,
                stale,
            });
        }
        Ok(Report { diagnosis: sol.diagnosis.clone(), involved, dof: sol.dof, exports: out, issues })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
