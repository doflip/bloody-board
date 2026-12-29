//! The fonts inside the binary, so that the app looks the same on every machine.

use std::ffi::{CString, c_char, c_int, c_void};
use std::io;
use std::path::Path;

use gtk::glib;
use gtk4 as gtk;

const FONTS: [(&str, &[u8]); 2] = [
    (
        "InterVariable.ttf",
        include_bytes!("../../../linux/fonts/InterVariable.ttf"),
    ),
    (
        "plex-mono.ttf",
        include_bytes!("../../web/page/plex-mono.ttf"),
    ),
];

/// The SIL Open Font License asks for these beside every copy of the fonts.
const LICENCES: [(&str, &[u8]); 2] = [
    (
        "Inter-LICENSE.txt",
        include_bytes!("../../../linux/fonts/Inter-LICENSE.txt"),
    ),
    (
        "plex-mono-OFL.txt",
        include_bytes!("../../web/page/plex-mono-OFL.txt"),
    ),
];

#[link(name = "fontconfig")]
unsafe extern "C" {
    fn FcConfigAppFontAddFile(config: *mut c_void, file: *const c_char) -> c_int;
}

/// Adds the fonts to this process only; nothing is installed. Fontconfig reads files, so they are
/// kept in the user's cache folder. Call it before GTK starts. If it fails, the app still works
/// with the desktop's fonts.
pub fn load_fonts() {
    let folder = glib::user_cache_dir().join("bloody-board/fonts");
    if let Err(error) = unpack(&folder) {
        eprintln!("The fonts could not be written to {folder:?}: {error}");
        return;
    }
    for (name, _) in FONTS {
        let Ok(file) = CString::new(folder.join(name).into_os_string().into_encoded_bytes()) else {
            return;
        };
        // A null configuration means the current one. Fontconfig copies the path.
        unsafe { FcConfigAppFontAddFile(std::ptr::null_mut(), file.as_ptr()) };
    }
}

fn unpack(folder: &Path) -> io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for (name, bytes) in LICENCES.into_iter().chain(FONTS) {
        let path = folder.join(name);
        if std::fs::metadata(&path).is_ok_and(|file| file.len() == bytes.len() as u64) {
            continue;
        }
        // Renamed into place, so that a second window never reads half a font.
        let part = folder.join(format!("{name}.{}", std::process::id()));
        std::fs::write(&part, bytes)?;
        std::fs::rename(&part, &path)?;
    }
    Ok(())
}
