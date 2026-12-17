// 설정 한 틀(ErgoDesigner 껍데기 설정 탭, R0746 나2 2단계 — 설계 연동.md §20)에 허브 설정 창의 값을 알리고 받는 순수 부분 — DOM 을 안 만지고 `io` 손잡이만 쓴다(node 시험).
// 약속: `hubSettings(D, env)` → {ready, why?, rows} · `hubApply(D, id, value, io)` → 바로 저장하고 알릴 말 {text, level}|null.
// 값은 허브 코어의 기존 명령 그대로다 — `conf_window_set`(트레이 아이콘)·`conf_label_set`(색상 라벨 띠)·`conf_clock_theme_set`·`conf_clock_style_set`·`conf_clock_desk_scale_set`·`app_color_set`·`app_theme_set`(DrawBOM 색). 열쇠·자료 이름은 안 바꿨다.
// D = {win: conf_window_state(), clock: conf_clock_state(), accent: 받은 대표색|null} — 준비(D 가 다 있고 화면이 그려짐) 전에는 줄이 없고 값도 안 받는다.
// 한 틀로 못 옮긴 쪽(태그 편집·내보내기·가져오기·저장 위치·전체화면 단추)은 action 줄로 허브 안 설정 창의 그 쪽을 연다.

const WAIT = "허브가 아직 준비되지 않았어요 — 화면이 다 그려지면 설정이 떠요.";

