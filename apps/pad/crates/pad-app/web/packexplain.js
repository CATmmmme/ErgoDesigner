// 선정기 팩 결과 설명 보이기·숨기기(R0749, 사용자 2026-12-10 "팩에 ai 판단이나 기타 설명등은 보이기 안보이기 옵션을 만들어줘").
// 숨기는 것 넷: [AI 제안] 표지·해석 글 / 가정 줄 / 출처·근거 글 / 계산 사유·풀이 글 — 경계는 selectorview.js 머리 주석과 docs/설계도.md 'R0749'. 숨김은 그리는 단계뿐이다(문서·계산 값·팩 자료는 그대로).
// 저장은 기기 설정 한 칸 `odyssey.pad.explain`: "0" 이면 숨김, 그 밖(없음 포함)은 보임 — 스위치를 안 건드린 사용자는 예전과 똑같다. ErgoDesigner 에서는 이 칸이 볼트 `.ergo/settings/pad.json` 으로 간다(R0743 PAD_KEYS).
// 스위치는 설정 창('배경 설정')의 한 줄과 셀렉터 영역 머리줄의 눈 단추 둘이고(ErgoDesigner 설정 탭의 패드 줄은 R0746 (나)가 같은 칸 `odyssey.pad.explain` 으로 더한다), 둘 다 이 한 설정을 바꾼다(영역·문서별로 따로 두지 않는다 — 인쇄·내보내기가 문서마다 달라지면 같은 문서가 어떨 땐 증빙이고 어떨 땐 아니라 혼란스럽다).
(() => {
  const KEY = "odyssey.pad.explain", OFF = "0";
  const read = () => { try { return localStorage.getItem(KEY) !== OFF; } catch { return true; } };
  let shown = read();
  const listeners = new Set();
  const view = window.padSelView;
  if (view && view.setExplain) view.setExplain(shown);
  // 칸 쓰기: 보임(기본)은 칸을 지운다 — 기본으로 돌아간 PC 가 볼트에도 기본으로 남는다.
  const write = (on) => { try { if (on) localStorage.removeItem(KEY); else localStorage.setItem(KEY, OFF); } catch { /* 저장 못 해도 이번 화면에는 반영 */ } };
  function set(on) {
    on = on !== false;
    if (on === shown) return;
    shown = on;
    write(on);
    if (view && view.setExplain) view.setExplain(on);
    for (const fn of [...listeners]) fn(on);
  }
  const listen = (fn) => { listeners.add(fn); return () => listeners.delete(fn); };
  const h = (tag, attrs = {}, ...kids) => {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs)) { if (k === "class") e.className = v; else if (k === "text") e.textContent = v; else e.setAttribute(k, v); }
    e.append(...kids);
    return e;
  };
  // 설정 창 한 줄: 누르면 바로 저장된다(앱 대표색 줄과 같다 — 저장·취소와 별개).
  const NAME = "선정기 팩 결과", TEXT = "AI 제안·가정·출처·계산 사유 설명 보이기";
  function row() {
    // 화면 글과 낭독 이름이 같다(label-in-name): 이름 + 설명 글.
    const box = h("input", { type: "checkbox", class: "pe-check", "aria-label": `${NAME} ${TEXT}` });
    box.checked = shown;
    box.addEventListener("change", () => set(box.checked));
    const sync = (on) => { if (box.isConnected === false) listeners.delete(sync); else box.checked = on; };
    listeners.add(sync);
    return h("div", { class: "pack-explain" },
      h("label", { class: "bg-knob pe-line" }, h("span", { class: "bg-name", text: NAME }), box, h("span", { class: "pe-text", text: TEXT })),
      h("p", { class: "bg-note", text: "끄면 선정기 결과·인쇄·내보내기에서 이 설명 글만 빠져요. 계산 값·단위·판정·주의는 그대로고 문서 내용도 바뀌지 않아요. 영역 머리줄의 눈 단추로도 같게 켜고 꺼요. 처음에는 켜져 있어요." }));
  }
  window.padExplain = { KEY, on: () => shown, set, listen, row };
})();
