use super::*;
use crate::assets::PIN;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, PartialEq)]
struct Stream {
    #[serde(with = "crate::digest_hex")]
    owner: BlobDigest,
    #[serde(with = "crate::digest_hex")]
    binary: BlobDigest,
    original: bool,
    schema: Schema,
}

impl Delivery {
    pub(crate) fn maintain_bundle(&mut self) -> Result<()> {
        let Some(base) = self.bundle.clone() else {
            return Ok(());
        };
        self.prune_unreferenced()?;
        let history = base.join("recent.json");
        let _guard = record::try_lock(record::lock_file(&base.join("recent.lock"))?, false)?
            .ok_or(Error::StaleRelease)?;
        let mut recent: Vec<Stream> =
            record::read_bounded(&history, 64 * 1024)?.unwrap_or_default();
        let current = Stream {
            owner: self.owner,
            binary: self.binary,
            original: self.root == base,
            schema: self.embedded,
        };
        if recent.first() != Some(&current) {
            recent.retain(|s| s.owner != self.owner);
            recent.insert(0, current);
            record::write(&history, &recent)?;
        }
        // Only retire streams observed healthy by this host. Never infer recency
        // from timestamps, version strings or directory names.
        if recent.len() > 2 {
            let previous = recent[1].owner;
            let before = recent.len();
            recent.retain(|s| {
                s.owner == self.owner
                    || s.owner == previous
                    || s.retire(&base, self.embedded.writes).is_err()
            });
            if recent.len() != before {
                record::write(&history, &recent)?;
            }
        }
        Ok(())
    }
}

impl Stream {
    fn retire(&self, base: &Path, schema: u32) -> Result<()> {
        let path = if self.original {
            base.to_owned()
        } else {
            base.join(format!("stream-{}", hex(self.owner)))
        };
        let root = Directory::open(&path)?;
        if root.open_file("initialized", false)?.is_none() {
            return Err(Error::LaunchRecord);
        }
        let trash = Transfer::new(&path)?;
        let _lock = record::transaction(&path)?;
        let mut boot = record::read_boot(&path, self.owner)?.ok_or(Error::LaunchRecord)?;
        let (trust, _) = record::Checkpoint::read::<TrustCheckpoint>(
            &path.join("trust.json"),
            record::TRUST_BYTES,
        )?
        .ok_or(Error::MissingTrust)?;
        let stage = record::read_bounded::<(Stage, SignedStage)>(
            &path.join("stage.json"),
            record::STAGE_BYTES,
        )?;
        if trust.owner != self.owner
            || trust.targets_floor < boot.targets_floor()
            || boot.binary != self.binary
            || !self.schema.reads(schema)
            || boot
                .active
                .is_some_and(|r| !boot.stable || !self.schema.reads(r.schema.writes))
            || stage.is_some_and(|(stage, _)| stage.epoch != boot.installed_stage)
        {
            return Err(Error::StaleRelease);
        }
        let mut pins = Vec::new();
        let releases = root.child("releases")?;
        if let Some(dir) = &releases {
            for name in dir.names()? {
                if !name.to_str().is_some_and(collection::digest_name) {
                    return Err(Error::StaleRelease);
                }
                let release = dir.child(name)?.ok_or(Error::StaleRelease)?;
                let pin = release.open_file(PIN, true)?.ok_or(Error::StaleRelease)?;
                pins.push(record::try_lock(pin, false)?.ok_or(Error::StaleRelease)?);
            }
        }
        let blobs = root.child("blobs")?;
        if let Some(dir) = &blobs {
            for name in dir.names()? {
                if !name.to_str().is_some_and(collection::digest_name)
                    || dir.open_file(name, false)?.is_none()
                {
                    return Err(Error::StaleRelease);
                }
            }
        }
        // Commit entry zero before unlinking anything. A crash can then leave
        // spare files, never a selected release with missing bytes.
        if boot.active.is_some() || boot.healthy.is_some() {
            boot.targets_floor = boot.targets_floor();
            boot.active = None;
            boot.healthy = None;
            boot.stable = false;
            boot.next_activation()?;
            record::write_boot(&path, &boot)?;
        }
        if releases.is_some() {
            root.rename("releases", &trash.dir, "releases")?;
        }
        if blobs.is_some() {
            root.rename("blobs", &trash.dir, "blobs")?;
        }
        root.sync()
    }
}
