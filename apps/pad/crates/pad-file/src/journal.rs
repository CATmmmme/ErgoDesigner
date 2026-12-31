//! op 저널(design-plan 2.2): 저장 안 한 편집을 `<이름>.odpad.journal` 에 덧붙이고, 정상 저장·닫기 때 지운다.
//!
//! JSON Lines(UTF-8, LF). 첫 줄 `{"journal":2,"base":"<그 시점 .odpad 텍스트>"}` — 바탕 문서를 문자열로 머리에 넣어
//! 원본 파일과 상관없이 복구하고, JSON 중첩 한도(127단)를 머리가 깎아 먹지 않는다. 이후 한 줄에 op 하나
//! (문서에 실제로 적용된 op — undo·redo 면 그때 적용된 op).
use crate::{
    Error, Result, Warning,
    decode::{Ctx, decode_region},
    encode::encode_region,
    from_str, regions, to_string, write_atomic,
};
use pad_core::{Area, Canvas, DocSetting, Document, EditOp, Orientation, Section};
use serde_json::{Map, Value, json};
use std::{
    collections::HashSet,
    fmt, fs,
    io::{self, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

/// 2 = `set_show_steps` op 추가, 3 = `set_layout`·`kind` op 추가. 옛 판만 아는 앱은 새 op 에서 재생을 멈추고 앞부분만으로 저널을 덮어써 뒤 편집을 잃으므로,
/// 판을 올려 그런 앱이 머리에서 거절(파일은 그대로)하게 한다. 4 = 섹션·붙여넣기 op. 5 = P3 영역 종류(program·solve·plot·analysis)의 `kind` op. 6 = 영역 태그·메모 `set_metadata` op(W6-8 X5)와 문서 스타일 `set_styles` op(W7-10 X4b, 판을 올리지 않고 7 에 함께 쓴다)와 기호 키워드 숨김 `set_hide_keywords` op(W6-9 S7, 판을 따로 올리지 않고 6 에 함께 쓴다). 7 = 여러 op 를 한 줄로 묶는 `batch` op 와 sheet 영역(`kind` op 의 새 종류, W7-1 C5). 8 = 문서 설정 op 넷(`set_units_system`·`set_calc_options`·`set_header_footer`·`set_result_format`) — 판 7 앱은 이 줄을 `CorruptLine` 으로 보고 그 뒤 편집을 버린 채 저널을 덮어쓰므로 판을 올려 머리에서 거절(저널 파일은 그대로)하게 한다. 9 = 셀렉터 영역의 쓴 줄·선정 이유 `set_selector_evidence` op(R0685, 파일 판 1.7) — 판 8 앱은 이 줄을 `CorruptLine` 으로 보고 뒤 편집을 버리므로 판을 올려 머리에서 거절하게 한다. 10 = 셀렉터 영역의 작업대 상태 `set_selector` 의 선택 키 `workbench`(R0716 ②-B, 파일 판 1.8) — 판 9 앱은 이 키를 모르고 무시해 되돌림이 어긋나므로 판을 올려 머리에서 거절하게 한다. 11 = 교재 인용 영역의 `kind` op(`kind:"cite"`, 교재 팩 설계서 S4, 파일 판 1.9) — 판 10 앱은 이 줄을 `CorruptLine` 으로 보고 뒤 편집을 버린 채 저널을 덮어쓰므로 판을 올려 머리에서 거절하게 한다. 인용 영역을 넣는 `insert_region` 은 영역 객체라 옛 앱도 모르는 영역으로 읽는다. 12 = 프로젝트 보드 `board_patch` op(보드 설계서 2.6, 파일 판 1.10) — 판 11 앱은 이 줄을 `CorruptLine` 으로 보고 뒤 편집을 버린 채 저널을 덮어쓰므로 판을 올려 머리에서 거절하게 한다. `add_card`·`remove_card` 는 영역 op 와 `board_patch` 의 `batch` 로 저널에 남는다. 읽기는 1~14를 받는다. 13 = LM 계산 요약 영역 `lmcalc` 의 `kind` op·`insert_region`(R0762, 파일 판 1.11) — 판 12 앱은 이 줄에서 재생을 멈추고 앞부분만으로 저널을 덮어쓰므로 판을 올려 머리에서 거절하게 한다. 14 = `lmcalc` 의 `tool` 키(R0768, 파일 판 1.12) — 판 13 앱은 이 키가 든 `kind` op 를 모르는 키로 거절해 뒤 편집을 버린 채 저널을 덮어쓰므로 판을 올려 머리에서 거절하게 한다.
/// 15 = 계산기 카드·계산서 `calcdoc` 의 `kind` op(R0768).
const JOURNAL_VERSION: u64 = 15;

/// 이 프로세스에서 열려 있는 저널 경로. 같은 경로에 둘째 [`Journal::start`] 가 앞 저널을 교체·삭제하지 못하게 한다.
// shortcut: 프로세스 안만 막는다(다른 프로세스는 앱의 단일 인스턴스가 막음), 여러 프로세스가 같은 문서를 열게 되면 파일 잠금으로 넓힌다.
static OPEN: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// [`OPEN`] 에 올린 경로 한 칸. 놓으면 내려간다.
#[derive(Debug)]
struct Slot(PathBuf);

fn registry_key(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let name = path.file_name().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "파일 이름이 없는 경로")
            })?;
            let parent = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            Ok(fs::canonicalize(parent)?.join(name))
        }
        other => other,
    }
}

