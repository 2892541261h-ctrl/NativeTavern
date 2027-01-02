//! 可选语义检索的 Embeddings 与按存档隔离的向量索引。
use rusqlite::{params, Connection};
use std::collections::BTreeMap;
use std::future::Future;
use std::time::Duration;

pub trait Embed: Sync {
    fn embed<'a>(
        &'a self,
        text: &'a str,
    ) -> impl Future<Output = Result<Vec<f32>, String>> + Send + 'a;

    fn embed_many<'a>(
        &'a self,
        texts: &'a [String],
    ) -> impl Future<Output = Result<Vec<Vec<f32>>, String>> + Send + 'a {
        async move {
            let mut vectors = Vec::with_capacity(texts.len());
            for text in texts {
                vectors.push(self.embed(text).await?);
            }
            Ok(vectors)
        }
    }
}

pub trait RemoteEmbeddings: Embed {
    fn endpoint(&self) -> &str;
}

pub trait LocalEmbeddings: Embed {
    fn model(&self) -> &str;
}

pub trait Index {
    fn put(&mut self, save: &str, id: &str, content: &str, vector: Vec<f32>) -> Result<(), String>;
    fn search(&self, save: &str, query: &[f32], limit: usize) -> Vec<(String, f32)>;
    fn clear(&mut self, save: &str);
}

/// OpenAI-compatible HTTPS embeddings endpoint. Text is only uploaded when a
/// caller explicitly creates this provider and invokes `embed` or `embed_many`.
pub struct OpenAiEmbeddings {
    endpoint: String,
    model: String,
    secret: String,
}

impl OpenAiEmbeddings {
    pub fn new(
        endpoint: impl Into<String>,
        model: impl Into<String>,
        secret: impl Into<String>,
    ) -> Self {
        Self {
            endpoint: endpoint.into(),
            model: model.into(),
            secret: secret.into(),
        }
    }

    fn url(&self) -> String {
        let base = self.endpoint.trim_end_matches('/');
        if base.ends_with("/embeddings") {
            base.to_owned()
        } else {
            format!("{base}/embeddings")
        }
    }

    async fn request(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(vec![]);
        }
        if self.model.trim().is_empty()
            || texts.len() > 256
            || texts.iter().any(|text| text.chars().count() > 16_000)
            || texts.iter().map(String::len).sum::<usize>() > 1024 * 1024
        {
            return Err("向量输入超出限制".into());
        }
        let client = reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(45))
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| "无法初始化向量连接")?;
        let mut request = client
            .post(self.url())
            .json(&serde_json::json!({"model":self.model,"input":texts}));
        if !self.secret.is_empty() {
            request = request.bearer_auth(&self.secret);
        }
        let response = request.send().await.map_err(|_| "向量连接失败或超时")?;
        if !response.status().is_success() {
            return Err(format!("向量请求失败 HTTP {}", response.status()));
        }
        if response
            .content_length()
            .is_some_and(|length| length > 16 * 1024 * 1024)
        {
            return Err("向量响应过大".into());
        }
        let mut response = response;
        let mut bytes = vec![];
        while let Some(chunk) = response.chunk().await.map_err(|_| "向量响应中断")? {
            if bytes.len().saturating_add(chunk.len()) > 16 * 1024 * 1024 {
                return Err("向量响应过大".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        let frame: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|_| "向量响应格式无效")?;
        let data = frame["data"].as_array().ok_or("向量响应缺少 data")?;
        if data.len() != texts.len() {
            return Err("向量响应数量不匹配".into());
        }
        let mut ordered = vec![None; texts.len()];
        for (position, row) in data.iter().enumerate() {
            let index = usize::try_from(row["index"].as_u64().unwrap_or(position as u64))
                .map_err(|_| "向量响应顺序无效")?;
            if index >= ordered.len() || ordered[index].is_some() {
                return Err("向量响应顺序无效".into());
            }
            let values = row["embedding"]
                .as_array()
                .ok_or("向量响应缺少 embedding")?;
            if values.is_empty() || values.len() > 4096 {
                return Err("向量长度无效".into());
            }
            let vector: Result<Vec<f32>, String> = values
                .iter()
                .map(|value| {
                    let value = value.as_f64().ok_or("向量值无效")? as f32;
                    value
                        .is_finite()
                        .then_some(value)
                        .ok_or("向量值无效".into())
                })
                .collect();
            let vector = vector?;
            if ordered
                .iter()
                .flatten()
                .next()
                .is_some_and(|first: &Vec<f32>| first.len() != vector.len())
            {
                return Err("向量维度不一致".into());
            }
            ordered[index] = Some(vector);
        }
        ordered
            .into_iter()
            .map(|vector| vector.ok_or_else(|| "向量响应不完整".into()))
            .collect()
    }
}

