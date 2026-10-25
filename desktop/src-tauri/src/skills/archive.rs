//! A skill's folder as one zip archive, the way the API keeps it (api/src/skills.rs) and the way
//! skills are shared: Anthropic's `.skill` files are zips too. Unpacking reads every file into
//! memory, within a skill's limits however the zip describes itself ([`unzip`]); packing writes
//! a folder's files back, compressed, each marked executable or not ([`zip`]).
//!
//! The paths a zip gives are not trusted here: `Folder::from_files` checks each one
//! (src/skills/paths.rs) before anything is written to disk.

use std::io::{Cursor, Read, Write};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::folder::{File, Folder, MAX_BYTES, MAX_FILES};
use super::paths::is_clutter;

/// The most entries a zip may list, clutter and folders among them: a zip listing more is no
/// skill, and is not read through.
const MAX_ENTRIES: usize = 4 * MAX_FILES;

/// The file mode of an executable file (`rwxr-xr-x`), and of any other (`rw-r--r--`).
const EXECUTABLE: u32 = 0o755;
const PLAIN: u32 = 0o644;

/// The skill a zip holds (`Folder::from_files` finds it among its files), read in memory. Its
/// folders, symbolic links and clutter (`__MACOSX/`) are passed over; a `\` in a path is taken
/// for a `/`, as older Windows tools write them. Refused, in words for the user: no zip, a zip
/// that can't be read, over 4,000 entries, or files that unpack to over 50 MB, counted as they
/// unpack, since a zip can say its files are smaller than they are.
pub fn unzip(bytes: &[u8]) -> Result<Folder, String> {
    let mut archive =
        ZipArchive::new(Cursor::new(bytes)).map_err(|error| format!("it is no zip: {error}"))?;
    if archive.len() > MAX_ENTRIES {
        return Err(format!(
            "it lists {} entries: no skill holds as many",
            archive.len()
        ));
    }
    let mut files = Vec::new();
    // How many bytes its files have unpacked to so far, against MAX_BYTES.
    let mut unpacked: u64 = 0;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("its entry {index} can't be read: {error}"))?;
        let path = entry.name().replace('\\', "/");
        if entry.is_dir() || entry.is_symlink() || is_clutter(&path) {
            continue;
        }
        let executable = entry.unix_mode().is_some_and(|mode| mode & 0o111 != 0);
        // At most one byte more than what is left of the 50 MB, to tell when it goes over.
        let left = MAX_BYTES - unpacked;
        let mut data = Vec::new();
        (&mut entry)
            .take(left + 1)
            .read_to_end(&mut data)
            .map_err(|error| format!("{path} can't be unpacked: {error}"))?;
        unpacked += data.len() as u64;
        if unpacked > MAX_BYTES {
            return Err("its files unpack to over 50 MB: a skill holds at most that".to_string());
        }
        files.push(File {
            path,
            bytes: data,
            executable,
        });
    }
    Folder::from_files(files)
}

/// The folder's files as a zip, compressed, its paths as they are in the skill (`SKILL.md` at
/// the top), each executable or not as it was. No dates are kept: a version's files are what
/// make it.
pub fn zip(folder: &Folder) -> Result<Vec<u8>, String> {
    let failed = |error: zip::result::ZipError| format!("the skill can't be zipped: {error}");
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for file in &folder.files {
        let mode = if file.executable { EXECUTABLE } else { PLAIN };
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .unix_permissions(mode);
        writer
            .start_file(file.path.as_str(), options)
            .map_err(failed)?;
        writer
            .write_all(&file.bytes)
            .map_err(|error| format!("the skill can't be zipped: {error}"))?;
    }
    Ok(writer.finish().map_err(failed)?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SKILL: &str = "---\nname: pdf\ndescription: Reads PDFs.\n---\n# PDF\n";

    /// A zip of `entries` (path, text, mode), as another tool would make it.
    fn zipped(entries: &[(&str, &str, u32)]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (path, text, mode) in entries {
            let options = SimpleFileOptions::default().unix_permissions(*mode);
            writer.start_file(*path, options).unwrap();
            writer.write_all(text.as_bytes()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    #[test]
    fn unzips_a_skill_from_the_folder_it_was_zipped_in() {
        let bytes = zipped(&[
            ("pdf/SKILL.md", SKILL, PLAIN),
            ("pdf/scripts\\fill.py", "print(1)", EXECUTABLE),
            ("__MACOSX/pdf/._SKILL.md", "", PLAIN),
        ]);

        let folder = unzip(&bytes).unwrap();

        assert_eq!(folder.about().name, "pdf");
        let files: Vec<(&str, bool)> = folder
            .files
            .iter()
            .map(|file| (file.path.as_str(), file.executable))
            .collect();
        assert_eq!(files, [("SKILL.md", false), ("scripts/fill.py", true)]);
    }

    #[test]
    fn zips_a_folder_that_unzips_as_it_was() {
        let folder = unzip(&zipped(&[
            ("SKILL.md", SKILL, PLAIN),
            ("scripts/run.sh", "#!/bin/sh\necho hi\n", EXECUTABLE),
            ("references/forms.md", "# Forms", PLAIN),
        ]))
        .unwrap();

        let again = unzip(&zip(&folder).unwrap()).unwrap();

        assert_eq!(again, folder);
    }

    #[test]
    fn refuses_what_is_no_zip() {
        assert!(unzip(b"just text").unwrap_err().starts_with("it is no zip"));
        assert!(
            unzip(&zipped(&[("README.md", "", PLAIN)]))
                .unwrap_err()
                .starts_with("it holds no SKILL.md")
        );
        assert!(
            unzip(&zipped(&[
                ("SKILL.md", SKILL, PLAIN),
                ("../evil.sh", "", PLAIN)
            ]))
            .unwrap_err()
            .contains("no path inside")
        );
    }

    #[test]
    fn stops_unpacking_past_50_mb() {
        // 51 MB of zeros, which compress to about 50 KB.
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        writer.start_file("SKILL.md", options).unwrap();
        writer.write_all(SKILL.as_bytes()).unwrap();
        writer.start_file("zeros.bin", options).unwrap();
        writer.write_all(&vec![0; 51 * 1024 * 1024]).unwrap();
        let bytes = writer.finish().unwrap().into_inner();

        assert!(bytes.len() < 1024 * 1024);
        assert!(unzip(&bytes).unwrap_err().contains("over 50 MB"));
    }
}
