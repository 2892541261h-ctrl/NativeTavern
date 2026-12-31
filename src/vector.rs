//! 可替换的 Embeddings 与向量索引，首版不加载模型。
use std::collections::BTreeMap;
pub trait Embed {
    fn embed(&self, text: &str) -> Result<Vec<f32>, String>;
}
pub trait RemoteEmbeddings: Embed {
    fn endpoint(&self) -> &str;
}
pub trait LocalEmbeddings: Embed {
    fn model(&self) -> &str;
}
pub trait Index {
    fn put(&mut self, save: &str, id: &str, vector: Vec<f32>) -> Result<(), String>;
    fn search(&self, save: &str, query: &[f32], limit: usize) -> Vec<(String, f32)>;
    fn clear(&mut self, save: &str);
}
#[derive(Default)]
pub struct Mock(pub BTreeMap<(String, String), Vec<f32>>);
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
    fn embed(&self, text: &str) -> Result<Vec<f32>, String> {
        let mut v = vec![0f32; 64];
        for c in text.chars() {
            v[c as usize % 64] += 1.0
        }
        let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1.0);
        Ok(v.into_iter().map(|x| x / norm).collect())
    }
}
impl Index for Mock {
    fn put(&mut self, save: &str, id: &str, v: Vec<f32>) -> Result<(), String> {
        if v.len() != 64 || v.iter().any(|x| !x.is_finite()) {
            return Err("向量无效".into());
        }
        self.0.insert((save.into(), id.into()), v);
        Ok(())
    }
    fn search(&self, save: &str, q: &[f32], limit: usize) -> Vec<(String, f32)> {
        if q.len() != 64 {
            return vec![];
        }
        let mut hits: Vec<_> = self
            .0
            .iter()
            .filter(|((s, _), _)| s == save)
            .map(|((_, id), v)| (id.clone(), v.iter().zip(q).map(|(a, b)| a * b).sum::<f32>()))
            .collect();
        hits.sort_by(|a, b| b.1.total_cmp(&a.1));
        hits.truncate(limit);
        hits
    }
    fn clear(&mut self, save: &str) {
        self.0.retain(|(s, _), _| s != save)
    }
}
#[test]
fn scoped() {
    let mut m = Mock::default();
    let q = m.embed("钥匙").unwrap();
    m.put("a", "key", q.clone()).unwrap();
    assert_eq!(m.search("a", &q, 1)[0].0, "key");
    assert!(m.search("b", &q, 1).is_empty());
    m.clear("a");
    assert!(m.search("a", &q, 1).is_empty())
}
