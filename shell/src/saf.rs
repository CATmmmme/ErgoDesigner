//! 안드로이드 시스템 파일 창이 준 `content://` 를 읽고 쓰고 지우는 손잡이(R0748 폰 2단계) — 패드 플러그인의 `ergo_pad_plugin::saf::Saf` 구현.
//! 읽기·쓰기는 tauri-plugin-fs 2.7.1 의 안드로이드 `Fs::open`(주소를 `ContentResolver.openAssetFileDescriptor` 로 열어 파일 기술자를 준다)이 하고,
//! 파일 정보(`_display_name`·`_size`·`last_modified`)와 빈 파일 지우기(`DocumentsContract.deleteDocument`)만 JNI 로 안드로이드 API 를 직접 부른다 — 둘 다 플러그인에 없어서다(Kotlin 다리는 안 만들었다).
//! 주소는 `content://` 만 받는다 — 글자가 파일 경로면 `Fs::open` 이 그 경로를 그대로 열어 버리므로 여기서 막는다. 웹에서 이 손잡이를 부르는 명령은 없다.
//! `Fs::open` 은 앱 핸들이 있어야 해서 앱이 생길 때 한 번 `bind` 해 둔다(`run()` 의 setup).
use ergo_pad_plugin::saf::{Info, Saf, WriteFail};
use jni::JNIEnv;
use jni::objects::{JObject, JString, JValue};
use std::io::{Read, Write};
use std::str::FromStr;
use std::sync::OnceLock;
use tauri::{AppHandle, Manager};
use tauri_plugin_fs::{FilePath, FsExt, OpenOptions};

pub static ANDROID_SAF: AndroidSaf = AndroidSaf;

pub struct AndroidSaf;

static APP: OnceLock<AppHandle> = OnceLock::new();

/// 앱 핸들을 건넨다(한 번만 — 다시 불러도 처음 것을 쓴다).
pub fn bind(app: &AppHandle) {
    let _ = APP.set(app.clone());
    #[cfg(debug_assertions)]
    probe(app);
}

/// (시험판 전용) 앱 캐시 폴더에 `pad-probe`(첫 줄 = content:// 주소)가 있으면 그 주소의 `query_info` 결과를 `pad-probe.out` 에 적는다 —
/// 갤러리류(`content://media/…`)처럼 시험창이 주소를 못 만드는 제공자를 에뮬레이터에서 보려고(R0748 결함 찾기 2회차 1). release 빌드에는 들어가지 않는다.
#[cfg(debug_assertions)]
fn probe(handle: &AppHandle) {
    let Ok(dir) = handle.path().app_cache_dir() else { return };
    let Ok(uri) = std::fs::read_to_string(dir.join("pad-probe")) else { return };
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(8)); // 안드로이드 컨텍스트가 준비된 뒤에
        let env = with_env(|env| env.get_version().map(|v| format!("{v:?}")));
        let info = query_info(uri.trim());
        // 읽기 오류 글: 플러그인이 낸 그대로(raw)와 이 손잡이가 웹에 내보내는 글(saf) — 주소가 가려졌는지 본다
        let raw = content_url(uri.trim()).and_then(|u| app()?.fs().open(u, OpenOptions::new().read(true).clone()).map(|_| "opened".to_string()).map_err(|e| e.to_string()));
        let saf = ANDROID_SAF.read(uri.trim(), 100).map(|b| b.len().to_string());
        let _ = std::fs::write(dir.join("pad-probe.out"), format!("{info:?} env={env:?} err={:?} raw={raw:?} saf={saf:?}", LAST_ERR.lock().map(|l| l.clone())));
    });
}

fn app() -> Result<&'static AppHandle, String> {
    APP.get().ok_or_else(|| "파일 앱 손잡이가 아직 준비되지 않았어요".to_string())
}

/// 주소 글 → `Fs::open` 이 받는 `FilePath::Url`. `content://` 가 아니면 거절한다.
fn content_url(uri: &str) -> Result<FilePath, String> {
    if !uri.starts_with("content://") {
        return Err("파일 앱이 준 content:// 주소만 쓸 수 있어요".to_string());
    }
    match FilePath::from_str(uri) {
        Ok(f @ FilePath::Url(_)) => Ok(f),
        _ => Err("주소를 읽을 수 없어요".to_string()),
    }
}

/// 컨텍스트로 JNI 환경을 얻어 `f` 를 돌린다. 자바 예외가 났으면 지워서(남겨 두면 다음 호출이 죽는다) 오류 글로 돌려준다.
/// 만든 지역 참조는 `with_local_frame` 안에서 닫힌다(한 스레드가 오래 붙어 있어도 쌓이지 않게).
fn with_env<T>(f: impl FnOnce(&mut JNIEnv) -> jni::errors::Result<T>) -> Result<T, String> {
    let ctx = ndk_context::android_context();
    let vm = unsafe { jni::JavaVM::from_raw(ctx.vm().cast()) }.map_err(|e| format!("JavaVM: {e}"))?;
    let mut env = vm.attach_current_thread().map_err(|e| format!("attach: {e}"))?;
    let done = env.with_local_frame(32, f);
    if done.is_err() {
        let _ = env.exception_clear();
    }
    done.map_err(|e| e.to_string())
}

