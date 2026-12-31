//! 팩 여러 개를 한 번에 넣고 빼기. 한 팩씩 넣는 길(`PackStore::stage`·`Staged::commit`)과 같은 검사(서명이 있으면 서명·`pack_api`·판·겹침)를 파일마다 따로 하고,
//! 틀린 파일은 그 줄만 이유와 함께 실패로 남기며 나머지는 넣는다. 옛 팩의 도구를 새 팩들이 모두 갖추면 그 옛 팩을 같이 뺀다 —
//! 한 팩씩은 옛 팩 도구를 다 가진 팩 하나만 대신할 수 있어서, 옛 PARTS 가 THK·NSK·IKO·선정기로 갈라진 것 같은 경우에 쓴다.
//!
//! 바꾸는 일은 잠금 안에서 `.batch.json` 기록을 먼저 쓰고 이름 바꾸기로만 한다(`.old-`·`.del-` 로 옆에 둔 옛것은 끝까지 남긴다).
//! 중간에 틀어지면 그 자리에서 넣기 전으로 되돌리고, 프로세스가 죽어도 다음 시작 정리(`settle`)가 기록을 보고 되돌린다. 기록을 지우는 순간이 확정이다.
use super::*;
use std::collections::BTreeSet;

/// 사용자가 확인 창에서 본 것에 대한 답(한 번에). 본 것(지문·판·옛 팩 이름)에 묶여 있어 다른 것에는 통하지 않는다.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BatchConsent {
    /// 믿기로 한 개인 키 지문들.
    pub trust: Vec<String>,
    /// 낮은 판으로 바꾸기로 한 것: (이름, 설치된 serial, 들어오는 serial).
    pub older: Vec<(String, u64, u64)>,
    /// 새 팩들이 도구를 다 갖춰 같이 빼기로 한 옛 팩 이름들.
    pub remove: Vec<String>,
}

/// 처음 보는 만든 이 — 그 키로 서명한 팩들을 한 번에 묻는다.
#[derive(Debug, Clone, PartialEq)]
pub struct TrustAsk {
    pub fingerprint: String,
    pub packs: Vec<String>,
    pub tools: usize,
    pub books: bool,
    pub screens: bool,
}

/// 이미 더 새로운 판이 있는데 낮은 판으로 바꾸려 함.
#[derive(Debug, Clone, PartialEq)]
pub struct OlderAsk {
    pub name: String,
    pub installed_version: String,
    pub incoming_version: String,
    pub installed_serial: u64,
    pub incoming_serial: u64,
}

/// 새 팩들이 도구를 다 갖춰 같이 빼게 되는 옛 팩 하나.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoveAsk {
    pub name: String,
    pub title: String,
    pub tools: usize,
    /// 이 옛 팩의 도구를 대신하는 새 팩 이름들(같이 넣는 것 중).
    pub by: Vec<String>,
}

/// 사용자에게 한 번에 물을 것. 비어 있으면 묻지 않고 넣는다.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BatchAsks {
    pub trust: Vec<TrustAsk>,
    pub older: Vec<OlderAsk>,
    pub remove: Vec<RemoveAsk>,
}

impl BatchAsks {
    pub fn is_empty(&self) -> bool {
        self.trust.is_empty() && self.older.is_empty() && self.remove.is_empty()
    }

    /// 사용자가 이 질문을 모두 허락했을 때 다시 부르며 넘길 값.
    pub fn consent(&self) -> BatchConsent {
        BatchConsent {
            trust: self.trust.iter().map(|t| t.fingerprint.clone()).collect(),
            older: self.older.iter().map(|o| (o.name.clone(), o.installed_serial, o.incoming_serial)).collect(),
            remove: self.remove.iter().map(|r| r.name.clone()).collect(),
        }
    }
}

