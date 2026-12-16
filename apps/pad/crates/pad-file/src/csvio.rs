//! csv·txt·json·wav 읽기/쓰기(W7-6 P5-IO2, 순수 함수 — 파일을 열지 않는다. 경로 검사·열기·쓰기는 pad-app 이 한다).
//! - csv 구문(RFC 4180 + 관례): 쉼표·탭·세미콜론 구분(빈 줄을 건너뛴 첫 내용 줄에서 가장 많은 것, 같으면 쉼표 > 탭 > 세미콜론 `[AI 제안]`), 따옴표 칸·따옴표 안 줄바꿈·`""` 따옴표·CRLF/LF/CR·UTF-8 BOM·빈 줄 건너뜀.
//!   닫는 따옴표 뒤에는 구분 글자·줄끝·파일 끝만 온다(다른 글자는 행·열을 알리는 오류).
//!   글자 코드는 UTF-8 만(CP949·UTF-16 은 오류로 알린다 — 인코딩 해독 의존성을 더하지 않았다).
//! - 표로 열기: `table_of` 는 xlsx 갈래(W7-5)의 `xlsx::to_table` 을 그대로 쓴다 — 1행 이름, 2행이 비지 않은 칸이 모두 글(수·참거짓 아님)이면 단위 줄, 수 판정은 `xlsx::plain_number`.
//! - 행렬로 읽기: 모든 칸이 유한한 수여야 한다(빈 칸·글은 위치를 알리는 오류, 자르거나 0 으로 채우지 않는다).
//! - 쓰기: 필요한 칸만 따옴표(구분 글자·따옴표·줄바꿈·앞뒤 공백), 줄끝 CRLF `[AI 제안]`. 칸 글이 `=`·`+`·`-`·`@` 로 시작해도 그대로 쓴다(자료 보존 — Excel 이 열 때 수식으로 읽을 수 있다, 설계도 한계). 표 내보내기(`export::table_csv_shown`)의 식 칸 글 결과는 `"…"` 글 상수라 이 길로 나가지 않는다.
//! - wav: RIFF PCM 16비트만 `[AI 제안]`(채널 1~8, 표본률 1~384000), RIFF 선언 크기는 파일 안이어야 하고 청크는 그 안에서만 걸으며(뒤 바이트 무시), data 길이는 프레임 크기의 배수여야 한다. 표본 수 상한을 넘으면 자르지 않고 오류.
//!
//! 크기 상한(모두 `[AI 제안]`): 파일 32 MiB(`pad_core::files::MAX_FILE_BYTES`), csv 칸 4,000,000, wav 표본 4,000,000, 표는 `table::MAX_ROWS`·`MAX_COLUMNS`.
use crate::xlsx::{self, Cell, Sheet};
use pad_core::{
    files::{FileValue, MAX_FILE_BYTES},
    regions::table,
};

/// 읽는 csv 칸 수 상한.
pub const MAX_CELLS: usize = 4_000_000;
/// wav 표본(프레임 × 채널) 수 상한.
pub const MAX_WAV_SAMPLES: usize = 4_000_000;

fn text_of(bytes: &[u8]) -> Result<&str, String> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(format!("파일이 너무 큽니다({}바이트까지)", MAX_FILE_BYTES));
    }
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return Err("UTF-16 파일은 읽지 않습니다 — UTF-8 로 저장하세요".into());
    }
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    std::str::from_utf8(body).map_err(|_| "UTF-8 글이 아닙니다(CP949 등은 읽지 않습니다) — UTF-8 로 저장하세요".to_owned())
}

/// 글 파일(txt) 내용. BOM 은 떼고 줄바꿈은 그대로 둔다.
pub fn parse_text(bytes: &[u8]) -> Result<FileValue, String> {
    text_of(bytes).map(|s| FileValue::Text(s.to_owned()))
}

/// JSON 파일 내용(`serde_json` 그대로, 중첩 깊이는 serde_json 의 128 상한).
pub fn parse_json(bytes: &[u8]) -> Result<FileValue, String> {
    serde_json::from_str(text_of(bytes)?).map(FileValue::Json).map_err(|e| format!("JSON 을 읽지 못했습니다: {e}"))
}

