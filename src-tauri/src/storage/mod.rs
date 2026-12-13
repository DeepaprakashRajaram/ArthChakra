pub mod vault;

use std::fs;
use std::path::{Path, PathBuf};
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use uuid::Uuid;
use crate::models::{ArthError, AuditLogEntry, CaseRecord, EvidenceFileRecord, Result};
use vault::{sha256_str_hex, stream_to_readonly_vault};

const SCHEMA_SQL: &str = include_str!("schema.sql");

pub struct Storage {
    conn: Connection,
    workspace_dir: PathBuf,
}

impl Storage {
    pub fn open(workspace_dir: &Path) -> Result<Self> {
        fs::create_dir_all(workspace_dir)?;
        fs::create_dir_all(workspace_dir.join("evidence_vault"))?;
        fs::create_dir_all(workspace_dir.join("ocr_crops"))?;
        let db_path = workspace_dir.join("case.sqlite");
        let conn = Connection::open(db_path)?;
        conn.execute_batch("PRAGMA journal_mode = WAL; PRAGMA busy_timeout = 5000;")?;
        conn.execute_batch(SCHEMA_SQL)?;
        Ok(Self {
            conn,
            workspace_dir: workspace_dir.to_path_buf(),
        })
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn conn_mut(&mut self) -> &mut Connection {
        &mut self.conn
    }

    pub fn workspace_dir(&self) -> &Path {
        &self.workspace_dir
    }

    pub fn vault_dir(&self) -> PathBuf {
        self.workspace_dir.join("evidence_vault")
    }

    pub fn ocr_crops_dir(&self) -> PathBuf {
        self.workspace_dir.join("ocr_crops")
    }

    pub fn create_case(
        &self,
        ncrp_ack_no: Option<&str>,
        fir_number: Option<&str>,
        police_station: &str,
        investigating_officer: &str,
        notes: Option<&str>,
    ) -> Result<CaseRecord> {
        let case_id = Uuid::now_v7().to_string();
        let created_at_utc = Utc::now().to_rfc3339();
        self.conn.execute(
            "INSERT INTO cases (case_id, ncrp_ack_no, fir_number, police_station, investigating_officer, created_at_utc, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                case_id,
                ncrp_ack_no,
                fir_number,
                police_station,
                investigating_officer,
                created_at_utc,
                notes
            ],
        )?;
        Ok(CaseRecord {
            case_id,
            ncrp_ack_no: ncrp_ack_no.map(str::to_string),
            fir_number: fir_number.map(str::to_string),
            police_station: police_station.to_string(),
            investigating_officer: investigating_officer.to_string(),
            created_at_utc,
            notes: notes.map(str::to_string),
        })
    }

