"""1단계 대조: 앱 화면이 부르는 길(selector_preview, wb_bridge)과 새 연결(pad-mcp, lm_lines)의 답을 글자까지 견준다.

py -3 apps/pad/crates/pad-mcp/tests/compare_app.py <wb_bridge.exe> <lm_lines.exe> <LMCALC….odpack> <빈 자료 폴더> <ErgoPacks/packs/screens/lmguide/golden> — 모두 전체 경로로 준다.
다리: cargo build --release -p pad-app --example wb_bridge · 연결: cargo build --release -p pad-mcp --example lm_lines
수는 JSON 에 적힌 글자 그대로 견준다(파이썬 실수로 바꾸지 않는다). 조건은 모두 지어낸 값이다.
"""
import copy
import glob
import json
import os
import subprocess
import sys
import time

sys.stdout.reconfigure(encoding="utf-8")


class Num(str):
    """JSON 수의 원래 글자."""


def loads(text):
    return json.loads(text, parse_float=Num, parse_int=Num)


class Proc:
    def __init__(self, argv):
        t = time.perf_counter()
        self.p = subprocess.Popen(argv, stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding="utf-8")
        line = self.p.stdout.readline()
        assert loads(line).get("ready") is True, line
        self.start_ms = (time.perf_counter() - t) * 1000
        self.n = 0
        self.last = (0.0, 0)

    def call(self, cmd, args):
        self.n += 1
        t = time.perf_counter()
        self.p.stdin.write(json.dumps({"id": self.n, "cmd": cmd, "args": args}, ensure_ascii=False) + "\n")
        self.p.stdin.flush()
        line = self.p.stdout.readline()
        self.last = ((time.perf_counter() - t) * 1000, len(line))
        r = loads(line)
        assert r["id"] == str(self.n), line[:200]
        return r

    def ok(self, cmd, args):
        r = self.call(cmd, args)
        assert "ok" in r, f"{cmd}: {r.get('err')}"
        return r["ok"]

    def close(self):
        self.p.stdin.close()
        self.p.wait(10)


def case(**over):
    base = {
        "layout": {"rails": 2, "blocks_per_rail": 2, "rail_span_mm": 300, "block_span_mm": 200},
        "posture": {"kind": "horizontal"},
        "motion": {"stroke_mm": 600, "speed_m_s": 1, "accel_time_s": 0.2, "decel_time_s": 0.2},
        "usage": {"cycles_per_hour": 600},
        "masses": [{"name": "테이블", "mass_kg": 40, "x_mm": 0, "y_mm": 0, "z_mm": 60, "carried": "both"}],
        "criteria": {"life_h": 20000},
    }
    for k, v in over.items():
        if v is None:
            base.pop(k, None)
        elif isinstance(v, dict) and isinstance(base.get(k), dict):
            base[k] = {**base[k], **v}
        else:
            base[k] = v
    return base


def mass(kg, x=0, y=0, z=60, **more):
    return {"mass_kg": kg, "x_mm": x, "y_mm": y, "z_mm": z, **more}


CASES = {
    "수평 40kg": case(),
    "수직": case(posture={"kind": "vertical"}, drive={"y_mm": 0, "z_mm": 20}),
    "벽면": case(posture={"kind": "wall"}),
    "가로 기울임 30도": case(posture={"kind": "slant_lateral", "angle_deg": 30}),
    "세로 기울임 -15.5도": case(posture={"kind": "slant_frontal", "angle_deg": -15.5}),
    "무거운 것 3톤": case(masses=[mass(3000, 35.5, -12.25, 180)]),
    "아주 가벼움": case(masses=[mass(0.35, z=15)], motion={"stroke_mm": 80, "speed_m_s": 0.05}),
    "편심 큼": case(masses=[mass(120, 250, 310, 420)]),
    "외력 있음": case(forces=[{"name": "절삭", "fx_N": 800, "fy_N": -350.5, "fz_N": -1200, "x_mm": 40, "y_mm": 10, "z_mm": 90, "phase": "steady"}]),
    "갈 때만 싣기": case(masses=[mass(25), mass(60, 60, 40, 150, carried="go")]),
    "크기와 재질": case(masses=[{"size_mm": [400, 300, 25], "density_kg_m3": 2700, "x_mm": 0, "y_mm": 0, "z_mm": 40}]),
    "하루 횟수": case(usage=None) | {"usage": {"cycles_per_day": 4000}},
    "공간 제한": case(space={"max_height_mm": 30, "max_block_width_mm": 60}),
    "계열 둘 우선": case(series_priority=["HSR", "SHS"]),
    "SSR 만": case(series_priority=["SSR"], rail={"end_margin_mm": 20}),
    "기계 지정": case(machine="반송장치", rail={"end_margin_mm": 25, "tapped": True}),
    "진동": case(vibration_or_impact=True),
    "하한 직접": case(criteria={"fS_min": 7, "fS_reason": "시험용 사유", "life_h": 50000}),
    "하한 사유 없음": case(criteria={"fS_min": 1.5}),
    "맞는 것 없음": case(masses=[mass(90000)], space={"max_height_mm": 20}),
    "긴 행정": case(motion={"stroke_mm": 5200, "speed_m_s": 2.5, "accel_time_s": 0.5, "decel_time_s": 0.4}),
    "수명 기준 없음": case(criteria=None),
    "빠진 조건": case(motion={"speed_m_s": None}, usage=None),
    "빈 입력": {},
    "잘못된 칸": case(posture={"kind": "거꾸로"}, layout={"rails": 3}),
}


