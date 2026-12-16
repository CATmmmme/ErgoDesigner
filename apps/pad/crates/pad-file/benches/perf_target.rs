//! P1 G7 성능 측정: design-plan.md 8.4 표 중 창 없이 잴 수 있는 항목을 p50·p95 로 재고 목표와 견준다.
//! 실행은 `scripts/bench_targets.py`(기기 사양·날짜를 붙여 json 저장). 직접: `cargo bench -p pad-file --bench perf_target -- --dir <임시> --out <json>`.
//!
//! 표본 규칙(운영값 — 바꾸려면 아래 상수 한 곳만 고친다):
//! - 열기/콜드/첫 편집/메모리 20회, 예열 열기 2회·콜드 2회. 편집은 예열 20회 뒤 200회. 동명 4,000 사슬은 예열 2회 뒤 40회.
//! - 백분위는 nearest-rank(올림 순위). n < 20 이면 p95 가 최댓값이라 판정하지 않는다(judge.rs).
//! - 직렬 실행, 경합 보정 없음(verify.md perf 규칙). 파일은 OS 캐시가 따뜻한 상태로 읽는다(예열 읽기 뒤).
//! - 시각은 엔진 호출 앞뒤만 잰다. 결과 검증(4,000 영역 순회)과 문서·엔진 해제는 계측 밖이다.
//! - 메모리는 표본마다 새 프로세스(이 실행 파일 `--mem-child`)에서 열기→전체 계산→한 값 편집 뒤 `K32GetProcessMemoryInfo` 로 읽는다(Windows 만).
//!   판정값은 최대 working set(열 때의 임시 텍스트까지 포함, 엄격한 쪽), 단위는 10^6 바이트.
//!
//! 합성 문서는 pad-core/benches/recompute_bench.rs `synthetic_doc` 와 같은 구조다(그 파일은 main 이 있어 가져올 수 없어 복제).
#[path = "perf_target/judge.rs"]
mod judge;

use judge::*;
use pad_core::{DocMeta, DocResults, Document, EditOp, Engine, Region, RegionBody, Section, SectionKind, Validity, Value};
use pad_units::UnitTable;
use serde_json::json;
use std::{error::Error, fs, path::PathBuf, process::Command, time::Instant};

const PAGES: usize = 200;
const REGIONS: usize = 4_000;
const WARM_READS: usize = 2;
const WARM_COLD: usize = 2;
const SAMPLES: usize = 20; // 열기·콜드·첫 편집·메모리
const WARM_EDITS: usize = 20;
const EDIT_SAMPLES: usize = 200; // 증분·사슬
const WORST_WARM: usize = 2;
const WORST_SAMPLES: usize = 40;

type Res<T> = Result<T, Box<dyn Error>>;

fn math(id: String, source: String) -> Region {
    Region { id, calc_on: true, show_steps: false, body: RegionBody::Math { source }, extra: String::new(), ..Default::default() }
}

/// 구간(쪽)마다 사슬 10(5쪽 단위로 이어짐)·독립 스칼라 5·단위 5 = 20영역. 사슬 id `c{p}_{i}`.
/// `mixed` 면 사슬 뒤쪽 4단(6~9)이 길이 단위 식이다 — 스칼라→단위→스칼라로 이어져 design-plan 8.4 의
/// "스칼라·단위 식 10영역 사슬" 사례가 된다. 아니면 사슬은 스칼라뿐(독립 `u` 영역만 단위).
fn synthetic_doc(pages: usize, mixed: bool) -> Document {
    let regions = (0..pages)
        .flat_map(|p| {
            let mut regions = Vec::with_capacity(20);
            for i in 0..10 {
                let src = match (i, p % 5) {
                    (0, 0) => format!("c{p}_0 := {}", p + 1),
                    (0, _) if mixed => format!("c{p}_0 := c{}_9 / (1 m) + 1", p - 1),
                    (0, _) => format!("c{p}_0 := c{}_9 + 1", p - 1),
                    (6, _) if mixed => format!("c{p}_6 := c{p}_5 * (1 m)"),
                    (7..=9, _) if mixed => format!("c{p}_{i} := c{p}_{} * 1.001 + 1 m", i - 1),
                    _ => format!("c{p}_{i} := c{p}_{} * 1.001 + 1", i - 1),
                };
                regions.push(math(format!("c{p}_{i}"), src));
            }
            for j in 0..5 {
                regions.push(math(format!("i{p}_{j}"), format!("i{p}_{j} := {} * 3", p + j)));
                regions.push(math(format!("u{p}_{j}"), format!("u{p}_{j} := {} m + 2 m", p + j)));
            }
            regions
        })
        .collect();
    Document {
        id: "synthetic".into(),
        meta: DocMeta { title: "synthetic".into(), format_version: pad_file::FORMAT_VERSION, units_system: "SI".into(), ..DocMeta::default() },
        sections: vec![Section { id: "flow".into(), kind: SectionKind::Flow, regions, ..Section::default() }],
        board: String::new(),
    }
}

