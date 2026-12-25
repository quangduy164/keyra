//! Native drawing primitives shared by the launcher and overlays. COLORREF is BGR.
use crate::{search::Item, wide};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::Gdi::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
pub const BG: u32 = 0xffffff;
pub const FG: u32 = 0x2b2120;
pub const MUTED: u32 = 0x70605c;
pub const ACCENT: u32 = 0xc46219;
pub const ACTIVE: u32 = 0xfff4ed;
pub const GREEN: u32 = 0x6b9826;
pub const LINE: u32 = 0xeee6e5;
pub const KEY: u32 = 0xfaf6f5;
pub const BORDER: u32 = 0xd8cbc8;
pub const DANGER: u32 = 0x3623b4;
pub const DANGER_BG: u32 = 0xf1f0ff;
pub const MINT: u32 = 0xc9e695;

// Private GDI fonts: Windows copies the bytes and releases them on process exit.
pub fn load_inter() {
    static LOAD: std::sync::Once = std::sync::Once::new();
    LOAD.call_once(|| {
        for data in [
            include_bytes!("../assets/inter/Inter-Regular.ttf").as_slice(),
            include_bytes!("../assets/inter/Inter-SemiBold.ttf").as_slice(),
        ] {
            let mut count = 0;
            unsafe {
                AddFontMemResourceEx(
                    data.as_ptr().cast(),
                    data.len() as u32,
                    std::ptr::null(),
                    &raw mut count,
                );
            }
        }
    });
}

pub fn symbol(size: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            400,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            windows_sys::core::w!("Segoe MDL2 Assets"),
        )
    }
}

pub fn font(size: i32, weight: i32) -> HFONT {
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            if weight >= 600 {
                windows_sys::core::w!("Inter SemiBold")
            } else {
                windows_sys::core::w!("Inter")
            },
        )
    }
}

pub fn rounded(dc: HDC, r: RECT, radius: i32, fill: u32, edge: u32) {
    unsafe {
        let prev = SelectObject(dc, GetStockObject(DC_BRUSH));
        let pen = SelectObject(dc, GetStockObject(DC_PEN));
        let old = SetDCBrushColor(dc, fill);
        let old_pen = SetDCPenColor(dc, edge);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
        SetDCPenColor(dc, old_pen);
        SetDCBrushColor(dc, old);
        SelectObject(dc, pen);
        SelectObject(dc, prev);
    }
}

// Only ready-to-blit pixels cross from the COM worker to the UI thread.
use windows::Win32::Graphics::Imaging::*;
use windows::core::PCWSTR;

pub struct Icon {
    side: i32,
    normal: Vec<u8>,
    selected: Vec<u8>,
}

impl Icon {
    pub fn draw(&self, dc: HDC, r: RECT, selected: bool) {
        let n = self.side;
        let bits = if selected {
            &self.selected
        } else {
            &self.normal
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: n,
                biHeight: -n,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        // Top-down BGRA, already at the target DPI. No GDI stretch.
        unsafe {
            SetDIBitsToDevice(
                dc,
                r.left + (r.right - r.left - n) / 2,
                r.top + (r.bottom - r.top - n) / 2,
                n as u32,
                n as u32,
                0,
                0,
                0,
                n as u32,
                bits.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
        }
    }

    pub fn key(item: &Item, side: u32) -> String {
        let id = if item.app {
            &item.target
        } else {
            &Self::extension(item)
        };
        format!("{side}:{id}")
    }

    fn extension(item: &Item) -> String {
        format!(
            ".{}",
            std::path::Path::new(&item.name)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase()
        )
    }

    fn package_logo(factory: &IWICImagingFactory, item: &Item) -> Option<IWICBitmapSource> {
        let path = item.logo.as_ref()?;
        let stem = path.file_stem()?.to_str()?;
        for variant in ["lightunplated", "unplated"] {
            for size in [96, 64, 48, 256, 32] {
                let file =
                    path.with_file_name(format!("{stem}.targetsize-{size}_altform-{variant}.png"));
                if !file.is_file() {
                    continue;
                }
                unsafe {
                    let decoder = factory
                        .CreateDecoderFromFilename(
                            PCWSTR(wide(file.to_str()?).as_ptr()),
                            None,
                            windows::Win32::Foundation::GENERIC_READ,
                            WICDecodeMetadataCacheOnLoad,
                        )
                        .ok()?;
                    let frame = decoder.GetFrame(0).ok()?;
                    return WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &frame).ok();
                }
            }
        }
        None
    }

    fn shell_image(factory: &IWICImagingFactory, item: &Item) -> Option<IWICBitmapSource> {
        use windows::Win32::{
            Foundation::SIZE,
            UI::Shell::{
                IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK,
                SIIGBF_ICONONLY,
            },
        };
        if !item.app {
            return None;
        }
        unsafe {
            let shell: IShellItemImageFactory =
                SHCreateItemFromParsingName(PCWSTR(wide(&item.target).as_ptr()), None).ok()?;
            let bitmap = shell
                .GetImage(
                    SIZE { cx: 96, cy: 96 },
                    SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
                )
                .ok()?;
            let image = factory.CreateBitmapFromHBITMAP(
                bitmap,
                Default::default(),
                WICBitmapUsePremultipliedAlpha,
            );
            DeleteObject(bitmap.0);
            WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &image.ok()?).ok()
        }
    }

