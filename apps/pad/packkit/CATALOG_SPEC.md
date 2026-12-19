# 표준 카탈로그 JSON 규격 (`catalog/1`)

PDF 에서 읽은 것을 계산 코드가 쓰는 중간 파일 하나에 담는 규격이다. 계산하는 사람은 이 JSON 만 보고 코드를 짜고 PDF 를 다시 열지 않는다.
검사는 `python check_catalog.py <파일 또는 폴더>` — 오류 0 이어야 다음 단계로 간다.
`[사용자 2026-12-18]` 이 붙은 값은 사용자가 정했다. 새 팩부터 적용하고 이미 있는 제조사 자료·팩·도구 이름은 바꾸지 않는다.

## 원칙

- **출처 필수.** 식·표·형번·예제·unclear 마다 쪽(`page`)을 적는다.
- **인쇄 그대로.** 식을 정리하지 않고 단위를 바꾸지 않는다. 환산·정리는 계산 코드 몫이고 거기서 주석으로 남긴다.
- **모르면 `unclear`.** 추측으로 채우지 않는다. 까닭을 적는다.
- **한 JSON = 한 PDF = 한 노트 폴더** `[사용자 2026-12-18]`. 여러 PDF 를 쓰는 시리즈는 JSON 을 나눈다.
- **제조사마다 팩 하나** `[사용자 2026-12-18]`. 이 규격의 카탈로그는 제조사 팩(`manufacturer` 와 같은 이름)에 들어간다. 제조사가 아닌 계산기·편람은 이 규격이 아니라 `SELECTOR`·`BOOK` 팩에 넣는다(PACK_RULES.md 첫 표).

## 파일 자리

```
<작업>/catalog/<manufacturer>/<series>.json        이 규격의 JSON (폴더 이름 = manufacturer, 파일 이름 = series)
<작업>/notes/<manufacturer>/<series>/               노트 폴더 (아래 '노트·감사 파일')
<작업>/notes/<manufacturer>/<series>/results/<id>.json   선정 결과 사례 (아래 '선정 결과 사례 파일') [사용자 2026-12-18]
```

모두 저장소 밖 작업 폴더에 둔다. 제조사 자료라 공개 저장소에 넣지 않는다(PACK_RULES.md '공개 저장소에 넣지 않는 것').

## 맨 위

| 키 | 필수 | 꼴 | 뜻 |
|---|---|---|---|
| `spec` | 예 | `"catalog/1"` `[사용자 2026-12-18]` | 규격 판. 없으면 옛 자료로 본다(`--legacy` 일 때만 경고) |
| `manufacturer` | 예 | `[A-Z][A-Z0-9_]*` `[사용자 2026-12-18]` | 제조사 id. 폴더 이름과 같다 |
| `series` | 예 | `[A-Za-z0-9][A-Za-z0-9_-]*` | 파일 이름(확장자 뺀 것)과 같다 |
| `source` | 예 | 객체 하나 | 아래 '출처 블록' |
| `formulas` `tables` `models` `examples` `unclear` | 예 | 배열(없으면 `[]`) | 아래 각 절. `null` 은 안 된다 |
| `description` | 아니요 | 글자 | 이 파일이 다루는 범위 한두 줄 |
| `conventions` | 아니요 | `{이름: 글자}` | 표 읽는 규칙(병합 칸·괄호 값·줄표 뜻 등) |

규격에 없는 맨 위 키는 검사가 막지 않는다. 다만 계산 코드가 읽는 키는 위 다섯 절 안에 둔다.

## 출처 블록 `source`

| 키 | 필수 | 꼴 | 뜻 |
|---|---|---|---|
| `file` | 예 | 글자 | PDF 경로(PDF 뿌리 기준 상대, `/` 구분) |
| `sha256` | 예 | 소문자 16진 64자 | PDF 지문. `--pdf-root` 로 실제 파일과 견준다 |
| `pages_total` | 예 | 정수 ≥ 1 | PDF 전체 쪽 수 |
| `language` | 예 | 글자 | `ko`·`en`·`ja` 처럼 |
| `printed_page_format` | 예 | 글자 | 인쇄 쪽번호 꼴 설명(예 `X-<n>`). 인쇄 쪽번호가 없으면 `""` |
| `catalog_no` `title` `edition` | 아니요 | 글자 | 카탈로그 번호·제목·판 |
| `pages_read` | 아니요 | 정수 배열 | 읽은 PDF 쪽 번호(1 ~ `pages_total`) |
| `scanned` | 아니요 | 참거짓 | 글자층 없는 스캔본 |
| `notes` | 아니요 | 글자 | 그 밖의 한 줄 |

