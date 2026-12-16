// 도식 고치기 창(GUI)의 저장 왕복 시험: 글 → 모형 → 짧은 문법 글 → 모형 이 같은 내용, 두 번째 쓰기는 글자까지 같음.
// 종류마다(열한 가지) 짧은 문법·Mermaid 꼴을 섞고, 문법과 겹치는 글자(; # | ] : , 줄 나눔)·읽지 못한 줄 보존도 본다.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const P = await import(web("blocks/diagram-parse.js"));
const S = await import(web("blocks/diagram-serial.js"));

const round = (src) => {
  const a = P.parseDiagram(src);
  const t1 = S.serializeDiagram(a);
  assert.ok(typeof t1 === "string", "쓰기 실패: " + a.type);
  const b = P.parseDiagram(t1);
  assert.deepEqual(S.contentOf(b), S.contentOf(a), "내용이 바뀜:\n" + t1);
  const t2 = S.serializeDiagram(b);
  assert.equal(t2, t1, "두 번째 쓰기가 다름");
  return { a, b, t1 };
};

const CASES = {
  flow: [
    "흐름도\ntitle 이걸 스킬로 만들까?\n시작(새 일) --> 한번[한 번 손으로 해 보기]\n한번 --> 반복{세 번 넘게 되풀이?}\n반복 -- 아니오 --> 일회(한 번으로 끝 | 손으로 유지)\n반복 -- 예 --> 재사용{다른 일에도 쓰나?}\n재사용 ==>|예| 스킬(스킬로 쓰기 | 재사용 + 자료)!",
    "flowchart LR\n  A[시작] -->|예| B{판단}\n  B --> C((끝))\n  B -.-> D[(저장)]\n  D --- E\n  E <--> F([둥근])\n  F --x G\n  G --o H\n  H === I\n  I ? \n  A -.- I",
    "흐름도 RL\nA[괄호 ] 들어감; 그리고 #12; 글자]\nB(줄<br>나눔 | 보조 글)\nC[\"따옴표\"] !\nA -->|글에 \\| 막대| B\nB --> C",
  ],
  state: [
    "상태도\ntitle 주문 상태\n[*] --> 대기\n대기 --> 결제 : 주문\n결제 --> 배송 : 결제 완료\n결제 --> 취소 : 실패\n배송 --> 완료 : 도착 !\n완료 --> [*]\n취소 --> [*]",
    "stateDiagram-v2\n  direction LR\n  state \"긴 이름 | 보조\" as X\n  state C <<choice>>\n  [*] --> X\n  X --> C\n  C --> Y : 예\n  C -.-> Z : 아니오\n  Y ==> [*]\n  Z !",
  ],
  sequence: [
    "순서도\nparticipant 나\nactor 손님 as 손님 | 사람\n나 -> 손님 : 부름\n손님 --> 나 : 대답 !\nloop 세 번\n  나 -x 손님 : 끊김\nend\nalt 맞음\n  나 -) 손님 : 비동기\nelse 틀림\n  나 --) 손님 : 열린\nend\nnote over 나,손님: 메모 글",
    "sequenceDiagram\n  participant U as 사용자\n  participant S as 서버\n  U->>S: 로그인 요청\n  S-->>U: 토큰 !\n  U->S: 머리 없음\n  U-->S: 점선 머리 없음\n  Note right of S: 1시간",
  ],
  timeline: [
    "타임라인\ntitle 출시 계획\n2026-01 : 기획 | 요구 정리\n2026-02 : 시안\nsection 뒤\n2026-04 : 베타 : 사내 시험 : 외부\n2026-06 : 출시 ! | 1.0\n10:30 : 시각 : 들어감",
    "timeline\n  title 역사\n  2020 : 시작\n       : 덧붙임\n  2021 : 끝",
  ],
  tree: [
    "조직도\ntitle 팀 구성\n대표 | 결정 !\n  개발\n    앱\n    서버 ?\n  디자인\n    화면\n  영업\n두 번째 뿌리",
    "mindmap\n  root((중심))\n    가지 하나\n      잎\n    가지 둘",
    "트리\n- 줄표로 시작\n  * 별표",
  ],
  layers: [
    "레이어\ntitle 노트 앱 층\nup 추상\ndown 구체\nL4 | 화면 | 읽기·편집\nL3 | 블록 | 도식·표·카드 !\nL2 | 저장 | md 파일\nL1 | 동기화 | 서버",
    "레이어\n이름만\n이름 | 설명만\nT | 태그와 이름 |",
  ],
  quadrant: [
    "사분면\ntitle 할 일 고르기\nx-axis 쉬움 --> 어려움\ny-axis 효과 작음 --> 효과 큼\nquadrant-1 큰 일\nquadrant-2 바로 하기\nquadrant-3 미루기\nquadrant-4 빼기\n붙여넣기 : [0.2, 0.85] !\n표 편집 : [0.6, 0.7]\n아이콘 : [0.3, 0.2]\n이름: 쌍점 : [0.11, 0.9]",
    "quadrantChart\n  x-axis 오른쪽만\n  점 : [0.123, 0.4567]",
  ],
  swimlane: [
    "스윔레인\ntitle 결재 흐름\n사용자 : 요청 > 확인\n오디세이 : 기록 > 전달 !\n리더 : 실행 > 보고\n요청 -> 기록\n전달 => 실행\n보고 --> 확인 : 끝",
    "스윔레인\n줄 하나 : 가 | 보조, 나\n빈 줄 :\n쉼표\\, 든 줄 : 다\n가 -> 다",
  ],
  er: [
    "erDiagram\n  USER {\n    int id PK\n    string name \"이름\"\n  }\n  ORDER[\"주문\"] ! {\n    int id PK\n    int user_id FK,UK\n    date created\n  }\n  ITEM\n  USER ||--o{ ORDER : places\n  ORDER }|..|| ITEM : has !\n  ITEM |o--o| USER",
  ],
  pie: [
    "pie title 시간 쓰임\n  \"편집\" : 45\n  \"읽기\" : 30\n  \"찾기\" : 15 !\n  \"설정\" : 10.5",
    "원\nshowData\n이름 없이 : 3",
  ],
  bar: [
    "막대\ntitle 월별 노트 수\nunit 개\ny-axis \"노트\"\n1월 : 12\n2월 : 18\n3월 : 9\n4월 : 24 !\n\"title 같은 이름\" : -3\n\"쌍점: 이름\" : 2.5",
    "xychart-beta\n  x-axis [가, 나, 다]\n  bar [3, 5, 2]",
  ],
};