fn assert_valid(results: &DocResults, n: usize) {
    assert_eq!(results.regions.len(), n, "합성 문서 영역 수");
    assert!(results.diagnostics.is_empty(), "합성 문서 진단: {:?}", results.diagnostics);
    for (id, ev) in &results.regions {
        assert!(!ev.value.is_error() && ev.value.validity() == Validity::Complete, "영역 {id} 오류/무효: {:?}", ev.value);
    }
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn open(path: &PathBuf) -> Res<Engine> {
    let (doc, warnings) = pad_file::read(path)?;
    assert!(warnings.is_empty(), "열기 경고: {warnings:?}");
    Ok(Engine::new(doc))
}

/// c{p}_5 한 값 수정(구간 안 하류 5 + 뒤 구간으로 이어지는 하류, 5쪽 단위라 last_dirty = 5 + (4 - p%5)*10).
fn edit_mid(engine: &mut Engine, units: &UnitTable, k: usize) -> Res<f64> {
    let p = (k * 7) % PAGES;
    let op = EditOp::SetSource { region: format!("c{p}_5"), source: format!("c{p}_5 := c{p}_4 * 1.001 + {}", k + 2) };
    let t = Instant::now();
    engine.apply(op, &(), units)?;
    let dt = ms(t);
    assert_eq!(engine.last_dirty(), 5 + (4 - p % 5) * 10, "c{p}_5 하류");
    Ok(dt)
}

struct Row {
    t: Target,
    n: usize,
    p50: f64,
    p95: f64,
    verdict: Verdict,
    note: String,
}

fn row(t: Target, mut v: Vec<f64>, note: impl Into<String>) -> Row {
    v.sort_by(f64::total_cmp);
    let (p50, p95) = (percentile(&v, 0.50), percentile(&v, 0.95));
    Row { t, n: v.len(), p50, p95, verdict: judge(&t, p50, p95, v.len()), note: note.into() }
}

#[cfg(windows)]
mod mem {
    #[repr(C)]
    struct Counters {
        cb: u32,
        page_faults: u32,
        peak_ws: usize,
        ws: usize,
        quota: [usize; 4],
        pagefile: usize,
        peak_pagefile: usize,
        private: usize,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> isize;
        fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, cb: u32) -> i32;
    }
    /// (최대 working set, working set, private bytes) 바이트.
    pub fn read() -> Option<(usize, usize, usize)> {
        let mut c = Counters { cb: size_of::<Counters>() as u32, page_faults: 0, peak_ws: 0, ws: 0, quota: [0; 4], pagefile: 0, peak_pagefile: 0, private: 0 };
        // SAFETY: c 는 PROCESS_MEMORY_COUNTERS_EX 와 같은 배치이고 cb 가 그 크기다. 현재 프로세스 의사 핸들은 닫을 필요가 없다.
        let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
        (ok != 0).then_some((c.peak_ws, c.ws, c.private))
    }
}
#[cfg(not(windows))]
mod mem {
    pub fn read() -> Option<(usize, usize, usize)> {
        None
    }
}

