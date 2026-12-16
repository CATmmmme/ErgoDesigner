// `.md` 파일 열기(R0672, 사용자 2026-11-24): 볼트 안 경로는 볼트를 안 바꾸고 그 노트만, 볼트 밖은 그 폴더를 볼트로, 알고 있는 볼트가 품으면 그 볼트,
// 저장 실패면 안 바뀜, 잇단 경로는 한 번에 하나씩, 화면이 준비되기 전에 온 경로는 줄에 남았다가 넘어옴.
// 아직 볼트로 연 적 없는 새 폴더는 열기 전에 한 번 묻는다(사용자 2026-11-24 '새 폴더는 열기 전에 묻기') — 아니오면 폴더 범위 허용·볼트 전환 모두 없음.
// 실제 모듈(ui/openfiles.js)과 실제 색인(VaultIndex)을 쓰고 앱의 볼트 전환·탭 열기만 대역으로 둔다. 출력에는 경로·개수만(글 내용 없음).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";
const read = (p) => readFileSync(new URL("../../" + p, import.meta.url), "utf8");
const O = await import(web("ui/openfiles.js"));
const { VaultIndex } = await import(web("vaultindex.js"));

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const tick = () => sleep(0);

/** 가짜 앱: 지금 볼트(meta)와 그 볼트의 파일 목록(실제 VaultIndex), 호출 기록 */
function fakeApp({ meta = null, files = [], known = [], flushOk = true, slowOpen = 0, declineOpen = false, answer = true } = {}) {
  const log = [];
  const asks = []; // 확인 창에 뜬 {title, text, ok}
  const toasts = [];
  const filesOf = {}; // 볼트 경로 → 그 안의 파일(상대 경로) — 열면 색인이 이것으로 바뀐다
  const S = { vault: meta ? {} : null, meta, index: new VaultIndex() };
  S.index.setFiles(files.map((path) => ({ path, kind: "file", mtime: 1, size: 1 })));
  const app = {
    log, toasts, asks, S, filesOf, flushOk,
    deps: {
      tauri: true,
      current: () => (S.vault ? S.meta : null),
      known: async () => known,
      confirm: async (title, text, ok) => { log.push("ask"); asks.push({ title, text, ok }); return typeof answer === "function" ? answer(asks.length) : answer; },
      whenIdle: async () => {},
      flush: async () => { log.push("flush"); return app.flushOk; },
      allowFolder: async (file, folder) => { log.push(["allow", folder]); },
      openVault: async (m) => {
        log.push(["vault+", m.path]);
        if (declineOpen) return false;
        if (slowOpen) await sleep(slowOpen);
        S.vault = {}; S.meta = m;
        S.index = new VaultIndex();
        S.index.setFiles((filesOf[m.path] || []).map((path) => ({ path, kind: "file", mtime: 1, size: 1 })));
        log.push(["vault-", m.path]);
      },
      hasNote: (rel) => S.index.files.has(rel),
      refresh: async () => { log.push("refresh"); },
      openNote: async (rel) => { log.push(["note", rel]); },
      toast: (msg, kind) => toasts.push([kind, msg]),
    },
  };
  return app;
}
const vaultOf = (path, extra = {}) => ({ id: "v-" + path, name: path.split("/").pop(), kind: "tauri", path, ...extra });

test("경로 계산: 볼트 안 상대 경로·바로 윗 폴더(윈도·유닉스 구분자, 대소문자 무시)", () => {
  assert.equal(O.relInFolder("/home/u/vault", "/home/u/vault/a/b.md"), "a/b.md");
  assert.equal(O.relInFolder("/home/u/vault/", "/home/u/vault/b.md"), "b.md");
  assert.equal(O.relInFolder("C:\\Users\\u\\Notes", "c:\\users\\u\\notes\\sub\\n.md"), "sub/n.md");
  assert.equal(O.relInFolder("/home/u/vault", "/home/u/vault2/b.md"), null); // 이름만 같은 앞부분은 안
  assert.equal(O.relInFolder("/home/u/vault", "/home/u/vault"), null);
  assert.equal(O.relInFolder("C:\\", "C:\\n.md"), "n.md");
  assert.equal(O.folderOf("/home/u/x/n.md"), "/home/u/x");
  assert.equal(O.folderOf("C:\\Users\\u\\n.md"), "C:\\Users\\u");
  assert.equal(O.folderOf("C:\\n.md"), "C:\\"); // 드라이브 뿌리는 뿌리 꼴로
  assert.equal(O.folderOf("/n.md"), "/");
});

