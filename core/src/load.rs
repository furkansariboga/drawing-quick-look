use crate::model::{Error, LoadOptions, Model, Result};
use crate::{document, draw};
use std::path::Path;
use std::time::Instant;

const MAX_FILE_SIZE: u64 = 1_000_000_000;

pub fn load(path: &Path, options: &LoadOptions) -> Result<Model> {
    let failed = |e: std::io::Error| Error::Message(format!("The file can't be opened: {e}").into());
    let info = std::fs::metadata(path).map_err(failed)?;
    if !info.is_file() {
        return Err("This is not a file.".into());
    }
    if info.len() > MAX_FILE_SIZE {
        return Err("The file is too large to preview.".into());
    }
    load_bytes(&std::fs::read(path).map_err(failed)?, options)
}

pub fn load_bytes(data: &[u8], options: &LoadOptions) -> Result<Model> {
    if (options.cancelled)() {
        return Err(Error::Cancelled);
    }
    if data.trim_ascii().is_empty() {
        return Err("The file is empty.".into());
    }
    if data.starts_with(b"AC10") {
        return Err("This is a DWG file with the wrong name. Save it as DXF to preview it.".into());
    }
    let start = Instant::now();
    let document = document::read(data, options, start)?;
    if !document.recognized {
        return Err("This is not a DXF file, or it is damaged.".into());
    }
    draw::draw(&document, options, start)
}
