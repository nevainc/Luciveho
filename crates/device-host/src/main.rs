use luciveho_protocol::{BLOCK, Frame, Reply, Request, receive, send};
use luciveho_source::{Result, Source, SourceError};
use std::io::{self, BufReader, BufWriter};

fn source() -> Result<Box<dyn Source>> {
    #[cfg(feature = "fake-source")]
    if let Some(root) = std::env::var_os("LUCIVEHO_FIXTURES") {
        let mass = std::env::var("LUCIVEHO_MASS")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or_default();
        let fault = std::env::var("LUCIVEHO_FAULT").ok();
        return Ok(Box::new(luciveho_source::fake::FakeSource::new(
            std::path::Path::new(&root),
            mass,
            fault,
        )?));
    }
    luciveho_source_wpd::create()
}

fn handle(src: &mut dyn Source, request: Request, binary: &mut Vec<u8>) -> Result<Reply> {
    Ok(match request {
        Request::Discover => Reply::Devices {
            devices: src.discover()?,
        },
        Request::Open { id } => Reply::Opened {
            device: src.open_read_only(&id)?,
        },
        Request::Enumerate { cursor, limit } => {
            if !(1..=512).contains(&limit) {
                return Err(SourceError::new("limit", "Недопустимый размер страницы"));
            }
            let page = src.enumerate(cursor, limit)?;
            Reply::Page {
                resources: page.resources,
                next: page.next,
                partial: page.partial,
            }
        }
        Request::Metadata { ids } => Reply::Metadata {
            resources: src.metadata(&ids)?,
        },
        Request::Thumbnail { id, large } => {
            *binary = src.thumbnail(&id, large)?;
            Reply::Image
        }
        Request::BeginRead { id } => {
            src.begin_read(&id)?;
            Reply::Ok
        }
        Request::NextBlock => {
            binary.resize(BLOCK, 0);
            let count = src.next_block(binary)?;
            binary.truncate(count);
            if count == 0 { Reply::End } else { Reply::Block }
        }
        Request::Cancel => {
            src.cancel();
            Reply::Ok
        }
        Request::Close => {
            src.close();
            Reply::Ok
        }
    })
}

#[cfg(unix)]
fn watch_parent() {
    // Pipe closure cannot wake a helper blocked in a native read.
    let parent = unsafe { libc::getppid() };
    std::thread::spawn(move || {
        loop {
            if unsafe { libc::getppid() } != parent || parent == 1 {
                std::process::exit(0);
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
    });
}

fn main() -> io::Result<()> {
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--version")
    {
        println!("luciveho-device {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    #[cfg(unix)]
    watch_parent();
    let mut source = source();
    let mut input = BufReader::new(io::stdin().lock());
    let mut output = BufWriter::new(io::stdout().lock());
    let mut binary = Vec::new();
    let mut session = None;
    let mut last_request = 0;
    #[cfg(feature = "fake-source")]
    let send_stale = std::env::var_os("LUCIVEHO_FIXTURES").is_some()
        && std::env::var("LUCIVEHO_FAULT").is_ok_and(|value| value == "stale");
    loop {
        let (frame, body) = match receive::<Request>(&mut input) {
            Ok(frame) => frame,
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
            Err(error) => return Err(error),
        };
        if !body.is_empty()
            || frame.request <= last_request
            || *session.get_or_insert(frame.session) != frame.session
        {
            return Err(io::Error::other("invalid request"));
        }
        last_request = frame.request;
        binary.clear();
        let reply = match source.as_mut() {
            Ok(src) => handle(src.as_mut(), frame.message, &mut binary),
            Err(error) => Err(SourceError::new(&error.code, &error.detail)),
        }
        .unwrap_or_else(|error| {
            binary.clear();
            Reply::Error {
                code: error.code,
                detail: error.detail,
            }
        });
        #[cfg(feature = "fake-source")]
        if send_stale {
            send(
                &mut output,
                &Frame::new(frame.session.wrapping_add(1), frame.request, Reply::Ok),
                &[],
            )?;
            send(
                &mut output,
                &Frame::new(frame.session, frame.request - 1, Reply::Ok),
                &[],
            )?;
        }
        send(
            &mut output,
            &Frame::new(frame.session, frame.request, reply),
            &binary,
        )?;
    }
}
