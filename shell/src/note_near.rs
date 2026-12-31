//! 노트끼리 뜻이 얼마나 가까운가(사용자 2026-12-30 "자동분류는 뜻찾기 기능도 활용하면 좋겠네") — 노트 탭의 자동 연결·자동 분류가 묻는다.
//! 노트 하나의 벡터 = 덩이 벡터(`embed::chunk`, 제목을 앞에 붙임)들의 평균. 볼트 전체를 견주므로 덩이마다 견주는 찾기 색인과 따로 둔다(메모리에만, 노트 1,000개 ≈ 1 MB).
//! 낱말 점수·섞기·제안은 노트 화면(`apps/note/web/js/suggest.js`)이 한다 — 모델이 없으면 낱말만으로도 되게. 노트 글은 이 기기 밖으로 나가지 않는다.
use crate::{
    embed::{self, Encoder},
    embed_src::{read_note_at, walk_notes},
    vault::Vault,
};
use serde_json::{json, Map, Value};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager};

const ASK_MAX: usize = 2000;

/// 볼트 하나의 노트 벡터(경로 → 서명·벡터). 글이 없어 벡터가 안 되는 노트는 빈 벡터로 두어 다시 읽지 않는다
#[derive(Default)]
struct Near {
    root: PathBuf,
    docs: HashMap<String, (u64, Vec<f32>)>,
}

static NEAR: Mutex<Option<Near>> = Mutex::new(None);

fn unit(mut v: Vec<f32>) -> Vec<f32> {
    let n = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !n.is_finite() || n <= 0.0 {
        return vec![];
    }
    v.iter_mut().for_each(|x| *x /= n);
    v
}

fn doc_vector(enc: &dyn Encoder, title: &str, text: &str) -> Vec<f32> {
    let mut texts: Vec<String> = embed::chunk(&embed::packed_paragraph_units(text, 0)).into_iter().map(|p| format!("{title}\n{}", p.text)).collect();
    if texts.is_empty() {
        texts.push(title.to_string());
    }
    let vs: Vec<Vec<f32>> = enc.encode(&texts).into_iter().map(unit).filter(|v| !v.is_empty()).collect();
    let Some(first) = vs.first() else { return vec![] };
    let mut sum = vec![0.0; first.len()];
    for v in &vs {
        sum.iter_mut().zip(v).for_each(|(s, x)| *s += x);
    }
    unit(sum)
}

impl Near {
    /// 볼트와 맞춘다: 새·바뀐 노트만 다시 만들고 없어진 것은 뺀다
    fn refresh(&mut self, enc: &dyn Encoder, root: &Path) {
        if self.root != root {
            *self = Near { root: root.to_path_buf(), docs: HashMap::new() };
        }
        let files = walk_notes(root).0;
        let live: HashSet<&str> = files.iter().map(|(id, ..)| id.as_str()).collect();
        self.docs.retain(|id, _| live.contains(id.as_str()));
        for (id, stamp, _) in &files {
            if self.docs.get(id).is_some_and(|(s, _)| s == stamp) {
                continue;
            }
            let Some((text, _)) = read_note_at(&root.join(id)) else { continue };
            let title = id.rsplit('/').next().unwrap_or(id).trim_end_matches(".md");
            self.docs.insert(id.clone(), (*stamp, doc_vector(enc, title, &text)));
        }
    }

    /// `path` 와 가까운 노트 `[경로, 코사인]`(큰 순, 자기 빼고)
    fn nearest(&self, path: &str, limit: usize) -> Vec<(&str, f32)> {
        let Some((_, me)) = self.docs.get(path).filter(|(_, v)| !v.is_empty()) else { return vec![] };
        let mut out: Vec<(&str, f32)> =
            self.docs.iter().filter(|(id, (_, v))| *id != path && v.len() == me.len()).map(|(id, (_, v))| (id.as_str(), me.iter().zip(v).map(|(a, b)| a * b).sum())).collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        out.truncate(limit);
        out
    }
}

/// 노트마다 뜻이 가까운 노트(노트 탭만). `{status: "ok"|"off", message?, near: {경로: [[경로, 코사인], …]}}` — 모델이 없으면 off 이고 화면은 낱말만으로 제안한다
#[tauri::command]
pub async fn ergo_note_near(app: AppHandle, paths: Vec<String>, limit: Option<usize>) -> Result<Value, String> {
    let off = |m: String| json!({"status": "off", "message": m, "near": {}});
    let Some((root, _)) = app.try_state::<Vault>().and_then(|v| v.search_root()) else { return Ok(off("노트 볼트를 정하지 않았어요".into())) };
    tauri::async_runtime::spawn_blocking(move || {
        let enc = match embed::engine(&crate::search::model_dirs()) {
            Ok(e) => e,
            Err(e) => return off(e),
        };
        let mut guard = NEAR.lock().unwrap_or_else(|e| e.into_inner());
        let near = guard.get_or_insert_with(Near::default);
        near.refresh(enc.as_ref(), &root);
        let limit = limit.unwrap_or(50).clamp(1, 200);
        let out: Map<String, Value> = paths.iter().take(ASK_MAX).map(|p| (p.clone(), json!(near.nearest(p, limit)))).collect();
        json!({"status": "ok", "near": out})
    })
    .await
    .map_err(|e| format!("비슷한 노트를 찾지 못했어요: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 글자 '가'·'나' 의 수를 두 축으로 하는 가짜 모델
    struct Fake(Mutex<usize>);
    impl Encoder for Fake {
        fn encode(&self, texts: &[String]) -> Vec<Vec<f32>> {
            *self.0.lock().unwrap() += texts.len();
            texts.iter().map(|t| vec![t.matches('가').count() as f32, t.matches('나').count() as f32]).collect()
        }
    }

    #[test]
    fn nearest_orders_by_meaning_and_only_changed_notes_are_read_again() {
        let t = tempfile::tempdir().unwrap();
        let put = |p: &str, s: &str| std::fs::write(t.path().join(p), s).unwrap();
        put("a.md", "가가가가 가가가가");
        put("b.md", "가가가가 가가나나");
        put("c.md", "나나나나 나나나나");
        put("빈.md", "");
        let enc = Fake(Mutex::new(0));
        let mut n = Near::default();
        n.refresh(&enc, t.path());
        let ids = |n: &Near, p: &str| n.nearest(p, 9).iter().map(|(i, _)| i.to_string()).collect::<Vec<_>>();
        assert_eq!(ids(&n, "a.md"), ["b.md", "c.md"]); // 글이 없는 노트·자기는 빠진다
        assert!(n.nearest("빈.md", 9).is_empty() && n.nearest("없음.md", 9).is_empty());
        let before = *enc.0.lock().unwrap();
        n.refresh(&enc, t.path());
        assert_eq!(*enc.0.lock().unwrap(), before);
        std::fs::remove_file(t.path().join("b.md")).unwrap();
        put("c.md", "가가가가 가가가가 가");
        n.refresh(&enc, t.path());
        assert_eq!((*enc.0.lock().unwrap(), ids(&n, "a.md")), (before + 1, vec!["c.md".to_string()]));
    }
}
