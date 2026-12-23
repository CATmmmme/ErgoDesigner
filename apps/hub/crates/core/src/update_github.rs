//! GitHub 릴리스에서 새 판 찾기·받기 — 공개 저장소의 최신 릴리스를 인증 없이 읽는다. 무엇을 새 판으로 볼지는 폴더 확인과 같은 [`crate::update_check::pick`] 이 정한다.
//!
//! - 확인([`check`])은 릴리스 정보만 읽는다. 파일은 [`fetch`] 가 받고, 크기·sha256(릴리스가 알려 준 `digest`)이 다르면 버린다.
//!   zip 안(update.json)의 검증은 폴더에서 가져온 zip 과 같이 부르는 쪽이 한다.
//! - 보내는 것은 `User-Agent: <배포 이름>/<판>` 뿐이다. 받는 주소는 되돌림까지 [`allowed`] 를 거친다.
//! - 주소는 [`GITHUB`] 하나이고 설정·환경변수로 바꿀 수 없다. 시험만 안쪽 함수에 다른 [`Net`] 을 넘긴다.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::update::{self as U, Inspect};
use crate::update_check::{self as UC, CheckOpts, CheckResult};

struct Net<'a> {
    latest: &'a str,
    allow: fn(&str) -> bool,
    /// 확인 하나의 전체 상한
    check: Duration,
    /// 받는 중 연결·읽기 한 번이 멈춰 있을 수 있는 시간
    stall: Duration,
}

const GITHUB: Net<'static> = Net {
    latest: "https://api.github.com/repos/CATmmmme/ErgoDesigner/releases/latest",
    allow: allowed,
    check: Duration::from_secs(UC::TIMEOUT_SEC as u64),
    stall: Duration::from_secs(30),
};
/// 받기 전체 상한 — 조금씩만 흘려보내는 연결에 끝없이 매이지 않게
const DOWNLOAD_MAX: Duration = Duration::from_secs(30 * 60);
const MAX_HOPS: usize = 5;

struct Asset {
    name: String,
    url: String,
    size: u64,
    /// `sha256:<16진수>` — 옛 릴리스에는 없을 수 있다
    digest: Option<String>,
}

/// 최신 릴리스 확인(예외 없음). 새 판이면 `path` 는 받을 주소다.
pub fn check(o: &CheckOpts) -> CheckResult {
    check_at(&GITHUB, o)
}

/// 확인에서 찾은 판 `version` 의 zip 을 새 임시 폴더에 받는다(다 쓰면 부르는 쪽이 그 폴더를 지운다). 실패하면 남기는 것이 없다.
pub fn fetch(version: &str, o: &CheckOpts) -> Result<PathBuf, String> {
    fetch_at(&GITHUB, version, o)
}

/// 최신 릴리스에 올라 있는 첨부 파일의 (이름, 크기) 목록 — 받지 않는다. 판 번호가 이름에 든 따로 올린 파일(에르고캐드플러그인 `ergo-cad-plugin-<판>.zip`)을 찾을 때 쓴다.
pub fn asset_list(o: &CheckOpts) -> Result<Vec<(String, u64)>, String> {
    asset_list_at(&GITHUB, o)
}

fn asset_list_at(net: &Net, o: &CheckOpts) -> Result<Vec<(String, u64)>, String> {
    Ok(latest(net, o)?.into_iter().map(|a| (a.name, a.size)).collect())
}

/// 최신 릴리스에 따로 올린 파일 `name` 을 [`fetch`] 처럼 받는다. 릴리스에 그 파일이 없으면 `None`.
pub fn fetch_asset(name: &str, o: &CheckOpts) -> Result<Option<PathBuf>, String> {
    fetch_asset_at(&GITHUB, name, o)
}

fn fetch_asset_at(net: &Net, name: &str, o: &CheckOpts) -> Result<Option<PathBuf>, String> {
    latest(net, o)?.iter().find(|a| a.name == name).map(|a| to_temp(net, a, o)).transpose()
}

fn check_at(net: &Net, o: &CheckOpts) -> CheckResult {
    match latest(net, o) {
        Ok(assets) => judge(&assets, o),
        Err(message) => CheckResult { status: "error".into(), message, current: o.current.clone(), ..Default::default() },
    }
}

