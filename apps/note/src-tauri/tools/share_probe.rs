// 노트 단독판과 같은 자료 폴더·출처를 쓰는 시험 도구(R0714) — `share-probe` 기능을 켠 때만 빌드한다(앱 빌드에는 안 들어간다).
// 단독판과 같은 설정(식별자 app.odyssey.notes·창·화면·플러그인)으로 창을 열고, 화면이 뜨면 시험 전용 IndexedDB(ergo-share-probe)·localStorage 에
// 값을 쓰거나(--write) 읽어서(--read) 결과를 --out 파일에 JSON 으로 남기고 끝낸다. ErgoDesigner 껍데기 `--bench --share-write/--share-read` 와 짝이다.
// 아래 SHARE_JS 는 ErgoDesigner shell/src/bench.rs 의 SHARE_JS 와 같은 글이다(두 저장소라 한 벌로 못 둔다 — 고치면 같이 고친다).
// `--hold` 를 주면 값을 남긴 뒤에도 안 끝나고 떠 있다(옛 단독판을 안 끄고 껍데기를 켠 경우를 만들려고, 끝낼 때는 죽인다).
// `--data-dir <폴더>` 를 주면 창의 웹뷰 자료 폴더를 그 폴더로 바꾼다(진짜 단독판 폴더에 시험 값을 안 쓰려고 — 껍데기 `--profile note=<같은 폴더>` 와 짝).
// 사용: cargo run --features share-probe --bin share_probe -- --write <값> --out <파일.json> [--hold] [--data-dir <폴더>]   (윈도는 WebView2Loader.dll 이 exe 옆에 있어야 한다)
use std::path::PathBuf;
use tauri::{webview::PageLoadEvent, AppHandle, Manager, State};

const SHARE_JS: &str = r#"(async () => {
  const T = %TOKEN%, MODE = "%MODE%";
  try {
    let idb = null;
    const dbs = (await indexedDB.databases()).map((d) => d.name);
    if (MODE !== "peek" || dbs.includes("ergo-share-probe")) {
      const db = await new Promise((ok, no) => { const q = indexedDB.open("ergo-share-probe", 1); q.onupgradeneeded = () => q.result.createObjectStore("kv"); q.onsuccess = () => ok(q.result); q.onerror = () => no(q.error); });
      if (MODE === "write") await new Promise((ok, no) => { const t = db.transaction("kv", "readwrite"); t.objectStore("kv").put(T, "marker"); t.oncomplete = ok; t.onerror = () => no(t.error); });
      idb = await new Promise((ok, no) => { const q = db.transaction("kv").objectStore("kv").get("marker"); q.onsuccess = () => ok(q.result ?? null); q.onerror = () => no(q.error); });
      db.close();
    }
    if (MODE === "write") localStorage.setItem("ergo-share-probe", T);
    window.__TAURI_INTERNALS__.invoke("probe_report", { data: { origin: location.origin, idb, ls: localStorage.getItem("ergo-share-probe"), dbs } });
  } catch (e) { window.__TAURI_INTERNALS__.invoke("probe_report", { data: { error: String(e), origin: location.origin } }); }
})();"#;

struct Out(PathBuf, bool);

#[tauri::command]
fn probe_report(app: AppHandle, out: State<Out>, data: serde_json::Value) {
    let _ = std::fs::write(&out.0, serde_json::to_string_pretty(&data).unwrap_or_default());
    if !out.1 {
        app.exit(0);
    }
}

fn main() {
    let mut mode = None;
    let mut token = String::new();
    let mut out = None;
    let mut hold = false;
    let mut data_dir = None;
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--write" | "--read" => {
                mode = Some(a.trim_start_matches("--").to_string());
                token = it.next().expect("값");
            }
            "--hold" => hold = true,
            "--data-dir" => data_dir = Some(PathBuf::from(it.next().expect("--data-dir 폴더"))),
            "--out" => out = Some(PathBuf::from(it.next().expect("--out 파일"))),
            _ => panic!("모르는 인자 {a}"),
        }
    }
    let (mode, out) = (mode.expect("--write 또는 --read"), out.expect("--out"));
    let js = SHARE_JS.replace("%TOKEN%", &serde_json::json!(token).to_string()).replace("%MODE%", &mode);
    // 창은 설정(tauri.conf.json)에서 읽되 `--data-dir` 가 있으면 우리가 만든다 — 설정의 `data_directory` 는 상대 경로만 받고(절대 경로는 무시되어 진짜 단독판 폴더를 열었다, 실측) 빌더는 절대 경로를 받는다.
    let mut ctx = tauri::generate_context!();
    if data_dir.is_some() {
        ctx.config_mut().app.windows[0].create = false;
    }
    // 플러그인은 올리지 않는다 — 이 시험은 식별자·자료 폴더·출처만 본다(page 가 부르는 plugin:note 는 거절돼도 상관없다)
    tauri::Builder::default()
        .manage(Out(out, hold))
        .invoke_handler(tauri::generate_handler![probe_report])
        .on_page_load(move |wv, p| {
            if p.event() == PageLoadEvent::Finished {
                let _ = wv.eval(&js);
            }
        })
        .setup(move |app| {
            if let Some(d) = data_dir {
                let cfg = app.config().app.windows[0].clone();
                tauri::WebviewWindowBuilder::from_config(app.handle(), &cfg)?.data_directory(d).build()?;
            }
            // 화면이 안 뜨거나 값이 안 오면 30초 뒤 실패로 끝낸다(종료 코드 3)
            let h = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(30));
                if h.try_state::<Out>().is_some_and(|o| !o.0.exists()) {
                    h.exit(3);
                }
            });
            Ok(())
        })
        .run(ctx)
        .expect("share_probe 시작 실패");
}
