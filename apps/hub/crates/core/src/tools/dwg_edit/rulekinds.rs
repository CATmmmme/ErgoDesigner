//! 작업 종류 '레이어 정리'(LAYERS)·'글자 찾아 바꾸기'(TEXTS) — 규칙(rules.rs)대로 AutoCAD 콘솔 LISP 로 고친다. 원본 `dwgedit/rulekinds.py`.
//!
//! 작업 종류 모양은 [`Kind`]. 규칙은 [`Kind::bind`] 로 붙인 사본이 갖는다(pipeline 의 preview·run 이 부름).
//! 판정·검사는 cadbridge JSON([`Env::read_drawing`] — R2000 만 읽음)으로 한다. R2000 입력은 판정 때 개체 핸들마다 기대 상태를 만들어 두고
//! 결과를 핸들로 견준다. 새 형식 도면은 판정 없이 LISP 만 돌리고 LISP 기록(작업 폴더의 <결과 이름>.rec)과 결과 상태로 검사한다.
//! LISP 에는 ascii 만 쓴다 — ascii 가 아닌 글자는 (chr 코드)로([`lisp_str`]). 저장은 늘 R2000(SAVEAS "2000").
//!
//! 레이어 이름은 패턴으로 풀지 않는다: 규칙 이름은 레이어 표를 돌며 영문만 대소문자 무시로 찾고(dwe-find — rules::key 와 같은 기준,
//! strcase 는 é→É 처럼 영문 밖 글자도 바꿔 쓰지 않음), 개체는 찾은 레이어의 이름과 그대로 견주며, 이름을 받는 명령
//! (-PURGE·-LINETYPE)에는 패턴 글자를 역따옴표로 막아 넘긴다(dwe-esc). 합친 뒤 옛 레이어 지우기: entdel 은 레이어 표 항목을
//! 못 지우고(nil), -LAYDEL 은 콘솔에서 이름 입력을 기다리며 멈춰(시간 초과) -PURGE 로 지운다(콘솔 확인 2026-11-17).
//!
//! LISP 본문은 원본 글 그대로 `lisp/*.lsp` 파일에 두었다(원본 rulekinds.py 의 COMMON·LAYER_LISP·TEXT_LISP, `@CODE_CHARS@` 만 [`rules::CODE_CHARS`] 로 바꿔 넣음).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use serde_json::{Map, Value};

use super::acad::{beside, Env};
use super::rules::{self as R, key, LayerRule, RuleError, Rules, TextRule};
use super::saveas::{self, format_name, head_of, TARGET};
use crate::tools::bom_check::dwg::splitlines;

/// 미리 보기 '바꿀 것' 값 — R2000 이 아니라 판정 없이 실행만 됨
pub const NEW_FORMAT: &str = "새 형식";
pub const NO_REC: &str = "LISP 기록이 없거나 깨져 바꾼 것을 확인하지 못함";

const COMMON: &str = include_str!("lisp/common.lsp");
const LAYER_LISP: &str = include_str!("lisp/layers.lsp");
const TEXT_LISP: &str = include_str!("lisp/texts.lsp");

/// 판정 값 — 칸 이름 → 값(글 또는 정수). 순서를 지킨다.
pub type Vals = Map<String, Value>;

/// 판정 결과. 원본 `judge` 가 돌려주던 dict.
#[derive(Debug, Clone, Default)]
pub struct Plan {
    /// "할 일"
    pub todo: bool,
    /// "이유"
    pub why: String,
    /// 칸 값(원래 형식·개수 …)
    pub vals: Vals,
    /// "바꿀 것" 미리 보기 값(없으면 할 일로)
    pub show: Option<String>,
    /// "_예상" — 핸들별 기대 상태(R2000 입력일 때만)
    pub expect: Option<Expect>,
}

/// 검사가 견줄 기대 상태.
#[derive(Debug, Clone)]
pub enum Expect {
    Layers { table: Vec<(String, Layer)>, ents: HashMap<String, String> },
    Texts { text: HashMap<String, String>, blocks: HashMap<String, String>, broken: i64 },
}

/// 검사 결과. 원본 `check` 가 돌려주던 dict.
#[derive(Debug, Clone, Default)]
pub struct Check {
    pub why: String,
    pub vals: Vals,
    /// "확인 필요" — 결과 상태만으로 본 문제(다시 검사로 다시 본다)
    pub human: Option<String>,
    /// "확인 필요 고정" — 계획·LISP 기록으로만 알 수 있는 문제(다시 검사로 풀지 않는다)
    pub fixed: Option<String>,
    /// "확인 못 함" — 검사 도구가 없어 일부를 못 봄(다시 검사로 '사람 확인 필요'를 풀지 않는다)
    pub unknown: Option<String>,
    /// "그대로" — LISP 가 바꾼 것이 없고 문제도 없음(원본 복사본을 놓는다)
    pub same: bool,
}

/// 작업 종류 고르기(규칙을 붙이기 전).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindSel {
    SaveAs,
    Layers,
    Texts,
}

