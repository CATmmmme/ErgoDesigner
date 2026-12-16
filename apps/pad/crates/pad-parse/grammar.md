# 패드 선형 문법 — P0 최소 초안

2026-11-03 작성, 같은 날 Codex(Sol) 검토(`docs/reviews/grammar-sol.md`) 반영(2판, 반영 내역은 `docs/reviews/grammar-sol-response.md`). `math` 영역 `source` 의 정본 문법. 계획서 `design-plan.md` §1.3·§2.1·§3.1~3.3·§7(2행)·§8.1·§12 만 근거로 한다. 계획서에 없던 계산 의미 15건은 §12 에 모았고 사용자가 2026-11-03 전부 권장 보기로 확정했다(3판). 계획서는 고치지 않았다. 표기 규칙: `[사용자 2026-11-03]` 확정, `[사용자 2026-11-09]` 확정 전(구현하지 않음) — 이 문서에 남은 `[사용자 2026-11-09]` 없음(계획서 §3.1 이름 해소 `[사용자 2026-11-04]`).

출처(확인한 공식 문서):
- M-SUB Mathcad Prime 리터럴 첨자 vs 행렬 인덱스 — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/using_literal_subscripts_for_name_definitions.html ("Literal subscripts are part of a variable or function name, while matrix indices assign and return value to a vector or matrix element.")
- M-IDX 인덱스 연산자 `[`, ORIGIN 기본 0 — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/index_operator.html
- M-ROW 행·열 연산자, ORIGIN — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/row_and_column_operators.html
- M-GLB 전역 정의 `≡`(Ctrl+Shift+~), 변수당 전역 정의 하나, 솔브 블록 안 금지 — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/global_definition_operator.html
- M-2P 전역 먼저 두 번 훑기 — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/example_interleaving_of_local_and_global_definitions.html
- M-SYM 기호 평가 화살표, 키워드는 화살표 위 — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/symbolic_evaluation_operator.html
- M-RNG 범위 변수 `start, next..end`, 기본 간격 1, "Range variables are not vectors" — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/range_variables.html
- M-NAME 식별자: BMP 유니코드(공백·제어 문자 제외), 첫 글자 숫자 금지, `.`·`_` 허용, 대소문자 구분, 리터럴 첨자는 숫자로 시작 가능·여러 개 가능 — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/variable_and_function_names.html
- M-EVAL 네 가지 등호(정의·평가·불 등호·지역 범위 정의), 왼→오·위→아래 — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/about_evaluating_math_expressions.html
- M-IN `3x` 는 곱, 허수 단위는 `1i`·`1j`(단독 `i`·`j` 는 변수) — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/about_entering_math_expressions.html · https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/to_enter_math_expressions.html (Sol 검토가 확인, 이 판에서 재조회하지 않음)
- M-DEF 정의 연산자 키 `:` · 평가 키 `=` — https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/definition_operator.html · https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/evaluation_operator.html (Sol 확인)
- B-FUND Blockpad: `=` 하나로 정의+표시, 숫자 뒤에 단위, `to` 환산, 이름 꾸밈 `\( \)`(예 `\(x_1^+\) = 5.4`), 곱셈·대입 기호 표시 설정 — https://blockpad.net/pages/deep-dive/calcs/fundamentals
- B-STEM Stemscript: `[` 0 기준·`(` 1 기준 인덱스, `^` 거듭제곱, 숫자 뒤 단위 — https://blockpad.net/pages/stemscript
- ML MathLive: 매크로 https://mathlive.io/mathfield/guides/macros/ · 출력 형식 `getValue('latex'|'latex-expanded')` https://mathlive.io/mathfield/api/#outputformat · `smartSuperscript` https://mathlive.io/mathfield/api/#mathfieldelementsmartsuperscript · Space 는 수학 모드에서 공백을 넣지 않음 https://mathlive.io/mathfield/guides/customizing/#handling-the-space-bar · 키 표 https://mathlive.io/mathfield/reference/keybindings/ · 인라인 단축 https://mathlive.io/mathfield/guides/shortcuts/ (Sol 확인, master 기준 — 0.111.4 고정판 동작은 스파이크에서 확인)
- 미확인: Mathcad 연산자 우선순위 표(공식 페이지는 "rules of precedence" 라고만 쓰고 표가 없음), 기호 평가 연산자 키보드 단축키(이미지만), Blockpad 연산자 우선순위 표(문서 없음), MathLive 0.111.4 에서 §9 각 키 열의 실제 결과, Windows 한국어 IME 조합 이벤트 순서.

## 1. 토큰

lexer 가 먼저 가장 긴 연산자를 자르고(`::=` > `:=` > `:`, `..` > `.`, `==`·`!=`·`<=`·`>=`·`->`), 공백(U+0020·탭)은 토큰 경계일 뿐 뜻이 없다. 줄바꿈은 `math` 영역 안에서 공백이다(다줄 프로그램 문법은 §13 `parse_program`).

