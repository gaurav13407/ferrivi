//! Nonblocking LSP transport for explicitly started local language servers.

use anyhow::{anyhow, Context, Result};
use lsp_types::{Diagnostic, Uri};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Stdio;
use std::sync::mpsc;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::mpsc as async_mpsc;

pub fn file_uri(path: &Path) -> Result<Uri> {
    let path = path.to_str().context("File path is not valid Unicode")?;
    #[cfg(windows)]
    let path = path.replace('\\', "/");
    #[cfg(windows)]
    let path = if let Some(rest) = path.strip_prefix("//?/UNC/") {
        format!("//{rest}")
    } else {
        path.strip_prefix("//?/").unwrap_or(&path).to_owned()
    };
    #[cfg(not(windows))]
    let path = path.to_owned();
    let mut encoded = String::new();
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/:-._~".contains(&byte) {
            encoded.push(byte as char);
        } else {
            use std::fmt::Write;
            write!(&mut encoded, "%{byte:02X}")?;
        }
    }
    #[cfg(windows)]
    let uri = if encoded.starts_with("//") {
        format!("file:{encoded}")
    } else {
        format!("file:///{encoded}")
    };
    #[cfg(not(windows))]
    let uri = format!("file://{encoded}");
    uri.parse().context("Invalid file URI")
}

enum Command {
    Change(String),
    Save,
    Complete {
        id: u64,
        position: lsp_types::Position,
    },
    Query {
        id: u64,
        kind: QueryKind,
        position: lsp_types::Position,
        new_name: Option<String>,
    },
    Stop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryKind {
    Definition,
    Hover,
    Rename,
}

#[derive(Debug)]
pub enum Event {
    Ready,
    Diagnostics {
        version: Option<i32>,
        diagnostics: Vec<Diagnostic>,
    },
    Completion {
        id: u64,
        items: Vec<lsp_types::CompletionItem>,
    },
    Query {
        id: u64,
        kind: QueryKind,
        result: Result<Value, String>,
    },
    Error(String),
    Stopped,
}

pub struct Client {
    commands: async_mpsc::UnboundedSender<Command>,
    events: mpsc::Receiver<Event>,
    revision: u64,
    save_generation: u64,
    version: i32,
    next_request: u64,
}

impl Client {
    pub fn start(
        program: &str,
        args: &[&str],
        path: &Path,
        text: String,
        revision: u64,
        save_generation: u64,
    ) -> Result<Self> {
        let absolute = if path.is_absolute() {
            path.to_owned()
        } else {
            std::env::current_dir()?.join(path)
        };
        let uri = file_uri(&absolute)?;
        let language = match path.extension().and_then(|s| s.to_str()) {
            Some("rs") => "rust",
            Some("py") => "python",
            Some("js") => "javascript",
            Some("ts") => "typescript",
            Some("c") => "c",
            Some("cpp" | "hpp") => "cpp",
            _ => "plaintext",
        }
        .to_owned();
        let (commands, receiver) = async_mpsc::unbounded_channel();
        let (sender, events) = mpsc::channel();
        let program = program.to_owned();
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        std::thread::spawn(move || {
            let result = (|| -> Result<()> {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()?;
                runtime.block_on(async {
                    let mut child = tokio::process::Command::new(program)
                        .args(args)
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .kill_on_drop(true)
                        .spawn()
                        .context("Starting language server")?;
                    let input = child.stdout.take().context("Missing server stdout")?;
                    let output = child.stdin.take().context("Missing server stdin")?;
                    let result =
                        session(input, output, receiver, &sender, uri, language, text).await;
                    if tokio::time::timeout(std::time::Duration::from_secs(2), child.wait())
                        .await
                        .is_err()
                    {
                        let _ = child.kill().await;
                    }
                    result
                })
            })();
            if let Err(error) = result {
                let _ = sender.send(Event::Error(format!("{error:#}")));
            }
            let _ = sender.send(Event::Stopped);
        });
        Ok(Self {
            commands,
            events,
            revision,
            save_generation,
            version: 1,
            next_request: 100,
        })
    }

    pub fn sync(
        &mut self,
        text: impl FnOnce() -> String,
        revision: u64,
        save_generation: u64,
    ) -> bool {
        let changed = self.revision != revision;
        if changed {
            let _ = self.commands.send(Command::Change(text()));
            self.revision = revision;
            self.version = self.version.saturating_add(1);
        }
        if self.save_generation != save_generation {
            let _ = self.commands.send(Command::Save);
            self.save_generation = save_generation;
        }
        changed
    }

