use super::*;

#[derive(Clone, Copy)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub fn crop(
    source: &Path,
    destination: &Path,
    format: RasterImageFormat,
    rect: CropRect,
    cancelled: impl Fn() -> bool,
) -> Result<ImageResult, ImageJobError> {
    let CropRect {
        x,
        y,
        width,
        height,
    } = rect;
    transform(source, destination, format, cancelled, |image| {
        check_dimensions(width, height)?;
        if x.checked_add(width)
            .is_none_or(|right| right > image.width())
            || y.checked_add(height)
                .is_none_or(|bottom| bottom > image.height())
        {
            return Err(ImageJobError::Invalid(
                "The crop rectangle must fit inside the image.",
            ));
        }
        Ok(image.crop_imm(x, y, width, height))
    })
}

pub(super) fn transform(
    source: &Path,
    destination: &Path,
    format: RasterImageFormat,
    cancelled: impl Fn() -> bool,
    edit: impl FnOnce(DynamicImage) -> Result<DynamicImage, ImageJobError>,
) -> Result<ImageResult, ImageJobError> {
    let job = ImageJob::new(cancelled);
    let encoding = ImageEncoding {
        format,
        quality: 95,
        compression: None,
    };
    let (staged, result) = candidate(&job, source, destination, encoding, edit)?;
    save_image(&job, staged, result)
}

#[derive(Clone, Copy)]
pub enum Rotation {
    None,
    Quarter,
    Half,
    ThreeQuarters,
}

#[derive(Clone, Copy)]
pub struct OrientationEdit {
    pub rotation: Rotation,
    pub horizontal: bool,
    pub vertical: bool,
}

pub fn rotate_flip(
    source: &Path,
    destination: &Path,
    format: RasterImageFormat,
    settings: OrientationEdit,
    cancelled: impl Fn() -> bool,
) -> Result<ImageResult, ImageJobError> {
    transform(source, destination, format, cancelled, |image| {
        let mut image = match settings.rotation {
            Rotation::None => image,
            Rotation::Quarter => image.rotate90(),
            Rotation::Half => image.rotate180(),
            Rotation::ThreeQuarters => image.rotate270(),
        };
        if settings.horizontal {
            image = image.fliph();
        }
        if settings.vertical {
            image = image.flipv();
        }
        Ok(image)
    })
}