impl RemoteEmbeddings for OpenAiEmbeddings {
    fn endpoint(&self) -> &str {
        &self.endpoint
    }
}

impl Embed for OpenAiEmbeddings {
    fn embed<'a>(
        &'a self,
        text: &'a str,
    ) -> impl Future<Output = Result<Vec<f32>, String>> + Send + 'a {
        async move {
            self.request(&[text.to_owned()])
                .await?
                .into_iter()
                .next()
                .ok_or_else(|| "向量响应不完整".into())
        }
    }

    fn embed_many<'a>(
        &'a self,
        texts: &'a [String],
    ) -> impl Future<Output = Result<Vec<Vec<f32>>, String>> + Send + 'a {
        async move { self.request(texts).await }
    }
}

#[derive(Default)]
pub struct Mock(pub BTreeMap<(String, String), (String, Vec<f32>)>);

impl RemoteEmbeddings for Mock {
    fn endpoint(&self) -> &str {
        "mock://embeddings"
    }
}

impl LocalEmbeddings for Mock {
    fn model(&self) -> &str {
        "mock-64"
    }
}

impl Embed for Mock {
    fn embed<'a>(
        &'a self,
        text: &'a str,
    ) -> impl Future<Output = Result<Vec<f32>, String>> + Send + 'a {
        async move {
            let mut vector = vec![0f32; 64];
            for character in text.chars() {
                vector[character as usize % 64] += 1.0;
            }
            let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
            if norm > 0.0 {
                vector.iter_mut().for_each(|value| *value /= norm);
            }
            Ok(vector)
        }
    }
}

impl Index for Mock {
    fn put(&mut self, save: &str, id: &str, content: &str, vector: Vec<f32>) -> Result<(), String> {
        self.0.insert(
            (save.into(), id.into()),
            (content.into(), normalized(vector)?),
        );
        Ok(())
    }

    fn search(&self, save: &str, query: &[f32], limit: usize) -> Vec<(String, f32)> {
        let Ok(query) = normalized(query.to_vec()) else {
            return vec![];
        };
        let mut hits = self
            .0
            .iter()
            .filter(|((scope, _), (_, vector))| scope == save && vector.len() == query.len())
            .map(|((_, id), (_, vector))| {
                (
                    id.clone(),
                    vector.iter().zip(&query).map(|(a, b)| a * b).sum::<f32>(),
                )
            })
            .collect::<Vec<_>>();
        hits.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        hits.truncate(limit);
        hits
    }

    fn clear(&mut self, save: &str) {
        self.0.retain(|(scope, _), _| scope != save);
    }
}

pub struct SqliteIndex<'a> {
    connection: &'a Connection,
    model: String,
}

/// Drop cached sources immediately when a story revision makes them hidden,
/// ineligible, removed, or textually different.
pub fn purge_stale(
    connection: &Connection,
    save: &str,
    current: &BTreeMap<String, String>,
) -> Result<(), String> {
    let mut statement = connection
        .prepare("SELECT source_id,model,content FROM embeddings WHERE save_id=?")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([save], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(|error| error.to_string())?;
    let existing = rows
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())?;
    drop(statement);
    for (id, model, old_content) in existing {
        if current.get(&id) != Some(&old_content) {
            connection
                .execute(
                    "DELETE FROM embeddings WHERE save_id=? AND source_id=? AND model=?",
                    params![save, id, model],
                )
                .map_err(|error| error.to_string())?;
        }
    }
    Ok(())
}

impl<'a> SqliteIndex<'a> {
    pub fn new(connection: &'a Connection, model: impl Into<String>) -> Self {
        Self {
            connection,
            model: model.into(),
        }
    }

