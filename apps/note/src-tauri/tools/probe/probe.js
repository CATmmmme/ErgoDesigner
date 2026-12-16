// 실제 앱 코드(TauriVault.htmlUrl·htmlView)로 .html 을 그려 보고, 문서 안 스크립트가 보낸 결과·요청 기록을 Rust 쪽 보고 파일에 남긴다(scripts/html_probe.sh).
import { TauriVault } from "./js/vault-tauri.js";
import { htmlView } from "./js/fileview.js";

const T = window.__TAURI__, inv = (c, a) => T.core.invoke(c, a);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const say = (k, v) => inv("probe_report", { text: k + " " + (typeof v === "string" ? v : JSON.stringify(v)) });
const args = await inv("probe_args");
Object.assign(document.body.style, { margin: "0", height: "100vh", display: "flex", flexDirection: "column" });
await say("env", { ua: navigator.userAgent, tauri: typeof T, invoke: typeof T.core.invoke });
window.addEventListener("message", (e) => { say("message", { origin: e.origin, data: e.data }); });

const vault = new TauriVault({ id: "probe", path: args.vault, name: "probe" });
const mount = (path) => {
  const v = htmlView({ path, url: (scripts) => vault.htmlUrl(path, { scripts }), openExternal: null });
  document.body.replaceChildren(v.el);
  return v;
};
const frameInfo = () => { const f = document.querySelector("iframe.fv-html"); return f ? { sandbox: f.getAttribute("sandbox"), src: f.src, loads: f.dataset.loads || "" } : null; };

// 1) 스크립트 끔(기본은 켜짐이라 스위치를 눌러 끈다): 인라인 <style>·style 속성이 먹어야만 불러지는 배경 그림 요청이 REQ 에 남는다. 스크립트가 돌면 LEAK 가 남는다.
let v = mount("보고서/표본.html");
document.querySelector(".fv-html-wrap input.switch").click();
await sleep(2500);
await say("phase1-scripts-off", frameInfo());
// 2) 스크립트 다시 켬: 문서가 격리 결과를 postMessage 로 보낸다
document.querySelector(".fv-html-wrap input.switch").click();
await sleep(4000);
await say("phase2-scripts-on", frameInfo());
v.destroy();
// 3) 스스로 이동하려는 문서(스크립트 기본 켬): 바깥 주소 → 다른 파일. 틀이 바뀔 때마다 부모가 되돌려 그리는지(navLoaded 메시지 횟수)·알림이 뜨는지
v = mount("보고서/이동.html");
await sleep(6000);
await say("phase3-nav", { frame: frameInfo(), toasts: [...document.querySelectorAll(".toasts .toast")].map((e) => e.textContent) });
await say("done", "ok");
await inv("probe_exit");
