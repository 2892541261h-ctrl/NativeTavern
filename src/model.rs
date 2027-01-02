use crate::*;
use std::time::Duration;

#[derive(Default)]
struct Stream {
    buf: Vec<u8>,
    data: Vec<String>,
    text: String,
    done: bool,
}
impl Stream {
    fn push(&mut self, chunk: &[u8], emit: &mut dyn FnMut(&str)) -> Result<()> {
        self.buf.extend_from_slice(chunk);
        while let Some(end) = self.buf.iter().position(|x| *x == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=end).collect();
            let line = std::str::from_utf8(&line)?.trim_end_matches(['\r', '\n']);
            if let Some(value) = line.strip_prefix("data:") {
                self.data.push(value.trim_start().to_owned());
            } else if line.is_empty() && !self.data.is_empty() {
                let raw = self.data.join("\n");
                self.data.clear();
                if raw.trim() == "[DONE]" {
                    self.done = true;
                    break;
                }
                let frame: V = serde_json::from_str(&raw)?;
                if frame.get("error").is_some() {
                    return Err("模型返回流错误".into());
                }
                if let Some(piece) = frame["choices"][0]["delta"]["content"].as_str() {
                    self.text.push_str(piece);
                    emit(piece)
                }
            }
        }
        Ok(())
    }
}
async fn mock(
    body: &V,
    simulation: bool,
    alternative: bool,
    emit: &mut dyn FnMut(&str),
) -> Result<String> {
    let input = arr(&body["messages"])
        .iter()
        .rev()
        .find(|v| v["role"] == "user")
        .map(|v| s(v, "content"))
        .unwrap_or("");
    if simulation {
        let context: V = serde_json::from_str(input)?;
        let last = arr(&context["recent"])
            .last()
            .map(|v| s(v, "content"))
            .unwrap_or("");
        let mut delta = json!({"facts":{},"memories":[]});
        if last.contains("钥匙交到你手里") {
            let key = json!({"text":"玩家持有铜钥匙","kind":"物品","known":["*"],"importance":9});
            delta["facts"]["铜钥匙"] = key.clone();
            delta["memories"] = json!([key]);
        } else {
            delta["memories"] = json!([{"text":last,"kind":"情节","known":["*"],"importance":3}]);
        }
        tokio::time::sleep(Duration::from_millis(160)).await;
        return Ok(delta.to_string());
    }
    let reply = if alternative {
        "她把铜钥匙锁进抽屉，摇了摇头。“等雾散了再说。”"
    } else if input.contains("钥匙") {
        "她把铜钥匙交到你手里。“下一班船到港之前，替我保管好它。”"
    } else {
        "窗外的雾笛响了两声。她合上航海日志，抬眼望向你。“你也听见了吗？”"
    };
    for ch in reply.chars() {
        tokio::time::sleep(Duration::from_millis(22)).await;
        emit(&ch.to_string());
    }
    Ok(reply.into())
}
pub async fn complete(
    config: &V,
    secret: &str,
    body: V,
    simulation: bool,
    emit: &mut dyn FnMut(&str),
) -> Result<String> {
    let url = s(config, "url");
    if url == "mock" {
        return mock(&body, simulation, config["alternative"] == true, emit).await;
    }
    if url.is_empty() {
        return Err("请选择模型连接".into());
    }
    let client = reqwest::Client::builder()
        .https_only(true)
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(180))
        .connect_timeout(Duration::from_secs(20))
        .build()?;
    post(&client, config, secret, body, simulation, emit).await
}

async fn post(
    client: &reqwest::Client,
    config: &V,
    secret: &str,
    mut body: V,
    simulation: bool,
    emit: &mut dyn FnMut(&str),
) -> Result<String> {
    let url = s(config, "url");
    let base = url.trim_end_matches('/');
    let endpoint = if base.ends_with("/chat/completions") {
        base.to_owned()
    } else {
        format!("{base}/chat/completions")
    };
    body["model"] = json!(nonempty(config, "model")?);
    let mut request = client.post(endpoint).json(&body);
    if !secret.is_empty() {
        request = request.bearer_auth(secret)
    }
    let mut response = request.send().await.map_err(|_| "连接失败或超时")?;
    if !response.status().is_success() {
        return Err(format!("模型请求失败 HTTP {}", response.status()).into());
    }
    let streaming = !simulation
        && !response
            .headers()
            .get("content-type")
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.split(';').next())
            .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"));
    let mut stream = Stream::default();
    let mut size = 0;
    while let Some(chunk) = response.chunk().await.map_err(|_| "连接中断")? {
        size += chunk.len();
        if size > 4 * 1024 * 1024 {
            return Err("响应过大".into());
        }
        if streaming {
            stream.push(&chunk, emit)?;
            if stream.done {
                break;
            }
        } else {
            stream.buf.extend_from_slice(&chunk)
        }
    }
    if streaming {
        if !stream.done {
            stream.push(b"\n\n", emit)?
        }
        if !stream.done {
            return Err("流式回复中断，未写入存档".into());
        }
        Ok(stream.text)
    } else {
        let reply = reply_content(&stream.buf)?;
        if !simulation {
            emit(&reply)
        }
        Ok(reply)
    }
}
fn reply_content(raw: &[u8]) -> Result<String> {
    let frame: V = serde_json::from_slice(raw)?;
    nonempty(&frame["choices"][0]["message"], "content")
}
#[test]
fn non_streaming_reply() {
    let body = json!({"choices":[{"message":{"role":"assistant","content":"雾港"}}]});
    assert_eq!(
        reply_content(&serde_json::to_vec(&body).unwrap()).unwrap(),
        "雾港"
    );
    assert!(reply_content(b"{}").is_err());
}
#[test]
fn split_utf8_and_multiple_frames() {
    let mut stream = Stream::default();
    let payload = json!({"choices":[{"delta":{"content":"钥<UpdateVariable>[\"private\"]</UpdateVariable>匙"}}]});
    let bytes = format!(": ping\r\n\r\ndata: {payload}\r\n\r\ndata: [DONE]\n\n");
    let mut visible = crate::state::VisibleReply::default();
    let mut displayed = String::new();
    for part in bytes.as_bytes().chunks(1) {
        stream
            .push(part, &mut |piece| {
                visible.push(piece, |text| displayed.push_str(text))
            })
            .unwrap()
    }
    visible.finish(|text| displayed.push_str(text));
    assert!(stream.done);
    assert_eq!(
        stream.text,
        "钥<UpdateVariable>[\"private\"]</UpdateVariable>匙"
    );
    assert_eq!(displayed, "钥匙");
}