/// 파일 하나의 결과.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// 넣었다. `replaced` = 같은 이름의 옛 판을 바꿈, `superseded` = 이 팩이 도구를 이어받아 같이 뺀 옛 팩.
    Installed { title: String, version: String, tools: usize, replaced: bool, superseded: Vec<String> },
    /// 바꿀 것이 없었다(이미 있는 판·같은 팩이 목록에 두 번).
    Unchanged(String),
    /// 넣지 못했다 — 까닭. 다른 파일에는 영향이 없다.
    Failed(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct BatchLine {
    /// 파일 이름(경로는 싣지 않는다).
    pub file: String,
    /// 팩 이름(서명·모양을 읽은 뒤에만).
    pub name: Option<String>,
    pub outcome: Outcome,
    /// 못 넣은 까닭의 원인(영어일 수 있음) — 결과 창의 '자세히' 에만 보인다. 없으면 None.
    pub detail: Option<String>,
}

/// 같이 뺀 옛 팩.
#[derive(Debug, Clone, PartialEq)]
pub struct RemovedPack {
    pub name: String,
    pub title: String,
    pub tools: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct BatchDone {
    pub lines: Vec<BatchLine>,
    pub removed: Vec<RemovedPack>,
}

pub enum BatchRun {
    /// 사용자 확인이 먼저다 — 아무것도 바꾸지 않았다. 허락하면 `BatchAsks::consent` 를 담아 다시 부른다.
    Ask(BatchAsks),
    Done(BatchDone),
}

/// 한 팩의 도구 판단에 더할 '한꺼번에' 사정: 같이 빠질 설치 팩과 같이 들어오는 다른 팩.
#[derive(Default)]
pub struct BatchView<'a> {
    pub gone: &'a [String],
    pub siblings: &'a [&'a PackMeta],
    pub batch: bool,
}

/// 서명·모양까지 읽은 파일 하나.
struct Cand {
    line: usize,
    path: PathBuf,
    json_bytes: Vec<u8>,
    sig_bytes: Vec<u8>,
    meta: PackMeta,
    signer: Signer,
}

/// `plan` 의 결과(디스크를 바꾸지 않는다).
struct Plan {
    /// 넣을 후보(`Cand` 순번), 파일 순서.
    accepted: Vec<usize>,
    /// 후보 순번 → 실패 까닭 / 바꿀 것 없음 까닭.
    failed: BTreeMap<usize, String>,
    unchanged: BTreeMap<usize, String>,
    /// 같이 뺄 옛 팩 폴더 이름과 그 도구를 이어받는 후보 순번.
    remove: Vec<(String, Vec<usize>)>,
    asks: BatchAsks,
    /// 커밋 때 믿는 목록에 더할 키.
    trust_keys: Vec<String>,
}

fn file_label(path: &Path) -> String {
    path.file_name().map_or_else(|| "?".into(), |n| n.to_string_lossy().into_owned())
}

fn tool_list(tools: &[&str]) -> String {
    let shown: Vec<&str> = tools.iter().take(6).copied().collect();
    format!("{}{}", shown.join(", "), if tools.len() > shown.len() { " …" } else { "" })
}

/// 풀기를 마친 묶음 — 이름 바꾸기(`commit`)만 남았다. 버리면 임시 폴더가 지워진다.
pub struct BatchReady {
    store: PackStore,
    engine: Manifest,
    consent: BatchConsent,
    lines: Vec<BatchLine>,
    cands: Vec<Cand>,
    /// 풀다 틀려 뺀 후보 순번.
    skip: BTreeSet<usize>,
    /// 후보 순번 → 풀어 둔 폴더(`Staged` 의 `commit` 은 쓰지 않는다 — 한 팩씩 넣는 길이다).
    staged: BTreeMap<usize, Staged>,
}

pub enum BatchPrep {
    Ask(BatchAsks),
    Ready(Box<BatchReady>),
}

