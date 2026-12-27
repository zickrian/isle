// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 zickrian

//! A pretend Super Productivity on a port of its own, for tests.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

pub struct App {
    pub port: u16,
    asked: Arc<Mutex<Vec<String>>>,
}

impl App {
    /// Answers everything with `status` and `body`; hangs up with status 0.
    pub fn answering(status: u16, body: &str) -> Self {
        let body = body.to_owned();
        Self::with(move |_| (status, String::new(), body.clone()))
    }

    pub fn redirecting(to: &str) -> Self {
        let to = format!("Location: {to}\r\n");
        Self::with(move |_| (302, to.clone(), String::new()))
    }

    /// Answers each request, given whole, with a status, more headers and a body.
    pub fn with(answer: impl Fn(&str) -> (u16, String, String) + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked: Arc<Mutex<Vec<String>>> = Arc::default();
        let kept = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request = String::new();
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    let ended = line == "\r\n";
                    request.push_str(&line);
                    if ended {
                        break;
                    }
                }
                let mut body = vec![0; length];
                if request.is_empty() || reader.read_exact(&mut body).is_err() {
                    continue;
                }
                request.push_str(&String::from_utf8(body).unwrap());
                kept.lock().unwrap().push(request.clone());
                let (status, headers, body) = answer(&request);
                if status != 0 {
                    // A client that has had enough hangs up.
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status} x\r\n{headers}Connection: close\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    );
                }
            }
        });
        Self { port, asked }
    }

    pub fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}
