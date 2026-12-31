const status = document.createElement("button");
eventOn("panel_ready", () => {
    status.textContent = "查看潮位";
    status.onclick = () => setInput("当前潮位为 " + (getVariables().tide || "未知") + "。");
    document.body.appendChild(status);
});
