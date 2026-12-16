// 복구 후보 알림·비교 창. 글은 기존 줄 비교기를 쓰고, 경로·본문은 모두 textContent 로 표시한다.
import { h, dialog, toast, fmtBytes, fmtTime } from "../ui.js";
import { diffLines, splitLines } from "../diff.js";
import { inspectRecovery, discardRecovery } from "../recovery.js";

function textOf(bytes, partial = false) {
  if (!bytes) return null;
  try {
    const text = new TextDecoder("utf-8", { fatal: true }).decode(bytes, { stream: partial });
    return /[\u0000-\u0008\u000b\u000c\u000e-\u001f]/.test(text) ? null : text;
  } catch { return null; }
}

export function recoveryUI({ vault, active, beforeRestore, afterRestore }) {
  let notice = null, finish = null, disposed = false, showing = false, offered = false;
  const alive = () => !disposed && active();
  const clearNotice = () => { notice?.remove(); notice = null; };
  const candidates = () => vault.recoveryCandidates();
  const show = async () => {
    if (!alive() || showing) return;
    offered = true;
    showing = true;
    try {
      const list = await candidates();
      if (!alive()) return;
      clearNotice();
      if (!list.length) { toast("복구 후보가 없어요."); return; }
      const body = h("div", { class: "recovery-list" }, h("p", { text: "끊긴 저장의 임시본이에요. 비교하고 복구하거나 휴지통으로 옮길 수 있어요. 나중에 닫아도 그대로 남아요." }));
      for (const c of list) {
        const target = h("input", { class: "input", "aria-label": "복구 대상 경로", value: c.targetPath || "", placeholder: "잘린 원래 파일 이름을 포함한 경로" });
        if (c.targetPath) target.readOnly = true;
        const details = h("div", { class: "recovery-preview", "aria-live": "polite" });
        const message = h("p", { class: "recovery-result", role: "status" });
        let snapshot = null, busy = false, seq = 0, choice = null;
        // 대상이 바뀌면 요청 번호를 올린다 — 늦게 끝난 비교는 번호·경로가 같을 때만 채택
        const reset = () => { seq++; snapshot = null; restore.disabled = true; details.replaceChildren(); };
        const compare = h("button", { class: "btn", type: "button", text: "비교" });
        const restore = h("button", { class: "btn primary", type: "button", text: "복구", disabled: true });
        const discard = h("button", { class: "btn danger", type: "button", text: "버리기" });
        const card = h("section", { class: "recovery-item", "aria-label": c.targetPath || c.tempPath },
          h("h3", { text: c.targetPath || "원래 이름 확인 필요" }),
          h("p", { class: "recovery-path", text: c.tempPath }),
          h("p", { text: `임시본 · ${fmtTime(c.mtime)} · ${fmtBytes(c.size)}` }),
          h("label", { class: "field" }, h("span", { text: "대상 경로" }), target),
          details, h("div", { class: "recovery-actions" }, compare, restore, discard), message);
        if (c.targetPaths.length > 1) {
          choice = h("select", { class: "input", "aria-label": "같은 앞부분의 대상 선택" }, h("option", { value: "", text: "복구할 파일을 고르세요" }), c.targetPaths.map((p) => h("option", { value: p, text: p })));
          choice.addEventListener("change", () => { target.value = choice.value; reset(); });
          target.readOnly = true;
          card.insertBefore(choice, details);
        } else if (!c.targetPath) {
          target.addEventListener("input", reset);
          details.append(h("p", { text: "임시 이름은 80자에서 잘렸어요. 같은 폴더의 원래 파일 이름을 입력하고 비교해 주세요." }));
        }
        const lock = (on) => { busy = on; compare.disabled = discard.disabled = target.disabled = on; if (choice) choice.disabled = on; restore.disabled = on || !snapshot; };
        compare.addEventListener("click", async () => {
          if (busy || !alive()) return;
          lock(true); snapshot = null; message.textContent = "";
          const id = ++seq, path = target.value;
          try {
            const snap = await inspectRecovery(vault, c, path);
            if (id !== seq || target.value !== path) return;
            snapshot = snap;
            details.replaceChildren(h("p", { text: snapshot.target ? `현재 대상 · ${fmtTime(snapshot.target.stat.mtime)} · ${fmtBytes(snapshot.target.stat.size)}` : "현재 대상 없음 · 새 파일로 복구해요." }));
            const a = snapshot.target ? textOf(snapshot.target.preview, !snapshot.target.bytes) : "", b = textOf(snapshot.temp.preview, !snapshot.temp.bytes);
            if (a !== null && b !== null) {
              const limit = 64000;
              details.append(h("p", { text: "− 현재 대상 / + 임시본 · 왼쪽은 현재 줄, 오른쪽은 복구 줄 번호" }));
              const diff = h("pre", { class: "recovery-diff", tabindex: "0", "aria-label": "줄 비교" });
              for (const op of diffLines(splitLines(a.slice(0, limit)), splitLines(b.slice(0, limit)))) {
                diff.append(h("div", { class: "recovery-line " + op.type, text: `${op.a < 0 ? "" : op.a + 1}\t${op.b < 0 ? "" : op.b + 1}\t${op.type === "add" ? "+" : op.type === "del" ? "−" : " "} ${op.line}` }));
              }
              details.append(diff);
              if (a.length > limit || b.length > limit || !snapshot.temp.bytes || snapshot.target && !snapshot.target.bytes) details.append(h("p", { text: "긴 글은 앞 64,000자만 비교해요. 복구는 파일 전체를 저장해요." }));
            } else details.append(h("p", { text: "글로 읽을 수 없는 파일이에요. 크기와 수정 시각을 확인해 주세요." }));
          } catch (e) { if (id === seq) message.textContent = e.message; }
          finally { lock(false); }
        });
        const act = async (recover) => {
          if (busy || !alive() || (recover && !snapshot)) return;
          lock(true);
          try {
            if (recover) {
              await beforeRestore(snapshot.targetPath);
              if (!alive()) return;
              const result = await vault.recoverTemp(c, snapshot);
              if (alive()) await afterRestore(result.path);
              message.textContent = "복구했어요. 옛 대상과 임시본은 .trash에 있어요.";
            } else {
              await discardRecovery(vault, c, snapshot);
              message.textContent = "임시본을 .trash로 옮겼어요.";
            }
            compare.disabled = restore.disabled = discard.disabled = target.disabled = true;
            card.dataset.resolved = "true";
          } catch (e) { message.textContent = e.message; lock(false); }
        };
        restore.addEventListener("click", () => act(true));
        discard.addEventListener("click", () => act(false));
        body.append(card);
      }
      await dialog({ title: "복구 후보", className: "recovery", body, buttons: [{ label: "나중에", value: null }], onOpen: (_box, close) => { finish = close; } });
    } catch (e) { if (alive()) toast("복구 후보를 읽지 못했어요: " + e.message, "err"); }
    finally { finish = null; showing = false; }
  };
  return {
    show,
    async start() {
      // 같은 바이트 정리가 끝난 뒤 찾지만, 부른 쪽의 볼트 열기는 기다리지 않는다.
      try { await vault.dropSameTemps(); } catch { /* 읽을 수 있는 후보는 계속 찾음 */ }
      try {
        const list = await candidates();
        if (!alive() || offered || !list.length) return;
        notice = h("div", { class: "toast warn recovery-notice", role: "status" },
          h("span", { text: `복구 후보 ${list.length}개가 있어요.` }),
          h("button", { class: "btn", type: "button", text: "복구 후보 보기", on: { click: show } }),
          h("button", { class: "btn", type: "button", text: "나중에", on: { click: clearNotice } }));
        document.body.append(notice);
      } catch (e) { if (alive()) toast("복구 후보를 읽지 못했어요: " + e.message, "err"); }
    },
    dispose() { disposed = true; clearNotice(); finish?.(null); },
  };
}