def places(path, a, b, out):
    """다른 자리(경로)를 모은다."""
    if isinstance(a, dict) and isinstance(b, dict):
        for k in list(a) + [k for k in b if k not in a]:
            if k not in a or k not in b:
                out.append(f"{path}.{k}: {'앱에만' if k in a else '연결에만'}")
            else:
                places(f"{path}.{k}", a[k], b[k], out)
    elif isinstance(a, list) and isinstance(b, list):
        if len(a) != len(b):
            out.append(f"{path}: 개수 {len(a)} ≠ {len(b)}")
        for i, (x, y) in enumerate(zip(a, b)):
            places(f"{path}[{i}]", x, y, out)
    elif type(a) is not type(b) or a != b:
        out.append(f"{path}: {a!r} ≠ {b!r}")


SELECT_SAME = ["errors", "missing", "warnings", "stages", "static_safety", "fW", "other_series", "other_series_count"]
CHECK_SAME = ["errors", "missing", "warnings", "focus", "preload", "accuracy", "rail", "order", "static_safety", "fW"]


def want_select(app, pick, limit):
    """앱의 온 답에서 설계안 규칙대로 뽑은 기대값(연결 코드를 보지 않고 따로 짠 것)."""
    w = {k: app[k] for k in SELECT_SAME}
    asking = bool(app["errors"] or app["missing"])
    cand = app["candidates"]
    if pick == "per_series":
        seen, chosen = set(), []
        for c in cand:
            if c["series"] not in seen:
                seen.add(c["series"])
                chosen.append(c)
    else:
        chosen = cand
    chosen = [] if asking else chosen[:limit]
    w["candidates"] = chosen
    w["candidate_count"] = Num(len(cand))
    w["shown"] = Num(len(chosen))
    w["picked_by"] = pick
    w["recommended"] = None if asking else app["recommended"]
    groups = {}
    for r in app["rejected"]:
        groups.setdefault(r["stage"], []).append(r)
    w["rejected"] = [(s, Num(len(rs)), rs[0]["model"], rs[0]["reasons"][0]) for s, rs in groups.items()]
    return w