| 토큰 | 형태 | 예 | 비고 |
|---|---|---|---|
| 숫자 `number` | `digits ['.' digits] [exp]` 또는 `'.' digits [exp]`, `exp = ('e'|'E') ['+'|'-'] digits` | `12`, `9.81`, `.5`, `1.5e3` | `.` 은 **바로 뒤가 숫자일 때만** 소수점으로 먹는다 — `0..5` 는 `0` `..` `5`, `1.` 은 숫자가 아니라 오류. 정본 서식은 `.5` → `0.5` |
| 허수 접미 | `number` 바로 뒤(공백 없이) `i`·`j`, 그 뒤에 식별자 글자가 안 올 때 | `4i`, `2.5j` | `4 i`(공백)·`4*i` 는 곱, `4in` 은 `4*in`. 단독 `i`·`j` 는 보통 이름(M-IN) |
| 진법 `[사용자 2026-11-03]` | `0x hex+` · `0b [01]+` · `0o [0-7]+` | `0x1F` | §12-7. 원문 철자는 AST 에 보존(§8 `\pnum`) |
| 문자열 | `'"' { char | escape } '"'`, `char` = `"`·`\`·제어 문자(U+0000~001F) 아닌 유니코드 스칼라, `escape` = `\"` `\\` `\n` `\t` `\u{hex+}` 만, 그 밖 `\q` 는 오류, 실제 줄바꿈 금지 | `"수평"`, `"a\"b"` | |
| 식별자 `ident` | §6 | `F`, `σ_허용`, `H_{2}SO_{4}`, `ω` | 리터럴 첨자 포함. `_` 는 식별자 글자가 아니라 첨자 구분자 |
| 특수 단위 토큰 | `'%'` · `'$'` · `['Δ'] '°' [ident_cont*]` | `%`, `$`, `°`, `°C`, `Δ°C` | 단위 표 전용 이름, 사용자 재정의 불가. `$` 는 화폐 단위 토큰 |
| 연산자·구분자 | §2 | `:= ::= ≡ = -> == != < <= > >= .. . ^ * / · × + - ! ( ) [ ] , ;` | `.` 은 바로 뒤가 숫자가 아닐 때 필드 접근(X12); 유니코드↔ASCII 별칭 §2.3 |
| 예약어 | `to and or not xor unit clear if otherwise` | | `if` 바로 뒤 토큰이 `(` 이면 호출 이름으로 읽는다(다른 함수와 같이 공백 허용). 단독 `if`·`if = 3`·`if + 1`·`otherwise` 는 예약이다. `.` 바로 뒤의 낱말은 예약어·바인더 이름이어도 필드 키 식별자로 낸다(`R.to`, `R.sum`, `R.to to m`) `[사용자 2026-11-04]` |
| 내장 이름 | `π e TOL CTOL ORIGIN` | | 보통 식별자로 파싱되고 해소 단계에서 내장값. 사용자 정의가 가린다(경고). `∞` 는 XID 가 아니라 따로 토큰 |
| 바인더 이름 `[사용자 2026-11-03]` | `sum product integral limit` | | 내장 바인더(§7), 재정의 불가 — §12-14 |

## 2. 연산자

### 2.1 우선순위·결합(높은 것부터)

| 순위 | 연산자 | 결합 | 뜻 |
|---|---|---|---|
| 1 | `R.key`, `a[i]`, `a[i, j]`, `f(x, …)`, `x!` | 왼 | 필드 접근·인덱스(M-IDX)·호출·계승. `R.key[0]`·`R.key^2` 는 필드 접근이 먼저. `2 m!` = `2*(m!)` |
| 2 | `^` | 오른 | 거듭제곱. `2^3^2 = 2^9`, `2^-1 = 2^(-1)`. 지수 자리에 단항 `-` 허용. `M^-1` 은 행렬 역. **`M^T` 는 이름 `T` 거듭제곱**이고 전치는 `transpose(M)`(§4.1) |
| 3 | 단항 `-`, `+` | — | `-2^2 = -4` `[사용자 2026-11-03]`(§12-9, 수학 관례, Mathcad 표 미확인) |
| 4 | `*` `·` `/` `×`, 생략 곱 | 왼 | `·` 는 `*` 의 표시 별칭. **생략 곱 `[사용자 2026-11-03]`(§12-13): 숫자 바로 뒤에 식별자·특수 단위·`(` 가 오면 `*` 와 같은 자리의 곱** — `2 x`, `50 m/s` = `(50*m)/s`, `2 m^2` = `2*(m^2)`, `2(a+b)`. 식별자 뒤 식별자(`a b`)는 오류(M-IN 의 `3x` 만 따름). `×` 는 3-벡터 외적 노드 `Cross(a, b)`, 그 밖은 오류 `[사용자 2026-11-03]`(§12-8) |
| 5 | 이항 `+` `-` | 왼 | |
| 6 | `==` `!=` `<` `<=` `>` `>=` | 왼 | 불 비교. `==` 는 Mathcad 의 굵은 등호(M-EVAL "Equal to operator") |
| 7 | `not` | — | |
| 8 | `and` | 왼 | |
| 9 | `or` `xor` | 왼 | |
| 10 | `to` | 왼 | 단위 환산(B-FUND). 오른쪽은 단위 식(§5)만 |

범위 `start[, next]..end` 는 식이 아니라 **정의 오른쪽 전용**(§2.2)이라 이 표에 없다. `1..3 == 3`·`(0..5) =` 는 오류. 문장 수준(식 안에 못 들어감): `:=` `≡` `=` `->`. `( )` 는 묶기, `[ ]` 는 피연산자 자리에서 행렬 리터럴·피연산자 바로 뒤에서 인덱스(§4.1). `|x|` 는 쓰지 않고 `abs(x)`.

필드 접근(X12 `[사용자 2026-11-03]`): `.` 바로 뒤가 숫자가 아니고 왼쪽이 이름 또는 이미 필드 접근인 식일 때만 `R.key`·`R.key.allowed` 를 받는다. 키는 §6 식별자(첨자 포함)이며, 셀렉터 결과 `items[].key` 의 바깥 자료이므로 예약어·바인더 이름도 허용한다(`R.limit`, `R.product`, `R.sum`, `R.unit`, `R.to`, `R.to to m`) `[사용자 2026-11-04]`. 숫자·특수 단위는 키가 아니다. `f(x).a`·`(a+b).c`·`2.a`·`R.key[0].a` 는 오류 위치와 함께 거부한다. 필드 접근은 읽기 전용이며 정의 대상은 §2.2 그대로다. `2.5`·`.5` 는 숫자, `..` 는 범위 구분자 그대로다. 정본은 점 양옆 공백 없이 출력하고, 파싱 → 인쇄 → 파싱은 같은 AST 를 보존한다.

### 2.2 정의·평가 문장(계획서 §2.1 표 `math` 행, §8.1)

| 문장 | 형태 | 뜻 | 근거 |
|---|---|---|---|
| 정의 | `name := expr` / `f(p, …) := expr` / `v[i] := expr` | 이름을 섹션 범위에 정의(§7). 인덱스 대입은 원소 대입, 인덱스가 범위면 벡터 정의(M-IDX) | `[사용자 2026-11-03]` §2.1 |
| 전역 정의 | `name ≡ expr` | `:=` 와 같고 `global` 표지만 붙는다. 의존성 순서라 "자연히 먼저", 표기 유지(§3.2 표 4행). 같은 이름 전역 정의는 문서에 하나(M-GLB) | `[사용자 2026-11-03]` §3.2 |
| 평가 | `expr =` | 값을 표시. 오른쪽에 아무것도 없음 | §2.1 |
| 정의+평가 | `name := expr =` | 한 영역에서 정의하고 바로 표시 | Mathcad 관례, §8.1 사례표 |
| 표시 단위 | `expr = unit_expr` | `=` 뒤 단위 식만 허용 = 결과 단위 자리(§3.3 "F = .  kN") | `[사용자 2026-11-03]` 텍스트 표기(§12-5) |
| 기호 평가 | `expr -> [keyword {, arg}]` / `name := expr -> …` | SymPy 로 보냄(§1.3 `sym`). 키워드는 화살표 뒤 쉼표 목록(Mathcad 는 화살표 위, M-SYM) | §2.1 `->`; 키워드 문법은 P4 |
| 범위 정의 | `name := start[, next]..end` | `range` 종류 값(§1.3 kind)을 가진 보통 이름(§4.2, M-RNG) | §7 표 3행 P2 |
| 단위 정의 | `unit name := unit_expr` | 사용자 정의 단위(§3.3 예 `unit N_per_mm2 := N/mm^2`) | §3.3 |
| 지움 | `clear(name)` | 단계 섹션 안에서만 뜻 있음(§3.1) | §3.1 |

한 `math` 영역에는 **확정 문장 하나**. 편집 중(포커스 안)에는 조각(`a/(b + c)`, `F :=`, 빈 자리표시자)이 있을 수 있고 MathLive 안에만 머문다. 확정(Enter·blur) 때 LaTeX → 패드 텍스트로 바꿔 `statement` 로 파싱되면 `set_source` op 하나(§1.3), 아니면 영역을 오류 표시하고 조각을 그대로 둔다(저장 정본에는 마지막으로 확정된 source 만).

### 2.3 기호 별칭(입력은 둘 다, 저장 정본은 왼쪽)

`:=`←`≔` · `≡`←`::=` `[사용자 2026-11-03]`(§12-6) · `->`←`→` · `!=`←`≠` · `<=`←`≤` · `>=`←`≥` · `*`←`·`(저장은 `*`, 표시 때 `·`) · `..`←`…`. `×` 는 별칭이 아니라 CROSS 연산자 토큰이고 파싱 뒤 `Cross(a, b)` 로 낮춘다. `≡` 는 전역 정의 전용이고 불 등호는 `==`.

## 3. 아래첨자 — 리터럴 첨자와 배열 인덱스

| | 리터럴 첨자 | 배열 인덱스 |
|---|---|---|
| 텍스트 | `x_max`, `x_{max}y`, `H_{2}SO_{4}` | `v[2]`, `M[i, j]` |
| 뜻 | 이름의 일부(M-SUB). 이름 = 조각 배열 `[base, sub, base, sub, …]`. `x_1`·`x`·`x[1]` 은 서로 다른 것 | 원소 읽기·대입. 기준은 `ORIGIN`, 기본 0 `[사용자 2026-11-03]`(§13-13, M-IDX) |
| 키 | Ctrl+`-`(Mathcad 와 같음, M-SUB) 또는 `_` | `[` (M-IDX; Stemscript 도 `[` 0 기준 B-STEM. `(` 1 기준 인덱스는 두지 않음 — 호출과 겹침) |
| 끝 `[사용자 2026-11-03]`(§12-2·§12-16) | `_` 뒤 맨 첨자는 식별자 글자(§6 `ident_cont`)와 `_` 가 끊기는 곳까지 — 첨자 안의 `_` 는 첨자 글자다(첨자를 잇달아 둘 수 없음). 본문 글자를 이어 쓰려면 `_{…}`: 닫는 `}` 뒤에만 본문으로 돌아간다 | `]` |
| 조각 예 | `H_2SO_4` = `[H, 2SO_4]`(첨자 하나) ≠ `H_{2}SO_{4}` = `[H, 2, SO, 4]`. `N_per_mm2` = `[N, per_mm2]`. `x_1` = `x_{1}` = `[x, 1]`(정본은 중괄호 없이, 본문이 이어질 때만 중괄호) | |
| 인덱스 자리 | — | 정수 식 또는 범위 이름(M-IDX), 무차원만. 행·열은 `row(M, i)`·`col(M, j)` 함수(M-ROW 대응) `[사용자 2026-11-03]`(§12-3) |

빈 첨자 `x_{}`·끝 `_` 는 확정 source 에서 오류(편집 중 자리표시자만). 첨자 글자열의 처음·끝 `_`(`x_a_`·`x__a`·`x_{_a}`·LaTeX `x_{a\_}`)도 오류 — 빈 첨자·끝 `_` 와 헷갈리지 않게(`tests/rules.rs`). 연속 첨자 `x_{a}_{b}` 도 오류(§12-16). MathLive 왕복에서 둘을 섞지 않도록 LaTeX 쪽 표기를 다르게 둔다(§8).

## 4. 행렬·범위 변수

### 4.1 행렬·배열 리터럴 `[사용자 2026-11-03]`(§12-10)
`[a, b; c, d]` — `,` 열 구분, `;` 행 구분. `[1; 2; 3]` 열벡터(3×1), `[1, 2, 3]` 행벡터(1×3), `[1]` 1×1. **피연산자를 기대하는 자리의 `[` 가 행렬 리터럴, 피연산자 바로 뒤의 `[` 가 인덱스**(원소 수로 판별하지 않음). 원소가 모두 같은 차원의 수치면 `matrix`, 아니면(혼합·중첩·글) `array` `[사용자 2026-11-04]`. 스칼라와는 `+ - * /` 원소별(차원 검사), 행렬끼리 `+ -` 는 크기가 같을 때만(자동 확장 없음, 다르면 오류), `array` 는 인덱스 읽기만 되고 산술은 오류(§1.3 C5). 행렬 연산: `*` 행렬곱, `^-1` 역행렬(**P3 pad-num**, P1은 `unsupported`) `[리더 2026-11-04]`, 전치는 **텍스트 `transpose(M)` 만**(`M^T` 는 이름 `T` 거듭제곱 — LaTeX 는 `\ptr{M}` vs `M^{T}` 로 구별 §8) `[사용자 2026-11-03]`(§12-15), `·` 는 `*` 와 같음, 내적 `dot(a, b)`, 외적 `×`·`cross(a, b)`.

리터럴의 어느 원소든 오류 값이면 리터럴 전체가 그 오류 값이다. 승격은 원소 순서와 무관하다: 비수치가 하나라도 있거나 차원·온도 종류·주기 표지를 합칠 수 없으면 `array`. `[1 Hz, 1 rad/s]`는 `array`, `[20 °C, 300 K]`는 SI 절대 온도를 공통 `AbsTemp`로 합친 `matrix`다. `Array`의 validity는 모든 원소 중 가장 나쁜 값이다 `[리더 2026-11-04]`.

`dot(a,b)`는 첫째 벡터 원소와 **둘째 벡터의 복소 켤레**를 곱해 더한다([PTC 벡터 곱][P1-dot]).

### 4.2 범위 변수(M-RNG)
`i := 0..5`(간격 1), `t := 0, 0.1..1`(둘째 값으로 간격). 범위 변수는 벡터가 아니다 — `x := 2*t` 처럼 범위로 스칼라를 정의하면 오류(M-RNG). `i` 는 `range` 종류 값을 가진 **보통 정의 이름**이라 다른 영역의 `x[i] := i^2` 가 섹션 범위 규칙(§7)으로 `i` 를 참조한다. 계획서 §3.1 의 "범위 변수는 영역 지역"은 `sum(e, i, a, b)` 같은 바인더 안의 지역 변수(M-EVAL 의 "local range variable definition")에 해당한다(§7).

순회 값은 `start + k*step` 그대로 계산하고, 끝값 판정에 `abs(step)*1e-9`의 여유를 둔다. `i := 0, 0.1..0.3`은 4개이며 마지막 수치를 0.3으로 덮어쓰지 않는다. `sum`은 Add, `product`는 Mul 규칙을 그대로 쓰므로 행렬도 허용하고 크기·차원 오류는 해당 연산이 낸다. 빈 합 0·빈 곱 1은 무차원이다 `[리더 2026-11-04]`.

## 5. 단위 — 생략 곱과 이름 해소

- 단위는 보통 이름이다 `[사용자 2026-11-03]`(§12-4, Mathcad 방식): `50 m/s` 는 생략 곱(§2.1 4행)으로 `(50*m)/s`, `9.81 m/s^2` = `(9.81*m)/(s^2)`, `2 m^2` = `2*(m^2)`, `(2 m)^2` = `4 m^2`, `4 m^0.5` = `4*sqrt(m)`. 별도 '양 리터럴' 층은 없다 — `2 m` 과 `2*m` 은 같은 AST.
- 이름 해소 `[사용자 2026-11-03]`(§12-4): 자리에 상관없이 범위의 사용자 정의 → 단위 표 순서. `m := 5` 가 있으면 `2 m` 도 `2*m` 도 10 이고 '단위 `m` 을 가림' 경고. 특수 단위 토큰(`%`·`$`·`°C`·`Δ°C`·`°`)과 `unit` 문장으로 만든 이름은 단위 표에만 있다.
- 단위 식 `unit_expr`(표시 단위·`to` 오른쪽·`unit` 정의 오른쪽): `uterm { ('*'|'·'|'/') uterm | ujuxta }`, `uterm = unit_name ['^' uexp] | number | '(' unit_expr ')'`, `uexp = ['-'] number | '(' ['-'] integer '/' integer ')'`. `ujuxta` 는 직전 항이 숫자 토큰일 때만 특수 단위와의 생략 곱(§10). `1/s`, `MPa*m^0.5`, `N/mm^2`, `kN` 모두 생성. 유리수 지수 허용(§3.3 "MPa·m^0.5"). 같은 비단말을 §10 이 쓴다.
- 화폐 토큰 `$`: `%` 와 같은 특수 단위로 `100 $`, `5 $/kg`, `unit KRW := 0.0007 $` 를 받는다. 단위 식 안의 숫자 뒤 특수 단위 생략 곱도 명시 곱과 같은 AST 이고 정본은 `unit KRW := 0.0007*$`. 화폐 값·환산 계수의 해소는 단위 모듈 몫이며 파서는 계수를 정하지 않는다.
- 각도: `rad = 1`, `deg = π/180` 무차원 `[사용자 2026-11-03]`(§3.3 C1). `sin` 등은 무차원만 받는다. `°` 는 단위 `deg` `[사용자 2026-11-03]`(§12-8).
- 주기 표지 `[사용자 2026-11-04]`(계획서 §3.3): `Hz`(cycle)·`rpm`·`rad/s`·`Hza`(angle) 는 문법상 보통 단위이고, 표지가 다른 값의 덧셈·비교·`to` 환산은 오류, `ω := 2*π*f` 처럼 `2π` 를 곱하는 명시 환산만 허용, `1500 rpm to rad/s` 는 같은 표지라 허용, 표지 없는 `1/s` 와는 자유. 문법은 `2π` 를 특별히 보지 않는다 — 검사는 단위 모듈.
- 평가기는 곱·나눗셈의 왼쪽 사슬에서 곱으로 시작하는 단위 항 연속을 먼저 단위 하나로 접는다. 항은 사용자 정의에 가려지지 않은 단위 이름·특수 단위, 숫자 지수의 거듭제곱, 이 항들만 든 괄호다. 값 없는 `rad/s` 는 값 1에 붙인다. `1 rad/s` 는 Angle, `2 rad/s*3 s` 는 6 무차원. `1/s`·`θ := 2 rad` 뒤 `θ/(1 s)` 는 표지 없는 값이다. 값을 거친 각도 원천은 추측하지 않는다. `5 °C/min`·`4186 J/(kg*°C)`·`2 kg*°C` 는 온도 차이 `Δ°C` 안내와 함께 오류, `4186 J/(kg*Δ°C)` 는 허용한다. `2*20 °C` 는 기존대로 40 °C다 `[리더 2026-11-04]`.
- 새 단위 이름 `[사용자 2026-11-09]`(b): `g_n` 표준 중력가속도 9.80665 m/s²(NIST SP 811 B.8 "acceleration of free fall, standard"), `rod` = 16.5 ft = 5.0292 m, `furlong` = 660 ft = 201.168 m — 국제 피트 기준(NIST Handbook 44 부록 C, 조회 2026-11-09). 미국 측량 피트 기준 로드는 SP 811 B.8 에 따로 있으나 쓰지 않는다. `g`(그램)와 헷갈리지 않게 `g_n` 은 이름 하나다.
- `to` 는 **식 맨 끝에서만** 쓴다. `(x to mm) + 1` 처럼 식 가운데에 쓰면 오류 `misplaced_to` — 환산은 표시 전용이라 값을 몰래 SI 로 되돌려 계산에 넣지 않고, 환산한 값을 다시 계산하려면 계산을 마친 식 전체 뒤에 `to 단위` 를 붙인다 `[지시서 craft-items 2026-11-09]`(지시서 craft-items 7번).
- 환산 `expr to unit_expr`(B-FUND), 표시 단위 `expr = unit_expr`(§2.2). `%` 는 단위(= 0.01). `°C`·`°F` 절대(affine), `Δ°C` 차이(§3.3) — 검사는 단위 모듈.
- 절대 온도는 0 K 미만이면 오류 값이다(`-300 °C`, `20 °C - 300 K`). 차이 온도는 음수를 허용한다. °C·°F에 더하거나 그 값에서 빼는 K는 차이로 계산한다(`20 °C + 5 K` = 25 °C, `20 °C - 5 K` = 15 °C, `300 K + 20 °C` = 320 °C). 비교 및 K가 왼쪽인 뺄셈에서는 K를 절대로 본다(`300 K > 20 °C` 참, `300 K - 20 °C` = 6.85 K, `Interval`). `from_unit`과 `Meta::validate_value`가 SI 온도 경계를 검사한다 `[사용자 2026-11-04]`.
- 아핀 아닌 단위 항은 `값 × 단위 1`로 계산해 `x*Hz`와 `x*(1 Hz)`의 주기 전환이 같다. 행렬과 스칼라의 곱·나눗셈에서는 **스칼라 피연산자**가 정확히 2π일 때만 표지가 바뀐다. 원소별 2π는 판정하지 않는다(`[2*π,1]*(1 Hz)`는 공통 Cycle) `[리더 2026-11-04]`.

## 6. 식별자 — 유니코드·한글

- `ident` = 본문 뒤 `_{…}본문` 반복, 끝에 첨자 하나(첨자를 잇달아 두지 않음), `base = ident_start { ident_cont }`, `ident_start = XID_Start`, `ident_cont = (XID_Continue − '_' − '·' − U+0387) | '′'`(U+2032), 첨자 글자열 `sub_text` 는 `ident_cont` 와 `_` 이되 처음·끝은 `ident_cont`(첨자 안의 `_` 는 글자, §12-16 — 정확한 꼴은 §10 EBNF). `_` 와 `.` 은 식별자 글자가 아니다(`.` 은 §1 숫자·`..` 와 경쟁해 뺌 — Mathcad M-NAME 과 다름). `·`(U+00B7)는 곱 연산자이며 U+0387도 이름 글자에서 제외한다 `[사용자 2026-11-04]`. 리터럴 첨자는 숫자로 시작 가능, 여러 개 가능(M-NAME). 대소문자 구분(M-NAME). 공백·제어 문자·연산자 기호 금지.
- 한글: 완성형 음절(가~힣)·호환 자모(ㄱ~ㅣ)는 XID 이므로 그대로 식별자. IME 조합 중 글자는 확정(`compositionend`) 전까지 토큰이 아니다 — §9 의 18~20. 저장 전 NFC 정규화(호환 자모는 합치지 않음) `[사용자 2026-11-03]`(§12-11).
- 그리스 문자는 유니코드 그대로 저장(`ω`, `π`), 입력은 MathLive 단축(`omega`→`ω`) 또는 Ctrl+G.
- 식별자 규칙 `[사용자 2026-11-03]`(§12-1, 계획서 §7 표 2행의 `[사용자 2026-11-09]` 을 이 결정으로 확정): 유니코드 XID + 한글 + `′`.

## 7. 이름 해소와의 연결(계획서 §3.1)

- 파서는 문장마다 `{defines: [name], uses: [name], calls: [fname], locals: [binder·params], clears: [name]}` 를 낸다 — §3.1 "같은 추출 계약". 이름은 조각 배열 전체(`x_1` ≠ `x`), `v[i]` 는 `v`·`i` 사용.
- 필드 접근 `R.key`·`R.key.allowed` 는 `uses: [R]` 만 낸다. 키는 이름 사용이 아니며 바탕 이름의 지역·단위 해소 규칙은 그대로다. `R.key[i]` 는 `R`·`i` 사용. 특수 단위 `$` 자체는 `uses` 에 넣지 않는다.
- `:=`·`≡`·`unit` 왼쪽 이름은 섹션 범위에 정의, 같은 범위 중복은 오류(단계 섹션 밖, 계획서 §3.1 `[사용자 2026-11-04]`). 범위 정의 `i := 0..5` 도 보통 정의(§4.2).
- Sequential 내보냄은 직접 정의와의 중복이 아니라 B-ii 가림이며, 형제 내보냄 충돌은 비단계 부모의 사용처에서만 모호성 오류다(`[사용자 2026-11-04] note-0357`, 우선순위·순서 규칙은 계획서 §3.1·§3.2).
- 바인더 `[사용자 2026-11-03]`(§12-14): `sum(e, i, a, b)`·`sum(e, i)`·`product(…)`·`integral(f, x, a, b)`·`integral(f, x)`·`limit(e, x, a)` 의 둘째 인자는 **본문 `e` 안에서만 지역**(`locals`), 경계 `a`·`b` 는 바깥 범위에서 해소(`sum(i, i, 0, i)` 의 마지막 `i` 는 바깥). 이 네 이름은 재정의 불가라 이름만 보고 치환해도 안전하다. 사용자 함수 호출은 인자 전부가 `uses`. 함수 정의 `f(x) := …` 의 매개변수는 지역.
- 단위 이름은 범위에 사용자 정의가 없으면 `uses` 에 넣지 않는다(의존 변 없음). 사용자 정의가 생기면 그 영역이 재추출된다(§3.1 역색인).
- `clear(x)` 는 `clears: [x]`.

### 7.0 대입값 보이기(Show steps, 파일 판 1.2) `[지시서 craft-items 2026-11-09]`(3번)

수식 영역마다 켜고 끄는 표시 설정이다(영역의 `show_steps`, 기본 꺼짐). 켜면 결과 앞에 **변수 자리에 값을 넣은 줄**이 한 줄 더 보인다. 계산 값은 바뀌지 않는다.

- 줄은 영역 식(정의면 오른쪽, 평가면 식)에서 문서에 값이 있는 스칼라 이름(수량·복소수)을 값 글로 바꿔 정본 출력기로 찍는다: `w := 2 kg`, `a := 3 m/s^2`, `F := w*a` → `(2 kg)*(3 m/s^2)`.
- 값은 SI 로 보관되므로 SI 기본 단위 글(`m kg s K A mol cd $`)로 보인다: `L := 5 mm` 를 읽는 식은 `(0.005 m)`. 수는 결과와 같은 11자리 글이다(`pad_core::number_text`). 단위가 있거나 음수·복소수면 괄호로 감싼다.
- 이름 그대로 두는 것: 벡터·행렬·문자열·함수 값, 호출 대상, `R.key` 바탕, 합·곱의 본문과 첨자 이름(shortcut: 첨자 이름에 가려질 수 있어서이며 필요하면 첨자 이름만 빼고 바꾼다). 바뀐 이름이 하나도 없거나 결과가 오류이면 줄을 그리지 않는다.
- 저장: math 영역의 `"show_steps": true` 는 켠 영역에만 쓴다(끈 문서는 1.1 과 같은 모양). 키가 없거나 null 이면 꺼짐, 불리언이 아니면 열기 오류. 새 키만 더했으므로 부 판을 1.1→**1.2** 로 올렸고 옛 문서는 옛 판 안내와 함께 꺼진 채 열린다(design-plan §2.2). 저널·화면 명령 op: `set_show_steps {region, on}`.
- 화면: 영역 머리줄 도구에 누름 단추(`aria-pressed`) 하나, 켜면 결과 위에 줄(`.steps-line`). 참고처: Fluent 2(토글 단추). 인쇄 화면에는 아직 줄을 싣지 않는다.

### 7.1 P1 내장 함수

이름·인자·뜻은 아래 PTC Mathcad Prime r12.0 도움말을 따른다. 이름은 대소문자를 구분하고 사용자 정의가 가린다. 호출 자리에서는 사용자 정의 다음에 내장 함수를 해소하므로 `min(A)`는 함수, `5 min`은 분 단위다. 수치는 기존 SI·유한값·단위/주기 표지 검사와 오류 전파 계약을 그대로 쓴다. 벡터는 열벡터이며, 표에 행렬을 명시한 함수만 일반 행렬을 받는다. 범위 변수는 벡터가 아니다.

| 이름·인자 순서 | 값·인자 규칙 | 단위 규칙 | PTC 주소 |
|---|---|---|---|
| `if(cond, x, y)` | 0은 거짓, 선택한 쪽만 평가. PTC는 control operator로 정의하며 패드는 호출 꼴로 받음 `[리더 2026-11-04]` | Bool 또는 무차원 실수 조건, 분기 단위 유지 `[리더 2026-11-04]` | [조건 분기][P1-if] |
| `asin(z)` `acos(z)` `atan(z)` | 스칼라·벡터, 주가지, 결과 rad. 실수 정의역 밖의 복소 확장 `[리더 2026-11-04]` | 입력·출력 무차원 | [역삼각함수][P1-invtrig] |
| `atan2(x, y)` | 실수 스칼라 (x,y)의 각도, 범위 (−π,π], (0,0)은 오류. 일반 프로그래밍 언어의 (y,x)와 순서가 다름 | 두 입력 호환 단위 `[리더 2026-11-04]`, 출력 rad 무차원 | [극각][P1-polar] |
| `sinh(z)` `cosh(z)` `tanh(z)` | 스칼라·벡터, 복소 확장 `[리더 2026-11-04]` | 입력·출력 무차원 | [쌍곡함수][P1-hyper] |
| `asinh(z)` `acosh(z)` `atanh(z)` | 스칼라·벡터, 주가지. 복소 확장 `[리더 2026-11-04]` | 입력·출력 무차원 | [역쌍곡함수][P1-invhyper] |
| `sin(z)` `cos(z)` `tan(z)` `cot(z)` `sec(z)` `csc(z)` | cot·sec·csc는 각각 tan·cos·sin 역수. 인자 크기 10¹² 초과 및 tan·cot·sec·csc 결과 크기 10¹² 초과 극점은 `domain_error` `[리더 2026-11-04]` | 입력 rad 무차원, 출력 무차원 | [삼각함수][P1-trig] |
| `sign(x)` | 실수 스칼라·벡터: 음수 −1, 0은 0, 양수 1. PTC가 복소수에는 csgn을 지시하므로 sign은 복소 거부 | 출력 무차원, 입력 단위 허용 `[리더 2026-11-04]` | [부호][P1-sign] |
| `floor(z)` `ceil(z)` `trunc(z)` | 스칼라·벡터. 각각 아래 정수·위 정수·소수부 제거. 복소수는 성분별 처리 | 입력·출력 무차원 | [절삭·반올림][P1-round] |
| `round(z[, n])` | 소수점 아래 n자리(기본 0), n은 정수, 음수면 소수점 왼쪽. 다음 자리 5 이상은 올림. 음수 중간값도 크기를 올림 `[리더 2026-11-04]`. 복소 스칼라·벡터는 성분별 | 입력·출력 무차원, n도 무차원 | [절삭·반올림][P1-round] |
| `Floor(z, y)` `Ceil(z, y)` `Round(z, y)` `Trunc(z, y)` | y는 0 아닌 실수, 스칼라·벡터(둘 다 벡터면 같은 길이). 각각 아래/위 배수, `round(z/y)*y`, `trunc(z/y)*y`. 복소수는 성분별 | z와 y는 호환 단위, 출력은 z 단위. 소문자의 자릿수 인자와 다름 | [절삭·반올림][P1-round] |
| `mod(x, y)` | 실수 스칼라, y≠0. 나머지는 **x의 부호** | 호환 단위, 출력은 x 단위 `[리더 2026-11-04]` | [나머지][P1-mod] |
| `min(A, B, ...)` `max(A, B, ...)` | 스칼라·행렬·배열 전체의 극값. 복소수는 실수부·허수부 각각의 극값을 합침(실제 원소와 다를 수 있음) | 수치 원소는 호환 단위·주기 표지, 출력도 같은 단위. 혼합 차원은 오류 `[리더 2026-11-04]` | [극값][P1-extrema] |
| `erf(x)` `erfc(x)` | 실수 무차원 스칼라·벡터, 복소 인자는 오류. `erf` 는 홀함수, `erfc(x)=1−erf(x)`. 알고리즘: \|x\|<1 `erf` 는 DLMF 7.6.2 급수, x≥0.5 `erfc` 는 DLMF 7.9.1 연분수(표 계수·새 의존 없음). 상대 오차 1e-15 이하를 mpmath 1.3.0 40자리 값과 A&S 9자리 표로 시험(`pad-core/tests/public_basis.rs`) `[지시서 craft-items 2026-11-09]` | 입력·출력 무차원 | [오차 함수][P1-erf] · [DLMF §7][P1-dlmf-erf] |
| `median(A, B, ...)` | 스칼라·벡터·행렬 전체의 실수 원소 중앙값. 짝수 개면 가운데 두 값의 평균, 비어 있으면 `domain_error` | `min`·`max` 와 같은 호환 단위 규칙, 출력은 같은 단위 | [위치 추정][P1-location] |
| `variance(A, ...)` `stdev(A, ...)` | **표본**(N−1) 분산·표준편차, 원소 2개 미만이면 `domain_error`. 합 계산은 Welford 1962 갱신식 | 분산은 단위의 **제곱**, 표준편차는 같은 단위. 혼합 차원은 오류 | [Python statistics][P1-pystats] · [Welford][P1-welford] |
| `pvariance(A, ...)` `pstdev(A, ...)` | **모집단**(N) 분산·표준편차, 원소 1개도 허용(0). PTC 의 `var`/`Var` 는 대소문자로 모집단·표본을 가르는데 패드의 대소문자 규칙(소문자 무차원, 대문자 단위 값)과 달라 이름을 따로 정했다 `[지시서 craft-items 2026-11-09]` | 위와 같음 | [Python statistics][P1-pystats] |
| `Re(Z)` `Im(Z)` | 실수·복소 스칼라·행렬의 성분 | 원래 단위 유지 `[리더 2026-11-04]` | [복소수][P1-complex] |
| `arg(z)` | 실수·복소 스칼라·벡터의 주각 (−π,π]. `arg(0)=0` `[리더 2026-11-04]`(PTC 페이지는 0의 값을 명시하지 않음) | 출력 rad 무차원 `[리더 2026-11-04]` | [복소수][P1-complex] |
| `sqrt(x)` `root(x,n)` | x는 수치 스칼라, n은 양의 정수. 음수 x의 홀수 근은 실수, 짝수 근은 복소. `x^(1/n)`은 복소 주가지라 구별 | 차원은 1/n 거듭제곱 `[리더 2026-11-04]` | [제곱근·n차 근][P1-root] |
| `concat(S1, S2, ...)` `strlen(S)` `substr(S, m, n)` | 문자열 연결·문자 수·m부터 n개 문자. m,n은 음이 아닌 정수. 기본 문자열 시작은 **0으로 ORIGIN과 독립**. P1에는 문자열 인덱스를 ORIGIN과 연결하는 문서 옵션이 없음 | 문자열 인자, 위치·길이는 무차원 정수 | [문자열][P1-string] |
| `rows(A)` `cols(A)` | 행렬·배열의 행·열 수. 배열이 아니면 0 | 원소 단위와 무관, 출력 무차원 | [행렬 크기][P1-size] |
| `length(v)` `last(v)` | 열벡터의 원소 수·마지막 인덱스. last만 ORIGIN을 더함 | 원소 단위와 무관, 출력 무차원 | [벡터 크기][P1-length] |
| `identity(n)` | 양의 정수 n, n×n 단위행렬 | n·출력 무차원 | [행렬 생성][P1-identity] |

`if(a>b, 1, 2)` 는 보통 호출 AST로 print·LaTeX·의존 추출을 왕복하며, 의존 추출은 고르지 않은 분기도 포함한다. **P3 프로그램의 `if`는 줄 맨 앞 문장으로 별도 처리할 몫**이다 `[리더 2026-11-04]`.

수치 구현 결정 `[리더 2026-11-04]`: 삼각·역삼각·쌍곡·역쌍곡·exp·ln·log는 실수 입력이 실수 정의역 안이면 std f64 메서드로 계산하고, 정의역 밖이나 복소 입력에만 복소 공식을 쓴다. log의 기본 밑은 log10, 밑 2는 log2이므로 `floor(log(1000))=3`, `log(1000)==3` 참, `log(536870912,2)=29`다. `asin(0.5)`는 실수, `tan(1.5707963)`은 약 37320539.63, `asinh(-1e8)`은 약 −19.11, `tanh(400)=1`, `asinh(1e200)`은 약 461이다. 실수 제수는 성분별 나눗셈, 복소 제수는 중간 넘침을 피하는 스케일 나눗셈, 복소 정수 지수는 곱 반복으로 계산한다. 허수부가 정확히 0이면 실수로 내린다. `0^0=1`은 패드의 결정이며 PTC 위 페이지에서 이 경계값은 확인하지 못했다.

반올림 `[리더 2026-11-04]`: `round(z,n)=Round(z,10^-n)`으로 통일한다([PTC 반올림][P1-round]의 관계). 중간값 판정에 상대 1e-12 여유를 두고 크기 쪽으로 올린다. `round(0.15,1)`과 `Round(0.15,0.1)`은 같고 `round(7e22,-22)=7e22`다. 숫자 리터럴 `1e-400`의 언더플로는 오류 값이며 평가 결과의 −0.0은 +0.0으로 내린다.

절대 온도 제한 `[사용자 2026-11-04]`: abs·sign·mod·Round·Floor·Ceil·Trunc·round·floor·ceil·trunc·Re·Im·arg는 절대 온도를 받으면 오류 값과 Δ°C 안내를 낸다. 차이 온도는 함수 자체의 차원 규칙에 따라 계산한다. min·max는 비교이므로 유지한다. 절대 온도 행렬의 0·1제곱도 스칼라와 같이 오류다.

오류 전파 `[리더 2026-11-04]`: 사용자 함수는 오류 인자를 본문까지 넘긴다(계획서 §3.5). `f(x):=IsError(x)`의 `f(1/0)`은 참, `f(x):=Try(x,0)`이면 0이다. `IsError([1,1/0])`은 참, `Try([1,1/0],0)`은 0이다.

보류: `conj`라는 함수의 인자·단위 계약은 찾지 못했다. r12는 [복소 켤레 연산자][P1-conjugate]만 문서화하므로 함수 별칭을 만들지 않는다. `lookup(z,A,B[,modifier|f])`·`hlookup(z,A,r[,modifier|f])`·`vlookup(z,A,c[,modifier|f])`·`match(z,A[,modifier|f])`는 [조회 도움말][P1-lookup]에서 확인했지만 TOL의 비교식과 경계 포함 규칙을 확정하지 못해 등록하지 않는다. eq도 TOL 영향 대상이며, 정확한 `==`로 대체하지 않는다. `min/max`의 문자열 정렬 순서도 해당 페이지에 없어 P1에서는 문자열을 `unsupported`로 남긴다.

[P1-if]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/conditional_branching.html
[P1-dot]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/multiplication_and_dot_product_operator.html
[P1-root]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/square_root_and_nth_root_operator.html
[P1-invtrig]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/inverse_trigonometric_functions.html
[P1-polar]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/polar_angles.html
[P1-hyper]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/hyperbolic_functions.html
[P1-invhyper]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/inverse_hyperbolic_functions.html
[P1-trig]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/trigonometric_functions.html
[P1-sign]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/sign_functions.html
[P1-round]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/truncation_and_rounding_functions.html
[P1-mod]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/gcd_lcm_and_mod.html
[P1-extrema]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/maxima_and_minima_of_an_array.html
[P1-complex]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/complex_number_functions.html
[P1-string]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/string_functions.html
[P1-size]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/dimensions_of_a_matrix.html
[P1-length]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/number_of_elements_in_a_vector.html
[P1-identity]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/functions_for_creating_arrays.html
[P1-conjugate]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/complex_conjugate_operator.html
[P1-lookup]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/lookup_functions.html
[P1-erf]: https://support.ptc.com/help/mathcad/r12.0/en/PTC_Mathcad_Help/error_function_and_complementary_error_function.html
[P1-dlmf-erf]: https://dlmf.nist.gov/7
[P1-location]: https://support.ptc.com/help/mathcad/r10.0/en/PTC_Mathcad_Help/location_estimators.html
[P1-pystats]: https://docs.python.org/3/library/statistics.html
[P1-welford]: https://doi.org/10.1080/00401706.1962.10490022

## 8. LaTeX 부분집합 대응(계획서 §8.1 고정 목록)

MathLive LaTeX → 패드 텍스트. 목록 밖 명령은 입력 거부(빨간 밑줄). 계약: 읽기는 `getValue('latex')`(매크로 이름 유지), `'latex-expanded'` 금지(ML); 내보내기(AST → LaTeX)는 **AST 그대로**(재묶기 없음 — `(50*m)/s` 는 `\frac{50\,\mathrm{m}}{\mathrm{s}}`, `50*(m/s)` 는 `50\cdot\frac{\mathrm{m}}{\mathrm{s}}`). 가져오기 글자 규칙: 연속한 글자 원자(그리스·한글 포함)와 그 뒤 `_{…}` 는 **식별자 하나**로 합치고, 숫자 원자 열 바로 뒤 글자 열은 생략 곱(`2x` → `2 x`, `50m` → `50 m`), 숫자 열 바로 뒤 단독 `i`·`j`(뒤에 글자 없음)는 허수 접미. 왕복 판정: `normalize(roundtrip(s)) == normalize(s)` 와 AST 동등 둘 다(§9 머리).

**MathLive 편집 프로필 계약**(P0 실측 `docs/spikes/p0-mathlive.md`, §12-17·18 `[사용자 2026-11-03]`): ① 인덱스는 편집·내보내기 모두 `v\left\lbrack i\right\rbrack`(`\pidx` 매크로 칸에는 키보드로 넣을 수 없음, `\pidx` 는 읽기만) ② `MathfieldElement.scientificNotationTemplate = '\pnum{#1e#2}'`(기본 `1.5\times10^3` 은 외적 `\times` 와 부딪침) ③ 이름을 깨는 기본 인라인 단축 `xx max mm cm km kg ft inch mi and or not` 을 끄고 `unit`(앞이 빌 때)만 더함 ④ `mathModeSpace = '\:'` — Space 가 낱말을 끊어, 앞뒤가 글자·숫자에 붙지 않은 낱말(경계 = `\:`·연산자·괄호·문장 처음/끝) `to and or xor not` 만 연산자(`2to` 는 오류 — 예약어라 이름도 아님, Space 로 끊음) ⑤ `:` 키는 `\mathrel{\coloneq}`(MathLive 의 `\coloneq` 는 `\mathop` 이라 뒤의 그리스 단축 `rho` 등이 안 걸림 — 읽기는 둘 다) ⑥ 첨자 안의 `_`·Ctrl+`-` 는 `\_`(§12-16). MathLive 가 내는 모양: 생략 곱·단위는 붙여 씀(`160MPa`), 한 글자 인자는 중괄호 없음(`\frac12m`, `x_1`), `/` 는 바로 앞 항만 분자(`\pi\cdot\frac{d^2}{4}` = `π*(d^2/4)`), 부정은 `\neg`, 문자열 중괄호는 `\textbraceleft`·`\textbraceright`.

| LaTeX | 패드 텍스트 | 비고 |
|---|---|---|
| `\frac{a}{b}` | `a/b`, 분자·분모가 복합이면 `(a + 1)/b` 괄호 | 역방향: `/` 는 항상 `\frac`. 숫자로 끝나는 분수 뒤 괄호는 생략 곱(`\frac{1}{2}\,\left(x\right)` → `1/2 (x)`), 글자로 쓴 `(f)(x)` 는 호출 그대로 |
| `\sqrt{x}` · `\sqrt[n]{x}` | `sqrt(x)` · `root(x, n)` | |
| `a^{b}` | `a^b`(복합이면 `a^(b + 1)`) | `M^{T}` 는 `M^T`(이름 `T` 거듭제곱) |
| `\ptr{M}` `[사용자 2026-11-03]`(§12-15) | `transpose(M)` | 사용자 매크로, 표시는 `M^{\mathsf{T}}` |
| `x_{…}` (글자 열 뒤) | 리터럴 첨자 `x_…`(§3). `H_{2}SO_{4}` ↔ 조각 `[H, 2, SO, 4]` 보존 | Ctrl+`-`·`_` 키 |
| `v\left\lbrack i\right\rbrack` · `M\left\lbrack i,j\right\rbrack` `[사용자 2026-11-03]`(§12-17) | `v[i]` · `M[i, j]` | 피연산자 바로 뒤의 `[` 키가 넣음, `]` 는 틀 밖으로. 옛 `\pidx{v}{i}` 는 읽기만. 피연산자 자리의 이 꼴은 행렬 리터럴로 읽기만 받음(내보내기는 `pmatrix`) |
| `\cdot` | `*` | 표시는 `·` |
| `\times` | `×` | §2.1 4행(외적). `1.5\times10^3` 은 쓰지 않음 — 아래 `\pnum` |
| `\pnum{1.5e3}` · `\pnum{0x1F}` | `1.5e3` · `0x1F` | 숫자 철자 보존 매크로(표시는 1.5×10³·0x1F), 보통 십진수는 그냥 숫자 |
| `\int_{a}^{b} f \, dx` | `integral(f, x, a, b)` | 부정적분 `\int f\,dx` → `integral(f, x)` |
| `\sum_{i=a}^{b} e` · `\prod_{i=a}^{b} e` | `sum(e, i, a, b)` · `product(e, i, a, b)` | `\sum_{i} e`(범위 이름) → `sum(e, i)` |
| `\lim_{x\to a} e` | `limit(e, x, a)` | |
| `\begin{pmatrix} a & b \\ c & d \end{pmatrix}` | `[a, b; c, d]` | `bmatrix` 도 받음 |
| `\mathrm{kN}` · `\frac{\mathrm{m}}{\mathrm{s}}` | 이름 `kN`, `m/s` | 역방향: 단위 표로 해소된 이름은 `\mathrm`, 사용자 변수는 이탤릭. 읽기: `\mathrm{…}` 는 낱말 경계가 아니다 — 앞뒤 글자·첨자와 이름 하나(`\mathrm{a}b` = `ab`, `\mathrm{not}a` = `nota`, `2\mathrm{to}` 는 오류) |
| `x^{2}\left\lbrack i\right\rbrack` · `R^{x}!` · `R^{x}\left(y\right)` | `(x^2)[i]` · `(R^x)!` · `(R^x)(y)` | 닫힌 지수 뒤 인덱스·계승·호출은 거듭제곱 결과에 붙는다(지수 범위는 `{…}`·한 글자). 같은 자리의 필드 접근 `R^{x}.\mathrm{a}`·`R^x.a` 는 왼쪽이 이름이 아니라 거부. 지수 안의 `R^{x.\mathrm{a}}` 는 `R^x.a` 로 받음 |
| `\pi` `\omega` … 그리스 전부 | `π` `ω` … 유니코드 | |
| `\infty` | `∞` | |
| `\mathrel{\coloneq}` · `\coloneq` · `:=` | `:=` | 내보내기는 `\mathrel{\coloneq}`(계약 ⑤) |
| `\:` | 낱말 경계(공백) | 글자·숫자에 붙지 않은 `to and or xor not` 만 연산자, `\:` 자체는 버림(§12-18) |
| `\equiv` | `≡` | |
| `\to` · `\rightarrow` | `->` | 기호 평가만 |
| `\pto` `[사용자 2026-11-03]`(§12-5) | `to` | 환산 전용 매크로(표시 "to"), `\to` 와 구별 |
| `=` | `=` | 평가·표시 단위 자리에만 |
| `\pbeq` `[사용자 2026-11-03]`(§12-12) | `==` | 불 등호 매크로(굵은 `=` 표시), Ctrl+`=` 키 |
| `\ne` `\le` `\ge` `<` `>` | `!=` `<=` `>=` `<` `>` | |
| `\neg`·`\lnot` `\land` `\lor` `\veebar` | `not` `and` `or` `xor` | MathLive 는 `\neg`. 키 입력은 `\:` 낱말(위) |
| `!` | `!` | 계승 |
| `\left(…\right)` | `(…)` | |
| `\left\lvert x\right\rvert` · `\left|x\right|` | `abs(x)` | |
| `\ldots` · `..` | `..` | 범위(정의 오른쪽만) |
| `\sin` `\cos` `\tan` `\ln` `\log` `\exp` 등 `\operatorname{f}` | `sin(…)` … | 함수 호출 |
| `\operatorname{if}\left(a>b,1,2\right)` | `if(a > b, 1, 2)` | 지연 평가 특수 형식(§7.1), 일반 호출과 같은 AST·왕복 |
| `\operatorname{clear}(x)` · `\operatorname{unit}\;…` | `clear(x)` · `unit … := …` | 문장 |
| `\text{…}` | 문자열 `"…"` | 순서: 패드 escape 해독 → 문자값 → LaTeX escape → 역순. escape 는 이 10개만(`latex_out.rs` `text`·`TEXT_WORDS`): `\{` `\}` `\%` `\&` `\#` `\$` `\_` `\textbackslash{}` `\textasciicircum{}` `\textasciitilde{}`, 읽기는 MathLive 의 `\textbraceleft` `\textbraceright` 도. 그 밖 `\` 명령은 오류. 제어 문자(U+0000~001F, 줄바꿈 `\n`·탭 `\t` 포함)는 내보내기 오류(P0 문자열은 한 줄) |
| `\degree` · `^\circ` | 단위 `deg` `[사용자 2026-11-03]`(§12-8) | |
| `\%` | `%` | |
| `R.\mathrm{key}` · `R.key` · `R.\mathrm{key}.\mathrm{allowed}` | `R.key` · `R.key` · `R.key.allowed` | 필드 접근(X12). 점은 그대로, 키는 `\mathrm{…}` 안에 §6 이름 조각(리터럴 첨자 포함) 또는 맨 글자(MathLive 출력). 예약어 키도 허용. `\degree`·`^\circ`·함수 명령·`\operatorname`·`{x}` 는 키로 거부. 바탕 이름은 기존 이름 서식이며 특수 단위는 바탕으로 거부. 내보낸 LaTeX → 가져오기 → 파싱은 같은 AST |
| `\$` | `$` | 화폐 특수 단위. 단위 식·보통 식 모두 이 escape 로 왕복. 문자열 안에서는 기존 `\text{…}` escape 규칙 |

## 9. P0 종료 기준용 사례표 — 키 입력 순서 → 기대 패드 텍스트

**고정 프로필**(모든 행 공통): MathLive 0.111.4, 빈 mathfield, 수학 모드, 커서 끝. `smartSuperscript = false`, §8 MathLive 편집 프로필 계약 ①~⑥. `␣` 는 Space(`\:`, 낱말 경계). 패드 키 바인딩: `:` → `\mathrel{\coloneq}`(Mathcad 정의 키, M-DEF — 그래서 `:=` 를 두 키로 치지 않는다) · `=` → 평가 `=` · Ctrl+`=` → `\pbeq` · Ctrl+Shift+`~` → `\equiv` · Ctrl+`-` → 리터럴 첨자 `_{}` · `[` → 피연산자 뒤면 `\left\lbrack…\right\rbrack`, 피연산자 자리면 `pmatrix` · Ctrl+Shift+`T` → `\ptr`(Mathcad 전치 키와 같은지 미확인) · `to` 는 `␣to␣` 또는 Alt+`T` → `\pto`(둘 다 실측 통과) · 인라인 단축 `sqrt` `pi` `omega` 등 MathLive 기본(계약 ③ 의 것은 끔). `→` 는 오른쪽 화살표(분모·지수·첨자 탈출), `C-` 는 Ctrl, `⏎` 는 Enter(확정 = `compositionend` 뒤 blur/Enter). 종류: **문장** = 확정 뒤 `statement` 파싱 + 왕복 판정(`normalize(roundtrip(s)) == normalize(s)`, AST 동등), **조각** = LaTeX → 텍스트 변환만 비교(확정 안 함). 정본 서식: `:= ≡ = -> == + - to` 앞뒤 공백, `* / ^` 붙임, 생략 곱은 한 칸(`2 x`), `,` 뒤 한 칸. 한글 3건(18~20)은 Windows 한국어 IME 2벌식.

| # | 종류 | 키 입력 순서 | 기대 패드 텍스트 | 확인 점 |
|---|---|---|---|---|
| 1 | 문장 | `F : m * a ⏎` | `F := m*a` | `:` 하나로 `:=`(M-DEF) |
| 2 | 문장 | `F = ⏎` | `F =` | 평가 문장, 뒤 비움 |
| 3 | 문장 | `F : m * a = ⏎` | `F := m*a =` | 정의+평가 |
| 4 | 문장 | `g C-S-~ 9 . 8 1 m / s ^ 2 ⏎` | `g ≡ 9.81 m/s^2` | 전역 `≡`(M-GLB), 생략 곱 + `/`·`^`(= `(9.81*m)/(s^2)`) |
| 5 | 문장 | `F = k N ⏎` | `F = kN` | 표시 단위 자리, 글자 열 `kN` 은 이름 하나 |
| 6 | 문장 | `F ␣ t o ␣ k N = ⏎`(또는 `F Alt-T k N = ⏎`) | `F to kN =` | `\:` 낱말 또는 `\pto`, `\to`(기호 평가)와 구별 |
| 7 | 문장 | `x C-- m a x → : 5 m m ⏎` | `x_max := 5 mm` | 리터럴 첨자, 첨자 탈출, `max` 가 함수 단축으로 바뀌지 않아야 함 |
| 8 | 문장 | `v [ 2 ] = ⏎` | `v[2] =` | `\left\lbrack…\right\rbrack`(M-IDX) |
| 9 | 문장 | `M [ 1 , 2 ] : 3 ⏎` | `M[1, 2] := 3` | 원소 대입 |
| 10 | 조각 | `a / b + c` | `a/(b + c)` | 분모에 머무름(Mathcad "denominators" 규칙·MathLive 기본) |
| 11 | 조각 | `a / b → + c` | `a/b + c` | `→` 로 분모 탈출 |
| 12 | 조각 | `x ^ 2 → + 1` | `x^2 + 1` | 지수 탈출(`smartSuperscript=false`) |
| 13 | 조각 | `x ^ 2 + 1` | `x^(2 + 1)` | 지수에 머무름 |
| 14 | 조각 | `s q r t 2 → * L` | `sqrt(2)*L` | `sqrt` 단축 → `\sqrt{}` |
| 15 | 문장 | `o m e g a : 2 * p i * f ⏎` | `ω := 2*π*f` | 그리스 단축(타임아웃 안에), 주기 표지 명시 환산 식(§3.3 골든) |
| 16 | 문장 | `i : 0 . . 5 ⏎` | `i := 0..5` | `0` 뒤 `.` 이 `..` 로 — 소수점 아님(§1), 기본 간격 1(M-RNG) |
| 17 | 문장 | `f ( x ) : x ^ 2 → + 1 ⏎` | `f(x) := x^2 + 1` | 함수 정의 |
| 18 | 문장 | `ㅎ ㅣ ㅁ : ㅈ ㅣ ㄹ ㄹ ㅑ ㅇ * ㄱ ㅏ ㅅ ㅗ ㄱ ㄷ ㅗ ⏎` | `힘 := 질량*가속도` | `:`·`*`·`⏎` 가 조합을 확정(`compositionend` 뒤 키 처리), 마지막 `도` 는 `⏎` 로 확정 |
| 19 | 문장 | `ㅇ ㅡ ㅇ ㄹ ㅕ ㄱ C-- ㅎ ㅓ ㅇ ㅛ ㅇ → : 1 6 0 M P a ⏎` | `응력_허용 := 160 MPa` | 순서: `력` 조합 확정 → 첨자 진입 → `용` 조합 확정 → `→` 탈출 → `:` |
| 20 | 문장 | `ㄱ ㅣ ㄹ ㅇ ㅣ [ 2 ] = ⏎` | `길이[2] =` | `[` 가 `이` 조합을 확정한 뒤 인덱스 삽입(순서 어긋나면 `[` 누락 — 흉내 20r 재현, 실제 IME 는 P1) |
| 21 | 문장 | `2 m ^ 2 → = ⏎` | `2 m^2 =` | G01 골든: `2*(m^2)` = 2 m², 4 m² 아님 |
| 22 | 문장 | `( 2 m ) ^ 2 → = ⏎` | `(2 m)^2 =` | 4 m² |
| 23 | 문장 | `4 i = ⏎` | `4i =` | 허수 접미(숫자 바로 뒤 단독 `i`) |
| 24 | 문장 | `4 * i = ⏎` | `4*i =` | 이름 `i` 곱(M-IN) — `i` 미정의면 오류 |
| 25 | 문장 | `2 x = ⏎` | `2 x =` | 생략 곱, `2*x` 와 같은 AST |
| 26 | 문장 | 문서에 `m := 5` 가 있을 때 `2 m = ⏎` | `2 m =` | 값 10, '단위 `m` 가림' 경고 — `2*m` 과 같은 해소 |
| 27 | 문장 | `H C-- 2 → S O C-- 4 → = ⏎` | `H_{2}SO_{4} =` | 조각 `[H, 2, SO, 4]`, 중괄호 뒤 본문 복귀(G04) |
| 28 | 문장 | `x C-- 1 → = ⏎` | `x_1 =` | `x_{1}` 정규화 → `x_1`(같은 조각) |
| 29 | 문장 | `r : . 5 . . 1 . 5 ⏎` | `r := 0.5..1.5` | `.5` 입력 허용·정본 `0.5`, `..` 경계(G05) |
| 30 | 문장 | `M C-S-T = ⏎` | `transpose(M) =` | `\ptr` → `transpose` |
| 31 | 문장 | `M ^ T → = ⏎` | `M^T =` | 이름 `T` 거듭제곱, 전치 아님(L01) |
| 32 | 문장 | `a C-= b = ⏎` | `a == b =` | `\pbeq`, 평가 `=` 와 구별(L04) |
| 33 | 문장 | `F = 1 / s ⏎` | `F = 1/s` | 표시 단위가 숫자로 시작(G09) |
| 34 | 문장 | `4 m ^ 0 . 5 → = ⏎` | `4 m^0.5 =` | `4*sqrt(m)`, `(4 m)^0.5` 아님(G09) |
| 35 | 문장 | `u n i t N C-- p e r _ m m 2 → : N / m m ^ 2 ⏎` | `unit N_per_mm2 := N/mm^2` | 단위 정의 문장(§3.3 예), 이름 조각 `[N, per_mm2]` — 첨자 안의 `_`·Ctrl+`-` 는 글자 `_`(LaTeX `\_`, §12-16) |
| 36 | 문장 | `[ 1 ] = ⏎`(커서가 피연산자 자리) | `[1] =` | 1×1 행렬 — `v[1]` 과 위치로 구별(G08). `[` 키가 피연산자 자리에서는 `pmatrix` 를 넣어야 함 |
| 37 | 문장 | `n o t ␣ ( a < b ) ␣ a n d ␣ c = ⏎` | `not (a < b) and c =` | `\lnot`·`\land`·`<` 왕복(L07) |
| 38 | 문장 | `s : " a { b } " ⏎` | `s := "a{b}"` | `\text{a\{b\}}` escape(L08) |
| 39 | 문장 | `1 . 5 e 3 = ⏎` | `1.5e3 =` | `\pnum` 철자 보존, `\times` 와 무관(L09) |
| 40 | 문장 | `2 × 3 = ⏎`(× 는 `\times` 단축) | `2 × 3 =` | 파싱은 `Cross(2, 3)` → 평가 오류 '벡터 아님'(G10·§12-8) |
| 41 | 문장 | `1 / 2 → m = ⏎` | `1/2 m =` | 생략 곱은 `*` 자리라 `(1/2)*m` = 0.5 m — `1/(2 m)` 아님(§12-13 위험 골든). `1/(2 m)` 은 괄호로 |
| 42 | 문장 | `t : 0 , 0 . 1 . . 1 ⏎` | `t := 0, 0.1..1` | 간격 있는 범위(§4.2) |
| 43 | 문장 | `x [ i ] : i ^ 2 ⏎` | `x[i] := i^2` | 인덱스 정의 |
| 44 | 문장 | `s i g m a : F / A ⏎` | `σ := F/A` | 그리스 단축 + 분수 |
| 45 | 문장 | `A : p i * d ^ 2 → / 4 ⏎` | `A := π*(d^2/4)` | `/` 는 바로 앞 항 `d^2` 만 분자(MathLive 실측), `(π*d^2)/4` 와 값만 같고 AST 는 다름 |
| 46 | 문장 | `o m e g a C-- n → : s q r t k / m ⏎` | `ω_n := sqrt(k/m)` | 그리스 이름 첨자, 근호 안 분수 |
| 47 | 문장 | `y : s i n ( x ) + c o s ( x ) ⏎` | `y := sin(x) + cos(x)` | 함수 단축 |
| 48 | 문장 | `E : 2 0 0 G P a ⏎` | `E := 200 GPa` | 단위 생략 곱 |
| 49 | 문장 | `x : - 3 ⏎` | `x := -3` | 단항 음수 |
| 50 | 문장 | `m : r h o * V = ⏎` | `m := ρ*V =` | `:` 뒤 그리스 단축(계약 ⑤) |

50건은 MathLive 0.111.4 실측 50/50 통과(`crates/pad-app/tests/fixtures/mathlive_expected.tsv`). 한글 IME 10건은 P1 첫 실행판에서 사용자가 실제 입력으로 잰다 `[사용자 2026-11-03]`. 회귀 쌍(AST 가 달라야 함): `a/(b/c)` vs `(a/b)/c`, `(-x)^2` vs `-x^2`, `a^(b + c)` vs `a^b + c`, `2 m^2` vs `(2 m)^2`, `1/2 m` vs `1/(2 m)`, `4i` vs `4*i`, `H_2SO_4` vs `H_{2}SO_{4}`, `M^T` vs `transpose(M)`, `a == b =` vs `a = b`(후자는 `b` 가 단위 식이 아니면 오류).

## 10. EBNF

```ebnf
statement   = definition | global_def | evaluation | symbolic | unit_def | clear ;
definition  = target ":=" rhs [ "=" [ unit_expr ] ] ;
global_def  = ident "≡" rhs [ "=" [ unit_expr ] ] ;
evaluation  = expr "=" [ unit_expr ] ;
symbolic    = [ target ":=" ] expr "->" [ keyword { "," expr } ] ;
unit_def    = "unit" ident ":=" unit_expr ;
clear       = "clear" "(" ident ")" ;
target      = ident | ident "(" ident { "," ident } ")" | ident "[" expr [ "," expr ] "]" ;
rhs         = range | expr ;
range       = sum [ "," sum ] ".." sum ;                   (* 정의 오른쪽 전용, 끝값은 산술식 *)

expr        = conv ;
conv        = or_expr { "to" unit_expr } ;
or_expr     = and_expr { ( "or" | "xor" ) and_expr } ;
and_expr    = not_expr { "and" not_expr } ;
not_expr    = "not" not_expr | cmp ;
cmp         = sum { ( "==" | "!=" | "<" | "<=" | ">" | ">=" ) sum } ;
sum         = product { ( "+" | "-" ) product } ;
product     = unary { ( "*" | "·" | "/" | "×" ) unary | juxta } ;
juxta       = power ;                                      (* 생략 곱(§2.1 4행): 직전 unary 가 number·imaginary 토큰으로 끝나고
                                                                이 power 의 첫 토큰이 ident·special_unit·"("·호출 자리의 "if" 일 때만. 2 if(1,2,3) = 2*if(1,2,3). 2 m^2 = 2*(m^2), 2 m! = 2*(m!) [리더 2026-11-04] *)
unary       = ( "-" | "+" ) unary | power ;
power       = postfix [ "^" unary ] ;                       (* 오른 결합: 2^-1, 2^3^2 *)
postfix     = primary { "." ident | "[" expr [ "," expr ] "]" | "(" [ expr { "," expr } ] ")" | "!" } ;
                                                           (* "." 은 바로 뒤가 숫자가 아니고, 누적 왼쪽 AST 가 ident 또는 필드 접근일 때만(X12).
                                                              "." 바로 뒤 ident 는 예약어·바인더 이름도 허용: R.sum, R.unit, R.to to m *)
primary     = number | imaginary | string | ident | special_unit | "∞"
            | "(" expr ")" | matrix | if_call ;
if_call     = "if" "(" [ expr { "," expr } ] ")" ;       (* 호출 AST. 인자 수는 평가기가 검사. 이름 단독·정의 대상은 예약 *)
matrix      = "[" row { ";" row } "]" ;                    (* 피연산자 자리의 "[" 만 *)
row         = expr { "," expr } ;
keyword     = ident ;                                      (* P4 에서 목록 고정 *)

unit_expr   = uterm { ( "*" | "·" | "/" ) uterm | ujuxta } ;
ujuxta      = special_unit [ "^" uexp ] ;                   (* 직전 uterm 이 number 토큰으로 끝나는 숫자 항일 때만 생략 곱. 정본은 "*" *)
uterm       = unit_name [ "^" uexp ] | number | "(" unit_expr ")" ;
unit_name   = ident | special_unit ;                       (* 단위 표에서 해소, §5 *)
uexp        = [ "-" ] number | "(" [ "-" ] integer "/" integer ")" ;

(* lexer *)
ident       = base { "_{" sub_text "}" base } [ "_" ( sub_text | "{" sub_text "}" ) ] ;   (* 첨자는 잇달아 둘 수 없다 §12-16 *)
base        = ident_start { ident_cont } ;
ident_start = XID_Start ;
ident_cont  = (XID_Continue - "_" - "·" - U+0387) | "′" ;
sub_text    = ident_cont [ { ident_cont | "_" } ident_cont ] ;   (* 안의 `_` 는 글자, 처음·끝 `_` 는 오류 §3 *)
special_unit= "%" | "$" | [ "Δ" ] "°" { ident_cont } ;
number      = digits [ "." digits ] [ exp ] | "." digits [ exp ]
            | "0x" hexdig { hexdig } | "0b" bindig { bindig } | "0o" octdig { octdig } ;
imaginary   = number ( "i" | "j" ) ;                      (* 공백 없이 붙고 뒤에 ident_cont 가 안 올 때 *)
exp         = ( "e" | "E" ) [ "+" | "-" ] digits ;
digits      = digit { digit } ;  digit = "0"…"9" ;  hexdig = digit | "a"…"f" | "A"…"F" ;
bindig      = "0" | "1" ;  octdig = "0"…"7" ;  integer = digits ;
string      = '"' { char | escape } '"' ;                  (* char·escape 는 §1 *)
```

토큰 규칙: `.` 은 바로 뒤가 숫자일 때만 숫자의 일부, 아니면 `..` 의 시작 또는 필드 접근(§2.1). `1.`·`2.5.`·`x := 2.` 처럼 숫자 뒤 끝 점은 "소수점 뒤에 숫자가 없다" 오류. 예약어·바인더 이름(§1)은 `ident` 로 내지 않되, `.` 바로 뒤 낱말은 예약어여도 키 식별자로 낸다. `·` 는 곱 토큰, U+0387은 이름 글자가 아니며 지원 연산자도 아니므로 거부. `×` 는 CROSS 토큰으로 남겨 파싱 뒤 `Cross(a, b)`.

상한(`crates/pad-parse/src/lib.rs`, 넘으면 패닉 없이 오류 — 계획서 §10·§11 퍼징 조건):
- 길이: 패드 텍스트 4,096 자(유니코드 스칼라 수, `MAX_LENGTH`). 직접 입력 길이와 정본 출력 길이를 검사한다. LaTeX 에서 옮긴 중간 텍스트는 정본 출력 기준으로 검사하며, 변환 과정의 간격(`R .key`, `key * b`)·보이지 않는 묶음은 길이에 세지 않는다(문자열 안 공백은 정본에도 남으므로 센다). LaTeX 는 읽기·내보내기 모두 18 × 4,096 = 73,728 자(`MAX_LATEX_LENGTH` `[사용자 2026-11-03]` — 한 글자의 가장 긴 LaTeX 꼴 `\textasciicircum{}` 18 자 기준. 내보내기도 같은 상한으로 막으므로 내보낸 LaTeX 는 늘 다시 읽힌다 — 넘으면 내보내기 오류).
- 토큰: 512 개(`MAX_TOKENS`).
- 깊이: 64(`MAX_DEPTH`) — AST 뿌리에서 잎까지 가장 긴 경로의 식·단위 식 노드 수(잎 포함). 괄호 `( )` 도 노드 하나, `a+b+…`·`x!!…` 처럼 누적되는 연산도, 단위 식 사슬 `m/s/kg`(AST 는 평평하지만 LaTeX 로 내보내면 `\frac` 이 겹친다)도 한 단계씩 센다(왼쪽 결합 트리처럼 첫 항이 가장 깊고, 뒤 항·묶음은 제 자리 깊이) — 그래서 받은 문장은 늘 LaTeX 로 왕복한다. LaTeX 읽기는 숫자만 든 `{…}`(`\frac{1}{2}` 의 `{1}`)를 깊이에 세지 않는다(AST 노드가 아님, 결과 텍스트는 다시 파서 깊이 검사를 거친다). 파서·LaTeX 읽기는 재귀 중에, `print`·LaTeX 내보내기는 AST 를 미리 세어 막는다.

평가기 자원 계약 `[리더 2026-11-04]`: 행렬·배열은 총 논리 원소 2^24개, 문자열은 UTF-8 2^26바이트까지 허용한다. 중첩 배열의 하위 원소도 누적하고, 상한·크기 곱셈 넘침·메모리 예약 실패는 큰 결과 할당 전에 `resource_limit` 오류 값으로 낸다. Matrix data·Array items·Str는 Arc로 공유해 이름·바인딩의 복사를 상수 비용으로 처리한다. 외부 행렬의 유한성 검사는 평가 중 같은 저장소·Meta에 대해 한 번 수행한다. 배열은 깊은 중첩도 반복으로 해제한다. `Environment::cancelled()`의 기본값은 false이며 평가·합/곱·행렬·문자열 순회는 약 1024 작업마다 취소를 확인하고 `cancelled` 오류 값을 낸다. 행렬 정수 거듭제곱은 제곱 반복이다. 평가기의 단위 식 깊이는 위 파서 정의와 같은 항 위치별 깊이로 계산한다.

## 11. P0 범위 밖(이 문서가 정하지 않음)
프로그램 문법(P3 `program` 영역), 기호 키워드 목록(P4), 벡터화 화살표, 복합 단위 표기(ft-in), 진법·분수 표시 서식, 솔브 블록 문법(P3), 문자열 연산자, 여러 줄 문자열.

## 12. 확정 결정 18건 — 전부 `[사용자 2026-11-03]`(권장 보기 (a) 채택, Sol 의견은 `grammar-sol.md` §5 — 1번만 갈렸고 사용자가 `′` 허용으로 확정)

1. 식별자: 유니코드 XID + 한글 + `′`(U+2032), `.`·`_` 는 식별자 글자 아님(§6). 계획서 §7 표 2행의 `[사용자 2026-11-09]` 을 이 결정으로 확정.
2. 리터럴 첨자 끝: `_` 뒤 맨 첨자는 식별자 글자 끝까지, 본문을 이어 쓰려면 `_{…}`(§3).
3. 배열 인덱스: `v[i]`·`M[i, j]` 만, 행·열은 `row(M, i)`·`col(M, j)`, LaTeX 는 17번으로 바뀜(§3·§8).
4. 단위 이름 해소: 단위는 보통 이름, 생략 곱, 자리 상관없이 사용자 정의가 단위를 가림(경고)(§5).
5. 표시 단위 문장 `expr = unit_expr`, 환산 `to` 는 LaTeX `\pto`(§2.2·§8).
6. 전역 정의 ASCII 별칭 `::=`(최장 일치)(§2.3).
7. 진법 리터럴 접두 `0x`·`0b`·`0o`, 철자 보존 `\pnum`(§1·§8).
8. `×` 는 3-벡터 외적 노드만, `°`·`\degree` 는 단위 `deg`(§2.1·§5).
9. `-2^2 = -4`, `2^-1 = 2^(-1)`(§2.1).
10. 행렬 리터럴 `[a, b; c, d]`, 피연산자 자리의 `[` 로 판별(§4.1).
11. 한글 이름은 해소·해시·저장 전 NFC(호환 자모는 합치지 않음)(§6).
12. 불 등호 `==` 는 LaTeX 매크로 `\pbeq` + Ctrl+`=`(§8).
13. 생략 곱은 숫자 바로 뒤 식별자·특수 단위·`(` 만, `*` 와 같은 자리(`1/2 m = (1/2)*m`, 사례 #41). `4i`(붙임)만 허수, `4 i` 는 곱, 단독 `i`·`j` 는 보통 이름(§1·§2.1).
14. 바인더 이름 `sum product integral limit` 재정의 금지(§7).
15. 전치는 텍스트 `transpose(M)` 만, LaTeX `\ptr{M}`, `M^T` 는 이름 `T` 거듭제곱(§4.1·§8).
16. 첨자는 잇달아 둘 수 없고 첨자 안의 `_` 는 첨자 글자다: `N_per_mm2` = `[N, per_mm2]`, LaTeX `N_{per\_mm2}`. 편집기에서 첨자 안의 `_`·Ctrl+`-` 는 글자 `_` 를 넣는다(MathLive P0 사례 #35, `docs/spikes/p0-mathlive.md`) `[사용자 2026-11-03]`.
17. 인덱스 LaTeX 는 편집·내보내기 모두 `v\left\lbrack i\right\rbrack`, `\pidx` 는 읽기만 — 매크로 칸에는 키보드로 넣을 수 없음(P0 실측) `[사용자 2026-11-03]`.
18. 수식 칸의 Space 는 `\:` 낱말 경계, `\:` 로 둘러싼 `to and or xor not` 만 연산자, 이름을 깨는 기본 인라인 단축은 끔(§8 계약 ③④) `[사용자 2026-11-03]`.

## 13. 프로그램 문법(P3 `program` 영역) — 별도 진입 `pad_parse::program::parse_program`

기존 `Stmt`·`parse` 는 그대로다(`←` 는 거기서 여전히 쓸 수 없는 문자). 키워드 영어·지역 정의 `←`(입력 `<-`)·고정폭 글 편집 + 정적 조판은 `[사용자 2026-11-09]`(Q-P 전부 권장안, note-0371). `[사용자 2026-11-09]` 표시는 사용자가 아직 정하지 않은 값이다.

```ebnf
program    = { line } ;                                  (* 줄마다 문장 하나, 빈 줄·앞뒤 공백·들여쓰기는 뜻 없음 *)
pstmt      = local | expr
           | "if" expr  { "else" "if" expr  block } [ "otherwise" block ] "end"
           | "for" ident "in" ( range | expr ) block "end"
           | "while" expr block "end"
           | "try" block "on" "error" block "end"
           | "break" | "continue" | "return" [ expr ] ;
local      = ( ident | ident "[" expr { "," expr } "]" ) ( "←" | "<-" ) expr ;
block      = { pstmt } ;
```

- 키워드는 줄 첫 낱말(글자·숫자·`_` 연속)이 정확히 같을 때만이다. `if`·`while`·`for`·`return` 은 줄 첫 낱말이면 늘 문장이라 이름으로 못 쓴다(식 `if(a, b, c)` 호출은 줄 안에서만). `end`·`try`·`break`·`continue`·`otherwise`·`on error` 는 그 낱말만 있을 때 키워드, 뒤에 다른 글이 오면(`end + 1`, `try ← 3`) 보통 식·정의.
- 마지막 갈래는 `otherwise`(Mathcad 용어). `else` 단독은 오류(안내 문구 포함). `else if` 는 `otherwise` 뒤에 올 수 없다.
- 블록 닫개 `end` `[사용자 2026-11-09]` — 들여쓰기에 뜻을 주지 않으려는 선택(고정폭 글 편집·붙여넣기에서 공백이 깨져도 구조가 산다). `for … in` 의 `in` 도 `[사용자 2026-11-09]`(Mathcad 는 `∈`).
- `←` 는 줄의 괄호·문자열 밖 첫 `←`·`<-`. 붙여 쓴 `a<-1` 은 정의, 띄운 `a < -1` 은 비교다. 대상은 이름 하나 또는 `v[i]`·`M[i, j]`, 오른쪽은 식이다(범위 `a..b`·`=` 꼬리·함수 정의 `f(x) ←` 는 오류). 정의는 프로그램 안 지역이다(design-plan 이름 해소 규칙). `:=` 는 프로그램 안에서 오류(`←` 안내).
- `for` 반복 대상은 정의 오른쪽과 같은 `rhs`(범위 `0..9`·`1, 3..9` 또는 식)이다. `break`·`continue` 는 `for`·`while` 안에서만.
- `try` 본문에서 난 오류 값은 `on error` 블록으로 넘어간다(design-plan '오류 값은 읽을 수 있는 값'). 이 절은 문법만 정한다 — 평가는 pad-core 몫.
- 상한: 줄마다 §10 상한(길이·토큰·깊이)이 그대로 걸린다. 프로그램 전체 65,536 자(`MAX_PROGRAM_LENGTH` `[사용자 2026-11-09]`), 블록 중첩 깊이 64(`MAX_DEPTH` 재사용).
- 정본 출력 `print_program`: 들여쓰기 2칸, `←`, 키워드 소문자, 끝 개행 없음. 왕복(파싱→출력→파싱) AST 동일.
- LaTeX `program_to_latex`: 읽기용 정적 조판, 되읽기 없음. `\begin{array}{l}` 한 줄 한 행, 블록 안은 `\quad` 들여쓰기, `end` 는 쓰지 않는다(들여쓰기가 블록을 보인다). 키워드는 `\mathbf{…}`, 지역 정의는 `\leftarrow`.