impl KindSel {
    /// 화면 '작업' 칸 항목 순서(원본 `KINDS`).
    pub const ALL: [KindSel; 3] = [KindSel::SaveAs, KindSel::Layers, KindSel::Texts];

    pub fn name(self) -> &'static str {
        match self {
            KindSel::SaveAs => "저장 형식 바꾸기",
            KindSel::Layers => "레이어 정리",
            KindSel::Texts => "글자 찾아 바꾸기",
        }
    }

    pub fn from_name(name: &str) -> Option<KindSel> {
        KindSel::ALL.into_iter().find(|k| k.name() == name)
    }

    /// 규칙이 필요한 작업이면 규칙 칸 이름('레이어'·'글자'), 아니면 빈 글.
    pub fn section(self) -> &'static str {
        match self {
            KindSel::SaveAs => "",
            KindSel::Layers => R::LAYER,
            KindSel::Texts => R::TEXT,
        }
    }
}

/// 규칙을 붙인 작업 종류.
#[derive(Debug, Clone)]
pub enum Kind {
    SaveAs,
    Layers { rows: Vec<LayerRule>, fingerprint: String, info: Vec<(String, String)> },
    Texts { rows: Vec<TextRule>, fingerprint: String, info: Vec<(String, String)> },
}

/// 파이썬 `str(float)` 아닌 정수 그대로 — LISP 에 넣는 값.
fn lisp_val(v: &LispVal) -> String {
    match v {
        LispVal::Nil => "nil".into(),
        LispVal::Str(s) => lisp_str(s),
        LispVal::Int(n) => n.to_string(),
    }
}

enum LispVal {
    Nil,
    Str(String),
    Int(i64),
}

/// 파이썬 문자열 → ascii 만 든 LISP 문자열 식(ascii 가 아닌 글자는 (chr 코드)). 로고갈이 acad.lisp_str 에서 옮김.
pub fn lisp_str(s: &str) -> String {
    let (mut parts, mut cur): (Vec<String>, String) = (vec![], String::new());
    for ch in s.chars() {
        if (ch as u32) < 128 {
            match ch {
                '\\' => cur.push_str("\\\\"),
                '"' => cur.push_str("\\\""),
                c => cur.push(c),
            }
        } else {
            if !cur.is_empty() {
                parts.push(format!("\"{cur}\""));
                cur.clear();
            }
            parts.push(format!("(chr {})", ch as u32));
        }
    }
    if !cur.is_empty() || parts.is_empty() {
        parts.push(format!("\"{cur}\""));
    }
    if parts.len() == 1 {
        parts.remove(0)
    } else {
        format!("(strcat {})", parts.join(" "))
    }
}

/// LISP 기록('종류 개수' 줄들, 마지막 줄 'end 1'). 없거나, 숫자가 아닌 줄·같은 열쇠가 두 번 나온 줄·'end 1' 뒤의 줄이
/// 있거나, need 열쇠가 빠졌으면 None(깨진 기록). 원본 `read_record`.
pub fn read_record(path: &Path, need: &[&str]) -> Option<HashMap<String, i64>> {
    let bytes = std::fs::read(path).ok()?;
    if !bytes.is_ascii() {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    let mut rec: HashMap<String, i64> = HashMap::new();
    for line in splitlines(&text) {
        let (k, n) = line.split_once(' ').unwrap_or((line, ""));
        if k.is_empty() || n.is_empty() || !n.chars().all(|c| c.is_ascii_digit()) || rec.contains_key(k) || rec.contains_key("end") {
            return None;
        }
        rec.insert(k.to_string(), n.parse().ok()?);
    }
    (rec.get("end") == Some(&1) && need.iter().all(|k| rec.contains_key(*k))).then_some(rec)
}

/// 서식 코드가 없고(줄바꿈 \P 만 허용) 짧은(250 글자 이하 — 넘으면 AutoCAD 가 여러 조각으로 나눠 둠) 여러 줄 글자인가.
/// LISP dwe-plain·(assoc 3) 과 같은 기준. 원본 `mtext_plain`.
pub fn mtext_plain(raw: &str) -> bool {
    raw.chars().count() <= 250 && !(raw.replace("\\P", "").contains('\\') || raw.contains('{') || raw.contains('}'))
}

/// '레이어 표 2곳이 계획과 다름(예: A, B)' 꼴.
fn many(n: usize, what: &str, names: &[String]) -> String {
    let eg = if names.is_empty() { String::new() } else { format!("(예: {})", names.iter().take(3).cloned().collect::<Vec<_>>().join(", ")) };
    format!("{what} {n}곳이 계획과 다름{eg}")
}

// ---------- cadbridge JSON 읽기 도우미 ----------

fn arr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(Value::as_array).map(Vec::as_slice).unwrap_or(&[])
}

fn sget<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

