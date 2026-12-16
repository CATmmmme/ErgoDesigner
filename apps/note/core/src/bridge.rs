//! 글 경계(wasm 껍데기가 부르는 곳): YAML·머리말·속성 모듈을 글 → 글 함수로 감싼다. 큰 값은 JSON 글로 주고받는다(글 하나를 만들어 JSON.parse 하는 쪽이 낱낱이 객체를 만드는 것보다 빠르다).
//! 오류는 `Err(JSON 글)`: `{"k":종류(0 Error·1 YamlError·2 TypeError),"m":메시지,"l":줄,"f":[end,closeStart,openEnd,CRLF,BOM]}` — JS 쪽이 옛 판이 던지던 값으로 되살린다.
//! 글은 모두 글 경계 부호화된 글이다(lib.rs `ESC`).

use crate::frontmatter::{self, ErrKind, FmErr};
use crate::jsstr::utf16_at;
use crate::merge3::quote;
use crate::propyaml;
use crate::yaml::{self, has_map, read_value, write_json, YErr, Y};

pub type Out = Result<String, String>;

fn err_json(kind: u8, msg: &str, line: Option<usize>, f: Option<[usize; 5]>) -> String {
    let mut out = format!("{{\"k\":{kind},\"m\":");
    quote(msg, &mut out);
    match line {
        Some(l) => out.push_str(&format!(",\"l\":{l}")),
        None => out.push_str(",\"l\":null"),
    }
    match f {
        Some([a, b, c, d, e]) => out.push_str(&format!(",\"f\":[{a},{b},{c},{d},{e}]}}")),
        None => out.push_str(",\"f\":null}"),
    }
    out
}

fn yerr(e: &YErr) -> String {
    err_json(1, &e.msg, e.line, None)
}

fn fmerr(e: &FmErr) -> String {
    let kind = match e.kind {
        ErrKind::Plain => 0,
        ErrKind::Yaml => 1,
        ErrKind::Type => 2,
    };
    err_json(kind, &e.msg, e.line, e.pos)
}

fn value_in(json: &str) -> Result<Y, String> {
    read_value(json).ok_or_else(|| err_json(0, "값을 넘길 수 없어요.", None, None))
}

// ---------- YAML ----------

pub fn yaml_parse(source: &str) -> Out {
    let v = yaml::parse_yaml(source).map_err(|e| yerr(&e))?;
    let mut out = String::new();
    write_json(&v, &mut out);
    Ok(out)
}

pub fn yaml_parse_scalar(raw: &str, line: Option<usize>, depth: u32) -> Out {
    let v = yaml::parse_scalar(raw, line, depth).map_err(|e| yerr(&e))?;
    let mut out = String::new();
    write_json(&v, &mut out);
    Ok(out)
}

pub fn yaml_strip_comment(text: &str) -> String {
    yaml::strip_comment(text).to_string()
}

/// `[이름, 값, 콜론의 UTF-16 자리]` JSON, 없으면 None
pub fn yaml_split_mapping(text: &str, flow: bool) -> Option<String> {
    let (k, v, i) = yaml::split_mapping(text, flow)?;
    let mut out = String::from("[");
    quote(k, &mut out);
    out.push(',');
    quote(v, &mut out);
    out.push_str(&format!(",{}]", utf16_at(text, i)));
    Some(out)
}

pub fn yaml_assert_key(key: &str, line: Option<usize>) -> Result<(), String> {
    yaml::assert_key(key, line).map_err(|e| yerr(&e))
}

// ---------- 머리말 ----------

/// 머리 글(BOM 뒤, 닫는 줄까지)만 읽는다. `{"p":0}` 또는 `{"p":1,"d":{..},"u":{..},"m":중첩 객체 있음,"e":end,"c":closeStart,"o":openEnd}`(위치는 머리 글 기준 UTF-16)
pub fn fm_read(head: &str, crlf: bool, lenient: bool) -> Out {
    let fm = frontmatter::read_head(head, 0, crlf, lenient).map_err(|e| fmerr(&e))?;
    if !fm.present {
        return Ok("{\"p\":0}".to_string());
    }
    let mut out = String::with_capacity(head.len() + 64);
    out.push_str("{\"p\":1,\"d\":{");
    let mut nested = false;
    for (i, (k, v)) in fm.data.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        quote(k, &mut out);
        out.push(':');
        write_json(v, &mut out);
        nested |= has_map(v);
    }
    out.push_str("},\"u\":{");
    for (i, (k, m)) in fm.unsupported.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        quote(k, &mut out);
        out.push(':');
        quote(m, &mut out);
    }
    out.push_str(&format!("}},\"m\":{},\"e\":{},\"c\":{},\"o\":{}}}", u8::from(nested), fm.pos16[0], fm.pos16[1], fm.pos16[2]));
    Ok(out)
}

pub fn fm_update(text: &str, key: &str, value_json: &str) -> Out {
    let v = value_in(value_json)?;
    frontmatter::update_frontmatter(text, key, &v).map_err(|e| fmerr(&e))
}

pub fn fm_rename(text: &str, from: &str, to: &str) -> Out {
    frontmatter::rename_key(text, from, to).map_err(|e| fmerr(&e))
}

// ---------- 속성 ----------

/// `{"p":머리말 있음,"e":오류 글|null,"m":중첩 객체 있음,"i":[{"k":키,"v":값(못 읽은 키는 없음),"s":못 읽은 까닭|null}]}`
pub fn props_list(text: &str) -> String {
    let l = propyaml::list_props(text);
    let mut out = format!("{{\"p\":{},\"e\":", u8::from(l.present));
    match &l.error {
        Some(m) => quote(m, &mut out),
        None => out.push_str("null"),
    }
    let mut nested = false;
    let mut items = String::new();
    for (n, it) in l.items.iter().enumerate() {
        if n > 0 {
            items.push(',');
        }
        items.push_str("{\"k\":");
        quote(&it.key, &mut items);
        if let Some(v) = &it.value {
            items.push_str(",\"v\":");
            write_json(v, &mut items);
            nested |= has_map(v);
        }
        items.push_str(",\"s\":");
        match &it.unsupported {
            Some(m) => quote(m, &mut items),
            None => items.push_str("null"),
        }
        items.push('}');
    }
    out.push_str(&format!(",\"m\":{},\"i\":[{items}]}}", u8::from(nested)));
    out
}

pub fn props_set(text: &str, key: &str, value_json: &str) -> Out {
    let v = value_in(value_json)?;
    propyaml::set_prop(text, key, &v).map_err(|e| fmerr(&e))
}

pub fn props_remove(text: &str, key: &str) -> Out {
    propyaml::remove_prop(text, key).map_err(|e| fmerr(&e))
}

pub fn props_move(text: &str, key: &str, target: &str, after: bool) -> Out {
    propyaml::move_prop(text, key, target, after).map_err(|e| fmerr(&e))
}

pub fn props_encode_scalar(value_json: &str, prev: &str, flow: bool) -> Out {
    let v = value_in(value_json)?;
    propyaml::encode_scalar(&v, prev, flow).map_err(|e| fmerr(&e))
}
