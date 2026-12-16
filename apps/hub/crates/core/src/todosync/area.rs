//! 동기화 영역(R0726 4a) — 엔진이 맞추는 자료의 갈래 하나. 엔진은 서버 계약(올리기·받기·커서·묘비·3자 합치기의 틀)만 알고,
//! 어떤 경로를 맞출지·어디에 어떻게 쓸지·무엇이 기기 전용인지는 영역이 정한다. 지금 영역은 [`HubTodoArea`](super::layout::HubTodoArea) 하나(할 일 자료 폴더)이고,
//! 노트·패드·허브 설정 영역은 디자이너 동기화(`docs/연동.md` 5절)에서 이 트레이트로 더한다.
//!
//! 경로 두 가지: 영역 안 경로(`rel`, `/` 구분, 예 `tasks/t1.json`)와 선 위 경로(`<앞머리><rel>`, 서버가 보는 파일 id 의 바탕).
//! 엔진의 기준·보고·충돌 목록은 모두 선 위 경로다. **허브 할 일의 앞머리는 비어 있다**(옛 볼트의 파일 id 가 경로에서 나오므로 바꾸면 옛 서버 자료와 갈라진다) —
//! 앞머리 `hub/` 는 새 볼트에만 붙인다([`HubTodoArea::with_prefix`](super::layout::HubTodoArea::with_prefix)).

use std::collections::BTreeSet;
use std::path::Path;

use serde_json::Value;

use super::crypto::CHECK_TEXT;
use super::layout::HubTodoArea;
use super::merge::Merged;
use super::state::{Env, State};
use super::{ErrKind, SyncError};

/// 받는 본문 상한의 기본값 — 할 일 파일은 작다. 서버가 커다란 본문을 보내도 메모리를 다 쓰지 않게
pub const DEFAULT_BODY_LIMIT: u64 = 8 * 1024 * 1024;

/// 두 기기가 같은 파일을 서로 모르고 고친 것의 합친 결과 + 충돌 키에서 어느 쪽 값을 뒀는지(진 쪽은 충돌 사본이 된다)
pub struct Merge {
    pub merged: Merged,
    pub prefer_local: bool,
}

/// 이진 영역의 기준 표식 키 — `{"$mark": {"sha256": "<16진>", "size": <바이트 수>}}`. 영역은 이 옆에 `trash` 같은 자기 키를 더해도 된다
pub const BASE_MARK_KEY: &str = "$mark";

/// 바이트의 표식 — [`Area::base_mark`] 가 이진 영역의 `Rec.base` 에 값 대신 싣는 모양(내용 전체가 아니라 sha256·크기만 `state.json` 에 남는다)
pub fn base_mark_of(bytes: &[u8]) -> Value {
    use sha2::{Digest, Sha256};
    serde_json::json!({ BASE_MARK_KEY: { "sha256": super::crypto::to_hex(&Sha256::digest(bytes)), "size": bytes.len() } })
}

/// 이 값이 이미 표식 꼴인가 — `base_mark` 를 거듭 불러도 같게(옛 `state.json` 의 통째 값만 표식으로 바뀌고 표식은 그대로) 만드는 검사
pub fn is_base_mark(v: &Value) -> bool {
    v.get(BASE_MARK_KEY).is_some_and(|m| m.get("sha256").is_some_and(Value::is_string) && m.get("size").is_some_and(Value::is_u64))
}

/// `mark`(표식 꼴) 가 `bytes` 의 표식과 같은가 — 이진 영역의 `merge` 가 "이쪽은 기준 그대로" 를 가르는 데 쓴다. 표식 꼴이 아니면 false
pub fn base_mark_matches(mark: &Value, bytes: &[u8]) -> bool {
    is_base_mark(mark) && mark.get(BASE_MARK_KEY) == base_mark_of(bytes).get(BASE_MARK_KEY)
}

/// [`Area::listing`] 의 값
#[derive(Clone, Debug, Default)]
pub struct Listing {
    /// 동기화 대상 경로(영역 안 경로, 정렬)
    pub paths: Vec<String>,
    /// 계산서 같은 이름·확장자인데 경로 규칙에 안 맞아 못 올리는 파일(영역 안 경로) — '못 올린 파일'로 알린다. 사라진 것으로 세지 않는다
    pub unsynced: Vec<String>,
    /// 읽지 못한 폴더(영역 안 경로, 빈 글자 = 영역 전체) — 그 안의 기록은 '지웠다'가 아니다
    pub unreadable: Vec<String>,
}

/// 이 PC 의 파일을 읽을 수 없다(바로가기·너무 큼·JSON 객체 아님·입출력 오류) — 엔진은 덮어쓰지도 지우지도 않고 '읽지 못한 파일'로 알린다
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unreadable;

