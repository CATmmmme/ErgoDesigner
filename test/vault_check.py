#!/usr/bin/env python3
"""한 볼트(R0739) 이동 시험의 파일 쪽 — run-linux.sh `vault` 변형이 부른다. 지어낸 자료만 쓴다.
  vault_check.py fixture <기준 폴더>              옛 자리(HOME/.config/ErgoHub·XDG_DATA_HOME/app.odyssey.pad·옛 패드 폴더·설정 파일)와 빈 볼트를 만든다
  vault_check.py snap <기준 폴더> <snap.json>      옛 자리 파일의 해시를 적는다
  vault_check.py verify0 <기준 폴더> <snap.json>   볼트 없이 켠 첫 실행 뒤: 설정에 볼트가 적혔고 옛 자리 그대로·볼트에는 아직 복사 없음
  vault_check.py verify1 <기준 폴더> <snap.json>   볼트를 쓰는 실행 뒤: 옛 자리 그대로·볼트에 모양대로 복사·기록
  vault_check.py edit <기준 폴더>                  볼트 안 복사본을 고치고 옛 자리 원본도 고쳐 둔다(두 번째 실행이 덮지 않는지 보려고)
  vault_check.py verify2 <기준 폴더>               두 번째 실행 뒤: 볼트에서 고친 것이 그대로·기록 그대로
  (R0743 설정을 볼트로 — run-linux.sh `vault-settings` 변형이 시나리오 폴더마다 부른다. 시나리오: S1 새 PC·S2 이미 볼트를 쓰던 PC·S3 후보 없음·S4 후보 둘·S5 기록 있고 볼트 설정 파일이 깨진 PC(건드리지 않음)·S6 1단계 판에서 볼트를 해제한 PC·S7 기록 없이 깨진 파일(옆에 두고 새로)·S8 기록 있고 파일이 없는 PC(만들지 않음))
  vault_check.py vs-state <시나리오 폴더> <S1~S6>   옛 자리를 새로 쓴다(껍데기 settings.json·shell-state.json) — 씨 뿌린 뒤에 부른다. S1 은 노트가 연 폴더 범위 파일도, S4(두 폴더)·S6(한 폴더)은 직접 만든 범위 파일을, S2 는 볼트 기록·허브 자료도
  vault_check.py vs-snap <시나리오 폴더> <snap.json>       PC 쪽 파일(설정·창 상태·범위 파일)을 적어 둔다
  vault_check.py vs-edit <시나리오 폴더>                   볼트 안 설정 파일을 손으로 고친다(다음 실행이 볼트 값을 읽는지)
  vault_check.py vs-verify <시나리오 폴더> <단계> <bench.json> [<snap.json>]  단계: first(첫 실행 뒤)·second(손으로 고친 뒤)·change(화면에서 바꾼 뒤)·final(그 값을 다시 읽음)·none(볼트 없음)
결과는 JSON 한 줄을 찍고 실패면 끝 코드 1.
"""
import hashlib, json, struct, sys
from pathlib import Path

def paths(base: Path):
    return {
        "hub": base / "home" / ".config" / "ErgoHub",
        "pad": base / "data" / "app.odyssey.pad",
        "docs": base / "olddocs",
        "state": base / "state" / "ErgoDesigner",
        "vault": base / "한볼트",
    }

def w(p: Path, text: str):
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")

def tree_hashes(root: Path):
    return {str(f.relative_to(root.parent)): hashlib.sha256(f.read_bytes()).hexdigest() for f in sorted(root.rglob("*")) if f.is_file()}

