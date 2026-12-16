//! ErgoDesigner 라이브러리 진입점 — 안드로이드(Tauri 모바일)는 실행 파일이 아니라 `.so` 를 불러 쓴다(R0748 폰).
//! 데스크톱 껍데기는 그대로 main.rs(창 하나 + 탭마다 웹뷰). 폰은 `Window::add_child`(`cfg(desktop)`)가 없어 한 웹뷰 안 iframe 으로 앱을 담는다(`phone.rs`, 조사 B1).
//! `mod` 는 폰이 쓰는 것만 — 데스크톱 전용 모듈(탭·창 끌기·트레이·업데이트…)은 main.rs 에서만 선언한다. 같은 파일을 두 crate 가 각자 컴파일한다.
//! 찾기 부품(`embed`·`embed_src`·`phone_search`)은 데스크톱에서도 시험(`cargo test`)에 한해 이 crate 로 컴파일해 폰 쪽 논리를 데스크톱에서 돌려 본다.
#[cfg(any(mobile, test))]
#[allow(dead_code)] // 뜻 찾기 전체(미리 만들기·앱 안 찾기 …)는 데스크톱이 쓴다 — 폰은 모델 적재·색인·질의만 쓴다
mod embed;
#[cfg(any(mobile, test))]
#[allow(dead_code)]
mod embed_src;
#[cfg(any(mobile, test))]
#[allow(dead_code)] // 훑기·경로 검사는 폰(`phone.rs`)만 쓴다 — 시험 때는 데스크톱도 이 crate 로 컴파일한다
mod pad_docs;
#[cfg(any(mobile, test))]
#[allow(dead_code)]
mod phone_search;
#[cfg(any(mobile, test))]
mod phone_log;
#[cfg(any(mobile, test))]
mod settings_rows;
#[cfg(mobile)]
#[allow(dead_code)] // 데스크톱 막대 화면의 몫(`ColorState`·초점 처리)은 cfg(desktop) 로 막혀 있다
mod colors;
#[cfg(mobile)]
mod phone;
// 폰 시스템 파일 창(SAF)의 content:// 읽기·쓰기(R0748 폰 2단계) — 패드 플러그인 `Options::saf` 로 건넨다
#[cfg(target_os = "android")]
mod saf;
// 폰 동기화(R0739 4e) — 데스크톱 껍데기와 같은 파일을 `cfg(mobile)` 갈래로 한 번 더 컴파일한다(`main.rs` 에도 선언)
#[cfg(mobile)]
mod sync;
#[cfg(mobile)]
#[allow(dead_code)] // 볼트 상태 쪽 몫(`write_record` 등 데스크톱 `vault.rs` 가 쓰는 것)이 있다
mod vault_record;
#[cfg(mobile)]
#[allow(dead_code)] // 볼트 되돌리기·색 파일·보류 점은 데스크톱 몫
mod vault_settings;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(mobile)]
    phone::run();
}

#[cfg(test)]
#[path = "../phone_csp_inject.rs"]
mod phone_csp_inject;
#[cfg(test)]
mod phone_csp_tests {
    use serde_json::Value;
    use std::collections::{BTreeMap, BTreeSet};

    fn directives(csp: &str) -> BTreeMap<String, BTreeSet<String>> {
        csp.split(';').filter_map(|d| d.trim().split_once(' ').map(|(k, v)| (k.to_string(), v.split_whitespace().map(str::to_string).collect()))).collect()
    }

