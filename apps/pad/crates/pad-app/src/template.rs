//! 서식에서 새 문서 · 도움말 예제 '워크시트로 복사'(W8-9 X11, Q-TP ① — 새 파일 형식 없음).
//! 서식 폴더(사용자 것)의 `.odpad` 나 실행 파일에 든 예제(`EXAMPLES`)를 **저장 경로 없는 새 문서**로 연다 — 원본은 안 바뀌고, 저장하면 새 경로를 묻는다.
//! 폴더 밖으로 나가는 이름(`..`·구분자·링크 바깥)과 링크 파일은 거절한다. 열린 문서는 열기 대기열(`pending`)로 웹에 간다.
use crate::{Docs, doc_of_text, warn_texts};
use serde_json::{Value as Json, json};
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};

/// 한 파일 상한 `[AI 제안]` — 서식은 계산서 한 장이라 넉넉하게 32 MiB.
const MAX_BYTES: u64 = 32 << 20;

/// 예제 25개 — 실행 파일 안(`include_str!`), 이름순. 보 블록 4(`library/beam/`)·단면 성질 5(`library/section/`)·골든 9(`pad-core/tests/golden/`)는 원본을 바로 싣고(사본 없음), 나머지 7개는 `examples/` 에서 싣는다. 집합은 시험이 대조한다.
pub const EXAMPLES: [(&str, &str); 25] = [
    ("CT-01.odpad", include_str!("../../../crates/pad-core/tests/golden/CT-01.odpad")),
    ("CT-04.odpad", include_str!("../../../crates/pad-core/tests/golden/CT-04.odpad")),
    ("FE-03.odpad", include_str!("../../../crates/pad-core/tests/golden/FE-03.odpad")),
    ("FE-04.odpad", include_str!("../../../crates/pad-core/tests/golden/FE-04.odpad")),
    ("FE-05.odpad", include_str!("../../../crates/pad-core/tests/golden/FE-05.odpad")),
    ("FE-06.odpad", include_str!("../../../crates/pad-core/tests/golden/FE-06.odpad")),
    ("FE-10.odpad", include_str!("../../../crates/pad-core/tests/golden/FE-10.odpad")),
    ("FE-11.odpad", include_str!("../../../crates/pad-core/tests/golden/FE-11.odpad")),
    ("FE-12.odpad", include_str!("../../../crates/pad-core/tests/golden/FE-12.odpad")),
    ("angle.odpad", include_str!("../../../library/section/angle.odpad")),
    ("cantilever_end_point.odpad", include_str!("../../../library/beam/cantilever_end_point.odpad")),
    ("cantilever_uniform.odpad", include_str!("../../../library/beam/cantilever_uniform.odpad")),
    ("channel.odpad", include_str!("../../../library/section/channel.odpad")),
    ("condition_if.odpad", include_str!("../../../examples/condition_if.odpad")),
    ("function_define.odpad", include_str!("../../../examples/function_define.odpad")),
    ("h_beam.odpad", include_str!("../../../library/section/h_beam.odpad")),
    ("integral_basic.odpad", include_str!("../../../examples/integral_basic.odpad")),
    ("matrix_basic.odpad", include_str!("../../../examples/matrix_basic.odpad")),
    ("rect_tube.odpad", include_str!("../../../library/section/rect_tube.odpad")),
    ("round_tube.odpad", include_str!("../../../library/section/round_tube.odpad")),
    ("ss_center_point.odpad", include_str!("../../../library/beam/ss_center_point.odpad")),
    ("ss_uniform.odpad", include_str!("../../../library/beam/ss_uniform.odpad")),
    ("stats_basic.odpad", include_str!("../../../examples/stats_basic.odpad")),
    ("sum_product.odpad", include_str!("../../../examples/sum_product.odpad")),
    ("units_stress.odpad", include_str!("../../../examples/units_stress.odpad")),
];

#[derive(Default)]
pub struct Dirs {
    templates: Option<PathBuf>,
}

/// 이름 하나(구분자·`..` 없음)에 `.odpad` 확장자인지.
fn name_ok(name: &str) -> bool {
    let mut parts = Path::new(name).components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None))
        && !name.contains(['/', '\\'])
        && Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case("odpad"))
}

/// 링크가 아닌 일반 파일인지(링크는 가리키는 곳이 폴더 밖일 수 있어 따라가지 않는다).
fn plain_file(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file())
}

/// 문서 글의 제목, 비었거나 못 읽으면 파일 이름.
fn title_of(name: &str, text: Option<&str>) -> String {
    text.and_then(|t| pad_file::from_str(t).ok())
        .map(|(d, _)| d.meta.title)
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| name.trim_end_matches(".odpad").to_owned())
}

fn read_limited(path: &Path) -> Result<String, String> {
    read_handle(fs::File::open(path).map_err(|e| format!("{}: 읽지 못했습니다: {e}", path.display()))?, path)
}