fn judge(assets: &[Asset], o: &CheckOpts) -> CheckResult {
    let items: Vec<UC::DirItem> = assets.iter().map(|a| (a.name.clone(), PathBuf::from(&a.url), true)).collect();
    let cands = UC::list_candidates(Path::new(""), &o.app.pack, Some(&move |_| Ok(items.clone()))).unwrap_or_default();
    // 아직 받지 않아 zip 안을 볼 수 없다 — 이름의 판만 믿고 고르고, 안의 검증은 받은 뒤에 한다
    let pat = UC::zip_pattern(&o.app.pack);
    let by_name = move |p: &Path, cur: &str| {
        let version = p.file_name().and_then(|n| pat.captures(&n.to_string_lossy()).map(|m| m[1].to_string())).unwrap_or_default();
        Inspect { is_update: true, ok: true, compare: U::compare_versions(&version, cur).map(str::to_string), version, ..Default::default() }
    };
    let o = CheckOpts { inspect: Some(Arc::new(by_name)), ..o.clone() };
    let out = CheckResult { current: o.current.clone(), ..Default::default() };
    CheckResult { info: None, ..UC::pick(out, cands, &o, "GitHub") }
}

fn fetch_at(net: &Net, version: &str, o: &CheckOpts) -> Result<PathBuf, String> {
    // 주소·크기·sha256 은 화면이 건네는 값이 아니라 GitHub 에서 다시 읽은 것을 쓴다
    let pat = UC::zip_pattern(&o.app.pack);
    let asset = latest(net, o)?.into_iter().find(|a| pat.captures(&a.name).is_some_and(|m| &m[1] == version));
    let asset = asset.ok_or("그 사이 GitHub 의 최신 판이 바뀌었습니다. [지금 확인]을 다시 눌러 주세요.")?;
    to_temp(net, &asset, o)
}

/// 새 임시 폴더에 받는다 — 실패하면 그 폴더까지 치운다
fn to_temp(net: &Net, asset: &Asset, o: &CheckOpts) -> Result<PathBuf, String> {
    let dir = UC::new_temp_dir().map_err(|e| format!("임시 폴더를 만들지 못했습니다: {e}"))?;
    let dst = dir.join(&asset.name);
    match download(net, asset, &dst, o) {
        Ok(()) => Ok(dst),
        Err(e) => {
            let _ = fs::remove_dir_all(&dir);
            Err(e)
        }
    }
}

fn agent(net: &Net, total: Duration, o: &CheckOpts) -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(format!("{}/{}", o.app.pack, o.current))
        .timeout_global(Some(total))
        .timeout_resolve(Some(net.stall))
        .timeout_connect(Some(net.stall))
        .timeout_per_read(Some(net.stall))
        .http_status_as_error(false)
        .max_redirects(0) // 되돌림은 주소를 확인하며 `download` 가 따라간다
        .proxy(None) // 환경변수(HTTPS_PROXY 등)로 길이 바뀌지 않게
        .build()
        .into()
}

fn latest(net: &Net, o: &CheckOpts) -> Result<Vec<Asset>, String> {
    let mut r = agent(net, net.check, o).get(net.latest).call().map_err(net_text)?;
    match r.status().as_u16() {
        200 => parse_assets(&r.body_mut().read_to_vec().map_err(net_text)?),
        s => Err(status_text(s)),
    }
}

/// 릴리스 응답(JSON)의 첨부 파일. 이름·주소·크기가 없는 것은 뺀다.
fn parse_assets(body: &[u8]) -> Result<Vec<Asset>, String> {
    let v: Value = serde_json::from_slice(body).unwrap_or_default();
    let list = v["assets"].as_array().ok_or("GitHub 의 답을 읽지 못했습니다(릴리스 정보가 아닙니다)")?;
    let one = |a: &Value| {
        let text = |k: &str| a[k].as_str().map(str::to_string);
        Some(Asset { name: text("name")?, url: text("browser_download_url")?, size: a["size"].as_u64()?, digest: text("digest") })
    };
    Ok(list.iter().filter_map(one).collect())
}

/// https 이고 호스트가 github.com 또는 *.githubusercontent.com 인가(사용자 정보·포트가 붙은 주소는 받지 않는다)
fn allowed(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else { return false };
    let host = uri.authority().map(|a| a.as_str().to_ascii_lowercase()).unwrap_or_default();
    uri.scheme_str() == Some("https") && !host.contains(['@', ':']) && (host == "github.com" || host.ends_with(".githubusercontent.com"))
}

