//! Reuse an angle's body and landing, not a rotated approximation. A
//! hit on the layout alone is too late: the exact height bands are
//! needed to construct its key and to check the selected placements.
use super::job::Job;
use crate::AppResult;
use goat_packer::object_print::ObjectPrint;
use sha2::{Digest, Sha256};
use std::{fs, path::Path};

/// Bump when sectioning, shadow, landing or bead rules change.
const BODY_VERSION: u32 = 1;
const MAX_ENTRY: usize = 16 << 20;

fn key(job: &Job, rotation: f64) -> String {
    let mut hash = Sha256::new();
    hash.update(BODY_VERSION.to_le_bytes());
    hash.update(rotation.to_le_bytes());
    hash.update(job.flavour.flavour.name().as_bytes());
    hash.update((job.settings_bytes.len() as u64).to_le_bytes());
    hash.update(&job.settings_bytes);
    hash.update((job.mesh.parts.len() as u64).to_le_bytes());
    for part in &job.mesh.parts {
        for n in [
            part.vertices.len(),
            part.triangles.len(),
            part.paint_color.len(),
            part.paint_supports.len(),
        ] {
            hash.update((n as u64).to_le_bytes());
        }
    }
    super::probe_cache::hash_mesh(&mut hash, &job.mesh);
    format!("{:x}", hash.finalize())
}

fn digest(key: &str, data: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(key)
        .chain_update(data)
        .finalize()
        .into()
}

fn load(path: &Path, key: &str, rotation: f64) -> Option<ObjectPrint> {
    if fs::metadata(path).ok()?.len() > MAX_ENTRY as u64 {
        return None;
    }
    let bytes = fs::read(path).ok()?;
    let (checksum, data) = bytes.split_at_checked(32)?;
    if digest(key, data) != checksum {
        return None;
    }
    let print: ObjectPrint = serde_json::from_slice(data).ok()?;
    (print.rotation_deg == rotation && !print.has_support_material()).then_some(print)
}

fn store(path: &Path, key: &str, print: &ObjectPrint) -> std::io::Result<()> {
    let mut bytes = vec![0; 32];
    serde_json::to_writer(&mut bytes, print)?;
    if bytes.len() <= MAX_ENTRY {
        let (checksum, data) = bytes.split_at_mut(32);
        checksum.copy_from_slice(&digest(key, data));
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let partial = path.with_extension("bin.part");
        fs::write(&partial, bytes)?;
        fs::rename(partial, path)?;
    }
    Ok(())
}

pub(super) fn cached(
    job: &Job,
    rotation: f64,
    build: impl FnOnce() -> AppResult<ObjectPrint>,
) -> AppResult<ObjectPrint> {
    let Some(dir) = &job.args.cache_dir else {
        return build();
    };
    let key = key(job, rotation);
    let path = dir.join(format!("body-{key}.bin"));
    if let Some(print) = load(&path, &key, rotation) {
        return Ok(print);
    }
    let print = build()?;
    if let Err(e) = store(&path, &key, &print) {
        eprintln!("warning: body geometry not cached: {e}");
    }
    Ok(print)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::test_support::{test_job, test_plan};

    #[test]
    fn body_is_bound_to_the_actual_mesh_settings_build_and_turn_but_not_layout() {
        let tmp = tempfile::tempdir().unwrap();
        let mut job = test_job(tmp.path());
        job.args.cache_dir = Some(tmp.path().join("cache"));
        let original = test_plan(&job, 1).prints.remove(0);
        let fail = || -> AppResult<ObjectPrint> { Err("cache miss".into()) };
        assert_eq!(cached(&job, 0., || Ok(original.clone())).unwrap(), original);
        job.args.clearance += 1.;
        assert_eq!(cached(&job, 0., fail).unwrap(), original);
        assert!(cached(&job, 37., fail).is_err());
        job.settings_bytes.push(1);
        assert!(cached(&job, 0., fail).is_err());
        job.settings_bytes.clear();
        let old = job.flavour.flavour;
        job.flavour.flavour = goat_packer::support_model::flavour::Flavour::Orca250;
        assert!(cached(&job, 0., fail).is_err());
        job.flavour.flavour = old;
        job.mesh.parts[0].vertices[0][0] += 0.1;
        assert!(cached(&job, 0., fail).is_err());
    }

    #[test]
    fn a_renamed_or_damaged_cached_outline_is_a_miss() {
        let tmp = tempfile::tempdir().unwrap();
        let job = test_job(tmp.path());
        let path = tmp.path().join("test.bin");
        let print = test_plan(&job, 1).prints.remove(0);
        store(&path, "a", &print).unwrap();
        assert_eq!(load(&path, "a", 0.), Some(print));
        assert!(load(&path, "b", 0.).is_none());
        assert!(load(&path, "a", 90.).is_none());
        let mut data = fs::read(&path).unwrap();
        data[8] ^= 1;
        fs::write(&path, &data).unwrap();
        assert!(load(&path, "a", 0.).is_none());
        fs::write(&path, &data[..4]).unwrap();
        assert!(load(&path, "a", 0.).is_none());
    }
}
