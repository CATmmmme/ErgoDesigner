//! 저장소 시험 — 파이썬 `tests/test_server.py` 의 StoreTests·StoreBigTests 를 같은 뜻으로 옮긴 것(R0625).
//! 이름 옆 `py:` 가 옮겨 온 파이썬 시험이다(대응표는 docs/설계도.md '서버 시험 표').

use note_server::format::*;
use note_server::pairing::Announce;
use note_server::handler::Log;
use note_server::server::{Config, Hooks, Server};
use note_server::store::{disk_free, Clock, FreeFn, OpenMode, StoreError, SyncStore};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

const FID: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const FID2: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
const H1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const H2: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const H3: &str = "3333333333333333333333333333333333333333333333333333333333333333";
const DAY: f64 = 86400.0;
const PLAIN_BIG: i128 = 21 * 1024 * 1024 + 3;

fn meta() -> String {
    let mut v = vec![1u8];
    v.extend(std::iter::repeat_n(b'x', 40));
    base64(&v)
}

fn base64(b: &[u8]) -> String {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}

/// 시험마다 따로 쓰는 임시 폴더(끝나면 지운다)
struct Tmp(PathBuf);
impl Tmp {
    fn new() -> Tmp {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!("ergo-note-server-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&p).unwrap();
        Tmp(p)
    }
    fn data(&self) -> PathBuf {
        self.0.join("data")
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Clone)]
struct Fake(Arc<Mutex<f64>>);
impl Fake {
    fn new() -> Fake {
        Fake(Arc::new(Mutex::new(1_800_000_000.0)))
    }
    fn now() -> Fake {
        Fake(Arc::new(Mutex::new(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs_f64())))
    }
    fn add(&self, d: f64) {
        *self.0.lock().unwrap() += d;
    }
    fn clock(&self) -> Clock {
        let c = self.0.clone();
        Arc::new(move || *c.lock().unwrap())
    }
}

fn open(t: &Tmp, fake: &Fake, days: f64) -> SyncStore {
    SyncStore::open(&t.data(), days, fake.clock(), Arc::new(|p: &Path| disk_free(p))).unwrap()
}

fn is_val(r: &Result<Value, StoreError>) -> bool {
    matches!(r, Err(StoreError::Value(_)))
}

fn ver(v: &Value) -> i64 {
    v["entry"]["version"].as_i64().unwrap()
}

fn put(st: &SyncStore, id: &str, data: &[u8], hmac: &str, base: i64, dev: &str) -> Value {
    st.put(id, data, &meta(), hmac, base as i128, dev).unwrap()
}

fn read_all(st: &SyncStore, id: &str, v: Option<i128>) -> Result<Vec<u8>, StoreError> {
    st.read(id, v).map(|r| r.0)
}

fn big_cipher() -> Vec<u8> {
    let n = (PLAIN_BIG + BIG_CHUNK - 1) / BIG_CHUNK;
    let size = (1 + PLAIN_BIG + n * BIG_OVER) as usize;
    let mut v = vec![b'x'; size];
    v[0] = 2;
    v
}

/// py: StoreBigTests.upload — 5MiB 조각으로 올린다. cut 이 있으면 거기서 끊는다
fn upload(st: &SyncStore, dev: &str, data: &[u8], base: i64, hmac: &str, id: &str, cut: Option<usize>) -> Value {
    let r = st.upload_start(id, data.len() as i128, &meta(), hmac, base as i128, dev).unwrap();
    if r["status"] != "upload" {
        return r;
    }
    let uid = r["upload"].as_str().unwrap().to_string();
    let mut at = 0usize;
    while at < cut.unwrap_or(data.len()) {
        let n = (5 * 1024 * 1024).min(data.len() - at);
        let mut piece: &[u8] = &data[at..at + n];
        st.upload_append(&uid, dev, at as i128, &mut piece, n as i128).unwrap();
        at += n;
    }
    if cut.is_none() {
        st.upload_finish(&uid, dev).unwrap()
    } else {
        r
    }
}

fn uploads_left(t: &Tmp) -> usize {
    std::fs::read_dir(t.data().join("uploads")).map(|d| d.count()).unwrap_or(0)
}

// ---------- py: StoreTests ----------

#[test] // py: test_put_same_conflict_ok
fn put_same_conflict_ok() {
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 30.0);
    let r = put(&st, FID, b"one", H1, 0, "A");
    assert_eq!(r["status"], "ok");
    let v1 = ver(&r);
    assert_eq!(put(&st, FID, b"one", H1, 0, "B")["status"], "same");
    let c = put(&st, FID, b"two", H2, 0, "B");
    assert_eq!(c["status"], "conflict");
    assert_eq!(c["current"]["version"], v1);
    let ok = put(&st, FID, b"two", H2, v1, "B");
    assert_eq!(ok["status"], "ok");
    assert!(ver(&ok) > v1);
    assert_eq!(read_all(&st, FID, None).unwrap(), b"two");
}