/// 첫 내용 줄(파서가 건너뛰는 빈 줄을 건너뛴 첫 레코드, 따옴표 밖 줄바꿈까지)에서 구분 글자를 고른다.
fn delimiter(text: &str) -> char {
    let mut counts = [(',', 0_usize), ('\t', 0), (';', 0)];
    let (mut quoted, mut seen) = (false, false);
    for c in text.chars() {
        match c {
            '\r' | '\n' if !quoted => {
                if seen {
                    break;
                }
            }
            _ => {
                seen = true;
                match c {
                    '"' => quoted = !quoted,
                    _ if !quoted => counts.iter_mut().filter(|(d, _)| *d == c).for_each(|(_, n)| *n += 1),
                    _ => {}
                }
            }
        }
    }
    counts.iter().fold((',', 0), |best, &(d, n)| if n > best.1 { (d, n) } else { best }).0
}

/// csv 글 → 칸 글의 행 목록(행마다 칸 수가 다를 수 있다). 빈 줄은 건너뛴다.
pub fn parse(bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    let text = text_of(bytes)?;
    let delim = delimiter(text);
    let (mut rows, mut row, mut field) = (Vec::new(), Vec::new(), String::new());
    let (mut quoted, mut was_quoted, mut cells) = (false, false, 0_usize);
    let mut chars = text.chars().peekable();
    let too_many = || format!("csv 칸이 {MAX_CELLS}개를 넘습니다");
    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => quoted = false,
                _ => field.push(c),
            }
            continue;
        }
        let end_field = c == delim || c == '\r' || c == '\n';
        match c {
            '"' if field.is_empty() && !was_quoted => (quoted, was_quoted) = (true, true),
            _ if !end_field && was_quoted => return Err(format!("{}행 {}열: 닫는 따옴표 뒤에는 구분 글자나 줄끝만 올 수 있습니다", rows.len() + 1, row.len() + 1)),
            _ if !end_field => field.push(c),
            _ => {
                cells += 1;
                if cells > MAX_CELLS {
                    return Err(too_many());
                }
                row.push(std::mem::take(&mut field));
                if c != delim {
                    if c == '\r' && chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    if !(row.len() == 1 && row[0].is_empty() && !was_quoted) {
                        rows.push(std::mem::take(&mut row));
                    }
                    row.clear();
                }
                was_quoted = false;
            }
        }
    }
    if quoted {
        return Err("따옴표가 닫히지 않았습니다".into());
    }
    if !field.is_empty() || !row.is_empty() || was_quoted {
        if cells + 1 > MAX_CELLS {
            return Err(too_many());
        }
        row.push(field);
        rows.push(row);
    }
    Ok(rows)
}

/// 칸 글의 행 목록 → 행렬(모든 행 같은 칸 수, 모든 칸이 유한한 수). 위치는 1 부터.
pub fn matrix_of(grid: &[Vec<String>]) -> Result<FileValue, String> {
    let cols = grid.first().map_or(0, Vec::len);
    if grid.is_empty() || cols == 0 {
        return Err("csv 에 자료가 없습니다".into());
    }
    let mut data = Vec::with_capacity(grid.len() * cols);
    for (r, row) in grid.iter().enumerate() {
        if row.len() != cols {
            return Err(format!("{}행의 칸 수({})가 첫 행({cols})과 다릅니다", r + 1, row.len()));
        }
        for (c, cell) in row.iter().enumerate() {
            match cell.trim().parse::<f64>() {
                Ok(v) if v.is_finite() => data.push(v),
                _ => return Err(format!("{}행 {}열 '{}' 은 수가 아닙니다", r + 1, c + 1, cell.chars().take(24).collect::<String>())),
            }
        }
    }
    Ok(FileValue::Matrix { rows: grid.len(), cols, data })
}

/// csv 바이트 → 숫자 행렬(`readcsv`).
pub fn parse_matrix(bytes: &[u8]) -> Result<FileValue, String> {
    matrix_of(&parse(bytes)?)
}

/// csv 바이트 → 표 본문(csv 를 표로 열기). 규칙은 `xlsx::to_table` 하나다.
pub fn table_of(bytes: &[u8]) -> Result<table::Spec, String> {
    let grid = parse(bytes)?;
    let mut cells = Vec::new();
    for (r, row) in grid.iter().enumerate() {
        for (c, text) in row.iter().enumerate().filter(|(_, t)| !t.is_empty()) {
            let value = xlsx::plain_number(text).map_or_else(|| xlsx::Value::Text(text.clone()), xlsx::Value::Number);
            cells.push(Cell { row: r as u32, col: c as u32, value, formula: None, uncertain: false });
        }
    }
    xlsx::to_table(&Sheet { name: String::new(), cells })
}

