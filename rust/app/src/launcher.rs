//! The entry of Astra in the menu of the desktop. Under Wayland a window cannot carry its own
//! icon: the taskbar takes the one of the entry that has the same name as the window.

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

pub const ID: &str = "io.github.laksateef.astra";
const ICON: &[u8] = include_bytes!("../ui/icons/astra.png");

/// The files Astra can open, by the names of the shared list of types and their older ones.
const TYPES: &str = "audio/flac;audio/x-flac;audio/mpeg;audio/mp3;audio/mp4;audio/x-m4a;audio/aac;audio/ogg;\
    audio/x-vorbis+ogg;audio/x-opus+ogg;audio/opus;audio/vnd.wave;audio/x-wav;audio/wav;audio/x-aiff;audio/aiff;\
    audio/x-ms-wma;audio/x-ape;audio/x-wavpack;";

/// Quotes a path for an `Exec` line. The backslashes are read twice there: as a string of the
/// file, then as an argument.
fn quoted(path: &str) -> String {
    // xdg-mime takes the quotes for a part of the name, and then does not find Astra.
    if path.chars().all(|letter| letter.is_alphanumeric() || "/._-+".contains(letter)) {
        return path.into();
    }
    let mut quoted = String::from("\"");
    for letter in path.chars() {
        match letter {
            '"' | '`' | '$' => quoted.extend(["\\\\", letter.encode_utf8(&mut [0; 4])]),
            '\\' => quoted.push_str("\\\\\\\\"),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(letter),
        }
    }
    quoted + "\""
}

fn entry(program: &str, icon: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Astra lite\nComment=Music player\nExec={} %F\nIcon={}\n\
         Categories=AudioVideo;Audio;Player;\nStartupWMClass={ID}\nStartupNotify=true\nMimeType={TYPES}\nTerminal=false\n",
        quoted(program),
        icon.replace('\\', "\\\\"),
    )
}

fn write(path: &Path, content: &[u8]) -> std::io::Result<()> {
    if fs::read(path).is_ok_and(|current| current == content) {
        return Ok(());
    }
    fs::create_dir_all(path.parent().unwrap_or(Path::new("/")))?;
    fs::write(path, content)
}

/// The file to start Astra with next time. An AppImage runs from a folder that is gone once it
/// stops, and `APPIMAGE` tells where it is itself. The variables may come from the AppImage of
/// another program, which started this one.
fn program(running: PathBuf, folder: Option<OsString>, image: Option<OsString>) -> PathBuf {
    match (folder, image) {
        (Some(folder), Some(image)) if running.starts_with(&folder) => image.into(),
        _ => running,
    }
}

/// Writes the entry next to those of the other programs of the user. Astra works without it, so
/// a failure is only reported.
pub fn install(data_dir: &Path) {
    let icon = data_dir.join("icon.png");
    let done = std::env::current_exe().and_then(|running| {
        let program = program(running, std::env::var_os("APPDIR"), std::env::var_os("APPIMAGE"));
        if program.starts_with("/usr") {
            // The package brings its own entry, which one from an earlier copy would hide.
            let Some(shared) = data_dir.parent() else { return Ok(()) };
            return match fs::remove_file(shared.join(format!("applications/{ID}.desktop"))) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        }
        let (Some(program), Some(icon_name), Some(shared)) = (program.to_str(), icon.to_str(), data_dir.parent()) else {
            return Ok(());
        };
        write(&icon, ICON)?;
        write(&shared.join(format!("applications/{ID}.desktop")), entry(program, icon_name).as_bytes())
    });
    if let Err(error) = done {
        eprintln!("The menu entry could not be written: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_the_path_of_the_program() {
        assert_eq!(quoted("/home/a/astra-native"), "/home/a/astra-native");
        assert_eq!(quoted("/home/a b/astra"), "\"/home/a b/astra\"");
        assert_eq!(quoted("/100%/$x"), "\"/100%%/\\\\$x\"");
        assert!(entry("/opt/astra", "/i.png").contains("\nExec=/opt/astra %F\nIcon=/i.png\n"));
    }

    #[test]
    fn starts_the_appimage_itself() {
        let find = |running: &str| program(running.into(), Some("/tmp/.mount_a".into()), Some("/home/a/Astra.AppImage".into()));
        assert_eq!(find("/tmp/.mount_a/usr/bin/astra-lite"), Path::new("/home/a/Astra.AppImage"));
        assert_eq!(find("/usr/bin/astra-lite"), Path::new("/usr/bin/astra-lite"));
    }

    #[test]
    fn the_packaged_entry_is_the_same() {
        let packaged = include_str!("../../packaging/io.github.laksateef.astra.desktop");
        assert_eq!(packaged, entry("astra-lite", ID));
    }
}
