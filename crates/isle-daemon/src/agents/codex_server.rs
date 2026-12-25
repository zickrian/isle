// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Answers a question that is already on Codex's terminal, through the server Codex keeps on this computer for its
//! terminals: it tells whoever joins a session what waits there, and the first answer counts. Joined for one answer
//! and left at once. JSON in WebSocket messages, over a Unix socket.

use std::time::Duration;

use anyhow::{Context, bail, ensure};
use isle_core::agents::ask::{Ask, Reply};
use isle_core::agents::message::is_thread;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::UnixStream;

/// Where the server listens, in Codex's home.
const SOCKET: &str = "app-server-control/app-server-control.sock";
/// To find who listens there, and to give one answer, all of it.
const FOUND_WITHIN: Duration = Duration::from_secs(1);
const ANSWERED_WITHIN: Duration = Duration::from_secs(5);
const MAX_HEAD: usize = 8 * 1024;
const MAX_MESSAGE: usize = 4 * 1024 * 1024;

/// The session is not open there any more: nothing it asked can be answered.
#[derive(Debug)]
pub struct Closed;

impl std::fmt::Display for Closed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the session is closed")
    }
}

impl std::error::Error for Closed {}

/// The server's process, if it is one of `pids`, those a hook of Codex ran under: then its sessions can be joined.
pub async fn serving(pids: &[u32]) -> Option<u32> {
    let joined = tokio::time::timeout(FOUND_WITHIN, join()).await.ok()?;
    let (_, server) = joined.ok()?;
    pids.contains(&server).then_some(server)
}

/// A connection to the server, and its process. Another user's is no server of ours.
async fn join() -> anyhow::Result<(UnixStream, u32)> {
    let stream = UnixStream::connect(crate::assistant::codex_home().join(SOCKET)).await?;
    let peer = stream.peer_cred()?;
    // SAFETY: it only reads this process's own user id.
    ensure!(peer.uid() == unsafe { libc::getuid() }, "not the user's");
    let pid = peer.pid().and_then(|pid| u32::try_from(pid).ok());
    Ok((stream, pid.context("no process")?))
}

/// Gives `reply` to what session `thread` of `server` asks, if that is still `ask`.
pub async fn answer(server: u32, thread: &str, ask: &Ask, reply: &Reply) -> anyhow::Result<()> {
    ensure!(is_thread(thread), "not a session of Codex");
    let given = async {
        let (stream, pid) = join().await?;
        ensure!(pid == server, Closed);
        give(stream, thread, ask, reply).await
    };
    let given = tokio::time::timeout(ANSWERED_WITHIN, given).await;
    given.context("it no longer asks that, or took too long")?
}

async fn give(
    stream: impl AsyncRead + AsyncWrite + Unpin,
    thread: &str,
    ask: &Ask,
    reply: &Reply,
) -> anyhow::Result<()> {
    let mut server = Socket::open(stream).await?;
    let client = json!({"name": "isle", "title": "Isle", "version": env!("CARGO_PKG_VERSION")});
    let can = json!({"experimentalApi": true});
    let params = json!({"clientInfo": client, "capabilities": can});
    server.call(1, "initialize", params).await?;
    server.send(&json!({"method": "initialized"})).await?;
    // Joining one that is not open would open it.
    let open = server.call(2, "thread/loaded/list", json!({})).await?;
    let open = open["data"].as_array().context("no sessions")?;
    ensure!(open.iter().any(|id| id == thread), Closed);
    let params = json!({"threadId": thread, "excludeTurns": true});
    server
        .send(&json!({"id": 3, "method": "thread/resume", "params": params}))
        .await?;
    let asked = loop {
        let message = server.next().await?;
        if message["method"] == "item/tool/requestUserInput"
            && message["params"]["threadId"] == thread
            && let Some(result) = ask.codex_answers(&message["params"], reply)
        {
            server
                .send(&json!({"id": message["id"], "result": result}))
                .await?;
            break message["id"].clone();
        }
        if message["id"] == 3 && message["method"].is_null() && !message["error"].is_null() {
            bail!("Codex refused to join: {}", message["error"]["message"]);
        }
    };
    // Taken, by this answer or the terminal's a moment before.
    loop {
        let message = server.next().await?;
        if message["method"] == "serverRequest/resolved" && message["params"]["requestId"] == asked
        {
            return Ok(());
        }
    }
}

