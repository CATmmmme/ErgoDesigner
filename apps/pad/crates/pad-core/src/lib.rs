//! 패드 값 모델·평가기(design-plan §1.3·§3).
//!
//! 환경과 단위 표를 빌려 식/문장 하나를 평가한다. 정의 결과의 저장과 문서 순서는 호출자 몫이다.
//! 수치는 SI로 보관하고 표시 수치는 [`Evaluation::display`]에만 둔다.
//! 평가 자체는 작업 스택을 사용한다. 호출자는 계획서 §3.5의 64 MiB 평가 스레드를 사용한다.
//!
//! P1 내장 함수와 지연 평가 `if`의 계약·출처는 grammar.md §7.1에 둔다.
//! 사용자 단위는 `resolve_unit` 결과를 호출자가 UnitTable에 등록한다.
#![forbid(unsafe_code)]
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod builtin;
mod builtin_p1;
pub mod board;
pub mod convert;
pub mod document;
mod edit;
mod engine;
mod eval;
pub mod files;
pub mod graph;
mod matrix;
pub mod nodeflow;
mod ops;
mod pycall;
mod recompute;
pub mod regions;
pub mod resolve;
mod selector;
pub mod selector_extras;
pub mod settings;
mod steps;
mod symbolic;
mod unit_expr;
mod value;

/// 이름이 패드 내장 함수인가(`.mcdx` 가져오기가 정의 없는 호출을 가릴 때 쓴다).
pub fn is_builtin_function(name: &str) -> bool {
    builtin::known(name)
}

pub use document::{
    Area, Canvas, DocMeta, Document, Orientation, Region, RegionBody, Section, SectionKind, SelectorPins, SelectorSpec, UsedRow,
};
pub use board::{MAX_BOARD_BYTES, MAX_PATCH_BYTES};
pub use edit::{ANY_ASSET, EditError, EditOp, MAX_BATCH_OPS, MAX_JSON_DEPTH, MAX_STYLES_BYTES, apply_op};
pub use regions::{KindOp, RawSpec, SetSpec};
pub use settings::{CalcOptions, DocSetting};
pub use engine::Engine;
pub use eval::{Environment, Evaluation, MAX_CALL_DEPTH, evaluate, evaluate_expr};
pub use graph::{DependencyGraph, build_graph};
pub use recompute::{DocEnv, DocResults, evaluate_document};
pub use resolve::{
    Definition, DocDiagnostic, NameReferences, ResolvedDocument, ResolvedName, ResolvedRegion,
    KindJob, Scope, SectionPath, include_line_id, resolve_document, resolve_document_with,
};
pub use selector::{CachedSelector, FacetJob, MissingTool, RETIRED_NOTE, SelectorEngine, SelectorJob, ToolInfo, current_pins, missing_tool, missing_tool_text, retired_tool};
pub use steps::number_text;
pub use pycall::{UserCall, UserCallFailure, UserFuncEngine};
pub use symbolic::{NO_ENGINE, SymbolicEngine, SymbolicReply};
pub use unit_expr::resolve_unit;
pub use value::{
    ArrayItems, DisplayValue, Function, MAX_ELEMENTS, MAX_STRING_BYTES, Range, SharedString,
    UserFunction, Validity, Value,
};
