//! 1단계 `process`(경로 채우기·복사) · 2단계 `distribute`(분류명칭별 배포) · 분류명칭 읽기. 원본: core/drawing_path.py L609-1196.
//! 엑셀은 [`super::xlsx`] 로 고쳐 쓴다(서식·수식·다른 시트를 그대로 둠).

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;

use super::index::{CopyIndex, IndexCfg};
use super::xlsx::{col_index, col_letter, truthy, Comment, Sheet, Val, Xlsx};
use super::*;
use crate::tools::drawing_index::inventory::InvEnv;

pub type Log<'a> = &'a mut dyn FnMut(&str);
pub type Progress<'a> = &'a mut dyn FnMut(usize, usize);

fn txt(v: &Option<Val>) -> String {
    v.as_ref().map(|v| v.py_str().trim().to_string()).unwrap_or_default()
}

/// 머리글 문자열 안에서 열 이름 → 번호. 틀린 이름은 안내 문구로 Err.
fn col_of(letters: &str) -> Result<u32, String> {
    let l = letters.trim().to_uppercase();
    col_index(&l).ok_or_else(|| format!("열 이름이 올바르지 않습니다: {}", letters.trim()))
}

fn is_stopped(stop: &Arc<AtomicBool>) -> bool {
    stop.load(Ordering::Relaxed)
}

/// 경로 열 바로 오른쪽부터 연속한 "경로1"·"경로2"… 머리글 중 DrawBOM 이 만든 단계 열 수.
///
/// 머리글만 보지 않고 값도 본다 — 각 줄의 단계 값은 그 줄 경로 칸의 폴더 이름이어야 하고(경로 칸이 빈 줄은 단계 칸도 비어야 한다),
/// 처음 어긋나는 열 앞까지만 센다. 사용자가 만든 "경로1" 열이면 0 이 되어 새 단계 열을 그 앞에 끼운다(사용자 열을 덮지 않음).
pub fn step_cols(wb: &Xlsx, ws: &Sheet, header_row: u32, path_col: u32) -> u32 {
    let mut k = 0u32;
    while txt(&ws.value(wb, header_row, path_col + 1 + k)) == step_header(k + 1) {
        k += 1;
    }
    for r in header_row + 1..=ws.max_row() {
        if k == 0 {
            break;
        }
        let d = txt(&ws.value(wb, r, path_col));
        let parts: HashSet<&str> = if d.is_empty() { HashSet::new() } else { d.split(['\\', '/']).collect() };
        for j in 1..=k {
            let v = txt(&ws.value(wb, r, path_col + j));
            if !v.is_empty() && !parts.contains(v.as_str()) {
                k = j - 1;
                break;
            }
        }
    }
    k
}

/// r 행이 바로 위 묶음(grp — 지난번에 한 원 행을 나눈 줄들)에 드는가.
///
/// 도면번호가 같고 바로 이어진 줄이어야 하며, 지난번에 돌린 흔적(묶음이나 r 의 경로 칸이 참)이 있어야 한다(처음 돌리는 엑셀의 같은 줄 둘은 묶지 않음).
/// 그다음 r 의 경로가 묶음 안 경로와 같으면 따로 있는 같은 줄 → 안 묶음 / 묶음에 없는 다른 경로면 나눈 줄 → 묶음 /
/// r 의 경로가 비었으면(남는 줄을 비웠던 경우) 우리 열(경로·단계·복사 여부) 밖 원래 열이 같을 때만 묶음.
fn joins(wb: &Xlsx, ws: &Sheet, grp: &[u32], r: u32, src_col: u32, dst_col: u32, ours: &HashSet<u32>) -> bool {
    if *grp.last().unwrap() != r - 1 {
        return false;
    }
    let first = grp[0];
    if txt(&ws.value(wb, r, src_col)) != txt(&ws.value(wb, first, src_col)) {
        return false;
    }
    let have: Vec<String> = grp.iter().map(|x| txt(&ws.value(wb, *x, dst_col))).collect();
    let v = txt(&ws.value(wb, r, dst_col));
    if v.is_empty() && !have.iter().any(|h| !h.is_empty()) {
        return false;
    }
    if !v.is_empty() {
        return !have.contains(&v);
    }
    for c in 1..=ws.max_column() {
        if !ours.contains(&c) && ws.value(wb, r, c) != ws.value(wb, first, c) {
            return false;
        }
    }
    true
}

