// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! Isle's requests on Windows, for the lyrics and the AI plans' usage: a GET with WinRT's HttpClient, on the thread
//! that asks (never the island's), carrying the headers given and nothing else. No cookies are kept or sent, no
//! answer is cached (a sign-in's token rides on some), and Windows never asks for a password of its own: as isled's
//! requests (crates/isle-daemon/src/http.rs). Each waits at most its time, then is cancelled.

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use windows::Foundation::Uri;
use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
use windows::Web::Http::Filters::{
    HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior,
};
use windows::Web::Http::{HttpClient, HttpCompletionOption, HttpMethod, HttpRequestMessage};
use windows::core::{HSTRING, RuntimeType};
use windows_future::IAsyncOperationWithProgress;

use crate::fetch::{self, MOST_BODY};

/// A body is read this much at a time.
const PIECE: u32 = 64 * 1024;

/// A server's answer: its status, its body as text, how long it asks to wait before the next (Retry-After, in
/// seconds), if it says, and whether GitHub turned it away for its rate limit (until when: `rate_limited`).
#[derive(Debug, Clone)]
pub struct Reply {
    pub status: u16,
    pub body: String,
    pub retry_after: Option<u64>,
    pub limited: Option<u64>,
}

impl Reply {
    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// A client that keeps nothing between requests.
pub fn client() -> Option<HttpClient> {
    made(true)
}

/// A client for requests that carry a sign-in's token: as `client`, and a redirect is not followed but answered
/// as it is (an error), so the token never goes on to wherever it points.
pub fn client_staying() -> Option<HttpClient> {
    made(false)
}

fn made(redirects: bool) -> Option<HttpClient> {
    let filter = HttpBaseProtocolFilter::new().ok()?;
    let _ = filter.SetAllowUI(false);
    if !redirects {
        filter.SetAllowAutoRedirect(false).ok()?;
    }
    let _ = filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies);
    if let Ok(cache) = filter.CacheControl() {
        let _ = cache.SetReadBehavior(HttpCacheReadBehavior::NoCache);
        let _ = cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache);
    }
    HttpClient::Create(&filter).ok()
}

/// GETs `url` with `headers`; `Err` when no answer came within `timeout` (offline, a name not found, a server that
/// never answers), or its body is larger than any of these answers is (`fetch::MOST_BODY`). An answer with an error
/// status is still an answer. Its body is read as UTF-8, as every server asked writes it.
pub fn get(
    client: &HttpClient,
    url: &str,
    headers: &[(&str, &str)],
    timeout: Duration,
) -> Result<Reply, ()> {
    let deadline = Instant::now() + timeout;
    let uri = Uri::CreateUri(&HSTRING::from(url)).map_err(|_| ())?;
    let method = HttpMethod::Get().map_err(|_| ())?;
    let request = HttpRequestMessage::Create(&method, &uri).map_err(|_| ())?;
    let list = request.Headers().map_err(|_| ())?;
    for (name, value) in headers {
        let _ = list.TryAppendWithoutValidation(&HSTRING::from(*name), &HSTRING::from(*value));
    }
    // Only its headers waited for: read whole by Windows, a body would be held before its size is known.
    let sending = client
        .SendRequestWithOptionAsync(&request, HttpCompletionOption::ResponseHeadersRead)
        .map_err(|_| ())?;
    let response = wait(&sending, deadline)?;
    let status = response
        .StatusCode()
        .map(|code| u16::try_from(code.0).unwrap_or(0))
        .unwrap_or(0);
    // A delta in 100 ns units.
    let retry_after = response
        .Headers()
        .ok()
        .and_then(|headers| headers.RetryAfter().ok())
        .and_then(|after| after.Delta().ok())
        .and_then(|delta| delta.Value().ok())
        .map(|span| u64::try_from(span.duration / 10_000_000).unwrap_or(0));
    let header = |name: &str| {
        response
            .Headers()
            .and_then(|headers| headers.Lookup(&HSTRING::from(name)))
            .ok()
            .map(|value| value.to_string_lossy())
    };
    let limited = crate::updating::rate_limited(
        status,
        header("x-ratelimit-remaining").as_deref(),
        header("x-ratelimit-reset").as_deref(),
    );
    let content = response.Content().map_err(|_| ())?;
    let stated = content
        .Headers()
        .and_then(|headers| headers.ContentLength())
        .and_then(|length| length.Value())
        .ok();
    if fetch::refused(stated, 0, MOST_BODY) {
        return Err(());
    }
    let stream = wait(&content.ReadAsInputStreamAsync().map_err(|_| ())?, deadline)?;
    let buffer = Buffer::Create(PIECE).map_err(|_| ())?;
    let mut bytes = Vec::new();
    loop {
        let read = wait(
            &stream
                .ReadAsync(&buffer, PIECE, InputStreamOptions::Partial)
                .map_err(|_| ())?,
            deadline,
        )?;
        let count = read.Length().map_err(|_| ())? as usize;
        if count == 0 {
            break;
        }
        let at = bytes.len();
        // Against the most only: a body Windows unzips as it reads (gzip) comes longer than its stated length.
        if fetch::refused(None, (at + count) as u64, MOST_BODY) {
            return Err(());
        }
        bytes.resize(at + count, 0);
        DataReader::FromBuffer(&read)
            .and_then(|reader| reader.ReadBytes(&mut bytes[at..]))
            .map_err(|_| ())?;
    }
    let body = String::from_utf8_lossy(&bytes).into_owned();
    Ok(Reply {
        status,
        body,
        retry_after,
        limited,
    })
}

/// `operation`'s result, or `Err` (and it cancelled) at `deadline`.
fn wait<T: RuntimeType + 'static, P: RuntimeType + 'static>(
    operation: &IAsyncOperationWithProgress<T, P>,
    deadline: Instant,
) -> Result<T, ()> {
    let (done, finished) = channel();
    operation
        .when(move |_| {
            let _ = done.send(());
        })
        .map_err(|_| ())?;
    if finished
        .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .is_err()
    {
        let _ = operation.Cancel();
        return Err(());
    }
    operation.GetResults().map_err(|_| ())
}
