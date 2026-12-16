"""P1 G7: design-plan.md 8.4 성능 목표 측정 실행기.

`cargo bench -p pad-file --bench perf_target` 를 돌려 p50·p95 결과에 기기 사양·날짜·측정 조건을 붙여
<out-dir>/<날짜>.json 으로 저장하고 표를 출력한다. 결과 파일은 저장소에 커밋하지 않는다.
cargo 가 쓸 target 폴더는 CARGO_TARGET_DIR 환경변수로 준다.

예: PYTHONIOENCODING=utf-8 py -3 scripts/bench_targets.py --out-dir <결과 폴더> \
        --scratch <임시 폴더> --concurrent no
"""
import argparse
import datetime
import json
import os
import platform
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
# 종료코드: 0 전부 통과, 1 측정은 끝났고 목표 초과·표본 부족, 2 벤치 자체 실패(결과 없음). 표는 어느 쪽이든 출력한다.
EXIT_OVER_TARGET = 1
EXIT_BENCH_FAILED = 2
# Windows 전용 사양 조회(이 PC 기준). 다른 OS 에서는 platform 값만 남는다.
CPU_QUERY = (
    "$p = Get-CimInstance Win32_Processor | Select-Object -First 1; "
    "$m = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory; "
    "ConvertTo-Json @{name=$p.Name; cores=$p.NumberOfCores; threads=$p.NumberOfLogicalProcessors; "
    "max_mhz=$p.MaxClockSpeed; load_pct=$p.LoadPercentage; ram_bytes=$m}"
)


def run(cmd, **kw):
    return subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", **kw)


def cpu_info():
    if platform.system() != "Windows":
        return {"name": platform.processor()}
    r = run(["powershell", "-NoProfile", "-Command", CPU_QUERY])
    try:
        return json.loads(r.stdout)
    except ValueError:
        return {"name": platform.processor(), "error": r.stderr.strip()[:200]}


def git_rev():
    rev = run(["git", "-C", str(REPO), "rev-parse", "--short", "HEAD"]).stdout.strip()
    dirty = bool(run(["git", "-C", str(REPO), "status", "--porcelain", "--", "crates"]).stdout.strip())
    return rev + ("+작업중" if dirty else "")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--out-dir", required=True, help="결과 json 폴더(저장소 밖)")
    ap.add_argument("--scratch", required=True, help="합성 .odpad 를 만들 임시 폴더(저장소 밖)")
    ap.add_argument("--concurrent", choices=["yes", "no", "unknown"], default="unknown",
                    help="다른 작업이 CPU 를 쓰는 중에 쟀는가(결과에 그대로 적는다)")
    args = ap.parse_args()
    # cargo 는 REPO 에서 도니 상대 경로는 호출 위치 기준으로 먼저 절대화한다.
    out_dir = Path(args.out_dir).resolve()
    scratch = Path(args.scratch).resolve()
    out_dir.mkdir(parents=True, exist_ok=True)
    scratch.mkdir(parents=True, exist_ok=True)
    now = datetime.datetime.now()
    raw = scratch / f"bench_raw_{os.getpid()}.json"
    raw.unlink(missing_ok=True)

    cpu_before = cpu_info()
    cmd = ["cargo", "bench", "-p", "pad-file", "--bench", "perf_target", "--locked", "--",
           "--dir", str(scratch), "--out", str(raw)]
    print("실행:", " ".join(cmd), flush=True)
    r = subprocess.run(cmd, cwd=REPO, text=True, encoding="utf-8", errors="replace")
    # 목표 초과도 벤치는 비정상 종료코드를 낸다. 결과 json 이 있으면 측정은 끝난 것이다.
    if not raw.exists():
        sys.exit(EXIT_BENCH_FAILED)
    result = json.loads(raw.read_text(encoding="utf-8"))
    raw.unlink()
    cpu_after = cpu_info()

    result["conditions"] = {
        "date": f"{now:%Y-%m-%d %H:%M} KST",
        "commit": git_rev(),
        "concurrent_load": args.concurrent,
        "cpu_load_pct_before": cpu_before.get("load_pct"),
        "cpu_load_pct_after": cpu_after.get("load_pct"),
        "profile": "cargo bench(release)",
    }
    result["device"] = {
        "cpu": cpu_before.get("name"), "cores": cpu_before.get("cores"), "logical_threads": cpu_before.get("threads"),
        "max_mhz": cpu_before.get("max_mhz"),
        "ram_gb": round(cpu_before["ram_bytes"] / 2**30, 1) if cpu_before.get("ram_bytes") else None,
        "os": platform.platform(), "rustc": run(["rustc", "-V"]).stdout.strip(),
    }
    out = write_new(out_dir, now, json.dumps(result, ensure_ascii=False, indent=2) + "\n")
    print(f"\n결과 저장: {out}")
    bad = [x["id"] for x in result["results"] if x["verdict"] != "통과"]
    print("초과/표본 부족:", bad if bad else "없음")
    sys.exit(EXIT_OVER_TARGET if bad else 0)


def write_new(out_dir, now, text):
    """<날짜>.json, 있으면 <날짜>_<시분초>.json, 또 있으면 번호를 붙인다. 쓰기는 'x' 모드라 절대 덮어쓰지 않는다."""
    names = [f"{now:%Y-%m-%d}.json", f"{now:%Y-%m-%d_%H%M%S}.json"] + [f"{now:%Y-%m-%d_%H%M%S}_{n}.json" for n in range(2, 100)]
    for name in names:
        try:
            with open(out_dir / name, "x", encoding="utf-8") as f:
                f.write(text)
            return out_dir / name
        except FileExistsError:
            continue
    sys.exit(EXIT_BENCH_FAILED)


if __name__ == "__main__":
    main()
