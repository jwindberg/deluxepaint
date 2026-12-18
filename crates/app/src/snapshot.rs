//! A headless test harness: `DeluxePaint --snapshot out.png [script]
//! [WxH]` plays a script of mouse and key events into a fresh DeluxePaint
//! (an 800x600 picture in a window of WxH, 1024x720 by default) and writes
//! the window to a PNG.
//!
//! Script lines: `down X Y [B]`, `move X Y`, `up X Y [B]`, `click X Y [B]`,
//! `drag X0 Y0 X1 Y1 [B]`, `key C`, `fkey N`, `tick N`, `wheel DX DY`,
//! `cmd NAME`.

use crate::dp::{Dp, Format, Key, Why};
use crate::input;
use crate::menus::Cmd;
use crate::render;
use crate::screen::Screen;

fn cmd(name: &str) -> Option<Cmd> {
    Some(match name {
        "about" => Cmd::About,
        "textureon" => Cmd::TextureOn,
        "tospare" => Cmd::BrushToSpare,
        "swapspare" => Cmd::SwapSpareBrush,
        "morph" => Cmd::MorphToSpare,
        "framepal" => Cmd::FramePalette,
        "nomedia" => Cmd::Media(None),
        "chalk" => Cmd::Media(Some(0)),
        "felttip" => Cmd::Media(Some(1)),
        "oil" => Cmd::Media(Some(2)),
        "watercolor" => Cmd::Media(Some(3)),
        "framepalinfo" => Cmd::FramePaletteInfo,
        "textureinvert" => Cmd::TextureInvert,
        "choosefont" => Cmd::ChooseFont,
        "bold" => Cmd::FontBold,
        "italic" => Cmd::FontItalic,
        "underline" => Cmd::FontUnderline,
        "smooth" => Cmd::FontSmooth,
        "palette" => Cmd::Palette,
        "brushpal" => Cmd::UseBrushPalette,
        "flipx" => Cmd::FlipH,
        "rot90" => Cmd::Rot90,
        "double" => Cmd::Double,
        "cycle" => Cmd::Cycle,
        "coords" => Cmd::PrefCoords,
        "new640" => Cmd::New(1),
        "newdialog" => Cmd::NewPicture,
        "crop" => Cmd::CropToBrush,
        "selectall" => Cmd::SelectAll,
        "cut" => Cmd::Cut,
        "quit" => Cmd::Quit,
        "move" => Cmd::Move,
        "camera" => Cmd::CameraMove,
        "clear" => Cmd::Clear,
        "new1920" => Cmd::New(5),
        "depth8" => Cmd::Depth(8),
        "filltype" => Cmd::FillType,
        "stencil" => Cmd::StencilMake,
        "stencilshow" => Cmd::StencilShow,
        "stencilpaint" => Cmd::StencilPaint,
        "bgfix" => Cmd::BgFix,
        "lockfg" => Cmd::BgLockFg,
        "translucent" => Cmd::TranslucencyOn,
        "tint" => Cmd::Process(0),
        "value" => Cmd::Process(2),
        "aalow" => Cmd::AntiAlias(1),
        "aahigh" => Cmd::AntiAlias(2),
        "persp" => Cmd::PerspDo,
        "zoomin" => Cmd::ZoomIn,
        "zoomout" => Cmd::ZoomOut,
        "zoomfit" => Cmd::ZoomFit,
        "play" => Cmd::Play,
        "lighttable" => Cmd::LightTableOn,
        "ltsettings" => Cmd::LightTableSettings,
        "ltmerge" => Cmd::LightTableMerge,
        "animpanel" => Cmd::AnimPanel,
        "frames" => Cmd::FrameCount,
        "abpickup" => Cmd::AnimBrushPickup,
        "canvassize" => Cmd::CanvasSize,
        "scale" => Cmd::ScalePicture,
        "zoomactual" => Cmd::ZoomActual,
        "perspfill" => Cmd::PerspFill,
        "depth6" => Cmd::Depth(6),
        "depth2" => Cmd::Depth(2),
        "rgb" => Cmd::PicMode(true),
        "indexed" => Cmd::PicMode(false),

        "panel" => Cmd::TogglePanel,
        _ => return None,
    })
}