fn context<'a>() -> JObject<'a> {
    unsafe { JObject::from_raw(ndk_context::android_context().context().cast()) }
}

/// `Uri.parse(uri)`.
fn parse_uri<'a>(env: &mut JNIEnv<'a>, uri: &str) -> jni::errors::Result<JObject<'a>> {
    let s = env.new_string(uri)?;
    env.call_static_method("android/net/Uri", "parse", "(Ljava/lang/String;)Landroid/net/Uri;", &[JValue::Object(&s)])?.l()
}

/// 커서의 한 칸(`name` 열)을 글로. 열이 없거나 값이 null 이면 `None`.
fn cursor_string(env: &mut JNIEnv, cursor: &JObject, name: &str) -> jni::errors::Result<Option<String>> {
    let col = env.new_string(name)?;
    let i = env.call_method(cursor, "getColumnIndex", "(Ljava/lang/String;)I", &[JValue::Object(&col)])?.i()?;
    if i < 0 || env.call_method(cursor, "isNull", "(I)Z", &[JValue::Int(i)])?.z()? {
        return Ok(None);
    }
    let s = env.call_method(cursor, "getString", "(I)Ljava/lang/String;", &[JValue::Int(i)])?.l()?;
    if s.is_null() {
        return Ok(None);
    }
    Ok(Some(env.get_string(&JString::from(s))?.into()))
}

/// 커서의 한 칸을 정수로. 열이 없거나 null 이거나 음수면 `None`(`_size` 를 모르는 제공자가 -1 을 주기도 한다).
fn cursor_long(env: &mut JNIEnv, cursor: &JObject, name: &str) -> jni::errors::Result<Option<i64>> {
    let col = env.new_string(name)?;
    let i = env.call_method(cursor, "getColumnIndex", "(Ljava/lang/String;)I", &[JValue::Object(&col)])?.i()?;
    if i < 0 || env.call_method(cursor, "isNull", "(I)Z", &[JValue::Int(i)])?.z()? {
        return Ok(None);
    }
    let v = env.call_method(cursor, "getLong", "(I)J", &[JValue::Int(i)])?.j()?;
    Ok((v >= 0).then_some(v))
}

/// 파일 앱에 **한 칸(`col`)만** 묻는다. 칸을 모르는 제공자는 질의 전체를 `IllegalArgumentException` 으로 거절하므로(갤러리·미디어 저장소 `content://media/…` 는 `last_modified` 를 모른다)
/// 칸마다 따로 물어야 모르는 칸 하나가 이름까지 잃게 하지 않는다. 질의가 실패하면(예외는 지운다) `None`.
fn query_column<T>(uri: &str, col: &str, read: fn(&mut JNIEnv, &JObject, &str) -> jni::errors::Result<Option<T>>) -> Option<T> {
    with_env(|env| {
        let resolver = env.call_method(&context(), "getContentResolver", "()Landroid/content/ContentResolver;", &[])?.l()?;
        let juri = parse_uri(env, uri)?;
        let none = JObject::null();
        let cols = env.new_object_array(1, "java/lang/String", &none)?;
        let name = env.new_string(col)?;
        env.set_object_array_element(&cols, 0, &name)?;
        let cursor = env
            .call_method(
                &resolver,
                "query",
                "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
                &[JValue::Object(&juri), JValue::Object(&cols), JValue::Object(&none), JValue::Object(&none), JValue::Object(&none)],
            )?
            .l()?;
        if cursor.is_null() {
            return Ok(None);
        }
        let got = (|| -> jni::errors::Result<Option<T>> {
            if !env.call_method(&cursor, "moveToFirst", "()Z", &[])?.z()? {
                return Ok(None);
            }
            read(env, &cursor, col)
        })();
        // 위에서 자바 예외가 났으면 지운 뒤에 닫는다 — 예외가 걸린 채 JNI 를 부르면 안 된다(R0748 결함 찾기 10)
        if got.is_err() {
            let _ = env.exception_clear();
        }
        let _ = env.call_method(&cursor, "close", "()V", &[]);
        let _ = env.exception_clear();
        got
    })
    .inspect_err(|e| {
        #[cfg(debug_assertions)]
        LAST_ERR.lock().map(|mut l| *l = format!("{col}: {e}")).ok();
        let _ = e;
    })
    .ok()
    .flatten()
}