/// 모형 공간과 블록 정의 안 개체.
fn entities(data: &Value) -> Vec<&Value> {
    let mut out: Vec<&Value> = arr(data, "modelspace").iter().collect();
    for b in arr(data, "blocks") {
        out.extend(arr(b, "entities"));
    }
    out
}

fn block_entities(data: &Value) -> Vec<&Value> {
    arr(data, "blocks").iter().flat_map(|b| arr(b, "entities")).collect()
}

/// 레이어 표 한 줄.
#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    pub color: i64,
    pub linetype: String,
    pub on: Value,
    pub frozen: Value,
    pub locked: Value,
}

fn layers_of(data: &Value) -> Vec<Layer> {
    arr(data, "layers")
        .iter()
        .map(|l| Layer {
            name: sget(l, "name").to_string(),
            color: l.get("color").and_then(|c| c.as_i64().or_else(|| c.as_f64().map(|f| f as i64))).unwrap_or(0),
            linetype: sget(l, "linetype").to_string(),
            on: l.get("on").cloned().unwrap_or(Value::Null),
            frozen: l.get("frozen").cloned().unwrap_or(Value::Null),
            locked: l.get("locked").cloned().unwrap_or(Value::Null),
        })
        .collect()
}

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or(0)
}

// ---------- 레이어 정리 ----------

const L_KEYS: [(&str, &str); 4] = [("rename", "이름 바꿈"), ("merge", "합침"), ("color", "색"), ("ltype", "선 종류")];
const T_KEYS: [(&str, &str); 1] = [("text", "바꾼 글자")];

fn describe_layer(r: &LayerRule) -> String {
    let mut parts = vec![match &r.new_name {
        Some(n) if !n.is_empty() => format!("{} → {n}", r.name),
        _ => r.name.clone(),
    }];
    if let Some(c) = r.color {
        parts.push(format!("색 {c}"));
    }
    if let Some(l) = &r.ltype {
        parts.push(format!("선 종류 {l}"));
    }
    parts.join(" · ")
}

fn describe_text(r: &TextRule) -> String {
    format!("'{}' → '{}' ({} 일치)", r.find, r.rep, r.mode)
}

/// LISP dwe-layers 와 같은 순서로 레이어 표를 흉내 낸다: 이름 바꾸기·합치기를 규칙 순서대로 → 색·선 종류.
/// 기대 상태: 레이어 표(이름 열쇠 → 레이어)와 개체 핸들 → 레이어 이름.
fn plan_layers(rows: &[LayerRule], data: &Value) -> (Vals, String, Expect) {
    let mut arena = layers_of(data);
    let mut table: Vec<(String, usize)> = vec![]; // 파이썬 dict 처럼 넣은 순서를 지킨다(같은 열쇠가 또 나오면 뒤 것이 이김)
    for (i, l) in arena.iter().enumerate() {
        let k = key(&l.name);
        match table.iter_mut().find(|(t, _)| *t == k) {
            Some(slot) => slot.1 = i,
            None => table.push((k, i)),
        }
    }
    let find = |table: &Vec<(String, usize)>, k: &str| table.iter().find(|(t, _)| t == k).map(|(_, i)| *i);
    let mut fin: HashMap<String, usize> = table.iter().cloned().collect(); // 원래 이름 열쇠 → 지금 그 개체가 있을 레이어
    let mut n = [0i64; 4];
    for r in rows {
        let Some(new) = r.new_name.as_deref() else { continue };
        let Some(old) = find(&table, &key(&r.name)) else { continue };
        let tgt = find(&table, &key(new));
        if let Some(t) = tgt.filter(|t| *t != old) {
            table.retain(|(k, _)| *k != key(&r.name));
            for v in fin.values_mut() {
                if *v == old {
                    *v = t;
                }
            }
            n[1] += 1;
        } else if arena[old].name != new {
            // 이미 목표 이름과 똑같으면 바꿀 것 아님
            table.retain(|(k, _)| *k != key(&r.name));
            arena[old].name = new.to_string();
            table.push((key(new), old));
            n[0] += 1;
        }
    }
    for r in rows {
        let Some(i) = find(&table, &key(r.new_name.as_deref().unwrap_or(&r.name))) else { continue };
        if let Some(c) = r.color.filter(|c| arena[i].color.abs() != *c) {
            arena[i].color = c;
            n[2] += 1;
        }
        if let Some(lt) = r.ltype.as_deref().filter(|lt| key(&arena[i].linetype) != key(lt)) {
            arena[i].linetype = lt.to_string();
            n[3] += 1;
        }
    }
    let ents: HashMap<String, String> = entities(data)
        .into_iter()
        .map(|e| {
            let lay = sget(e, "layer");
            let name = fin.get(&key(lay)).map(|i| arena[*i].name.clone()).unwrap_or_else(|| lay.to_string());
            (sget(e, "handle").to_string(), name)
        })
        .collect();
    let why = L_KEYS
        .iter()
        .zip(n)
        .filter(|(_, v)| *v > 0)
        .map(|((_, c), v)| format!("{} {v}", if *c == "이름 바꿈" { "레이어 이름" } else { c }))
        .collect::<Vec<_>>()
        .join("·");
    let vals: Vals = L_KEYS.iter().zip(n).map(|((_, c), v)| (c.to_string(), Value::from(v))).collect();
    let table = table.into_iter().map(|(k, i)| (k, arena[i].clone())).collect();
    (vals, why, Expect::Layers { table, ents })
}

