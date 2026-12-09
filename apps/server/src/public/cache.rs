//! Owner-scoped, bounded probe/model/layout cache. Object keys and v1 mesh fingerprints
//! remain compatible with the previous server. A cache outage is a miss, never a failed job.
use super::*;
use quick_xml::{Reader, events::Event};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::BufReader,
    path::Path,
};
const MAX: i64 = 16 << 20;
const ENTRIES: i64 = 16;
fn key(name: &str) -> Option<(&str, &str)> {
    let (k, h) = name.strip_suffix(".json")?.split_once('-')?;
    (matches!(k, "support" | "envelope" | "probe" | "pack")
        && h.len() == 64
        && h.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')))
    .then_some((k, h))
}
fn valid(n: &str, bytes: &[u8]) -> bool {
    let Some((k, h)) = key(n) else { return false };
    let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
        return false;
    };
    match k {
        "probe" => {
            v["cache_key"] == h
                && v["runs"].as_u64().is_some_and(|n| (1..=1000).contains(&n))
                && v["rotation_deg"].is_number()
        }
        "pack" => v["key"] == h && v["levels"].is_array() && v["outcome"]["placements"].is_array(),
        "envelope" => v["key"] == h && v["envelope"].is_object(),
        _ => v["members"].is_array() && v["realizations"].is_array(),
    }
}
pub(super) fn group(path: &Path) -> anyhow::Result<String> {
    let mut zip = zip::ZipArchive::new(fs::File::open(path)?)?;
    let mut set = BTreeSet::new();
    for i in 0..zip.len() {
        let e = zip.by_index(i)?;
        if !e.name().starts_with("3D/") || !e.name().ends_with(".model") {
            continue;
        }
        let mut reader = Reader::from_reader(BufReader::new(e));
        let mut buf = Vec::new();
        let mut hash = None;
        let mut mesh = false;
        loop {
            let evt = reader.read_event_into(&mut buf)?;
            match &evt {
                Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                    "object" => {
                        mesh = false;
                        hash = Some(Sha256::new())
                    }
                    "mesh" => mesh = true,
                    "vertex" | "triangle" if hash.is_some() => {
                        let mut attrs = BTreeMap::new();
                        for a in e.attributes() {
                            let a = a?;
                            attrs.insert(
                                a.key.local_name().as_ref().to_owned(),
                                a.normalized_value(quick_xml::XmlVersion::Implicit1_0)?
                                    .to_string(),
                            );
                        }
                        let h = hash.as_mut().unwrap();
                        if e.local_name().as_ref() == "vertex" {
                            for axis in ["x", "y", "z"] {
                                h.update(
                                    attrs
                                        .get(axis)
                                        .ok_or_else(|| anyhow::anyhow!("missing coordinate"))?
                                        .parse::<f64>()?
                                        .to_be_bytes(),
                                )
                            }
                            h.update(b"v")
                        } else {
                            for (k, v) in attrs {
                                if k != "UUID" {
                                    h.update(format!("{k}={v};"))
                                }
                            }
                            h.update(b"t")
                        }
                    }
                    _ => (),
                },
                Event::End(e) if e.local_name().as_ref() == "object" => {
                    if let Some(h) = hash.take().filter(|_| mesh) {
                        set.insert(hex::encode(h.finalize()));
                    }
                }
                Event::Eof => break,
                _ => (),
            }
            buf.clear();
        }
    }
    anyhow::ensure!(!set.is_empty(), "empty model");
    let mut h = Sha256::new();
    h.update(b"goat-model-v1");
    for k in set {
        h.update(k)
    }
    Ok(hex::encode(h.finalize()))
}
pub(super) async fn restore(s: &S, owner: &str, g: &str, d: &Path) -> anyhow::Result<()> {
    let rows: Vec<(String, String, i64)> = sqlx::query_as(
        "select name,object_key,size_bytes from probe_cache_entries
         where owner_id=$1 and group_key=$2 order by last_used_at desc limit $3",
    )
    .bind(owner)
    .bind(g)
    .bind(ENTRIES)
    .fetch_all(&s.db)
    .await?;
    for (n, k, size) in rows {
        if key(&n).is_none() || !(1..=MAX).contains(&size) {
            continue;
        }
        let obj = s.store.get(&Key::from(k)).await?;
        if obj.meta.size != size as u64 {
            continue;
        }
        let b = obj.bytes().await?;
        if valid(&n, &b) {
            tokio::fs::write(d.join(&n), b).await?;
            sqlx::query("update probe_cache_entries set last_used_at=now() where owner_id=$1 and group_key=$2 and name=$3").bind(owner).bind(g).bind(n).execute(&s.db).await?;
        }
    }
    Ok(())
}
pub(super) async fn harvest(s: &S, owner: &str, g: &str, d: &Path) -> anyhow::Result<()> {
    let known: Vec<String> = sqlx::query_scalar(
        "select name from probe_cache_entries where owner_id=$1 and group_key=$2",
    )
    .bind(owner)
    .bind(g)
    .fetch_all(&s.db)
    .await?;
    let mut rows = fs::read_dir(d)?
        .take(64)
        .collect::<std::io::Result<Vec<_>>>()?;
    rows.sort_by_key(fs::DirEntry::file_name);
    for e in rows {
        let n = e.file_name().to_string_lossy().to_string();
        if key(&n).is_none() || known.contains(&n) || !e.file_type()?.is_file() {
            continue;
        }
        let size = e.metadata()?.len() as i64;
        if !(1..=MAX).contains(&size) {
            continue;
        }
        let b = tokio::fs::read(e.path()).await?;
        if !valid(&n, &b) {
            continue;
        }
        let k = format!("probe-cache/{owner}/{g}/{}/{n}", crate::id());
        let mut tx = s.locked().await?;
        if sqlx::query_scalar::<_, i64>(maintenance::PHYSICAL)
            .fetch_one(&mut *tx)
            .await?
            + size
            > s.cfg.storage_limit
        {
            return Ok(());
        }
        maintenance::stage(&mut tx, &k, size).await?;
        tx.commit().await?;
        s.store.put(&Key::from(k.as_str()), b.into()).await?;
        let mut tx = s.locked().await?;
        let change=sqlx::query("insert into probe_cache_entries(owner_id,group_key,name,object_key,size_bytes,created_at,last_used_at)
         values($1,$2,$3,$4,$5,now(),now()) on conflict do nothing").bind(owner).bind(g).bind(n).bind(&k).bind(size).execute(&mut *tx).await?;
        if change.rows_affected() == 1 {
            maintenance::unstage(&mut tx, &k).await?;
        }
        sqlx::query("with ranked as (select object_key,row_number() over(partition by group_key order by last_used_at desc,object_key) n,sum(size_bytes) over(order by last_used_at desc,object_key) bytes from probe_cache_entries where owner_id=$1), removed as (delete from probe_cache_entries where object_key in(select object_key from ranked where n>$2 or bytes>$3) returning object_key,size_bytes) insert into object_gc(object_key,size_bytes,not_before) select object_key,size_bytes,now() from removed on conflict do nothing").bind(owner).bind(ENTRIES).bind(256_i64<<20).execute(&mut *tx).await?;
        tx.commit().await?
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entries_must_match_their_embedded_keys() {
        let h = "a".repeat(64);
        let n = format!("pack-{h}.json");
        let v = json!({"key":h,"levels":[],"outcome":{"placements":[]}});
        assert!(valid(&n, &serde_json::to_vec(&v).unwrap()));
        assert!(!valid(&n, b"{}"));
        assert!(key(&format!("../{n}")).is_none());
    }
}