fn download(net: &Net, asset: &Asset, dst: &Path, o: &CheckOpts) -> Result<(), String> {
    let agent = agent(net, DOWNLOAD_MAX, o);
    let mut url = asset.url.clone();
    for _ in 0..=MAX_HOPS {
        if !(net.allow)(&url) {
            return Err("GitHub 가 아닌 주소로 이어져 받지 않았습니다.".into());
        }
        let mut r = agent.get(&url).call().map_err(net_text)?;
        match r.status().as_u16() {
            200 => return save(r.body_mut().as_reader(), asset, dst),
            301 | 302 | 303 | 307 | 308 => url = r.headers().get("Location").and_then(|v| v.to_str().ok()).unwrap_or_default().to_string(),
            s => return Err(status_text(s)),
        }
    }
    Err("GitHub 의 주소가 너무 여러 번 바뀌어 받지 않았습니다.".into())
}

/// 받으면서 크기·sha256 을 재고 릴리스가 알려 준 값과 맞춰 본다
fn save(src: impl Read, asset: &Asset, dst: &Path) -> Result<(), String> {
    let disk = |e: std::io::Error| format!("받은 파일을 쓰지 못했습니다: {e}");
    let mut src = src.take(asset.size.saturating_add(1)); // 알려 준 크기보다 큰 것을 끝까지 받지 않는다
    let mut out = fs::File::create(dst).map_err(disk)?;
    let (mut h, mut n, mut buf) = (Sha256::new(), 0u64, vec![0u8; 1 << 16]);
    loop {
        let k = src.read(&mut buf).map_err(|e| format!("받는 중에 끊겼습니다. 다시 누르면 처음부터 받습니다({e})."))?;
        if k == 0 {
            break;
        }
        h.update(&buf[..k]);
        out.write_all(&buf[..k]).map_err(disk)?;
        n += k as u64;
    }
    if n != asset.size {
        return Err("받은 파일의 크기가 GitHub 가 알려 준 것과 달라 버렸습니다.".into());
    }
    let got = format!("sha256:{}", U::hex(&h.finalize()));
    if asset.digest.as_ref().is_some_and(|d| !d.eq_ignore_ascii_case(&got)) {
        return Err("받은 파일의 내용(sha256)이 GitHub 가 알려 준 것과 달라 버렸습니다.".into());
    }
    Ok(())
}

fn status_text(status: u16) -> String {
    match status {
        404 => "GitHub 에서 받을 수 있는 릴리스를 찾지 못했습니다(404)".into(),
        403 | 429 => format!("GitHub 가 요청을 받아 주지 않았습니다({status}, 횟수 제한일 수 있음) — 한 시간쯤 뒤에 다시 해 주세요"),
        _ => format!("GitHub 가 오류를 돌려주었습니다({status})"),
    }
}

