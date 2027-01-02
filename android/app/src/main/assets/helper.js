(function (root) {
    "use strict";
    const state = root.__state;
    delete root.__state;
    const copy = value => JSON.parse(JSON.stringify(value));
    const send = msg => root.parent.postMessage(JSON.stringify(msg), "*");
    const handlers = new Map(), pending = new Map();
    let counter = 0;
    function eventOn(name, fn) {
        if (!handlers.has(name)) handlers.set(name, new Set());
        handlers.get(name).add(fn);
        return () => handlers.get(name).delete(fn);
    }
    function emit(name, data) {
        for (const fn of handlers.get(name) || []) fn(data);
    }
    function getChatMessages(range) {
        const rows = copy(state.messages).map((r,i) => Object.assign(r,{message_id:i,is_user:r.role==="user"}));
        if (typeof range === "string") {
            const m = /^(-?\d+)(?:-(-?\d+))?$/.exec(range);
            if (!m) throw new RangeError("无效消息范围");
            const index = v => Number(v)<0 ? rows.length+Number(v) : Number(v);
            const start = Math.max(0,index(m[1])), end = index(m[2] || m[1]);
            return rows.slice(start,Math.max(0,end+1));
        }
        if (typeof range === "number") return [rows[range < 0 ? rows.length + range : range]].filter(Boolean);
        return rows;
    }
    function getVariables(options) {
        if (options && options.type && options.type !== "chat") throw new Error("仅支持当前聊天变量");
        return copy(state.variables);
    }
    const getLastMessageId = () => state.messages.length-1;
    const getCurrentMessageId = () => state.current == null ? getLastMessageId() : state.current;
    function eventOnce(name,fn) {
        const off=eventOn(name,data=>{off();fn(data);});
        return off;
    }
    function eventRemoveListener(name,fn) {
        if (handlers.has(name)) handlers.get(name).delete(fn);
    }
    // Only emit changed leaves. Replacing an entire entity would discard
    // fields that the host has omitted from this panel's view.
    function changes(before, values, prefix, ops) {
        const path = k => prefix + "/" + k.replace(/~/g,"~0").replace(/\//g,"~1");
        const own = (obj,k) => Object.prototype.hasOwnProperty.call(obj,k);
        const map = v => v !== null && typeof v === "object" && !Array.isArray(v);
        for (const k of Object.keys(before)) {
            if (!own(values,k)) ops.push({op:"remove",path:path(k)});
        }
        for (const k of Object.keys(values)) {
            const a = own(before,k) ? before[k] : undefined, b = values[k];
            if (map(a) && map(b)) changes(a,b,path(k),ops);
            else if (JSON.stringify(a) !== JSON.stringify(b)) ops.push({op:"add",path:path(k),value:b});
        }
    }
    function replaceVariables(values,options) {
        const before=getVariables(options);
        if (!values || typeof values !== "object" || Array.isArray(values)) throw new TypeError("需要变量对象");
        const ops=[];
        changes(before,values,"",ops);
        if (ops.length) updateVariable(ops);
    }
    function updateVariablesWith(fn,options) {
        const vars=getVariables(options);
        const result=fn(vars);
        if (result && typeof result.then==="function") return result.then(x=>replaceVariables(x||vars,options));
        replaceVariables(result||vars,options);
    }
    function updateVariable(patch) {
        if (!Array.isArray(patch)) throw new TypeError("需要 JSON Patch");
        send({action: "patch", patch});
    }
    function insertOrAssignVariables(values,options) {
        const before=getVariables(options);
        replaceVariables({...before,...values},options);
    }
    const setInput = text => send({action: "draft", text: String(text)});
    function request(url) {
        return new Promise((resolve, reject) => {
            const id = ++counter;
            pending.set(id, {resolve, reject});
            send({action: "get", url, request: id});
        });
    }
    root.addEventListener("message", event => {
        if (event.source !== root.parent || typeof event.data !== "string") return;
        const msg = JSON.parse(event.data);
        if (msg.event) return emit(msg.event, msg.data);
        const task = pending.get(msg.request);
        if (!task) return;
        pending.delete(msg.request);
        if (msg.error) task.reject(new Error(msg.error));
        else task.resolve(msg.text);
    });
    root.addEventListener("DOMContentLoaded", () => {
        emit("panel_ready", getChatMessages());
        if (state.event) emit(state.event, getChatMessages(-1)[0]);
    });
    const tavern_events=Object.freeze({MESSAGE_RECEIVED:"message_received",GENERATION_ENDED:"generation_ended"});
    const api = {getChatMessages,getCurrentMessageId,getLastMessageId,getVariables,replaceVariables,updateVariablesWith,
        insertOrAssignVariables,updateVariable,setInput,eventOn,eventOnce,eventRemoveListener,request,tavern_events};
    root.SillyTavern=Object.freeze({getContext:()=>({
        chat:getChatMessages().map(r=>Object.assign(r,{mes:r.message})),
        chatMetadata:{variables:getVariables()},eventTypes:tavern_events,
        eventSource:{on:eventOn,once:eventOnce,removeListener:eventRemoveListener}
    })});
    root.Mvu=Object.freeze({getMvuData:getVariables,replaceMvuData:replaceVariables});
    Object.assign(root, api, {TavernHelper: Object.freeze(api)});
})(window);
