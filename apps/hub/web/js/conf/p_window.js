// [창·알림] 쪽(원본 WindowPage) — 트레이 두 키·전체화면·대표색 한 줄(R0660, p_color.js)·색상 라벨 띠 굵기. 트레이 자체는 껍데기 `shell/src/tray.rs` 몫이라 여기서는 키만 읽고 쓴다(`tray_close` 기본 켬, R0654). 단독판 트레이(`src-tauri/src/tray.rs`)와 그 `tray_icon` 줄은 걷음(R0748, cc4a4294).
import { h } from "../dom.js";
import { invoke } from "../api.js";
import { toggleFullscreen } from "../head.js";
import { S } from "../state.js";
import { embedded } from "../host.js";
import { btn, check, heading, hint, line, status } from "./kit.js";
import { buildAccentRows } from "./p_color.js";

export async function buildWindow() {
  const st = await invoke("conf_window_state");
  const msg = status();
  const save = async (key, value) => {
    try { await invoke("conf_window_set", { key, value }); msg.say("저장했습니다", "ok"); } catch (e) { msg.say(`저장하지 못했습니다 — ${e}`, "error"); }
  };
  const close = check("창 닫기(X) 를 누르면 끝내지 않고 알림 영역으로 숨기기", st.window.tray_close, (v) => save("tray_close", v));
  // 색상 라벨 띠 굵기
  const L = st.label;
  const radios = L.sizes.map((s) => {
    const input = h("input", { type: "radio", name: "set-label-size", value: s.key });
    input.checked = L.size === s.key;
    return { input, el: h("label", {}, input, h("span", { text: s.label })) };
  });
  const px = h("input", { type: "number", class: "input set-num", min: "0", max: String(L.max), step: "1", "aria-label": "띠 굵기 px(0 = 단계)" });
  px.value = String(L.px);
  const saveLabel = async (note) => {
    const size = radios.find((r) => r.input.checked)?.input.value || "normal";
    const n = Math.max(0, Math.min(L.max, Math.round(Number(px.value) || 0)));
    px.value = String(n);
    try { await invoke("conf_label_set", { size, px: n }); msg.say(note(size, n), "ok"); } catch (e) { msg.say(`저장하지 못했습니다 — ${e}`, "error"); }
  };
  const accent = await buildAccentRows(msg); // 앱 대표색 한 줄(R0660) — 앱 밖(브라우저 시험)에서는 null
  const name = (k) => L.sizes.find((s) => s.key === k)?.label || k;
  for (const r of radios) r.input.addEventListener("change", () => saveLabel((k) => `색상 라벨 띠 굵기: ${name(k)} — 도구 화면을 다시 그리면 적용됩니다`));
  px.addEventListener("change", () => saveLabel((_k, n) => `색상 라벨 띠 굵기: ${n ? `${n}px` : "단계 크기"}`));
  if (S.info.mobile) {
    // 안드로이드(R0688): 알림 영역 아이콘·전체화면이 없다 — 테마·대표색·색상 라벨 띠 굵기만
    return {
      el: h("div", { class: "col" }, ...(accent ? accent.rows : []),
        heading("색상 라벨 띠 굵기"),
        hint("할 일의 색상 라벨은 항목 왼쪽 가장자리의 굵은 색 띠(작게 3·보통 5·크게 7px, 화면 배율 곱함)로 보입니다."),
        line("", h("div", { class: "set-radios" }, ...radios.map((r) => r.el)), h("label", { class: "set-line" }, h("span", { text: "px(0 = 단계)" }), px)),
        msg.el),
      destroy: () => { if (accent) accent.destroy(); },
    };
  }
  return {
    el: h("div", { class: "col" },
      hint("알림 영역(작업 표시줄 오른쪽 아래) 아이콘: 더블클릭 = 창 열기, 우클릭 = 열기·종료. 할 일 알람의 Windows 알림도 이 아이콘으로 뜹니다. 트레이로 숨긴 동안에도 알람은 계속 돕니다." + (embedded ? "" : " ErgoLauncher 가 트레이에 떠 있으면 이 앱의 아이콘은 내려가고 ErgoLauncher 아이콘 메뉴 안에 들어갑니다.")),
      close.el,
      heading("화면"),
      h("div", { class: "set-line" }, btn("전체화면 켜기/끄기 (F11)", () => toggleFullscreen())),
      hint(embedded ? "전체화면은 ErgoDesigner 창에서 바꿉니다. 글자 크기·도구 모음·화면 분할·설정은 탭 줄 끝의 [⋯] 에 있습니다." : "전체화면은 작업 표시줄까지 덮습니다."),
      ...(accent ? accent.rows : []),
      heading("색상 라벨 띠 굵기"),
      hint("바로가기·할 일 관리의 색상 라벨은 항목 왼쪽 가장자리의 굵은 색 띠(작게 3·보통 5·크게 7px, 화면 배율 곱함)와 옅게 물들인 바탕, 태그 이름이 있으면 작은 태그 칩으로 보입니다."),
      line("", h("div", { class: "set-radios" }, ...radios.map((r) => r.el)), h("label", { class: "set-line" }, h("span", { text: "px(0 = 단계)" }), px)),
      msg.el),
    destroy: () => { if (accent) accent.destroy(); },   // 설정 창이 이 쪽을 없앨 때(conf/win.js) 바뀜 알림 리스너를 뗀다
  };
}
