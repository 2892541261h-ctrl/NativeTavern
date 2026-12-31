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
        const rows = copy(state.messages);
        if (typeof range === "number") return [rows[range < 0 ? rows.length + range : range]].filter(Boolean);
        return rows;
    }
    const getVariables = () => copy(state.variables);
    function updateVariable(patch) {
        if (!Array.isArray(patch)) throw new TypeError("需要 JSON Patch");
        send({action: "patch", patch});
    }
    function insertOrAssignVariables(values) {
        const ops = Object.keys(values).map(key => ({
            op: "add", path: "/" + key.replace(/~/g, "~0").replace(/\//g, "~1"), value: values[key]
        }));
        updateVariable(ops);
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
    const api = {getChatMessages,getVariables,insertOrAssignVariables,updateVariable,setInput,eventOn,request};
    Object.assign(root, api, {TavernHelper: Object.freeze(api)});
})(window);
