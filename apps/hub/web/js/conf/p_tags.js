// [태그] 쪽(원본 TagPage) — 색상 라벨 태그(글로벌·도구별 로컬) 이름·설명 관리. 화면은 틀 보완 묶음(F)의 `buildTagPage`(web/js/tags.js)를 그대로 싣는다 — 도구 고르기 칸 포함.
// 바꾸는 즉시 저장하고(이름·설명은 Enter 또는 칸을 떠날 때) 열린 도구에 알린다. 설정 창을 닫을 때 아직 못 낸 입력이 있으면 한 번 더 낸다.
import { h } from "../dom.js";
import { buildTagPage } from "../tags.js";

export async function buildTags() {
  const el = h("div", { class: "col" });
  const page = buildTagPage(el, { scopePick: true });
  await page.ready;
  return { el, destroy: () => { page.flush().catch(() => {}); } };
}
