//! Officer authentication.
//!
//! * Passwords are hashed with Argon2id (OWASP parameters) and a per-user random salt; only the PHC string is stored.
//! * Failed attempts are counted in the database, so lockout survives an app restart.
//! * Unknown usernames cost the same CPU time as wrong passwords and return the same error (no user enumeration).
//! * The session lives in process memory only and expires after `IDLE_TIMEOUT`.
//! * The first officer is created through `create_first_officer`, which refuses to run once any officer exists.

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::Argon2;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use uuid::Uuid;

pub const IDLE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
pub const MAX_FAILED_ATTEMPTS: i64 = 5;
pub const LOCKOUT_SECS: i64 = 5 * 60;
pub const SESSION_REQUIRED: &str = "SESSION_REQUIRED";

const AUTH_SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS officers (
    officer_id       TEXT PRIMARY KEY,
    username         TEXT NOT NULL UNIQUE,
    display_name     TEXT NOT NULL,
    password_hash    TEXT NOT NULL,
    failed_attempts  INTEGER NOT NULL DEFAULT 0,
    locked_until     INTEGER NOT NULL DEFAULT 0,
    created_at_utc   TEXT NOT NULL,
    role             TEXT NOT NULL DEFAULT 'admin' CHECK (role IN ('admin', 'officer')),
    active           INTEGER NOT NULL DEFAULT 1,
    must_change      INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS auth_events (
    event_id   INTEGER PRIMARY KEY AUTOINCREMENT,
    at_utc     TEXT NOT NULL,
    username   TEXT NOT NULL,
    event      TEXT NOT NULL,
    ok         INTEGER NOT NULL
);";

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SessionInfo {
    pub officer_id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub must_change_password: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct OfficerRecord {
    pub officer_id: String,
    pub username: String,
    pub display_name: String,
    pub role: String,
    pub active: bool,
    pub locked: bool,
    pub must_change_password: bool,
    pub created_at_utc: String,
}

pub const ROLE_ADMIN: &str = "admin";
pub const ROLE_OFFICER: &str = "officer";

#[derive(Debug, Clone, Serialize)]
pub struct AuthStatus {
    pub initialized: bool,
    pub session: Option<SessionInfo>,
    pub idle_timeout_secs: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AuthError {
    Invalid,
    Locked { retry_in_secs: i64 },
    Policy(String),
    Disabled,
    Forbidden(String),
    NotFound,
    AlreadyInitialized,
    Internal(String),
}

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthError::Invalid => write!(f, "Invalid username or password."),
            AuthError::Locked { retry_in_secs } => write!(
                f,
                "Too many failed attempts. Try again in {} min.",
                (retry_in_secs + 59) / 60
            ),
            AuthError::Policy(m) | AuthError::Forbidden(m) => write!(f, "{m}"),
            AuthError::Disabled => write!(f, "This account is disabled. Contact an administrator."),
            AuthError::NotFound => write!(f, "That officer account no longer exists."),
            AuthError::AlreadyInitialized => write!(f, "An officer account already exists. Sign in instead."),
            AuthError::Internal(_) => write!(f, "Authentication is unavailable. Check the application log."),
        }
    }
}

impl From<rusqlite::Error> for AuthError {
    fn from(e: rusqlite::Error) -> Self {
        AuthError::Internal(e.to_string())
    }
}

pub fn ensure_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(AUTH_SCHEMA)?;
    // Databases created before roles existed: the only account there is the first officer, so it becomes admin.
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(officers)")?
        .query_map([], |r| r.get::<_, String>(1))?
        .collect::<Result<_, _>>()?;
    for (name, ddl) in [
        ("role", "ALTER TABLE officers ADD COLUMN role TEXT NOT NULL DEFAULT 'admin'"),
        ("active", "ALTER TABLE officers ADD COLUMN active INTEGER NOT NULL DEFAULT 1"),
        ("must_change", "ALTER TABLE officers ADD COLUMN must_change INTEGER NOT NULL DEFAULT 0"),
    ] {
        if !cols.iter().any(|c| c == name) {
            conn.execute_batch(ddl)?;
        }
    }
    Ok(())
}

