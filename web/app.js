(()=>{
"use strict";
const $ = id => document.getElementById(id);
const all = q => Array.from(document.querySelectorAll(q));
const icons = {
 keyboard:"M3 5h18v14H3z M6 9h.1m3 0h.1m3 0h.1m3 0h.1m3 0h.1 M6 12h.1m3 0h.1m3 0h.1m3 0h.1m3 0h.1 M8 15h8",
 tray:"M5 11l-3 5v5h20v-5l-3-5 M2 16h6l1 2h6l1-2h6 M12 2v11m-4-4 4 4 4-4",
 settings:"M9 4l1-2h4l1 2 2 1 2-.2 2 3.4-1.4 2v3.6l1.4 2-2 3.4-2-.2-2 1-1 2h-4l-1-2-2-1-2 .2-2-3.4 1.4-2v-3.6L3 8.2 5 4.8 7 5z M15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 1 1 7 0",
 phone:"M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2 M11 18h2",
 expand:"M8 4H4v4 M16 4h4v4 M4 16v4h4 M16 20h4v-4",
 copy:"M9 9h12v12H9z M5 15H3V3h12v2",
 refresh:"M20 10a8 8 0 0 0-14-4L3 9m0-5v5h5 M4 14a8 8 0 0 0 14 4l3-3m0 5v-5h-5",
 pulse:"M2 12h5l3-9 4 18 3-9h5",
 code:"M7 7l-5 5 5 5m10-10 5 5-5 5m-3-14-4 18",
 speed:"M3 19a10 10 0 1 1 18 0H3 M12 14l5-6 M13 14a1 1 0 1 0-2 0 1 1 0 0 0 2 0",
 pause:"M6 5h4v14H6z M14 5h4v14h-4z",play:"M6 4l13 8-13 8z",stop:"M5 5h14v14H5z",
 list:"M3 6h1m4 0h13M3 12h1m4 0h13M3 18h1m4 0h13",
 trash:"M3 6h18 M6 6l1 15h10l1-15 M9 6V3h6v3 M10 10v7m4-7v7",
 shield:"M12 2l9 4v6q-1 6-9 10-8-4-9-10V6z M8 12l3 3 5-6",
 bookmark:"M6 3h12v18l-6-4-6 4z",x:"M5 5l14 14M5 19 19 5",
 external:"M15 3h6v6M21 3 10 14M10 5H4v15h15v-6"
};
function icon(name) {
 const svg=document.createElementNS("http://www.w3.org/2000/svg","svg");
 svg.setAttribute("viewBox","0 0 24 24");svg.setAttribute("aria-hidden","true");
 const path=document.createElementNS(svg.namespaceURI,"path");path.setAttribute("d",icons[name]);svg.append(path);return svg;
}
all("[data-i]").forEach(i=>i.replaceWith(icon(i.dataset.i)));
for(let i=0;i<36;i++)document.querySelector(".keyboard").append(document.createElement("span"));
function read(key,fallback){try{return JSON.parse(localStorage.getItem(key))??fallback}catch{return fallback}}
function save(key,val){try{localStorage.setItem(key,JSON.stringify(val))}catch{toast("Local storage is full or unavailable.")}}
function text(id,value){const el=$(id);if(el.textContent!==String(value))el.textContent=value}
function click(id,fn){$(id).onclick=async e=>{try{await fn(e)}catch(err){toast(err.message)}}}
function button(label,fn){const b=document.createElement("button");b.textContent=label;b.onclick=fn;return b}
let toastTimer;
function toast(msg,undo){
 clearTimeout(toastTimer);const box=$("toast");box.replaceChildren(msg);box.hidden=false;
 if(undo)box.append(button("Undo",()=>{undo();box.hidden=true}));
 toastTimer=setTimeout(()=>box.hidden=true,undo?6000:3200);
}
const desktop=!!window.desktopToken;
const desktopKey=window.desktopToken;
delete window.desktopToken;
const desktopCommand=msg=>{if(desktop)window.ipc?.postMessage(msg)};
let session="",reviewId="";
try{localStorage.removeItem("keyflow:pin")}catch{}
if(location.search||location.hash)history.replaceState(null,"","/");
let current={state:"idle",typed:0,total:0},editor=!desktop,connected=false,requestNo=0;
let qrKey="",logsKey="",pending=false,ownJob=0,chars=[],lastState="";
const busy=()=>current.waiting||["typing","countdown","paused"].includes(current.state);
const names={code:"Code",shift:"Shift+Enter",enter:"Enter"};
const labels={idle:"Idle",countdown:"Starting",typing:"Typing",paused:"Paused",done:"Completed",stopped:"Stopped"};
const titles={idle:"Ready to type",typing:"Typing now",paused:"Typing paused",done:"Typing complete",stopped:"Typing stopped"};
const pct=()=>current.total?Math.floor(100*current.typed/current.total):0;
const title=()=>current.waiting?"Awaiting PC approval":current.state==="countdown"?"Starting in "+current.countdown+"s":titles[current.state];
function views(){
 $("desktopNav").hidden=!desktop;$("forget").hidden=desktop||!connected;
 $("dashboard").hidden=!desktop||editor;$("controller").hidden=!editor||(!desktop&&!session);
 $("login").hidden=desktop||!!session;
 $("open").lastChild.nodeValue=editor?"Dashboard":"Open controller";
 $("open").firstChild.replaceWith(icon(editor?"pulse":"keyboard"));
}
async function api(name,data){
 const headers={"X-KeyFlow":"1"};
 if(desktop)headers["X-Desktop"]=desktopKey;
 else if(session)headers.Authorization="Bearer "+session;
 if(data)headers["Content-Type"]="application/json";
 const res=await fetch("/api/"+name,{method:data?"POST":"GET",headers,body:data?JSON.stringify(data):undefined,signal:AbortSignal.timeout(8000),redirect:"error",credentials:"omit",cache:"no-store",mode:"same-origin"});
 if(!res.ok){
   const msg=(await res.json().catch(()=>null))?.error||"Could not complete the request.";
   if(!desktop&&res.status===401)disconnect(msg);
   throw Error(msg);
 }
 return name==="qr"?res.blob():res.json();
}
function disconnect(msg=""){
 session="";connected=false;requestNo++;ownJob=0;current={state:"idle",typed:0,total:0};
 clearTimeout(timer);timer=null;clearTimeout(toastTimer);$("toast").replaceChildren();$("toast").hidden=true;
 all("dialog[open]").forEach(d=>d.close());
 S.text="";chars=[];snips.length=0;snippets();$("snippet").value=$("text").value="";
 text("before","");text("after","");$("pairs").checked=true;
 $("digits").value="";text("problem",msg);text("online","Not paired");$("online").classList.add("off");views();
}
window.addEventListener("pagehide",()=>{
 if(desktop||!session)return;
 const headers={"X-KeyFlow":"1","Content-Type":"application/json",Authorization:"Bearer "+session};
 disconnect();
 fetch("/api/disconnect",{method:"POST",headers,body:"{}",keepalive:true,redirect:"error",credentials:"omit",mode:"same-origin"}).catch(()=>{});
});
async function command(op,data={}){const resp=await api(op,data);await poll();return resp}
async function poll(){
 if(!desktop&&!session)return;
 const num=++requestNo;
 try{
   const job=await api("status");
   if(num!==requestNo)return;
   if(!connected){connected=true;views()}
   current=job;
   const active=job.desktop?.trust.saved.find(p=>p.active);
   text("online",desktop?(active?active.name:job.desktop.phone?"Controller paired":job.desktop.lan?"Server online":"Desktop only"):"Connected");
   $("online").classList.remove("off");
   if(desktop)dashboard(job);
   if(editor)render();
   if(lastState&&lastState!==job.state&&["done","stopped"].includes(job.state))navigator.vibrate?.(120);
   lastState=job.state;
 }catch(err){
   if(num!==requestNo)return;
   connected=false;text("online","Reconnecting");$("online").classList.add("off");
   $("go").disabled=true;
   text("info","Check Wi-Fi and confirm KeyFlow is running on your PC.");
 }
}
async function loop(){await poll();setTimeout(loop,busy()?270:1100)}
async function updateQr(key){
 try{
  const blob=await api("qr",{});
  if(qrKey!==key)return;
  const old=$("qr").src;$("bigQR").src=$("qr").src=URL.createObjectURL(blob);
  if(old.startsWith("blob:"))URL.revokeObjectURL(old);
 }catch{qrKey=""}
}
async function review(request){
 if(!request){
   reviewId="";text("preview","");$("approval").close();return
 }
 if(reviewId===request.nonce)return;
 const nonce=request.nonce;reviewId=nonce;
 $("approve").disabled=true;text("preview","Loading request…");
 text("description",request.length+" characters · "+names[request.mode]+(request.clean?" · Clears text after the cursor":""));
 if(!$("approval").open)$("approval").showModal();
 try{
  const item=await api("preview",{nonce});
  if(reviewId!==nonce)return;
  text("preview",item.text);
  text("description",$("description").textContent+" · "+item.delay+"s to focus your editor");
  $("approve").disabled=false;
 }catch{if(reviewId===nonce)text("preview","Preview unavailable. Decline and try again.")}
}
for(const op of ["approve","deny"])click(op,async()=>{
 if(!reviewId)return;
 $("approve").disabled=true;
 await command(op,{nonce:reviewId});
});
$("approval").oncancel=e=>{e.preventDefault();$("deny").click()};
function dashboard(j){
 const d=j.desktop;
 trustedPhones(d);
 $("access").checked=d.lan;$("local").hidden=d.lan;$("pairing").hidden=$("expand").hidden=!d.lan;
  if(!d.lan&&$("big").open)$("big").close();
 text("url",d.url);text("pin",d.pin||"—");text("host","Local port "+new URL(d.url).port);
 text("pinLabel",d.pin?"Single-use PIN · "+d.seconds+"s left":d.phone?"Paired":"Generate a PIN to connect");
 $("revoke").hidden=!d.phone;
 text("pairHint",d.trust.saved.length?"Scan to reconnect or pair with a PIN.":"Scan on trusted Wi‑Fi, then enter the single-use PIN below.");
 text("build","KeyFlow "+j.version+" · Windows x64 · Rust · "+d.url);
 review(d.approval);
 text("state",labels[j.state]);$("state").dataset.state=j.state;
 document.querySelector(".version").textContent="v"+j.version;
 if(!d.lan)qrKey="";else if(qrKey!==d.url){qrKey=d.url;updateQr(qrKey)}
 text("headline",title());text("summary",(j.message&&j.message!==title()?j.message:"")||(busy()?"Keep the destination window focused.":j.state==="done"?"All characters sent.":"Open the controller to start a typing job."));
 text("count",j.typed.toLocaleString()+" / "+j.total.toLocaleString()+" characters");
 text("pct",pct()+"%");$("progress").value=pct();text("modeVal",names[j.mode]);text("cpsVal",j.cps+" CPS");text("wpm",Math.round(j.cps*12)+" WPM");
 $("pause").disabled=!["typing","paused"].includes(j.state);$("stop").disabled=!busy();
 const paused=j.state==="paused",label=paused?"Resume":"Pause";
 if($("pause").children[1].textContent!==label){$("pause").children[1].textContent=label;$("pause").firstChild.replaceWith(icon(paused?"play":"pause"))}
 const key=JSON.stringify(d.logs);
 if(key!==logsKey){
  logsKey=key;$("logs").replaceChildren(...d.logs.map(([ms,msg])=>{
   const item=document.createElement("div"),t=document.createElement("time");
   t.textContent=new Date(ms).toLocaleTimeString("en-GB");item.append(t,msg);return item
  }));
  if(!d.logs.length)$("logs").append("No recent activity.");
  $("clearLog").disabled=!d.logs.length;
 }
}
// Keep the non-exportable signing key in this browser's origin-bound key store.
const hex=buffer=>Array.from(new Uint8Array(buffer),n=>n.toString(16).padStart(2,"0")).join("");
async function deviceKey(create){
 if(location.protocol!=="https:"||!crypto.subtle||!window.indexedDB)return null;
 const db=await new Promise((resolve,reject)=>{
  const r=indexedDB.open("keyflow-device",1);
  r.onupgradeneeded=()=>r.result.createObjectStore("keys");
  r.onsuccess=()=>resolve(r.result);r.onerror=r.onblocked=()=>reject(Error("Browser storage unavailable."));
 });
 try{
  const access=value=>new Promise((resolve,reject)=>{
   const tx=db.transaction("keys",value?"readwrite":"readonly");
   const store=tx.objectStore("keys");
   const r=value?store.put(value,"phone"):store.get("phone");
   tx.oncomplete=()=>resolve(r.result);tx.onabort=()=>reject(Error("Browser storage unavailable."));
  });
  let pair=await access();
  if(!pair&&create){
   pair=await crypto.subtle.generateKey({name:"ECDSA",namedCurve:"P-256"},false,["sign","verify"]);
   await access(pair);
  }
  return pair?{key:hex(await crypto.subtle.exportKey("raw",pair.publicKey)),signer:pair.privateKey}:null;
 }finally{db.close()}
}
function showDevice(device){
 $("reconnect").hidden=$("deviceCode").hidden=!device;
 text("deviceCode",device?"Browser ID · "+device.key.slice(2,10).toUpperCase():"");
}
if(!desktop)deviceKey(false).then(showDevice).catch(()=>{});
async function prove(device){
 const {nonce}=await api("challenge",{});
 const message=new TextEncoder().encode("KeyFlow reconnect v1:"+nonce);
 const signature=hex(await crypto.subtle.sign({name:"ECDSA",hash:"SHA-256"},device.signer,message));
 return {key:device.key,signature,nonce};
}
click("reconnect",async()=>{
 if(pending)return;
 pending=true;$("reconnect").disabled=true;text("problem","");
 try{
  const device=await deviceKey(false);
  if(!device)throw Error("Use a PIN to pair this browser.");
  session=(await api("reconnect",await prove(device))).token;
  await poll();
 }catch(e){disconnect(e.message)}
 finally{pending=false;$("reconnect").disabled=false;meta()}
});
let phonesView="";
function trustedPhones(d){
 const {ready,saved,current:phone}=d.trust;
 const view=JSON.stringify([d.trust,d.phone,d.lan]);
 if(view===phonesView)return;
 phonesView=view;
 text("phoneCount",saved.length);
 text("trustError","");
 const active=saved.find(p=>p.active);
 $("trustForm").hidden=!ready||!phone||!!active;
 $("phoneName").value="";
 text("trustHint",!ready?"Phone storage unavailable. Check your Windows profile.":active?
  active.name+" is connected.":phone?"Match browser ID "+phone.code.toUpperCase()+" on your phone before saving.":
  d.phone?"To save a phone, pair over HTTPS with browser storage enabled.":
  d.lan?"Scan the QR code and pair with a PIN to add a phone.":"Enable phone access and pair with a PIN to add a phone.");
 $("phoneList").replaceChildren(...saved.map(p=>{
  const item=document.createElement("div"),label=document.createElement("span");
  label.textContent=p.name+" · "+p.code.toUpperCase();
  const remove=button("Remove",async()=>{
   remove.disabled=true;
   try{await command("remove-phone",{id:p.id})}
   catch(e){text("trustError",e.message);remove.disabled=false}
  });
  remove.setAttribute("aria-label","Remove "+p.name);
  item.append(label,remove);return item;
 }));
}
$("trustForm").onsubmit=async e=>{
 e.preventDefault();
 const submit=e.target.querySelector("button");submit.disabled=true;
 try{await command("trust",{name:$("phoneName").value.trim(),session:current.desktop.trust.current.session})}
 catch(err){text("trustError",err.message)}
 finally{submit.disabled=false}
};
$("pair").onsubmit=async e=>{
 e.preventDefault();if(pending)return;pending=true;
 const pin=$("digits").value.trim();$("digits").value="";text("problem","");const b=e.target.querySelector("button");b.disabled=true;b.textContent="Connecting…";
 try{
  const device=await deviceKey(true).catch(()=>null);
  showDevice(device);
  session=(await api("pair",{pin,proof:device?await prove(device):undefined})).token;await poll()
 }
 catch(err){disconnect(err.message||"Unable to pair. Check the connection.")}
 finally{pending=false;b.disabled=false;b.textContent="Connect to PC";meta()}
};
click("forget",async()=>{
 try{await api("disconnect",{});disconnect()}
 catch{disconnect("Disconnected locally. Revoke the session on your PC if it is still active.")}
});
click("revoke",()=>command("disconnect"));
click("open",()=>{editor=!editor;views();render();scrollTo(0,0)});
click("settings",()=>$("options").showModal());
click("expand",()=>$("big").showModal());click("scan",()=>$("big").showModal());
click("regen",async()=>{
 if(current.desktop?.phone||current.desktop?.pin)$("confirm").showModal();
 else await command("newpin");
});
click("newpin",async()=>{await command("newpin");$("confirm").close();toast("New PIN generated")});
async function network(op,data){
 $("access").disabled=true;text("networkError","");
 try{await command(op,data);$("options").close()}
 catch(e){text("networkError",e.message);$("tlsHelp").open=true;await poll()}
 finally{$("access").disabled=false}
}
click("access",()=>network("access",{enabled:$("access").checked}));
click("enable",()=>{$("tlsHelp").open=true;$("options").showModal()});
click("refresh",()=>network("refresh",{}));
click("clearLog",()=>command("clear"));
for(const id of ["quit","hide"])click(id,()=>desktopCommand(id));
for(const id of ["browser","localBrowser"])click(id,async()=>{
 $("options").close();
 if(current.desktop?.phone){toast("Disconnect the paired controller first.");return}
 if(!current.desktop?.pin)await command("newpin");
 desktopCommand("browser")
});
for(const id of ["pause","stop"])click(id,()=>command(id));
all("[data-close]").forEach(b=>b.onclick=()=>b.closest("dialog").close());
all("[data-copy]").forEach(b=>b.onclick=async()=>{
 if(b.dataset.copy!=="url")return;const el=$("url");
 try{await navigator.clipboard.writeText(el.textContent);toast("Address copied")}
 catch{window.getSelection().selectAllChildren(el);toast("Press Ctrl+C to copy the selection.")}
});
if(desktop)for(const id of ["tray","top","large"]){
 const el=$(id);el.checked=read("kf:"+id,id==="tray");
 const apply=()=>id==="large"?$("scan").classList.toggle("large",el.checked):desktopCommand(id+(el.checked?"-on":"-off"));
 el.onchange=()=>{save("kf:"+id,el.checked);apply()};apply();
}
document.addEventListener("keydown",e=>{
 if(!e.ctrlKey&&!e.metaKey)return;
 if(desktop&&["m","q"].includes(e.key)){e.preventDefault();desktopCommand(e.key==="m"?"hide":"quit")}
 if(e.key==="Enter"&&e.target===$("text")){e.preventDefault();$("go").click()}
});

// Only non-sensitive preferences persist. Drafts and snippets stay in this page.
const preferences=read("kf:prefs",{})||{};
const S={text:"",cps:14,mode:"code",delay:5,human:preferences.human===true};
if(Object.hasOwn(names,preferences.mode))S.mode=preferences.mode;
if(Number.isInteger(preferences.cps)&&preferences.cps>=1&&preferences.cps<=200)S.cps=preferences.cps;
if(Number.isInteger(preferences.delay)&&preferences.delay>=0&&preferences.delay<=60)S.delay=preferences.delay;
const persist=()=>save("kf:prefs",{cps:S.cps,mode:S.mode,delay:S.delay,human:S.human});
const snips=[];
let timer,commitId;
function meta(){
 const n=Array.from(S.text).length,lines=n?S.text.split("\n").length:0;
 text("length",n.toLocaleString()+" characters · "+lines+" lines");
 const code=S.mode==="code";
 const trim=code&&$("pairs").checked?(S.text.match(/^.*[(\[{"'\x60<]/gm)||[]).length:0;
 const overhead=code&&n ? .258*(lines-1)+.105*trim : 0;
 const sec=Math.ceil(n/(code?Math.min(S.cps,143):S.cps)+overhead);
 text("estimate",n?"~"+(sec>59?Math.floor(sec/60)+"m ":"")+sec%60+"s":"");
 $("clean").disabled=$("clear").disabled=$("save").disabled=busy()||!n;
 $("go").disabled=pending||!connected||current.waiting||current.state==="countdown"||(!busy()&&!S.text.trim());
}
function setText(value){
 S.text=value.replace(/\r\n?/g,"\n");$("text").value=S.text;persist();meta()
}
function replace(value,msg){
 const old=S.text;setText(value);toast(msg,old?()=>setText(old):null)
}
$("text").oninput=e=>{S.text=e.target.value;persist();meta()};
click("clear",()=>replace("","Text cleared"));
click("clean",()=>replace(S.text.replace(/\t/g,"    ").replace(/[ \t]+$/gm,""),"Indentation cleaned"));
click("paste",async()=>{
 const context=session;
 try{const t=await navigator.clipboard.readText();if(context!==session||busy())return;if(t)replace(t,"Text pasted");else toast("Clipboard is empty")}
 catch{$("text").focus();toast("Long-press the editor or use Ctrl+V to paste.")}
});
function snippets(){
 $("items").replaceChildren();
 if(!snips.length){const p=document.createElement("p");p.textContent="Save text here until you disconnect or close this page.";$("items").append(p)}
 snips.forEach((item,i)=>{
  const row=document.createElement("div");row.className="row";
  const load=button(item.name,()=>{if(!busy()){replace(item.text,"Snippet loaded");$("text").focus()}});
  const del=button("",()=>{snips.splice(i,1);updateSnips();toast("Snippet deleted",()=>{snips.splice(i,0,item);updateSnips()})});
  del.className="plain";del.append(icon("trash"));del.setAttribute("aria-label","Delete "+item.name);
  row.append(load,del);$("items").append(row)
 });
}
function updateSnips(){snippets()}
click("save",()=>{$("snippet").value=S.text.trim().split("\n")[0].slice(0,30);$("name").showModal();$("snippet").select()});
$("saveForm").onsubmit=e=>{
 e.preventDefault();if(snips.length>=25)return toast("Keep up to 25 snippets per session.");const name=$("snippet").value.trim();if(!name)return;
 snips.unshift({name,text:S.text});updateSnips();$("name").close();toast("Snippet saved")
};
function options(){
 all("[data-mode]").forEach(b=>b.setAttribute("aria-pressed",b.dataset.mode===S.mode));
 $("pairOption").hidden=S.mode!=="code";
 text("modeHint",{code:$("pairs").checked?"Start in an empty editor. Bracket cleanup clears text to the right of the cursor, including on the last line.":"Dismiss suggestions and reset indentation. Turn off bracket and quote pairing in your editor.",shift:"Use Shift+Enter for line breaks in chat apps.",enter:"Press Enter for each new line in plain text."}[S.mode]);
 text("delay",S.delay+" s");$("human").checked=S.human;
 $("less").disabled=busy()||S.delay===0;$("more").disabled=busy()||S.delay===60;
}
all("[data-mode]").forEach(b=>b.onclick=()=>{S.mode=b.dataset.mode;persist();options();meta()});
$("pairs").onchange=()=>{options();meta()};
for(const id of ["more","less"])click(id,()=>{S.delay=Math.max(0,Math.min(60,S.delay+(id==="more"?1:-1)));persist();options()});
$("human").onchange=e=>{S.human=e.target.checked;persist()};
function speed(val,send=false,slide=false){
 S.cps=Math.min(200,Math.max(1,Math.round(val)));
 text("rate",S.cps+" CPS · "+S.cps*12+" WPM");
 if(!slide)$("speed").value=Math.log(S.cps)/Math.log(200)*100;
 all("[data-cps]").forEach(b=>b.setAttribute("aria-pressed",+b.dataset.cps===S.cps));
 meta();if(!send)return;
 persist();clearTimeout(timer);
 if(busy()&&!current.waiting){
  commitId=current.id;
  timer=setTimeout(async()=>{try{if(busy()&&commitId===current.id)await command("speed",{cps:S.cps})}catch(err){toast(err.message)}finally{timer=null}},140);
 }
}
for(const [label,c] of [["Slow",5],["Natural",14],["Fast",45],["Turbo",120]]){
 const b=button(label,()=>speed(c,true));b.dataset.cps=c;
 const note=document.createElement("small");note.textContent=c;b.append(note);document.querySelector(".presets").append(b)
}
$("speed").oninput=e=>speed(200**(+e.target.value/100),true,true);
const step=c=>c<20?1:c<60?5:10;
click("faster",()=>speed(S.cps+step(S.cps),true));click("slower",()=>speed(S.cps-step(S.cps-1),true));
click("go",async()=>{
 if(pending)return;
 if(current.waiting)return;if(busy()){await command("pause");return}
 pending=true;meta();
 try{
  chars=Array.from(S.text);
  const res=await api("start",{text:S.text,cps:S.cps,newline:S.mode,delay:S.delay,humanize:S.human,clean_pairs:S.mode==="code"&&$("pairs").checked});
  ownJob=res.id;await poll()
 }finally{pending=false;meta()}
});
click("halt",()=>command("stop"));
function render(){
 const j=current,run=busy(),own=run&&!j.waiting&&j.id===ownJob;
 $("text").hidden=own;$("tape").hidden=!own;
 if(own){
  text("before",chars.slice(Math.max(0,j.typed-120),j.typed).join(""));
  text("after",chars.slice(j.typed,j.typed+400).join(""));
  $("tape").scrollTop=Math.max(0,$("after").offsetTop-$("tape").offsetTop-70);
 }
 $("text").readOnly=$("modes").disabled=$("human").disabled=$("paste").disabled=run;
 $("halt").hidden=$("bar").hidden=!run;$("bar").value=pct();
 if(run&&!j.waiting&&!timer&&j.cps!==S.cps)speed(j.cps);
 text("go",j.waiting?"Awaiting PC":j.state==="countdown"?"Starting…":j.state==="typing"?"Pause":j.state==="paused"?"Resume":desktop?"Start typing":"Request typing");
 text("live",title());
 const details=names[j.mode]+" · "+j.typed+" / "+j.total+" · "+pct()+"%";
 text("info",j.waiting?"Review the text on the KeyFlow dashboard within 60 seconds.":j.message&&j.message!==title()?j.message:run?details+" · F8 stops":j.state==="stopped"||j.state==="done"?details:desktop?"Focus the destination on your PC before typing starts.":"Your PC must approve the text before typing.");
 for(const el of all("#items button"))el.disabled=run;
 options();meta()
}
$("text").value=S.text;snippets();options();speed(S.cps);views();loop();

})();