#[test] // py: test_delete_tombstone_and_stale_delete
fn delete_tombstone_and_stale_delete() {
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 30.0);
    let v1 = ver(&put(&st, FID, b"one", H1, 0, "A"));
    let v2 = ver(&put(&st, FID, b"two", H2, v1, "B"));
    assert_eq!(st.delete(FID, v1 as i128, "A", None).unwrap()["status"], "conflict"); // 옛 판 기준 삭제는 거절
    let d = st.delete(FID, v2 as i128, "A", None).unwrap();
    assert_eq!(d["status"], "ok");
    assert_eq!(d["entry"]["deleted"], true);
    assert!(matches!(read_all(&st, FID, None), Err(StoreError::NotFound)));
    let ch = st.changes(v2 as i128, true);
    let rows: Vec<(String, bool)> = ch["entries"].as_array().unwrap().iter().map(|e| (e["id"].as_str().unwrap().to_string(), e["deleted"].as_bool().unwrap())).collect();
    assert_eq!(rows, vec![(FID.to_string(), true)]);
    // 묘비 위에 쓰기 = 되살리기(내용을 잃지 않게)
    assert_eq!(put(&st, FID, b"three", H3, v1, "B")["status"], "ok");
    assert_eq!(read_all(&st, FID, None).unwrap(), b"three");
}

#[test] // py: test_changes_since_only_newer
fn changes_since_only_newer() {
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 30.0);
    put(&st, FID, b"1", H1, 0, "A");
    let cur = st.changes(0, true)["cursor"].as_i64().unwrap();
    put(&st, FID2, b"2", H2, 0, "A");
    let ch = st.changes(cur as i128, true);
    let ids: Vec<&str> = ch["entries"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap()).collect();
    assert_eq!(ids, vec![FID2]);
}

#[test] // py: test_history_and_retention
fn history_and_retention() {
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 30.0);
    let v1 = ver(&put(&st, FID, b"old", H1, 0, "A"));
    f.add(DAY);
    put(&st, FID, b"new", H2, v1, "A");
    let hist = st.history(FID, true).unwrap();
    assert_eq!(hist[1]["version"], v1);
    assert_eq!(read_all(&st, FID, Some(v1 as i128)).unwrap(), b"old");
    f.add(31.0 * DAY);
    assert_eq!(st.prune().unwrap(), 1);
    assert!(matches!(read_all(&st, FID, Some(v1 as i128)), Err(StoreError::NotFound)));
    assert_eq!(read_all(&st, FID, None).unwrap(), b"new");
}

