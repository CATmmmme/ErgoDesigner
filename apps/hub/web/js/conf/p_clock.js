// [시계] 쪽(원본 ClockPage) — 시계 색(앱 테마 따르기 또는 여섯 색)과 모양·표시. 바꾸는 즉시 저장한다(`clock.theme`·`clock.style`). 시계를 그리는 쪽은 플로팅(W8).
// 파이썬 판의 '테마 프리셋에서 가져오기'(어둡게·밝게·CAD 느낌·사용자 프리셋)는 옮기지 않는다 — 이 판은 테마가 딥 하나뿐이라 가져올 프리셋이 없다(R0645, docs/stage3/link.md).
// '바탕화면 시계 위젯 크기'는 W8 규칙(`clock.desktop.scale`, 0.5~3.0·10% 단위)으로 옮겼다.
import { h } from "../dom.js";
import { invoke } from "../api.js";
import { btn, check, heading, hint, line, select, status } from "./kit.js";

const hexOf = (v) => (typeof v === "string" && /^#[0-9a-f]{6}$/i.test(v) ? v.toLowerCase() : null);

/** 따르기를 끌 때 빈 색을 채울 화면 색 — 지금 화면 변수에서 읽는다(원본 `clock_colors(follow=True)`) */
const FROM_TOKEN = { bg: "--card", fg: "--text", date: "--text-muted", accent: "--primary", border: "--border-strong", hand: "--text" };
const tokenHex = (k) => hexOf((getComputedStyle(document.documentElement).getPropertyValue(FROM_TOKEN[k]) || "").trim()) || "#808080";

export async function buildClock() {
  const st = await invoke("conf_clock_state");
  let theme = st.theme, style = st.style;
  const msg = status();
  const colorIn = {};
  const follow = check("앱 테마 따르기(기본)", theme.follow, (on) => setTheme(on ? { follow: true } : { follow: false, ...fill() }));
  const fill = () => Object.fromEntries(st.colors.filter((c) => !theme[c.key]).map((c) => [c.key, tokenHex(c.key)]));
  async function setTheme(values, note = "저장했습니다") {
    try { theme = await invoke("conf_clock_theme_set", { values }); show(); msg.say(`${note}`, "ok"); } catch (e) { msg.say(`저장하지 못했습니다 — ${e}`, "error"); }
  }
  function show() {
    follow.input.checked = theme.follow;
    for (const c of st.colors) colorIn[c.key].value = theme[c.key] || tokenHex(c.key);
  }
  const rows = st.colors.map((c) => {
    const input = h("input", { type: "color", class: "set-color", "aria-label": c.label });
    input.addEventListener("change", () => setTheme({ [c.key]: input.value }));
    colorIn[c.key] = input;
    return h("div", { class: "set-line" }, h("span", { class: "set-lbl", text: c.label }), input);
  });
  const reset = btn("기본으로", () => setTheme({ follow: true, ...Object.fromEntries(st.colors.map((c) => [c.key, ""])) }, "앱 테마 따르기로 되돌렸습니다"), { cls: "sm" });
  // 모양·표시
  const keep = async (values) => {
    try { style = await invoke("conf_clock_style_set", { values }); msg.say("시계 모양을 저장했습니다 — 시계에 바로 적용", "ok"); } catch (e) { msg.say(`저장하지 못했습니다 — ${e}`, "error"); }
  };
  const shows = st.spec.show.map((s) => check(s.label, style[s.key], (v) => keep({ [s.key]: v })));
  const bold = check("굵게", style.bold, (v) => keep({ bold: v }));
  const num = (key, min, max, step, label) => {
    const input = h("input", { type: "range", class: "set-range", min: String(min), max: String(max), step: String(step), "aria-label": label });
    input.value = String(style[key]);
    const out = h("span", { class: "set-what", text: String(style[key]) });
    input.addEventListener("input", () => { out.textContent = input.value; });
    input.addEventListener("change", () => keep({ [key]: Number(input.value) }));
    return h("div", { class: "set-line" }, h("span", { class: "set-lbl", text: label }), input, out);
  };
  /** 바탕화면 시계 위젯 크기(원본 `set_desk_scale`) — 슬라이더 한 칸 = 저장 단위(10%). 시계는 1초 안에 따라온다 */
  const deskScale = () => {
    const d = st.desk;
    const input = h("input", { type: "range", class: "set-range", min: String(d.min), max: String(d.max), step: String(d.step), "aria-label": "바탕화면 시계 위젯 크기" });
    input.value = String(d.scale);
    const out = h("span", { class: "set-what", text: `${Math.round(d.scale * 100)}%` });
    input.addEventListener("input", () => { out.textContent = `${Math.round(Number(input.value) * 100)}%`; });
    input.addEventListener("change", async () => {
      try {
        const v = await invoke("conf_clock_desk_scale_set", { scale: Number(input.value) });
        input.value = String(v); out.textContent = `${Math.round(v * 100)}%`;
        msg.say("바탕화면 시계 크기를 저장했습니다 — 시계에 바로 적용", "ok");
      } catch (e) { msg.say(`저장하지 못했습니다 — ${e}`, "error"); }
    });
    return h("div", { class: "set-line" }, h("span", { class: "set-lbl", text: "바탕화면 시계 위젯 크기" }), input, out);
  };
  const el = h("div", { class: "col" },
    hint("시계 색(DrawBOM 과 같은 설정에 남깁니다). 허브의 시계는 앱 테마 색을 씁니다. 아래 '바탕 진하기'도 읽어 보존만 하고 허브 화면에는 쓰지 않습니다."),
    follow.el, ...rows,
    line("", reset),
    heading("모양·표시"),
    hint("모든 시계에 같이 적용됩니다."),
    h("div", { class: "set-lines" }, ...shows.map((s) => s.el)),
    line("디지털 글꼴", select(st.spec.fonts, style.font, (v) => keep({ font: v }), "디지털 글꼴"), bold.el),
    line("아날로그", select(st.spec.ticks, style.ticks, (v) => keep({ ticks: v }), "눈금"), select(st.spec.hands, style.hands, (v) => keep({ hands: v }), "바늘")),
    num("rounding", 0, st.spec.round_max, 1, "테두리 둥글기"),
    num("bg_alpha", st.spec.alpha_min, 1, 0.05, "바탕 진하기"),
    deskScale(),
    msg.el);
  show();
  return { el };
}