fn in_use() -> Error {
    Error::Io(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "이 경로에 이미 열린 저널이 있습니다",
    ))
}

impl Slot {
    fn claim(path: &Path) -> Result<Slot> {
        let key = registry_key(path)?;
        let mut open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        if open.get_or_insert_with(HashSet::new).insert(key.clone()) {
            Ok(Slot(key))
        } else {
            Err(in_use())
        }
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Some(open) = OPEN.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
            open.remove(&self.0);
        }
    }
}

/// 열려 있는 저널. [`Journal::start`] 가 머리를 새로 쓰고, [`Journal::append`] 가 op 를 덧붙인다.
#[derive(Debug)]
pub struct Journal {
    file: fs::File,
    path: PathBuf,
    /// 정상으로 쓰인 바이트 수. 덧붙이기가 중간에 실패하면 여기까지 되돌린다.
    len: u64,
    /// 되돌리기마저 실패해 끝에 깨진 줄이 남았을 수 있다 — 이후 덧붙이기는 오류, 호출자가 `start` 로 새로 시작한다.
    broken: bool,
    slot: Slot,
}

/// 복구는 했지만 사용자에게 알려야 하는 일.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JournalWarning {
    /// 마지막 줄이 LF 없이 끊겼다(쓰는 중 종료) — 버렸다.
    TornTail,
    /// 해석할 수 없는 줄(파일 기준 1부터) — 그 줄부터 뒤는 버렸다.
    CorruptLine { line: usize },
    /// 문서에 적용할 수 없는 op 줄 — 그 줄부터 뒤는 버렸다.
    OpRejected { line: usize, why: String },
}

impl fmt::Display for JournalWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TornTail => write!(f, "저널의 마지막 줄이 끊겨 버렸습니다"),
            Self::CorruptLine { line } => {
                write!(f, "저널 {line}번째 줄이 깨져 그 앞까지만 복구했습니다")
            }
            Self::OpRejected { line, why } => {
                write!(
                    f,
                    "저널 {line}번째 줄을 적용할 수 없어({why}) 그 앞까지만 복구했습니다"
                )
            }
        }
    }
}

/// 복구 결과: 바탕 문서에 저널의 op 를 차례로 적용한 문서.
#[derive(Debug)]
pub struct Recovered {
    pub doc: Document,
    /// 적용한 op 수.
    pub applied: usize,
    pub warnings: Vec<JournalWarning>,
    /// 바탕 문서와 삽입 영역을 읽다 나온 경고(새 판·모르는 영역·키). 적용하지 못한 줄의 경고는 없다.
    pub doc_warnings: Vec<Warning>,
    /// 저널 머리의 바탕 글(편집을 시작한 시점의 .odpad 텍스트) — 복구 전에 파일이 바뀌었는지 가리는 기준.
    pub base: String,
}

