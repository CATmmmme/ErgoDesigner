// 알림 — 결과·경고·오류는 orca-ui 공용 토스트(오른쪽 아래, 한 번에 하나·5초·오류는 닫을 때까지·놓친 것은 기록, vendor/toast.js)로 낸다(R0721, 사용자 2026-12-02 "알림은 다섯 탭 하나로").
// 맨 아래 상태 줄은 늘 보이는 자리라 알림이 아니다 — '…중…' 처럼 지금 하는 일을 적고, 1초가 지나도 안 끝났을 때만 보이고(1초 미만 기다림에는 표시 없음), 결과 알림이 나오면 '준비' 로 돌아간다.
import { h } from "./dom.js";
import { DRAG } from "./windrag.js";
import { toast } from "../vendor/toast.js";

const WAIT_MS = 1000;      // 이 시간 안에 끝나면 '…중…' 글을 보이지 않는다
const STALE_MS = 30000;    // 끝났다는 알림이 없어도 이 시간 뒤엔 '준비' 로 돌아간다
const BURST_MS = 1500;     // 같은 알림이 이 시간 안에 다시 오면 한 번만 낸다(줄 서기가 길어지지 않게)

let msg = null, waitTimer = 0, staleTimer = 0, burst = { key: "", at: 0 };

export function buildStatus(extra) {
  msg = h("span", { class: "msg", text: "준비", role: "status" });
  return h("footer", { class: "status", ...DRAG }, msg, h("span", { class: "grow", ...DRAG }), extra ? h("em", { text: extra }) : null);
}

const idle = () => { clearTimeout(waitTimer); clearTimeout(staleTimer); waitTimer = staleTimer = 0; if (msg) msg.textContent = "준비"; };
const LEVEL = { ok: "ok", warn: "warn", error: "error" };

/** 떠 있는 창(시계·회의)을 다른 프로세스가 맡고 있어 못 띄웠을 때 Rust(`float::require_owner`)가 돌려주는 글의 끝맺음 — 실패가 아니라 기다림이라 "못했습니다 —" 접두 없이 그대로 알린다 */
export const OWNER_WAIT = "넘겨받으면 떠요";
/** 떠 있는 창 명령의 오류를 알린다 — 주인이 아니라 기다리는 경우는 경고 그대로, 나머지는 `접두 — 오류` */
export function floatFail(prefix, e) {
  const t = String(e);
  if (t.includes(OWNER_WAIT)) say(t, "warn"); else say(`${prefix} — ${t}`, "error");
}

/** level: "" | ok | warn | error. 끝이 '…' 인 글(지금 하는 일)은 상태 줄에, 나머지는 토스트로 */
export function say(text, level = "") {
  text = String(text);
  if (!level && /(…|\.\.\.)$/.test(text.trim())) {
    clearTimeout(waitTimer); clearTimeout(staleTimer);
    waitTimer = setTimeout(() => { if (msg) msg.textContent = text; staleTimer = setTimeout(idle, STALE_MS); }, WAIT_MS);
    return;
  }
  idle();
  const key = level + "\n" + text, now = Date.now();
  if (burst.key === key && now - burst.at < BURST_MS) return;
  burst = { key, at: now };
  toast(text, { level: LEVEL[level] || "info" });
}
