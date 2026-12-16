"""전송 경계 시험 전용 가짜 보조. 실제 계산·성능 측정에는 쓰지 않는다. 첫 인자 = 동작 방식."""
import json
import os
import sys
import time

mode = sys.argv[1]
ready = {"type": "ready", "tools": ["test"], "catalogs": {"test": "aa"}, "pid": os.getpid()}
if mode == "init-tools":
    ready["tools"] = ["other"]
elif mode == "init-catalog":
    ready["catalogs"] = {"test": "bb"}
elif mode == "init-no-catalogs":
    del ready["catalogs"]
# `--pack <폴더>` 마다 그 폴더 pack.json 의 tools·catalogs 를 합친다(실제 보조 sidecar.py 와 같은 약속).
rest = sys.argv[2:]
for flag, folder in zip(rest[::2], rest[1::2]):
    assert flag == "--pack", flag
    with open(os.path.join(folder, "pack.json"), encoding="utf-8") as f:
        pack = json.load(f)
    if os.path.exists(os.path.join(folder, "app", "crash.txt")):
        sys.exit(3)  # 실제 보조에서 팩 모듈 import 가 예외로 끝나는 경우
    if os.path.exists(os.path.join(folder, "app", "skew.txt")):
        ready["catalogs"]["skew"] = "zz"  # 팩 pack.json 에 없는 카탈로그 지문을 내는 경우
    ready["tools"] += pack["tools"]
    ready["catalogs"].update(pack["catalogs"])


def send(**fields):
    print(json.dumps(fields), flush=True)


for line in sys.stdin:
    request = json.loads(line)
    if request["type"] == "init":
        if mode == "slow-init":
            time.sleep(20)
        send(request_id=request["request_id"], **ready)
        if mode == "no-read":
            time.sleep(60)
        continue
    rid, rid_echo = request["request_id"], request["id"]
    if mode == "hang":
        time.sleep(60)
    elif mode == "bad-id":
        send(type="result", request_id=rid + 1, id=rid_echo, json="{}", ms=0.0)
    elif mode == "bad-type":
        send(type="once_result", request_id=rid, id=rid_echo)
    elif mode == "malformed":
        print("not-json", flush=True)
    elif mode == "eof":
        break
    elif mode == "partial":
        sys.stdout.write('{"type":"result"}')
        sys.stdout.flush()
        break
    elif mode == "protocol-error":
        send(type="protocol_error", request_id=rid, id=rid_echo, message="계산 요청 처리 실패: 시험")
    elif mode == "no-json":
        send(type="result", request_id=rid, id=rid_echo, ms=0.0)
    else:
        send(type="result", request_id=rid, id=rid_echo, json=json.dumps(request["input"]), ms=0.5)