/** env: {ready, mobile}. 돌려줌 {ready, why?, rows} */
export function hubSettings(D, env) {
  if (!env.ready || !D || !D.win || !D.clock) return { ready: false, why: WAIT };
  const { win, clock } = D;
  const L = win.label, ck = clock, st = ck.style, th = ck.theme, sp = ck.spec;
  const rows = [];
  if (D.accent) rows.push({ id: "accent", group: "화면", name: "대표색", desc: "허브의 포인트 색·배경 큰 아이콘. 노트·패드와 같은 색 파일의 자기 줄이에요.", type: "color", value: D.accent.b, swatches: (D.accent.swatches || []).map((s) => s.hex), reset: true, isDefault: !!D.accent.is_default });
  if (D.accent?.drawbom) rows.push({ id: "drawbom_look", group: "화면", name: "DrawBOM 색", desc: "허브를 DrawBOM 에서 쓰던 색으로 보여요. 대표색이나 허브의 테마를 고르면 풀려요.", type: "choice", options: [{ value: "drawbom", label: "DrawBOM 색" }], value: D.accent.vars ? "drawbom" : "" });
  rows.push(
    { id: "label_size", group: "색상 라벨 띠", name: "색상 라벨 띠 굵기", desc: "할 일의 색상 라벨은 항목 왼쪽 가장자리의 굵은 색 띠(작게 3·보통 5·크게 7px, 화면 배율 곱함)로 보여요. 도구 화면을 다시 그리면 적용돼요.", type: "choice", options: L.sizes.map((s) => ({ value: s.key, label: s.label })), value: L.size },
    { id: "label_px", group: "색상 라벨 띠", name: "띠 굵기 직접(px)", desc: "0 = 위 단계 크기를 써요.", type: "number", min: 0, max: Math.max(L.max, L.px), step: 1, unit: "px", value: L.px },
    { id: "clock_follow", group: "시계 색", name: "앱 테마 따르기", desc: "허브의 시계는 앱 테마 색을 써요. 끄면 아래 여섯 색을 따로 정해요(색을 고르면 저절로 꺼져요).", type: "switch", value: !!th.follow },
    ...ck.colors.map((c) => ({ id: `clock_color_${c.key}`, group: "시계 색", name: c.label, type: "color", value: th[c.key] || (D.screen && D.screen[c.key]) || null, swatches: [] })),
    { id: "clock_reset", group: "시계 색", name: "시계 색 기본으로", desc: "앱 테마 따르기로 돌리고 따로 정한 여섯 색을 비워요.", type: "action", label: "기본으로", stay: true },
    ...sp.show.map((s) => ({ id: `clock_show_${s.key}`, group: "시계 모양·표시", name: s.label, type: "switch", value: !!st[s.key] })),
    { id: "clock_bold", group: "시계 모양·표시", name: "굵게", type: "switch", value: !!st.bold },
    { id: "clock_font", group: "시계 모양·표시", name: "디지털 글꼴", type: "choice", options: sp.fonts.map((o) => ({ value: o.key, label: o.label })), value: st.font },
    { id: "clock_ticks", group: "시계 모양·표시", name: "아날로그 눈금", type: "choice", options: sp.ticks.map((o) => ({ value: o.key, label: o.label })), value: st.ticks },
    { id: "clock_hands", group: "시계 모양·표시", name: "아날로그 바늘", type: "choice", options: sp.hands.map((o) => ({ value: o.key, label: o.label })), value: st.hands },
    { id: "clock_rounding", group: "시계 모양·표시", name: "테두리 둥글기", type: "number", min: 0, max: sp.round_max, step: 1, value: st.rounding },
    { id: "clock_alpha", group: "시계 모양·표시", name: "바탕 진하기", desc: "허브 화면에는 쓰지 않고 읽어 보존만 해요(바탕화면 시계에 쓰여요).", type: "number", min: sp.alpha_min, max: 1, step: 0.05, value: st.bg_alpha },
    { id: "desk_scale", group: "시계 모양·표시", name: "바탕화면 시계 위젯 크기", desc: "모든 시계에 같이 적용돼요. 시계는 1초 안에 따라와요.", type: "number", min: ck.desk.min, max: ck.desk.max, step: ck.desk.step, unit: "%", mul: 100, value: ck.desk.scale },
    // 한 틀로 못 옮긴 것의 문 — 허브 안 설정 창의 그 쪽을 연다(태그는 이름·색 목록 편집, 내보내기·가져오기는 미리보기가 있는 흐름, 저장 위치는 폴더 고르기·복사)
    { id: "act_tags", group: "더 보기", name: "태그", desc: "태그 이름·색 목록 편집은 허브 안 설정 창에서 해요.", type: "action", label: "허브에서 열기…" },
    { id: "act_io", group: "더 보기", name: "내보내기·가져오기", desc: "설정을 zip 으로 내보내고 가져와요(가져오기는 미리보기를 거쳐요).", type: "action", label: "허브에서 열기…" },
    { id: "act_location", group: "더 보기", name: "저장 위치", desc: "허브 자료 폴더 위치 — 폴더 고르기와 복사·검증이 있어 허브 안 설정 창에서 해요. 한 볼트를 쓰면 볼트가 먼저예요.", type: "action", label: "허브에서 열기…" },
    { id: "act_fullscreen", group: "더 보기", name: "전체화면", desc: "ErgoDesigner 창 전체를 켜고 끄는 단추예요(F11).", type: "action", label: "전체화면 켜기/끄기", stay: true },
  );
  return { ready: true, rows };
}

const err = (text) => ({ text, level: "error" });
const num = (v) => typeof v === "number" && Number.isFinite(v);