def fixture(base: Path):
    p = paths(base)
    w(p["hub"] / "data/todo/a.json", "할일A")
    w(p["hub"] / "data/todo/.sync-mark", "표지")
    w(p["hub"] / "settings/s.json", "설정")
    w(p["hub"] / "location.json", "{}")
    w(p["hub"] / ".drawbom_owner.json", "{}")
    w(p["hub"] / "webview/cache.bin", "캐시")
    w(p["pad"] / "library/표.json", "표")
    w(p["pad"] / "templates/서식.json", "서식")
    w(p["pad"] / "mysel/내.json", "선정기")
    w(p["pad"] / "books_state.json", "{}")
    ex = Path(__file__).resolve().parent / "pad_board.odboard"
    (p["docs"] / "축").mkdir(parents=True, exist_ok=True)
    (p["docs"] / "축" / "a.odboard").write_bytes(ex.read_bytes())
    w(p["docs"] / "축/a.assets/그림.txt", "그림")
    w(p["docs"] / "메모.txt", "패드 문서 아님")
    w(p["state"] / "settings.json", json.dumps({"pad_folder": str(p["docs"])}, ensure_ascii=False))
    w(p["vault"] / "가.md", "# 시험 노트\n본문\n")
    w(p["vault"] / ".ergo" / "probe.md", "# 노트가 보면 안 되는 글\n")

def snap(base: Path, out: Path):
    p = paths(base)
    s = {}
    for k in ("hub", "pad", "docs"):
        s.update(tree_hashes(p[k]))
    out.write_text(json.dumps(s, ensure_ascii=False, indent=1), encoding="utf-8")

def rd(f: Path):
    return f.read_text(encoding="utf-8") if f.is_file() else None

def verify0(base: Path, snapf: Path):
    p, v = paths(base), paths(base)["vault"]
    before = json.loads(snapf.read_text(encoding="utf-8"))
    now = {}
    for k in ("hub", "pad", "docs"):
        now.update(tree_hashes(p[k]))
    st = json.loads(rd(p["state"] / "settings.json") or "{}")
    checks = {
        "old_places_untouched": all(now.get(k) == h for k, h in before.items()),
        "vault_written_to_settings": st.get("vault_dir") == str(v),
        "old_pad_folder_setting_kept": st.get("pad_folder") == str(p["docs"]),
        "nothing_copied_yet": not (v / ".ergo/hub").exists() and not (v / ".ergo/migrated.json").exists() and not (v / "패드").exists(),
    }
    found = sorted(str(f.relative_to(v)) for f in v.rglob("*") if f.name in ("hub", "migrated.json", "패드"))
    return {"pass": all(checks.values()), "checks": checks, "found_in_vault(info)": found}

def verify1(base: Path, snapf: Path):
    p, v = paths(base), paths(base)["vault"]
    before = json.loads(snapf.read_text(encoding="utf-8"))
    now = {}
    for k in ("hub", "pad", "docs"):
        now.update(tree_hashes(p[k]))
    changed = [k for k, h in before.items() if now.get(k) != h]
    new_in_old = sorted(set(now) - set(before))
    e = v / ".ergo"
    rec = json.loads(rd(e / "migrated.json") or "{}")
    checks = {
        "old_places_untouched": not changed,
        "hub_copied": rd(e / "hub/data/todo/a.json") == "할일A" and rd(e / "hub/data/todo/.sync-mark") == "표지" and rd(e / "hub/settings/s.json") == "설정",
        "hub_device_files_left_out": not (e / "hub/location.json").exists() and not (e / "hub/.drawbom_owner.json").exists() and not (e / "hub/webview").exists(),
        "pad_data_copied": rd(e / "pad/library/표.json") == "표" and rd(e / "pad/templates/서식.json") == "서식" and rd(e / "pad/mysel/내.json") == "선정기" and (e / "pad/books_state.json").is_file(),
        "pad_docs_copied": (v / "패드/축/a.odboard").is_file() and rd(v / "패드/축/a.assets/그림.txt") == "그림" and not (v / "패드/메모.txt").exists(),
        "record": sorted(rec) == ["hub", "pad-data", "pad-docs"] and all(x.get("status") == "copied" for x in rec.values()),
        "no_staging_left": not (e / "hub.copying").exists(),
    }
    return {"pass": all(checks.values()), "checks": checks, "changed_old": changed, "new_files_in_old_places(info)": new_in_old}

