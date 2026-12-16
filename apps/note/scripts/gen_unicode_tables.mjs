// 정규식 \p{L}·\p{N}(JS /u)의 범위표를 만든다 — core/src/unicode_tables.rs. R0625 3단계 둘째 묶음.
// 속성 키 글(db/yaml.js keyText)·수식 이름이 쓰는 이 두 부류를 Rust 가 JS 와 같게 판정해야 해서, 표를 이 JS 엔진(V8 의 ICU)에서 그대로 뽑는다.
// 쓰기: node scripts/gen_unicode_tables.mjs   (Node 24 = Unicode 17.0 에서 만들었다 — 다른 엔진은 범위표가 달라질 수 있어 그 엔진에서 다시 돌린다)
import { writeFileSync } from "node:fs";

function ranges(re) {
  const out = [];
  let start = -1;
  for (let cp = 0; cp <= 0x10ffff; cp++) {
    const hit = cp < 0xd800 || cp > 0xdfff ? re.test(String.fromCodePoint(cp)) : false; // 짝 없는 서로게이트는 어느 부류도 아니다
    if (hit && start < 0) start = cp;
    if (!hit && start >= 0) { out.push([start, cp - 1]); start = -1; }
  }
  if (start >= 0) out.push([start, 0x10ffff]);
  return out;
}
const fmt = (name, r) => `pub static ${name}: &[(u32, u32)] = &[\n${r.map(([a, b]) => `    (0x${a.toString(16).toUpperCase()}, 0x${b.toString(16).toUpperCase()}),`).join("\n")}\n];\n`;
const L = ranges(/^\p{L}$/u), N = ranges(/^\p{N}$/u);
const head = `// 만든 파일 — scripts/gen_unicode_tables.mjs 가 JS 엔진에서 뽑은 정규식 \\p{L}·\\p{N} 범위표(Unicode ${process.versions.unicode}, Node ${process.version}). 손으로 고치지 않는다.\n// 시험 tests/js/core_parity.test.mjs 가 모든 코드 포인트를 옛 JS 정규식과 견준다.\n\n`;
writeFileSync(new URL("../core/src/unicode_tables.rs", import.meta.url), head + fmt("LETTER", L) + "\n" + fmt("NUMBER", N));
console.log(`L ${L.length} 구간, N ${N.length} 구간`);
