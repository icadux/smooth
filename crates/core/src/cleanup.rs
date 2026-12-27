//! What may be cleaned up, and what has to stay.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The user's own temporary files.
    Temp,
    /// What finished or broken renders of Remotion left behind.
    Remotion,
    /// Caches of After Effects and Premiere.
    Adobe,
    Browser,
    /// Pictures of files in Explorer.
    Thumbnails,
    Shaders,
    RecycleBin,
}
pub const KINDS: usize = 7;
impl Kind {
    pub const ALL: [Kind; KINDS] = [Kind::Temp, Kind::Remotion, Kind::Adobe, Kind::Browser, Kind::Thumbnails, Kind::Shaders, Kind::RecycleBin];
    /// Ticked when the window opens: what nobody will miss.
    pub fn usual(self) -> bool {
        matches!(self, Kind::Temp | Kind::Remotion)
    }
    /// A video program or a render may be working in there.
    pub fn needs_quiet(self) -> bool {
        matches!(self, Kind::Temp | Kind::Remotion | Kind::Adobe)
    }
}

/// Files younger than this may belong to something that is still running.
pub const DAY: u64 = 24 * 60 * 60;

/// Who a thing at the top of the temporary folder belongs to; `None`: hands off.
pub fn owner(name: &str) -> Option<Kind> {
    let n = name.to_lowercase();
    if n.starts_with("remotion") || n.starts_with("react-motion") {
        Some(Kind::Remotion)
    } else if n == "adobe" {
        Some(Kind::Adobe)
    } else if n == "claude" {
        // Notes and drafts of conversations that may go on tomorrow.
        None
    } else {
        Some(Kind::Temp)
    }
}

/// Programs that must not lose their files while they work. `exe` is only the name of the file.
pub fn works(exe: &str) -> Option<&'static str> {
    Some(match exe.to_lowercase().as_str() {
        "afterfx.exe" | "aerender.exe" => "After Effects",
        "adobe premiere pro.exe" => "Premiere Pro",
        "adobe media encoder.exe" => "Media Encoder",
        "ffmpeg.exe" => "FFmpeg",
        "remotion.exe" | "chrome-headless-shell.exe" => "Remotion",
        "blender.exe" => "Blender",
        "capcut.exe" => "CapCut",
        _ => return None,
    })
}

/// A folder that is safe to empty: a real one called Temp, well below the root of the disk.
pub fn safe_temp(path: &str) -> bool {
    let parts: Vec<&str> = path.split(['\\', '/']).filter(|p| !p.is_empty()).collect();
    parts.len() >= 3 && !parts.contains(&"..") && parts.last().is_some_and(|p| p.eq_ignore_ascii_case("temp"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn everybody_keeps_their_own() {
        let of = ["remotion-v4-assets1", "react-motion-render", "Adobe", "claude", "tmp12.tmp"].map(owner);
        assert_eq!(of, [Some(Kind::Remotion), Some(Kind::Remotion), Some(Kind::Adobe), None, Some(Kind::Temp)]);
    }
    #[test]
    fn only_a_temporary_folder_is_emptied() {
        assert!(safe_temp(r"C:\Users\x\AppData\Local\Temp") && safe_temp(r"D:\work\stuff\temp\"));
        for bad in ["", r"C:\", r"C:\Temp", r"C:\Users\x", r"C:\Users\x\Temp\..", r"C:\Users\x\Documents"] {
            assert!(!safe_temp(bad), "{bad}");
        }
    }
    #[test]
    fn renders_are_left_alone() {
        assert_eq!((works("AfterFX.exe"), works("notepad.exe")), (Some("After Effects"), None));
    }
}
