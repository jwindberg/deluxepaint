//! File ▸ Print: the picture, fitted to the page and centered, through each
//! system's own print dialog. On Linux that is the desktop's print portal
//! (`org.freedesktop.portal.Print`), which shows the desktop's dialog and
//! prints a PDF made here; on a Mac, `NSPrintOperation`; on Windows, the
//! common Print dialog and GDI.

use crate::dp::Dp;

/// The picture to print: its size and its colors as RGB bytes.
pub struct Page {
    pub w: usize,
    pub h: usize,
    pub rgb: Vec<u8>,
    pub title: String,
}

impl Dp {
    /// File ▸ Print.
    pub fn print(&mut self) {
        let colors = self.display_colors();
        let rgb = self
            .canvas
            .pixels
            .iter()
            .flat_map(|&p| {
                let c = colors[p as usize];
                [(c >> 16) as u8, (c >> 8) as u8, c as u8]
            })
            .collect();
        let page = Page {
            w: self.canvas.w as usize,
            h: self.canvas.h as usize,
            rgb,
            title: self.doc_name(),
        };
        if let Err(e) = system::print(&page) {
            self.message(" Couldn't print:", &e);
        }
    }

    /// File ▸ Page Setup (on a Mac, where apps have one): paper size and
    /// orientation for the next print.
    pub fn page_setup(&mut self) {
        #[cfg(target_os = "macos")]
        system::page_setup();
    }
}

/// The picture scaled up by whole pixels (so it stays sharp wherever the
/// printer smooths it) to about `target` pixels on its longer side.
#[allow(dead_code)]
fn enlarged(page: &Page, target: usize) -> (usize, usize, Vec<u8>) {
    let k = (target / page.w.max(page.h).max(1)).max(1);
    let (w, h) = (page.w * k, page.h * k);
    let mut out = Vec::with_capacity(w * h * 3);
    for y in 0..h {
        let row = &page.rgb[(y / k) * page.w * 3..(y / k + 1) * page.w * 3];
        for x in 0..w {
            out.extend_from_slice(&row[(x / k) * 3..(x / k) * 3 + 3]);
        }
    }
    (w, h, out)
}

/// A one-page PDF of the picture, fitted within the margins of a page
/// `page_w` × `page_h` points and centered, its pixels kept square and
/// sharp.
#[cfg(any(target_os = "linux", test))]
pub fn pdf(page: &Page, page_w: f64, page_h: f64, margin: [f64; 4]) -> Vec<u8> {
    let [top, bottom, left, right] = margin;
    let (aw, ah) = (page_w - left - right, page_h - top - bottom);
    let s = (aw / page.w as f64).min(ah / page.h as f64);
    let (iw, ih) = (page.w as f64 * s, page.h as f64 * s);
    let (x, y) = (left + (aw - iw) / 2.0, bottom + (ah - ih) / 2.0);
    let image = miniz_oxide::deflate::compress_to_vec_zlib(&page.rgb, 6);
    let content = format!("q {iw:.3} 0 0 {ih:.3} {x:.3} {y:.3} cm /Im0 Do Q\n");

    let mut out: Vec<u8> = b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut offsets = Vec::new();
    let mut object = |out: &mut Vec<u8>, head: String, stream: Option<&[u8]>| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{head}\n", offsets.len()).as_bytes());
        if let Some(data) = stream {
            out.extend_from_slice(b"stream\n");
            out.extend_from_slice(data);
            out.extend_from_slice(b"\nendstream\n");
        }
        out.extend_from_slice(b"endobj\n");
    };
    object(&mut out, "<< /Type /Catalog /Pages 2 0 R >>".into(), None);
    object(&mut out, "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(), None);
    object(
        &mut out,
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.3} {page_h:.3}] \
             /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>"
        ),
        None,
    );
    object(
        &mut out,
        format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB \
             /BitsPerComponent 8 /Interpolate false /Filter /FlateDecode /Length {} >>",
            page.w,
            page.h,
            image.len()
        ),
        Some(&image),
    );
    object(&mut out, format!("<< /Length {} >>", content.len()), Some(content.as_bytes()));
    let xref = out.len();
    out.extend_from_slice(format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes());
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", offsets.len() + 1).as_bytes(),
    );
    out
}

