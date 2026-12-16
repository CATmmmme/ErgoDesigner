//! 편집 화면 계약 시험(구현자 시험 edit.rs 와 따로): design-plan 1.3(62줄 모든 op 는 역 op·undo 스택은 Rust 하나)·
//! 2.2(127줄 저널: 저장 안 한 편집을 덧붙이고 정상 저장·닫기 때 지움)·8.6(371줄 undo)에서 정한 기대값.
use pad_app::Docs;
use serde_json::{Value, json};
use std::{error::Error as StdError, fs, path::{Path, PathBuf}};

type TestResult = Result<(), Box<dyn StdError>>;

mod tmp_dir;
fn dir(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    tmp_dir::temp_dir("pad-app-contract", name)
}

const SAMPLE: &str = r#"{
  "id": "d1",
  "meta": { "title": "보", "format_version": { "major": 1, "minor": 0 }, "units_system": "SI" },
  "sections": [
    { "id": "s1", "name": "본문", "kind": "flow",
      "regions": [ { "id": "r1", "type": "math", "calc": true, "source": "F := m * a\nsecond" } ],
      "children": [] }
  ]
}
"#;

fn write_sample(path: &Path) -> TestResult {
    let (doc, _) = pad_file::from_str(SAMPLE)?;
    pad_file::write(path, &doc)?;
    Ok(())
}

fn journal_of(p: &Path) -> PathBuf {
    PathBuf::from(format!("{}.journal", p.display()))
}

fn new_docs(d: &Path) -> Docs {
    let mut docs = Docs::default();
    docs.set_data_dir(d.join("data"));
    docs
}

fn id_in(v: &Value) -> Result<String, Box<dyn StdError>> {
    Ok(v["id"].as_str().ok_or_else(|| format!("id 없음(복구 질문?): {v}"))?.to_owned())
}

/// 파일을 연다 — 복구 질문이 오면 시험 잘못이므로 오류.
fn open(docs: &mut Docs, path: &Path) -> Result<String, Box<dyn StdError>> {
    id_in(&docs.open(path)?)
}

fn text_of(docs: &Docs, id: &str) -> Result<String, Box<dyn StdError>> {
    Ok(pad_file::to_string(docs.document(id).ok_or("문서 없음")?)?)
}

fn set(region: &str, source: &str) -> Value {
    json!({ "op": "set_source", "region": region, "source": source })
}

fn insert_after(after: Option<&str>) -> Value {
    json!({ "op": "insert_region", "after": after })
}

fn order(u: &Value) -> Vec<String> {
    u["order"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_owned)).collect()).unwrap_or_default()
}

/// 외부 의존 없는 xorshift64 — 시드가 같으면 같은 순서.
struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % n as u64).unwrap_or(0)
    }
}

/// 무작위 apply(삽입·식·이동·삭제)·undo·redo `steps` 번.
fn random_session(docs: &mut Docs, id: &str, rng: &mut Rng, steps: usize) -> TestResult {
    let mut ids = order(&docs.undo(id)?); // undo 할 게 없으면 변화 없이 순서만 준다
    for n in 0..steps {
        let r = ids[rng.below(ids.len())].clone();
        let a = ids[rng.below(ids.len())].clone();
        let u = match rng.below(8) {
            0 | 1 => docs.apply(id, &insert_after(Some(&r)))?,
            2..=4 => docs.apply(id, &set(&r, &format!("v{n} := {n} m")))?,
            5 if r != a => docs.apply(id, &json!({ "op": "move_region", "region": r, "after": a }))?,
            6 if ids.len() > 1 => docs.apply(id, &json!({ "op": "delete_region", "region": r }))?,
            _ if rng.below(2) == 0 => docs.undo(id)?,
            _ => docs.redo(id)?,
        };
        ids = order(&u);
    }
    Ok(())
}

#[test]
fn regression_random_orders_then_crash_recover_equals_memory() -> TestResult {
    for seed in 1..=16_u64 {
        let d = dir(&format!("random-{seed}"))?;
        let path = d.join("a.odpad");
        write_sample(&path)?;
        let original = fs::read_to_string(&path)?;
        let mut docs = new_docs(&d);
        let id = open(&mut docs, &path)?;
        random_session(&mut docs, &id, &mut Rng::new(seed), 60)?;
        let memory = text_of(&docs, &id)?;
        drop(docs); // 강제 종료 흉내

        let mut docs = new_docs(&d);
        let q = docs.open(&path)?;
        match q.get("recover") {
            Some(q) => {
                let s = docs.recover(q["journal"].as_str().ok_or("journal")?)?;
                assert_eq!(text_of(&docs, &id_in(&s)?)?, memory, "시드 {seed}: 복구본 == 버리기 직전 메모리");
                assert_eq!(s["dirty"], true, "시드 {seed}: 복구한 문서는 저장 안 함");
            }
            // 저널이 저장본과 같으면 묻지 않는다 — 그때는 메모리도 저장본과 같아야 한다.
            None => assert_eq!(memory, original, "시드 {seed}: 질문 없이 열렸는데 메모리가 저장본과 다르다"),
        }
        assert_eq!(fs::read_to_string(&path)?, original, "시드 {seed}: 복구 질문만으로 파일이 바뀌면 안 된다");
    }
    Ok(())
}