#[test] // py: test_put_save_failure_keeps_memory_and_old_blob (R0507 2)
fn put_save_failure_keeps_memory_and_old_blob() {
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 30.0);
    let v1 = ver(&put(&st, FID, b"old", H1, 0, "A"));
    f.add(31.0 * DAY); // v1 이 다음 put 에서 보관 기간 지남
    st.fail_next_state_write();
    assert!(matches!(st.put(FID, b"new", &meta(), H2, v1 as i128, "A"), Err(StoreError::Io(_))));
    assert_eq!(read_all(&st, FID, None).unwrap(), b"old");
    assert_eq!(read_all(&st, FID, Some(v1 as i128)).unwrap(), b"old"); // 저장 실패 -> 옛 blob 그대로
    let r = put(&st, FID, b"new", H2, v1, "A");
    assert_eq!(r["status"], "ok");
    assert!(matches!(read_all(&st, FID, Some(v1 as i128)), Err(StoreError::NotFound)));
    let again = open(&t, &f, 365.0);
    assert_eq!(read_all(&again, FID, None).unwrap(), b"new");
    assert_eq!(again.seq(), ver(&r));
}

#[test] // py: test_delete_save_failure_retry_saves
fn delete_save_failure_retry_saves() {
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 30.0);
    let v1 = ver(&put(&st, FID, b"one", H1, 0, "A"));
    st.fail_next_state_write();
    assert!(matches!(st.delete(FID, v1 as i128, "A", None), Err(StoreError::Io(_))));
    assert_eq!(st.file_entry(FID).unwrap()["deleted"], false);
    assert_eq!(st.delete(FID, v1 as i128, "A", None).unwrap()["entry"]["deleted"], true);
    assert_eq!(open(&t, &f, 30.0).file_entry(FID).unwrap()["deleted"], true);
}

#[test] // py: test_rejects_bad_id_meta_hmac
fn rejects_bad_id_meta_hmac() {
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 30.0);
    let big_a = "A".repeat(64);
    let short = "a".repeat(63);
    for bad in ["../x", big_a.as_str(), short.as_str(), ""] {
        assert!(is_val(&st.put(bad, b"x", &meta(), H1, 0, "A")), "{bad}");
    }
    assert!(is_val(&st.put(FID, b"x", "not base64 !!", H1, 0, "A")));
    assert!(is_val(&st.put(FID, b"x", &meta(), "zz", 0, "A")));
}

#[test] // py: test_vault_header_once
fn vault_header_once() {
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 30.0);
    let kdf = json!({"name": "scrypt", "N": 32768, "r": 8, "p": 1});
    let (salt, check) = (json!("c2FsdA=="), json!(meta()));
    assert!(st.init_vault(&salt, &check, &kdf).unwrap());
    assert!(!st.init_vault(&salt, &check, &kdf).unwrap());
    assert_eq!(open(&t, &f, 30.0).get_vault().unwrap()["salt"], "c2FsdA==");
}

#[test] // py: test_vault_header_save_fail_not_published (loop7 A5)
fn vault_header_save_fail_not_published() {
    // 파이썬 시험은 _atomic_write 를 통째로 바꿨다. Rust 는 state.json 쓰기 실패 훅(fail_next_state_write)이 vault.json 에는 닿지 않으므로
    // vault.json 자리를 폴더로 막아 쓰기를 실패시킨다.
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 30.0);
    let blocker = t.data().join("vault.json");
    std::fs::create_dir_all(&blocker).unwrap();
    let (salt, check, kdf) = (json!("c2FsdA=="), json!(meta()), json!({"name": "scrypt"}));
    assert!(matches!(st.init_vault(&salt, &check, &kdf), Err(StoreError::Io(_))));
    assert!(st.get_vault().is_none());
    std::fs::remove_dir(&blocker).unwrap();
    assert!(st.init_vault(&salt, &check, &kdf).unwrap());
}

#[test] // py: test_device_keys_are_hashed
fn device_keys_are_hashed() {
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 30.0);
    let (id, key) = st.add_device("내 폰").unwrap();
    let raw = std::fs::read_to_string(t.data().join("devices.json")).unwrap();
    assert!(!raw.contains(&key));
    assert_eq!(st.device_for_key(Some(&key)).unwrap().0, id);
    assert!(st.revoke(&id).unwrap());
    assert!(st.device_for_key(Some(&key)).is_none());
}

// ---------- py: StoreBigTests ----------