#[cfg(target_os = "linux")]
mod system {
    use std::collections::HashMap;

    use zbus::blocking::{Connection, Proxy};
    use zbus::zvariant::{Fd, OwnedValue, Value};

    use super::Page;

    const MM: f64 = 72.0 / 25.4;

    type Dict = HashMap<String, OwnedValue>;

    fn num(d: &Dict, k: &str) -> Option<f64> {
        d.get(k).and_then(|v| f64::try_from(v).ok())
    }

    /// Calls a portal method that answers with a Request's Response
    /// signal, and waits for it: the response code (0 for done, 1 for
    /// cancelled) and its results.
    fn request(
        conn: &Connection,
        token: &str,
        call: impl FnOnce(&Proxy) -> zbus::Result<zbus::message::Message>,
    ) -> zbus::Result<(u32, Dict)> {
        let sender = conn.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
        let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
        let req = Proxy::new(conn, "org.freedesktop.portal.Desktop", path, "org.freedesktop.portal.Request")?;
        let mut responses = req.receive_signal("Response")?;
        let portal = Proxy::new(
            conn,
            "org.freedesktop.portal.Desktop",
            "/org/freedesktop/portal/desktop",
            "org.freedesktop.portal.Print",
        )?;
        call(&portal)?;
        let msg = responses.next().ok_or_else(|| zbus::Error::Failure("no answer".into()))?;
        msg.body().deserialize()
    }

