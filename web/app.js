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
const desktopCommand=msg=>window.ipc?.postMessage(msg);
const token=new URLSearchParams(location.hash.slice(1)).get("pin")||new URLSearchParams(location.search).get("pin");
let pin=desktop?"":token||localStorage.getItem("keyflow:pin")||"";
if(token)history.replaceState(null,"","/");
let current={state:"idle",typed:0,total:0},editor=!desktop,connected=false,requestNo=0;
let qrKey="",logsKey="",pending=false,ownJob=0,chars=[],lastState="";
const busy=()=>["typing","countdown","paused"].includes(current.state);
const names={code:"Code",shift:"Shift+Enter",enter:"Enter"};
const labels={idle:"Idle",countdown:"Starting",typing:"Typing",paused:"Paused",done:"Completed",stopped:"Stopped"};
const titles={idle:"Ready to type",typing:"Typing now",paused:"Typing paused",done:"Typing complete",stopped:"Typing stopped"};
const pct=()=>current.total?Math.floor(100*current.typed/current.total):0;
const title=()=>current.state==="countdown"?"Starting in "+current.countdown+"s":titles[current.state];
function views(){
 $("desktopNav").hidden=!desktop;$("forget").hidden=desktop||!connected;
 $("dashboard").hidden=!desktop||editor;$("controller").hidden=!editor||(!connected&&!desktop&&!pin);
 $("login").hidden=desktop||connected||!!pin;
 $("open").lastChild.nodeValue=editor?"Dashboard":"Open controller";
 $("open").firstChild.replaceWith(icon(editor?"pulse":"keyboard"));
}
async function api(name,data){
 const headers=desktop?{"X-Desktop":window.desktopToken}:{"X-Pin":pin};
 if(data)headers["Content-Type"]="application/json";
 const res=await fetch("/api/"+name,{method:data?"POST":"GET",headers,body:data?JSON.stringify(data):undefined,signal:AbortSignal.timeout(5000)});
 if(!res.ok){
   const msg=(await res.json().catch(()=>null))?.error||"Could not complete the request.";
   if(!desktop&&[401,429,403].includes(res.status)){disconnect(msg)}
   throw Error(msg);
 }
 return name==="qr"?res.blob():res.json();
}
function disconnect(msg=""){
 pin="";localStorage.removeItem("keyflow:pin");connected=false;requestNo++;ownJob=0;
 $("digits").value="";text("problem",msg);text("online","Not paired");$("online").classList.add("off");views();
}
async function command(op,data={}){const resp=await api(op,data);await poll();return resp}
async function poll(){
 if(!desktop&&!pin)return;
 const num=++requestNo;
 try{
   const job=await api("status");
   if(num!==requestNo)return;
   if(!connected){connected=true;if(!desktop)localStorage.setItem("keyflow:pin",pin);views()}
   current=job;
   text("online",desktop?(job.desktop.phone?"Phone connected":job.desktop.lan?"Server online":"Desktop only"):"Connected");
   $("online").classList.remove("off");
   if(desktop)dashboard(job);
   if(editor)render();
   if(lastState&&lastState!==job.state&&["done","stopped"].includes(job.state))navigator.vibrate?.(120);
   lastState=job.state;
 }catch(err){
   if(num!==requestNo)return;
   connected=false;text("online","Reconnecting");$("online").classList.add("off");
   $("go").disabled=true;
   if(!desktop&&!$("login").hidden){disconnect("Can't reach the PC. Check Wi-Fi and try again.")}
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
function dashboard(j){
 const d=j.desktop;
 $("access").checked=d.lan;$("local").hidden=d.lan;$("pairing").hidden=$("expand").hidden=!d.lan;
 if(!d.lan&&$("big").open)$("big").close();
 text("url",d.url);text("pin",d.pin);text("host",j.host+"   ·   Port "+new URL(d.url).port);
 text("pairHint",d.url.includes("127.0.0.1")?"No network found. Connect to Wi-Fi and refresh in Settings.":"Scan with your phone’s camera on the same Wi-Fi network.");
 text("build","KeyFlow "+j.version+" · Windows x64 · Rust · "+j.host+" · "+d.url);
 text("state",labels[j.state]);$("state").dataset.state=j.state;
 document.querySelector(".version").textContent="v"+j.version;
 if(qrKey!==d.url+d.pin){qrKey=d.url+d.pin;updateQr(qrKey)}
 text("headline",title());text("summary",(j.message&&j.message!==title()?j.message:"")||(busy()?"Keep the destination window focused.":j.state==="done"?"All characters sent.":"Start from your phone or open the controller."));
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
$("pair").onsubmit=async e=>{
 e.preventDefault();if(pending)return;pending=true;
 pin=$("digits").value.trim();text("problem","");const b=e.target.querySelector("button");b.disabled=true;b.textContent="Connecting…";
 await poll();pending=false;b.disabled=false;b.textContent="Connect to PC";
};
click("forget",()=>disconnect());
click("open",()=>{editor=!editor;views();render();scrollTo(0,0)});
click("settings",()=>$("options").showModal());
click("expand",()=>$("big").showModal());click("scan",()=>$("big").showModal());
click("regen",()=>$("confirm").showModal());
click("newpin",async()=>{await command("newpin");$("confirm").close();toast("New PIN generated")});
click("access",async()=>{await command("access")});click("enable",()=>command("access"));
click("refresh",async()=>{await command("refresh");$("options").close();toast("Network address refreshed")});
click("clearLog",()=>command("clear"));
for(const id of ["quit","hide","browser"])click(id,()=>desktopCommand(id));
for(const id of ["pause","stop"])click(id,()=>command(id));
all("[data-close]").forEach(b=>b.onclick=()=>b.closest("dialog").close());
all("[data-copy]").forEach(b=>b.onclick=async()=>{
 const el=$(b.dataset.copy);
 try{await navigator.clipboard.writeText(el.textContent);toast(el.id==="pin"?"PIN copied":"Address copied")}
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

const S={text:"",cps:14,mode:"code",delay:5,human:false,...read("keyflow:v2",{})};
if(!Object.hasOwn(names,S.mode))S.mode="code";
const persist=()=>save("keyflow:v2",S);
const snips=read("keyflow:snips",[]);
let timer,commitId;
function meta(){
 const n=Array.from(S.text).length,lines=n?S.text.split("\n").length:0;
 text("length",n.toLocaleString()+" characters · "+lines+" lines");
 const sec=Math.ceil(n/S.cps+(S.mode==="code"?.1*lines:0));
 text("estimate",n?"~"+(sec>59?Math.floor(sec/60)+"m ":"")+sec%60+"s":"");
 $("clean").disabled=$("clear").disabled=$("save").disabled=busy()||!n;
 $("go").disabled=pending||!connected||current.state==="countdown"||(!busy()&&!S.text.trim());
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
 try{const t=await navigator.clipboard.readText();if(t)replace(t,"Text pasted");else toast("Clipboard is empty")}
 catch{$("text").focus();toast("Long-press the editor or use Ctrl+V to paste.")}
});
function snippets(){
 $("items").replaceChildren();
 if(!snips.length){const p=document.createElement("p");p.textContent="Save text from the editor to reuse it here.";$("items").append(p)}
 snips.forEach((item,i)=>{
  const row=document.createElement("div");row.className="row";
  const load=button(item.name,()=>{if(!busy()){replace(item.text,"Snippet loaded");$("text").focus()}});
  const del=button("",()=>{snips.splice(i,1);updateSnips();toast("Snippet deleted",()=>{snips.splice(i,0,item);updateSnips()})});
  del.className="plain";del.append(icon("trash"));del.setAttribute("aria-label","Delete "+item.name);
  row.append(load,del);$("items").append(row)
 });
}
function updateSnips(){save("keyflow:snips",snips);snippets()}
click("save",()=>{$("snippet").value=S.text.trim().split("\n")[0].slice(0,30);$("name").showModal();$("snippet").select()});
$("saveForm").onsubmit=e=>{
 e.preventDefault();const name=$("snippet").value.trim();if(!name)return;
 snips.unshift({name,text:S.text});updateSnips();$("name").close();toast("Snippet saved")
};
function options(){
 all("[data-mode]").forEach(b=>b.setAttribute("aria-pressed",b.dataset.mode===S.mode));
 $("pairOption").hidden=S.mode!=="code";
 text("modeHint",{code:$("pairs").checked?"Use an empty editor. Each line break deletes text to the right of the cursor.":"Reset indentation on new lines. Turn off auto-pairing in your editor.",shift:"Use Shift+Enter for line breaks in chat apps.",enter:"Press Enter for each new line in plain text."}[S.mode]);
 text("delay",S.delay+" s");$("human").checked=S.human;
 $("less").disabled=busy()||S.delay===0;$("more").disabled=busy()||S.delay===60;
}
all("[data-mode]").forEach(b=>b.onclick=()=>{S.mode=b.dataset.mode;$("pairs").checked=false;persist();options();meta()});
$("pairs").onchange=options;
for(const id of ["more","less"])click(id,()=>{S.delay=Math.max(0,Math.min(60,S.delay+(id==="more"?1:-1)));persist();options()});
$("human").onchange=e=>{S.human=e.target.checked;persist()};
function speed(val,send=false,slide=false){
 S.cps=Math.min(200,Math.max(1,Math.round(val)));
 text("rate",S.cps+" CPS · "+S.cps*12+" WPM");
 if(!slide)$("speed").value=Math.log(S.cps)/Math.log(200)*100;
 all("[data-cps]").forEach(b=>b.setAttribute("aria-pressed",+b.dataset.cps===S.cps));
 meta();if(!send)return;
 persist();clearTimeout(timer);
 if(busy()){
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
 if(busy()){await command("pause");return}
 pending=true;meta();
 try{
  chars=Array.from(S.text);
  const res=await api("start",{text:S.text,cps:S.cps,newline:S.mode,delay:S.delay,humanize:S.human,clean_pairs:$("pairs").checked});
  ownJob=res.id;await poll()
 }finally{pending=false;meta()}
});
click("halt",()=>command("stop"));
function render(){
 const j=current,run=busy(),own=run&&j.id===ownJob;
 $("text").hidden=own;$("tape").hidden=!own;
 if(own){
  text("before",chars.slice(Math.max(0,j.typed-120),j.typed).join(""));
  text("after",chars.slice(j.typed,j.typed+400).join(""));
  $("tape").scrollTop=Math.max(0,$("after").offsetTop-$("tape").offsetTop-70);
 }
 $("text").readOnly=$("modes").disabled=$("human").disabled=$("paste").disabled=run;
 $("halt").hidden=$("bar").hidden=!run;$("bar").value=pct();
 if(run&&!timer&&j.cps!==S.cps)speed(j.cps);
 text("go",j.state==="countdown"?"Starting…":j.state==="typing"?"Pause":j.state==="paused"?"Resume":"Start typing");
 text("live",title()+(run?" · "+pct()+"%":""));
 text("info",run?names[j.mode]+" · "+j.typed+" / "+j.total+" · F8 stops":j.message||"Focus the destination on your PC before typing starts.");
 options();meta()
}
$("text").value=S.text;snippets();options();speed(S.cps);views();loop();