test("알고 있는 볼트가 품으면 가장 깊은 것, 폴더 아닌 볼트·품지 않는 볼트는 뺌", () => {
  const known = [vaultOf("/home/u"), vaultOf("/home/u/notes"), vaultOf("/home/u/notes/deep/er"), { id: "i", name: "브", kind: "idb" }, vaultOf("/home/u/other")];
  assert.equal(O.pickVault(known, "/home/u/notes/deep/x.md").path, "/home/u/notes");
  assert.equal(O.pickVault(known, "/home/u/notes/deep/er/x.md").path, "/home/u/notes/deep/er");
  assert.equal(O.pickVault(known, "/tmp/x.md"), null);
});

test("볼트 안 경로: 볼트를 바꾸지 않고 그 노트만 연다(저장도 밀지 않음)", async () => {
  const a = fakeApp({ meta: vaultOf("/v"), files: ["n.md", "sub/m.md"] });
  await O.createOpenFiles(a.deps).open(["/v/sub/m.md"]);
  assert.deepEqual(a.log, [["note", "sub/m.md"]]);
  assert.deepEqual(a.toasts, []);
  assert.equal(a.S.meta.path, "/v");
});

test("볼트 안인데 색인에 아직 없으면 목록을 다시 읽은 뒤 열고, 그래도 없으면 알림만", async () => {
  const a = fakeApp({ meta: vaultOf("/v"), files: [] });
  a.deps.refresh = async () => { a.log.push("refresh"); a.S.index.setFiles([{ path: "new.md", kind: "file", mtime: 1, size: 1 }]); };
  await O.createOpenFiles(a.deps).open(["/v/new.md", "/v/.git/x.md"]);
  assert.deepEqual(a.log, ["refresh", ["note", "new.md"], "refresh"]);
  assert.equal(a.toasts.length, 1);
  assert.equal(a.toasts[0][0], "warn");
});

test("볼트 밖 경로: 저장을 밀어낸 뒤 그 파일이 든 폴더를 폴더 볼트로 열고 그 노트를 연다", async () => {
  const a = fakeApp({ meta: vaultOf("/v"), files: ["n.md"] });
  a.filesOf["/other/dir"] = ["x.md", "y.md"];
  await O.createOpenFiles(a.deps).open(["/other/dir/y.md"]);
  assert.deepEqual(a.log, ["ask", "flush", ["allow", "/other/dir"], ["vault+", "/other/dir"], ["vault-", "/other/dir"], ["note", "y.md"]]);
  assert.equal(a.S.meta.kind, "tauri");
  assert.equal(a.S.meta.name, "dir"); // '폴더 열기'가 만드는 볼트 정보와 같은 꼴(이름 = 폴더 이름)
  assert.deepEqual(a.toasts, []);
});

test("볼트가 아직 없는 시작 화면에서도 같다(밀어낼 저장 없음)", async () => {
  const a = fakeApp({ meta: null });
  a.filesOf["/d"] = ["z.md"];
  await O.createOpenFiles(a.deps).open(["/d/z.md"]);
  assert.deepEqual(a.log, ["ask", ["allow", "/d"], ["vault+", "/d"], ["vault-", "/d"], ["note", "z.md"]]);
});

test("알고 있는(최근) 폴더 볼트가 파일을 품으면 윗 폴더 대신 그 볼트(가장 깊은 것)를 연다", async () => {
  const known = [vaultOf("/home/u"), vaultOf("/home/u/notes", { id: "keep" })];
  const a = fakeApp({ meta: vaultOf("/v"), known });
  a.filesOf["/home/u/notes"] = ["deep/x.md"];
  await O.createOpenFiles(a.deps).open(["/home/u/notes/deep/x.md"]);
  assert.deepEqual(a.log, ["flush", ["allow", "/home/u/notes"], ["vault+", "/home/u/notes"], ["vault-", "/home/u/notes"], ["note", "deep/x.md"]]); // 아는 볼트라 확인 없음
  assert.equal(a.S.meta.id, "keep"); // 최근 목록의 그 볼트 정보 그대로(새로 만들지 않음)
});

test("저장이 안 되면 볼트를 바꾸지 않고 알림 한 줄", async () => {
  const a = fakeApp({ meta: vaultOf("/v"), files: ["n.md"], flushOk: false });
  await O.createOpenFiles(a.deps).open(["/other/y.md"]);
  assert.deepEqual(a.log, ["ask", "flush"]);
  assert.equal(a.S.meta.path, "/v");
  assert.equal(a.toasts.length, 1);
});

