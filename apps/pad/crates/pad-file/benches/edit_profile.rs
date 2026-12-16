//! 편집 1회 고정 비용 프로파일: 하류가 같은(더티 1~11영역) 편집을 문서 크기(20·400·4,000영역)별로 재서
//! 시간이 영역 수에 얼마나 비례하는지 본다(목표 판정은 perf_target.rs 가 한다). 직접: `cargo bench -p pad-file --bench edit_profile`.
//! 합성 문서는 perf_target.rs 와 같은 구조(사슬 10 + 독립 스칼라 5 + 단위 5 = 쪽당 20영역).
//! 편집 두 가지: "값만"은 읽는 이름이 그대로(상수만 바뀜), "읽는 이름"은 영역마다 지금 읽는 이름을 기억해
//! c{q}_8 ↔ c{q}_7 로 매번 바꿔 의존 변이 편집마다 달라진다(기록 구간에서 바뀐 수 = 편집 수를 단언한다).
use pad_core::{DocMeta, Document, EditOp, Engine, Region, RegionBody, Section, SectionKind};
use pad_units::UnitTable;
use std::collections::HashMap;
use std::time::Instant;

fn math(id: String, source: String) -> Region {
    Region {
        id,
        calc_on: true, show_steps: false,
        body: RegionBody::Math { source },
        extra: String::new(), ..Default::default()
    }
}

fn synthetic_doc(pages: usize) -> Document {
    let regions = (0..pages)
        .flat_map(|p| {
            let mut regions = Vec::with_capacity(20);
            for i in 0..10 {
                let src = match (i, p % 5) {
                    (0, 0) => format!("c{p}_0 := {}", p + 1),
                    (0, _) => format!("c{p}_0 := c{}_9 + 1", p - 1),
                    _ => format!("c{p}_{i} := c{p}_{} * 1.001 + 1", i - 1),
                };
                regions.push(math(format!("c{p}_{i}"), src));
            }
            for j in 0..5 {
                regions.push(math(
                    format!("i{p}_{j}"),
                    format!("i{p}_{j} := {} * 3", p + j),
                ));
                regions.push(math(
                    format!("u{p}_{j}"),
                    format!("u{p}_{j} := {} m + 2 m", p + j),
                ));
            }
            regions
        })
        .collect();
    Document {
        id: "synthetic".into(),
        meta: DocMeta {
            title: "synthetic".into(),
            units_system: "SI".into(),
            ..DocMeta::default()
        },
        sections: vec![Section {
            id: "flow".into(),
            kind: SectionKind::Flow,
            regions,
            ..Section::default()
        }],
        board: String::new(),
    }
}

fn main() {
    let units = UnitTable::builtin();
    println!("편집 1회 시간(ms), 사슬 c{{q}}_9 수정 → 하류 10영역(쪽이 하나뿐이면 자신만)");
    println!(
        "{:>6} {:>10} {:>9} {:>9} {:>9}  더티",
        "영역", "편집", "p50", "p95", "평균"
    );
    for pages in [1usize, 20, 200] {
        for (label, rename) in [("값만", false), ("읽는 이름", true)] {
            let mut engine = Engine::new(synthetic_doc(pages));
            engine.recompute_all(&(), &units);
            let mut v = vec![];
            // 영역(q)별로 지금 읽는 이름의 번호. 합성 문서에서 c{q}_9 는 처음에 c{q}_8 을 읽는다.
            let mut reading: HashMap<usize, usize> = HashMap::new();
            let mut edge_changes = 0usize;
            for k in 0..220 {
                // q%5==3 쪽의 c_9 를 고치면 다음 쪽 사슬 10이 더티다.
                let q = if pages >= 5 {
                    3 + 5 * (k % (pages / 5))
                } else {
                    0
                };
                let id = format!("c{q}_9");
                let prev = *reading.get(&q).unwrap_or(&8);
                let read = match (rename, prev) {
                    (false, _) => prev,
                    (true, 8) => 7,
                    (true, _) => 8,
                };
                reading.insert(q, read);
                let op = EditOp::SetSource {
                    region: id.clone(),
                    source: format!("{id} := c{q}_{read} * 1.001 + {}", k + 3),
                };
                let t = Instant::now();
                engine.apply(op, &(), &units).unwrap();
                let dt = t.elapsed().as_secs_f64() * 1000.0;
                if k >= 20 {
                    v.push(dt);
                    edge_changes += usize::from(read != prev);
                }
            }
            // 의존 변이 바뀐 기록 편집 수: 읽는 이름 편집은 전부, 값만 편집은 0.
            assert_eq!(edge_changes, if rename { v.len() } else { 0 });
            v.sort_by(f64::total_cmp);
            let at = |q: f64| v[((q * v.len() as f64).ceil() as usize).clamp(1, v.len()) - 1];
            println!(
                "{:>6} {:>10} {:>9.3} {:>9.3} {:>9.3}  {}",
                pages * 20,
                label,
                at(0.5),
                at(0.95),
                v.iter().sum::<f64>() / v.len() as f64,
                engine.last_dirty()
            );
        }
    }
}