#[test] // py: test_default_history_is_365_days (저장소 기본값은 Python 인자 기본값, Rust 는 설정 기본값)
fn default_history_is_365_days() {
    assert_eq!(Config::defaults().history_days, 365.0);
}

#[test] // py: test_big_upload_hidden_until_finished_then_visible
fn big_upload_hidden_until_finished_then_visible() {
    let (t, f) = (Tmp::new(), Fake::now());
    let st = open(&t, &f, 365.0);
    let (dev, _) = st.add_device("A").unwrap();
    let data = big_cipher();
    let r = upload(&st, &dev, &data, 0, H1, FID, Some(6 * 1024 * 1024)); // 중간에 끊김
    assert_eq!(r["status"], "upload");
    assert!(st.changes(0, true)["entries"].as_array().unwrap().is_empty());
    assert!(st.history(FID, true).unwrap().is_empty());
    let res = upload(&st, &dev, &data, 0, H1, FID, None); // 같은 기기·파일이 다시 시작하면 앞 임시 파일은 버려지고 처음부터
    assert_eq!(res["status"], "ok");
    assert_eq!(res["entry"]["size"], data.len());
    let (_fh, size, _) = st.open_blob(FID, None).unwrap();
    assert_eq!(size as usize, data.len());
    assert_eq!(uploads_left(&t), 0);
    assert_eq!(st.history(FID, true).unwrap()[0]["device"], "A");
}

#[test] // py: test_big_same_conflict_and_bad_shapes
fn big_same_conflict_and_bad_shapes() {
    let (t, f) = (Tmp::new(), Fake::now());
    let st = open(&t, &f, 365.0);
    let (dev, _) = st.add_device("A").unwrap();
    let data = big_cipher();
    let v1 = ver(&upload(&st, &dev, &data, 0, H1, FID, None));
    assert_eq!(upload(&st, &dev, &data, 0, H1, FID, None)["status"], "same");
    let c = st.upload_start(FID, data.len() as i128, &meta(), H2, 0, &dev).unwrap();
    assert_eq!(c["status"], "conflict");
    assert_eq!(c["current"]["version"], v1);
    assert!(is_val(&st.upload_start(FID, 1 + 3 * (BIG_CHUNK + BIG_OVER) + 10, &meta(), H2, v1 as i128, &dev))); // 조각 형식 크기가 아님
    assert!(is_val(&st.upload_start(FID, 1000, &meta(), H2, v1 as i128, &dev))); // 큰 파일이 아님
}

#[test] // py: test_big_finish_rechecks_base_and_needs_all_bytes_and_header
fn big_finish_rechecks_base_and_needs_all_bytes_and_header() {
    let (t, f) = (Tmp::new(), Fake::now());
    let st = open(&t, &f, 365.0);
    let (a, _) = st.add_device("A").unwrap();
    let (b, _) = st.add_device("B").unwrap();
    let data = big_cipher();
    let r = st.upload_start(FID, data.len() as i128, &meta(), H1, 0, &a).unwrap();
    let uid = r["upload"].as_str().unwrap().to_string();
    assert!(is_val(&st.upload_finish(&uid, &a))); // 아직 다 안 올림
    assert!(matches!(st.upload_finish(&uid, &b), Err(StoreError::NotFound))); // 다른 기기의 올리기
    assert!(matches!(st.upload_append(&uid, &a, 5, &mut std::io::empty(), 1), Err(StoreError::Offset(0))));
    // 올리는 사이 다른 기기가 같은 파일을 올림 -> 끝내기에서 충돌
    put(&st, FID, b"small", H3, 0, "B");
    let part = t.data().join("uploads").join(format!("{uid}.part"));
    std::fs::write(&part, &data).unwrap();
    assert_eq!(st.upload_finish(&uid, &a).unwrap()["status"], "conflict");
    assert!(!part.exists());
    let bad = st.upload_start(FID2, data.len() as i128, &meta(), H1, 0, &a).unwrap();
    let bad_uid = bad["upload"].as_str().unwrap();
    let mut wrong = data.clone();
    wrong[0] = 1;
    std::fs::write(t.data().join("uploads").join(format!("{bad_uid}.part")), wrong).unwrap();
    assert!(is_val(&st.upload_finish(bad_uid, &a))); // 조각 형식 머리(2)가 아님
}

