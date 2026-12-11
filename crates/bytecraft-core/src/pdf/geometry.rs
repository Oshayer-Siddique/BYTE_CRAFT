use super::{
    DOCUMENT_INSPECTION_LIMIT, PdfError, PdfResult, Qpdf, StagedOutput, normalized_ranges,
    qpdf_path,
};
use serde_json::{Map, Value, json};
use std::{
    ffi::{OsStr, OsString},
    ops::RangeInclusive,
    path::Path,
};

/// Margins in points, measured from the edges as displayed in a PDF reader.
#[derive(Debug, Clone, Copy)]
pub struct CropMargins {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

const BOX_ERROR: PdfError = PdfError::InvalidInput("invalid or unsupported PDF page geometry");
type Rectangle = [f64; 4];

impl Qpdf {
    /// Crop the visible page box while retaining the original page content.
    pub fn crop_pages(
        &self,
        input: &Path,
        margins: CropMargins,
        ranges: Option<&[RangeInclusive<u32>]>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let edges = [margins.left, margins.top, margins.right, margins.bottom];
        if !edges.iter().all(|edge| edge.is_finite() && *edge >= 0.0)
            || edges.iter().all(|edge| *edge == 0.0)
        {
            return Err(PdfError::InvalidInput(
                "enter positive margins on at least one edge",
            ));
        }
        self.edit_geometry(input, ranges, destination, cancelled, |doc, page| {
            let bounds = doc.visible_box(page)?;
            let rotation = doc.rotation(page)?;
            let unit = doc.user_unit(page)?;
            let [left, top, right, bottom] = match rotation {
                0 => edges,
                90 => [margins.top, margins.right, margins.bottom, margins.left],
                180 => [margins.right, margins.bottom, margins.left, margins.top],
                270 => [margins.bottom, margins.left, margins.top, margins.right],
                _ => return Err(BOX_ERROR),
            };
            let crop = [
                bounds[0] + left / unit,
                bounds[1] + bottom / unit,
                bounds[2] - right / unit,
                bounds[3] - top / unit,
            ];
            if crop[2] - crop[0] <= 0.001 || crop[3] - crop[1] <= 0.001 {
                return Err(PdfError::InvalidInput(
                    "crop margins leave no usable area on a selected page",
                ));
            }
            Ok(vec![("/CropBox", crop)])
        })
    }

    /// Center new page boxes on the current visible area at the original scale.
    pub fn resize_pages(
        &self,
        input: &Path,
        width_points: f64,
        height_points: f64,
        ranges: Option<&[RangeInclusive<u32>]>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        if [width_points, height_points]
            .iter()
            .any(|size| !(3.0..=14_400.0).contains(size))
        {
            return Err(PdfError::InvalidInput(
                "page dimensions must be between 3 and 14400 points",
            ));
        }

        self.edit_geometry(input, ranges, destination, cancelled, |doc, page| {
            let bounds = doc.visible_box(page)?;
            let unit = doc.user_unit(page)?;
            let (width, height) = match doc.rotation(page)? {
                0 | 180 => (width_points, height_points),
                90 | 270 => (height_points, width_points),
                _ => return Err(BOX_ERROR),
            };
            let center_x = (bounds[0] + bounds[2]) / 2.0;
            let center_y = (bounds[1] + bounds[3]) / 2.0;
            let half_width = width / (2.0 * unit);
            let half_height = height / (2.0 * unit);
            let new_bounds = [
                center_x - half_width,
                center_y - half_height,
                center_x + half_width,
                center_y + half_height,
            ];
            if new_bounds[0] >= new_bounds[2] || new_bounds[1] >= new_bounds[3] {
                return Err(BOX_ERROR);
            }
            let mut edits = vec![("/MediaBox", new_bounds), ("/CropBox", new_bounds)];
            let page = doc.dictionary(page)?;
            for key in ["/BleedBox", "/TrimBox", "/ArtBox"] {
                if let Some(value) = page.get(key).filter(|value| !value.is_null()) {
                    let bounds = doc.rectangle(value)?;
                    edits.push((key, intersection(bounds, new_bounds).unwrap_or(new_bounds)));
                }
            }
            Ok(edits)
        })
    }

