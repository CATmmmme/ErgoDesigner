// [▦ 화면] 메뉴 — 지금 탭 배치(칸 나눔·비율·칸별 탭·고른 탭)를 이름 붙여 저장해 두고 불러온다(파이썬 판 1.5.0 작업 화면 구성 프리셋, 1.6.1 덮어쓰기·이름·지우기).
// 순서 끌어 바꾸기·관리 창은 W9(설정)에서 관리 창과 함께 옮긴다.
import { act } from "./api.js";
import { S } from "./state.js";
import { say } from "./status.js";
import { openMenu } from "./menu.js";
import { confirmBox, promptBox } from "./dialog.js";
import { openPresetManager } from "./conf/presets.js";

/** 기본 이름 — 안 쓰는 첫 '화면 n'(원본 default_preset_name) */
function defaultName() {
  const used = new Set(S.view.presets);
  let n = S.view.presets.length + 1;
  while (used.has(`화면 ${n}`)) n++;
  return `화면 ${n}`;
}

async function saveNew() {
  const name = await promptBox("화면 구성 저장", "이름", defaultName(), { max: 30, okText: "저장" });
  if (name === null) return;
  if (await act("preset_save", { name })) say(`화면 구성 '${name.trim()}' 을(를) 저장했습니다`, "ok");
}

/** 프리셋 하나를 골라 `fn(이름)` — 이름들을 메뉴로 다시 띄운다 */
function pick(anchor, head, fn) {
  openMenu(anchor, [{ head }, ...S.view.presets.map((n) => ({ text: n, onClick: () => fn(n) }))]);
}

async function overwrite(name) {
  if (!(await confirmBox("화면 구성 덮어쓰기", `'${name}' 을(를) 지금 화면으로 덮어씁니다. 이전 내용은 돌아오지 않습니다.`, "덮어쓰기"))) return;
  if (await act("preset_overwrite", { name })) say(`'${name}' 을(를) 지금 화면으로 덮어썼습니다`, "ok");
}

async function renameIt(old) {
  const name = await promptBox("화면 구성 이름 바꾸기", "새 이름", old, { max: 30 });
  if (name === null) return;
  if (await act("preset_rename", { old, new: name })) say(`'${old}' → '${name.trim()}'`, "ok");
}

async function remove(name) {
  if (!(await confirmBox("화면 구성 지우기", `'${name}' 을(를) 지웁니다.`, "지우기"))) return;
  if (await act("preset_delete", { name })) say(`'${name}' 을(를) 지웠습니다`, "ok");
}

export function layoutMenu(anchor) {
  const names = S.view.presets;
  const items = [];
  if (names.length) items.push({ head: "저장한 화면 — 누르면 불러오기" }, ...names.map((name) => ({ text: name, onClick: () => act("preset_apply", { name }) })), "-");
  items.push({ text: "지금 화면 저장…", onClick: saveNew });
  if (names.length) {
    items.push(
      { text: "지금 화면으로 덮어쓰기…", onClick: () => pick(anchor, "덮어쓸 화면 구성", overwrite) },
      { text: "이름 바꾸기…", onClick: () => pick(anchor, "이름을 바꿀 화면 구성", renameIt) },
      { text: "지우기…", onClick: () => pick(anchor, "지울 화면 구성", remove) });
  }
  if (names.length) items.push({ text: "관리…(끌어서 순서·덮어쓰기·이름·지우기)", onClick: openPresetManager });
  items.push("-", { text: "탭 순서를 처음대로", hint: "도구 기본 순서", onClick: () => act("ws_reset_order") });
  openMenu(anchor, items);
}
export { saveNew, overwrite, renameIt, remove };   // 관리 창(web/js/conf/presets.js)이 같은 묻기 흐름을 쓴다