/// 경로 칸 메모 — 추가 규칙으로 찾았으면 [`NOTE_PREFIX`] 메모를 달고, 아니면 우리 메모만 지운다(사용자가 단 다른 메모는 그대로).
fn set_note(ws: &mut Sheet, r: u32, c: u32, notes: &[String]) {
    if let Some(old) = ws.comment(r, c) {
        if !old.text.starts_with(NOTE_PREFIX) {
            return;
        }
    }
    if notes.is_empty() {
        ws.set_comment(r, c, None);
    } else {
        ws.set_comment(r, c, Some(Comment { text: format!("{NOTE_PREFIX}{}", notes.join(" / ")), author: "ErgoHub".into() }));
    }
}

/// 설정 열이 경로 열보다 오른쪽이면 1단계가 끼운 단계 열 수(k)만큼 민 자리(설정값은 그대로).
fn shifted(col: u32, pcol: Option<u32>, k: u32) -> u32 {
    match pcol {
        Some(p) if k > 0 && col > p => col + k,
        _ => col,
    }
}

/// (경로 열 번호 또는 None, 그 오른쪽 "경로1"… 단계 열 수). 2단계가 설정 열을 맞출 때 쓴다.
fn step_shift(wb: &Xlsx, ws: &Sheet, header_row: u32, path_col_letter: &str) -> Result<(Option<u32>, u32), String> {
    let pl = path_col_letter.trim();
    if pl.is_empty() {
        return Ok((None, 0));
    }
    let pcol = col_of(pl)?;
    Ok((Some(pcol), step_cols(wb, ws, header_row, pcol)))
}

/// 머리글 행 찾기 — `src_col` 이 있으면 그 열을 위에서부터, 없거나 못 찾으면 격자를 행 우선으로 본다.
fn header_row_in(wb: &Xlsx, ws: &Sheet, src_col: Option<u32>, header: &str) -> Option<u32> {
    let scan = HEADER_SCAN_ROWS.min(ws.max_row());
    let hit = |r: u32, c: u32| ws.value(wb, r, c).map(|v| v.truthy() && v.py_str().contains(header)).unwrap_or(false);
    if let Some(sc) = src_col {
        if let Some(r) = (1..=scan).find(|r| hit(*r, sc)) {
            return Some(r);
        }
    }
    ws.scan_rows(scan).find(|(r, c)| hit(*r, *c)).map(|(r, _)| r)
}