이 밖의 키는 오류다 — 출처 모양을 하나로 맞추려는 규칙이다.

## 쪽 표기

- `page`: PDF 쪽(1부터, PDF 보기 프로그램의 쪽 번호). 정수, `1 ≤ page ≤ pages_total`.
- `pages`: 여러 쪽에 걸친 것만. 정수 배열. `page` 와 함께 써도 된다.
- `printed_page`: 종이에 인쇄된 쪽번호 글자 그대로(`"X-12"`). 없으면 경고(인쇄 쪽번호가 없는 PDF 는 무시해도 된다).
- 쪽 그림 파일 이름은 `p<page>.png` — `page` 와 같은 수.

## 수치 `{value, unit}` `[사용자 2026-12-18]`

```json
{"value": 9.87, "unit": "kN", "desc": "기본 동정격하중", "printed": "9.87"}
```

- `value`: 유한한 숫자, 또는 숫자가 아닌 인쇄 값이면 글자. 참거짓은 안 된다.
- `unit`: 인쇄 표기 그대로(`kN`·`N·m`·`min⁻¹`). 무차원은 `"-"`. 빈 글자는 안 된다.
- `desc`(뜻)·`printed`(인쇄 글자 그대로, 자릿수 확인용)·`digits`(인쇄 유효 자릿수)는 선택.
- 같은 단위의 숫자 묶음은 `{"L": 30.0, "W": 20.0, "unit": "mm"}` 처럼 `unit` 하나를 같이 둔다.

## `formulas` — 식

| 키 | 필수 | 뜻 |
|---|---|---|
| `id` | 예 | 인쇄 식 번호(겹치지 않음). 번호가 없으면 `<쪽>-<순번>` 으로 짓고 `notes` 에 '지은 번호' |
| `page` · `printed_page` | 예 · 권장 | 쪽 |
| `expr` | 예 | 인쇄 그대로의 식 글자 |
| `result` | 예 | `{symbol, unit, desc}` |
| `vars` | 예 | `{기호: {unit, desc}}` |
| `name` `conditions` `notes` | 아니요 | 이름·쓰는 조건·메모 |

## `tables` — 표

| 키 | 필수 | 뜻 |
|---|---|---|
| `name` | 예 | 겹치지 않는 이름 |
| `page` · `printed_page` | 예 · 권장 | 쪽 |
| `columns` | 예 | 열 이름 글자 배열(인쇄 머리글 그대로) |
| `rows` | 예 | 행 배열. 각 행의 길이 = `columns` 길이 |
| `units` | 아니요 | `{열 이름: 단위}` |
| `notes` | 아니요 | 병합 칸·각주 |

## `models` — 형번

| 키 | 필수 | 뜻 |
|---|---|---|
| `model` | 예 | 인쇄 형번(겹치지 않음) |
| `page` · `printed_page` | 예 · 권장 | 쪽 |
| 나머지 | – | 수치는 `{value, unit}` 이나 `unit` 이 든 숫자 묶음 |

## `examples` — 카탈로그 계산 예제

시험의 정답이 된다. 하나도 빠뜨리지 않는다. 예제가 없으면 `[]` 로 두고 `unclear` 에 `what` 이 `예제 없음` 으로 시작하는 줄을 둔다.

| 키 | 필수 | 뜻 |
|---|---|---|
| `id` | 예 | 겹치지 않는 이름 |
| `page` · `printed_page` | 예 · 권장 | 쪽 |
| `formulas` | 예 | 쓴 식의 `formulas[].id` 배열(없는 id 는 오류) |
| `inputs` · `outputs` | 예 | `{이름: 수치}`. 출력에는 `printed` 를 적는다 |
| `title` `computable` `notes` | 아니요 | 제목·이 JSON 만으로 계산되는가·메모 |

## `unclear` — 모르는 것