pub fn run(out: &str, script: &str, size: (i32, i32)) {
    let mut dp = Dp::new(Format::new(5), 800, 600);
    dp.mark_saved();
    dp.set_screen_size(size.0, size.1);
    let mut but = 0u8;
    for line in script.lines().flat_map(|l| l.split(';')) {
        let w: Vec<&str> = line.split_whitespace().collect();
        let n = |i: usize| w.get(i).and_then(|s| s.parse::<i32>().ok()).unwrap_or(0);
        match w.first().copied() {
            Some("down") => {
                but = if w.len() > 3 { n(3) as u8 } else { 1 };
                input::mouse(&mut dp, Why::Down, but, n(1), n(2));
            }
            Some("move") => input::mouse(&mut dp, Why::Moved, but, n(1), n(2)),
            Some("up") => {
                input::mouse(&mut dp, Why::Up, but, n(1), n(2));
                but = 0;
            }
            Some("click") => {
                let b = if w.len() > 3 { n(3) as u8 } else { 1 };
                input::mouse(&mut dp, Why::Moved, 0, n(1), n(2));
                input::mouse(&mut dp, Why::Down, b, n(1), n(2));
                input::mouse(&mut dp, Why::Up, b, n(1), n(2));
            }
            Some("drag") => {
                let b = if w.len() > 5 { n(5) as u8 } else { 1 };
                let (x0, y0, x1, y1) = (n(1), n(2), n(3), n(4));
                input::mouse(&mut dp, Why::Moved, 0, x0, y0);
                input::mouse(&mut dp, Why::Down, b, x0, y0);
                let steps = ((x1 - x0).abs().max((y1 - y0).abs()) / 2).max(1);
                for i in 1..=steps {
                    let x = x0 + (x1 - x0) * i / steps;
                    let y = y0 + (y1 - y0) * i / steps;
                    input::mouse(&mut dp, Why::Moved, b, x, y);
                }
                input::mouse(&mut dp, Why::Up, b, x1, y1);
            }
            // Text typed: the rest of the command (each `_` a space).
            Some("bs") => {
                for _ in 0..n(1).max(1) {
                    dp.key(Key::Backspace);
                }
            }
            Some("type") => {
                let s = w[1..].join(" ");
                for c in s.chars() {
                    dp.key(Key::Char(if c == '_' { ' ' } else { c }));
                }
            }
            // Fonts: from a folder only (fontdir; none of the system's,
            // so pictures don't depend on this machine), or the system's
            // as well (sysfonts); wait for them, then a font by family
            // name and size.
            Some("fontdir") => {
                dp.font_dirs.push(w[1].into());
                dp.font_catalog = crate::fonts::Catalog::find(dp.font_dirs.clone(), false);
            }
            Some("sysfonts") => dp.find_fonts(),
            Some("waitfonts") => {
                dp.font_catalog.wait();
                dp.font_req_poll();
            }
            Some("font") => {
                let fams = dp.font_catalog.wait();
                let name = w[1].replace('_', " ");
                let size: i32 = w.get(2).and_then(|s| s.parse().ok()).unwrap_or(16);
                if let Some(f) = fams.iter().find(|f| f.name.eq_ignore_ascii_case(&name)) {
                    let face = f.faces.iter().min_by_key(|x| (x.size - size).abs() + 1000 * i32::from(x.bold || x.italic)).unwrap();
                    dp.set_font(crate::fonts::FontChoice {
                        family: f.name.clone(),
                        kind: f.kind,
                        path: face.path.clone(),
                        index: face.index,
                        style: face.style.clone(),
                        size: if f.kind == crate::fonts::Kind::Amiga { face.size } else { size },
                        ..dp.font.choice.clone()
                    });
                } else {
                    eprintln!("no font {name}");
                }
            }
            Some("key") => {
                if let Some(c) = w.get(1).and_then(|s| s.chars().next()) {
                    dp.key(Key::Char(if *w.get(1).unwrap() == "space" {
                        ' '
                    } else {
                        c
                    }));
                }
            }
            Some("fkey") => dp.key(Key::F(n(1) as u8)),
            Some("return") => dp.key(Key::Return),
            Some("esc") => dp.key(Key::Esc),
            Some("tab") => dp.key(Key::Tab),
            Some("delete") => dp.key(Key::Delete),
            Some("spaceup") => dp.space_released(),
            // The pointer resting on a control: its tooltip.
            Some("hover") => {
                input::mouse(&mut dp, Why::Moved, 0, n(1), n(2));
                dp.tip_now();
            }
            // Carries out a save the loss warning let go (no dialogs).
            Some("savepending") => {
                let reqs = std::mem::take(&mut dp.requests);
                for r in reqs {
                    if matches!(r, crate::dp::Request::SavePending) {
                        crate::files::handle(&mut dp, r);
                    }
                }
            }
            Some("requests") => println!("requests: {:?} modified: {}", dp.requests, dp.modified()),
            Some("shift") => dp.shift = n(1) != 0,
            Some("alt") => dp.alt = n(1) != 0,
            Some("setframes") => dp.set_frame_count(n(1) as usize),
            Some("loadanbr") => crate::files::load_anim_brush(&mut dp, std::path::Path::new(w[1])),
            Some("abpick") => dp.start_anim_pickup(n(1) as usize),
            // The Move requester's settings: mv dist X Y Z, mv angle X Y Z,
            // mv count N, mv slow OUT IN, mv cyclic 0|1, mv cometo 0|1,
            // mv brush DIST ANGLE, mv record f|p|b, mv fade S E.
            Some("mv") => {
                let s = &mut dp.anim.mv.settings;
                let f = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                match w.get(1).copied() {
                    Some("dist") => s.spec.dist = [f(2), f(3), f(4)],
                    Some("angle") => s.spec.angle = [f(2), f(3), f(4)],
                    Some("count") => s.spec.count = f(2) as usize,
                    Some("slow") => (s.spec.slow_out, s.spec.slow_in) = (f(2) as usize, f(3) as usize),
                    Some("cyclic") => s.spec.cyclic = f(2) != 0.0,
                    Some("cometo") => s.come_to = f(2) != 0.0,
                    Some("brush") => (s.spec.dist_brush, s.spec.angle_brush) = (f(2) != 0.0, f(3) != 0.0),
                    Some("fade") => s.fade = [f(2) as u8, f(3) as u8],
                    Some("record") => {
                        s.record = match w.get(2).copied() {
                            Some("p") => crate::movereq::Record::InPlace,
                            Some("b") => crate::movereq::Record::Backward,
                            _ => crate::movereq::Record::Forward,
                        }
                    }
                    _ => {}
                }
            }
            Some("loadpic") => crate::files::load_picture(&mut dp, std::path::Path::new(w[1])),
            Some("newpic") => dp.new_picture(n(1), n(2)),
            // Runs the saves the lossy-format warning let through.
            Some("run") => {
                for r in std::mem::take(&mut dp.requests) {
                    if r == crate::dp::Request::SavePending {
                        crate::files::handle(&mut dp, r);
                    }
                }
            }
            Some("canvas") => dp.canvas_size_to(n(1), n(2)),
            // Preferences, from and to $XDG_CONFIG_HOME (point it away
            // from the real ones).
            Some("useprefs") => dp.apply_prefs(&crate::prefs::Prefs::load()),
            Some("saveprefs") => dp.save_prefs(Some(((900.0, 700.0), false))),
            Some("savepic") => crate::files::save_to(&mut dp, std::path::Path::new(w[1]), false),
            Some("saveanim") => crate::files::save_to(&mut dp, std::path::Path::new(w[1]), true),
            Some("dither") => dp.dither = n(1) != 0,
            Some("loadspare") => crate::files::load_spare(&mut dp, std::path::Path::new(w[1])),
            Some("cam") => {
                let s = &mut dp.anim.cam.settings;
                let f = |i: usize| w.get(i).and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
                match w.get(1).copied() {
                    Some("dist") => s.dist = [f(2), f(3), f(4)],
                    Some("count") => s.count = f(2) as usize,
                    Some("wrap") => s.wrap = f(2) != 0.0,
                    Some("cyclic") => s.cyclic = f(2) != 0.0,
                    Some("new") => dp.camera_make(crate::camera::Make::New),
                    Some("after") => dp.camera_make(crate::camera::Make::After),
                    _ => {}
                }
            }
            Some("movedraw") => dp.run_move(crate::movereq::Paint::Draw),
            Some("movetrails") => dp.run_move(crate::movereq::Paint::Trails),
            Some("fg") => dp.ps.fg = dp.slot_pixel(n(1) as usize),
            // `gradient` with no dither: a vertical gradient fill in bands.
            Some("tolerance") => dp.fill_tol = n(1).clamp(0, 48) as u8,
            Some("gradient") => {
                use dpaint_engine::filltype::{Dither, FillStyle, Gradient};
                dp.fill_type.style = FillStyle::Range(Gradient::Vertical);
                dp.fill_type.dither = if w.get(1) == Some(&"smooth") { Dither::Smooth } else { Dither::None };
            }
            Some("setcolor") => dp.set_color(n(1) as usize, u32::from_str_radix(w[2], 16).unwrap_or(0)),
            Some("goframe") => dp.go_frame((n(1) - 1).max(0) as usize),
            Some("library") => println!("library: {:?}", crate::library::folder(w[1])),
            Some("savepal") => crate::files::save_palette(&mut dp, std::path::Path::new(w[1])),
            Some("loadpal") => crate::files::load_palette(&mut dp, std::path::Path::new(w[1])),
            Some("texture") => crate::files::load_texture(&mut dp, std::path::Path::new(w[1])),
            Some("pattern") => crate::files::load_pattern(&mut dp, std::path::Path::new(w[1])),
            Some("savebrush") => crate::files::save_brush_to(&mut dp, std::path::Path::new(w[1])),
            Some("loadbrush") => crate::files::load_brush(&mut dp, std::path::Path::new(w[1])),
            Some("loadanim") => crate::files::load_anim(&mut dp, std::path::Path::new(w[1])),
            Some("wheel") => dp.mw_scroll(n(1), n(2)),
            Some("tick") => {
                for _ in 0..n(1) {
                    dp.tick();
                }
            }
            Some("cmd") => {
                if let Some(c) = w.get(1).and_then(|s| cmd(s)) {
                    dp.command(c);
                }
            }
            _ => {}
        }
    }
    eprintln!(
        "imode={:?} fg={:x} bg={:x} pen={} mode={:?} zoom={} rgb={} colors={}",
        dp.imode,
        dp.ps.fg,
        dp.ps.bg,
        dp.pen,
        dp.ps.mode,
        if dp.mag_on { dp.mag_n } else { 0 },
        dp.rgb,
        dp.n_colors
    );
    let mut s = Screen::new(dp.sw(), dp.sh());
    render::compose(&dp, &mut s);
    // DP_SNAPSHOT_SCALE=2 renders as on a 2x display.
    let scale: u32 = std::env::var("DP_SNAPSHOT_SCALE")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
        .clamp(1, 4);
    let (w, h) = (
        dp.sw() as usize * scale as usize,
        dp.sh() as usize * scale as usize,
    );
    let mut buf = vec![0u32; w * h];
    s.present(&dp.display_colors(), &mut buf, w, h, scale);
    let mut img = image::RgbImage::new(w as u32, h as u32);
    for (x, y, px) in img.enumerate_pixels_mut() {
        let c = buf[y as usize * w + x as usize];
        *px = image::Rgb([(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    }
    img.save(out).expect("writing the snapshot");
    eprintln!("pointer: {:?}", render::pointer(&dp));
}