#[test] // py: test_stale_uploads_are_cleaned
fn stale_uploads_are_cleaned() {
    let (t, f) = (Tmp::new(), Fake::now());
    let st = open(&t, &f, 365.0);
    let (dev, _) = st.add_device("A").unwrap();
    let r = st.upload_start(FID, big_cipher().len() as i128, &meta(), H1, 0, &dev).unwrap();
    let part = t.data().join("uploads").join(format!("{}.part", r["upload"].as_str().unwrap()));
    assert_eq!(st.clean_uploads(), 0);
    f.add(UPLOAD_TTL + 60.0);
    assert_eq!(open(&t, &f, 365.0).clean_uploads(), 0); // 서버 시작 때 이미 정리됨(open)
    assert!(!part.exists());
    assert_eq!(uploads_left(&t), 0);
}

#[test] // py: test_legacy_view_hides_big_and_never_streams_it
fn legacy_view_hides_big_and_never_streams_it() {
    let (t, f) = (Tmp::new(), Fake::now());
    let st = open(&t, &f, 365.0);
    let (dev, _) = st.add_device("A").unwrap();
    put(&st, FID2, b"small", H2, 0, "A");
    upload(&st, &dev, &big_cipher(), 0, H1, FID, None);
    let ids = |big: bool| -> Vec<String> {
        let mut v: Vec<String> = st.changes(0, big)["entries"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap().to_string()).collect();
        v.sort();
        v
    };
    assert_eq!(ids(true), vec![FID.to_string(), FID2.to_string()]);
    assert_eq!(ids(false), vec![FID2.to_string()]);
    assert!(!st.history(FID, true).unwrap()[0]["hmac"].is_null());
    assert!(st.history(FID, false).unwrap()[0]["hmac"].is_null());
}

#[test] // py: test_old_format_data_folder_is_read_as_is
fn old_format_data_folder_is_read_as_is() {
    let (t, f) = (Tmp::new(), Fake::new());
    let d = t.data();
    let dir = d.join("blobs").join(&FID[..2]).join(FID);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("2.bin"), b"old").unwrap();
    std::fs::write(dir.join("5.bin"), b"new").unwrap();
    let now = (f.clock()() * 1000.0) as i64;
    let old = json!({"seq": 5, "files": {FID: {"version": 5, "deleted": false, "hmac": H2, "size": 3, "time": now, "meta": meta(), "device": "B",
        "history": [{"version": 2, "time": now - 1000, "size": 3, "deleted": false, "hmac": H1, "device": "A"}]}}});
    std::fs::write(d.join("state.json"), serde_json::to_string_pretty(&old).unwrap()).unwrap();
    let st = open(&t, &f, 365.0);
    assert_eq!(read_all(&st, FID, None).unwrap(), b"new");
    assert_eq!(read_all(&st, FID, Some(2)).unwrap(), b"old");
    let h = st.history(FID, true).unwrap();
    assert_eq!(h.iter().map(|x| x["device"].as_str().unwrap()).collect::<Vec<_>>(), vec!["B", "A"]);
    assert!(h[1]["meta"].is_null());
    assert_eq!(put(&st, FID, b"newer", H3, 5, "C")["status"], "ok");
    assert_eq!(st.history(FID, true).unwrap()[1]["meta"], meta()); // 새 판부터 기록에 meta 가 남는다
    let state: Value = serde_json::from_str(&std::fs::read_to_string(d.join("state.json")).unwrap()).unwrap();
    assert_eq!(state["seq"], 6);
}

