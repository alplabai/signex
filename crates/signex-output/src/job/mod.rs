//! Shared per-kind work of an output job (#3636).

mod archive;
mod pages;
mod work;

#[cfg(test)]
mod tests;

pub use archive::zip_files;
pub use pages::{JobPageInputs, NO_PAGE_TO_PRINT, job_pdf_options};
pub use work::{
    BomJob, JobFile, JobFiles, NetlistGaps, NetlistRefusal, PdfJob, bom_file, netlist_file,
    netlist_refusal, pdf_file, png_files,
};
