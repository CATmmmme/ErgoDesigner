// 할 일 관리 화면 시험용 가짜 명령 — 규칙은 Rust(drawbom-core)가 진짜이므로 따로 흉내 내지 않고, 시험 스크립트(todo_check.mjs)가 띄운
// 규칙 서버(`/__rpc`)로 그대로 넘긴다. 서버가 없으면(ui_check.mjs: 정적 서버만 있음) 명령은 실패하고 화면은 상태 줄에 알릴 뿐이다.
(() => {
  const M = window.__mock;
  if (!M) return;
  M.handlers.todo_call = async ({ name, args }) => {
    let r;
    try { r = await fetch("/__rpc", { method: "POST", body: JSON.stringify({ name, args }) }); } catch { throw "규칙 서버에 닿지 못했습니다(화면 시험 전용 모의)"; }
    if (!r.ok) throw "규칙 서버가 없습니다(화면 시험 전용 모의)";
    const j = await r.json();
    if ("err" in j) throw j.err;
    return j.ok;
  };
})();
