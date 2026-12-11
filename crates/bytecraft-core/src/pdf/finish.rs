use super::{
    ImageOverlay, Operation, OverlayFont, PdfError, PdfResult, Qpdf, StagedOutput, TextOverlay,
    document::chromium,
    format_ranges,
    geometry::{OverlayPage, PageObjects, patch_trim_boxes},
    normalized_ranges,
    overlay::{image_data_uri, text_fragment},
    qpdf_path,
};
use std::{ffi::OsStr, fmt::Write as _, ops::RangeInclusive, path::Path};

const MAX_PAGES: u32 = 200;
const SHEET_TRACK_GAP: f64 = 1.0;

#[derive(Clone, Copy)]
pub struct WatermarkPlacement {
    pub x: f64,
    pub y: f64,
    pub degrees: f64,
    pub opacity: f64,
}

impl WatermarkPlacement {
    fn validate(self) -> Result<(), PdfError> {
        if [self.x, self.y]
            .into_iter()
            .all(|value| (0.0..=1.0).contains(&value))
            && (0.01..=1.0).contains(&self.opacity)
            && (-180.0..=180.0).contains(&self.degrees)
        {
            Ok(())
        } else {
            Err(PdfError::InvalidInput(
                "Choose a valid watermark position, rotation, and opacity",
            ))
        }
    }

    fn stamp(self, page: &OverlayPage, content: &str) -> String {
        let [left, top, width, height] = page.visible;
        let x = left + width * self.x;
        let y = top + height * self.y;
        format!(
            r#"<div class="stamp" style="left:{x:.6}pt;top:{y:.6}pt;transform:translate(-50%,-50%) rotate({}deg);opacity:{}">{content}</div>"#,
            self.degrees, self.opacity,
        )
    }
}

#[derive(Clone, Copy)]
pub enum PageAlignment {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub struct PageEdge {
    pub alignment: PageAlignment,
    pub top: bool,
    pub margin_points: f64,
}

#[derive(Clone, Copy)]
pub struct PageTextStyle {
    pub font: OverlayFont,
    pub size_points: f64,
    pub color: [u8; 3],
}

impl PageEdge {
    fn stamp(self, page: &OverlayPage, content: &str) -> Result<String, PdfError> {
        if !(0.0..=720.0).contains(&self.margin_points) {
            return Err(PdfError::InvalidInput(
                "Choose a margin from 0 to 720 points",
            ));
        }
        let [left, top, width, height] = page.visible;
        let margin = self.margin_points;
        let (x, dx) = match self.alignment {
            PageAlignment::Left => (left + margin, 0),
            PageAlignment::Center => (left + width / 2., -50),
            PageAlignment::Right => (left + width - margin, -100),
        };
        let vertical = if self.top {
            format!("top:{:.6}pt", top + margin)
        } else {
            // In print layout the box must fit before transforms are applied.
            // Position from the bottom of the section rather than moving it up visually.
            format!(
                "bottom:{:.6}pt",
                (page.height - SHEET_TRACK_GAP) - top - height + margin
            )
        };
        Ok(format!(
            r#"<div class="stamp" style="left:{x:.6}pt;{vertical};transform:translateX({dx}%)">{content}</div>"#
        ))
    }
}

impl PageTextStyle {
    fn fragment(self, text: &str) -> Result<String, PdfError> {
        text_fragment(&TextOverlay {
            text,
            font: self.font,
            size_points: self.size_points,
            color: self.color,
        })
    }
}

#[derive(Clone, Copy)]
pub enum PageNumberFormat {
    Decimal,
    TwoDigit,
    RomanUpper,
    RomanLower,
}

impl PageNumberFormat {
    fn label(self, number: u32) -> Result<String, PdfError> {
        match self {
            Self::Decimal => Ok(number.to_string()),
            Self::TwoDigit => Ok(format!("{number:02}")),
            Self::RomanUpper | Self::RomanLower => {
                if !(1..=3999).contains(&number) {
                    return Err(PdfError::InvalidInput(
                        "Roman page numbers support values from 1 to 3999",
                    ));
                }
                let mut remaining = number;
                let mut roman = String::new();
                for (value, token) in [
                    (1000, "M"),
                    (900, "CM"),
                    (500, "D"),
                    (400, "CD"),
                    (100, "C"),
                    (90, "XC"),
                    (50, "L"),
                    (40, "XL"),
                    (10, "X"),
                    (9, "IX"),
                    (5, "V"),
                    (4, "IV"),
                    (1, "I"),
                ] {
                    for _ in 0..remaining / value {
                        roman.push_str(token);
                    }
                    remaining %= value;
                }
                if matches!(self, Self::RomanLower) {
                    roman.make_ascii_lowercase();
                }
                Ok(roman)
            }
        }
    }
}

pub enum PageFinishing<'a> {
    HeaderFooter {
        header: &'a str,
        footer: &'a str,
        header_align: PageAlignment,
        footer_align: PageAlignment,
        margin_points: f64,
        style: PageTextStyle,
    },
    PageNumbers {
        start: u32,
        format: PageNumberFormat,
        prefix: &'a str,
        suffix: &'a str,
        style: PageTextStyle,
        edge: PageEdge,
    },
    ImageWatermark {
        image: ImageOverlay<'a>,
        placement: WatermarkPlacement,
    },
    TextWatermark {
        text: TextOverlay<'a>,
        placement: WatermarkPlacement,
    },
}

