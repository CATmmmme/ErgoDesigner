// 브라우저가 없어도 실제 vendored PDF.js 파서·조각 통로를 실행한다(화면 시험을 대신하지 않음).
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { test, run } from "./harness.mjs";
import { pdfFixture } from "./pdfhl-screen.mjs";
import { pdfRangeTransport } from "../../web/js/pdfrange.js";
import * as pdfjs from "../../web/vendor/pdfjs-6.5.438/pdf.min.mjs";
pdfjs.GlobalWorkerOptions.workerSrc = new URL("../../web/vendor/pdfjs-6.5.438/pdf.worker.min.mjs", import.meta.url).href;

// 최신 브라우저 배포본을 Node 24 에서 파서 시험할 때만 빠진 표준 내장 메서드를 보충한다.
// 실제 화면 시험은 브라우저 내장 구현을 그대로 쓴다.
if (!Uint8Array.prototype.toHex) Object.defineProperty(Uint8Array.prototype, "toHex", { value() { return Buffer.from(this).toString("hex"); }, configurable: true });
for (const Type of [Map, WeakMap]) {
  if (!Type.prototype.getOrInsertComputed) Object.defineProperty(Type.prototype, "getOrInsertComputed", { value(key, fn) { if (!this.has(key)) this.set(key, fn(key)); return this.get(key); }, configurable: true });
  if (!Type.prototype.getOrInsert) Object.defineProperty(Type.prototype, "getOrInsert", { value(key, value) { if (!this.has(key)) this.set(key, value); return this.get(key); }, configurable: true });
}

const options = { isEvalSupported: false, useWasm: false, useSystemFonts: true, rangeChunkSize: 65536, disableAutoFetch: true, disableStream: true };
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const bounded = (promise, label) => {
  let timer;
  return Promise.race([promise, new Promise((_, reject) => { timer = setTimeout(() => reject(new Error("PDF 파서 응답 시간 초과: " + label)), 10000); })]).finally(() => clearTimeout(timer));
};
test("실제 PDF.js: 2쪽 문서 열기, worker 전달 뒤 원본 SHA-256 보존", async () => {
  assert.equal(pdfjs.version, "6.5.438");
  const f = pdfFixture(), bytes = new TextEncoder().encode(f.head + f.tail), before = sha(bytes);
  const task = pdfjs.getDocument({ ...options, data: bytes.slice() });
  try {
    const doc = await bounded(task.promise, "작은 문서 열기");
    assert.equal(doc.numPages, 2);
    assert.equal(sha(bytes), before);
  } catch (e) { throw new Error(`${e.name}: ${e.message}`, { cause: e }); }
  finally { await bounded(task.destroy(), "작은 문서 닫기"); }
});
test("실제 PDF.js: 600MB 가상 파일 2쪽 글자까지, 5MB 미만 조각만 읽음", async () => {
  const f = pdfFixture(600 * 1024 ** 2), enc = new TextEncoder(), head = enc.encode(f.head), tail = enc.encode(f.tail), reads = [];
  let task;
  const range = pdfRangeTransport(pdfjs.PDFDataRangeTransport, f.size, async (begin, end) => {
    reads.push([begin, end]);
    if (reads.reduce((n, [a, b]) => n + b - a, 0) >= 5 * 1024 ** 2) throw new Error("5MB 읽기 상한 초과");
    const b = new Uint8Array(end - begin).fill(32);
    for (const [at, part] of [[0, head], [f.tailAt, tail]]) {
      const a = Math.max(begin, at), z = Math.min(end, at + part.length);
      if (z > a) b.set(part.subarray(a - at, z - at), a - begin);
    }
    return b;
  }, () => task?.destroy());
  task = pdfjs.getDocument({ ...options, range });
  try {
    const doc = await bounded(task.promise, "600MB 열기");
    assert.equal(doc.numPages, 2);
    assert.equal(f.size, 600 * 1024 ** 2);
    const page = await bounded(doc.getPage(2), "600MB 2쪽");
    const content = await bounded(page.getTextContent(), "600MB 2쪽 글자");
    assert.ok(content.items.some((item) => item.str.includes("Rotated page sample")));
    const readBytes = reads.reduce((n, [a, b]) => n + b - a, 0);
    assert.ok(reads.length > 1); assert.ok(readBytes < 5 * 1024 ** 2, String(readBytes));
    console.log(`600MB 합성 PDF: ${reads.length}회, ${readBytes}바이트 읽음`);
  } catch (e) { throw new Error(`${e.name}: ${e.message}`, { cause: e }); }
  finally { await bounded(task.destroy(), "큰 문서 닫기"); }
});
await run();
