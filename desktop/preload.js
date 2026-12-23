const {contextBridge,ipcRenderer:r}=require('electron');
contextBridge.exposeInMainWorld('desktop',{
  open:()=>r.invoke('open'),save:(text,name,as)=>r.invoke('save',text,name,as),savePicture:(bytes,name)=>r.invoke('picture',bytes,name),
  dirty:d=>r.send('dirty',d),forget:()=>r.send('forget'),onCommand:f=>r.on('command',(_,c)=>f(c))});
