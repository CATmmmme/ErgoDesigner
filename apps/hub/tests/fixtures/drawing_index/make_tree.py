# -*- coding: utf-8 -*-
"""도면 검색 시험 자료 — 지어낸 폴더 트리(회사 자료·실제 이름 없음).
사용: python make_tree.py <출력 폴더> [제품 폴더 수=40] [씨앗=7]
<출력>/도면루트 아래에 분류·업체·제품 폴더와 DWG·PDF 파일을 만든다. 제외 시험용으로 '폐기' 분류와 'old' 말이 든 폴더,
묶음(괄호 안이 날짜·범위) 폴더, 괄호 없는 폴더, 빈 폴더, 대소문자 섞인 .DWG 확장자를 넣는다. 같은 입력이면 같은 트리가 나온다.
"""
import os
import random
import sys

out = sys.argv[1]
n = int(sys.argv[2]) if len(sys.argv) > 2 else 40
rng = random.Random(int(sys.argv[3]) if len(sys.argv) > 3 else 7)
root = os.path.join(out, "도면루트")
CLASSES = ["기계", "전기", "판재", "조립", "폐기"]
VENDORS = ["가나상사", "다라공업", "마바기계", "ABC", "사아"]
STEMS = ["브라켓", "축", "플레이트", "커버", "MK", "핀", "받침", "BRACKET", "HOLDER", "가이드"]
os.makedirs(root, exist_ok=True)


def put(path, data=b"x"):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(data)


made = 0
i = 0
while made < n:
    i += 1
    cls = rng.choice(CLASSES)
    vendor = rng.choice(VENDORS)
    stem = rng.choice(STEMS)
    name = "%s-%03d" % (stem, i)
    shape = rng.random()
    base = os.path.join(root, cls)
    if shape < 0.12:                         # 묶음: 괄호 안이 날짜·범위
        base = os.path.join(base, "묶음(2026-%02d)" % rng.randint(1, 12))
        prod = os.path.join(base, "%s(%s)" % (name, vendor))
    elif shape < 0.22:                       # 괄호 없는 폴더
        prod = os.path.join(base, vendor, name)
    elif shape < 0.30:                       # old 말이 든 폴더
        prod = os.path.join(base, "old_%s" % vendor, "%s(%s)" % (name, vendor))
    else:
        prod = os.path.join(base, vendor, "%s(%s)" % (name, vendor))
    exts = rng.choice([[".dwg", ".pdf"], [".DWG"], [".pdf"], [".dwg", ".dxf", ".pdf"], [".Dwg", ".step"]])
    for e in exts:
        put(os.path.join(prod, name + e))
    if rng.random() < 0.3:                   # 제품 폴더 바로 아래 한 단계
        sub = os.path.join(prod, "상세(%s)" % vendor)
        put(os.path.join(sub, name + "_상세.dwg"))
    if rng.random() < 0.1:
        os.makedirs(os.path.join(root, cls, "빈폴더%d" % i), exist_ok=True)
    made += 1
print(root)