    fn edit_geometry(
        &self,
        input: &Path,
        ranges: Option<&[RangeInclusive<u32>]>,
        destination: &Path,
        cancelled: impl Fn() -> bool,
        edit: impl Fn(&PageObjects, &str) -> Result<Vec<(&'static str, Rectangle)>, PdfError>,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        let output = StagedOutput::new(destination)?;
        let (source, pages) = operation.prepare_edit(input, &output)?;
        let ranges = ranges
            .map(|ranges| normalized_ranges(ranges, pages))
            .transpose()?
            .unwrap_or_else(|| vec![(1, pages)]);
        let document = PageObjects::read(&operation, &source, pages)?;
        let mut objects = Map::new();
        let mut expected = Vec::new();
        for (first, last) in ranges {
            for number in first..=last {
                operation.check_active()?;
                let page = &document.pages[(number - 1) as usize];
                let edits = edit(&document, page)?;
                let mut dictionary = document.dictionary(page)?.clone();
                for (key, bounds) in &edits {
                    dictionary.insert((*key).to_owned(), json!(bounds));
                }
                objects.insert(format!("obj:{page}"), json!({"value": dictionary}));
                expected.push((number, edits));
            }
        }

        let directory = output
            .path()
            .parent()
            .ok_or(PdfError::InvalidOutput("staging directory is missing"))?;
        let mut patch = tempfile::NamedTempFile::new_in(directory)?;
        serde_json::to_writer(
            patch.as_file_mut(),
            &json!({"qpdf": [document.header, objects]}),
        )
        .map_err(io_error)?;
        // Close the writer before QPDF opens the patch on Windows.
        let patch = patch.into_temp_path();
        let mut update = OsString::from("--update-from-json=");
        update.push(qpdf_path(&patch)?);
        operation.expect_success([qpdf_path(&source)?, qpdf_path(output.path())?, &update])?;
        let result = PageObjects::read(&operation, output.path(), pages)?;
        for (number, edits) in expected {
            operation.check_active()?;
            let dictionary = result.dictionary(&result.pages[(number - 1) as usize])?;
            for (key, bounds) in edits {
                let actual = result.rectangle(dictionary.get(key).ok_or(BOX_ERROR)?)?;
                if actual
                    .iter()
                    .zip(bounds)
                    .any(|(a, b)| (a - b).abs() > 0.00001)
                {
                    return Err(PdfError::InvalidOutput(
                        "PDF output page boxes differ from the requested result",
                    ));
                }
            }
        }
        operation.publish(output, pages)
    }
}

fn io_error(error: serde_json::Error) -> PdfError {
    std::io::Error::other(error).into()
}

pub(super) struct PageObjects {
    header: Value,
    objects: Map<String, Value>,
    pages: Vec<String>,
}

impl PageObjects {
    pub(super) fn read(
        operation: &super::Operation<'_>,
        path: &Path,
        pages: u32,
    ) -> Result<Self, PdfError> {
        let (status, bytes) = operation.run_with_limit(
            [
                OsStr::new("--json=2"),
                OsStr::new("--json-key=pages"),
                OsStr::new("--json-key=qpdf"),
                OsStr::new("--json-stream-data=none"),
                qpdf_path(path)?,
            ],
            DOCUMENT_INSPECTION_LIMIT + 1,
        )?;
        if !status.success() {
            return Err(PdfError::EngineFailed(status));
        }
        if bytes.len() as u64 > DOCUMENT_INSPECTION_LIMIT {
            return Err(PdfError::InspectionLimit);
        }
        let mut document: Value = serde_json::from_slice(&bytes).map_err(io_error)?;
        let entries = document["qpdf"].as_array_mut().ok_or(BOX_ERROR)?;
        if entries.len() != 2 {
            return Err(BOX_ERROR);
        }
        let objects = match entries.pop() {
            Some(Value::Object(objects)) => objects,
            _ => return Err(BOX_ERROR),
        };
        let header = entries.pop().ok_or(BOX_ERROR)?;
        let page_list = document["pages"].as_array().ok_or(BOX_ERROR)?;
        if page_list.len() != pages as usize {
            return Err(BOX_ERROR);
        }
        let pages = page_list
            .iter()
            .map(|page| page["object"].as_str().map(str::to_owned).ok_or(BOX_ERROR))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            header,
            objects,
            pages,
        })
    }

