//! 새 창으로 보낸 탭 인스턴스를 기억하는 상태 — 원본 core/float_window.py `FloatTracker` 의 "어느 인스턴스가 새 창에 있나".
//! 원본은 새 창이 **다른 프로세스**라 뮤텍스·pid 를 쳐다보며 끝났나(`tick`)를 살폈다. 여기는 같은 프로세스의 창이라 창을 닫는 이벤트가 곧 끝남이다(`closed`).
//! 저장(release)·자리표시·다시 만들기는 화면(web/js/float/)이 한다 — 탭 안의 화면 값·자료를 아는 쪽이 화면이라서. 순서는 원본과 같다:
//! 화면이 release(저장·탭 닫기) → 자리표시 → `open`(창 띄우기). 창을 못 띄우면 화면이 되돌린다(`Opened::Failed`).

use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Opened {
    /// 새 창을 띄웠다
    Opened,
    /// 이미 새 창이 있어 앞으로 가져왔다(두 번 띄우지 않는다)
    Front,
    /// 띄우지 못했다 — 화면이 탭을 본 창에 되돌린다
    Failed,
}

/// 창을 만들고 앞으로 가져오는 일 — 앱이 Tauri 로, 시험이 가짜로 채운다
pub trait Driver {
    fn is_open(&self, iid: &str) -> bool;
    fn spawn(&mut self, iid: &str) -> bool;
    fn bring(&mut self, iid: &str) -> bool;
}

#[derive(Debug, Default)]
pub struct Tracker {
    floating: BTreeSet<String>,
}

impl Tracker {
    #[cfg(test)]
    pub fn is_floating(&self, iid: &str) -> bool {
        self.floating.contains(iid)
    }

    #[cfg(test)]
    pub fn ids(&self) -> Vec<String> {
        self.floating.iter().cloned().collect()
    }

    /// [새 창으로 열기] — 원본 `FloatTracker.open`. 이미 새 창이면 앞으로("front"), 아니면 띄운다. 띄우기 실패면 기록하지 않는다.
    pub fn open(&mut self, iid: &str, d: &mut dyn Driver) -> Opened {
        if self.floating.contains(iid) || d.is_open(iid) {
            self.floating.insert(iid.to_string());
            d.bring(iid);
            return Opened::Front;
        }
        if !d.spawn(iid) {
            return Opened::Failed;
        }
        self.floating.insert(iid.to_string());
        Opened::Opened
    }

    /// 새 창의 [그 창 앞으로] — 올렸으면 참
    pub fn front(&self, iid: &str, d: &mut dyn Driver) -> bool {
        self.floating.contains(iid) && d.bring(iid)
    }

    /// 본 창에서 그 탭을 닫았을 때 — 더 되돌리지 않는다(새 창은 그대로 둔다) — 원본 `forget`
    pub fn forget(&mut self, iid: &str) {
        self.floating.remove(iid);
    }

    /// 새 창이 닫혔다 — 새 창에 있던 것이었으면 참(화면이 본문을 다시 만든다) — 원본 `tick` 이 되돌리는 것과 같은 일
    pub fn closed(&mut self, iid: &str) -> bool {
        self.floating.remove(iid)
    }
}
