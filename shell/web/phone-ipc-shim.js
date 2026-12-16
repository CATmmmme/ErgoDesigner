// iframe 안 Tauri IPC 잇기 + 앱의 `window.__ergo`(R0748) — 모든 프레임에 Tauri 스크립트 다음·앱 스크립트 앞에서 돈다(`initialization_script_for_all_frames`, src/phone.rs).
// 안드로이드 wry 는 `addDocumentStartJavaScript` 로 init 스크립트를 넣어 iframe 에도 `__TAURI_INTERNALS__` 가 생긴다(주 프레임 한정 표시가 안 먹는다, 실측). 그런데 Rust 의 응답은 늘 주 프레임에서
// `runCallback(id, data)` 로 풀려 iframe 에서 건 호출의 콜백(iframe 자기 Map `callbacks` 안)을 못 찾는다("Couldn't find callback id") → 호출이 영영 안 돌아온다.
// 고침: iframe 의 `callbacks` Map 에 넣고 빼는 것을 주 프레임 Map 에도 똑같이 한다 → 주 프레임 runCallback 이 iframe 의 콜백 함수를 그대로 부른다(호출·이벤트·채널 모두 같은 길).
// 같은 출처 iframe 만 된다(top 접근).
// `__ergo` 는 데스크톱 껍데기가 모든 탭 웹뷰에 넣는 것(shell/src/page_init.js)의 폰 판이다 — 앱 화면이 '탭 안(embedded)'으로 알아보고 단독판 몫을 건너뛴다.
// `invoke(명령)`: 껍데기 몫 명령 가운데 폰 껍데기 웹이 직접 하는 것(`top.__phone.commands` — 건너가기·찾기 닫기)은 거기로, Rust 에 있는 것(ALLOWED)은 IPC 로,
// 나머지(동기화·요청 만들기 등 데스크톱 전용)는 '준비 중' 으로 거절한다 — 앱은 거절을 이미 알림으로 다룬다.
// 2단계: 앱 iframe 은 데스크톱 `page_init.js` 처럼 설정 줄(`window.__ergoSettings()`)을 껍데기에 알린다(`__ergoSettingsChanged`) · 안드로이드 뒤로 가기용 `window.__ergoBack()` 기본값을 세운다(앱이 자기 것을 덮어쓸 수 있다, docs/연동.md §21).
(function () {
  if (window === window.top) return;
  var m = /^\/(note|pad|hub)\//.exec(location.pathname);
  var s = /^\/phone-(search|settings)\.html$/.exec(location.pathname);
  var id = m ? m[1] : s ? s[1] : null;
  var ALLOWED = { vault_current: 1, vault_report: 1, ergo_pad_recent: 1, ergo_search: 1, phone_look: 1, phone_open_pad: 1, phone_report: 1 };
  // 동기화(R0739 4e): 프레임마다 더 부를 수 있는 이름 — 설정 화면은 연결·스위치(`sync_*`), 노트는 접속 정보(`sync_link`, 열쇠 글자가 오는 단 하나의 길), 노트·패드는 볼트 설정 칸(`ergo_settings_*`).
  // 이것은 JS 쪽 정리일 뿐 경계가 아니다 — 폰은 한 웹뷰라 Rust 가 부른 iframe 을 못 가르고(wry 가 같은 출처 iframe 에는 출처만 준다, 조사 B1) 권한 파일(phone.json)은 모두를 받는다. 같은 출처의 다른 프레임 스크립트는 이 목록을 우회할 수 있다(연동.md §25).
  var PER_FRAME = {
    settings: { sync_state: 1, sync_connect: 1, sync_disconnect: 1, sync_now: 1, sync_confirm_deletes: 1, sync_old_off: 1, sync_set: 1 },
    note: { sync_link: 1, ergo_settings_import: 1, ergo_settings_set: 1 },
    pad: { ergo_settings_import: 1, ergo_settings_set: 1 },
  };
  if (id) {
    // 보이지 않게 미리 열린 앱(껍데기 `.pre`, 설정 화면이 줄을 불러오려고)은 초점을 못 가진다 — 앱이 시작하며 칸에 focus() 하면(패드 복구 질문 등) 설정 칸의 키보드를 뺏기 때문이다(R0748 결함 찾기 1회차).
    // iframe 의 `inert` 는 안쪽 문서의 스크립트 focus() 를 막지 못한다(실측, Chrome 157). 그래서 문서 시작부터 focus 를 막는다 — 껍데기가 보이게 하면(`.pre` 를 뗌) 다시 듣는다.
    var preHidden = function () { try { return !!(window.frameElement && window.frameElement.classList.contains("pre")); } catch (e) { return false; } };
    var focusEl = HTMLElement.prototype.focus, focusSvg = typeof SVGElement !== "undefined" ? SVGElement.prototype.focus : null, focusWin = window.focus;
    HTMLElement.prototype.focus = function () { if (preHidden()) return; return focusEl.apply(this, arguments); };
    if (focusSvg) SVGElement.prototype.focus = function () { if (preHidden()) return; return focusSvg.apply(this, arguments); };
    window.focus = function () { if (preHidden()) return; return focusWin.apply(this, arguments); };
    window.__ergo = {
      id: "tab-" + id,
      invoke: function (c, a) {
        var top = window.top.__phone;
        if (top && top.commands && Object.hasOwn(top.commands, c)) return Promise.resolve().then(function () { return top.commands[c](a || {}, id); });
        if (Object.hasOwn(ALLOWED, c) || (Object.hasOwn(PER_FRAME, id) && Object.hasOwn(PER_FRAME[id], c))) return window.__TAURI_INTERNALS__.invoke(c, a);
        return Promise.reject("폰에서는 아직 쓸 수 없어요 (준비 중)");
      },
      report: function (kind, data) {
        var top = window.top.__phone;
        return Promise.resolve(top && top.onReport ? top.onReport(kind, data, id) : undefined);
      },
      max: false,
      phone: true, // 폰 껍데기 표시 — 허브 안 설정 창이 폴더·zip 쪽(내보내기·가져오기·저장 위치)을 뺀다
      htmlScriptsOff: true, // 노트: 볼트 안 .html 그려 보기는 스크립트를 처음부터 끈다(사용자가 켠 경로만) — wry 0.57.3 로 샌드박스 프레임 IPC 를 막은 위에 한 겹 더
    };
    // 앱별 설정 한 틀(연동.md §20) — 알리는 때는 데스크톱과 같다: 열린 뒤 1.5초·앱이 `__ergoSettingsChanged()` 를 부를 때·다시 보일 때. 설정 화면·찾기는 알릴 줄이 없다
    if (m) {
      var push = function () {
        if (typeof window.__ergoSettings !== "function") return;
        try { var st = window.__ergoSettings(); if (st && typeof st === "object") window.__ergo.report("settings", st); } catch (e) { /* 앱이 아직 준비 전 */ }
      };
      window.__ergoSettingsChanged = push;
      addEventListener("load", function () { setTimeout(push, 1500); });
      document.addEventListener("visibilitychange", function () { if (document.visibilityState === "visible") push(); });
    }
    // 뒤로 가기 기본값(R0748 폰 2단계): 보이는 대화상자·메뉴·찾기 칸이 있으면 Esc 를 눌러 닫는다 — 앱들이 공통으로 Esc 로 닫고 처리했으면 preventDefault 를 하므로 그것을 '처리함'으로 본다.
    // 열린 것이 없으면 Esc 를 보내지 않는다(Esc 가 계산 취소 같은 다른 일을 하는 앱이 있다). 앱에 안쪽 뒤로가 있으면(노트) `window.__ergoBack` 을 자기 것으로 덮는다.
    var OVERLAYS = '[role="dialog"],[role="alertdialog"],[aria-modal="true"],[role="menu"],[role="search"],.scrim,.overlay';
    var shown = function () { return Array.prototype.filter.call(document.querySelectorAll(OVERLAYS), function (e) { return e.getClientRects().length > 0; }).length; };
    window.__ergoBack = function () {
      var before = shown();
      if (!before) return false;
      var a = document.activeElement, t = a && a !== document.body && a.tagName !== "IFRAME" ? a : document;
      var ev = new KeyboardEvent("keydown", { key: "Escape", code: "Escape", keyCode: 27, which: 27, bubbles: true, cancelable: true });
      t.dispatchEvent(ev);
      // preventDefault 를 안 하고 닫는 앱(허브 도구 상자)도 있다 — 보이는 겹창이 줄었으면 처리한 것으로 센다(안 그러면 닫기와 앞 탭 이동이 한꺼번에 일어난다)
      return ev.defaultPrevented || shown() < before;
    };
  }
  var mine, theirs;
  try {
    mine = window.__TAURI_INTERNALS__ && window.__TAURI_INTERNALS__.callbacks;
    theirs = window.top.__TAURI_INTERNALS__ && window.top.__TAURI_INTERNALS__.callbacks;
  } catch (e) {
    return; // 다른 출처 — top 을 못 만진다
  }
  if (!mine || !theirs) return;
  // 응답 값은 주 프레임에서 만들어져 iframe 에는 '다른 영역' 객체로 온다 — plugin-fs `readFile` 이 `arr instanceof ArrayBuffer` 로 가르다 빗나가 `Uint8Array.from(buf)` = 빈 배열이 된다(실측: 에뮬레이터에서 파일 읽기가 0바이트).
  // 그래서 주 프레임 쪽 콜백이 값을 iframe 영역의 ArrayBuffer 로 복사해 넘긴다. shortcut: 최상위 값이 ArrayBuffer 일 때만 — JSON 객체 안에 든 바이너리는 아직 없다, 생기면 깊이 훑기로 올린다.
  var AB = window.ArrayBuffer;
  function own(r) {
    if (r && !(r instanceof AB) && Object.prototype.toString.call(r) === "[object ArrayBuffer]") {
      var src = new window.top.Uint8Array(r), dst = new window.Uint8Array(src.length);
      dst.set(src);
      return dst.buffer;
    }
    return r;
  }
  var set = mine.set.bind(mine), del = mine.delete.bind(mine);
  mine.set = function (k, v) { theirs.set(k, function (r) { return v(own(r)); }); return set(k, v); };
  mine.delete = function (k) { theirs.delete(k); return del(k); };
})();