fn bad_head(why: &str) -> Error {
    Error::Invalid {
        at: "journal.head".into(),
        why: why.into(),
    }
}

fn op_to_value(op: &EditOp) -> Result<Value> {
    Ok(match op {
        EditOp::SetArea { section, area } => json!({"op":"set_area", "section":section,
            "collapsed":area.collapsed, "protected":area.protected, "calc_off":area.calc_off}),
        EditOp::SetSectionKind { section, kind } => {
            json!({"op":"set_section_kind", "section":section,
            "value":section_text(&Section { kind:kind.clone(), ..Section::default() })?})
        }
        EditOp::WrapSection {
            section,
            first,
            last,
            wrapper,
        } => json!({"op":"wrap_section",
            "section":section, "first":first, "last":last, "wrapper":section_text(wrapper)?}),
        EditOp::UnwrapSection { section } => json!({"op":"unwrap_section", "section":section}),
        EditOp::ReplaceSection {
            section,
            replacement,
        } => json!({"op":"replace_section", "section":section,
            "replacement":section_text(replacement)?}),
        EditOp::PasteRegions {
            section,
            after,
            regions,
        } => json!({"op":"paste_regions", "section":section,
            "after":after, "value":section_text(&Section { regions:regions.clone(), ..Section::default() })?}),
        EditOp::SetSource { region, source } => {
            json!({"op": "set_source", "region": region, "source": source})
        }
        EditOp::InsertRegion {
            section,
            after,
            region,
        } => json!({
            "op": "insert_region", "section": section, "after": after,
            "region": encode_region(region, "journal.op.region")?,
        }),
        EditOp::SetBody { region, body } => {
            json!({"op": "set_body", "region": region, "body": body})
        }
        EditOp::SetShowSteps { region, on } => {
            json!({"op": "set_show_steps", "region": region, "on": on})
        }
        EditOp::SetSelector {
            region,
            inputs,
            selection,
            workbench,
        } => {
            let mut line = json!({
                "op": "set_selector", "region": region, "selection": selection,
                // 순서가 의미(화면 표 순서)라 객체가 아니라 [핀, 글] 쌍 배열로 쓴다.
                "inputs": inputs.iter().map(|(pin, text)| json!([pin, text])).collect::<Vec<_>>(),
            });
            // 작업대 상태(저널 10판): 바꾸는 줄에만 쓴다(`None` = 그대로 → 키 없음, 빈 글 = 지움).
            if let Some(w) = workbench {
                line["workbench"] = json!(w);
            }
            line
        }
        EditOp::SetSelectorEvidence { region, used, reason } => {
            json!({"op": "set_selector_evidence", "region": region, "used": regions::used_to_json(used), "reason": reason})
        }
        EditOp::SetPage { orientation } => {
            json!({"op": "set_page", "orientation": orientation.name()})
        }
        EditOp::SetStyles { styles } => json!({"op": "set_styles", "styles": styles}),
        // 조각은 JSON 객체 그대로 싣는다(글로 감싸지 않아 저널 줄을 눈으로 읽을 수 있다). 깨진 글이면 줄을 쓰지 않고 오류.
        EditOp::SetBoard { patch } => {
            let value = serde_json::from_str::<Value>(patch).map_err(Error::Json)?;
            json!({"op": "board_patch", "patch": value})
        }
        // 문서 설정 셋(단위계·계산 옵션·머리글/바닥글)은 `set_<meta 키>` + `value`(그 칸의 원문), 결과 서식은 영역별 `format`(원문, 빈 글 = 없음).
        // 판 8 에서 들어온 줄이다(JOURNAL_VERSION 설명).
        EditOp::SetDocSetting { setting, value } => json!({"op": format!("set_{}", setting.name()), "value": value}),
        EditOp::SetResultFormat { region, format } => json!({"op": "set_result_format", "region": region, "format": format}),
        EditOp::SetLayout { region, canvas } => json!({
            "op": "set_layout", "region": region,
            "canvas": canvas.map(|c| json!({"x": c.x, "y": c.y, "w": c.w, "h": c.h})),
        }),
        EditOp::SetHideKeywords { region, on } => {
            json!({"op": "set_hide_keywords", "region": region, "on": on})
        }
        EditOp::SetMetadata { region, tags, memo } => {
            json!({"op": "set_metadata", "region": region, "tags": tags, "memo": memo})
        }
        EditOp::Kind { region, op } => regions::op_to_value(region, op)?,
        EditOp::Batch { ops } => json!({"op": "batch", "ops": ops.iter().map(op_to_value).collect::<Result<Vec<_>>>()?}),
        EditOp::DeleteRegion { region } => json!({"op": "delete_region", "region": region}),
        EditOp::MoveRegion {
            region,
            to_section,
            after,
        } => {
            json!({"op": "move_region", "region": region, "to_section": to_section, "after": after})
        }
    })
}

