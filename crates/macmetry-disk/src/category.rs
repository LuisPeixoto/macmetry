//! What kind of thing a folder or a file is, for colouring the map and filtering lists. It is read from names and
//! places only, never from the contents.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Apps,
    Developer,
    Video,
    Photos,
    Documents,
    Caches,
    #[default]
    Other,
    System,
}

impl Category {
    pub const ALL: [Category; 8] = [
        Self::Apps,
        Self::Developer,
        Self::Video,
        Self::Photos,
        Self::Documents,
        Self::Caches,
        Self::Other,
        Self::System,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Apps => "apps",
            Self::Developer => "developer",
            Self::Video => "video",
            Self::Photos => "photos",
            Self::Documents => "documents",
            Self::Caches => "caches",
            Self::Other => "other",
            Self::System => "system",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.key() == key)
    }

    /// The category of a folder, given the category it sits in.
    pub fn of_folder(name: &str, path: &str, parent: Category) -> Category {
        if matches!(
            name,
            "node_modules" | "target" | ".next" | "DerivedData" | "Caches" | ".cache" | "__pycache__" | ".gradle"
        ) {
            return Self::Caches;
        }
        // Once inside a cache or an application everything belongs to it.
        if matches!(parent, Self::Caches | Self::Apps) {
            return parent;
        }
        if name.ends_with(".app") {
            return Self::Apps;
        }
        if name.ends_with(".photoslibrary") {
            return Self::Photos;
        }
        match name {
            "Applications" => Self::Apps,
            "Developer" | ".cargo" | ".rustup" | ".npm" | ".git" | ".android" | ".docker" => Self::Developer,
            "Movies" => Self::Video,
            "Pictures" => Self::Photos,
            "Documents" | "Downloads" | "Desktop" => Self::Documents,
            "System" | "private" | "usr" | "bin" | "sbin" | "opt" if path.matches('/').count() == 1 => Self::System,
            "Library" if path.matches('/').count() == 1 => Self::System,
            _ => parent,
        }
    }

    /// The category of a file: its extension says, unless it sits in a cache or an application.
    pub fn of_file(name: &str, parent: Category) -> Category {
        if matches!(parent, Self::Caches | Self::Apps) {
            return parent;
        }
        let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
        match extension.as_str() {
            "mp4" | "mov" | "mkv" | "avi" | "m4v" | "webm" => Self::Video,
            "jpg" | "jpeg" | "png" | "heic" | "gif" | "raw" | "cr2" | "nef" | "arw" | "dng" | "psd" | "tif"
            | "tiff" => Self::Photos,
            "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "pages" | "numbers" | "key" | "txt" | "md" => {
                Self::Documents
            }
            "dmg" | "pkg" => Self::Apps,
            "o" | "rlib" | "class" | "rmeta" => Self::Developer,
            _ => parent,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_and_files_get_the_kind_a_person_would_expect() {
        use Category::*;
        assert_eq!(Category::of_folder("node_modules", "/a/node_modules", Developer), Caches);
        assert_eq!(Category::of_folder("src", "/x/node_modules/src", Caches), Caches);
        assert_eq!(Category::of_folder("Xcode.app", "/Applications/Xcode.app", Apps), Apps);
        assert_eq!(Category::of_folder("Library", "/Library", Other), System);
        assert_eq!(Category::of_folder("Library", "/Users/x/Library", Other), Other);
        assert_eq!(Category::of_file("a.MOV", Other), Video);
        assert_eq!(Category::of_file("a.mov", Caches), Caches);
        assert_eq!(Category::of_file("noext", Documents), Documents);
        for c in Category::ALL {
            assert_eq!(Category::from_key(c.key()), Some(c));
        }
    }
}
