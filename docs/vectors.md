# 语义检索与向量索引

FTS5 与字符匹配始终可用。设置中的语义检索默认关闭，必须选择独立的 OpenAI-compatible HTTPS Embeddings 连接并显式开启。请求仅使用最近四条可见消息与角色当前可见的记忆，不包含幕后事实。仅首次索引或内容改变的记忆会上传。连接、模型或网络失败时本轮仍使用本地排序。

`src/vector.rs` 提供异步 `Embed` 与 `RemoteEmbeddings`、HTTPS 适配器 `OpenAiEmbeddings`、开发用 `Mock` 和 `Index`。`SqliteIndex` 把归一化向量按存档、来源、端点指纹及模型隔离，逐字校验源文本。剧情提交时立即删除已不可见或改写的来源，更新和新增向量按需缓存。关闭语义检索或更换连接模型会清空缓存。SQLite v5 新增的向量缓存不写入备份，存档删除时级联清理。

应用暂未提供设备端推理适配器。Android 9+ 没有统一可用的系统 Embeddings API，未在此处伪装本地模型。`Mock` 是 64 维字符散列，只用于验证索引隔离，不能衡量语义相似度。

以下片段可验证索引契约。

```rust
use native_tavern::vector::{Embed, Index, Mock};

#[tokio::main]
async fn main() {
    let mut index = Mock::default();
    let v = index.embed("铜钥匙").await.unwrap();
    index.put("港口", "消息1", "铜钥匙", v.clone()).unwrap();
    assert_eq!(index.search("港口", &v, 3)[0].0, "消息1");
    assert!(index.search("分支", &v, 3).is_empty());
    index.clear("港口");
}
```
