//! # pycompat — CPython 3.14 과 같은 숫자·글자 동작
//!
//! 파이썬 계산을 Rust 로 옮길 때 값이 어긋나기 쉬운 곳을 한 군데에 모은 크레이트다.
//! 외부 의존성이 없고 `wasm32-unknown-unknown` 에서도 빌드된다(팩 계산은 WASM 으로 간다).
//!
//! | 모듈 | 내용 | 파이썬 |
//! |---|---|---|
//! | [`floatfmt`] | 실수 글자 | `repr(x)`·`str(x)` |
//! | [`spec`] | 서식 지정자 | `format(x, spec)`·`f"{x:spec}"` — `g`·`.Ng`·`.Nf`·`,`·`_`·`e`·`%`·`d`·`s` 와 채움·정렬·부호·`z`·`#`·`0` |
//! | [`strrepr`] | 문자열 | `repr(s)`·`{s!r}` |
//! | [`round`] | 반올림 | `round(x)`·`round(x, n)`·엔진 `round_half_up`·`round_sig_half_up` |
//! | [`nfkc`] | 유니코드 정규화 | `unicodedata.normalize("NFKC", s)` |
//! | [`sum`] | 합 | `sum`(3.12+ 보정 합산)·`math.fsum` |
//! | [`intops`] | 나눗셈·변환 | `//`·`%`·`divmod`·`/`·`int(x)`·`int(s)`·`float(s)` |
//! | [`cmp`] | 동점 | `max`/`min` 첫 항·`sorted` 안정 정렬 |
//! | [`math`] | 오류 꼴 | `math.sqrt/exp/log/log10/sin/cos/tan/asin/acos`·`**`, `atan2`·`radians`·`degrees`·`isclose`·`hypot`(CPython `vector_norm` 이식)·`erf`(msun 이식) |
//! | [`num`] | 정수/실수 구분 | JSON `1` 과 `1.0`, 산술·비교 |
//! | [`numfmt`] | 엔진 서식 | `numfmt.fmt_num/fmt_grouped/fmt_dec/num_text` |
//! | [`json`] | JSON | `json.loads`·`json.dumps(ensure_ascii=False, allow_nan=False)` |
//! | [`decimal`] | 십진 수 | `Decimal(repr(x))` 의 곱·합(28 자리, 동점 짝수)·비교·`float()` |
//! | [`bigrat`] | 큰 정수 분수 | `Fraction` 곱·`float(분수)`·`int / int` |
//! | [`bigint`] | 부호 있는 큰 정수 | `int` 가 i64 를 넘는 자리의 `+ - * // **`·비교·`float(int)` |
//! | [`pydecimal`] | 유한한 `Decimal` | `Decimal(글자)`·`str`·`+ - *`(prec 1000, Inexact 막음)·비교·`float()`·`format()` |
//!
//! 오류는 [`PyError`] — 조용한 `inf`·`NaN` 대신 `Result` 다. 파이썬이 성공하지만 `i64`·`f64` 에 안 맞는 경우(큰 정수·복소수)는
//! [`PyErrorKind::Unsupported`] 로 드러난다.

pub mod bigint;
pub mod bigrat;
pub mod cmp;
pub mod decimal;
pub mod error;
mod exact;
pub mod floatfmt;
pub mod glibc_explog;
mod glibc_log_data;
pub mod glibc_pow;
mod glibc_pow_data;
pub mod intops;
pub mod json;
pub mod math;
pub mod nfkc;
#[rustfmt::skip]
mod nfkc_data;
pub mod num;
pub mod numfmt;
pub mod pydecimal;
pub mod round;
pub mod spec;
pub mod strrepr;
pub mod sum;
mod unitables;

pub use error::{PyError, PyErrorKind, PyResult};
pub use floatfmt::repr_float;
pub use num::Num;
pub use round::{quantize_half_up, round_half_up, round_ndigits, round_sig_half_up, round_to_int};
pub use spec::{format_float, format_int, format_str};
pub use strrepr::repr_str;
pub use sum::{fsum, sum_f64};