// 기존 문서 codec으로 모르는 키도 보존한다. 문자열 봉투로 JSON 중첩 한도를 더 깎지 않는다.
fn section_text(section: &Section) -> Result<String> {
    to_string(&Document {
        sections: vec![section.clone()],
        ..Document::default()
    })
}

fn take_section(
    map: &mut Map<String, Value>,
    key: &str,
    cx: &mut Ctx,
) -> std::result::Result<Section, String> {
    let text = take_string(map, key)?;
    let (mut doc, mut warnings) = from_str(&text).map_err(|e| e.to_string())?;
    if doc.sections.len() != 1 {
        return Err("섹션 하나가 필요합니다".into());
    }
    cx.warnings.append(&mut warnings);
    Ok(doc.sections.remove(0))
}

fn take_string(map: &mut Map<String, Value>, key: &str) -> std::result::Result<String, String> {
    match map.remove(key) {
        Some(Value::String(s)) => Ok(s),
        _ => Err(format!("'{key}' 문자열이 없습니다")),
    }
}

fn take_after(map: &mut Map<String, Value>) -> std::result::Result<Option<String>, String> {
    match map.remove("after") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s)),
        Some(_) => Err("'after' 는 문자열이나 null 이어야 합니다".into()),
    }
}

fn op_from_value(value: Value, cx: &mut Ctx) -> std::result::Result<EditOp, String> {
    let Value::Object(mut m) = value else {
        return Err("객체가 아닙니다".into());
    };
    let name = take_string(&mut m, "op")?;
    match name.as_str() {
        "set_area" => {
            let mut flag = |key: &str| match m.remove(key) {
                Some(Value::Bool(value)) => Ok(value),
                _ => Err(format!("'{key}' 은 true/false 여야 합니다")),
            };
            let area = Area {
                collapsed: flag("collapsed")?,
                protected: flag("protected")?,
                calc_off: flag("calc_off")?,
            };
            Ok(EditOp::SetArea {
                section: take_string(&mut m, "section")?,
                area,
            })
        }
        "set_section_kind" => {
            let Section { kind, .. } = take_section(&mut m, "value", cx)?;
            Ok(EditOp::SetSectionKind {
                section: take_string(&mut m, "section")?,
                kind,
            })
        }
        "wrap_section" => Ok(EditOp::WrapSection {
            section: take_string(&mut m, "section")?,
            first: take_string(&mut m, "first")?,
            last: take_string(&mut m, "last")?,
            wrapper: take_section(&mut m, "wrapper", cx)?,
        }),
        "unwrap_section" => Ok(EditOp::UnwrapSection {
            section: take_string(&mut m, "section")?,
        }),
        "replace_section" => Ok(EditOp::ReplaceSection {
            section: take_string(&mut m, "section")?,
            replacement: take_section(&mut m, "replacement", cx)?,
        }),
        "paste_regions" => Ok(EditOp::PasteRegions {
            section: take_string(&mut m, "section")?,
            after: take_after(&mut m)?,
            regions: take_section(&mut m, "value", cx)?.regions,
        }),
        "set_source" => Ok(EditOp::SetSource {
            region: take_string(&mut m, "region")?,
            source: take_string(&mut m, "source")?,
        }),
        "set_body" => {
            let body = take_string(&mut m, "body")?;
            crate::check_body(&body)?;
            Ok(EditOp::SetBody {
                region: take_string(&mut m, "region")?,
                body,
            })
        }
        "set_show_steps" => {
            let Some(Value::Bool(on)) = m.remove("on") else {
                return Err("'on' 은 true/false 여야 합니다".into());
            };
            Ok(EditOp::SetShowSteps {
                region: take_string(&mut m, "region")?,
                on,
            })
        }
        "set_selector" => {
            let selection = take_string(&mut m, "selection")?;
            if !selection.is_empty() {
                serde_json::from_str::<Value>(&selection)
                    .map_err(|e| format!("'selection' 이 JSON 이 아닙니다: {e}"))?;
            }
            let Some(Value::Array(pairs)) = m.remove("inputs") else {
                return Err("'inputs' 배열이 없습니다".into());
            };
            let inputs = pairs
                .into_iter()
                .map(|pair| match pair.as_array().map(Vec::as_slice) {
                    Some([Value::String(pin), Value::String(text)]) => {
                        Ok((pin.clone(), text.clone()))
                    }
                    _ => Err("'inputs' 는 [핀, 글] 쌍의 배열이어야 합니다".to_owned()),
                })
                .collect::<std::result::Result<Vec<_>, _>>()?;
            let workbench = match m.remove("workbench") {
                None => None,
                Some(Value::String(w)) => {
                    if !w.is_empty() && !matches!(serde_json::from_str::<Value>(&w), Ok(Value::Object(_))) {
                        return Err("'workbench' 가 JSON 객체가 아닙니다".into());
                    }
                    Some(w)
                }
                Some(_) => return Err("'workbench' 는 글이어야 합니다".into()),
            };
            Ok(EditOp::SetSelector {
                region: take_string(&mut m, "region")?,
                inputs,
                selection,
                workbench,
            })
        }
        "set_selector_evidence" => {
            let used = regions::used_from_json(&m.remove("used").ok_or("'used' 가 없습니다")?).map_err(|e| format!("'used' {e}"))?;
            Ok(EditOp::SetSelectorEvidence {
                region: take_string(&mut m, "region")?,
                used,
                reason: take_string(&mut m, "reason")?,
            })
        }
        "insert_region" => {
            let section = take_string(&mut m, "section")?;
            let after = take_after(&mut m)?;
            let raw = m.remove("region").ok_or("'region' 이 없습니다")?;
            let region = decode_region(raw, "journal.op.region", cx).map_err(|e| e.to_string())?;
            Ok(EditOp::InsertRegion {
                section,
                after,
                region,
            })
        }
        "set_page" => {
            let name = take_string(&mut m, "orientation")?;
            let orientation = Orientation::from_name(&name)
                .ok_or_else(|| format!("모르는 용지 방향 '{name}'"))?;
            Ok(EditOp::SetPage { orientation })
        }
        "set_styles" => Ok(EditOp::SetStyles { styles: take_string(&mut m, "styles")? }),
        "board_patch" => match m.remove("patch") {
            Some(patch @ Value::Object(_)) => Ok(EditOp::SetBoard { patch: patch.to_string() }),
            _ => Err("'patch' 객체가 없습니다".into()),
        },
        "set_result_format" => Ok(EditOp::SetResultFormat { region: take_string(&mut m, "region")?, format: take_string(&mut m, "format")? }),
        "set_units_system" | "set_calc_options" | "set_header_footer" => {
            let setting = name.strip_prefix("set_").and_then(DocSetting::from_name).ok_or("문서 설정 이름이 없습니다")?;
            Ok(EditOp::SetDocSetting { setting, value: take_string(&mut m, "value")? })
        }
        "set_layout" => {
            let canvas = match m.remove("canvas") {
                None | Some(Value::Null) => None,
                Some(Value::Object(o)) => {
                    let n = |k: &str| {
                        o.get(k)
                            .and_then(Value::as_f64)
                            .ok_or_else(|| format!("'canvas.{k}' 수가 없습니다"))
                    };
                    Some(Canvas {
                        x: n("x")?,
                        y: n("y")?,
                        w: n("w")?,
                        h: n("h")?,
                    })
                }
                Some(_) => return Err("'canvas' 는 객체나 null 이어야 합니다".into()),
            };
            Ok(EditOp::SetLayout {
                region: take_string(&mut m, "region")?,
                canvas,
            })
        }
        "set_hide_keywords" => {
            let Some(Value::Bool(on)) = m.remove("on") else {
                return Err("'on' 은 true/false 여야 합니다".into());
            };
            Ok(EditOp::SetHideKeywords {
                region: take_string(&mut m, "region")?,
                on,
            })
        }
        "set_metadata" => {
            let Some(Value::Array(raw)) = m.remove("tags") else {
                return Err("'tags' 배열이 없습니다".into());
            };
            let tags = raw
                .into_iter()
                .map(|t| match t {
                    Value::String(s) => Ok(s),
                    _ => Err("'tags' 는 글의 배열이어야 합니다".to_owned()),
                })
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(EditOp::SetMetadata {
                region: take_string(&mut m, "region")?,
                tags,
                memo: take_string(&mut m, "memo")?,
            })
        }
        "kind" => {
            regions::op_from_value(&mut m, cx).map(|(region, op)| EditOp::Kind { region, op })
        }
        "batch" => {
            let Some(Value::Array(raw)) = m.remove("ops") else {
                return Err("'ops' 배열이 없습니다".into());
            };
            let ops = raw
                .into_iter()
                .map(|v| match op_from_value(v, cx)? {
                    EditOp::Batch { .. } => Err("묶음 안에 묶음을 둘 수 없습니다".to_owned()),
                    op => Ok(op),
                })
                .collect::<std::result::Result<Vec<_>, _>>()?;
            Ok(EditOp::Batch { ops })
        }
        "delete_region" => Ok(EditOp::DeleteRegion {
            region: take_string(&mut m, "region")?,
        }),
        "move_region" => Ok(EditOp::MoveRegion {
            region: take_string(&mut m, "region")?,
            to_section: take_string(&mut m, "to_section")?,
            after: take_after(&mut m)?,
        }),
        other => Err(format!("모르는 op '{other}'")),
    }
}