fn net_text(e: ureq::Error) -> String {
    let why = e.to_string();
    if matches!(e, ureq::Error::Timeout(_)) {
        "GitHub 가 제때 답하지 않았습니다(시간 초과)".into()
    } else if why.contains("certificate") {
        format!("GitHub 의 인증서를 믿을 수 없어 연결하지 않았습니다 — 보안 프로그램이 인증서를 바꾸는 곳일 수 있습니다({why})")
    } else {
        format!("GitHub 에 연결하지 못했습니다 — 인터넷 연결을 확인해 주세요({why})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread::JoinHandle;

    /// 실제 `releases/latest` 응답의 꼴(키 이름·형 그대로, 값은 지어낸 것)
    const RELEASE: &str = r#"{
      "url": "https://api.github.com/repos/CATmmmme/ErgoDesigner/releases/1", "html_url": "https://github.com/CATmmmme/ErgoDesigner/releases/tag/v0.1.4",
      "id": 1, "node_id": "RE_x", "tag_name": "v0.1.4", "target_commitish": "main", "name": "0.1.4", "draft": false, "immutable": false, "prerelease": false,
      "created_at": "2026-12-10T22:00:00Z", "updated_at": "2026-12-10T22:12:50Z", "published_at": "2026-12-10T22:12:50Z",
      "assets": [
        {"url": "https://api.github.com/repos/CATmmmme/ErgoDesigner/releases/assets/10", "id": 10, "node_id": "RA_x", "name": "blink-v1.zip", "label": null,
         "content_type": "application/zip", "state": "uploaded", "size": 5, "digest": null, "download_count": 0,
         "browser_download_url": "https://github.com/CATmmmme/ErgoDesigner/releases/download/v0.1.4/blink-v1.zip"},
        {"url": "https://api.github.com/repos/CATmmmme/ErgoDesigner/releases/assets/11", "id": 11, "node_id": "RA_y", "name": "ErgoDesigner-0.1.4.zip", "label": "",
         "content_type": "application/zip", "state": "uploaded", "size": 1971,
         "digest": "sha256:2c8e0db538feb4f30477e1b160738de183f792a881cc646f07f2de64d1d244e7", "download_count": 3,
         "browser_download_url": "https://github.com/CATmmmme/ErgoDesigner/releases/download/v0.1.4/ErgoDesigner-0.1.4.zip"}
      ],
      "tarball_url": "https://api.github.com/repos/CATmmmme/ErgoDesigner/tarball/v0.1.4", "body": "내역"
    }"#;

    fn opts(current: &str) -> CheckOpts {
        CheckOpts::new(current, crate::appinfo::AppProfile { name: "ErgoDesigner".into(), pack: "ErgoDesigner".into(), ..crate::appinfo::drawbom() })
    }

    fn local(url: &str) -> bool {
        url.starts_with("http://127.0.0.1:")
    }

    fn net(latest: &str) -> Net<'_> {
        Net { latest, allow: local, check: Duration::from_secs(10), stall: Duration::from_secs(10) }
    }

    /// 빈 답(아래 `serve` 의 2초 멈춤)보다 먼저 포기하는 설정
    fn impatient(latest: &str) -> Net<'_> {
        Net { check: Duration::from_millis(300), stall: Duration::from_millis(300), ..net(latest) }
    }

    fn reply(status: &str, headers: &str, body: &[u8]) -> Vec<u8> {
        [format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n", body.len()).as_bytes(), body].concat()
    }

    /// 127.0.0.1 서버 — 연결마다 답 하나를 차례로 주고 받은 요청을 모은다. 빈 답은 '느린 서버'(한동안 아무것도 안 보냄)
    fn serve(replies: impl FnOnce(&str) -> Vec<Vec<u8>>) -> (String, JoinHandle<Vec<String>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let list = replies(&base);
        let h = std::thread::spawn(move || {
            let one = |r: Vec<u8>| {
                let (mut s, _) = l.accept().unwrap();
                let (mut req, mut b) = (vec![], [0u8; 1024]);
                while !req.ends_with(b"\r\n\r\n") {
                    match s.read(&mut b).unwrap() {
                        0 => break,
                        n => req.extend_from_slice(&b[..n]),
                    }
                }
                if r.is_empty() {
                    std::thread::sleep(Duration::from_secs(2));
                }
                let _ = s.write_all(&r);
                String::from_utf8_lossy(&req).into_owned()
            };
            list.into_iter().map(one).collect()
        });
        (base, h)
    }

    fn asset(url: String, body: &[u8]) -> Asset {
        Asset { name: "ErgoDesigner-0.1.4.zip".into(), url, size: body.len() as u64, digest: Some(format!("sha256:{}", U::hex(&Sha256::digest(body)))) }
    }

    #[test]
    fn golden_release_gives_new_same_older_and_skipped() {
        let assets = parse_assets(RELEASE.as_bytes()).unwrap();
        let run = |cur: &str, skip: &str, allow_same: bool| judge(&assets, &CheckOpts { skip: skip.into(), allow_same, ..opts(cur) });
        let r = run("0.1.3", "", false);
        assert_eq!((r.status.as_str(), r.version.as_str(), r.current.as_str()), ("new", "0.1.4", "0.1.3"));
        assert_eq!(r.path, "https://github.com/CATmmmme/ErgoDesigner/releases/download/v0.1.4/ErgoDesigner-0.1.4.zip");
        assert!(r.info.is_none(), "아직 zip 을 검증하지 않았다");
        assert_eq!(run("0.1.3", "0.1.4", false).status, "skipped");
        assert_eq!(run("0.1.4", "", false).status, "latest");
        let same = run("0.1.4", "", true);
        assert_eq!((same.status.as_str(), same.version.as_str()), ("same", "0.1.4"));
        assert!(same.message.contains("GitHub에 있습니다"), "{}", same.message);
        assert_eq!(run("0.2.0", "", true).status, "latest", "낮은 판은 권하지 않는다");
    }

    /// 같은 파일 이름이면 폴더 확인과 같은 판정이 나온다
    #[test]
    fn regression_github_and_folder_judge_alike() {
        let assets = parse_assets(RELEASE.as_bytes()).unwrap();
        for (cur, skip, allow_same) in [("0.1.3", "", false), ("0.1.3", "0.1.4", false), ("0.1.4", "", false), ("0.1.4", "", true), ("0.2.0", "", true)] {
            let mut o = CheckOpts { skip: skip.into(), allow_same, ..opts(cur) };
            let g = judge(&assets, &o);
            o.lister = Some(Arc::new(|_: &Path| Ok(vec![("blink-v1.zip".into(), "/d/blink-v1.zip".into(), true), ("ErgoDesigner-0.1.4.zip".into(), "/d/ErgoDesigner-0.1.4.zip".into(), true)])));
            o.inspect = Some(Arc::new(|_: &Path, c: &str| Inspect { is_update: true, ok: true, version: "0.1.4".into(), compare: U::compare_versions("0.1.4", c).map(str::to_string), ..Default::default() }));
            let f = UC::check_folder("/d", &o);
            assert_eq!((&g.status, &g.version, &g.current, &g.ignored), (&f.status, &f.version, &f.current, &f.ignored), "{cur} {skip} {allow_same}");
            assert_eq!(g.message, f.message.replace("폴더", "GitHub"));
        }
    }

    #[test]
    fn edge_no_asset_or_other_names() {
        assert_eq!(judge(&[], &opts("0.1.3")).status, "none");
        let a = |name: &str| Asset { name: name.into(), url: format!("https://github.com/x/{name}"), size: 1, digest: None };
        let others = ["ErgoHub-9.9.9.zip", "ErgoDesigner-9.9.9.zip.sig", "ErgoDesigner-setup-9.9.9.zip", "ErgoDesigner-9.9.9-beta.zip", "blink-v1.zip"].map(a);
        assert_eq!(judge(&others, &opts("0.1.3")).status, "none");
        // 이름·주소·크기 중 하나라도 없는 첨부는 없는 것으로 본다
        assert!(parse_assets(br#"{"assets":[{"name":"ErgoDesigner-9.9.9.zip","size":1},{"browser_download_url":"x"},3]}"#).unwrap().is_empty());
    }

    #[test]
    fn edge_broken_json_is_an_error() {
        for body in ["", "{", "<html>로그인</html>", "[]", "{\"assets\": 3}"] {
            assert!(parse_assets(body.as_bytes()).is_err(), "{body}");
        }
    }

    #[test]
    fn edge_only_github_hosts_over_https() {
        for ok in ["https://github.com/a/b.zip", "https://GitHub.com/a", "https://release-assets.githubusercontent.com/x?sig=1", "https://objects.githubusercontent.com/x"] {
            assert!(allowed(ok), "{ok}");
        }
        for bad in ["", "/a/b.zip", "http://github.com/a", "https://github.com.evil.example/a", "https://evilgithub.com/a", "https://githubusercontent.com.evil.example/", "https://evilgithubusercontent.com/", "https://github.com@evil.example/", "https://github.com:8443/a", "https://evil.example/github.com", "http://127.0.0.1:1/"] {
            assert!(!allowed(bad), "{bad}");
        }
        assert!(GITHUB.latest.starts_with("https://api.github.com/") && (GITHUB.allow)("https://github.com/") && !(GITHUB.allow)("http://127.0.0.1:1/"));
    }

    #[test]
    fn edge_check_failures_are_short_reasons() {
        for (status, want) in [("404 Not Found", "404"), ("403 Forbidden", "횟수 제한"), ("429 Too Many Requests", "횟수 제한"), ("500 Oops", "500"), ("301 Moved", "301")] {
            let (base, _) = serve(|_| vec![reply(status, "", b"{}")]);
            let r = check_at(&net(&base), &opts("0.1.3"));
            assert_eq!((r.status.as_str(), r.version.as_str()), ("error", ""), "{status}");
            assert!(r.message.contains(want), "{status}: {}", r.message);
        }
        // 느림 — 상한에서 끝난다
        let (base, _) = serve(|_| vec![vec![]]);
        let t = std::time::Instant::now();
        let r = check_at(&impatient(&base), &opts("0.1.3"));
        assert!(r.status == "error" && r.message.contains("시간 초과"), "{}", r.message);
        assert!(t.elapsed() < Duration::from_millis(1800));
        // 끊김 — 받는 이가 없는 포트
        let gone = { let l = TcpListener::bind("127.0.0.1:0").unwrap(); format!("http://{}", l.local_addr().unwrap()) };
        let r = check_at(&net(&gone), &opts("0.1.3"));
        assert!(r.status == "error" && r.message.contains("연결하지 못했습니다"), "{}", r.message);
    }

    /// 확인은 정보만 읽고(요청 하나), 사용자·PC 를 알 수 있는 값을 보내지 않는다
    #[test]
    fn edge_check_sends_only_the_app_version() {
        let (base, h) = serve(|_| vec![reply("200 OK", "", RELEASE.as_bytes())]);
        assert_eq!(check_at(&net(&format!("{base}/latest")), &opts("0.1.3")).status, "new");
        let reqs = h.join().unwrap();
        let mut lines = reqs[0].trim_end().lines();
        assert_eq!(lines.next(), Some("GET /latest HTTP/1.1"));
        for l in lines {
            let (k, v) = l.split_once(':').unwrap();
            match k.to_ascii_lowercase().as_str() {
                "user-agent" => assert_eq!(v.trim(), "ErgoDesigner/0.1.3"),
                "host" | "accept" | "accept-encoding" | "connection" => {}
                other => panic!("보내지 않기로 한 머리글: {other}"),
            }
        }
    }

    #[test]
    fn edge_download_follows_allowed_redirects_only() {
        let d = tempfile::tempdir().unwrap();
        let (dst, body) = (d.path().join("a.zip"), b"zip bytes".as_slice());
        let (base, h) = serve(|b| vec![reply("302 Found", &format!("Location: {b}/real\r\n"), b""), reply("200 OK", "", body)]);
        download(&net(""), &asset(format!("{base}/a"), body), &dst, &opts("0.1.3")).unwrap();
        assert_eq!(fs::read(&dst).unwrap(), body);
        assert!(h.join().unwrap()[1].starts_with("GET /real "));

        for to in ["Location: http://localhost:1/x\r\n", "Location: /relative\r\n", ""] {
            let (base, _) = serve(|_| vec![reply("302 Found", to, b"")]);
            let e = download(&net(""), &asset(base, body), &dst, &opts("0.1.3")).unwrap_err();
            assert!(e.contains("GitHub 가 아닌 주소"), "{to}: {e}");
        }
        let (base, _) = serve(|b| (0..=MAX_HOPS).map(|_| reply("302 Found", &format!("Location: {b}/again\r\n"), b"")).collect());
        assert!(download(&net(""), &asset(base, body), &dst, &opts("0.1.3")).unwrap_err().contains("여러 번"));
        assert!(download(&GITHUB, &asset("http://127.0.0.1:1/a".into(), body), &dst, &opts("0.1.3")).unwrap_err().contains("GitHub 가 아닌 주소"));
    }

    #[test]
    fn edge_download_rejects_wrong_size_sha_and_cut_or_slow_transfers() {
        let d = tempfile::tempdir().unwrap();
        let (dst, body) = (d.path().join("a.zip"), b"zip bytes".as_slice());
        let run = |answer: Vec<u8>, change: &dyn Fn(&mut Asset)| {
            let wait = if answer.is_empty() { impatient("") } else { net("") };
            let (base, _) = serve(|_| vec![answer]);
            let mut a = asset(base, body);
            change(&mut a);
            download(&wait, &a, &dst, &opts("0.1.3"))
        };
        let full = || reply("200 OK", "", body);
        assert!(run(full(), &|a| a.size += 1).unwrap_err().contains("크기"));
        assert!(run(full(), &|a| a.size -= 1).unwrap_err().contains("크기"));
        assert!(run(full(), &|a| a.digest = Some(format!("sha256:{}", "0".repeat(64)))).unwrap_err().contains("sha256"));
        assert!(run(full(), &|a| a.digest = None).is_ok(), "digest 가 없으면 zip 안 검증에 맡긴다");
        let mut cut = full();
        cut.truncate(cut.len() - 4);
        assert!(run(cut, &|_| {}).unwrap_err().contains("끊겼습니다"));
        assert!(run(vec![], &|_| {}).unwrap_err().contains("시간 초과"));
        assert!(run(reply("404 Not Found", "", b""), &|_| {}).unwrap_err().contains("404"));
    }

    /// 받기는 새 임시 폴더를 쓰고, 실패하면 그 폴더까지 치운다
    #[test]
    fn edge_fetch_leaves_nothing_behind_on_failure() {
        let mine = format!("drawbom_update_dl_{}_", std::process::id());
        let dirs = || fs::read_dir(std::env::temp_dir()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&mine)).count();
        let body = b"zip bytes".as_slice();
        let release = |base: &str, size: usize| reply("200 OK", "", format!(r#"{{"assets":[{{"name":"ErgoDesigner-0.1.4.zip","browser_download_url":"{base}/f","size":{size},"digest":null}}]}}"#).as_bytes());
        let before = dirs();

        let (base, _) = serve(|b| vec![release(b, 1), reply("200 OK", "", body)]);
        assert!(fetch_at(&net(&base), "0.1.4", &opts("0.1.3")).unwrap_err().contains("크기"));
        let (base, _) = serve(|b| vec![release(b, body.len())]);
        assert!(fetch_at(&net(&base), "0.1.5", &opts("0.1.3")).unwrap_err().contains("바뀌었습니다"), "확인한 판과 다르면 받지 않는다");
        assert_eq!(dirs(), before);

        let (base, _) = serve(|b| vec![release(b, body.len()), reply("200 OK", "", body)]);
        let p = fetch_at(&net(&base), "0.1.4", &opts("0.1.3")).unwrap();
        assert_eq!((p.file_name().unwrap().to_str().unwrap(), fs::read(&p).unwrap().as_slice()), ("ErgoDesigner-0.1.4.zip", body));
        fs::remove_dir_all(p.parent().unwrap()).unwrap();

        // 따로 올린 파일: 이름이 맞으면 받고, 릴리스에 없으면 오류가 아니라 None(더 묻지 않는다)
        let (base, h) = serve(|b| vec![release(b, body.len()), reply("200 OK", "", body)]);
        let p = fetch_asset_at(&net(&base), "ErgoDesigner-0.1.4.zip", &opts("0.1.4")).unwrap().unwrap();
        assert_eq!((fs::read(&p).unwrap().as_slice(), h.join().unwrap().len()), (body, 2));
        fs::remove_dir_all(p.parent().unwrap()).unwrap();
        let (base, h) = serve(|b| vec![release(b, body.len())]);
        assert_eq!(fetch_asset_at(&net(&base), "ergo-model-blink-v1.zip", &opts("0.1.4")), Ok(None));
        assert_eq!((h.join().unwrap().len(), dirs()), (1, before));
    }

    /// 최신 릴리스의 첨부 목록(이름·크기)만 읽는다 — 받지 않는다(요청 한 번). 응답이 릴리스가 아니면 오류.
    #[test]
    fn asset_list_reads_names_and_sizes_without_downloading() {
        let (base, h) = serve(|_| vec![reply("200 OK", "", RELEASE.as_bytes())]);
        let list = asset_list_at(&net(&base), &opts("0.1.4")).unwrap();
        assert_eq!(list, vec![("blink-v1.zip".to_string(), 5), ("ErgoDesigner-0.1.4.zip".to_string(), 1971)]);
        assert_eq!(h.join().unwrap().len(), 1);
        let (base, _) = serve(|_| vec![reply("200 OK", "", b"{}")]);
        assert!(asset_list_at(&net(&base), &opts("0.1.4")).unwrap_err().contains("릴리스 정보가 아닙니다"));
        let (base, _) = serve(|_| vec![reply("404 Not Found", "", b"")]);
        assert!(asset_list_at(&net(&base), &opts("0.1.4")).unwrap_err().contains("404"));
    }
}
