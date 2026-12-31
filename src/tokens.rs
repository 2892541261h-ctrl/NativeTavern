use crate::*;
#[derive(Clone, Copy)]
pub struct Counter(pub &'static str);
impl Counter {
    pub fn for_preset(p: &V) -> Self {
        Self(match s(p, "tokenizer") {
            "o200k_base" => "o200k_base",
            "chars" => "chars",
            _ => "cl100k_base",
        })
    }
    fn encoder(self) -> Option<&'static tiktoken_rs::CoreBPE> {
        match self.0 {
            "chars" => None,
            "o200k_base" => Some(tiktoken_rs::o200k_base_singleton()),
            _ => Some(tiktoken_rs::cl100k_base_singleton()),
        }
    }
    pub fn count(self, text: &str) -> usize {
        self.encoder()
            .map_or_else(|| text.chars().count(), |e| e.encode_ordinary(text).len())
    }
    pub fn clip(self, text: &str, limit: usize) -> String {
        if limit == 0 {
            return String::new();
        }
        if let Some(enc) = self.encoder() {
            let mut ids = enc.encode_ordinary(text);
            ids.truncate(limit);
            while !ids.is_empty() {
                if let Ok(out) = enc.decode(ids.clone()) {
                    if self.count(&out) <= limit {
                        return out;
                    }
                }
                ids.pop();
            }
            String::new()
        } else {
            text.chars().take(limit).collect()
        }
    }
}
