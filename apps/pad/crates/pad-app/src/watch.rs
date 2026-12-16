//! 외부 참조(include 영역 `xref.watch`) 원본 감시(W7-11 P5-XR1, 계획서 Q-X ① `[사용자 2026-11-08 note-0371 권장안]`): 새 의존성 없이 파일 메타(수정 시각·크기)만 비교한다.
//! 시계·스레드·이벤트는 여기 없다 — `pad-plugin` 가 2초 간격 스레드에서 `Docs::xref_targets` → [`Watch::set`] → [`Watch::poll`] 을 부르고, 바뀐 것이 있으면 이벤트 `xref-changed` 를 보낸다.
//! 이 모듈은 파일 내용을 읽지 않는다 — 읽기·경로 검사·신뢰·순환 검사는 화면이 부르는 기존 새로고침 길(`registry.rs`)이 한다.
//! 보고 규칙: 처음 본 원본은 기준만 잡고 알리지 않는다(문서를 열 때 이미 읽었다). 수정 시각·크기가 달라지면 한 번 `Changed`.
//! 읽을 수 없게 되면(없어짐·권한) `Error` 를 한 번만 알리고 그대로인 동안은 다시 알리지 않는다. 다시 읽을 수 있게 되면 `Changed`.
//! 저장 중인 원본(반쯤 쓴 파일)은 쓰기가 끝나며 수정 시각·크기가 다시 달라지므로 다음 poll 이 다시 알린다.
use serde_json::{Value as Json, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

/// 감시할 영역 하나: 문서 id, include 영역 id, 원본 경로(`registry.rs` 가 풀어 준 실제 경로, 못 풀면 문서 폴더 + 상대 경로).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub doc: String,
    pub region: String,
    pub path: PathBuf,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Changed,
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub doc: String,
    pub region: String,
    pub state: State,
}

