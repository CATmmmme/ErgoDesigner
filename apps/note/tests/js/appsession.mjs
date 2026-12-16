// 시험용 볼트 세션 붙이기(구조 정리 2단계): app.js 의 newSession·liveIndex 원문을 가짜 환경에서 돌려 가짜 S 에 S.v 를 단다.
// 같은 S 에 올린 조각(load)들의 대역(env)을 한데 모아 쓴다 — 나중에 올린 것이 이긴다. S.vault 를 바꾸면 옛 세션이 닫히고(S.v 가 달라짐) 다음에 S.v 를 볼 때 새로 만든다.
import { web } from "./harness.mjs";

const { openSession } = await import(web("docdisk.js"));

/** src: app.js 의 `const liveIndex` ~ newSession 원문. env: 이 조각의 대역 이름들(S 포함) */
export function attachSession(S, src, env) {
  const all = (S.__env ??= { openSession });
  Object.assign(all, env);
  if (S.__newSession) return;
  const scope = new Proxy(all, {
    has: (t, k) => typeof k === "string" && (k in t || !(k in globalThis)),
    get: (t, k) => { if (k === Symbol.unscopables) return undefined; if (k in t) return t[k]; throw new Error("시험 환경에 없는 이름: " + String(k)); },
  });
  const make = new Function("c", `with(c){${src};return newSession}`)(scope);
  S.__newSession = make;
  let cur = null, vault = S.vault;
  Object.defineProperty(S, "vault", { get: () => vault, set(v) { vault = v; cur?.close(); cur = null; }, enumerable: true, configurable: true });
  Object.defineProperty(S, "v", { get: () => (cur ??= make(S.vault, S.meta)), set(v) { cur = v; }, enumerable: true, configurable: true });
}

/** load 가 돌려주는 이름들의 시험용 대역 — 세션이 비공개로 가진 것을 들여다본다 */
export const sessionShims = (S) => ({
  newSession: (vault, meta) => S.__newSession(vault, meta),
  writeDoc: (path, force = false) => S.v.save(path, { force }),
  savingDocs: { has: (p) => S.v.idle().savingDocs.has(p) },
  pendingSave: { has: (p) => S.v.idle().pendingSave.has(p), keys: () => S.v.idle().pendingSave.keys(), get size() { return S.v.idle().pendingSave.size; } },
  COPY_LANE: "\0copy",
});
