//! What a document's path says, for the file dialogs and the names shown: its folder, its
//! name, and the path a Save As writes it to.

use std::path::{Path, PathBuf};

/// A Silico document's extension (no dot).
pub const EXTENSION: &str = "silico";

/// `path` as Save As writes a document to it, decided by its extension alone: as it is if
/// that's `.silico`, else with `.silico` added after its whole name, as SolidWorks' Save As
/// adds its type's extension (`part` and `part.v2` become `part.silico` and
/// `part.v2.silico`). `.silico` in another case (`part.SILICO`) is kept as it is, as macOS's
/// own save panel keeps an allowed extension typed in another case (it matches extensions
/// whatever their case) and as the core reads a document's. A path naming no file (`sub/`,
/// `..`) is as it is, for the save to refuse. The path, and whether `.silico` was added.
pub fn document_path(path: String) -> (String, bool) {
    let name = path
        .rsplit(std::path::is_separator)
        .next()
        .unwrap_or_default();
    let names_a_file = !matches!(name, "" | "." | "..");
    let ends_in_silico = Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case(EXTENSION));
    if !names_a_file || ends_in_silico {
        return (path, false);
    }
    (format!("{path}.{EXTENSION}"), true)
}

/// The folder of the document at `document`, if its path names one (a bare name doesn't),
/// made absolute against the working directory: the XDG portal, another process, can't read
/// a relative one. As given if it can't be (the working directory unknown).
pub fn folder_of(document: &str) -> Option<PathBuf> {
    let folder = Path::new(document)
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())?;
    Some(std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf()))
}

/// The file name of `path`, if it has one.
pub fn file_name_of(path: &str) -> Option<String> {
    Path::new(path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

/// The name a document at `path` goes by: its file's, or all of it if it names none.
pub fn name_of(path: &str) -> &str {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_documents_folder_is_its_paths_and_a_bare_name_has_none() {
        assert_eq!(
            folder_of("/work/bracket.silico"),
            Some(PathBuf::from("/work"))
        );
        assert_eq!(folder_of("bracket.silico"), None);
        assert_eq!(folder_of(""), None);
    }

    #[test]
    fn a_relative_documents_folder_is_made_absolute_against_the_working_directory() {
        let here = std::env::current_dir().unwrap();
        assert_eq!(folder_of("sub/bracket.silico"), Some(here.join("sub")));
        assert_eq!(
            folder_of("sub/deeper/bracket.silico"),
            Some(here.join("sub").join("deeper"))
        );
        assert!(folder_of("sub/bracket.silico").unwrap().is_absolute());
    }

    #[test]
    fn a_document_saved_as_a_name_without_silico_has_it_added_and_one_in_any_case_is_kept() {
        let path = |given: &str| document_path(given.to_owned());
        // No extension, or another: `.silico` added after the whole name.
        assert_eq!(path("part"), ("part.silico".to_owned(), true));
        assert_eq!(path("part.v2"), ("part.v2.silico".to_owned(), true));
        assert_eq!(path("/work/part"), ("/work/part.silico".to_owned(), true));
        assert_eq!(
            path("/work.d/part.step"),
            ("/work.d/part.step.silico".to_owned(), true)
        );
        // A folder's dot isn't the name's.
        assert_eq!(
            path("/work.silico/part"),
            ("/work.silico/part.silico".to_owned(), true)
        );
        // A name whose one dot begins it (a hidden file's) has no extension.
        assert_eq!(path(".hidden"), (".hidden.silico".to_owned(), true));
        // `.silico`, in any case: as it is.
        for kept in [
            "part.silico",
            "/work/part.v2.silico",
            "part.SILICO",
            "part.Silico",
        ] {
            assert_eq!(path(kept), (kept.to_owned(), false), "{kept}");
        }
        // No file named: as it is, for the save to refuse.
        for folder in ["", "sub/", "/work/", "..", "/work/.", "/work/.."] {
            assert_eq!(path(folder), (folder.to_owned(), false), "{folder:?}");
        }
    }

    #[test]
    fn a_documents_name_is_its_files() {
        assert_eq!(name_of("/work/part.silico"), "part.silico");
        assert_eq!(name_of("part.silico"), "part.silico");
        assert_eq!(name_of("/"), "/");
        assert_eq!(
            file_name_of("/work/part.silico").as_deref(),
            Some("part.silico")
        );
        assert_eq!(file_name_of("/"), None);
    }
}
