// The desktop shell. The page never touches the disk: it can only ask for the few things in preload.js.
const {app,BrowserWindow,Menu,dialog,ipcMain,shell}=require('electron'),fs=require('fs/promises'),path=require('path');
let win,file=null,dirty=false,closing=false;
const TYPES=[{name:'Diagram',extensions:['json']}];
const title=()=>win.setTitle((dirty?'• ':'')+(file?path.basename(file):'Untitled')+' - Infinite Zoom Diagrams');
async function write(to,data){const tmp=to+'.saving';await fs.writeFile(tmp,data);await fs.rename(tmp,to)} // a crash half-way never damages the old file
ipcMain.handle('open',async()=>{const r=await dialog.showOpenDialog(win,{filters:TYPES,properties:['openFile']});if(r.canceled)return null;
  const text=await fs.readFile(r.filePaths[0],'utf8');try{if(!JSON.parse(text).root)throw 0}catch{throw new Error('That is not a diagram file.')}
  file=r.filePaths[0];title();return{name:path.basename(file),text}});
ipcMain.handle('save',async(_,text,name,as)=>{let to=file;if(!to||as){const r=await dialog.showSaveDialog(win,{defaultPath:to||name,filters:TYPES});if(r.canceled)return null;to=r.filePath}
  await write(to,String(text));file=to;dirty=false;title();if(closing)win.destroy();return path.basename(to)});
ipcMain.handle('picture',async(_,bytes,name)=>{const r=await dialog.showSaveDialog(win,{defaultPath:name,filters:[{name:'Picture',extensions:['png']}]});if(r.canceled)return null;await write(r.filePath,Buffer.from(bytes));return path.basename(r.filePath)});
ipcMain.on('dirty',(_,d)=>{dirty=!!d;title()});
ipcMain.on('forget',()=>{file=null;title()});
function create(){
  win=new BrowserWindow({width:1400,height:900,minWidth:420,minHeight:400,backgroundColor:'#e7e4df',webPreferences:{preload:path.join(__dirname,'preload.js'),contextIsolation:true,sandbox:true,nodeIntegration:false}});
  win.loadFile(path.join(__dirname,'..','index.html'));win.on('page-title-updated',e=>e.preventDefault());title();
  win.webContents.setWindowOpenHandler(({url})=>{if(url.startsWith('https://'))shell.openExternal(url);return{action:'deny'}});
  win.webContents.on('will-navigate',e=>e.preventDefault());
  win.on('close',e=>{if(!dirty)return;e.preventDefault();const c=dialog.showMessageBoxSync(win,{type:'question',message:'Save your changes before closing?',buttons:['Save','Close without saving','Cancel'],defaultId:0,cancelId:2});
    if(c===1)win.destroy();else if(c===0){closing=true;win.webContents.send('command','save');setTimeout(()=>closing=false,60000)}});
  const send=c=>()=>win.webContents.send('command',c),mac=process.platform==='darwin';
  // Undo and Redo go to the page, so they work on the diagram. Shortcuts the page already handles are shown here but not registered twice.
  Menu.setApplicationMenu(Menu.buildFromTemplate([...(mac?[{role:'appMenu'}]:[]),
    {label:'File',submenu:[{label:'Open…',accelerator:'CmdOrCtrl+O',registerAccelerator:false,click:send('open')},{label:'Save',accelerator:'CmdOrCtrl+S',registerAccelerator:false,click:send('save')},{label:'Save as…',accelerator:'CmdOrCtrl+Shift+S',registerAccelerator:false,click:send('saveas')},{type:'separator'},{role:mac?'close':'quit'}]},
    {label:'Edit',submenu:[{label:'Undo',accelerator:'CmdOrCtrl+Z',registerAccelerator:false,click:send('undo')},{label:'Redo',accelerator:'CmdOrCtrl+Shift+Z',registerAccelerator:false,click:send('redo')},{type:'separator'},{role:'cut'},{role:'copy'},{role:'paste'}]},
    {label:'View',submenu:[{role:'togglefullscreen'},{role:'toggleDevTools'}]}]))}
app.whenReady().then(()=>{create();app.on('activate',()=>{if(!BrowserWindow.getAllWindows().length)create()})});
app.on('window-all-closed',()=>{if(process.platform!=='darwin')app.quit()});
