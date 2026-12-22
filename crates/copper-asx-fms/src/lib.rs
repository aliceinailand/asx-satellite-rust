//! File Memory System (FMS) for ASX Satellite.
//!
//! Content-addressed seals: identity is `sha256(raw_bytes)`. Filename is a
//! candidate only. Exact duplicates are killed at source (no second copy of
//! the bytes). Seals are immutable. Library holds the source bytes; each
//! Container holds membership edges.
//!
//! AREAD is deterministic: streaming hash, prefix comparison for exact
//! append, filename collision, and normalized-text comparison. No LLM.
//! Non-exact family links require explicit confirmation.
//!
//! `activity.jsonl` is append-only.

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

const MAX_FILE_SIZE: u64 = 500 * 1024 * 1024;
const DEFAULT_OPS_CEILING: u32 = 1000;
const INGEST_OPS: u32 = 1;

/// Errors from FMS operations.
#[derive(Debug, thiserror::Error)]
pub enum FmsError {
    #[error("file not found: {0}")]
    FileNotFound(PathBuf),
    #[error("file unreadable: {0}")]
    FileUnreadable(String),
    #[error("file too large: {size_bytes} > {limit_bytes} bytes")]
    FileTooLarge { size_bytes: u64, limit_bytes: u64 },
    #[error("unknown container: {0}")]
    UnknownContainer(String),
    #[error("container isolation: {0}")]
    Isolation(String),
    #[error("ops ceiling reached for container {container_id}: {ops_consumed}/{ops_ceiling}")]
    OpsCeiling {
        container_id: String,
        ops_consumed: u32,
        ops_ceiling: u32,
    },
    #[error("seal reconstruct hash mismatch for {sha256}")]
    ReconstructMismatch { sha256: String },
    #[error("immutable seal already exists: {0}")]
    SealExists(String),
    #[error("no pending version proposal for {sha256} in container {container_id}")]
    NoPendingProposal {
        container_id: String,
        sha256: String,
    },
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
}

/// AREAD classification. Filename is never identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Classification {
    New,
    ExactDuplicate,
    ExactAppend,
    FilenameCollision,
    SameTextVariant,
}

impl Classification {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::New => "NEW",
            Self::ExactDuplicate => "EXACT_DUPLICATE",
            Self::ExactAppend => "EXACT_APPEND",
            Self::FilenameCollision => "FILENAME_COLLISION",
            Self::SameTextVariant => "SAME_TEXT_VARIANT",
        }
    }

    /// Non-exact cases that must not auto-link a file family.
    pub fn needs_family_confirmation(self) -> bool {
        matches!(
            self,
            Self::ExactAppend | Self::FilenameCollision | Self::SameTextVariant
        )
    }
}

/// Container workspace record. Created atomically with New Container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerRecord {
    pub container_id: String,
    pub ledger_root: String,
    pub ops_ceiling: u32,
    pub ops_consumed: u32,
}

/// Immutable seal metadata. Payload lives beside this file as `payload`.
/// Container membership is not stored here: one seal can be referenced by
/// many Containers. Edges live in each Container's `members.jsonl`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealRecord {
    pub sha256: String,
    pub size_bytes: u64,
    pub mime: String,
    pub added_at: String,
    pub payload_present: bool,
    /// Provenance only. The original path may move; identity stays the hash.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Membership edge: this Container holds a reference to a Library seal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembershipEdge {
    pub container_id: String,
    pub sha256: String,
    pub filename: String,
    pub family_id: Option<String>,
    pub classification: Classification,
    pub linked: bool,
}

/// Pending family-link proposal. Never applied without confirmation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionProposal {
    pub container_id: String,
    pub sha256: String,
    pub filename: String,
    pub classification: Classification,
    pub candidate_family_id: String,
    pub candidate_sha256: String,
    pub candidate_filename: String,
}

/// Result of one ingest through AREAD.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestOutcome {
    /// Unique bytes stored once; Container membership added.
    Sealed {
        sha256: String,
        classification: Classification,
        stored_new_bytes: bool,
    },
    /// Exact hash already in the Library. Bytes were not stored again.
    DuplicateKilled { sha256: String },
    /// Unique bytes stored; family link waits for the user.
    NeedsConfirmation {
        sha256: String,
        proposal: VersionProposal,
    },
}

/// On-disk FMS Library + Container workspaces.
#[derive(Debug, Clone)]
pub struct FmsStore {
    root: PathBuf,
}

