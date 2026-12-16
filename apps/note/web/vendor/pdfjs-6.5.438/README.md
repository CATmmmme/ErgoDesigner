# PDF.js 6.5.438

- npm 이름: `pdfjs-dist`, 판: `6.5.438`, 라이선스: Apache-2.0 (`LICENSE`).
- 원본: https://registry.npmjs.org/pdfjs-dist/-/pdfjs-dist-6.5.438.tgz
- 프로젝트: https://github.com/mozilla/pdf.js / https://mozilla.github.io/pdf.js/
- 발행일: 2026-11-01 (npm registry time 필드, GitHub Release v6.5.438 2026-11-01).
- 레지스트리 integrity: `sha512-vg8Pw1x+AFKy4AMDvhuWl5cOYV8d698UoEANoFFhc79hqXDnZQqnOXoxw3HG907WHOg1JYOvLhP756boddFxpA==` (내려받은 tgz 의 sha512 와 일치 확인).
- 갱신 방법: 빈 폴더에 위 tgz 를 받아 풀고 `package/build/pdf.min.mjs`·`pdf.worker.min.mjs` 만 덮어쓴다. `cmaps/`·`standard_fonts/` 는 6.4.299 와 바이트 같고 `text_layer.css` 발췌도 같다. 폴더 이름과 `web/index.html`·`web/js/pdfviewer.js`·`tests/js/pdfjs.test.mjs` 의 버전 문자열을 바꾼다.
- 6.5 의 renderer worker(`pdf.renderer.mjs`)는 `GlobalWorkerOptions.rendererSrc` 를 줘야 켜지며 연결하지 않았다 — 그리기는 이전처럼 주 스레드. 출처: https://github.com/mozilla/pdf.js/releases/tag/v6.5.438 (PR 21860).
- `build/pdf.min.mjs`, `build/pdf.worker.min.mjs` 는 내용 그대로. `text_layer.css` 는 `web/pdf_viewer.css` 의 라이선스와 첫 `.textLayer` 절만 발췌.
- `standard_fonts/LiberationSans-*.ttf` 4개는 2026-11-08 에 Liberation Sans 1.x(GPL-2.0+예외)에서 2.1.5(OFL-1.1)로 바꿨다 — 출처·sha256 은 `standard_fonts/SOURCE_LIBERATION.md`. 갱신 때 이 4개와 `LICENSE_LIBERATION` 은 덮어쓰지 않는다.
- 한글·동아시아 PDF 용 `cmaps/`, 기본 글꼴용 `standard_fonts/` 포함(각 폴더 라이선스 포함).
- 앱은 동적 코드 평가·Wasm 을 끄고 로컬 리소스만 사용. JPEG 2000 등 별도 디코더가 필요한 PDF 는 기본 보기 전환을 이용한다. 전체 PDF.js 뷰어·편집기·외부 링크·스크립트 실행 기능은 연결하지 않는다.
