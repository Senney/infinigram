{
const $=i=>document.getElementById(i),cv=$('c');let g=cv.getContext('2d');
const U=UNIT,KEY='zoom-diagram-v2';
const KINDS={app:'App',service:'Service',component:'Component',class:'Class',field:'Field',method:'Method',step:'Step',state:'State',database:'Database',table:'Table',column:'Column',queue:'Queue',external:'External system',actor:'Person',group:'Boundary',note:'Sticky note',text:'Text',ink:'Drawing',system:'System'};
const NEXT={system:'service',group:'service',app:'component',service:'component',component:'class',class:'method',method:'step',step:'step',database:'table',table:'column',column:'state',state:'state'};
const ROW={field:1,method:1,column:1},LEAF={note:1,text:1,ink:1};
const clamp=(v,a,b)=>v<a?a:v>b?b:v,lerp=(a,b,t)=>a+(b-a)*t,smooth=t=>(t=clamp(t,0,1),t*t*(3-2*t));
const calm=matchMedia('(prefers-reduced-motion:reduce)');
const uid=()=>'n'+Date.now().toString(36)+Math.random().toString(36).slice(2,7);
const el=(t,p={},...k)=>{const e=Object.assign(document.createElement(t),p);e.append(...k);return e};

// ---------- document, history, storage ----------
let D,past=[],future=[],S=[],selEdge=null,saveTimer,dirty=false,big=false;
const up=n=>D.up(n),isRoot=n=>n===D.root;
function store(){dirty=true;host?.dirty?.(true);if(big)return;clearTimeout(saveTimer);saveTimer=setTimeout(flush,500)}
let full=false;
function flush(){clearTimeout(saveTimer);saveTimer=0;if(big)return;try{localStorage.setItem(KEY,JSON.stringify(D));full=false}catch{if(!full)toast('This diagram is too large for the automatic copy. Use Menu, then Save.');full=true}}
addEventListener('pagehide',()=>saveTimer&&flush());
// Edits that share a tag (typing in one field) undo as one step.
function change(ops,tag){const back=D.apply(ops),last=past[past.length-1];
  if(tag&&last?.tag===tag)last.ops=[...back,...last.ops];else past.push({tag,ops:back});if(past.length>500)past.shift();future=[];after()}
function step(from,to){const h=from.pop();if(!h)return;to.push({ops:D.apply(h.ops)});after()}
const undo=()=>step(past,future),redo=()=>step(future,past);
function after(){S=S.filter(n=>D.byId.get(n.id)===n);if(selEdge&&!D.edgeById.has(selEdge.id))selEdge=null;
  if(D.byId.get(cam.f.id)!==cam.f){let n=cam.f;cam=frame(D.byId.get(n.id)||here0(n))}rebase();store();ui();draw()}
const here0=()=>D.root;
function load(data,keep){D=new Diagram(data);past=[];future=[];S=[];selEdge=null;pics.clear();big=D.byId.size>20000;where='';if(cam)cam=frame(D.root);if(keep){dirty=true;store()}else{dirty=false;host?.dirty?.(false)}}

// ---------- camera ----------
// The camera is held in the units of one box (cam.f). Crossing into or out of a box re-bases it there,
// so the numbers stay small and zoom has no numeric floor.
let memo=new Map; // screen positions worked out for this view
let W=800,H=600,cam=null,tool='v',flight=null,touring=0;
const inset=()=>!$('lib').hidden&&W>900?276:0;
function outOf(c){const n=c.f,s=n.w/U;return{f:up(n),x:n.x+c.x*s,y:n.y+c.y*s,k:c.k/s}}
function into(c,n){const s=n.w/U;return{f:n,x:(c.x-n.x)/s,y:(c.y-n.y)/s,k:c.k*s}}
function rebase(){
  memo=new Map;
  for(;;){const hw=W/2/cam.k,hh=H/2/cam.k;if(up(cam.f)&&(cam.x-hw<0||cam.y-hh<0||cam.x+hw>U||cam.y+hh>interiorH(cam.f)))cam=outOf(cam);else break}
  for(;;){const hw=W/2/cam.k,hh=H/2/cam.k,n=cam.f.kids.find(q=>!LEAF[q.kind]&&cam.x-hw>=q.x&&cam.y-hh>=q.y&&cam.x+hw<=q.x+q.w&&cam.y+hh<=q.y+q.h);if(!n)break;cam=into(cam,n)}
  if(isRoot(cam.f)){const b=extent(D.root);cam.k=Math.max(cam.k,Math.min(W/b.w,H/b.h)*.3);cam.x=clamp(cam.x,b.x-b.w*.6,b.x+b.w*1.6);cam.y=clamp(cam.y,b.y-b.h*.6,b.y+b.h*1.6)}
}
// The outermost canvas has no walls: its extent is wherever its boxes are.
let extRev=-1,extRoot,ext;
function extent(n){if(!isRoot(n))return{x:0,y:0,w:U,h:interiorH(n)};
  if(extRev===D.rev&&extRoot===D)return ext;extRev=D.rev;extRoot=D;
  let x0=0,y0=0,x1=U,y1=interiorH(n);for(const k of n.kids){x0=Math.min(x0,k.x-40);y0=Math.min(y0,k.y-40);x1=Math.max(x1,k.x+k.w+40);y1=Math.max(y1,k.y+k.h+40)}
  return ext={x:x0,y:y0,w:x1-x0,h:y1-y0}}
function zoomAt(px,py,z){stop();const wx=cam.x+(px-W/2)/cam.k,wy=cam.y+(py-H/2)/cam.k;cam.k*=z;cam.x=wx-(px-W/2)/cam.k;cam.y=wy-(py-H/2)/cam.k;rebase();draw()}
function pan(dx,dy){cam.x-=dx/cam.k;cam.y-=dy/cam.k;rebase();draw()}
function frame(n){if(LEAF[n.kind])n=up(n);const top=64,bot=76,L=inset(),b=extent(n),m=isRoot(n)?.98:.93,k=Math.min((W-L)*m/b.w,(H-top-bot)*m/b.h);return{f:n,x:b.x+b.w/2-L/2/k,y:b.y+b.h/2-(top-bot)/2/k,k}}
function stop(){if(flight){cancelAnimationFrame(flight.raf);flight.done(false);flight=null}touring=0}
// Long trips go in stages, so each stage is worked out close to where it happens.
async function fly(n){
  if(flight){cancelAnimationFrame(flight.raf);flight.done(false);flight=null}
  if(LEAF[n.kind])n=up(n);
  const a=D.path(cam.f),b=D.path(n),top=D.shared(cam.f,n),i=a.indexOf(top),MAX=5,stops=[];
  for(let d=a.length-1-MAX;d>i;d-=MAX)stops.push(a[d]);if(stops.length)stops.push(top);
  for(let d=i+MAX;d<b.length-1;d+=MAX)stops.push(b[d]);stops.push(n);
  for(const s of stops)if(!await hop(s))return false;return true}
// Smooth zoom and pan path (van Wijk and Nuij, 2003), in the nearest shared parent.
function hop(n){return new Promise(done=>{
  const to=frame(n);
  if(calm.matches){cam=to;rebase();draw();return done(true)}
  const a=D.shared(cam.f,n),bring=c=>{while(c.f!==a)c=outOf(c);return c},p=bring({...cam}),q=bring(to),w0=W/p.k,w1=W/q.k,dx=q.x-p.x,dy=q.y-p.y,d2=dx*dx+dy*dy,d=Math.sqrt(d2),R=1.3;
  let len,at;
  if(d<Math.min(w0,w1)*1e-3){len=Math.log(w0/w1)/R;at=s=>[len?s/len:1,w0*Math.exp(-R*s)]}
  else{const b0=(w1*w1-w0*w0+R**4*d2)/(2*w0*R*R*d),b1=(w1*w1-w0*w0-R**4*d2)/(2*w1*R*R*d),r0=-Math.asinh(b0),r1=-Math.asinh(b1);len=(r1-r0)/R;
    const ch=Math.cosh(r0),sh=Math.sinh(r0);at=s=>[w0/(R*R*d)*(ch*Math.tanh(R*s+r0)-sh),w0*ch/Math.cosh(R*s+r0)]}
  const T=clamp(Math.abs(len)*420,300,2600);let t0;
  const tick=t=>{t0??=t;const u=clamp((t-t0)/T,0,1);
    if(u===1)cam=to;else{const e=u<.5?2*u*u:1-2*(1-u)*(1-u),[f,w]=at(e*len);cam={f:a,x:p.x+dx*f,y:p.y+dy*f,k:W/w}}
    rebase();draw();if(u<1)flight.raf=requestAnimationFrame(tick);else{flight=null;done(true)}};
  flight={done,raf:requestAnimationFrame(tick)}})}

// ---------- screen geometry ----------
function space(n){ // where the inside of n starts on screen, and pixels per unit there
  let r=memo.get(n);if(r)return r;
  let c=cam.f,s=memo.get(c);if(!s)memo.set(c,s={x:W/2-cam.x*cam.k,y:H/2-cam.y*cam.k,k:cam.k});
  if(n===c)return s;
  if(!memo.has(D.root))for(let p;p=up(c);c=p){const k=s.k/(c.w/U);memo.set(p,s={k,x:s.x-c.x*k,y:s.y-c.y*k})}
  r=memo.get(n);if(r)return r;
  const p=space(up(n)),k=p.k*n.w/U;memo.set(n,r={x:p.x+n.x*p.k,y:p.y+n.y*p.k,k});return r}
function rect(n){const s=space(n);return{x:s.x,y:s.y,w:U*s.k,h:interiorH(n)*s.k}}
function openAt(n,r){if(isRoot(n))return 1;if(LEAF[n.kind])return 0;const m=ROW[n.kind]?r.h*2.1:Math.min(r.w,r.h*1.5);return n.kind==='group'?smooth((m-70)/50):smooth((m-250)/170)}
const openness=n=>openAt(n,rect(n));
const over=(r,x,y)=>x>=r.x&&y>=r.y&&x<=r.x+r.w&&y<=r.y+r.h;
const covers=r=>r.x<=0&&r.y<=0&&r.x+r.w>=W&&r.y+r.h>=H;
function anchor(n,top){ // an arrow end glides from a closed box to the part inside it as the box opens
  const p=D.path(n);let i=p.indexOf(top)+1,r=rect(p[i]),mid=!!p[i].shape&&p[i].shape!=='cylinder';
  for(;i<p.length-1;i++){const o=openAt(p[i],rect(p[i]));if(!o)break;const q=rect(p[i+1]);r={x:lerp(r.x,q.x,o),y:lerp(r.y,q.y,o),w:lerp(r.w,q.w,o),h:lerp(r.h,q.h,o)};if(o===1)mid=!!p[i+1].shape&&p[i+1].shape!=='cylinder'}
  r.mid=mid&&openAt(p[i],rect(p[i]))<1;return r}

// ---------- colours ----------
let P={};
function theme(){const s=document.body.appendChild(document.createElement('i')),ld=(a,b)=>{s.style.color=`light-dark(${a},${b})`;return getComputedStyle(s).color};
  P={bg:ld('#e7e4df','#171513'),ink:ld('#171513','#f1eeea'),dim:ld('#5f5a54','#aaa39b'),line:ld('#a39d94','#5b554e'),hot:ld('#c8371e','#ff7a5e'),
    white:ld('#ffffff','#26231f'),stone:ld('#f3f1ed','#1e1b18'),row:ld('#f0ede8','#312d28'),deep:ld('#12444d','#0e363e'),deepInk:ld('#ffffff','#eafcff'),deepDim:ld('#b5d3d8','#a5c9cf'),
    code:ld('#201d1a','#0e0c0b'),codeInk:'#f3efe9',ext:ld('#d3cec6','#2b2723'),state:ld('#ffd9cf','#5a2417'),note:ld('#ffe08a','#5c4710'),queue:ld('#f7d9a0','#4f3b16'),fill:{},pen:{}};
  for(const k in COLORS){P.fill[k]=ld(COLORS[k][0],COLORS[k][1]);P.pen[k]=ld(COLORS[k][2],COLORS[k][3])}s.remove();
  $('swatches').replaceChildren(...['',...Object.keys(COLORS)].map(c=>{const b=el('button',{type:'button',title:c||'Default',onclick:()=>paintWith(c)});b.dataset.c=c;b.style.background=c?P.fill[c]:P.white;b.setAttribute('aria-label',c||'Default colour');return b}))}
function look(n){
  if(n.color&&!LEAF[n.kind]&&n.kind!=='group'){const d=n.color==='dark';return{fill:P.fill[n.color],ink:d?'#f6f2ec':P.ink,dim:d?'#c9c2b8':P.ink}}
  switch(n.kind){
  case'database':return{fill:P.deep,ink:P.deepInk,dim:P.deepDim};
  case'component':return{fill:P.stone,ink:P.ink,dim:P.dim};
  case'field':case'method':case'column':return{fill:P.row,ink:P.ink,dim:P.dim};
  case'external':return{fill:P.ext,ink:P.ink,dim:P.dim,dash:1};
  case'queue':return{fill:P.queue,ink:P.ink,dim:P.ink};
  case'state':return{fill:P.state,ink:P.ink,dim:P.ink};
  case'note':return{fill:n.color?P.fill[n.color]:P.note,ink:n.color==='dark'?'#f6f2ec':P.ink,dim:P.dim};
  case'system':return{fill:P.bg,ink:P.ink,dim:P.dim};
  case'group':{let q=up(n);while(q.kind==='group')q=up(q);const s=look(q);return{fill:s.fill,ink:s.ink,dim:s.dim,dash:1,clear:1}}
  default:return{fill:P.white,ink:P.ink,dim:P.dim}}}

// ---------- drawing ----------
const SANS='"Schibsted Grotesk",system-ui,sans-serif',MONO='"JetBrains Mono",ui-monospace,monospace';
const font=(px,w=400,mono)=>{g.font=`${w} ${px.toFixed(1)}px ${mono?MONO:SANS}`;g.letterSpacing=mono?'0.01px':'0px'}; // the tiny spacing turns off joined-up code symbols
function box(x,y,w,h,r){ // huge boxes are cut to just past the screen, so far-off corners stay exact
  const m=60,x1=Math.max(x,-m),y1=Math.max(y,-m),x2=Math.min(x+w,W+m),y2=Math.min(y+h,H+m);g.beginPath();g.roundRect(x1,y1,Math.max(0,x2-x1),Math.max(0,y2-y1),r)}
function shapePath(s,{x,y,w,h}){
  g.beginPath();const cx=x+w/2,cy=y+h/2;
  if(s==='ellipse')g.ellipse(cx,cy,w/2,h/2,0,0,7);
  else if(s==='diamond'){g.moveTo(cx,y);g.lineTo(x+w,cy);g.lineTo(cx,y+h);g.lineTo(x,cy);g.closePath()}
  else if(s==='hexagon'){const d=Math.min(w*.16,h*.4);g.moveTo(x+d,y);g.lineTo(x+w-d,y);g.lineTo(x+w,cy);g.lineTo(x+w-d,y+h);g.lineTo(x+d,y+h);g.lineTo(x,cy);g.closePath()}
  else if(s==='slant'){const d=Math.min(w*.12,h*.4);g.moveTo(x+d,y);g.lineTo(x+w,y);g.lineTo(x+w-d,y+h);g.lineTo(x,y+h);g.closePath()}
  else if(s==='pill')g.roundRect(x,y,w,h,Math.min(w,h)/2);
  else if(s==='cylinder'){const e=h*.09;g.moveTo(x,y+e);g.ellipse(cx,y+e,w/2,e,0,Math.PI,2*Math.PI);g.lineTo(x+w,y+h-e);g.ellipse(cx,y+h-e,w/2,e,0,0,Math.PI);g.closePath()}
  else g.roundRect(x,y,w,h,Math.min(10,w*.03))}
function wrap(t,w,max){const out=[];for(const para of t.split('\n')){let l='';for(const word of para.split(/ +/)){const n=l?l+' '+word:word;if(l&&g.measureText(n).width>w){out.push(l);l=word}else l=n}out.push(l);if(out.length>=max)break}return out.slice(0,max)}
function cut(t,w){if(g.measureText(t).width<=w)return t;let a=0,b=t.length;while(a<b){const m=(a+b+1)>>1;g.measureText(t.slice(0,m)+'…').width<=w?a=m:b=m-1}return t.slice(0,a)+'…'}
const paths=new Map,pics=new Map;
function icon(name,x,y,s,color){let p=paths.get(name);if(!p){if(!ICONS[name])return;paths.set(name,p=new Path2D(ICONS[name][0]))}
  g.save();g.translate(x,y);g.scale(s/24,s/24);g.strokeStyle=color;g.lineWidth=1.75;g.lineCap=g.lineJoin='round';g.stroke(p);g.restore()}
function picture(id,x,y,w,h){let i=pics.get(id);if(!i){const a=D.assets[id];if(!a)return;i=new Image;i.onload=draw;i.src=a.src;pics.set(id,i)}
  if(!i.complete||!i.naturalWidth)return;const k=Math.min(w/i.naturalWidth,h/i.naturalHeight),iw=i.naturalWidth*k,ih=i.naturalHeight*k;g.drawImage(i,x+(w-iw)/2,y+(h-ih)/2,iw,ih)}
const plural=(w,n)=>n===1?w:/(ss|x|ch)$/.test(w)?w+'es':/person$/.test(w)?'people':w+'s';
let shown=0;
function paint(n,alpha,host){
  const r=rect(n);if(r.x>W||r.y>H||r.x+r.w<0||r.y+r.h<0||(r.w<2&&r.h<2))return;
  shown++;g.globalAlpha=alpha;
  if(LEAF[n.kind])return leaf(n,r,alpha,host);
  const root=isRoot(n),o=openAt(n,r),t=Math.min(1,o*2),c=1-t,s=look(n),head=Math.min(70,interiorH(n)*.2)*r.w/U,sh=n.shape||'',bare=sh==='icon';
  if(!root){
    const all=covers(r);
    if(o>0){g.globalAlpha=alpha*Math.min(1,sh?2*o:1);box(r.x,r.y,r.w,r.h,Math.min(10,r.w*.03));if(!s.clear){g.fillStyle=s.fill;g.fill()}else if(n.color){g.globalAlpha*=.35;g.fillStyle=P.fill[n.color];g.fill();g.globalAlpha=alpha}
      if(!all){g.lineWidth=ROW[n.kind]?.5:1.25;g.strokeStyle=s.clear?s.dim:P.line;if(s.dash)g.setLineDash([6,4]);g.stroke();g.setLineDash([])}}
    if((sh||!o)&&o<1&&!bare){g.globalAlpha=alpha*Math.min(1,2-2*o);shapePath(sh,r);if(!s.clear){g.fillStyle=s.fill;g.fill()}
      if(r.w>8){g.lineWidth=ROW[n.kind]?.5:1.25;g.strokeStyle=P.line;if(s.dash)g.setLineDash([6,4]);g.stroke();g.setLineDash([]);
        if(sh==='cylinder'){const e=r.h*.09;g.beginPath();g.ellipse(r.x+r.w/2,r.y+e,r.w/2,e,0,0,Math.PI);g.strokeStyle=s.dim;g.stroke()}}}
  }
  if(!root&&r.w>30)label(n,r,s,t,c,head,alpha,sh,bare,host);
  if(o<=.5)return;
  const a=alpha*(2*o-1),past0=root?null:r;
  if(n.code&&!n.kids.length){g.globalAlpha=a;const lines=n.code.split('\n'),long=Math.max(...lines.map(l=>l.length),24),pad=.03*r.w,top=r.y+head*1.05,bw=r.w-2*pad,bh=r.h-head*1.05-pad*.7;
    if(bh>8){box(r.x+pad,top,bw,bh,8);g.fillStyle=P.code;g.fill();
      const px=Math.min(bw*.94/(long*.602),bh*.9/(lines.length*1.5),r.w*.03);
      if(px>3){font(px,400,1);g.fillStyle=P.codeInk;g.textBaseline='middle';const y0=top+(bh-lines.length*px*1.5)/2;
        lines.forEach((l,i)=>{const y=y0+(i+.5)*px*1.5;if(y>-px&&y<H+px)g.fillText(l,r.x+pad+bw*.03,y)})}}}
  for(const e of D.edgesIn(n))paintEdge(e,n,r,a,s,past0);
  for(const q of n.kids)paint(q,a,s);
  if(!n.kids.length&&!n.code&&(r.w>300||root)&&!edit){g.globalAlpha=a*smooth((r.w-300)/200);g.textAlign='center';g.textBaseline='middle';font(clamp(r.w*.022,13,18));g.fillStyle=s.dim;
    g.fillText(root?'Drag a shape in, or press B and draw a box.':'Empty so far. Draw in here, or drag a shape in.',r.x+r.w/2,r.y+r.h*.55);g.textAlign='left'}
}
function label(n,r,s,o,c,head,alpha,sh,bare,host){
  g.textBaseline='middle';
  if(ROW[n.kind]){ // one line: name on the left, type on the right
    const px=Math.min(lerp(Math.min(r.h*.42,r.w*.045),clamp(head*.55,12,26),o),26),y=lerp(r.y+r.h/2,r.y+head*.62,o);if(px<3.5)return;
    g.globalAlpha=alpha;font(px,600,1);g.fillStyle=s.ink;g.fillText(cut(n.name,r.w*.6),r.x+r.w*.025,y);
    if(n.desc){font(px*.9,400,1);g.fillStyle=s.dim;g.textAlign='right';g.fillText(cut(n.desc,r.w*.34),r.x+r.w*.975,y);g.textAlign='left'}return}
  const px0=clamp(Math.min(r.w*.095,r.h*.15),0,26),px1=clamp(head*.42,13,30),center=bare||(sh&&sh!=='cylinder'),pic=n.img||n.icon;
  const ink=bare&&o<.5?host?.ink||s.ink:s.ink,dim=bare&&o<.5?host?.dim||s.dim:s.dim;
  let px=lerp(bare?clamp(Math.min(r.w*.13,r.h*.14),0,20):px0,px1,o);if(px<=3){if(bare&&c>0&&r.w>6){g.globalAlpha=alpha*c;mark(n,r.x+r.w*.2,r.y+r.h*.1,r.w*.6,r.h*.6,ink)}return}
  g.globalAlpha=alpha;font(px,700);const max=r.w*(sh==='diamond'?.66:.88);let tw=g.measureText(n.name).width;if(tw>max){px*=max/tw;font(px,700);tw=max}
  const at0=bare?.86:center?(pic?.56:n.desc?.42:.5):n.kind==='step'?.36:pic?.45:sh==='cylinder'?.36:.3;
  const y0=r.y+r.h*at0,x=lerp(center?r.x+(r.w-tw)/2:r.x+r.w*.07,r.x+r.w*.028,o),y=lerp(y0,r.y+head*.6,o);
  g.fillStyle=ink;g.fillText(n.name,x,y);
  if(c>.02){g.globalAlpha=alpha*c;
    if(pic){if(bare)mark(n,r.x+r.w*.15,r.y+r.h*.06,r.w*.7,r.h*.66,ink);
      else{const m=Math.min(r.h*.24,r.w*.2);if(sh==='cylinder')mark(n,r.x+r.w*.93-m,r.y+r.h*.24,m,m,ink);else mark(n,center?r.x+(r.w-m)/2:r.x+r.w*.07,r.y+r.h*(center?.2:.11),m,m,ink)}}
    const d=px0*.64;if(d>4&&!bare){font(d);g.fillStyle=dim;if(center)g.textAlign='center';wrap(n.desc,r.w*(sh==='diamond'?.5:.86),n.kind==='step'||center?2:pic?2:3).forEach((l,i)=>g.fillText(l,center?r.x+r.w/2:r.x+r.w*.07,y0+px0*(1.15+i*.82)));g.textAlign='left';
      if(!center&&n.kind!=='step'&&n.kids.length){const ks={};for(const q of n.kids)if(!LEAF[q.kind])ks[q.kind]=(ks[q.kind]||0)+1;const top=Object.entries(ks).sort((a,b)=>b[1]-a[1])[0];
        if(top)g.fillText(top[1]+' '+plural(KINDS[top[0]].toLowerCase(),top[1])+' inside',r.x+r.w*.07,r.y+r.h*.87)}}}
  if(o>.02&&n.desc){g.globalAlpha=alpha*o;font(px1*.66);g.fillStyle=s.dim;const room=r.w*.94-tw-px1*1.2;if(room>70)g.fillText(cut(n.desc,room),x+tw+px1*.8,y+px1*.08)}
}
function mark(n,x,y,w,h,color){if(n.img)picture(n.img,x,y,w,h);else if(n.icon){const m=Math.min(w,h);icon(n.icon,x+(w-m)/2,y+(h-m)/2,m,color)}}
function leaf(n,r,alpha,host){
  const k=r.w/n.w;
  if(n.kind==='ink'){ // points are 0..1000 across the drawing's own box
    if(r.w>4e6)return;const p=n.pts,s=r.w/U;g.strokeStyle=n.color?P.pen[n.color]:host.ink;g.lineWidth=Math.max(.6,n.sw*k);g.lineCap=g.lineJoin='round';g.beginPath();g.moveTo(r.x+p[0]*s,r.y+p[1]*s);
    for(let i=2;i<p.length-2;i+=2)g.quadraticCurveTo(r.x+p[i]*s,r.y+p[i+1]*s,r.x+(p[i]+p[i+2])/2*s,r.y+(p[i+1]+p[i+3])/2*s);
    g.lineTo(r.x+p[p.length-2]*s,r.y+p[p.length-1]*s);g.stroke();return}
  g.textBaseline='middle';
  if(n.kind==='text'){const px=n.fs*k;if(px<2.5||px>4000||edit?.n===n)return;font(px,500);g.fillStyle=n.color?P.pen[n.color]:host.ink;n.name.split('\n').forEach((l,i)=>g.fillText(l,r.x,r.y+(i+.5)*px*1.3));return}
  const s=look(n);g.fillStyle='#0002';box(r.x+2,r.y+3,r.w,r.h,3);g.fill();g.fillStyle=s.fill;box(r.x,r.y,r.w,r.h,3);g.fill();
  let px=r.w*.095;if(px<3||edit?.n===n)return;let lines;for(let i=0;i<8;i++){font(px,500);lines=wrap(n.name,r.w*.86,60);if(lines.length*px*1.3<r.h*.88)break;px*=.85}
  g.fillStyle=s.ink;lines.forEach((l,i)=>g.fillText(l,r.x+r.w*.07,r.y+r.h*.07+(i+.5)*px*1.3))}

let edgeHits=[],routes=new Map;
function route(A,B){
  const y0=Math.max(A.y,B.y),y1=Math.min(A.y+A.h,B.y+B.h),x0=Math.max(A.x,B.x),x1=Math.min(A.x+A.w,B.x+B.w),ax=A.x+A.w/2,ay=A.y+A.h/2,bx=B.x+B.w/2,by=B.y+B.h/2;
  const right=B.x>=A.x+A.w,left=A.x>=B.x+B.w,below=B.y>=A.y+A.h,above=A.y>=B.y+B.h;
  // where a straight line can meet both boxes; round and pointed shapes are only met at their middle
  const line=(lo,hi,am,bm,min)=>{if(hi-lo<=min)return null;if(A.mid)return am>lo&&am<hi&&(!B.mid||Math.abs(am-bm)<3)?am:null;if(B.mid)return bm>lo&&bm<hi?bm:null;return(lo+hi)/2};
  if(right||left){const p=right?A.x+A.w:A.x,q=right?B.x:B.x+B.w,y=line(y0,y1,ay,by,Math.min(A.h,B.h)*.25);if(y!==null)return[[p,y],[q,y]];
    if(!((below||above)&&Math.abs(q-p)<Math.min(A.w,B.w)*.15)){const m=(p+q)/2;return[[p,ay],[m,ay],[m,by],[q,by]]}}
  if(below||above){const p=below?A.y+A.h:A.y,q=below?B.y:B.y+B.h,x=line(x0,x1,ax,bx,Math.min(A.w,B.w)*.25);if(x!==null)return[[x,p],[x,q]];const m=(p+q)/2;return[[ax,p],[ax,m],[bx,m],[bx,q]]}
  return null}
function paintEdge(e,n,T,al,s,clip){
  if(al<.02)return;let R=routes.get(e);
  if(R===undefined){const a=D.byId.get(e.from),b=D.byId.get(e.to),top=D.shared(a,b),raw=route(anchor(a,top),anchor(b,top)),M=4000; // every piece is level or upright, so far-off ends can be pulled in safely
    routes.set(e,R=raw&&{pts:raw.map(([x,y])=>[clamp(x,-M,W+M),clamp(y,-M,H+M)]),top,wide:rect(top).w,labelled:false})}
  if(!R)return;const{pts,top}=R;
  if(Math.max(...pts.map(p=>p[0]))<0||Math.min(...pts.map(p=>p[0]))>W||Math.max(...pts.map(p=>p[1]))<0||Math.min(...pts.map(p=>p[1]))>H)return;
  const on=selEdge===e||S.some(q=>q.id===e.from||q.id===e.to),color=on?P.hot:e.color?P.pen[e.color]:s.ink,size=clamp((n===top?T.w:R.wide)/900,.25,1),cutTo=n!==top&&clip;
  if(cutTo){g.save();box(clip.x,clip.y,clip.w,clip.h,0);g.clip()}
  g.globalAlpha=al;g.strokeStyle=g.fillStyle=color;g.lineWidth=(on?2.5:1.6)*size;if(e.dash)g.setLineDash([7*size,5*size]);
  g.beginPath();g.moveTo(...pts[0]);for(let i=1;i<pts.length-1;i++){const h=(p,q)=>Math.hypot(p[0]-q[0],p[1]-q[1])/2;g.arcTo(...pts[i],...pts[i+1],Math.min(10*size,h(pts[i],pts[i+1]),h(pts[i],pts[i-1])))}g.lineTo(...pts[pts.length-1]);g.stroke();g.setLineDash([]);
  const tip=(z,y)=>{const a=Math.atan2(z[1]-y[1],z[0]-y[0]),l=10*size;g.beginPath();g.moveTo(...z);for(const q of[-.42,.42])g.lineTo(z[0]-l*Math.cos(a+q),z[1]-l*Math.sin(a+q));g.fill()};
  if(e.heads!=='none')tip(pts[pts.length-1],pts[pts.length-2]);if(e.heads==='both')tip(pts[0],pts[1]);
  let best=null;for(let i=1;i<pts.length;i++){const p=pts[i-1],q=pts[i];
    if(Math.max(p[0],q[0])<0||Math.min(p[0],q[0])>W||Math.max(p[1],q[1])<0||Math.min(p[1],q[1])>H)continue;
    if(n===top||!R.labelled)edgeHits.push([e,p,q]);const x0=clamp(p[0],inset(),W),x1=clamp(q[0],inset(),W),y0=clamp(p[1],60,H-70),y1=clamp(q[1],60,H-70),len=Math.hypot(x1-x0,y1-y0);
    if(!best||len>best.len+1)best={len,x:(x0+x1)/2,y:(y0+y1)/2,flat:Math.abs(x1-x0)>Math.abs(y1-y0)}}
  if(e.label&&best&&!R.labelled){R.labelled=true;const px=clamp(R.wide*.0135,0,14);if(px>6){font(px,500);const w=g.measureText(e.label).width+px*.9;
    if(!best.flat||best.len>=w*.8||on){const up=best.flat&&best.len<w+px*2?px*1.1:0;
      if(!up){g.fillStyle=s.fill;g.beginPath();g.roundRect(best.x-w/2,best.y-px*.8,w,px*1.6,4);g.fill()}g.fillStyle=color;g.textAlign='center';g.textBaseline='middle';g.fillText(e.label,best.x,best.y-up);g.textAlign='left'}}}
  if(cutTo)g.restore()}
const boundsOf=ns=>{let x0=1/0,y0=1/0,x1=-1/0,y1=-1/0;for(const n of ns){const r=rect(n);x0=Math.min(x0,r.x);y0=Math.min(y0,r.y);x1=Math.max(x1,r.x+r.w);y1=Math.max(y1,r.y+r.h)}return{x:x0,y:y0,w:x1-x0,h:y1-y0}};
let queued=0,drag=null,where='',ms=0,edit=null;
function draw(){if(!queued)queued=requestAnimationFrame(()=>{queued=0;render()})}
function scene(scale){memo=new Map;routes=new Map;edgeHits=[];shown=0;g.setTransform(scale,0,0,scale,0,0);g.globalAlpha=1;
  let start=cam.f;while(up(start)&&!(covers(rect(start))&&openness(start)===1))start=up(start);
  g.fillStyle=P.bg;g.fillRect(0,0,W,H);g.textAlign='left';let base=start;while(base.kind==='group'){base=up(base)}if(!isRoot(base)){g.fillStyle=look(base).fill;g.fillRect(0,0,W,H)}
  paint(start,1,look(start));g.globalAlpha=1}
function ring(r,m=3){box(r.x-m,r.y-m,r.w+2*m,r.h+2*m,Math.min(12,r.w*.2+m));g.stroke()}
function render(){
  const t=performance.now();scene(Math.min(devicePixelRatio||1,2));
  g.lineWidth=2.5;g.strokeStyle=g.fillStyle=P.hot;
  for(const n of S){const r=rect(n);if(r.w>3)ring(r)}
  if(S.length===1&&movable(S[0])&&S[0].kind!=='ink'){const r=rect(S[0]);if(r.w>24)g.fillRect(r.x+r.w-4,r.y+r.h-4,11,11)}
  if(drag?.mode==='draw'||drag?.mode==='band'){const q=drag.box;g.lineWidth=2;g.setLineDash([7,5]);g.strokeRect(q.x,q.y,q.w,q.h);g.setLineDash([])}
  if(drag?.mode==='ink'){g.strokeStyle=look(drag.p).ink;g.lineWidth=2.5;g.lineCap=g.lineJoin='round';g.beginPath();drag.pts.forEach((p,i)=>i?g.lineTo(...p):g.moveTo(...p));g.stroke()}
  if(drag?.mode==='link'){const r=rect(drag.n),o=hit(drag.px,drag.py);g.beginPath();g.moveTo(r.x+r.w/2,r.y+r.h/2);g.lineTo(drag.px,drag.py);g.stroke();ring(r);if(canLink(drag.n,o))ring(rect(o))}
  if(drag?.guides){g.lineWidth=1;for(const[a,b,c,d]of drag.guides){g.beginPath();g.moveTo(a,b);g.lineTo(c,d);g.stroke()}}
  if(drag?.into){g.lineWidth=3;ring(rect(drag.into),-4)}
  ms=performance.now()-t;crumbs()}
function here(){let n=cam.f;for(;;){let q=null;for(const k of n.kids){if(LEAF[k.kind])continue;const r=rect(k);if(over(r,W/2,H/2)&&(r.w>W*.55||r.h>H*.6)&&openAt(k,r)>.5){q=k;break}}if(!q)return n;n=q}}
function crumbs(){
  const p=D.path(here()),key=p.map(q=>q.id+q.name).join('/');
  if(key!==where){where=key;const list=p.length>9?[p[0],null,...p.slice(-6)]:p;
    $('crumbs').replaceChildren(...list.map(q=>q?el('button',{textContent:q.name||KINDS[q.kind],onclick:()=>{stop();fly(q)}}):el('button',{textContent:'… '+(p.length-7)+' levels',disabled:true})));$('crumbs').scrollLeft=1e6}
  let lg=Math.log10(cam.k);for(let q=cam.f;up(q);q=up(q))lg-=Math.log10(q.w/U);lg-=Math.log10(frame(D.root).k);const z=10**lg;
  $('zoom').textContent=lg<1?z.toFixed(1)+'×':lg<6?Math.round(z).toLocaleString('en-US')+'×':'10'+[...String(Math.floor(lg))].map(d=>'⁰¹²³⁴⁵⁶⁷⁸⁹'[d]).join('')+'×'}

// ---------- picking ----------
function inkNear(n,r,x,y){const p=n.pts,s=r.w/U,near=Math.max(8,n.sw*r.w/n.w/2+4);let ax=r.x+p[0]*s,ay=r.y+p[1]*s;
  for(let i=2;i<p.length;i+=2){const bx=r.x+p[i]*s,by=r.y+p[i+1]*s,dx=bx-ax,dy=by-ay,t=clamp(((x-ax)*dx+(y-ay)*dy)/(dx*dx+dy*dy||1),0,1);if(Math.hypot(x-ax-t*dx,y-ay-t*dy)<near)return true;ax=bx;ay=by}return false}
function hit(x,y,skip){let n=cam.f;while(up(n)&&!over(rect(n),x,y))n=up(n);
  for(;;){if(openness(n)<.5)return n;let q=null;for(let i=n.kids.length-1;i>=0;i--){const k=n.kids[i];if(skip?.(k))continue;const r=rect(k);if(k.kind==='ink'?inkNear(k,r,x,y):r.w>6&&over(r,x,y)){q=k;break}}if(!q)return n;n=q}}
const room=(x,y,skip)=>{let n=hit(x,y,k=>LEAF[k.kind]||skip?.(k));if(openness(n)<.5&&up(n))n=up(n);return n}; // the open box under a point
const movable=n=>up(n)&&!covers(rect(n));
function hitEdge(x,y){for(let i=edgeHits.length-1;i>=0;i--){const[e,p,q]=edgeHits[i],dx=q[0]-p[0],dy=q[1]-p[1],t=clamp(((x-p[0])*dx+(y-p[1])*dy)/(dx*dx+dy*dy||1),0,1);if(Math.hypot(x-p[0]-t*dx,y-p[1]-t*dy)<7)return e}}
const canLink=(a,b)=>a&&b&&a!==b&&up(a)&&up(b)&&!D.inside(a,b)&&!D.inside(b,a);
function select(ns,e=null){S=(Array.isArray(ns)?ns:[ns]).filter(n=>n&&up(n));selEdge=e;ui();draw()}

// ---------- making and changing things ----------
const scaled=(n,f)=>{const v={x:f.x(n.x),y:f.y(n.y),w:n.w*f.k,h:n.h*f.k};if(n.fs)v.fs=n.fs*f.k;if(n.sw)v.sw=n.sw*f.k;return v};
const between=(a,b)=>{const p=space(a),q=space(b),k=p.k/q.k;return{k,x:v=>(p.x+v*p.k-q.x)/q.k,y:v=>(p.y+v*p.k-q.y)/q.k}}; // from the units of box a to those of box b
const roots=ns=>ns.filter(n=>!ns.some(m=>m!==n&&D.inside(n,m)));
const make=(kind,o)=>({id:uid(),kind,name:'',desc:'',code:'',kids:[],...o});
function sizeText(t,fs){font(100,500);const l=t.split('\n');return{fs,w:Math.max(...l.map(s=>g.measureText(s).width),20)/100*fs,h:l.length*1.3*fs}}
function remove(){
  if(selEdge)return change([{t:'edel',id:selEdge.id}]);
  const ns=roots(S);if(!ns.length)return;change([...D.touching(ns).map(e=>({t:'edel',id:e.id})),...ns.map(n=>({t:'del',id:n.id}))])}
function copyOf(ns){const ids=new Map,again=n=>{const id=uid();ids.set(n.id,id);return{...structuredClone({...n,kids:[]}),id,kids:n.kids.map(again)}},boxes=ns.map(again);
  return{boxes,edges:D.edges.filter(e=>ids.has(e.from)&&ids.has(e.to)).map(e=>({...e,id:uid(),from:ids.get(e.from),to:ids.get(e.to)}))}}
function duplicate(){const ns=roots(S);if(!ns.length)return;const c=copyOf(ns);
  change([...c.boxes.map((n,i)=>{const p=up(ns[i]),d=18/space(p).k;n.x+=d;n.y+=d;return{t:'add',p:p.id,n}}),...c.edges.map(e=>({t:'eadd',e}))]);select(c.boxes)}
function toClip(){const ns=roots(S);if(!ns.length)return null;const b=boundsOf(ns),c={boxes:[],edges:[],assets:{}},k=copyOf(ns);
  k.boxes.forEach((n,i)=>{const r=rect(ns[i]),s=space(up(ns[i])).k;c.boxes.push(Object.assign(n,scaled(n,{k:s,x:()=>r.x-b.x-b.w/2,y:()=>r.y-b.y-b.h/2})))});c.edges=k.edges;
  (function w(l){for(const n of l){if(n.img&&D.assets[n.img])c.assets[n.img]=D.assets[n.img];w(n.kids)}})(c.boxes);return JSON.stringify({zoomDiagramClip:c})}
function fromClip(c,x,y){ // sizes on the clipboard are screen pixels, so a paste looks the same size at any depth
  const p=room(x,y),s=space(p),ids=new Map,again=n=>{const id=uid();ids.set(n.id,id);return{...n,id,kids:(n.kids||[]).map(again)}};
  const boxes=c.boxes.map(again).map(n=>Object.assign(n,scaled(n,{k:1/s.k,x:v=>(x+v-s.x)/s.k,y:v=>(y+v-s.y)/s.k})));
  change([...Object.entries(c.assets||{}).filter(([k])=>!D.assets[k]).map(([id,v])=>({t:'asset',id,v})),...boxes.map(n=>({t:'add',p:p.id,n})),...(c.edges||[]).filter(e=>ids.has(e.from)&&ids.has(e.to)).map(e=>({t:'eadd',e:{...e,id:uid(),from:ids.get(e.from),to:ids.get(e.to)}}))]);
  select(boxes)}
function group(){const ns=roots(S);if(!ns.length)return;const p=up(ns[0]);if(ns.some(n=>up(n)!==p))return toast('Pick boxes that sit in the same box to wrap them together.');
  if(ns.length===1&&ns[0].kids.length&&ns[0].kind==='group')return ungroup(ns[0]);
  const x0=Math.min(...ns.map(n=>n.x)),y0=Math.min(...ns.map(n=>n.y)),x1=Math.max(...ns.map(n=>n.x+n.w)),y1=Math.max(...ns.map(n=>n.y+n.h)),m=(x1-x0)*.08,w=x1-x0+2*m,k=U/w,top=m+w*.06;
  const box=make('group',{name:'New boundary',x:x0-m,y:y0-top,w,h:y1-y0+m+top}),f={k,x:v=>(v-box.x)*k,y:v=>(v-box.y)*k};
  change([{t:'add',p:p.id,n:box},...ns.map(n=>({t:'mv',id:n.id,p:box.id,v:scaled(n,f)}))]);select(box);rename(box)}
function ungroup(b){const p=up(b),k=b.w/U,f={k,x:v=>b.x+v*k,y:v=>b.y+v*k},kids=[...b.kids];
  change([...D.edges.filter(e=>e.from===b.id||e.to===b.id).map(e=>({t:'edel',id:e.id})),...kids.map(n=>({t:'mv',id:n.id,p:p.id,v:scaled(n,f)})),{t:'del',id:b.id}]);select(kids)}
function paintWith(c){if(selEdge)return change([{t:'eset',id:selEdge.id,v:{color:c||undefined}}]);if(S.length)change(S.map(n=>({t:'set',id:n.id,v:{color:c||undefined}})))}
// item: {name, icon?, img?, kind, shape?, color?, ratio?}
function place(item,x,y){
  const p=room(x,y),s=space(p),row=ROW[item.kind],pw=item.kind==='group'?320:item.shape==='icon'?96:row?300:170,ph=pw*(item.ratio||.76),w=pw/s.k,h=ph/s.k;
  const n=make(item.kind,{name:item.name,x:(x-s.x)/s.k-w/2,y:(y-s.y)/s.k-h/2,w,h});for(const k of['shape','icon','img','color'])if(item[k])n[k]=item[k];
  if(!isRoot(p)){n.x=clamp(n.x,0,Math.max(0,U-w));n.y=clamp(n.y,0,Math.max(0,interiorH(p)-h))}
  change([...(item.asset?[{t:'asset',id:item.img,v:item.asset}]:[]),{t:'add',p:p.id,n}]);select(n);return n}
function freeSpot(){const x0=(W+inset())/2,y0=H/2;for(let i=0;i<60;i++){const a=i*2.4,d=26*Math.sqrt(i)*2,x=x0+Math.cos(a)*d*1.5,y=y0+Math.sin(a)*d,p=room(x,y);if(x>100&&y>130&&x<W-100&&y<H-140&&!p.kids.some(k=>{const r=rect(k);return x+90>r.x&&x-90<r.x+r.w&&y+70>r.y&&y-70<r.y+r.h}))return[x,y]}return[x0,y0]}

// Typing straight onto the canvas
function openEdit(e,x,y,w,px,text){edit=e;const t=$('edit');t.hidden=false;t.value=text;Object.assign(t.style,{left:x+'px',top:y+'px',width:w+'px',fontSize:px+'px',height:'auto'});t.style.height=t.scrollHeight+4+'px';t.focus();t.select();draw()}
function rename(n){const r=rect(n),x=clamp(r.x,8,W-140),y=clamp(r.y,64,H-140);
  if(n.kind==='text'){const px=clamp(n.fs*r.w/n.w,14,60);return openEdit({n},x-8,y-4,Math.max(r.w+px*2,160),px,n.name)}
  if(n.kind!=='ink')openEdit({n},x,clamp(r.y+(n.kind==='note'?0:Math.min(r.h*.2,60)),64,H-140),clamp(r.w,160,420),16,n.name)}
function closeEdit(keep){if(!edit)return;const e=edit,t=$('edit').value.replace(/\s+$/,'');edit=null;$('edit').hidden=true;draw();if(!keep)return;
  if(e.n){if(!D.byId.has(e.n.id)||t===e.n.name)return;if(!t&&e.n.kind==='text'){select(e.n);return remove()}change([{t:'set',id:e.n.id,v:e.n.kind==='text'?{name:t,...sizeText(t,e.n.fs)}:{name:t}}])}
  else if(t){const n=make('text',{name:t,x:e.x,y:e.y,...sizeText(t,e.fs)});change([{t:'add',p:e.p.id,n}]);select(n)}}
$('edit').addEventListener('blur',()=>closeEdit(true));
$('edit').addEventListener('input',e=>{const t=e.target;t.style.height='auto';t.style.height=t.scrollHeight+4+'px'});
$('edit').addEventListener('keydown',e=>{e.stopPropagation();const multi=!edit?.n||LEAF[edit.n.kind];if(e.key==='Escape'){closeEdit(false);cv.focus()}else if(e.key==='Enter'&&!(multi&&e.shiftKey)){e.preventDefault();closeEdit(true);cv.focus()}});

// ---------- tools and side panels ----------
const TOOLS=[['v','Move'],['b','Box'],['a','Arrow'],['t','Text'],['p','Pen']];
$('tools').append(...TOOLS.map(([k,n])=>el('button',{id:'t'+k,textContent:n,title:`${n} (${k.toUpperCase()})`,onclick:()=>setTool(k)})));
function setTool(t){tool=t;for(const[k]of TOOLS)$('t'+k).setAttribute('aria-pressed',k===t);cv.style.cursor={v:'default',t:'text'}[t]||'crosshair';hint()}
const mac=/Mac|iP/.test(navigator.platform),mod=mac?'⌘':'Ctrl+';
let wheelPans=false;try{wheelPans=localStorage.getItem('zoom-wheel')==='pan'}catch{}
function hint(){$('hint').textContent={b:'Drag inside any box, at any depth, to draw a new one.',a:'Drag from one box to another.',t:'Click where the text should go.',p:'Draw freehand, at any depth. Press V when done.'}[tool]||
  (S.length>1?'Drag to move them together.':S.length?'Double-click to zoom in. Press F2 to rename.':wheelPans?`Scroll to pan, pinch or ${mod}scroll to zoom. Double-click to fly in.`:'Scroll to zoom, drag to pan, double-click to fly in.')}
$('fkind').append(...Object.entries(KINDS).filter(([k])=>k!=='system'&&!LEAF[k]).map(([k,v])=>new Option(v,k)));
function ui(){
  $('undo').disabled=!past.length;$('redo').disabled=!future.length;const n=S.length===1?S[0]:null,leafy=n&&LEAF[n.kind];
  $('panel').hidden=!(S.length||selEdge);$('one').hidden=!n||leafy;$('arrow').hidden=!selEdge;$('many').hidden=!(S.length>1);$('many').textContent=S.length+' things selected';
  const put=(f,v)=>{if($(f).value!==v)$(f).value=v};
  if(n&&!leafy){put('fname',n.name);put('fkind',n.kind);put('fdesc',n.desc);put('fcode',n.code)}
  if(selEdge){put('elabel',selEdge.label||'');put('eline',selEdge.dash?'1':'');put('eheads',selEdge.heads||'')}
  $('fly').hidden=$('bicon').hidden=!n||leafy;$('bdup').hidden=$('bgroup').parentNode.hidden=!!selEdge;$('bgroup').textContent=n?.kind==='group'&&n.kids.length?'Remove this boundary':'Wrap in a box';
  const c=(selEdge||S[0])?.color||'';for(const b of $('swatches').children)b.setAttribute('aria-pressed',b.dataset.c===c);
  if($('menu').hidden||document.activeElement!==$('dname'))$('dname').value=D.root.name;hint()}
for(const[f,k]of[['fname','name'],['fdesc','desc'],['fcode','code'],['fkind','kind']])$(f).addEventListener('input',e=>{const n=S[0];if(n)change([{t:'set',id:n.id,v:{[k]:e.target.value}}],n.id+k)});
$('elabel').addEventListener('input',e=>selEdge&&change([{t:'eset',id:selEdge.id,v:{label:e.target.value}}],selEdge.id+'l'));
$('eline').onchange=e=>change([{t:'eset',id:selEdge.id,v:{dash:e.target.value?1:undefined}}]);$('eheads').onchange=e=>change([{t:'eset',id:selEdge.id,v:{heads:e.target.value||undefined}}]);
$('dname').addEventListener('input',e=>change([{t:'set',id:D.root.id,v:{name:e.target.value}}],'dname'));
for(const f of['fname','elabel'])$(f).addEventListener('keydown',e=>{if(e.key==='Enter')cv.focus()});

const SVG='http://www.w3.org/2000/svg';
function glyph(item){if(item.src)return el('img',{src:item.src,alt:''});const s=document.createElementNS(SVG,'svg'),p=document.createElementNS(SVG,'path');s.setAttribute('viewBox','0 0 24 24');p.setAttribute('d',ICONS[item.icon]?.[0]||'');for(const[k,v]of[['fill','none'],['stroke','currentColor'],['stroke-width','1.75'],['stroke-linecap','round'],['stroke-linejoin','round']])p.setAttribute(k,v);s.append(p);return s}
let iconFor=null; // set while picking an icon for an existing box
function tile(item){const b=el('button',{type:'button',title:item.name},glyph(item),item.name);
  b.addEventListener('pointerdown',e=>{if(e.button)return;const x0=e.clientX,y0=e.clientY;let gh=null;b.setPointerCapture(e.pointerId);
    const mv=e=>{if(!gh&&Math.hypot(e.clientX-x0,e.clientY-y0)>6&&!iconFor){gh=el('div',{id:'ghost'},glyph(item));document.body.append(gh)}if(gh){gh.style.left=e.clientX+'px';gh.style.top=e.clientY+'px'}};
    const end=e=>{b.removeEventListener('pointermove',mv);b.removeEventListener('pointerup',end);b.removeEventListener('pointercancel',end);if(!gh)return;gh.remove();b.dataset.dragged=1;setTimeout(()=>delete b.dataset.dragged);
      if(e.type==='pointerup'&&document.elementFromPoint(e.clientX,e.clientY)===cv){stop();const n=place(item,e.clientX,e.clientY);cv.focus()}};
    b.addEventListener('pointermove',mv);b.addEventListener('pointerup',end);b.addEventListener('pointercancel',end)});
  b.onclick=()=>{if(b.dataset.dragged)return;if(iconFor){const n=iconFor;setIconFor(null);if(D.byId.has(n.id))change([{t:'set',id:n.id,v:{icon:item.img?undefined:item.icon,img:item.img}}]);return}
    stop();place(item,...freeSpot());if(W<=900)showLib(false)};return b}
const nice=s=>(s[0].toUpperCase()+s.slice(1)).replace(/-/g,' ');
function shapes(){const q=$('lq').value.trim().toLowerCase(),out=[],sec=(t,items)=>{if(items.length)out.push(el('h3',{textContent:t}),el('div',{className:'tiles'},...items.map(tile)))};
  const own=Object.entries(D.assets).filter(([,a])=>!q||a.name.toLowerCase().includes(q)).map(([img,a])=>({name:a.name,img,src:a.src,kind:'component',shape:'icon',ratio:clamp((a.ratio||1)+.25,.5,1.8)}));
  if(iconFor)out.push(el('p',{textContent:'Pick an icon for '+(iconFor.name||'this box')+'.'}),el('button',{textContent:'No icon',onclick:()=>{const n=iconFor;setIconFor(null);change([{t:'set',id:n.id,v:{icon:undefined,img:undefined}}])}}));
  sec('Your icons',own);
  if(!iconFor)for(const[t,l]of LIBRARY)sec(t,l.filter(i=>!q||i[0].toLowerCase().includes(q)).map(([name,icon,kind,shape,color,ratio])=>({name,icon:icon,kind,shape,color,ratio,plain:t==='Basics'||t==='Code and logic'})).map(i=>i.plain?Object.assign(i,{noicon:1}):i));
  if(q||iconFor){const hits=[];for(const k in ICONS){const s=k===q?0:k.startsWith(q)?1:k.includes(q)?2:ICONS[k][1].includes(q)?3:9;if(s<9)hits.push([s,k])}hits.sort((a,b)=>a[0]-b[0]);
    sec('Icons',hits.slice(0,90).map(([,k])=>({name:nice(k),icon:k,kind:'component',shape:'icon',ratio:1})));if(hits.length>90)out.push(el('p',{textContent:`${hits.length-90} more. Type more to narrow it down.`}))}
  else out.push(el('button',{textContent:'Add your own…',title:'SVG, pictures, or an Excalidraw library',onclick:()=>$('iconfile').click()}));
  if(!out.length)out.push(el('p',{textContent:'Nothing matches that.'}));$('shapes').replaceChildren(...out)}
function setIconFor(n){iconFor=n;$('lq').value='';if(n)showLib(true);shapes()}
function showLib(on){const was=inset(),fitted=cam&&isRoot(cam.f)&&Math.abs(cam.k/frame(D.root).k-1)<.01;$('lib').hidden=!on;$('blib').setAttribute('aria-expanded',on);if(!on)iconFor=null;if(on)shapes();if(fitted&&was!==inset())cam=frame(D.root);draw()}
{const own=place;place=(item,x,y)=>own(item.noicon?{...item,icon:undefined}:item,x,y)} // basic shapes show their outline, not an icon
$('blib').onclick=()=>showLib($('lib').hidden);$('lq').oninput=shapes;
let toastT;function toast(t){$('toast').textContent=t;$('toast').hidden=false;clearTimeout(toastT);toastT=setTimeout(()=>$('toast').hidden=true,4500)}
async function addIcons(files,at){let n=0;
  for(const f of files)try{
    if(/\.excalidrawlib$/i.test(f.name)){const l=excalidrawIcons(await readFile(f,'readAsText'));change(l.map(v=>({t:'asset',id:uid(),v})));n+=l.length}
    else if(/^image\//.test(f.type)||/\.svg$/i.test(f.name)){const v=await pictureAsset(f),id=uid();if(at)place({name:v.name,kind:'component',shape:'icon',img:id,asset:v,ratio:clamp(v.ratio+.25,.5,1.8)},at[0]+n*30,at[1]+n*30);else change([{t:'asset',id,v}]);n++}
    else if(/\.json$/i.test(f.name))return openText(await readFile(f,'readAsText'),f.name);
    else throw new Error(`${f.name} is not a picture, an icon library or a diagram.`)
  }catch(err){toast(err.message)}
  if(n){showLib(W>900||!at);shapes();if(!at)toast(`Added ${n} ${plural('icon',n)} to Your icons.`)}}
$('iconfile').onchange=e=>{addIcons([...e.target.files]);e.target.value=''};
addEventListener('dragover',e=>e.preventDefault());addEventListener('drop',e=>{e.preventDefault();if(e.dataTransfer.files.length)addIcons([...e.dataTransfer.files],[e.clientX,e.clientY])});

// ---------- files ----------
// The desktop app provides window.desktop (see desktop/preload.js). In a browser, downloads are used when allowed.
const host=window.desktop||null;let downloads=null;window.claude?.use?.('downloads').then(d=>{downloads=d;ui()}).catch(()=>{});
const fileName=()=>(D.root.name.replace(/[^\w\- ]+/g,'').trim()||'Diagram');
function openText(t,name){let data;try{data=JSON.parse(t)}catch{return toast((name||'That file')+' is not a diagram file.')}
  try{stop();load(data,!host);ui();shapes();render();toast('Opened '+(name||D.root.name))}catch(err){toast(err.message)}}
async function openFile(){if(host){try{const f=await host.open();if(f)openText(f.text,f.name)}catch(err){toast(err.message.replace(/^.*Error: /,''))}return}$('file').click()}
$('file').onchange=async e=>{const f=e.target.files[0];e.target.value='';if(f)openText(await readFile(f,'readAsText'),f.name)};
async function save(as){const text=JSON.stringify(D);try{
  if(host){const r=await host.save(text,fileName()+'.json',!!as);if(r){dirty=false;host.dirty(false);toast('Saved '+r)}return}
  if(downloads){await downloads.save({filename:fileName()+'.json',data:text});dirty=false;return}
  await copy(text)}catch(err){toast('Not saved: '+(err?.message||'the download was declined'))}}
async function copy(text){try{await navigator.clipboard.writeText(text);toast('Copied. Paste it into a .json file to keep it.')}catch{toast('Copying was blocked by the browser.')}}
async function exportPng(){const keep=[g,S,selEdge],c=el('canvas'),k=2;c.width=W*k;c.height=H*k;S=[];selEdge=null;g=c.getContext('2d');try{scene(k)}finally{[g,S,selEdge]=keep}draw();
  const b=await new Promise(r=>c.toBlob(r,'image/png'));try{if(host){const r=await host.savePicture(await b.arrayBuffer(),fileName()+'.png');if(r)toast('Saved '+r)}else if(downloads)await downloads.save({filename:fileName()+'.png',data:b});else{await navigator.clipboard.write([new ClipboardItem({'image/png':b})]);toast('Copied the picture.')}}catch(err){toast('Not exported: '+(err?.message||'it was declined'))}}
function blank(){return{root:{id:'root',kind:'system',name:'Untitled',desc:'',code:'',w:1000,h:640,kids:[]},edges:[],assets:{...D.assets}}} // your icons come along
function stress(){ // 50 services, 40 components each, 50 classes each
  let i=0;const grid=(kind,name,n,cols,below)=>Array.from({length:n},(_,j)=>{const g=20,w=(U-g*(cols+1))/cols,rows=Math.ceil(n/cols),h=(720-g*rows)/rows;return{id:'b'+(++i),kind,name:name+' '+(j+1),desc:'',code:'',x:g+(j%cols)*(w+g),y:85+Math.floor(j/cols)*(h+g),w,h:Math.min(h,w*.8),kids:below?below():[]}});
  const root={id:'root',kind:'system',name:'Speed test',desc:'',code:'',w:1000,h:800,kids:grid('service','Service',50,10,()=>grid('component','Component',40,8,()=>grid('class','Class',50,10)))},edges=[];
  root.kids.forEach((s,a)=>{s.kids.forEach((c,b)=>{if(b%8<7)edges.push({id:'l'+a+'_'+b,from:c.id,to:s.kids[b+1].id,label:''})});if(a%10<9)edges.push({id:'k'+a,from:s.kids[7].kids[0].id,to:root.kids[a+1].kids[0].kids[0].id,label:''})});return{root,edges}}
let armed=null;const replaceWith=(id,make,label)=>{$(id).onclick=()=>{ // one extra click before work is thrown away; no pop-up windows
  if(dirty&&armed!==id){armed=id;$(id).textContent='Unsaved changes will go. Click again.';setTimeout(()=>{if(armed===id){armed=null;$(id).textContent=label}},4000);return}
  armed=null;$(id).textContent=label;stop();load(make(),false);if(!big)flush();toggle('menu',false);ui();shapes();render();host?.forget?.()}};
replaceWith('mnew',blank,$('mnew').textContent);replaceWith('msample',makeSample,$('msample').textContent);replaceWith('mstress',stress,$('mstress').textContent);
$('mopen').onclick=()=>{toggle('menu',false);openFile()};$('msave').onclick=()=>{toggle('menu',false);save()};$('msaveas').hidden=!host;$('msaveas').onclick=()=>{toggle('menu',false);save(true)};
$('mpng').onclick=()=>{toggle('menu',false);exportPng()};$('mcopy').onclick=()=>{toggle('menu',false);copy(JSON.stringify(D))};$('mimport').onclick=()=>{toggle('menu',false);$('iconfile').click()};
const wheelText=()=>$('mwheel').textContent='Scrolling now '+(wheelPans?'pans. Make it zoom':'zooms. Make it pan');wheelText();
$('mwheel').onclick=()=>{wheelPans=!wheelPans;try{localStorage.setItem('zoom-wheel',wheelPans?'pan':'zoom')}catch{}wheelText();hint()};
const KEYLIST=[['V B A T P','Move, box, arrow, text, pen'],['Double-click','Fly into a box'],['Esc','Deselect, then step out one level'],['Enter','Zoom into the selection'],['F2','Rename'],[mod+'K','Find'],[mod+'Z / '+mod+'Shift+Z','Undo / redo'],[mod+'C / X / V','Copy, cut, paste'],[mod+'D','Duplicate'],[mod+'G','Wrap in a box'],[mod+'S / O','Save / open'],['Shift+drag','Select several'],['Space+drag','Pan from anywhere'],['Arrow keys','Nudge, or pan'],['+  −  0','Zoom in, out, fit all']];
$('keylist').append(...KEYLIST.flatMap(([a,b])=>[el('dt',{textContent:a}),el('dd',{textContent:b})]));$('mkeys').onclick=()=>{toggle('menu',false);$('keys').showModal()};$('kclose').onclick=()=>$('keys').close();
function toggle(id,on=$(id).hidden){for(const p of['menu','find'])$(p).hidden=!(p===id&&on);$('bmenu').setAttribute('aria-expanded',!$('menu').hidden)}
$('bmenu').onclick=()=>toggle('menu');

// ---------- pointer ----------
const touches=new Map;let pinch=null,tap=null,space_=false,mouse=[400,300];
const XY=e=>{const r=cv.getBoundingClientRect();return[e.clientX-r.left,e.clientY-r.top]};
cv.addEventListener('pointerdown',e=>{
  if(e.button>1)return;stop();toggle('menu',false);cv.focus({preventScroll:true});cv.setPointerCapture(e.pointerId);const[x,y]=XY(e);touches.set(e.pointerId,[x,y]);
  if(touches.size===2){finish(true);const[a,b]=[...touches.values()];pinch={d:Math.hypot(a[0]-b[0],a[1]-b[1]),x:(a[0]+b[0])/2,y:(a[1]+b[1])/2};return}
  if(e.button===1)e.preventDefault();
  const n=hit(x,y);drag={mode:'pan',x,y,px:x,py:y,moved:false,n,shift:e.shiftKey};if(e.button===1||space_)return;
  if(tool==='b'){drag.mode='draw';drag.box={x,y,w:0,h:0}}
  else if(tool==='a'){if(up(n))drag.mode='link'}
  else if(tool==='p'){drag.mode='ink';drag.p=room(x,y);drag.pts=[[x,y]]}
  else if(tool==='t')drag.mode='text';
  else{const one=S.length===1&&movable(S[0])?S[0]:null,r=one&&rect(one),near=e.pointerType==='touch'?24:13;
    if(one&&one.kind!=='ink'&&Math.hypot(r.x+r.w-x,r.y+r.h-y)<near){drag.mode='size';drag.ns=[one]}
    else if(S.length&&S.some(s=>D.inside(n,s)&&movable(s))){drag.mode='move';drag.ns=roots(S)}
    else if(e.shiftKey)drag.mode='band',drag.box={x,y,w:0,h:0};
    else if(up(n)&&openness(n)<.5&&movable(n)&&!hitEdge(x,y)){drag.mode='move';drag.ns=[n];drag.pick=n} // a closed box moves straight away; an open one pans until it is selected
    if(drag.ns)drag.was=drag.ns.map(s=>({x:s.x,y:s.y,w:s.w,h:s.h,...(s.fs?{fs:s.fs}:{}),k:space(up(s)).k}))}
});
function snap(b,skip,p){ // lines up edges and middles with the neighbours
  const near=6,out=[0,0],g0=[];if(p.kids.length>400)return[out,g0];let bx=near,by=near;
  for(const q of p.kids){if(skip.includes(q)||q.kind==='ink')continue;const r=rect(q);if(r.x>W||r.y>H||r.x+r.w<0||r.y+r.h<0)continue;
    for(const a of[0,.5,1])for(const c of[0,.5,1]){if((a===.5)!==(c===.5))continue;
      const dx=r.x+r.w*c-(b.x+b.w*a),dy=r.y+r.h*c-(b.y+b.h*a);
      if(Math.abs(dx)<bx){bx=Math.abs(dx);out[0]=dx;g0[0]=[r.x+r.w*c,Math.min(r.y,b.y),r.x+r.w*c,Math.max(r.y+r.h,b.y+b.h)]}
      if(Math.abs(dy)<by){by=Math.abs(dy);out[1]=dy;g0[1]=[Math.min(r.x,b.x),r.y+r.h*c,Math.max(r.x+r.w,b.x+b.w),r.y+r.h*c]}}}
  return[out,g0.filter(Boolean)]}
cv.addEventListener('pointermove',e=>{
  const[x,y]=XY(e);mouse=[x,y];if(!touches.has(e.pointerId))return;touches.set(e.pointerId,[x,y]);
  if(pinch&&touches.size>=2){const[a,b]=[...touches.values()],d=Math.hypot(a[0]-b[0],a[1]-b[1]),mx=(a[0]+b[0])/2,my=(a[1]+b[1])/2;pan(mx-pinch.x,my-pinch.y);if(pinch.d>0&&d>0)zoomAt(mx,my,d/pinch.d);pinch={d,x:mx,y:my};return}
  if(!drag)return;if(!drag.moved&&Math.hypot(x-drag.x,y-drag.y)<4)return;drag.moved=true;
  switch(drag.mode){
  case'pan':pan(x-drag.px,y-drag.py);cv.style.cursor='grabbing';break;
  case'draw':case'band':drag.box={x:Math.min(x,drag.x),y:Math.min(y,drag.y),w:Math.abs(x-drag.x),h:Math.abs(y-drag.y)};break;
  case'ink':for(const q of e.getCoalescedEvents?.().length?e.getCoalescedEvents():[e]){const p=XY(q),l=drag.pts[drag.pts.length-1];if(Math.hypot(p[0]-l[0],p[1]-l[1])>1.5)drag.pts.push(p)}break;
  case'move':{if(drag.pick){S=[drag.pick];selEdge=null;drag.pick=null;ui()}
    const at=(dx,dy)=>drag.ns.forEach((n,i)=>{const o=drag.was[i];n.x=o.x+dx/o.k;n.y=o.y+dy/o.k});at(x-drag.x,y-drag.y);memo=new Map;
    drag.into=null;const p=up(drag.ns[0]),dest=room(x,y,k=>drag.ns.includes(k));if(dest!==p&&drag.ns.every(n=>up(n)!==dest))drag.into=dest;
    drag.guides=null;if(!e.altKey&&!drag.into){const[d,l]=snap(boundsOf(drag.ns),drag.ns,p);at(x-drag.x+d[0],y-drag.y+d[1]);drag.guides=l}break}
  case'size':{const n=drag.ns[0],o=drag.was[0],w=Math.max(o.w+(x-drag.x)/o.k,12/o.k),keep=e.shiftKey||n.kind==='text'||n.shape==='icon';
    if(keep){n.w=w;n.h=o.h*w/o.w;if(o.fs)n.fs=o.fs*w/o.w}
    else{const need=n.kids.reduce((m,k)=>Math.max(m,k.y+k.h),0);n.w=w;n.h=Math.max(o.h+(y-drag.y)/o.k,12/o.k,need*w/U)}break} // never shorter than what is inside
  }
  drag.px=x;drag.py=y;draw()});
function finish(cancel){
  const d=drag;drag=null;setTool(tool);if(!d)return;const b=d.box;
  if(d.ns&&d.moved){const now=d.ns.map(n=>({x:n.x,y:n.y,w:n.w,h:n.h,...(n.fs?{fs:n.fs}:{})}));
    let ops=d.ns.map((n,i)=>({t:'set',id:n.id,v:now[i]}));
    if(!cancel&&d.into){memo=new Map;ops=d.ns.map(n=>({t:'mv',id:n.id,p:d.into.id,v:scaled(n,between(up(n),d.into))}))}
    d.ns.forEach((n,i)=>{const{k,...o}=d.was[i];Object.assign(n,o)});memo=new Map;if(!cancel)change(ops);draw();return}
  if(cancel){draw();return}
  if(d.mode==='draw'&&d.moved&&b.w>8&&b.h>8){let p=room(b.x+b.w/2,b.y+b.h/2);for(let r=rect(p);up(p)&&(b.x<r.x||b.y<r.y||b.x+b.w>r.x+r.w||b.y+b.h>r.y+r.h);r=rect(p))p=up(p);
    const s=space(p),kind=NEXT[p.kind]||'component',n=make(kind,{name:'New '+KINDS[kind].toLowerCase(),x:(b.x-s.x)/s.k,y:(b.y-s.y)/s.k,w:b.w/s.k,h:b.h/s.k});change([{t:'add',p:p.id,n}]);setTool('v');select(n);rename(n);return}
  if(d.mode==='ink'){const p=d.pts;if(p.length<2){draw();return}const s=space(d.p),x0=Math.min(...p.map(q=>q[0])),y0=Math.min(...p.map(q=>q[1])),w=Math.max(Math.max(...p.map(q=>q[0]))-x0,4),h=Math.max(Math.max(...p.map(q=>q[1]))-y0,4);
    const n=make('ink',{x:(x0-s.x)/s.k,y:(y0-s.y)/s.k,w:w/s.k,h:h/s.k,sw:2.5/s.k,pts:p.flatMap(q=>[(q[0]-x0)/w*U,(q[1]-y0)/w*U].map(v=>+v.toFixed(2)))});change([{t:'add',p:d.p.id,n}]);return}
  if(d.mode==='link'&&d.moved){const o=hit(d.px,d.py);if(canLink(d.n,o)){const e={id:uid(),from:d.n.id,to:o.id,label:''};change([{t:'eadd',e}]);setTool('v');select([],e);$('elabel').focus()}draw();return}
  if(d.mode==='text'){const p=room(d.x,d.y),s=space(p);setTool('v');const n=hit(d.x,d.y);if(n.kind==='text'){select(n);rename(n);return}openEdit({p,x:(d.x-s.x)/s.k,y:(d.y-s.y)/s.k-10/s.k,fs:20/s.k},d.x-8,d.y-16,260,20,'');return}
  if(d.mode==='band'&&d.moved){const p=room(b.x,b.y);select(p.kids.filter(k=>{const r=rect(k);return r.x>=b.x&&r.y>=b.y&&r.x+r.w<=b.x+b.w&&r.y+r.h<=b.y+b.h}));return}
  if(!d.moved&&tool==='v'){const e=hitEdge(d.x,d.y),n=hit(d.x,d.y),now=performance.now(),e2=n===D.root||openness(n)>=.5?e:null;
    if(tap&&now-tap.t<380&&Math.hypot(d.x-tap.x,d.y-tap.y)<24){tap=null;if(LEAF[n.kind]){select(n);rename(n)}else{select([]);fly(n)}return}
    tap={t:now,x:d.x,y:d.y};
    if(d.shift&&up(n)){select(S.includes(n)?S.filter(q=>q!==n):[...S,n])}else if(e2)select([],e2);else select(movable(n)?n:[])}
  draw()}
cv.addEventListener('pointerup',e=>{touches.delete(e.pointerId);if(pinch){if(touches.size<2){pinch=null;touches.clear()}return}finish(false)});
cv.addEventListener('pointercancel',e=>{touches.delete(e.pointerId);pinch=null;finish(true)});
cv.addEventListener('wheel',e=>{e.preventDefault();closeEdit(true);const[x,y]=XY(e),u=e.deltaMode===1?18:e.deltaMode===2?300:1,zoom=e.ctrlKey||e.metaKey||(!wheelPans&&!e.shiftKey);
  if(!zoom){stop();const dx=e.shiftKey&&!e.deltaX?e.deltaY:e.deltaX,dy=e.shiftKey&&!e.deltaX?0:e.deltaY;pan(-dx*u,-dy*u);return}
  zoomAt(x,y,Math.exp(-clamp(e.deltaY*u,-160,160)*(e.ctrlKey&&Math.abs(e.deltaY)<50?.01:.0022)))},{passive:false});

// ---------- buttons, search, keys ----------
$('undo').onclick=undo;$('redo').onclick=redo;$('del').onclick=remove;$('bdup').onclick=duplicate;$('bgroup').onclick=group;$('bicon').onclick=()=>setIconFor(S[0]);
$('fly').onclick=()=>{const n=S[0];stop();select([]);fly(n)};$('zi').onclick=()=>zoomAt(W/2,H/2,1.6);$('zo').onclick=()=>zoomAt(W/2,H/2,1/1.6);$('home').onclick=()=>{stop();fly(D.root)};
const TOUR=['root','orders','checkout','OrderService','place','st3','root','ordersdb','t_orders','status','root'];
$('tour').onclick=async()=>{
  if(touring){stop();return}
  stop();select([]);const id=touring=Math.random(),b=$('tour');b.textContent='Stop';let list=TOUR.map(s=>D.byId.get(s)).filter(Boolean);
  if(list.length<3){list=[D.root];for(let n=D.root;n=n.kids.filter(k=>!LEAF[k.kind]).sort((a,c)=>c.kids.length-a.kids.length)[0];)list.push(n);list.push(D.root)} // any diagram: follow the fullest boxes down
  for(const n of list){if(!await fly(n)||touring!==id)break;await new Promise(r=>setTimeout(r,1100));if(touring!==id)break}
  if(touring===id)touring=0;if(!touring)b.textContent='Take the dive'};
function search(){const q=$('q').value.trim().toLowerCase(),hits=[];
  if(!q)hits.push(...D.root.kids.slice(0,30));else for(const n of D.byId.values()){if(!up(n)||!(n.name+' '+KINDS[n.kind]).toLowerCase().includes(q))continue;hits.push(n);if(hits.length>500)break}
  if(q)hits.sort((a,b)=>b.name.toLowerCase().startsWith(q)-a.name.toLowerCase().startsWith(q)||D.path(a).length-D.path(b).length);
  $('hits').replaceChildren(...hits.slice(0,30).map(n=>el('button',{type:'button',onclick:()=>{toggle('find',false);cv.focus();stop();select(n);fly(n)}},n.name||KINDS[n.kind],el('small',{textContent:KINDS[n.kind]+' in '+D.path(n).slice(0,-1).map(p=>p.name).join(' / ')}))));
  if(!hits.length)$('hits').textContent='Nothing with that name.'}
$('bfind').onclick=()=>{stop();toggle('find');if(!$('find').hidden){$('q').value='';search();$('q').focus()}};$('q').oninput=search;$('find').onsubmit=e=>{e.preventDefault();$('hits').querySelector('button')?.click()};
const typing=t=>/INPUT|TEXTAREA|SELECT/.test(t.tagName);
addEventListener('keydown',e=>{
  if($('keys').open)return;const k=e.key.toLowerCase(),m=e.ctrlKey||e.metaKey,t=typing(e.target);
  if(m&&k==='k'){e.preventDefault();$('bfind').click();return}
  if(m&&k==='s'){e.preventDefault();save(e.shiftKey);return}if(m&&k==='o'){e.preventDefault();openFile();return}
  if(k==='escape'){if(!$('find').hidden||!$('menu').hidden){toggle('find',false);cv.focus()}else if(iconFor)setIconFor(null);else if(t)cv.focus();else if(tool!=='v')setTool('v');else if(S.length||selEdge)select([]);else{const p=up(here());stop();if(p)fly(p)}return}
  if(t||(e.target.tagName==='BUTTON'&&(k==='enter'||k===' ')))return;
  if(k===' '){e.preventDefault();space_=true;cv.style.cursor='grab';return}
  if(m){const act={z:()=>e.shiftKey?redo():undo(),y:redo,d:duplicate,g:group,a:()=>select(here().kids)}[k];if(act){e.preventDefault();act()}return}
  if(TOOLS.some(q=>q[0]===k))setTool(k);
  else if(k==='delete'||k==='backspace')remove();
  else if(k==='f2'&&S.length===1){e.preventDefault();rename(S[0])}
  else if(k==='enter'&&S.length===1){e.preventDefault();const n=S[0];if(LEAF[n.kind])return rename(n);stop();select([]);fly(n)}
  else if(k==='+'||k==='=')zoomAt(W/2,H/2,1.3);else if(k==='-')zoomAt(W/2,H/2,1/1.3);else if(k==='0'){stop();fly(D.root)}
  else if(k.startsWith('arrow')){e.preventDefault();const s=e.shiftKey?20:1,dx=(k==='arrowright')-(k==='arrowleft'),dy=(k==='arrowdown')-(k==='arrowup');
    if(S.length)change(roots(S).map(n=>({t:'set',id:n.id,v:{x:n.x+dx*s/space(up(n)).k,y:n.y+dy*s/space(up(n)).k}})),'nudge'+S.map(n=>n.id));else{stop();pan(-dx*70,-dy*70)}}
});
addEventListener('keyup',e=>{if(e.key===' '){space_=false;setTool(tool)}});addEventListener('blur',()=>space_=false);
for(const ev of['copy','cut'])addEventListener(ev,e=>{if(typing(e.target))return;const c=toClip();if(!c)return;e.clipboardData.setData('text/plain',c);e.preventDefault();if(ev==='cut')remove()});
addEventListener('paste',e=>{if(typing(e.target))return;const files=[...e.clipboardData.files];e.preventDefault();if(files.length)return void addIcons(files,mouse);const t=e.clipboardData.getData('text/plain');if(!t)return;
  if(t.startsWith('{"zoomDiagramClip"'))try{return fromClip(JSON.parse(t).zoomDiagramClip,...mouse)}catch{return toast('That copied content could not be pasted.')}
  const p=room(...mouse),s=space(p),txt=t.slice(0,5000),n=make('text',{name:txt,x:(mouse[0]-s.x)/s.k,y:(mouse[1]-s.y)/s.k,...sizeText(txt,18/s.k)});change([{t:'add',p:p.id,n}]);select(n)});
addEventListener('claude:export',e=>e.detail.setRows?.('#hits',[...D.byId.values()].slice(0,5000).map(n=>({Path:D.path(n).map(p=>p.name).join(' / '),Type:KINDS[n.kind],Description:n.desc}))));

// ---------- start ----------
let saved=null;try{saved=JSON.parse(localStorage.getItem(KEY))}catch{}
try{load(saved||makeSample(),!!saved)}catch{load(makeSample(),false)}
cam={f:D.root,x:500,y:390,k:.8};let first=true;
const ro=new ResizeObserver(()=>{const r=cv.getBoundingClientRect(),fit=first||(isRoot(cam.f)&&Math.abs(cam.k/frame(D.root).k-1)<.01);W=r.width||800;H=r.height||600;const d=Math.min(devicePixelRatio||1,2);cv.width=W*d;cv.height=H*d;if(first&&W>1100)showLib(true);if(fit)cam=frame(D.root);first=false;rebase();render()});
theme();ro.observe(cv);setTool('v');ui();
new MutationObserver(()=>{theme();ui();draw()}).observe(document.documentElement,{attributes:true,attributeFilter:['data-theme']});
matchMedia('(prefers-color-scheme:dark)').addEventListener('change',()=>{theme();ui();draw()});
for(const f of['400 16px "Schibsted Grotesk"','500 16px "Schibsted Grotesk"','700 16px "Schibsted Grotesk"','400 16px "JetBrains Mono"','600 16px "JetBrains Mono"'])document.fonts?.load(f).then(draw,()=>{});
if(host){host.onCommand(c=>({open:openFile,save:()=>save(),saveas:()=>save(true),undo,redo}[c]?.()));}
window.__zoom={get cam(){return cam},get D(){return D},get S(){return S},get edge(){return selEdge},get stats(){return{ms,shown}},id:i=>D.byId.get(i),rect,fly,frame,render,select,change,undo,redo,group,load:d=>{load(d,false);ui();render()},stress,go(i){stop();cam=frame(D.byId.get(i));rebase();render()}};
}
