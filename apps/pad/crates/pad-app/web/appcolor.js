// 앱 대표색(R0660, 사용자 2026-11-23 "사용자가 앱 내외로 이 대표컬러들을 바꿀 수 있게 해줘(배경아이콘도 같이!)")·테마(R0662).
// 색·테마 값은 Rust 가 색 파일(런처·다른 창과 같이 읽는 한 벌)에서 읽어 일곱 색·큰 도형 svg 글·테마·밝게 글자색(ink)·견본으로 준다 — 식·견본 목록·거절 문구는 여기에 없다(약속 v2, 설계도 '앱 대표색').
// Tauri 명령이 없거나(브라우저 시험) 값을 못 받으면 아무것도 덮지 않아 deep.css 의 기본 모양(어둡게·기본색)이 그대로다.
// 덮는 것: --acc-hi·--acc-mid·--acc-lo(fill·fill-b·primary·primary-bg 가 따라온다)와 --ghost-img(큰 도형), 밝게에서 기본색이 아닐 때 --acc-ink(판 위 글자·선). --primary-ink(링크 색)·문서 속 색·내보내기는 건드리지 않는다.
(() => {
  const root = document.documentElement;
  const VARS = ["--acc-hi", "--acc-mid", "--acc-lo", "--ghost-img", "--acc-ink"];
  const THEMES = [["dark", "어둡게"], ["light", "밝게"]];
  // 테마(R0662): 문서 뿌리 data-theme 을 붙이고 떼는 곳은 여기 한 곳이다. "light" = 밝게(theme-light.css 가 값을 덮는다), 그 밖은 어둡게(속성 없음).
  // 3D 장면(scene/md-scene.js)·3D 그래프(plot3d/view.js)는 이 속성 변화를 지켜보다 색을 다시 읽는다. 시작·초점 때 테마가 오는 길(apply)과 설정 줄도 이 함수만 부른다.
  function theme(name) {
    if (name === "light") root.setAttribute("data-theme", "light");
    else root.removeAttribute("data-theme");
  }
  const tauri = () => window.__TAURI__;
  const call = (cmd, args) => tauri()?.core?.invoke?.(cmd, args);
  let view = null;
  const listeners = new Set();

  // 값(일곱 색·default·svg·theme·ink)을 CSS 변수로 덮는다. 기본색이거나 값이 이상하면 덮은 것을 걷어 deep.css·theme-light.css 값으로 돌아간다.
  // 색과 테마는 한 번에 온다(Rust 가 색 파일을 한 번 읽은 답) — 테마는 theme() 로만 붙이고 뗀다.
  function apply(v) {
    if (!v || typeof v !== "object" || typeof v.b !== "string") return;
    view = v;
    if (typeof v.theme === "string") theme(v.theme);
    if (v.default || !v.acc_hi || !v.acc_lo || !v.svg) VARS.forEach((p) => root.style.removeProperty(p));
    else {
      root.style.setProperty("--acc-hi", v.acc_hi);
      root.style.setProperty("--acc-mid", v.b);
      root.style.setProperty("--acc-lo", v.acc_lo);
      root.style.setProperty("--ghost-img", `url("data:image/svg+xml,${encodeURIComponent(v.svg)}")`);
    }
    // 밝게에서 대표색이 기본이 아니면 판 위 글자·선 색을 Rust 가 준 값(ink_on_light)으로 덮는다. 어둡게는 --acc-ink 가 --primary-ink 라 덮지 않는다.
    if (v.theme === "light" && !v.default && typeof v.ink === "string") root.style.setProperty("--acc-ink", v.ink);
    else root.style.removeProperty("--acc-ink");
    listeners.forEach((fn) => fn(v));
  }

  async function load() {
    try { apply(await call("app_colors")); } catch { /* 명령이 없으면 기본 모양 */ }
    try { tauri()?.event?.listen?.("app-colors-changed", (e) => apply(e.payload))?.catch?.(() => {}); } catch { /* 이벤트가 없어도 다음 실행에는 반영 */ }
  }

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

  // '배경 설정' 대화상자의 테마 한 줄(어둡게·밝게)과 그 아래 대표색 한 줄(견본 여덟 + 자유 색 + 기본값). 고르면 바로 저장하고 화면에 반영한다(저장·취소 단추와 별개).
  // 오류 글은 두 줄이 한 자리(msg)를 쓴다. 색을 못 받은 환경(Tauri 없음)이면 null.
  function row() {
    if (!view) return null;
    const msg = h("p", { class: "bg-note ac-msg", role: "status", "aria-live": "polite" });
    const themeButtons = THEMES.map(([value, label]) => {
      // 고른 칩 모양은 영역 도식 칩(.mg-chip)의 눌림 모양을 그대로 쓴다(두 테마 값이 이미 있다)
      const b = h("button", { type: "button", class: "mg-chip ac-theme-opt", text: label, "data-theme-value": value });
      b.addEventListener("click", () => run(() => call("app_theme_set", { theme: value })));
      return b;
    });
    const buttons = (Array.isArray(view.swatches) ? view.swatches : []).map(({ name, hex }) => {
      const b = h("button", { type: "button", class: "ac-sw", title: name, "aria-label": name + " " + hex, "data-hex": hex });
      b.style.setProperty("background", hex);
      b.addEventListener("click", () => run(() => call("app_color_set", { hex })));
      return b;
    });
    const picker = h("input", { type: "color", class: "ac-pick", "aria-label": "대표색 직접 고르기", value: view.b });
    picker.addEventListener("change", () => run(() => call("app_color_set", { hex: picker.value })));
    const reset = h("button", { type: "button", class: "btn ac-reset", text: "기본값" });
    reset.addEventListener("click", () => run(() => call("app_color_set", { hex: null })));
    const mark = (v) => {
      themeButtons.forEach((b) => b.setAttribute("aria-pressed", String(b.getAttribute("data-theme-value") === (v.theme === "light" ? "light" : "dark"))));
      buttons.forEach((b) => b.setAttribute("aria-pressed", String(!v.default && b.getAttribute("data-hex") === v.b)));
      picker.value = v.b;
      reset.disabled = !!v.default;
    };
    async function run(send) {
      msg.textContent = "";
      try {
        const v = await send();
        if (v && typeof v === "object") apply(v);
      } catch (e) {
        msg.textContent = String(e?.message ?? e);
        mark(view);
      }
    }
    mark(view);
    const el = h("div", { class: "app-color" },
      h("div", { class: "bg-knob ac-line ac-theme" }, h("span", { class: "bg-name", text: "테마" }), h("div", { class: "ac-swatches", role: "group", "aria-label": "테마" }, ...themeButtons)),
      h("div", { class: "bg-knob ac-line" }, h("span", { class: "bg-name", text: "대표색" }), h("div", { class: "ac-swatches", role: "group", "aria-label": "대표색 견본" }, ...buttons, picker), reset),
      msg,
      h("p", { class: "bg-note", text: (window.padHost?.embedded ? "테마와 대표색은 고르면 바로 저장돼요. 노트·허브도 같이 바뀌어요." : "테마와 대표색은 고르면 바로 저장돼요. 작업 표시줄·트레이 아이콘과 ErgoLauncher 도 같이 바뀌어요.") + " 계산서 속 색과 PDF·그림 내보내기는 그대로예요." }));
    // 대화상자가 닫혀 떨어져 나간 줄은 더 이상 따라가지 않는다(isConnected 가 없는 환경에서는 계속 따라간다).
    const sync = (v) => { if (el.isConnected === false) listeners.delete(sync); else mark(v); };
    listeners.add(sync);
    return el;
  }

  // 색·테마가 반영될 때마다 부르는 듣개를 단다(떼는 함수를 돌려준다). 3D 장면(scene/md-scene.js)이 읽어 둔 색 캐시를 이 한 곳의 반영과 같이 비우는 길이다 —
  // 대표색은 문서 뿌리에 직접 붙는 변수라 data-theme 속성을 지켜보는 것만으로는 바뀐 줄 모른다(R0660). 듣개는 새 값(v)을 받는다.
  const listen = (fn) => { listeners.add(fn); return () => listeners.delete(fn); };

  // 설정 탭 한 틀(shellsettings.js)이 쓰는 두 문: 받은 색 값과, 대표색 하나 고르기(null = 기본). 오류는 던진다(설정 탭이 알린다).
  const state = () => view;
  const setAccent = async (hex) => { const v = await call("app_color_set", { hex }); if (v && typeof v === "object") apply(v); };
  window.padAppColor = { apply, row, theme, listen, state, setAccent, loaded: load() };
})();
