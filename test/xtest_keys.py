#!/usr/bin/env python3
"""진짜 키보드 입력 도우미(R0726 3단계 결함 찾기 1회차 1) — Xvfb 에서 X 의 XTEST 확장(libXtst)으로 키를 누른다. xdotool 이 없는 PC용.
쓰는 법: python3 -I test/xtest_keys.py <DISPLAY> <폴더>      (`--probe` 면 라이브러리·화면만 확인하고 0/3 으로 끝)
약속(껍데기 `--bench-search` 와 같은 폴더): 껍데기가 `<폴더>/ready-<이름>` 에 '프로그램'을 쓰면 한 번 실행하고 `<폴더>/ack-<이름>` 을 쓴다. `<폴더>/stop` 이 생기면 끝낸다.
프로그램은 줄마다 하나: `chord <키 이름>...`(앞에서부터 누르고 거꾸로 뗀다 — 예: chord Control_L Shift_L period) · `type <글자들>`(글자마다 누르고 뗀다) · `wait <밀리초>`.
"""
import ctypes
import os
import sys
import time


def load(disp):
    X = ctypes.cdll.LoadLibrary("libX11.so.6")
    T = ctypes.cdll.LoadLibrary("libXtst.so.6")
    X.XOpenDisplay.restype = ctypes.c_void_p
    X.XOpenDisplay.argtypes = [ctypes.c_char_p]
    dpy = X.XOpenDisplay(disp.encode())
    if not dpy:
        raise OSError("화면을 못 연다: " + disp)
    X.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
    X.XStringToKeysym.restype = ctypes.c_ulong
    X.XStringToKeysym.argtypes = [ctypes.c_char_p]
    X.XFlush.argtypes = [ctypes.c_void_p]
    T.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
    T.XTestFakeMotionEvent.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_ulong]
    return X, T, dpy


def main():
    probe = "--probe" in sys.argv
    args = [a for a in sys.argv[1:] if a != "--probe"]
    disp = args[0]
    try:
        X, T, dpy = load(disp)
    except OSError as e:
        print("XTEST 를 쓸 수 없다:", e, file=sys.stderr)
        return 3
    if probe:
        return 0
    d = args[1]
    kc = lambda n: X.XKeysymToKeycode(dpy, X.XStringToKeysym(n.encode()))

    def press(names):
        codes = [kc(n) for n in names]
        if not all(codes):
            raise ValueError("모르는 키: " + " ".join(names))
        for c in codes:
            T.XTestFakeKeyEvent(dpy, c, 1, 0)
        for c in reversed(codes):
            T.XTestFakeKeyEvent(dpy, c, 0, 0)
        X.XFlush(dpy)
        time.sleep(0.08)

    T.XTestFakeMotionEvent(dpy, -1, 600, 400, 0)  # 창 맨 앞(탭 웹뷰) 위에 포인터를 둔다 — 창 관리자가 없는 Xvfb 에서 키가 그 창으로 간다
    X.XFlush(dpy)
    while not os.path.exists(os.path.join(d, "stop")):
        for f in sorted(os.listdir(d)) if os.path.isdir(d) else []:
            if not f.startswith("ready-") or os.path.exists(os.path.join(d, "ack-" + f[6:])):
                continue
            name = f[6:]
            try:
                prog = open(os.path.join(d, f), encoding="utf8").read().splitlines()
                time.sleep(0.2)
                for line in prog:
                    cmd, _, rest = line.partition(" ")
                    if cmd == "chord":
                        press(rest.split())
                    elif cmd == "wait":  # 밀리초 — 화면이 바뀔 틈
                        time.sleep(int(rest) / 1000)
                    elif cmd == "type":
                        for ch in rest:
                            press([ch])
                time.sleep(0.4)
            except Exception as e:  # 모르는 키 등 — 껍데기 쪽이 '입력 안 들어감'으로 실패를 본다
                print("실패:", name, e, file=sys.stderr)
            open(os.path.join(d, "ack-" + name), "w").write("1")
        time.sleep(0.1)
    return 0


sys.exit(main())
