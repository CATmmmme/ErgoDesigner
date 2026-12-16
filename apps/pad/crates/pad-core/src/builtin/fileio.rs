//! 파일 읽기·쓰기 함수(W7-6 P5-IO2): `readcsv(path)`·`readtext(path)`·`readjson(path)`·`readwav(path)`·`readimage(path)`·`writecsv(path, M)`·`writetext(path, s)` `[AI 제안]`(이름).
//! **파일을 열지 않는다** — 경로는 식의 글 상수여야 하고, 엔진이 그 목록을 내놓으면 호스트가 읽어 넣은 내용(`Environment::file`)으로 값을 만든다.
//! 쓰기는 쓸 것을 남기기만 한다(`Environment::file_write`) — 실제 쓰기는 호스트가 쓰기 승인을 확인한 뒤에 한다. 신뢰하지 않은 문서(`code_allowed` 가 false)는 읽기·쓰기 모두 `unsupported`.
//! 단위: 읽은 행렬은 무차원이고, 쓰는 행렬도 무차원이어야 한다(단위가 있으면 어떤 단위로 쓸지 몰라 거절). 읽는 csv 는 모든 칸이 수여야 하고 한 칸이라도 글이면 위치를 알리는 오류다.
//! 그림 읽기(`readimage`)는 디코더가 이 저장소에 없어 `unsupported`(새 코덱을 넣지 않는다).
use super::convert::{mat_value, real_mat, scalar_value};
use crate::{
    ArrayItems, Validity, Value,
    files::{FileKind, FileValue, LoadedFile},
    value::{Work, error},
};
use faer::Mat;
use indexmap::IndexMap;
use pad_units::Meta;
use std::sync::Arc;

pub(super) const NAMES: &[&str] = &["readcsv", "readtext", "readjson", "readwav", "readimage", "writecsv", "writetext"];

pub(super) const BLOCKED: &str = "신뢰하지 않은 문서의 파일 함수는 실행하지 않습니다";

fn path_arg(v: &Value) -> Result<&str, Value> {
    match v {
        Value::Str(s) => Ok(s),
        _ => Err(error("type_error", "파일 경로는 글이어야 합니다")),
    }
}

/// 호스트가 읽어 넣은 파일 내용. 안 읽어 줬으면(경로가 글 상수가 아니거나 아직 읽지 않음) 읽지 못함 오류.
pub(super) fn loaded_file(work: &Work<'_>, kind: FileKind, path: &str) -> Result<Arc<LoadedFile>, Value> {
    work.env().file(kind, path).ok_or_else(|| {
        error("file_unread", format!("'{path}' 를 읽지 못했습니다 — 파일 함수는 이 식 영역에 직접, 경로를 글 상수로 적어야 하고(사용자 함수·프로그램 안에서는 읽지 않습니다), 문서를 저장한 뒤 파일 읽기(새로고침)를 해야 합니다"))
    })
}

fn loaded(work: &Work<'_>, kind: FileKind, path: &str) -> Result<FileValue, Value> {
    loaded_file(work, kind, path)?.value.clone().map_err(|e| error("file_error", e))
}

fn matrix_value(work: &Work<'_>, rows: usize, cols: usize, data: &[f64]) -> Value {
    mat_value(work, &Mat::from_fn(rows, cols, |i, j| data[i * cols + j]), Meta::default())
}