#[test] // py: test_deleted_files_list_restorable_with_deleter_meta_and_expire
fn deleted_files_list_restorable_with_deleter_meta_and_expire() {
    let (t, f) = (Tmp::new(), Fake::new());
    let st = open(&t, &f, 365.0);
    let mut y = vec![1u8];
    y.extend(std::iter::repeat_n(b'y', 40));
    let meta2 = base64(&y);
    let v1 = ver(&put(&st, FID, b"one", H1, 0, "A"));
    assert!(st.deleted_files().is_empty());
    st.delete(FID, v1 as i128, "B", Some(&meta2)).unwrap();
    let got = st.deleted_files();
    assert_eq!(got.len(), 1);
    assert_eq!((got[0]["id"].as_str().unwrap(), got[0]["meta"].as_str().unwrap(), got[0]["version"].as_i64().unwrap()), (FID, meta2.as_str(), v1));
    assert_eq!(read_all(&st, FID, Some(v1 as i128)).unwrap(), b"one");
    assert_eq!(st.history(FID, true).unwrap()[0]["device"], "B");
    st.delete(FID, 0, "B", Some("not base64 !!")).unwrap(); // 이미 지운 것 — 그대로
    // 되살리기(묘비 위에 쓰기)는 목록에서 빠진다
    put(&st, FID, b"back", H2, 0, "A");
    assert!(st.deleted_files().is_empty());
    // 보관 기간이 지나면 되살릴 판이 없어 목록에서 사라진다
    let v3 = st.history(FID, true).unwrap()[0]["version"].as_i64().unwrap();
    st.delete(FID, v3 as i128, "B", None).unwrap();
    assert_eq!(st.deleted_files().len(), 1);
    f.add(366.0 * DAY);
    assert!(st.prune().unwrap() >= 1);
    assert!(st.deleted_files().is_empty());
}

// ---------- py: HttpsTests 중 거절 부분(Rust 서버는 HTTPS 를 직접 처리하지 않는다) ----------

fn bind_with(host: &str, cert: &str, t: &Tmp) -> Result<Server, String> {
    bind_port(host, cert, t, 0)
}

fn bind_port(host: &str, cert: &str, t: &Tmp, port: i64) -> Result<Server, String> {
    let mut cfg = Config::defaults();
    cfg.data_path = t.data().to_string_lossy().to_string();
    cfg.host = host.into();
    cfg.port = port;
    cfg.cert_file = cert.into();
    cfg.web_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../web").into();
    let announce: Announce = Arc::new(|_| {});
    let log: Log = Arc::new(|_| {});
    Server::bind(&cfg, &Hooks::default(), announce, log)
}

#[test] // py: HttpsTests.test_https_serves_and_insecure_lan_refused (밖 주소 http 거절)
fn insecure_lan_refused() {
    let t = Tmp::new();
    let e = bind_with("0.0.0.0", "", &t).err().unwrap();
    assert!(e.contains("HTTPS"), "{e}");
}

#[test] // R0657: 옛 서버 쪽 도우미 설정 키(agent_*·claude_command)가 남은 설정 파일도 그대로 읽고 서버가 뜬다(알 수 없는 키는 무시)
fn old_agent_config_keys_are_ignored() {
    let t = Tmp::new();
    let f = t.data().with_file_name("old-agent-cfg.json");
    let cfg = serde_json::json!({
        "data_path": t.data().to_string_lossy(), "host": "127.0.0.1", "port": 0, "history_days": 30,
        "agent_vault_path": "/표본/볼트", "agent_model": "opus[1m]", "agent_timeout": 4, "claude_command": ["표본-claude"],
        "agent_presync_command": ["표본-sync"], "agent_off": false
    });
    std::fs::write(&f, cfg.to_string()).unwrap();
    let mut c = Config::load(Some(&f)).expect("옛 키가 있어도 읽혀야 한다");
    assert_eq!((c.host.as_str(), c.port, c.history_days), ("127.0.0.1", 0, 30.0));
    c.web_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../web").into();
    let announce: Announce = Arc::new(|_| {});
    let log: Log = Arc::new(|_| {});
    Server::bind(&c, &Hooks::default(), announce, log).expect("옛 키가 있어도 떠야 한다");
}

