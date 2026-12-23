// node --test test/
const test=require('node:test'),assert=require('node:assert');
const {Diagram}=require('../model.js');
const box=(id,kids=[])=>({id,kind:'component',name:id,x:10,y:10,w:100,h:80,kids});
const fresh=()=>new Diagram({root:{id:'root',kind:'system',name:'r',w:1000,h:600,kids:[box('a',[box('a1'),box('a2')]),box('b',[box('b1')])]},edges:[{id:'e',from:'a1',to:'b1'},{id:'f',from:'a1',to:'a2'}]});
const same=(a,b)=>assert.deepStrictEqual(JSON.parse(JSON.stringify(a)),b);
test('every kind of change can be undone exactly',()=>{
  const d=fresh(),before=JSON.parse(JSON.stringify(d));
  const back=d.apply([{t:'set',id:'a',v:{name:'x',color:'red'}},{t:'add',p:'b1',n:box('n')},{t:'mv',id:'a2',p:'b',i:0,v:{x:5}},{t:'eadd',e:{id:'g',from:'n',to:'a'}},{t:'eset',id:'e',v:{label:'hi'}},{t:'edel',id:'f'},{t:'asset',id:'i',v:{name:'pic'}}]);
  assert.equal(d.byId.get('a').name,'x');assert.equal(d.up(d.byId.get('a2')).id,'b');d.apply(back);same(d,before)});
test('a failing batch changes nothing',()=>{const d=fresh(),before=JSON.parse(JSON.stringify(d));
  assert.throws(()=>d.apply([{t:'set',id:'a',v:{name:'x'}},{t:'del',id:'a2'},{t:'del',id:'nope'}]));same(d,before)});
test('a box cannot go inside itself',()=>{const d=fresh();assert.throws(()=>d.apply([{t:'mv',id:'a',p:'a1'}]))});
test('arrows show in the shared box and in each box they pass into',()=>{const d=fresh(),ids=n=>d.edgesIn(d.byId.get(n)).map(e=>e.id);
  assert.deepEqual(ids('root'),['e']);assert.deepEqual(ids('a').sort(),['e','f']);assert.deepEqual(ids('b'),['e'])});
test('bad files are refused',()=>{assert.throws(()=>new Diagram({}));assert.throws(()=>new Diagram({root:{id:'r',kids:[box('a'),box('a')]}}));assert.throws(()=>new Diagram({root:{id:'r',kids:[{id:'q',x:0,y:0,w:0,h:1}]}}))});
