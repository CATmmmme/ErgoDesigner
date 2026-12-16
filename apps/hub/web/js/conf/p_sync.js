// [할 일 동기화] 쪽(R0688) — 할 일 자료를 내 서버 PC의 동기화 서버와 맞춘다. 규칙·암호·합치기는 모두 Rust(drawbom-core `todosync`)에 있고 여기는 입력과 상태만 그린다.
// 동기화 암호는 연결하는 순간 열쇠를 만들 때만 쓰고 저장하지 않는다(입력칸은 연결 직후 비운다). 서버 주소는 https:// (같은 PC 의 시험 서버만 http://127.0.0.1).
import { h } from "../dom.js";
import { invoke, listen } from "../api.js";
import { btn, check, heading, hint, line, status } from "./kit.js";

const pad = (n) => String(n).padStart(2, "0");
const stamp = (ms) => { const d = new Date(ms); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}`; };

/** 마지막 결과 한 줄(올림·받음·합침·충돌 사본) */
function lastText(last) {
  if (!last || !last.at) return "아직 맞춘 적이 없습니다";
  if (!last.ok) return `${stamp(last.at)} ${last.halt ? "멈춤" : "실패"} — ${last.error || "알 수 없는 오류"}`;
  const r = last.report || {};
  const parts = [];
  if (r.pushed) parts.push(`올림 ${r.pushed}`);
  if (r.pulled) parts.push(`받음 ${r.pulled}`);
  if (r.deleted_remote || r.deleted_local) parts.push(`삭제 ${(r.deleted_remote || 0) + (r.deleted_local || 0)}`);
  if (r.merged) parts.push(`합침 ${r.merged}`);
  const conflicts = (r.conflicts || []).length;
  if (conflicts) parts.push(`충돌 사본 ${conflicts}`);
  if ((r.skipped || 0) > 0) parts.push(`건너뜀 ${r.skipped}`);
  return `${stamp(last.at)} 맞춤 — ${parts.length ? parts.join(" · ") : "바뀐 것 없음"}`;
}

export async function buildSync() {
  let st = await invoke("todosync_status");
  const msg = status();
  const body = h("div", { class: "col" });
  const field = (label, type, ph, extra = {}) => {
    const input = h("input", { class: "input sync-in", type, placeholder: ph, "aria-label": label, autocomplete: "off", spellcheck: "false", ...extra });
    return { input, el: line(label, input) };
  };
  const url = field("서버 주소", "text", "https://서버이름.tailnet이름.ts.net");
  const code = field("등록 코드", "text", "서버 PC에서 받은 6자리 코드", { inputmode: "numeric" });
  const pw = field("동기화 암호", "password", "처음이면 새로 정하는 암호");
  const dev = field("이 기기 이름", "text", "예: 사무실 PC");
  let busy = false;
  const setBusy = (v) => { busy = v; for (const b of body.querySelectorAll("button")) b.disabled = v; };
  const run = async (what, fn) => {
    if (busy) return;
    setBusy(true); msg.say(`${what}…`);
    try { await fn(); } catch (e) { msg.say(String(e), "error"); } finally { setBusy(false); }
  };

  async function connect() {
    await run("연결하는 중", async () => {
      st = await invoke("todosync_connect", { url: url.input.value, code: code.input.value, password: pw.input.value, name: dev.input.value });
      pw.input.value = ""; code.input.value = ""; // 암호·코드는 남기지 않는다
      draw();
      msg.say("연결했습니다 — " + lastText(st.last), st.last && !st.last.ok ? "warn" : "ok");
    });
  }
  async function now() {
    await run("맞추는 중", async () => {
      try { await invoke("todosync_now"); } catch (e) { msg.say(String(e), "error"); }
      st = await invoke("todosync_status");
      draw();
      if (st.last && st.last.ok) msg.say(lastText(st.last), "ok");
    });
  }
  async function disconnect() {
    await run("연결을 끊는 중", async () => {
      st = await invoke("todosync_disconnect");
      draw();
      msg.say("연결을 끊었습니다 — 이 PC 의 할 일은 그대로이고, 서버의 이 기기 등록도 풀었습니다.", "ok");
    });
  }
  /** 한꺼번에 사라져 멈췄을 때 사용자가 "지운 것이 맞다"고 확인하면 그 한 번의 동기화만 장치를 건너뛴다 */
  async function confirmDeletes() {
    await run("지운 것을 올리는 중", async () => {
      try { await invoke("todosync_confirm_deletes"); } catch (e) { msg.say(String(e), "error"); }
      st = await invoke("todosync_status");
      draw();
      if (st.last && st.last.ok) msg.say(lastText(st.last), "ok");
    });
  }
  /** 동기화가 길게 도는 동안에는 5초 뒤 실패한다 — 그때 체크 상자만 바뀐 채 남지 않게 원래 값으로 되돌리고 까닭을 보여 준다(이 쪽에서만) */
  async function setAuto(on, box) {
    try { st = await invoke("todosync_set_auto", { on }); msg.say(on ? "자동 동기화를 켰습니다(1분마다)" : "자동 동기화를 껐습니다", "ok"); } catch (e) {
      box.checked = !on;
      msg.say(`자동 동기화를 ${on ? "켜" : "끄"}지 못했어요(설정은 그대로예요) — ${e}`, "error");
    }
  }

  /** 멈춤 상태 안내 — 자료 폴더가 바뀌었거나, 한 갈래의 파일이 한꺼번에 사라졌을 때 */
  function haltBlock() {
    if (st.folder_changed) {
      return [
        h("div", { class: "set-halt", role: "alert", text: "할 일 자료 폴더가 바뀌었어요 — 연결할 때의 폴더가 아니라서 아무것도 올리거나 지우거나 받지 않고 멈췄어요." }),
        hint("원래 폴더가 다시 닿으면(저장 위치·드라이브 연결 확인) 저절로 이어집니다. 이 폴더로 계속 쓰려면 [연결 끊기] 뒤 다시 연결해 주세요 — 서버의 할 일은 그대로 두고 이 폴더와 맞추며, 그사이 다른 기기에서 고친 할 일은 '(충돌 …)' 사본이 생길 수 있어요."),
      ];
    }
    if (st.last && !st.last.ok && st.last.halt === "mass_delete") {
      return [
        h("div", { class: "set-halt", role: "alert", text: "이 PC 에서 파일이 한꺼번에 사라져 동기화를 멈췄어요. 서버와 다른 기기의 할 일은 아직 그대로예요." }),
        hint("폴더가 잠시 안 닿는 것이면 닿게 한 뒤 [지금 동기화] 를 누르세요(저절로 이어집니다). 정말 지운 것이면 아래 단추를 한 번 누르세요 — 그 한 번만 다른 기기에서도 지워집니다."),
        line("", btn("지운 것이 맞아요 — 올리기", confirmDeletes, { cls: "halt-ok" })),
      ];
    }
    return [];
  }

  function draw() {
    if (st.designer) { // 디자이너가 이 PC 의 동기화를 맡고 있다(R0739 4b) — 같은 자료 폴더를 엔진 둘이 맞추지 않게 연결·맞춤 없이 안내만
      body.replaceChildren(h("div", { class: "set-halt", role: "status", text: "디자이너가 동기화해요" }), hint(st.designer_note || ""));
      if (st.configured) body.append(line("", btn("옛 연결 끊기", disconnect)), msg.el);
      return;
    }
    if (!st.configured) {
      body.replaceChildren(
        hint("할 일을 내 서버 PC의 동기화 서버와 맞춰, 다른 PC·폰에서도 같은 할 일을 봅니다. 서버에는 암호문만 올라가고(동기화 암호는 서버로 가지 않음) 이 PC 에는 암호가 저장되지 않습니다. 서버에 닿을 수 없는 곳(회사 PC 등)에는 연결하지 않아도 됩니다."),
        heading("서버 PC에 연결"),
        url.el, code.el, pw.el, dev.el,
        hint("등록 코드는 서버 PC에서 받습니다(5분 안에 한 번만 쓸 수 있음). 처음 연결하면 동기화가 만들어지고 지금 정한 암호가 동기화 암호가 됩니다 — 잊으면 되찾을 수 없습니다."),
        line("", btn("연결", connect, { pri: true })),
        msg.el);
      return;
    }
    const auto = check("자동 동기화(1분마다·시작 직후)", st.auto, (on) => setAuto(on, auto.input));
    body.replaceChildren(
      hint("이 PC 의 할 일이 서버 PC의 동기화 서버와 맞춰집니다. 두 기기에서 같은 항목의 같은 칸을 고치면 나중에 고친 쪽이 서고, 진 쪽은 '(충돌 …)' 제목의 새 할 일로 남습니다(보드 설정 같은 단일 파일은 이 PC 의 동기화 폴더 안 conflicts 폴더에 파일로 남습니다) — 아무것도 말없이 사라지지 않습니다."),
      heading("연결됨"),
      line("서버", h("span", { class: "set-what", text: st.url })),
      line("이 기기", h("span", { class: "set-what", text: st.name })),
      auto.el,
      h("div", { class: "set-what", role: "status", text: "마지막: " + lastText(st.last) }),
      ...haltBlock(),
      line("", btn("지금 동기화", now, { pri: true }), btn("연결 끊기", disconnect)),
      msg.el);
  }
  draw();
  const off = await listen("todosync:changed", async () => {
    if (busy) return;
    try { st = await invoke("todosync_status"); draw(); } catch { /* 설정 창이 닫히는 중 */ }
  });
  return { el: body, destroy: () => { if (off) off(); } };
}
