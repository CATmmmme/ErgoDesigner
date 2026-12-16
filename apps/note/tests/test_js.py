"""웹 앱 순수 모듈 시험(node 로 돌림): 링크 파서·색인, 렌더·정화기(XSS), 암호(scrypt 벡터·왕복), 캔버스·그래프·diff."""
from __future__ import annotations

import shutil
import subprocess
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
NODE = shutil.which("node")


@unittest.skipUnless(NODE, "node 가 없어 웹 모듈 시험을 건너뜀")
class JsModuleTests(unittest.TestCase):
    def run_js(self, name):
        r = subprocess.run([NODE, str(HERE / "js" / name)], capture_output=True, text=True, encoding="utf-8", timeout=300)
        last = r.stdout.strip().splitlines()[-1] if r.stdout.strip() else ""
        print(f"{name}: {last}")
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertRegex(last, r"^PASS \d+ FAIL 0$")

    def test_links(self):
        self.run_js("links.test.mjs")

    def test_render_and_sanitizer(self):
        self.run_js("render.test.mjs")

    def test_ergo_link(self):
        """앱 사이 링크(R0726): 링크 글자 조립·__ergoLink 대기열·본문 클릭 → ergo_open·단독판 무동작"""
        self.run_js("ergolink.test.mjs")

    def test_ergo_card(self):
        """앱 사이 링크 카드(R0726 2단계 N2): 카드 모양·[새 값으로] 이름표 고쳐 쓰기·눌러야 peek 한 번·노트 조각은 바로 건너감"""
        self.run_js("ergocard.test.mjs")

    def test_ergo_search(self):
        """한 곳에서 찾기 노트 몫(R0726 3단계): __ergoSearch·VaultIndex.search 결과를 껍데기가 받을 줄로(경로·제목·잘라 본 줄·수정일)·볼트 없음·오류도 답"""
        self.run_js("ergosearch.test.mjs")

    def test_find_mark(self):
        """찾은 글 강조(R0745): 대소문자·NFC/NFD·겹침 합치기·노트 찾기 문법에서 낱말만·편집기 상태(첫 일치·고치면 사라짐)"""
        self.run_js("findmark.test.mjs")

    def test_sense(self):
        """뜻 찾기를 노트 안 찾기에 붙임(R0747): 껍데기 호출 껍질(못 쓰면 null)·글자·뜻 줄 섞기·Ctrl+P 항목 표시·문단 끝 줄"""
        self.run_js("sense.test.mjs")

    def test_ergo_vault(self):
        """ErgoDesigner 한 볼트(R0739) 노트 몫: 연 PC 폴더 볼트를 껍데기에 알림·껍데기가 정한 볼트 읽기·__ergoOpenVault·탭 밖에서는 무동작"""
        self.run_js("ergovault.test.mjs")

    def test_crypto(self):
        self.run_js("crypto.test.mjs")

    def test_sync_names(self):
        """이름 재현(검토 A3·A4, R0453 동기화 0단계): 대소문자만 바꾼 이름이 노트를 지우지 않음, NFD·NFC 한글 이름은 한 id(옛 판에서 갈린 id 는 그대로)"""
        self.run_js("sync_names.test.mjs")

    def test_designer_sync(self):
        """디자이너 안 노트 동기화(R0739 4c): 노트 영역 앞머리 note/·다른 영역 조용히 건너뜀·옛 볼트 거절·패드 문서 제외·꺼낼 수 없는 열쇠·옮기기/되돌리기·applyDesignerLink 배선"""
        self.run_js("designer_sync.test.mjs")

    def test_old_drive_conf(self):
        """옛 Drive 설정(R0609 통로 제거)이 남은 볼트: 동기화 안 붙음·서버 등록 칸·저장값 안 건드림·서버 등록 때 덮임"""
        self.run_js("old_drive_conf.test.mjs")

    def test_merge3(self):
        """동기화 2단계 순수 로직(R0455·R0456): 줄 3방향 병합·json 키 병합(canvas id)·겹침은 null"""
        self.run_js("merge3.test.mjs")

    def test_sync_merge(self):
        """동기화 2단계 저장 연동(R0455): 기기 안 기준본(암호문)으로 409 때 병합, 겹치면·기준본 없으면·낡았으면·이진이면 충돌 사본 그대로"""
        self.run_js("sync_merge.test.mjs")

    def test_sync_rules(self):
        """기기별 선택·일시 중지·충돌·병합(가짜 서버)"""
        self.run_js("sync_rules.test.mjs")

    def test_sync_scenarios(self):
        """두 가상 기기 시나리오(암호 정하기·틀린 암호·바뀐 것만·충돌·삭제·20MB 건너뜀)를 가짜 서버로"""
        self.run_js("sync_scenarios.test.mjs")

    def test_vault_disk(self):
        """화면 없는 동기화 도구의 디스크 볼트: 어댑터 약속·임시 파일 뒤 바꿔치기·진짜 조각·볼트 밖 경로·링크 거절"""
        self.run_js("vault_disk.test.mjs")

    def test_sync_1119(self):
        """결함 찾기 2026-11-19: 하위 .git·node_modules 경로를 설치형처럼 뺌(서버에서 지우지 않음), 429 + Retry-After 다시 보내기"""
        self.run_js("sync_1119.test.mjs")

    def test_disk_scenarios(self):
        """두 기기 시나리오·병합 시나리오를 디스크 볼트로(가짜 서버) — 메모리 볼트와 같은 결과"""
        self.run_js("disk_scenarios.test.mjs")

    def test_sync_view(self):
        """동기화 기록·첫 연결·바이트 판 복원·앱 첫 연결 취소(가짜 서버)"""
        self.run_js("sync_view.test.mjs")

    def test_treeview(self):
        """나무 보기(R0457 3): 목록·자세히(고친 시각·크기)·큰 아이콘(작은 그림만 미리보기), 나무 속성 그대로"""
        self.run_js("treeview.test.mjs")

    def test_loop7(self):
        """학술팀 7회 지적 재현: 받는 도중 로컬 저장은 덮지 않음, stat 권한 오류로 원격을 지우지 않음, JSON 키 __proto__ 병합"""
        self.run_js("loop7.test.mjs")

    def test_loop33a(self):
        """학술팀 33회 A: 속성 종류 동시 저장, 저장 중 편집, YAML 코어 스키마 키·값 따옴표, 안전 정수·천 단위 쉼표"""
        self.run_js("loop33a.test.mjs")

    def test_loop33b(self):
        """학술팀 33회 B: 폴더 DB 설정 읽기 오류, 0~99년·달력 밖 날짜, 속성 이름 변경 수식, CSV 구분자·손상 인용"""
        self.run_js("loop33b.test.mjs")

    def test_canvas_graph_diff(self):
        self.run_js("canvas_graph_diff.test.mjs")

    def test_graph_layers(self):
        self.run_js("graph_layers.test.mjs")

    def test_graph_live(self):
        """그래프 늘 출렁임(R0682): 식은 뒤에도 움직임·범위 한도·움직임 끔/줄이기·숨김 때 쉬기·끌기 흐름·큰 그래프 한도·닫으면 고리 끊김"""
        self.run_js("graph_live.test.mjs")

    def test_dropbot(self):
        """ErgoBot 걷음(R0737): 단추·팔레트 항목·askBot·host 봇 함수·아이콘·ergobot.js 가 없고, 옛 배치 right:"agent" 는 백링크로, 필기 단추는 초점을 옮기지 않음"""
        self.run_js("dropbot.test.mjs")

    def test_blocks(self):
        self.run_js("blocks.test.mjs")

    def test_p2b(self):
        """2차 B: DB 보기 저장 왕복·블록 참조·끼워 보기·단추·즐겨찾기 자리·XSS·내보내기"""
        self.run_js("p2b.test.mjs")

    def test_pages(self):
        """3차 A: 페이지 나무·하위 페이지·제목→파일 이름·페이지 스타일·넓게 보기 옮기기·틀·찾기"""
        self.run_js("pages.test.mjs")

    def test_cards_columns(self):
        """노트 안 카드·끌어 양옆 배치(사용자 2026-10-24): 열 왕복·폭·끌어 놓기·풀기·카드 콜아웃"""
        self.run_js("cards_columns.test.mjs")

    def test_blocks3(self):
        """3차 B: 노션식 블록(색 표시·바꾸기·여러 블록·목차·진행도·카드·수식·도식·AI 부탁 글·읽기 화면·XSS)"""
        self.run_js("blocks3.test.mjs")

    def test_mdtable(self):
        """사용자 2026-10-24: | 표 | 모형·그림 줄(크기·캡션·정렬)·끼운 블록 바꾸기·첨부 폴더 규칙"""
        self.run_js("mdtable.test.mjs")

    def test_panes(self):
        """사용자 2026-10-24: 화면 자유 분할 나무·탭 끌어 옮기기·탭 그룹 순서·저장 검사(web/js/panes/tree.js)"""
        self.run_js("panes.test.mjs")

    def test_tree_select(self):
        """사용자 2026-10-24: 페이지 나무 여러 개 고르기(Ctrl·Shift·사각형·키·글자 찾기)·놓을 자리·옮기기 계획·되돌리기(web/js/pages/select.js)"""
        self.run_js("treesel.test.mjs")

    def test_page_order(self):
        """사용자 2026-10-24: 페이지 목록 직접 순서 — 놓기·Alt+↑↓·처음 출발점·이름 바꾸기/옮기기/휴지통 맞춤(web/js/pages/order.js)"""
        self.run_js("order.test.mjs")

    def test_diagram(self):
        """3차 B 도식(diagram-design 규칙, MIT): 열한 종류 읽기·직각 선·이름표·XSS·내보내기 허용 목록·CSS 한 원본"""
        self.run_js("diagram.test.mjs")

    def test_diagram_serial(self):
        """도식 고치기 창(GUI): 열한 종류 글 ↔ 모형 왕복·읽지 못한 줄 보존·종류 바꾸기·dgedit.css 값"""
        self.run_js("diagram_serial.test.mjs")

    def test_props(self):
        """노트 속성 칸(web/js/props): YAML 왕복 보존·종류 짐작·종류 기록·props.css 값"""
        self.run_js("props.test.mjs")

    def test_ctxmenu(self):
        """우클릭 메뉴(사용자 2026-10-25 노션처럼): 링크 찾기·키보드 이동·기본 메뉴 판단·본문·파일·캔버스 항목"""
        self.run_js("ctxmenu.test.mjs")

    def test_pin_unfold_card(self):
        """사용자 2026-10-25: 탭 고정(순서·닫기 제외·저장 필드)·양옆 배치 한 번에 풀기·배경 '카드 바탕' 막대 값"""
        self.run_js("pin_unfold.test.mjs")

    def test_finish_1025(self):
        """사용자 2026-10-25 마무리: 카드 색 통일·고정 탭 안 닫힘·숨김 경로 따라가기·글 카드 위젯·숨긴 속성 지키기·그래프/홈 숨김·발췌 속성 빼기"""
        self.run_js("finish_1025.test.mjs")

    def test_titlebar(self):
        """사용자 2026-10-25 '제목표시줄도 투명도 똑같이': 설치형 창 틀 끔·웹 판 꺼짐·끌기 자리·단추 밑 머리 줄·창 권한 넷·titlebar.css 값"""
        self.run_js("titlebar.test.mjs")

    def test_tray(self):
        """사용자 2026-10-25 '트레이아이콘 기능': 닫기 → 저장·처음 한 번 안내·숨기기, 끝내기 → 저장 못 한 글이 있으면 안 끝냄, Rust 닫기 막기·메뉴 셋"""
        self.run_js("tray.test.mjs")

    def test_open_files(self):
        """R0672 '런처에 .md 를 끌어 놓음': 볼트 안 경로는 볼트 유지·밖은 그 폴더를 볼트로(알고 있는 볼트가 품으면 그 볼트)·저장 실패면 안 바뀜·잇단 경로·준비 전 줄"""
        self.run_js("openfiles.test.mjs")

    def test_resume_vault(self):
        """R0714 상태 기억: 시작 때 마지막 볼트를 조용히 다시 열지 — 브라우저 안 볼트는 늘, PC 폴더 볼트는 폴더가 읽힐 때만(고르기 창 없음)"""
        self.run_js("resume_vault.test.mjs")

    def test_settings_view(self):
        """사용자 2026-10-25 설정 창 갈래 배치(옵시디언·노션 참고): 찾기·갈래 키보드·저장 단추 흐리기·설정 키 그대로·칸 뒤 흐림 뺌"""
        self.run_js("settings_view.test.mjs")

    def test_db_views(self):
        """DB 보기 모듈(web/js/db) — 옛 phase2/dbview 에서 옮긴 node:test 묶음"""
        r = subprocess.run([NODE, "--test", str(HERE / "js" / "db")], capture_output=True, text=True, encoding="utf-8", timeout=300)
        tail = [l for l in r.stdout.splitlines() if l.startswith(("ℹ pass", "ℹ fail"))]
        print("db:", " · ".join(tail))
        self.assertEqual(r.returncode, 0, r.stdout[-4000:] + r.stderr[-2000:])
        self.assertIn("ℹ fail 0", r.stdout)

    def test_home_edit(self):
        """사용자 2026-10-25: 홈을 노트처럼 편집(.odyssey/home.md, ```home-* 블록) · 홈 카드 위 칸 = 표지 색(머리말 cover)"""
        self.run_js("home_edit.test.mjs")

    def test_calc_tex(self):
        """4차 ①② KaTeX 수식(코드 안 $ 무시·오류·XSS·내보내기)·```calc(단위 변환·차원 오류·한글 변수·use [[노트]]·순환·위험 함수 차단)"""
        self.run_js("calc_tex.test.mjs")

    def test_fileview(self):
        """사용자 2026-10-25: 노트 아닌 파일 보기·편집(PDF 쪽·메모, 그림 확대·자르기, 재생기, csv 표, 글 BOM) · 실행 파일 막음 · CSP blob: 만"""
        self.run_js("fileview.test.mjs")

    def test_htmlview(self):
        """R0690: 볼트 .html 그려 보기 — 파일 종류·그려 보기 주소·CSP(frame-src 한 항목)·Rust 연결 문구"""
        self.run_js("htmlview.test.mjs")

    def test_pdfjs(self):
        """고정 PDF.js 실제 문서 파서·600MB 조각 읽기·원본 SHA-256(회전·글자·그리기는 화면 시험)"""
        self.run_js("pdfjs.test.mjs")

    def test_tauri_fetch(self):
        """R0460: 설치형 fetch 감싸기 — Tauri 내부 통로(ipc·asset)는 원래 fetch, 그 밖 주소만 allow_sync_server 뒤 plugin-http"""
        self.run_js("tauri_fetch.test.mjs")

    def test_vault_atomic(self):
        """원자 저장·끊긴 저장 정리 회귀 시험"""
        self.run_js("vault_atomic.test.mjs")

    def test_recovery(self):
        """가짜 저장소로 복구 후보·복구·휴지통·경합·실패 보존 검사"""
        self.run_js("recovery.test.mjs")

    def test_crash_storage(self):
        self.run_js("crash_storage.test.mjs")

    def test_opt_r0507(self):
        """최적화 R0507 6·7·8: 언급 캐시 = 새로 센 값, 감시 묶음 해석기 1회·같은 색인, 스냅샷 판 2 올림·같은 시각·force 선택 같음"""
        self.run_js("opt_r0507.test.mjs")

    def test_open_kind(self):
        """코드 검토 1차 높음: kind fsa·모르는 종류 볼트는 빈 IDB 로 열지 않고 거절(동기화가 원격 노트를 지우지 않게)"""
        self.run_js("open_kind.test.mjs")

    def test_crash_app(self):
        self.run_js("crash_app.test.mjs")

    def test_storage_retry(self):
        self.run_js("storage_retry.test.mjs")

    def test_loop35(self):
        """학술팀 35회 지적 재현: 지운 도식 대신 다른 도식 저장 안 함, 나무 Tab 깊이, 표 뒤 제목, 잘라내기·그림 붙여넣기·블록 Ctrl+X 글 보존, 손잡이 100자리, 캔버스 되돌리기"""
        self.run_js("loop35.test.mjs")

    def test_loop41(self):
        """학술팀 41회 지적 재현: 자기 연결 여럿 겹침 없음, 코드 펜스 안 열 경계 보존, NFD 링크 해석, 빈 줄 바꾸기 충돌·큰 덩어리 병합, 쉼표 든 파일 링크 왕복, 찾기 뒤 숨은 행 안 지움, 이름 바꾸기에 필터·group·date·cover 따라감"""
        self.run_js("loop41.test.mjs")

    def test_loop45(self):
        """학술팀 45회 지적 재현: 공백 든 순서 열쇠 보존, 백틱 든 odb 펜스 거절, __proto__ 폴더 순서 저장, 따옴표 안 # 보존, 따옴표 키 틀 병합, 읽기 실패 시 틀 안 씀, 같은 노트 틀 동시 적용 차례로, 대상 여럿인 복구 후보 유지"""
        self.run_js("loop45.test.mjs")

    def test_loop49(self):
        """학술팀 49회 지적 재현: 이전 직전 로컬 삭제 묘비, 큰 쪽 번호 자르기, 없는 중심의 지역 그래프, 늦은 복구 비교 버림, 배열 배경 설정 정규화, 페이지 카드 뒤 글 보존"""
        self.run_js("loop49.test.mjs")

    def test_icon_theme(self):
        """딥 테마 하나(R0645): 번짐·테마 고르기 흔적 없음, 판 불투명(그라데이션·떠 있는 창), 입체 포인트·큰 아이콘 도형 값"""
        self.run_js("icon_theme.test.mjs")

    def test_card_bg(self):
        """카드 바탕(R0645): 설정 한 줄(0~60·1 단위·숫자 칸·저장·취소·기본값), 저장 한 숫자 odyssey.card, 옛 키 odyssey.bg·odyssey.skin 은 안 읽고 안 지움"""
        self.run_js("card_bg.test.mjs")

    def test_app_color(self):
        """앱 대표색(R0660): 받은 색이 CSS 변수·배경 아이콘에 덮이고 기본색이면 걷힘, 명령 없으면(브라우저만) 기본 유지, 설정 줄(견본 8·자유 색·기본값·어두운 색 거절 글)"""
        self.run_js("app_color.test.mjs")

    def test_ink(self):
        """S펜 필기 칸(사용자 2026-12-01) 순수 부분: 획 자료 → SVG → 읽기 왕복, 펜 종류·필압·기울기, 지우개, 되돌리기, 믿지 않는 입력, 앱 배선"""
        self.run_js("ink.test.mjs")

    def test_mobile(self):
        """폰(안드로이드) 판 표식·막대 색 알리기(R0688): 판별(설치형 Android 또는 ?mobile)·막대 색·테마 바뀜 알림, 앱 배선·MainActivity.kt 여백·색 파일 자리"""
        self.run_js("mobile.test.mjs")

    def test_loop57(self):
        """학술팀 57회 지적 재현: 숨긴 즐겨찾기, 휴지통과 같은 이름 파일 숨김, 손상 볼트 머리 검증, 되돌아오는 도식 꼭짓점, 결합문자 줄바꿈 속도, 숫자 캡션, 속성 뒤 ^id 보호, 정렬 카드 그림 alias"""
        self.run_js("loop57.test.mjs")

    def test_loop62(self):
        """학술팀 62회 지적 재현: 계산 손잡이 줄 밀림, 펜스 종류·길이, 그래프 보기 묶음 새로 읽기, 빈 [[]] 경로, 설정 폴더 대소문자"""
        self.run_js("loop62.test.mjs")

    def test_loop64(self):
        """학술팀 64회 지적 재현: 파일을 부모 폴더로 덮음, Setext 제목 블록, - - - 구분선, 상속 속성 허용 목록, 이모지 typeAhead, 네 자리 연도, topLevel 속도"""
        self.run_js("loop64.test.mjs")

    def test_loop81(self):
        """학술팀 81회 지적 재현: 창 단추 Enter, 이모지 조합 Enter, 아이콘 서로게이트 자르기, 인용·목록 게으른 이어 쓰기, ~~~ 정보 문자열 백틱"""
        self.run_js("loop81.test.mjs")

    def test_ime_guard(self):
        """한글 조합 Enter·Esc 가드(관리 유닛 요청 2026-12-01): Enter·Esc 처리기는 isImeKeyEvent 로 조합 중 키를 넘긴다(정적)·대화 상자 화면 시험"""
        self.run_js("ime_guard.test.mjs")

    def test_loop85(self):
        """학술팀 85회 지적 재현: 병합·충돌 사본 중 로컬 편집 덮음, 큰 파일 받기 로컬 검사, 상속 속성 파일 이름, 제목 앵커 중복, 공백 코드 스팬, ./ 상대 링크, 블록 선택 끝, 표 바깥 바뀜 되돌리기, 그림 저장 중 편집"""
        self.run_js("loop85.test.mjs")

    def test_loop89(self):
        """학술팀 89회 지적 재현: 동시 휴지통·이름 바꾸기 목적지 덮어쓰기, 빈 목적지 이름 바꾸기·빈 경로 쓰기, 저장 큐 대소문자 경로"""
        self.run_js("loop89.test.mjs")

    def test_loop94(self):
        """학술팀 94회 지적 재현: 속성 종류 읽기 실패 덮어쓰기, 캔버스 끄는 중 바깥 변경, 맞지 않는 닫는 펜스 삭제, 그림 저장 중 되돌리기 dirty, 따옴표 안 콜론 키, 날짜 세 값, 없는 노드 선"""
        self.run_js("loop94.test.mjs")

    def test_loop101(self):
        """학술팀 101회 지적 재현: 같은 노트 제안 동시 받기, 강조 좌표 반올림 멱등, Setext 제목 참조, 목록 게으른 이어 쓰기, 큰 배열 펼치기 스택(merge3·notion), 닫히지 않은 주석 제곱 시간, 상속 속성 MIME"""
        self.run_js("loop101.test.mjs")

    def test_loop107(self):
        """학술팀 107회 지적 재현: 캔버스 file 이름 변경, 옮긴 노트 상대 위키 링크, CSV 바깥 바뀜 구분자, %26 디코딩, 괄호 목적지, 라벨 안 코드, CRLF 빈 문단, 소문자 길이 위치, 닫히지 않은 주석 반복, 언급 줄 수"""
        self.run_js("loop107.test.mjs")

    def test_loop113(self):
        """학술팀 113회 지적 재현: 볼트 바뀐 뒤 늦은 종류 기록 읽기·쓰기, 여러 줄 글 값 그냥 떠나기, 제목 자르기 서로게이트, 날짜 시각 범위, singleFlight 실패 뒤 재실행"""
        self.run_js("loop113.test.mjs")

    def test_loop118(self):
        """학술팀 118회 지적 재현: 볼트 바뀐 뒤 틀 입히기, 설정 읽기 실패 뒤 덮어쓰기, DB 설정 쓰기 순서, 여러 줄 도식 이름 blur, DB 제목 서로게이트, 늦은 본문 묶음 읽기, 표지 캐시 볼트별, 속성 날짜 달력·시각 범위"""
        self.run_js("loop118.test.mjs")

    def test_loop125(self):
        """학술팀 125회 지적 재현: 볼트 바꾸면 나무 되돌리기 비움, DB 설정 연 볼트에 고정·여러 보기 합치기, 배치·순서 읽기 실패 뒤 덮어쓰기 막음, FSA 쓰기 차례, 끼운 첨부 캐시 볼트별, 속성 이름 코드 포인트, 공백 숫자 null"""
        self.run_js("loop125.test.mjs")

    def test_loop132(self):
        """학술팀 132회 지적 재현: DB 설정 재읽기 실패 시 안 씀, 옆 창 본문 저장 닫을 때 연 볼트에, 이름 바꾸는 중 입력 보존, loadDoc·liveIndex·인라인 DB 고른 행 볼트 전환, 복구 접두사 코드 포인트, 날짜 무수정 원문·끝만 있는 구간 거절"""
        self.run_js("loop132.test.mjs")

    def test_loop137(self):
        """학술팀 137회 지적 재현: 바깥 바뀜 다시 읽기 중 입력 보존, 옛 볼트 동기화 결과·DB 칸 편집·그림 덮어쓰기 볼트 고정, 속성 입력 초안 보존, 끝 날짜 켜고 비우면 거절, 시간대 없는 날짜시각 달력"""
        self.run_js("loop137.test.mjs")

    def test_loop142(self):
        """학술팀 142회 지적 재현: DB 행·새 노트 생성 볼트 고정·같은 이름 동시 생성 대기열, 틀 요청 시점 볼트, 휴지통 여러 개 볼트 고정, 시간대 없는 날짜시각 정렬·거르기, 숫자 거르기 NaN 거절, 표 펼친 행 수 유지, 도식 입력칸 유지"""
        self.run_js("loop142.test.mjs")

    def test_loop146(self):
        """학술팀 146회 지적 재현: 그림 저장·가져오기 같은 만들기 대기열, 새 캔버스 볼트 고정, 날짜 정렬 추이성, 인라인 DB 선택 보기마다, 칸 편집기 초안 보존, 중간 NaN 오류, 수식 날짜 공통 파서"""
        self.run_js("loop146.test.mjs")

    def test_loop54a(self):
        """학술팀 54회 지적 재현(1~4): 늦은 칸 그리기가 초점 칸 덮음, 미리보기 속성 칸 옛 본문, 목록 안 코드 펜스 블록 범위, 끄는 중 문서 바뀜"""
        self.run_js("loop54a.test.mjs")

    def test_loop54b(self):
        """학술팀 54회 지적 재현(5~10): db 보기·도구줄·정렬, scrypt 인자, 맥락 메뉴, 노트 내보내기"""
        self.run_js("loop54b.test.mjs")

    def test_htmlscripts(self):
        """R0690 후속: .html 보기에서 스크립트를 끈 경로 기억(끈 채 유지·지난 탭 다시 열기는 끈 채·이름 바꾸기 따라감)"""
        self.run_js("htmlscripts.test.mjs")

    def test_tab_lock(self):
        """R0524: 브라우저 저장소 볼트는 navigator.locks 로 탭 하나만 쓰고 나머지는 읽기 전용, 잠금 API 가 없으면 예전대로"""
        self.run_js("tab_lock.test.mjs")

    def test_high4(self):
        """높음 4건 재현(고치기 전엔 실패가 정상): H1 캐시 지움 3갈래·H2 받기 vs 미저장 입력·H3 바깥 변경 2갈래·H4 CP949 노트 2갈래·R1~R39 검토 회차별 결함(R36~R39 = 6차: 삭제 중 입력·시작된 저장 vs 바깥 판·큰 파일 받기 표식·큰 노트 감시 병합); R49·R50 = 구조 정리 재현(볼트 전환 중 동기화의 kv 키 오염·writeNote 의 bad/보류 우회 — 구조 교체 전엔 실패가 정상)"""
        self.run_js("high4.test.mjs")

    def test_app_1119(self):
        """결함 찾기 2026-11-19 묶음 A: 다른 기기가 바꾼 app.json 다시 읽기·HTML 내보내기가 끼운 노트 본문을 기다림·동기화로 지운 열린 탭을 닫고 남은 탭을 다시 보임"""
        self.run_js("app_1119.test.mjs")

    def test_export_paper(self):
        """HTML 내보내기 용지 색 고르기(흰 종이 기본·어두운 판)·마지막 값 기억·흰 종이는 인쇄 :root[data-print] 값 그대로 읽기(사용자 2026-11-21)"""
        self.run_js("export_paper.test.mjs")

    def test_core_parity(self):
        """R0625 3단계 첫 묶음: Rust 핵심(WASM)의 scrypt·SHA-256·HMAC·PBKDF2·diff·merge3·JSON 병합을 옛 JS 구현(tests/js/legacy)과 난수 수천 건으로 견줌 — 출력이 한 글자라도 다르면 실패"""
        self.run_js("core_parity.test.mjs")

    def test_core_yaml_parity(self):
        """R0625 3단계 둘째 묶음: Rust 핵심(WASM)의 YAML 읽기·머리말 읽기·쓰기·속성 고치기(db/yaml·db/frontmatter·props/propyaml)를 옛 JS 구현(tests/js/legacy)과 난수 15만 건(한글·이모지·CRLF·탭·따옴표 종류·목록·큰 수·짝 없는 서로게이트·U+FFFE)으로 견줌 — 값·모양·키 순서·바이트·오류 글이 한 글자라도 다르면 실패. 알려진 차이는 홀로 있는 CR 머리말의 쓰기 거절(옛 판이 글을 깨뜨리는 경우)"""
        self.run_js("core_yaml_parity.test.mjs")

    def test_core_notes_parity(self):
        """R0625 3단계 셋째 묶음: Rust 핵심(WASM)의 wordCount(낱말·글자 수)를 옛 JS 구현(tests/js/legacy/links.js)과 난수 약 1만 건·전 코드 포인트(짝 없는 서로게이트 포함) 214만 건으로 견줌 — 값이 한 글자라도 다르면 실패. 링크·태그·제목·가림·parseNote 의 Rust 판은 실측에서 느려 JS 에 남음(커밋 aa4bf36)"""
        self.run_js("core_notes_parity.test.mjs")

    def test_core_layered_parity(self):
        """R0625 3단계 넷째 묶음: Rust 핵심(WASM)의 도식 층 배치 엔진(layered)을 옛 JS 구현(tests/js/legacy/diagram-layout.js)과 난수 약 2만 건(층 배치 직접 호출 14,500건·글 → 전체 배치 5,500건: 0~60 노드·되돌이·자기 고리·겹변·없는 노드·같은 이름·분수·0·음수·NaN·무한 크기·모든 모양·네 방향·한글·이모지·짝 없는 서로게이트·수백 노드)로 견줌 — 실수는 비트까지(-0 도 구분) 같아야 하고 한 자리라도 다르면 실패"""
        self.run_js("core_layered_parity.test.mjs")

    def test_core_blocks_parity(self):
        """R0625 3단계 다섯째 묶음: Rust 핵심(WASM)의 블록 나무(parseBlocks)를 웹에 남은 JS 판(blocks/model.js 의 parseBlocksJs)과 약 2.6만 건(줄 토큰 판 무작위 노트 2만·중첩 6천·이 저장소 md 글·손 고른 경계: 목록·인용·알림·펜스·제목·구분선·setext·수식·표·머리말·CRLF·줄끝 글자·짝 없는 서로게이트·빈칸 글자)으로 견줌 — 줄 배열과 블록 나무(키 순서·값·부모 연결)가 한 곳이라도 다르면 실패. WASM 을 못 올렸을 때의 대신 길(parseBlocksJs)도 같이 견줌"""
        self.run_js("core_blocks_parity.test.mjs")

    def test_core_review(self):
        """R0625 결함 찾기 1회차(note-rust-core 1) 지적 A~J 고정: WASM 메모리에 키·암호가 안 남음(A)·WASM 을 못 올려도 앱이 뜸(B)·서로게이트 낱개·1e400·깊은 중첩 JSON 병합이 옛 판과 같음(C)·scrypt 인자 상한(E)·u32 접힘(F)·글 경계 서로게이트(I)·getBuiltinModule 없는 Node(J)"""
        self.run_js("core_review.test.mjs")

    def test_html_scripts_default_off(self):
        """R0748 폰 결함 찾기 1회차: 폰은 볼트 안 .html 스크립트를 기본으로 끈다(defaultOff) — 사용자가 켠 경로만 돈다, 평소(데스크톱)는 그대로"""
        self.run_js("html_scripts.test.mjs")

    def test_crypto_vectors(self):
        """R0625: 새 vaultcrypto 가 옛 판이 고정 난수로 만든 정답표(core/tests/vectors/crypto.json)와 같은 표를 만들고 그 암호문·표식을 풂 — Rust 판 시험도 같은 표를 읽음"""
        self.run_js("crypto_vectors.test.mjs")

    def test_interleave(self):
        """무작위 교차 하네스(구조 정리 1단계): 볼트·가짜 서버·kv·타이머의 비동기 일을 시드로 섞어 앱·동기화·바깥 쓰기를 교차한다 — 입력 손실 0·바깥 판 손실 0·옛 볼트가 새 볼트에 안 씀·사본 U+FFFD 없음·bad 원본 안 덮음·정리 뒤 보류 0. 환경변수 SEEDS·SEED·ALL·APP_REV 는 tests/js/interleave.test.mjs 머리"""
        self.run_js("interleave.test.mjs")


if __name__ == "__main__":
    unittest.main()
