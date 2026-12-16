# ErgoDesigner

기계 설계자를 위한 윈도 데스크톱 앱. 창 하나에서 세 탭을 쓴다.

| 탭 | 하는 일 |
|---|---|
| 허브 | 도면 찾기·목차, BOM 비교·검사, 할 일, 바로가기, 떠 있는 시계·도구 상자 |
| 노트 | 마크다운 폴더를 그대로 쓰는 노트. 링크·표·보드·달력·수식 |
| 패드 | 단위가 있는 계산서, 부품·선정 카드, 교재 인용 |

자료는 내 PC 에 파일로 저장된다. 여러 기기를 맞추는 동기화는 직접 켠 서버로만 하고, 서버에는 암호문만 올라간다.

## 필요한 것

윈도 10·11, WebView2 런타임(보통 윈도에 들어 있음).

부품·선정 자료 팩은 이 저장소에 없다. 없어도 앱은 열리고, 팩을 쓰는 카드만 비어 있다.

## 빌드

Rust stable(GNU 툴체인)과 MinGW-w64 가 필요하다. MinGW 의 `bin` 폴더를 PATH 에 넣고 저장소 맨 위에서:

```
cargo build --release --locked -p ergo-designer
```

리눅스에서 윈도용으로 교차 빌드하려면 `test/build.sh release windows`, 설치 파일은 `installer/build_suite.py`(머리말에 사용법).

## 폴더

| 폴더 | 내용 |
|---|---|
| `shell/` | 창·탭·트레이·검색을 맡는 껍데기 |
| `apps/hub` `apps/note` `apps/pad` | 탭마다의 화면과 기능 |
| `orca-ui/` | 세 탭이 같이 쓰는 색·아이콘·공용 코드 |
| `installer/` | 설치 파일 만들기 |
| `test/` | 창을 띄우는 시험과 빌드 스크립트 |
| `vendor/` | 고쳐서 쓰는 외부 라이브러리(고친 내용은 각 폴더의 `ODYSSEY-PATCH.md`) |

## 시험

| 어디서 | 명령 |
|---|---|
| 저장소 맨 위, `apps/hub`, `apps/pad` | `cargo test` |
| `apps/pad/crates/pad-app` | `node --test tests/*.test.js` |
| `apps/note` | `node --test tests/js/*.test.mjs` |

허브 시험은 임시 파일을 짧은 시간에 많이 만들고 바꾼다. 백신이 이것을 랜섬웨어로 보고 막을 수 있으니 시험용 PC 나 가상 머신에서 돌린다.

코드 주석에 나오는 `docs/…` 설계 문서와 `R0000` 꼴 번호는 개발 기록을 가리키며 이 저장소에 없다.

## 라이선스

MIT([LICENSE](LICENSE)). 함께 싣는 외부 소프트웨어의 고지는 [THIRD_PARTY_NOTICES.txt](THIRD_PARTY_NOTICES.txt).