/// 규칙이 값을 정하는 (레이어 열쇠, 칸) — 이 칸은 left 가 규칙 값과 견준다.
fn ruled(rows: &[LayerRule]) -> HashSet<(String, &'static str)> {
    let mut s = HashSet::new();
    for r in rows {
        let k = key(r.new_name.as_deref().unwrap_or(&r.name));
        if r.color.is_some() {
            s.insert((k.clone(), "color"));
        }
        if r.ltype.is_some() {
            s.insert((k, "linetype"));
        }
    }
    s
}

/// 결과 레이어 표에 남은 문제: 옛 이름 레이어, 규칙과 다른 이름(대소문자)·색·선 종류.
/// (이름 바꾸기 꼬리 물기를 규칙 검사가 막아 계획한 최종 상태와 어긋나지 않는다 — planned 와 무관)
fn left_layers(rows: &[LayerRule], data: &Value) -> Vec<String> {
    let mut table: HashMap<String, Layer> = HashMap::new();
    for l in layers_of(data) {
        table.insert(key(&l.name), l);
    }
    let mut human = vec![];
    for r in rows {
        let new = r.new_name.as_deref();
        if new.is_some_and(|n| key(&r.name) != key(n)) && table.contains_key(&key(&r.name)) {
            human.push(format!("옛 이름 레이어 '{}' 이 남음", r.name));
        }
        let Some(lay) = table.get(&key(new.unwrap_or(&r.name))) else { continue };
        if let Some(n) = new {
            if lay.name != n && key(&r.name) == key(n) {
                human.push(format!("레이어 '{}' 이름이 '{n}' 이 아님", lay.name));
            }
        }
        if let Some(c) = r.color.filter(|c| lay.color.abs() != *c) {
            human.push(format!("레이어 '{}' 색 {}(규칙 {c})", lay.name, lay.color.abs()));
        }
        if let Some(lt) = r.ltype.as_deref().filter(|lt| key(&lay.linetype) != key(lt)) {
            human.push(format!("레이어 '{}' 선 종류 {}(규칙 {lt})", lay.name, lay.linetype));
        }
    }
    human
}

fn rec_left_layers(rows: &[LayerRule], data: &Value, rec: &HashMap<String, i64>) -> Vec<String> {
    let names: HashSet<String> = layers_of(data).iter().map(|l| key(&l.name)).collect();
    let mut out: Vec<String> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| {
            let new = r.new_name.as_deref()?;
            (rec.get(&format!("hit{}", i + 1)).copied().unwrap_or(0) != 0 && !names.contains(&key(new))).then(|| format!("새 이름 레이어 '{new}' 이 결과에 없음"))
        })
        .collect();
    if let Some(n) = rec.get("ltfail").filter(|n| **n != 0) {
        out.push(format!("선 종류 {n}개를 표준 선 종류 파일에서 불러오지 못함"));
    }
    if let Some(n) = rec.get("left").filter(|n| **n != 0) {
        out.push(format!("합친 뒤 옛 레이어 {n}개를 지우지 못함"));
    }
    out
}

/// 핸들별 개체 레이어와 레이어 표(규칙이 정하지 않는 칸은 원래 값 그대로)를 계획과 견준다.
fn compare_layers(rows: &[LayerRule], table: &[(String, Layer)], ents_want: &HashMap<String, String>, data: &Value) -> Vec<String> {
    let got_list = layers_of(data);
    let mut got: Vec<(String, &Layer)> = vec![];
    for l in &got_list {
        let k = key(&l.name);
        match got.iter_mut().find(|(t, _)| *t == k) {
            Some(slot) => slot.1 = l,
            None => got.push((k, l)),
        }
    }
    let ruled = ruled(rows);
    let mut bad: Vec<String> = vec![];
    for (k, want) in table {
        let Some(lay) = got.iter().find(|(t, _)| t == k).map(|(_, l)| *l) else {
            bad.push(want.name.clone());
            continue;
        };
        let differs = |f: &'static str| -> bool {
            if ruled.contains(&(k.clone(), f)) {
                return false;
            }
            match f {
                "color" => lay.color != want.color,
                "linetype" => key(&lay.linetype) != key(&want.linetype),
                "on" => lay.on != want.on,
                "frozen" => lay.frozen != want.frozen,
                _ => lay.locked != want.locked,
            }
        };
        if lay.name != want.name || ["color", "linetype", "on", "frozen", "locked"].into_iter().any(differs) {
            bad.push(want.name.clone());
        }
    }
    bad.extend(got.iter().filter(|(k, _)| !table.iter().any(|(t, _)| t == k)).map(|(_, l)| l.name.clone()));
    let ents: HashMap<String, String> = entities(data).into_iter().map(|e| (sget(e, "handle").to_string(), sget(e, "layer").to_string())).collect();
    let wrong = ents_want.iter().filter(|(h, v)| key(ents.get(*h).map(String::as_str).unwrap_or("")) != key(v)).count();
    let mut out = vec![];
    if !bad.is_empty() {
        out.push(many(bad.len(), "레이어 표", &bad));
    }
    if wrong > 0 {
        out.push(many(wrong, "개체 레이어", &[]));
    }
    out
}