def edit(base: Path):
    p, v = paths(base), paths(base)["vault"]
    w(v / ".ergo/hub/data/todo/a.json", "볼트에서 고침")
    w(v / "패드/축/a.assets/그림.txt", "볼트에서 고친 그림")
    w(p["hub"] / "data/todo/a.json", "옛 자리가 나중에 바뀜")
    w(p["docs"] / "축/a.assets/그림.txt", "옛 자리가 나중에 바뀜")
    w(p["hub"] / "data/todo/new.json", "옛 자리에 새로 생김")
    (base / "rec-after-1.json").write_text(rd(v / ".ergo/migrated.json") or "", encoding="utf-8")

def verify2(base: Path):
    p, v = paths(base), paths(base)["vault"]
    e = v / ".ergo"
    checks = {
        "vault_edits_kept": rd(e / "hub/data/todo/a.json") == "볼트에서 고침" and rd(v / "패드/축/a.assets/그림.txt") == "볼트에서 고친 그림",
        "later_old_file_not_copied": not (e / "hub/data/todo/new.json").exists(),
        "record_unchanged": rd(e / "migrated.json") == rd(base / "rec-after-1.json"),
        "old_edit_kept": rd(p["hub"] / "data/todo/a.json") == "옛 자리가 나중에 바뀜",
    }
    return {"pass": all(checks.values()), "checks": checks}

# ---- R0743 설정을 볼트로 --------------------------------------------------------------------------------------------------
SEED_NOTE = ["odyssey.card", "odyssey.rawEdit", "odyssey.exportPaper", "ergo.ink.tool"]
SEED_PAD = ["odyssey.pad.card", "padWbDock", "odyssey.pad.explain"]  # 흰 목록 한 벌(vault_record::PAD_KEYS)과 같게 — 껍데기 시험이 이 목록을 심는다
PC_SETTINGS = {"update_on_start": False, "update_dir": "/pc/업데이트", "update_skip": "9.9.9"}
OLD_COLORS = "# ergo app colors v1\nlauncher.theme=light\nnote.theme=light\n"
PC_TABS = {"window": {"x": 10, "y": 20, "w": 900, "h": 700, "maximized": False}, "tabs": {"open": ["note", "pad"], "active": "pad"}}

def sp(sb: Path):
    return {"state": sb / "state" / "ErgoDesigner", "vault": sb / "한볼트", "other": sb / "다른폴더", "scope": sb / "data" / "app.ergo.designer" / ".persisted-scope", "ergo": sb / "한볼트" / ".ergo"}

def bincode_scope(dirs):
    out = b""
    for lst in (["%s/**" % d for d in dirs], []):
        out += struct.pack("<Q", len(lst))
        for t in lst:
            b = t.encode("utf-8")
            out += struct.pack("<Q", len(b)) + b
    return out

def vs_state(sb: Path, kind: str):
    q = sp(sb)
    q["vault"].mkdir(parents=True, exist_ok=True)
    w(q["vault"] / "가.md", "# 시험 노트\n본문\n")
    cfg = dict(PC_SETTINGS)
    w(sb / "config" / "ergo" / "app-colors.txt", OLD_COLORS)  # 옛 색 파일(테마) — 볼트로 한 번 복사된다
    if kind == "S6":
        cfg["vault_dir"] = None  # 1단계 판에서 볼트를 해제해 본 사용자(commit(None) 이 적는 모양)
    if kind in ("S2", "S5", "S7", "S8"):
        cfg["vault_dir"] = str(q["vault"])  # 1단계 판이 적어 둔 볼트 — 새 판 칸(vault_auto)은 아직 없다
        rec = {n: {"status": "copied", "at": 1796000000 + i, "from": "/옛자리/" + n, "files": 3 + i} for i, n in enumerate(["hub", "pad-data", "pad-docs"])}
        w(q["ergo"] / "migrated.json", json.dumps(rec, ensure_ascii=False, indent=2))
        w(q["ergo"] / "hub/data/todo/a.json", "1단계가 옮긴 허브 자료")
    if kind in ("S5", "S7"):
        w(q["ergo"] / "settings" / "note.json", "{ 깨진 설정")  # 볼트 설정 파일이 깨졌다 — S5 는 기록도 있다(다른 PC 가 이미 옮겼다), S7 은 기록이 없다(첫 옮기기)
    if kind in ("S5", "S8"):
        rec = json.loads(rd(q["ergo"] / "migrated.json"))
        rec["settings-note"] = {"status": "copied", "at": 1796000100, "from": "localStorage", "files": 4}
        w(q["ergo"] / "migrated.json", json.dumps(rec, ensure_ascii=False, indent=2))
    w(q["state"] / "settings.json", json.dumps(cfg, ensure_ascii=False, indent=2))
    w(q["state"] / "shell-state.json", json.dumps(PC_TABS, ensure_ascii=False, indent=2))
    if kind == "S4":
        q["other"].mkdir(parents=True, exist_ok=True)
        (q["other"] / ".odyssey").mkdir(exist_ok=True)  # 둘 다 노트 볼트 표지가 있다 — 그래서 후보가 둘
        (q["vault"] / ".odyssey").mkdir(exist_ok=True)
        w(q["other"] / "나.md", "# 다른 폴더")
        q["scope"].parent.mkdir(parents=True, exist_ok=True)
        q["scope"].write_bytes(bincode_scope([q["vault"], q["other"]]))

    if kind == "S6":  # 노트 볼트 표지가 있는 폴더가 하나뿐인 후보 — 해제한 사용자라 그래도 정하지 않아야 한다(노트는 열지 않는다: 노트가 열면 1단계 길이 폴더를 볼트로 삼는다)
        (q["vault"] / ".odyssey").mkdir(exist_ok=True)
        q["scope"].parent.mkdir(parents=True, exist_ok=True)
        q["scope"].write_bytes(bincode_scope([q["vault"]]))