for (const [kind, list] of Object.entries(CASES)) {
  test(`왕복: ${kind} — 글 → 모형 → 글 → 모형 같은 내용, 두 번 쓰기는 같은 글`, () => {
    for (const src of list) {
      const { a } = round(src);
      assert.equal(a.type, kind, src.split("\n")[0]);
    }
  });
}

test("왕복: 종류마다 예시(SAMPLES)는 알림 없이 읽히고 쓰면 그대로 같은 글", () => {
  for (const k of S.KINDS) {
    const d = P.parseDiagram(S.SAMPLES[k]);
    assert.equal(d.type, k);
    assert.deepEqual(d.notes.filter((n) => /읽지 못한/.test(n)), [], k);
    assert.equal(S.serializeDiagram(d), S.SAMPLES[k], k);
  }
});

test("보존: 읽지 못한 줄·%% 메모·click·style 줄은 지우지 않고 끝에 남는다", () => {
  const src = "흐름도\n%% 메모 한 줄\nA --> B\n~~ 읽지 못함\nclick A callback\nstyle B fill:#fff";
  const t = S.serializeDiagram(P.parseDiagram(src));
  for (const l of ["%% 메모 한 줄", "~~ 읽지 못함", "click A callback", "style B fill:#fff"]) assert.ok(t.split("\n").includes(l), l + "\n" + t);
  assert.equal(S.serializeDiagram(P.parseDiagram(t)), t, "두 번째도 같은 글(줄이 불어나지 않음)");
  const er = S.serializeDiagram(P.parseDiagram("erDiagram\nA {\n  이상한 칸 줄 ### !\n}\n"));
  assert.ok(er.includes("이상한 칸 줄 ### !"), er);
});

test("왕복: 지수 꼴로 쓰이는 아주 작은·큰 값도 다시 읽힌다(막대·원·사분면)", () => {
  for (const src of ["bar\nA : 0.0000001", "pie\nA : 0.0000001", "pie\nA : 1" + "0".repeat(30), "quadrantChart\nP : [0.0000001, 0.5]"]) {
    const { a, b } = round(src);
    const n = (d) => (d.bars || d.slices || d.points).length;
    assert.equal(n(b), 1, src);
    assert.equal(n(a), 1, src);
  }
});

test("흐름도: 따옴표 안 ] 는 라벨 글자, 뒤 연결도 읽는다", () => {
  const d = P.parseDiagram('flowchart LR\nA["a]b"] --> B');
  assert.deepEqual(d.nodes.map((n) => n.label), ["a]b", "B"]);
  assert.equal(d.edges.length, 1);
  round('flowchart LR\nA["a]b"] --> B');
});

test("순서도: par … and 분기는 and 로, alt … else 는 else 로 다시 쓴다", () => {
  const t = round("sequenceDiagram\npar Left\nA->>B: one\nand Right\nA->>B: two\nend\nalt x\nA->>B: c\nelse y\nA->>B: d\nend").t1;
  assert.ok(/^\s*and Right$/m.test(t), t);
  assert.ok(/^\s*else y$/m.test(t), t);
});

test("원 그래프: 합이 Infinity 로 넘치는 큰 값도 비율은 50%·50%", async () => {
  const C = await import(web("blocks/diagram-charts.js"));
  const v = "1" + "0".repeat(308);
  const items = C.layoutPie(P.parseDiagram("pie\nA : " + v + "\nB : " + v)).items;
  assert.deepEqual(items.filter((i) => i.lines?.[0]?.endsWith("%")).map((i) => i.lines[0]), ["50%", "50%"]);
});