/** io: {invoke, setAccent, setTheme, openConf(page), fullscreen()} */
export async function hubApply(D, id, value, io) {
  if (!D || !D.win || !D.clock) return err("허브가 아직 준비되지 않아 바꾸지 않았어요.");
  // 짝이 되는 값(라벨 단계↔px·시계 색)은 쓰기 직전에 코어에서 다시 읽는다 — 설정 탭이 읽어 둔 D 는 가져오기·시계 쪽에서 바뀌었을 수 있고, 그걸 실어 보내면 바뀐 값을 덮는다(결함 찾기 1회차 1). 못 읽으면 쓰지 않는다.
  const fresh = async () => {
    const [win, clock] = await Promise.all([io.invoke("conf_window_state"), io.invoke("conf_clock_state")]);
    if (!win?.label || !clock?.theme) throw new Error("지금 값을 읽지 못해 바꾸지 않았어요");
    return { win, clock };
  };
  const run = async (fn) => { try { await fn(); return null; } catch (e) { return err(`저장하지 못했어요 — ${(e && e.message) || e}`); } };
  const style = (values) => run(() => io.invoke("conf_clock_style_set", { values }));
  const showKeys = D.clock.spec.show.map((s) => s.key);
  const colorKeys = D.clock.colors.map((c) => c.key);
  if (id === "accent") return value === null || typeof value === "string" ? run(() => io.setAccent(value)) : err("대표색 값이 아니에요.");
  if (id === "drawbom_look") return value === "drawbom" ? run(() => io.setTheme(value)) : err("고를 수 없는 값이에요.");
  if (id === "label_size") return typeof value === "string" ? run(async () => io.invoke("conf_label_set", { size: value, px: (await fresh()).win.label.px })) : err("고를 수 없는 값이에요.");
  if (id === "label_px") return num(value) ? run(async () => io.invoke("conf_label_set", { size: (await fresh()).win.label.size, px: Math.max(0, Math.min(D.win.label.max, Math.round(value))) })) : err("숫자가 아니에요.");
  if (id === "clock_follow") {
    if (typeof value !== "boolean") return err("켜기·끄기 값이 아니에요.");
    // 끌 때는 비어 있는 색을 지금 화면 색으로 채운다(원래 시계 쪽의 규칙 — 끄는 순간 색이 사라지지 않게). 비어 있는지는 쓰기 직전 코어 값으로 본다
    return run(async () => {
      let fill = {};
      if (!value) { const th = (await fresh()).clock.theme; fill = Object.fromEntries(colorKeys.filter((k) => !th[k]).map((k) => [k, (D.screen && D.screen[k]) || "#808080"])); }
      return io.invoke("conf_clock_theme_set", { values: value ? { follow: true } : { follow: false, ...fill } });
    });
  }
  if (id === "clock_reset") return value === true ? run(() => io.invoke("conf_clock_theme_set", { values: { follow: true, ...Object.fromEntries(colorKeys.map((k) => [k, ""])) } })) : err("누르기 값이 아니에요.");
  if (id.startsWith("clock_color_") && colorKeys.includes(id.slice(12))) return typeof value === "string" ? run(() => io.invoke("conf_clock_theme_set", { values: { [id.slice(12)]: value } })) : err("색 값이 아니에요.");
  if (id.startsWith("clock_show_") && showKeys.includes(id.slice(11))) return typeof value === "boolean" ? style({ [id.slice(11)]: value }) : err("켜기·끄기 값이 아니에요.");
  if (id === "clock_bold") return typeof value === "boolean" ? style({ bold: value }) : err("켜기·끄기 값이 아니에요.");
  if (id === "clock_font" || id === "clock_ticks" || id === "clock_hands") {
    const list = { clock_font: D.clock.spec.fonts, clock_ticks: D.clock.spec.ticks, clock_hands: D.clock.spec.hands }[id];
    return typeof value === "string" && list.some((o) => o.key === value) ? style({ [id.slice(6)]: value }) : err("고를 수 없는 값이에요.");
  }
  if (id === "clock_rounding") return num(value) ? style({ rounding: Math.max(0, Math.min(D.clock.spec.round_max, Math.round(value))) }) : err("숫자가 아니에요.");
  if (id === "clock_alpha") return num(value) ? style({ bg_alpha: Math.max(D.clock.spec.alpha_min, Math.min(1, value)) }) : err("숫자가 아니에요.");
  if (id === "desk_scale") return num(value) ? run(() => io.invoke("conf_clock_desk_scale_set", { scale: value })) : err("숫자가 아니에요.");
  if (value === true && (id === "act_tags" || id === "act_io" || id === "act_location")) { io.openConf({ act_tags: "tags", act_io: "io", act_location: "location" }[id]); return null; }
  if (value === true && id === "act_fullscreen") { io.fullscreen(); return null; }
  return err("바꿀 수 없는 설정이에요.");
}