    pub fn load(item: &Item, side: u32) -> Option<Self> {
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
        if side == 0 {
            return None;
        }
        let factory: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .ok()?;
        let render = |image| Self::render(&factory, image, side);
        Self::package_logo(&factory, item)
            .and_then(render)
            .or_else(|| Self::shell_image(&factory, item).and_then(render))
            .or_else(|| Self::fallback(&factory, item).and_then(render))
    }

    fn render(factory: &IWICImagingFactory, image: IWICBitmapSource, side: u32) -> Option<Self> {
        let (mut width, mut height) = (0, 0);
        unsafe {
            image.GetSize(&mut width, &mut height).ok()?;
            if width == 0 || width != height {
                return None;
            }
            let n = side.min(width);
            let scaler = factory.CreateBitmapScaler().ok()?;
            scaler
                .Initialize(&image, n, n, WICBitmapInterpolationModeFant)
                .ok()?;
            let mut pixels = vec![0; (n * n * 4) as usize];
            scaler
                .CopyPixels(std::ptr::null(), n * 4, &mut pixels)
                .ok()?;
            if pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
                return None;
            }
            let mut selected = pixels.clone();
            composite(&mut selected, ACTIVE);
            composite(&mut pixels, BG);
            Some(Self {
                side: n as i32,
                normal: pixels,
                selected,
            })
        }
    }

    fn fallback(factory: &IWICImagingFactory, item: &Item) -> Option<IWICBitmapSource> {
        use windows_sys::Win32::{
            Storage::FileSystem::FILE_ATTRIBUTE_NORMAL, System::Com::CoTaskMemFree,
        };
        unsafe {
            let mut info = SHFILEINFOW::default();
            let size = size_of::<SHFILEINFOW>() as u32;
            if item.app {
                let mut pidl = std::ptr::null_mut();
                if SHParseDisplayName(
                    wide(&item.target).as_ptr(),
                    std::ptr::null_mut(),
                    &mut pidl,
                    0,
                    std::ptr::null_mut(),
                ) >= 0
                    && !pidl.is_null()
                {
                    SHGetFileInfoW(pidl.cast(), 0, &mut info, size, SHGFI_ICON | SHGFI_PIDL);
                    CoTaskMemFree(pidl.cast());
                }
                if info.hIcon.is_null()
                    && let Some(exe) = &item.executable
                {
                    SHGetFileInfoW(wide(exe).as_ptr(), 0, &mut info, size, SHGFI_ICON);
                }
            } else {
                SHGetFileInfoW(
                    wide(&Self::extension(item)).as_ptr(),
                    FILE_ATTRIBUTE_NORMAL,
                    &mut info,
                    size,
                    SHGFI_ICON | SHGFI_USEFILEATTRIBUTES,
                );
            }
            if info.hIcon.is_null() {
                None
            } else {
                let bitmap = factory.CreateBitmapFromHICON(
                    windows::Win32::UI::WindowsAndMessaging::HICON(info.hIcon),
                );
                DestroyIcon(info.hIcon);
                WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &bitmap.ok()?).ok()
            }
        }
    }
}

// WIC supplies premultiplied BGRA; COLORREF stores red in the low byte.
fn composite(pixels: &mut [u8], color: u32) {
    let [r, g, b, _] = color.to_le_bytes();
    for p in pixels.as_chunks_mut::<4>().0 {
        let inv = 255 - u16::from(p[3]);
        for (dst, bg) in p[..3].iter_mut().zip([b, g, r]) {
            *dst = dst.saturating_add(((inv * u16::from(bg) + 127) / 255) as u8);
        }
        p[3] = 255;
    }
}
