// [창·알림] 쪽의 '대표색' 한 줄(R0660) — 견본 8개 + 자유 색 + [기본값]. 고르면 바로 저장하고(앱의 `app_color_set` → 색 파일 `hub` 줄) 이 창에 얹는다.
// 어두운 색은 앱이 거절한다(거절 문구도 앱이 준다 — 포인트 위 글자가 안 보인다). 색 식·견본 목록은 여기 없다(견본은 앱이 `swatches` 로 준다). 앱(Rust)이 없으면 줄을 만들지 않는다(null).
// 바로 위 '테마' 줄(R0662): 어둡게·밝게 — 누르면 앱의 `app_theme_set` 로 색 파일의 자기 줄 `hub.theme`(R0697, 어둡게도 명시)을 고치고 허브의 모든 창이 따라간다(다른 앱 테마는 안 바뀐다). 같은 색 파일·같은 알림 길이다.
// DrawBOM 에서 넘어온 PC(앱이 `drawbom` 으로 알림)에는 [DrawBOM 색] 이 하나 더 있다 — 허브에서 다른 색을 골랐다가 돌아오는 길.
import { h } from "../dom.js";
import { embedded } from "../host.js";
import { CHANGED, accentNow, readAccent, setAccent, setTheme, themeNow } from "../accent.js";
import { btn, heading, hint } from "./kit.js";

/** 테마 고름 — 눌림 모양으로 지금 값을 보인다 */
const THEMES = [["dark", "어둡게", "어둡게 바꿨습니다"], ["light", "밝게", "밝게 바꿨습니다"], ["drawbom", "DrawBOM 색", "DrawBOM 색으로 바꿨습니다"]];

/** 줄 요소 목록 `rows` 와 쪽을 없앨 때 부르는 `destroy`(바뀜 알림 리스너를 뗀다)를 돌려준다(앱 밖이면 null). `msg` 는 쪽의 상태 글(`status()`) */
export async function buildAccentRows(msg) {
  const p = await readAccent();
  if (!p) return null;
  const cur = () => (accentNow() || p).b;
  const swatches = p.swatches.map((s) => [s.hex, s.name]); // 견본 8색 — 앱(약속 파일)이 준다
  const themes = THEMES.filter(([key]) => key !== "drawbom" || p.drawbom);
  const themeBtns = themes.map(([key, label, done]) => btn(label, () => chooseTheme(key, done), { cls: "set-theme" }));
  const dots = swatches.map(([hex, name]) => h("button", { type: "button", class: "set-sw", title: `${name} ${hex}`, "aria-label": `대표색 ${name} ${hex}`, style: { background: hex }, onclick: () => pick(hex) }));
  const free = h("input", { type: "color", class: "set-color", "aria-label": "대표색 직접 고르기" });
  free.addEventListener("change", () => pick(free.value));
  const reset = btn("기본값", () => pick(null));
  const sync = () => {
    const now = cur();
    const own = !accentNow()?.vars; // DrawBOM 색으로 보이는 동안은 허브의 테마·견본 가운데 고른 것이 없다
    const theme = own ? themeNow() : "drawbom";
    swatches.forEach(([hex], i) => dots[i].setAttribute("aria-pressed", String(own && hex === now)));
    free.value = now;
    themes.forEach(([key], i) => {
      themeBtns[i].setAttribute("aria-pressed", String(key === theme));
      themeBtns[i].classList.toggle("pri", key === theme);
    });
  };
  async function chooseTheme(key, done) {
    try {
      await setTheme(key);
      msg.say(done, "ok");
    } catch (e) {
      msg.say(`테마를 바꾸지 못했습니다 — ${e}`, "error");
    }
    sync();
  }
  async function pick(hex) {
    try {
      await setAccent(hex);
      msg.say(hex ? "대표색을 바꿨습니다" : "대표색을 기본값으로 돌렸습니다", "ok");
    } catch (e) {
      msg.say(`대표색을 바꾸지 못했습니다 — ${e}`, "error");
    }
    sync(); // 거절됐으면 고르개를 지금 색으로 되돌린다
  }
  sync();
  // 설정을 연 채 밖(런처·다른 창)에서 색이 바뀌어도 견본 눌림·고르개 값이 따라간다. 다른 쪽으로 가 DOM 에서 떼어져 있는 동안에도 알림마다 맞춰 두므로 다시 붙으면 지금 값이다 — 리스너는 쪽을 없앨 때(`destroy`, conf/win.js)만 뗀다
  window.addEventListener(CHANGED, sync);
  return { destroy: () => window.removeEventListener(CHANGED, sync), rows: [
    heading("테마"),
    hint(embedded ? "허브의 모든 화면이 어둡게 또는 밝게로 바뀝니다. 노트·패드와 같은 색 파일을 씁니다." : "ErgoHub 의 모든 창이 어둡게 또는 밝게로 바뀝니다. 이 PC 의 다른 Ergo 앱과 같은 색 파일을 씁니다."),
    h("div", { class: "set-line" }, ...themeBtns),
    heading("대표색"),
    hint(embedded ? "허브의 포인트 색·배경 큰 아이콘이 바뀝니다. 노트·패드와 같은 색 파일을 씁니다." : "ErgoHub 의 포인트 색·배경 큰 아이콘과 창·알림 영역 아이콘이 바뀝니다. 이 PC 의 ErgoLauncher 와 같은 색 파일을 씁니다."),
    h("div", { class: "set-line" }, ...dots, free, reset),
  ] };
}