| 키 | 필수 | 뜻 |
|---|---|---|
| `page` 또는 `pages` | 예 | 쪽 |
| `what` · `why` | 예 | 무엇이·왜 애매한가 |
| `decision_needed` | 아니요 | 사람이 정해야 하면 `true` |
| `answer` | 아니요 | 받은 답과 날짜(`"… [사람 2026-12-18]"`) |

## 노트·감사 파일

노트 폴더 `<작업>/notes/<manufacturer>/<series>/` 하나에 JSON 하나다. `check_catalog.py --notes-root <작업>/notes` 로 본다.

| 파일 | 누가 | 내용 |
|---|---|---|
| `p<page>.png` | 추출자 | 쪽 그림(130 dpi, 흐린 첨자는 300 dpi). 공개 저장소·git 에 넣지 않는다 |
| `text.txt` 또는 `text.md` | 추출자 | 쪽 글자(변수 설명·표 대조용, 식은 그림으로 읽는다) |
| `SOURCE.txt` | 추출자 | 아래 꼴. `sha256` 이 JSON 과 같아야 한다 |
| `NOTES.md` | 추출자 | 머리 `## 출처`·`## 읽은 쪽`·`## 해석과 까닭`·`## unclear` |
| `AUDIT.md` | 감사자(추출자와 다른 사람·에이전트) | 머리 `## 대조 범위`·`## 결과`·`## 고친 것`. `## 결과` 아래 첫 줄은 `오기: <수> · 누락: <수>` — 둘 다 0 이어야 통과 |

```
file: acme/xg.pdf
sha256: <64자>
pages_total: 40
rendered: [12, 13, 14]
dpi: 130
```

## 선정 결과 사례 파일 (`tool-result/1`)

제조사 선정 도구(웹·프로그램)가 낸 **결과 PDF** 에서 입력과 결과 값을 읽어 둔 파일이다. 쓰임은 `use` 로 가른다 — 기본은 시험 정답(`golden`)이다 `[사용자 2026-12-18]`.

```json
{
  "spec": "tool-result/1",
  "manufacturer": "ACME",
  "tool": {"name": "ACME 선정 도구", "version": "결과 PDF 에 찍힌 판"},
  "source": {"file": "results/r1.pdf", "sha256": "<64자>", "pages_total": 2, "made": "PDF 에 찍힌 날짜 글자"},
  "target_tool": "acme_xg",
  "use": "golden",
  "inputs":  {"mass": {"value": 10, "unit": "kg", "page": 1, "field": "질량"}},
  "outputs": {"life": {"value": 1234.5, "unit": "km", "page": 2, "field": "정격수명", "printed": "1234.5"}},
  "map": {"mass_kg": "mass"},
  "unclear": []
}
```

| 키 | 필수 | 뜻 |
|---|---|---|
| `tool` | 예 | 선정 도구 이름·판 |
| `source` | 예 | 결과 PDF 의 `file`·`sha256`·`pages_total` |
| `target_tool` | 예 | 이 사례로 시험할 우리 도구 id. 제조사 접두가 없으면 경고 `[사용자 2026-12-18]` |
| `use` | 예 | `golden`(시험 정답) 또는 `data`(팩 자료로도 씀 — 사람이 건마다 허락) |
| `inputs` · `outputs` | 예 | 수치 + `page`(결과 PDF 쪽) + `field`(결과 PDF 의 칸 이름 그대로) |
| `map` | 아니요 | 우리 도구 입력 키 → `inputs` 이름 |
| `unclear` | 아니요 | 위 `unclear` 와 같은 꼴 |

- **옮기지 않는 것:** 결과 PDF 의 사용자 이름·회사·부서·제목 칸·연락처. `author`·`user`·`company`·`customer`·`email`·`phone`·`address` 키와 이메일 꼴 글자는 검사가 오류로 막는다.
- 결과 PDF 는 제조사 서버의 계산이라 식이 없다. 차이가 나면 우리 계산을 고치기 전에 그 도구가 쓴 가정(하중계수·단위·반올림)을 먼저 `unclear` 에 적는다.
- 허용 오차는 `printed` 의 마지막 자리 반 단위다(예 `1234.5` → ±0.05) `[사용자 2026-12-18]`.
