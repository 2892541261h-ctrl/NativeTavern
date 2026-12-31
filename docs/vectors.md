# 接入向量检索

首版使用 FTS5 与字符匹配，不内置推理运行时。接口位于 [src/vector.rs](../src/vector.rs)。

1. 远程适配器实现 Embed::embed 和 RemoteEmbeddings::endpoint。由平台注入鉴权，显式征得用户同意后才上传允许的文本。网络工作应在后台执行，失败时回退到全文检索。
2. 手机适配器实现同一 Embed 和 LocalEmbeddings::model，封装平台推理服务。为模型版本、维度和分词规则分配独立索引。
3. 实现 Index::put、search、clear。按存档和来源编号隔离向量。模型变化、分支或历史修改时重建对应存档。先按知情范围及有效性过滤，再与混合排序结果合并。
4. 可用以下模拟代码验证调用契约。模拟器是 64 维字符散列，不能衡量语义相似度。运行 cargo test scoped 检查隔离。

```rust
use native_tavern::vector::{Embed, Index, Mock};
let mut index = Mock::default();
let v = index.embed("铜钥匙").unwrap();
index.put("港口", "消息1", v.clone()).unwrap();
assert_eq!(index.search("港口", &v, 3)[0].0, "消息1");
assert!(index.search("分支", &v, 3).is_empty());
index.clear("港口");
```