pub fn officer_count(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("SELECT COUNT(*) FROM officers", [], |r| r.get(0))
}

pub fn normalize_username(raw: &str) -> Result<String, AuthError> {
    let u = raw.trim().to_lowercase();
    let ok = (3..=32).contains(&u.len())
        && u.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    if ok {
        Ok(u)
    } else {
        Err(AuthError::Policy(
            "Username must be 3–32 characters: letters, digits, dot, dash or underscore.".into(),
        ))
    }
}

pub fn validate_password(password: &str, username: &str) -> Result<(), AuthError> {
    let n = password.chars().count();
    if n < 12 {
        return Err(AuthError::Policy("Password must be at least 12 characters.".into()));
    }
    if n > 128 {
        return Err(AuthError::Policy("Password must be at most 128 characters.".into()));
    }
    if password.to_lowercase().contains(username) {
        return Err(AuthError::Policy("Password must not contain the username.".into()));
    }
    let classes = [
        password.chars().any(|c| c.is_lowercase()),
        password.chars().any(|c| c.is_uppercase()),
        password.chars().any(|c| c.is_ascii_digit()),
        password.chars().any(|c| !c.is_alphanumeric()),
    ]
    .iter()
    .filter(|b| **b)
    .count();
    if classes < 3 {
        return Err(AuthError::Policy(
            "Use at least three of: lowercase, uppercase, digits, symbols.".into(),
        ));
    }
    Ok(())
}

fn hash_password(password: &str) -> Result<String, AuthError> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| AuthError::Internal(e.to_string()))
}

fn verify_hash(password: &str, phc: &str) -> bool {
    PasswordHash::new(phc)
        .map(|parsed| Argon2::default().verify_password(password.as_bytes(), &parsed).is_ok())
        .unwrap_or(false)
}

/// Verified against when the username does not exist, so timing does not reveal valid usernames.
fn dummy_hash() -> &'static str {
    static H: OnceLock<String> = OnceLock::new();
    H.get_or_init(|| hash_password("dummy-password-for-timing-equalisation").unwrap_or_default())
}

fn log_event(conn: &Connection, username: &str, event: &str, ok: bool) {
    let _ = conn.execute(
        "INSERT INTO auth_events (at_utc, username, event, ok) VALUES (?1, ?2, ?3, ?4)",
        params![Utc::now().to_rfc3339(), username, event, ok as i64],
    );
}

pub fn create_first_officer(
    conn: &mut Connection,
    username: &str,
    display_name: &str,
    password: &str,
) -> Result<SessionInfo, AuthError> {
    let username = normalize_username(username)?;
    let display_name = display_name.trim();
    if display_name.is_empty() || display_name.chars().count() > 80 {
        return Err(AuthError::Policy("Enter the officer's name and rank (up to 80 characters).".into()));
    }
    validate_password(password, &username)?;
    let hash = hash_password(password)?;
    let tx = conn.transaction()?;
    if officer_count(&tx)? > 0 {
        return Err(AuthError::AlreadyInitialized);
    }
    let officer_id = Uuid::now_v7().to_string();
    tx.execute(
        "INSERT INTO officers (officer_id, username, display_name, password_hash, created_at_utc, role) VALUES (?1, ?2, ?3, ?4, ?5, 'admin')",
        params![officer_id, username, display_name, hash, Utc::now().to_rfc3339()],
    )?;
    tx.commit()?;
    log_event(conn, &username, "account_created", true);
    Ok(SessionInfo {
        officer_id,
        username,
        display_name: display_name.to_string(),
        role: ROLE_ADMIN.into(),
        must_change_password: false,
    })
}

