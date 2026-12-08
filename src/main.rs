#![forbid(unsafe_code)]
//! SigmaOS-screen-shot CLI — screenshot capture planning + real backend dispatch.
//!
//! Commands:
//!   capture [--mode full|window|region x y w h] [--dir DIR] [--clipboard]
//!   name [unix-secs]     Show the timestamped filename for a capture
//!   backends             List available capture backends on this system
//!
//! When a real backend exists (grim on Wayland, gnome-screenshot/scrot/
//! import on X11) `capture` runs it; otherwise it prints the planned
//! output path — capture itself is compositor/portal work.

use sigmaos_screen_shot::{filename_for, CaptureMode, OutputTarget, ScreenshotEngine};
use std::process::exit;

fn usage() -> ! {
    eprintln!("Usage: sigmaos-screen-shot <command> [args]");
    eprintln!("  capture [--mode M] [--region x y w h] [--dir D] [--clipboard]");
    eprintln!("  name [unix-secs]");
    eprintln!("  backends");
    exit(2);
}

fn on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
        .unwrap_or(false)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        usage();
    }

    match args[0].as_str() {
        "name" => {
            let t: i64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or_else(|| {
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0)
            });
            println!("{}", filename_for(t));
        }
        "backends" => {
            for (name, what) in [
                ("grim", "Wayland (wlroots)"),
                ("gnome-screenshot", "GNOME/X11"),
                ("scrot", "X11"),
                ("import", "ImageMagick X11"),
                ("maim", "X11 (make image available)"),
            ] {
                println!(
                    "{}\t{}",
                    name,
                    if on_path(name) {
                        "available"
                    } else {
                        "missing"
                    }
                );
                let _ = what;
            }
        }
        "capture" => {
            let mut mode = CaptureMode::FullScreen;
            let mut dir = std::env::var("XDG_PICTURES_DIR").unwrap_or_else(|_| {
                std::env::var("HOME")
                    .map(|h| format!("{h}/Pictures"))
                    .unwrap_or_else(|_| "/tmp".into())
            });
            let mut clipboard = false;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--mode" => {
                        i += 1;
                        mode = match args.get(i).map(String::as_str) {
                            Some("full") => CaptureMode::FullScreen,
                            Some("window") => CaptureMode::ActiveWindow,
                            Some("region") => {
                                i += 1;
                                let x: i32 = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(0);
                                let y: i32 =
                                    args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(0);
                                let w: u32 =
                                    args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(0);
                                let h: u32 =
                                    args.get(i + 3).and_then(|s| s.parse().ok()).unwrap_or(0);
                                i += 3;
                                CaptureMode::Region(x, y, w, h)
                            }
                            other => {
                                eprintln!("sigmaos-screen-shot: bad mode {other:?}");
                                exit(2);
                            }
                        };
                    }
                    "--region" => {
                        let x: i32 = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(0);
                        let y: i32 = args.get(i + 2).and_then(|s| s.parse().ok()).unwrap_or(0);
                        let w: u32 = args.get(i + 3).and_then(|s| s.parse().ok()).unwrap_or(0);
                        let h: u32 = args.get(i + 4).and_then(|s| s.parse().ok()).unwrap_or(0);
                        mode = CaptureMode::Region(x, y, w, h);
                        i += 4;
                    }
                    "--dir" => {
                        i += 1;
                        dir = args.get(i).cloned().unwrap_or_else(|| usage());
                    }
                    "--clipboard" => clipboard = true,
                    other => {
                        eprintln!("sigmaos-screen-shot: unknown flag {other:?}");
                        exit(2);
                    }
                }
                i += 1;
            }

            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let eng = ScreenshotEngine::new(mode);
            let target = if clipboard {
                OutputTarget::Clipboard
            } else {
                OutputTarget::File { dir: dir.clone() }
            };
            let (path, to_clip) = eng.resolve_output(&target, now);
            let _ = to_clip;

            // dispatch to a real backend when present
            let out = path.clone().unwrap_or_else(|| "/tmp/shot.png".into());
            let backend = if on_path("grim") {
                Some(("grim", vec!["-".to_string(), out.clone()]))
            } else if on_path("gnome-screenshot") {
                Some(("gnome-screenshot", vec!["-f".into(), out.clone()]))
            } else if on_path("scrot") {
                Some(("scrot", vec![out.clone()]))
            } else if on_path("maim") {
                Some(("maim", vec![out.clone()]))
            } else {
                None
            };
            match backend {
                Some((bin, cargs)) => {
                    let status = std::process::Command::new(bin).args(&cargs).status();
                    match status {
                        Ok(s) if s.success() => println!("captured: {out}"),
                        Ok(s) => {
                            eprintln!("sigmaos-screen-shot: {bin} exited {s}");
                            exit(1);
                        }
                        Err(e) => {
                            eprintln!("sigmaos-screen-shot: {bin}: {e}");
                            exit(1);
                        }
                    }
                }
                None => {
                    println!("planned: {out}");
                    println!("(no capture backend found — install grim/gnome-screenshot/scrot)");
                }
            }
        }
        _ => usage(),
    }
}
