//! Shared per-kind work of an output job (#3636).

mod work;

#[cfg(test)]
mod tests;

pub use work::{
    BomJob, JobFile, JobFiles, NetlistGaps, NetlistRefusal, PdfJob, bom_file, netlist_file,
    netlist_refusal, pdf_file, png_files,
};
