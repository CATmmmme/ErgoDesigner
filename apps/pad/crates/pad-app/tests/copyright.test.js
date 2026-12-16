// 저작권 표시(R0670, 사용자 2026-11-24 "사용 조건 = 무상 사용 허락, 보증 없음").
// LICENSE 저작권자 줄·tauri.conf.json bundle.copyright·'배경 설정' 맨 아래 한 줄·고지 머리가 같은 이름·같은 글인지 본다.
// 실행: node --test crates/pad-app/tests/copyright.test.js
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");
const root = path.join(__dirname, "../../..");
const read = (...p) => fs.readFileSync(path.join(root, ...p), "utf8");
const OWNER = "Moon";
const NOTICE = `© 2026 ${OWNER}. 무상 사용 허락, 보증 없음.`;

test("LICENSE 첫 저작권자 줄은 표시 이름이고 본문 첫 줄은 MIT License", () => {
  const lines = read("LICENSE").split("\n");
  assert.equal(lines[0], "MIT License");
  assert.equal(lines[2], `Copyright (c) 2026 ${OWNER}`);
});

test("tauri.conf.json bundle.copyright 가 '© 2026 이름'", () => {
  const conf = JSON.parse(read("crates", "pad-desktop", "tauri.conf.json"));
  assert.equal(conf.bundle.copyright, `© 2026 ${OWNER}`);
});

test("이 앱 문서·고지에 contributors/기여자 표기가 없다(남의 라이브러리 고지·선정기 팩·해석 보조 LICENSE 사본 제외)", () => {
  for (const f of [["LICENSE"], ["README.md"], ["docs", "licenses.md"], ["crates", "pad-desktop", "tauri.conf.json"]]) {
    assert.doesNotMatch(read(...f), /기여자|contributors/i, f.join("/"));
  }
  const head = read("THIRD_PARTY_NOTICES.txt").split("\n").slice(0, 6).join("\n");
  assert.doesNotMatch(head, /기여자|contributors/i);
  assert.ok(head.includes(NOTICE), "고지 머리에 표시 글");
  assert.ok(read("scripts", "gen_third_party.py").includes(NOTICE), "고지 만드는 스크립트의 머리 글이 같다");
});

test("'배경 설정' 맨 아래에 표시 글 한 줄(보조 글 칸 bg-note), 대표색 줄은 그 위", () => {
  class El {
    constructor(tag) { this.tag = tag; this.children = []; this.className = ""; this.textContent = ""; this.style = { setProperty() {}, removeProperty() {} }; }
    setAttribute(k, v) { this[k] = String(v); }
    append(...els) { this.children.push(...els); }
    addEventListener() {}
  }
  require("./common/readonly_guard.cjs").guardReadonly(El);
  const window = {};
  vm.runInNewContext(fs.readFileSync(path.join(root, "crates/pad-app/web/background.js"), "utf8"), {
    window,
    document: { documentElement: new El("html"), createElement: (t) => new El(t) },
    localStorage: { getItem: () => null, setItem() {} },
  });
  const extra = new El("div");
  const kids = window.padBackground.bgSettings(extra).el.children;
  const last = kids[kids.length - 1];
  assert.equal(last.textContent, NOTICE);
  assert.ok(last.className.split(" ").includes("bg-note"));
  assert.equal(kids[kids.length - 2], extra, "대표색 줄이 표시 글 바로 위");
  const none = window.padBackground.bgSettings(null).el.children;
  assert.equal(none[none.length - 1].textContent, NOTICE);
  assert.equal(none.filter((c) => c === null).length, 0, "줄이 없으면(null) 건너뜀");
});
