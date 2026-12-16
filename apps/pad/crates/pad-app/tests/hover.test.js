// W6-4: 화면 관계와 원문 숫자 편집 계약. 계산 결과는 시험하지 않는다.
const test = require('node:test');
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const assert = require('node:assert/strict');
const { tokens, shiftNumber, relationIndex, create } = require('../web/hover.js');

test('숫자 토큰은 단위·음수·소수·지수 표기를 보존한다', () => {
  const source = 'F := -12.50 kN + .050e+03 N - 2';
  assert.deepEqual(tokens(source).filter(t => t.kind === 'number').map(t => t.text), ['-12.50', '.050e+03', '2']);
  for (const [before, steps, after] of [
    ['-12.50', 1, '-12.49'], ['.050e+03', 2, '.052e+03'], ['1.00E-09', -1, '0.99E-09'],
    ['-0.01', 1, '0.00'], ['0.00', -1, '-0.01'], ['999.99', 1, '1000.00'],
    ['0.100000000000000000', 1, '0.100000000000000001'],
  ]) assert.equal(shiftNumber(before, steps), after);
});
test('식별자·문자열·리터럴 첨자·진법 안 숫자는 조절하지 않는다', () => {
  assert.deepEqual(tokens('x_12 + x_{a2} + 0x1F + 0b10 + "2.50" + 3e-2').filter(t => t.kind === 'number').map(t => t.text), ['3e-2']);
  assert.deepEqual(tokens('x_12 + x_{a2}').filter(t => t.kind === 'name').map(t => t.text), ['x_12', 'x_{a2}']);
});
test('관계는 source 추측 없이 View defines·reads만 쓴다', () => {
  const index = relationIndex([{ id:'a', defines:['x'], reads:[] }, { id:'b', defines:['y'], reads:['x'] }, { id:'c', source:'x' }, { id:'d', defines:['x'], reads:['x'] }]);
  assert.deepEqual([...index.get('x')], [['a','defines'], ['b','reads'], ['d','both']]);
  assert.equal(index.has('y'), true);
});

