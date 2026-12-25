//! SQLite schema. Rooms, sessions and relay channels live in memory only (a
//! restart drops them; clients re-host); everything here survives restarts.

use rusqlite::Connection;
use std::path::Path;

const SCHEMA: &str = r#"
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
CREATE TABLE IF NOT EXISTS accounts (
  id INTEGER PRIMARY KEY AUTOINCREMENT, -- never reused: old match and report rows keep pointing at the deleted account
  username TEXT NOT NULL,
  username_lc TEXT NOT NULL UNIQUE,
  created INTEGER NOT NULL
);
-- Names an account gave up (2026-12-24): reserved for it a while, and the
-- history moderators see. Goes with the account.
CREATE TABLE IF NOT EXISTS former_names (
  account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  username TEXT NOT NULL,
  username_lc TEXT NOT NULL,
  changed INTEGER NOT NULL,
  reserved_until INTEGER NOT NULL,
  forced INTEGER NOT NULL DEFAULT 0 -- 1: a moderator changed it
);
CREATE INDEX IF NOT EXISTS former_names_lc ON former_names (username_lc);
CREATE INDEX IF NOT EXISTS former_names_account ON former_names (account);
CREATE TABLE IF NOT EXISTS keys (
  key TEXT PRIMARY KEY,
  account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  added INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS ratings (
  game TEXT NOT NULL, queue TEXT NOT NULL, season TEXT NOT NULL,
  account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  mu REAL NOT NULL, sigma REAL NOT NULL,
  games INTEGER NOT NULL DEFAULT 0, wins INTEGER NOT NULL DEFAULT 0,
  updated INTEGER NOT NULL,
  PRIMARY KEY (game, queue, season, account)
);
CREATE TABLE IF NOT EXISTS matches (
  id TEXT PRIMARY KEY, game TEXT NOT NULL, queue TEXT NOT NULL, season TEXT NOT NULL,
  room TEXT NOT NULL, ruleset TEXT NOT NULL,
  teams TEXT NOT NULL,          -- JSON [[account, ...], ...]
  state TEXT NOT NULL,          -- open | rated | disputed | abandoned
  created INTEGER NOT NULL, finished INTEGER
);
CREATE TABLE IF NOT EXISTS match_reports (
  match TEXT NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
  account INTEGER NOT NULL,
  report TEXT NOT NULL,         -- JSON MatchReport
  created INTEGER NOT NULL,
  PRIMARY KEY (match, account)
);
CREATE TABLE IF NOT EXISTS match_ratings (
  match TEXT NOT NULL REFERENCES matches(id) ON DELETE CASCADE,
  account INTEGER NOT NULL, before INTEGER NOT NULL, after INTEGER,
  PRIMARY KEY (match, account)
);
CREATE TABLE IF NOT EXISTS scores (
  game TEXT NOT NULL, board TEXT NOT NULL, ruleset TEXT NOT NULL,
  season TEXT NOT NULL,         -- 'all' or a season id
  account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  value INTEGER NOT NULL, replay_hash TEXT, submitted INTEGER NOT NULL,
  PRIMARY KEY (game, board, ruleset, season, account)
);
CREATE TABLE IF NOT EXISTS mods (
  game TEXT NOT NULL, name TEXT NOT NULL,
  owner INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
  title TEXT NOT NULL, category TEXT NOT NULL, description TEXT NOT NULL,
  tags TEXT NOT NULL, license TEXT NOT NULL, homepage TEXT,
  downloads INTEGER NOT NULL DEFAULT 0,
  created INTEGER NOT NULL, updated INTEGER NOT NULL,
  PRIMARY KEY (game, name)
);
CREATE TABLE IF NOT EXISTS mod_versions (
  game TEXT NOT NULL, name TEXT NOT NULL, version TEXT NOT NULL,
  manifest TEXT NOT NULL, game_version TEXT NOT NULL, deps TEXT NOT NULL,
  sha256 TEXT NOT NULL, size INTEGER NOT NULL, filename TEXT NOT NULL,
  state TEXT NOT NULL,          -- pending | approved | rejected | hidden
  reason TEXT, yanked INTEGER NOT NULL DEFAULT 0,
  submitted INTEGER NOT NULL, decided INTEGER,
  PRIMARY KEY (game, name, version)
);
CREATE TABLE IF NOT EXISTS notes (
  game TEXT NOT NULL, name TEXT NOT NULL, version TEXT NOT NULL,
  role TEXT NOT NULL, text TEXT NOT NULL, created INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS reports (
  id INTEGER PRIMARY KEY, target TEXT NOT NULL, game TEXT, name TEXT NOT NULL, version TEXT,
  reason TEXT NOT NULL, detail TEXT, reporter INTEGER, created INTEGER NOT NULL, closed INTEGER
);
CREATE TABLE IF NOT EXISTS feedback (
  id INTEGER PRIMARY KEY, game TEXT NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL, detail TEXT NOT NULL,
  version TEXT, client TEXT, account INTEGER, count INTEGER NOT NULL DEFAULT 1,
  created INTEGER NOT NULL, last INTEGER NOT NULL, forwarded INTEGER
);
CREATE INDEX IF NOT EXISTS feedback_title ON feedback (game, kind, title);
CREATE TABLE IF NOT EXISTS lockfiles (
  hash TEXT PRIMARY KEY, game TEXT NOT NULL, body TEXT NOT NULL, created INTEGER NOT NULL
);
-- Sync (crate::sync): one revision counter per (account, game), bumped by
-- every write; each key and blob remembers the revision that wrote it.
CREATE TABLE IF NOT EXISTS sync_heads (
  account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  game TEXT NOT NULL, rev INTEGER NOT NULL,
  PRIMARY KEY (account, game)
);
CREATE TABLE IF NOT EXISTS sync_kv (
  account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  game TEXT NOT NULL, key TEXT NOT NULL,
  value TEXT,                   -- JSON; NULL = deleted (kept so other devices learn of it)
  rev INTEGER NOT NULL, updated_at INTEGER NOT NULL, device TEXT,
  PRIMARY KEY (account, game, key)
);
CREATE INDEX IF NOT EXISTS sync_kv_rev ON sync_kv (account, game, rev);
CREATE TABLE IF NOT EXISTS sync_blobs (
  account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  game TEXT NOT NULL, name TEXT NOT NULL,
  sha256 TEXT NOT NULL, size INTEGER NOT NULL,
  meta TEXT NOT NULL,           -- JSON BlobMeta
  rev INTEGER NOT NULL, updated_at INTEGER NOT NULL, device TEXT,
  PRIMARY KEY (account, game, name)
);
CREATE INDEX IF NOT EXISTS sync_blobs_sha ON sync_blobs (sha256);
-- Friends (crate::friends): symmetric, so each pair is one row with low < high.
CREATE TABLE IF NOT EXISTS friends (
  low INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  high INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  created INTEGER NOT NULL,
  PRIMARY KEY (low, high),
  CHECK (low < high)
);
CREATE INDEX IF NOT EXISTS friends_high ON friends (high);
CREATE TABLE IF NOT EXISTS friend_requests (
  id INTEGER PRIMARY KEY,
  sender INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  recipient INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  created INTEGER NOT NULL,
  UNIQUE (sender, recipient)
);
CREATE INDEX IF NOT EXISTS friend_requests_recipient ON friend_requests (recipient);
CREATE TABLE IF NOT EXISTS blocks (
  account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  blocked INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  created INTEGER NOT NULL,
  PRIMARY KEY (account, blocked)
);
CREATE INDEX IF NOT EXISTS blocks_blocked ON blocks (blocked);
-- Achievements (crate::achievements).
CREATE TABLE IF NOT EXISTS achievements (
  account INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  game TEXT NOT NULL, id TEXT NOT NULL,
  unlocked INTEGER NOT NULL,
  PRIMARY KEY (account, game, id)
);
-- Match replays (crate::replays). Files are <data_dir>/match-replays/<id>.wzreplay,
-- with participants stripped: who played lives only here. `name` is for seats
-- without an account; a seat whose account was deleted has neither.
CREATE TABLE IF NOT EXISTS replays (
  id TEXT PRIMARY KEY, game TEXT NOT NULL, version TEXT NOT NULL,
  owner INTEGER NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
  ranked INTEGER NOT NULL DEFAULT 0,
  visibility TEXT NOT NULL,     -- participants | public
  share_token TEXT, sha256 TEXT NOT NULL, size INTEGER NOT NULL,
  created INTEGER NOT NULL, duration_ticks INTEGER NOT NULL DEFAULT 0,
  parent TEXT, parent_tick INTEGER, match_id TEXT,
  UNIQUE (owner, sha256)
);
CREATE INDEX IF NOT EXISTS replays_game ON replays (game, ranked, created);
CREATE TABLE IF NOT EXISTS replay_players (
  replay TEXT NOT NULL REFERENCES replays(id) ON DELETE CASCADE,
  seat INTEGER NOT NULL,
  account INTEGER REFERENCES accounts(id) ON DELETE SET NULL,
  name TEXT
);
CREATE INDEX IF NOT EXISTS replay_players_replay ON replay_players (replay);
CREATE INDEX IF NOT EXISTS replay_players_account ON replay_players (account);
"#;

/// Columns added to `accounts` over time. Not in [`SCHEMA`], so a new database
/// and an old one get them the same way, after [`migrate_account_ids`] rebuilt
/// the table of a very old one.
const ACCOUNT_COLUMNS: &[(&str, &str)] = &[("friend_code", "TEXT"), ("appear_offline", "INTEGER NOT NULL DEFAULT 0")];

pub fn open(path: &Path) -> rusqlite::Result<Connection> {
    let c = Connection::open(path)?;
    c.busy_timeout(std::time::Duration::from_secs(5))?;
    c.execute_batch(SCHEMA)?;
    migrate_account_ids(&c)?;
    add_account_columns(&c)?;
    add_achievement_columns(&c)?;
    add_columns(&c, "replays", REPLAY_COLUMNS)?;
    Ok(c)
}

/// Columns added to `achievements` (0.3.92): progress towards a `goal`
/// (`unlocked` 0 while only that), and the place in the account's showcase.
const ACHIEVEMENT_COLUMNS: &[(&str, &str)] = &[("progress", "INTEGER NOT NULL DEFAULT 0"), ("shown", "INTEGER NOT NULL DEFAULT 0")];

/// Columns added to `replays` (0.3.94), from the header and the upload:
/// `winner` is a JSON list of seats, `metadata` a JSON object; `tick_rate` 0
/// for replays stored before.
const REPLAY_COLUMNS: &[(&str, &str)] =
    &[("tick_rate", "INTEGER NOT NULL DEFAULT 0"), ("map", "TEXT"), ("mode", "TEXT"), ("metadata", "TEXT"), ("winner", "TEXT")];

fn add_columns(c: &Connection, table: &str, columns: &[(&str, &str)]) -> rusqlite::Result<()> {
    let mut st = c.prepare(&format!("SELECT name FROM pragma_table_info('{table}')"))?;
    let have = st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    for (name, kind) in columns {
        if !have.iter().any(|h| h == name) {
            c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {name} {kind};"))?;
        }
    }
    Ok(())
}

fn add_achievement_columns(c: &Connection) -> rusqlite::Result<()> {
    let mut st = c.prepare("SELECT name FROM pragma_table_info('achievements')")?;
    let have = st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    for (name, kind) in ACHIEVEMENT_COLUMNS {
        if !have.iter().any(|h| h == name) {
            c.execute_batch(&format!("ALTER TABLE achievements ADD COLUMN {name} {kind};"))?;
        }
    }
    Ok(())
}

fn add_account_columns(c: &Connection) -> rusqlite::Result<()> {
    let mut st = c.prepare("SELECT name FROM pragma_table_info('accounts')")?;
    let have = st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
    for (name, kind) in ACCOUNT_COLUMNS {
        if !have.iter().any(|h| h == name) {
            c.execute_batch(&format!("ALTER TABLE accounts ADD COLUMN {name} {kind};"))?;
        }
    }
    c.execute_batch("CREATE UNIQUE INDEX IF NOT EXISTS accounts_friend_code ON accounts (friend_code);")
}

/// Databases from 0.1.1 and older created `accounts` without AUTOINCREMENT,
/// so SQLite handed a deleted account's id to the next registration. Rebuild
/// the table with it, and start the sequence above every id still mentioned
/// anywhere (match reports and ratings have no foreign key and outlive the
/// account).
fn migrate_account_ids(c: &Connection) -> rusqlite::Result<()> {
    let sql: String = c.query_row("SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'accounts'", [], |r| r.get(0))?;
    if sql.contains("AUTOINCREMENT") {
        return Ok(());
    }
    c.execute_batch(
        r#"
PRAGMA foreign_keys = OFF;
BEGIN;
CREATE TABLE accounts_new (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  username TEXT NOT NULL,
  username_lc TEXT NOT NULL UNIQUE,
  created INTEGER NOT NULL
);
INSERT INTO accounts_new (id, username, username_lc, created) SELECT id, username, username_lc, created FROM accounts;
DROP TABLE accounts;
ALTER TABLE accounts_new RENAME TO accounts;
DELETE FROM sqlite_sequence WHERE name = 'accounts';
INSERT INTO sqlite_sequence (name, seq) SELECT 'accounts', MAX(
  (SELECT IFNULL(MAX(id), 0) FROM accounts),
  (SELECT IFNULL(MAX(account), 0) FROM match_reports),
  (SELECT IFNULL(MAX(account), 0) FROM match_ratings),
  (SELECT IFNULL(MAX(reporter), 0) FROM reports));
COMMIT;
PRAGMA foreign_keys = ON;
"#,
    )?;
    log::info!("accounts: ids are no longer reused (AUTOINCREMENT)");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_ids_are_never_reused() {
        let dir = std::env::temp_dir().join(format!("wz-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.db");
        let _ = std::fs::remove_file(&path);
        // A 0.1.1 database: plain INTEGER PRIMARY KEY, account 3 deleted
        // after a match it played.
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(&SCHEMA.replace("PRIMARY KEY AUTOINCREMENT", "PRIMARY KEY")).unwrap();
            c.execute_batch(
                "INSERT INTO accounts (id, username, username_lc, created) VALUES (1, 'A', 'a', 0), (2, 'B', 'b', 0), (3, 'C', 'c', 0);
                 INSERT INTO keys VALUES ('k1', 1, 0);
                 INSERT INTO matches VALUES ('m', 'g', 'q', 's', 'r', 'x', '[]', 'rated', 0, 0);
                 INSERT INTO match_ratings VALUES ('m', 4, 1000, 1010);
                 DELETE FROM accounts WHERE id = 3;",
            )
            .unwrap();
        }
        let c = open(&path).unwrap();
        let c2 = open(&path).unwrap(); // a second open leaves it alone
        drop(c2);
        c.execute("INSERT INTO accounts (username, username_lc, created) VALUES ('D', 'd', 0)", []).unwrap();
        assert_eq!(c.last_insert_rowid(), 5);
        c.execute("DELETE FROM accounts WHERE id = 5", []).unwrap();
        c.execute("INSERT INTO accounts (username, username_lc, created) VALUES ('E', 'e', 0)", []).unwrap();
        assert_eq!(c.last_insert_rowid(), 6);
        // Foreign keys still cascade to the renamed table.
        c.execute("DELETE FROM accounts WHERE id = 1", []).unwrap();
        let keys: i64 = c.query_row("SELECT COUNT(*) FROM keys", [], |r| r.get(0)).unwrap();
        assert_eq!(keys, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A database from before friends: nothing lost, new columns and tables there,
    /// and opening it again changes nothing.
    #[test]
    fn an_existing_database_gets_the_social_schema() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("old.db");
        {
            let c = Connection::open(&path).unwrap();
            c.execute_batch(SCHEMA).unwrap();
            c.execute_batch(
                "DROP TABLE friends; DROP TABLE friend_requests; DROP TABLE blocks; DROP TABLE achievements; DROP TABLE replay_players; DROP TABLE replays;
                 INSERT INTO accounts (id, username, username_lc, created) VALUES (1, 'A', 'a', 0), (2, 'B', 'b', 0);",
            )
            .unwrap();
        }
        drop(open(&path).unwrap());
        let c = open(&path).unwrap();
        let (code, hidden): (Option<String>, i64) =
            c.query_row("SELECT friend_code, appear_offline FROM accounts WHERE id = 1", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((code, hidden), (None, 0));
        c.execute("INSERT INTO friends VALUES (1, 2, 0)", []).unwrap();
        assert!(c.execute("INSERT INTO friends VALUES (2, 1, 0)", []).is_err(), "low < high");
        c.execute("UPDATE accounts SET friend_code = 'X' WHERE id = 1", []).unwrap();
        assert!(c.execute("UPDATE accounts SET friend_code = 'X' WHERE id = 2", []).is_err(), "codes are unique");
        // Deleting an account takes its friendships, and leaves a seat in somebody
        // else's replay without a name.
        c.execute_batch(
            "INSERT INTO replays (id, game, version, owner, visibility, sha256, size, created) VALUES ('r', 'g', '1', 2, 'participants', 'x', 1, 0);
             INSERT INTO replay_players VALUES ('r', 0, 1, NULL);
             DELETE FROM accounts WHERE id = 1;",
        )
        .unwrap();
        let friends: i64 = c.query_row("SELECT COUNT(*) FROM friends", [], |r| r.get(0)).unwrap();
        let seat: (Option<i64>, Option<String>) = c.query_row("SELECT account, name FROM replay_players", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
        assert_eq!((friends, seat), (0, (None, None)));
        // The owner's replay goes with the owner.
        c.execute("DELETE FROM accounts WHERE id = 2", []).unwrap();
        let replays: i64 = c.query_row("SELECT COUNT(*) FROM replays", [], |r| r.get(0)).unwrap();
        assert_eq!(replays, 0);
    }
}

/// Tables that hold a game id in `game`.
const GAME_TABLES: &[&str] = &[
    "ratings",
    "matches",
    "scores",
    "mods",
    "mod_versions",
    "notes",
    "reports",
    "feedback",
    "lockfiles",
    "sync_heads",
    "sync_kv",
    "sync_blobs",
    "achievements",
    "replays",
];

/// A game that got a new id (`game_renames`, 2026-12-21): its players'
/// ratings, scores, mods, sync data, achievements and replays move to the new
/// id. A row the new id already has stays with the old one. Returns how many
/// rows moved; nothing left to move is a cheap no-op.
pub fn rename_game(c: &Connection, old: &str, new: &str) -> rusqlite::Result<usize> {
    let mut moved = 0;
    for t in GAME_TABLES {
        moved += c.execute(&format!("UPDATE OR IGNORE {t} SET game = ?2 WHERE game = ?1"), [old, new])?;
    }
    Ok(moved)
}

#[cfg(test)]
mod rename_tests {
    #[test]
    fn a_renamed_game_takes_its_players_data_along() {
        let dir = tempfile::tempdir().unwrap();
        let c = super::open(&dir.path().join("db.sqlite")).unwrap();
        c.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
        c.execute("INSERT INTO achievements (account, game, id, unlocked) VALUES (1, 'old', 'a', 1), (1, 'old', 'b', 2), (1, 'new', 'b', 3)", []).unwrap();
        assert_eq!(super::rename_game(&c, "old", "new").unwrap(), 1);
        let n: i64 = c.query_row("SELECT COUNT(*) FROM achievements WHERE game = 'new'", [], |r| r.get(0)).unwrap();
        assert_eq!(n, 2);
        // The one the new id had already stays put; a second run moves nothing.
        assert_eq!(super::rename_game(&c, "old", "new").unwrap(), 0);
    }
}