    fn object(&self, reference: &str) -> Result<&Value, PdfError> {
        self.objects
            .get(&format!("obj:{reference}"))
            .and_then(|object| object.get("value"))
            .ok_or(BOX_ERROR)
    }

    fn dictionary(&self, reference: &str) -> Result<&Map<String, Value>, PdfError> {
        self.object(reference)?.as_object().ok_or(BOX_ERROR)
    }

    fn resolve<'a>(&'a self, mut value: &'a Value) -> Result<&'a Value, PdfError> {
        for _ in 0..64 {
            match value.as_str() {
                Some(reference) => value = self.object(reference)?,
                None => return Ok(value),
            }
        }
        Err(BOX_ERROR)
    }

    fn inherited<'a>(
        &'a self,
        mut page: &'a str,
        key: &str,
    ) -> Result<Option<&'a Value>, PdfError> {
        for _ in 0..64 {
            let dictionary = self.dictionary(page)?;
            if let Some(value) = dictionary.get(key).filter(|value| !value.is_null()) {
                return self.resolve(value).map(Some);
            }
            match dictionary.get("/Parent") {
                Some(parent) => page = parent.as_str().ok_or(BOX_ERROR)?,
                None => return Ok(None),
            }
        }
        Err(BOX_ERROR)
    }

    fn rectangle(&self, value: &Value) -> Result<Rectangle, PdfError> {
        let entries = self.resolve(value)?.as_array().ok_or(BOX_ERROR)?;
        let [x1, y1, x2, y2] = entries.as_slice() else {
            return Err(BOX_ERROR);
        };
        let number = |value| self.resolve(value)?.as_f64().ok_or(BOX_ERROR);
        let (x1, y1, x2, y2) = (number(x1)?, number(y1)?, number(x2)?, number(y2)?);
        if [x1, y1, x2, y2].iter().any(|v| v.abs() > 1e12) || x1 == x2 || y1 == y2 {
            return Err(BOX_ERROR);
        }
        Ok([x1.min(x2), y1.min(y2), x1.max(x2), y1.max(y2)])
    }

    fn visible_box(&self, page: &str) -> Result<Rectangle, PdfError> {
        let media = self.rectangle(self.inherited(page, "/MediaBox")?.ok_or(BOX_ERROR)?)?;
        if let Some(crop) = self.inherited(page, "/CropBox")? {
            let crop = self.rectangle(crop)?;
            return Ok(intersection(media, crop).unwrap_or(media));
        }
        Ok(media)
    }

    pub(super) fn visible_dimensions(&self, number: u32) -> Result<(f64, f64), PdfError> {
        let page = &self.pages[(number - 1) as usize];
        let [x0, y0, x1, y1] = self.visible_box(page)?;
        let unit = self.user_unit(page)?;
        let width = (x1 - x0) * unit;
        let height = (y1 - y0) * unit;
        Ok(if matches!(self.rotation(page)?, 90 | 270) {
            (height, width)
        } else {
            (width, height)
        })
    }

    fn rotation(&self, page: &str) -> Result<i64, PdfError> {
        self.inherited(page, "/Rotate")?.map_or(Ok(0), |value| {
            value
                .as_i64()
                .map(|degrees| degrees.rem_euclid(360))
                .ok_or(BOX_ERROR)
        })
    }

    fn user_unit(&self, page: &str) -> Result<f64, PdfError> {
        self.dictionary(page)?
            .get("/UserUnit")
            .map_or(Ok(1.0), |value| {
                self.resolve(value)?
                    .as_f64()
                    .filter(|size| *size > 0.0 && *size <= 75_000.0)
                    .ok_or(BOX_ERROR)
            })
    }
}

fn intersection(a: Rectangle, b: Rectangle) -> Option<Rectangle> {
    let overlap = [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ];
    (overlap[0] < overlap[2] && overlap[1] < overlap[3]).then_some(overlap)
}

