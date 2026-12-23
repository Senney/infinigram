// Opens the real desktop app, edits, saves, reopens. Usage: PLAYWRIGHT=<path> node test/desktop.js
const {_electron}=require(process.env.PLAYWRIGHT||'playwright'),assert=require('assert'),fs=require('fs'),os=require('os'),path=require('path');
(async()=>{const dir=fs.mkdtempSync(path.join(os.tmpdir(),'zoom-')),f=path.join(dir,'shop.json');
const app=await _electron.launch({executablePath:require('electron'),args:['--no-sandbox',path.join(__dirname,'..'),'--user-data-dir='+dir]}),p=await app.firstWindow(),errs=[];p.on('pageerror',e=>errs.push(e.message));await p.waitForSelector('#shapes button');
await app.evaluate(({dialog},f)=>{dialog.showSaveDialog=async()=>({canceled:false,filePath:f});dialog.showOpenDialog=async()=>({canceled:false,filePaths:[f]})},f);
await p.evaluate(()=>__zoom.change([{t:'set',id:'orders',v:{name:'Orders two'}}]));
await p.keyboard.press('Control+s');await p.waitForTimeout(500);const d=JSON.parse(fs.readFileSync(f));assert(d.root.kids.some(k=>k.name==='Orders two'));console.log('ok   saves to disk');
const title=()=>app.evaluate(({BrowserWindow})=>BrowserWindow.getAllWindows()[0].getTitle());assert.match(await title(),/^shop\.json/);
await p.evaluate(()=>__zoom.change([{t:'set',id:'orders',v:{name:'Changed'}}]));await p.waitForTimeout(100);assert.match(await title(),/^•/);console.log('ok   title shows unsaved changes');
await p.keyboard.press('Control+o');await p.waitForTimeout(500);assert.equal(await p.evaluate(()=>__zoom.id('orders').name),'Orders two');console.log('ok   opens from disk');
fs.writeFileSync(f,'{"nope":1}');await p.keyboard.press('Control+o');await p.waitForTimeout(400);assert.equal(await p.evaluate(()=>__zoom.id('orders').name),'Orders two');console.log('ok   a bad file is refused and work is kept');
if(process.argv[2])await p.screenshot({path:process.argv[2]});assert.deepEqual(errs,[]);await app.evaluate(({app})=>app.exit(0)).catch(()=>{});fs.rmSync(dir,{recursive:true,force:true})})().catch(e=>{console.error('FAIL',e.message);process.exit(1)});