#[test]
fn regression_save_clears_journal_and_post_save_edits_only_are_recovered() -> TestResult {
    let d = dir("save-close")?;
    let path = d.join("a.odpad");
    write_sample(&path)?;
    let jpath = journal_of(&path);
    let mut docs = new_docs(&d);
    let id = open(&mut docs, &path)?;
    docs.apply(&id, &set("r1", "x := 1 m"))?;
    assert!(jpath.exists());
    assert_eq!(docs.save(&id)?["dirty"], false);
    assert!(!jpath.exists(), "정상 저장 뒤 저널 없음");
    let saved = text_of(&docs, &id)?;

    docs.apply(&id, &set("r1", "x := 2 m"))?;
    docs.apply(&id, &insert_after(Some("r1")))?;
    let memory = text_of(&docs, &id)?;
    assert_ne!(memory, saved);
    drop(docs); // 저장 뒤 편집 → 강제 종료

    let mut docs = new_docs(&d);
    let q = docs.open(&path)?;
    let q = q.get("recover").ok_or("저장 뒤 편집은 복구를 물어야 한다")?;
    assert_eq!(q["applied"], 2, "저장 전 편집은 저널에 없다: 저장 뒤 편집 2개만");
    let rid = id_in(&docs.recover(q["journal"].as_str().ok_or("journal")?)?)?;
    assert_eq!(text_of(&docs, &rid)?, memory, "복구본 == 저장본 + 그 뒤 편집");

    docs.save(&rid)?;
    docs.close(&rid)?;
    assert!(!jpath.exists());
    let again = docs.open(&path)?;
    assert!(again.get("recover").is_none() && again["id"].is_string(), "{again}");
    Ok(())
}

#[test]
fn regression_close_without_save_clears_journal_and_reopen_has_no_prompt() -> TestResult {
    let d = dir("close")?;
    let path = d.join("a.odpad");
    write_sample(&path)?;
    let original = fs::read_to_string(&path)?;
    let mut docs = new_docs(&d);
    let id = open(&mut docs, &path)?;
    docs.apply(&id, &set("r1", "버릴 편집"))?;
    docs.close(&id)?;
    assert!(!journal_of(&path).exists());
    assert!(docs.open(&path)?.get("recover").is_none());
    assert_eq!(fs::read_to_string(&path)?, original);
    Ok(())
}

#[test]
fn regression_mixed_ops_undo_all_redo_all_and_new_op_kills_redo() -> TestResult {
    for seed in 1..=8_u64 {
        let d = dir(&format!("roundtrip-{seed}"))?;
        let path = d.join("a.odpad");
        write_sample(&path)?;
        let mut docs = new_docs(&d);
        let id = open(&mut docs, &path)?;
        let start = text_of(&docs, &id)?;
        let mut rng = Rng::new(seed);
        let mut ids = vec!["r1".to_owned()];
        let mut snaps = vec![start.clone()];
        for n in 0..25 {
            let r = ids[rng.below(ids.len())].clone();
            let u = match rng.below(4) {
                0 => docs.apply(&id, &insert_after(Some(&r)))?,
                1 | 2 => docs.apply(&id, &set(&r, &format!("w{n} := {n}")))?,
                _ if ids.len() > 1 => docs.apply(&id, &json!({ "op": "delete_region", "region": r }))?,
                _ => docs.apply(&id, &json!({ "op": "move_region", "region": r, "after": null }))?,
            };
            ids = order(&u);
            snaps.push(text_of(&docs, &id)?);
        }
        for step in (0..25).rev() {
            docs.undo(&id)?;
            assert_eq!(text_of(&docs, &id)?, snaps[step], "시드 {seed}: undo → {step}");
        }
        assert_eq!(text_of(&docs, &id)?, start, "시드 {seed}: 전부 undo → 처음 바이트");
        for snap in snaps.iter().skip(1) {
            docs.redo(&id)?;
            assert_eq!(&text_of(&docs, &id)?, snap, "시드 {seed}");
        }
        assert_eq!(Some(&text_of(&docs, &id)?), snaps.last(), "시드 {seed}: 전부 redo → 끝 바이트");

        // 새 op 뒤에는 redo 불가(8.6).
        docs.undo(&id)?;
        let live = order(&docs.undo(&id)?);
        assert_eq!(docs.apply(&id, &set(&live[0], "새 길"))?["can_redo"], false, "시드 {seed}: 새 op 뒤 redo 불가");
        let after = text_of(&docs, &id)?;
        assert_eq!(docs.redo(&id)?["can_redo"], false);
        assert_eq!(text_of(&docs, &id)?, after, "시드 {seed}: redo 는 아무것도 바꾸지 않는다");
    }
    Ok(())
}