/// JSON → 값: 수·글·참거짓은 그대로, 수만 든 배열은 열벡터, 그 밖의 배열은 배열 값, 객체는 레코드. `null`·빈 배열은 값이 아니라 오류.
fn json_value(work: &Work<'_>, j: &serde_json::Value) -> Result<Value, Value> {
    work.tick()?;
    use serde_json::Value as J;
    Ok(match j {
        J::Null => return Err(error("file_error", "JSON null 은 값으로 읽지 않습니다")),
        J::Bool(b) => Value::Bool(*b),
        J::Number(n) => match n.as_f64().filter(|x| x.is_finite()) {
            Some(x) => scalar_value(x, Meta::default()),
            None => return Err(error("file_error", "JSON 수를 유한한 실수로 읽을 수 없습니다")),
        },
        J::String(s) => Value::Str(s.as_str().into()),
        J::Array(items) if items.is_empty() => return Err(error("file_error", "JSON 빈 배열은 값으로 읽지 않습니다")),
        J::Array(items) => {
            let numbers: Option<Vec<f64>> = items.iter().map(|x| x.as_f64().filter(|v| v.is_finite())).collect();
            match numbers {
                Some(v) => matrix_value(work, v.len(), 1, &v),
                None => {
                    let values = items.iter().map(|x| json_value(work, x)).collect::<Result<Vec<_>, _>>()?;
                    Value::Array { rows: values.len(), cols: 1, items: ArrayItems::from(values) }
                }
            }
        }
        J::Object(map) => {
            let mut fields = IndexMap::new();
            for (k, v) in map {
                fields.insert(k.clone(), json_value(work, v)?);
            }
            Value::Record { fields, validity: Validity::Complete }
        }
    })
}

pub(super) fn call(work: &Work<'_>, name: &str, args: &[Value], _origin: &Value) -> Result<Value, Value> {
    if !work.env().code_allowed() {
        return Err(error("unsupported", BLOCKED));
    }
    work.check()?;
    match (name, args) {
        ("readimage", [_]) => Err(error("unsupported", "그림 파일 읽기는 아직 지원하지 않습니다(디코더 없음)")),
        ("readcsv", [p]) => match loaded(work, FileKind::Csv, path_arg(p)?)? {
            FileValue::Matrix { rows, cols, data } => Ok(matrix_value(work, rows, cols, &data)),
            _ => Err(error("file_error", "csv 해독 결과가 행렬이 아닙니다")),
        },
        ("readtext", [p]) => match loaded(work, FileKind::Text, path_arg(p)?)? {
            FileValue::Text(s) => Ok(Value::Str(s.into())),
            _ => Err(error("file_error", "텍스트 해독 결과가 글이 아닙니다")),
        },
        ("readjson", [p]) => match loaded(work, FileKind::Json, path_arg(p)?)? {
            FileValue::Json(j) => json_value(work, &j),
            _ => Err(error("file_error", "JSON 해독 결과가 JSON 이 아닙니다")),
        },
        ("readwav", [p]) => match loaded(work, FileKind::Wav, path_arg(p)?)? {
            FileValue::Wav { rate, channels, bits, rows, data } => {
                let mut fields = IndexMap::new();
                fields.insert("samples".to_owned(), matrix_value(work, rows, channels, &data));
                fields.insert("rate".to_owned(), scalar_value(f64::from(rate), Meta::default()));
                fields.insert("channels".to_owned(), scalar_value(channels as f64, Meta::default()));
                fields.insert("bits".to_owned(), scalar_value(f64::from(bits), Meta::default()));
                Ok(Value::Record { fields, validity: Validity::Complete })
            }
            _ => Err(error("file_error", "WAV 해독 결과가 소리가 아닙니다")),
        },
        ("writecsv", [p, m]) => {
            let path = path_arg(p)?;
            let (mat, meta) = real_mat(work, m)?;
            if meta != Meta::default() {
                return Err(error("unit_mismatch", "단위가 있는 행렬은 csv 로 쓰지 않습니다 — 단위로 나눈 수를 쓰세요"));
            }
            let (rows, cols) = (mat.nrows(), mat.ncols());
            let data = (0..rows).flat_map(|i| (0..cols).map(move |j| (i, j))).map(|(i, j)| mat[(i, j)]).collect();
            work.env().file_write(FileKind::Csv, path, FileValue::Matrix { rows, cols, data }).map_err(|e| error("write_approval", e))?;
            Ok(scalar_value(rows as f64, Meta::default()))
        }
        ("writetext", [p, s]) => {
            let (path, Value::Str(text)) = (path_arg(p)?, s) else { return Err(error("type_error", "writetext 의 둘째 인자는 글이어야 합니다")) };
            let bytes = text.len();
            work.env().file_write(FileKind::Text, path, FileValue::Text(text.to_string())).map_err(|e| error("write_approval", e))?;
            Ok(scalar_value(bytes as f64, Meta::default()))
        }
        _ => Err(super::arity(name)),
    }
}
