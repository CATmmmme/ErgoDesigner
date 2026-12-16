//! 업데이트 — 파이썬 원본(1.43.2)과의 왕복. 원본 폴더·파이썬이 있어야 하므로 평소에는 건너뛴다(`#[ignore]`).
//! 실행(`DRAWBOM_REF` = 파이썬 원본 폴더, `DRAWBOM_PYTHON` = 파이썬 실행 파일):
//!   cargo test -p drawbom-core --test update_python_roundtrip -- --ignored
//! 값은 모두 지어낸 것이다.
//!
//! ① 파이썬 1.43.2 의 `inspect_zip`·`stage` 가 **이 판이 만든 zip**(exe + 자료, `_internal/` 없음)을 받아 같은 목록으로 푼다
//! ② 파이썬이 만든 배포 zip(`scripts/build_exe.py` 의 `build_manifest`·`make_zip`)을 이 판의 `inspect_zip`·`stage` 가 받는다
//! ③ 같은 인수로 파이썬과 이 판이 만든 교체 스크립트 글이 한 글자도 다르지 않다

mod python_common;
mod update_common;

use std::fs;
use std::path::Path;
use std::process::Command;

use drawbom_core::appinfo;
use drawbom_core::update as U;
use update_common::*;

fn python(update_dir: &Path, code: &str) -> String {
    let (refdir, py) = python_common::original();
    let out = Command::new(py)
        .current_dir(&refdir)
        .env("DRAWBOM_UPDATE_DIR", update_dir)
        .env("PYTHONIOENCODING", "utf-8")
        .args(["-c", code])
        .output()
        .expect("파이썬 실행");
    assert!(out.status.success(), "파이썬 실패: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

/// 이름 바꾸기(R0656): 옛 파이썬 판(1.43.2, `DrawBOM/DrawBOM.exe` 만 안다)은 이 판의 새 zip(`ErgoHub/ergo-hub.exe`)을 업데이트로 읽지 않는다 —
/// 알려진 끊김(이번 판은 묶음 설치 파일로 깐다). 옛 판 업데이트 경로가 바뀌지 않았음을 같은 파이썬으로 고정해 둔다.
#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn python_1_43_2_does_not_read_renamed_zip() {
    let d = tempfile::tempdir().unwrap();
    let src = make_app_folder(&d.path().join("s"), Layout::Rust, "2.0.0", None, 0, None);
    let zp = make_release_zip(&src, &d.path().join("ErgoHub-2.0.0.zip"), "2.0.0");
    let upd = d.path().join("update");
    let code = format!(
        r#"
from drawbom.core import update as U
i = U.inspect_zip(r"{zip}", current="1.43.2")
print("is_update" if i["is_update"] else "not_update")
"#,
        zip = zp.display()
    );
    assert_eq!(python(&upd, &code).trim(), "not_update");
    assert!(U::inspect_zip(&zp, "1.43.2", &appinfo::drawbom()).ok); // 이 판은 읽는다
}

/// 이름 바꾸기(R0656): 옛 파이썬 판이 만든 zip(`DrawBOM/DrawBOM.exe`)은 이 판이 업데이트로 읽지 않는다(zip 이름·최상위 폴더가 `pack`).
#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn rust_side_ignores_zip_built_by_python_build_exe() {
    let d = tempfile::tempdir().unwrap();
    let upd = d.path().join("update");
    let out = d.path().join("DrawBOM-1.43.3.zip");
    let code = format!(
        r#"
import importlib.util, os
from pathlib import Path
spec = importlib.util.spec_from_file_location("build_exe", "scripts/build_exe.py")
B = importlib.util.module_from_spec(spec); spec.loader.exec_module(B)
root = Path(r"{root}")
src = root / "DrawBOM"
(src / "_internal" / "sub").mkdir(parents=True)
(src / "DrawBOM.exe").write_bytes(b"MZ fake")
(src / "_internal" / "lib.bin").write_bytes(os.urandom(3000))
(src / "_internal" / "sub" / "한글.txt").write_text("가나다", encoding="utf-8")
man = B.build_manifest(src, version="1.43.3", commit="abc1234", built="2026-11-22T10:00:00+0900")
B.make_zip(src, Path(r"{out}"), manifest=man)
"#,
        root = d.path().join("pysrc").display(),
        out = out.display()
    );
    python(&upd, &code);
    let i = U::inspect_zip(&out, "1.43.2", &appinfo::drawbom());
    assert!(!i.is_update && !i.ok, "{i:?}");
}

#[test]
#[ignore = "파이썬 원본(DRAWBOM_REF)과 실행 파일(DRAWBOM_PYTHON)이 있을 때만"]
fn script_text_is_identical_to_python_for_same_arguments() {
    let d = tempfile::tempdir().unwrap();
    let upd = d.path().join("update");
    let inst = d.path().join("설치").join("DrawBOM");
    let staged = upd.join("2.0.0_20261028-140301").join("DrawBOM");
    let bak = d.path().join("설치").join("DrawBOM.bak_20261001-090000");
    for p in [&inst, &staged, &bak] {
        fs::create_dir_all(p).unwrap();
        fs::write(p.join("DrawBOM.exe"), "x").unwrap();
    }
    let (ps_up, ps_rb) = (d.path().join("py_update"), d.path().join("py_rollback"));
    let code = format!(
        r#"
import datetime
from drawbom.core import update as U
now = datetime.datetime(2026, 10, 28, 14, 3, 1)
kw = dict(from_version="1.43.2", to_version="2.0.0", script_dir=r"{{sd}}", now=now)
U.write_updater_script(r"{staged}", r"{inst}", 4242, "DrawBOM.exe", **{{**kw, "script_dir": r"{up}"}})
U.write_rollback_script(r"{bak}", r"{inst}", 4242, "DrawBOM.exe", **{{**kw, "script_dir": r"{rb}"}})
"#,
        staged = staged.display(), inst = inst.display(), bak = bak.display(), up = ps_up.display(), rb = ps_rb.display()
    ).replace("{sd}", "");
    python(&upd, &code);
    let read = |dir: &Path| -> String {
        let f = fs::read_dir(dir).unwrap().flatten().next().unwrap().path();
        fs::read_to_string(f).unwrap().trim_start_matches('\u{feff}').replace("\r\n", "\n")
    };
    let mut o = U::ScriptOpts::new(&upd, 4242, Path::new("DrawBOM.exe"), "1.43.2", "2.0.0");
    o.now = chrono::NaiveDate::from_ymd_opt(2026, 10, 28).unwrap().and_hms_opt(14, 3, 1);
    assert_eq!(U::script_text(&staged, &inst, "update", &o).unwrap(), read(&ps_up));
    assert_eq!(U::script_text(&bak, &inst, "rollback", &o).unwrap(), read(&ps_rb));
}
