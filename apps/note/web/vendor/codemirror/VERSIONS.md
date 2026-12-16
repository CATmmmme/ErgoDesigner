# CodeMirror 6 묶음 (2026-10-24 12:17)

`codemirror-6.bundle.js` 는 아래 고정 버전을 esbuild 0.28.2 로 한 파일 ESM 으로 묶은 것이다(빌드 단계 없이 앱이 바로 불러온다).
모두 MIT — 전문은 `LICENSES.txt`(23개 꾸러미).

| 꾸러미 | 버전 |
|---|---|
| @codemirror/state | 6.7.6 |
| @codemirror/view | 6.43.15 |
| @codemirror/commands | 6.11.1 |
| @codemirror/language | 6.13.1 |
| @codemirror/lang-markdown | 6.5.2 (따라옴: lang-html 6.4.12, lang-css 6.3.1, lang-javascript 6.2.5) |
| @codemirror/autocomplete | 6.20.4 |
| @codemirror/search | 6.7.2 |
| @lezer/highlight | 1.2.5 (따라옴: common 1.5.4, lr 1.4.11, markdown 1.8.1, html 1.3.13, css 1.3.9, javascript 1.5.6) |
| 그 밖 | style-mod 4.1.4, w3c-keyname 2.2.8, crelt 1.0.7, @marijn/find-cluster-break 1.0.4, @codemirror/lint 6.9.7, @codemirror/streamparser 6.0.0 |

다시 묶기(빈 폴더에서):

```
npm init -y
npm install --ignore-scripts --save-exact @codemirror/state@6.7.6 @codemirror/view@6.43.15 @codemirror/commands@6.11.1 @codemirror/language@6.13.1 @codemirror/lang-markdown@6.5.2 @codemirror/autocomplete@6.20.4 @codemirror/search@6.7.2 @lezer/highlight@1.2.5 esbuild@0.28.2
npx esbuild build-entry.js --bundle --format=esm --minify --legal-comments=none --outfile=codemirror-6.bundle.js
```

## 묶은 뒤 고친 곳 한 줄(CSP)

style-mod 4.1.4 는 문서(document)에는 `<style>` 요소로 CSS 를 넣는데, 앱의 CSP `style-src 'self'` 가 이를 막는다(머리 없는 Edge 에서 확인, 2026-10-24).
묶은 파일에서 `if(!e.head&&e.adoptedStyleSheets&&r.CSSStyleSheet)` 를 `if(e.adoptedStyleSheets&&r.CSSStyleSheet)` 로 바꿔
문서에서도 만든 스타일시트(adoptedStyleSheets)를 쓰게 했다 — CSP 를 풀지 않고 CodeMirror 기본 모양이 들어간다.
다시 묶으면 이 한 줄을 다시 바꾼다. 고친 뒤 576,494 B, sha256 `16442a0445646fa1580bb8e6f1c309ecf51441e8e2469c8925e560e6d49a69fc`(2026-10-25 R0446: 안 쓰는 내보내기 12개 뺌, 595,574 → 576,494 B).

R0747 2회차(2026-12-11): 노트 안 찾기의 뜻 줄이 CodeMirror 와 같은 글자 일치 셈을 쓰도록 `getSearchQuery`·`setSearchQuery`·`SearchQuery` 내보내기를 더했다(build-entry.js 에 적음). 묶은 파일 끝에는 같은 내보내기를 손으로 이었다 —
`;export{Ts as SearchQuery,ir as setSearchQuery};export const getSearchQuery=i=>{let e=i.field(Ut,!1);return e?e.query.spec:Oh(i)};`(`Ut`·`Ts`·`ir`·`Oh` 는 묶음 안의 이름이라 다시 묶으면 번호가 바뀌고, build-entry.js 가 대신 내보낸다).
이은 뒤 576,624 B, sha256 `edf3cf546556c1761b944364475cc57b3237043a7506d6d7656f1597417f110e`.

고른 까닭: 2차 블록 편집(쓰는 자리에서 바로 보이는 편집)은 CodeMirror 6 의 Decoration·WidgetType 으로 같은 md 글 위에 얹는다 — 파일은 계속 md.
