// 탭 새 창(원본 ui/float_window.py, 1.1.0) — 본 창의 탭 하나를 따로 떠 있는 창으로. 같은 `web/js/tools/<키>.js` 를 다시 불러 `ctx` 약속 그대로 세운다.
// 창 제목 = 탭 이름 — ErgoHub. 본 창은 그 탭을 저장·닫고 자리표시로 두었다가(web/js/float/main.js) 이 창이 닫히면 본문을 새로 만든다(저장한 내용을 다시 읽는다).
// 닫기(창 단추·Alt+F4·본 창 종료)는 탭이 등록한 종료 훅(저장)을 돈 뒤에야 끝낸다 — 저장하지 못하면 [그래도 닫기] 로 묻는다.
import { h } from "../dom.js";
import { invoke } from "../api.js";
import { S } from "../state.js";
import { confirmBox } from "../dialog.js";
import { runExitHooks, runSaveHooks } from "../exit.js";
import { buildTool } from "../tools/index.js";
import { watchSettingsChanged } from "../settingschanged.js";
import { makeCtx } from "../tools/ctx.js";
import { bootFloat, buildFrame, floatHead, listen, ontopButton, resizeGrip, say, showWindow, windowButtons } from "./common.js";

/** 닫기 때 저장 훅을 기다리는 상한(ms) — 앱 쪽 20초 안전장치(`CLOSE_WAIT_SEC`)는 이 창이 응답(`float_close_ack`)한 뒤엔 멈추므로 화면이 따로 끊는다 */
const CLOSE_HOOKS_MS = 10000;

async function main() {
  const i = await bootFloat();
  const id = i.key;
  const meta = i.view.ws.instances[id];
  const tool = S.info.tools.find((t) => t.key === meta.tool);
  const name = i.view.labels[id] || id;
  // 도구가 ctx 로 읽는 작업 공간 모양 — 이 창에서는 그 탭 하나가 늘 앞에 있다(ctx.visible)
  S.view = { ws: { ...i.view.ws, panes: { left: [id], right: [] }, active: { left: id, right: null }, focus: "left", split: { on: false, ratio: 0.5 }, instances: { [id]: meta } }, labels: { [id]: name }, presets: [] };
  const top = ontopButton(i.payload.ontop, (on) => invoke("float_set_ontop", { on }), "맨 위에 고정됨 — 누르면 풀기", "맨 위에 고정 — 이 창을 다른 창보다 늘 위에 둡니다");
  const head = floatHead(`${name} — ${i.app}`, top.el, windowButtons());
  const host = h("div", { class: "tool-host", "data-id": id });
  buildFrame(head.el, h("main", { class: "stage" }, host));
  document.body.append(resizeGrip());
  const ctx = makeCtx(id, tool, meta.num);
  const inst = buildTool(host, ctx);

  // 닫기 요청(앱 쪽이 보낸다) — 저장 훅을 돈 뒤 닫는다. 응답했음을 먼저 알려 앱 쪽 20초 안전장치를 멈춘다
  let closing = false;
  await listen("float:close-request", async (p) => {
    if (p.label !== i.label || closing) return;
    closing = true;
    try {
      await invoke("float_close_ack");
      // 저장 훅이 멈춰도 닫기가 영영 막히지 않게 상한을 둔다 — 넘으면 저장 못 한 것으로 보고 [그래도 닫기] 로 묻는다(R0748 결함 찾기 2회차 1)
      const failed = await Promise.race([runExitHooks(), new Promise((res) => setTimeout(() => res([`저장이 ${CLOSE_HOOKS_MS / 1000}초 안에 끝나지 않았습니다`]), CLOSE_HOOKS_MS))]);
      if (failed.length && !(await confirmBox("저장하지 못한 것이 있습니다", `${failed.join("\n")}\n\n그래도 닫으면 이 내용은 사라집니다.`, "그래도 닫기"))) {
        say("닫기를 취소했습니다", "warn");
        return;
      }
      (await inst)?.dispose?.();
      ctx.dispose();
      await invoke("float_close_me");
    } finally { closing = false; }
  });
  // 알람 [열기]·찾기·`ergo://hub/task/…` — 할 일 관리 탭이 이 창에 있을 때 그 할 일을 편집한다(web/js/float/main.js `openTask`·`openHubLink`, Rust `float_task_edit`). `find` 는 찾기 탭의 검색어(첫 일치를 짚는다)
  await listen("float:action", async (p) => { if (p.action === "edit_task" && p.key === id) (await inst)?.editTask?.(p.id, { find: p.find || "" }); });
  // 껍데기가 허브 설정을 바꿨다 — 본 화면과 같이 받는다(안 받으면 이 창의 낡은 메모리 설정이 다음 저장 때 바뀐 값을 되돌린다, §14.1 4번)
  await watchSettingsChanged(async () => { const n = await invoke("float_info"); return { font_scale: n.font_scale, mem: n.mem }; });
  // 저장 요청(`float:flush` — 본 창이 끝나기 전·이 탭이 본 창에서 닫히기 전) — 이 창이 들어 있을 때만 답하고, 끝났음(또는 실패 글)을 그 요청 번호(`id`)로 답한다. 실패 글은 부른 쪽(`float_flush_all`)의 오류가 된다
  // `save_only` — 본 화면이 껍데기 종료 준비 단계(저장만, 취소될 수 있다)라면 저장 훅만 돌린다. 확정 단계·단독판 종료·탭 닫기는 전부(R0748)
  await listen("float:flush", async (p) => {
    if (!p || !Array.isArray(p.labels) || !p.labels.includes(i.label)) return;
    const failed = await (p.save_only ? runSaveHooks() : runExitHooks());
    await invoke("float_flush_done", { id: p.id, error: failed.join("\n") || null });
  });
  await showWindow();
}

main().catch(async (e) => {
  document.body.textContent = `새 창을 열지 못했습니다 — ${e}`;
  document.body.style.padding = "24px";
  try { await invoke("float_ready"); } catch { /* 창이 안 뜨면 앱 쪽 안전장치(3초)가 보인다 */ }
});
