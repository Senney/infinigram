// Turns outside files into icons: SVG and pictures, and Excalidraw libraries (.excalidrawlib).
const dataSvg=s=>'data:image/svg+xml;charset=utf-8,'+encodeURIComponent(s);
function cleanSvg(text){ // an <img> needs a real size; scripts in an SVG never run inside an <img>
  const d=new DOMParser().parseFromString(text,'image/svg+xml'),s=d.documentElement;
  if(s.nodeName!=='svg'||d.querySelector('parsererror'))throw new Error('That SVG could not be read.');
  const num=a=>/^[\d.]+(px)?$/.test(s.getAttribute(a)||'')?parseFloat(s.getAttribute(a)):0,vb=(s.getAttribute('viewBox')||'').trim().split(/[\s,]+/).map(Number);
  const w=num('width')||vb[2]||100,h=num('height')||vb[3]||100;if(!s.hasAttribute('viewBox'))s.setAttribute('viewBox',`0 0 ${w} ${h}`);
  const k=256/Math.max(w,h);s.setAttribute('width',w*k);s.setAttribute('height',h*k);
  return{src:dataSvg(new XMLSerializer().serializeToString(s)),ratio:h/w}}
const loadImg=src=>new Promise((ok,no)=>{const i=new Image;i.onload=()=>ok(i);i.onerror=()=>no(new Error('That picture could not be read.'));i.src=src});
const readFile=(f,how)=>new Promise((ok,no)=>{const r=new FileReader;r.onload=()=>ok(r.result);r.onerror=()=>no(r.error);r[how](f)});
async function pictureAsset(file){
  const name=file.name.replace(/\.\w+$/,'')||'Picture';
  if(/svg/.test(file.type)||/\.svg$/i.test(file.name))return{name,...cleanSvg(await readFile(file,'readAsText'))};
  const src=await readFile(file,'readAsDataURL'),i=await loadImg(src),k=Math.min(1,1024/Math.max(i.naturalWidth,i.naturalHeight));
  if(k===1&&src.length<4e5)return{name,src,ratio:i.naturalHeight/i.naturalWidth};
  const c=document.createElement('canvas');c.width=Math.round(i.naturalWidth*k);c.height=Math.round(i.naturalHeight*k);c.getContext('2d').drawImage(i,0,0,c.width,c.height);
  return{name,src:c.toDataURL('image/webp',.9),ratio:c.height/c.width}}
function excalidrawIcons(text){
  const d=JSON.parse(text),items=d.libraryItems?.map(i=>[i.name,i.elements])||d.library?.map(e=>['',e]);
  if(!items)throw new Error('That is not an Excalidraw library.');
  return items.map(([name,els],i)=>({name:name||els.find(e=>e.type==='text')?.text?.split('\n')[0]||'Item '+(i+1),...excalidrawSvg(els)})).filter(a=>a.src)}
function excalidrawSvg(els){
  const esc=s=>String(s??'').replace(/[&<>"']/g,c=>`&#${c.charCodeAt(0)};`),n=v=>+(+v||0).toFixed(2);
  let x0=1/0,y0=1/0,x1=-1/0,y1=-1/0,out='';
  for(const e of els){if(e.isDeleted)continue;
    const P=(e.points||[]).map(([x,y])=>[e.x+x,e.y+y]),box=P.length?P:[[e.x,e.y],[e.x+e.width,e.y+e.height]],pad=(e.strokeWidth||1)+2;
    for(const[x,y]of box){x0=Math.min(x0,x-pad);y0=Math.min(y0,y-pad);x1=Math.max(x1,x+pad);y1=Math.max(y1,y+pad)}
    const x=n(e.x),y=n(e.y),w=n(e.width),h=n(e.height),none=c=>!c||c==='transparent',
      st=`stroke="${esc(none(e.strokeColor)?'none':e.strokeColor)}" stroke-width="${n(e.strokeWidth||1)}" fill="${esc(none(e.backgroundColor)?'none':e.backgroundColor)}" opacity="${n((e.opacity??100)/100)}" stroke-linecap="round" stroke-linejoin="round"${e.strokeStyle==='dashed'?' stroke-dasharray="8 6"':e.strokeStyle==='dotted'?' stroke-dasharray="2 5"':''}${e.angle?` transform="rotate(${n(e.angle*180/Math.PI)} ${n(e.x+e.width/2)} ${n(e.y+e.height/2)})"`:''}`;
    if(e.type==='rectangle')out+=`<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${e.roundness?n(Math.min(w,h)*.12):0}" ${st}/>`;
    else if(e.type==='ellipse')out+=`<ellipse cx="${n(x+w/2)}" cy="${n(y+h/2)}" rx="${n(w/2)}" ry="${n(h/2)}" ${st}/>`;
    else if(e.type==='diamond')out+=`<path d="M${n(x+w/2)} ${y}L${n(x+w)} ${n(y+h/2)}L${n(x+w/2)} ${n(y+h)}L${x} ${n(y+h/2)}z" ${st}/>`;
    else if(P.length>1){const closed=P.length>2&&Math.hypot(P[0][0]-P[P.length-1][0],P[0][1]-P[P.length-1][1])<3;
      out+=`<path d="M${P.map(p=>n(p[0])+' '+n(p[1])).join('L')}${closed?'z':''}" ${closed?st:st.replace(/fill="[^"]*"/,'fill="none"')}/>`;
      if(e.type==='arrow'){const a=P[P.length-2],b=P[P.length-1],t=Math.atan2(b[1]-a[1],b[0]-a[0]),q=s=>`${n(b[0]-12*Math.cos(t+s))} ${n(b[1]-12*Math.sin(t+s))}`;out+=`<path d="M${q(.45)}L${n(b[0])} ${n(b[1])}L${q(-.45)}" ${st.replace(/fill="[^"]*"/,'fill="none"')}/>`}}
    else if(e.type==='text')String(e.text||'').split('\n').forEach((l,i)=>out+=`<text x="${n(x+(e.textAlign==='center'?w/2:0))}" y="${n(y+(i+.8)*e.fontSize*1.25)}" font-size="${n(e.fontSize)}" font-family="sans-serif" text-anchor="${e.textAlign==='center'?'middle':'start'}" fill="${esc(e.strokeColor)}">${esc(l)}</text>`)}
  if(!out)return{};
  const w=x1-x0,h=y1-y0,k=256/Math.max(w,h);
  return{src:dataSvg(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="${n(x0)} ${n(y0)} ${n(w)} ${n(h)}" width="${n(w*k)}" height="${n(h*k)}">${out}</svg>`),ratio:h/w}}