// ---------- 글자 찾아 바꾸기 ----------

/// 핸들 → 글(여러 줄 글자는 원문) — TEXT·MTEXT·ATTDEF.
fn texts_of<'a>(ents: impl IntoIterator<Item = &'a Value>) -> HashMap<String, String> {
    ents.into_iter()
        .filter(|e| matches!(sget(e, "type"), "TEXT" | "MTEXT" | "ATTDEF"))
        .map(|e| (sget(e, "handle").to_string(), if sget(e, "type") == "MTEXT" { sget(e, "raw") } else { sget(e, "text") }.to_string()))
        .collect()
}

struct Scan {
    want: HashMap<String, String>,
    changed: i64,
    per: Vec<i64>,
    skipped: i64,
    broken: i64,
}

/// 모형 공간 TEXT·MTEXT 를 규칙 순서대로 바꿔 본다(LISP dwe-texts 와 같게).
fn scan_texts(rows: &[TextRule], data: &Value) -> Scan {
    let ms = arr(data, "modelspace");
    let mut sc = Scan { want: texts_of(ms), changed: 0, per: vec![0; rows.len()], skipped: 0, broken: 0 };
    for e in ms {
        let ty = sget(e, "type");
        if ty != "TEXT" && ty != "MTEXT" {
            continue;
        }
        let mt = ty == "MTEXT";
        let s0 = if mt { sget(e, "raw") } else { sget(e, "text") };
        if mt && !mtext_plain(s0) {
            let plain = sget(e, "text");
            sc.skipped += i64::from(rows.iter().any(|r| R::changes(r, plain)));
            continue;
        }
        let (s, hit, bad) = R::replace(rows, s0, mt);
        sc.broken += i64::from(bad);
        for (a, b) in sc.per.iter_mut().zip(hit) {
            *a += i64::from(b);
        }
        if s != s0 {
            sc.changed += 1;
            sc.want.insert(sget(e, "handle").to_string(), s);
        }
    }
    sc
}

fn plan_texts(rows: &[TextRule], data: &Value) -> (Vals, String, Expect) {
    let sc = scan_texts(rows, data);
    let mut why = if sc.changed > 0 {
        format!("글자 {}곳({})", sc.changed, sc.per.iter().enumerate().filter(|(_, v)| **v > 0).map(|(i, v)| format!("{}번 {v}", i + 1)).collect::<Vec<_>>().join("·"))
    } else {
        String::new()
    };
    for (n, what) in [(sc.skipped, "서식 든 글자"), (sc.broken, "바꾸면 특수 기호 코드가 생기거나 깨지는 글자")] {
        if n > 0 {
            why.push_str(if why.is_empty() { "바꿀 글자 없음, " } else { ", " });
            why.push_str(&format!("{what} {n}곳은 못 바꿈"));
        }
    }
    let blocks = texts_of(block_entities(data));
    let mut vals = Vals::new();
    vals.insert("바꾼 글자".into(), Value::from(sc.changed));
    vals.insert("못 바꾼 글자".into(), Value::from(sc.skipped + sc.broken));
    (vals, why, Expect::Texts { text: sc.want, blocks, broken: sc.broken })
}

fn compare_texts(want: &HashMap<String, String>, blocks: &HashMap<String, String>, data: &Value) -> Vec<String> {
    let got = texts_of(arr(data, "modelspace"));
    let bad = want.iter().filter(|(h, v)| got.get(*h) != Some(*v)).count() + got.keys().filter(|h| !want.contains_key(*h)).count();
    let blk = texts_of(block_entities(data));
    let moved = blocks.iter().filter(|(h, v)| blk.get(*h) != Some(*v)).count() + blk.keys().filter(|h| !blocks.contains_key(*h)).count();
    let mut out = vec![];
    if bad > 0 {
        out.push(many(bad, "글자", &[]));
    }
    if moved > 0 {
        out.push(format!("블록 정의 안 글자 {moved}곳이 바뀜"));
    }
    out
}

// ---------- 작업 종류 ----------

impl Kind {
    /// 규칙 Value(파일에서 읽은 그대로)를 검사해 붙인 사본. 틀리거나 이 종류의 규칙이 없으면 [`RuleError`]. 원본 `bind`.
    pub fn bind(sel: KindSel, rules: Option<&Value>) -> Result<Kind, RuleError> {
        if sel == KindSel::SaveAs {
            return Ok(Kind::SaveAs);
        }
        let checked = R::validate(rules.unwrap_or(&Value::Null))?;
        Kind::bind_rules(sel, &checked)
    }

