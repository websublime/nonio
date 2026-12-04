//! A saved container map as a C4 model (D36), for the page's download and the `nonio_export` tool: checked now,
//! never stored, the same text `nonio export` prints.

use std::path::Path;

use nonio_core::export::{export, ExportFormat};

use crate::maker::check_map;
use crate::store::Store;

/// The file a format is saved as, and its media type.
pub fn file_of(format: ExportFormat) -> (&'static str, &'static str) {
    match format {
        ExportFormat::Structurizr => ("dsl", "text/plain; charset=utf-8"),
        ExportFormat::MermaidC4 => ("mmd", "text/plain; charset=utf-8"),
    }
}

/// The saved map `map_id` of the repo at `root`, checked and exported; the reason when it can't be.
pub fn export_saved(root: &Path, map_id: &str, format: ExportFormat) -> Result<String, String> {
    let stored = Store::new(root).get(map_id).ok_or_else(|| format!("No saved map {map_id}."))?;
    let report = check_map(&stored.map, root).map_err(|e| e.to_string())?;
    export(&stored.map, &report, format).map_err(|e| {
        let e = e.to_string();
        let mut c = e.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect::<String>() + ".").unwrap_or_default()
    })
}