pub fn verify_login(
    conn: &Connection,
    username: &str,
    password: &str,
    now_epoch: i64,
) -> Result<SessionInfo, AuthError> {
    let username = username.trim().to_lowercase();
    #[allow(clippy::type_complexity)]
    let row: Option<(String, String, String, i64, i64, String, i64, i64)> = conn
        .query_row(
            "SELECT officer_id, display_name, password_hash, failed_attempts, locked_until, role, active, must_change FROM officers WHERE username = ?1",
            params![username],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?)),
        )
        .optional()?;

    let Some((officer_id, display_name, phc, failed, locked_until, role, active, must_change)) = row else {
        let _ = verify_hash(password, dummy_hash());
        log_event(conn, &username, "login_unknown_user", false);
        return Err(AuthError::Invalid);
    };

    if locked_until > now_epoch {
        log_event(conn, &username, "login_while_locked", false);
        return Err(AuthError::Locked { retry_in_secs: locked_until - now_epoch });
    }

    if verify_hash(password, &phc) {
        conn.execute(
            "UPDATE officers SET failed_attempts = 0, locked_until = 0 WHERE officer_id = ?1",
            params![officer_id],
        )?;
        // Checked only after the password is proven, so a disabled account is not discoverable without its password.
        if active == 0 {
            log_event(conn, &username, "login_disabled", false);
            return Err(AuthError::Disabled);
        }
        log_event(conn, &username, "login", true);
        return Ok(SessionInfo { officer_id, username, display_name, role, must_change_password: must_change != 0 });
    }

    let failed = failed + 1;
    if failed >= MAX_FAILED_ATTEMPTS {
        conn.execute(
            "UPDATE officers SET failed_attempts = 0, locked_until = ?1 WHERE officer_id = ?2",
            params![now_epoch + LOCKOUT_SECS, officer_id],
        )?;
        log_event(conn, &username, "locked_out", false);
        return Err(AuthError::Locked { retry_in_secs: LOCKOUT_SECS });
    }
    conn.execute(
        "UPDATE officers SET failed_attempts = ?1 WHERE officer_id = ?2",
        params![failed, officer_id],
    )?;
    log_event(conn, &username, "login_bad_password", false);
    Err(AuthError::Invalid)
}

fn parse_role(role: &str) -> Result<&'static str, AuthError> {
    match role {
        ROLE_ADMIN => Ok(ROLE_ADMIN),
        ROLE_OFFICER => Ok(ROLE_OFFICER),
        _ => Err(AuthError::Policy("Role must be admin or officer.".into())),
    }
}

fn active_admin_count_excluding(conn: &Connection, officer_id: &str) -> Result<i64, AuthError> {
    Ok(conn.query_row(
        "SELECT COUNT(*) FROM officers WHERE role = 'admin' AND active = 1 AND officer_id <> ?1",
        params![officer_id],
        |r| r.get(0),
    )?)
}