/// (시험판 전용) 마지막 질의 실패 글 — `probe` 가 적는다.
#[cfg(debug_assertions)]
static LAST_ERR: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// 파일 앱에 이름·크기·수정 시각을 묻는다 — 세 칸을 따로 물어(`query_column`) 못 얻은 칸만 `None` 이다. 덮어쓰기 판정(`fresh_empty`)은 크기·시각이 없으면 지우지 않는 쪽이다.
fn query_info(uri: &str) -> Info {
    Info {
        name: query_column(uri, "_display_name", cursor_string).filter(|n| !n.trim().is_empty()),
        size: query_column(uri, "_size", cursor_long).map(|n| n as u64),
        modified_ms: query_column(uri, "last_modified", cursor_long),
    }
}

/// 오류 글에서 `content://` 주소를 가린다 — 플러그인 오류는 주소를 글에 담고(`vendor/tauri-plugin-fs/src/android.rs`), 이 글은 명령 응답으로 웹에 나간다.
fn redact(text: String) -> String {
    ergo_pad_plugin::saf::redact_uris(&text)
}

fn delete_document(uri: &str) -> Result<(), String> {
    let deleted = with_env(|env| {
        let resolver = env.call_method(&context(), "getContentResolver", "()Landroid/content/ContentResolver;", &[])?.l()?;
        let juri = parse_uri(env, uri)?;
        env.call_static_method(
            "android/provider/DocumentsContract",
            "deleteDocument",
            "(Landroid/content/ContentResolver;Landroid/net/Uri;)Z",
            &[JValue::Object(&resolver), JValue::Object(&juri)],
        )?
        .z()
    })
    .map_err(redact)?;
    if deleted { Ok(()) } else { Err("파일 앱이 지우기를 거절했어요".to_string()) }
}

/// (시험판 전용) 이 파일이 있으면 쓰기가 일부러 실패한다 — 내용이 있는 파일을 덮어쓰다 실패했을 때 원본이 남는지 에뮬레이터에서 보려고(R0748 결함 찾기 2).
/// 파일의 첫 줄이 `after` 면 대상을 연 **뒤** 실패(`touched`), 아니면 열기 전 실패. release 빌드에는 들어가지 않는다.
#[cfg(debug_assertions)]
fn injected_fault() -> Option<bool> {
    let dir = app().ok()?.path().app_cache_dir().ok()?;
    std::fs::read_to_string(dir.join("pad-fail")).ok().map(|t| t.trim() == "after")
}

#[cfg(not(debug_assertions))]
fn injected_fault() -> Option<bool> {
    None
}

impl Saf for AndroidSaf {
    fn info(&self, uri: &str) -> Info {
        if content_url(uri).is_err() {
            return Info::default();
        }
        query_info(uri)
    }

    fn read(&self, uri: &str, max: u64) -> Result<Vec<u8>, String> {
        let url = content_url(uri)?;
        let file = app()?.fs().open(url, OpenOptions::new().read(true).clone()).map_err(|e| redact(e.to_string()))?;
        let mut bytes = Vec::new();
        // 한 바이트 더 읽어 상한을 넘었는지 본다(크기를 미리 못 아는 제공자도 있다)
        file.take(max + 1).read_to_end(&mut bytes).map_err(|e| redact(e.to_string()))?;
        if bytes.len() as u64 > max {
            return Err(ergo_pad_plugin::saf::too_big());
        }
        Ok(bytes)
    }

    fn write_from(&self, uri: &str, src: &mut dyn Read) -> Result<u64, WriteFail> {
        let url = content_url(uri).map_err(|why| WriteFail { why, touched: false })?;
        if let Some(after_open) = injected_fault() {
            return Err(WriteFail { why: "시험용 쓰기 실패".to_string(), touched: after_open });
        }
        let app = app().map_err(|why| WriteFail { why, touched: false })?;
        // 모드 `wt` — 읽기 없이 쓰고 길이를 0 으로 줄인다. 열기가 실패하면 대상은 그대로이고, 열린 뒤부터는 있던 내용이 비워졌다(`touched`).
        let mut dst = app.fs().open(url, OpenOptions::new().read(false).write(true).truncate(true).clone()).map_err(|e| WriteFail { why: redact(e.to_string()), touched: false })?;
        let touched = |e: std::io::Error| WriteFail { why: redact(e.to_string()), touched: true };
        let n = std::io::copy(src, &mut dst).map_err(touched)?;
        dst.flush().map_err(touched)?;
        let _ = dst.sync_all(); // 파이프 뒤의 제공자(클라우드 등)는 sync 를 못 받는다 — 닫을 때 올라간다
        Ok(n)
    }

    fn delete(&self, uri: &str) -> Result<(), String> {
        content_url(uri)?;
        delete_document(uri)
    }
}
