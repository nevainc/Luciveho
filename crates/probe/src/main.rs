use luciveho_source::{Result, Source, SourceError};
use serde_json::json;
use std::time::Instant;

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
        let mut cursor = 0;
        let mut total = 0;
        let mut unknown = 0;
        let mut partial = false;
        let mut first = None;
        let mut thumbnail = None;
        let mut page_time = None;
        loop {
            let batch = src.enumerate(cursor, 128)?;
            if !batch.resources.is_empty() && page_time.is_none() {
                page_time = Some(start.elapsed().as_millis());
            }
            for resource in &batch.resources {
                if first.is_none() {
                    first = Some(resource.clone());
                }
                if thumbnail.is_none() && total < 25 {
                    if let Ok(bytes) = src.thumbnail(&resource.id, false) {
                        if !bytes.is_empty() {
                            thumbnail = Some(start.elapsed().as_millis());
                        }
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
            "firstPageMs":page_time,"thumbnailMs":thumbnail,"ms":start.elapsed().as_millis()})
        );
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