test("고치기: 모형을 바꿔 쓰면 바뀐 그대로 읽힌다(노드 더하기·연결·이름·지우기)", () => {
  const d = S.editableModel("흐름도\nA[처음] --> B[둘째]");
  d.nodes.push({ id: "C", label: "새 노드; #1; 끝]", sub: "보조 | 글", shape: "diamond", focal: true, optional: false });
  d.edges.push({ from: "B", to: "C", label: "가|나", kind: "dotted", arrow: "arrow", back: false });
  d.nodes[0].label = "첫 노드 ?";
  const t = S.serializeDiagram(d);
  const e = P.parseDiagram(t);
  assert.equal(e.nodes.length, 3);
  assert.equal(e.nodes[2].label, "새 노드; #1; 끝]");
  assert.equal(e.nodes[2].sub, "보조 / 글");
  assert.equal(e.nodes[2].shape, "diamond");
  assert.ok(e.nodes[2].focal);
  assert.equal(e.nodes[0].label, "첫 노드?");
  assert.deepEqual(e.edges.map((x) => [x.from, x.to, x.label, x.kind]), [["A", "B", "", "solid"], ["B", "C", "가|나", "dotted"]]);
  d.nodes.splice(1, 1);
  d.edges = d.edges.filter((x) => x.from !== "B" && x.to !== "B");
  const f = P.parseDiagram(S.serializeDiagram(d));
  assert.deepEqual(f.nodes.map((n) => n.id), ["A", "C"]);
  assert.equal(f.edges.length, 0);
});

test("종류 바꾸기: 흐름도 → 상태도·트리·스윔레인·순서도 이름·연결 유지, 원 → 막대 값 유지, 빈 것은 예시", () => {
  const flow = S.editableModel("흐름도\nA[가] --> B[나]\nA --> C[다]");
  const st = S.convertKind(flow, "state");
  assert.deepEqual(st.nodes.map((n) => n.label), ["가", "나", "다"]);
  assert.equal(st.edges.length, 2);
  const tr = S.convertKind(flow, "tree");
  assert.equal(tr.roots.length, 1);
  assert.deepEqual(tr.roots[0].children.map((c) => c.name), ["나", "다"]);
  const sw = S.convertKind(flow, "swimlane");
  assert.equal(sw.steps.length, 3);
  assert.equal(sw.edges.length, 2);
  const sq = S.convertKind(flow, "sequence");
  assert.equal(sq.parts.length, 3);
  const bar = S.convertKind(S.editableModel("원\n\"a\" : 3\n\"b\" : 4"), "bar");
  assert.deepEqual(bar.bars.map((b) => [b.label, b.value]), [["a", 3], ["b", 4]]);
  const q = S.convertKind(S.editableModel("막대\n가 : 1"), "quadrant");
  assert.equal(q.points.length, 1);
  for (const k of S.KINDS) for (const j of S.KINDS) {
    const m = S.convertKind(S.editableModel(S.SAMPLES[k]), j);
    assert.equal(m.type, j, `${k} → ${j}`);
    assert.equal(S.serializeDiagram(P.parseDiagram(S.serializeDiagram(m))), S.serializeDiagram(m), `${k} → ${j} 왕복`);
  }
});

test("safeId: 글자·숫자·_ 만, 겹치면 번호, 예약어 피함", () => {
  assert.equal(S.safeId("할 일!"), "할_일");
  assert.equal(S.safeId("end"), "n_end");
  assert.equal(S.safeId("", new Set(["n"])), "n_2");
  assert.equal(S.safeId("A", new Set(["A", "A_2"])), "A_3");
});

test("dgedit.css: hex·px 없음, 쓰는 새 토큰은 theme.css 에 있다, index.html 이 읽는다", async () => {
  const { readFileSync } = await import("node:fs");
  const css = readFileSync(new URL("../../web/css/dgedit.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  const bad = css.split("\n").filter((l) => /#[0-9a-fA-F]{3,8}\b/.test(l) || /\d+px\b/.test(l));
  assert.deepEqual(bad, []);
  const theme = readFileSync(new URL("../../web/css/theme.css", import.meta.url), "utf8");
  for (const v of new Set(css.match(/--dge-[a-z-]+(?=[,)])/g) || [])) if (v !== "--dge-depth") assert.ok(theme.includes(v + ":"), v);
  assert.ok(readFileSync(new URL("../../web/index.html", import.meta.url), "utf8").includes('href="css/dgedit.css"'));
  const js = readFileSync(new URL("../../web/js/blocks/diagram-edit.js", import.meta.url), "utf8");
  assert.ok(!/innerHTML|insertAdjacentHTML|setAttribute\("style"/.test(js), "글은 textContent 로만, 꾸밈은 CSSOM 으로만");
  assert.ok(!/https?:\/\/(?!www\.w3\.org\/2000\/svg")/.test(js), "밖 주소 없음(SVG 이름공간만)");
});

await run();