    /// 이미 검사한 [`Rules`] 를 붙인다(같은 검사를 한 번 더 거치므로 결과는 같다).
    pub fn bind_rules(sel: KindSel, rules: &Rules) -> Result<Kind, RuleError> {
        let none = || RuleError(format!("{} 규칙이 없습니다 — 규칙을 넣은 뒤 다시 하세요", sel.name()));
        Ok(match sel {
            KindSel::SaveAs => Kind::SaveAs,
            KindSel::Layers => {
                if rules.layers.is_empty() {
                    return Err(none());
                }
                let info = rules.layers.iter().enumerate().map(|(i, r)| (format!("규칙 {}", i + 1), describe_layer(r))).collect();
                Kind::Layers { fingerprint: R::fingerprint_layers(&rules.layers), rows: rules.layers.clone(), info }
            }
            KindSel::Texts => {
                if rules.texts.is_empty() {
                    return Err(none());
                }
                let info = rules.texts.iter().enumerate().map(|(i, r)| (format!("규칙 {}", i + 1), describe_text(r))).collect();
                Kind::Texts { fingerprint: R::fingerprint_texts(&rules.texts), rows: rules.texts.clone(), info }
            }
        })
    }

    pub fn sel(&self) -> KindSel {
        match self {
            Kind::SaveAs => KindSel::SaveAs,
            Kind::Layers { .. } => KindSel::Layers,
            Kind::Texts { .. } => KindSel::Texts,
        }
    }

