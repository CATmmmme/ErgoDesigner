// 교재 판의 순수 부분(교재 팩 설계서 S2, docs/교재-팩.md 2-4·2-5·2-6·4-2) — DOM·invoke 없이 시험한다.
//  · `ergo-book/1` 메시지 받는 쪽 검사(틀 안 교재는 늘 믿지 않는다): 출처·길이·모양·알려진 종류·초당 상한. 하나라도 어기면 조용히 버린다(null).
//  · 인용(S4, 설계서 4-2): `cite` 답(요청 nonce 일치·한 번·2초·값·그림 검사)과 SVG 허용 목록 정화, 부모→틀 `cite?`·`goto` 메시지.
//  · 틀 주소·테마 메시지·목차 모델·진도(마지막 연 장·열다 멈춤) 도우미.
// 고전 스크립트: 브라우저에서는 window.padBookState, 노드에서는 module.exports.
(function (root) {
  const NS = "ergo-book/1";
  /** 틀→부모 메시지 길이 상한(파싱 전에 본다) — 4-2 검사 1 */
  const MAX_MESSAGE = 96 * 1024;
  /** 틀→부모 초당 상한 — 4-2 검사 7 */
  const MAX_PER_SECOND = 20;
  /** `pos` 받아들이는 최소 간격(ms) — 4-2 표 */
  const POS_GAP_MS = 200;
  /** 시작 신호(`ready`) 기다리는 시간(ms) — 2-4 ① */
  const READY_MS = 5000;
  const SETTLE_MS = 3000; // ready 뒤 부모 타이머가 이만큼 돌면 열다 멈춤 표시를 지운다(부모까지 얼면 타이머가 못 돌아 표시가 남는다)
  /** 부모→틀 테마 메시지가 보낼 수 있는 변수 이름(색 계약 열둘, 2-5) — Rust `book_serve::THEME_NAMES` 와 같아야 한다 */
  const THEME_NAMES = ["--background", "--foreground", "--card", "--muted-foreground", "--border", "--chart-1", "--chart-2", "--chart-3", "--chart-4", "--destructive", "--font-sans", "--font-mono"];
  /** 단계 id 길이 상한 — Rust `book_state::MAX_STEP` 과 같아야 한다(시험이 그 줄을 읽어 맞댄다) */
  const MAX_STEP = 64;
  const STEP = new RegExp(`^[A-Za-z0-9][A-Za-z0-9_-]{0,${MAX_STEP - 1}}$`);
  const COLOR = /^#[0-9a-fA-F]{6}$/;
  /** 인용 앵커 id(설계서 4-1) — 부모→틀 `goto` 의 step 도 같은 모양이다. Rust `regions/cite.rs anchor_ok` 와 같다 */
  const ANCHOR = /^[a-z][a-z0-9-]{0,47}$/;
  /** 인용 값 id — Rust `cite.rs value_id_ok` 와 같다(하네스가 소문자로 바꿔 앵커 규칙을 보므로 대문자도 온다) */
  const VALUE_ID = /^[A-Za-z0-9][A-Za-z0-9_-]{0,47}$/;
  /** 인용 답 한도(설계서 4-2 검사 4·5) */
  const CITE_MAX_VALUES = 64;
  const CITE_MAX_ABS = 1e15;
  const CITE_MAX_SHOWN = 40;
  const CITE_MAX_SVG = 48 * 1024;
  /** `cite?` 를 보낸 뒤 답을 기다리는 시간(ms) */
  const CITE_WAIT_MS = 2000;
  /** 그림에 허용하는 요소(소문자) — Rust `regions/cite.rs SVG_TAGS` 와 같은 목록(시험이 두 줄을 맞댄다) */
  const SVG_TAGS = ["svg", "g", "path", "line", "polyline", "polygon", "rect", "circle", "ellipse", "text", "tspan", "defs", "clippath", "lineargradient", "stop", "marker", "title", "desc", "radialgradient", "symbol"];
  const SVG_NS = "http://www.w3.org/2000/svg";
  /** 변수 값 글자 규칙: 색(#·rgba)·글꼴 목록만 — 중괄호·세미콜론·꺾쇠·역슬래시는 못 지나간다 */
  const VALUE = /^[#A-Za-z0-9 ,.()%'"_/-]{1,200}$/;

  /** 장 키 `<팩>/<책>/<장>` (진도 파일·열림 표시의 키, Rust `book_state::key_ok` 와 같은 모양) */
  const keyOf = (pack, book, chapter) => `${pack}/${book}/${chapter}`;

  /** UTF-8 바이트 수(할당 없이) — 글자 수 상한은 한글 3바이트를 놓친다 */
  function utf8Bytes(str) {
    let n = 0;
    for (let i = 0; i < str.length; i++) {
      const c = str.charCodeAt(i);
      if (c < 0x80) n += 1;
      else if (c < 0x800) n += 2;
      else if (c >= 0xd800 && c <= 0xdbff) { n += 4; i += 1; } // 짝 있는 서로게이트 = 4바이트
      else n += 3;
    }
    return n;
  }

  /**
   * 틀에서 온 메시지 이벤트 하나를 검사한다. 통과하면 `{t:"ready"}`·`{t:"pos", step}`·`{t:"esc"}`, 아니면 null(버림).
   * 순서(4-2): ① 출처(`e.source`·`e.origin`·글인지) — 남의 창이 상한을 소모하지 못하게 개수에 안 센다 → ② 초당 20개 상한(gate 가 있을 때) → ③ UTF-8 바이트 상한 → ④ 그 뒤에야 JSON.parse·모양 검사 → ⑤ `pos` 200 ms 간격.
   * 상한을 넘는 쪽은 파싱까지 안 간다. `cite` 는 부모가 `cite?` 로 부른 뒤에만 받는다 — 다섯째 인자 `req`(`citeRequest` 가 만든 것)가 없거나 nonce 가 다르거나 이미 쓴 것·2초 지난 것이면 버린다. 여분 키는 무시한다.
   * 통과한 `cite` 는 `{t:"cite", values:[{id, v|null, s}], fig:{anchor, svg}|null}` — 값은 요청한 id 만, 그림은 요청한 `fig` 앵커의 정화된 SVG 만. `sanitize`(기본 `sanitizeSvg`)는 시험이 바꿔 끼운다.
   */
  function accept(e, frameWindow, gate, now, req, sanitize) {
    if (!e || !frameWindow || e.source !== frameWindow || e.origin !== "null") return null;
    if (typeof e.data !== "string") return null;
    if (gate && !gate.count(now)) return null;
    if (e.data.length > MAX_MESSAGE || utf8Bytes(e.data) > MAX_MESSAGE) return null;
    let m;
    try { m = JSON.parse(e.data); } catch { return null; }
    if (!m || typeof m !== "object" || Array.isArray(m) || m.ns !== NS) return null;
    if (m.t === "ready") return { t: "ready" };
    if (m.t === "esc") return { t: "esc" };
    if (m.t === "cite") return acceptCite(m, req, now, sanitize || sanitizeSvg);
    if (m.t === "pos" && typeof m.step === "string" && STEP.test(m.step)) {
      if (gate && !gate.pos(now)) return null;
      return { t: "pos", step: m.step };
    }
    return null;
  }

  /** 부모가 `cite?` 를 보낼 때 만드는 요청 기록: nonce(예측 못 하는 글)·허용 값 id·요청한 그림 앵커·시각. `at` 은 ms. */
  function citeRequest(nonce, valueIds, figIds, at) {
    return { nonce, valueIds: new Set(valueIds), figIds: new Set(figIds), at, used: false };
  }
  /** 부모→틀 `cite?` 메시지(JSON 한 줄): 앵커 id 모양만 싣는다. 비면 null */
  function citeQuery(nonce, anchors) {
    const list = (anchors || []).filter((a) => typeof a === "string" && ANCHOR.test(a));
    return list.length && typeof nonce === "string" && nonce ? JSON.stringify({ ns: NS, t: "cite?", nonce, anchors: list }) : null;
  }
  /** 부모→틀 `goto`(진도 복원·[교재에서 열기]): step 이 앵커 모양일 때만 만든다(아니면 null). 하네스가 그 단계를 열어 준다 — 틀 안 코드는 믿지 않으므로 틀이 안 따라도 부모는 아무것도 잃지 않는다. */
  function gotoMessage(step) {
    return typeof step === "string" && ANCHOR.test(step) ? JSON.stringify({ ns: NS, t: "goto", step }) : null;
  }
  const stripCtl = (s) => s.replace(/[\u0000-\u001f\u007f-\u009f]/g, "");
  /** 틀의 `cite` 답 검사(4-2 검사 3·4·5). nonce 가 맞는 첫 답이 요청을 쓴다(맞는 것이 모양이 틀려도 폐기 — 틀이 같은 요청으로 거듭 시험하지 못하게). */
  function acceptCite(m, req, now, sanitize) {
    if (!req || req.used || typeof m.nonce !== "string" || m.nonce !== req.nonce) return null;
    if (now - req.at > CITE_WAIT_MS || now < req.at) return null;
    req.used = true;
    const raw = m.values;
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return null;
    // 하네스는 장의 값을 전부 돌려준다(장 값이 64개를 넘을 수 있다) — 요청한 id 만 보고, 받는 값은 64개까지(요청이 64개 이하라 넘을 일은 없지만 한 번 더 막는다). 메시지 크기는 이미 96 KiB 로 막혔다.
    const keys = Object.keys(raw).filter((id) => req.valueIds.has(id));
    const values = [];
    for (const id of keys) {
      if (values.length >= CITE_MAX_VALUES) break;
      const it = raw[id];
      if (!req.valueIds.has(id) || !it || typeof it !== "object" || typeof it.s !== "string") continue;
      const s = stripCtl(it.s).trim();
      if (!s || [...s].length > CITE_MAX_SHOWN) continue;
      const v = typeof it.v === "number" && Number.isFinite(it.v) && Math.abs(it.v) <= CITE_MAX_ABS ? it.v : null;
      if (it.v !== undefined && it.v !== null && v === null) continue; // 있는데 못 쓰는 수(NaN·큰 수·글)는 그 값을 버린다
      values.push({ id, v, s });
    }
    let fig = null;
    const f = m.fig;
    if (f && typeof f === "object" && typeof f.anchor === "string" && req.figIds.has(f.anchor) && typeof f.svg === "string" && utf8Bytes(f.svg) <= CITE_MAX_SVG) {
      const clean = sanitize(f.svg);
      if (clean) fig = { anchor: f.anchor, svg: clean };
    }
    return { t: "cite", values, fig };
  }

  const escText = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
  const escAttr = (s) => escText(s).replace(/"/g, "&quot;");
  const SVG_MAX_ELEMENTS = 2000; // Rust pad-core regions::cite SVG_MAX_ELEMENTS 와 같은 값
  const SVG_MAX_DEPTH = 64; // Rust SVG_MAX_DEPTH 와 같은 값
  // style 값에서 거절하는 것: CSS 가 바깥 그림·글을 가져오는 주소 함수(url·src·image-set·image·cross-fade·element)·expression·@import. Rust `STYLE_BAD` 와 같은 목록.
  // 한계: 주소 함수 검사는 style 값뿐이다 — 다른 속성은 `url(` 만 본다. 그림은 `<img data:>` 로만 그려 바깥 연결이 브라우저 규칙으로 막히는 것(이미지 격리)에 기댄다.
  const STYLE_BAD = /url\(|src\(|image-set\(|image\(|cross-fade\(|element\(|expression|@import/;
  const CTL = /[\u0000-\u001f\u007f-\u009f]/;
  // 공백은 CSS 공백(스페이스·탭·줄바꿈·FF)만 — JS `\s` 는 NBSP·U+FEFF·U+2028 도 포함해 Rust `css_ws` 와 갈렸다(2회차 1번). 두 쪽이 같은 글자 집합을 쓴다.
  const URL_INTERNAL = /url\([ \t\n\r\f]*(?:'#[\w.:-]+'|"#[\w.:-]+"|#[\w.:-]+)[ \t\n\r\f]*\)/g;
  /** 속성 하나를 지워야 하는 까닭(없으면 ""). Rust `attr_value_check` 와 같은 규칙 — 고치면 같은 표본 시험(cite_svg_parity)이 짝을 본다. */
  function attrReason(name, val) {
    const lower = name.toLowerCase();
    const local = lower.slice(lower.lastIndexOf(":") + 1);
    if (!/^[A-Za-z][A-Za-z0-9:_-]*$/.test(name) || local.startsWith("on") || local === "href" || local === "src") return "name";
    // 접두어 속성은 `xml:` 만 남긴다 — 출력에는 `xmlns:접두어` 선언을 안 쓰므로(위 `attrs`) 다른 접두어(xlink:title·inkscape:*)는 선언 없는 접두어가 돼 읽을 때 XML 오류로 그림이 통째로 사라진다. Rust `attr_value_check` 가 같은 규칙.
    if (name.includes(":") && name.slice(0, name.indexOf(":")) !== "xml") return "name";
    if (CTL.test(val) || val.includes("\\")) return "value";
    const lv = val.toLowerCase();
    if (lv.includes("javascript:")) return "javascript";
    if (local === "style") return STYLE_BAD.test(lv) ? "style" : "";
    return lv.replace(URL_INTERNAL, "").includes("url(") ? "url" : ""; // 같은 그림 안 #id 가리킴만 남긴다
  }
  /**
   * 그림 SVG 허용 목록 정화(4-2 검사 5): DOMParser 로 읽어 허용 요소만 새 글로 다시 쓴다(원문을 직렬화하지 않고 허용한 것만 만든다).
   * 요소: SVG_TAGS · 속성: `attrReason` 이 통과한 것(이름이 낱말 모양·`on*`·`href`·`src` 는 접두어가 있어도 뒷이름 기준·값에 제어문자·`\`·`javascript:` 없음·`url(` 은 `url(#id)` 만·`style` 은 주소 함수(`url(`·`src(`·`image-set(`…)·`expression`·`@import` 없음) · `xmlns*` 는 늘 뺀다(뿌리는 우리가 `xmlns` 를 붙인다).
   * `foreignObject`·`script`·`image`·`use`·`a` 등 허용 밖 요소는 자식까지 뺀다. 요소 수 `SVG_MAX_ELEMENTS`·겹 `SVG_MAX_DEPTH` 를 넘는 것도 뺀다. 못 읽거나 뿌리가 svg 가 아니거나 비면 null. `DP` 는 DOMParser 생성자(시험·브라우저).
   * `svgJudge` 는 `{out, dropped}` — `dropped` 는 지운 요소·속성 수(0 이면 원문이 그대로 통과한 것, `xmlns*` 는 세지 않음). Rust `svg_check` 의 거절과 같은 판정을 시험하려고 드러낸다.
   */
  function svgJudge(svg, DP, max = CITE_MAX_SVG) {
    const Ctor = DP || (typeof DOMParser === "function" ? DOMParser : null);
    if (!Ctor || typeof svg !== "string" || !svg.trim()) return { out: null, dropped: 0 };
    let doc;
    try { doc = new Ctor().parseFromString(svg, "image/svg+xml"); } catch { return { out: null, dropped: 0 }; }
    const root = doc && doc.documentElement;
    if (!root || root.localName !== "svg" || root.namespaceURI !== SVG_NS || (doc.getElementsByTagName && doc.getElementsByTagName("parsererror").length)) return { out: null, dropped: 0 };
    let count = 0;
    let dropped = 0;
    const attrs = (el) => {
      let out = "";
      for (const a of Array.from(el.attributes)) {
        const lower = a.name.toLowerCase();
        if (lower === "xmlns" || lower.startsWith("xmlns:")) continue;
        if (attrReason(a.name, a.value)) { dropped += 1; continue; }
        out += ` ${a.name}="${escAttr(a.value)}"`;
      }
      return out;
    };
    const walk = (el, depth) => {
      const tag = el.localName;
      // 겹친 <svg> 는 지운다(자식까지) — Rust svg_check 가 거절하는 것과 같은 판정. 안쪽 svg 의 viewBox·위치는 교재 그림에 안 쓴다.
      if (depth > 1 && tag.toLowerCase() === "svg") { dropped += 1; return ""; }
      if (el.namespaceURI !== SVG_NS || !SVG_TAGS.includes(tag.toLowerCase()) || ++count > SVG_MAX_ELEMENTS || depth > SVG_MAX_DEPTH) { dropped += 1; return ""; }
      let inner = "";
      for (const n of Array.from(el.childNodes)) {
        if (n.nodeType === 1) inner += walk(n, depth + 1);
        else if (n.nodeType === 3) inner += escText(n.nodeValue || "");
        else dropped += 1; // 주석·처리 지시·CDATA — Rust svg_check 는 거절하므로 같은 판정으로 센다(글은 쓰지 않는다)
      }
      return `<${tag}${depth === 1 ? ` xmlns="${SVG_NS}"` : ""}${attrs(el)}>${inner}</${tag}>`;
    };
    let out;
    try { out = walk(root, 1); } catch { return { out: null, dropped }; }
    return { out: out && utf8Bytes(out) <= max ? out : null, dropped };
  }
  const sanitizeSvg = (svg, DP, max) => svgJudge(svg, DP, max).out;
  /** 정화된 SVG → 화면에 그릴 `data:` 주소(`<img src>` 로만 쓴다 — 그림 안 스크립트는 안 돈다) */
  const svgDataUrl = (svg) => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;

  /** 받는 속도 조절: `count` = 초당 20개 넘으면 버리고(false) `flooded` 를 켠다, `pos` = 200 ms 안 간격이면 버린다. `allow(now, kind)` 는 둘을 이어 부르는 옛 꼴. now 는 ms. */
  function createGate() {
    let times = [];
    let lastPos = -Infinity;
    const gate = {
      flooded: false,
      dropped: 0,
      count(now) {
        times = times.filter((t) => now - t < 1000);
        if (times.length >= MAX_PER_SECOND) { gate.flooded = true; gate.dropped += 1; return false; }
        times.push(now);
        return true;
      },
      pos(now) {
        if (now - lastPos < POS_GAP_MS) { gate.dropped += 1; return false; }
        lastPos = now;
        return true;
      },
      allow(now, kind) { return gate.count(now) && (kind !== "pos" || gate.pos(now)); },
    };
    return gate;
  }

  /** 틀의 load 횟수(2-3 L7): `d=1` 문턱은 주소 모양일 뿐 경계가 아니다 — 틀 안 스크립트가 스스로 다른 문서로 가면 load 가 또 오므로, 첫 load 만 믿고 두 번째부터는 메시지를 버리고 판이 틀을 다시 연다. */
  function createLoadCounter() {
    let n = 0;
    return { onLoad() { n += 1; return n === 1 ? "first" : "reopen"; }, reset() { n = 0; } };
  }

  /** 틀 주소: base 는 Rust `book_index` 가 준 `…/` 로 끝나는 체계 주소. 장 id 는 이미 `[a-z0-9_-]` 이지만 그래도 인코딩한다. */
  function frameUrl(base, pack, book, chapter, { scripts = true, theme = "dark", accent = null } = {}) {
    const q = ["d=1", `t=${theme === "light" ? "light" : "dark"}`];
    if (scripts) q.push("s=1");
    if (accent && COLOR.test(accent)) q.push(`a=%23${accent.slice(1).toLowerCase()}`);
    return `${base}${[pack, book, chapter].map(encodeURIComponent).join("/")}.html?${q.join("&")}`;
  }

  /** 테마 변수 표(Rust `book_index.themes`)에서 한 테마의 열두 변수를 꺼내고, 올바른 대표색이면 `--chart-2` 를 그 색으로 바꾼다. */
  function themeVars(table, theme, accent) {
    const src = (table && table[theme === "light" ? "light" : "dark"]) || {};
    const out = {};
    for (const n of THEME_NAMES) if (typeof src[n] === "string" && VALUE.test(src[n])) out[n] = src[n];
    if (accent && COLOR.test(accent)) out["--chart-2"] = accent.toLowerCase();
    return out;
  }

  /** 부모→틀 `theme` 메시지(JSON 문자열 한 줄). 허용 이름·값 규칙을 지키는 것만 싣는다. */
  function themeMessage(vars) {
    const safe = {};
    for (const n of THEME_NAMES) if (vars && typeof vars[n] === "string" && VALUE.test(vars[n])) safe[n] = vars[n];
    return JSON.stringify({ ns: NS, t: "theme", vars: safe });
  }

  /** 목차 순서대로 펼친 장 목록 `[{key, pack, book, bookTitle, id, title, bg, cite}]` */
  function flatten(index) {
    const out = [];
    for (const p of (index && index.packs) || []) {
      for (const b of p.books || []) {
        for (const c of b.chapters || []) {
          out.push({ key: keyOf(p.pack, b.id, c.id), pack: p.pack, book: b.id, bookTitle: b.title, id: c.id, title: c.title, sha256: c.sha256 || null, bg: c.theme === "fixed" ? c.bg || null : null, cite: !!c.cite });
        }
      }
    }
    return out;
  }

  /** 같은 책 안에서 이전·다음 장(없으면 null) — 책 경계는 넘지 않는다 */
  function neighbor(list, key, step) {
    const i = list.findIndex((c) => c.key === key);
    if (i < 0) return null;
    const n = list[i + step];
    return n && n.pack === list[i].pack && n.book === list[i].book ? n : null;
  }

  /** 열 때 시작할 장: 부른 쪽이 정한 키 → 마지막에 연 장(색인에 아직 있으면) → 첫 장 */
  function startKey(list, state, want) {
    if (want && list.some((c) => c.key === want)) return want;
    const last = state && state.last;
    if (last && list.some((c) => c.key === last)) return last;
    return list.length ? list[0].key : null;
  }

  /** 장 하나의 기억 `{step, seen, opening}`(없으면 기본) */
  function memoOf(state, key) {
    const it = state && state.items && state.items[key];
    return { step: it && typeof it.step === "string" ? it.step : null, seen: !!(it && it.seen), opening: !!(it && it.opening) };
  }

  /**
   * 장을 열 때 스크립트를 켤지: 사용자가 이 세션에 끈 적 있으면 끔, '지난번 열다 멈춤'(opening 이 남음)이면 이번에는 끔(2-4 ②), 아니면 켬.
   * `why` 는 판에 보일 이유(`user`|`stalled`|null).
   */
  function scriptPlan(memo, sessionOff) {
    if (sessionOff) return { scripts: false, why: "user" };
    if (memo.opening) return { scripts: false, why: "stalled" };
    return { scripts: true, why: null };
  }

  const api = { NS, ANCHOR, VALUE_ID, SVG_TAGS, CITE_WAIT_MS, CITE_MAX_VALUES, citeRequest, citeQuery, gotoMessage, sanitizeSvg, svgJudge, svgDataUrl, MAX_STEP, MAX_MESSAGE, MAX_PER_SECOND, POS_GAP_MS, READY_MS, SETTLE_MS, THEME_NAMES, keyOf, accept, createGate, createLoadCounter, utf8Bytes, frameUrl, themeVars, themeMessage, flatten, neighbor, startKey, memoOf, scriptPlan };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padBookState = api;
})(typeof window !== "undefined" ? window : globalThis);
