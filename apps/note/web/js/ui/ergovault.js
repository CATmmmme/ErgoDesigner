// ErgoDesigner 의 '한 볼트'(R0739) 노트 몫: 껍데기가 현재 볼트(디자이너 자료를 한데 모으는 폴더)를 쥐고 있고, 노트는 자기가 연 PC 폴더 볼트를 껍데기에 알려
// (`vault_report`) 처음이면 그 폴더가 '한 볼트'로 올라간다. 껍데기 설정 탭이 다른 볼트를 고르면 `window.__ergoOpenVault(경로)` 로 노트에 열어 달라고 한다.
// ErgoDesigner 탭 안(`window.__ergo`)에서만 일하고, 단독판·브라우저에서는 아무것도 하지 않는다. 껍데기가 못 답해도 노트는 그대로 쓴다(알림만 못 낸다).
import { embedded } from "./../host.js";

/** 노트가 PC 폴더 볼트를 열었음을 껍데기에 알린다. 껍데기가 돌려준 한 줄(승격·복사 안내)이 있으면 알림으로 */
export async function reportVault(win, meta, toast) {
  if (!embedded(win) || !meta || meta.kind !== "tauri" || !meta.path) return "";
  try {
    const note = await win.__ergo.invoke("vault_report", { path: meta.path, name: meta.name || "" });
    if (typeof note === "string" && note) toast?.(note, "info", 9000);
    return typeof note === "string" ? note : "";
  } catch { return ""; }
}

/** 껍데기가 쥔 현재 볼트 {path, name} 또는 null */
export async function shellVault(win) {
  if (!embedded(win)) return null;
  try {
    const v = await win.__ergo.invoke("vault_current");
    return v && typeof v.path === "string" && v.path ? { path: v.path, name: String(v.name || "") } : null;
  } catch { return null; }
}

/** 껍데기가 `__ergoOpenVault(경로, 이름)` 으로 볼트를 열어 달라고 할 때의 길 — open(path, name) 은 앱이 넘긴다 */
export function installErgoVault(win, open) {
  if (!embedded(win)) return;
  win.__ergoOpenVault = (path, name) => { Promise.resolve(open(String(path), String(name || ""))).catch(() => {}); };
}
