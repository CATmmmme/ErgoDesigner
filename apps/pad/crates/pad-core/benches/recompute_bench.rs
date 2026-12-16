//! B6 성능 벤치: 합성 200구간·4,000 영역의 콜드 전체 재계산(p95 ≤ 5 s)과 증분(기록용).
//! 콜드만 게이트다. 증분은 변 유지·변 교체·구간 경계 넘김을 따로 기록한다.
//! 하네스는 직렬로 측정하며 순차 폴백과 rayon 콜드를 비교한다(경합 보정 없음).
//! 실행: `cargo bench -p pad-core --bench recompute_bench`. 사용자 지정 하네스로 p50·p95 를 직접 낸다
//! (divan·criterion 은 p95 임계 단언을 지원하지 않아 쓰지 않았다).
use pad_core::{
    DocResults, Document, EditOp, Engine, Environment, Region, RegionBody, Section, SectionKind,
    Validity, Value, evaluate_document,
};
use pad_parse::Name;
use pad_units::UnitTable;
use std::time::{Duration, Instant};

const COLD_LIMIT: Duration = Duration::from_secs(5);

struct Sequential;
impl Environment for Sequential {
    fn lookup(&self, _: &Name) -> Option<Value> {
        None
    }
}

/// 한 Flow 안에 구간마다 사슬 10(5구간 단위로 이어짐), 독립 스칼라 5, 단위 5.
/// 200구간 → 4,000 영역. 사슬 id 는 `c{p}_{i}`이며 구간 경계에서도 같은 어휘 범위다.
pub fn synthetic_doc(pages: usize) -> Document {
    let math = |id: String, source: String| Region {
        id,
        calc_on: true, show_steps: false,
        body: RegionBody::Math { source },
        extra: String::new(), ..Default::default()
    };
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
        sections: vec![Section {
            id: "flow".into(),
            kind: SectionKind::Flow,
            regions,
            ..Section::default()
        }],
        ..Document::default()
    }
}

fn percentile(sorted: &[Duration], q: f64) -> Duration {
    let idx = ((sorted.len() as f64 * q).ceil() as usize).clamp(1, sorted.len()) - 1;
    sorted[idx]
}

fn report(name: &str, mut t: Vec<Duration>, limit: Option<Duration>) -> bool {
    t.sort();
    let (p50, p95) = (percentile(&t, 0.50), percentile(&t, 0.95));
    match limit {
        Some(limit) => {
            let ok = p95 <= limit;
            println!(
                "{name}: n={} p50={p50:?} p95={p95:?} 목표={limit:?} {}",
                t.len(),
                if ok { "통과" } else { "실패" }
            );
            ok
        }
        None => {
            println!("{name}: n={} p50={p50:?} p95={p95:?} 기록용(B6)", t.len());
            true
        }
    }
}

fn assert_valid(results: &DocResults) {
    assert_eq!(results.regions.len(), 4_000, "합성 문서 영역 수");
    assert!(
        results.diagnostics.is_empty(),
        "합성 문서 진단: {:?}",
        results.diagnostics
    );
    for (id, evaluation) in &results.regions {
        assert!(
            !evaluation.value.is_error() && evaluation.value.validity() == Validity::Complete,
            "영역 {id}의 오류/무효 값: {:?}",
            evaluation.value
        );
    }
}

