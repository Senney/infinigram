// The diagram itself, with no drawing or browser code in it.
// Every change goes through apply(ops), which returns the ops that undo it. The editor uses it now;
// a file importer, a command line tool or an MCP server can use the same calls later.
//
// Box:   {id, kind, name, desc, code, x, y, w, h, kids, shape?, icon?, img?, color?, fs?, pts?, sw?}
//        x, y, w, h (and fs) are in the PARENT's units. The inside of any box is always 1000 units wide,
//        so each level has its own small coordinate space and depth costs no precision.
// Arrow: {id, from, to, label, dash?, heads?, color?}   from and to can be boxes at any depth.
//
// Ops: {t:'add', p, i?, n}  {t:'del', id}  {t:'set', id, v}  {t:'mv', id, p, i?, v?}
//      {t:'eadd', e, i?}    {t:'edel', id}  {t:'eset', id, v}  {t:'asset', id, v}
const UNIT=1000;
class Diagram{
  constructor(data){
    if(!data||!data.root||!Array.isArray(data.root.kids))throw new Error('This is not a diagram file.');
    this.root=data.root;this.edges=data.edges||[];this.assets=data.assets||{};this.byId=new Map;this.parent=new Map;this.edgeById=new Map;
    this._link(this.root,null);
    this.edges=this.edges.filter(e=>this.byId.has(e.from)&&this.byId.has(e.to)&&e.from!==e.to);
    this.edges.forEach(e=>this.edgeById.set(e.id,e));this._edges=null;this.rev=0;
  }
  _link(n,p){n.kids||=[];n.name??='';n.desc??='';n.code??='';
    if(p&&!(n.w>0&&n.h>0&&isFinite(n.x)&&isFinite(n.y)))throw new Error(`Box "${n.name}" has no usable size or position.`);
    if(this.byId.has(n.id))throw new Error('Two boxes share the id '+n.id);
    this.byId.set(n.id,n);this.parent.set(n.id,p);for(const k of n.kids)this._link(k,n)}
  _unlink(n){this.byId.delete(n.id);this.parent.delete(n.id);n.kids.forEach(k=>this._unlink(k))}
  toJSON(){return{version:2,root:this.root,edges:this.edges,assets:this.assets}}
  up(n){return this.parent.get(n.id)}
  path(n){const p=[];for(;n;n=this.up(n))p.push(n);return p.reverse()}
  inside(n,box){for(;n;n=this.up(n))if(n===box)return true;return false}
  shared(a,b){const A=this.path(a),B=this.path(b);let i=0;while(A[i]&&A[i]===B[i])i++;return A[i-1]}
  // Arrows to draw inside a box: those that join two of its boxes, and those that pass through its wall.
  edgesIn(n){
    if(!this._edges){const m=this._edges=new Map,put=(q,e)=>{const l=m.get(q.id);l?l.push(e):m.set(q.id,[e])};
      for(const e of this.edges){const a=this.byId.get(e.from),b=this.byId.get(e.to),top=this.shared(a,b);if(a===top||b===top)continue;
        put(top,e);for(let q of[a,b])for(q=this.up(q);q!==top;q=this.up(q))put(q,e)}}
    return this._edges.get(n.id)||[]}
  touching(boxes){return this.edges.filter(e=>boxes.some(n=>this.inside(this.byId.get(e.from),n)||this.inside(this.byId.get(e.to),n)))}
  apply(ops){
    const back=[];
    try{for(const op of ops)back.unshift(this._one(op))}
    catch(err){for(const op of back)this._one(op);throw err}
    this.rev++;return back}
  _need(id){const n=this.byId.get(id);if(!n)throw new Error('No box with id '+id);return n}
  _one(o){
    const swap=(q,v)=>{const was={};for(const k in v){was[k]=q[k];if(v[k]===undefined)delete q[k];else q[k]=v[k]}return was};
    switch(o.t){
      case'add':{const p=this._need(o.p),i=o.i??p.kids.length;this._link(o.n,p);p.kids.splice(i,0,o.n);this._edges=null;return{t:'del',id:o.n.id}}
      case'del':{const n=this._need(o.id),p=this.up(n);if(!p)throw new Error('The outermost box cannot be deleted.');
        const i=p.kids.indexOf(n);p.kids.splice(i,1);this._unlink(n);this._edges=null;return{t:'add',p:p.id,i,n}}
      case'set':return{t:'set',id:o.id,v:swap(this._need(o.id),o.v)};
      case'mv':{const n=this._need(o.id),from=this.up(n),to=this._need(o.p);if(!from||this.inside(to,n))throw new Error('A box cannot go inside itself.');
        const i=from.kids.indexOf(n);from.kids.splice(i,1);to.kids.splice(o.i??to.kids.length,0,n);this.parent.set(n.id,to);this._edges=null;
        return{t:'mv',id:n.id,p:from.id,i,v:swap(n,o.v||{})}}
      case'eadd':{this._need(o.e.from);this._need(o.e.to);if(this.edgeById.has(o.e.id))throw new Error('Two arrows share the id '+o.e.id);
        this.edges.splice(o.i??this.edges.length,0,o.e);this.edgeById.set(o.e.id,o.e);this._edges=null;return{t:'edel',id:o.e.id}}
      case'edel':{const e=this.edgeById.get(o.id);if(!e)throw new Error('No arrow with id '+o.id);const i=this.edges.indexOf(e);
        this.edges.splice(i,1);this.edgeById.delete(o.id);this._edges=null;return{t:'eadd',e,i}}
      case'eset':{const e=this.edgeById.get(o.id);if(!e)throw new Error('No arrow with id '+o.id);const r={t:'eset',id:o.id,v:swap(e,o.v)};this._edges=null;return r}
      case'asset':{const was=this.assets[o.id];if(o.v)this.assets[o.id]=o.v;else delete this.assets[o.id];return{t:'asset',id:o.id,v:was}}
      default:throw new Error('Unknown change '+o.t)}
  }
}
const interiorH=n=>UNIT*n.h/n.w;
if(typeof module!=='undefined')module.exports={Diagram,UNIT,interiorH};
