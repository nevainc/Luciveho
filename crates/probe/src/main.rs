use luciveho_protocol::{Kind, Resource};
use luciveho_source::{Result, Source, SourceError};
use serde_json::{Value, json};
use std::{collections::BTreeMap, path::Path, time::Instant};

fn format(resource: &Resource) -> &'static str {
    let extension = Path::new(&resource.name)
        .extension()
        .and_then(|ext| ext.to_str());
    match extension.map(str::to_ascii_lowercase).as_deref() {
        Some("jpg" | "jpeg") => "JPEG",
        Some("heic" | "heif") => "HEIC",
        Some("png") => "PNG",
        Some("dng") => "DNG",
        Some("mov" | "mp4" | "m4v") => "Video",
        _ => "Other",
    }
}

fn preview_report(src: &mut dyn Source, samples: BTreeMap<&str, Vec<Resource>>) {
    for (format, resources) in samples {
        let mut results = Vec::<Value>::new();
        let mut received = 0;
        let mut decoded = 0;
        for resource in &resources {
            let start = Instant::now();
            let result = src.thumbnail(&resource.id, false);
            let read_ms = start.elapsed().as_millis();
            let (bytes, problem) = match result {
                Ok(bytes) if bytes.is_empty() => (bytes, Some("empty".into())),
                Ok(bytes) => (bytes, None),
                Err(error) => (Vec::new(), Some(error.to_string())),
            };
            let start = Instant::now();
            let mut issue = problem;
            if !bytes.is_empty() {
                received += 1;
                if luciveho_core::preview::decode(&bytes, 720).is_ok() {
                    decoded += 1;
                } else {
                    issue = Some("decode".into());
                }
            }
            results.push(
                json!({"bytes": bytes.len(), "error": issue, "readMs": read_ms,
                "decodeMs": start.elapsed().as_millis()}),
            );
        }
        println!(
            "{}",
            json!({"stage":"previews", "format":format, "requested":resources.len(),
            "received":received, "decoded":decoded, "results":results})
        );
    }
}

fn source(fake: bool) -> Result<Box<dyn Source>> {
    #[cfg(feature = "fake-source")]
    if fake {
        let directory = std::env::current_dir()?;
        return Ok(Box::new(luciveho_source::fake::FakeSource::new(
            &directory, 0, None,
        )?));
    }
    if fake {
        return Err(SourceError::new(
            "feature",
            "FakeSource требует тестовой сборки",
        ));
    }
    luciveho_source_wpd::create()
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--help") {
        println!("luciveho-probe [--fake] [--device INDEX] [--sample] [--reconnect]");
        return Ok(());
    }
    let chosen = args
        .windows(2)
        .find(|pair| pair[0] == "--device")
        .map(|pair| pair[1].parse::<usize>())
        .transpose()
        .map_err(|_| SourceError::new("argument", "Некорректный индекс устройства"))?;
    let fake = args.iter().any(|arg| arg == "--fake");
    let sample = args.iter().any(|arg| arg == "--sample");
    let repeats = if args.iter().any(|arg| arg == "--reconnect") {
        2
    } else {
        1
    };
    for pass in 0..repeats {
        let start = Instant::now();
        let mut src = source(fake)?;
        let devices = src.discover()?;
        println!(
            "{}",
            json!({"stage":"discovery","devices":devices.len(),"ms":start.elapsed().as_millis(),"pass":pass + 1})
        );
        let Some(device) = devices
            .get(chosen.unwrap_or(0))
            .filter(|_| chosen.is_some() || devices.len() == 1)
        else {
            if devices.is_empty() {
                return Ok(());
            }
            return Err(SourceError::new("device", "Укажите --device INDEX"));
        };
        src.open_read_only(&device.id)?;
        println!(
            "{}",
            json!({"stage":"open", "ms":start.elapsed().as_millis()})
        );
        let mut cursor = 0;
        let mut total = 0;
        let mut unknown = 0;
        let mut partial = false;
        let mut first = None;
        let mut samples = BTreeMap::<_, Vec<_>>::new();
        let mut page_time = None;
        loop {
            let batch = src.enumerate(cursor, 48)?;
            if !batch.resources.is_empty() && page_time.is_none() {
                page_time = Some(start.elapsed().as_millis());
            }
            for resource in &batch.resources {
                if first.is_none()
                    && resource.kind == Kind::Photo
                    && resource
                        .bytes
                        .is_some_and(|bytes| bytes <= 32 * 1024 * 1024)
                {
                    first = Some(resource.clone());
                }
                if sample && resource.kind != Kind::Sidecar {
                    let group = samples.entry(format(resource)).or_default();
                    if group.len() < 3 {
                        group.push(resource.clone());
                    }
                }
                total += 1;
                unknown += u32::from(resource.bytes.is_none());
            }
            partial |= batch.partial;
            let Some(next) = batch.next else {
                break;
            };
            cursor = next;
        }
        println!(
            "{}",
            json!({"stage":"enumeration","resources":total,"unknownSize":unknown,"partial":partial,
            "firstPageMs":page_time,"ms":start.elapsed().as_millis()})
        );
        preview_report(src.as_mut(), samples);
        if let Some(resource) = first.filter(|_| sample) {
            let start = Instant::now();
            let mut block = vec![0; 256 * 1024];
            let mut bytes = 0u64;
            src.begin_read(&resource.id)?;
            loop {
                let count = src.next_block(&mut block)?;
                if count == 0 {
                    break;
                }
                bytes += count as u64;
            }
            println!(
                "{}",
                json!({"stage":"read","bytes":bytes,"expected":resource.bytes,"ms":start.elapsed().as_millis()})
            );
            if resource.bytes.is_some_and(|expected| bytes != expected) {
                return Err(SourceError::new("length", "Длина отличается от метаданных"));
            }
        }
        src.close();
    }
    Ok(())
}

fn main() -> std::process::ExitCode {
    match run() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "{}",
                json!({"stage":"error","code":error.code,"detail":error.detail})
            );
            std::process::ExitCode::FAILURE
        }
    }
}