def main():
    bridge_exe, lines_exe, pack, data, golden = sys.argv[1:6]
    app = Proc([bridge_exe, "--data", data])
    packs = os.path.join(data, "local", "packs")
    if not (os.path.isdir(packs) and "LMCALC" in os.listdir(packs)):
        got = app.ok("pack_probe", {"path": pack})
        if "ask" in got:
            got = app.ok("pack_decide", {"yes": True})
        print("팩 넣기:", json.dumps(got, ensure_ascii=False)[:300])
    print("깔린 팩:", os.listdir(packs))
    new = Proc([lines_exe, "--packs", packs])
    print(f"켜는 시간 ms: 다리 {app.start_ms:.0f} · 연결 {new.start_ms:.0f}")

    cases = {os.path.basename(f)[:-5]: json.load(open(f, encoding="utf-8"))["input"] for f in sorted(glob.glob(os.path.join(golden, "thk_*.json")))}
    assert len(cases) == 5
    cases.update(CASES)
    calls = bad = values = 0
    times, sizes = [], []

    def count(v):
        return sum(map(count, v.values())) if isinstance(v, dict) else sum(map(count, v)) if isinstance(v, list) else 1

    def judge(name, want, got):
        nonlocal calls, bad, values
        calls += 1
        values += count({k: v for k, v in want.items() if k != "rejected"})
        out = []
        for k, v in want.items():
            if k not in got:
                out.append(f".{k}: 연결에 없음")
            elif k == "rejected":
                mine = [(r["stage"], r["count"], *(r["example"][x] for x in ("model", "reason"))) for r in got[k]]
                if mine != v:
                    out.append(f".rejected: {v} ≠ {mine}")
            else:
                places(f".{k}", v, got[k], out)
        extra = set(got) - set(want) - {"pack", "assumed"}
        if extra:
            out.append(f"기대에 없는 칸 {sorted(extra)}")
        if out:
            bad += 1
            print(f"다름 [{name}] {len(out)}곳:", *out[:5], sep="\n  ")

    judge("고르기 목록", {k: v for k, v in app.ok("selector_preview", {"tool": "lm_calc", "input": {"choices": True}})["result"].items() if k != "contract"}, new.ok("lm_options", {}))
    print(f"첫 답까지 ms(켠 뒤 첫 호출): {new.last[0]:.0f}")

    for name, given in cases.items():
        free = copy.deepcopy(given)
        free.pop("selected", None)
        full = app.ok("selector_preview", {"tool": "lm_calc", "input": free})["result"]
        full_size = app.last[1]
        for pick, limit in (("per_series", 5), ("smallest", 5), ("smallest", 20)):
            args = {"input": free, "pick": pick, "limit": limit, "assumed": ["motion.speed_m_s"]}
            got = new.ok("lm_select", args)
            times.append(new.last[0])
            sizes.append((full_size, new.last[1]))
            assert got["assumed"] == args["assumed"]
            judge(f"{name} · 찾기 {pick} {limit}", want_select(full, pick, limit), got)
        # 자세히: 견본은 골라 둔 형번, 나머지는 후보의 첫·가운데·끝, 후보가 없으면 떨어진 형번
        rows = full["candidates"] or full["rejected"]
        picks = [given["selected"]] if given.get("selected", {}).get("model") else [{"model": r["model"], "series": r["series"]} for r in {0: rows[0], 1: rows[len(rows) // 2], 2: rows[-1]}.values()] if rows else [{"model": "SHS 25C", "series": "SHS"}]
        for sel in picks:
            want_full = app.ok("selector_preview", {"tool": "lm_calc", "input": {**free, "selected": sel}})["result"]
            args = {"input": {**free, "selected": sel} if len(sel) > 2 else free, "model": sel["model"]}
            if "series" in sel:
                args["series"] = sel["series"]
            for steps in (False, True):
                got = new.ok("lm_check", {**args, "steps": steps})
                times.append(new.last[0])
                want = {k: want_full[k] for k in CHECK_SAME}
                rep = want_full["report"] or {}
                want["premises"] = rep.get("premises", got.get("premises"))
                if not rep and got.get("premises") not in (None, []):
                    want["premises"] = None
                if steps:
                    want["steps"] = rep.get("steps", got.get("steps"))
                judge(f"{name} · 판정 {sel['model']} 과정={steps}", want, got)

    # 막아야 하는 것
    refuse = {
        "찾기에 selected": ("lm_select", {"input": case(selected={"model": "SHS 15V"})}),
        "모르는 인자": ("lm_select", {"input": case(), "path": "C:/x"}),
        "limit 0": ("lm_select", {"input": case(), "limit": 0}),
        "limit 21": ("lm_select", {"input": case(), "limit": 21}),
        "모르는 pick": ("lm_select", {"input": case(), "pick": "best"}),
        "input 없음": ("lm_select", {}),
        "input 이 목록": ("lm_select", {"input": []}),
        "model 없음": ("lm_check", {"input": case()}),
        "selected 와 model 이 다름": ("lm_check", {"input": case(selected={"model": "SHS 15V"}), "model": "HSR 25A"}),
        "모르는 명령": ("lm_write", {}),
    }
    for name, (cmd, args) in refuse.items():
        r = new.call(cmd, args)
        calls += 1
        if "err" not in r:
            bad += 1
            print(f"다름 [막기: {name}] 막지 않음: {json.dumps(r, ensure_ascii=False)[:200]}")
    r = new.ok("lm_check", {"input": case(), "model": "없는형번 99"})
    calls += 1
    if not r["errors"]:
        bad += 1
        print("다름 [없는 형번] errors 가 비어 있음")

    times.sort()
    print(f"조건 {len(cases)}건 · 호출 {calls}번 · 견준 값 {values:,}개 · 다름 {bad}")
    print(f"연결 한 번 ms: 가운데 {times[len(times) // 2]:.0f} · 가장 김 {times[-1]:.0f}")
    print(f"찾기 답 크기(글자): 팩 {min(a for a, _ in sizes):,}~{max(a for a, _ in sizes):,} → 연결 {min(b for _, b in sizes):,}~{max(b for _, b in sizes):,}")
    app.close()
    new.close()
    sys.exit(1 if bad else 0)


main()
