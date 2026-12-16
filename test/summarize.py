#!/usr/bin/env python3
"""run-linux.sh / run-win.ps1 가 모은 결과 JSON 을 모양(bench·note-first·pad·pad-first·note-pad·hub-first·note-pad-hub·share-w2s·share-s2w·concurrent)별로 묶어 통과 수와 숫자 중앙값을 보인다.
사용: test/summarize.py <결과 폴더>"""
import glob
import json
import os
import statistics
import sys

d = sys.argv[1]


def med(xs):
    xs = [x for x in xs if x is not None]
    return round(statistics.median(xs), 1) if xs else None


def rng(xs):
    xs = [x for x in xs if x is not None]
    return [round(min(xs), 1), round(max(xs), 1)] if xs else None


def get(r, *path):
    for p in path:
        if not isinstance(r, dict) or p not in r:
            return None
        r = r[p]
    return r


for v in ("bench", "note-first", "pad", "pad-first", "note-pad", "hub-first", "note-pad-hub", "control", "scope-import", "share-w2s", "share-s2w", "concurrent"):
    runs = [json.load(open(f)) for f in sorted(glob.glob(os.path.join(d, f"{v}-[0-9]*.json")))]
    if not runs:
        continue
    print(f"== {v}  (실행 {len(runs)}회, {runs[0]['platform']}, webview {runs[0]['webview']})")
    checks = {
        "전체" + (" (대조는 일부러 거짓)" if v == "control" else ""): (lambda r: r["pass"] is False) if v == "control" else (lambda r: r["pass"]),
        "출처(노트 탭만 앱 출처, 패드·허브 포함 나머지는 껍데기 전용 — 대조는 모두 같음)": lambda r: r["origins"]["pass"],
        "크기 바꾸기·보일 때 자리": lambda r: r["layout"]["pass"],
        "전환 20회 크기 오류 0·무응답 0": lambda r: r["switch_20x"]["wrong_size"] == 0 and r["switch_20x"]["no_response"] == 0,
        "권한(막대·탭: 노트 탭만 plugin:note·fs, 패드 탭만 plugin:pad, 허브 탭만 plugin:hub 공용 명령(update_* 는 누구도 못 받음), 나머지 거절)": lambda r: r["acl"]["pass"],
        "노트 화면 그려짐(app_ready)": lambda r: get(r, "startup", "first_tab_app_ready") is not False and all(x.get("app_ready") is not False for x in r["first_open"].values()),
        "막대 눌러 전환": lambda r: r["bar_click_switch"]["pass"],
        "단일 실행": lambda r: r["single_instance"]["pass"],
    }
    if v == "scope-import":
        checks["단독판 범위 가져옴(.persisted-scope) + 더하지 않고 볼트 읽기·쓰기"] = lambda r: r["vault_test"]["scope_remembered_from_note"] and ".persisted-scope" in r["vault_test"]["scope_imported_files"]
    if get(runs[0], "pad_screen") is not None:
        checks["패드 화면(어댑터 내장·화면 틀·인라인 style 허용·접두 없는 이름이 plugin:pad 로 감)"] = lambda r: r["pad_screen"]["pass"]
    if get(runs[0], "hub_screen") is not None:
        checks["허브 화면(어댑터 내장·머리 줄·칸 틀·창 단추 없음·허브 CSP·plugin:hub 호출)"] = lambda r: r["hub_screen"]["pass"]
    if get(runs[0], "hub_features_test") is not None:
        checks["허브 윈도 전용 기능(지어낸 파일 클립보드 복사·탐색기 열기·글자 클립보드 왕복; 비윈도는 '윈도에서만' 오류)"] = lambda r: r["hub_features_test"]["pass"]
    if get(runs[0], "pad_pdf") is not None:
        checks["패드 PDF(인쇄 창 열림·그리기 준비; 윈도는 PDF 파일까지)"] = lambda r: r["pad_pdf"]["pass"]
    if get(runs[0], "vault_test") is not None:
        checks["지어낸 볼트 읽기(plugin:note)·밖 폴더 거절·노트 화면과 같은 plugin-fs 쓰기·읽기·이름 바꾸기·감시·지우기"] = lambda r: r["vault_test"]["pass"]
    if get(runs[0], "data_share_test") is not None:
        if v == "control":
            checks["대조: 다른 탭에도 노트 저장소 값이 보임(가르기 시험이 정말 가름)"] = lambda r: r["data_share_test"]["note_tab_has_token"] and r["data_share_test"]["other_tabs_blind"] is False
        else:
            checks["껍데기 노트 탭 자료 공유 + 다른 탭은 못 봄"] = lambda r: r["data_share_test"]["pass"]
        # 단독판(share_probe) 쪽: 껍데기가 쓴 값을 읽었는지(w2s) / 단독판이 쓴 값이 껍데기 값과 같은지(s2w·concurrent)
        def probe_ok(r, v=v):
            i = runs.index(r) + 1
            f = os.path.join(d, f"probe-{v}-{i}.json")
            if not os.path.exists(f):
                return False
            p = json.load(open(f))
            tok = r["data_share_test"]["token"]
            return p.get("idb") == tok and p.get("ls") == tok and "error" not in p
        if v != "control":
            checks["단독판(share_probe) 쪽 값 일치"] = probe_ok
    for name, f in checks.items():
        ok = [bool(f(r)) for r in runs]
        print(f"  {name}: 통과 {sum(ok)}/{len(ok)}")
    s = lambda *p: [get(r, *p) for r in runs]
    print(f"  시작 main→막대 준비 ms: 중앙 {med(s('startup','main_to_bar_ready_ms'))} 범위 {rng(s('startup','main_to_bar_ready_ms'))}")
    print(f"  시작 main→첫 탭 준비 ms: 중앙 {med(s('startup','main_to_first_tab_ready_ms'))} 범위 {rng(s('startup','main_to_first_tab_ready_ms'))}")
    print(f"  프로세스 시작→main ms(근사): 중앙 {med(s('startup','process_start_to_main_ms_approx'))}")
    for t in [x for x in runs[0]["tabs"] if x in runs[0]["first_open"]]:
        a = s("first_open", t, "click_to_ready_ms")
        print(f"  탭 {t} 처음 열기(막대 누름→준비) ms: 중앙 {med(a)} 범위 {rng(a)}")
    sw = s("switch_20x", "stats", "median_ms")
    print(f"  전환 20회(그 탭 첫 그림 틀까지) 중앙값의 중앙 {med(sw)} ms, p95 의 중앙 {med(s('switch_20x','stats','p95_ms'))}, 최대 {max(x for x in s('switch_20x','stats','max_ms') if x is not None)}")
    print(f"  첫 그림 틀 크기 오류: 크기 바꾸기 {sum(s('layout','first_frame_wrong_size_of_9'))}/{sum(3*len(r['tabs']) for r in runs)}, 전환 {sum(s('switch_20x','first_frame_wrong_size'))}/{20*len(runs)}")
    for k in ("bar_and_first_tab_3s", "all_tabs_10s"):
        m = [get(r, "memory", k) for r in runs]
        keys = [k2 for k2 in ("working_set_mb", "private_mb", "rss_mb", "pss_mb") if k2 in m[0]]
        parts = ", ".join(f"{k2} 중앙 {med([x[k2] for x in m])} 범위 {rng([x[k2] for x in m])}" for k2 in keys)
        print(f"  메모리 {k}: {parts}; 프로세스 {sorted(set(x['count'] for x in m))} 웹엔진 {sorted(set(x['web_engine_procs'] for x in m))}")
