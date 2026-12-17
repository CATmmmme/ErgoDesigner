// 앱 대표색·테마(R0660·R0662) 시험용 가짜 명령 — 앱(Rust) `app_colors`·`app_color_set`·`app_theme_set` 을 흉내 낸다. 진짜 식·파일은 Rust 시험(`crates/hub-plugin/src/accent.rs`)이 본다.
// 여기는 화면이 받은 값을 CSS 변수·배경 아이콘에 얹는지만 보므로 값은 약속 시험 벡터(docs/앱-색.md: mid #ff5c8a)를 그대로 돌려준다. 어두운 색은 앱처럼 글로 거절한다.
// 호출은 `window.__acc`(색)·`window.__accTheme`(테마)에 쌓인다. `?theme=light` = 이미 밝게로 저장돼 있는 채로 시작. 어두운 색 거절 문구는 앱이 준다(`TOO_DARK_MSG`) — 여기는 같은 글을 흉내 낸다.
(() => {
  const M = window.__mock;
  if (!M || location.search.includes("nocmd")) return; // ?nocmd = 앱 밖(브라우저만) — 명령 없음
  const SVG = (hi, mid, lo) => `<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 96 96' opacity='.24'><defs><linearGradient id='g'><stop offset='0' stop-color='${hi}'/><stop offset='.5' stop-color='${mid}'/><stop offset='1' stop-color='${lo}'/></linearGradient></defs><circle cx='48' cy='46' r='27' fill='none' stroke='url(#g)' stroke-width='14'/><g fill='${mid}'/></svg>`;
  const SWATCHES = [["#2f86ff", "파랑"], ["#ff8f2e", "주황"], ["#1fbfa6", "청록"], ["#9b5cff", "보라"], ["#a7b0bd", "회색"], ["#ff5c8a", "분홍"], ["#f2c230", "노랑"], ["#5ad15a", "초록"]].map(([hex, name]) => ({ hex, name }));
  const DEFAULT = { theme: "dark", ink: "#4e2e80", swatches: SWATCHES, is_default: true, a: "#d7b5ff", b: "#9b5cff", c: "#5a2fd8", hi: "#eedfff", dk: "#2f1488", acc_hi: "#c296ff", acc_lo: "#713fe6", icon_svg: SVG("#c296ff", "#9b5cff", "#713fe6") };
  const PINK = { theme: "dark", ink: "#802e45", swatches: SWATCHES, is_default: false, a: "#ffaec5", b: "#ff5c8a", c: "#b84263", hi: "#ffd1de", dk: "#73293e", acc_hi: "#ff91b0", acc_lo: "#d14b71", icon_svg: SVG("#ff91b0", "#ff5c8a", "#d14b71") };
  let color = location.search.includes("pink") ? PINK : DEFAULT; // ?pink = 이미 분홍으로 저장돼 있는 채로 시작
  let theme = location.search.includes("theme=light") ? "light" : "dark";
  let look = (window.__looks || {})[new URLSearchParams(location.search).get("look")] || null; // ?look=cad = 설정 ui.look 이 켜진 채로 시작(값은 tests/fixtures/drawbom_look.json)
  const moved = look; // DrawBOM 에서 넘어온 PC 의 색 — 있으면 앱이 `drawbom: true` 로 알린다
  const cur = () => {
    if (!look) return { ...color, theme, drawbom: !!moved };
    const v = look.vars, [hi, b, lo] = [v["--acc-hi"], v["--acc-mid"], v["--acc-lo"]];
    return { ...color, theme: look.theme, is_default: false, b, acc_hi: hi, acc_lo: lo, icon_svg: SVG(hi, b, lo).replace(".24", look.theme === "light" ? ".18" : ".24"), vars: v, drawbom: true };
  };
  window.__acc = [];
  window.__accTheme = [];
  window.__accPink = PINK;
  window.__accOutside = (t) => { theme = t; window.__emit("appcolor:changed", cur()); }; // 밖(런처)이 테마를 바꾸고 앱이 알림을 보낸 것
  window.__accTheme.reads = 0;
  M.handlers.app_colors = () => { window.__accTheme.reads++; return cur(); };
  if (location.search.includes("race")) { // ?race = 읽는 도중 밖에서 밝게로 바꿈 — 답은 바뀌기 전 값(어둡게)이 늦게 온다(H1: listen 을 invoke 뒤에 걸면 그 알림을 놓친다)
    M.handlers.app_colors = async () => {
      window.__accTheme.reads++;
      const old = cur();
      setTimeout(() => { theme = "light"; window.__emit("appcolor:changed", cur()); }, 10);
      await new Promise((r) => setTimeout(r, 80));
      return old;
    };
  }
  M.handlers.app_theme_set = ({ theme: t }) => {
    window.__accTheme.push(t);
    if (t === "drawbom" && moved) { look = moved; return cur(); }
    if (t !== "dark" && t !== "light") throw `모르는 테마입니다(${t}) — dark 또는 light`;
    if (location.search.includes("themefail")) throw "색 파일을 쓰지 못했습니다 — 모의 실패";
    theme = t;
    look = null; // 허브에서 고르면 앱이 ui.look 을 지운다
    return cur();
  };
  M.handlers.app_color_set = ({ hex }) => {
    window.__acc.push(hex);
    if (hex === null) color = DEFAULT;
    else if (hex === "#101010") throw "더 밝은 색을 골라 주세요";
    else if (hex === "#ff5c8a") color = PINK;
    else throw "이 모의는 #ff5c8a 와 #101010 만 안다";
    look = null;
    return cur();
  };
})();