test("사용자가 바꾸지 않기로 하면(openVault 가 false) 노트를 열지 않고 알림도 없다", async () => {
  const a = fakeApp({ meta: vaultOf("/v"), declineOpen: true });
  await O.createOpenFiles(a.deps).open(["/other/y.md"]);
  assert.deepEqual(a.log, ["ask", "flush", ["allow", "/other"], ["vault+", "/other"]]);
  assert.deepEqual(a.toasts, []);
});

test("폴더를 못 여는 경우(범위 허용 거절·파일이 사라짐)는 알림 한 줄, 다음 경로는 이어서 처리", async () => {
  const a = fakeApp({ meta: vaultOf("/v"), files: ["n.md"] });
  a.deps.allowFolder = async (file) => { if (file.endsWith("gone.md")) throw new Error("파일을 찾지 못했어요"); };
  a.filesOf["/ok"] = ["k.md"];
  await O.createOpenFiles(a.deps).open(["/x/gone.md", "/ok/k.md"]);
  assert.equal(a.toasts.length, 1);
  assert.equal(a.toasts[0][0], "err");
  assert.match(a.toasts[0][1], /gone\.md/);
  assert.deepEqual(a.log.filter((e) => Array.isArray(e)), [["vault+", "/ok"], ["vault-", "/ok"], ["note", "k.md"]]);
});

test("설치형이 아니면 알림만 하고 아무것도 열지 않는다", async () => {
  const a = fakeApp({ meta: null });
  a.deps.tauri = false;
  await O.createOpenFiles(a.deps).open(["/d/z.md"]);
  assert.deepEqual(a.log, []);
  assert.equal(a.toasts.length, 1);
});

test("잇단 두 경로: 앞 볼트 전환이 끝난 뒤 다음을 처리한다(엉키지 않음) — 같은 폴더면 두 번째는 볼트 안 경로", async () => {
  const a = fakeApp({ meta: vaultOf("/v"), slowOpen: 20 });
  a.filesOf["/d"] = ["a.md", "b.md"];
  a.filesOf["/e"] = ["c.md"];
  const o = O.createOpenFiles(a.deps);
  const first = o.open(["/d/a.md", "/d/b.md"]);
  const second = o.open(["/e/c.md"]); // 첫 묶음이 도는 중에 또 도착
  await Promise.all([first, second]);
  assert.deepEqual(a.log, [
    "ask", "flush", ["allow", "/d"], ["vault+", "/d"], ["vault-", "/d"], ["note", "a.md"],
    ["note", "b.md"], // 이미 /d 볼트 — 바꾸지 않고 노트만
    "ask", "flush", ["allow", "/e"], ["vault+", "/e"], ["vault-", "/e"], ["note", "c.md"],
  ]);
});

test("새 폴더: 열기 전에 확인이 한 번 뜨고(저장 밀기보다 앞), 예면 연다 — 글에 폴더 경로·설정 폴더 안내", async () => {
  const a = fakeApp({ meta: vaultOf("/v"), files: ["n.md"] });
  a.filesOf["/new/dir"] = ["y.md"];
  await O.createOpenFiles(a.deps).open(["/new/dir/y.md"]);
  assert.equal(a.asks.length, 1);
  assert.equal(a.asks[0].title, "이 폴더를 볼트로 열까요?");
  assert.ok(a.asks[0].text.includes("/new/dir"), "폴더 경로가 글에 없음");
  assert.match(a.asks[0].text, /\.odyssey/);
  assert.equal(a.asks[0].ok, "열기");
  assert.deepEqual(a.log, ["ask", "flush", ["allow", "/new/dir"], ["vault+", "/new/dir"], ["vault-", "/new/dir"], ["note", "y.md"]]);
});

test("새 폴더에서 아니오: 폴더 범위 허용·볼트 전환·저장 밀기 모두 없고 지금 볼트 그대로, 알림 없음", async () => {
  const a = fakeApp({ meta: vaultOf("/v"), files: ["n.md"], answer: false });
  await O.createOpenFiles(a.deps).open(["/new/dir/y.md"]);
  assert.deepEqual(a.log, ["ask"]);
  assert.equal(a.S.meta.path, "/v");
  assert.deepEqual(a.toasts, []);
});

