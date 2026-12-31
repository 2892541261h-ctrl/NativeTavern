# 0.2 兼容范围与扩展权限

## 导入与再导出

资料先检查格式和已知兼容问题，确认后才入库。报告来自静态检查，不能证明脚本一定能运行。原件按字节归档。普通导出重新序列化当前资料，保留未删除的未知字段，空白、键顺序和压缩格式可能变化。导入文件和 JSON 备份各限 64 MiB。原件使用 Base64 写入备份，带头像和大量历史时，备份可能超过此限制。原始文件里自行填写的敏感信息也会原样导出。

| 输入 | 已支持 | 注意事项 |
| --- | --- | --- |
| V1、V2、V3 角色卡 | JSON、PNG 的 chara 与 ccv3，tEXt、zTXt、iTXt，内嵌书、扩展和候选开场白 | PNG 优先 ccv3。CHARX 读取 card.json，导出保留包内其他文件，暂不解析资源 URI |
| SillyTavern JSONL | 当前角色下新建存档，迁移文本、隐藏状态和候选 | 不自动推演旧消息。导出的是导入记录，后续聊天通过整库备份保存 |
| 世界书 | entries 数组或对象，主关键词任一命中，selective 副关键词逻辑 0 任一、1 非全部、2 均不、3 全部，常驻、扫描深度、大小写、整词、JS 正则 | 互斥组按优先级选取，不模拟权重抽签。概率按存档和轮次确定，预览可重复 |
| 世界书插入 | 0/1 角色前后，2/3 映射到后置指令前后，4 历史深度，5/6 示例前后，支持角色、递归开关、粘性、冷却、延迟及预算 | 默认递归上限 8 轮。计时按可见助手轮次。没有独立作者注释或任意扩展插槽 |
| 预设 | prompts、prompt_order 常用标记、temperature、top_p、max_tokens、频率和存在惩罚 | 可用 modules 调整顺序、role、depth、enabled、text。专有采样器和部分标记未适配 |
| 独立、卡内及预设正则 | QuickJS 的 RegExp、捕获组、替换、trimStrings、placement、markdownOnly、promptOnly、minDepth、maxDepth。支持原生 stage、find、replace | 输入 1、输出 2、命令 3、世界书 5。尚无独立推理文本通道。受执行时间和内存限制，显示失败则回退正文 |
| 宏与 EJS | char、user、变量路径、getvar、random、pick、roll、newline、space、noop 和自定义宏。EJS 支持输出、if/else、for of | 不执行任意模板 JS。世界书模板解析失败会跳过该条，预览列出原因。getglobalvar 只查当前上下文，不访问其他存档 |
| MVU | variables 初值，UpdateVariable 和可选 JSONPatch 标签中的 RFC 6902 数组 | 每条最多 128 项，变量上限 256 KiB。不执行旧式 _.set 脚本或外部 MVU 模块 |
| 快速回复和 STscript | qrList 或数组，手动点击。支持 /setvar、/getvar、/addvar、/incvar、/decvar、/echo、/pass、/input、/send、管道和 {{pipe}} | /send 仅写草稿。暂不支持后台触发器、闭包、复杂参数和插件命令 |

## 互动面板

可使用 extensions.native_tavern.html、tavern_helper 或 TavernHelper 内联脚本、独立 JS 文件、消息中的 HTML 代码块。以授权时的整个面板为单位运行，同一面板内的脚本共享权限。当前 WebView 不支持安全消息通道时禁用面板。脚本只在面板打开时运行。没有完整酒馆 DOM、外部模块、系统权限或原版通用扩展加载器。

面板在仅允许脚本的沙盒 iframe 中运行。父页转发字符串消息，WebView 禁用文件、内容 URI、直接网络和持久存储。宿主核对主框架来源、当前存档、版本及授权。运行授权按角色、存档、消息及面板内容区分，应用会话结束后失效。写变量和网站分别授权。不要向不可信面板授予权限。

- getChatMessages() 返回可见消息快照，可用数字或范围字符串选取。getCurrentMessageId 和 getLastMessageId 按可见消息编号。
- getVariables、insertOrAssignVariables、replaceVariables、updateVariablesWith、updateVariable 操作聊天变量。写入转换成补丁。Mvu.getMvuData 和 Mvu.replaceMvuData 仅提供聊天变量兼容接口。
- setInput 填写草稿。SillyTavern.getContext() 仅提供可见 chat、聊天变量快照和事件接口。不会提供密钥、其他存档、隐藏消息或幕后事实。
- eventOn、eventOnce、eventRemoveListener 订阅或取消面板事件。panel_ready 在加载时发出。message_received 与 generation_ended 依当前快照重放，重复打开可能再次触发。
- request(url) 通过原生代理向卡片 sites 所声明且用户逐站批准的 HTTPS 网站发起 GET。禁止重定向，响应最多 64 KiB。网址可能包含可见聊天和变量，设置中可撤销全部授权。

示例见[角色卡](../samples/card.json)、[世界书](../samples/book.json)、[预设](../samples/preset.json)及[面板脚本](../samples/tide.js)。变量更新示例为 `<UpdateVariable>[{"op":"replace","path":"/灯火","value":0}]</UpdateVariable>`。