    pub fn version(&self) -> i32 {
        self.version
    }

    pub fn complete(&mut self, position: lsp_types::Position) -> u64 {
        let id = self.next_request;
        self.next_request = self.next_request.saturating_add(1);
        let _ = self.commands.send(Command::Complete { id, position });
        id
    }

    pub fn query(
        &mut self,
        kind: QueryKind,
        position: lsp_types::Position,
        new_name: Option<String>,
    ) -> u64 {
        let id = self.next_request;
        self.next_request = self.next_request.saturating_add(1);
        let _ = self.commands.send(Command::Query {
            id,
            kind,
            position,
            new_name,
        });
        id
    }

    pub fn events(&self) -> impl Iterator<Item = Event> + '_ {
        self.events.try_iter()
    }

    pub fn stop(&self) {
        let _ = self.commands.send(Command::Stop);
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn write_message<W: AsyncWrite + Unpin>(writer: &mut W, value: Value) -> Result<()> {
    let body = serde_json::to_vec(&value)?;
    writer
        .write_all(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes())
        .await?;
    writer.write_all(&body).await?;
    writer.flush().await?;
    Ok(())
}

async fn read_message<R: AsyncRead + Unpin>(reader: &mut BufReader<R>) -> Result<Option<Value>> {
    let mut length = None;
    let mut total = 0;
    loop {
        let mut line = String::new();
        let n = (&mut *reader).take(8193).read_line(&mut line).await?;
        if n == 0 {
            if total == 0 {
                return Ok(None);
            }
            return Err(anyhow!("Truncated LSP header"));
        }
        total += n;
        if total > 8192 {
            return Err(anyhow!("LSP header too large"));
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("Content-Length") {
                length = Some(
                    value
                        .trim()
                        .parse::<usize>()
                        .context("Invalid Content-Length")?,
                );
            }
        }
    }
    let length = length.context("Missing Content-Length")?;
    if length > 16 * 1024 * 1024 {
        return Err(anyhow!("LSP message too large"));
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).await?;
    Ok(Some(serde_json::from_slice(&body)?))
}

async fn session<R, W>(
    input: R,
    mut output: W,
    mut commands: async_mpsc::UnboundedReceiver<Command>,
    events: &mpsc::Sender<Event>,
    uri: Uri,
    language: String,
    mut text: String,
) -> Result<()>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin,
{
    // A dedicated reader preserves partial frames while commands arrive.
    let (messages, mut incoming) = async_mpsc::unbounded_channel();
    let reader = tokio::spawn(async move {
        let mut reader = BufReader::new(input);
        loop {
            match read_message(&mut reader).await {
                Ok(Some(message)) => {
                    if messages.send(Ok(message)).is_err() {
                        break;
                    }
                }
                Ok(None) => break,
                Err(error) => {
                    let _ = messages.send(Err(error));
                    break;
                }
            }
        }
    });
    let result = async {
        let root = std::env::current_dir().ok().and_then(|p| file_uri(&p).ok());
        write_message(&mut output, json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "processId":std::process::id(),"rootUri":root,
            "capabilities":{"general":{"positionEncodings":["utf-16"]},"textDocument":{
                "publishDiagnostics":{"versionSupport":true},
                "completion":{"completionItem":{"snippetSupport":false,"insertReplaceSupport":false}}
            }}
        }})).await?;
        let mut ready = false;
        let mut version = 1i32;
        let mut saved = false;
        let mut shutting_down = false;
        let mut deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut open_close = false;
        let mut change_kind = 0;
        let mut save = false;
        let mut save_text = false;
        let mut completion_supported = false;
        let mut pending_completion = None;
        let mut pending_queries = std::collections::HashMap::new();
        loop {
            tokio::select! {
                command = commands.recv(), if !shutting_down => match command {
                    Some(Command::Change(new_text)) => {
                        let old_text = std::mem::replace(&mut text, new_text);
                        version = version.saturating_add(1);
                        if ready && change_kind != 0 {
                            let mut change = json!({"text":text});
                            if change_kind == 2 {
                                change["range"] = json!({"start":{"line":0,"character":0},"end":utf16_end(&old_text)});
                            }
                            write_message(&mut output, json!({"jsonrpc":"2.0","method":"textDocument/didChange","params":{
                                "textDocument":{"uri":uri,"version":version},"contentChanges":[change]
                            }})).await?;
                        } else if !ready { saved = false; }
                    }
                    Some(Command::Save) => {
                        if ready && save {
                            let mut params = json!({"textDocument":{"uri":uri}});
                            if save_text { params["text"] = json!(text); }
                            write_message(&mut output, json!({"jsonrpc":"2.0","method":"textDocument/didSave","params":params})).await?;
                        } else if !ready { saved = true; }
                    }
                    Some(Command::Complete { id, position }) => {
                        if let Some(previous) = pending_completion.take() {
                            write_message(&mut output, json!({"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":previous}})).await?;
                        }
                        if ready && completion_supported {
                            write_message(&mut output, json!({"jsonrpc":"2.0","id":id,"method":"textDocument/completion","params":{
                                "textDocument":{"uri":uri},"position":position
                            }})).await?;
                            pending_completion = Some(id);
                        } else {
                            let _ = events.send(Event::Completion { id, items: Vec::new() });
                        }
                    }
                    Some(Command::Query { id, kind, position, new_name }) => {
                        if !ready {
                            let _ = events.send(Event::Query { id, kind, result: Err("Language server is not ready".into()) });
                            continue;
                        }
                        let method = match kind {
                            QueryKind::Definition => "textDocument/definition",
                            QueryKind::Hover => "textDocument/hover",
                            QueryKind::Rename => "textDocument/rename",
                        };
                        let mut params = json!({"textDocument":{"uri":uri},"position":position});
                        if let Some(name) = new_name { params["newName"] = json!(name); }
                        write_message(&mut output, json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})).await?;
                        pending_queries.insert(id, kind);
                    }
                    Some(Command::Stop) | None => {
                        if !ready { break; }
                        if open_close {
                            write_message(&mut output, json!({"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":uri}}})).await?;
                        }
                        write_message(&mut output, json!({"jsonrpc":"2.0","id":2,"method":"shutdown","params":null})).await?;
                        shutting_down = true;
                        deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(10);
                    }
                },
                message = incoming.recv() => {
                    let Some(message) = message else { break };
                    let message = message?;
                    if message.get("id") == Some(&json!(1)) && message.get("method").is_none() {
                        if let Some(error) = message.get("error") { return Err(anyhow!("Initialize failed: {error}")); }
                        let encoding = message.pointer("/result/capabilities/positionEncoding").and_then(Value::as_str);
                        if encoding.is_some_and(|e| e != "utf-16") { return Err(anyhow!("Unsupported position encoding")); }
                        let sync = &message["result"]["capabilities"]["textDocumentSync"];
                        completion_supported = message["result"]["capabilities"]["completionProvider"].is_object();
                        if let Some(kind) = sync.as_u64() {
                            change_kind = kind;
                            open_close = kind != 0;
                        } else {
                            open_close = sync["openClose"].as_bool().unwrap_or(false);
                            change_kind = sync["change"].as_u64().unwrap_or(0);
                            save = sync["save"].as_bool().unwrap_or_else(|| sync["save"].is_object());
                            save_text = sync["save"]["includeText"].as_bool().unwrap_or(false);
                        }
                        write_message(&mut output, json!({"jsonrpc":"2.0","method":"initialized","params":{}})).await?;
                        if open_close {
                        write_message(&mut output, json!({"jsonrpc":"2.0","method":"textDocument/didOpen","params":{
                            "textDocument":{"uri":uri,"languageId":language,"version":version,"text":text}
                        }})).await?;
                        }
                        ready = true;
                        if saved && save {
                            let mut params = json!({"textDocument":{"uri":uri}});
                            if save_text { params["text"] = json!(text); }
                            write_message(&mut output, json!({"jsonrpc":"2.0","method":"textDocument/didSave","params":params})).await?;
                        }
                        let _ = events.send(Event::Ready);
                    } else if shutting_down && message.get("id") == Some(&json!(2)) && message.get("method").is_none() {
                        write_message(&mut output, json!({"jsonrpc":"2.0","method":"exit"})).await?;
                        break;
                    } else if message.get("method").is_none() && message.get("id").and_then(Value::as_u64).is_some_and(|id| pending_queries.contains_key(&id)) {
                        let id = message["id"].as_u64().unwrap();
                        let kind = pending_queries.remove(&id).unwrap();
                        let result = if let Some(error) = message.get("error") {
                            Err(error.to_string())
                        } else { Ok(message["result"].clone()) };
                        let _ = events.send(Event::Query { id, kind, result });
                    } else if message.get("method").is_none() && message.get("id").and_then(Value::as_u64).is_some_and(|id| id >= 100) {
                        let id = message["id"].as_u64().unwrap_or(0);
                        if pending_completion == Some(id) { pending_completion = None; }
                        let result = &message["result"];
                        let items = if result.is_array() { result.clone() } else { result["items"].clone() };
                        let items = serde_json::from_value(items).unwrap_or_default();
                        let _ = events.send(Event::Completion { id, items });
                    } else if message.get("method") == Some(&json!("textDocument/publishDiagnostics")) {
                        let params = &message["params"];
                        if params["uri"] == json!(uri) && params.get("version").and_then(Value::as_i64).is_none_or(|v| v >= i64::from(version)) {
                            if let Ok(diagnostics) = serde_json::from_value::<Vec<Diagnostic>>(params["diagnostics"].clone()) {
                                let version = params.get("version").and_then(Value::as_i64).and_then(|v| i32::try_from(v).ok());
                                let _ = events.send(Event::Diagnostics { version, diagnostics });
                            }
                        }
                    } else if message.get("method").is_some() && message.get("id").is_some() {
                        let result = match message["method"].as_str() {
                            Some("workspace/configuration") => Some(json!(vec![Value::Null; message["params"]["items"].as_array().map_or(0, Vec::len)])),
                            Some("window/workDoneProgress/create") => Some(Value::Null),
                            _ => None,
                        };
                        let response = if let Some(result) = result {
                            json!({"jsonrpc":"2.0","id":message["id"],"result":result})
                        } else {
                            json!({"jsonrpc":"2.0","id":message["id"],"error":{"code":-32601,"message":"Method not supported"}})
                        };
                        write_message(&mut output, response).await?;
                    }
                }
                _ = tokio::time::sleep_until(deadline), if !ready || shutting_down => {
                    return Err(anyhow!("Language server handshake timed out"));
                }
            }
        }
        Ok(())
    }.await;
    reader.abort();
    result
}