test("아는 볼트가 품은 파일·지금 볼트 안 파일은 확인이 0회", async () => {
  const a = fakeApp({ meta: vaultOf("/v"), files: ["n.md"], known: [vaultOf("/home/u/notes")] });
  a.filesOf["/home/u/notes"] = ["x.md"];
  await O.createOpenFiles(a.deps).open(["/v/n.md", "/home/u/notes/x.md"]);
  assert.equal(a.asks.length, 0);
  assert.deepEqual(a.log.filter((e) => Array.isArray(e)), [["note", "n.md"], ["allow", "/home/u/notes"], ["vault+", "/home/u/notes"], ["vault-", "/home/u/notes"], ["note", "x.md"]]);
});

test("같은 새 폴더의 파일 둘은 한 번만 묻는다(예면 둘째는 볼트 안, 아니오면 같은 묶음에서 건너뜀)", async () => {
  const yes = fakeApp({ meta: vaultOf("/v") });
  yes.filesOf["/new"] = ["a.md", "b.md"];
  await O.createOpenFiles(yes.deps).open(["/new/a.md", "/new/b.md"]);
  assert.equal(yes.asks.length, 1);
  assert.deepEqual(yes.log.filter((e) => Array.isArray(e) && e[0] === "note"), [["note", "a.md"], ["note", "b.md"]]);
  const no = fakeApp({ meta: vaultOf("/v"), answer: false });
  await O.createOpenFiles(no.deps).open(["/new/a.md", "/new/b.md", "/other/c.md"]);
  assert.equal(no.asks.length, 2); // 다른 새 폴더는 따로 묻는다
  assert.deepEqual(no.log, ["ask", "ask"]);
});

test("확인 창이 떠 있는 동안 온 다음 경로는 줄에서 기다린다(창이 겹치지 않음) — 다른 창이 열려 있으면 닫힐 때까지 기다린 뒤 묻는다", async () => {
  let release;
  const a = fakeApp({ meta: vaultOf("/v"), answer: () => new Promise((r) => { release = r; }) });
  a.filesOf["/p"] = ["a.md"];
  a.filesOf["/q"] = ["b.md"];
  const o = O.createOpenFiles(a.deps);
  const first = o.open(["/p/a.md"]);
  const second = o.open(["/q/b.md"]);
  await sleep(20);
  assert.equal(a.asks.length, 1); // 둘째 경로는 첫 확인이 끝나기 전엔 묻지 않는다
  release(true); await sleep(20);
  assert.equal(a.asks.length, 2);
  release(true);
  await Promise.all([first, second]);
  assert.deepEqual(a.log.filter((e) => Array.isArray(e) && e[0] === "note"), [["note", "a.md"], ["note", "b.md"]]);
  // 다른 창이 열려 있는 동안(whenIdle 이 안 풀림)에는 묻지 않는다
  const b = fakeApp({ meta: vaultOf("/v") });
  let idle; b.deps.whenIdle = () => new Promise((r) => { idle = r; });
  const p = O.createOpenFiles(b.deps).open(["/z/a.md"]);
  await sleep(20);
  assert.equal(b.asks.length, 0);
  idle(); await p;
  assert.equal(b.asks.length, 1);
});

/** 가짜 Tauri 창: 이벤트 귀·invoke 기록, Rust 줄(queue) */
function fakeTauri(queue) {
  const handlers = {};
  const invoked = [];
  const w = { __TAURI__: {
    event: { listen: async (name, fn) => { handlers[name] = fn; } },
    core: { invoke: async (cmd, args) => {
      invoked.push([cmd, args]);
      if (cmd === "open_files_take") return queue.splice(0);
      return null;
    } },
  } };
  return { w, handlers, invoked };
}
const appFor = (a) => ({ confirm: a.deps.confirm, isDialogOpen: () => false, S: a.S, tauriAvailable: () => true, kvAll: async () => [], flushAll: a.deps.flush, openVault: a.deps.openVault, openFile: (rel) => a.deps.openNote(rel), refreshFiles: a.deps.refresh, toast: a.deps.toast });

test("Tauri 가 아니면 잇지 않는다(null)", async () => {
  assert.equal(await O.startOpenFiles(undefined, {}), null);
  assert.equal(await O.startOpenFiles({}, {}), null);
});

