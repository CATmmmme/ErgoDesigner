# KaTeX (2026-10-25)

| 꾸러미 | 버전 | 라이선스 |
|---|---|---|
| katex | 0.19.1 | MIT (`LICENSE`) |

npm 꾸러미의 `dist/` 에서 그대로 복사(고친 곳 없음). 인터넷 없이 동작 — CDN 을 쓰지 않는다.

| 파일 | 크기 | sha256 |
|---|---|---|
| `katex.mjs` (ESM, 앱·node 시험이 바로 불러옴) | 603,305 B | `5f0c3749f8b28ce1a63b68de34d3950bb4aa1a9e0130865e4b09ecc9a250c8b7` |
| `katex.min.css` | 24,793 B | `00e0b094171b07f58422075f469b4feac2b2f7bce1aeec943c08da4d697f4dcf` |
| `fonts/*.woff2` (20개, woff·ttf 는 안 가져옴 — CSS 가 woff2 를 먼저 고르므로 안 불림) | 합 259,792 B | |

`fonts/OFL.txt` (2026-11-08): KaTeX 저장소·npm 꾸러미에는 글꼴 라이선스 파일이 없어 저작권·예약 글꼴명은 KaTeX 글꼴 파일의 name 표(https://github.com/KaTeX/KaTeX/tree/main/fonts 의 KaTeX_*.ttf, 저작권 Design Science 2009-2010·Khan Academy 2014-2018, 예약 글꼴명 KaTeX_<이름>, 라이선스 SIL OFL-1.1)에서 옮기고, 전문은 SIL 공식 https://openfontlicense.org/documents/OFL.txt (sha256 `1d361a8f8e8ce6e68457dcd93fb56e162e6baa3bbb7e7573a290d44399f6b57e`)에서 그대로 붙였다.

다시 받기(빈 폴더에서):

```
npm init -y
npm install --ignore-scripts --save-exact katex@0.19.1
# node_modules/katex/dist/katex.mjs · katex.min.css · fonts/*.woff2 와 node_modules/katex/LICENSE 를 이 폴더로
```

CSP(`style-src 'self'`) 메모: KaTeX 는 모양을 `node.style`(CSSOM)로 넣어 CSP 에 걸리지 않는다. 몇몇 SVG(늘어나는 괄호·겹표시)는
`setAttribute("style", …)` 로 넣어 막히므로, 앱(`web/js/blocks/tex.js`)이 그린 뒤 그 값을 CSSOM 으로 옮겨 단다.
설정: `trust: false`(\href·\htmlClass 등 막음), `throwOnError: true`(오류는 원문을 빨간 테두리로), `maxExpand: 500`, `maxSize: 50`.
