// 바로가기 — 버튼 편집·추가 창(원본 `_open_dialog`·`dialog_values`·`dialog_save`·`dialog_test`·`_browse`).
import { h } from "../../dom.js";
import { invoke, pickFile, pickFolder } from "../../api.js";
import { KIND_HINTS, iconSummary } from "./model.js";
import { openModal } from "./modal.js";
import { openIconPicker } from "./picker.js";

const baseName = (p) => p.replace(/[\\/]+$/, "").split(/[\\/]/).pop() || p;

/** ci·ii 가 null 이면 추가(ci 는 넣을 카테고리). 저장하면 sc 에 맡긴다 */
export function openEditDialog(sc, ci, ii) {
  const adding = ii === null;
  const orig = adding ? null : sc.item(ci, ii);
  const it = orig ?? { name: "", kind: "folder", target: "", args: "", workdir: "", badge: "", note: "" };
  const cats = sc.data.categories.length ? sc.data.categories.map((c) => c.name) : [sc.consts.new_cat_name];
  const catIndex = Math.min(ci ?? 0, cats.length - 1);
  const kinds = sc.consts.kinds;
  const w = { icon: it.icon && typeof it.icon === "object" ? it.icon : null, id: orig?.id ?? null, confirmMissing: null };

  const input = (v, extra = {}) => h("input", { class: "input", type: "text", value: v ?? "", ...extra });
  const name = input(it.name, { "aria-label": "이름", maxlength: String(sc.consts.name_max) });
  const kind = h("select", { class: "input sc-sel", "aria-label": "종류", onchange: sync }, ...kinds.map((k) => h("option", { value: k.key, text: k.name })));
  kind.value = kinds.some((k) => k.key === it.kind) ? it.kind : kinds[0].key;
  const target = input(it.target, { class: "input path", "aria-label": "대상", oninput: () => { w.confirmMissing = null; } });
  const find = h("button", { type: "button", class: "btn", text: "찾아보기", onclick: () => browse("target") });
  const args = input(it.args, { "aria-label": "실행 인수", placeholder: "선택 항목" });
  const workdir = input(it.workdir, { class: "input path", "aria-label": "작업 폴더", placeholder: "비우면 프로그램이 있는 폴더" });
  const findW = h("button", { type: "button", class: "btn", text: "찾아보기", onclick: () => browse("workdir") });
  const badge = input(it.badge, { "aria-label": "표시 문자", maxlength: "2" });
  const iconText = h("span", { class: "sc-icon-sum", text: iconSummary(w.icon, sc.labelName) });
  const label = h("select", { class: "input sc-sel", "aria-label": "색상 라벨" }, h("option", { value: "", text: "없음" }),
    ...sc.labels.choices.map((c) => h("option", { value: c.key, text: "● " + c.text, style: { color: c.hex } })));
  if (it.label && !sc.labels.choices.some((c) => c.key === it.label)) label.append(h("option", { value: it.label, text: "● " + it.label }));   // 목록에 없는 옛 색 키도 잃지 않는다
  label.value = it.label || "";
  const note = h("textarea", { class: "input sc-note", "aria-label": "메모", rows: "3" });
  note.value = it.note ?? "";
  const cat = h("select", { class: "input sc-sel", "aria-label": "카테고리" }, ...cats.map((c, k) => h("option", { value: String(k), text: c })));
  cat.value = String(catIndex);

  const row = (lab, ...kids) => [h("span", { class: "sc-lab", text: lab }), h("div", { class: "sc-ctl" }, ...kids)];
  const form = h("div", { class: "sc-form" },
    ...row("이름", name), ...row("종류", kind), ...row("대상", target, find), ...row("실행 인수", args), ...row("작업 폴더", workdir, findW),
    ...row("표시 문자", badge, h("span", { class: "faint", text: "1~2글자. 비우면 종류별 아이콘" })),
    ...row("아이콘", iconText, h("button", { type: "button", class: "btn sm", text: "바꾸기…", onclick: pickIcon })),
    ...row("색상 라벨", label), ...row("메모", note), ...row("카테고리", cat));

  const m = openModal({
    title: adding ? "버튼 추가" : "버튼 편집", wide: true, cls: "sc-edit", body: form,
    buttons: [
      { text: "저장", pri: true, onClick: save },
      { text: "시험 실행", onClick: async () => { const r = await sc.launchItem(values().item); m.msg(r.msg, r.ok ? "ok" : "error"); return false; } },
      { text: "취소" },
    ],
  });
  sync();

  function curKind() { return kind.value; }
  function sync() {
    const k = curKind();
    find.disabled = !(k === "folder" || k === "file");
    w.confirmMissing = null;
    m?.msg(KIND_HINTS[k] ?? "");
  }
  async function browse(field) {
    const k = curKind();
    const p = field === "workdir" || k === "folder"
      ? await pickFolder({ title: field === "workdir" ? "작업 폴더 선택" : "폴더 선택" })
      : await pickFile({ title: "파일 선택", filters: [["모든 파일", "*.*"]] });
    if (!p) return;
    (field === "target" ? target : workdir).value = p;
    if (field === "target") w.confirmMissing = null;
    if (field === "target" && !name.value.trim()) name.value = baseName(p);
  }
  async function pickIcon() {
    m.hide(true);
    const r = await openIconPicker(sc, { id: w.id, icon: w.icon, name: name.value, badge: badge.value });
    m.hide(false);
    if (r === undefined) return;      // 취소
    w.icon = r.icon;
    if (r.id) w.id = r.id;
    iconText.textContent = iconSummary(w.icon, sc.labelName);
  }
  function values() {
    const get = (e) => e.value.trim();
    const item = { name: get(name) || "이름없음", kind: curKind(), target: get(target), args: get(args), workdir: get(workdir), badge: [...get(badge)].slice(0, sc.consts.badge_max).join(""), note: get(note) };
    item.label = label.value || null;
    item.icon = w.icon;
    if (w.id) item.id = w.id;     // 아이콘 사본을 새 항목 id 로 저장했으면 그 id 를 그대로 쓴다(원본 save_icon_copy 가 항목에 id 를 심던 것)
    return { item, toCi: +cat.value };
  }
  async function save() {
    const { item, toCi } = values();
    if (!item.target) { m.msg("대상을 입력하세요.", "error"); return false; }
    if ((item.kind === "folder" || item.kind === "file") && !(await invoke("shortcuts_path_exists", { path: item.target }))) {
      if (w.confirmMissing !== item.target) {
        w.confirmMissing = item.target;
        m.msg("지금은 이 경로를 찾을 수 없습니다. 네트워크 드라이브가 연결되기 전이라면 정상일 수 있습니다. 그대로 저장하려면 [저장] 을 한 번 더 누르세요.", "warn");
        return false;
      }
    }
    if (adding) return (await sc.commit({ op: "add_item", ci: sc.data.categories.length ? toCi : null, item, index: null }, `'${item.name}' 을(를) 추가했습니다`)).ok;
    sc.clearSelection();
    return (await sc.commit({ op: "update_item", ci, ii, item, to_ci: toCi }, `'${item.name}' 을(를) 고쳤습니다`)).ok;
  }
  return m;
}
