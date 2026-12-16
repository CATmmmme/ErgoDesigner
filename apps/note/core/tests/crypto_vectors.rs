//! 옛 JS 판(web/js/vaultcrypto.js)이 만든 정답표(tests/vectors/crypto.json)와의 호환 시험.
//! Rust 판이 ① 같은 암호·소금에서 같은 키를 도출하고 ② JS 판이 만든 암호문을 풀고 ③ 같은 IV 로 바이트까지 같은 암호문을 만든다.
//! 정답표는 `node tests/js/crypto_vectors.test.mjs --write` 로만 다시 쓴다(옛 JS 구현이 만든다).
#![cfg(feature = "aead")]

use ergo_note_core::crypto::*;
use ergo_note_core::scrypt::{scrypt, sha256, to_hex};
use serde_json::Value;

fn vectors() -> Value {
    serde_json::from_str(include_str!("vectors/crypto.json")).expect("정답표를 읽는다")
}

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("16진")).collect()
}

fn b64(s: &str) -> Vec<u8> {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.decode(s).expect("base64")
}

fn kdf(v: &Value) -> Kdf {
    Kdf { name: v["name"].as_str().unwrap().to_string(), n: v["N"].as_u64().unwrap(), r: v["r"].as_u64().unwrap(), p: v["p"].as_u64().unwrap() }
}

fn header(v: &Value) -> Header {
    Header { salt: b64(v["salt"].as_str().unwrap()), check: b64(v["check"].as_str().unwrap()), kdf: kdf(&v["kdf"]) }
}

fn nonce(hex: &str) -> [u8; 12] {
    unhex(hex).try_into().expect("IV 12바이트")
}

#[test]
fn js_vectors_decrypt_and_rebuild_byte_for_byte() {
    let v = vectors();
    for c in v["cases"].as_array().unwrap() {
        let pw = c["password"].as_str().unwrap();
        let k = kdf(&c["kdf"]);
        let h = header(&c["header"]);
        // ① 키 도출(NFKC 포함): scrypt 64바이트가 JS 와 같다
        let raw = scrypt(normalize_password(pw).as_bytes(), &h.salt, k.n as f64, k.r as f64, k.p as f64, 64.0).unwrap();
        assert_eq!(to_hex(&raw), c["derived_hex"].as_str().unwrap(), "{pw}");
        // ② 머리: JS 가 만든 머리가 열리고, 같은 소금·IV 로 만든 머리가 바이트까지 같다
        let keys = open_vault_header(pw, &h).expect("JS 머리가 열린다");
        let iv: [u8; 12] = h.check[1..13].try_into().unwrap();
        let salt: [u8; 16] = h.salt.clone().try_into().unwrap();
        let (mine, _) = create_vault_header(pw, &salt, &iv, &k).unwrap();
        assert_eq!(mine, h, "머리 {pw}");
        assert_eq!(open_vault_header(&format!("{pw}x"), &h).err(), Some(CryptoError::WrongPassword));
        for p in c["paths"].as_array().unwrap() {
            assert_eq!(path_id(&keys, p["path"].as_str().unwrap()), p["id"].as_str().unwrap(), "경로 id {}", p["path"]);
        }
        for m in c["macs"].as_array().unwrap() {
            assert_eq!(content_mac(&keys, &unhex(m["data_hex"].as_str().unwrap())), m["mac"].as_str().unwrap());
        }
        for f in c["files"].as_array().unwrap() {
            let (id, plain, blob) = (f["id"].as_str().unwrap(), unhex(f["plain_hex"].as_str().unwrap()), unhex(f["blob_hex"].as_str().unwrap()));
            assert_eq!(decrypt_file(&keys, id, &blob).unwrap(), plain, "JS 암호문을 푼다");
            assert_eq!(encrypt_file(&keys, &nonce(f["iv_hex"].as_str().unwrap()), id, &plain), blob, "같은 IV 의 암호문이 바이트까지 같다");
        }
        for m in c["metas"].as_array().unwrap() {
            let (id, json, text) = (m["id"].as_str().unwrap(), m["json"].as_str().unwrap(), m["text"].as_str().unwrap());
            assert_eq!(decrypt_meta(&keys, id, text).unwrap(), json);
            assert_eq!(encrypt_meta(&keys, &nonce(m["iv_hex"].as_str().unwrap()), id, json), text);
        }
    }
}

#[test]
fn js_big_file_format_roundtrips_and_matches() {
    let v = &vectors()["big"];
    let keys = open_vault_header(v["password"].as_str().unwrap(), &header(&v["header"])).unwrap();
    let size = v["size"].as_u64().unwrap() as usize;
    let id = v["id"].as_str().unwrap();
    let plain: Vec<u8> = (0..size).map(|i| ((i * 31 + 7) & 255) as u8).collect();
    let ivs: Vec<[u8; 12]> = v["ivs_hex"].as_array().unwrap().iter().map(|x| nonce(x.as_str().unwrap())).collect();
    // 표식
    let mut mac = BigMac::default();
    let chunks: Vec<&[u8]> = plain.chunks(BIG_CHUNK).collect();
    for c in &chunks {
        mac.add(c);
    }
    assert_eq!(mac.done(&keys), v["mac"].as_str().unwrap());
    // 암호문: [판 2] + 조각마다 [IV][암호문+태그] — JS 판이 만든 것과 바이트까지 같다
    let mut cipher = vec![BIG_FORMAT];
    for (i, c) in chunks.iter().enumerate() {
        cipher.extend(encrypt_big_chunk(&keys, &ivs[i], id, i, i == chunks.len() - 1, c));
    }
    assert_eq!(cipher.len(), v["cipher_size"].as_u64().unwrap() as usize);
    assert_eq!(cipher.len(), big_cipher_size(size));
    assert_eq!(to_hex(&sha256(&cipher)), v["cipher_sha256"].as_str().unwrap());
    // 복호화
    assert_eq!(big_plain_size(cipher.len()), Some(size));
    let mut got = Vec::new();
    let mut at = 1;
    for i in 0..chunks.len() {
        let len = chunks[i].len() + 28;
        got.extend(decrypt_big_chunk(&keys, id, i, i == chunks.len() - 1, &cipher[at..at + len]).unwrap());
        at += len;
    }
    assert_eq!(got, plain);
}
