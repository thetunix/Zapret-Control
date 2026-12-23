// Real native EXE + isolated WebView2 profiles. Only helper compiled from test-proxy.rs
// is started. No network engine, real service, proxy, production settings or login modified.
'use strict';
const fs=require('node:fs'),path=require('node:path'),net=require('node:net'),os=require('node:os'),assert=require('node:assert/strict');
const {spawn,spawnSync}=require('node:child_process');
const native=path.resolve(__dirname,'..'),bin=path.join(native,'target','release','zapret-control-native.exe');
const work=fs.mkdtempSync(path.join(native,'qa-native-')), screens=path.join(native,'screens');
const lcl=path.join(work,'local'),appdata=path.join(work,'roaming'),data=path.join(lcl,'Tunix','ZapretControlPreview'),tg=path.join(data,'tgws-proxy'),pack=path.join(work,'Пример пакета'),web=path.join(work,'webview');
const delay=n=>new Promise(r=>setTimeout(r,n)), deadline=async(fn,ms=12000)=>{const end=Date.now()+ms;let last;do{try{const v=await fn();if(v)return v;}catch(e){last=e;}await delay(100);}while(Date.now()<end);throw Error('Timed out: '+String(last?.message||fn).slice(0,200))};
const ps=path.join(process.env.SystemRoot,'System32','WindowsPowerShell','v1.0','powershell.exe');
function cleanLaunchCheck(){
 const check=spawnSync(ps,['-NoProfile','-NonInteractive','-Command',"if(Get-Process -Name zapret-control-native,TgWsProxy_windows -ErrorAction SilentlyContinue){exit 7};exit 0"],{windowsHide:true,timeout:6000});if(check.status!==0)throw Error('An existing app/proxy was found or checking failed. Test did not touch it.');
}
function alive(pid){try{process.kill(Number(pid),0);return true;}catch{return false;}}
function scratch(){fs.mkdirSync(work,{recursive:true});for(const p of [tg,pack,path.join(pack,'lists'),path.join(pack,'bin'),web,lcl,appdata,screens])fs.mkdirSync(p,{recursive:true});
 for(const name of ['general.bat','general (ALT).bat','general (ALT2).bat','service.bat'])fs.writeFileSync(path.join(pack,name),':: inert QA fixture; never run\n');
 fs.writeFileSync(path.join(pack,'lists','list-general-user.txt'),'unit.example\r\n');
 fs.writeFileSync(path.join(pack,'bin','winws.exe'),'inert, not executable');
 fs.writeFileSync(path.join(data,'settings.json'),JSON.stringify({package:pack}));
 fs.writeFileSync(path.join(tg,'fixture-marker'),'inert-subprocess');
 fs.writeFileSync(path.join(tg,'release.json'),JSON.stringify({version:'тестовый компонент'}));
 const cmd=spawnSync('rustc.exe',['+1.98.1-x86_64-pc-windows-msvc',path.join(native,'tools','test-proxy.rs'),'-o',path.join(tg,'TgWsProxy_windows.exe')],{cwd:work,encoding:'utf8',windowsHide:true});
 if(cmd.status!==0)throw Error('Could not compile harmless QA helper: '+cmd.stderr);
}
async function freePort(){return await new Promise((ok,no)=>{const s=net.createServer();s.on('error',no);s.listen(0,'127.0.0.1',()=>{let p=s.address().port;s.close(()=>ok(p));})})}
let child=null,lastSock=null;
async function launch(){
 cleanLaunchCheck();
 const port=await freePort();
 child=spawn(bin,['--verify-offscreen'],{cwd:work,windowsHide:true,stdio:'ignore',env:{...process.env,LOCALAPPDATA:lcl,APPDATA:appdata,ZCC_QA_FIXTURE:'inert-subprocess',WEBVIEW2_USER_DATA_FOLDER:web,WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS:'--remote-debugging-address=127.0.0.1 --remote-debugging-port='+port}});
 const get=u=>new Promise((ok,no)=>{const rq=require('node:http').get({hostname:'127.0.0.1',port,path:u,agent:false,timeout:1000},r=>{let s='';r.on('data',v=>s+=v);r.on('end',()=>{try{ok(JSON.parse(s))}catch(e){no(e)}})});rq.on('error',no);rq.on('timeout',()=>rq.destroy(Error('timeout')));});
 console.log('Opened isolated native window',child.pid,'test port',port);
 const target=await deadline(async()=>{if(child.exitCode!==null)throw Error('Test app exited '+child.exitCode);const items=await get('/json/list');if(items.length&&!launch.reported){launch.reported=true;console.log('Native page origins:',items.map(x=>{try{return new URL(x.url).origin}catch{return null}}));}return items.find(o=>o.type==='page'&&/^https?:\/\/tauri\.localhost(?:\/|$)/.test(o.url));},26000);
 const ws=new WebSocket(target.webSocketDebuggerUrl);lastSock=ws;await new Promise((ok,no)=>{ws.addEventListener('open',ok,{once:true});ws.addEventListener('error',no,{once:true})});let seq=0,waiting=new Map();
 ws.addEventListener('message',ev=>{const d=JSON.parse(ev.data);if(d.id&&waiting.has(d.id)){const[ok,no]=waiting.get(d.id);waiting.delete(d.id);if(d.error)no(Error(d.error.message));else ok(d.result);}});
 const send=(method,params={})=>new Promise((ok,no)=>{const id=++seq;waiting.set(id,[ok,no]);ws.send(JSON.stringify({id,method,params}));});
 const ev=async expression=>{const a=await send('Runtime.evaluate',{expression,returnByValue:true,awaitPromise:true});if(a.exceptionDetails)throw Error(a.exceptionDetails.exception?.description||a.exceptionDetails.text);return a.result.value};
 const shot=async n=>{await delay(200);const{data}=await send('Page.captureScreenshot',{format:'png',captureBeyondViewport:false});fs.writeFileSync(path.join(screens,n+'.png'),Buffer.from(data,'base64'));};
 const click=async selector=>{const o=await ev("(()=>{const n=document.querySelector("+JSON.stringify(selector)+");if(!n||n.disabled)return false;n.click();return true})()");assert.equal(o,true,'Clickable: '+selector);};
 await deadline(()=>ev("!!window.__TAURI__ && document.querySelector('#view h1')?.textContent==='Обзор' && !!document.querySelector('.hero')"));
 return {ev,shot,click};
}
async function close(){if(!child)return;const exact=child;const psres=spawnSync(ps,['-NoProfile','-NonInteractive','-Command',"$p=Get-Process -Id $env:ZCC_QA_PID -ErrorAction SilentlyContinue;if($p -and $p.ProcessName -eq 'zapret-control-native'){[void]$p.CloseMainWindow()}"],{env:{...process.env,ZCC_QA_PID:String(exact.pid)},windowsHide:true});if(psres.status!==0)throw Error('Cannot close owned window'); await deadline(()=>exact.exitCode!==null||!alive(exact.pid),12000);lastSock?.close();lastSock=null;child=null;}
(async()=>{
 cleanLaunchCheck();scratch();
 let {ev,click,shot}=await launch();const st=()=>ev("window.__TAURI__.core.invoke('snapshot')");
 let s=await st();assert.equal(s.autoProxy,false);assert.equal(s.proxy.kind,'stopped');assert.equal(s.package.profiles.length,3);assert.equal(fs.existsSync(path.join(tg,'starts.txt')),false);
 await shot('01-overview');
 await click('nav [data-page="proxy"]');await click('[data-pref="autoProxy"]');
 await deadline(()=>ev("document.querySelector('[data-pref=autoProxy]')?.getAttribute('aria-checked')==='true'"));
 assert.equal(JSON.parse(fs.readFileSync(path.join(data,'settings.json'))).autoProxy,true);
 assert.equal(fs.existsSync(path.join(tg,'starts.txt')),false,'enabling checkbox alone must not start');
 await click('nav [data-page="profiles"]');await click('[data-act="readList"]');await deadline(()=>ev("document.querySelector('#domains')?.value.includes('unit.example')"));await ev("document.querySelector('#domains').value='changed.example'");
 await click('[data-act="saveList"]');await click('#modal-ok');await deadline(()=>fs.readFileSync(path.join(pack,'lists','list-general-user.txt'),'utf8').includes('changed.example'));assert.ok(fs.readdirSync(path.join(data,'backups')).length);
 await click('nav [data-page="settings"]');assert.equal(await ev("document.querySelector('[data-pref=closeToTray]').getAttribute('aria-checked')"),'false');
 await close();
 ({ev,click,shot}=await launch());s=await deadline(async()=>{const x=await st();return x.proxy.kind==='running'&&x});
 assert.equal(s.autoProxy,true);let starts=()=>fs.readFileSync(path.join(tg,'starts.txt'),'utf8').trim().split(/\r?\n/);assert.equal(starts().length,1);const pid=Number(starts()[0]);assert.ok(alive(pid));
 await ev("Promise.allSettled([window.__TAURI__.core.invoke('action',{name:'proxyStart'}),window.__TAURI__.core.invoke('action',{name:'proxyStart'})])");
 assert.equal(starts().length,1);await click('nav [data-page="proxy"]');await shot('02-telegram');await click('[data-act="proxyStop"]');await deadline(()=>!alive(pid));
 await deadline(()=>ev("!!document.querySelector('[data-act=proxyStart]')"));
 await click('[data-act="proxyStart"]');await deadline(()=>starts().length===2);const second=Number(starts()[1]);assert.ok(alive(second));await close();await deadline(()=>!alive(second));
 console.log(JSON.stringify({result:'PASS',native:true,process:'harmless test helper only',checks:['first run default off','native profile inventory','domains editor IPC + backup','switch writes preferences','switch does not start immediately','cold start launches a single fixture','duplicate clicks do not fork again','stop only owned child','normal app exit removes own helper'],screens:['01-overview.png','02-telegram.png']}));
})().catch(async e=>{console.error(e.stack);try{const p=child;if(p&&p.exitCode===null){try{await close()}catch{p.kill()}}}catch{};process.exitCode=1;});