/// 새 프로세스에서 열기→전체 계산→한 값 편집 뒤 메모리를 한 줄로 낸다.
fn mem_child(path: &PathBuf) -> Res<()> {
    let units = UnitTable::builtin();
    let mut engine = open(path)?;
    engine.recompute_all(&(), &units);
    assert_valid(engine.results(), REGIONS);
    edit_mid(&mut engine, &units, 3)?;
    let (peak, ws, private) = mem::read().ok_or("메모리 읽기 실패")?;
    std::hint::black_box(&engine);
    println!("MEM {peak} {ws} {private}");
    Ok(())
}

fn memory_row(path: &PathBuf) -> Res<Option<Row>> {
    if !cfg!(windows) {
        return Ok(None);
    }
    let exe = std::env::current_exe()?;
    let (mut peaks, mut wss, mut privs) = (vec![], vec![], vec![]);
    for _ in 0..SAMPLES {
        let out = Command::new(&exe).arg("--mem-child").arg(path).output()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text
            .lines()
            .find(|l| l.starts_with("MEM "))
            .ok_or_else(|| format!("메모리 자식 실패: {}", String::from_utf8_lossy(&out.stderr)))?;
        let n: Vec<f64> = line[4..].split_whitespace().map(|s| s.parse::<f64>().map(|b| b / 1e6)).collect::<Result<_, _>>()?;
        peaks.push(n[0]);
        wss.push(n[1]);
        privs.push(n[2]);
    }
    let p95 = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        percentile(v, 0.95)
    };
    let note = format!("현재 ws p95 {:.1} MB, private p95 {:.1} MB (표본마다 새 프로세스)", p95(&mut wss), p95(&mut privs));
    Ok(Some(row(MEMORY, peaks, note)))
}

/// 사슬 편집: q 쪽(q%5==3)의 c{q}_9 를 고치면 자신 1 + 다음 쪽 c{q+1}_0..9 10 = 11영역이 더티다(그 다음 쪽은 독립 시작).
/// 혼합 문서면 편집 값이 길이(`+ k m`)라 하류의 단위 식(6~9단)이 실제로 다시 계산된다.
fn chain_samples(engine: &mut Engine, units: &UnitTable, mixed: bool) -> Res<Vec<f64>> {
    let mut v = vec![];
    for k in 0..WARM_EDITS + EDIT_SAMPLES {
        let q = 3 + 5 * (k % 40);
        let (id, last) = (format!("c{q}_9"), format!("c{}_9", q + 1));
        let before = engine.results().regions[&last].clone();
        let unit = if mixed { " m" } else { "" };
        let op = EditOp::SetSource { region: id.clone(), source: format!("{id} := c{q}_8 * 1.001 + {}{unit}", k + 3) };
        let t = Instant::now();
        engine.apply(op, &(), units)?;
        let dt = ms(t);
        assert_eq!(engine.last_dirty(), 11, "{id} 하류 10영역 사슬");
        assert_ne!(engine.results().regions[&last], before, "사슬 끝 {last} 값이 안 바뀜");
        if k >= WARM_EDITS {
            v.push(dt);
        }
    }
    assert_valid(engine.results(), REGIONS);
    Ok(v)
}

