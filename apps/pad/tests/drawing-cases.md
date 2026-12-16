# 작도 사례표 (입력 → 기대 모양)

패드 작도 핵심(`web/drawing/`)의 정답표. 드래프트(OdysseyDraft) 시험의 손계산 사례를 옮겼고, 한 줄에 시험 하나(`tests/drawing.*.test.mjs`, 시험 이름 앞 `[ID]`)가 대응한다. `tests/drawing.cases.test.mjs` 가 표와 시험이 일대일인지 확인한다.
출처 열의 약어: `snap_kinds`·`tracking`·`temporary_track`·`dynamic_input`·`function_keys` = OdysseyDraft `tests/draft2d/test_*.py`, `hangul_keys` = `apps/draft2d/hangul_keys.py`.
좌표 규약: 각도는 도, 반시계 +, 호는 (중심, 반지름, 시작각, 부호 있는 sweep).

## 객체 스냅

| ID | 입력 | 기대 모양 | 출처 |
|---|---|---|---|
| C-SNAP-01 | 이름 `end`·`Endpoint`·`NON`·숫자 문자열, OFF 비트(16384) | 비트 END 1 … PAR 8192, 모르는 이름·32768 은 오류, OFF 면 후보 0개 | snap_kinds names_aliases_and_bits |
| C-SNAP-02 | 선 (0,0)-(10,0), 호 (0,0) r2 0°→90° | END: 선 (0,0)(10,0), 호 (2,0)(0,2) | snap_kinds existing_end |
| C-SNAP-03 | 선 (0,0)-(10,0) · 호 (0,0) r2 0°+180° | MID: (5,0) · 호 중간 (0,2) (현 중점 (0,0) 아님) | snap_kinds existing_end |
| C-SNAP-04 | 원 (4,5) r3 | CEN: (4,5) | snap_kinds existing_end |
| C-SNAP-05 | 원 (1,2) r3 · 호 (0,0) r2 350°+120° | QUA: (4,2)(1,5)(-2,2)(1,-1) · 호는 (2,0)(0,2) 만 | snap_kinds quadrants |
| C-SNAP-06 | 선 y=0 (0..10) 과 선 x=2 (-2..2) | INT: (2,0) 하나 | snap_kinds existing_end |
| C-SNAP-07 | 치수 p1(4,5) p2(6,7) | NOD: (4,5)(6,7) | snap_kinds node_golden |
| C-SNAP-08 | 선 y=0 에 base (3,4) · base (12,4) · 원 r5 에 base (10,0) · base (0,0) | PER: (3,0) · 없음(선분 밖) · (5,0)(-5,0) · 없음 | snap_kinds perpendicular |
| C-SNAP-09 | 선 (0,0)-(6,6), base (4,0) | PER: (2,2) | snap_kinds perpendicular_oblique |
| C-SNAP-10 | 원 r5, base (10,0) · 호 0°+90° · base (5,0) · base (1,0) · 선 | TAN: (2.5,±√18.75) · 위쪽 하나 · (5,0) 하나 · 없음 · 없음 | snap_kinds tangent |
| C-SNAP-11 | base 없이 PER+TAN → 둘째 점 (3,4)·(10,0) | 지연 후보 3개(point 없음) → (3,0) / (2.5,±√18.75), 지연이 아닌 후보를 풀면 오류 | snap_kinds deferred |
| C-SNAP-12 | 선 y=0 에 커서 (3,4)·(12,4) · 원 r10 에 (3,4) · 호 0°+90° r5 에 (-10,0) | NEA: (3,0) · (10,0) · (6,8) · (0,5) | snap_kinds nearest |
| C-SNAP-13 | 선 y=0, END+NEA, 커서 (0.8,0.1) | 반경 1 이면 (0,0)(NEA 가 더 가까워도 END 우선), 반경 0.2 면 (0.8,0) | snap_kinds nearest_lowest |
| C-SNAP-14 | 선 (0,0)-(1,0), 선 (2,1)-(2,2) · 평행한 두 선 | INT 없음, APP (2,0) · 평행은 APP 도 없음 | snap_kinds apparent |
| C-SNAP-15 | 선 (0,0)-(1,1) 커서 (4,0) · 선 안쪽 커서 · 호 0°+90° r2 커서 (-3,0) | EXT: (2,2) · 없음 · 호 밖 각도의 원 위 점 (-2,0) | snap_kinds extension |
| C-SNAP-16 | 선 (0,0)-(1,1), base (1,3), 커서 (6,4) · base 없음 | PAR: (4,6) · 없음 | snap_kinds extension_and_parallel |
| C-SNAP-17 | 길이 0 선, 반지름 0 원·호 | 모든 스냅 후보 0개 | snap_kinds degenerate |
| C-SNAP-18 | 원 r=1e155, base (2e155,0) | TAN 두 점이 유한: x≈5e154, \|y\|≈8.66e154 | snap_kinds huge_circle |

## 추적·직교

