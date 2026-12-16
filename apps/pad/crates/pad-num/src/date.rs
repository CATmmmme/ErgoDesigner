//! 날짜 함수 (W2-9): 일련번호 ↔ 연월일, 요일, 날짜 차, 월 더하기.
//!
//! Mathcad 도움말에 없음 `[사용자 2026-11-09]`(note-0374: 도움말에 없으면 현재 안 유지): Mathcad Prime 도움말에서 날짜 일련번호·요일 함수를 찾지 못했고
//! 시간 함수는 `time` 뿐이다(https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/timing_execution.html, 조회 2026-11-09).
//! 그래서 일련번호는 Excel 체계, 요일은 ISO 8601 을 그대로 쓴다.
//!
//! 달력은 역산 그레고리력(proleptic Gregorian). 일련번호 기준일: 일련번호 0 = 1899-12-30
//! (Excel 1900 체계와 1900-03-01 이후 같다: 1900-03-01 = 61, 2000-01-01 = 36526; Excel 의 가짜 1900-02-29 는 두지 않는다).
//! 연월일 ↔ 일수 변환은 Howard Hinnant 의 `days_from_civil`/`civil_from_days`
//! (https://howardhinnant.github.io/date_algorithms.html, 공개 도메인) 방식.

use crate::{NumError, Result};

/// 일련번호 0 이 가리키는 날의 유닉스 기준 일수(1970-01-01 = 0): 1899-12-30 = -25569.
const SERIAL_ZERO_FROM_UNIX: i64 = -25569;
/// 지원 연도 범위 — i64 일수·i32 연도 어디서도 넘치지 않게.
const YEAR_RANGE: std::ops::RangeInclusive<i64> = -100_000..=100_000;

/// 연·월·일.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ymd {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// 그 달의 날수. month 가 1..=12 가 아니면 `Domain`.
pub fn days_in_month(year: i32, month: u32) -> Result<u32> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Ok(31),
        4 | 6 | 9 | 11 => Ok(30),
        2 => Ok(if is_leap_year(year) { 29 } else { 28 }),
        _ => Err(NumError::Domain(format!("월은 1..=12: {month}"))),
    }
}

/// 연월일 → 일련번호. 없는 날(2월 30일 등)·범위 밖 연도는 `Domain`.
pub fn to_serial(d: Ymd) -> Result<i64> {
    if !YEAR_RANGE.contains(&(d.year as i64)) {
        return Err(NumError::Domain(format!("연도 범위 밖: {}", d.year)));
    }
    if d.day < 1 || d.day > days_in_month(d.year, d.month)? {
        return Err(NumError::Domain(format!("없는 날짜: {}-{}-{}", d.year, d.month, d.day)));
    }
    // Hinnant days_from_civil: 3월 시작 해로 옮겨 윤일을 해 끝에 둔다.
    let y = d.year as i64 - (d.month <= 2) as i64;
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (d.month as i64 + 9) % 12; // 3월 = 0
    let doy = (153 * mp + 2) / 5 + d.day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Ok(era * 146_097 + doe - 719_468 - SERIAL_ZERO_FROM_UNIX)
}

/// 일련번호 → 연월일 (정수 일수; 소수부는 호출자가 버린다).
pub fn from_serial(serial: i64) -> Result<Ymd> {
    // 연도 범위 안의 일수만 받는다(±100000 년 ≈ ±3.65e7 일).
    if serial.unsigned_abs() > 36_600_000 {
        return Err(NumError::Domain(format!("일련번호 범위 밖: {serial}")));
    }
    let z = serial + SERIAL_ZERO_FROM_UNIX + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = (yoe + era * 400 + (month <= 2) as i64) as i32;
    Ok(Ymd { year, month, day })
}

/// 요일, ISO 8601: 월요일 = 1 … 일요일 = 7 (Mathcad 도움말에 없어 유지, Excel 기본(일 = 1)과 다름 — 함수 층에서 return_type 으로 변환).
pub fn weekday(serial: i64) -> Result<u32> {
    from_serial(serial)?; // 범위 검사
    // 일련번호 0(1899-12-30)은 토요일 = 6
    Ok(((serial + 5).rem_euclid(7) + 1) as u32)
}

/// 두 날짜의 차(일수) = to - from. 부호 있음.
pub fn days_between(from: Ymd, to: Ymd) -> Result<i64> {
    Ok(to_serial(to)? - to_serial(from)?)
}

