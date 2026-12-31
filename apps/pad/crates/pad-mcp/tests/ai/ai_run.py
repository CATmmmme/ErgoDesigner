"""문제를 `claude -p` 로 하나씩 풀게 하고 기록(stream-json)을 남긴다. 한 번에 넷.
py -3 ai_run.py <ergo-lm.exe> <팩 폴더> <기록 폴더> [문제 이름…]
AI 에게는 ergo-lm 도구만 준다: 내장 도구·다른 MCP·사용자 설정·CLAUDE.md 없음(도구 설명만으로 되는지 본다).
"""
import json, os, pathlib, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
sys.stdout.reconfigure(encoding="utf-8")
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
MODULE = os.environ.get("LM_PROBLEMS", "problems2")
PROBLEMS = __import__(MODULE).PROBLEMS
exe, packs, out = sys.argv[1:4]
names = sys.argv[4:] or list(PROBLEMS)
out = pathlib.Path(out)
out.mkdir(parents=True, exist_ok=True)
empty = out / "cwd"
empty.mkdir(exist_ok=True)
cfg = out / "mcp.json"
cfg.write_text(json.dumps({"mcpServers": {"ergo-lm": {"command": exe, "args": ["--packs", packs]}}}), encoding="utf-8")
CLAUDE = os.path.expanduser(r"~\.local\bin\claude.exe")
MODEL = os.environ.get("LM_MODEL", "opus")


def run(name):
    argv = [CLAUDE, "-p", "--model", MODEL, "--output-format", "stream-json", "--verbose", "--max-budget-usd", "1",
            "--no-session-persistence", "--setting-sources", "", "--strict-mcp-config", "--mcp-config", str(cfg),
            "--tools", "", "--allowedTools", "mcp__ergo-lm__lm_options,mcp__ergo-lm__lm_select,mcp__ergo-lm__lm_check"]
    t = time.time()
    r = subprocess.run(argv, input=PROBLEMS[name]["say"], capture_output=True, encoding="utf-8", cwd=empty, timeout=420)
    (out / f"{name}.jsonl").write_text(r.stdout, encoding="utf-8")
    if r.stderr.strip():
        (out / f"{name}.err").write_text(r.stderr, encoding="utf-8")
    last = [json.loads(x) for x in r.stdout.splitlines() if x.startswith("{")][-1:]
    cost = last[0].get("total_cost_usd") if last else None
    return f"{name}: 종료 {r.returncode} · {time.time() - t:.0f}초 · ${cost}"


with ThreadPoolExecutor(4) as pool:
    for line in pool.map(run, names):
        print(line, flush=True)