    /// 폰 문서별 CSP(phone-csp.json)는 데스크톱 탭 CSP 와 같은 값이고, 헤더 CSP(tauri.android.conf.json)는 그 모두를 품는 합집합이어야 한다(meta 는 좁히기만 되므로)
    #[test]
    fn phone_csp_equals_desktop_tab_csp_and_header_is_their_union() {
        let phone: Value = serde_json::from_str(include_str!("../phone-csp.json")).unwrap();
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(phone["pad"], ergo_pad_plugin::CSP);
        assert_eq!(phone["hub"], ergo_hub_plugin::CSP);
        assert_eq!(phone["note"], conf["app"]["security"]["csp"]);
        assert!(include_str!("../../apps/note/web/index.html").contains(phone["note"].as_str().unwrap()), "노트 화면 자기 meta CSP 가 phone-csp.json 과 다르다");
        let android: Value = serde_json::from_str(include_str!("../tauri.android.conf.json")).unwrap();
        let header = directives(android["app"]["security"]["csp"].as_str().unwrap());
        for app in ["note", "pad", "hub"] {
            for (name, sources) in directives(phone[app].as_str().unwrap()) {
                let wide = header.get(&name).unwrap_or_else(|| panic!("헤더 CSP 에 {name} 가 없다({app})"));
                assert!(sources.is_subset(wide), "{app} 의 {name} {sources:?} 가 헤더 {wide:?} 에 다 들어 있지 않다");
            }
        }
    }

    use crate::phone_csp_inject as inject;

    #[test]
    fn csp_meta_ignores_comments_and_checks_the_tag() {
        // 주석 안의 <head> 는 자리로 안 쓰고, 주석 안의 CSP meta 는 있는 것으로 안 센다
        let html = "<!doctype html>\n<!-- <head> 예시 -->\n<HEAD lang=x>\n<title>t</title>\n</head>";
        let out = inject::with_csp_meta(html, "default-src 'self'").unwrap().unwrap();
        assert!(inject::has_csp_meta(&out));
        assert!(out.find("Content-Security-Policy").unwrap() > out.find("<HEAD lang=x>").unwrap(), "meta 는 진짜 head 뒤에: {out}");
        assert!(!inject::has_csp_meta("<head><!-- <meta http-equiv=\"Content-Security-Policy\" content=\"x\"> --></head>"));
        // 이미 있으면(속성 순서·따옴표가 달라도) 그대로 둔다
        assert_eq!(inject::with_csp_meta("<head><meta content='a' HTTP-EQUIV='content-security-policy'></head>", "x").unwrap(), None);
        assert!(inject::with_csp_meta("<p>head 없음</p>", "x").is_err());
        assert!(inject::with_csp_meta("<header>머리글</header>", "x").is_err(), "<header> 를 <head> 로 읽지 않는다");
    }

    /// 안드로이드 빌드가 web-phone 으로 복사해 넣을 앱 화면 HTML 전부(노트·패드·허브 원본 web/)에 문서별 CSP meta 가 들어간다
    #[test]
    fn every_app_html_gets_csp_meta() {
        let phone: Value = serde_json::from_str(include_str!("../phone-csp.json")).unwrap();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut n = 0;
        for (app, dir) in [("note", "apps/note/web"), ("pad", "apps/pad/crates/pad-app/web"), ("hub", "apps/hub/web")] {
            let mut stack = vec![root.join(dir)];
            while let Some(d) = stack.pop() {
                for e in std::fs::read_dir(&d).unwrap() {
                    let p = e.unwrap().path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if p.extension().is_some_and(|x| x == "html") {
                        let html = std::fs::read_to_string(&p).unwrap();
                        let out = inject::with_csp_meta(&html, phone[app].as_str().unwrap()).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
                        assert!(inject::has_csp_meta(out.as_deref().unwrap_or(&html)), "{}", p.display());
                        n += 1;
                    }
                }
            }
        }
        assert!(n >= 8, "앱 html {n} 개만 찾음");
    }
}

/// 폰 껍데기 명령의 권한(ACL)이 세 곳에서 엇갈리지 않게 지킨다 — 소스 글을 읽어 본다(`phone.rs` 는 안드로이드에서만 컴파일돼 데스크톱 시험이 못 부른다).
/// 어긋나면 그 명령은 폰에서 늘 거절된다(`phone_search_warm` 이 그랬다, 결함 찾기 2회차).
#[cfg(test)]
mod phone_acl_tests {
    use std::collections::BTreeSet;

