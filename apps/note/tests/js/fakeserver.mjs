// 가짜 동기화 서버(메모리): sync_server.py 의 /api/* 계약(SyncStore.put·delete·changes·read·history)을 같은 규칙으로 흉내 낸다.
// 통로와 무관한 동기화 규칙(병합·충돌·제외·이름)을 서버 통로로 재는 시험이 쓴다. 들어온 요청은 모두 requests 에 남긴다(평문 검사용).
// 같은 규칙을 진짜 서버에 대고 재는 것은 tests/test_server.py → e2e_sync.mjs.
import { SyncApi } from "../../web/js/sync.js";

const enc = new TextEncoder();
const BASE = "http://sync.test";

export class FakeServer {
  constructor() {
    this.seq = 0;
    this.files = new Map(); // id → {version, deleted, hmac, size, time, meta, device, data, history:[{version,time,size,deleted,hmac,device,data}]}
    this.vault = null;
    this.keys = new Map(); // 기기 키 → 기기 이름
    this.t = Date.UTC(2026, 10, 17, 3, 0, 0);
    this.requests = [];
    this.beforeWrite = null; // 한 번만: 쓰기(PUT·DELETE)를 적용하기 직전(다른 기기가 끼어든 것처럼)
    this.afterWrite = null; // 한 번만: 적용한 직후, 응답 전
    this.fetch = this.fetch.bind(this);
  }

  /** 기기 하나를 등록하고 그 기기용 SyncApi 를 돌려준다(이름은 서버 판 기록의 device) */
  api(name = "기기", wrap = this.fetch) {
    if (![...this.keys.values()].includes(name)) this.keys.set("key-" + name, name);
    const key = [...this.keys].find(([, n]) => n === name)[0];
    return new SyncApi(BASE, key, wrap);
  }

  _now() { this.t += 1000; return this.t; }
  _public(id, e) { return { id, version: e.version, deleted: e.deleted, hmac: e.hmac ?? null, size: e.size ?? 0, time: e.time ?? 0, meta: e.meta ?? null }; }

  async fetch(input, init = {}) {
    const url = new URL(String(input));
    const method = init.method || "GET";
    const headers = init.headers || {};
    const body = init.body == null ? null : typeof init.body === "string" ? enc.encode(init.body) : new Uint8Array(init.body);
    this.requests.push({ method, url: url.href, headers, body });
    const json = (status, obj) => new Response(JSON.stringify(obj), { status, headers: { "Content-Type": "application/json" } });
    const err = (status, error) => json(status, { error });
    if (url.origin !== BASE) return err(400, "다른 주소");
    const device = this.keys.get(headers["X-Device-Key"]);
    if (!device) return err(401, "등록되지 않은 기기예요");
    const q = url.searchParams, p = url.pathname;
    const pre = async () => { const h = this.beforeWrite; this.beforeWrite = null; if (h) await h(); };
    const post = async () => { const h = this.afterWrite; this.afterWrite = null; if (h) await h(); };

    if (method === "GET" && p === "/api/vault") return this.vault ? json(200, this.vault) : err(404, "아직 볼트 암호가 정해지지 않았어요");
    if (method === "POST" && p === "/api/vault") {
      if (this.vault) return err(409, "이미 볼트 암호가 정해져 있어요");
      const v = JSON.parse(new TextDecoder().decode(body));
      this.vault = { salt: v.salt, check: v.check, kdf: v.kdf || {}, created: new Date(this._now()).toISOString() };
      return json(200, this.vault);
    }
    if (method === "GET" && p === "/api/changes") {
      const since = Number(q.get("since") || 0);
      const entries = [...this.files].filter(([, e]) => e.version > since).map(([id, e]) => this._public(id, e)).sort((a, b) => a.version - b.version);
      return json(200, { cursor: this.seq, entries });
    }
    if (method === "GET" && p === "/api/file") {
      const id = q.get("id"), e = this.files.get(id);
      const ver = q.get("version") ? Number(q.get("version")) : null;
      let hit = null;
      if (e && (ver === null || ver === e.version)) { if (!e.deleted) hit = e; }
      else if (e) hit = e.history.find((h) => h.version === ver && !h.deleted) || null;
      if (!hit) return err(404, "파일이 없습니다");
      return new Response(hit.data, { status: 200, headers: { "X-Version": String(hit.version), "X-Hmac": hit.hmac || "" } });
    }
    if (method === "GET" && p === "/api/history") {
      const e = this.files.get(q.get("id"));
      const pick = (h) => ({ version: h.version, time: h.time, size: h.size, deleted: h.deleted, hmac: h.hmac, device: h.device });
      return json(200, { versions: e ? [pick(e), ...[...e.history].reverse().map(pick)] : [] });
    }
    if (method === "PUT" && p === "/api/file") {
      const id = q.get("id"), base = Number(q.get("base") || 0), hmac = headers["X-Hmac"];
      const cur = this.files.get(id);
      if (cur && !cur.deleted && cur.hmac === hmac) return json(200, { status: "same", entry: this._public(id, cur) });
      if (cur && base !== cur.version && !cur.deleted) return json(409, { status: "conflict", current: this._public(id, cur) });
      await pre();
      const again = this.files.get(id); // 끼어든 쓰기가 있으면 서버는 다시 본다(원자 처리)
      if (again && base !== again.version && !again.deleted) return json(409, { status: "conflict", current: this._public(id, again) });
      const version = this.seq + 1;
      const e = { version, deleted: false, hmac, size: body.length, time: this._now(), meta: headers["X-Meta"] || "", device, data: body.slice(), history: again ? [...again.history, this._hist(again)] : [] };
      this.files.set(id, e); this.seq = version;
      await post();
      return json(200, { status: "ok", entry: this._public(id, e) });
    }
    if (method === "DELETE" && p === "/api/file") {
      const id = q.get("id"), base = Number(q.get("base") || 0);
      await pre();
      const cur = this.files.get(id);
      if (!cur || cur.deleted) return json(200, { status: "ok", entry: cur ? this._public(id, cur) : null });
      if (base !== cur.version) return json(409, { status: "conflict", current: this._public(id, cur) });
      const version = this.seq + 1;
      const e = { ...cur, version, deleted: true, hmac: null, size: 0, time: this._now(), device, data: null, history: [...cur.history, this._hist(cur)] };
      this.files.set(id, e); this.seq = version;
      await post();
      return json(200, { status: "ok", entry: this._public(id, e) });
    }
    if (method === "GET" && p === "/api/devices") return json(200, { devices: [...this.keys].map(([k, name]) => ({ id: k, name, created: "", last_seen: "" })), me: headers["X-Device-Key"] });
    return err(404, "없는 주소입니다");
  }

  _hist(e) { return { version: e.version, time: e.time, size: e.size, deleted: e.deleted, hmac: e.hmac, device: e.device, data: e.data }; }
}