pub trait Area: Send + Sync {
    /// 선 위 경로 앞머리. 비어 있지 않으면 `/` 로 끝난다(예 `hub/`)
    fn prefix(&self) -> &str {
        ""
    }

    /// 이 영역 안의 켜고 끄는 갈래 이름들(예 `todo`·`settings`) — 앞머리가 같아도 갈래를 새로 켜거나 끄면 커서를 0 으로 돌려 서버의 변경을 처음부터 견주게 한다(`Spec::reconcile`).
    /// 갈래가 없는 영역(기본)은 빈 목록이라 `state.json` 이 예전과 같다. 이름은 영문·숫자·`_`·`-`.
    fn scopes(&self) -> Vec<String> {
        Vec::new()
    }

    /// 영역 안 경로가 동기화 대상인가 — 서버·다른 기기가 준 경로도 이 검사를 통과해야 디스크에 닿는다(경로 이탈 방지)
    fn path_ok(&self, rel: &str) -> bool;

    /// [`list`](Area::list) 에 '못 올린 것'·'못 읽은 폴더'·'쉼'을 더한 꼴 — 엔진은 이쪽을 부른다(R0739 4d). 기본은 `list` 그대로
    fn listing(&self) -> Listing {
        Listing { paths: self.list(), ..Listing::default() }
    }

    /// 이번 훑기에서 이 영역이 쉬는 까닭(훑기가 상한을 넘음 등) — 있으면 영역은 올리지·받지·지우지 않고(`path_ok` 거짓) 서버 커서를 붙든다(`Spec::any_stalled`). 기본은 없음
    fn rested(&self) -> Option<String> {
        None
    }

    /// 파일을 읽지 않고 알 수 있는 지문(크기·수정 시각 따위) — 상태에 적은 지문과 같으면 엔진이 파일을 다시 읽지 않고 기록한 표식을 쓴다(큰 이진 영역이 매 주기 전부 읽히지 않게). None 이면 늘 읽는다(기본, 허브)
    fn stamp(&self, _rel: &str) -> Option<String> {
        None
    }

    /// 이 PC 의 파일을 쓰거나 지우다 난 오류(로컬 오류)가 그 파일 하나의 일인가 — 맞으면 엔진이 그 항목만 건너뛰고(`Report::failed`, 커서는 붙듦) 받기를 이어 간다. 기본은 아니오(허브: 받기를 멈춘다)
    fn soft_local_errors(&self) -> bool {
        false
    }

    /// 충돌 사본(`conflict_copy` 가 낸 `copy_rel`)을 만든 직후 — 곁 파일(계산서의 그림 폴더 등)을 사본 곁으로 복사한다. 못 해도 사본은 이미 만들어졌다. 기본은 아무것도 안 함
    fn copy_companions(&self, _rel: &str, _copy_rel: &str) {}

    /// 지금 이 PC 에 있는 동기화 대상 경로(영역 안 경로, 정렬)
    fn list(&self) -> Vec<String>;

    /// 서버로 보내고 표식을 계산할 모양 — 기기마다 다른 값을 뺀 JSON
    fn canonical(&self, rel: &str, v: &Value) -> Value;

    /// 같은 내용은 어느 PC 에서나 같은 바이트여야 한다(표식이 같게)
    fn canonical_bytes(&self, rel: &str, v: &Value) -> Vec<u8> {
        crate::tools::todo::fsio::dumps(&self.canonical(rel, v)).into_bytes()
    }

    /// 한 파일 상한 — 이보다 큰 것은 올리지도 받지도 않는다
    fn max_file(&self) -> usize;

    /// 서버에서 받아 푼 바이트를 엔진이 다루는 값으로 바꾼다(못 읽으면 None → 그 항목만 건너뜀). 기본은 JSON 객체 — JSON 이 아닌 파일(사진 등)을 싣는 영역은
    /// 이것과 [`canonical_bytes`](Area::canonical_bytes)·[`read`](Area::read)·[`write`](Area::write) 를 함께 정해 바이트를 값 안에 싣고 꺼낸다(R0727 폰 카드의 `p1.jpg`)
    fn decode(&self, _rel: &str, plain: &[u8]) -> Option<Value> {
        crate::tools::todo::fsio::parse_json(plain).filter(Value::is_object)
    }

    /// 연결할 때 표식 파일을 쓰고 맞출 때마다 대조하는 자료 폴더 — 폴더가 통째로 바뀌거나 안 닿으면 동기화가 멈춘다. 없으면 None(그 검사 없음). 표식 id 는 상태에 하나라 폴더가 있는 영역은 모두 같은 id 를 쓴다
    fn folder(&self) -> Option<&Path> {
        None
    }