fn utf16_end(text: &str) -> Value {
    let line = text.bytes().filter(|&b| b == b'\n').count();
    let tail = text.rsplit('\n').next().unwrap_or("");
    json!({"line":line,"character":tail.encode_utf16().count()})
}

/// Split an explicit command without invoking a shell. Double quotes group spaces.
pub fn command_words(input: &str) -> Result<Vec<String>> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut started = false;
    for ch in input.chars() {
        match ch {
            '"' => {
                quoted = !quoted;
                started = true;
            }
            c if c.is_whitespace() && !quoted => {
                if started {
                    words.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            c => {
                word.push(c);
                started = true;
            }
        }
    }
    if quoted {
        return Err(anyhow!("Unclosed quote"));
    }
    if started {
        words.push(word);
    }
    Ok(words)
}

/// LSP columns count UTF-16 code units. Editor columns count Unicode scalars.
pub fn position_to_editor(
    rope: &ropey::Rope,
    position: lsp_types::Position,
) -> crate::core::Position {
    let row = (position.line as usize).min(rope.len_lines() - 1);
    let mut units = 0;
    let mut col = 0;
    for ch in rope
        .line(row)
        .chars()
        .take(crate::core::cursor::line_content_len(rope.line(row)))
    {
        if units + ch.len_utf16() > position.character as usize {
            break;
        }
        units += ch.len_utf16();
        col += 1;
    }
    crate::core::Position::new(row, col)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_arguments_and_utf16_positions() {
        assert_eq!(
            command_words(r#""C:\Program Files\server.exe" --stdio"#).unwrap(),
            vec![r"C:\Program Files\server.exe", "--stdio"]
        );
        assert!(command_words("\"unfinished").is_err());
        let rope = ropey::Rope::from_str("a🙂é\r\nnext");
        assert_eq!(
            position_to_editor(&rope, lsp_types::Position::new(0, 3)),
            crate::core::Position::new(0, 2)
        );
        assert_eq!(
            position_to_editor(&rope, lsp_types::Position::new(0, 2)),
            crate::core::Position::new(0, 1)
        );
        assert_eq!(
            position_to_editor(&rope, lsp_types::Position::new(99, 99)),
            crate::core::Position::new(1, 4)
        );
    }

    #[test]
    fn file_uris_and_utf16_end_handle_unicode() {
        let path = std::env::current_dir().unwrap().join("é #.rs");
        let uri = file_uri(&path).unwrap();
        assert!(uri.as_str().ends_with("/%C3%A9%20%23.rs"));
        assert_eq!(utf16_end("a\n🙂é"), json!({"line":1,"character":3}));
    }

    #[test]
    fn transport_handshake_changes_diagnostics_and_shutdown() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(5), async {
                let (client, server) = tokio::io::duplex(8192);
                let (input, output) = tokio::io::split(client);
                let (server_input, mut server_output) = tokio::io::split(server);
                let mut server_input = BufReader::new(server_input);
                let (commands, receiver) = async_mpsc::unbounded_channel();
                let (events, received) = mpsc::channel();
                let uri: Uri = "file:///fixture.rs".parse().unwrap();
                let task = tokio::spawn(async move {
                    session(input, output, receiver, &events, uri, "rust".into(), "old".into()).await
                });
                let init = read_message(&mut server_input).await.unwrap().unwrap();
                assert_eq!(init["method"], "initialize");
                write_message(&mut server_output, json!({"jsonrpc":"2.0","id":1,"result":{"capabilities":{"textDocumentSync":{"openClose":true,"change":2,"save":true},"completionProvider":{}}}})).await.unwrap();
                assert_eq!(read_message(&mut server_input).await.unwrap().unwrap()["method"], "initialized");
                assert_eq!(read_message(&mut server_input).await.unwrap().unwrap()["method"], "textDocument/didOpen");
                commands.send(Command::Change("new".into())).unwrap();
                let change = read_message(&mut server_input).await.unwrap().unwrap();
                assert_eq!(change["params"]["textDocument"]["version"], 2);
                assert_eq!(change["params"]["contentChanges"][0]["text"], "new");
                commands.send(Command::Complete { id: 100, position: lsp_types::Position::new(0, 3) }).unwrap();
                let request = read_message(&mut server_input).await.unwrap().unwrap();
                assert_eq!(request["method"], "textDocument/completion");
                assert_eq!(request["id"], 100);
                write_message(&mut server_output, json!({"jsonrpc":"2.0","id":100,"result":{"isIncomplete":false,"items":[{"label":"newer"}]}})).await.unwrap();
                loop {
                    if received.try_iter().any(|event| matches!(event, Event::Completion { id: 100, items } if items.len() == 1 && items[0].label == "newer")) { break; }
                    tokio::task::yield_now().await;
                }
                commands.send(Command::Query {
                    id: 101, kind: QueryKind::Hover,
                    position: lsp_types::Position::new(0, 0), new_name: None,
                }).unwrap();
                let query = read_message(&mut server_input).await.unwrap().unwrap();
                assert_eq!(query["method"], "textDocument/hover");
                write_message(&mut server_output, json!({"jsonrpc":"2.0","id":101,"result":{"contents":"documentation"}})).await.unwrap();
                loop {
                    if received.try_iter().any(|event| matches!(event, Event::Query { id: 101, kind: QueryKind::Hover, result: Ok(value) } if value["contents"] == "documentation")) { break; }
                    tokio::task::yield_now().await;
                }
                write_message(&mut server_output, json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{
                    "uri":"file:///fixture.rs","version":1,"diagnostics":[]}})).await.unwrap();
                write_message(&mut server_output, json!({"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{
                    "uri":"file:///fixture.rs","version":2,"diagnostics":[{"range":{"start":{"line":0,"character":0},"end":{"line":0,"character":1}},"message":"bad"}]}})).await.unwrap();
                // The shutdown exchange also ensures both notifications were read.
                commands.send(Command::Stop).unwrap();
                assert_eq!(read_message(&mut server_input).await.unwrap().unwrap()["method"], "textDocument/didClose");
                assert_eq!(read_message(&mut server_input).await.unwrap().unwrap()["method"], "shutdown");
                // Wait for the diagnostic before sending the shutdown response.
                loop {
                    if received.try_iter().any(|event| matches!(event, Event::Diagnostics { version: Some(2), .. })) { break; }
                    tokio::task::yield_now().await;
                }
                write_message(&mut server_output, json!({"jsonrpc":"2.0","id":2,"result":null})).await.unwrap();
                assert_eq!(read_message(&mut server_input).await.unwrap().unwrap()["method"], "exit");
                task.await.unwrap().unwrap();
            }).await.unwrap();
        });
    }

    #[test]
    fn rejects_invalid_frames() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut reader = BufReader::new(&b"Content-Length: 999999999\r\n\r\n"[..]);
            assert!(read_message(&mut reader).await.is_err());
            let mut reader = BufReader::new(&b"Content-Length: 5\r\n\r\n{}"[..]);
            assert!(read_message(&mut reader).await.is_err());
        });
    }
}
