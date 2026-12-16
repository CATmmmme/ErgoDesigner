// [저장 위치] 쪽(원본 LocationPage) — 설정·할 일·바로가기·도면 검색 색인·백업을 두는 폴더. 규칙(계획·복사·검증·소유 표시)은 Rust(migrate/location.rs).
// 시연판(portable.json)은 안내만 한다. 위치를 바꾸면 다시 시작해야 적용된다.
import { h } from "../dom.js";
import { embedded } from "../host.js";
import { invoke, listen, pickFolder, shellOpen } from "../api.js";
import { runExitHooks } from "../exit.js";
import { say } from "../status.js";
import { btn, hint, heading, status } from "./kit.js";

const HELP = "설정·할 일·바로가기·도면 검색 색인·판정·백업을 두는 폴더입니다. 바꾸면 다시 시작해야 적용됩니다. 캐시(글꼴 사본·업데이트)는 이 PC 에 그대로 둡니다. 한 사람 전용 — 고른 폴더에 소유 표시를 남기고, 다른 사용자가 쓰는 폴더는 고를 수 없습니다.";

const pathBox = (label) => h("input", { class: "input", type: "text", readonly: "", "aria-label": label });

export async function buildLocation() {
  let st = await invoke("conf_location_state");
  if (st.portable) {
    return { el: h("div", { class: "col" },
      h("div", { class: "set-warn", text: "시연판 — 설치 폴더 안 ErgoHub_data 사용" }),
      hint(`지금 위치: ${st.root}\n시연판은 압축만 풀면 쓰는 판이라 저장 위치를 바꾸지 않습니다. %APPDATA%\\ErgoHub 는 읽지도 쓰지도 않습니다.`)) };
  }
  if (embedded && st.forced) {
    // ErgoDesigner 한 볼트가 자리를 정했다(`ERGOHUB_USER_DIR`) — 여기서 위치를 바꿔도 location.json 만 바뀌고 적용되지 않는다(R0746 가2). 바꾸는 입구를 감추고 안내 한 줄만 둔다
    const there = pathBox("지금 쓰는 위치"); there.value = st.root;
    return { el: h("div", { class: "col" },
      hint("자리는 디자이너 볼트가 정해요 — 바꾸려면 디자이너 설정 탭의 '한 볼트'에서 고르세요."),
      heading("지금 쓰는 위치"), there,
      h("div", { class: "set-line" }, btn("지금 위치 열기", () => shellOpen(st.root)))) };
  }
  const cur = pathBox("지금 쓰는 위치");
  const curNote = h("div", { class: "set-what" });
  const msg = status();
  // 확인 단계
  const newPath = pathBox("새 위치");
  const warn = h("div", { class: "set-warn" });
  const move = btn("지금 데이터 옮기기", () => doMove(), { pri: true });
  const use = btn("새 위치의 데이터 쓰기", () => doUse());
  const confirm = h("div", { class: "set-box", hidden: "" }, h("span", { class: "set-lbl", text: "새 위치" }), newPath, warn,
    h("div", { class: "set-line" }, move, use, btn("취소", () => cancel())));
  const restartRow = h("div", { class: "set-line", hidden: "" }, btn("지금 다시 시작", () => invoke("conf_restart").catch((e) => msg.say(String(e), "error")), { pri: true }));
  let target = "";

  function refresh() {
    cur.value = st.root;
    curNote.textContent = st.note;
    restartRow.hidden = !st.restart;
  }
  async function reload() { st = await invoke("conf_location_state"); refresh(); }
  function cancel() { confirm.hidden = true; target = ""; }
  async function choose(path) {
    let r;
    try { r = await invoke("conf_location_plan", { path }); } catch (e) { msg.say(`위치를 살펴보지 못했습니다 — ${e}`, "error"); return; }
    const p = r.plan;
    if (r.same_now) { cancel(); msg.say("지금 쓰는 위치와 같습니다.", ""); return; }
    target = p.new;
    newPath.value = p.new;
    warn.textContent = p.warnings.join("\n");
    move.disabled = p.blocked || p.has_data || p.same;
    use.disabled = p.blocked;
    confirm.hidden = false;
    msg.say("");
  }
  /** 복사 전에 지금 화면 값까지 저장한다(원본 `flush_state`) — 못 하면 멈춘다 */
  async function flush(what) {
    const failed = await runExitHooks();
    if (!failed.length) return true;
    msg.say(`저장하지 못해 ${what}을 취소했습니다: ${failed.join("; ")}`, "error");
    return false;
  }
  async function doUse() {
    if (!target || !(await flush("위치 변경"))) return;
    try { msg.say(await invoke("conf_location_use", { path: target }), "ok"); } catch (e) { msg.say(`위치를 바꾸지 못했습니다: ${e}`, "error"); return; }
    cancel(); await reload();
    say("저장 위치를 바꿨습니다 — 다시 시작하면 적용됩니다", "ok");
  }
  async function doMove() {
    if (!target || !(await flush("이동"))) return;
    msg.say("옮기는 중…");
    const off = await listen("conf:progress", (p) => msg.say(`옮기는 중… ${p.text}`));
    let r;
    try { r = await invoke("conf_location_move", { path: target }); } catch (e) { off(); msg.say(String(e), "error"); return; }
    off();
    if (!r.ok) { msg.say(r.text, r.kind === "has_data" ? "warn" : "error"); return; }
    cancel(); await reload();
    msg.say(r.text, "ok");
    say("저장 위치를 옮겼습니다 — 다시 시작하면 적용됩니다", "ok");
  }
  const el = h("div", { class: "col" },
    hint(HELP), heading("지금 쓰는 위치"), cur, curNote,
    h("div", { class: "set-line" },
      btn("폴더 고르기…", async () => { const p = await pickFolder({ title: "설정 저장 위치 고르기", initial: st.root }); if (p) choose(p); }),
      btn("기본 자리로", () => choose(st.default)),
      btn("지금 위치 열기", () => shellOpen(st.root))),
    confirm, msg.el, restartRow);
  refresh();
  return { el };
}