    /// 이 영역이 받을 수 있는 서버 본문 상한(엔진은 켠 영역 중 가장 큰 값으로 요청을 보낸다)
    fn max_body(&self) -> u64 {
        DEFAULT_BODY_LIMIT
    }

    /// `state.json` 의 `Rec.base`(마지막으로 맞춘 내용)에 실을 모양. 기본은 값 그대로 — JSON 영역은 3자 합치기의 기준이 값이라 그대로 둔다.
    /// 사진 같은 이진 영역은 값을 통째로 싣지 않게 [`base_mark_of`] 표식(+ `trash` 같은 자기 키)을 돌려준다. 엔진은 기준을 기록할 때와 상태를 읽은 뒤(옛 통째 값을 줄이려고)
    /// 이 함수를 거치고, [`trash`](Area::trash)·[`merge`](Area::merge) 의 `base` 는 언제나 이 모양이다. **이미 표식 꼴인 값은 그대로 돌려줘야 한다**(거듭 불러도 같게 — [`is_base_mark`]). 엔진은 표식 꼴을 아예 넘기지 않지만, 손상돼 읽을 수 없는 값(예 `{}`)은 넘어올 수 있다 — 패닉하지 말고 그 값을 그대로 돌려준다(엔진이 맞출 때마다 같은 곳에서 멈추지 않게)
    fn base_mark(&self, _rel: &str, value: &Value) -> Value {
        value.clone()
    }

    /// 마지막으로 맞춘 내용(`base_mark` 가 만든 모양)이 휴지통에 있던 것인가 — 한꺼번에 사라짐 검사가 세지 않는다(휴지통 비우기가 흔한 한꺼번에 지우기라서)
    fn trash(&self, base: &Value) -> bool;

    /// 한꺼번에 사라짐 검사를 따로 적용하는 갈래 이름(안내 글에 들어간다)
    fn mass_group(&self, rel: &str) -> &'static str;

    /// 이 경로가 지금 쓰기·지우기를 받으면 안 되는가(패드에 열려 있는 계산서 — 패드는 열린 문서를 바깥 변경으로 다시 읽지 못한다, R0739 4d). 엔진은 받지도 지우지도 않고 미루며
    /// (`Report::busy`), 받는 쪽이 미뤘으면 커서를 앞으로 보내지 않아 닫은 뒤 다시 받는다. 올리기(읽기)는 막지 않는다. 기본은 아니오
    fn busy(&self, _rel: &str) -> bool {
        false
    }

    /// 갈래(`scopes`)가 바뀌면 — 켬·끔·자료 폴더가 다른 폴더로 바뀜 — 이 영역의 기록을 버린다(서버·파일은 건드리지 않는다). 기록을 두면 새 폴더에 없는 옛 폴더의 파일이 '지워짐'으로 보여 서버에서 지워지고,
    /// 버리면 '기준 없는 첫 맞춤'(같은 내용은 맞춘 것으로, 다르면 원격 판을 받고 내 판은 충돌 사본)이 된다. 기본은 아니오(허브 영역은 기록을 둔다 — `Spec::reconcile`)
    fn forget_on_scope_change(&self) -> bool {
        false
    }

    /// 갈래 항목 하나(`앞머리#` 뒤 글자)가 더해지거나 빠지면 기록(기준)까지 버려야 하나 — `forget_on_scope_change` 인 영역만 본다. 기본은 예(어느 갈래든 바뀌면 버림).
    /// 아니오인 갈래(켬·끔 같은 것)는 커서만 0 으로 돌린다 — 기록을 둔 채 서버를 처음부터 견주어, 끈 동안 다른 기기가 지운 칸이 켤 때 되살아나지 않게 한다(3방향 합치기 유지)
    fn scope_resets_base(&self, _scope: &str) -> bool {
        true
    }

    /// 켜 있는데 자료 폴더에 닿지 못하는가(드라이브 끊김) — 맞으면 엔진이 이번 받기에서 서버 커서를 앞으로 보내지 않는다(닿은 뒤 못 받은 변경을 이어서 받게). 영역은 쉬므로(`path_ok` 거짓) 아무것도 올리지·지우지 않는다
    fn stalled(&self) -> bool {
        false
    }

    /// 한꺼번에 사라짐 검사를 노트 규칙으로 하는 갈래인가(R0739 4c §23) — 같은 맞춤에서 새로 나타난 같은 내용 파일은 옮김·이름 바꾸기라 사라짐에서 빼고,
    /// 알던 파일이 [`MASS_SMALL`](super::engine::MASS_SMALL) 개 미만이면 **전부** 사라질 때만, 그 이상이면 절반이 넘게 사라질 때 멈춘다. 사용자가 폴더를 옮기고 지우는 곳(계산서 폴더)용 — 기본(허브)은 3개 이상에서 절반 넘게
    fn mass_relaxed(&self, _group: &str) -> bool {
        false
    }