| ID | 입력 | 기대 모양 | 출처 |
|---|---|---|---|
| C-TRK-01 | 극 증분 90·45·30·15° 로 기준 (0,0), 길이 10 근처(오차 0.02) · 추가각 36.8699° · 각도 밖 | (0,10)·(7.0711,7.0711)·(8.6603,5)·(9.6593,2.5882), 추가각은 (8,6), 각도 밖은 null, 증분 22.5/18/10/5 의 각 개수는 360/증분 | tracking increment_directions |
| C-TRK-02 | 증분 90·45·30·15 의 모든 각, 길이 10 | 모든 사분면에서 그 각의 점으로 투영 | tracking each_increment |
| C-TRK-03 | 획득점 (2,0)(0,3) 커서 (2.04,3.03) · 획득 (0,0)(0,4) 45° 커서 (2.01,2.01) · 획득 (0,0) 커서 (8,0.02) | 교점 (2,3)(추적선 2개) · 교점 (2,2) · 투영 (8,0) | tracking two_acquired |
| C-TRK-04 | 같은 점에 0.5 초 머묾 / 벗어났다 다시 / 이미 획득한 점에 다시 / 8점 | 0.5 초 때 획득, 머무는 동안 다시 획득 안 함(남은 시간 null), 같은 점 재획득은 해제, 최대 7점(오래된 것부터 버림) | tracking acquire_release |
| C-TRK-05 | 직교, 기준 (2,2) 커서 (10,3) · (3,10) | (10,2) · (2,10) | temporary_track tk_ortho |
| C-TRK-06 | 스냅점·추적·직교·극·격자가 모두 가능한 커서 | osnap > 객체 추적 > 직교/극 > 격자 순, Shift 는 임시로 직교를 반대로(극 추적은 그동안 쉼), 켠 모드만 쓴다 | tracking priority |
| C-TRK-07 | 극 45° 추적 중 길이 10 만 입력 | 기준 + 10∠45° = (7.0711,7.0711) | tracking length_only |

## 좌표·동적 입력·명령 진행

| ID | 입력 | 기대 모양 | 출처 |
|---|---|---|---|
| C-IN-01 | 기준 (10,20), `20,30` `@20,30` `#20,30` `10<36.8699` `@10<36.8699` | 상대 기본이면 (30,50)(30,50)(20,30)(18,26)(18,26), 상대 기본 아니면 `20,30` 은 (20,30) | dynamic_input line_absolute_relative |
| C-IN-02 | `12,` 커서 (100,42) · `,7` | (12,42) · (커서 x,7) | dynamic_input tab_lock |
| C-IN-03 | 기준 (10,20), 길이 10 잠금 커서 (10,120) · 각 30° 잠금 커서 (110,20) 길이 100 · 둘 다 | (10,30) · 길이 100 각 30° · 입력값 그대로 | dynamic_input tab_lock |
| C-IN-04 | `틀린좌표`, `1,a` | 입력 오류 메시지, 도형·상태 불변 | dynamic_input invalid_input |
| C-IN-05 | `LINE 10,20` 뒤 동적 `20,30` 와 명령줄 `@20,30` | 두 선의 모양이 같다: (10,20)-(30,50) | dynamic_input match_command_line |
| C-IN-06 | `CIRCLE 3,4 7.125` | 원 중심 (3,4) 반지름 7.125 | dynamic_input circle |
| C-IN-07 | `ARC` 중심 (0,0) 시작 (2,0) 끝 (0,2) | 호 (0,0) r2 0°+90°, 끝이 시작보다 앞이면 반시계로 360° 안에서 돌린다 | (신규, 드래프트 3점 호 규약) |
| C-IN-08 | `DIM` (0,0) (3,4) 위치 (0,5) | 치수 값 5, 도형 id 부여 | (신규) |
| C-IN-09 | 도형 둘 추가 → `U` → 다시 추가 | 마지막 도형이 사라지고 id 는 다시 쓰지 않는다 (S1, S3) | undo_diff |
| C-IN-10 | `LINE` 종료 후 빈 Enter | 직전 명령(LINE)이 다시 시작 | commands |
| C-IN-11 | `LINE 0,0` 추적 방향 45° 에서 `10` | (7.0711,7.0711) 에 선 | tracking length_only |
| C-IN-12 | `CIRCLE 0,0` 후 반지름 0 · `-3` · 중심과 같은 점 | 오류, 도형 안 생기고 명령은 계속 | dynamic_input invalid_input |

## F키·한글

| ID | 입력 | 기대 모양 | 출처 |
|---|---|---|---|
| C-KEY-01 | 도면 밖에서 F1~F12, Ctrl+F/G/L/B/U, Esc | 모두 handled:false (패드 단축키로) | function_keys, 패드 7절 11행 |
| C-KEY-02 | 도면 안에서 F3 F7 F8 F9 F10 F11 F12 · F8↔F10 · Ctrl+F/G/L/B/U | 각 모드가 뒤집힌다, 직교와 극 추적은 배타, Ctrl 키는 한글 IME 상태(key 가 다른 글자)여도 물리 키(code)로 같은 뜻 | function_keys |
| C-KEY-03 | 도면 안 Esc: 명령 중 → 선택만 → 아무것도 없음 | cancel → clear-selection → 처리 안 함 | function_keys escape |
| C-KEY-04 | 도면 안 F4·F5·F6 | handled:false (F5 는 패드 전체 다시 계산에 양보) | 패드 7절 11행 |
| C-KOR-01 | `ㅣㅑㅜㄷ` `ㅊㅑㄱㅊㅣㄷ` `ㅁㄱㅊ` `ㅇㅑㅡ` | line / circle / arc / dim 명령 | hangul_keys |
| C-KOR-02 | `선` `원` `호` `치수` | 한글 동의어가 그대로 명령 | hangul_keys |
| C-KOR-03 | `ㅂㅂㅂ` · 옵션 `ㅊ` 옵션 목록 [Close, Undo] · 목록에 없는 한글 | 모르는 명령 null · `c` · 그대로 | hangul_keys |
| C-KOR-04 | `한` `값` `ㄳ` | gks / rkqt / rt (받침·겹받침 조합) | hangul_keys |
| C-KOR-05 | 세션에 `ㅣㅑㅜㄷ 0,0` 그리고 `10,0` | 선 (0,0)-(10,0) 생성 | hangul_keys |
