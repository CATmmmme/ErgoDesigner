// 학술팀 54회 지적 재현(loop54 A.md 5~10번). UI 의존성은 최소 가짜 객체.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

globalThis.document ??= { addEventListener() {} };
globalThis.window ??= { addEventListener() {} };
const F = "`".repeat(3);

// ---------- 5. db/mount: 대상 펜스가 바뀌었으면 같은 옛 YAML 의 다른 펜스를 고치지 않는다 ----------
test("5: k 번째 펜스 원문이 다르면 null", async () => {
  const { replaceOdbSource } = await import(web("db/mount.js"));
  const t = [F + "odb", "source: A", F, "", F + "odb", "source: B", F].join("\n");
  assert.equal(replaceOdbSource(t, 1, "source: A", "source: CHANGED"), null);
  assert.match(replaceOdbSource(t, 0, "source: A", "source: CHANGED"), /source: CHANGED\n[^]*source: B/u, "맞는 자리는 그대로 고친다");
});

// ---------- 6. db/toolbar: 행을 지운 뒤 300ms 입력 타이머가 남은 조건을 덮지 않는다 ----------
test("6: 입력 중 지운 조건이 남은 조건을 덮지 않는다", async () => {
  const { renderToolbar } = await import(web("db/toolbar.js"));
  const made = [], doc = { createElement(tag) {
    const n = { tagName: tag.toUpperCase(), children: [], ev: {}, attrs: {}, dataset: {}, append(...a) { this.children.push(...a); },
      replaceChildren(...a) { this.children = a; }, setAttribute(k, v) { this.attrs[k] = v; }, addEventListener(k, f) { this.ev[k] = f; },
      querySelector() { return null; }, remove() {} };
    made.push(n); return n;
  } };
  let saved;
  renderToolbar(doc, { spec: { view: "table", filter: [{ prop: "v", op: "=", value: "a" }, { prop: "v", op: "=", value: "b" }], sort: [] }, props: ["v"], onSpec: (s) => { saved = s; } });
  made.find((n) => n.attrs["aria-label"] === "거르기 조건").ev.click();
  const input = made.find((n) => n.attrs["aria-label"] === "조건 1 값");
  input.value = "x"; input.ev.input();
  made.find((n) => n.attrs["aria-label"] === "조건 1 지우기").ev.click();
  await new Promise((r) => setTimeout(r, 350));
  assert.deepEqual(saved.filter, [{ prop: "v", op: "=", value: "b" }]);
});

// ---------- 7. db/query: 숫자·문자 섞인 비교도 전순서(숫자로 읽히는 값이 앞) ----------
test("7: 비교 추이성·입력 순서와 무관한 정렬", async () => {
  const { compareValues: c, sortNotes: s } = await import(web("db/query.js"));
  const a = "1e2", b = "3x", d = "20";
  assert.deepEqual([c(a, d), c(d, b), c(a, b)], [1, -1, -1], "숫자끼리는 값, 숫자는 문자 앞");
  const sorted = (v) => s(v.map((x) => ({ frontmatter: { x } })), [{ prop: "x", dir: "asc" }]).map((n) => n.frontmatter.x);
  assert.deepEqual(sorted([a, b, d]), ["20", "1e2", "3x"]);
  assert.deepEqual(sorted([b, d, a]), ["20", "1e2", "3x"]);
  assert.deepEqual(sorted([true, "2024-01-02", "z", 5, "2024-01-01", false]), [5, "2024-01-01", "2024-01-02", false, true, "z"]);
});

// ---------- 8. scrypt: RFC 7914 §6 N < 2^(16r) ----------
test("8: r=1 이면 N=65536 거절, 기본 KDF·시험용 인자는 통과", async () => {
  const { scrypt } = await import(web("scrypt.js"));
  const { KDF } = await import(web("vaultcrypto.js"));
  await assert.rejects(scrypt(new Uint8Array(1), new Uint8Array(16), 65536, 1, 1, 64), /N/u);
  assert.ok(KDF.r >= 4 || KDF.N < 2 ** (16 * KDF.r), "기존 볼트 기본 인자는 조건을 만족");
  assert.equal((await scrypt(new Uint8Array(1), new Uint8Array(16), 16, 1, 1, 64)).length, 64);
});

// ---------- 9. ctxmenu: 괄호 든 링크 주소 ----------
test("9: 균형 잡힌 괄호 주소는 끝까지", async () => {
  const { linkAt } = await import(web("ctxmenu.js"));
  assert.deepEqual(linkAt("[x](https://example.org/a(b)c)", 1), { kind: "url", url: "https://example.org/a(b)c" });
  assert.equal(linkAt("[x](javascript:alert(1))", 1), null);
});

// ---------- 10. exportnote: 같은 문서 fragment 링크와 대상 id 유지 ----------
test("10: #id 링크·id 보존, 위험 속성은 계속 제거", async () => {
  const { serializeSafe } = await import(web("exportnote.js"));
  const e = (tag, attrs = {}, kids = []) => ({ nodeType: 1, tagName: tag, childNodes: kids, getAttribute: (k) => attrs[k] ?? null });
  const txt = (v) => ({ nodeType: 3, nodeValue: v });
  const out = serializeSafe(e("DIV", {}, [e("H2", { id: "section", onclick: "x()" }, [txt("Title")]), e("A", { href: "#section" }, [txt("Go")])]));
  assert.equal(out, '<div><h2 id="section">Title</h2><a href="#section">Go</a></div>');
  const bad = serializeSafe(e("DIV", {}, [e("A", { href: "javascript:alert(1)" }, [txt("x")]), e("P", { id: 'a" onclick="x' }, [txt("p")])]));
  assert.doesNotMatch(bad, /javascript|onclick/u);
});

await run();