/// recompute_bench.rs same_name_chain 과 같은 문서: 순차 섹션에서 `x` 를 4,000번 재정의.
fn worst_case(units: &UnitTable) -> Res<Row> {
    const N: usize = 4_000;
    let regions = (0..N).map(|i| math(format!("r{i}"), if i == 0 { "x := 1" } else { "x := x + 1" }.into())).collect();
    let mut engine = Engine::new(Document {
        id: "same_name".into(),
        sections: vec![Section { id: "steps".into(), kind: SectionKind::Sequential, regions, ..Section::default() }],
        ..Document::default()
    });
    engine.recompute_all(&(), units);
    let (mut v, mut dirty) = (vec![], vec![]);
    for k in 0..WORST_WARM + WORST_SAMPLES {
        // 10번째마다 r0 — 하류가 문서 전체(4,000)인 최악 편집이 기록 표본의 1/10 로 들어간다.
        let i = if k % 10 == 0 { 0 } else { (k * 997) % N };
        // 값은 그대로이고 원문만 달라지게 해 하류가 더티가 되도록 한다(recompute_bench.rs 와 같음).
        let source = if i == 0 { format!("x := 1 + {k} * 0") } else { format!("x := x + 1 + {k} * 0") };
        let t = Instant::now();
        engine.apply(EditOp::SetSource { region: format!("r{i}"), source }, &(), units)?;
        let dt = ms(t);
        if i == 0 {
            assert_eq!(engine.last_dirty(), N, "r0 수정은 전 영역 더티");
        }
        if k >= WORST_WARM {
            v.push(dt);
            dirty.push(engine.last_dirty());
        }
    }
    assert_eq!(engine.results().regions["r3999"].value, Value::number(N as f64));
    let (lo, hi) = (dirty.iter().min().copied().unwrap_or(0), dirty.iter().max().copied().unwrap_or(0));
    let full = dirty.iter().filter(|&&d| d == N).count();
    Ok(row(INCR_WORST, v, format!("기록 표본의 더티 영역 수 {lo}~{hi}, 전 영역({N}) 더티 {full}회 포함")))
}