test("화면 준비 전에 줄에 선 경로는 귀를 단 뒤 가져가 열고, 그 뒤 온 알림도 받는다", async () => {
  const queue = ["/d/a.md"]; // 첫 실행 인자·준비 전 둘째 실행
  const a = fakeApp({ meta: vaultOf("/v") });
  a.filesOf["/d"] = ["a.md", "b.md"];
  const f = fakeTauri(queue);
  await O.startOpenFiles(f.w, appFor(a));
  assert.ok(f.handlers["open-files"], "귀를 달지 않음");
  assert.deepEqual(a.log.filter((e) => Array.isArray(e) && e[0] === "note"), [["note", "a.md"]]);
  assert.deepEqual(queue, []);
  queue.push("/d/b.md"); // 둘째 실행이 또 옴 → Rust 가 "open-files" 를 보낸다
  await f.handlers["open-files"](); await tick();
  assert.deepEqual(a.log.filter((e) => Array.isArray(e) && e[0] === "note"), [["note", "a.md"], ["note", "b.md"]]);
  assert.deepEqual(f.invoked.filter(([c]) => c === "open_folder_allow").map(([, args]) => args), [{ file: "/d/a.md", folder: "/d" }]); // 볼트 안이 된 b.md 는 범위 요청 없음
});

test("가져오기가 실패하면 알림 한 줄", async () => {
  const a = fakeApp({ meta: null });
  const f = fakeTauri([]);
  f.w.__TAURI__.core.invoke = async () => { throw new Error("끊김"); };
  await O.startOpenFiles(f.w, appFor(a));
  assert.equal(a.toasts.length, 1);
  assert.equal(a.toasts[0][0], "err");
});

test("ErgoDesigner 탭 안(R0714): 이벤트 귀 없이 플러그인 명령으로 가져가고, 껍데기가 부르는 __ergoOpenFiles 로 다시 가져간다", async () => {
  const queue = ["/d/a.md"];
  const a = fakeApp({ meta: vaultOf("/v") });
  a.filesOf["/d"] = ["a.md", "b.md"];
  const f = fakeTauri(queue);
  f.w.__ergo = {}; // 껍데기가 넣는 표지(host.js embedded)
  f.w.__TAURI__.event.listen = async () => { throw new Error("탭에는 이벤트 권한이 없다"); };
  f.w.__TAURI__.core.invoke = async (cmd, args) => {
    f.invoked.push([cmd, args]);
    if (cmd === "plugin:note|open_files_take") return queue.splice(0);
    if (cmd === "plugin:note|open_folder_allow") return null;
    throw new Error("허용되지 않은 명령 " + cmd);
  };
  await O.startOpenFiles(f.w, appFor(a));
  assert.equal(typeof f.w.__ergoOpenFiles, "function");
  assert.deepEqual(a.log.filter((e) => Array.isArray(e) && e[0] === "note"), [["note", "a.md"]]);
  queue.push("/d/b.md"); // 껍데기가 줄에 세우고 부른다
  await f.w.__ergoOpenFiles(); await tick();
  assert.deepEqual(a.log.filter((e) => Array.isArray(e) && e[0] === "note"), [["note", "a.md"], ["note", "b.md"]]);
  assert.ok(f.invoked.some(([c]) => c === "plugin:note|open_folder_allow"), "새 폴더 범위 허용은 플러그인 명령으로");
  assert.equal(a.toasts.length, 0);
});

test("연결: 앱이 시작을 마친 뒤 열기 줄을 잇고, Rust 는 줄·명령 둘·둘째 실행 콜백을 등록한다", () => {
  const app = read("web/js/app.js");
  assert.match(app, /boot\(\)\.then\(\s*(\/\/[^\n]*\n\s*)?\(\) => startOpenFiles\(window, \{ S, tauriAvailable, kvAll, flushAll, openVault, openFile, refreshFiles, toast, confirm: confirmPlain, isDialogOpen \}\)/);
  const rs = read("src-tauri/src/lib.rs");
  assert.match(rs, /tauri_plugin_single_instance::init\(second_instance\)/);
  assert.match(rs, /\.manage\(open_args::OpenQueue::default\(\)\)/);
  const plug = read("crates/ergo-note-plugin/src/lib.rs"); // 줄·명령은 플러그인 crate 로 옮겼다 — ErgoDesigner 노트 탭이 같이 쓴다
  assert.match(plug, /open_files_take,\s+open_folder_allow\b/);
  assert.match(read("crates/ergo-note-plugin/build.rs"), /"open_files_take",\s+"open_folder_allow"/);
  assert.match(read("crates/ergo-note-plugin/permissions/default.toml"), /allow-open-files-take[\s\S]*allow-open-folder-allow/);
  assert.match(rs, /open_files_take,\s+open_folder_allow\b/);
  assert.match(rs, /emit_to\("main", "open-files", \(\)\)/);
  assert.match(rs, /app\.state::<open_args::OpenQueue>\(\)\.push_args\(&args/); // 첫 실행 인자
});

run();
