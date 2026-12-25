use luciveho_protocol::{BLOCK, Frame, Reply, Request, receive, send};
use luciveho_source::{Result, SourceError};
use std::{
    io::{BufReader, BufWriter},
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

static NEXT_SESSION: AtomicU64 = AtomicU64::new(1);

pub struct DeviceHost {
    child: Child,
    #[cfg(windows)]
    _lifetime: luciveho_platform_windows::ChildLifetime,
    input: BufWriter<ChildStdin>,
    responses: Receiver<std::io::Result<(Frame<Reply>, Vec<u8>)>>,
    session: u64,
    request: u64,
    timeout: Duration,
    healthy: bool,
}

impl DeviceHost {
    pub fn spawn(executable: &Path, env: &[(String, String)], timeout: Duration) -> Result<Self> {
        let mut command = Command::new(executable);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .envs(env.iter().cloned());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn()?;
        #[cfg(windows)]
        let lifetime = match luciveho_platform_windows::ChildLifetime::bind(&child) {
            Ok(lifetime) => lifetime,
            Err(error) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(error.into());
            }
        };
        let input = BufWriter::new(child.stdin.take().expect("piped stdin"));
        let mut output = BufReader::new(child.stdout.take().expect("piped stdout"));
        let (tx, responses) = mpsc::sync_channel(2);
        std::thread::spawn(move || {
            loop {
                let reply = receive::<Reply>(&mut output);
                let ended = reply.is_err();
                if tx.send(reply).is_err() || ended {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            #[cfg(windows)]
            _lifetime: lifetime,
            input,
            responses,
            session: NEXT_SESSION.fetch_add(1, Ordering::Relaxed),
            request: 0,
            timeout,
            healthy: true,
        })
    }

    pub fn session(&self) -> u64 {
        self.session
    }

    pub fn healthy(&self) -> bool {
        self.healthy
    }

    pub fn call(&mut self, request: Request) -> Result<(Reply, Vec<u8>)> {
        if !self.healthy {
            return Err(SourceError::new("disconnected", "Помощник остановлен"));
        }
        self.request += 1;
        if send(
            &mut self.input,
            &Frame::new(self.session, self.request, request),
            &[],
        )
        .is_err()
        {
            self.stop();
            return Err(SourceError::new("disconnected", "Канал помощника закрыт"));
        }
        let deadline = Instant::now() + self.timeout;
        loop {
            match self
                .responses
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(Ok((frame, bytes)))
                    if frame.session == self.session && frame.request == self.request =>
                {
                    let valid_body = match &frame.message {
                        Reply::Block => !bytes.is_empty() && bytes.len() <= BLOCK,
                        Reply::Image => true,
                        _ => bytes.is_empty(),
                    };
                    if !valid_body {
                        self.stop();
                        return Err(SourceError::new("protocol", "Недопустимый размер тела"));
                    }
                    return match frame.message {
                        Reply::Error { code, detail } => Err(SourceError::new(code, detail)),
                        reply => Ok((reply, bytes)),
                    };
                }
                Ok(Ok(_)) => {}
                Ok(Err(_)) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.stop();
                    return Err(SourceError::new("disconnected", "Поток помощника прерван"));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.stop();
                    return Err(SourceError::new("timeout", "Помощник не ответил вовремя"));
                }
            }
        }
    }

    fn stop(&mut self) {
        self.healthy = false;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Drop for DeviceHost {
    fn drop(&mut self) {
        self.stop();
    }
}
