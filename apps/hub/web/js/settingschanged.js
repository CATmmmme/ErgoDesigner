// 동기화가 허브 설정을 바꿨다는 알림(`hub:settings-changed`, 껍데기가 R0739 4b 에서 보낸다)을 받는 한 곳 — 본 화면(허브 탭)과 탭 새 창이 같은 일을 한다(R0748 결함 찾기 1회차 1).
// 글자 크기를 다시 얹고, 받은 태그가 라벨 메뉴·색 점에 나오게 다시 읽고, 설정을 읽는 쪽(할 일 시계·태그 …)이 메모리 사본을 새로 읽도록 문서 이벤트(`hub:settings-changed`)를 낸다.
// 새 창이 이것을 못 받으면 그 창의 낡은 메모리 설정이 다음 저장 때 동기화로 받은 값을 되돌리고 다른 기기로 퍼진다(설계 §14.1 4번).
import { listen } from "./api.js";
import { S } from "./state.js";
import { loadLabels } from "./labels.js";

/** `readInfo` — 최신 화면 공통 값(`font_scale`·`mem` 등 바뀐 것)을 읽어 돌려주는 함수. 본 화면은 `app_info`, 새 창은 `float_info` 에서 필요한 것만 */
export function watchSettingsChanged(readInfo) {
  return listen("hub:settings-changed", async () => {
    try {
      const n = await readInfo();
      S.info = { ...S.info, ...n };
      document.documentElement.style.setProperty("--k", String(S.info.font_scale));
      await Promise.all(["tabs", "shortcuts", "todo"].map((sc) => loadLabels(sc).catch(() => null)));   // 받은 태그가 라벨 메뉴·색 점에 바로 나오게(`tags.js` 의 `announce` 와 같다)
      window.dispatchEvent(new CustomEvent("drawbom:labels"));
      document.dispatchEvent(new CustomEvent("hub:settings-changed"));
    } catch { /* 다음 알림 때 다시 */ }
  });
}
