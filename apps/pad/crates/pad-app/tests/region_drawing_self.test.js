// web/regions/drawing.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_drawing_self.test.js
const _path = require("node:path");
const mod = require("../web/regions/drawing.js");
const WEB_FILE = _path.join(__dirname, "../web/regions/drawing.js");
const WEB_DIR = _path.dirname(WEB_FILE);
const test=require('node:test'), assert=require('node:assert/strict'), fs=require('node:fs'), crypto=require('node:crypto');
const {core,controller,svg,register,mount,check}=mod;
const circle={id:'S8',type:'circle',c:[10,20],r:5};
class Element {
  constructor(tag,owner){this.tag=tag;this.ownerDocument=owner;this.children=[];this.attrs={};this.style={};this.value='';this.options=[];}
  setAttribute(k,v){this.attrs[k]=v;}
  getAttribute(k){return this.attrs[k];}
  append(...items){this.children.push(...items);this.options=this.children;}
  replaceChildren(...items){this.children=[];this.append(...items);}
  focus(){}
}
require("./common/readonly_guard.cjs").guardReadonly(Element);
const document={createElement(tag){return new Element(tag,this);},createElementNS(ns,tag){assert.equal(ns,'http://www.w3.org/2000/svg');return this.createElement(tag);}};
test('배포 번들은 D1 원문 지문과 일치하며 외부 import 없음',()=>{
  const source=fs.readFileSync(WEB_FILE,'utf8');
  for(const name of ['geom','hangul','input','shapes','snap','track','keys','session','constraints']) {
    // 지문은 윈도 체크아웃(CRLF) 바이트로 적혀 있다 — 리눅스(LF)에서도 같은 값이 나오게 줄 끝을 CRLF 로 맞춰 잰다.
    const bytes=fs.readFileSync(_path.join(__dirname, "../../../web/drawing", `${name}.js`),'utf8').replace(/\r?\n/g,'\r\n');
    assert.ok(source.includes(`D1 ${name}.js sha256 ${crypto.createHash('sha256').update(bytes).digest('hex')}`),`${name}.js 지문 다름`);
  }
  assert.doesNotMatch(source,/^import /m);
});
test('한글 명령·좌표 → 도형 하나당 set op 하나, 기존 id 보존',async()=>{
  const ops=[], c=controller('r',{shapes:[circle],constraints:[{future:true}]},async op=>ops.push(op));
  const drawing=new core.Drawing();drawing.counter=8;drawing.shapes.set('S8',circle);
  const session=new core.Session(drawing);session.feed('ㅣ');session.feed('0,0');
  assert.equal(ops.length,0);session.feed('10,0');
  await c.place({...c.spec,shapes:drawing.list()});
  assert.equal(ops.length,1);assert.equal(ops[0].spec.shapes[1].id,'S9');assert.deepEqual(ops[0].spec.constraints,[{future:true}]);
  assert.equal(await c.place(c.spec),false);
});
test('빈 입력·잘못된 반지름·중복 id 는 저장하지 않음',async()=>{
  const d=new core.Drawing(),s=new core.Session(d);s.feed('CIRCLE');s.feed('0,0');s.feed('-1');
  assert.equal(d.list().length,0);assert.match(s.message,/입력 오류/);
  assert.throws(()=>check({shapes:[circle,circle]}),/id/);
  assert.throws(()=>check({shapes:[{...circle,r:NaN}]}),/모양/);
  assert.throws(()=>check({shapes:null}),/배열/);
  assert.throws(()=>check({shapes:[{...circle,driving:'L'}]}),/치수/);
  s.cancel();assert.equal(s.active,false);
});
test('응답 대기 중 재확정 금지·실패 때 정본 유지·재시도',async()=>{
  let reject;const c=controller('r',{shapes:[]},()=>new Promise((_,r)=>{reject=r;}));
  const p=c.place({shapes:[circle]});await assert.rejects(c.place({shapes:[circle]}),/대기/);
  reject(Error('디스크 실패'));await assert.rejects(p,/디스크/);assert.deepEqual(c.spec,{shapes:[]});assert.equal(c.busy,false);
  const bad=controller('r',{shapes:[]},async()=>false);await assert.rejects(bad.place({shapes:[circle]}),/실패/);
});
test('놓기 후 외부 객체 변경은 전송·정본을 바꾸지 않음',async()=>{
  let done;const c=controller('r',{shapes:[]},()=>new Promise(r=>done=r));
  const next={shapes:[copyCircle()]};function copyCircle(){return JSON.parse(JSON.stringify(circle));}
  const p=c.place(next);next.shapes[0].r=99;done();await p;assert.equal(c.spec.shapes[0].r,5);
});
test('SVG 선·원·음의 호·치수, 평가 결과는 textContent',()=>{
  const spec={shapes:[circle,{id:'L',type:'line',p1:[-3,-4],p2:[10,4]},
    {id:'A',type:'arc',c:[0,0],r:2,start:30,sweep:-360},
    {id:'D',type:'dim',p1:[0,0],p2:[10,0],at:[5,3],label_expr:'L',driving:'L'}]};
  const root=svg(document,spec,[{id:'D',field:'label_expr',text:'<script>x</script>'}]);
  assert.equal(root.children.length,4);assert.equal(root.children[2].children[0].tag,'path');
  assert.equal(root.children[0].getAttribute('transform'),'scale(1,-1)');
  assert.equal(root.children[3].children.at(-1).textContent,'<script>x</script>');
  assert.equal(root.children[3].children.length,4);assert.doesNotMatch(JSON.stringify(root.attrs),/NaN|Infinity/);
});
test('빈·퇴화 도면 SVG 범위는 유한, 미평가 식은 명시',()=>{
  for(const shapes of [[],[{id:'L',type:'line',p1:[0,0],p2:[0,0]}]]) {
    const v=svg(document,{shapes}).getAttribute('viewBox').split(' ').map(Number);assert.ok(v.every(Number.isFinite));assert.ok(v[2]>0&&v[3]>0);
  }
  const root=svg(document,{shapes:[{...circle,label_expr:'X'}]});assert.match(root.children[0].children.at(-1).textContent,/미평가/);
});
test('등록·메뉴·인쇄 함수는 같은 SVG 사용, 미래 도형은 편집 안 함',()=>{
  let def;register({register(k,d){assert.equal(k,'drawing');def=d;}});
  assert.equal(def.menu,undefined,'넣기 메뉴 항목은 판 5단계에서 걷었다 — 도면 영역을 새로 넣는 진입점이 없다');
  const out=def.print(document,{id:'r',spec:{shapes:[circle]}});assert.equal(out.children[0].tag,'svg');
  assert.equal(def.draw({view:{spec:{shapes:[{id:'future',type:'future'}]}}}),false);
});
test('mount 명령 입력·식·로드, 실패 후 도형 복구',async()=>{
  const ops=[],parent=document.createElement('div');
  const ui=mount(document,parent,'r',{shapes:[]},{save:async op=>ops.push(op),evaluate:async()=>[]});
  await ui.feed('CIRCLE');await ui.feed('0,0');await ui.feed('5');assert.equal(ops.length,1);
  const box=parent.children[0],tools=box.children[0],pick=tools.children[5],label=tools.children[6],apply=tools.children[8];
  pick.value='S1';label.value='L/mm';apply.onclick();await new Promise(r=>setImmediate(r));
  assert.equal(ops.length,2);assert.equal(ops[1].spec.shapes[0].label_expr,'L/mm');
  ui.update({shapes:[circle]});assert.equal(ui.state.spec.shapes[0].id,'S8');
  await ui.feed('CIRCLE');await ui.feed('0,0');await ui.feed('2');assert.equal(ops.at(-1).spec.shapes[1].id,'S9');
});
test('끌기 이동 여러 번·놓기 한 번 = op 하나, 취소는 0',async()=>{
  const ops=[],parent=document.createElement('div');mount(document,parent,'r',{shapes:[circle]},{save:async op=>ops.push(op)});
  const surface=parent.children[0].children[1];surface.getBoundingClientRect=()=>({left:0,top:0,width:120,height:80});surface.setPointerCapture=()=>{};
  const target={closest:()=>({getAttribute:()=>circle.id})};
  const event=(x,y)=>({button:0,pointerId:1,clientX:x,clientY:y,target,preventDefault(){}});
  surface.onpointerdown(event(50,40));surface.onpointermove(event(55,40));surface.onpointermove(event(60,40));assert.equal(ops.length,0);
  surface.onpointerup();await new Promise(r=>setImmediate(r));assert.equal(ops.length,1);assert.notDeepEqual(ops[0].spec.shapes[0].c,circle.c);
  surface.onpointerdown(event(50,40));surface.onpointermove(event(60,40));surface.onpointercancel();assert.equal(ops.length,1);
});
test('연결 전 읽기 전용·저장 실패·동시 정본 갱신',async()=>{
  const parent=document.createElement('div'),readonly=mount(document,parent,'r',{shapes:[circle]});
  await readonly.feed('CIRCLE');assert.equal(readonly.state.spec.shapes.length,1);
  let done;const ui=mount(document,document.createElement('div'),'r',{shapes:[]},{save:()=>new Promise(r=>done=r)});
  await ui.feed('CIRCLE');await ui.feed('0,0');const pending=ui.feed('2');
  ui.update({shapes:[circle]});done();await pending;assert.equal(ui.state.spec.shapes[0].id,'S8');
  const bad=mount(document,document.createElement('div'),'r',{shapes:[]},{save:async()=>{throw Error('실패');}});
  await bad.feed('CIRCLE');await bad.feed('0,0');await bad.feed('2');assert.equal(bad.state.spec.shapes.length,0);
});
