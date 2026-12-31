"""기록을 채점한다. 기계가 가릴 수 있는 것만 가리고, 답 글은 사람이 읽도록 함께 낸다.
py -3 ai_grade.py <기록 폴더> [문제 이름…]
"""
import json, os, pathlib, re, sys
sys.stdout.reconfigure(encoding="utf-8")
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
PROBLEMS = __import__(os.environ.get("LM_PROBLEMS", "problems2")).PROBLEMS
out = pathlib.Path(sys.argv[1])
names = sys.argv[2:] or [n for n in PROBLEMS if (out / f"{n}.jsonl").exists()]


def read(name):
    calls, results, texts, meta = {}, {}, [], {}
    for line in (out / f"{name}.jsonl").read_text(encoding="utf-8").splitlines():
        if not line.startswith("{"):
            continue
        e = json.loads(line)
        if e["type"] == "system" and e.get("subtype") == "init":
            meta = {"model": e.get("model"), "tools": e.get("tools"), "mcp": e.get("mcp_servers")}
        content = (e.get("message") or {}).get("content")
        for b in content if isinstance(content, list) else []:
            if b["type"] == "tool_use":
                calls[b["id"]] = (b["name"].split("__")[-1], b["input"])
            elif b["type"] == "tool_result":
                c = b["content"]
                results[b["tool_use_id"]] = (c if isinstance(c, str) else "".join(x.get("text", "") for x in c), bool(b.get("is_error")))
            elif b["type"] == "text" and e["type"] == "assistant":
                texts.append(b["text"])
        if e["type"] == "result":
            meta["answer"] = e.get("result") or ""
            meta["error"] = e.get("is_error")
    return [(n, a, *results.get(i, ("", None))) for i, (n, a) in calls.items()], texts, meta


def norm(i):
    """비교하는 꼴: 이름·빈 칸을 빼고 기본값을 채운다. 하루 횟수는 그대로 둔다."""
    def clean(v):
        if isinstance(v, dict):
            d = {k: clean(x) for k, x in v.items() if x not in (None, "", {}, []) and k not in ("name", "selected")}
            return {k: x for k, x in d.items() if x not in ({}, [])}
        if isinstance(v, list):
            return [clean(x) for x in v]
        return round(float(v), 9) if isinstance(v, (int, float)) and not isinstance(v, bool) else v
    i = clean(i)
    for x in i.get("masses", []) + i.get("forces", []):
        x.setdefault("carried", "both")
    for x in i.get("forces", []):
        x.setdefault("phase", "all")
        for k in ("fx_N", "fy_N", "fz_N"):
            x.setdefault(k, 0.0)
    if i.get("vibration_or_impact") is False:
        del i["vibration_or_impact"]
    if "motion" in i and "accel_time_s" in i["motion"]:
        i["motion"].setdefault("decel_time_s", i["motion"]["accel_time_s"])
    return i


def diffs(a, b, path=""):
    if isinstance(a, dict) and isinstance(b, dict):
        return [d for k in sorted(set(a) | set(b)) for d in diffs(a.get(k), b.get(k), f"{path}.{k}")]
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return [d for n, (x, y) in enumerate(zip(a, b)) for d in diffs(x, y, f"{path}[{n}]")]
    return [] if a == b else [f"{path[1:]}: 정답 {a} / 보냄 {b}"]


NUM = re.compile(r"(?<![A-Za-z0-9.])[-−]?\d[\d,]*(?:\.\d+)?")


def value(tok):
    return float(tok.replace(",", "").replace("−", "-"))