/// 이미 연 핸들에서 상한까지 읽는다(`path` 는 오류 글용).
fn read_handle(file: fs::File, path: &Path) -> Result<String, String> {
    let fail = |e: std::io::Error| format!("{}: 읽지 못했습니다: {e}", path.display());
    let mut text = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut text).map_err(fail)?;
    if text.len() as u64 > MAX_BYTES {
        return Err(format!("{}: 너무 큽니다({} MiB 넘음)", path.display(), MAX_BYTES >> 20));
    }
    Ok(text)
}

/// 연 핸들이 지금 `path`(링크 아님)가 가리키는 그 파일인지 — 확인한 파일과 읽는 파일이 같다는 증거.
/// shortcut: 윈도에는 같은 파일 비교가 없어(std 불안정) 핸들이 일반 파일인지만 본다, 윈도 바꿔치기까지 막으려면 파일 식별자 비교(windows-sys 의존성)가 필요.
fn same_file(file: &fs::File, path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        matches!((file.metadata(), fs::symlink_metadata(path)), (Ok(a), Ok(b)) if (a.dev(), a.ino()) == (b.dev(), b.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        file.metadata().is_ok_and(|m| m.is_file())
    }
}

impl Docs {
    /// 서식 폴더. 폴더는 만들지 않는다. 예제는 실행 파일 안이라 폴더가 없다.
    pub fn set_template_dir(&mut self, templates: PathBuf) {
        self.template_dirs = Dirs { templates: Some(templates) };
    }

    /// `{templates: [{name, title}], examples: [...]}`(이름순). `title` 은 문서 제목, 없거나 못 읽으면 파일 이름.
    /// 서식 폴더가 없거나 정해지지 않았으면 서식 목록은 빈 배열이고, 링크 파일은 목록에서 뺀다.
    pub fn template_list(&self) -> Json {
        let dir = self.template_dirs.templates.as_deref();
        let mut names: Vec<String> = dir
            .and_then(|d| fs::read_dir(d).ok())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| plain_file(&e.path()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| name_ok(n))
            .collect();
        names.sort_unstable();
        let templates: Vec<Json> = names
            .into_iter()
            .map(|name| {
                let text = dir.and_then(|d| read_limited(&d.join(&name)).ok());
                json!({ "title": title_of(&name, text.as_deref()), "name": name })
            })
            .collect();
        let examples: Vec<Json> = EXAMPLES.iter().map(|(name, text)| json!({ "name": name, "title": title_of(name, Some(text)) })).collect();
        json!({ "templates": templates, "examples": examples })
    }

    /// `kind`(`template`·`example`)의 `name` 을 새 문서(경로 없음, 수정 안 됨)로 열기 대기열에 쌓는다. 응답 `{id}`. 웹은 이어서 `doc-pending` 으로 비운다.
    /// 예제는 실행 파일에 든 것이라 신뢰 문서, 서식은 사용자 폴더 것이라 외부 문서처럼 실행 영역을 막는다.
    /// 서식의 그림 자산은 원본 서식 곁 `.assets` 에서 첫 저장 때 새 경로로 복사한다(`asset_src`).
    pub fn template_open(&mut self, kind: &str, name: &str) -> Result<Json, String> {
        if !matches!(kind, "template" | "example") {
            return Err(format!("알 수 없는 종류입니다: {kind} (template·example)"));
        }
        if !name_ok(name) {
            return Err(format!("{name}: 폴더 안의 .odpad 파일 이름이 아니라 거절했습니다"));
        }
        let (text, source) = if kind == "example" {
            let (_, text) = EXAMPLES.iter().find(|(n, _)| *n == name).ok_or_else(|| format!("{name}: 찾지 못했습니다: 내장 예제에 없습니다"))?;
            ((*text).to_owned(), None)
        } else {
            let dir = self.template_dirs.templates.as_deref().ok_or("서식 폴더가 정해지지 않았습니다")?;
            // 핸들을 먼저 하나 열고, 경로 확인이 그 핸들과 같은 파일을 가리킬 때만 그 핸들로 읽는다(확인과 읽기 사이 바꿔치기 방지).
            let path = dir.join(name);
            if !plain_file(&path) {
                return Err(format!("{name}: 서식 폴더 안의 일반 파일이 아니라 거절했습니다"));
            }
            let file = fs::File::open(&path).map_err(|e| format!("{name}: 찾지 못했습니다: {e}"))?;
            let real = fs::canonicalize(&path).map_err(|e| format!("{name}: 찾지 못했습니다: {e}"))?;
            let inside = fs::canonicalize(dir).is_ok_and(|d| real.parent() == Some(d.as_path()));
            if !inside || !plain_file(&path) || !same_file(&file, &path) {
                return Err(format!("{name}: 서식 폴더 안의 일반 파일이 아니라 거절했습니다"));
            }
            (read_handle(file, &real)?, Some(real))
        };
        let (doc, warnings, _) = doc_of_text(&text).map_err(|e| format!("{name}: {e}"))?;
        let id = self.insert(doc, None, None, None, false, kind == "example", None)?;
        if let Some(open) = self.open.get_mut(&id) {
            open.asset_src = source;
        }
        let summary = self.summary(&id, warn_texts(&warnings))?;
        self.pending.push(json!({ "opened": summary }));
        Ok(json!({ "id": id }))
    }
}