    pub fn name(&self) -> &'static str {
        self.sel().name()
    }

    /// 결과 엑셀·표에 더할 칸 이름들.
    pub fn columns(&self) -> &'static [&'static str] {
        match self {
            Kind::SaveAs => &["원래 형식", "바꾼 형식"],
            Kind::Layers { .. } => &["원래 형식", "이름 바꿈", "합침", "색", "선 종류"],
            Kind::Texts { .. } => &["원래 형식", "바꾼 글자", "못 바꾼 글자"],
        }
    }

    /// 상태 파일에 적는 규칙 지문(규칙이 없는 종류는 "").
    pub fn fingerprint(&self) -> &str {
        match self {
            Kind::SaveAs => "",
            Kind::Layers { fingerprint, .. } | Kind::Texts { fingerprint, .. } => fingerprint,
        }
    }

    /// 결과 엑셀 요약 시트에 더할 (항목, 값) 줄.
    pub fn info(&self) -> &[(String, String)] {
        match self {
            Kind::SaveAs => &[],
            Kind::Layers { info, .. } | Kind::Texts { info, .. } => info,
        }
    }

    fn keys(&self) -> &'static [(&'static str, &'static str)] {
        match self {
            Kind::SaveAs => &[],
            Kind::Layers { .. } => &L_KEYS,
            Kind::Texts { .. } => &T_KEYS,
        }
    }

    /// 도면 JSON 하나를 규칙대로 흉내 낸 계획(칸 개수·이유·기대 상태). 저장 형식 바꾸기에는 계획이 없다(빈 값).
    pub fn plan(&self, data: &Value) -> (Vals, String, Option<Expect>) {
        match self {
            Kind::SaveAs => (Vals::new(), String::new(), None),
            Kind::Layers { rows, .. } => {
                let (v, w, e) = plan_layers(rows, data);
                (v, w, Some(e))
            }
            Kind::Texts { rows, .. } => {
                let (v, w, e) = plan_texts(rows, data);
                (v, w, Some(e))
            }
        }
    }

    /// 판정. R2000 이면 칸 값과 함께 기대 상태(핸들별 — 검사가 씀)를 낸다. 할 수 없는 도면은 오류 글.
    pub fn judge(&self, env: &dyn Env, path: &Path) -> Result<Plan, String> {
        if matches!(self, Kind::SaveAs) {
            return saveas::judge(path);
        }
        let head = head_of(path)?;
        let fmt = format_name(&head)?;
        if head != TARGET {
            let mut vals: Vals = self.columns().iter().map(|c| (c.to_string(), Value::String(String::new()))).collect();
            vals.insert("원래 형식".into(), Value::String(fmt.clone()));
            return Ok(Plan { todo: true, why: format!("{fmt} — 미리 보기 없이 실행만 됨"), vals, show: Some(NEW_FORMAT.into()), expect: None });
        }
        let data = env.read_drawing(path)?;
        let (mut vals, why, expect) = match self {
            Kind::Layers { rows, .. } => plan_layers(rows, &data),
            Kind::Texts { rows, .. } => plan_texts(rows, &data),
            Kind::SaveAs => unreachable!(),
        };
        let todo = self.keys().iter().any(|(_, c)| vals.get(*c).map(int).unwrap_or(0) != 0);
        vals.insert("원래 형식".into(), Value::String(fmt));
        // Python 은 {"이유", **counts, "원래 형식"} 순 — 칸 값 순서는 columns 로 다시 꺼내므로 영향 없음.
        let why = if todo || !why.is_empty() { why } else { "규칙에 걸리는 것 없음 — 그대로".to_string() };
        Ok(Plan { todo, why, vals, show: None, expect: Some(expect) })
    }

    /// 콘솔 스크립트 줄. out_name 은 콘솔이 연 도면 옆에 저장할 ascii 파일 이름.
    pub fn script(&self, out_name: &str) -> Vec<String> {
        let rec = format!("{}.rec", out_name.rsplit_once('.').map(|(a, _)| a).unwrap_or(out_name));
        let (body, var, fnname, rows): (&str, &str, &str, Vec<Vec<LispVal>>) = match self {
            Kind::SaveAs => return saveas::script(out_name),
            Kind::Layers { rows, .. } => (
                LAYER_LISP,
                "*dwe-r*",
                "dwe-layers",
                rows.iter()
                    .map(|r| {
                        vec![
                            LispVal::Str(r.name.clone()),
                            r.new_name.clone().map_or(LispVal::Nil, LispVal::Str),
                            r.color.map_or(LispVal::Nil, LispVal::Int),
                            r.ltype.clone().map_or(LispVal::Nil, LispVal::Str),
                        ]
                    })
                    .collect(),
            ),
            Kind::Texts { rows, .. } => (
                TEXT_LISP,
                "*dwe-t*",
                "dwe-texts",
                rows.iter().map(|r| vec![LispVal::Str(r.find.clone()), LispVal::Str(r.rep.clone()), if r.full() { LispVal::Int(1) } else { LispVal::Nil }]).collect(),
            ),
        };
        let body = body.replace("@CODE_CHARS@", R::CODE_CHARS);
        let mut lines: Vec<String> = splitlines(COMMON).into_iter().map(str::to_string).collect();
        lines.extend(splitlines(&body).into_iter().map(str::to_string));
        lines.push(format!("(setq {var} nil)"));
        for r in rows {
            lines.push(format!("(setq {var} (append {var} (list (list {}))))", r.iter().map(lisp_val).collect::<Vec<_>>().join(" ")));
        }
        let keys = self.keys().iter().map(|(k, _)| format!("\"{k}\"")).collect::<Vec<_>>().join(" ");
        lines.push(format!("(progn (dwe-start '({keys})) ({fnname}) (dwe-end {} {}))", beside(&rec), beside(out_name)));
        lines
    }

    /// 결과(또는 그대로 복사한 원본)를 다시 읽어 규칙이 적용된 상태인지 본다. plan = 이번 판정(다시 검사면 None).
    /// `human` = 결과 상태만으로 본 문제(다시 검사로 다시 본다), `fixed` = 계획·LISP 기록으로만 알 수 있는 문제(다시 검사로 풀지 않는다).
    /// `same` = LISP 가 바꾼 것이 없고 문제도 없음 — pipeline 이 원본 복사본을 놓는다. 결과가 틀리면 오류 글.
    pub fn check(&self, env: &dyn Env, path: &Path, work: &Path, plan: Option<&Plan>) -> Result<Check, String> {
        if matches!(self, Kind::SaveAs) {
            return saveas::check(env, path, work);
        }
        let head = head_of(path)?;
        let ran = plan.is_some_and(|p| p.todo);
        if head != TARGET {
            if ran {
                let got = if head.starts_with("AC") { format_name(&head)? } else { R::py_repr_str(&head) };
                return Err(format!("저장한 파일이 R2000 이 아닙니다: {got}"));
            }
            return Ok(Check { why: "새 형식 원본 그대로(읽어 확인 안 함)".into(), unknown: Some("새 형식이라 cadbridge 로 못 읽음".into()), ..Check::default() });
        }
        let data = match env.read_drawing(path) {
            Ok(d) => d,
            // 이번에 고친 결과를 못 읽음: 계획 없이 다시 검사해 풀리지 않게 고정
            Err(e) => {
                let msg = Some(format!("결과를 {e}"));
                let mut c = Check { why: "결과 파일 머리 AC1015 확인".into(), ..Check::default() };
                if ran {
                    c.fixed = msg;
                } else {
                    c.human = msg;
                }
                return Ok(c);
            }
        };
        let expect = plan.filter(|_| ran).and_then(|p| p.expect.as_ref()); // R2000 입력을 고침: 계획한 최종 상태(핸들별)와 견준다
        let planned = expect.is_some();
        let (mut got, human) = self.left(&data, planned);
        let need: Vec<&str> = self.keys().iter().map(|(k, _)| *k).collect();
        let rec = if ran { read_record(&path.with_extension("rec"), &need) } else { None };
        let mut fixed: Vec<String> = vec![];
        if ran && rec.is_none() {
            fixed.push(NO_REC.to_string());
        }
        if let Some(ex) = expect {
            fixed.extend(self.compare(ex, &data));
        }
        if let Some(rec) = &rec {
            for (k, c) in self.keys() {
                got.insert(c.to_string(), rec[*k]);
            }
            fixed.extend(self.rec_left(&data, rec));
            let diff: Vec<String> = self
                .keys()
                .iter()
                .filter_map(|(_, c)| {
                    let p = plan.and_then(|p| p.vals.get(*c)).map(int).unwrap_or(0);
                    (planned && p != self.done(&got, rec, c)).then(|| format!("{c} 계획 {p}·실제 {}", got[*c]))
                })
                .collect();
            if !diff.is_empty() {
                fixed.push(format!("계획과 바꾼 개수가 다름: {}", diff.join(", ")));
            }
        }
        fixed.extend(self.blocked(&mut got, if ran { None } else { plan }, rec.as_ref()));
        let mut out = Check { why: "결과 다시 읽어 확인".into(), vals: got.iter().map(|(k, v)| (k.clone(), Value::from(*v))).collect(), ..Check::default() };
        if !human.is_empty() {
            out.human = Some(human.join("; "));
        }
        if !fixed.is_empty() {
            out.fixed = Some(fixed.join("; "));
        }
        if let Some(rec) = &rec {
            if human.is_empty() && fixed.is_empty() && !self.keys().iter().any(|(k, _)| rec[*k] != 0) {
                out.same = true;
                out.why = "바꾼 것 없음 — 원본 그대로 복사".into();
            }
        }
        Ok(out)
    }

    /// 결과 상태만으로 본 문제 — (got 칸, 사람 확인 글들).
    fn left(&self, data: &Value, planned: bool) -> (HashMap<String, i64>, Vec<String>) {
        match self {
            Kind::Layers { rows, .. } => (HashMap::new(), left_layers(rows, data)),
            Kind::Texts { rows, .. } => {
                // planned(R2000 입력을 고친 결과)면 규칙을 다시 적용해 '남은 글자'를 찾지 않는다 — 규칙 순서상 정상인 결과
                // (예: 완전 xb→z, 부분 a→x 에서 ab → xb)를 경고하지 않게(핸들 비교가 대신 본다). 코드 때문에 못 바꾸는 글자도
                // 다시 적용해 세지 않는다(실행 때 걸리지 않은 앞 규칙이 걸림) — blocked 가 이번 기록·판정으로 센다.
                let sc = scan_texts(rows, data);
                let mut human = vec![];
                if sc.changed > 0 && !planned {
                    human.push(format!("규칙에 걸리는 글자가 {}곳 남음", sc.changed));
                }
                if sc.skipped > 0 {
                    human.push(format!("서식이 있거나 긴 여러 줄 글자 {}곳은 못 바꿈", sc.skipped));
                }
                (HashMap::from([("못 바꾼 글자".to_string(), sc.skipped)]), human)
            }
            Kind::SaveAs => (HashMap::new(), vec![]),
        }
    }

    fn rec_left(&self, data: &Value, rec: &HashMap<String, i64>) -> Vec<String> {
        match self {
            Kind::Layers { rows, .. } => rec_left_layers(rows, data, rec),
            _ => vec![],
        }
    }

    fn done(&self, got: &HashMap<String, i64>, rec: &HashMap<String, i64>, col: &str) -> i64 {
        match self {
            // 못 불러온 선 종류는 따로 알림
            Kind::Layers { .. } if col == "선 종류" => got[col] + rec.get("ltfail").copied().unwrap_or(0),
            _ => got[col],
        }
    }

    /// 이번 LISP 기록(rec)이나, 고치지 않고 둔 원본이면 그 판정(plan)으로만 아는 문제 — got 칸도 고친다.
    fn blocked(&self, got: &mut HashMap<String, i64>, plan: Option<&Plan>, rec: Option<&HashMap<String, i64>>) -> Vec<String> {
        if !matches!(self, Kind::Texts { .. }) {
            return vec![];
        }
        let n = match rec {
            Some(r) => r.get("broken").copied().unwrap_or(0),
            None => match plan.and_then(|p| p.expect.as_ref()) {
                Some(Expect::Texts { broken, .. }) => *broken,
                _ => 0,
            },
        };
        *got.entry("못 바꾼 글자".into()).or_insert(0) += n;
        if n > 0 {
            vec![format!("바꾸면 특수 기호 코드가 생기거나 깨짐 {n}곳")]
        } else {
            vec![]
        }
    }

    /// 핸들별 계획과 결과를 견준다.
    fn compare(&self, expect: &Expect, data: &Value) -> Vec<String> {
        match (self, expect) {
            (Kind::Layers { rows, .. }, Expect::Layers { table, ents }) => compare_layers(rows, table, ents, data),
            (Kind::Texts { .. }, Expect::Texts { text, blocks, .. }) => compare_texts(text, blocks, data),
            _ => vec![],
        }
    }
}