/// (도면번호 열 번호, 머리글 행). 못 찾으면 E열·1행.
pub fn find_header(wb: &Xlsx, ws: &Sheet, col_letter: &str, header_text: &str) -> Result<(u32, u32), String> {
    let mut src_col: Option<u32> = if col_letter.trim().is_empty() { None } else { Some(col_of(col_letter)?) };
    let header_row = header_row_in(wb, ws, src_col, header_text);
    if src_col.is_none() {
        // 열을 안 줬으면 머리글을 찾은 칸의 열이 도면번호 열
        let scan = HEADER_SCAN_ROWS.min(ws.max_row());
        src_col = ws.scan_rows(scan).find(|(r, c)| ws.value(wb, *r, *c).map(|v| v.truthy() && v.py_str().contains(header_text)).unwrap_or(false)).map(|(_, c)| c);
    }
    Ok((src_col.unwrap_or(5), header_row.unwrap_or(1)))
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct ProcessResult {
    pub ok: u32,
    pub multi: u32,
    pub miss: u32,
    pub cp_ok: u32,
    pub cp_skip: u32,
    pub cp_excl: u32,
    pub cp_fail: u32,
    /// 대체 문구로 찾은 행 수(옛 이름)
    pub o_equiv: u32,
    pub subst: u32,
    pub alpha_drop: u32,
    pub out: String,
    pub copy_dir: String,
    pub step_cols: u32,
    pub rows_added: u32,
}

struct Item {
    row: u32,
    rows: Vec<u32>,
    miss: bool,
    lines: Vec<(String, Vec<String>)>,
    notes: Vec<String>,
    stat: Option<String>,
}

fn abs_dir_of(excel: &str) -> String {
    let p = Path::new(excel);
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    abs.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default()
}

const SAVE_FAIL: &str = "저장 실패\n엑셀에서 해당 파일을 열어두었다면 닫고 다시 실행하세요.";

/// 1단계 전체 작업. 입력 오류·중지(색인 중)·저장 실패는 Err(안내 문구).
///
/// 1.9.0(사용자 2026-10-07): 경로 열에는 받아 둔 원본만(`copy_each` — 복사를 끄면 첫 번째 찾은 경로 하나, 제외·중복으로 건너뜀·복사 실패는
/// "복사 여부" 열에만). 경로 열 바로 오른쪽에 "경로1"… 단계 열(검색 폴더 아래 폴더 이름)을 끼우고(이미 있으면 다시 씀),
/// 받아 둔 원본이 여럿이면 원 행을 복사해 한 줄에 경로 하나로 나눈다.
/// 조항 1·2로 찾은 행은 로그 매칭 방식에 태그가 붙고, 복사여부 열 문구 뒤에 ` / 안내` 가 붙으며(복사할 때), 경로 칸에 메모가 달린다.
pub fn process(cfg: &ProcessCfg, log: Log, stop: &Arc<AtomicBool>, progress: Progress, env: &InvEnv) -> Result<ProcessResult, String> {
    if !Path::new(&cfg.excel).is_file() {
        return Err(format!("엑셀 파일이 없습니다:\n{}", cfg.excel));
    }
    if cfg.dirs.is_empty() {
        return Err("검색할 폴더를 1개 이상 추가하세요.".into());
    }

    let mut cidx = CopyIndex::build(&IndexCfg::from_process(cfg), log, Some(stop.clone()), env)?;
    if cidx.idx.is_empty() {
        return Err("검색된 파일이 없습니다.\n검색 폴더와 확장자 설정을 확인하세요.".into());
    }
    if is_stopped(stop) {
        return Err("사용자가 중지했습니다.".into());
    }

    let mut wb = Xlsx::open(Path::new(&cfg.excel)).map_err(|e| format!("엑셀을 열지 못했습니다: {e}"))?;
    let sheet = if !cfg.sheet.is_empty() && wb.sheet_names().contains(&cfg.sheet) { Some(cfg.sheet.as_str()) } else { None };
    let mut ws = wb.load_sheet(sheet).map_err(|e| format!("엑셀을 읽지 못했습니다: {e}"))?;

    let header = cfg.header_text.as_str();
    let (src_col0, header_row): (u32, u32);
    if !cfg.source_col.trim().is_empty() {
        let sc = col_of(&cfg.source_col)?;
        // 설정 열에서 먼저, 못 찾으면 격자 전체에서, 그래도 없으면 1행
        header_row = match header_row_in(&wb, &ws, Some(sc), header) {
            Some(r) => r,
            None => {
                log(&format!("[안내] '{header}' 머리글을 못 찾아 1행을 머리글로 간주합니다."));
                1
            }
        };
        src_col0 = sc;
    } else {
        let scan = HEADER_SCAN_ROWS.min(ws.max_row());
        let mut f: Option<(u32, u32)> = None;
        for (r, c) in ws.scan_rows(scan) {
            if let Some(v) = ws.value(&wb, r, c) {
                if v.truthy() && v.py_str().contains(header) {
                    f = Some((c, r));
                    break;
                }
            }
        }
        let (c, r) = f.unwrap_or((3, 1));
        src_col0 = c;
        header_row = r;
    }

    let dst_col = col_of(&cfg.write_col)?;
    let is_folder = cfg.path_type == "folder";

    // 지난번에 끼운 단계 열 — 경로 열 오른쪽 설정 열(도면번호·복사 여부)은 그만큼 밀린 자리(설정값은 그대로)
    let k_old = step_cols(&wb, &ws, header_row, dst_col);
    let src_col = if !cfg.source_col.trim().is_empty() { shifted(src_col0, Some(dst_col), k_old) } else { src_col0 };
    let pre_stat = if !cfg.status_col.trim().is_empty() { shifted(col_of(&cfg.status_col)?, Some(dst_col), k_old) } else { dst_col + 1 + k_old };
    let mut ours: HashSet<u32> = HashSet::new();
    ours.insert(dst_col);
    ours.insert(pre_stat);
    ours.extend(dst_col + 1..dst_col + 1 + k_old);

    if !truthy(&ws.value(&wb, header_row, dst_col)) {
        ws.set_value(header_row, dst_col, Some(if cfg.path_type == "file" { "파일 위치" } else { "폴더 위치" }));
    }

    let mut copy_dir = String::new();
    let mut copy_dir_new = false; // 이번에 만든 폴더인가 — 아무것도 복사하지 못하면 빈 폴더를 남기지 않는다
    if cfg.do_copy {
        copy_dir = join(&abs_dir_of(&cfg.excel), &cfg.copy_dir);
        copy_dir_new = !Path::new(&copy_dir).exists();
        std::fs::create_dir_all(&copy_dir).map_err(|e| format!("복사 폴더를 만들지 못했습니다: {e}"))?;
        log(&format!("[복사] 대상 폴더: {copy_dir}"));
    }

    // 0) 묶음 — 지난번에 한 원 행을 나눈 줄들은 한 묶음으로 다시 쓴다(줄이 불어나지 않게, `joins`).
    let mut groups: Vec<Vec<u32>> = Vec::new();
    let mut blank = 0;
    for r in header_row + 1..=ws.max_row() {
        let key = ws.value(&wb, r, src_col);
        if key.as_ref().map(|k| k.py_str().trim().is_empty()).unwrap_or(true) {
            blank += 1;
            if blank >= BLANK_ROWS_STOP {
                log("[안내] 빈 행이 계속되어 여기서 마칩니다.");
                break;
            }
            continue;
        }
        blank = 0;
        let join_it = groups.last().map(|g| joins(&wb, &ws, g, r, src_col, dst_col, &ours)).unwrap_or(false);
        if join_it {
            groups.last_mut().unwrap().push(r);
        } else {
            groups.push(vec![r]);
        }
    }

    // 1) 찾기·복사 — 엑셀에는 아직 쓰지 않고 묶음별 결과만 모은다(단계 열 수를 알아야 열을 끼운다).
    let mut res = ProcessResult::default();
    let mut items: Vec<Item> = Vec::new();
    log(&"-".repeat(60));

    let n_groups = groups.len();
    for (i, grp) in groups.iter().enumerate() {
        if is_stopped(stop) {
            log("[중지] 사용자가 중지했습니다. 여기까지 결과를 저장합니다.");
            break;
        }
        progress(i + 1, n_groups);
        let r = grp[0];
        let key = ws.value(&wb, r, src_col).map(|v| v.py_str()).unwrap_or_default();

        if cfg.skip_if_filled && grp.iter().all(|x| truthy(&ws.value(&wb, *x, dst_col))) {
            continue;
        }

        let (paths, how) = cidx.find_files(&key, cfg.strip_paren, Some(&cfg.subst), log);

        if paths.is_empty() {
            items.push(Item { row: r, rows: grp.clone(), miss: true, lines: vec![], notes: vec![], stat: if cfg.do_copy { Some("파일 없음".into()) } else { None } });
            res.miss += 1;
            log(&format!("  {r:>5}행  {key:<22} → 없음"));
            continue;
        }

        let mut outs: Vec<String> = Vec::new();
        for p in &paths {
            let v = if is_folder { dirname(p) } else { p.clone() };
            if !outs.contains(&v) {
                outs.push(v);
            }
        }
        if outs.len() == 1 {
            res.ok += 1;
        } else {
            res.multi += 1;
        }

        let notes = match_notes(&how);
        if how.contains(TAG_SUBST) {
            res.o_equiv += 1;
        }
        if how.contains(TAG_ALPHA_DROP) {
            res.alpha_drop += 1;
        }

        let (mut cp_txt, mut stat) = (String::new(), None);
        let got: Vec<String>;
        if cfg.do_copy {
            let (msg, code, g) = copy_each(&paths, &copy_dir, cfg, &cidx.excluded);
            got = g;
            let mut parts = vec![msg.clone()];
            parts.extend(notes.iter().cloned());
            stat = Some(parts.join(" / "));
            match code {
                CopyCode::Fail => res.cp_fail += 1,
                CopyCode::Skip => res.cp_skip += 1,
                CopyCode::Excluded => res.cp_excl += 1,
                CopyCode::Ok => res.cp_ok += 1,
            }
            cp_txt = format!("  |  {msg}");
        } else {
            got = paths.iter().take(1).cloned().collect(); // 복사를 끄면 첫 번째 찾은 경로 하나
        }

        let mut shown: Vec<String> = Vec::new();
        for p in &got {
            let v = if is_folder { dirname(p) } else { p.clone() };
            if !shown.contains(&v) {
                shown.push(v);
            }
        }
        let lines = shown.into_iter().map(|v| {
            let st = path_steps(&v, &cfg.dirs, is_folder);
            (v, st)
        }).collect();
        items.push(Item { row: r, rows: grp.clone(), miss: false, notes, stat, lines });

        let mark = if outs.len() == 1 { String::new() } else { format!(" [중복 {}건]", outs.len()) };
        log(&format!("  {r:>5}행  {key:<22} → {how}{mark}{cp_txt}"));
    }
    res.subst = res.o_equiv;

    // 2) 단계 열 끼우기 — 지난번 단계 열이 있으면 그 열을 다시 쓰고 모자란 만큼만 그 오른쪽에 끼운다.
    let need = items.iter().flat_map(|it| it.lines.iter().map(|(_, st)| st.len() as u32)).max().unwrap_or(0);
    let add = need.saturating_sub(k_old);
    if add > 0 {
        ws.insert_cols(dst_col + 1 + k_old, add);
    }
    let k = k_old + add;
    for j in 1..=k {
        ws.set_value(header_row, dst_col + j, Some(&step_header(j)));
    }

    let stat_col = if !cfg.status_col.trim().is_empty() {
        if pre_stat >= dst_col + 1 + k_old {
            pre_stat + add
        } else {
            pre_stat
        }
    } else {
        dst_col + 1 + k
    };

    let mut msg = format!("[안내] 도면번호: {}열 ({}행부터)  /  경로: {}열", col_letter(src_col), header_row + 1, col_letter(dst_col));
    if k > 0 {
        msg.push_str(&format!("  /  경로 단계: {}~{}열", col_letter(dst_col + 1), col_letter(dst_col + k)));
    }
    msg.push_str(&format!("  /  복사여부: {}열", col_letter(stat_col)));
    log(&msg);

    if cfg.do_copy && !truthy(&ws.value(&wb, header_row, stat_col)) {
        ws.set_value(header_row, stat_col, Some("복사 여부"));
    }

    // 3) 쓰기 — 아래 묶음부터(행을 끼워도 위쪽 행 번호가 그대로). 받아 둔 원본 하나에 한 줄.
    let mut rows_added = 0u32;
    for it in items.iter().rev() {
        let (r, g) = (it.row, it.rows.len());
        let n_lines = it.lines.len().max(1);
        if n_lines > g {
            ws.insert_rows(r + g as u32, (n_lines - g) as u32);
            for n in g..n_lines {
                ws.copy_row(r, r + n as u32);
            }
            rows_added += (n_lines - g) as u32;
        }
        for n in 0..n_lines.max(g) {
            let rr = r + n as u32;
            let line = it.lines.get(n);
            let mut steps: Vec<String> = Vec::new();
            if it.miss && n == 0 {
                ws.set_value(rr, dst_col, Some(&cfg.not_found));
                ws.set_hyperlink(rr, dst_col, None);
                set_note(&mut ws, rr, dst_col, &[]);
            } else if let Some((v, st)) = line {
                ws.set_value(rr, dst_col, Some(v));
                steps = st.clone();
                if cfg.hyperlink {
                    ws.set_hyperlink(rr, dst_col, Some(v));
                    ws.set_style_hyperlink(&mut wb, rr, dst_col);
                }
                set_note(&mut ws, rr, dst_col, &it.notes);
            } else {
                // 받아 둔 원본이 없음(제외 폴더·복사 실패)·남는 옛 줄 — 경로 열 비움
                ws.set_value(rr, dst_col, None);
                ws.set_hyperlink(rr, dst_col, None);
                set_note(&mut ws, rr, dst_col, &[]);
            }
            for j in 1..=k {
                ws.set_value(rr, dst_col + j, steps.get(j as usize - 1).map(|s| s.as_str()));
            }
            if let Some(s) = &it.stat {
                ws.set_value(rr, stat_col, Some(s));
            }
        }
    }

    let out_path = if cfg.overwrite_excel {
        cfg.excel.clone()
    } else {
        let (base, ext) = splitext(&cfg.excel);
        format!("{base}_경로추가{ext}")
    };
    wb.save(ws, Path::new(&out_path)).map_err(|e| if e == "PermissionError" { SAVE_FAIL.to_string() } else { format!("저장 실패\n{e}") })?;

    // 복사한 파일이 하나도 없으면(찾은 도면 0개·모두 실패) 이번에 만든 빈 폴더는 치운다 — 폴더만 생기고 '완료' 로 끝나 보이지 않게(비어 있을 때만 지워진다)
    if copy_dir_new && res.cp_ok + res.cp_skip == 0 {
        let _ = std::fs::remove_dir(&copy_dir);
    }
    res.out = out_path;
    res.copy_dir = copy_dir;
    res.step_cols = k;
    res.rows_added = rows_added;
    Ok(res)
}

// ---------------------------------------------------------------------------
// 2단계 : 분류명칭별 배포 (옛 도구 그대로)
// ---------------------------------------------------------------------------
/// 엑셀에서 분류명칭과 건수를 읽는다(등장 순서 유지). cfg 는 [`distribute_cfg`] 결과.
pub fn read_classes(cfg: &DistributeCfg) -> Result<Vec<(String, u32)>, String> {
    let mut wb = Xlsx::open(Path::new(&cfg.excel)).map_err(|e| format!("엑셀을 열지 못했습니다: {e}"))?;
    let ws = wb.load_sheet(None).map_err(|e| format!("엑셀을 읽지 못했습니다: {e}"))?;
    let (mut src_col, header_row) = find_header(&wb, &ws, &cfg.source_col, &cfg.header_text)?;
    let mut ccol = col_of(&cfg.class_col)?;
    // 1.9.0: 경로 열 오른쪽 설정 열은 단계 열 수만큼 밀린 자리를 읽는다
    let (pcol, k) = step_shift(&wb, &ws, header_row, &cfg.path_col)?;
    if !cfg.source_col.trim().is_empty() {
        src_col = shifted(src_col, pcol, k);
    }
    ccol = shifted(ccol, pcol, k);

    let mut counts: BTreeMap<usize, (String, u32)> = BTreeMap::new();
    let mut order: Vec<String> = Vec::new();
    for r in header_row + 1..=ws.max_row() {
        let key = ws.value(&wb, r, src_col);
        let cls = ws.value(&wb, r, ccol);
        if key.as_ref().map(|k| k.py_str().trim().is_empty()).unwrap_or(true) {
            continue;
        }
        let Some(cls) = cls.filter(|c| !c.py_str().trim().is_empty()) else { continue };
        let name = cls.py_str().trim().to_string();
        match order.iter().position(|n| *n == name) {
            Some(i) => counts.get_mut(&i).unwrap().1 += 1,
            None => {
                counts.insert(order.len(), (name.clone(), 1));
                order.push(name);
            }
        }
    }
    Ok(counts.into_values().collect())
}

#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct DistributeResult {
    pub ok: u32,
    pub skip: u32,
    pub fail: u32,
    pub nomap: u32,
    pub nofile: u32,
    pub noclass: u32,
    /// 분류명칭 제외 단어에 걸린 행 수
    pub excl: u32,
    pub out: String,
    pub folders: usize,
    /// 만든 폴더(만든 순서) — `explorer::open_after_distribute` 에 넘긴다
    pub made_dirs: Vec<String>,
}