    /// `read` 가 `Err` 인 까닭이 '한 파일 상한을 넘음'인가 — 맞으면 '읽지 못한 파일'이 아니라 '안 올린 큰 파일'(`Report::oversize`)로 알린다
    fn oversize(&self, _rel: &str) -> bool {
        false
    }

    /// 이 PC 에서 파일이 없어져도 서버에서 지우지 않는가 — 없는 것이 '지운 것'이 아니라 '모르는 것'인 자료(볼트 설정: 칸이 지워져도 파일은 남고, 파일이 없으면 동기화 폴더가 아직 안 내려받은 것일 수 있다, R0746 나5).
    /// 맞으면 엔진이 기록은 있는데 이 PC 에 없는 그 경로를 읽지 못한 파일처럼 조용히 둔다(지움을 올리지 않고 대량 삭제로도 세지 않는다). 기본은 아니오
    fn keep_when_missing(&self, _rel: &str) -> bool {
        false
    }

    /// 서버의 삭제로 이 PC 의 파일을 지울 때 되살릴 수 있는 곳(휴지통 폴더)으로 옮기는가 — 맞으면 엔진이 지운 내용을 `conflicts/` 에 또 남기지 않는다
    fn recoverable_delete(&self) -> bool {
        false
    }

    /// 한꺼번에 사라졌을 때 안내 글이 가리킬 자리("…에 잠시 닿지 못하는 것일 수 있어요" 앞에 들어간다). 기본은 영역의 자료 폴더, 갈래마다 자리가 다르면 덮어쓴다(허브: 설정 섹션 = 설정 파일)
    fn mass_place(&self, _rel: &str) -> String {
        let d = self.folder().map_or_else(|| self.prefix().to_string(), |d| d.display().to_string());
        format!("자료 폴더({d})")
    }

    /// 같은 파일을 양쪽이 고쳤을 때 합친다. `base` 는 `base_mark` 가 만든 모양(이진 영역이면 표식 — `base_mark_matches(base, canonical_bytes(local))` 로 "이쪽은 기준 그대로" 를 가른다)
    fn merge(&self, base: Option<&Value>, local: &Value, remote: &Value) -> Merge;

    /// [`merge`](Area::merge) 에 영역 안 경로(`rel`)를 더한 꼴 — 엔진은 이쪽을 부른다. 경로마다 합치는 규칙이 다른 영역(허브: 할 일 파일은 `updated` 가 나중인 쪽, 설정 섹션은 서버 쪽)이 덮어쓰고, 기본은 `merge` 그대로다
    fn merge_at(&self, _rel: &str, base: Option<&Value>, local: &Value, remote: &Value) -> Merge {
        self.merge(base, local, remote)
    }

    /// 지금 이 PC 의 파일(고르지 않은 원래 JSON). 없으면 `Ok(None)`, 읽을 수 없는 것(바로가기·너무 큼·JSON 객체 아님)은 `Err`
    fn read(&self, rel: &str) -> Result<Option<Value>, Unreadable>;

    /// 이 PC 의 파일에서 읽은 값(`read`)을 맞추기에 쓰는 모양으로 — 영역이 **올리지 않는 칸**(상한을 넘는 값 같은 것)은 '모르는 칸'이지 '지운 칸'이 아니다. 마지막으로 맞춘 내용(`base`)에 그 칸이 있었으면
    /// 그 값을 대신 두어 '그대로' 로 읽게 하고(지움이 서버·다른 기기로 퍼지지 않게), 없었으면 뺀다. 기본은 읽은 그대로. 엔진의 읽기·쓰기 직전 비교가 같은 모양을 쓴다
    fn local_view(&self, _rel: &str, raw: &Value, _base: Option<&Value>) -> Value {
        raw.clone()
    }