/// 따옴표가 필요한 칸인가: 구분 글자·따옴표·줄바꿈·앞뒤 공백, 또는 칸이 한 개뿐인 행의 빈 글(빈 줄과 구별).
fn needs_quotes(s: &str) -> bool {
    s.chars().any(|c| matches!(c, ',' | ';' | '\t' | '"' | '\r' | '\n')) || s.starts_with(char::is_whitespace) || s.ends_with(char::is_whitespace)
}

/// 칸 글의 행 목록 → csv 바이트(쉼표 구분, CRLF).
pub fn write_rows(rows: &[Vec<String>]) -> Vec<u8> {
    let mut out = String::new();
    for row in rows {
        for (i, cell) in row.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            if needs_quotes(cell) || (row.len() == 1 && cell.is_empty()) {
                out.push('"');
                out.push_str(&cell.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(cell);
            }
        }
        out.push_str("\r\n");
    }
    out.into_bytes()
}

/// 행렬(행 우선 실수) → csv 바이트. 수는 되읽어 같은 f64 가 되는 가장 짧은 글이다.
pub fn write_matrix(rows: usize, cols: usize, data: &[f64]) -> Result<Vec<u8>, String> {
    if rows.checked_mul(cols) != Some(data.len()) || cols == 0 {
        return Err("행렬 모양이 맞지 않습니다".into());
    }
    Ok(write_rows(&data.chunks(cols).map(|row| row.iter().map(f64::to_string).collect()).collect::<Vec<_>>()))
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at.checked_add(4)?)?.try_into().ok().map(u32::from_le_bytes)
}

fn le16(b: &[u8], at: usize) -> Option<u16> {
    b.get(at..at.checked_add(2)?)?.try_into().ok().map(u16::from_le_bytes)
}