#[test]
fn regression_discard_keeps_disk_document_and_removes_journal() -> TestResult {
    let d = dir("discard")?;
    let path = d.join("a.odpad");
    write_sample(&path)?;
    let original = fs::read_to_string(&path)?;
    let mut docs = new_docs(&d);
    let id = open(&mut docs, &path)?;
    docs.apply(&id, &set("r1", "잃어도 되는 편집"))?;
    drop(docs);

    let mut docs = new_docs(&d);
    let q = docs.open(&path)?;
    let journal = q["recover"]["journal"].as_str().ok_or("복구 질문")?.to_owned();
    let s = docs.discard(&journal)?; // 거절 → 디스크 문서가 열린다
    assert!(!journal_of(&path).exists(), "거절 뒤 저널 없음");
    assert_eq!(fs::read_to_string(&path)?, original, "디스크 문서 그대로");
    assert_eq!(s["dirty"], false);
    assert_eq!(pad_file::to_string(&pad_file::read(&path)?.0)?, text_of(&docs, &id_in(&s)?)?);
    Ok(())
}

#[test]
fn regression_accepted_recovery_is_marked_unsaved() -> TestResult {
    let d = dir("accept")?;
    let path = d.join("a.odpad");
    write_sample(&path)?;
    let mut docs = new_docs(&d);
    let id = open(&mut docs, &path)?;
    docs.apply(&id, &set("r1", "복구될 편집"))?;
    drop(docs);
    let mut docs = new_docs(&d);
    let q = docs.open(&path)?;
    let s = docs.recover(q["recover"]["journal"].as_str().ok_or("복구 질문")?)?;
    assert_eq!(s["dirty"], true, "수락 직후 저장 안 함 표시");
    let rid = id_in(&s)?;
    assert_eq!(docs.apply(&rid, &set("r1", "이어서"))?["dirty"], true);
    Ok(())
}

#[test]
fn regression_save_as_moves_journal_to_new_path_only() -> TestResult {
    let d = dir("save-as")?;
    let a = d.join("a.odpad");
    let b = d.join("b.odpad");
    write_sample(&a)?;
    let original = fs::read_to_string(&a)?;
    let mut docs = new_docs(&d);
    let id = open(&mut docs, &a)?;
    docs.apply(&id, &set("r1", "첫 편집"))?;
    assert!(journal_of(&a).exists());
    docs.save_as(&id, &b)?;
    assert!(!journal_of(&a).exists(), "옛 경로 저널이 남지 않는다");
    assert!(!journal_of(&b).exists());
    assert_eq!(fs::read_to_string(&a)?, original, "옛 파일은 건드리지 않는다");
    docs.apply(&id, &set("r1", "둘째 편집"))?;
    assert!(journal_of(&b).exists(), "새 경로 편집은 새 경로 저널");
    assert!(!journal_of(&a).exists());
    drop(docs);
    let mut docs = new_docs(&d);
    assert!(docs.open(&a)?.get("recover").is_none(), "옛 경로는 묻지 않는다");
    assert!(docs.open(&b)?.get("recover").is_some(), "새 경로는 묻는다");
    Ok(())
}

#[test]
fn regression_unnamed_doc_save_as_removes_scratch_journal() -> TestResult {
    let d = dir("unnamed")?;
    let mut docs = new_docs(&d);
    let id = id_in(&docs.new_doc()?)?;
    docs.apply(&id, &insert_after(None))?;
    let journals = d.join("data").join("journals");
    let count = |p: &Path| fs::read_dir(p).map_or(0, Iterator::count);
    assert_eq!(count(&journals), 1);
    let b = d.join("n.odpad");
    docs.save_as(&id, &b)?;
    assert_eq!(count(&journals), 0, "앱 데이터 폴더에 임시 저널이 남지 않는다");
    docs.apply(&id, &set("r1", "이름 받은 뒤"))?;
    assert!(journal_of(&b).exists());
    assert_eq!(count(&journals), 0);
    Ok(())
}

#[test]
fn edge_same_file_twice_and_closed_ids_error_without_panic() -> TestResult {
    let d = dir("edge")?;
    let path = d.join("a.odpad");
    write_sample(&path)?;
    let mut docs = new_docs(&d);
    let id = open(&mut docs, &path)?;
    assert_eq!(docs.open(&path)?["id"], id.as_str(), "같은 파일 두 번 열기 = 같은 문서");
    let other = id_in(&docs.new_doc()?)?;
    assert!(docs.save_as(&other, &path).is_err(), "열려 있는 파일 위에 다른 문서를 저장하면 거절");
    docs.close(&id)?;
    assert!(docs.apply(&id, &set("r1", "x")).is_err());
    assert!(docs.undo(&id).is_err());
    assert!(docs.redo(&id).is_err());
    assert!(docs.save(&id).is_err());
    assert!(docs.save_as(&id, &d.join("z.odpad")).is_err());
    assert!(docs.close(&id).is_err(), "두 번 닫기");
    assert!(docs.apply("d999", &set("r1", "x")).is_err());
    assert!(docs.recover("엉뚱.txt").is_err());
    assert!(docs.discard("엉뚱.txt").is_err());
    assert!(!d.join("z.odpad").exists());
    Ok(())
}