/// 작업 폴더의 파일을 분류명칭별 지정 폴더로 복사. `mapping` 은 [`class_map_of`] 결과.
pub fn distribute(cfg: &DistributeCfg, mapping: &[(String, String)], log: Log, stop: &Arc<AtomicBool>, progress: Progress, env: &InvEnv) -> Result<DistributeResult, String> {
    if !Path::new(&cfg.excel).is_file() {
        return Err(format!("엑셀 파일이 없습니다:\n{}", cfg.excel));
    }
    let work = cfg.work_dir.as_str();
    if !Path::new(work).is_dir() {
        return Err(format!("작업 폴더가 없습니다:\n{work}"));
    }
    if mapping.is_empty() {
        return Err("분류명칭별 폴더를 먼저 지정하세요.".into());
    }

    let mut cidx = CopyIndex::build(&IndexCfg::work_dir(work, cfg.work_recursive), log, Some(stop.clone()), env)?;
    if cidx.idx.is_empty() {
        return Err(format!("작업 폴더에 파일이 없습니다:\n{work}"));
    }

    let mut wb = Xlsx::open(Path::new(&cfg.excel)).map_err(|e| format!("엑셀을 열지 못했습니다: {e}"))?;
    let mut ws = wb.load_sheet(None).map_err(|e| format!("엑셀을 읽지 못했습니다: {e}"))?;
    let (mut src_col, header_row) = find_header(&wb, &ws, &cfg.source_col, &cfg.header_text)?;
    let mut ccol = col_of(&cfg.class_col)?;
    let pcol: Option<u32> = if cfg.path_col.trim().is_empty() { None } else { Some(col_of(&cfg.path_col)?) };
    // 기본 결과 열 : 경로열 + 2  (K경로 / L복사여부 / M분류복사)
    // 1.9.0: 경로 열 오른쪽에 "경로1"… 단계 열이 있으면 그만큼 건너뛴다(K경로 / L~경로N / 복사여부 / 분류복사)
    let (_p, k) = step_shift(&wb, &ws, header_row, &cfg.path_col)?;
    if !cfg.source_col.trim().is_empty() {
        src_col = shifted(src_col, pcol, k);
    }
    ccol = shifted(ccol, pcol, k);
    let rcol = if !cfg.result_col.trim().is_empty() {
        shifted(col_of(&cfg.result_col)?, pcol, k)
    } else if let Some(p) = pcol {
        p + 2 + k
    } else {
        ccol + 1
    };

    let sub: String = cfg.date_dir.trim().chars().filter(|c| !"\\/:*?\"<>|".contains(*c)).collect();

    let excl_words = split_kws(&cfg.class_excl_kws);
    log(&format!("[안내] 분류명칭: {}열  /  결과 기록: {}열", col_letter(ccol), col_letter(rcol)));
    log(&format!("[작업] 원본 폴더: {work}"));
    if !sub.is_empty() {
        log(&format!("[폴더] 각 지정 폴더 안에 '{sub}' 폴더를 만들어 저장합니다"));
    }
    if !excl_words.is_empty() {
        log(&format!(
            "[제외] 분류명칭에 {} 배포하지 않습니다: {}",
            if CLASS_EXCL_MATCH == "exact" { "이 단어와 같으면" } else { "이 단어가 들어 있으면" },
            excl_words.join(" | ")
        ));
    }

    if !truthy(&ws.value(&wb, header_row, rcol)) {
        ws.set_value(header_row, rcol, Some("분류 복사"));
    }

    let rows: Vec<u32> = (header_row + 1..=ws.max_row()).collect();
    let mut blank = 0;
    let mut res = DistributeResult::default();
    let mut made: HashSet<String> = HashSet::new();
    let mut made_order: Vec<String> = Vec::new();
    log(&"-".repeat(60));

    let n_rows = rows.len();
    for (i, r) in rows.into_iter().enumerate() {
        if is_stopped(stop) {
            log("[중지] 사용자가 중지했습니다. 여기까지 결과를 저장합니다.");
            break;
        }
        progress(i + 1, n_rows);

        let key = ws.value(&wb, r, src_col);
        let Some(key) = key.filter(|k| !k.py_str().trim().is_empty()).map(|k| k.py_str()) else {
            blank += 1;
            if blank >= BLANK_ROWS_STOP {
                log("[안내] 빈 행이 계속되어 여기서 마칩니다.");
                break;
            }
            continue;
        };
        blank = 0;

        let cls = ws.value(&wb, r, ccol);
        let Some(cls) = cls.filter(|c| !c.py_str().trim().is_empty()) else {
            ws.set_value(r, rcol, Some("분류 없음"));
            res.noclass += 1;
            continue;
        };
        let name = cls.py_str().trim().to_string();
        if let Some(hit) = class_excluded(&name, &excl_words, None) {
            ws.set_value(r, rcol, Some(&class_excl_text(&hit)));
            res.excl += 1;
            log(&format!("  {r:>5}행  {key:<20} → {} ({name})", class_excl_text(&hit)));
            continue;
        }
        let base_dest = mapping.iter().find(|(k, _)| *k == name).map(|(_, v)| v.as_str()).filter(|v| !v.is_empty());
        let dest = match base_dest {
            Some(b) if !sub.is_empty() => Some(join(b, &sub)),
            Some(b) => Some(b.to_string()),
            None => None,
        };
        let Some(dest) = dest else {
            ws.set_value(r, rcol, Some("폴더 미지정"));
            res.nomap += 1;
            log(&format!("  {r:>5}행  {key:<20} → 폴더 미지정 ({name})"));
            continue;
        };

        // 작업 폴더에서 파일 찾기 : 경로열의 파일명 우선, 없으면 도면번호로 매칭
        let mut src: Option<String> = None;
        if let Some(pc) = pcol {
            if let Some(v) = ws.value(&wb, r, pc) {
                let vs = v.py_str();
                if v.truthy() && !vs.trim().is_empty() && !vs.trim().starts_with('※') {
                    let first = vs.split(" | ").next().unwrap_or("").trim().to_string();
                    let cand = join(work, &basename(&first));
                    if Path::new(&cand).is_file() {
                        src = Some(cand);
                    }
                }
            }
        }
        if src.is_none() {
            let (paths, _how) = cidx.find_files(&key, cfg.strip_paren, None, log);
            src = paths.into_iter().next();
        }
        let Some(src) = src else {
            ws.set_value(r, rcol, Some("작업 파일 없음"));
            res.nofile += 1;
            log(&format!("  {r:>5}행  {key:<20} → 작업 폴더에 파일 없음"));
            continue;
        };

        // 이번에 처음 만드는 폴더인가 — 복사가 실패하면 빈 폴더를 남기지 않는다(`dest` 가 이미 있었으면 건드리지 않는다)
        let fresh = !made.contains(&dest) && !Path::new(&dest).exists();
        if !made.contains(&dest) {
            match std::fs::create_dir_all(&dest) {
                Ok(()) => {
                    made.insert(dest.clone());
                    made_order.push(dest.clone());
                }
                Err(e) => {
                    ws.set_value(r, rcol, Some(&format!("폴더 생성 실패({})", strerror_of(&e))));
                    res.fail += 1;
                    continue;
                }
            }
        }

        let (msg, done) = copy_one(&src, &dest, &cfg.dup_action);
        if !done && fresh && std::fs::remove_dir(&dest).is_ok() {
            made.remove(&dest);
            made_order.pop();
        }
        let suffix = if sub.is_empty() { String::new() } else { format!("\\{sub}") };
        ws.set_value(r, rcol, Some(&format!("{msg} → {name}{suffix}")));
        if !done {
            res.fail += 1;
        } else if msg == "이미 있음" || msg == "동명이 파일 - 최초본 유지" {
            res.skip += 1;
        } else {
            res.ok += 1;
        }
        log(&format!("  {r:>5}행  {key:<20} → {name}{suffix}  |  {msg}"));
    }

    let out = if cfg.overwrite_excel {
        cfg.excel.clone()
    } else {
        let (base, ext) = splitext(&cfg.excel);
        if base.ends_with("_분류완료") {
            format!("{base}{ext}")
        } else {
            format!("{base}_분류완료{ext}")
        }
    };
    wb.save(ws, Path::new(&out)).map_err(|e| if e == "PermissionError" { SAVE_FAIL.to_string() } else { format!("저장 실패\n{e}") })?;

    res.out = out;
    res.folders = made.len();
    res.made_dirs = made_order;
    Ok(res)
}

