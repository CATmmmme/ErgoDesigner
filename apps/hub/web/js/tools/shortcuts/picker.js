// 바로가기 — 아이콘 바꾸기 창(원본 `IconPicker`): 기본(셸 아이콘) / 다른 파일의 아이콘(.ico·.exe·.dll 번호 격자·.png) / 글자 배지.
// 파일 아이콘은 [적용] 때 Rust 가 픽셀을 꺼내 `shortcuts/icons/<id>.png` 사본으로 저장한다(`shortcuts_icon_apply`).
import { h, isImeKeyEvent } from "../../dom.js";
import { invoke, pickFile } from "../../api.js";
import { ICON_GRID_MAX, iconSummary } from "./model.js";
import { openModal } from "./modal.js";
import { iconEl } from "./tiles.js";

const HEX = /^#[0-9a-fA-F]{6}$/;
const CHUNK = 48;

/** { id, icon, name, badge } 항목 모습 → Promise: 취소면 undefined, [적용]·[기본으로 되돌리기] 면 { icon: 값|null, id } */
export function openIconPicker(sc, item) {
  return new Promise((resolve) => {
    const cur = item.icon && typeof item.icon === "object" ? item.icon : null;
    const s = {
      kind: cur?.kind === "file" || cur?.kind === "badge" ? cur.kind : "default",
      path: cur?.kind === "file" ? cur.path || "" : "",
      index: cur?.kind === "file" && Number.isInteger(cur.index) ? cur.index : 0,
      text: cur?.kind === "badge" ? cur.text || "" : [...(item.badge || "")].slice(0, 2).join(""),
      color: cur?.kind === "badge" ? cur.color || "blue" : "blue",
    };
    let tok = 0, done = false;
    const finish = (v) => { if (!done) { done = true; resolve(v); } };

    const radios = [["default", "기본(셸 아이콘)"], ["file", "다른 파일의 아이콘"], ["badge", "글자 배지"]].map(([k, t]) =>
      h("label", { class: "chk" }, h("input", { type: "radio", name: "sc-ik", value: k, checked: s.kind === k, onchange: () => setKind(k) }), h("span", { text: t })));
    const pathIn = h("input", { class: "input path", type: "text", value: s.path, placeholder: ".ico · .exe · .dll · .png", "aria-label": "아이콘 파일 경로", "data-enter": "own",
      onkeydown: (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); setPath(pathIn.value); } } });
    const libs = h("span", { class: "sc-libs" });
    const grid = h("div", { class: "sc-grid-ic", role: "list", "aria-label": "아이콘 번호" });
    const fileBox = h("div", { class: "sc-box" },
      h("div", { class: "sc-ctl" }, pathIn, h("button", { type: "button", class: "btn", text: "찾아보기…", onclick: async () => {
        const p = await pickFile({ title: "아이콘 파일", filters: [["아이콘·프로그램·그림", "*.ico;*.exe;*.dll;*.png"], ["모든 파일", "*.*"]] });
        if (p) setPath(p);
      } })),
      h("div", { class: "sc-ctl" }, h("span", { class: "faint", text: "Windows 아이콘 모음:" }), libs),
      grid);
    const textIn = h("input", { class: "input", type: "text", value: s.text, maxlength: String(sc.consts.badge_max), "aria-label": "배지 글자", style: { width: "70px" }, oninput: () => { s.text = [...textIn.value.trim()].slice(0, sc.consts.badge_max).join(""); preview(); } });
    const colorSel = h("select", { class: "input sc-sel", "aria-label": "배지 색", onchange: () => { s.color = colorSel.value; hexIn.value = ""; preview(); } },
      ...sc.labels.choices.map((c) => h("option", { value: c.key, text: c.text })));
    const hexIn = h("input", { class: "input", type: "text", placeholder: "#rrggbb", "aria-label": "배지 색(#rrggbb)", "data-enter": "own", style: { width: "96px" }, value: String(s.color).startsWith("#") ? s.color : "",
      onkeydown: (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); setHex(); } }, onchange: () => setHex() });
    if (![...colorSel.options].some((o) => o.value === s.color) && !String(s.color).startsWith("#")) colorSel.append(h("option", { value: s.color, text: s.color }));
    colorSel.value = [...colorSel.options].some((o) => o.value === s.color) ? s.color : "";
    const badgeBox = h("div", { class: "sc-box sc-ctl" }, h("span", { text: "글자" }), textIn, h("span", { text: "색" }), colorSel, hexIn);
    const prev = h("div", { class: "sc-preview" });

    const m = openModal({
      title: `아이콘 바꾸기 — ${item.name || ""}`, wide: true, cls: "sc-picker",
      body: h("div", { class: "col" }, h("div", { class: "sc-ctl" }, ...radios), fileBox, badgeBox, prev),
      buttons: [
        { text: "적용", pri: true, onClick: apply },
        { text: "기본으로 되돌리기", onClick: () => { finish({ icon: null, id: item.id ?? null }); } },
        { text: "취소", onClick: () => { finish(undefined); } },
      ],
      onCancel: () => finish(undefined),
    });
    const say = (t, l = "") => m.msg(t, l);

    invoke("shortcuts_system_libs").then((ls) => {
      for (const p of ls) libs.append(h("button", { type: "button", class: "btn sm", text: p.replace(/^.*[\\/]/, ""), onclick: () => setPath(p) }));
    });

    function setKind(k) {
      s.kind = k;
      fileBox.hidden = k !== "file";
      badgeBox.hidden = k !== "badge";
      for (const r of radios) r.firstChild.checked = r.firstChild.value === k;
      preview();
    }
    function setPath(p) {
      s.path = String(p || "").trim().replace(/^"|"$/g, "");
      s.index = 0;
      pathIn.value = s.path;
      setKind("file");
      loadGrid();
    }
    function setHex() {
      const v = hexIn.value.trim();
      if (!v) { preview(); return; }
      if (HEX.test(v)) { s.color = v; preview(); } else say("색은 #rrggbb 형식으로", "warn");
    }
    const isPng = () => s.path.toLowerCase().endsWith(".png");
    async function loadGrid() {
      const my = ++tok;
      grid.replaceChildren();
      if (!s.path) return;
      const info = await invoke("shortcuts_icon_info", { path: s.path });
      if (my !== tok) return;
      if (info.kind === "png") { say(`PNG ${info.w}×${info.h} — 적용하면 크기에 맞게 줄여 씁니다`); preview(); return; }
      if (info.kind === "png_bad") { say(`이 PNG 는 읽을 수 없습니다(${info.msg}) — 다른 파일을 고르세요`, "error"); preview(); return; }
      if (!info.n) { say("이 파일에서 아이콘을 찾지 못했습니다", "warn"); return; }
      say(`아이콘 ${info.n}개 — 눌러 고르세요${info.n > ICON_GRID_MAX ? ` (앞 ${ICON_GRID_MAX}개만)` : ""}`);
      const total = Math.min(info.n, ICON_GRID_MAX);
      for (let start = 0; start < total; start += CHUNK) {
        const urls = await invoke("shortcuts_icon_thumbs", { path: s.path, start, n: Math.min(CHUNK, total - start) });
        if (my !== tok) return;
        urls.forEach((u, k) => {
          const i = start + k;
          grid.append(h("button", { type: "button", class: "sc-cell" + (s.index === i ? " on" : ""), "data-i": i, title: `번호 ${i}`, "aria-label": `번호 ${i}`, onclick: () => pick(i) },
            u ? h("img", { src: u, alt: "", width: "28", height: "28", draggable: "false" }) : h("span", { text: String(i) })));
        });
      }
    }
    function pick(i) {
      s.index = i;
      for (const c of grid.children) c.classList.toggle("on", +c.dataset.i === i);
      say(`번호 ${i} 을(를) 골랐습니다 — [적용]`);
      preview();
    }
    function preview() {
      prev.replaceChildren(h("span", { class: "faint", text: "미리 보기" }));
      if (s.kind === "badge" && s.text) prev.append(iconEl(sc, { icon: { kind: "badge", text: s.text, color: s.color } }, 40, false));
      else if (s.kind === "file") prev.append(h("span", { text: iconSummary({ kind: "file", path: s.path, index: s.index }, sc.labelName) }));
      else prev.append(h("span", { text: "기본 — 셸 아이콘(없으면 종류 그림)" }));
    }
    function value() {
      if (s.kind === "badge") return s.text ? { kind: "badge", text: s.text, color: s.color } : null;
      if (s.kind === "file" && s.path) return { kind: "file", path: s.path, index: s.index };
      return null;
    }
    async function apply() {
      const v = value();
      if (v === null && s.kind === "badge") { say("배지 글자(1~2글자)를 넣으세요", "error"); return false; }
      if (v && v.kind === "file") {
        try {
          const r = await invoke("shortcuts_icon_apply", { data: sc.data, id: item.id ?? null, path: v.path, index: v.index });
          finish({ icon: r.icon, id: r.id });
        } catch (e) { say(String(e), "error"); return false; }
        return true;
      }
      finish({ icon: v, id: item.id ?? null });
      return true;
    }
    setKind(s.kind);
    if (s.kind === "file" && s.path) loadGrid();
  });
}