    pub fn cached(&self, save: &str, id: &str, content: &str) -> Option<Vec<f32>> {
        let (old_content, dimensions, bytes): (String, usize, Vec<u8>) = self
            .connection
            .query_row(
                "SELECT content,dimensions,vector FROM embeddings WHERE save_id=? AND source_id=? AND model=?",
                params![save, id, self.model],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .ok()?;
        if old_content != content || dimensions == 0 || bytes.len() != dimensions * 4 {
            return None;
        }
        let vector = bytes
            .chunks_exact(4)
            .map(|part| Some(f32::from_le_bytes(part.try_into().ok()?)))
            .collect::<Option<Vec<_>>>()?;
        vector
            .iter()
            .all(|value| value.is_finite())
            .then_some(vector)
    }

    pub fn prune(&self, save: &str, current: &BTreeMap<String, String>) -> Result<(), String> {
        let mut statement = self
            .connection
            .prepare("SELECT source_id,content FROM embeddings WHERE save_id=? AND model=?")
            .map_err(|error| error.to_string())?;
        let rows = statement
            .query_map(params![save, self.model], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(|error| error.to_string())?;
        let existing = rows
            .collect::<rusqlite::Result<Vec<_>>>()
            .map_err(|error| error.to_string())?;
        drop(statement);
        for (id, old_content) in existing {
            if current.get(&id) != Some(&old_content) {
                self.connection
                    .execute(
                        "DELETE FROM embeddings WHERE save_id=? AND source_id=? AND model=?",
                        params![save, id, self.model],
                    )
                    .map_err(|error| error.to_string())?;
            }
        }
        Ok(())
    }
}

fn normalized(mut vector: Vec<f32>) -> Result<Vec<f32>, String> {
    if vector.is_empty() || vector.len() > 4096 || vector.iter().any(|value| !value.is_finite()) {
        return Err("向量无效".into());
    }
    let norm = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    if !norm.is_finite() || norm <= f32::EPSILON {
        return Err("向量无效".into());
    }
    vector.iter_mut().for_each(|value| *value /= norm);
    Ok(vector)
}

impl Index for SqliteIndex<'_> {
    fn put(&mut self, save: &str, id: &str, content: &str, vector: Vec<f32>) -> Result<(), String> {
        let vector = normalized(vector)?;
        let bytes = vector
            .iter()
            .flat_map(|value| value.to_le_bytes())
            .collect::<Vec<_>>();
        self.connection
            .execute(
                "INSERT INTO embeddings(save_id,source_id,model,content,dimensions,vector) VALUES(?,?,?,?,?,?)
                 ON CONFLICT(save_id,source_id,model) DO UPDATE SET content=excluded.content,dimensions=excluded.dimensions,vector=excluded.vector",
                params![save,id,self.model,content,vector.len(),bytes],
            )
            .map_err(|error| error.to_string())?;
        Ok(())
    }

    fn search(&self, save: &str, query: &[f32], limit: usize) -> Vec<(String, f32)> {
        let Ok(query) = normalized(query.to_vec()) else {
            return vec![];
        };
        let mut statement = match self.connection.prepare(
            "SELECT source_id,dimensions,vector FROM embeddings WHERE save_id=? AND model=? AND dimensions=?",
        ) {
            Ok(statement) => statement,
            Err(_) => return vec![],
        };
        let rows = match statement.query_map(params![save, self.model, query.len()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(2)?))
        }) {
            Ok(rows) => rows,
            Err(_) => return vec![],
        };
        let mut hits = vec![];
        for row in rows.flatten() {
            let (id, bytes) = row;
            if bytes.len() != query.len() * 4 {
                continue;
            }
            let score = bytes
                .chunks_exact(4)
                .zip(&query)
                .map(|(part, query)| f32::from_le_bytes(part.try_into().unwrap()) * query)
                .sum::<f32>();
            if score.is_finite() {
                hits.push((id, score));
            }
        }
        hits.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        hits.truncate(limit);
        hits
    }

    fn clear(&mut self, save: &str) {
        let _ = self
            .connection
            .execute("DELETE FROM embeddings WHERE save_id=?", [save]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_index_is_scoped_to_each_save() {
        let mut index = Mock::default();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let query = runtime.block_on(index.embed("铜钥匙")).unwrap();
        index
            .put("harbor", "message-1", "铜钥匙", query.clone())
            .unwrap();
        assert_eq!(index.search("harbor", &query, 3)[0].0, "message-1");
        assert!(index.search("branch", &query, 3).is_empty());
        index.clear("harbor");
        assert!(index.search("harbor", &query, 3).is_empty());
    }

    #[test]
    fn sqlite_cache_checks_text_and_scope() {
        let connection = crate::migrate::open(":memory:").unwrap();
        connection
            .execute_batch("PRAGMA foreign_keys=OFF;")
            .unwrap();
        let mut index = SqliteIndex::new(&connection, "model-v1");
        index
            .put("harbor", "message-1", "铜钥匙", vec![1.0, 0.0])
            .unwrap();
        assert!(index.cached("harbor", "message-1", "铜钥匙").is_some());
        assert!(index.cached("harbor", "message-1", "changed").is_none());
        assert!(index.search("branch", &[1.0, 0.0], 3).is_empty());
        index.prune("harbor", &BTreeMap::new()).unwrap();
        assert!(index.cached("harbor", "message-1", "铜钥匙").is_none());
    }
}