impl Change {
    /// 화면 이벤트 한 건: `{id, region, state: "changed"|"error", message?}`.
    pub fn json(&self) -> Json {
        match &self.state {
            State::Changed => json!({ "id": self.doc, "region": self.region, "state": "changed" }),
            State::Error(message) => json!({ "id": self.doc, "region": self.region, "state": "error", "message": message }),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Seen {
    Stamp(SystemTime, u64),
    Failed,
}

struct Entry {
    path: PathBuf,
    seen: Seen,
}

fn stamp(path: &Path) -> Result<Seen, String> {
    let meta = fs::metadata(path).map_err(|e| format!("원본 파일을 읽을 수 없습니다: {}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("원본이 파일이 아닙니다: {}", path.display()));
    }
    // 수정 시각을 못 주는 파일 시스템은 크기만으로 본다(시각은 기준 시각 고정).
    Ok(Seen::Stamp(meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len()))
}

/// 감시 목록: (문서 id, 영역 id) → 원본 경로와 마지막으로 본 상태.
#[derive(Default)]
pub struct Watch {
    entries: BTreeMap<(String, String), Entry>,
}

impl Watch {
    /// 감시 대상을 이 목록으로 바꾼다 — 빠진 것(닫은 문서·끈 영역)은 버리고, 새것(또는 원본 경로가 바뀐 것)은 지금 상태를 기준으로 잡는다.
    pub fn set(&mut self, targets: Vec<Target>) {
        let mut next = BTreeMap::new();
        for t in targets {
            let key = (t.doc, t.region);
            let entry = match self.entries.remove(&key) {
                Some(old) if old.path == t.path => old,
                _ => Entry { seen: stamp(&t.path).unwrap_or(Seen::Failed), path: t.path },
            };
            next.insert(key, entry);
        }
        self.entries = next;
    }

    /// 파일 메타만 읽어 바뀐 영역 목록을 돌려주고 기준을 새로 잡는다.
    pub fn poll(&mut self) -> Vec<Change> {
        let mut out = Vec::new();
        for ((doc, region), entry) in &mut self.entries {
            let now = stamp(&entry.path);
            let state = match (&entry.seen, &now) {
                (Seen::Stamp(..), Err(message)) => Some(State::Error(message.clone())),
                (Seen::Failed, Ok(_)) => Some(State::Changed),
                (Seen::Stamp(..), Ok(seen)) if *seen != entry.seen => Some(State::Changed),
                _ => None,
            };
            entry.seen = now.unwrap_or(Seen::Failed);
            if let Some(state) = state {
                out.push(Change { doc: doc.clone(), region: region.clone(), state });
            }
        }
        out
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::File, io::Write, time::Duration};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn temp(name: &str) -> Result<PathBuf, std::io::Error> {
        let dir = std::env::temp_dir().join(format!("pad-watch-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn target(path: &Path) -> Target {
        Target { doc: "d1".into(), region: "i1".into(), path: path.to_path_buf() }
    }

    fn write(path: &Path, text: &str, secs: u64) -> TestResult {
        let mut f = File::create(path)?;
        f.write_all(text.as_bytes())?;
        f.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))?;
        Ok(())
    }

    #[test]
    fn regression_first_sight_is_a_baseline_then_changes_report_once() -> TestResult {
        let dir = temp("base")?;
        let path = dir.join("a.odpad");
        write(&path, "x", 1_000)?;
        let mut w = Watch::default();
        w.set(vec![target(&path)]);
        assert!(w.poll().is_empty(), "처음 본 원본은 알리지 않는다");
        write(&path, "x", 2_000)?; // 시각만 바뀜 — 감시는 여기서 알리고, 같은 내용인지는 새로고침 길의 지문이 가른다
        assert_eq!(w.poll(), vec![Change { doc: "d1".into(), region: "i1".into(), state: State::Changed }]);
        assert!(w.poll().is_empty(), "한 번만");
        write(&path, "longer", 2_000)?; // 시각은 같고 크기만 바뀜
        assert_eq!(w.poll().len(), 1);
        // 반쯤 쓴 파일 → 다 쓴 파일: 두 번 알린다(다음 poll 에서 다시 본다)
        write(&path, "ha", 3_000)?;
        assert_eq!(w.poll().len(), 1);
        write(&path, "half done", 3_001)?;
        assert_eq!(w.poll().len(), 1);
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn edge_missing_source_errors_once_and_recovers() -> TestResult {
        let dir = temp("gone")?;
        let path = dir.join("a.odpad");
        write(&path, "x", 1_000)?;
        let mut w = Watch::default();
        w.set(vec![target(&path)]);
        fs::remove_file(&path)?;
        let first = w.poll();
        assert!(matches!(first.as_slice(), [Change { state: State::Error(m), .. }] if m.contains("a.odpad")), "{first:?}");
        for _ in 0..3 {
            assert!(w.poll().is_empty(), "없는 동안 2초마다 되풀이하지 않는다");
        }
        write(&path, "x", 5_000)?;
        assert_eq!(w.poll().iter().map(|c| c.state.clone()).collect::<Vec<_>>(), [State::Changed]);
        // 처음부터 없는 원본: 알리지 않고(영역 자체의 읽기 오류가 보인다) 생기면 알린다.
        let late = dir.join("late.odpad");
        let mut w = Watch::default();
        w.set(vec![target(&late)]);
        assert!(w.poll().is_empty());
        write(&late, "x", 1_000)?;
        assert_eq!(w.poll().len(), 1);
        fs::remove_dir_all(&dir)?;
        Ok(())
    }

    #[test]
    fn golden_set_drops_closed_and_rebases_moved_targets() -> TestResult {
        let dir = temp("set")?;
        let (a, b) = (dir.join("a.odpad"), dir.join("b.odpad"));
        write(&a, "x", 1_000)?;
        write(&b, "y", 1_000)?;
        let mut w = Watch::default();
        w.set(vec![target(&a), Target { doc: "d2".into(), region: "i9".into(), path: b.clone() }]);
        assert_eq!(w.len(), 2);
        w.set(vec![target(&a)]); // d2 문서를 닫았다
        assert_eq!(w.len(), 1);
        write(&b, "z", 9_000)?;
        assert!(w.poll().is_empty(), "닫은 문서의 원본은 보지 않는다");
        // 영역의 원본 경로가 바뀌면 새 기준 — 바뀐 것으로 알리지 않는다.
        write(&b, "z", 9_500)?;
        w.set(vec![target(&b)]);
        assert!(w.poll().is_empty());
        w.set(Vec::new());
        assert!(w.is_empty());
        assert_eq!(Change { doc: "d".into(), region: "r".into(), state: State::Error("m".into()) }.json(), json!({ "id": "d", "region": "r", "state": "error", "message": "m" }));
        assert_eq!(Change { doc: "d".into(), region: "r".into(), state: State::Changed }.json(), json!({ "id": "d", "region": "r", "state": "changed" }));
        fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