fn remove(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
        _ => Ok(()),
    }
}

impl Journal {
    /// 저널을 새로 시작한다: 머리에 `base` 를 쓰고(원자 교체, 있던 저널 파일은 대체) 덧붙일 준비를 한다.
    /// 같은 경로에 이 프로세스가 연 저널이 아직 있으면 오류(`AlreadyExists`) — 앞 저널을 `clear` 하거나 놓은 뒤 부른다.
    pub fn start(path: impl AsRef<Path>, base: &Document) -> Result<Journal> {
        let path = path.as_ref();
        let slot = Slot::claim(path)?;
        let mut head = json!({"journal": JOURNAL_VERSION, "base": to_string(base)?}).to_string();
        head.push('\n');
        write_atomic(path, head.as_bytes())?;
        let mut file = fs::OpenOptions::new().write(true).open(path)?;
        let len = file.seek(SeekFrom::End(0))?;
        Ok(Journal {
            file,
            path: path.to_path_buf(),
            len,
            broken: false,
            slot,
        })
    }

    /// op 를 한 줄씩 덧붙이고 `sync_data` 한다. 실패하면 이번 호출이 쓴 부분은 되돌려 저널을 흐트리지 않는다.
    /// 묶어 부르는 주기는 호출자 몫(끌기 한 번은 op 하나 — 프레임마다 부르지 않는다).
    pub fn append(&mut self, ops: &[EditOp]) -> Result<()> {
        if self.broken {
            return Err(Error::Io(io::Error::other(
                "저널 끝을 되돌리지 못해 더 쓸 수 없습니다 — Journal::start 로 새로 시작하세요",
            )));
        }
        if ops.is_empty() {
            return Ok(());
        }
        let mut buf = String::new();
        for op in ops {
            buf.push_str(&op_to_value(op)?.to_string());
            buf.push('\n');
        }
        let written = self
            .file
            .write_all(buf.as_bytes())
            .and_then(|()| self.file.sync_data());
        if let Err(e) = written {
            self.broken = self
                .file
                .set_len(self.len)
                .and_then(|()| self.file.seek(SeekFrom::Start(self.len)))
                .is_err();
            return Err(e.into());
        }
        self.len += buf.len() as u64;
        Ok(())
    }

