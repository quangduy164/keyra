//! All Direct2D objects stay on the launcher thread. Geometry is in DIPs;
//! colors here are RGB, unlike the COLORREFs used by Win32 controls.
use crate::ui::Icon;
use std::cell::RefCell;
use windows::{
    Win32::Graphics::{
        Direct2D::{Common::*, *},
        DirectWrite::*,
        Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        Gdi::HDC,
    },
    core::{Result, w},
};
use windows_numerics::Vector2;

pub type Box2 = [f32; 4];
pub const LEFT: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_LEADING;
pub const RIGHT: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_TRAILING;
pub const CENTER: DWRITE_TEXT_ALIGNMENT = DWRITE_TEXT_ALIGNMENT_CENTER;
#[derive(Clone, Copy)]
pub enum Type {
    Body,
    Strong,
    Small,
    Action,
}

fn rgb(v: u32) -> D2D1_COLOR_F {
    let [b, g, r, _] = v.to_le_bytes();
    D2D1_COLOR_F {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a: 1.,
    }
}
fn rect([left, top, w, h]: Box2) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right: left + w,
        bottom: top + h,
    }
}
fn rounded(b: Box2, r: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: rect(b),
        radiusX: r,
        radiusY: r,
    }
}
fn inter(dw: &IDWriteFactory5) -> Result<IDWriteFontCollection1> {
    // Static font data outlives the isolated factory and all text layouts.
    unsafe {
        let loader = dw.CreateInMemoryFontFileLoader()?;
        dw.RegisterFontFileLoader(&loader)?;
        let builder = dw.CreateFontSetBuilder()?;
        for bytes in [
            include_bytes!("../../assets/inter/Inter-Regular.ttf").as_slice(),
            include_bytes!("../../assets/inter/Inter-SemiBold.ttf").as_slice(),
        ] {
            let file = loader.CreateInMemoryFontFileReference(
                dw,
                bytes.as_ptr().cast(),
                bytes.len() as u32,
                None,
            )?;
            builder.AddFontFile(&file)?;
        }
        dw.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)
    }
}

const PIXEL: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT {
    format: DXGI_FORMAT_B8G8R8A8_UNORM,
    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
};
pub struct Canvas {
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    formats: [IDWriteTextFormat; 4],
    _factory: IDWriteFactory5,
}
thread_local! {static CACHE:RefCell<Option<Canvas>>=const{RefCell::new(None)};}

pub fn release() {
    CACHE.with_borrow_mut(|slot| *slot = None);
}

pub fn paint(
    dc: windows_sys::Win32::Graphics::Gdi::HDC,
    r: windows_sys::Win32::Foundation::RECT,
    scale: f32,
    draw: impl FnOnce(&Canvas),
) -> Result<()> {
    CACHE.with_borrow_mut(|slot| {
        if slot.is_none() {
            *slot = Some(Canvas::new()?)
        }
        let c = slot.as_ref().unwrap();
        let bounds = windows::Win32::Foundation::RECT {
            left: r.left,
            top: r.top,
            right: r.right,
            bottom: r.bottom,
        };
        // The caller owns the paint DC until EndDraw; no DC is used between frames.
        unsafe {
            c.target.BindDC(HDC(dc), &bounds)?;
            c.target.SetDpi(scale * 96., scale * 96.);
            c.target.BeginDraw();
            draw(c);
            let result = c.target.EndDraw(None, None);
            if result.is_err() {
                *slot = None
            }
            result
        }
    })
}
impl Canvas {
    fn new() -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    alphaMode: D2D1_ALPHA_MODE_IGNORE,
                    ..PIXEL
                },
                ..Default::default()
            })?;
            let brush = target.CreateSolidColorBrush(&rgb(0), None)?;
            let dw: IDWriteFactory5 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_ISOLATED)?;
            let fonts = inter(&dw).ok();
            let format = |size, weight| -> Result<IDWriteTextFormat> {
                let f = dw.CreateTextFormat(
                    if fonts.is_some() {
                        w!("Inter")
                    } else {
                        w!("Segoe UI")
                    },
                    fonts.as_deref(),
                    weight,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("vi-VN"),
                )?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                let ellipsis = dw.CreateEllipsisTrimmingSign(&f)?;
                f.SetTrimming(
                    &DWRITE_TRIMMING {
                        granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                        ..Default::default()
                    },
                    &ellipsis,
                )?;
                Ok(f)
            };
            let formats = [
                format(14., DWRITE_FONT_WEIGHT_NORMAL)?,
                format(14., DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                format(12., DWRITE_FONT_WEIGHT_NORMAL)?,
                format(13., DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            ];
            Ok(Self {
                target,
                brush,
                formats,
                _factory: dw,
            })
        }
    }
    fn ink(&self, color: u32) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&rgb(color)) };
        &self.brush
    }
    pub fn clear(&self, color: u32) {
        unsafe { self.target.Clear(Some(&rgb(color))) }
    }
    pub fn fill(&self, b: Box2, r: f32, color: u32) {
        unsafe {
            self.target
                .FillRoundedRectangle(&rounded(b, r), self.ink(color))
        }
    }
    pub fn outline(&self, b: Box2, r: f32, color: u32) {
        unsafe {
            self.target
                .DrawRoundedRectangle(&rounded(b, r), self.ink(color), 1., None)
        }
    }
    pub fn line(&self, [x, y]: [f32; 2], [u, v]: [f32; 2], color: u32, width: f32) {
        unsafe {
            self.target.DrawLine(
                Vector2 { X: x, Y: y },
                Vector2 { X: u, Y: v },
                self.ink(color),
                width,
                None,
            )
        }
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, color: u32) {
        unsafe {
            self.target.DrawEllipse(
                &D2D1_ELLIPSE {
                    point: Vector2 { X: x, Y: y },
                    radiusX: r,
                    radiusY: r,
                },
                self.ink(color),
                1.55,
                None,
            )
        }
    }
    pub fn text(&self, text: &str, b: Box2, style: Type, color: u32, align: DWRITE_TEXT_ALIGNMENT) {
        let f = &self.formats[style as usize];
        let chars: Vec<_> = text.encode_utf16().collect();
        unsafe {
            let _ = f.SetTextAlignment(align);
            self.target.DrawText(
                &chars,
                f,
                &rect(b),
                self.ink(color),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    pub fn icon(&self, icon: &Icon, x: f32, y: f32, scale: f32) {
        let n = icon.side;
        unsafe {
            let Ok(bitmap) = self.target.CreateBitmap(
                D2D_SIZE_U {
                    width: n,
                    height: n,
                },
                Some(icon.pixels.as_ptr().cast()),
                4 * n,
                &D2D1_BITMAP_PROPERTIES {
                    pixelFormat: PIXEL,
                    dpiX: 96.,
                    dpiY: 96.,
                },
            ) else {
                return;
            };
            let side = n as f32 / scale;
            let origin = |p: f32| ((p - side / 2.) * scale).round() / scale;
            self.target.DrawBitmap(
                &bitmap,
                Some(&rect([origin(x), origin(y), side, side])),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
            );
        }
    }
}