/// The client's end of a WebSocket, as much of it as JSON needs.
struct Socket<S> {
    stream: S,
}

impl<S: AsyncRead + AsyncWrite + Unpin> Socket<S> {
    async fn open(mut stream: S) -> anyhow::Result<Self> {
        // The key only shows a proxy between that both ends mean it: there is none on this socket.
        let hello = "GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
            Sec-WebSocket-Key: aXNsZSBhc2tzIGNvZGV4IQ==\r\nSec-WebSocket-Version: 13\r\n\r\n";
        stream.write_all(hello.as_bytes()).await?;
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            ensure!(head.len() < MAX_HEAD, "too long a head");
            head.push(stream.read_u8().await?);
        }
        let mut headers = [httparse::EMPTY_HEADER; 32];
        let mut response = httparse::Response::new(&mut headers);
        response.parse(&head)?;
        ensure!(response.code == Some(101), "no WebSocket there");
        Ok(Self { stream })
    }

    async fn send(&mut self, message: &Value) -> anyhow::Result<()> {
        let text = message.to_string();
        let mut frame = vec![0x81];
        match text.len() {
            // The first bit: masked, as a client's must be. With zeros: a mask hides nothing here.
            short @ ..126 => frame.push(0x80 | short as u8),
            long => match u16::try_from(long) {
                Ok(long) => {
                    frame.push(0x80 | 126);
                    frame.extend(long.to_be_bytes());
                }
                Err(_) => {
                    frame.push(0x80 | 127);
                    frame.extend((long as u64).to_be_bytes());
                }
            },
        }
        frame.extend([0; 4]);
        frame.extend(text.as_bytes());
        self.stream.write_all(&frame).await?;
        Ok(self.stream.flush().await?)
    }

    /// The next message, whole.
    async fn next(&mut self) -> anyhow::Result<Value> {
        let mut whole = Vec::new();
        loop {
            let first = self.stream.read_u8().await?;
            let length = self.stream.read_u8().await?;
            ensure!(length & 0x80 == 0, "a server masks nothing");
            let length = match length {
                126 => u64::from(self.stream.read_u16().await?),
                127 => self.stream.read_u64().await?,
                short => u64::from(short),
            };
            let length = usize::try_from(length)?;
            ensure!(
                length <= MAX_MESSAGE.saturating_sub(whole.len()),
                "too long a message"
            );
            let mut part = vec![0; length];
            self.stream.read_exact(&mut part).await?;
            match first & 0x0f {
                0 | 1 => whole.extend(part),
                8 => bail!("Codex closed it"),
                // Whether anyone is there: over before it matters.
                9 | 10 => continue,
                _ => bail!("no text"),
            }
            if first & 0x80 != 0 {
                return Ok(serde_json::from_slice(&whole)?);
            }
        }
    }

    /// What `method` returns, letting what else comes go by.
    async fn call(&mut self, id: u64, method: &str, params: Value) -> anyhow::Result<Value> {
        self.send(&json!({"id": id, "method": method, "params": params}))
            .await?;
        loop {
            let mut message = self.next().await?;
            if message["id"] == id && message["method"].is_null() {
                ensure!(message["error"].is_null(), "Codex refused {method}");
                return Ok(message["result"].take());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use isle_core::agents::ask::Answer;
    use tokio::io::DuplexStream;

    const THREAD: &str = "01a2ae3b-7e0a-7992-99af-ff94ec10455b";

    fn questions(text: &str) -> Value {
        json!({"threadId": THREAD, "questions": [{"id": "when", "header": "When", "question": text, "isOther": true,
            "isSecret": false, "options": [{"label": "Day", "description": ""}, {"label": "Night", "description": ""}]}]})
    }

    fn ask() -> Ask {
        Ask::of("request_user_input", &questions("Day or night?")).unwrap()
    }

    fn night() -> Reply {
        let night = Answer {
            picked: vec![1],
            own: None,
        };
        Reply::Answers {
            answers: vec![night],
        }
    }

    async fn heard(end: &mut DuplexStream) -> Value {
        assert_eq!(end.read_u8().await.unwrap(), 0x81);
        let length = match end.read_u8().await.unwrap() & 0x7f {
            126 => usize::from(end.read_u16().await.unwrap()),
            short => usize::from(short),
        };
        let mut text = vec![0; 4 + length];
        end.read_exact(&mut text).await.unwrap();
        serde_json::from_slice(&text[4..]).unwrap()
    }

    async fn say(end: &mut DuplexStream, first: u8, text: &[u8]) {
        end.write_u8(first).await.unwrap();
        end.write_u8(126).await.unwrap();
        end.write_u16(text.len() as u16).await.unwrap();
        end.write_all(text).await.unwrap();
    }

    /// A server with `open` sessions, where `asked` wait: what it was answered.
    async fn server(mut end: DuplexStream, open: Value, asked: Vec<Value>) -> Option<Value> {
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(end.read_u8().await.unwrap());
        }
        let hello = b"HTTP/1.1 101 Switching Protocols\r\nupgrade: websocket\r\n\r\n";
        end.write_all(hello).await.unwrap();
        assert_eq!(heard(&mut end).await["method"], "initialize");
        // Something else first, a ping, and an answer in two parts.
        say(&mut end, 0x81, br#"{"method":"x","params":{}}"#).await;
        say(&mut end, 0x89, b"").await;
        say(&mut end, 0x01, br#"{"id":1,"#).await;
        say(&mut end, 0x80, br#""result":{}}"#).await;
        assert_eq!(heard(&mut end).await["method"], "initialized");
        assert_eq!(heard(&mut end).await["method"], "thread/loaded/list");
        let list = json!({"id": 2, "result": {"data": open}}).to_string();
        say(&mut end, 0x81, list.as_bytes()).await;
        // Never joined, if it is not open.
        let mut left = [0];
        if open.as_array().unwrap().is_empty() {
            assert_eq!(end.read(&mut left).await.unwrap(), 0);
            return None;
        }
        assert_eq!(heard(&mut end).await["params"]["threadId"], THREAD);
        for (id, params) in asked.iter().enumerate() {
            let asks = json!({"id": id, "method": "item/tool/requestUserInput", "params": params});
            say(&mut end, 0x81, asks.to_string().as_bytes()).await;
        }
        let answer = tokio::time::timeout(Duration::from_millis(200), heard(&mut end));
        let answer = answer.await.ok()?;
        let params = json!({"threadId": THREAD, "requestId": answer["id"]});
        let over = json!({"method": "serverRequest/resolved", "params": params}).to_string();
        say(&mut end, 0x81, over.as_bytes()).await;
        Some(answer)
    }

    async fn given(open: Value, asked: Vec<Value>) -> (anyhow::Result<()>, Option<Value>) {
        let (ours, its) = tokio::io::duplex(64 * 1024);
        let (ask, reply) = (ask(), night());
        tokio::join!(give(ours, THREAD, &ask, &reply), server(its, open, asked))
    }

    #[tokio::test]
    async fn the_question_that_waits_gets_the_answer() {
        let asked = vec![questions("Another?"), questions("Day or night?")];
        let (done, answer) = given(json!(["x", THREAD]), asked).await;
        done.unwrap();
        let result = json!({"answers": {"when": {"answers": ["Night"]}}});
        assert_eq!(answer.unwrap(), json!({"id": 1, "result": result}));
    }

    #[tokio::test]
    async fn another_question_or_a_closed_session_gets_none() {
        let (done, answer) = given(json!([THREAD]), vec![questions("Another?")]).await;
        assert!(!done.unwrap_err().is::<Closed>() && answer.is_none());
        let (done, _) = given(json!([]), vec![]).await;
        assert!(done.unwrap_err().is::<Closed>());
    }

    #[tokio::test]
    async fn a_message_past_the_limit_is_not_read() {
        let (ours, mut its) = tokio::io::duplex(1024);
        its.write_all(&[0x81, 127]).await.unwrap();
        its.write_u64(u64::MAX).await.unwrap();
        assert!(Socket { stream: ours }.next().await.is_err());
    }
}
