"""WASM 팩 실행기 ↔ 파이썬 엔진 값 견주기 판정(R0625·R0626·R0627).

    cargo run --release -p pad-sel --features wasmtime --example wasm_compare -- diff --engine wasmtime --cases <사례.jsonl> --out dump.jsonl
    python3 scripts/sel_wasm_diff.py dump.jsonl --rust-diff ../../../ErgoPacks/packs/scripts/rust_diff.py [--float-rel 1e-12] [--json report.json]

예제가 쏟은 줄(`{"i","tool","fn","in","py":{"ok"|"err"},"wasm":{…}}`)을 셀렉터(비공개 저장소 ErgoPacks 의 `packs/`)의 `rust_diff.py` 와 같은 규칙으로 견준다
(키·순서·글·정수·불은 정확히, 실수는 비트가 같으면 exact · 상대 1e-12 이내면 near · 실수를 찍은 글은 수로 읽어 같은 기준 — 셀렉터 R0627).
판정 코드를 두 벌 두지 않으려고 그 파일을 읽어 쓴다(읽기만). 표준 라이브러리만 쓴다.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import statistics
import sys
from pathlib import Path


def load_rust_diff(path: Path):
    spec = importlib.util.spec_from_file_location("rust_diff", path)
    if spec is None or spec.loader is None:
        raise SystemExit(f"읽을 수 없음: {path}")
    mod = importlib.util.module_from_spec(spec)
    sys.modules["rust_diff"] = mod  # dataclass 가 모듈을 찾는다
    spec.loader.exec_module(mod)
    return mod


def as_reply(side: dict) -> str:
    """엔진 응답(글 또는 오류 문장)을 sidecar 응답 한 줄 꼴로 감싼다 — `rust_diff.compare_lines` 의 입력."""
    if "ok" in side:
        return json.dumps({"type": "result", "json": side["ok"]}, ensure_ascii=False)
    return json.dumps({"type": "protocol_error", "error": side["err"]}, ensure_ascii=False)


def pct(values: list[float], p: float) -> float:
    s = sorted(values)
    return s[min(len(s) - 1, round(p * (len(s) - 1)))] if s else 0.0


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("dump", type=Path, nargs="+", help="wasm_compare diff 가 쓴 JSONL(여러 개면 이어서 센다)")
    ap.add_argument("--rust-diff", type=Path, required=True)
    ap.add_argument("--float-rel", type=float, default=1e-12)
    ap.add_argument("--strict-bits", action="store_true", help="근접도 어긋남으로 센다")
    ap.add_argument("--json", type=Path, help="집계를 JSON 으로도 쓴다")
    args = ap.parse_args()
    rd = load_rust_diff(args.rust_diff.expanduser())
    report = rd.Report()
    py_ms: dict[str, list[float]] = {"calc": [], "candidates": []}
    wasm_ms: dict[str, list[float]] = {"calc": [], "candidates": []}
    both_err = 0
    for dump in args.dump:
        with dump.open(encoding="utf-8") as fh:
            for line in fh:
                if not line.strip():
                    continue
                d = json.loads(line)
                tool = d["tool"] if d["fn"] == "calc" else f'{d["tool"]}:{d["fn"]}'
                case = rd.Case(tool, d["in"], f'{dump.name}:{d["i"] + 1}')
                diffs, tally, payload = rd.compare_lines(as_reply(d["py"]), as_reply(d["wasm"]), args.float_rel)
                both_err += "err" in d["py"] and "err" in d["wasm"]
                report.add(case, diffs, tally, payload, args.strict_bits)
                py_ms[d["fn"]].append(d["py_us"] / 1000)
                wasm_ms[d["fn"]].append(d["wasm_us"] / 1000)
    print(rd.summary(report))
    print(f"  (두 엔진이 모두 오류 문장으로 답한 건 {both_err}건 — 같은 문장이면 어긋남 아님)")
    for fn in ("calc", "candidates"):
        if py_ms[fn]:
            print(
                f"  {fn}: 파이썬 중앙 {statistics.median(py_ms[fn]):.3f} ms · WASM 중앙 {statistics.median(wasm_ms[fn]):.3f} ms"
                f" ({len(py_ms[fn])}건, 한 번씩 — 속도는 speed 모드가 따로 잰다)"
            )
    if args.json:
        out = rd.report_json(report)
        out["both_error_sentences"] = both_err
        args.json.write_text(json.dumps(out, ensure_ascii=False, indent=1), encoding="utf-8")
    return 1 if report.mismatch else 0


if __name__ == "__main__":
    raise SystemExit(main())
