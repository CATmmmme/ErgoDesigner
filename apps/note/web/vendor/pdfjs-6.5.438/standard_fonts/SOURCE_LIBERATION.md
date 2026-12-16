# Liberation Sans 2.1.5 (SIL OFL-1.1)

2026-11-08 에 pdf.js 6.5.438 이 싣고 온 Liberation Sans 1.07.4(GPL-2.0 + Red Hat 글꼴 예외) 4개를 2.x 로 바꿨다. 파일 이름은 pdf.js 가 찾는 그대로.

- 출처: https://github.com/liberationfonts/liberation-fonts/releases/tag/2.1.5 → `liberation-fonts-ttf-2.1.5.tar.gz`
  (https://github.com/liberationfonts/liberation-fonts/files/7261482/liberation-fonts-ttf-2.1.5.tar.gz), 발행 2021-09-30
- 묶음 sha256: `7191c669bf38899f73a2094ed00f7b800553364f90e2637010a69c0e268f25d0` (2,385,008 B)
- 라이선스: SIL Open Font License 1.1 — `LICENSE_LIBERATION` 은 묶음의 `LICENSE` 원문 그대로(sha256 `93fed46019c38bbe566b479d22148e2e8a1e85ada614accb0211c37b2c61c19b`)

| 파일 | 크기 | sha256 |
|---|---|---|
| LiberationSans-Regular.ttf | 410,712 B | `76d04c18ea243f426b7de1f3ad208e927008f961dc5945e5aad352d0dfde8ee8` |
| LiberationSans-Bold.ttf | 414,456 B | `788abee4c806d660e8aee46689dd8540cd4bb98da03dcc9d171ce3efd99a9173` |
| LiberationSans-Italic.ttf | 415,816 B | `e5bae5c4cde31f22142753855f4f8fb86da6ff39955ed3c0a11248b0d16948b0` |
| LiberationSans-BoldItalic.ttf | 408,996 B | `698da70fc191cc5f33ad4d6d3fe830fe4624b898ea2e3169955928b7c491f1ee` |

바꾸기 전(1.07.4) sha256: Regular `f8ace1f8…221f`, Bold `361c61b8…dddc`, Italic `832b4406…f512`, BoldItalic `a224075a…c281d`.
확인: `tests/js/pdffont_screen.mjs` — 글꼴을 싣지 않은 Helvetica 4종 PDF 의 글줄 폭이 1.x 때와 ±0.01 안.
알려진 한계: 2.1.5 에는 U+2011(줄 안 바뀌는 하이픈)이 없다(1.07.4 에는 있었음). 글꼴을 싣지 않은 표준 글꼴 PDF 가 `/uni2011` 을 쓰고 pdf.js 의 `useSystemFonts` 가 꺼져 있을 때만 그 글자가 빠진다. 노트 보기(`web/js/pdfviewer.js`)는 `useSystemFonts` 를 정하지 않아 pdf.js 기본값(브라우저에서 켜짐)으로 시스템 글꼴을 쓰므로 영향이 없고, 글꼴 파일은 OFL 예약 글꼴 이름 때문에 고치지 않는다. 시험 `tests/js/pdffont_screen.mjs`.