pub(super) struct OverlayPage {
    pub width: f64,
    pub height: f64,
    pub visible: [f64; 4],
    pub media_box: Rectangle,
    pub trim_box: Option<Rectangle>,
    pub needs_trim_patch: bool,
}

pub(super) fn overlay_page(
    operation: &super::Operation<'_>,
    input: &Path,
    pages: u32,
    number: u32,
) -> Result<OverlayPage, PdfError> {
    PageObjects::read(operation, input, pages)?.overlay(number)
}

impl PageObjects {
    pub(super) fn overlay(&self, number: u32) -> Result<OverlayPage, PdfError> {
        let doc = self;
        let page = &doc.pages[(number - 1) as usize];
        let media_box = doc.rectangle(doc.inherited(page, "/MediaBox")?.ok_or(BOX_ERROR)?)?;
        let crop = doc
            .inherited(page, "/CropBox")?
            .map(|v| doc.rectangle(v))
            .transpose()?;
        let trim_box = doc
            .dictionary(page)?
            .get("/TrimBox")
            .filter(|v| !v.is_null())
            .map(|v| doc.rectangle(v))
            .transpose()?;
        let [x0, y0, x1, y1] = media_box;
        let [cx0, cy0, cx1, cy1] = doc.visible_box(page)?;
        let unit = doc.user_unit(page)?;
        let (width, height, left, top, visible_width, visible_height) = match doc.rotation(page)? {
            0 => (x1 - x0, y1 - y0, cx0 - x0, y1 - cy1, cx1 - cx0, cy1 - cy0),
            90 => (y1 - y0, x1 - x0, cy0 - y0, cx0 - x0, cy1 - cy0, cx1 - cx0),
            180 => (x1 - x0, y1 - y0, x1 - cx1, cy0 - y0, cx1 - cx0, cy1 - cy0),
            270 => (y1 - y0, x1 - x0, y1 - cy1, x1 - cx1, cy1 - cy0, cx1 - cx0),
            _ => return Err(BOX_ERROR),
        };
        Ok(OverlayPage {
            width: width * unit,
            height: height * unit,
            visible: [
                left * unit,
                top * unit,
                visible_width * unit,
                visible_height * unit,
            ],
            media_box,
            trim_box,
            needs_trim_patch: trim_box.or(crop).is_some_and(|bounds| bounds != media_box),
        })
    }
}

pub(super) fn patch_trim_box(
    operation: &super::Operation<'_>,
    source: &Path,
    pages: u32,
    number: u32,
    trim_box: Option<Rectangle>,
    destination: &Path,
) -> Result<(), PdfError> {
    patch_trim_boxes(operation, source, pages, [(number, trim_box)], destination)
}

pub(super) fn patch_trim_boxes(
    operation: &super::Operation<'_>,
    source: &Path,
    pages: u32,
    changes: impl IntoIterator<Item = (u32, Option<Rectangle>)>,
    destination: &Path,
) -> Result<(), PdfError> {
    let document = PageObjects::read(operation, source, pages)?;
    let mut dictionaries = Map::new();
    for (number, trim_box) in changes {
        let page = &document.pages[(number - 1) as usize];
        let mut dictionary = document.dictionary(page)?.clone();
        if let Some(bounds) = trim_box {
            dictionary.insert("/TrimBox".to_owned(), json!(bounds));
        } else {
            dictionary.remove("/TrimBox");
        }
        dictionaries.insert(format!("obj:{page}"), json!({"value": dictionary}));
    }
    let directory = destination.parent().ok_or(BOX_ERROR)?;
    let mut patch = tempfile::NamedTempFile::new_in(directory)?;
    serde_json::to_writer(
        patch.as_file_mut(),
        &json!({"qpdf": [document.header, dictionaries]}),
    )
    .map_err(io_error)?;
    let patch = patch.into_temp_path();
    let mut update = OsString::from("--update-from-json=");
    update.push(qpdf_path(&patch)?);
    operation.expect_success([qpdf_path(source)?, qpdf_path(destination)?, &update])?;
    Ok(())
}