    /// 잠금 안에서 지금 파일의 표식(`mac_of`)이 `expect`(없으면 None)와 같을 때만 `value` 로 바꾼다. 같지 않으면 `Ok(false)`(그사이 사용자가 고쳤다)
    fn write(&self, rel: &str, expect: Option<&str>, value: &Value, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError>;

    /// 잠금 안에서 지금 파일의 표식이 `expect` 와 같을 때만 지운다. 같지 않으면 `Ok(false)`
    fn delete(&self, rel: &str, expect: &str, mac_of: &dyn Fn(&Value) -> String) -> Result<bool, SyncError>;

    /// 진 쪽 내용을 '새 항목'으로 남길 수 있으면 (새 영역 안 경로, 내용) — 화면에서 바로 보고 고를 수 있게. 항목이 아니면 None(엔진이 이 기기의 `conflicts/` 로 남긴다)
    fn conflict_copy(&self, rel: &str, loser: &Value, device: &str, stamp: &str) -> Option<(String, Value)>;
}

/// 디자이너 볼트에서 **다른 엔진이 맡는** 영역 앞머리(노트는 노트 웹의 `SyncClient`) — 이 엔진은 이 앞머리 항목을 받지도 올리지도 지우지도 않고 보고에도 세지 않는다(R0739 4c).
/// `pad/` 는 4d 부터 이 엔진의 패드 영역(`pad/docs/`·`pad/lib/`)이 맡지만, 영역을 끈 기기에서도 `pad/` 항목이 '건너뜀'으로 세이지 않게 여기에 남긴다
pub const OTHER_AREA_PREFIXES: [&str; 3] = ["note/", "pad/", "settings/"];

/// 엔진이 이번에 맞출 것 — 켠 영역들과 볼트 확인문. 서버 하나·커서 하나에 영역이 여럿 켜질 수 있다.
pub struct Spec {
    areas: Vec<Box<dyn Area>>,
    check_text: String,
}

/// `Spec::plan` 의 결과 — 영역 번호들
#[derive(Default)]
pub(super) struct Plan {
    /// 폴더 표식을 쓸 영역(새로 켠)
    pub added: Vec<usize>,
    /// 폴더 표식을 대조할 영역(다시 켠·계속 켠)
    pub checked: Vec<usize>,
    /// 처음 맞추는 영역 — 서버에 묘비가 있는 경로를 이 기기에서 되살리지 않는다
    pub fresh: BTreeSet<usize>,
}

impl Spec {
    /// 앞머리 규칙: 비어 있지 않으면 `이름/`(조각은 영문·숫자·`_`·`-`)꼴이고, 서로 겹치지 않으며(`a/` 와 `a/b/` 불가), 비어 있는 앞머리는 하나뿐이다.
    pub fn new(areas: Vec<Box<dyn Area>>, check_text: impl Into<String>) -> Result<Spec, SyncError> {
        let bad = |m: String| SyncError::new(ErrKind::Config, m);
        if areas.is_empty() {
            return Err(bad("켠 동기화 영역이 없어요.".into()));
        }
        for (i, a) in areas.iter().enumerate() {
            let p = a.prefix();
            // 경로 조각은 파일 id 의 바탕이자 디스크 경로의 일부다 — `..`·`\`·공백·한글 따위가 들어오지 못하게 영문·숫자·`_`·`-` 만
            let clean = p.strip_suffix('/').is_some_and(|body| body.split('/').all(|seg| !seg.is_empty() && seg.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')));
            if !p.is_empty() && !clean {
                return Err(bad(format!("영역 앞머리 `{p}` 는 `이름/` 꼴(영문·숫자·_·-)이어야 해요.")));
            }
            for b in &areas[i + 1..] {
                if p.starts_with(b.prefix()) || b.prefix().starts_with(p) {
                    return Err(bad(format!("영역 앞머리 `{p}` 와 `{}` 가 겹쳐요.", b.prefix())));
                }
            }
        }
        Ok(Spec { areas, check_text: check_text.into() })
    }

    /// 켜 있는데 자료 폴더에 닿지 못하는 영역이 있는가(`Area::stalled`) — 있으면 이번 받기에서 커서를 붙든다
    pub fn any_stalled(&self) -> bool {
        self.areas.iter().any(|a| a.stalled() || a.rested().is_some())
    }

    /// 지금까지의 허브 할 일 동기화 그대로 — 영역 하나(앞머리 없음)·옛 볼트 확인문. 옛 앱 명령(`sync_once` 등)이 쓴다
    pub fn hub_todo(env: &Env) -> Spec {
        Spec { areas: vec![Box::new(HubTodoArea::new(env.data_dir.clone()))], check_text: CHECK_TEXT.to_string() }
    }

    pub fn check_text(&self) -> &str {
        &self.check_text
    }

    /// 서버 본문 상한 — 켠 영역 중 가장 큰 값
    pub fn max_body(&self) -> u64 {
        self.areas.iter().map(|a| a.max_body()).max().unwrap_or(DEFAULT_BODY_LIMIT)
    }

    /// 선 위 경로가 맞는 영역 — (영역 번호, 영역 안 경로). 앞머리는 서로 겹치지 않아(`new` 가 검사) 맞는 영역은 하나뿐이고, 그 영역의 `path_ok` 를 통과해야 한다
    pub(super) fn route<'p>(&self, wire: &'p str) -> Option<(usize, &'p str)> {
        let (i, rel) = self.areas.iter().enumerate().find_map(|(i, a)| wire.strip_prefix(a.prefix()).map(|r| (i, r)))?;
        self.areas[i].path_ok(rel).then_some((i, rel))
    }

    /// 자료 폴더가 있는 영역들의 폴더 — 연결할 때 표식을 쓴다
    pub(super) fn folders(&self) -> Vec<&Path> {
        self.areas.iter().filter_map(|a| a.folder()).collect()
    }

    /// 이 상태를 만들 때 켜 있던 영역 앞머리 — 없으면 옛 꼴(허브 할 일 하나, 앞머리 없음)
    fn recorded(st: &State) -> Vec<String> {
        st.areas.clone().unwrap_or_else(|| vec![String::new()])
    }

    /// 영역마다 **한 번** 정하는 판정(맞추기를 시작할 때의 상태로) — 표식 쓰기·표식 대조·처음 맞춤(묘비 우선)이 모두 이 판정을 쓴다(따로 판단하지 않는다).
    /// - `New`(새로 켬): 이 상태가 모르는 영역이고 기록도 없다 → 폴더에 표식을 쓰고, 처음 맞춤이다.
    /// - `Resumed`(다시 켬): 이 상태가 모르지만 끌 때 남긴 기록이 있다 → 켜 둔 영역과 똑같이 표식 대조를 거치고(없거나 다르면 멈춤), 처음 맞춤이 아니다(기록이 기준이다).
    /// - `Continuing`(계속 켬): 이 상태가 아는 영역 → 표식 대조. 처음 맞춤은 옛 조건(커서 0·그 영역 기록 없음)일 때만이라, 영역이 하나뿐인 옛 꼴에서는 옛 '기준 없는 첫 맞춤'과 같다.
    pub(super) fn plan(&self, st: &State) -> Plan {
        let rec = Self::recorded(st);
        let want = self.wanted(&rec);
        let have: BTreeSet<usize> = st.files.keys().filter_map(|p| self.route(p).map(|(i, _)| i)).collect();
        let mut plan = Plan::default();
        for (i, a) in self.areas.iter().enumerate() {
            let known = rec.iter().any(|p| p == a.prefix());
            // 갈래가 바뀌어 기록을 버릴 영역(`forget_on_scope_change`)은 이 맞춤이 '처음'이다 — 아직 `reconcile` 이 기록을 버리기 전이라 `has`·커서로는 못 가린다(R0739 4d 결함 찾기 R1:
            // 스위치를 나중에 켜면 묘비를 따르지 않아 다른 기기가 지운 계산서를 되살렸다)
            let reset = Self::base_reset(a.as_ref(), &rec, &want);
            let (phase_new, checked, fresh) = match (known, have.contains(&i)) {
                (false, false) => (true, false, true),
                (false, true) => (false, true, false),
                (true, has) => (false, true, reset || (st.cursor == 0 && !has)),
            };
            if phase_new {
                plan.added.push(i);
            }
            if checked {
                plan.checked.push(i);
            }
            if fresh {
                plan.fresh.insert(i);
            }
        }
        plan
    }

    pub(super) fn area(&self, i: usize) -> &dyn Area {
        self.areas[i].as_ref()
    }

    /// 켠 영역들이 지금 이 PC 에서 찾은 것 — 영역마다 (영역 번호, 목록)
    pub(super) fn listings(&self) -> Vec<(usize, Listing)> {
        (0..self.areas.len()).map(|i| (i, self.areas[i].listing())).collect()
    }

    /// 영역 안 경로 → 선 위 경로
    pub(super) fn wire(&self, i: usize, rel: &str) -> String {
        format!("{}{rel}", self.areas[i].prefix())
    }

    /// 갈래가 바뀌어 이 영역의 기록을 버려야 하나 — 기록을 버리는 영역이고(`forget_on_scope_change`) 더해지거나 빠진 갈래 가운데 기록까지 버리는 것(`scope_resets_base`)이 있을 때
    fn base_reset(a: &dyn Area, have: &[String], want: &[String]) -> bool {
        if !a.forget_on_scope_change() {
            return false;
        }
        let (h, w) = (Self::scopes_of(have, a.prefix()), Self::scopes_of(want, a.prefix()));
        let head = format!("{}#", a.prefix());
        h.iter().filter(|s| !w.contains(s)).chain(w.iter().filter(|s| !h.contains(s))).any(|s| a.scope_resets_base(s.strip_prefix(&head).unwrap_or(s)))
    }

    /// 영역 앞머리 `prefix` 의 갈래 항목들(`앞머리#…`)
    fn scopes_of(v: &[String], prefix: &str) -> Vec<String> {
        let head = format!("{prefix}#");
        v.iter().filter(|e| e.starts_with(&head)).cloned().collect()
    }

    /// 이번 맞춤이 상태에 적을 값 — 쉬는 영역(`Area::stalled`·`rested`)은 갈래를 바꾸지 않고 적어 둔 것을 그대로 둔다(폴더 자리를 모르는 동안 '다른 폴더로 바뀜'으로 읽지 않게, R0739 4d R7)
    fn wanted(&self, have: &[String]) -> Vec<String> {
        let mut want = self.prefixes();
        for a in self.areas.iter().filter(|a| a.stalled() || a.rested().is_some()) {
            let head = format!("{}#", a.prefix());
            want.retain(|e| !e.starts_with(&head));
            want.extend(Self::scopes_of(have, a.prefix()));
        }
        want.sort();
        want
    }

    /// 켠 영역 앞머리(정렬) — 상태에 적어 두었다가 켬/끔이 바뀌었는지 견준다
    fn prefixes(&self) -> Vec<String> {
        // 갈래는 `앞머리#갈래` 항목으로 함께 적는다 — `#` 가 든 항목은 어느 앞머리와도 같지 않아 `plan` 의 '아는 영역' 판정에는 영향이 없다
        let mut p: Vec<String> = self
            .areas
            .iter()
            .flat_map(|a| std::iter::once(a.prefix().to_string()).chain(a.scopes().into_iter().map(move |s| format!("{}#{s}", a.prefix()))))
            .collect();
        p.sort();
        p
    }

    /// 새로 연결한 상태에 적을 값 — 옛 꼴(허브 할 일 하나, 앞머리 없음)이면 None 이라 `state.json` 이 예전과 바이트까지 같다
    pub(super) fn marker(&self) -> Option<Vec<String>> {
        let p = self.prefixes();
        (p != [""]).then_some(p)
    }

    /// 켠 영역이 이 상태를 만들 때와 다르면 커서를 0 으로 돌린다(바뀌었으면 true) — 서버의 변경을 처음부터 견주어 새로 켠 영역의 서버 쪽 파일을 받는다
    /// (이미 아는 판은 `version` 이 같아 건너뛴다). **기록(기준)은 지우지 않는다** — 끈 영역의 기록은 그대로 두고 맞추기에서만 빼므로(`route` 가 모르는 경로),
    /// 끄는 동안 이 기기에서 지운 파일은 다시 켤 때 서버에서도 지워지고, 다른 기기가 지운 파일은 다시 켤 때 이 기기에서도 지워진다(고치지 않았다면).
    /// 볼트 확인이 끝난 뒤에만 부른다(거절된 호출이 상태를 바꾸지 않게).
    pub(super) fn reconcile(&self, st: &mut State) -> bool {
        let have = Self::recorded(st);
        let want = self.wanted(&have);
        if have == want {
            return false;
        }
        // 갈래가 바뀐 영역 중 기록을 버리는 영역(`Area::forget_on_scope_change`)은 기록을 버린다 — 영역의 갈래 항목(`앞머리#…`)만 견준다
        for a in self.areas.iter().filter(|a| a.forget_on_scope_change()) {
            if Self::base_reset(a.as_ref(), &have, &want) {
                st.files.retain(|p, _| !p.starts_with(a.prefix()));
            }
        }
        st.cursor = 0;
        st.areas = (want != [""]).then_some(want);
        true
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::todosync::state::Rec;

    fn spec(prefixes: &[&str]) -> Spec {
        let td = std::env::temp_dir().join("todosync-area-test-unused");
        Spec::new(prefixes.iter().map(|p| Box::new(HubTodoArea::with_prefix(td.clone(), p)) as Box<dyn Area>).collect(), CHECK_TEXT).unwrap()
    }

    fn rec() -> Rec {
        Rec { id: "i".into(), version: 3, hmac: "m".into(), base: json!({}), stamp: None }
    }

    #[test]
    fn routes_by_prefix_and_the_areas_own_whitelist() {
        let s = spec(&[""]);
        assert_eq!(s.route("tasks/t1.json"), Some((0, "tasks/t1.json")));
        assert!(s.route("hub/tasks/t1.json").is_none(), "빈 앞머리 영역은 앞머리 붙은 경로를 모른다");
        let s = spec(&["hub/", "x/"]);
        assert_eq!(s.route("hub/tasks/t1.json"), Some((0, "tasks/t1.json")));
        assert_eq!(s.route("x/board.json"), Some((1, "board.json")));
        for bad in ["tasks/t1.json", "hub/../board.json", "hub/other/a.json", "hubtasks/t1.json", "y/board.json"] {
            assert!(s.route(bad).is_none(), "{bad}");
        }
        assert_eq!(s.wire(0, "board.json"), "hub/board.json");
    }

    #[test]
    fn prefixes_must_be_clean_and_not_overlap() {
        let td = std::env::temp_dir();
        let mk = |ps: &[&str]| Spec::new(ps.iter().map(|p| Box::new(HubTodoArea::with_prefix(td.clone(), p)) as Box<dyn Area>).collect(), CHECK_TEXT).err().map(|e| e.kind);
        assert_eq!(mk(&["hub"]), Some(ErrKind::Config), "끝의 / 가 없다");
        for bad in ["../", "a/../", "a\\b/", "a b/", "한글/", "a//b/", "./", "a:/"] {
            assert_eq!(mk(&[bad]), Some(ErrKind::Config), "{bad}");
        }
        assert_eq!(mk(&["a_b-1/c/"]), None);
        assert_eq!(mk(&["/hub/"]), Some(ErrKind::Config));
        assert_eq!(mk(&["a/", "a/b/"]), Some(ErrKind::Config), "겹친다");
        assert_eq!(mk(&["", "hub/"]), Some(ErrKind::Config), "빈 앞머리는 모든 경로와 겹친다");
        assert_eq!(mk(&[]), Some(ErrKind::Config));
        assert_eq!(mk(&["a/", "b/"]), None);
    }

    #[test]
    fn legacy_state_is_untouched_and_stays_byte_identical() {
        let s = spec(&[""]);
        let mut st = State { cursor: 7, ..State::default() };
        st.files.insert("tasks/t1.json".into(), rec());
        assert!(!s.reconcile(&mut st));
        assert_eq!(st.cursor, 7);
        assert!(!serde_json::to_string(&st).unwrap().contains("areas"), "옛 꼴 상태에는 새 필드가 안 적힌다");
        assert_eq!(s.marker(), None);
    }

    #[test]
    fn turning_areas_on_or_off_restarts_the_cursor_and_keeps_every_record() {
        let mut st = State { cursor: 9, areas: Some(vec!["a/".into(), "b/".into()]), ..State::default() };
        st.files.insert("a/board.json".into(), rec());
        st.files.insert("b/board.json".into(), rec());
        // b 를 끈다 — 커서만 0, 기록은 모두 남는다(다시 켤 때 3자 합치기의 기준이 된다)
        assert!(spec(&["a/"]).reconcile(&mut st));
        assert_eq!((st.cursor, st.files.len(), st.areas.clone()), (0, 2, Some(vec!["a/".to_string()])));
        // 같은 켬 상태로 다시 부르면 아무 일도 없다
        st.cursor = 4;
        assert!(!spec(&["a/"]).reconcile(&mut st));
        assert_eq!(st.cursor, 4);
        // c 를 켠다 — 커서만 0
        assert!(spec(&["a/", "c/"]).reconcile(&mut st));
        assert_eq!((st.cursor, st.areas.clone()), (0, Some(vec!["a/".to_string(), "c/".to_string()])));
        // 옛 꼴(하나·앞머리 없음)로 돌아가면 필드가 다시 빠진다
        assert!(spec(&[""]).reconcile(&mut st));
        assert!(st.areas.is_none());
    }

    #[test]
    fn each_area_gets_one_phase_and_the_rest_follows() {
        let s = spec(&["a/", "b/", "c/"]);
        let mut st = State { cursor: 0, areas: Some(vec!["a/".into(), "b/".into()]), ..State::default() };
        let phases = |st: &State| {
            let p = s.plan(st);
            (p.added, p.checked, p.fresh.into_iter().collect::<Vec<_>>())
        };
        // 연결 직후(커서 0, 기록 없음): a·b 는 계속 켠 영역이라 처음 맞춤, c 는 새로 켠 영역
        assert_eq!(phases(&st), (vec![2], vec![0, 1], vec![0, 1, 2]));
        // 맞춘 뒤(커서 있음): 기록 0개인 계속 켠 영역은 처음이 아니다, 새로 켠 c 만 처음
        st.cursor = 5;
        st.files.insert("a/board.json".into(), rec());
        assert_eq!(phases(&st), (vec![2], vec![0, 1], vec![2]));
        // 끈 동안 기록이 남은 영역(c 를 켠 적 있다가 끔)을 다시 켜면 '다시 켬' — 표식 대조, 처음 아님
        st.files.insert("c/board.json".into(), rec());
        assert_eq!(phases(&st), (vec![], vec![0, 1, 2], vec![]));
    }
}
