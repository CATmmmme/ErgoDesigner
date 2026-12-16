// 바로가기 — 오른쪽 클릭 메뉴·휠 클릭 라벨 창·카테고리 보기 메뉴(원본 `item_menu`·`label_menu`·`cat_menu`). 틀의 openMenu 에 얹는다.
// 틀 메뉴에는 하위 메뉴가 없어 "색상 라벨 ▸"·"다른 카테고리로 ▸" 는 누르면 같은 자리에 하위 목록을 다시 띄운다(맨 위 [◂ 뒤로]).
import { openMenu } from "../../menu.js";
import { MANAGE_TEXT } from "./model.js";

/** 라벨 고르기 항목들 — 없음 + (로컬 → 글로벌 → 기본 색, 무리가 바뀌면 가름선) + 태그 관리…(원본 `_label_entries`·`widgets.label_popup`) */
function labelEntries(sc, current, onPick) {
  const items = [{ text: "없음", mark: !current, onClick: () => onPick(null) }];
  let prev = null;
  for (const c of sc.labels.choices) {
    if (prev !== null && c.group !== prev) items.push("-");
    prev = c.group;
    items.push({ text: (current === c.key ? "● " : "") + c.text, swatch: c.hex, cur: current === c.key, title: c.tip, onClick: () => onPick(c.key) });
  }
  items.push("-", { text: MANAGE_TEXT, onClick: () => sc.manageTags() });
  return items;
}

const keysOf = (sc, ci, ii) => (sc.isSel(ci, ii) ? sc.selList() : [[ci, ii]]);
const multi = (keys) => (keys.length > 1 ? ` (고른 ${keys.length}개)` : "");

/** 휠 클릭 — 색상 라벨 고르는 작은 창 */
export async function labelMenu(sc, ci, ii, at) {
  const it = sc.item(ci, ii);
  if (!it) return;
  await sc.refreshLabels();
  const keys = keysOf(sc, ci, ii);
  openMenu(at, [{ head: "색상 라벨" + multi(keys) }, ...labelEntries(sc, it.label || "", (k) => sc.setLabel(keys, k))]);
}

/** 버튼 오른쪽 클릭 메뉴 */
export async function itemMenu(sc, ci, ii, at) {
  const it = sc.item(ci, ii);
  if (!it) return;
  await sc.refreshLabels();
  const n = sc.data.categories[ci].items.length;
  const keys = keysOf(sc, ci, ii);
  const canReveal = await sc.canReveal(it);
  const top = () => openMenu(at, [
    { text: "열기", onClick: () => sc.run(ci, ii) },
    { text: "폴더 위치 열기", disabled: !canReveal, onClick: () => sc.reveal(ci, ii) },
    "-",
    { text: "편집…", onClick: () => sc.editDialog(ci, ii) },
    { text: "아이콘 바꾸기…", onClick: () => sc.iconDialog(ci, ii) },
    { text: "색상 라벨" + multi(keys), hint: "▸", onClick: () => setTimeout(labels, 0) },
    { text: "복제", onClick: () => sc.duplicate(ci, ii) },
    "-",
    { text: "앞으로", disabled: !(ii > 0), onClick: () => sc.move(ci, ii, -1) },
    { text: "뒤로", disabled: !(ii < n - 1), onClick: () => sc.move(ci, ii, 1) },
    { text: "맨 앞으로", disabled: !(ii > 0), onClick: () => sc.move(ci, ii, -1e6) },
    { text: "맨 뒤로", disabled: !(ii < n - 1), onClick: () => sc.move(ci, ii, 1e6) },
    ...(sc.data.categories.length > 1 ? [{ text: "다른 카테고리로", hint: "▸", onClick: () => setTimeout(cats, 0) }] : []),
    "-",
    { text: "삭제", onClick: () => sc.deleteItem(ci, ii) },
  ]);
  const labels = () => openMenu(at, [{ head: "색상 라벨" + multi(keys) }, { text: "◂ 뒤로", onClick: () => setTimeout(top, 0) }, "-", ...labelEntries(sc, it.label || "", (k) => sc.setLabel(keys, k))]);
  const cats = () => openMenu(at, [{ head: "다른 카테고리로" }, { text: "◂ 뒤로", onClick: () => setTimeout(top, 0) }, "-",
    ...sc.data.categories.map((c, j) => (j === ci ? null : { text: c.name, onClick: () => sc.moveTo(ci, ii, j) })).filter(Boolean)]);
  top();
}

/** 카테고리 이름 오른쪽 클릭 — 이 카테고리 보기 */
export function catMenu(sc, ci, at) {
  const name = sc.data.categories[ci]?.name;
  if (name === undefined) return;
  const cur = sc.catViews[name] ?? null;
  openMenu(at, [
    { head: "이 카테고리 보기" },
    { text: (cur === null ? "● " : "") + `탭 보기 따름(${sc.viewLabel(sc.view)})`, cur: cur === null, onClick: () => sc.setCatView(ci, null) },
    ...sc.consts.views.map((v) => ({ text: (cur === v.key ? "● " : "") + v.label, cur: cur === v.key, onClick: () => sc.setCatView(ci, v.key) })),
  ]);
}