// 브라우저와 같은 다중 처리기·초점·포인터 해제 대역. 실제 CSP/레이아웃/undo는 smoke 43에서 본다.
function harness(reply) {
  class El {
    constructor() { this.children=[]; this.dataset={}; this.attrs={}; this.listeners={}; this.textContent=''; }
    append(...xs) { this.children.push(...xs); }
    replaceChildren(...xs) { this.children=xs; }
    setAttribute(k,v) { this.attrs[k]=String(v); }
    addEventListener(k,f) { (this.listeners[k] ||= []).push(f); }
    remove() { this.removed=true; }
    focus() { doc.activeElement=this; this.fire('focus'); }
    setPointerCapture() {}
    releasePointerCapture() {}
    fire(k, extra={}) { const e={target:this, key:'', button:0, pointerId:1, clientX:0, preventDefault(){}, stopPropagation(){}, ...extra}; for(const f of this.listeners[k]||[]) f(e); }
  }
  require("./common/readonly_guard.cjs").guardReadonly(El);
  const doc = new El(); doc.createElement=()=>new El(); doc.activeElement=null;
  const host=new El(), calls=[], messages=[];
  const rows=new Map(['a','b','c'].map((id,i)=>[id,{ view:{id,kind:'math',source:i ? 'y := x + 1' : 'x := -12.50 kN',defines:[i?'y':'x'],reads:i?['x']:[]}, el:new El(),body:new El(),materialized:true }]));
  const state={id:'d',rows}; let allowed=true;
  const ui=create({document:doc,host,getDoc:()=>state,canAdjust:()=>allowed,apply:async op=>{ calls.push(op); return reply ? reply(op) : true; },say:t=>messages.push(t)});
  for(const row of rows.values()) ui.attach(row);
  ui.sync();
  const panel=rows.get('a').body.children.at(-1);
  const parts=panel.children[0].children;
  const name=parts.find(e=>e.dataset.hoverName==='x');
  const number=parts.find(e=>e.dataset.hoverNumber!==undefined);
  return {ui,doc,host,rows,state,calls,messages,name,number,allow:v=>allowed=v};
}
test('hover와 초점은 같은 테두리·표식, Esc는 문서 편집 없이 해제', () => {
  const h=harness(); h.name.fire('pointerenter');
  assert.equal(h.rows.get('a').el.dataset.relation,'defines');
  assert.equal(h.rows.get('b').el.dataset.relation,'reads');
  h.doc.fire('keydown',{key:'Escape'});
  assert.equal(h.rows.get('a').el.dataset.relation,undefined);
  h.name.focus(); assert.equal(h.rows.get('a').el.dataset.relation,'defines');
  assert.equal(h.calls.length,0);
});
test('끌기 미리 보기에는 op 0개, 놓을 때 set_source 하나', async () => {
  const h=harness(); h.number.fire('pointerdown');
  h.doc.fire('pointermove',{clientX:8}); h.doc.fire('pointermove',{clientX:24});
  assert.equal(h.number.textContent,'-12.47'); assert.equal(h.calls.length,0);
  assert.equal(h.rows.get('a').view.source,'x := -12.50 kN');
  h.doc.fire('pointerup',{clientX:24}); await Promise.resolve();
  assert.deepEqual(h.calls,[{op:'set_source',region:'a',source:'x := -12.47 kN'}]);
});
test('Esc·pointercancel·포인터 분실·원점 복귀는 op 없이 복원', () => {
  for (const end of ['Escape','pointercancel','lostpointercapture','origin']) {
    const h=harness(); h.number.fire('pointerdown'); h.doc.fire('pointermove',{clientX:16});
    if(end==='Escape') h.doc.fire('keydown',{key:end});
    else if(end==='lostpointercapture') h.number.fire(end);
    else if(end==='origin') { h.doc.fire('pointermove',{clientX:0}); h.doc.fire('pointerup'); }
    else h.doc.fire(end);
    assert.equal(h.calls.length,0); assert.equal(h.number.textContent,'-12.50');
  }
});
test('화살표 반복은 keyup 한 번에 op 하나, Esc는 취소', async () => {
  const h=harness(); h.number.fire('keydown',{key:'ArrowUp'}); h.number.fire('keydown',{key:'ArrowUp',repeat:true});
  assert.equal(h.calls.length,0); h.number.fire('keyup',{key:'ArrowUp'}); await Promise.resolve();
  assert.equal(h.calls.length,1); assert.equal(h.calls[0].source,'x := -12.48 kN');
  const c=harness(); c.number.fire('keydown',{key:'ArrowDown'}); c.doc.fire('keydown',{key:'Escape'}); c.number.fire('keyup',{key:'ArrowDown'});
  assert.equal(c.calls.length,0);
});
test('미확정 입력·편집 불가·외부 View 변경·문서 전환은 오래된 숫자를 보내지 않는다', () => {
  const h=harness(); h.allow(false); h.number.fire('pointerdown'); h.doc.fire('pointermove',{clientX:16}); h.doc.fire('pointerup'); assert.equal(h.calls.length,0);
  for(const change of [h=>h.rows.get('a').view.source='x := 9',h=>h.state.id='other',h=>h.rows.delete('a')]) {
    const h=harness(); h.number.fire('pointerdown'); h.doc.fire('pointermove',{clientX:16}); change(h); h.doc.fire('pointerup'); assert.equal(h.calls.length,0);
  }
});
test('재실체화·새 View 뒤 관계 색인은 갱신되고 초점 토큰은 보존된다', () => {
  const h=harness(); h.name.focus(); h.ui.attach(h.rows.get('a')); assert.equal(h.rows.get('a').body.children.length,1);
  h.rows.get('b').view.reads=[]; h.ui.sync(); assert.equal(h.rows.get('b').el.dataset.relation,undefined);
  h.ui.clear(); assert.equal(h.host.dataset.reacting,undefined);
});
test('확정 대기 동안 두 번째 끌기는 시작하지 않는다', async () => {
  let resolve; const h=harness(()=>new Promise(r=>{resolve=r;}));
  h.number.fire('pointerdown'); h.doc.fire('pointermove',{clientX:8}); h.doc.fire('pointerup');
  h.number.fire('pointerdown'); h.doc.fire('pointermove',{clientX:16}); h.doc.fire('pointerup');
  assert.equal(h.calls.length,1); resolve(true); await Promise.resolve();
});
test('새 View는 끌기 미리 보기를 취소하고 새 숫자를 유지한다', () => {
  const h=harness(); h.number.fire('pointerdown'); h.doc.fire('pointermove',{clientX:8});
  const row=h.rows.get('a'); row.view={...row.view,source:'x := -20.00 kN'};
  h.ui.attach(row); h.ui.sync();
  assert.equal(h.number.textContent,'-20.00'); assert.equal(h.calls.length,0);
});
test('범위 양끝 숫자와 영 단계는 글자 경계를 보존한다', () => {
  assert.deepEqual(tokens('i := 1..5').filter(t=>t.kind==='number').map(t=>t.text),['1','5']);
  assert.equal(shiftNumber('-0.00E+03',0),'-0.00E+03');
});
test('본문이 이어지는 리터럴 첨자와 정본 이름 별칭도 이름 하나로 밝힌다', () => {
  assert.deepEqual(tokens('H_{2}SO_{4} + 3').map(t=>[t.kind,t.text]),[['name','H_{2}SO_{4}'],['number','3']]);
  const h=harness(), row=h.rows.get('a');
  row.view={...row.view,source:'x_{1} := 2',defines:['x_1']}; h.ui.attach(row); h.ui.sync();
  const token=row.body.children.at(-1).children[0].children.find(e=>e.dataset.hoverName==='x_1');
  assert.ok(token); token.focus(); assert.equal(row.el.dataset.relation,'defines');
});
