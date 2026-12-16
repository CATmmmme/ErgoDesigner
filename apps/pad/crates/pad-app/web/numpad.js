// 숫자 자판: 터치·펜으로 셀렉터 영역의 숫자 입력 핀을 누르면 아래에서 올라오는 자판(소프트 키보드 대신).
// 옮겨 온 곳: OdysseySelector webapp/ui/md-number.js 의 MdNumpad(_press·_docKey·_finish) — 선정기 저장소 HEAD 에서 읽은 동작 그대로
// (처음 누른 숫자는 기존 값을 바꿔 씀 · "." 는 "0." 부터 · ± 는 맨 앞 "-" · 12자 상한 · Enter 확정 · Esc 취소 · 판 밖 누르기는 확정 · "", "-", "." 는 확정하지 않음).
// 색·크기는 패드 토큰(app.css 의 .numpad)만 쓴다. 고전 스크립트: window.padNumpad / node 시험에서는 require().
(function (root) {
  const MAX_LEN = 12;
  const KEYS = [["7", "8", "9", "back"], ["4", "5", "6", "sign"], ["1", "2", "3", "cancel"], ["0", ".", "ok"]];
  const LABEL = { back: "⌫", sign: "±", cancel: "취소", ok: "확인" };
  const ARIA = { back: "지우기", sign: "부호 바꾸기", cancel: "취소", ok: "확인" };

  // 자판 한 번 누름의 버퍼 변화(순수 함수). fresh = 아직 아무것도 안 눌러 처음 숫자가 기존 값을 대체하는 상태.
  function press(buf, key, fresh) {
    if (key === "back") return buf.slice(0, -1);
    if (key === "sign") return buf.startsWith("-") ? buf.slice(1) : `-${buf}`;
    if (key === ".") {
      if (fresh) return "0.";
      return buf.includes(".") ? buf : `${buf === "" || buf === "-" ? `${buf}0` : buf}.`;
    }
    if (fresh || buf === "0") return key;
    if (buf === "-0") return `-${key}`;
    return buf.length < MAX_LEN ? buf + key : buf;
  }

  // 확정할 수 있는 글인가(비었거나 부호·점뿐이면 확정하지 않는다).
  const committable = (buf) => buf !== "" && buf !== "-" && buf !== ".";

  let pad = null; // 한 장만 만들어 돌려 쓴다

  // open(document, {label, unit, text, onCommit(text), onClose, alive(), field}) — 이미 열려 있으면 먼저 확정하고 닫는다.
  // alive() 는 연 순간의 대상(문서·영역·핀)이 아직 화면에 있는지 — 아니면 보내지 않고 닫는다. field 는 대상 입력칸(글쇠를 받을 수 있는 밖의 유일한 곳).
  function open(document, { label, unit, text, onCommit, onClose, alive, field }) {
    if (pad) pad.finish(true);
    const sheet = document.createElement("div");
    sheet.className = "numpad";
    sheet.setAttribute("role", "dialog");
    sheet.setAttribute("data-motion", "rise"); // 아래에서 들어옴·나감(R0721, motion.js)
    sheet.setAttribute("aria-label", "숫자 입력");
    const disp = document.createElement("div");
    disp.className = "numpad-disp";
    const dl = document.createElement("span");
    dl.className = "numpad-label";
    dl.textContent = unit ? `${label} (${unit})` : label;
    const dv = document.createElement("span");
    dv.className = "numpad-value";
    dv.setAttribute("aria-live", "polite"); // 값이 바뀌면 읽힌다
    disp.append(dl, dv);
    const grid = document.createElement("div");
    grid.className = "numpad-keys";
    sheet.append(disp, grid);
    const state = { buf: String(text ?? ""), fresh: true };
    const paint = () => { dv.textContent = state.buf === "" ? "0" : state.buf; };
    const self = { sheet, alive };
    const finish = (commit) => {
      if (pad !== self) return;
      pad = null;
      document.removeEventListener("keydown", onKey, true);
      document.removeEventListener("pointerdown", onDown, true);
      if (globalThis.padMotion) { sheet.inert = true; globalThis.padMotion.remove(sheet); } else sheet.remove();
      if (commit && committable(state.buf) && (!alive || alive())) onCommit(state.buf);
      if (onClose) onClose();
    };
    self.finish = finish;
    const apply = (k) => {
      if (alive && !alive()) finish(false);
      else if (k === "ok") finish(true);
      else if (k === "cancel") finish(false);
      else { state.buf = press(state.buf, k, state.fresh); state.fresh = false; paint(); }
    };
    // 실제 키보드: 글자는 그대로 쌓고(확정 때 읽는 쪽이 거절), Enter 확정·Esc 취소·Backspace 지우기.
    const onKey = (e) => {
      const t = e.target;
      if (alive && !alive()) return finish(false);
      if (t && t !== document.body && t !== document.documentElement && t !== field && !sheet.contains?.(t)) return finish(true); // 포커스가 밖으로 나갔다: 판 밖 누름과 같게
      if (isImeKeyEvent(e)) return; // 조합 중 키는 글쓰기 도구의 몫
      if (e.key === "Enter" && t && t.tagName === "BUTTON") return; // 단추에 포커스가 있으면 그 단추의 동작(클릭)
      if (e.key === "Escape") finish(false);
      else if (e.key === "Enter") finish(true);
      else if (e.key === "Backspace") apply("back");
      else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey && !e.altKey) { state.buf = state.fresh ? e.key : state.buf + e.key; state.fresh = false; paint(); }
      else return;
      e.preventDefault();
      e.stopPropagation();
    };
    const onDown = (e) => { if (alive && !alive()) finish(false); else if (!(e.composedPath?.() ?? []).includes(sheet)) finish(true); }; // 판 밖을 누르면 입력을 지키고 닫는다
    for (const row of KEYS) for (const k of row) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = `numpad-key${k === "ok" ? " ok" : LABEL[k] ? " fn" : ""}`;
      b.dataset.key = k;
      b.textContent = LABEL[k] || k;
      b.setAttribute("aria-label", ARIA[k] || k);
      b.addEventListener("pointerdown", (e) => e.preventDefault()); // 칸의 포커스를 빼앗지 않는다
      b.addEventListener("click", () => apply(k));
      grid.append(b);
    }
    paint();
    document.body.append(sheet);
    document.addEventListener("keydown", onKey, true);
    document.addEventListener("pointerdown", onDown, true);
    pad = self;
    return self;
  }

  const api = { press, committable, open, isOpen: () => !!pad, check: () => { if (pad && pad.alive && !pad.alive()) pad.finish(false); } };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padNumpad = api;
})(typeof window !== "undefined" ? window : globalThis);