impl FmsStore {
    /// Open (and create) a store at `root`.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, FmsError> {
        let root = root.into();
        fs::create_dir_all(root.join("seals"))?;
        fs::create_dir_all(root.join("containers"))?;
        Ok(Self { root })
    }

    /// Default Library root: `~/.local/share/asx-satellite/fms`.
    pub fn default_root() -> Result<PathBuf, FmsError> {
        let data_dir = directories_data_dir()?;
        Ok(data_dir.join("fms"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn activity_path(&self) -> PathBuf {
        self.root.join("activity.jsonl")
    }

    /// Create a Container workspace atomically: id, ledger root, ops ceiling.
    /// Re-opening an existing Container returns the stored record unchanged.
    pub fn create_container(
        &self,
        container_id: &str,
        ledger_root: &str,
        ops_ceiling: u32,
    ) -> Result<ContainerRecord, FmsError> {
        if container_id.trim().is_empty() {
            return Err(FmsError::Isolation("empty container_id".into()));
        }
        let dir = self.container_dir(container_id);
        let path = dir.join("container.json");
        if path.exists() {
            return self.load_container(container_id);
        }
        fs::create_dir_all(&dir)?;
        let record = ContainerRecord {
            container_id: container_id.to_string(),
            ledger_root: if ledger_root.trim().is_empty() {
                format!("ledger_{}", container_id.to_ascii_lowercase())
            } else {
                ledger_root.to_string()
            },
            ops_ceiling: if ops_ceiling == 0 {
                DEFAULT_OPS_CEILING
            } else {
                ops_ceiling
            },
            ops_consumed: 0,
        };
        write_json_atomic(&path, &record)?;
        self.append_activity(&serde_json::json!({
            "ts": rfc3339_now(),
            "action": "container_created",
            "container_id": record.container_id,
            "ledger_root": record.ledger_root,
            "ops_ceiling": record.ops_ceiling,
        }))?;
        Ok(record)
    }

    pub fn load_container(&self, container_id: &str) -> Result<ContainerRecord, FmsError> {
        let path = self.container_dir(container_id).join("container.json");
        if !path.exists() {
            return Err(FmsError::UnknownContainer(container_id.to_string()));
        }
        let raw = fs::read_to_string(path)?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// Ingest raw bytes into a Container. Hash is identity.
    pub fn ingest_bytes(
        &self,
        container_id: &str,
        filename: &str,
        bytes: &[u8],
    ) -> Result<IngestOutcome, FmsError> {
        self.ingest_bytes_from(container_id, filename, bytes, None)
    }

    /// Ingest raw bytes, recording `path` on the seal as provenance when present.
    pub fn ingest_bytes_from(
        &self,
        container_id: &str,
        filename: &str,
        bytes: &[u8],
        path: Option<&Path>,
    ) -> Result<IngestOutcome, FmsError> {
        let mut container = self.load_container(container_id)?;
        if container.ops_consumed.saturating_add(INGEST_OPS) > container.ops_ceiling {
            self.append_activity(&serde_json::json!({
                "ts": rfc3339_now(),
                "timestamp": rfc3339_now(),
                "action": "ops_ceiling_reject",
                "container_id": container_id,
                "ops_consumed": container.ops_consumed,
                "ops_ceiling": container.ops_ceiling,
                "filename": filename,
            }))?;
            return Err(FmsError::OpsCeiling {
                container_id: container_id.to_string(),
                ops_consumed: container.ops_consumed,
                ops_ceiling: container.ops_ceiling,
            });
        }

        let size_bytes = bytes.len() as u64;
        if size_bytes > MAX_FILE_SIZE {
            return Err(FmsError::FileTooLarge {
                size_bytes,
                limit_bytes: MAX_FILE_SIZE,
            });
        }

        let sha256 = sha256_hex(bytes);
        let filename = sanitize_filename(filename);
        let mime = guess_mime(&filename);

        if self.seal_exists(&sha256) {
            self.verify_reconstruct(&sha256)?;
            self.add_membership(
                container_id,
                &sha256,
                &filename,
                Classification::ExactDuplicate,
                self.family_of_seal(&sha256),
                true,
            )?;
            self.consume_ops(&mut container)?;
            self.append_seal_activity(&sha256, "rejected_duplicate", container_id)?;
            self.append_activity(&serde_json::json!({
                "ts": rfc3339_now(),
                "timestamp": rfc3339_now(),
                "action": "rejected_duplicate",
                "classification": Classification::ExactDuplicate.as_str(),
                "sha256": sha256,
                "container_id": container_id,
                "filename": filename,
                "stored_new_bytes": false,
            }))?;
            return Ok(IngestOutcome::DuplicateKilled { sha256 });
        }

        let (classification, candidate) = self.classify_new(container_id, &filename, bytes)?;
        self.store_seal(&sha256, bytes, &mime, path)?;
        self.append_seal_activity(&sha256, "accepted", container_id)?;
        self.record_filename(&filename, &sha256)?;

        if classification.needs_family_confirmation() {
            let candidate = candidate.expect("non-exact classification has a candidate");
            self.add_membership(
                container_id,
                &sha256,
                &filename,
                classification,
                None,
                false,
            )?;
            self.consume_ops(&mut container)?;
            let proposal = VersionProposal {
                container_id: container_id.to_string(),
                sha256: sha256.clone(),
                filename: filename.clone(),
                classification,
                candidate_family_id: candidate.family_id,
                candidate_sha256: candidate.sha256,
                candidate_filename: candidate.filename,
            };
            self.write_pending_proposal(&proposal)?;
            self.append_activity(&serde_json::json!({
                "ts": rfc3339_now(),
                "action": "version_proposal",
                "classification": classification.as_str(),
                "sha256": sha256,
                "container_id": container_id,
                "filename": filename,
                "candidate_sha256": proposal.candidate_sha256,
                "candidate_family_id": proposal.candidate_family_id,
                "auto_linked": false,
            }))?;
            return Ok(IngestOutcome::NeedsConfirmation { sha256, proposal });
        }

        let family_id = sha256.clone();
        self.add_membership(
            container_id,
            &sha256,
            &filename,
            Classification::New,
            Some(family_id),
            true,
        )?;
        self.consume_ops(&mut container)?;
        self.append_activity(&serde_json::json!({
            "ts": rfc3339_now(),
            "action": "seal_stored",
            "classification": Classification::New.as_str(),
            "sha256": sha256,
            "container_id": container_id,
            "filename": filename,
            "size_bytes": size_bytes,
            "stored_new_bytes": true,
        }))?;
        Ok(IngestOutcome::Sealed {
            sha256,
            classification: Classification::New,
            stored_new_bytes: true,
        })
    }

    /// Ingest a file path into a Container.
    pub fn ingest_path(&self, container_id: &str, path: &Path) -> Result<IngestOutcome, FmsError> {
        if !path.exists() {
            return Err(FmsError::FileNotFound(path.to_path_buf()));
        }
        if !path.is_file() {
            return Err(FmsError::FileUnreadable("not a regular file".into()));
        }
        let bytes = fs::read(path)?;
        let filename = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
        self.ingest_bytes_from(container_id, filename, &bytes, Some(path))
    }

    pub fn load_seal(&self, sha256: &str) -> Result<SealRecord, FmsError> {
        let raw = fs::read_to_string(self.seal_dir(sha256).join("seal.json"))?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// Containers that currently hold a membership edge to this seal.
    pub fn references(&self, sha256: &str) -> Result<Vec<String>, FmsError> {
        let mut out = Vec::new();
        let dir = self.root.join("containers");
        if !dir.exists() {
            return Ok(out);
        }
        for ent in fs::read_dir(dir)? {
            let ent = ent?;
            let container_id = ent.file_name().to_string_lossy().to_string();
            if self
                .memberships(&container_id)?
                .iter()
                .any(|edge| edge.sha256 == sha256)
            {
                out.push(container_id);
            }
        }
        out.sort();
        Ok(out)
    }

    pub fn seal_activity_entries(&self, sha256: &str) -> Result<Vec<serde_json::Value>, FmsError> {
        read_jsonl(&self.seal_dir(sha256).join("activity.jsonl"))
    }

    /// Confirm a pending family link. Does nothing unless a proposal exists.
    pub fn confirm_family_link(
        &self,
        container_id: &str,
        sha256: &str,
    ) -> Result<MembershipEdge, FmsError> {
        let proposal = self.load_pending_proposal(container_id, sha256)?;
        self.set_membership_family(
            container_id,
            sha256,
            Some(proposal.candidate_family_id.clone()),
            true,
        )?;
        self.append_activity(&serde_json::json!({
            "ts": rfc3339_now(),
            "action": "family_link_confirmed",
            "container_id": container_id,
            "sha256": sha256,
            "family_id": proposal.candidate_family_id,
            "classification": proposal.classification.as_str(),
        }))?;
        self.clear_pending_proposal(container_id, sha256)?;
        self.membership_for(container_id, sha256)?
            .ok_or_else(|| FmsError::Isolation("membership missing after confirm".into()))
    }

    /// Decline a pending family link. Seal stays; family stays unlinked to the candidate.
    pub fn decline_family_link(
        &self,
        container_id: &str,
        sha256: &str,
    ) -> Result<MembershipEdge, FmsError> {
        let proposal = self.load_pending_proposal(container_id, sha256)?;
        self.set_membership_family(container_id, sha256, Some(sha256.to_string()), true)?;
        self.append_activity(&serde_json::json!({
            "ts": rfc3339_now(),
            "action": "family_link_declined",
            "container_id": container_id,
            "sha256": sha256,
            "classification": proposal.classification.as_str(),
        }))?;
        self.clear_pending_proposal(container_id, sha256)?;
        self.membership_for(container_id, sha256)?
            .ok_or_else(|| FmsError::Isolation("membership missing after decline".into()))
    }

    /// Read payload bytes and verify `sha256(payload) == sha256`.
    pub fn reconstruct(&self, sha256: &str) -> Result<Vec<u8>, FmsError> {
        self.verify_reconstruct(sha256)?;
        Ok(fs::read(self.payload_path(sha256))?)
    }

    pub fn memberships(&self, container_id: &str) -> Result<Vec<MembershipEdge>, FmsError> {
        let _ = self.load_container(container_id)?;
        read_jsonl(&self.container_dir(container_id).join("members.jsonl"))
    }

    pub fn membership_for(
        &self,
        container_id: &str,
        sha256: &str,
    ) -> Result<Option<MembershipEdge>, FmsError> {
        let mut found = None;
        for edge in self.memberships(container_id)? {
            if edge.sha256 == sha256 {
                found = Some(edge);
            }
        }
        Ok(found)
    }

    pub fn pending_proposal(
        &self,
        container_id: &str,
        sha256: &str,
    ) -> Result<Option<VersionProposal>, FmsError> {
        let path = self.proposal_path(container_id, sha256);
        if !path.exists() {
            return Ok(None);
        }
        let raw = fs::read_to_string(path)?;
        Ok(Some(serde_json::from_str(&raw)?))
    }

    pub fn activity_entries(&self) -> Result<Vec<serde_json::Value>, FmsError> {
        read_jsonl(&self.activity_path())
    }

    pub fn seal_count(&self) -> Result<usize, FmsError> {
        let dir = self.root.join("seals");
        if !dir.exists() {
            return Ok(0);
        }
        let mut n = 0;
        for ent in fs::read_dir(dir)? {
            let ent = ent?;
            if ent.path().join("payload").exists() {
                n += 1;
            }
        }
        Ok(n)
    }

    fn classify_new(
        &self,
        container_id: &str,
        filename: &str,
        bytes: &[u8],
    ) -> Result<(Classification, Option<Candidate>), FmsError> {
        let seals = self.list_seals()?;
        let mut append_hit: Option<Candidate> = None;
        let mut text_hit: Option<Candidate> = None;
        let mut name_hit: Option<Candidate> = None;

        for sha in &seals {
            let payload = self.reconstruct(sha)?;
            let candidate = Candidate {
                sha256: sha.clone(),
                family_id: self.family_of_seal(sha).unwrap_or_else(|| sha.clone()),
                filename: self.filename_for_seal(sha).unwrap_or_else(|| sha.clone()),
            };
            if is_exact_append(bytes, &payload) {
                append_hit = Some(candidate);
                break;
            }
            if text_hit.is_none() && is_same_text_variant(bytes, &payload) {
                text_hit = Some(candidate.clone());
            }
            if name_hit.is_none() && self.filename_seen(filename, sha)? {
                name_hit = Some(candidate);
            }
        }

        if let Some(c) = append_hit {
            return Ok((Classification::ExactAppend, Some(c)));
        }
        if let Some(c) = text_hit {
            return Ok((Classification::SameTextVariant, Some(c)));
        }
        if let Some(c) = name_hit {
            return Ok((Classification::FilenameCollision, Some(c)));
        }

        // Filename collision against this Container's membership even if the
        // Library filename index missed a candidate name.
        for edge in self.memberships(container_id)? {
            if edge.filename == filename && edge.sha256 != sha256_hex(bytes) {
                return Ok((
                    Classification::FilenameCollision,
                    Some(Candidate {
                        family_id: edge
                            .family_id
                            .clone()
                            .unwrap_or_else(|| edge.sha256.clone()),
                        sha256: edge.sha256,
                        filename: edge.filename,
                    }),
                ));
            }
        }

        Ok((Classification::New, None))
    }

    fn store_seal(
        &self,
        sha256: &str,
        bytes: &[u8],
        mime: &str,
        path: Option<&Path>,
    ) -> Result<(), FmsError> {
        let dir = self.seal_dir(sha256);
        if dir.join("payload").exists() {
            return Err(FmsError::SealExists(sha256.to_string()));
        }
        fs::create_dir_all(&dir)?;
        let payload_path = dir.join("payload");
        fs::write(&payload_path, bytes)?;
        let read_back = fs::read(&payload_path)?;
        let reconstructed = sha256_hex(&read_back);
        if reconstructed != sha256 {
            return Err(FmsError::ReconstructMismatch {
                sha256: sha256.to_string(),
            });
        }
        let seal_path = dir.join("seal.json");
        if seal_path.exists() {
            return Err(FmsError::SealExists(sha256.to_string()));
        }
        let record = SealRecord {
            sha256: sha256.to_string(),
            size_bytes: bytes.len() as u64,
            mime: mime.to_string(),
            added_at: rfc3339_now(),
            payload_present: true,
            path: path.map(|p| p.to_string_lossy().into_owned()),
        };
        write_json_atomic(&seal_path, &record)?;
        Ok(())
    }

    fn append_seal_activity(
        &self,
        sha256: &str,
        action: &str,
        container_id: &str,
    ) -> Result<(), FmsError> {
        append_jsonl(
            &self.seal_dir(sha256).join("activity.jsonl"),
            &serde_json::json!({
                "timestamp": rfc3339_now(),
                "action": action,
                "container_id": container_id,
            }),
        )
    }

    fn verify_reconstruct(&self, sha256: &str) -> Result<(), FmsError> {
        let bytes = fs::read(self.payload_path(sha256))?;
        if sha256_hex(&bytes) != sha256 {
            return Err(FmsError::ReconstructMismatch {
                sha256: sha256.to_string(),
            });
        }
        Ok(())
    }

    fn seal_exists(&self, sha256: &str) -> bool {
        self.payload_path(sha256).exists()
    }

    fn add_membership(
        &self,
        container_id: &str,
        sha256: &str,
        filename: &str,
        classification: Classification,
        family_id: Option<String>,
        linked: bool,
    ) -> Result<(), FmsError> {
        let edge = MembershipEdge {
            container_id: container_id.to_string(),
            sha256: sha256.to_string(),
            filename: filename.to_string(),
            family_id,
            classification,
            linked,
        };
        append_jsonl(
            &self.container_dir(container_id).join("members.jsonl"),
            &edge,
        )?;
        self.append_activity(&serde_json::json!({
            "ts": rfc3339_now(),
            "action": "membership_edge",
            "container_id": container_id,
            "sha256": sha256,
            "filename": filename,
            "linked": linked,
        }))?;
        Ok(())
    }

    fn set_membership_family(
        &self,
        container_id: &str,
        sha256: &str,
        family_id: Option<String>,
        linked: bool,
    ) -> Result<(), FmsError> {
        let current = self.membership_for(container_id, sha256)?.ok_or_else(|| {
            FmsError::NoPendingProposal {
                container_id: container_id.to_string(),
                sha256: sha256.to_string(),
            }
        })?;
        let edge = MembershipEdge {
            family_id,
            linked,
            ..current
        };
        append_jsonl(
            &self.container_dir(container_id).join("members.jsonl"),
            &edge,
        )?;
        Ok(())
    }

    fn consume_ops(&self, container: &mut ContainerRecord) -> Result<(), FmsError> {
        container.ops_consumed = container.ops_consumed.saturating_add(INGEST_OPS);
        write_json_atomic(
            &self
                .container_dir(&container.container_id)
                .join("container.json"),
            container,
        )?;
        Ok(())
    }

    fn family_of_seal(&self, sha256: &str) -> Option<String> {
        let containers = fs::read_dir(self.root.join("containers")).ok()?;
        for ent in containers.flatten() {
            let members = ent.path().join("members.jsonl");
            if let Ok(edges) = read_jsonl::<MembershipEdge>(&members) {
                for edge in edges.into_iter().rev() {
                    if edge.sha256 == sha256
                        && let Some(fid) = edge.family_id
                    {
                        return Some(fid);
                    }
                }
            }
        }
        Some(sha256.to_string())
    }

    fn filename_for_seal(&self, sha256: &str) -> Option<String> {
        let path = self.root.join("filenames.jsonl");
        let entries: Vec<FilenameIndex> = read_jsonl(&path).ok()?;
        entries
            .into_iter()
            .rev()
            .find(|e| e.sha256 == sha256)
            .map(|e| e.filename)
    }

    fn filename_seen(&self, filename: &str, sha256: &str) -> Result<bool, FmsError> {
        let entries: Vec<FilenameIndex> = read_jsonl(&self.root.join("filenames.jsonl"))?;
        Ok(entries
            .iter()
            .any(|e| e.filename == filename && e.sha256 == sha256))
    }

    fn record_filename(&self, filename: &str, sha256: &str) -> Result<(), FmsError> {
        append_jsonl(
            &self.root.join("filenames.jsonl"),
            &FilenameIndex {
                filename: filename.to_string(),
                sha256: sha256.to_string(),
            },
        )
    }

    fn write_pending_proposal(&self, proposal: &VersionProposal) -> Result<(), FmsError> {
        let path = self.proposal_path(&proposal.container_id, &proposal.sha256);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        write_json_atomic(&path, proposal)
    }

    fn load_pending_proposal(
        &self,
        container_id: &str,
        sha256: &str,
    ) -> Result<VersionProposal, FmsError> {
        self.pending_proposal(container_id, sha256)?
            .ok_or_else(|| FmsError::NoPendingProposal {
                container_id: container_id.to_string(),
                sha256: sha256.to_string(),
            })
    }

    fn clear_pending_proposal(&self, container_id: &str, sha256: &str) -> Result<(), FmsError> {
        let path = self.proposal_path(container_id, sha256);
        if path.exists() {
            // Leave a resolved marker rather than deleting the proposal file.
            let resolved = path.with_extension("resolved.json");
            fs::rename(&path, resolved)?;
        }
        Ok(())
    }

    fn list_seals(&self) -> Result<Vec<String>, FmsError> {
        let dir = self.root.join("seals");
        let mut out = Vec::new();
        if !dir.exists() {
            return Ok(out);
        }
        for ent in fs::read_dir(dir)? {
            let ent = ent?;
            let name = ent.file_name().to_string_lossy().to_string();
            if ent.path().join("payload").exists() {
                out.push(name);
            }
        }
        out.sort();
        Ok(out)
    }

    fn append_activity(&self, value: &serde_json::Value) -> Result<(), FmsError> {
        append_jsonl(&self.activity_path(), value)
    }

    fn container_dir(&self, container_id: &str) -> PathBuf {
        self.root.join("containers").join(container_id)
    }

    fn seal_dir(&self, sha256: &str) -> PathBuf {
        self.root.join("seals").join(sha256)
    }

    fn payload_path(&self, sha256: &str) -> PathBuf {
        self.seal_dir(sha256).join("payload")
    }

    fn proposal_path(&self, container_id: &str, sha256: &str) -> PathBuf {
        self.container_dir(container_id)
            .join("proposals")
            .join(format!("{sha256}.json"))
    }
}

#[derive(Debug, Clone)]
struct Candidate {
    sha256: String,
    family_id: String,
    filename: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FilenameIndex {
    filename: String,
    sha256: String,
}

/// SHA-256 of raw bytes, lowercase hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// True when one buffer is a strict prefix of the other (exact append).
pub fn is_exact_append(a: &[u8], b: &[u8]) -> bool {
    if a.is_empty() || b.is_empty() || a == b {
        return false;
    }
    if a.len() < b.len() {
        b.starts_with(a)
    } else {
        a.starts_with(b)
    }
}

/// Same text after whitespace normalization, different raw bytes.
pub fn is_same_text_variant(a: &[u8], b: &[u8]) -> bool {
    if a == b {
        return false;
    }
    match (std::str::from_utf8(a), std::str::from_utf8(b)) {
        (Ok(sa), Ok(sb)) => {
            normalize_text(sa) == normalize_text(sb) && !normalize_text(sa).is_empty()
        }
        _ => false,
    }
}

fn normalize_text(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn sanitize_filename(name: &str) -> String {
    Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string()
}

fn guess_mime(filename: &str) -> String {
    match Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "pdf" => "application/pdf",
        "txt" | "md" | "log" => "text/plain",
        "json" | "jsonl" => "application/json",
        "csv" => "text/csv",
        "html" | "htm" => "text/html",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        _ => "application/octet-stream",
    }
    .to_string()
}

fn rfc3339_now() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn write_json_atomic(path: &Path, value: &impl Serialize) -> Result<(), FmsError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(value)?)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn append_jsonl(path: &Path, value: &impl Serialize) -> Result<(), FmsError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    serde_json::to_writer(&mut file, value)?;
    file.write_all(b"\n")?;
    file.sync_all()?;
    Ok(())
}

fn read_jsonl<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Vec<T>, FmsError> {
    if !path.exists() {
        return Ok(Vec::new());
    }
    let file = fs::File::open(path)?;
    let mut out = Vec::new();
    for line in BufReader::new(file).lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        out.push(serde_json::from_str(&line)?);
    }
    Ok(out)
}

fn directories_data_dir() -> Result<PathBuf, FmsError> {
    directories::ProjectDirs::from("", "", "asx-satellite")
        .map(|d| d.data_dir().to_path_buf())
        .ok_or_else(|| FmsError::FileUnreadable("cannot determine data directory".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn store() -> (TempDir, FmsStore) {
        let dir = TempDir::new().expect("temp dir");
        let store = FmsStore::open(dir.path()).expect("open store");
        (dir, store)
    }

    fn container(store: &FmsStore, id: &str) -> ContainerRecord {
        store
            .create_container(id, &format!("ledger_{id}"), 1000)
            .expect("create container")
    }

    #[test]
    fn atomic_new_container_creation() {
        let (_dir, store) = store();
        let rec = store
            .create_container("C1", "ledger_c1", 1000)
            .expect("create");
        assert_eq!(rec.container_id, "C1");
        assert_eq!(rec.ledger_root, "ledger_c1");
        assert_eq!(rec.ops_ceiling, 1000);
        assert_eq!(rec.ops_consumed, 0);
        let again = store
            .create_container("C1", "ledger_other", 3)
            .expect("idempotent");
        assert_eq!(again, rec, "existing container is not mutated");
        let activity = store.activity_entries().unwrap();
        assert!(activity.iter().any(|e| e["action"] == "container_created"));
    }

    #[test]
    fn content_addressed_seal_reconstructs_and_logs_activity() {
        let (_dir, store) = store();
        container(&store, "C1");
        let bytes = b"hello fms";
        let outcome = store.ingest_bytes("C1", "note.txt", bytes).unwrap();
        let sha = sha256_hex(bytes);
        match outcome {
            IngestOutcome::Sealed {
                sha256,
                classification,
                stored_new_bytes,
            } => {
                assert_eq!(sha256, sha);
                assert_eq!(classification, Classification::New);
                assert!(stored_new_bytes);
            }
            other => panic!("expected Sealed, got {other:?}"),
        }
        let reconstructed = store.reconstruct(&sha).unwrap();
        assert_eq!(reconstructed, bytes);
        assert_eq!(sha256_hex(&reconstructed), sha);
        let members = store.memberships("C1").unwrap();
        assert_eq!(members.len(), 1);
        assert_eq!(members[0].sha256, sha);
        assert_eq!(members[0].container_id, "C1");
        let activity = fs::read_to_string(store.activity_path()).unwrap();
        assert!(activity.contains("seal_stored"));
        assert!(activity.contains(&sha));
        assert!(activity.contains("membership_edge"));
        let lines_before = activity.lines().count();
        store.ingest_bytes("C1", "note.txt", bytes).unwrap();
        let activity_after = fs::read_to_string(store.activity_path()).unwrap();
        assert!(
            activity_after.starts_with(&activity),
            "activity.jsonl is append-only"
        );
        assert!(activity_after.lines().count() > lines_before);
    }

    #[test]
    fn kill_at_source_exact_duplicate() {
        let (_dir, store) = store();
        container(&store, "C1");
        container(&store, "C2");
        let bytes = b"same payload";
        store.ingest_bytes("C1", "a.txt", bytes).unwrap();
        assert_eq!(store.seal_count().unwrap(), 1);
        let payload_path = store
            .root()
            .join("seals")
            .join(sha256_hex(bytes))
            .join("payload");
        let before = fs::read(&payload_path).unwrap();
        let outcome = store.ingest_bytes("C2", "copy.txt", bytes).unwrap();
        match outcome {
            IngestOutcome::DuplicateKilled { sha256 } => {
                assert_eq!(sha256, sha256_hex(bytes));
            }
            other => panic!("expected DuplicateKilled, got {other:?}"),
        }
        assert_eq!(store.seal_count().unwrap(), 1, "no duplicate storage");
        assert_eq!(
            fs::read(&payload_path).unwrap(),
            before,
            "seal bytes unchanged"
        );
        let c2 = store.memberships("C2").unwrap();
        assert_eq!(c2.len(), 1);
        assert_eq!(c2[0].sha256, sha256_hex(bytes));
        let activity = fs::read_to_string(store.activity_path()).unwrap();
        assert!(activity.contains("rejected_duplicate"));
        assert!(activity.contains("EXACT_DUPLICATE"));
        let sha = sha256_hex(bytes);
        let seal_log = store.seal_activity_entries(&sha).unwrap();
        assert_eq!(seal_log[0]["action"], "accepted");
        assert_eq!(seal_log[0]["container_id"], "C1");
        assert_eq!(seal_log[1]["action"], "rejected_duplicate");
        assert_eq!(seal_log[1]["container_id"], "C2");
        let refs = store.references(&sha).unwrap();
        assert_eq!(refs, vec!["C1".to_string(), "C2".to_string()]);
        let seal = store.load_seal(&sha).unwrap();
        assert!(seal.payload_present);
        assert!(seal.path.is_none());
        let seal_json =
            fs::read_to_string(store.root().join("seals").join(&sha).join("seal.json")).unwrap();
        assert!(!seal_json.contains("space_id"));
    }

    #[test]
    fn exact_append_requires_confirmation_before_family_link() {
        let (_dir, store) = store();
        container(&store, "C1");
        store.ingest_bytes("C1", "doc.txt", b"hello").unwrap();
        let outcome = store.ingest_bytes("C1", "doc.txt", b"hello world").unwrap();
        let sha = sha256_hex(b"hello world");
        let proposal = match outcome {
            IngestOutcome::NeedsConfirmation { sha256, proposal } => {
                assert_eq!(sha256, sha);
                assert_eq!(proposal.classification, Classification::ExactAppend);
                proposal
            }
            other => panic!("expected NeedsConfirmation, got {other:?}"),
        };
        let edge = store.membership_for("C1", &sha).unwrap().unwrap();
        assert!(!edge.linked, "must not auto-link family");
        assert!(edge.family_id.is_none());
        assert!(store.pending_proposal("C1", &sha).unwrap().is_some());
        assert_eq!(store.reconstruct(&sha).unwrap(), b"hello world");
        let confirmed = store.confirm_family_link("C1", &sha).unwrap();
        assert!(confirmed.linked);
        assert_eq!(
            confirmed.family_id.as_deref(),
            Some(proposal.candidate_family_id.as_str())
        );
        assert!(store.pending_proposal("C1", &sha).unwrap().is_none());
    }

    #[test]
    fn filename_collision_requires_confirmation_before_family_link() {
        let (_dir, store) = store();
        container(&store, "C1");
        store
            .ingest_bytes("C1", "report.txt", b"version-one")
            .unwrap();
        let outcome = store
            .ingest_bytes("C1", "report.txt", b"version-two")
            .unwrap();
        let sha = sha256_hex(b"version-two");
        match outcome {
            IngestOutcome::NeedsConfirmation { proposal, .. } => {
                assert_eq!(proposal.classification, Classification::FilenameCollision);
            }
            other => panic!("expected NeedsConfirmation, got {other:?}"),
        }
        let edge = store.membership_for("C1", &sha).unwrap().unwrap();
        assert!(!edge.linked);
        store.decline_family_link("C1", &sha).unwrap();
        let declined = store.membership_for("C1", &sha).unwrap().unwrap();
        assert_eq!(declined.family_id.as_deref(), Some(sha.as_str()));
        assert_ne!(
            declined.family_id.as_deref(),
            Some(sha256_hex(b"version-one").as_str())
        );
    }

    #[test]
    fn same_text_variant_requires_confirmation() {
        let (_dir, store) = store();
        container(&store, "C1");
        store.ingest_bytes("C1", "a.txt", b"hello   world").unwrap();
        let outcome = store.ingest_bytes("C1", "b.txt", b"hello world").unwrap();
        match outcome {
            IngestOutcome::NeedsConfirmation { proposal, .. } => {
                assert_eq!(proposal.classification, Classification::SameTextVariant);
            }
            other => panic!("expected NeedsConfirmation, got {other:?}"),
        }
    }

    #[test]
    fn ops_ceiling_and_container_isolation() {
        let (_dir, store) = store();
        store.create_container("LOW", "ledger_low", 1).unwrap();
        store
            .create_container("OTHER", "ledger_other", 1000)
            .unwrap();
        store.ingest_bytes("LOW", "one.txt", b"one").unwrap();
        let err = store.ingest_bytes("LOW", "two.txt", b"two").unwrap_err();
        match err {
            FmsError::OpsCeiling {
                container_id,
                ops_consumed,
                ops_ceiling,
            } => {
                assert_eq!(container_id, "LOW");
                assert_eq!(ops_consumed, 1);
                assert_eq!(ops_ceiling, 1);
            }
            other => panic!("expected OpsCeiling, got {other:?}"),
        }
        assert_eq!(store.memberships("LOW").unwrap().len(), 1);
        store.ingest_bytes("OTHER", "two.txt", b"two").unwrap();
        assert_eq!(store.memberships("OTHER").unwrap().len(), 1);
        assert!(store.memberships("MISSING").is_err());
        let isolated = store.memberships("LOW").unwrap();
        assert!(isolated.iter().all(|e| e.container_id == "LOW"));
        assert!(
            store
                .memberships("OTHER")
                .unwrap()
                .iter()
                .all(|e| e.container_id == "OTHER")
        );
    }

    #[test]
    fn existing_seal_is_not_mutated_on_duplicate() {
        let (_dir, store) = store();
        container(&store, "C1");
        let bytes = b"immutable";
        store.ingest_bytes("C1", "x.bin", bytes).unwrap();
        let sha = sha256_hex(bytes);
        let seal_json = store.root().join("seals").join(&sha).join("seal.json");
        let before = fs::read_to_string(&seal_json).unwrap();
        store.ingest_bytes("C1", "y.bin", bytes).unwrap();
        let after = fs::read_to_string(&seal_json).unwrap();
        assert_eq!(before, after);
    }

    #[test]
    fn seal_json_has_required_fields_and_path_provenance() {
        let (dir, store) = store();
        container(&store, "C1");
        let path = dir.path().join("brief.txt");
        fs::write(&path, b"brief body").unwrap();
        store.ingest_path("C1", &path).unwrap();
        let sha = sha256_hex(b"brief body");
        let seal = store.load_seal(&sha).unwrap();
        assert_eq!(seal.sha256, sha);
        assert_eq!(seal.size_bytes, 10);
        assert_eq!(seal.mime, "text/plain");
        assert!(!seal.added_at.is_empty());
        assert!(seal.payload_present);
        assert_eq!(seal.path.as_deref(), Some(path.to_string_lossy().as_ref()));
        let reconstructed = store.reconstruct(&sha).unwrap();
        assert_eq!(reconstructed.len() as u64, seal.size_bytes);
        let log = store.seal_activity_entries(&sha).unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0]["action"], "accepted");
        assert_eq!(log[0]["container_id"], "C1");
    }

    #[test]
    fn two_containers_share_one_payload_without_overwriting_seal() {
        let (_dir, store) = store();
        container(&store, "ct_0042");
        container(&store, "ct_0043");
        let bytes = b"shared payload";
        store.ingest_bytes("ct_0042", "a.txt", bytes).unwrap();
        let sha = sha256_hex(bytes);
        let seal_before =
            fs::read_to_string(store.root().join("seals").join(&sha).join("seal.json")).unwrap();
        store.ingest_bytes("ct_0043", "b.txt", bytes).unwrap();
        let seal_after =
            fs::read_to_string(store.root().join("seals").join(&sha).join("seal.json")).unwrap();
        assert_eq!(seal_before, seal_after, "seal.json is immutable");
        assert_eq!(store.seal_count().unwrap(), 1);
        assert_eq!(store.reconstruct(&sha).unwrap(), bytes);
        assert_eq!(
            store.references(&sha).unwrap(),
            vec!["ct_0042".to_string(), "ct_0043".to_string()]
        );
        assert_eq!(store.memberships("ct_0042").unwrap()[0].sha256, sha);
        assert_eq!(store.memberships("ct_0043").unwrap()[0].sha256, sha);
    }

    #[test]
    fn sha256_identity_is_bytes_not_filename() {
        assert_eq!(
            sha256_hex(b"hello world"),
            "b94d27b9934d3e08a52e52d7da7dabfac484efe37a5380ee9088f7ace2efcde9"
        );
        assert!(is_exact_append(b"hello", b"hello world"));
        assert!(!is_exact_append(b"hello", b"hello"));
        assert!(is_same_text_variant(b"a  b", b"a b"));
    }
}