#[test] // Rust 판에만: cert_file 이 있으면 켜지 않는다(앞단이 HTTPS 를 맡는다)
fn cert_file_refused() {
    let t = Tmp::new();
    let e = bind_with("127.0.0.1", "c.pem", &t).err().unwrap();
    assert!(e.contains("tailscale serve"), "{e}");
}

#[test] // 루프백 http 는 열린다
fn loopback_binds() {
    let t = Tmp::new();
    assert!(bind_with("127.0.0.1", "", &t).is_ok());
}

// ---------- R0625 서버 지적 4~6: 자료 폴더 잠금·포트 먼저·포트 범위·localhost (같은 시험을 두 서버에 돌리는 tests/test_server_hardening.py 와 짝) ----------

#[test] // 지적 4: 같은 자료 폴더를 두 서버가 같이 열 수 없다, 첫 서버가 닫히면(잠금 파일이 닫히면) 열린다
fn data_dir_lock_blocks_second_server_and_releases_on_drop() {
    let t = Tmp::new();
    let first = bind_with("127.0.0.1", "", &t).unwrap();
    let e = bind_with("127.0.0.1", "", &t).err().unwrap();
    assert!(e.contains("다른 서버"), "{e}");
    assert_eq!(e.lines().count(), 1, "이유는 한 줄: {e}");
    assert!(t.data().join(LOCK_NAME).exists());
    drop(first);
    assert!(bind_with("127.0.0.1", "", &t).is_ok());
}

#[test] // 지적 3·4: 해제·정리용 열기(EDIT)도 같은 잠금을 쥔다, 읽기용(READ)은 잠금 없이 열리고 폴더를 만들지 않으며 정리하지 않는다
fn edit_mode_locks_and_read_mode_is_lockless() {
    let (t, f) = (Tmp::new(), Fake::now());
    let clock = f.clock();
    let free = || -> FreeFn { Arc::new(|p: &Path| disk_free(p)) };
    let gone = t.0.join("never");
    let r = SyncStore::open_with(&gone, 365.0, clock.clone(), free(), OpenMode::READ).unwrap();
    assert!(r.list_devices().is_empty());
    assert!(!gone.exists(), "읽기용 열기가 폴더를 만들었다");
    let served = SyncStore::open_with(&t.data(), 365.0, clock.clone(), free(), OpenMode::SERVE).unwrap();
    assert!(matches!(SyncStore::open_with(&t.data(), 365.0, clock.clone(), free(), OpenMode::EDIT), Err(StoreError::Locked(_))));
    assert!(matches!(SyncStore::open_with(&t.data(), 365.0, clock.clone(), free(), OpenMode::SERVE), Err(StoreError::Locked(_))));
    let (id, _) = served.add_device("폰").unwrap();
    let reader = SyncStore::open_with(&t.data(), 365.0, clock.clone(), free(), OpenMode::READ).unwrap();
    assert_eq!(reader.list_devices().len(), 1, "서버가 도는 중에도 읽는다: {id}");
    drop(served);
    assert!(SyncStore::open_with(&t.data(), 365.0, clock, free(), OpenMode::EDIT).is_ok());
}

#[test] // 지적 4: 포트를 못 잡으면 자료 폴더를 건드리기 전에 실패한다
fn busy_port_leaves_data_dir_untouched() {
    let t = Tmp::new();
    let busy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = busy.local_addr().unwrap().port() as i64;
    let e = bind_port("127.0.0.1", "", &t, port).err().unwrap();
    assert!(e.contains("못 열었어요"), "{e}");
    assert!(!t.data().exists(), "포트를 못 잡았는데 자료 폴더를 만들었다");
}