impl Qpdf {
    pub fn finish_pages(
        &self,
        input: &Path,
        ranges: Option<&[RangeInclusive<u32>]>,
        finishing: PageFinishing<'_>,
        browser: &Path,
        destination: &Path,
        cancelled: impl Fn() -> bool,
    ) -> Result<PdfResult, PdfError> {
        let operation = self.operation(&cancelled)?;
        match finishing {
            PageFinishing::HeaderFooter {
                header,
                footer,
                header_align,
                footer_align,
                margin_points,
                style,
            } => {
                if header.trim().is_empty() && footer.trim().is_empty() {
                    return Err(PdfError::InvalidInput("Enter a header, a footer, or both"));
                }
                apply(
                    &operation,
                    input,
                    ranges,
                    browser,
                    destination,
                    "",
                    |page, number, _, total| {
                        let mut body = String::new();
                        for (template, top, alignment) in
                            [(header, true, header_align), (footer, false, footer_align)]
                        {
                            if !template.trim().is_empty() {
                                let text = template
                                    .replace("{page}", &number.to_string())
                                    .replace("{pages}", &total.to_string());
                                let edge = PageEdge {
                                    alignment,
                                    top,
                                    margin_points,
                                };
                                body.push_str(&edge.stamp(page, &style.fragment(&text)?)?);
                            }
                        }
                        Ok(body)
                    },
                )
            }

            PageFinishing::PageNumbers {
                start,
                format,
                prefix,
                suffix,
                style,
                edge,
            } => {
                if start == 0 || prefix.len() + suffix.len() > 1000 {
                    return Err(PdfError::InvalidInput(
                        "Choose a positive starting number and shorter text around it",
                    ));
                }
                apply(
                    &operation,
                    input,
                    ranges,
                    browser,
                    destination,
                    "",
                    |page, _, index, _| {
                        let number = start.checked_add(index).ok_or(PdfError::InvalidInput(
                            "Page numbering exceeds the supported range",
                        ))?;
                        let label = format.label(number)?;
                        edge.stamp(page, &style.fragment(&format!("{prefix}{label}{suffix}"))?)
                    },
                )
            }

            PageFinishing::ImageWatermark { image, placement } => {
                placement.validate()?;
                operation.check_active()?;
                let data = image_data_uri(&image)?;
                let template =
                    format!(r#"<template id="watermark"><img src="{data}" alt=""></template>"#);
                apply(
                    &operation,
                    input,
                    ranges,
                    browser,
                    destination,
                    &template,
                    |page, _, _, _| {
                        let width = page.visible[2] * image.width_fraction;
                        Ok(placement.stamp(page, &format!(r#"<img class="watermark-image" style="display:block;width:{width:.6}pt;height:auto" alt="">"#)))
                    },
                )
            }

            PageFinishing::TextWatermark { text, placement } => {
                placement.validate()?;
                let fragment = text_fragment(&text)?;
                apply(
                    &operation,
                    input,
                    ranges,
                    browser,
                    destination,
                    "",
                    |page, _, _, _| Ok(placement.stamp(page, &fragment)),
                )
            }
        }
    }
}

fn apply(
    operation: &Operation<'_>,
    input: &Path,
    ranges: Option<&[RangeInclusive<u32>]>,
    browser: &Path,
    destination: &Path,
    template: &str,
    content: impl Fn(&OverlayPage, u32, u32, u32) -> Result<String, PdfError>,
) -> Result<PdfResult, PdfError> {
    let output = StagedOutput::new(destination)?;
    let (source, total) = operation.prepare_edit(input, &output)?;
    let ranges = ranges
        .map(|ranges| normalized_ranges(ranges, total))
        .transpose()?
        .unwrap_or_else(|| vec![(1, total)]);
    let count: u64 = ranges
        .iter()
        .map(|(start, end)| u64::from(end - start) + 1)
        .sum();
    if count > u64::from(MAX_PAGES) {
        return Err(PdfError::InvalidInput(
            "Choose up to 200 pages per finishing job",
        ));
    }
    let document = PageObjects::read(operation, &source, total)?;
    let mut html = String::from(
        r#"<!doctype html><html><head><meta charset="utf-8">
      <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
      <style>html,body{margin:0;padding:0}section{position:relative}
      .stamp{position:absolute;width:max-content}section+section{break-before:page}
      "#,
    );
    let mut body = String::new();
    let mut patched = Vec::new();
    let mut index = 0;
    for (start, end) in &ranges {
        for number in *start..=*end {
            operation.check_active()?;
            let page = document.overlay(number)?;
            let (width, height) = (page.width, page.height);
            if ![width, height]
                .into_iter()
                .all(|size| (3.0..=3456.0).contains(&size))
            {
                return Err(PdfError::InvalidInput(
                    "Finishing supports PDF pages from 3 to 3,456 points per side",
                ));
            }
            let fragment = content(&page, number, index, total)?;
            let [left, top, visible_width, visible_height] = page.visible;
            write!(
                html,
                "@page sheet{number}{{size:{width:.6}pt {height:.6}pt;margin:0}}"
            )
            .expect("writing a string");
            write!(
                body,
                r#"<section style="page:sheet{number};width:{width:.6}pt;height:{height_offset:.6}pt"
                    data-left="{left}" data-top="{top}" data-width="{visible_width}" data-height="{visible_height}" data-page="{number}">{fragment}</section>"#,
                height_offset = height - SHEET_TRACK_GAP,
            ).expect("writing a string");
            if page.needs_trim_patch {
                patched.push((number, page.media_box, page.trim_box));
            }
            index += 1;
        }
    }
    html.push_str("</style></head><body>");
    html.push_str(template);
    html.push_str(&body);
    html.push_str("</body></html>");
    let directory = output
        .path()
        .parent()
        .expect("staged output has a directory");
    let stamp = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
    let profile = tempfile::Builder::new()
        .prefix("bytecraft-browser-")
        .tempdir()?;
    chromium::render(
        operation,
        browser,
        profile.path(),
        &html,
        include_str!("finish_layout.js"),
        None,
        &stamp,
    )?;
    operation.validate_pages(&stamp, index)?;

    let full_page = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
    let composite = tempfile::NamedTempFile::new_in(directory)?.into_temp_path();
    let (base, target) = if patched.is_empty() {
        (source.as_ref(), output.path())
    } else {
        patch_trim_boxes(
            operation,
            &source,
            total,
            patched
                .iter()
                .map(|(number, media, _)| (*number, Some(*media))),
            &full_page,
        )?;
        (full_page.as_ref(), composite.as_ref())
    };
    let selection = format!("--to={}", format_ranges(&ranges));
    operation.expect_success([
        qpdf_path(base)?,
        OsStr::new("--overlay"),
        qpdf_path(&stamp)?,
        OsStr::new(&selection),
        OsStr::new("--"),
        qpdf_path(target)?,
    ])?;
    if !patched.is_empty() {
        patch_trim_boxes(
            operation,
            &composite,
            total,
            patched.into_iter().map(|(number, _, trim)| (number, trim)),
            output.path(),
        )?;
    }
    operation.publish(output, total)
}