#[cfg(test)]
mod transport {
    use super::*;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    // This server listens only on loopback. The production client always requires HTTPS.
    async fn exchange(
        model: &'static str,
        simulation: bool,
        content_type: &'static str,
        response: &'static str,
    ) -> Result<(String, String)> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let mock = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert!(reader.read_line(&mut headers).unwrap() > 0);
            }
            let headers = headers.to_ascii_lowercase();
            assert!(headers.starts_with("post /v1/chat/completions http/1.1"));
            assert!(headers.contains("authorization: bearer test-only"));
            let n = headers
                .lines()
                .find_map(|l| l.strip_prefix("content-length: "))
                .unwrap();
            let mut body = vec![0; n.parse().unwrap()];
            reader.read_exact(&mut body).unwrap();
            let actual: V = serde_json::from_slice(&body).unwrap();
            assert_eq!(actual["model"], model);
            assert_eq!(actual["stream"], !simulation);
            assert!(!actual.to_string().contains("test-only"));
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nConnection: close\r\n\r\n{response}"
            )
            .unwrap();
        });
        let client = reqwest::Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(10))
            .build()?;
        let suffix = if simulation { "/chat/completions" } else { "/" };
        let config = json!({"model":model,"url":format!("http://{addr}/v1{suffix}")});
        let mut visible = crate::state::VisibleReply::default();
        let mut displayed = String::new();
        let result = post(
            &client,
            &config,
            "test-only",
            json!({"stream":!simulation}),
            simulation,
            &mut |piece| visible.push(piece, |text| displayed.push_str(text)),
        )
        .await;
        mock.join().unwrap();
        let raw = result?;
        visible.finish(|text| displayed.push_str(text));
        Ok((raw, displayed))
    }

    #[tokio::test]
    async fn different_models_and_interrupted_stream() -> Result<()> {
        let sse =
            "data: {\"choices\":[{\"delta\":{\"content\":\"雾港\"}}]}\r\n\r\ndata: [DONE]\r\n\r\n";
        assert_eq!(
            exchange("story", false, "text/event-stream", sse).await?.0,
            "雾港"
        );
        let raw = r#"{"choices":[{"message":{"content":"{\"facts\":{},\"memories\":[]}"}}]}"#;
        let (reply, displayed) = exchange("simulation", true, "application/json", raw).await?;
        let delta: Delta = serde_json::from_str(&reply)?;
        delta.validate(&[])?;
        assert!(displayed.is_empty());
        assert!(exchange(
            "interrupted",
            false,
            "text/event-stream",
            "data: {\"choices\":[{\"delta\":{\"content\":\"部分\"}}]}\n\n"
        )
        .await
        .is_err());
        Ok(())
    }

    #[tokio::test]
    async fn sse_transport_delivers_only_visible_reply_text() -> Result<()> {
        let sse = r#"data: {"choices":[{"delta":{"content":"雾港<UpdateVar"}}]}

data: {"choices":[{"delta":{"content":"iable>[\"private\"]</Update"}}]}

data: {"choices":[{"delta":{"content":"Variable>灯塔"}}]}

data: [DONE]

"#;
        let (reply, displayed) = exchange("story", false, "text/event-stream", sse).await?;
        assert_eq!(
            reply,
            "雾港<UpdateVariable>[\"private\"]</UpdateVariable>灯塔"
        );
        assert_eq!(displayed, "雾港灯塔");
        Ok(())
    }

    #[tokio::test]
    async fn chat_accepts_json_response_with_case_insensitive_media_type() -> Result<()> {
        let raw = r#"{"choices":[{"message":{"content":"雾港"}}]}"#;
        let (reply, displayed) =
            exchange("story", false, "Application/JSON; charset=utf-8", raw).await?;
        assert_eq!(reply, "雾港");
        assert_eq!(displayed, reply);
        Ok(())
    }

    #[tokio::test]
    async fn production_client_rejects_plain_http_before_connecting() -> Result<()> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let server = std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + Duration::from_secs(1);
            while std::time::Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut socket, _)) => {
                        write!(
                            socket,
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n{{\"choices\":[{{\"message\":{{\"content\":\"unexpected\"}}}}]}}"
                        )
                        .unwrap();
                        return true;
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(error) => panic!("local listener failed: {error}"),
                }
            }
            false
        });
        let result = complete(
            &json!({"url":format!("http://{address}/v1"),"model":"story"}),
            "",
            json!({"messages":[],"stream":true}),
            false,
            &mut |_| {},
        )
        .await;
        assert!(result.is_err());
        assert!(
            !server.join().unwrap(),
            "production client connected over HTTP"
        );
        Ok(())
    }
}
