// 앱 사이 링크(R0726 연동 1단계, ErgoDesigner docs/연동.md §1·P1) — 영역 머리줄 [링크 복사] 가 클립보드에 넣을 글을 만든다.
// 링크 글자는 껍데기 명령 `ergo_link_of` 만 만든다(퍼센트 부호화·패드 폴더 안 경로 검사를 여기서 되풀이하지 않는다). 여기는 `[이름](링크 "패드 날짜")` 로 감싸기만 한다.
// ErgoDesigner 탭 밖(`window.__ergo` 없음)에서는 단추 자체를 만들지 않는다.
(function (root) {
  /** 패드 폴더를 아직 안 정했을 때 껍데기가 내는 글 — 이 글이면 [링크 복사] 를 끈다(src: shell/src/links.rs PAD_FOLDER_UNSET) */
  const FOLDER_UNSET = "패드 폴더 설정 뒤에 쓸 수 있어요";

  const two = (n) => String(n).padStart(2, "0");
  const dateOf = (d = new Date()) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;

  /** 이름표: 결과 글(`result.text`) 첫 줄(길면 자름), 없으면 영역 이름. Rust `pad_app::peek_label` 과 같은 규칙 — 노트 카드가 이 글자와 지금 값의 이름표를 맞대 '값 바뀜'을 가린다(시험: peek_label_vectors.json) */
  function labelOf(resultText, name) {
    const first = String(resultText ?? "").split(/\r?\n/).map((l) => l.trim()).find(Boolean) || "";
    const chars = Array.from(first);
    const t = chars.length > 60 ? chars.slice(0, 59).join("") + "…" : first;
    return t || name || "패드 영역";
  }

  // 이름표의 마크다운 기호(`\ [ ] * ` $ = ~ _`)도 이스케이프한다 — 값 `d = 50` 이 수식·굵게로 읽히지 않게(노트 카드가 이스케이프를 풀어 견준다)
  function mdLink(label, uri, title) {
    const esc = String(label).replace(/[\\[\]*`$=~_]/g, "\\$&").replace(/\s+/g, " ").trim() || "링크";
    const t = title ? ` "${String(title).replace(/["\\]/g, "\\$&")}"` : "";
    return `[${esc}](${uri}${t})`;
  }

  /** 영역 하나의 링크 글. invoke 는 껍데기 `__ergo.invoke`, 실패(폴더 미설정·폴더 밖)는 던진 글 그대로 */
  async function regionLink({ invoke, path, region, label, now }) {
    const uri = await invoke("ergo_link_of", { path, region });
    return mdLink(label, uri, `패드 ${dateOf(now)}`);
  }

  /** [허브 할 일 만들기]: 이 영역으로 가는 링크를 붙인 허브 할 일을 껍데기 `ergo_task_new` 로 만든다(허브 탭이 닫혀 있어도 된다). 링크 글자는 `ergo_link_of` 가 만든다. 만든 할 일 id 를 돌려준다 */
  async function hubTask({ invoke, path, region, label, title }) {
    const uri = await invoke("ergo_link_of", { path, region });
    return invoke("ergo_task_new", { title: String(title ?? "").trim() || label, note: "", links: [{ uri, title: label }] });
  }

  /** 껍데기가 이 탭에서 링크를 만들 수 있는지(패드 폴더 설정 여부) — 못 만들면 이유 글, 만들 수 있으면 null */
  async function probeOff(invoke) {
    try { await invoke("ergo_link_of", { path: "probe.odpad", region: null }); return null; }
    catch (e) { return String(e) === FOLDER_UNSET ? FOLDER_UNSET : null; }
  }

  const api = { FOLDER_UNSET, dateOf, labelOf, mdLink, regionLink, hubTask, probeOff };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padErgoLink = api;
})(typeof window !== "undefined" ? window : globalThis);
