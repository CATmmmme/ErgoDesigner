// 알림 한 곳(R0721): app.js 등 고전 스크립트가 orca-ui 공용 토스트(toast.js, ES 모듈 사본)를 부르는 다리.
// window.padNotify(text, { level, action, timeout }) — level info|ok|warn|error. 모듈이 뜨기 전에 온 알림은 줄 세웠다가 순서대로 낸다.
// 화면에 늘 보이는 상태 표시는 알림이 아니라 여기로 보내지 않는다.
(function (root) {
  let mod = null;
  const early = [];
  root.padNotify = (text, opts) => {
    if (!text) return null;
    if (mod) return mod.toast(text, opts);
    early.push([text, opts]);
    return null;
  };
  // 모듈이 못 뜨면(웹 밖 시험·파일 열기 실패) 알림만 잃는다 — 앱 동작은 막지 않는다.
  import("./toast.js").then((m) => { mod = m; for (const [t, o] of early.splice(0)) m.toast(t, o); }).catch(() => { early.length = 0; });
})(typeof window !== "undefined" ? window : globalThis);
