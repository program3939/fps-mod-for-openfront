//! Installs or removes the FPS mod in the Steam version of OpenFront.
//! No arguments: dialog. With arguments: --install | --uninstall | --status [game folder]
#![cfg_attr(not(test), windows_subsystem = "windows")]
mod asar;

use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const MAIN: &str = "build/main/main.js";
const MOD: &str = "build/fpsmod/mod.js";
const HOOK: &[u8] = b"\"use strict\";require(\"../fpsmod/mod.js\");\n";
const CODE: &[u8] = include_bytes!("../mod/mod.js");
const TITLE: &str = "FPS mod for OpenFront (unofficial)";

type Res<T> = Result<T, String>;

struct Game { asar: PathBuf, backup: PathBuf, tmp: PathBuf }

impl Game {
    fn at(dir: &Path) -> Option<Game> {
        let r = dir.join("resources");
        let asar = r.join("app.asar");
        asar.is_file().then(|| Game { backup: r.join("app.asar.vor-fps-mod"), tmp: r.join("app.asar.fps-mod-neu"), asar })
    }

    fn find() -> Option<Game> {
        let steam: String = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey("Software\\Valve\\Steam").ok()?.get_value("SteamPath").ok()?;
        let vdf = fs::read_to_string(Path::new(&steam).join("steamapps/libraryfolders.vdf")).unwrap_or_default();
        let libs = vdf.lines().filter_map(|l| {
            let mut q = l.split('"').skip(1).step_by(2);
            (q.next()? == "path").then(|| q.next().map(|p| p.replace("\\\\", "\\")))?
        });
        std::iter::once(steam.clone()).chain(libs)
            .find_map(|l| Game::at(&Path::new(&l).join("steamapps/common/OpenFront")))
    }

    fn installed(&self) -> Res<bool> {
        Ok(asar::open(&self.asar).map_err(text)?.has(MOD))
    }

    fn install(&self) -> Res<&'static str> {
        not_running()?;
        // An installed mod is rebuilt from the original, never applied twice.
        let source = if self.installed()? {
            if !self.backup.is_file() { return Err("The mod is installed, but the backup is missing. Please verify the game files in Steam, then install again.".into()); }
            self.backup.clone()
        } else {
            // First install or after a Steam update: back up the current original.
            fs::copy(&self.asar, &self.backup).map_err(text)?;
            self.backup.clone()
        };
        let a = asar::open(&source).map_err(text)?;
        let main = [HOOK, &a.read(&source, MAIN).map_err(text)?].concat();
        let done = a.write_with(&source, &self.tmp, &[(MAIN, main.clone()), (MOD, CODE.to_vec())])
            .and_then(|_| {
                let n = asar::open(&self.tmp)?;
                if n.read(&self.tmp, MAIN)? != main || n.read(&self.tmp, MOD)? != CODE {
                    return Err(std::io::Error::other("check after writing failed"));
                }
                fs::rename(&self.tmp, &self.asar)
            });
        if let Err(e) = done { let _ = fs::remove_file(&self.tmp); return Err(text(e)); }
        Ok("The mod is installed. Start OpenFront through Steam as usual.\n\nPlease reinstall it after each game update.")
    }

    fn uninstall(&self) -> Res<&'static str> {
        not_running()?;
        if self.installed()? {
            if !self.backup.is_file() { return Err("The backup is missing. Please verify the game files in Steam, that restores the original.".into()); }
            fs::rename(&self.backup, &self.asar).map_err(text)?;
        } else if self.backup.is_file() {
            // Steam has replaced the game in the meantime, the backup is outdated.
            fs::remove_file(&self.backup).map_err(text)?;
        }
        Ok("The mod is removed, the game is back to its original state.")
    }
}

fn text(e: std::io::Error) -> String { format!("That did not work: {e}") }

fn not_running() -> Res<()> {
    let out = Command::new("tasklist").args(["/FI", "IMAGENAME eq OpenFront.exe", "/NH"])
        .creation_flags(0x0800_0000).output().map_err(text)?;
    if String::from_utf8_lossy(&out.stdout).contains("OpenFront.exe") {
        return Err("OpenFront is still running. Please close the game first.".into());
    }
    Ok(())
}

fn dialog(msg: &str, style: u32) -> i32 {
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { MessageBoxW(std::ptr::null_mut(), w(msg).as_ptr(), w(TITLE).as_ptr(), style | MB_SETFOREGROUND) }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let game = match args.get(1) { Some(d) => Game::at(Path::new(d)), None => Game::find() };
    if let Some(cmd) = args.first() {
        unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
        let r = game.ok_or("OpenFront was not found.".to_string()).and_then(|g| match cmd.as_str() {
            "--install" => g.install(),
            "--uninstall" => g.uninstall(),
            "--status" => g.installed().map(|i| if i { "installed" } else { "not installed" }),
            _ => Err("Known options are --install, --uninstall and --status.".into()),
        });
        match r { Ok(m) => println!("{m}"), Err(m) => { eprintln!("{m}"); std::process::exit(1) } }
        return;
    }
    let r = game.ok_or("OpenFront was not found. Is it installed through Steam?".to_string()).and_then(|g| {
        if g.installed()? {
            match dialog("The mod is installed.\n\nYes = remove\nNo = reinstall", MB_YESNOCANCEL | MB_ICONQUESTION) {
                IDYES => g.uninstall().map(Some), IDNO => g.install().map(Some), _ => Ok(None),
            }
        } else if dialog("Install the FPS mod into OpenFront?\n\nThe original is backed up first.", MB_OKCANCEL | MB_ICONQUESTION) == IDOK {
            g.install().map(Some)
        } else { Ok(None) }
    });
    match r { Ok(Some(m)) => { dialog(m, MB_ICONINFORMATION); } Ok(None) => {} Err(m) => { dialog(&m, MB_ICONERROR); } }
}
