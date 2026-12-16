// 호스트 어댑터(R0714): 노트 화면이 Rust 에 부르는 길을 한 곳에 모은다 — 화면 코드는 같고, 담는 그릇만 둘이다:
//  · 노트 단독판(src-tauri 실행 파일)  · ErgoDesigner 의 '노트' 탭(껍데기가 같은 플러그인을 싣고, 탭 웹뷰에 `__ergo` 를 넣는다)
// 노트 플러그인 명령은 어디서나 `plugin:note|<명령>`(권한은 note:default 를 받은 웹뷰만). 단독판 실행 파일에만 있는 명령(트레이·`.md` 열기 요청·끝내기)은
// 탭 안에 없다 — `hostAvailable()` 이 false 라 그 단추·귀 달기를 만들지 않는다(창 틀·제목 줄도 껍데기가 맡는다). 웹(브라우저) 판은 둘 다 false.
const tauri = (w = globalThis) => w.__TAURI__;

/** ErgoDesigner 탭 안인가 — 껍데기가 모든 웹뷰의 시작 스크립트로 `window.__ergo` 를 넣는다(shell/src/page_init.js) */
export const embedded = (w = globalThis) => !!w.__ergo;

/** 노트 플러그인 명령 부르기 */
/** t: Tauri 전역(기본 globalThis.__TAURI__) — 볼트 모듈처럼 시작 때 전역을 붙들어 둔 쪽이 그것을 넘긴다 */
export const noteInvoke = (cmd, args, t = tauri()) => t.core.invoke(`plugin:note|${cmd}`, args);

/** 단독판 실행 파일에만 있는 창·트레이 쪽 명령을 쓸 수 있는가(Tauri 안이고 탭이 아님) */
export const hostAvailable = (w = globalThis) => !!tauri(w) && !embedded(w);

/** 단독판 실행 파일의 명령 부르기 — `hostAvailable()` 일 때만 */
export const hostInvoke = (cmd, args) => tauri().core.invoke(cmd, args);