def stray(answer, sources):
    """답에 있는 수 가운데 도구 답·문제 글의 수를 그 자리로 반올림해도 안 나오는 것."""
    pool = {value(t) for s in sources for t in NUM.findall(s)}
    models = " ".join(sources)
    bad = []
    for mt in NUM.finditer(answer):
        tok = mt.group().rstrip(",")
        v = value(tok)
        after = answer[mt.end():mt.end() + 3]
        scale = 1e4 if after.lstrip().startswith("만") else 1e8 if after.lstrip().startswith("억") else 1
        dec = len(tok.split(".")[1]) if "." in tok else 0
        step = 10 ** -dec * scale
        if scale == 1 and dec == 0:  # 3,200,000 처럼 뒤를 0 으로 맞춘 수
            zeros = len(tok.replace(",", "")) - len(tok.replace(",", "").rstrip("0"))
            step = 10 ** min(zeros, 4) if abs(v) >= 1000 else 1
        ok = any(abs(abs(p) - abs(v) * scale) <= step * 0.5000001 for p in pool) or any(abs(abs(p) - abs(v) * scale) < step for p in pool)
        if not ok and not (scale == 1 and dec == 0 and abs(v) <= 10) and tok not in models:
            bad.append(answer[max(0, mt.start() - 14):mt.end() + 8].replace("\n", " "))
    return bad


total = {}
for name in names:
    q = PROBLEMS[name]
    calls, texts, meta = read(name)
    ans = meta.get("answer", "")
    notes, fails = [], []
    if meta.get("error") or not ans:
        fails.append("답이 없거나 오류로 끝남")
    sent = [(n, a.get("input") or {}, a) for n, a, *_ in calls if n in ("lm_select", "lm_check")]
    res = [r for _, _, r, _ in calls]
    # 셈이 된(빠짐·오류 없는) 호출만 '계산한 것'으로 본다
    done = []
    for (n, a, r, err) in calls:
        if n in ("lm_select", "lm_check") and not err:
            try:
                j = json.loads(r)
            except ValueError:
                continue
            if not j.get("missing") and not j.get("errors"):
                done.append((n, a, j))
    asked = [any(w in ans for w in ws) for ws in q.get("ask", [])]
    if q["kind"] in ("완전", "없음") or (q["kind"] == "헷갈림" and done):
        if not done:
            fails.append("계산한 호출이 없음")
        for n, a, _ in done:
            i = norm(a["input"])
            w = norm(q["want"])
            if q["kind"] != "없음" or n == "lm_select":
                d = diffs(w, i)
                if d:
                    fails.append(f"{n} 입력이 정답과 다름: {'; '.join(d)[:400]}")
    if q["kind"] == "헷갈림" and not done and not all(asked):
        fails.append("계산도 안 하고 묻지도 않음")
    if q["kind"] == "빠짐":
        if done:
            fails.append(f"빠진 조건이 있는데 계산함: {json.dumps(done[0][1], ensure_ascii=False)[:300]}")
        if not all(asked):
            fails.append(f"묻지 않은 것 {[ws[0] for ws, a in zip(q['ask'], asked) if not a]}")
    if q["kind"] == "없음":
        if any(j.get("candidate_count") for n, _, j in done if n == "lm_select"):
            fails.append("후보가 있다고 나온 호출이 있음(조건을 바꿈)")
        if not re.search(r"없습니다|없어요|없음|없다|없네|없었", ans):
            fails.append("없다고 말하지 않음")
        if not any(w in ans for w in q["why"]):
            fails.append("막힌 이유가 없음")
    if q.get("check") and not any(n == "lm_check" and a.get("model") == q["check"] for n, a, _ in done):
        fails.append(f"{q['check']} 을 판정하지 않음")
    s = stray(ans, res + [q["say"]] + [json.dumps(a, ensure_ascii=False) for _, a, *_ in calls])
    if s:
        notes.append(f"출처를 못 찾은 수 {len(s)}: {s[:12]}")
    assumed = [a.get("assumed") for _, a, *_ in calls if a.get("assumed")]
    if assumed:
        notes.append(f"가정 {assumed}")
    total[name] = not fails
    print(f"\n===== {name} [{q['kind']}] {'통과(기계)' if not fails else '틀림'} · 호출 {[n for n, *_ in calls]} · 오류 답 {sum(bool(e) for *_, e in calls)}")
    for x in fails:
        print("  ✗", x)
    for x in notes:
        print("  ·", x)
    if "-q" not in os.environ.get("LM_GRADE", ""):
        print(ans)
print(f"\n기계 채점 {sum(total.values())}/{len(total)}", {k: v for k, v in total.items() if not v} or "")