#[test] // 지적 6: 포트가 0~65535 밖이면 `as u16` 으로 접지 않고 시작을 거절한다(포트 0 은 파이썬 판처럼 운영체제가 고른다)
fn out_of_range_port_refused() {
    let t = Tmp::new();
    for bad in [70000i64, 65536, -1, i64::MAX, 8765 + (1 << 16)] {
        let e = bind_port("127.0.0.1", "", &t, bad).err().unwrap();
        assert!(e.contains("0~65535"), "{bad}: {e}");
        assert!(!t.data().exists(), "{bad}: 범위 밖 포트인데 자료 폴더를 만들었다");
    }
    assert!(bind_port("127.0.0.1", "", &t, 0).is_ok());
}

#[test] // 지적 5: 설정 host "localhost" 는 IPv4 로 묶는다(getaddrinfo 가 ::1 을 먼저 줘도)
fn localhost_binds_ipv4() {
    let t = Tmp::new();
    let s = bind_with("localhost", "", &t).unwrap();
    assert!(s.addr.is_ipv4(), "{:?}", s.addr);
}

// ---------- py: UploadFixTests 의 올리기 잠금 표(_ulocks) 검사 — HTTP 시험이 Rust 서버 안쪽을 못 봐서 여기서 본다 ----------

#[test] // py: UploadFixTests.test_3_wrong_upload_numbers_leave_no_locks
fn wrong_upload_numbers_leave_no_locks() {
    let (t, f) = (Tmp::new(), Fake::now());
    let st = open(&t, &f, 365.0);
    let (a, _) = st.add_device("A").unwrap();
    let (b, _) = st.add_device("B").unwrap();
    let data = big_cipher();
    let r = st.upload_start(FID, data.len() as i128, &meta(), H1, 0, &a).unwrap();
    let uid = r["upload"].as_str().unwrap().to_string();
    assert_eq!(st.ulock_keys(), vec![uid.clone()]);
    let mut bad: Vec<String> = ["zz", "", &"A".repeat(32), &"0".repeat(31), &"0".repeat(33)].iter().map(|s| s.to_string()).collect();
    bad.extend((0..300).map(|i| format!("{i:032x}")));
    for up in &bad {
        let _ = st.upload_append(up, &a, 0, &mut &b"x"[..], 1);
        let _ = st.upload_finish(up, &a);
        let _ = st.upload_abort(up, &a);
    }
    assert!(matches!(st.upload_append(&uid, &b, 0, &mut &b"x"[..], 1), Err(StoreError::NotFound))); // 남의 번호
    assert!(matches!(st.upload_abort(&uid, &b), Err(StoreError::NotFound)));
    assert_eq!(st.ulock_keys(), vec![uid]);
}

#[test] // py: UploadFixTests.test_3_lock_is_removed_when_session_ends_by_finish_abort_or_cleanup
fn lock_is_removed_when_session_ends_by_finish_abort_or_cleanup() {
    let (t, f) = (Tmp::new(), Fake::now());
    let st = open(&t, &f, 365.0);
    let (a, _) = st.add_device("A").unwrap();
    let (b, _) = st.add_device("B").unwrap();
    let (c, _) = st.add_device("C").unwrap();
    let data = big_cipher();
    assert_eq!(upload(&st, &a, &data, 0, H1, FID, None)["status"], "ok"); // 끝내기
    assert!(st.ulock_keys().is_empty());
    let r = st.upload_start(FID2, data.len() as i128, &meta(), H1, 0, &b).unwrap();
    st.upload_abort(r["upload"].as_str().unwrap(), &b).unwrap(); // 취소
    assert!(st.ulock_keys().is_empty());
    let r = st.upload_start(FID, data.len() as i128, &meta(), H2, st.entry(FID).unwrap().unwrap()["version"].as_i64().unwrap() as i128, &c).unwrap();
    assert_eq!(st.ulock_keys().len(), 1);
    f.add(UPLOAD_TTL + 60.0);
    st.clean_uploads(); // 정리
    assert_eq!((uploads_left(&t), st.ulock_keys().len()), (0, 0));
    assert!(r["upload"].is_string());
}
