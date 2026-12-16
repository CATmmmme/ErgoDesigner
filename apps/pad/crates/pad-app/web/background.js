// 설정 '배경 설정' = 카드 바탕 한 줄(사용자 2026-11-22 R0645 "셋 다 기본 없애줘. 딥만 남기고 배경 번짐도 빼줘" — 카드 바탕 조절만 남김).
// 배경 번짐(캔버스·고리·띠·디더링)·칸 불투명·테마 고르기·떠 있는 창 번짐 덮개는 없어졌다(R0631·R0633 이력은 docs/설계도.md).
// 저장은 단순한 한 값 [AI 제안]: 기기 설정 odyssey.pad.card 에 0~60 의 정수 글자 하나. 옛 odyssey.pad.bg(번짐 저장값)는 읽지도 지우지도 않는다.
// 카드 바탕 기본(15%)은 deep.css 의 --card-op 와 같다(시험이 대조). 미리 보기는 저장 전 값이고 취소·Esc 는 열기 전 값으로 되돌린다.
(() => {
  const KEY = "odyssey.pad.card", PROP = "--card-op";
  const CARD = Object.freeze({ name: "카드 바탕", unit: "%", min: 0, max: 60, step: 1, def: 15 });
  const COPYRIGHT = "© 2026 Moon. 무상 사용 허락, 보증 없음."; // R0670(사용자 2026-11-24): LICENSE 저작권자 줄·tauri.conf.json bundle.copyright 와 같이 고친다
  const root = document.documentElement;
  const clamp = (v) => Math.min(CARD.max, Math.max(CARD.min, Math.round(v)));
  // 저장된 값(정수 글자 하나) → 값, 아니면 null(기본). 저장 접근이 막혀도 앱은 그대로 뜬다.
  function loadCard() {
    try {
      const raw = localStorage.getItem(KEY);
      return raw !== null && /^\d{1,3}$/.test(raw) ? clamp(Number(raw)) : null;
    } catch { return null; }
  }
  function saveCard(v) { try { localStorage.setItem(KEY, String(v)); } catch { /* 저장 못 해도 이번 화면에는 반영 */ } }
  let cfg = loadCard();
  function applyCard(v = cfg) { if (v === null) root.style.removeProperty(PROP); else root.style.setProperty(PROP, v + CARD.unit); }
  const h = (tag, attrs = {}, ...children) => {
    const el = document.createElement(tag);
    for (const [key, value] of Object.entries(attrs)) {
      if (key === "class") el.className = value;
      else if (key === "text") el.textContent = value;
      else el.setAttribute(key, value);
    }
    el.append(...children);
    return el;
  };
  // 미닫이 채운 부분의 끝(0~1)을 CSS 로 넘긴다 — deep.css 가 트랙 안에 입체 채움을 그린다
  const railFill = (el) => el.style?.setProperty("--pf", String((Number(el.value) - CARD.min) / (CARD.max - CARD.min)));
  // rows: 카드 바탕 줄 아래에 더 붙일 줄(앱 대표색 줄 등, null 은 건너뜀). 저작권 표시 글(R0670)은 그 모두의 맨 아래 한 줄이다.
  function bgSettings(...rows) {
    const saved = cfg;
    let draft = cfg;
    const input = h("input", { type: "range", class: "bg-range set-bg-card", min: CARD.min, max: CARD.max, step: CARD.step, "aria-label": CARD.name });
    const number = h("input", { type: "number", class: "bg-num set-bg-num-card", min: CARD.min, max: CARD.max, step: CARD.step, inputmode: "numeric", "aria-label": CARD.name + " 숫자" });
    const shown = () => draft ?? CARD.def;
    const set = (v) => { draft = clamp(v); input.value = String(draft); railFill(input); applyCard(draft); };
    input.value = number.value = String(shown());
    railFill(input);
    input.addEventListener("input", () => { set(Number(input.value)); number.value = String(draft); });
    // 숫자 칸: 치는 동안에는 칸 글을 건드리지 않고 값만 따라가고, 칸을 떠나거나 Enter 면 범위 안으로 잘라 맞춘 글로 바꾼다. 화살표 키는 step 1.
    number.addEventListener("input", () => { const n = number.valueAsNumber; if (Number.isFinite(n)) set(n); });
    number.addEventListener("change", () => { const n = number.valueAsNumber; if (Number.isFinite(n)) set(n); number.value = String(shown()); });
    const el = h("div", { class: "bg-settings" }, h("div", { class: "bg-knob" }, h("span", { class: "bg-name", text: CARD.name }), input, number, h("span", { class: "bg-unit", text: CARD.unit })), h("p", { class: "bg-note", text: "카드 바탕을 고치면 바로 보여요. PDF·인쇄에는 들어가지 않아요." }),
      ...rows.filter(Boolean), h("p", { class: "bg-note bg-copyright", text: COPYRIGHT }));
    return {
      el,
      save() { cfg = draft; if (draft !== null) saveCard(draft); applyCard(); },
      revert() { cfg = saved; applyCard(); },
    };
  }
  // 설정 탭(ErgoDesigner 껍데기 설정 한 틀, shellsettings.js)이 바로 저장으로 바꾸는 길 — 대화상자의 [저장]·[취소] 없이 한 값을 고르는 순간 반영·기억한다. cardNow 는 화면에 적용 중인 값(없으면 기본 15)이다.
  const setCard = (v) => { cfg = clamp(v); saveCard(cfg); applyCard(); };
  window.padBackground = { CARD, loadCard, applyCard, bgSettings, setCard, cardNow: () => cfg ?? CARD.def };
  applyCard();
})();