fn load_officer(conn: &Connection, officer_id: &str) -> Result<(String, String, i64), AuthError> {
    conn.query_row(
        "SELECT username, role, active FROM officers WHERE officer_id = ?1",
        params![officer_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )
    .optional()?
    .ok_or(AuthError::NotFound)
}

pub fn list_officers(conn: &Connection, now_epoch: i64) -> Result<Vec<OfficerRecord>, AuthError> {
    let mut stmt = conn.prepare(
        "SELECT officer_id, username, display_name, role, active, locked_until, must_change, created_at_utc
         FROM officers ORDER BY created_at_utc ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(OfficerRecord {
                officer_id: r.get(0)?,
                username: r.get(1)?,
                display_name: r.get(2)?,
                role: r.get(3)?,
                active: r.get::<_, i64>(4)? != 0,
                locked: r.get::<_, i64>(5)? > now_epoch,
                must_change_password: r.get::<_, i64>(6)? != 0,
                created_at_utc: r.get(7)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Admin-created accounts start with a temporary password that the officer must replace at first sign-in.
pub fn create_officer(
    conn: &Connection,
    actor: &str,
    username: &str,
    display_name: &str,
    role: &str,
    temp_password: &str,
) -> Result<(), AuthError> {
    let username = normalize_username(username)?;
    let role = parse_role(role)?;
    let display_name = display_name.trim();
    if display_name.is_empty() || display_name.chars().count() > 80 {
        return Err(AuthError::Policy("Enter the officer's name and rank (up to 80 characters).".into()));
    }
    validate_password(temp_password, &username)?;
    let exists: i64 = conn.query_row("SELECT COUNT(*) FROM officers WHERE username = ?1", params![username], |r| r.get(0))?;
    if exists > 0 {
        return Err(AuthError::Policy("That username is already taken.".into()));
    }
    conn.execute(
        "INSERT INTO officers (officer_id, username, display_name, password_hash, created_at_utc, role, must_change)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)",
        params![Uuid::now_v7().to_string(), username, display_name, hash_password(temp_password)?, Utc::now().to_rfc3339(), role],
    )?;
    log_event(conn, actor, &format!("created_officer:{username}:{role}"), true);
    Ok(())
}

pub fn set_active(conn: &Connection, actor: &SessionInfo, target_id: &str, active: bool) -> Result<(), AuthError> {
    let (username, role, was_active) = load_officer(conn, target_id)?;
    if target_id == actor.officer_id && !active {
        return Err(AuthError::Forbidden("You cannot disable your own account.".into()));
    }
    if !active && role == ROLE_ADMIN && was_active != 0 && active_admin_count_excluding(conn, target_id)? == 0 {
        return Err(AuthError::Forbidden("At least one active administrator must remain.".into()));
    }
    conn.execute("UPDATE officers SET active = ?1 WHERE officer_id = ?2", params![active as i64, target_id])?;
    log_event(conn, &actor.username, &format!("{}:{username}", if active { "enabled_officer" } else { "disabled_officer" }), true);
    Ok(())
}

pub fn set_role(conn: &Connection, actor: &SessionInfo, target_id: &str, role: &str) -> Result<(), AuthError> {
    let role = parse_role(role)?;
    let (username, old_role, active) = load_officer(conn, target_id)?;
    if old_role == ROLE_ADMIN && role != ROLE_ADMIN && active != 0 && active_admin_count_excluding(conn, target_id)? == 0 {
        return Err(AuthError::Forbidden("At least one active administrator must remain.".into()));
    }
    conn.execute("UPDATE officers SET role = ?1 WHERE officer_id = ?2", params![role, target_id])?;
    log_event(conn, &actor.username, &format!("role_changed:{username}:{role}"), true);
    Ok(())
}

pub fn reset_password(conn: &Connection, actor: &SessionInfo, target_id: &str, temp_password: &str) -> Result<(), AuthError> {
    if target_id == actor.officer_id {
        return Err(AuthError::Forbidden("Use Change password for your own account.".into()));
    }
    let (username, _, _) = load_officer(conn, target_id)?;
    validate_password(temp_password, &username)?;
    conn.execute(
        "UPDATE officers SET password_hash = ?1, must_change = 1, failed_attempts = 0, locked_until = 0 WHERE officer_id = ?2",
        params![hash_password(temp_password)?, target_id],
    )?;
    log_event(conn, &actor.username, &format!("password_reset:{username}"), true);
    Ok(())
}

pub fn unlock_officer(conn: &Connection, actor: &SessionInfo, target_id: &str) -> Result<(), AuthError> {
    let (username, _, _) = load_officer(conn, target_id)?;
    conn.execute("UPDATE officers SET failed_attempts = 0, locked_until = 0 WHERE officer_id = ?1", params![target_id])?;
    log_event(conn, &actor.username, &format!("unlocked_officer:{username}"), true);
    Ok(())
}

/// The current password is re-verified through the normal login path, so guessing it here counts toward lockout.
pub fn change_password(
    conn: &Connection,
    who: &SessionInfo,
    current: &str,
    new: &str,
    now_epoch: i64,
) -> Result<SessionInfo, AuthError> {
    match verify_login(conn, &who.username, current, now_epoch) {
        Ok(_) => {}
        Err(AuthError::Invalid) => return Err(AuthError::Policy("Current password is incorrect.".into())),
        Err(e) => return Err(e),
    }
    validate_password(new, &who.username)?;
    if new == current {
        return Err(AuthError::Policy("Choose a password different from the current one.".into()));
    }
    conn.execute(
        "UPDATE officers SET password_hash = ?1, must_change = 0 WHERE officer_id = ?2",
        params![hash_password(new)?, who.officer_id],
    )?;
    log_event(conn, &who.username, "password_changed", true);
    Ok(SessionInfo { must_change_password: false, ..who.clone() })
}

struct Active {
    info: SessionInfo,
    last_active: Instant,
}

/// In-memory single-user session (a desktop app has one operator at a time).
#[derive(Default)]
pub struct SessionState {
    inner: Mutex<Option<Active>>,
}

impl SessionState {
    pub fn start(&self, info: SessionInfo) {
        if let Ok(mut g) = self.inner.lock() {
            *g = Some(Active { info, last_active: Instant::now() });
        }
    }

    pub fn end(&self) {
        if let Ok(mut g) = self.inner.lock() {
            *g = None;
        }
    }

    /// Returns the current officer and refreshes the idle timer, or clears an expired session.
    pub fn touch(&self) -> Option<SessionInfo> {
        self.touch_at(Instant::now())
    }

    fn touch_at(&self, now: Instant) -> Option<SessionInfo> {
        let mut g = self.inner.lock().ok()?;
        match g.as_mut() {
            Some(a) if now.duration_since(a.last_active) <= IDLE_TIMEOUT => {
                a.last_active = now;
                Some(a.info.clone())
            }
            Some(_) => {
                *g = None;
                None
            }
            None => None,
        }
    }

    /// Replaces the stored identity (e.g. after a password change) without touching the idle timer.
    pub fn replace(&self, info: SessionInfo) {
        if let Ok(mut g) = self.inner.lock() {
            if let Some(a) = g.as_mut() {
                a.info = info;
            }
        }
    }

    /// Read-only peek used by `auth_status`; does not extend the session.
    pub fn peek(&self) -> Option<SessionInfo> {
        let g = self.inner.lock().ok()?;
        g.as_ref()
            .filter(|a| Instant::now().duration_since(a.last_active) <= IDLE_TIMEOUT)
            .map(|a| a.info.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        ensure_schema(&c).unwrap();
        c
    }
    const PW: &str = "Correct-Horse-9";

    #[test]
    fn password_policy() {
        assert!(validate_password("short1A!", "ravi").is_err());
        assert!(validate_password("alllowercaseletters", "ravi").is_err());
        assert!(validate_password("Contains-ravi-Name1", "ravi").is_err());
        assert!(validate_password(PW, "ravi").is_ok());
    }

    #[test]
    fn username_rules() {
        assert_eq!(normalize_username("  Insp.Rao ").unwrap(), "insp.rao");
        assert!(normalize_username("a").is_err());
        assert!(normalize_username("bad name").is_err());
    }

    #[test]
    fn setup_once_then_login() {
        let mut c = db();
        let who = create_first_officer(&mut c, "Insp.Rao", "Insp. Kavita Rao", PW).unwrap();
        assert_eq!(who.username, "insp.rao");
        assert_eq!(
            create_first_officer(&mut c, "other", "Other", PW).unwrap_err(),
            AuthError::AlreadyInitialized
        );
        let hash: String = c.query_row("SELECT password_hash FROM officers", [], |r| r.get(0)).unwrap();
        assert!(hash.starts_with("$argon2id$"), "must be argon2id PHC");
        assert!(!hash.contains(PW));
        assert_eq!(verify_login(&c, "INSP.rao", PW, 1000).unwrap(), who);
    }

    #[test]
    fn wrong_password_and_unknown_user_look_identical() {
        let mut c = db();
        create_first_officer(&mut c, "insp.rao", "Rao", PW).unwrap();
        let a = verify_login(&c, "insp.rao", "nope-nope-nope", 1000).unwrap_err();
        let b = verify_login(&c, "ghost", "nope-nope-nope", 1000).unwrap_err();
        assert_eq!(a, AuthError::Invalid);
        assert_eq!(a.to_string(), b.to_string());
    }

    #[test]
    fn lockout_after_five_failures_and_recovers() {
        let mut c = db();
        create_first_officer(&mut c, "insp.rao", "Rao", PW).unwrap();
        for _ in 0..4 {
            assert_eq!(verify_login(&c, "insp.rao", "bad-bad-bad-1", 1000).unwrap_err(), AuthError::Invalid);
        }
        assert!(matches!(verify_login(&c, "insp.rao", "bad-bad-bad-1", 1000), Err(AuthError::Locked { .. })));
        // correct password is refused while locked
        assert!(matches!(verify_login(&c, "insp.rao", PW, 1100), Err(AuthError::Locked { .. })));
        // after the window the correct password works and the counter is reset
        assert!(verify_login(&c, "insp.rao", PW, 1000 + LOCKOUT_SECS + 1).is_ok());
    }

    #[test]
    fn session_idle_timeout() {
        let s = SessionState::default();
        let info = SessionInfo { officer_id: "1".into(), username: "u".into(), display_name: "U".into(), role: "admin".into(), must_change_password: false };
        s.start(info.clone());
        let now = Instant::now();
        assert_eq!(s.touch_at(now + Duration::from_secs(60)), Some(info));
        assert_eq!(s.touch_at(now + Duration::from_secs(60) + IDLE_TIMEOUT + Duration::from_secs(1)), None);
        assert_eq!(s.touch(), None, "expired session stays cleared");
    }

    const TEMP: &str = "Temp-Passw0rd-1";
    const NEW: &str = "Brand-New-Pass-7";

    fn with_admin() -> (Connection, SessionInfo) {
        let mut c = db();
        let admin = create_first_officer(&mut c, "admin.one", "Admin One", PW).unwrap();
        (c, admin)
    }
    fn id_of(c: &Connection, username: &str) -> String {
        c.query_row("SELECT officer_id FROM officers WHERE username = ?1", params![username], |r| r.get(0)).unwrap()
    }

    #[test]
    fn first_officer_is_admin_and_new_officers_must_change_password() {
        let (c, admin) = with_admin();
        assert_eq!(admin.role, "admin");
        create_officer(&c, &admin.username, "Insp.Rao", "Insp. Rao", "officer", TEMP).unwrap();
        let who = verify_login(&c, "insp.rao", TEMP, 1000).unwrap();
        assert_eq!(who.role, "officer");
        assert!(who.must_change_password);
        assert!(create_officer(&c, "admin.one", "insp.rao", "Dup", "officer", TEMP).is_err(), "duplicate username");
        assert!(create_officer(&c, "admin.one", "x.y", "X", "root", TEMP).is_err(), "unknown role");
        assert!(create_officer(&c, "admin.one", "weak.pw", "W", "officer", "short").is_err(), "policy applies to temp passwords");
    }

    #[test]
    fn change_password_requires_current_and_clears_flag() {
        let (c, admin) = with_admin();
        create_officer(&c, &admin.username, "insp.rao", "Rao", "officer", TEMP).unwrap();
        let who = verify_login(&c, "insp.rao", TEMP, 1000).unwrap();
        assert!(change_password(&c, &who, "wrong-wrong-1A", NEW, 1000).is_err());
        assert!(change_password(&c, &who, TEMP, TEMP, 1000).is_err(), "must differ");
        assert!(change_password(&c, &who, TEMP, "weak", 1000).is_err(), "policy applies");
        let after = change_password(&c, &who, TEMP, NEW, 1000).unwrap();
        assert!(!after.must_change_password);
        assert!(matches!(verify_login(&c, "insp.rao", TEMP, 1000), Err(AuthError::Invalid)), "old password dead");
        assert!(!verify_login(&c, "insp.rao", NEW, 1000).unwrap().must_change_password);
    }

    #[test]
    fn guessing_current_password_counts_toward_lockout() {
        let (c, admin) = with_admin();
        for _ in 0..MAX_FAILED_ATTEMPTS {
            let _ = change_password(&c, &admin, "guess-guess-1A", NEW, 1000);
        }
        assert!(matches!(verify_login(&c, "admin.one", PW, 1001), Err(AuthError::Locked { .. })));
    }

    #[test]
    fn last_active_admin_cannot_be_disabled_or_demoted() {
        let (c, admin) = with_admin();
        let aid = id_of(&c, "admin.one");
        assert!(matches!(set_active(&c, &admin, &aid, false), Err(AuthError::Forbidden(_))), "self-disable");
        assert!(matches!(set_role(&c, &admin, &aid, "officer"), Err(AuthError::Forbidden(_))), "sole admin demotion");

        create_officer(&c, "admin.one", "second", "Second", "admin", TEMP).unwrap();
        let sid = id_of(&c, "second");
        set_role(&c, &admin, &aid, "officer").unwrap(); // allowed now: another active admin exists
        let second = verify_login(&c, "second", TEMP, 1000).unwrap();
        assert!(matches!(set_active(&c, &second, &sid, false), Err(AuthError::Forbidden(_))), "self-disable");
        assert!(matches!(set_role(&c, &second, &sid, "officer"), Err(AuthError::Forbidden(_))), "now the sole admin");
    }

    #[test]
    fn disabled_officer_cannot_sign_in_but_is_indistinguishable_without_password() {
        let (c, admin) = with_admin();
        create_officer(&c, "admin.one", "insp.rao", "Rao", "officer", TEMP).unwrap();
        let rid = id_of(&c, "insp.rao");
        set_active(&c, &admin, &rid, false).unwrap();
        assert_eq!(verify_login(&c, "insp.rao", TEMP, 1000).unwrap_err(), AuthError::Disabled);
        assert_eq!(verify_login(&c, "insp.rao", "wrong-wrong-1A", 1000).unwrap_err(), AuthError::Invalid);
        set_active(&c, &admin, &rid, true).unwrap();
        assert!(verify_login(&c, "insp.rao", TEMP, 1000).is_ok());
    }

    #[test]
    fn admin_reset_forces_change_clears_lockout_and_is_not_for_self() {
        let (c, admin) = with_admin();
        create_officer(&c, "admin.one", "insp.rao", "Rao", "officer", TEMP).unwrap();
        let rid = id_of(&c, "insp.rao");
        for _ in 0..MAX_FAILED_ATTEMPTS {
            let _ = verify_login(&c, "insp.rao", "bad-bad-bad-1", 1000);
        }
        assert!(list_officers(&c, 1001).unwrap().iter().any(|o| o.username == "insp.rao" && o.locked));
        reset_password(&c, &admin, &rid, "Reset-Passw0rd-2").unwrap();
        let who = verify_login(&c, "insp.rao", "Reset-Passw0rd-2", 1001).unwrap();
        assert!(who.must_change_password);
        assert!(matches!(reset_password(&c, &admin, &id_of(&c, "admin.one"), TEMP), Err(AuthError::Forbidden(_))));
    }

    #[test]
    fn unlock_clears_lockout() {
        let (c, admin) = with_admin();
        create_officer(&c, "admin.one", "insp.rao", "Rao", "officer", TEMP).unwrap();
        for _ in 0..MAX_FAILED_ATTEMPTS {
            let _ = verify_login(&c, "insp.rao", "bad-bad-bad-1", 1000);
        }
        unlock_officer(&c, &admin, &id_of(&c, "insp.rao")).unwrap();
        assert!(verify_login(&c, "insp.rao", TEMP, 1001).is_ok());
    }

    #[test]
    fn migrates_pre_roles_database_and_keeps_the_existing_officer_as_admin() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE officers (officer_id TEXT PRIMARY KEY, username TEXT NOT NULL UNIQUE, display_name TEXT NOT NULL,
               password_hash TEXT NOT NULL, failed_attempts INTEGER NOT NULL DEFAULT 0, locked_until INTEGER NOT NULL DEFAULT 0,
               created_at_utc TEXT NOT NULL);",
        )
        .unwrap();
        c.execute(
            "INSERT INTO officers (officer_id, username, display_name, password_hash, created_at_utc) VALUES ('o1','old.admin','Old',?1,'2026-01-01')",
            params![hash_password(PW).unwrap()],
        )
        .unwrap();
        ensure_schema(&c).unwrap();
        ensure_schema(&c).unwrap(); // idempotent
        let who = verify_login(&c, "old.admin", PW, 1000).unwrap();
        assert_eq!(who.role, "admin");
        assert!(!who.must_change_password);
    }
}
