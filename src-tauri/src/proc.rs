//! Hilfsprogramme ohne Konsolenfenster starten.
//!
//! Unter Windows bekommt jedes Konsolenprogramm (java.exe, clamscan, git,
//! cargo …) sonst ein eigenes Fenster, das kurz aufblitzt. Beim Suchen der
//! Java-Installationen ging so beim Start ein Fenster nach dem anderen auf
//! und zu. Auf Linux und macOS ist das ein gewöhnliches `Command::new`.

use std::ffi::OsStr;
use std::process::Command;

pub fn hidden(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}