impl PackStore {
    /// 파일 여러 개를 읽어(서명·`pack_api`·모양, 파일마다 따로) 넣을 계획을 세우고, 사용자 확인이 필요하면 `Ask` 로 멈춘다(바꾼 것 없음).
    /// 확인이 없거나 `consent` 가 다 허락했으면 넣을 팩을 임시 폴더에 풀고 대조한다 — 오래 걸리는 부분이라 잠금 밖이다. 이름 바꾸기는 `BatchReady::commit`.
    pub fn batch_stage(&self, odpacks: &[PathBuf], engine: &Manifest, consent: &BatchConsent) -> Result<BatchPrep, PackError> {
        let mut lines: Vec<BatchLine> = odpacks
            .iter()
            .map(|p| BatchLine { file: file_label(p), name: None, outcome: Outcome::Failed(String::new()), detail: None })
            .collect();
        let mut cands: Vec<Cand> = Vec::new();
        for (line, path) in odpacks.iter().enumerate() {
            match self.inspect(path, engine) {
                Ok((json_bytes, sig_bytes, meta, signer)) => {
                    lines[line].name = Some(meta.name.clone());
                    cands.push(Cand { line, path: path.clone(), json_bytes, sig_bytes, meta, signer });
                }
                Err(e) => {
                    lines[line].outcome = Outcome::Failed(e.to_string());
                    lines[line].detail = e.detail().map(str::to_owned);
                }
            }
        }
        dedupe(&mut cands, &mut lines);
        let packs = self.scan(engine);
        let plan = self.plan(&cands, &BTreeSet::new(), &packs, engine, consent);
        if !plan.asks.is_empty() {
            return Ok(BatchPrep::Ask(plan.asks));
        }
        // 풀기·대조: 틀린 파일은 그 줄만 떨어뜨린다. 떨어진 만큼 계획이 줄 뿐 새로 묻는 일은 생기지 않는다.
        let mut staged: BTreeMap<usize, Staged> = BTreeMap::new();
        let mut skip: BTreeSet<usize> = BTreeSet::new();
        for &ci in &plan.accepted {
            let c = &cands[ci];
            match self.stage_cand(c, engine) {
                Ok(s) => {
                    staged.insert(ci, s);
                }
                Err(e) => {
                    lines[c.line].outcome = Outcome::Failed(e.to_string());
                    skip.insert(ci);
                }
            }
        }
        Ok(BatchPrep::Ready(Box::new(BatchReady { store: self.clone(), engine: engine.clone(), consent: consent.clone(), lines, cands, skip, staged })))
    }