    /// `generate_handler![a, b, …]` 안의 이름
    fn handlers() -> BTreeSet<String> {
        let src = include_str!("phone.rs");
        let at = src.find("generate_handler![").expect("generate_handler! 가 있어야 한다") + "generate_handler![".len();
        let end = src[at..].find(']').unwrap();
        // 모듈 길(`crate::sync::sync_now`)로 적은 처리기는 끝 이름만 본다(권한·COMMANDS 는 명령 이름 그대로)
        src[at..at + end].split(',').map(|n| n.trim().rsplit("::").next().unwrap_or("").to_string()).filter(|n| !n.is_empty()).collect()
    }

    /// build.rs `COMMANDS` 의 이름
    fn build_commands() -> BTreeSet<String> {
        let src = include_str!("../build.rs");
        let at = src.find("const COMMANDS: &[&str] = &[").expect("COMMANDS 가 있어야 한다");
        let body = &src[at..at + src[at..].find("];").unwrap()];
        body.split('"').skip(1).step_by(2).map(str::to_string).collect()
    }

    /// capabilities/phone.json 의 `allow-<명령>`(우리 껍데기 권한) → 명령 이름
    fn phone_allowed() -> BTreeSet<String> {
        let json: serde_json::Value = serde_json::from_str(include_str!("../capabilities/phone.json")).unwrap();
        json["permissions"].as_array().unwrap().iter().filter_map(|p| p.as_str()).filter_map(|p| p.strip_prefix("allow-")).map(|c| c.replace('-', "_")).collect()
    }

    #[test]
    fn every_phone_handler_has_a_permission_and_a_build_command() {
        let (h, c, a) = (handlers(), build_commands(), phone_allowed());
        assert!(h.len() >= 8, "핸들러 읽기가 어긋났다: {h:?}");
        for name in &h {
            assert!(c.contains(name), "{name} 이 build.rs COMMANDS 에 없다(권한 파일이 안 만들어진다)");
            assert!(a.contains(name), "{name} 이 capabilities/phone.json 에 없다(폰에서 늘 거절된다)");
        }
        for name in &a {
            assert!(h.contains(name), "phone.json 의 allow-{name} 에 짝 핸들러가 없다");
        }
        // phone_* 이름은 폰 껍데기만 쓴다 — COMMANDS 에 있으면 핸들러도 있어야
        for name in c.iter().filter(|n| n.starts_with("phone_")) {
            assert!(h.contains(name), "COMMANDS 의 {name} 에 핸들러가 없다");
        }
    }

    /// 껍데기 `AndroidManifest.xml` 의 백업 끔 — `tauri android init` 이 매니페스트를 다시 쓰면 이 시험이 실패한다(허브 `android_manifest.rs` 와 같은 지킴, 결함 찾기 1회차 2번)
    #[test]
    fn android_backup_is_off_and_extraction_rules_exclude_everything() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("gen/android/app/src/main");
        let read = |rel: &str| std::fs::read_to_string(root.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        let m = read("AndroidManifest.xml");
        assert!(m.contains(r#"android:allowBackup="false""#), "allowBackup=false 가 있어야 한다");
        assert!(m.contains(r#"android:dataExtractionRules="@xml/data_extraction_rules""#), "안드로이드 12+ 의 클라우드 백업·기기 간 옮기기 규칙");
        assert!(m.contains(r#"android:fullBackupContent="false""#), "안드로이드 11 이하 전체 백업 규칙");
        let r = read("res/xml/data_extraction_rules.xml");
        for tag in ["cloud-backup", "device-transfer"] {
            assert!(r.contains(&format!("<{tag}")), "{tag} 절이 있어야 한다");
        }
        for domain in ["root", "file", "database", "sharedpref", "external"] {
            assert_eq!(r.matches(&format!(r#"<exclude domain="{domain}""#)).count(), 2, "{domain} 을 두 절 모두에서 뺀다");
        }
    }
}