/// RIFF WAVE PCM 16비트 → 표본(`rows × channels`, 32768 로 나눈 값). 청크를 훑어 `fmt `·`data` 를 찾고 모든 길이를 파일 안에서 검사한다.
pub fn parse_wav(bytes: &[u8]) -> Result<FileValue, String> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(format!("파일이 너무 큽니다({}바이트까지)", MAX_FILE_BYTES));
    }
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("RIFF/WAVE 파일이 아닙니다".into());
    }
    // RIFF 선언 크기를 믿되 실제 파일 안이어야 하고, 청크는 그 경계 안에서만 걷는다(뒤의 바이트는 무시).
    let limit = le32(bytes, 4).and_then(|s| 8_usize.checked_add(s as usize)).filter(|&l| l <= bytes.len()).ok_or("RIFF 선언 크기가 파일 길이를 넘습니다(잘린 파일)")?;
    let (mut at, mut fmt) = (12_usize, None);
    while at + 8 <= limit {
        let (id, size) = (&bytes[at..at + 4], le32(bytes, at + 4).unwrap_or(0));
        let body = at + 8;
        let end = body.checked_add(size as usize).filter(|&e| e <= limit).ok_or("청크 길이가 RIFF 경계를 넘습니다(잘린 파일)")?;
        match id {
            b"fmt " => {
                if size < 16 {
                    return Err("fmt 청크가 너무 짧습니다".into());
                }
                let field = |o: usize| le16(bytes, body + o);
                let (tag, channels, rate, align, bits) = (field(0), field(2), le32(bytes, body + 4), field(12), field(14));
                let (Some(tag), Some(channels), Some(rate), Some(align), Some(bits)) = (tag, channels, rate, align, bits) else {
                    return Err("fmt 청크가 너무 짧습니다".into());
                };
                if tag != 1 || bits != 16 {
                    return Err(format!("PCM 16비트만 읽습니다(형식 {tag}, {bits}비트)"));
                }
                if !(1..=8).contains(&channels) || !(1..=384_000).contains(&rate) || usize::from(align) != usize::from(channels) * 2 {
                    return Err(format!("채널 {channels}·표본률 {rate} 를 읽을 수 없습니다(채널 1~8, 표본률 1~384000)"));
                }
                fmt = Some((channels as usize, rate));
            }
            b"data" => {
                let (channels, rate) = fmt.ok_or("fmt 청크가 data 보다 앞에 없습니다")?;
                if (end - body) % (channels * 2) != 0 {
                    return Err("data 길이가 프레임 크기의 배수가 아닙니다(불완전한 프레임)".into());
                }
                let samples = (end - body) / 2;
                if samples == 0 {
                    return Err("표본이 없습니다".into());
                }
                if samples > MAX_WAV_SAMPLES {
                    return Err(format!("표본이 {MAX_WAV_SAMPLES}개를 넘습니다"));
                }
                let data = bytes[body..body + samples * 2].as_chunks::<2>().0.iter().map(|b| f64::from(i16::from_le_bytes(*b)) / 32768.0).collect();
                return Ok(FileValue::Wav { rate, channels, bits: 16, rows: samples / channels, data });
            }
            _ => {}
        }
        at = end + (size as usize & 1);
    }
    Err("data 청크가 없습니다".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn grid(text: &str) -> Result<Vec<Vec<String>>, String> {
        parse(text.as_bytes())
    }

    fn wav(channels: u16, rate: u32, samples: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut out = b"RIFF".to_vec();
        out.extend((36 + data.len() as u32).to_le_bytes());
        out.extend(b"WAVEfmt ");
        out.extend(16_u32.to_le_bytes());
        out.extend([1, 0]);
        out.extend(channels.to_le_bytes());
        out.extend(rate.to_le_bytes());
        out.extend((rate * u32::from(channels) * 2).to_le_bytes());
        out.extend((channels * 2).to_le_bytes());
        out.extend(16_u16.to_le_bytes());
        out.extend(b"data");
        out.extend((data.len() as u32).to_le_bytes());
        out.extend(data);
        out
    }

    /// RFC 4180 의 따옴표·따옴표 안 쉼표·`""`·따옴표 안 줄바꿈.
    #[test]
    fn golden_rfc4180_quotes_and_embedded_newline() -> TestResult {
        let rows = grid("a,\"b,c\",\"say \"\"hi\"\"\"\r\n\"line1\nline2\",,z\r\n")?;
        assert_eq!(rows, vec![vec!["a", "b,c", "say \"hi\""], vec!["line1\nline2", "", "z"]]);
        Ok(())
    }

    #[test]
    fn regression_delimiters_bom_and_blank_lines() -> TestResult {
        assert_eq!(grid("1\t2\n3\t4")?, vec![vec!["1", "2"], vec!["3", "4"]]);
        assert_eq!(grid("1;2\r\n\r\n3;4\r\n")?, vec![vec!["1", "2"], vec!["3", "4"]]);
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend(b"x,y\n1,2");
        assert_eq!(parse(&bom)?, vec![vec!["x", "y"], vec!["1", "2"]]);
        assert_eq!(grid("a,b\rc,d")?.len(), 2, "CR 만 있는 줄끝");
        assert_eq!(grid("\"\"\n")?, vec![vec![""]], "따옴표 빈 칸은 빈 줄이 아니다");
        assert_eq!(grid("")?, Vec::<Vec<String>>::new());
        Ok(())
    }

    #[test]
    fn edge_bad_input_is_an_error_not_a_guess() {
        assert!(grid("a,\"b").is_err_and(|e| e.contains("따옴표")));
        assert!(parse(&[0xFF, 0xFE, b'a', 0]).is_err_and(|e| e.contains("UTF-16")));
        assert!(parse(&[0xB0, 0xA1]).is_err_and(|e| e.contains("UTF-8")));
        assert!(parse_json(b"{\"a\":").is_err());
        assert!(parse_matrix(b"1,2\n3").is_err_and(|e| e.contains("2행")));
        assert!(parse_matrix(b"1,2\n3,x").is_err_and(|e| e.contains("2행 2열")));
        assert!(parse_matrix(b"1,\n").is_err_and(|e| e.contains("1행 2열")));
        assert!(parse_matrix(b"1,inf\n").is_err());
        assert!(parse_matrix(b"").is_err());
        assert!(parse(&vec![b'1'; MAX_FILE_BYTES + 1]).is_err_and(|e| e.contains("너무 큽니다")));
    }

    fn ones(n: usize, tail: &str) -> Vec<u8> {
        let mut s = vec!["1"; n].join(",");
        s.push_str(tail);
        s.into_bytes()
    }

    #[test]
    fn edge_w7_cell_limit_applies_to_the_last_cell_in_every_line_ending_form() {
        for tail in ["", "\n", "\r\n", "\r"] {
            assert!(parse(&ones(MAX_CELLS, tail)).is_ok(), "상한 칸은 통과 {tail:?}");
            assert!(parse(&ones(MAX_CELLS + 1, tail)).is_err_and(|e| e.contains("넘습니다")), "상한+1 {tail:?}");
        }
        let mut quoted = ones(MAX_CELLS, "");
        quoted.extend(b",\"1\"");
        assert!(parse(&quoted).is_err_and(|e| e.contains("넘습니다")), "따옴표 마지막 칸");
    }

    #[test]
    fn regression_w7_garbage_after_a_closing_quote_is_an_error() {
        for bad in ["\"1\"9,2", "\"1\" ,2", "\"1\"x\n", "2,\"1\"9"] {
            assert!(parse(bad.as_bytes()).is_err_and(|e| e.contains("따옴표")), "{bad:?}");
        }
        assert!(parse(b"\"1\"9,2").is_err_and(|e| e.contains("1행 1열")), "행·열을 알린다");
        assert_eq!(grid("\"1\"\"9\",2").ok(), Some(vec![vec!["1\"9".to_owned(), "2".to_owned()]]), "이스케이프는 통과");
        assert_eq!(grid("\"1\",2\r\n\"3\"\r\n\"4\"").ok(), Some(vec![vec!["1".to_owned(), "2".to_owned()], vec!["3".to_owned()], vec!["4".to_owned()]]));
        assert_eq!(grid("1\"2,3").ok(), Some(vec![vec!["1\"2".to_owned(), "3".to_owned()]]), "따옴표로 시작하지 않은 칸의 따옴표는 글자 그대로");
    }

    #[test]
    fn regression_w7_delimiter_comes_from_the_first_content_line() -> TestResult {
        assert_eq!(grid("\n1;2\n3;4")?, vec![vec!["1", "2"], vec!["3", "4"]]);
        assert_eq!(grid("\r\n\r\n\n1\t2\n3\t4\n")?, vec![vec!["1", "2"], vec!["3", "4"]], "CRLF·여러 빈 줄");
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend(b"\r\n\n1\t2\n3\t4");
        assert_eq!(parse(&bom)?, vec![vec!["1", "2"], vec!["3", "4"]], "BOM 뒤 빈 줄");
        assert_eq!(grid("\n\n1,2;3\n")?, vec![vec!["1", "2;3"]], "그래도 쉼표가 이긴다");
        Ok(())
    }

    #[test]
    fn golden_matrix_and_write_roundtrip() -> TestResult {
        let FileValue::Matrix { rows, cols, data } = parse_matrix(b" 1.5 ,-2e3\n0.1,7\n")? else { return Err("행렬 아님".into()) };
        assert_eq!((rows, cols, data.as_slice()), (2, 2, [1.5, -2000.0, 0.1, 7.0].as_slice()));
        assert_eq!(String::from_utf8(write_matrix(2, 2, &data)?)?, "1.5,-2000\r\n0.1,7\r\n");
        assert_eq!(parse_matrix(&write_matrix(2, 2, &data)?)?, FileValue::Matrix { rows, cols, data });
        Ok(())
    }

    #[test]
    fn regression_write_quotes_only_needed_cells() -> TestResult {
        let rows = vec![vec!["a".into(), "b,c".into(), "q\"q".into(), " pad".into(), "=SUM(A1)".into()], vec![String::new()]];
        let bytes = write_rows(&rows);
        assert_eq!(String::from_utf8(bytes.clone())?, "a,\"b,c\",\"q\"\"q\",\" pad\",=SUM(A1)\r\n\"\"\r\n");
        assert_eq!(parse(&bytes)?, rows, "되읽으면 같다(= 로 시작하는 글도 그대로 보존)");
        Ok(())
    }

    /// xlsx 와 같은 규칙: 1행 이름, 2행이 모두 글이면 단위 줄, 아니면 2행부터 자료.
    #[test]
    fn golden_table_of_follows_xlsx_unit_row_rule() -> TestResult {
        let with_units = table_of("길이,힘\nmm,N\n1,2\n3,4\n".as_bytes())?;
        assert_eq!(with_units.columns.iter().map(|c| (c.name.as_str(), c.unit.as_deref())).collect::<Vec<_>>(), [("길이", Some("mm")), ("힘", Some("N"))]);
        assert_eq!(with_units.cells, vec![vec!["1", "2"], vec!["3", "4"]]);
        let plain = table_of(b"a,b\n1,2\n")?;
        assert!(plain.columns.iter().all(|c| c.unit.is_none()));
        assert_eq!(plain.cells, vec![vec!["1", "2"]]);
        assert_eq!(table_of(b"")?, table::Spec::default());
        let wide = (0..=table::MAX_COLUMNS).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
        assert!(table_of(wide.as_bytes()).is_err_and(|e| e.contains("열까지")), "상한을 넘으면 자르지 않고 오류");
        Ok(())
    }

    #[test]
    fn golden_wav_pcm16_mono_and_stereo() -> TestResult {
        let FileValue::Wav { rate, channels, bits, rows, data } = parse_wav(&wav(1, 8000, &[0, 16384, -32768, 32767]))? else { return Err("wav 아님".into()) };
        assert_eq!((rate, channels, bits, rows), (8000, 1, 16, 4));
        assert_eq!(data, [0.0, 0.5, -1.0, 32767.0 / 32768.0]);
        let FileValue::Wav { channels, rows, .. } = parse_wav(&wav(2, 44100, &[1, 2, 3, 4]))? else { return Err("wav 아님".into()) };
        assert_eq!((channels, rows), (2, 2));
        Ok(())
    }

    #[test]
    fn edge_wav_rejects_truncated_odd_and_foreign_formats() {
        let good = wav(1, 8000, &[1, 2, 3, 4]);
        assert!(parse_wav(&good[..good.len() - 3]).is_err_and(|e| e.contains("잘린")));
        assert!(parse_wav(b"RIFF").is_err());
        assert!(parse_wav(&good[..30]).is_err());
        let mut float = good.clone();
        float[20] = 3; // 형식 3 = IEEE float
        assert!(parse_wav(&float).is_err_and(|e| e.contains("PCM 16")));
        let mut zero_rate = good.clone();
        zero_rate[24..28].copy_from_slice(&0_u32.to_le_bytes());
        assert!(parse_wav(&zero_rate).is_err());
        let mut huge = good;
        huge[40..44].copy_from_slice(&u32::MAX.to_le_bytes()); // data 길이가 파일을 넘는다(스트림 쓰기 파일 포함)
        assert!(parse_wav(&huge).is_err());
        assert!(parse_wav(&wav(1, 8000, &[])).is_err_and(|e| e.contains("표본이 없습니다")));
    }

    fn with_riff_size(mut b: Vec<u8>, size: u32) -> Vec<u8> {
        b[4..8].copy_from_slice(&size.to_le_bytes());
        b
    }

    #[test]
    fn regression_w7_wav_partial_frame_and_riff_size_are_errors() {
        assert!(parse_wav(&wav(2, 8000, &[1, 2, 3])).is_err_and(|e| e.contains("프레임")), "스테레오 1.5 프레임");
        assert!(parse_wav(&wav(1, 8000, &[1, 2, 3])).is_ok());
        let good = wav(2, 8000, &[1, 2, 3, 4]);
        assert_eq!(good.len() - 8, 44);
        assert!(parse_wav(&good).is_ok());
        for size in [0, 12, 38, 43] {
            assert!(parse_wav(&with_riff_size(good.clone(), size)).is_err(), "RIFF 크기 {size} 가 data 청크를 못 담는다");
        }
        assert!(parse_wav(&with_riff_size(good.clone(), 46)).is_err_and(|e| e.contains("잘린")), "선언이 파일보다 크다");
        assert!(parse_wav(&with_riff_size(good.clone(), u32::MAX)).is_err_and(|e| e.contains("잘린")));
        let mut tail = good.clone();
        tail.extend([9, 9, 9]);
        assert_eq!(parse_wav(&tail), parse_wav(&good), "선언 크기 뒤의 바이트는 무시");
    }

    #[test]
    fn edge_w7_wav_odd_chunk_padding_stays_inside_the_declared_size() -> TestResult {
        let good = wav(1, 8000, &[1, 2]);
        let build = |chunk: &[u8]| {
            let mut b = good[..12].to_vec();
            b.extend(b"junk");
            b.extend(1_u32.to_le_bytes());
            b.extend(chunk);
            b.extend(&good[12..]);
            let size = b.len() as u32 - 8;
            with_riff_size(b, size)
        };
        assert_eq!(parse_wav(&build(&[7, 0]))?, parse_wav(&good)?, "홀수 청크의 채움 바이트");
        assert!(parse_wav(&build(&[7])).is_err(), "채움 바이트가 없으면 다음 청크가 어긋난다");
        let mut last = good.clone();
        last.truncate(12 + 24);
        last.extend(b"junk");
        last.extend(1_u32.to_le_bytes());
        last.push(7);
        let size = last.len() as u32 - 8;
        assert!(parse_wav(&with_riff_size(last, size)).is_err_and(|e| e.contains("data")), "마지막 홀수 청크는 채움 없이 경계에서 끝나도 된다(data 가 없어서 오류)");
        Ok(())
    }
}
