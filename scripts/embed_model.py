#!/usr/bin/env python3
"""뜻으로 찾기 모델(R0740) 파일을 만들고 확인한다 — 모델 파일은 git 에 넣지 않는다(설치 파일에만 실린다).

    python3 scripts/embed_model.py check <모델 폴더>              폴더의 파일 셋이 shell/embed-model.json 의 크기·sha256 과 같은지(표준 라이브러리만)
    python3 scripts/embed_model.py asset <모델 폴더> <나갈 폴더>   릴리스에 따로 올리는 모델 zip(`ergo-model-blink-v1.zip`, 세 파일이 최상위)을 만든다. 앱은 zip 바이트가 아니라 풀어 낸 세 파일의 크기·sha256(manifest `files`)만 본다 — zip 은 업데이트 zip 옆에 리더가 릴리스 때 둔다
    python3 scripts/embed_model.py build <나갈 새 폴더> [--src <원본 폴더>]   원본 `minishlab/blink-multilingual-64M-int8` 을 내려받아(또는 --src 의 파일로) 어휘를 가지치기해 만들고, 결과가 manifest 와 같은지 확인
                                                                    (numpy·safetensors 가 있는 파이썬으로)

가지치기: 토큰 22만 개 가운데 라틴·한글·그리스·한자·가나·숫자·기호와 특수 토큰만 남긴다(125,648 행) — 질의 42개에서 가지치기 전과 같은 점수·임베딩 코사인 1.0000(report §3).
빌드가 가져가는 자리: `${ERGO_TMP:-~/ergo-tmp}/ErgoDesigner/models/blink-v1/`(설치 파일 도구 `installer/build_suite.py --model` 와 윈도 시험 zip 이 이 폴더를 쓴다).
라이선스: 모델 카드 MIT. 학습 데이터(mMARCO·MIRACL·NLI 등)의 사용 조건은 카드가 MIT 라고만 적어 확인하지 못했다 — 배포 전 확인(report §6-8).
"""
import hashlib
import json
import sys
import unicodedata
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MANIFEST = ROOT / "shell" / "embed-model.json"
KEEP = {"LATIN", "HANGUL", "GREEK", "DIGIT", "CJK", "HIRAGANA", "KATAKANA"}


def sha256(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def verify(d: Path, files: list[dict]) -> list[str]:
    bad = []
    for f in files:
        p = d / f["name"]
        if not p.is_file():
            bad.append(f"{f['name']}: 없음")
        elif p.stat().st_size != f["bytes"]:
            bad.append(f"{f['name']}: 크기 {p.stat().st_size} (기대 {f['bytes']})")
        elif sha256(p) != f["sha256"]:
            bad.append(f"{f['name']}: sha256 이 다름")
    return bad


ASSET_NAME = "ergo-model-blink-v1.zip"
FILES = ("config.json", "model.safetensors", "tokenizer.json")


def make_asset(model_dir: Path, out_zip: Path) -> None:
    """모델 세 파일을 같은 바이트가 나오게(고정 시각·고정 압축 단계·이름순) zip 한다 — `installer/build_suite.py` 의 `make_model_asset` 과 같은 방식이다(두 곳이 같은 바이트인지 런처 시험이 본다 — 앱은 zip 바이트를 고정해 두지 않는다)."""
    import zipfile
    with zipfile.ZipFile(out_zip, "w") as z:
        for name in FILES:
            zi = zipfile.ZipInfo(name, date_time=(2026, 1, 1, 0, 0, 0))
            zi.compress_type = zipfile.ZIP_DEFLATED
            zi.external_attr = 0o644 << 16
            z.writestr(zi, (model_dir / name).read_bytes(), compresslevel=9)


def script_of(w: str) -> str:
    import collections
    w = w[2:] if w.startswith("##") else w
    if not w:
        return "OTHER"
    s = collections.Counter(unicodedata.name(ch, "?").split()[0] for ch in w).most_common(1)[0][0]
    cat = unicodedata.category(w[0])
    if cat[0] in "PSZNC":  # 기호·문장부호·공백류는 이름 첫 단어가 제각각 → 글자 범주로 판단
        return "DIGIT" if cat[0] == "N" else "OTHER"
    return s


def prune(src: Path, dst: Path) -> None:
    import numpy as np
    from safetensors import safe_open
    from safetensors.numpy import save_file
    t = json.load(open(src / "tokenizer.json", encoding="utf-8"))
    E = safe_open(str(src / "model.safetensors"), "np").get_tensor("embeddings")
    items = sorted(t["model"]["vocab"].items(), key=lambda x: x[1])
    spec = {a["content"] for a in t["added_tokens"] if a["special"]}
    kept = [(w, i) for w, i in items if w in spec or script_of(w) in KEEP or script_of(w) == "OTHER"]
    new = {w: n for n, (w, _) in enumerate(kept)}
    t["model"]["vocab"] = new
    t["added_tokens"] = [dict(a, id=new[a["content"]]) for a in t["added_tokens"] if a["special"]]
    dst.mkdir(parents=True)
    json.dump(t, open(dst / "tokenizer.json", "w", encoding="utf-8"), ensure_ascii=False)
    save_file({"embeddings": np.ascontiguousarray(E[[i for _, i in kept]])}, str(dst / "model.safetensors"))
    (dst / "config.json").write_bytes((src / "config.json").read_bytes())
    print(f"가지치기: {len(items)} → {len(kept)} 토큰, 행 {E.shape[0]} → {len(kept)}")


def main(argv: list[str]) -> int:
    man = json.loads(MANIFEST.read_text(encoding="utf-8"))
    if len(argv) >= 2 and argv[0] == "check":
        bad = verify(Path(argv[1]), man["files"])
        print("맞음" if not bad else "다름: " + "; ".join(bad))
        return 1 if bad else 0
    if len(argv) >= 3 and argv[0] == "asset":
        src, out = Path(argv[1]), Path(argv[2])
        bad = verify(src, man["files"])
        if bad:
            print("모델 폴더가 manifest 와 다름: " + "; ".join(bad), file=sys.stderr)
            return 3
        out.mkdir(parents=True, exist_ok=True)
        z = out / ASSET_NAME
        make_asset(src, z)
        print(f"{z} {z.stat().st_size} B sha256 {sha256(z)}  (참고용 — zip 바이트는 manifest 에 고정하지 않는다: 앱은 풀어 낸 세 파일의 크기·sha256 만 본다)")
        return 0
    if len(argv) >= 2 and argv[0] == "build":
        out = Path(argv[1])
        if out.exists():
            print(f"이미 있는 폴더는 덮지 않는다: {out}", file=sys.stderr)
            return 2
        src = Path(argv[argv.index("--src") + 1]) if "--src" in argv else None
        if src is None:
            src = out.with_name(out.name + ".src")
            src.mkdir(parents=True)
            for f in man["source"]["files"]:
                url = f"{man['source']['repo']}/resolve/main/{f['name']}"
                print("받는 중:", url)
                urllib.request.urlretrieve(url, src / f["name"])
        bad = verify(src, man["source"]["files"])
        if bad:
            print("원본이 기대와 달라요: " + "; ".join(bad), file=sys.stderr)
            return 3
        prune(src, out)
        bad = verify(out, man["files"])
        print("결과가 manifest 와 같음" if not bad else "결과가 manifest 와 다름: " + "; ".join(bad))
        return 1 if bad else 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