/// `months` 개월 뒤(음수는 앞). 도착 달에 그 날이 없으면 그 달 말일로 맞춘다(Excel EDATE 동작).
pub fn add_months(d: Ymd, months: i64) -> Result<Ymd> {
    to_serial(d)?; // 입력 검증
    let total = d.year as i64 * 12 + (d.month as i64 - 1) + months;
    let (year, month) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    if !YEAR_RANGE.contains(&year) {
        return Err(NumError::Domain(format!("연도 범위 밖: {year}")));
    }
    let year = year as i32;
    Ok(Ymd { year, month, day: d.day.min(days_in_month(year, month)?) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ymd(year: i32, month: u32, day: u32) -> Ymd {
        Ymd { year, month, day }
    }

    #[test]
    fn serial_known_values() {
        // Excel 공개 도움말(DATE/DATEVALUE): 2008-07-08 = 39637, 2000-01-01 = 36526, 1900-03-01 = 61, 1970-01-01 = 25569
        assert_eq!(to_serial(ymd(2008, 7, 8)).unwrap(), 39637);
        assert_eq!(to_serial(ymd(2000, 1, 1)).unwrap(), 36526);
        assert_eq!(to_serial(ymd(1900, 3, 1)).unwrap(), 61);
        assert_eq!(to_serial(ymd(1970, 1, 1)).unwrap(), 25569);
        assert_eq!(from_serial(39637).unwrap(), ymd(2008, 7, 8));
        assert_eq!(from_serial(0).unwrap(), ymd(1899, 12, 30));
        assert_eq!(from_serial(-1).unwrap(), ymd(1899, 12, 29));
        assert_eq!(from_serial(to_serial(ymd(2024, 2, 29)).unwrap()).unwrap(), ymd(2024, 2, 29));
    }

    #[test]
    fn round_trip_wide_range() {
        for s in (-1_000_000..1_000_000).step_by(997) {
            assert_eq!(to_serial(from_serial(s).unwrap()).unwrap(), s);
        }
        // 윤년 규칙: 1900 평년, 2000 윤년
        assert_eq!(to_serial(ymd(1900, 3, 1)).unwrap() - to_serial(ymd(1900, 2, 28)).unwrap(), 1);
        assert_eq!(to_serial(ymd(2000, 3, 1)).unwrap() - to_serial(ymd(2000, 2, 28)).unwrap(), 2);
    }

    #[test]
    fn weekdays_and_differences() {
        // 2000-01-01 토(6), 2024-02-29 목(4), 1970-01-01 목(4), 2008-07-08 화(2)
        assert_eq!(weekday(to_serial(ymd(2000, 1, 1)).unwrap()).unwrap(), 6);
        assert_eq!(weekday(to_serial(ymd(2024, 2, 29)).unwrap()).unwrap(), 4);
        assert_eq!(weekday(to_serial(ymd(1970, 1, 1)).unwrap()).unwrap(), 4);
        assert_eq!(weekday(to_serial(ymd(2008, 7, 8)).unwrap()).unwrap(), 2);
        assert_eq!(weekday(7).unwrap(), 6); // 일련번호 7 = 1900-01-06 토
        assert_eq!(days_between(ymd(2000, 1, 1), ymd(2000, 12, 31)).unwrap(), 365);
        assert_eq!(days_between(ymd(2001, 1, 1), ymd(2000, 1, 1)).unwrap(), -366);
        assert_eq!(add_months(ymd(2024, 1, 31), 1).unwrap(), ymd(2024, 2, 29));
        assert_eq!(add_months(ymd(2023, 3, 31), -1).unwrap(), ymd(2023, 2, 28));
        assert_eq!(add_months(ymd(2023, 11, 15), 3).unwrap(), ymd(2024, 2, 15));
    }

    #[test]
    fn edges() {
        assert!(to_serial(ymd(2023, 2, 29)).is_err());
        assert!(to_serial(ymd(2024, 4, 31)).is_err());
        assert!(to_serial(ymd(2024, 0, 1)).is_err());
        assert!(to_serial(ymd(2024, 13, 1)).is_err());
        assert!(to_serial(ymd(2024, 1, 0)).is_err());
        assert!(to_serial(ymd(i32::MAX, 1, 1)).is_err());
        assert!(from_serial(i64::MAX).is_err());
        assert!(from_serial(i64::MIN).is_err());
        assert!(weekday(i64::MAX).is_err());
        assert!(add_months(ymd(2024, 1, 1), i64::MAX / 2).is_err());
        assert!(days_in_month(2024, 13).is_err());
    }
}