    pub fn list_cases(&self) -> Result<Vec<CaseRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT case_id, ncrp_ack_no, fir_number, police_station, investigating_officer, created_at_utc, notes
             FROM cases ORDER BY created_at_utc DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(CaseRecord {
                    case_id: r.get(0)?,
                    ncrp_ack_no: r.get(1)?,
                    fir_number: r.get(2)?,
                    police_station: r.get(3)?,
                    investigating_officer: r.get(4)?,
                    created_at_utc: r.get(5)?,
                    notes: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_case(&self, case_id: &str) -> Result<CaseRecord> {
        self.conn
            .query_row(
                "SELECT case_id, ncrp_ack_no, fir_number, police_station, investigating_officer, created_at_utc, notes
                 FROM cases WHERE case_id = ?1",
                params![case_id],
                |r| {
                    Ok(CaseRecord {
                        case_id: r.get(0)?,
                        ncrp_ack_no: r.get(1)?,
                        fir_number: r.get(2)?,
                        police_station: r.get(3)?,
                        investigating_officer: r.get(4)?,
                        created_at_utc: r.get(5)?,
                        notes: r.get(6)?,
                    })
                },
            )
            .map_err(ArthError::from)
    }

    pub fn ingest_evidence_file(
        &self,
        case_id: &str,
        source_path: &Path,
        source_type: &str,
        bank_or_provider: Option<&str>,
        was_password_locked: bool,
        ingested_by: &str,
    ) -> Result<EvidenceFileRecord> {
        let (sha256_hex, file_size_bytes, vault_rel_path) =
            stream_to_readonly_vault(source_path, &self.vault_dir())?;
        let evidence_file_id = Uuid::now_v7().to_string();
        let original_filename = source_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("evidence.bin")
            .to_string();
        let ingested_at_utc = Utc::now().to_rfc3339();
        let locked_int: i64 = if was_password_locked { 1 } else { 0 };

        self.conn.execute_batch("SAVEPOINT ingest_ev")?;
        let res = (|| -> Result<()> {
            self.conn.execute(
                "INSERT INTO evidence_files (
                    evidence_file_id, case_id, original_filename, source_type, bank_or_provider,
                    sha256_hex, file_size_bytes, vault_rel_path, was_password_locked, ingested_by, ingested_at_utc
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![
                    evidence_file_id,
                    case_id,
                    original_filename,
                    source_type,
                    bank_or_provider,
                    sha256_hex,
                    file_size_bytes,
                    vault_rel_path,
                    locked_int,
                    ingested_by,
                    ingested_at_utc
                ],
            )?;

            let payload = serde_json::json!({
                "evidence_file_id": evidence_file_id,
                "original_filename": original_filename,
                "source_type": source_type,
                "sha256_hex": sha256_hex,
                "file_size_bytes": file_size_bytes,
            })
            .to_string();
            self.append_audit_log(
                case_id,
                ingested_by,
                "FILE_IMPORT",
                Some("evidence_files"),
                Some(&evidence_file_id),
                &payload,
            )?;
            Ok(())
        })();

        match res {
            Ok(()) => self.conn.execute_batch("RELEASE SAVEPOINT ingest_ev")?,
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK TO SAVEPOINT ingest_ev; RELEASE SAVEPOINT ingest_ev");
                return Err(e);
            }
        }

        Ok(EvidenceFileRecord {
            evidence_file_id,
            case_id: case_id.to_string(),
            original_filename,
            source_type: source_type.to_string(),
            bank_or_provider: bank_or_provider.map(str::to_string),
            sha256_hex,
            file_size_bytes,
            vault_rel_path,
            was_password_locked: locked_int,
            ingested_by: ingested_by.to_string(),
            ingested_at_utc,
        })
    }

    pub fn list_evidence_files(&self, case_id: &str) -> Result<Vec<EvidenceFileRecord>> {
        let mut stmt = self.conn.prepare(
            "SELECT evidence_file_id, case_id, original_filename, source_type, bank_or_provider,
                    sha256_hex, file_size_bytes, vault_rel_path, was_password_locked, ingested_by, ingested_at_utc
             FROM evidence_files WHERE case_id = ?1 ORDER BY ingested_at_utc ASC",
        )?;
        let rows = stmt
            .query_map(params![case_id], |r| {
                Ok(EvidenceFileRecord {
                    evidence_file_id: r.get(0)?,
                    case_id: r.get(1)?,
                    original_filename: r.get(2)?,
                    source_type: r.get(3)?,
                    bank_or_provider: r.get(4)?,
                    sha256_hex: r.get(5)?,
                    file_size_bytes: r.get(6)?,
                    vault_rel_path: r.get(7)?,
                    was_password_locked: r.get(8)?,
                    ingested_by: r.get(9)?,
                    ingested_at_utc: r.get(10)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn append_audit_log(
        &self,
        case_id: &str,
        actor_id: &str,
        action_type: &str,
        target_table: Option<&str>,
        target_record_id: Option<&str>,
        payload_json: &str,
    ) -> Result<AuditLogEntry> {
        let prev_entry_sha256: String = self
            .conn
            .query_row(
                "SELECT entry_sha256 FROM audit_log WHERE case_id = ?1 ORDER BY audit_id DESC LIMIT 1",
                params![case_id],
                |r| r.get(0),
            )
            .optional()?
            .unwrap_or_else(|| "0".repeat(64));

        let timestamp_utc = Utc::now().to_rfc3339();
        let canonical = serde_json::json!([
            prev_entry_sha256,
            case_id,
            actor_id,
            action_type,
            target_table,
            target_record_id,
            payload_json,
            timestamp_utc,
        ])
        .to_string();
        let entry_sha256 = sha256_str_hex(&[&canonical]);

        self.conn.execute(
            "INSERT INTO audit_log (
                case_id, actor_id, action_type, target_table, target_record_id,
                payload_json, prev_entry_sha256, entry_sha256, timestamp_utc
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                case_id,
                actor_id,
                action_type,
                target_table,
                target_record_id,
                payload_json,
                prev_entry_sha256,
                entry_sha256,
                timestamp_utc
            ],
        )?;
        let audit_id = self.conn.last_insert_rowid();

        Ok(AuditLogEntry {
            audit_id,
            case_id: case_id.to_string(),
            actor_id: actor_id.to_string(),
            action_type: action_type.to_string(),
            target_table: target_table.map(str::to_string),
            target_record_id: target_record_id.map(str::to_string),
            payload_json: payload_json.to_string(),
            prev_entry_sha256,
            entry_sha256,
            timestamp_utc,
        })
    }

    pub fn verify_audit_chain(&self, case_id: &str) -> Result<usize> {
        let mut stmt = self.conn.prepare(
            "SELECT audit_id, actor_id, action_type, target_table, target_record_id,
                    payload_json, prev_entry_sha256, entry_sha256, timestamp_utc
             FROM audit_log WHERE case_id = ?1 ORDER BY audit_id ASC",
        )?;
        let mut expected_prev = "0".repeat(64);
        let mut count = 0usize;

        type AuditVerifyRow = (
            i64,
            String,
            String,
            Option<String>,
            Option<String>,
            String,
            String,
            String,
            String,
        );
        let rows = stmt.query_map(params![case_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ))
        })?;

        for row in rows {
            let (
                audit_id,
                actor_id,
                action_type,
                target_table,
                target_record_id,
                payload_json,
                prev_sha,
                entry_sha,
                ts,
            ): AuditVerifyRow = row?;
            if prev_sha != expected_prev {
                return Err(ArthError::AuditChainBroken(format!(
                    "audit_id {audit_id}: prev_entry_sha256 mismatch"
                )));
            }
            let canonical = serde_json::json!([
                prev_sha,
                case_id,
                actor_id,
                action_type,
                target_table,
                target_record_id,
                payload_json,
                ts,
            ])
            .to_string();
            let recomputed = sha256_str_hex(&[&canonical]);
            if recomputed != entry_sha {
                return Err(ArthError::AuditChainBroken(format!(
                    "audit_id {audit_id}: entry_sha256 mismatch"
                )));
            }
            expected_prev = entry_sha;
            count += 1;
        }
        Ok(count)
    }
}

#[cfg(test)]
mod tests;
