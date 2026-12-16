// ErgoNote Rust 핵심(core/ → web/core/ 의 WASM) 불러오기. R0625 3단계.
// 맨 위 await 로 한 번 초기화한다 — 그래서 이 파일을 가져오는 scrypt·diff·merge3 는 옛 JS 판처럼 동기 함수 그대로 쓸 수 있다.
// 산출물(web/core/*)은 scripts/build_core.py 가 만들고 저장소에 올려 둔다(빌드 없는 정적 파일, 사용자 PC 에 Rust 가 없어도 돈다).
// 화면 코드는 이 파일을 직접 가져오지 말고 옛 모듈 이름(scrypt.js 등)을 쓴다. 예외는 `coreLoadError`(앱 시작 때 알림)뿐이다.
//
// 지원 최소판: 최상위 await·WebAssembly 가 있는 곳 — Chromium 89(WebView2 포함)·Firefox 89·Safari 15·Node 14.8 이상(코드상 이유일 뿐, 실제로 돌려 본 Node 는 22·24 뿐이다). 이 파일은 정규식 lookbehind 를 쓰지 않는다(그것을 모르는 Safari·WKWebView 16.3 이하에서 구문 오류로 모듈이 통째로 안 읽혀 B 의 try/catch 도 못 잡는다 — tests/js/core_review.test.mjs 2-1 이 이 파일들을 훑는다). 그보다 오래된 웹뷰는 이 파일(과 이 파일을 가져오는 앱) 자체가 읽히지 않는다.
//
// 올리기에 실패하면(파일 없음·차단·CSP·오래된 웹뷰의 WASM 미지원) 모듈 그래프가 통째로 죽지 않게 한다: `core` 는 호출하면 한국어 오류를 던지는 껍데기가 되고,
// 앱은 `coreLoadError()` 로 알림을 한 번 띄운다(web/js/app.js boot). 그때는 셋(scrypt·글 비교·병합)과 머리말·속성(db/yaml·frontmatter·props/propyaml, R0625 둘째 묶음) 읽기·고치기가 실패한다 — 머리말이 없는 노트 본문 읽기·보기는 돈다.
// 옛 JS 구현을 대신 쓰는 길은 두지 않는다(같은 논리가 두 벌이 된다).

let wasm = null;
let loadError = null;

try {
  const glue = await import("../core/ergo_note_wasm.js");
  const wasmUrl = new URL("../core/ergo_note_wasm_bg.wasm", import.meta.url);
  let source = wasmUrl;
  if (wasmUrl.protocol === "file:" && globalThis.process?.versions?.node) {
    // Node(시험·동기화 도구)는 fetch 로 file: 주소를 못 읽어 파일에서 바로 읽는다. getBuiltinModule 은 Node 22.3·20.16 부터라 없으면 import 로(지정자를 쪼개 브라우저 번들러가 따라가지 않게, `node:` 접두 없이 — 접두를 import() 가 아는 판은 14.13.1 부터라 14.8~14.13 에서 막힌다)
    const fs = globalThis.process.getBuiltinModule?.("node:fs") ?? (await import(["f", "s"].join("")));
    source = fs.readFileSync(wasmUrl);
  }
  await glue.default({ module_or_path: source });
  wasm = glue;
} catch (e) {
  loadError = new Error(`ErgoNote 핵심(WASM)을 불러오지 못했어요 — 암호 키 만들기·시각·글 비교·동기화 병합·노트 머리말(속성) 읽기·고치기를 쓸 수 없어요. 앱을 다시 설치하거나 다시 시작해 보세요. (원인: ${e?.message ?? e})`, { cause: e });
}

/** WASM 핵심. 못 올렸으면 어떤 함수든 부르는 순간 한국어 오류를 던진다 */
export const core = wasm ?? new Proxy({}, { get: () => () => { throw loadError; } });

/** WASM 을 못 올렸으면 그 오류(한국어 글 `.message`), 올렸으면 null — 앱이 시작할 때 알림에 쓴다 */
export const coreLoadError = () => loadError;

// ---------- 글 경계 부호화 ----------
// Rust 글(&str)은 UTF-16 의 짝 없는 서로게이트(U+D800~DFFF 낱개)를 못 담아 wasm-bindgen 이 U+FFFD 로 바꾼다 — 글이 조용히 달라지고 서로 다른 두 글이 같다고 판정된다(결함 찾기 I).
// 그래서 글을 넘기기 전 짝 없는 서로게이트를 둘로 쓰고(ESC=U+FFFE 와 U+E000+k), 글자 U+FFFE 자체는 두 번 쓴다. 받은 뒤 되돌린다. core/src/lib.rs 의 같은 이름 상수와 한 벌이다.
// 온전한 글(대부분)은 두 검사만 하고 그대로 넘어간다.
const ESC = "￾";
/** 짝 없는 서로게이트가 있나. 정규식 lookbehind 는 Safari·WKWebView 16.3 이하에서 모듈 전체를 구문 오류로 죽이므로 코드 단위를 직접 훑는다 */
export function hasLone(s) {
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c < 0xd800 || c > 0xdfff) continue;
    if (c <= 0xdbff && i + 1 < s.length && (s.charCodeAt(i + 1) & 0xfc00) === 0xdc00) i++; // 짝 맞은 쌍은 둘 다 넘는다
    else return true; // 앞에 높은 쪽이 없는 낮은 쪽, 또는 뒤에 낮은 쪽이 없는 높은 쪽
  }
  return false;
}
const wellFormed = typeof "".isWellFormed === "function" ? (s) => s.isWellFormed() : (s) => !hasLone(s);

/** 글 → Rust 로 넘길 글. 문자열이 아니면 그대로(옛 판이 던지던 오류는 wasm-bindgen 이 낸다) */
export function wtfIn(s) {
  if (typeof s !== "string" || (wellFormed(s) && !s.includes(ESC))) return s;
  let out = "";
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c === 0xfffe) out += ESC + ESC;
    else if (c >= 0xd800 && c <= 0xdbff && i + 1 < s.length && (s.charCodeAt(i + 1) & 0xfc00) === 0xdc00) out += s[i] + s[++i];
    else if (c >= 0xd800 && c <= 0xdfff) out += ESC + String.fromCharCode(0xe000 + c - 0xd800);
    else out += s[i];
  }
  return out;
}

/** Rust 에서 받은 글 → 원래 글. 글이 아니면(null·undefined) 그대로 */
export function wtfOut(s) {
  if (typeof s !== "string" || !s.includes(ESC)) return s;
  let out = "";
  for (let i = 0; i < s.length; i++) {
    const c = s.charCodeAt(i);
    if (c !== 0xfffe) { out += s[i]; continue; }
    const n = s.charCodeAt(i + 1);
    if (n === 0xfffe) { out += ESC; i++; }
    else if (n >= 0xe000 && n <= 0xe7ff) { out += String.fromCharCode(0xd800 + n - 0xe000); i++; }
    else out += ESC;
  }
  return out;
}