    /// 정상 저장·닫기: 저널 파일을 지운다.
    pub fn clear(self) -> Result<()> {
        let Journal {
            file, path, slot, ..
        } = self;
        drop(file);
        let removed = remove(&path);
        drop(slot); // 파일을 지운 뒤에 놓아, 그 사이 같은 경로로 시작한 저널을 지우지 않는다.
        removed
    }

    /// 열려 있지 않은 저널(복구를 거절한 경우 등)을 지운다. 없으면 그대로 성공. 이 프로세스가 연 저널이면 오류.
    pub fn discard(path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        let open = OPEN.lock().unwrap_or_else(PoisonError::into_inner);
        if open
            .as_ref()
            .is_some_and(|o| registry_key(path).is_ok_and(|k| o.contains(&k)))
        {
            return Err(in_use());
        }
        remove(path)
    }

    /// 저널이 있으면 바탕 문서에 op 를 차례로 적용해 돌려준다. 없으면 `None`.
    /// 끝 줄이 끊겼거나 가운데 줄이 깨졌으면 그 앞까지 복구하고 경고한다. 머리가 깨졌으면 오류.
    pub fn recover(path: impl AsRef<Path>) -> Result<Option<Recovered>> {
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        if bytes.is_empty() {
            return Err(Error::Empty);
        }
        let mut lines = bytes.split_inclusive(|b| *b == b'\n');
        let head = lines
            .next()
            .and_then(|l| l.strip_suffix(b"\n"))
            .ok_or_else(|| bad_head("머리 줄이 끊겼습니다"))?;
        let Value::Object(mut head) = serde_json::from_slice(head).map_err(Error::Json)? else {
            return Err(bad_head("객체가 아닙니다"));
        };
        if !head
            .remove("journal")
            .and_then(|v| v.as_u64())
            .is_some_and(|v| (1..=JOURNAL_VERSION).contains(&v))
        {
            return Err(bad_head("모르는 저널 판입니다"));
        }
        let Some(Value::String(base)) = head.remove("base") else {
            return Err(bad_head("'base' 문자열이 없습니다"));
        };
        let (mut doc, mut doc_warnings) = from_str(&base)?;

        let mut applied = 0;
        let mut warnings = Vec::new();
        for (i, line) in lines.enumerate() {
            let number = i + 2;
            let Some(body) = line.strip_suffix(b"\n") else {
                warnings.push(JournalWarning::TornTail);
                break;
            };
            let mut cx = Ctx {
                warnings: Vec::new(),
            };
            let value = serde_json::from_slice::<Value>(body);
            // 개발 중에만 쓴 `lmcalc` 카드(13·14판, R0768 에서 걷음)의 갱신: 이 앱에는 모르는 영역이라 그 줄만 건너뛰고 뒤 편집은 잇는다.
            if value.as_ref().is_ok_and(|v| v["op"] == "kind" && v["kind"] == "lmcalc") {
                continue;
            }
            let Ok(op) = value
                .map_err(|e| e.to_string())
                .and_then(|v| op_from_value(v, &mut cx))
            else {
                warnings.push(JournalWarning::CorruptLine { line: number });
                break;
            };
            if let Err(e) = op.replay(&mut doc) {
                warnings.push(JournalWarning::OpRejected {
                    line: number,
                    why: e.to_string(),
                });
                break;
            }
            doc_warnings.append(&mut cx.warnings);
            applied += 1;
        }
        Ok(Some(Recovered {
            doc,
            applied,
            warnings,
            doc_warnings,
            base,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regression_section_ops_and_inverses_replay_through_journal_codec()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        use pad_core::{Region, RegionBody, SectionKind, apply_op};
        let base = Document {
            sections: vec![Section {
                id: "s".into(),
                regions: vec![Region {
                    id: "r".into(),
                    body: RegionBody::Math {
                        source: "x := 1".into(),
                    },
                    ..Region::default()
                }],
                ..Section::default()
            }],
            ..Document::default()
        };
        let mut doc = base.clone();
        let mut replayed = base;
        let mut inverses = Vec::new();
        let ops = vec![
            EditOp::WrapSection {
                section: "s".into(),
                first: "r".into(),
                last: "r".into(),
                wrapper: Section {
                    id: "child".into(),
                    ..Section::default()
                },
            },
            EditOp::SetSectionKind {
                section: "child".into(),
                kind: SectionKind::HiddenIf("x > 0".into()),
            },
            EditOp::SetArea {
                section: "child".into(),
                area: Area {
                    collapsed: true,
                    ..Area::default()
                },
            },
            EditOp::UnwrapSection {
                section: "child".into(),
            },
            EditOp::PasteRegions {
                section: "s".into(),
                after: Some("r".into()),
                regions: doc.sections[0].regions.clone(),
            },
        ];
        for op in ops {
            let inverse = apply_op(&mut doc, op.clone())?;
            let mut cx = Ctx {
                warnings: Vec::new(),
            };
            op_from_value(op_to_value(&op)?, &mut cx)?.replay(&mut replayed)?;
            assert_eq!(doc, replayed);
            inverses.push(inverse);
        }
        for inverse in inverses.into_iter().rev() {
            inverse.clone().replay(&mut doc)?;
            let mut cx = Ctx {
                warnings: Vec::new(),
            };
            op_from_value(op_to_value(&inverse)?, &mut cx)?.replay(&mut replayed)?;
            assert_eq!(doc, replayed);
        }
        Ok(())
    }

    #[test]
    fn edge_section_journal_rejects_invalid_flags_and_snapshots() {
        let mut cx = Ctx {
            warnings: Vec::new(),
        };
        for value in [
            json!({"op":"set_area", "section":"s", "collapsed":1, "protected":false, "calc_off":false}),
            json!({"op":"replace_section", "section":"s", "replacement":"{}"}),
            json!({"op":"wrap_section", "section":"s", "first":"r", "last":"r", "wrapper":"bad"}),
        ] {
            assert!(op_from_value(value, &mut cx).is_err());
        }
    }

    // append 가 실패하고 되돌리기도 실패하면(읽기 전용 핸들로 바꿔 흉내) 이후 덧붙이기는 오류다.
    #[test]
    fn append_after_failed_rollback_is_refused()
    -> std::result::Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("pad-journal-broken-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        let path = dir.join("a.odpad.journal");
        let mut journal = Journal::start(&path, &Document::default())?;
        journal.file = fs::File::open(&path)?;
        let op = EditOp::DeleteRegion { region: "r".into() };
        assert!(journal.append(std::slice::from_ref(&op)).is_err());
        assert!(journal.broken);
        let again = journal
            .append(std::slice::from_ref(&op))
            .err()
            .map(|e| e.to_string())
            .unwrap_or_default();
        assert!(again.contains("새로 시작"), "{again}");
        drop(journal);
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
