#!/usr/bin/env python3
"""R0716 ②-D 장면 16 도우미: Xvfb 화면 하나에서 ErgoDesigner 껍데기를 눌러 몰고(XTEST) 찍는다(GDK).
사용: wb_shots_designer.py shot <png 경로> | click <x> <y> | key <키이름> | size
키 입력·마우스는 X 의 XTEST 확장(libXtst), 화면 찍기는 GDK 루트 창 — 이 기기에 xdotool·xwd 가 없어 직접 쓴다.
shortcut: 좌표는 1280x800 화면 기준 고정값(레이아웃이 바뀌면 wb_shots_designer.sh 의 좌표를 다시 잰다)."""
import ctypes, sys, time
import gi
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk

X = ctypes.CDLL("libX11.so.6")
T = ctypes.CDLL("libXtst.so.6")
X.XOpenDisplay.restype = ctypes.c_void_p
X.XKeysymToKeycode.restype = ctypes.c_ubyte
X.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
X.XStringToKeysym.restype = ctypes.c_ulong
dpy = X.XOpenDisplay(None)
assert dpy, "DISPLAY 를 열 수 없음"


def click(x, y):
    T.XTestFakeMotionEvent(ctypes.c_void_p(dpy), 0, x, y, 0); X.XFlush(ctypes.c_void_p(dpy)); time.sleep(0.15)
    T.XTestFakeButtonEvent(ctypes.c_void_p(dpy), 1, 1, 0); T.XTestFakeButtonEvent(ctypes.c_void_p(dpy), 1, 0, 0); X.XFlush(ctypes.c_void_p(dpy))


def key(name):
    kc = X.XKeysymToKeycode(ctypes.c_void_p(dpy), X.XStringToKeysym(name.encode()))
    T.XTestFakeKeyEvent(ctypes.c_void_p(dpy), kc, 1, 0); T.XTestFakeKeyEvent(ctypes.c_void_p(dpy), kc, 0, 0); X.XFlush(ctypes.c_void_p(dpy))


def shot(path):
    root = Gdk.get_default_root_window()
    w, h = root.get_width(), root.get_height()
    Gdk.pixbuf_get_from_window(root, 0, 0, w, h).savev(path, "png", [], [])


cmd = sys.argv[1]
if cmd == "shot": shot(sys.argv[2])
elif cmd == "click": click(int(sys.argv[2]), int(sys.argv[3]))
elif cmd == "key": key(sys.argv[2])
elif cmd == "size":
    root = Gdk.get_default_root_window(); print(root.get_width(), root.get_height())