fn main() {
    let units = UnitTable::builtin();
    println!("rayon threads={}", rayon::current_num_threads());
    let sequential_ok = {
        let mut engine = Engine::new(synthetic_doc(200));
        let mut cold = Vec::new();
        for _ in 0..15 {
            let t = Instant::now();
            engine.recompute_all(&Sequential, &units);
            cold.push(t.elapsed());
            assert_valid(engine.results());
            // 15회 nearest-rank p95는 최댓값이므로 한 번의 초과로 실패가 확정된다.
            if cold.last().is_some_and(|&elapsed| elapsed > COLD_LIMIT) {
                report(
                    "콜드 전체 재계산(순차·게이트 실패 조기 중단)",
                    cold,
                    Some(COLD_LIMIT),
                );
                std::process::exit(1);
            }
        }
        report("콜드 전체 재계산(순차)", cold, Some(COLD_LIMIT))
    };
    let mut engine = Engine::new(synthetic_doc(200));
    let mut cold = Vec::new();
    for _ in 0..15 {
        let t = Instant::now();
        engine.recompute_all(&(), &units);
        cold.push(t.elapsed());
        assert_valid(engine.results());
        if cold.last().is_some_and(|&elapsed| elapsed > COLD_LIMIT) {
            report(
                "콜드 전체 재계산(rayon·게이트 실패 조기 중단)",
                cold,
                Some(COLD_LIMIT),
            );
            std::process::exit(1);
        }
    }
    let parallel_ok = report("콜드 전체 재계산(rayon)", cold, Some(COLD_LIMIT));
    if !(sequential_ok && parallel_ok) {
        std::process::exit(1);
    }

    // 같은 편집 표본 중 경계를 넘는 경우는 하류 값 변화까지 확인해 별도로 기록한다.
    let mut incr = Vec::new();
    let mut dirty = Vec::new();
    let mut crossing = Vec::new();
    let mut crossing_dirty = Vec::new();
    for n in 0..200usize {
        let p = (n * 7) % 200;
        let next = (p % 5 != 4).then(|| {
            let id = format!("c{}_0", p + 1);
            let before = engine.results().regions[&id].clone();
            (id, before)
        });
        let op = EditOp::SetSource {
            region: format!("c{p}_5"),
            source: format!("c{p}_5 := c{p}_4 * 1.001 + {}", n + 2),
        };
        let t = Instant::now();
        let r = engine.apply(op, &(), &units).map(|_| ());
        let elapsed = t.elapsed();
        incr.push(elapsed);
        dirty.push(engine.last_dirty());
        assert!(r.is_ok(), "편집 실패: {r:?}");
        assert_valid(engine.results());
        assert_eq!(engine.last_dirty(), 5 + (4 - p % 5) * 10, "c{p}_5 하류");
        if let Some((id, before)) = next {
            assert!(engine.last_dirty() > 5, "구간 경계 전파 누락: c{p}_5");
            assert_ne!(engine.results().regions[&id], before, "경계 하류 {id}");
            crossing.push(elapsed);
            crossing_dirty.push(engine.last_dirty());
        }
    }
    println!(
        "증분 last_dirty: 최소={} 최대={}",
        dirty.iter().min().copied().unwrap_or(0),
        dirty.iter().max().copied().unwrap_or(0)
    );
    report("증분(한 값 수정, rayon)", incr, None);
    assert_eq!(crossing.len(), 160, "경계를 넘는 편집 표본 수");
    println!(
        "증분 구간 경계 넘김 last_dirty: 최소={} 최대={}",
        crossing_dirty.iter().min().copied().unwrap_or(0),
        crossing_dirty.iter().max().copied().unwrap_or(0)
    );
    report("증분(구간 경계 넘김·값 수정, rayon)", crossing, None);

    // 모든 편집의 incoming을 바꿔 SCC·문서순 Kahn 전체 재정렬 비용도 포함한다.
    let mut edges = Vec::new();
    for n in 0..200usize {
        let p = (n * 7) % 200;
        let t = Instant::now();
        let result = engine
            .apply(
                EditOp::SetSource {
                    region: format!("c{p}_5"),
                    source: format!("c{p}_5 := c{p}_3 * 1.001 + {}", n + 2),
                },
                &(),
                &units,
            )
            .map(|_| ());
        edges.push(t.elapsed());
        assert!(result.is_ok(), "변 교체 편집 실패: {result:?}");
        assert_valid(engine.results());
        assert_eq!(
            engine.last_dirty(),
            5 + (4 - p % 5) * 10,
            "변 교체 c{p}_5 하류"
        );
    }
    report("증분(변 교체·전체 SCC/Kahn, rayon)", edges, None);
    // 계측 밖에서 최종 문서 결과를 전체 평가와 대조한다.
    let expected = evaluate_document(engine.document(), &(), &units);
    assert_valid(&expected);
    assert_valid(engine.results());
    assert_eq!(engine.results().regions, expected.regions);
    assert_eq!(engine.results().diagnostics, expected.diagnostics);
    println!("최종 전체평가 차등: 통과 (400 edits)");
    same_name_chain(&units);
}

/// 순차 섹션에서 `x` 를 4,000번 재정의한 문서(`x := 1`, 이어서 `x := x + 1`)의 콜드·한 값 수정.
/// 이름 해소가 정의 n개를 영역마다 훑으면 O(n²)이 된다. 한 값 수정 p95 는 증분 목표 100 ms 게이트다.
fn same_name_chain(units: &UnitTable) {
    const N: usize = 4_000;
    const EDIT_LIMIT: Duration = Duration::from_millis(100);
    let regions = (0..N)
        .map(|i| Region {
            id: format!("r{i}"),
            calc_on: true, show_steps: false,
            body: RegionBody::Math {
                source: if i == 0 { "x := 1" } else { "x := x + 1" }.into(),
            },
            extra: String::new(), ..Default::default()
        })
        .collect();
    let mut engine = Engine::new(Document {
        id: "same_name".into(),
        sections: vec![Section {
            id: "steps".into(),
            kind: SectionKind::Sequential,
            regions,
            ..Section::default()
        }],
        ..Document::default()
    });
    let mut cold = Vec::new();
    for _ in 0..5 {
        let t = Instant::now();
        engine.recompute_all(&(), units);
        cold.push(t.elapsed());
    }
    assert_eq!(
        engine.results().regions["r3999"].value,
        Value::number(N as f64)
    );
    report("순차 동명 4,000 콜드(rayon)", cold, None);
    // 편집 위치를 문서 전체에 흩어 하류 크기(최대 4,000)가 섞이게 한다. 끝 영역은 해소 비용만 남는다.
    let mut edits = Vec::new();
    for n in 0..40usize {
        let i = (n * 997) % N;
        let t = Instant::now();
        let r = engine.apply(
            EditOp::SetSource {
                region: format!("r{i}"),
                // 값은 그대로이고 원문만 달라지게 해 하류가 더티가 되도록 한다.
                source: if i == 0 {
                    format!("x := 1 + {n} * 0")
                } else {
                    format!("x := x + 1 + {n} * 0")
                },
            },
            &(),
            units,
        );
        edits.push(t.elapsed());
        assert!(r.is_ok(), "순차 동명 편집 실패: {r:?}");
    }
    assert_eq!(
        engine.results().regions["r3999"].value,
        Value::number(N as f64)
    );
    assert!(
        report("순차 동명 4,000 한 값 수정(rayon)", edits, Some(EDIT_LIMIT)),
        "순차 동명 증분이 목표를 넘었다"
    );
}
