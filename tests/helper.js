const listeners = {}, sent = [];
const parent = {postMessage(data) {sent.push(JSON.parse(data));}};
const window = {__state:{event:"generation_ended",messages:[{role:"assistant",message:"雾港"}],variables:{lamp:true}},
    parent, addEventListener(type,fn){listeners[type]=fn;}};
function check(condition, msg){if(!condition) throw new Error(msg);}
const js = imports.gi.GLib.file_get_contents("android/app/src/main/assets/helper.js")[1];
new Function("window",new TextDecoder().decode(js))(window);
const api = window.TavernHelper;
check(!("getSecret" in api) && !("openSave" in api),"scope");
const snapshot=api.getVariables();
snapshot.lamp=false;
check(api.getVariables().lamp,"variable snapshot");
const messages=api.getChatMessages();
messages[0].message="edited";
check(api.getChatMessages(-1)[0].message==="雾港","history snapshot");
api.insertOrAssignVariables({"a~/b":4});
check(sent[0].patch[0].path==="/a~0~1b","JSON pointer");
api.setInput("钥匙");
check(sent[1].action==="draft" && sent[1].text==="钥匙","draft");
let n=0,ended=0;
api.eventOn("generation_ended",msg=>{if(msg.message==="雾港")ended++;});
const off=api.eventOn("panel_ready",()=>n++);
listeners.DOMContentLoaded(); off(); listeners.DOMContentLoaded();
check(n===1 && ended===2,"event subscription");
const result=api.request("https://example.org/");
check(sent[2].action==="get","network must go through broker");
listeners.message({source:parent,data:JSON.stringify({request:sent[2].request,text:"ok"})});
result.then(x=>check(x==="ok","reply"));
const sample=JSON.parse(new TextDecoder().decode(imports.gi.GLib.file_get_contents("samples/card.json")[1]));
const ext=sample.data.extensions.native_tavern;
const demo={__state:{messages:[],variables:ext.variables},parent,addEventListener(){}};
new Function("window",new TextDecoder().decode(js))(demo);
const lamp={};
function execute(code) {
    new Function("document",...Object.keys(demo.TavernHelper),code)(
        {querySelector(sel){check(sel==="#lamp","unknown sample selector");return lamp;}},
        ...Object.values(demo.TavernHelper));
}
execute(ext.html.match(/<script>(.*)<\/script>/)[1]);
check(lamp.textContent==="灯亮着","sample initial state");
for(const [,code] of ext.html.matchAll(/onclick="([^"]+)"/g)) execute(code);
check(sent[3].patch[0].path==="/灯火" && sent[3].patch[0].value===0,"sample variable");
check(sent[4].text.includes("钥匙"),"sample draft");
print("helper: scoped reads, JSON Patch, input, events, request broker and sample buttons passed");
check(window.SillyTavern.getContext().chat[0].mes==="雾港","context message");
check(window.Mvu.getMvuData({type:"chat"}).lamp,"MVU chat snapshot");
let denied=false;
try { api.getVariables({type:"global"}); } catch(e) {denied=true;}
check(denied,"unknown scope");
api.updateVariablesWith(vars=>{vars.lamp=false;});
check(sent[5].patch[0].value===false && api.getVariables().lamp,"scoped update");
check(api.getChatMessages("0-0")[0].message_id===0 && api.getLastMessageId()===0,"message ranges");
let calls=0;
api.eventOnce("panel_ready",()=>calls++);
listeners.DOMContentLoaded(); listeners.DOMContentLoaded();
check(calls===1,"one-shot events");

const typed={__state:{messages:[],variables:{entities:{"a/b":{components:{state:{place:"岸",items:["灯"]}}}}}},
    parent,addEventListener(){}};
new Function("window",new TextDecoder().decode(js))(typed);
typed.updateVariablesWith(vars=>{vars.entities["a/b"].components.state.place="船";});
const changed=sent[sent.length-1].patch;
check(changed.length===1 && changed[0].path==="/entities/a~1b/components/state/place" &&
      changed[0].value==="船","preserve filtered siblings");
print("helper: nested updates preserve filtered fields");