    pub fn print(page: &Page) -> Result<(), String> {
        let unavailable = |e: zbus::Error| {
            format!("the desktop's print service (xdg-desktop-portal) didn't answer: {e}")
        };
        let conn = Connection::session().map_err(unavailable)?;
        let token = format!("deluxepaint_print_{}", std::process::id());
        let mut options: HashMap<&str, Value> = HashMap::new();
        options.insert("handle_token", Value::from(token.as_str()));
        let empty: HashMap<&str, Value> = HashMap::new();
        let (code, results) = request(&conn, &token, |p| {
            p.call_method("PreparePrint", &("", page.title.as_str(), &empty, &empty, &options))
        })
        .map_err(unavailable)?;
        if code != 0 {
            return Ok(()); // cancelled
        }
        let setup: Dict = results
            .get("page-setup")
            .and_then(|v| v.try_clone().ok())
            .and_then(|v| Dict::try_from(v).ok())
            .unwrap_or_default();
        let print_token: u32 = results.get("token").and_then(|v| u32::try_from(v).ok()).unwrap_or(0);

        // The page in points: A4 unless the dialog says otherwise.
        let (mut pw, mut ph) = (
            num(&setup, "Width").unwrap_or(210.0) * MM,
            num(&setup, "Height").unwrap_or(297.0) * MM,
        );
        let landscape = setup
            .get("Orientation")
            .and_then(|v| <&str>::try_from(v).ok().map(str::to_owned))
            .is_some_and(|o| o.contains("landscape"));
        if landscape {
            std::mem::swap(&mut pw, &mut ph);
        }
        let m = |k: &str| num(&setup, k).unwrap_or(6.35) * MM;
        let pdf = super::pdf(page, pw, ph, [m("MarginTop"), m("MarginBottom"), m("MarginLeft"), m("MarginRight")]);

        let path = std::env::temp_dir().join(format!("deluxepaint-print-{}.pdf", std::process::id()));
        std::fs::write(&path, pdf).map_err(|e| e.to_string())?;
        let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        let _ = std::fs::remove_file(&path);
        let token2 = format!("deluxepaint_job_{}", std::process::id());
        let mut options: HashMap<&str, Value> = HashMap::new();
        options.insert("handle_token", Value::from(token2.as_str()));
        options.insert("token", Value::from(print_token));
        let fd = Fd::from(&file);
        request(&conn, &token2, |p| p.call_method("Print", &("", page.title.as_str(), fd, &options)))
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[cfg(target_os = "macos")]
mod system {
    use objc2::rc::Retained;
    use objc2::{AnyThread, MainThreadMarker};
    use std::sync::atomic::{AtomicBool, Ordering};

    use objc2_app_kit::{
        NSImage, NSImageScaling, NSImageView, NSPageLayout, NSPaperOrientation, NSPrintInfo, NSPrintOperation,
        NSPrintPanelOptions, NSPrintingPaginationMode,
    };
    use objc2_foundation::{NSCopying, NSData, NSPoint, NSRect, NSSize, NSString};

    use super::Page;

    /// Whether the user has chosen a page in Page Setup: until then each
    /// print turns the page to fit the picture's shape.
    static CHOSEN: AtomicBool = AtomicBool::new(false);

    pub fn page_setup() {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let info = NSPrintInfo::sharedPrintInfo();
        // runModal returns NSModalResponseOK (1) for OK.
        if NSPageLayout::pageLayout(mtm).runModalWithPrintInfo(&info) == 1 {
            CHOSEN.store(true, Ordering::Relaxed);
        }
    }

    pub fn print(page: &Page) -> Result<(), String> {
        let mtm = MainThreadMarker::new().ok_or("not on the main thread")?;
        // Enlarged by whole pixels so the view's smoothing doesn't blur them.
        let (w, h, rgb) = super::enlarged(page, 3000);
        let png = png_bytes(w, h, &rgb)?;
        {
            let data = NSData::with_bytes(&png);
            let image: Retained<NSImage> =
                NSImage::initWithData(NSImage::alloc(), &data).ok_or("the picture couldn't be made into an image")?;
            let shared = NSPrintInfo::sharedPrintInfo();
            if !CHOSEN.load(Ordering::Relaxed) {
                shared.setOrientation(if page.w > page.h {
                    NSPaperOrientation::Landscape
                } else {
                    NSPaperOrientation::Portrait
                });
            }
            let info = shared.copy();
            info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
            info.setVerticalPagination(NSPrintingPaginationMode::Fit);
            info.setHorizontallyCentered(true);
            info.setVerticallyCentered(true);
            // The view is big enough to fill the printable part of the
            // page either way round: Fit pagination shrinks it to the page
            // the user picks in the print panel.
            let area = info.imageablePageBounds();
            let side = area.size.width.max(area.size.height);
            let s = side / page.w.max(page.h) as f64;
            let size = NSSize::new(page.w as f64 * s, page.h as f64 * s);
            image.setSize(size);
            let view = NSImageView::imageViewWithImage(&image, mtm);
            view.setFrame(NSRect::new(NSPoint::new(0.0, 0.0), size));
            view.setImageScaling(NSImageScaling::ScaleProportionallyUpOrDown);
            let op = NSPrintOperation::printOperationWithView_printInfo(&view, &info);
            op.setJobTitle(Some(&NSString::from_str(&page.title)));
            // Paper size and orientation in the panel itself, besides
            // copies and preview.
            let panel = op.printPanel();
            panel.setOptions(
                panel.options()
                    | NSPrintPanelOptions::ShowsCopies
                    | NSPrintPanelOptions::ShowsPaperSize
                    | NSPrintPanelOptions::ShowsOrientation
                    | NSPrintPanelOptions::ShowsScaling
                    | NSPrintPanelOptions::ShowsPreview,
            );
            op.runOperation();
        }
        Ok(())
    }

    fn png_bytes(w: usize, h: usize, rgb: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        let mut e = png::Encoder::new(&mut out, w as u32, h as u32);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        let mut wr = e.write_header().map_err(|e| e.to_string())?;
        wr.write_image_data(rgb).map_err(|e| e.to_string())?;
        wr.finish().map_err(|e| e.to_string())?;
        Ok(out)
    }
}

#[cfg(windows)]
mod system {
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, COLORONCOLOR, DIB_RGB_COLORS, DeleteDC, GetDeviceCaps, HORZRES,
        SRCCOPY, SetStretchBltMode, StretchDIBits, VERTRES,
    };
    use windows_sys::Win32::Storage::Xps::{DOCINFOW, EndDoc, EndPage, StartDocW, StartPage};
    use windows_sys::Win32::UI::Controls::Dialogs::{PD_NOPAGENUMS, PD_NOSELECTION, PD_RETURNDC, PRINTDLGW, PrintDlgW};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;

    use super::Page;

    pub fn print(page: &Page) -> Result<(), String> {
        unsafe {
            let mut pd: PRINTDLGW = std::mem::zeroed();
            pd.lStructSize = std::mem::size_of::<PRINTDLGW>() as u32;
            pd.hwndOwner = GetActiveWindow();
            pd.Flags = PD_RETURNDC | PD_NOPAGENUMS | PD_NOSELECTION;
            pd.nCopies = 1;
            if PrintDlgW(&mut pd) == 0 || pd.hDC.is_null() {
                return Ok(()); // cancelled
            }
            let dc = pd.hDC;
            let (pw, ph) = (GetDeviceCaps(dc, HORZRES as _), GetDeviceCaps(dc, VERTRES as _));
            let s = (pw as f64 / page.w as f64).min(ph as f64 / page.h as f64);
            let (iw, ih) = ((page.w as f64 * s) as i32, (page.h as f64 * s) as i32);
            let (x, y) = ((pw - iw) / 2, (ph - ih) / 2);

            // Rows of BGR, each padded to four bytes, top row first.
            let stride = (page.w * 3 + 3) & !3;
            let mut bits = vec![0u8; stride * page.h];
            for row in 0..page.h {
                for col in 0..page.w {
                    let s = (row * page.w + col) * 3;
                    let d = row * stride + col * 3;
                    bits[d] = page.rgb[s + 2];
                    bits[d + 1] = page.rgb[s + 1];
                    bits[d + 2] = page.rgb[s];
                }
            }
            let mut bmi: BITMAPINFO = std::mem::zeroed();
            bmi.bmiHeader = BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: page.w as i32,
                biHeight: -(page.h as i32),
                biPlanes: 1,
                biBitCount: 24,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };

            let title: Vec<u16> = page.title.encode_utf16().chain(Some(0)).collect();
            let doc = DOCINFOW {
                cbSize: std::mem::size_of::<DOCINFOW>() as i32,
                lpszDocName: title.as_ptr(),
                ..std::mem::zeroed()
            };
            let mut result = Ok(());
            if StartDocW(dc, &doc) > 0 {
                StartPage(dc);
                SetStretchBltMode(dc, COLORONCOLOR);
                StretchDIBits(
                    dc,
                    x,
                    y,
                    iw,
                    ih,
                    0,
                    0,
                    page.w as i32,
                    page.h as i32,
                    bits.as_ptr().cast(),
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                EndPage(dc);
                EndDoc(dc);
            } else {
                result = Err("the printer didn't start the job".into());
            }
            DeleteDC(dc);
            result
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod system {
    pub fn print(_: &super::Page) -> Result<(), String> {
        Err("printing isn't supported on this system".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pdf_holds_the_picture() {
        let page = super::Page { w: 3, h: 2, rgb: vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 128, 128, 128], title: "t".into() };
        let pdf = super::pdf(&page, 595.0, 842.0, [18.0; 4]);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("/Width 3 /Height 2"));
        assert!(text.trim_end().ends_with("%%EOF"));
        if let Ok(out) = std::env::var("DP_PDF_OUT") {
            std::fs::write(out, pdf).unwrap();
        }
    }
}
