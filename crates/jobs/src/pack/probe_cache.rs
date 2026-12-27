//! The probes of one rotation class kept between runs. The key hashes everything a probe
//! depends on, so a hit is the very data the slicer would give again (up to its own run-to-run
//! variation, which is why the probe is a union of several runs in the first place).

use std::{fs, path::{Path, PathBuf}, time::UNIX_EPOCH};

use goat_packer::{Point, embedded_mesh::ObjectMesh};
use sha2::{Digest, Sha256};

use crate::AppResult;
use crate::pack::job::Job;
use crate::pack::probe::ClassProbe;

/// Bumped whenever what a probe stores, or how it is read from G-code, changes: old entries
/// then miss instead of feeding stale geometry to the packer.
pub const MODEL_VERSION: u32 = 2; // The producer build is recorded from the probe G-code.

/// SHA-256 hex of everything the probe of `rotation_deg` at `centre` depends on: the mesh of
/// every part with its paint, the item transform, the whole project settings, the slicer
/// binary, the rotation and where the probe object stands.
pub fn cache_key(job: &Job, rotation_deg: f64, centre: Point) -> AppResult<String> {
    let mut hash = Sha256::new();
    hash.update(MODEL_VERSION.to_le_bytes());
    // Pre-build-item jobs could measure only the first local part.
    // New Orca probes also record their producer. Invalidate the on-disk
    // probe cache, not the format of compatible portable observations.
    hash.update(b"build-item-probes-v3");
    hash_mesh(&mut hash, &job.mesh);
    for value in job.frame.source.iter().chain(&[job.frame.origin.0, job.frame.origin.1]) {
        hash.update(value.to_le_bytes());
    }
    hash_bytes(&mut hash, &settings_identity(&job.settings_bytes));
    // A project-level style does not describe per-object/per-part paint overrides, layer
    // ranges and profiles. The probe copy preserves these entries. Never reuse yesterday's
    // contours after changing one of them, even on a byte-identical mesh.
    let mut archive = zip::ZipArchive::new(fs::File::open(&job.args.source_3mf)?)?;
    for name in ["Metadata/model_settings.config", "Metadata/layer_config_ranges.xml",
                 "Metadata/layer_heights_profile.txt", "Metadata/custom_gcode_per_layer.xml"] {
        if let Some(i) = archive.index_for_name(name) {
            let mut entry = archive.by_index(i)?;
            hash_bytes(&mut hash, name.as_bytes());
            hash.update(entry.size().to_le_bytes());
            std::io::copy(&mut entry, &mut hash)?;
        }
    }
    hash_bytes(&mut hash, job.profile.slicer_kind.as_bytes());
    // In a worker, slicer_path is a socket client, not the actual runner binary.
    if let Ok(build) = std::env::var("GOAT_PROBE_SLICER_BUILD") {
        hash_bytes(&mut hash, build.as_bytes());
    }
    // The probe copy is edited when the gap is forced; hashed only then, so a plate that
    // slices with its project's own value keeps the keys (and cache entries) it always had.
    if job.own_gap.edits_project() {
        hash_bytes(&mut hash, b"own_gap_first_layer");
        hash.update(job.own_gap.first_layer_mm.to_le_bytes());
    }
    hash_bytes(&mut hash, job.profile.slicer_path.as_bytes());
    hash_bytes(&mut hash, slicer_fingerprint(&job.profile.slicer_path).as_bytes());
    hash.update([u8::from(job.profile.blank_start_gcode_for_cli)]);
    for value in [rotation_deg, centre.x, centre.y] {
        hash.update(value.to_le_bytes());
    }
    Ok(format!("{:x}", hash.finalize()))
}

/// The project settings as the slicer reads them: JSON with sorted keys and without
/// `version` (the GUI build that last saved the project; the probe slices with our own
/// binary, hashed separately). A GUI re-save that only rewrites that field or reorders keys
/// keeps the key, so a re-saved project still hits the cache. Unparsable bytes hash as they are.
fn settings_identity(bytes: &[u8]) -> Vec<u8> {
    let Ok(mut value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return bytes.to_vec();
    };
    if let Some(map) = value.as_object_mut() {
        map.remove("version");
    }
    let mut out = Vec::new();
    write_canonical(&value, &mut out);
    out
}