fn main() -> Res<()> {
    let args: Vec<String> = std::env::args().collect();
    let arg = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(PathBuf::from);
    if let Some(path) = arg("--mem-child") {
        return mem_child(&path);
    }
    let dir = arg("--dir").unwrap_or_else(std::env::temp_dir);
    fs::create_dir_all(&dir)?;
    let path = dir.join("synthetic_200p.odpad");
    pad_file::write(&path, &synthetic_doc(PAGES, false))?;
    let size = fs::metadata(&path)?.len();
    let units = UnitTable::builtin();
    let threads = std::thread::available_parallelism().map_or(0, |n| n.get());
    println!("합성 {PAGES}쪽 {REGIONS}영역 파일 {size} 바이트, 논리 스레드 {threads}");
    let mut rows = vec![];

    // (a) 열기: 읽기·디코드·문서 만들기, 이어서 첫 전체 계산까지.
    for _ in 0..WARM_READS {
        open(&path)?;
    }
    let mut v = vec![];
    for _ in 0..SAMPLES {
        let t = Instant::now();
        let engine = open(&path)?;
        v.push(ms(t));
        drop(engine);
    }
    rows.push(row(OPEN_DECODE, v, format!("파일 {size} 바이트, OS 캐시 따뜻함")));
    let mut v = vec![];
    for _ in 0..SAMPLES {
        let t = Instant::now();
        let mut engine = open(&path)?;
        engine.recompute_all(&(), &units);
        v.push(ms(t));
        assert_valid(engine.results(), REGIONS);
    }
    rows.push(row(OPEN_CALC, v, "읽기+디코드+Engine::new+recompute_all"));

    // (b) 콜드: 매번 새 엔진(결과·그래프 캐시 없음)에 전체 계산.
    let (doc, _) = pad_file::read(&path)?;
    let mut v = vec![];
    for i in 0..WARM_COLD + SAMPLES {
        let mut engine = Engine::new(doc.clone());
        let t = Instant::now();
        engine.recompute_all(&(), &units);
        let dt = ms(t);
        assert_valid(engine.results(), REGIONS);
        if i >= WARM_COLD {
            v.push(dt);
        }
    }
    rows.push(row(COLD, v, "새 Engine 마다 첫 계산"));

    // (c0) 열기 직후 첫 편집: 첫 apply 에서 그래프를 만드는 비용이 예열 뒤 표본에 숨지 않게 따로 잰다.
    let mut v = vec![];
    for k in 0..SAMPLES {
        let mut engine = Engine::new(doc.clone());
        engine.recompute_all(&(), &units);
        v.push(edit_mid(&mut engine, &units, k)?);
    }
    rows.push(row(INCR_FIRST, v, "열기 직후 새 엔진의 첫 apply"));

    // (c) 예열 뒤 한 값 수정 + (d) 한 값 → 하류 10영역 사슬. 같은 엔진.
    let mut engine = Engine::new(doc.clone());
    engine.recompute_all(&(), &units);
    let mut v = vec![];
    for k in 0..WARM_EDITS + EDIT_SAMPLES {
        let dt = edit_mid(&mut engine, &units, k)?;
        if k >= WARM_EDITS {
            v.push(dt);
        }
    }
    assert_valid(engine.results(), REGIONS);
    rows.push(row(INCR, v, "c{p}_5 수정, 하류 5~45영역(문서 전체에 흩음)"));

    // 사슬: 스칼라뿐인 문서와, 6~9단이 길이 단위 식인 혼합 문서(design-plan 8.4 사례) 둘.
    rows.push(row(CHAIN10, chain_samples(&mut engine, &units, false)?, "스칼라 사슬: 수정 1 + 하류 10 = 더티 11영역, 사슬 끝 값 변화 확인"));
    drop(engine);
    let mut mixed = Engine::new(synthetic_doc(PAGES, true));
    mixed.recompute_all(&(), &units);
    assert_valid(mixed.results(), REGIONS);
    rows.push(row(CHAIN10_MIXED, chain_samples(&mut mixed, &units, true)?, "스칼라·단위 혼합 사슬(6~9단이 길이): 더티 11영역, 사슬 끝 값 변화 확인"));
    drop(mixed);

    rows.push(worst_case(&units)?);
    rows.extend(memory_row(&path)?);

    println!("\n{:<48} {:>4} {:>12} {:>12} {:>10}  판정", "항목", "n", "p50", "p95", "목표 p95");
    for r in &rows {
        let u = r.t.unit;
        println!("{:<48} {:>4} {:>9.2} {u} {:>9.2} {u} {:>7.0} {u}  {}  [{}]", r.t.label, r.n, r.p50, r.p95, r.t.p95_max, r.verdict.label(), r.t.scope);
    }
    println!("\n사용자 측정(G8 절차서) — 이 벤치가 재지 않음:");
    for (name, target) in USER_MEASURED {
        println!("  {name}: {target}");
    }
    if let Some(out) = arg("--out") {
        let items: Vec<_> = rows
            .iter()
            .map(|r| {
                json!({"id": r.t.id, "label": r.t.label, "scope": r.t.scope, "unit": r.t.unit, "n": r.n, "p50": r.p50, "p95": r.p95,
                    "target_p95": r.t.p95_max, "target_p50": r.t.p50_max, "verdict": r.verdict.label(), "note": r.note})
            })
            .collect();
        let user: Vec<_> = USER_MEASURED.iter().map(|(n, t)| json!({"item": n, "target": t, "status": "사용자 측정(G8 절차서)"})).collect();
        let doc = json!({"fixture": {"pages": PAGES, "regions": REGIONS, "file_bytes": size, "logical_threads": threads},
            "samples": {"warm_reads": WARM_READS, "warm_cold": WARM_COLD, "samples": SAMPLES, "warm_edits": WARM_EDITS, "edit_samples": EDIT_SAMPLES, "worst_warm": WORST_WARM, "worst_samples": WORST_SAMPLES},
            "results": items, "user_measured": user});
        fs::write(out, serde_json::to_string_pretty(&doc)? + "\n")?;
    }
    if rows.iter().any(|r| r.verdict != Verdict::Pass) {
        println!("\n초과/표본 부족 항목이 있다 — 숫자를 고치지 않고 실측과 함께 보고한다.");
        // 결과 json 은 위에서 이미 썼다. 실행기는 json 이 있으면 "측정은 끝났고 목표를 못 맞춤"으로 읽는다.
        std::process::exit(1);
    }
    Ok(())
}
