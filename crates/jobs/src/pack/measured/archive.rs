//! Bind an observation to its single-object source. Hash the contents of *every* original
//! ZIP member (including build/per-part overrides, paint and transforms), except our own
//! entry. Hash compressed bytes: no inflation of unused members, even on an untrusted 3MF.
//! Recompression can only cost a hit. Export raw-copies members, so its digest is identical.
use super::{MAX_BYTES, VERSION};
use crate::{
    AppResult,
    pack::{job::Job, probe_cache},
};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read},
};
use zip::ZipArchive;
#[cfg(not(target_family = "wasm"))]
use {
    std::{io::Write, path::Path},
    zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions},
};

pub(super) use goat_packer::assemble::MEASURED_SUPPORT_ENTRY as ENTRY;

pub(super) fn open(job: &Job) -> AppResult<ZipArchive<File>> {
    Ok(ZipArchive::new(File::open(&job.args.source_3mf)?)?)
}

pub(super) fn identity(job: &Job, archive: &mut ZipArchive<File>) -> AppResult<String> {
    let mut h = Sha256::new();
    h.update(b"goat:measured-tree-hybrid\0");
    h.update(VERSION.to_le_bytes());
    h.update(probe_cache::MODEL_VERSION.to_le_bytes());
    let settings = serde_json::to_vec(&(
        &job.profile.id,
        &job.profile.slicer_kind,
        job.flavour.flavour.name(),
        job.profile.printable_area,
        job.profile.blank_start_gcode_for_cli,
        job.own_gap.edits_project(),
        job.own_gap.first_layer_mm,
    ))?;
    for value in [&settings[..], &job.settings_bytes] {
        h.update((value.len() as u64).to_le_bytes());
        h.update(value);
    }
    let mut names: Vec<_> = archive
        .file_names()
        .filter(|&s| s != ENTRY)
        .map(str::to_owned)
        .collect();
    names.sort();
    for name in names {
        let i = archive.index_for_name(&name).unwrap();
        let mut entry = archive.by_index_raw(i)?;
        h.update((name.len() as u64).to_le_bytes());
        h.update(name.as_bytes());
        h.update(entry.size().to_le_bytes());
        h.update(entry.compressed_size().to_le_bytes());
        h.update(entry.crc32().to_le_bytes());
        // Compression method is part of how a member is interpreted, too.
        h.update(format!("{:?};", entry.compression()).as_bytes());
        io::copy(&mut entry, &mut h)?;
    }
    Ok(format!("{:x}", h.finalize()))
}

pub(super) fn read(input: impl Read) -> AppResult<Vec<u8>> {
    let mut data = Vec::new();
    input.take(MAX_BYTES + 1).read_to_end(&mut data)?;
    if data.len() as u64 > MAX_BYTES {
        return Err("portable support observations exceed 16 MiB".into());
    }
    Ok(data)
}

#[cfg(not(target_family = "wasm"))]
pub(super) fn write_project(
    path: &Path,
    mut input: ZipArchive<File>,
    data: &[u8],
) -> AppResult<()> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    let mut out = ZipWriter::new(file.as_file_mut());
    for i in 0..input.len() {
        let entry = input.by_index(i)?;
        if entry.name() != ENTRY {
            out.raw_copy_file(entry)?;
        }
    }
    out.start_file(
        ENTRY,
        SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
    )?;
    out.write_all(data)?;
    out.finish()?;
    file.persist_noclobber(path)?;
    Ok(())
}