fn write_canonical(value: &serde_json::Value, out: &mut Vec<u8>) {
    match value {
        serde_json::Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            out.push(b'{');
            for key in keys {
                out.extend_from_slice(serde_json::to_string(key).unwrap_or_default().as_bytes());
                out.push(b':');
                write_canonical(&map[key], out);
                out.push(b',');
            }
            out.push(b'}');
        }
        serde_json::Value::Array(items) => {
            out.push(b'[');
            for item in items {
                write_canonical(item, out);
                out.push(b',');
            }
            out.push(b']');
        }
        other => out.extend_from_slice(other.to_string().as_bytes()),
    }
}

/// Length-prefixed, so two byte strings never run into each other.
fn hash_bytes(hash: &mut Sha256, bytes: &[u8]) {
    hash.update((bytes.len() as u64).to_le_bytes());
    hash.update(bytes);
}

pub(super) fn hash_mesh(hash: &mut Sha256, mesh: &ObjectMesh) {
    for part in &mesh.parts {
        hash_bytes(hash, format!("{:?}", part.kind).as_bytes());
        hash.update(part.source_id.to_le_bytes());
        hash.update([u8::from(part.mirrored)]);
        for value in part.vertices.iter().flatten() {
            hash.update(value.to_le_bytes());
        }
        for index in part.triangles.iter().flatten() {
            hash.update(index.to_le_bytes());
        }
        for (triangle, code) in part.paint_color.iter().chain(&part.paint_supports) {
            hash.update(triangle.to_le_bytes());
            hash_bytes(hash, code.as_bytes());
        }
    }
}

/// Size and modification time of the slicer binary: its version without running it (a hit
/// must make no slicer call). A missing file hashes as empty and fails at slicing time.
fn slicer_fingerprint(path: &str) -> String {
    let Ok(meta) = fs::metadata(path) else {
        return String::new();
    };
    let seconds = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |age| age.as_secs());
    format!("{}:{seconds}", meta.len())
}

fn entry_path(dir: &Path, key: &str) -> PathBuf {
    dir.join(format!("probe-{key}.json"))
}

/// The cached probe under `key`; a missing or unreadable entry is a miss.
pub fn load(dir: &Path, key: &str) -> Option<ClassProbe> {
    serde_json::from_slice(&fs::read(entry_path(dir, key)).ok()?).ok()
}

/// Stores `probe` under `key` (written beside the entry first, so a reader never sees half).
pub fn store(dir: &Path, key: &str, probe: &ClassProbe) -> AppResult<()> {
    fs::create_dir_all(dir)?;
    let path = entry_path(dir, key);
    let partial = path.with_extension("json.part");
    fs::write(&partial, serde_json::to_vec(probe)?)?;
    fs::rename(partial, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_identity_ignores_key_order_and_the_saving_gui_version() {
        let saved = br#"{"version":"02.08.02.61","layer_height":"0.28","support_type":"tree(auto)"}"#;
        let resaved = br#"{"support_type":"tree(auto)","layer_height":"0.28","version":"02.09.00.10"}"#;
        let changed = br#"{"support_type":"tree(auto)","layer_height":"0.2","version":"02.08.02.61"}"#;
        assert_eq!(settings_identity(saved), settings_identity(resaved));
        assert_ne!(settings_identity(saved), settings_identity(changed));
        assert_eq!(settings_identity(b"not json"), b"not json".to_vec());
    }

    #[test]
    fn a_stored_probe_comes_back_and_another_key_misses() {
        let dir = tempfile::tempdir().unwrap();
        let probe = ClassProbe { runs: 3, ..ClassProbe::default() };
        store(dir.path(), "abc", &probe).unwrap();
        assert_eq!(load(dir.path(), "abc").unwrap().runs, 3);
        assert!(load(dir.path(), "abd").is_none());
        assert!(load(&dir.path().join("missing"), "abc").is_none());
    }
}