fn strerror_of(e: &std::io::Error) -> String {
    let s = e.to_string();
    match s.rfind(" (os error") {
        Some(i) => s[..i].to_string(),
        None => s,
    }
}

/// 옛 classmap.ini -> (분류명칭->폴더, 설정). 평소 경로는 설정 `classify` 섹션이고, 이 함수는 옛 파일을 직접 읽어야 할 때만 쓴다.
/// 원본 `read_classmap_ini`(configparser 키 소문자 접기 포함, `win_path` 정규화).
pub fn read_classmap_ini(path: &Path) -> (Vec<(String, String)>, BTreeMap<&'static str, String>) {
    let text = std::fs::read(path).ok().map(|b| String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&b)).into_owned()).unwrap_or_default();
    let mut section = String::new();
    let mut map: Vec<(String, String)> = Vec::new();
    let mut conf: BTreeMap<String, String> = BTreeMap::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') {
            continue;
        }
        if let Some(s) = l.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            section = s.to_string();
            continue;
        }
        let Some(i) = l.find(['=', ':']) else { continue };
        let (k, v) = (l[..i].trim().to_lowercase(), l[i + 1..].trim().to_string());
        if section == "분류폴더" {
            if !v.trim().is_empty() {
                map.retain(|(kk, _)| *kk != k);
                map.push((k, win_path(&v)));
            }
        } else if section == "설정" {
            conf.insert(k, v);
        }
    }
    let g = |k: &str, d: &str| conf.get(k).cloned().unwrap_or_else(|| d.to_string());
    let mut out = BTreeMap::new();
    out.insert("WORK_DIR", win_path(&g("work_dir", "")));
    out.insert("CLASS_COL", g("class_col", "I"));
    out.insert("PATH_COL", g("path_col", ""));
    out.insert("RESULT_COL", g("result_col", ""));
    (map, out)
}