    /// 후보 하나를 임시 폴더에 푼다(`stage` 의 풀기 부분 — 설치 상태 판단은 `plan` 이 이미 했다).
    fn stage_cand(&self, c: &Cand, engine: &Manifest) -> Result<Staged, PackError> {
        fs::create_dir_all(&self.root)?;
        let dir = self.root.join(format!(".staging-{}-{}", std::process::id(), STAGING_SEQ.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir(&dir)?;
        let staged = Staged {
            dir,
            store: self.clone(),
            engine: engine.clone(),
            meta: c.meta.clone(),
            signer: c.signer.clone(),
            consent: Consent::default(),
            json_bytes: c.json_bytes.clone(),
            sig_bytes: c.sig_bytes.clone(),
        };
        unpack(&c.path, &staged)?;
        Ok(staged)
    }

    /// 설치 상태에 비춰 후보들을 가린다. 옛 팩 하나에 대해: 겹치는 후보가 있고, 그 옛 팩의 도구를 후보들이 모두 갖췄으면 같이 뺀다(서명한 쪽은 보지 않는다 — 사용자가 한 번 확인한다).
    /// 갖추지 못했으면 옛 팩은 그대로 두고 겹친 후보를 '남는 도구 이름' 과 함께 실패로 돌린다. 후보가 빠질 때마다 처음부터 다시 따진다(빠진 후보의 도구는 더 갖춘 것이 아니다).
    fn plan(&self, cands: &[Cand], skip: &BTreeSet<usize>, packs: &[LoadedPack], engine: &Manifest, consent: &BatchConsent) -> Plan {
        let mut alive: Vec<usize> = (0..cands.len()).filter(|c| !skip.contains(c)).collect();
        let mut failed: BTreeMap<usize, String> = BTreeMap::new();
        let mut unchanged: BTreeMap<usize, String> = BTreeMap::new();
        loop {
            let union: HashSet<&str> = alive.iter().flat_map(|&c| cands[c].meta.tools.iter().map(String::as_str)).collect();
            let mut remove: Vec<(String, Vec<usize>)> = Vec::new();
            let mut blocked: Vec<(usize, String)> = Vec::new();
            for old in packs.iter().filter(|p| p.is_ok()) {
                let Some(om) = old.meta.as_ref() else { continue };
                if alive.iter().any(|&c| cands[c].meta.name.eq_ignore_ascii_case(&old.name)) {
                    continue; // 같은 이름은 갈아 끼우기다 — 겹침 판단에서 자기 자신과 맞서지 않는다
                }
                let overlapping: Vec<usize> = alive.iter().copied().filter(|&c| cands[c].meta.tools.iter().any(|t| om.tools.contains(t))).collect();
                if overlapping.is_empty() {
                    continue;
                }
                let uncovered: Vec<&str> = om.tools.iter().filter(|t| !union.contains(t.as_str())).map(String::as_str).collect();
                if !uncovered.is_empty() {
                    let why = format!("옛 팩 {} 에는 이 묶음에 없는 도구가 남아 있어 빼지 않았습니다(남는 도구: {})", old.name, tool_list(&uncovered));
                    blocked.extend(overlapping.into_iter().map(|c| (c, why.clone())));
                } else {
                    remove.push((old.name.clone(), overlapping));
                }
            }
            let gone: Vec<String> = remove.iter().map(|(n, _)| n.clone()).collect();
            let mut siblings: Vec<&PackMeta> = Vec::new();
            let mut drop_now: Vec<(usize, Result<String, String>)> = Vec::new(); // Ok = 바꿀 것 없음, Err = 실패
            let mut asks = BatchAsks::default();
            let mut accepted: Vec<usize> = Vec::new();
            let mut trust_keys: Vec<String> = Vec::new();
            for &ci in &alive {
                let c = &cands[ci];
                if let Some((_, why)) = blocked.iter().find(|(b, _)| *b == ci) {
                    drop_now.push((ci, Err(why.clone())));
                    continue;
                }
                let one = Consent {
                    trust_fingerprint: match &c.signer {
                        Signer::Unknown { fingerprint, .. } if consent.trust.contains(fingerprint) => Some(fingerprint.clone()),
                        _ => None,
                    },
                    older: consent.older.iter().find(|(n, _, s)| n.eq_ignore_ascii_case(&c.meta.name) && *s == c.meta.serial).cloned(),
                    replace: None,
                };
                let view = BatchView { gone: &gone, siblings: &siblings, batch: true };
                match self.decide_in(packs, &c.meta, &c.signer, engine, &one, &view) {
                    Err(e) => drop_now.push((ci, Err(e.to_string()))),
                    Ok(Verdict::Hold(Hold::AlreadyInstalled { version, .. })) => drop_now.push((ci, Ok(format!("이미 있는 판입니다({version})")))),
                    Ok(Verdict::Hold(Hold::NeedsTrust { fingerprint, title, tools, books, screens, .. })) => {
                        match asks.trust.iter_mut().find(|t| t.fingerprint == fingerprint) {
                            Some(t) => {
                                t.packs.push(title);
                                t.tools += tools.len();
                                t.books |= books;
                                t.screens |= screens;
                            }
                            None => asks.trust.push(TrustAsk { fingerprint, packs: vec![title], tools: tools.len(), books, screens }),
                        }
                        siblings.push(&c.meta);
                    }
                    Ok(Verdict::Hold(Hold::NeedsOlder { name, installed_version, incoming_version, installed_serial, incoming_serial })) => {
                        asks.older.push(OlderAsk { name, installed_version, incoming_version, installed_serial, incoming_serial });
                        siblings.push(&c.meta);
                    }
                    Ok(Verdict::Hold(Hold::NeedsReplace { .. })) => {} // 한꺼번에 넣을 때는 `view.batch` 라 오지 않는다
                    Ok(Verdict::Go { trust, .. }) => {
                        if let Some(key) = trust.filter(|k| !trust_keys.contains(k)) {
                            trust_keys.push(key);
                        }
                        accepted.push(ci);
                        siblings.push(&c.meta);
                    }
                }
            }
            if drop_now.is_empty() {
                // 같이 뺄 옛 팩: 허락이 없으면 묻는다(허락이 있어도 이름이 같아야 통한다).
                for (name, by) in &remove {
                    if consent.remove.iter().any(|n| n == name) {
                        continue;
                    }
                    if let Some(m) = packs.iter().find(|p| &p.name == name).and_then(|p| p.meta.as_ref()) {
                        asks.remove.push(RemoveAsk { name: name.clone(), title: m.title.clone(), tools: m.tools.len(), by: by.iter().map(|&c| cands[c].meta.name.clone()).collect() });
                    }
                }
                return Plan { accepted, failed, unchanged, remove, asks, trust_keys };
            }
            for (ci, why) in drop_now {
                alive.retain(|&a| a != ci);
                match why {
                    Ok(w) => unchanged.insert(ci, w),
                    Err(w) => failed.insert(ci, w),
                };
            }
        }
    }
}

/// 같은 이름의 팩이 목록에 둘 이상이면 가장 높은 판 하나만 남긴다(같은 판이면 앞의 것). 낮은 판은 실패, 같은 판은 '바꿀 것 없음' 으로 줄에 적는다.
fn dedupe(cands: &mut Vec<Cand>, lines: &mut [BatchLine]) {
    let mut keep: Vec<usize> = Vec::new();
    for i in 0..cands.len() {
        let name = cands[i].meta.name.to_lowercase();
        match keep.iter().position(|&k| cands[k].meta.name.to_lowercase() == name) {
            None => keep.push(i),
            Some(pos) => {
                let k = keep[pos];
                let (win, lose) = if cands[i].meta.serial > cands[k].meta.serial { (i, k) } else { (k, i) };
                keep[pos] = win;
                let (ls, ws) = (cands[lose].meta.serial, cands[win].meta.serial);
                lines[cands[lose].line].outcome = if ls == ws {
                    Outcome::Unchanged("같은 팩이 목록에 두 번 있어 한 번만 넣습니다".into())
                } else {
                    Outcome::Failed(format!("같은 팩의 더 높은 판(일련 {ws})이 함께 들어와 낮은 판(일련 {ls})은 건너뜁니다"))
                };
            }
        }
    }
    let mut idx = 0;
    cands.retain(|_| {
        idx += 1;
        keep.contains(&(idx - 1))
    });
}

impl BatchReady {
    /// 잠금 안에서 설치 상태를 다시 판단하고(풀기 사이에 바뀌었을 수 있다) 이름 바꾸기로 한꺼번에 넣는다. 중간에 틀어지면 넣기 전 상태로 되돌린다.
    /// 호출자는 먼저 대조 결과 캐시를 비운다.
    pub fn commit(mut self) -> Result<BatchRun, PackError> {
        let _guard = lock();
        let store = self.store.clone();
        settle(&store.root); // 멈춘 교체·기록을 되돌린 뒤의 상태를 보고 판단한다
        let packs = store.scan(&self.engine);
        let plan = store.plan(&self.cands, &self.skip, &packs, &self.engine, &self.consent);
        if !plan.asks.is_empty() {
            return Ok(BatchRun::Ask(plan.asks)); // 풀어 두는 사이 설치 상태가 바뀌어 처음 본 것과 달라졌다 — 다시 묻는다
        }
        for (&ci, why) in plan.failed.iter().chain(plan.unchanged.iter()) {
            let line = self.cands[ci].line;
            let reason = why.clone();
            self.lines[line].outcome = if plan.unchanged.contains_key(&ci) { Outcome::Unchanged(reason) } else { Outcome::Failed(reason) };
        }
        let mut done_staged: Vec<Staged> = Vec::new();
        let mut order: Vec<usize> = Vec::new();
        for &ci in &plan.accepted {
            let Some(s) = self.staged.remove(&ci) else { continue };
            s.verify_staged()?;
            order.push(ci);
            done_staged.push(s);
        }
        let removed_info: Vec<RemovedPack> = plan
            .remove
            .iter()
            .filter_map(|(name, _)| packs.iter().find(|p| &p.name == name))
            .filter_map(|p| Some(RemovedPack { name: p.name.clone(), title: p.meta.as_ref()?.title.clone(), tools: p.meta.as_ref()?.tools.len() }))
            .collect();
        let remove_names: Vec<String> = plan.remove.iter().map(|(n, _)| n.clone()).collect();
        let replaced_same: Vec<bool> = done_staged.iter().map(|s| store.root.join(&s.meta.name).exists()).collect();
        if !done_staged.is_empty() || !remove_names.is_empty() {
            apply(&store, done_staged, &remove_names, &plan.trust_keys)?;
        }
        for (k, &ci) in order.iter().enumerate() {
            let c = &self.cands[ci];
            let superseded: Vec<String> = plan.remove.iter().filter(|(_, by)| by.contains(&ci)).map(|(n, _)| n.clone()).collect();
            self.lines[c.line].outcome = Outcome::Installed { title: c.meta.title.clone(), version: c.meta.version.clone(), tools: c.meta.tools.len(), replaced: replaced_same[k], superseded };
        }
        Ok(BatchRun::Done(BatchDone { lines: self.lines, removed: removed_info }))
    }
}

const JOURNAL: &str = ".batch.json";

/// 되돌릴 수 있게 옆에 두는 옛 폴더: 갈아 끼운 팩은 `.old-<이름>`(지금 `settle` 의 뜻과 같다), 뺀 팩은 `.del-<이름>`.
fn apply(store: &PackStore, staged: Vec<Staged>, remove: &[String], trust_keys: &[String]) -> Result<(), PackError> {
    let root = &store.root;
    fs::create_dir_all(root)?;
    let trusted_before = if store.trusted_path().exists() { Some(store.read_trusted()?) } else { None };
    let mut had: Vec<bool> = Vec::new();
    for s in &staged {
        had.push(root.join(&s.meta.name).exists());
    }
    let journal = json!({
        "new": staged.iter().map(|s| s.meta.name.clone()).collect::<Vec<_>>(),
        "replaced": staged.iter().zip(&had).filter(|(_, h)| **h).map(|(s, _)| s.meta.name.clone()).collect::<Vec<_>>(),
        "removed": remove,
        "trusted_before": trusted_before,
    });
    fs::write(root.join(JOURNAL), journal.to_string())?;
    let go = || -> Result<(), PackError> {
        for name in remove {
            move_aside(root, name, ".del-")?;
        }
        for (s, h) in staged.iter().zip(&had) {
            let dest = root.join(&s.meta.name);
            if *h {
                move_aside(root, &s.meta.name, ".old-")?;
            }
            fs::rename(&s.dir, &dest)?;
        }
        for key in trust_keys {
            store.trust(key)?;
        }
        fs::remove_file(root.join(JOURNAL))?; // 확정
        Ok(())
    };
    if let Err(e) = go() {
        match rollback(root, &journal) {
            Ok(()) => return Err(PackError::Io(format!("{e} — 팩 폴더를 넣기 전 상태로 되돌렸습니다"))),
            Err(r) => return Err(PackError::Io(format!("{e} — 되돌리다 멈춤: {r}(다음 시작 때 다시 되돌립니다)"))),
        }
    }
    // 확정 뒤 치우기: 못 지워도 다음 `settle` 이 지운다(`<이름>` 이 있거나 `.del-` 이라 되살리지 않는다).
    for name in remove {
        let _ = fs::remove_dir_all(root.join(format!(".del-{name}")));
    }
    for s in &staged {
        let _ = fs::remove_dir_all(root.join(format!(".old-{}", s.meta.name)));
    }
    Ok(())
}

/// `<이름>` → `<접두사><이름>`(앞서 남은 같은 이름 옆 폴더는 먼저 치운다).
fn move_aside(root: &Path, name: &str, prefix: &str) -> Result<(), PackError> {
    let aside = root.join(format!("{prefix}{name}"));
    if aside.exists() {
        fs::remove_dir_all(&aside)?;
    }
    fs::rename(root.join(name), aside)?;
    Ok(())
}

/// 기록대로 넣기 전으로 되돌린다: 새로 놓은 폴더를 치우고, 옆에 둔 옛것을 제자리로, 믿는 키 목록을 넣기 전 글로. 마지막에 기록을 지운다.
fn rollback(root: &Path, journal: &Value) -> Result<(), PackError> {
    let names = |k: &str| -> Vec<String> { journal[k].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect() };
    let replaced = names("replaced");
    for name in names("new").iter().rev() {
        let (dest, old) = (root.join(name), root.join(format!(".old-{name}")));
        if replaced.contains(name) {
            if old.exists() {
                if dest.exists() {
                    fs::remove_dir_all(&dest)?; // 새 팩이 이미 제자리에 있다
                }
                fs::rename(&old, &dest)?;
            } // 아직 옆으로 옮기기 전이면 제자리가 옛 팩 그대로다
        } else if dest.exists() {
            fs::remove_dir_all(&dest)?; // 처음 놓는 팩이었다
        }
    }
    for name in names("removed") {
        let (dest, del) = (root.join(&name), root.join(format!(".del-{name}")));
        if del.exists() && !dest.exists() {
            fs::rename(del, dest)?;
        }
    }
    let trusted = root.with_file_name(TRUSTED_KEYS);
    match &journal["trusted_before"] {
        Value::Array(keys) => {
            let tmp = trusted.with_extension("json.tmp");
            fs::write(&tmp, json!({"keys": keys}).to_string())?;
            fs::rename(&tmp, &trusted)?;
        }
        _ => {
            if trusted.exists() {
                fs::remove_file(&trusted)?;
            }
        }
    }
    let _ = fs::remove_file(root.join(JOURNAL));
    Ok(())
}

/// 시작 정리의 첫 걸음: 기록이 남아 있으면 한꺼번에 넣다 멈춘 것이니 넣기 전으로 되돌린다. 읽을 수 없는 기록은 지운다(되돌릴 근거가 없고 남기면 매번 막힌다).
pub(super) fn recover(root: &Path) {
    let path = root.join(JOURNAL);
    let Ok(text) = fs::read_to_string(&path) else { return };
    match serde_json::from_str::<Value>(&text) {
        Ok(journal) => {
            let _ = rollback(root, &journal);
        }
        Err(_) => {
            let _ = fs::remove_file(path);
        }
    }
}

impl PackStore {
    /// 이름들로 팩을 한 번에 지운다(경로는 받지 않는다). 하나라도 없으면 아무것도 지우지 않고 실패한다. 중간에 틀어지면 지우기 전으로 되돌린다.
    pub fn remove_many(&self, names: &[String]) -> Result<(), PackError> {
        let _guard = lock();
        settle(&self.root);
        let mut want: Vec<String> = Vec::new();
        for n in names {
            if !want.contains(n) {
                want.push(n.clone());
            }
        }
        let present: Vec<String> = self.dirs().into_iter().map(|(n, _)| n).collect();
        if let Some(missing) = want.iter().find(|n| !present.contains(n)) {
            return Err(PackError::NotFound(missing.clone()));
        }
        if want.is_empty() {
            return Ok(());
        }
        apply(self, Vec::new(), &want, &[])
    }
}
