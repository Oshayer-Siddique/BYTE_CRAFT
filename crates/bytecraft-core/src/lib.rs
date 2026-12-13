pub mod archive;
pub mod data;
pub mod documents;
pub mod format;
pub mod jobs;
pub mod output;
pub mod pdf;
pub mod raster_image;
pub mod tools;
pub mod video;

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
