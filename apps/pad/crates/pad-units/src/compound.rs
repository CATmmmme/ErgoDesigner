use crate::{Dim, Ratio, Unit, UnitError, dim::rational};

const MAX_LEN: usize = 1000;
const MAX_DEPTH: usize = 32;
const SUPERSCRIPTS: &str = "⁰¹²³⁴⁵⁶⁷⁸⁹";

/// `kN·m/s²` 같은 복합 단위 글의 구조: 계수 × 이름^지수의 곱. 같은 이름은 합쳐 지수를 더하고 0 이 되면 뺀다.
/// 곱 `·`·`*`·`⋅`, 나눗셈 `/`(왼쪽부터, 바로 뒤 항 하나), 묶음 `( )`, 지수 `^n`·`^(p/q)`·위첨자(`²`·`⁻¹`).
#[derive(Clone, Debug, PartialEq)]
pub struct Compound {
    pub coef: f64,
    pub factors: Vec<(String, Ratio<i32>)>,
}

fn syntax(msg: &str) -> UnitError {
    UnitError::Syntax(msg.into())
}

/// 소수 10자리까지 쓰고 끝의 0 을 뗀다(표시 글용).
pub(crate) fn num_text(x: f64) -> String {
    let s = format!("{x:.10}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

fn is_name_char(c: char) -> bool {
    !c.is_whitespace() && !"·*⋅/()^⁻".contains(c) && !SUPERSCRIPTS.contains(c)
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.pos += 1;
        }
    }

    fn expr(&mut self, depth: usize) -> Result<Compound, UnitError> {
        if depth > MAX_DEPTH {
            return Err(syntax("묶음이 너무 깊습니다"));
        }
        let mut out = self.term(depth)?;
        loop {
            self.skip_space();
            match self.peek() {
                Some('·' | '*' | '⋅') => {
                    self.pos += 1;
                    let t = self.term(depth)?;
                    out.merge(&t, 1)?;
                }
                Some('/') => {
                    self.pos += 1;
                    let t = self.term(depth)?;
                    out.merge(&t, -1)?;
                }
                _ => return Ok(out),
            }
        }
    }

    fn term(&mut self, depth: usize) -> Result<Compound, UnitError> {
        self.skip_space();
        let mut base = match self.peek() {
            Some('(') => {
                self.pos += 1;
                let inner = self.expr(depth + 1)?;
                self.skip_space();
                if self.peek() != Some(')') {
                    return Err(syntax("닫는 괄호가 없습니다"));
                }
                self.pos += 1;
                inner
            }
            Some(c) if c.is_ascii_digit() || c == '.' => {
                let start = self.pos;
                while let Some(c) = self.peek() {
                    let after_e = self.pos > start && matches!(self.chars.get(self.pos - 1), Some('e' | 'E'));
                    let exp_e = matches!(c, 'e' | 'E')
                        && self.chars.get(self.pos + 1).is_some_and(|n| n.is_ascii_digit() || matches!(n, '+' | '-'));
                    if c.is_ascii_digit() || c == '.' || exp_e || (matches!(c, '+' | '-') && after_e) {
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                let text: String = self.chars[start..self.pos].iter().collect();
                let coef = text.parse::<f64>().map_err(|_| syntax("숫자를 읽을 수 없습니다"))?;
                Compound { coef, factors: vec![] }
            }
            Some(c) if is_name_char(c) => {
                let start = self.pos;
                while self.peek().is_some_and(is_name_char) {
                    self.pos += 1;
                }
                let name: String = self.chars[start..self.pos].iter().collect();
                Compound { coef: 1.0, factors: vec![(name, Ratio::from_integer(1))] }
            }
            _ => return Err(syntax("단위 이름이 필요합니다")),
        };
        if let Some(p) = self.power()? {
            base.pow(p)?;
        }
        Ok(base)
    }

    fn int(&mut self) -> Result<i32, UnitError> {
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.pos += 1;
        }
        let text: String = self.chars[start..self.pos].iter().collect();
        text.parse().map_err(|_| syntax("지수 정수가 필요합니다"))
    }

    fn sign(&mut self) -> bool {
        let neg = self.peek() == Some('-');
        if neg || self.peek() == Some('+') {
            self.pos += 1;
        }
        neg
    }

    fn power(&mut self) -> Result<Option<Ratio<i32>>, UnitError> {
        match self.peek() {
            Some('^') => {
                self.pos += 1;
                if self.peek() == Some('(') {
                    self.pos += 1;
                    let neg = self.sign();
                    let num = self.int()?;
                    let den = if self.peek() == Some('/') {
                        self.pos += 1;
                        self.int()?
                    } else {
                        1
                    };
                    if self.peek() != Some(')') {
                        return Err(syntax("지수의 닫는 괄호가 없습니다"));
                    }
                    self.pos += 1;
                    let num = i128::from(num) * if neg { -1 } else { 1 };
                    Ok(Some(rational(num, i128::from(den))?))
                } else {
                    let neg = self.sign();
                    let n = self.int()?;
                    Ok(Some(Ratio::from_integer(if neg { -n } else { n })))
                }
            }
            Some(c) if c == '⁻' || SUPERSCRIPTS.contains(c) => {
                let neg = c == '⁻';
                if neg {
                    self.pos += 1;
                }
                let mut n = 0_i32;
                let mut any = false;
                while let Some(d) = self.peek().and_then(|c| SUPERSCRIPTS.chars().position(|s| s == c)) {
                    n = n
                        .checked_mul(10)
                        .and_then(|n| n.checked_add(d as i32))
                        .ok_or_else(|| syntax("지수가 너무 큽니다"))?;
                    any = true;
                    self.pos += 1;
                }
                if !any {
                    return Err(syntax("위첨자 숫자가 필요합니다"));
                }
                Ok(Some(Ratio::from_integer(if neg { -n } else { n })))
            }
            _ => Ok(None),
        }
    }
}

impl Compound {
    /// 글에서 읽는다. 비었거나 1000자를 넘거나 문법이 틀리면 [`UnitError::Syntax`].
    pub fn parse(text: &str) -> Result<Self, UnitError> {
        let chars: Vec<char> = text.chars().collect();
        if chars.len() > MAX_LEN {
            return Err(syntax("단위 식이 너무 깁니다"));
        }
        let mut p = Parser { chars, pos: 0 };
        let out = p.expr(0)?;
        p.skip_space();
        if p.pos != p.chars.len() {
            return Err(syntax("읽을 수 없는 글자가 남았습니다"));
        }
        Ok(out)
    }

    fn pow(&mut self, p: Ratio<i32>) -> Result<(), UnitError> {
        self.coef = self.coef.powf(f64::from(*p.numer()) / f64::from(*p.denom()));
        for (_, e) in &mut self.factors {
            *e = rational(
                i128::from(*e.numer()) * i128::from(*p.numer()),
                i128::from(*e.denom()) * i128::from(*p.denom()),
            )?;
        }
        Ok(())
    }

    /// `rhs` 를 `sign`(1 곱, -1 나눔)으로 합친다.
    fn merge(&mut self, rhs: &Self, sign: i32) -> Result<(), UnitError> {
        self.coef = if sign > 0 { self.coef * rhs.coef } else { self.coef / rhs.coef };
        for (name, e) in &rhs.factors {
            let (n, d) = (i128::from(*e.numer()) * i128::from(sign), i128::from(*e.denom()));
            match self.factors.iter_mut().find(|(m, _)| m == name) {
                Some((_, mine)) => {
                    let (a, b) = (i128::from(*mine.numer()), i128::from(*mine.denom()));
                    *mine = rational(a * d + n * b, b * d)?;
                }
                None => self.factors.push((name.clone(), rational(n, d)?)),
            }
        }
        self.factors.retain(|(_, e)| *e.numer() != 0);
        Ok(())
    }

    /// `lookup` 이 이름 하나를 [`Unit`] 으로 바꾼다(표 조회, 정의 해소 등). 계수 1 에 인자 하나·지수 1 이면 그 단위를 그대로
    /// 돌려줘 °C 같은 오프셋 단위를 보존한다.
    pub fn resolve_with(
        &self,
        lookup: &mut dyn FnMut(&str) -> Result<Unit, UnitError>,
    ) -> Result<Unit, UnitError> {
        if let [(name, e)] = self.factors.as_slice()
            && self.coef == 1.0
            && *e == Ratio::from_integer(1)
        {
            return lookup(name);
        }
        let mut acc = Unit::linear("1", self.coef, Dim::default())?;
        for (name, e) in &self.factors {
            acc = acc.checked_mul(&lookup(name)?.checked_pow(*e)?)?;
        }
        acc.name = self.to_string();
        acc.validate()?;
        Ok(acc)
    }

    pub fn resolve(&self, table: &crate::UnitTable) -> Result<Unit, UnitError> {
        self.resolve_with(&mut |n| table.lookup(n).cloned())
    }
}

fn superscript(e: i32) -> String {
    let digits: String = e
        .unsigned_abs()
        .to_string()
        .chars()
        .filter_map(|c| c.to_digit(10).and_then(|d| SUPERSCRIPTS.chars().nth(d as usize)))
        .collect();
    format!("{}{digits}", if e < 0 { "⁻" } else { "" })
}

fn term_text(name: &str, e: Ratio<i32>) -> String {
    if e == Ratio::from_integer(1) {
        name.into()
    } else if *e.denom() == 1 {
        format!("{name}{}", superscript(*e.numer()))
    } else {
        format!("{name}^({}/{})", e.numer(), e.denom())
    }
}

/// 정규형 글: 분자 `·` 분모. 분모가 둘 이상이면 `/(a·b)`. 다시 읽으면 같은 구조가 된다.
impl std::fmt::Display for Compound {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut num: Vec<String> = vec![];
        let mut den: Vec<String> = vec![];
        if self.coef != 1.0 {
            num.push(num_text(self.coef));
        }
        for (name, e) in &self.factors {
            if *e.numer() > 0 {
                num.push(term_text(name, *e));
            } else {
                den.push(term_text(name, -*e));
            }
        }
        let top = if num.is_empty() { "1".to_string() } else { num.join("·") };
        match den.as_slice() {
            [] => f.write_str(&top),
            [one] => write!(f, "{top}/{one}"),
            many => write!(f, "{top}/({})", many.join("·")),
        }
    }
}
