# 兼容范围与扩展约定

| 输入 | 已实现范围 | 限制 |
| --- | --- | --- |
| 角色 | JSON、PNG 的 chara 与 ccv3，tEXt、zTXt、iTXt，头像、开场白、标签、内嵌书 | 未知字段保留，专有插件不会自动执行 |
| 世界书 | entries 数组或对象，keys/key、secondary_keys/keysecondary、selective、constant、正则、概率、递归、priority、depth、sticky、cooldown、delay、group | 最多八轮递归，副关键词按任一匹配，互斥组按优先级选取 |
| 预设 | prompts、prompt_order 常用标记，temperature、top_p、max_tokens、频率和存在惩罚 | 可在工作台用原生 modules 数组调整顺序、role、depth、enabled、text；专用采样器未适配 |
| 正则 | regex 数组，stage 取 input、output、display、context，find 和 replace | Rust regex 语法，不支持回溯引用式匹配 |
| 模板 | {{char}}、{{user}}、变量路径、EJS 输出、if/else、for of | 受限解释器，禁止任意 JS 求值，最多嵌套 12 层，每循环最多 128 项 |
| MVU | variables 初值，UpdateVariable 和可选 JSONPatch 包裹的 RFC 6902 数组 | 根节点必须保持对象，最多 128 项，单份变量上限 256 KiB |
| 动态面板 | extensions.native_tavern.html 内联 HTML、CSS 和 JS | 仅授权后在聊天或工作台的面板中运行，依赖新版 Android System WebView，无完整酒馆 DOM |

角色卡、人设、世界书、原生预设、正则和记忆均提供表单。使用「高级 JSON」可以保留或修改额外字段。

参考 [原创角色](../samples/card.json)、[世界书](../samples/book.json) 和 [预设](../samples/preset.json)。JSON 字段名区分大小写。预设示例中的灯火条件读取当前脚本变量。MVU 示例为 `<UpdateVariable>[{"op":"replace","path":"/灯火","value":0}]</UpdateVariable>`。

## 面板接口

面板在仅允许脚本的沙盒 iframe 运行。父页面只转发字符串消息，WebView 不直接加载网络、文件或内容 URI。原生层核对主框架来源、当前存档和版本。面板不接收连接密钥、隐藏消息或后台事实。脚本阅读当前可见对话和变量前需要逐卡授权。授权只存在本次应用会话，编辑角色或恢复备份后需重新授权。

- getChatMessages() 获取可见消息快照，数字参数选择一条。
- getVariables() 获取变量副本。insertOrAssignVariables(object) 更新顶层键，updateVariable(array) 提交补丁。
- setInput(text) 只填写输入框，用户确认发送。
- eventOn(name, callback) 返回取消订阅函数。panel_ready 时可读取状态。生成后进入面板可收到当前快照对应的 message_received 或 generation_ended 事件，重复打开面板会再次发送。
- request(url) 返回 Promise。只有 sites 声明且用户逐站批准的 HTTPS 网站可经原生代理 GET，不跟随重定向，响应最多 64 KiB。卡片可通过 URL 传输可见资料，勿授权不可信网站。工作台和设置均可撤权。

这些接口也挂载在 TavernHelper 上。Android 模拟器已覆盖权限策略与密钥隔离。Firefox 测试覆盖示例面板的隔离通信。不同系统 WebView 和第三方脚本仍需逐卡验证。