def vs_snap(sb: Path, out: Path):
    q = sp(sb)
    snap = {k: rd(q["state"] / k) for k in ("settings.json", "shell-state.json")}
    snap["scope"] = hashlib.sha256(q["scope"].read_bytes()).hexdigest() if q["scope"].is_file() else None
    snap["record"] = rd(q["ergo"] / "migrated.json")
    snap["hub_a"] = rd(q["ergo"] / "hub/data/todo/a.json")
    out.write_text(json.dumps(snap, ensure_ascii=False, indent=1), encoding="utf-8")

def jf(f: Path):
    t = rd(f)
    try:
        return json.loads(t) if t else None
    except ValueError:  # 깨진 파일 시나리오(S5·S7)는 글 그대로를 따로 본다
        return None

def vs_edit(sb: Path):
    e = sp(sb)["ergo"] / "settings"
    note = jf(e / "note.json") or {}
    note["odyssey.rawEdit"] = "vault-edit-note"
    w(e / "note.json", json.dumps(note, ensure_ascii=False, indent=2))
    (sb / "rec-after-first.json").write_text(rd(sp(sb)["ergo"] / "migrated.json") or "", encoding="utf-8")

def seeded(keys):
    return {k: "seed:" + k for k in keys}

def vs_verify(sb: Path, step: str, bench: Path, snapf: Path | None):
    q = sp(sb)
    b = json.loads(bench.read_text(encoding="utf-8")).get("vault_settings") or {}
    st = b.get("vault_state") or {}
    e = q["ergo"]
    snap = json.loads(snapf.read_text(encoding="utf-8")) if snapf and snapf.is_file() else {}
    rec = jf(e / "migrated.json") or {}
    pcs = jf(q["state"] / "settings.json") or {}
    c = {"bench_pass": b.get("pass") is True and bool(b)}
    if step == "none":  # 후보 없음(S3)·후보 둘(S4): 볼트 없이 옛 자리 그대로
        c.update({
            "no_vault": st.get("active") is None and st.get("saved") is None,
            "web_values_from_old_place": b.get("note") == seeded(SEED_NOTE) and b.get("pad") == seeded(SEED_PAD),
            "update_on_start_from_pc": b.get("update_on_start") is False,
            "colors_stay_on_pc": (b.get("colors") or {}).get("env") is None and "launcher.theme=" in (rd(sb / "config/ergo/app-colors.txt") or "") and not (e / "settings").exists(),
            "nothing_in_vault": not e.exists(),
            "pc_files_kept": all(pcs.get(k) == v for k, v in PC_SETTINGS.items()) and jf(q["state"] / "shell-state.json") == PC_TABS,
            "only_marker_added": (sorted(set(pcs) - set(PC_SETTINGS)) == ["vault_auto"] and pcs.get("vault_auto") == "no-candidate") if sb.name != "S6" else (sorted(set(pcs) - set(PC_SETTINGS)) == ["vault_dir"] and pcs.get("vault_dir") is None),
        })
        return {"pass": all(c.values()), "checks": c}
    note, pad, des = jf(e / "settings/note.json"), jf(e / "settings/pad.json"), jf(e / "settings/designer.json")
    c["dot_ergo_hidden_from_note"] = (b.get("note_index") or {}).get("dot_ergo_files") == 0
    if step in ("first",):
        c.update({
            "vault_is_active": st.get("active") == str(q["vault"]) and st.get("pending") is False,
            "web_values_from_vault": b.get("note") == seeded(SEED_NOTE) and b.get("pad") == seeded(SEED_PAD),
            "update_on_start_from_pc": b.get("update_on_start") is False,
            "designer_file_tabs_only": des == {"tabs": PC_TABS["tabs"]},
            "colors_moved": (b.get("colors") or {}).get("env") == str(e / "settings") and "launcher.theme=" in (rd(e / "settings/app-colors.txt") or "") and rd(sb / "config/ergo/app-colors.txt") == OLD_COLORS and (rec.get("settings-colors") or {}).get("status") == "copied",
            "note_file": note == seeded(SEED_NOTE),
            "pad_file": pad == seeded(SEED_PAD),
            "record_settings": all((rec.get("settings-" + n) or {}).get("status") == "copied" for n in ("designer", "note", "pad")),
            "old_places_kept": all(pcs.get(k) == v for k, v in PC_SETTINGS.items()) and jf(q["state"] / "shell-state.json") == PC_TABS,
            "state_names_areas": {"settings-designer", "settings-note", "settings-pad"} <= {a["name"] for a in st.get("areas", [])},
        })
        if sb.name.startswith("S1"):
            c.update({
                "auto_assigned": st.get("auto") is True and pcs.get("vault_dir") == str(q["vault"]) and pcs.get("vault_auto") == "assigned",
                "notice_one_line(info)": True,
            })
        else:  # S2
            old = {k: snap["record"] and json.loads(snap["record"])[k] for k in ("hub", "pad-data", "pad-docs")}
            c.update({
                "no_auto": st.get("auto") is False and "vault_auto" not in pcs and pcs.get("vault_dir") == str(q["vault"]),
                "old_record_lines_kept": all(rec.get(k) == v for k, v in old.items()),
                "only_settings_areas_added": sorted(set(rec) - set(old)) == ["settings-colors", "settings-designer", "settings-note", "settings-pad"],
                "hub_not_copied_again": rd(e / "hub/data/todo/a.json") == snap.get("hub_a"),
            })
    elif step == "broken":  # S7(기록 없음 = 첫 옮기기): 볼트 설정 파일이 깨졌다 — 이 PC 값을 지우지 않고, 깨진 파일은 옆에 남고, 새 파일에 이 PC 값이 채워진다
        aside = sorted(f.name for f in (e / "settings").glob("note.json.broken-*"))
        c.update({
            "web_values_not_wiped": b.get("note") == seeded(SEED_NOTE),
            "broken_file_set_aside": len(aside) == 1 and rd(e / "settings" / aside[0]) == "{ 깨진 설정",
            "new_file_refilled": note == seeded(SEED_NOTE),
            "pad_still_copied": pad == seeded(SEED_PAD),
            "vault_active": st.get("active") == str(q["vault"]),
        })
    elif step == "hold-broken":  # S5(기록 있음): 깨진 파일 — 이번 실행은 그 영역을 건드리지 않는다(이 PC 값 그대로·깨진 파일 그대로·옆으로 치우지도 새로 만들지도 않음)
        c.update({
            "web_values_not_wiped": b.get("note") == seeded(SEED_NOTE),
            "broken_file_untouched": rd(e / "settings" / "note.json") == "{ 깨진 설정" and not list((e / "settings").glob("note.json.broken-*")),
            "pad_still_copied": pad == seeded(SEED_PAD),
            "vault_active": st.get("active") == str(q["vault"]),
        })
    elif step == "hold-missing":  # S8(기록 있음): 영역 파일이 없다(동기화 폴더가 아직 안 내려받음) — 파일을 새로 만들지 않고 이 PC 값 그대로
        c.update({
            "web_values_not_wiped": b.get("note") == seeded(SEED_NOTE),
            "note_file_not_created": not (e / "settings" / "note.json").exists(),
            "pad_still_copied": pad == seeded(SEED_PAD),
            "vault_active": st.get("active") == str(q["vault"]),
        })
    elif step == "second":  # 볼트 값을 손으로 고친 뒤 다시 켠다 — 볼트 값을 읽고 아무것도 덮어쓰지 않는다
        c.update({
            "vault_value_read": (b.get("note") or {}).get("odyssey.rawEdit") == "vault-edit-note",
            "other_values_kept": all((b.get("note") or {}).get(k) == "seed:" + k for k in SEED_NOTE if k != "odyssey.rawEdit") and b.get("pad") == seeded(SEED_PAD),
            "record_unchanged": rd(e / "migrated.json") == rd(sb / "rec-after-first.json"),
            "files_kept": note is not None and note.get("odyssey.rawEdit") == "vault-edit-note" and des == {"tabs": PC_TABS["tabs"]},
            "update_on_start_still_from_pc": b.get("update_on_start") is False and pcs.get("update_on_start") is False,
        })
    elif step == "change":  # 화면이 바꾼 값이 볼트 파일에 쓰였다 — PC 설정 파일은 이 단계에서 그대로
        c.update({
            "note_written": note is not None and note.get("odyssey.rawEdit") == "changed-live" and note.get("odyssey.card") == "changed-card" and "ergo.ink.tool" not in note and note.get("odyssey.exportPaper") == "seed:odyssey.exportPaper",
            "pad_written": pad is not None and pad.get("padWbDock") == "changed-dock" and pad.get("odyssey.pad.card") == "seed:odyssey.pad.card",
            "update_on_start_goes_to_the_pc": pcs.get("update_on_start") is True and des == {"tabs": PC_TABS["tabs"]} and all(pcs.get(k) == v for k, v in PC_SETTINGS.items() if k != "update_on_start"),
            "update_set_ok": b.get("update_set") is True,
        })
    elif step == "final":  # 바꾼 값을 다음 실행이 볼트에서 읽는다
        c.update({
            "web_read_back": (b.get("note") or {}).get("odyssey.rawEdit") == "changed-live" and (b.get("note") or {}).get("ergo.ink.tool") is None and (b.get("pad") or {}).get("padWbDock") == "changed-dock",
            "update_on_start_read_back": b.get("update_on_start") is True,
        })
    return {"pass": all(c.values()), "checks": c}

if __name__ == "__main__":
    cmd, base = sys.argv[1], Path(sys.argv[2])
    if cmd == "fixture": fixture(base); res = {"pass": True}
    elif cmd == "snap": snap(base, Path(sys.argv[3])); res = {"pass": True}
    elif cmd == "verify0": res = verify0(base, Path(sys.argv[3]))
    elif cmd == "verify1": res = verify1(base, Path(sys.argv[3]))
    elif cmd == "edit": edit(base); res = {"pass": True}
    elif cmd == "verify2": res = verify2(base)
    elif cmd == "vs-state": vs_state(base, sys.argv[3]); res = {"pass": True}
    elif cmd == "vs-snap": vs_snap(base, Path(sys.argv[3])); res = {"pass": True}
    elif cmd == "vs-edit": vs_edit(base); res = {"pass": True}
    elif cmd == "vs-verify": res = vs_verify(base, sys.argv[3], Path(sys.argv[4]), Path(sys.argv[5]) if len(sys.argv) > 5 else None)
    else: sys.exit("모르는 명령")
    print(json.dumps(res, ensure_ascii=False))
    sys.exit(0 if res["pass"] else 1)
