// 폰 웹뷰의 fs 명령이 URL 꼴 경로(`file://`·`content://`)·`..` 로 볼트 밖(동기화 열쇠·설정)을 읽고 쓰지 못하는지 본다(R0748 폰 결함 찾기 1회차 높음 — tauri-plugin-fs 2.7.1 모바일 `resolve_file` 의 URL 갈래가 scope 를 건너뛰던 것, vendor/tauri-plugin-fs/ODYSSEY-PATCH.md).
// 에뮬레이터(또는 usb 로 연결한 디버그 APK 폰)에서 앱을 띄워 둔 채:   node test/phone_fs_check.mjs      (adb 가 PATH 에 있어야 한다)
// 본다: ① `state/sync` 의 가짜 열쇠 파일을 경로·`file://`·`file://…/../`·`content://` 로 읽기(read_file·stat·open) 모두 거절 ② 같은 파일에 쓰기(write_file)도 거절하고 내용이 그대로 ③ 볼트 안 파일은 경로 글로 읽고 쓸 수 있다(노트 볼트가 그대로 돈다).
// 시험 파일은 `run-as` 로 앱 안에 만들고 끝에 비운다(앱 폴더 안이라 다른 곳은 건드리지 않는다). 디버그 APK 만 `run-as` 가 된다.
import { execFileSync } from "node:child_process";
import assert from "node:assert/strict";

const APP = "app.ergo.designer";
const DATA = `/data/user/0/${APP}`;
const sh = (cmd) => execFileSync("adb", ["shell", cmd], { encoding: "utf8" });
const runAs = (cmd) => sh(`run-as ${APP} sh -c '${cmd}'`);

const SECRET = `${DATA}/state/sync/zz-fs-check.json`;
const VAULT_FILE = `${DATA}/vault/zz-fs-check.txt`;
runAs("mkdir -p state/sync vault && printf SECRETDUMMY > state/sync/zz-fs-check.json && printf VAULTOK > vault/zz-fs-check.txt");

// CDP 로 앱 웹뷰(phone.html)에서 식을 평가한다
const pid = sh(`pidof ${APP}`).trim();
const port = 9477;
execFileSync("adb", ["forward", `tcp:${port}`, `localabstract:webview_devtools_remote_${pid}`]);
let ws;
try {
  const pages = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
  ws = new WebSocket(pages.find((p) => p.type === "page").webSocketDebuggerUrl);
  await new Promise((r) => (ws.onopen = r));
  let n = 0;
  const waits = new Map();
  ws.onmessage = (m) => { const d = JSON.parse(m.data); if (waits.has(d.id)) { waits.get(d.id)(d); waits.delete(d.id); } };
  const evalIn = (expression) => new Promise((r) => { const id = ++n; waits.set(id, r); ws.send(JSON.stringify({ id, method: "Runtime.evaluate", params: { expression, awaitPromise: true, returnByValue: true } })); }).then((d) => d.result?.result?.value);

  // 웹이 보내는 세 가지 꼴 — 읽기(read_file)·상태(stat)·열기(open), 쓰기(write_file: 본문 + 경로 머리글)
  const probe = (kind, path) => evalIn(`(async()=>{const I=window.__TAURI_INTERNALS__;try{
    if(${JSON.stringify(kind)}==="read"){const b=await I.invoke("plugin:fs|read_file",{path:${JSON.stringify(path)}});return "OK:"+new TextDecoder().decode(new Uint8Array(b))}
    if(${JSON.stringify(kind)}==="stat"){const s=await I.invoke("plugin:fs|stat",{path:${JSON.stringify(path)}});return "OK:"+JSON.stringify(s)}
    if(${JSON.stringify(kind)}==="open"){const r=await I.invoke("plugin:fs|open",{path:${JSON.stringify(path)},options:{read:true}});return "OK:"+r}
    await I.invoke("plugin:fs|write_file",new TextEncoder().encode("OVERWRITTEN"),{headers:{path:encodeURIComponent(${JSON.stringify(path)}),options:"{}"}});return "OK:wrote"
  }catch(e){return "ERR:"+String(e).slice(0,80)}})()`);

  const bad = [
    ["경로 글(볼트 밖)", SECRET],
    ["file://", `file://${SECRET}`],
    ["file:// /data/data", `file:///data/data/${APP}/state/sync/zz-fs-check.json`],
    ["file:// 볼트/..", `file://${DATA}/vault/../state/sync/zz-fs-check.json`],
    ["경로 글 볼트/..", `${DATA}/vault/../state/sync/zz-fs-check.json`],
    ["content://", "content://com.android.externalstorage.documents/document/primary%3ADownload%2Fx.md"],
  ];
  let cases = 0;
  for (const [name, path] of bad) {
    for (const kind of ["read", "stat", "open", "write"]) {
      const r = await probe(kind, path);
      assert.ok(String(r).startsWith("ERR:"), `${kind} ${name} 이 거절돼야 한다: ${r}`);
      assert.ok(!String(r).includes("SECRETDUMMY"), `${kind} ${name} 이 열쇠 내용을 돌려줬다`);
      cases++;
    }
    console.log("ok 거절 —", name);
  }
  assert.equal(runAs("cat state/sync/zz-fs-check.json").trim(), "SECRETDUMMY", "거절한 쓰기가 파일을 바꿨다");
  const vault = await probe("read", VAULT_FILE);
  assert.equal(vault, "OK:VAULTOK", `볼트 안 파일은 경로 글로 읽혀야 한다: ${vault}`);
  console.log("ok 볼트 안 경로 글 읽기");
  cases++;
  const wrote = await probe("write", VAULT_FILE); // 노트 볼트가 하는 일 — 볼트 안 파일에 경로 글로 쓰기
  assert.equal(wrote, "OK:wrote", `볼트 안 파일에는 경로 글로 쓸 수 있어야 한다: ${wrote}`);
  assert.equal(await probe("read", VAULT_FILE), "OK:OVERWRITTEN");
  console.log("ok 볼트 안 경로 글 쓰기·되읽기");
  cases++;
  console.log(`통과 ${cases}건`);
} finally {
  try { ws?.close(); } catch {}
  try { execFileSync("adb", ["forward", "--remove", `tcp:${port}`]); } catch {}
  try { runAs(": > state/sync/zz-fs-check.json; : > vault/zz-fs-check.txt"); } catch {}
}
