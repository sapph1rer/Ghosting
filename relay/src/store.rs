//! What the relay keeps: sealed envelopes and attachments until they are fetched, and public keys.
//! No sender, no exact time, no IP address. Everything has an expiry.
use proto::desk::{Add, Head, Kept, Signed, Thread};
use proto::{DeviceList, PreKeys, SignedKey, SignedList, MAX_BLOB, MAX_SAFE};
use rusqlite::{blob::ZeroBlob, params, Connection, OptionalExtension, Result, MAIN_DB};

/// Undelivered envelopes and attachments are deleted after this many hours.
const KEEP_HOURS: i64 = 14 * 24;
/// A device not seen for this long is forgotten.
const FORGET_HOURS: i64 = 180 * 24;
const MAX_QUEUE: i64 = 2000;
const MAX_QUEUE_BYTES: i64 = 64 << 20;
const MAX_OTKS: i64 = 100;
/// Who fills the room for attachments must not stop messages, and who fills that must not stop keys: how much of the whole
/// (in tenths) may be in use before each is refused.
const BLOBS: i64 = 6;
/// Copies of accounts stay long and nobody can say whose they are, so they have a small room of their own (also in tenths).
const SAFES: i64 = 2;
const MAIL: i64 = 9;
const KEYS: i64 = 10;
/// Tickets: how many, how many of them from the website, which has no app to slow anybody down, and how much is in one.
const MAX_TICKETS: i64 = 2000;
const MAX_WEB: i64 = 1000;
const MAX_NOTES: i64 = 100;
const MAX_TICKET_BYTES: i64 = 12 << 20;
/// Deleted this long after the last note: a closed one, and any other.
const CLOSED_HOURS: i64 = 30 * 24;
const SILENT_HOURS: i64 = 180 * 24;
/// A copy of an account that wasn't renewed for this long. The app renews it every week.
const SAFE_HOURS: i64 = 365 * 24;
/// One reading of the mailbox: as many envelopes as fit in this, at least one.
const BATCH_BYTES: usize = 256 << 10;
/// Of an attachment at a time in memory.
pub const PIECE: usize = 256 << 10;

pub struct Store {
    db: Connection,
    max_bytes: i64,
}

#[derive(Debug, PartialEq)]
pub enum Put {
    Ok,
    /// Unknown or removed device.
    Unknown,
    Full,
}

pub enum Published {
    Ok,
    /// The publishing device was removed from its account; here is the signed list that says so.
    Removed(String),
    /// Devices this new list dropped.
    Dropped(Vec<String>, String),
}

/// Whole hours only: enough for expiry, useless for matching a message to a moment.
fn hour() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64 / 3600)
}

fn json(v: &impl serde::Serialize) -> String {
    serde_json::to_string(v).expect("serialize")
}

impl Store {
    pub fn open(path: &str, max_bytes: i64) -> Result<Self> {
        let db = Connection::open(path)?;
        db.pragma_update(None, "auto_vacuum", "INCREMENTAL")?;
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "FULL")?; // "accepted" must survive a power cut
        db.pragma_update(None, "secure_delete", "ON")?; // deleted rows are overwritten, not just unlinked
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS devs(id TEXT PRIMARY KEY, account TEXT, seen INT, identity TEXT, seal TEXT, fallback TEXT, push TEXT);
             CREATE INDEX IF NOT EXISTS devs_account ON devs(account);
             CREATE INDEX IF NOT EXISTS devs_push ON devs(push);
             CREATE TABLE IF NOT EXISTS otks(n INTEGER PRIMARY KEY, dev TEXT, key TEXT);
             CREATE INDEX IF NOT EXISTS otks_dev ON otks(dev);
             CREATE TABLE IF NOT EXISTS pqs(n INTEGER PRIMARY KEY, dev TEXT, key TEXT);
             CREATE INDEX IF NOT EXISTS pqs_dev ON pqs(dev);
             CREATE TABLE IF NOT EXISTS lists(account TEXT PRIMARY KEY, version INT, list TEXT);
             CREATE TABLE IF NOT EXISTS queue(id INTEGER PRIMARY KEY AUTOINCREMENT, dev TEXT, at INT, payload TEXT);
             CREATE INDEX IF NOT EXISTS queue_dev ON queue(dev, id);
             CREATE TABLE IF NOT EXISTS tickets(id TEXT PRIMARY KEY, web INT, closed INT DEFAULT 0, at INT);
             CREATE TABLE IF NOT EXISTS notes(n INTEGER PRIMARY KEY AUTOINCREMENT, ticket TEXT, id TEXT, at INT, desk INT, size INT, mine TEXT, theirs TEXT, UNIQUE(ticket, id));
             CREATE TABLE IF NOT EXISTS board(id INTEGER PRIMARY KEY CHECK(id = 1), signed TEXT);
             CREATE TABLE IF NOT EXISTS vapid(id INTEGER PRIMARY KEY CHECK(id = 1), key BLOB);
             CREATE TABLE IF NOT EXISTS safes(id TEXT PRIMARY KEY, at INT, data BLOB);
             CREATE TABLE IF NOT EXISTS blobs(id TEXT PRIMARY KEY, at INT, reads INT, done INT DEFAULT 0, data BLOB);",
        )?;
        // Databases from before receipts were marked.
        if db.prepare("SELECT quiet FROM queue").is_err() {
            db.execute("ALTER TABLE queue ADD COLUMN quiet INT NOT NULL DEFAULT 0", [])?;
        }
        // And from before post-quantum sessions.
        if db.prepare("SELECT pq FROM devs").is_err() {
            db.execute("ALTER TABLE devs ADD COLUMN pq TEXT", [])?;
        }
        Ok(Store { db, max_bytes })
    }

    /// A device proved its key. Returns how many one-time keys and post-quantum bundles it has left here.
    pub fn hello(&self, dev: &str) -> Result<(usize, usize)> {
        if self.full(KEYS)? {
            self.db.execute("UPDATE devs SET seen = ?2 WHERE id = ?1", params![dev, hour()])?;
        } else {
        self.db.execute("INSERT INTO devs(id, seen) VALUES(?1, ?2) ON CONFLICT(id) DO UPDATE SET seen = ?2", params![dev, hour()])?;
        }
        let count = |sql| self.db.query_row(sql, [dev], |r| r.get::<_, i64>(0)).map(|n| n as usize);
        Ok((count("SELECT count(*) FROM otks WHERE dev = ?1")?, count("SELECT count(*) FROM pqs WHERE dev = ?1")?))
    }

    pub fn publish_pq(&mut self, dev: &str, last: &SignedKey, one: &[SignedKey]) -> Result<()> {
        if self.full(KEYS)? {
            return Ok(());
        }
        let t = self.db.transaction()?;
        t.execute("UPDATE devs SET pq = ?2 WHERE id = ?1", params![dev, json(last)])?;
        for k in one.iter().take(MAX_OTKS as usize) {
            t.execute("INSERT INTO pqs(dev, key) VALUES(?1, ?2)", params![dev, json(k)])?;
        }
        t.execute("DELETE FROM pqs WHERE dev = ?1 AND n NOT IN (SELECT n FROM pqs WHERE dev = ?1 ORDER BY n DESC LIMIT ?2)", params![dev, MAX_OTKS])?;
        t.commit()
    }

    pub fn publish_keys(&mut self, dev: &str, identity: &SignedKey, seal: &SignedKey, fallback: &SignedKey, otks: &[SignedKey]) -> Result<()> {
        if self.full(KEYS)? {
            return Ok(());
        }
        let t = self.db.transaction()?;
        t.execute("UPDATE devs SET identity = ?2, seal = ?3, fallback = ?4 WHERE id = ?1", params![dev, json(identity), json(seal), json(fallback)])?;
        for k in otks.iter().take(MAX_OTKS as usize) {
            t.execute("INSERT INTO otks(dev, key) VALUES(?1, ?2)", params![dev, json(k)])?;
        }
        t.execute("DELETE FROM otks WHERE dev = ?1 AND n NOT IN (SELECT n FROM otks WHERE dev = ?1 ORDER BY n DESC LIMIT ?2)", params![dev, MAX_OTKS])?;
        t.commit()
    }

    /// Clients verify the signatures; the relay is not trusted with that.
    pub fn keys(&self, dev: &str) -> Result<Option<PreKeys>> {
        let row = self
            .db
            .query_row("SELECT identity, seal, fallback, pq FROM devs WHERE id = ?1 AND identity IS NOT NULL", [dev], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?))
            })
            .optional()?;
        let Some((identity, seal, fallback, last)) = row else { return Ok(None) };
        let take = |sql| self.db.query_row(sql, [dev], |r| r.get::<_, String>(0)).optional();
        // A device with post-quantum bundles needs its Olm keys only for older apps, but the relay can't tell who asks.
        let otk = take("DELETE FROM otks WHERE n = (SELECT min(n) FROM otks WHERE dev = ?1) RETURNING key")?.unwrap_or(fallback);
        let pq = take("DELETE FROM pqs WHERE n = (SELECT min(n) FROM pqs WHERE dev = ?1) RETURNING key")?.or(last);
        let key = |s: &str| serde_json::from_str(s).ok();
        Ok((|| Some(PreKeys { identity: key(&identity)?, seal: key(&seal)?, otk: key(&otk)?, pq: pq.and_then(|k| key(&k)) }))())
    }

    /// `new` is already verified. Only a device on the list may publish it.
    pub fn publish_list(&mut self, dev: &str, new: &DeviceList, signed: &str) -> Result<Published> {
        let has = |l: &DeviceList, id: &str| l.devices.iter().any(|d| d.id == id);
        if !has(new, dev) {
            return Ok(Published::Ok);
        }
        let old = self.list(&new.account)?.and_then(|s| Some((serde_json::from_str::<SignedList>(&s).ok()?.verify()?, s)));
        if let Some((l, s)) = &old {
            if l.version > new.version {
                return Ok(if has(l, dev) { Published::Ok } else { Published::Removed(s.clone()) });
            }
        }
        // One that replaces another stays possible: it may be there to remove a stolen device.
        if old.is_none() && self.full(KEYS)? {
            return Ok(Published::Ok);
        }
        let t = self.db.transaction()?;
        t.execute("INSERT INTO lists VALUES(?1, ?2, ?3) ON CONFLICT(account) DO UPDATE SET version = ?2, list = ?3 WHERE version < ?2", params![new.account, new.version as i64, signed])?;
        // A device belongs to an account only after it says so itself, so nobody can "remove" someone else's.
        t.execute("UPDATE devs SET account = ?2 WHERE id = ?1", params![dev, new.account])?;
        let mine: Vec<String> = t.prepare("SELECT id FROM devs WHERE account = ?1")?.query_map([&new.account], |r| r.get(0))?.collect::<Result<_>>()?;
        let dropped: Vec<String> = mine.into_iter().filter(|d| !has(new, d)).collect();
        for d in &dropped {
            for sql in ["DELETE FROM devs WHERE id = ?1", "DELETE FROM otks WHERE dev = ?1", "DELETE FROM pqs WHERE dev = ?1", "DELETE FROM queue WHERE dev = ?1"] {
                t.execute(sql, [d])?;
            }
        }
        t.commit()?;
        Ok(if dropped.is_empty() { Published::Ok } else { Published::Dropped(dropped, signed.to_string()) })
    }

    pub fn list(&self, account: &str) -> Result<Option<String>> {
        self.db.query_row("SELECT list FROM lists WHERE account = ?1", [account], |r| r.get(0)).optional()
    }

    fn full(&self, tenths: i64) -> Result<bool> {
        let n = |p: &str| self.db.pragma_query_value(None, p, |r| r.get::<_, i64>(0));
        Ok((n("page_count")? - n("freelist_count")?) * n("page_size")? > self.max_bytes / 10 * tenths)
    }

    pub fn put(&self, dev: &str, payload: &str, quiet: bool) -> Result<Put> {
        if self.db.query_row("SELECT 1 FROM devs WHERE id = ?1", [dev], |_| Ok(())).optional()?.is_none() {
            return Ok(Put::Unknown);
        }
        let (n, bytes): (i64, i64) =
            self.db.query_row("SELECT count(*), coalesce(sum(length(payload)), 0) FROM queue WHERE dev = ?1", [dev], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if n >= MAX_QUEUE || bytes + payload.len() as i64 > MAX_QUEUE_BYTES || self.full(MAIL)? {
            return Ok(Put::Full);
        }
        self.db.execute("INSERT INTO queue(dev, at, payload, quiet) VALUES(?1, ?2, ?3, ?4)", params![dev, hour(), payload, quiet])?;
        Ok(Put::Ok)
    }

    /// Envelopes after `last`, oldest first, a few at a time.
    pub fn queued(&self, dev: &str, last: i64) -> Result<Vec<(i64, String)>> {
        let mut s = self.db.prepare_cached("SELECT id, payload FROM queue WHERE dev = ?1 AND id > ?2 ORDER BY id LIMIT 20")?;
        let (mut rows, mut found, mut bytes) = (s.query(params![dev, last])?, vec![], 0);
        while let Some(r) = rows.next()? {
            let m: (i64, String) = (r.get(0)?, r.get(1)?);
            bytes += m.1.len();
            // The one too many is read again next time.
            if bytes > BATCH_BYTES && !found.is_empty() {
                break;
            }
            found.push(m);
        }
        Ok(found)
    }

    /// Newest undelivered envelope.
    /// The newest envelope worth waking a phone for; 0 = none.
    pub fn newest(&self, dev: &str) -> Result<i64> {
        self.db.query_row("SELECT coalesce(max(id), 0) FROM queue WHERE dev = ?1 AND NOT quiet", [dev], |r| r.get(0))
    }

    pub fn ack(&self, dev: &str, id: i64) -> Result<()> {
        self.db.execute("DELETE FROM queue WHERE id = ?1 AND dev = ?2", params![id, dev]).map(|_| ())
    }

    pub fn set_push(&self, dev: &str, endpoint: Option<&str>) -> Result<()> {
        self.db.execute("UPDATE devs SET push = ?2 WHERE id = ?1", params![dev, endpoint]).map(|_| ())
    }

    /// `newest` for the device behind this wake-up name; None = no such device.
    pub fn mail_for(&self, endpoint: &str) -> Result<Option<i64>> {
        let dev: Option<String> = self.db.query_row("SELECT id FROM devs WHERE push = ?1", [endpoint], |r| r.get(0)).optional()?;
        dev.map(|d| self.newest(&d)).transpose()
    }

    pub fn push(&self, dev: &str) -> Result<Option<String>> {
        Ok(self.db.query_row("SELECT push FROM devs WHERE id = ?1", [dev], |r| r.get(0)).optional()?.flatten())
    }

    /// Before anything is taken in: is there room for it?
    pub fn room(&self) -> Result<bool> {
        Ok(!self.full(BLOBS)?)
    }

    pub fn put_blob(&mut self, id: &str, len: usize, data: impl std::io::Read) -> Result<Put> {
        if len > MAX_BLOB || self.full(BLOBS)? {
            return Ok(Put::Full);
        }
        let t = self.db.transaction()?;
        // Sent twice after a lost answer: the first one stays.
        if t.execute("INSERT OR IGNORE INTO blobs(id, at, data) VALUES(?1, ?2, ?3)", params![id, hour(), ZeroBlob(len as u64)])? > 0 {
            let mut to = t.blob_open(MAIN_DB, "blobs", "data", t.last_insert_rowid(), false)?;
            // Anything short of all of it leaves nothing behind.
            if !std::io::copy(&mut data.take(len as u64), &mut to).is_ok_and(|n| n == len as u64) {
                return Err(rusqlite::Error::BlobSizeError);
            }
        }
        t.commit()?;
        Ok(Put::Ok)
    }

    /// What to read an attachment by, and how long it is.
    pub fn find_blob(&self, id: &str) -> Result<Option<(i64, usize)>> {
        self.db.query_row("SELECT rowid, length(data) FROM blobs WHERE id = ?1", [id], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? as usize))).optional()
    }

    /// `PIECE` bytes from `at`, fewer at the end. The id again, because a number can be given to another one after a deletion.
    pub fn blob_piece(&self, row: i64, id: &str, at: usize) -> Result<Vec<u8>> {
        self.db.query_row("SELECT 1 FROM blobs WHERE rowid = ?1 AND id = ?2", params![row, id], |_| Ok(()))?;
        let b = self.db.blob_open(MAIN_DB, "blobs", "data", row, true)?;
        let mut piece = vec![0; b.len().saturating_sub(at).min(PIECE)];
        b.read_at_exact(&mut piece, at)?;
        Ok(piece)
    }

    // ---------- encrypted copies of accounts, under a name only their owner can work out ----------

    /// Replaces the one before.
    pub fn put_safe(&mut self, id: &str, len: usize, data: impl std::io::Read) -> Result<Put> {
        let others: i64 = self.db.query_row("SELECT coalesce(sum(length(data)), 0) FROM safes WHERE id != ?1", [id], |r| r.get(0))?;
        if len > MAX_SAFE || others + len as i64 > self.max_bytes / 10 * SAFES || self.full(KEYS)? {
            return Ok(Put::Full);
        }
        let t = self.db.transaction()?;
        t.execute("DELETE FROM safes WHERE id = ?1", [id])?;
        t.execute("INSERT INTO safes(id, at, data) VALUES(?1, ?2, ?3)", params![id, hour(), ZeroBlob(len as u64)])?;
        let mut to = t.blob_open(MAIN_DB, "safes", "data", t.last_insert_rowid(), false)?;
        if !std::io::copy(&mut data.take(len as u64), &mut to).is_ok_and(|n| n == len as u64) {
            return Err(rusqlite::Error::BlobSizeError);
        }
        drop(to);
        t.commit()?;
        Ok(Put::Ok)
    }

    pub fn safe(&self, id: &str) -> Result<Option<Vec<u8>>> {
        self.db.query_row("SELECT data FROM safes WHERE id = ?1", [id], |r| r.get(0)).optional()
    }

    pub fn drop_safe(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM safes WHERE id = ?1", [id]).map(|_| ())
    }

    /// `reads`: the sender says how many devices will fetch it. None: one of them is done.
    pub fn count_blob(&self, id: &str, reads: Option<u32>) -> Result<()> {
        match reads {
            Some(n) => self.db.execute("UPDATE blobs SET reads = ?2 WHERE id = ?1", params![id, n])?,
            None => self.db.execute("UPDATE blobs SET done = done + 1 WHERE id = ?1", [id])?,
        };
        self.db.execute("DELETE FROM blobs WHERE id = ?1 AND done >= reads", [id]).map(|_| ())
    }

    // ---------- tickets: `mine` is sealed to the desk, `theirs` to whoever wrote the ticket ----------

    /// From the reporter. `theirs`: a copy for them, only for the website; the app keeps its own.
    pub fn report(&mut self, a: &Add, theirs: Option<&str>) -> Result<Put> {
        let web = theirs.is_some();
        let new = self.db.query_row("SELECT 1 FROM tickets WHERE id = ?1", [&a.ticket], |_| Ok(())).optional()?.is_none();
        if new {
            let (all, from_web): (i64, i64) = self.db.query_row("SELECT count(*), coalesce(sum(web), 0) FROM tickets", [], |r| Ok((r.get(0)?, r.get(1)?)))?;
            if all >= MAX_TICKETS || web && from_web >= MAX_WEB {
                return Ok(Put::Full);
            }
        }
        self.note(a, &a.sealed, theirs, new.then_some(web), false)
    }

    fn note(&mut self, a: &Add, mine: &str, theirs: Option<&str>, new: Option<bool>, desk: bool) -> Result<Put> {
        let size = (mine.len() + theirs.map_or(0, str::len)) as i64;
        let (n, bytes): (i64, i64) =
            self.db.query_row("SELECT count(*), coalesce(sum(size), 0) FROM notes WHERE ticket = ?1", [&a.ticket], |r| Ok((r.get(0)?, r.get(1)?)))?;
        if n >= MAX_NOTES || bytes + size > MAX_TICKET_BYTES || self.full(BLOBS)? {
            return Ok(Put::Full);
        }
        let t = self.db.transaction()?;
        if let Some(web) = new {
            t.execute("INSERT INTO tickets(id, web, at) VALUES(?1, ?2, ?3)", params![a.ticket, web, hour()])?;
        }
        if t.execute("INSERT OR IGNORE INTO notes(ticket, id, at, desk, size, mine, theirs) VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)", params![a.ticket, a.id, hour(), desk, size, mine, theirs])? > 0 {
            // Writing again opens it again; an answer leaves it as it is.
            t.execute("UPDATE tickets SET at = ?2, closed = closed AND ?3 WHERE id = ?1", params![a.ticket, hour(), desk])?;
        }
        t.commit()?;
        Ok(Put::Ok)
    }

    /// An answer. `sealed` is the reporter's copy, `mine` the desk's.
    pub fn answer(&mut self, a: &Add, mine: &str) -> Result<Put> {
        if self.db.query_row("SELECT 1 FROM tickets WHERE id = ?1", [&a.ticket], |_| Ok(())).optional()?.is_none() {
            return Ok(Put::Unknown);
        }
        self.note(a, mine, Some(&a.sealed), None, true)
    }

    pub fn has_ticket(&self, ticket: &str) -> Result<bool> {
        self.db.prepare_cached("SELECT 1 FROM tickets WHERE id = ?1")?.exists([ticket])
    }

    /// For the reporter, or all of it for the desk. None: no such ticket.
    pub fn thread(&self, ticket: &str, after: i64, desk: bool) -> Result<Option<Thread>> {
        let Some(closed) = self.db.query_row("SELECT closed FROM tickets WHERE id = ?1", [ticket], |r| r.get(0)).optional()? else { return Ok(None) };
        let mut s = self.db.prepare_cached(if desk {
            "SELECT n, at, desk, mine FROM notes WHERE ticket = ?1 AND n > ?2 ORDER BY n"
        } else {
            "SELECT n, at, desk, theirs FROM notes WHERE ticket = ?1 AND n > ?2 AND theirs NOT NULL ORDER BY n"
        })?;
        let notes = s.query_map(params![ticket, after], |r| Ok(Kept { n: r.get(0)?, hour: r.get(1)?, desk: r.get(2)?, sealed: r.get(3)? }))?.collect::<Result<_>>()?;
        Ok(Some(Thread { closed, notes }))
    }

    /// Newest first, a few at a time.
    pub fn tickets(&self) -> Result<Vec<Head>> {
        let mut s = self.db.prepare_cached(
            "SELECT t.id, t.closed, t.web, l.n, l.at, l.desk, f.mine FROM tickets t
             JOIN notes l ON l.n = (SELECT max(n) FROM notes WHERE ticket = t.id)
             JOIN notes f ON f.n = (SELECT min(n) FROM notes WHERE ticket = t.id)
             ORDER BY l.n DESC LIMIT 200",
        )?;
        let r = s.query_map([], |r| Ok(Head { ticket: r.get(0)?, closed: r.get(1)?, web: r.get(2)?, n: r.get(3)?, hour: r.get(4)?, answered: r.get(5)?, first: r.get(6)? }))?.collect();
        r
    }

    /// Our own key for Google's push service, made the first time.
    pub fn vapid(&self) -> Result<Vec<u8>> {
        self.db.execute("INSERT OR IGNORE INTO vapid(id, key) VALUES(1, ?1)", [crate::google::Vapid::new_key()])?;
        self.db.query_row("SELECT key FROM vapid", [], |r| r.get(0))
    }

    /// That address leads nowhere any more. The device may have given a new one meanwhile.
    pub fn forget_push(&self, dev: &str, endpoint: &str) -> Result<()> {
        self.db.execute("UPDATE devs SET push = NULL WHERE id = ?1 AND push = ?2", params![dev, endpoint]).map(|_| ())
    }

    /// The owner's board, as signed.
    pub fn board(&self) -> Result<Option<Signed>> {
        let s: Option<String> = self.db.query_row("SELECT signed FROM board", [], |r| r.get(0)).optional()?;
        Ok(s.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn put_board(&self, s: &Signed) -> Result<()> {
        self.db.execute("INSERT OR REPLACE INTO board(id, signed) VALUES(1, ?1)", [json(s)]).map(|_| ())
    }

    pub fn close(&self, ticket: &str, closed: bool) -> Result<()> {
        self.db.execute("UPDATE tickets SET closed = ?2, at = ?3 WHERE id = ?1", params![ticket, closed, hour()]).map(|_| ())
    }

    pub fn delete_ticket(&mut self, ticket: &str) -> Result<()> {
        let t = self.db.transaction()?;
        t.execute("DELETE FROM notes WHERE ticket = ?1", [ticket])?;
        t.execute("DELETE FROM tickets WHERE id = ?1", [ticket])?;
        t.commit()
    }

    pub fn expire(&self) -> Result<()> {
        self.expire_at(hour())
    }

    fn expire_at(&self, hour: i64) -> Result<()> {
        self.db.execute("DELETE FROM queue WHERE at < ?1", [hour - KEEP_HOURS])?;
        self.db.execute("DELETE FROM blobs WHERE at < ?1", [hour - KEEP_HOURS])?;
        self.db.execute("DELETE FROM safes WHERE at < ?1", [hour - SAFE_HOURS])?;
        self.db.execute("DELETE FROM tickets WHERE at < ?1 OR closed AND at < ?2", [hour - SILENT_HOURS, hour - CLOSED_HOURS])?;
        self.db.execute("DELETE FROM notes WHERE ticket NOT IN (SELECT id FROM tickets)", [])?;
        self.db.execute("DELETE FROM devs WHERE seen < ?1", [hour - FORGET_HOURS])?;
        self.db.execute("DELETE FROM otks WHERE dev NOT IN (SELECT id FROM devs)", [])?;
        self.db.execute("DELETE FROM pqs WHERE dev NOT IN (SELECT id FROM devs)", [])?;
        self.db.execute_batch("PRAGMA incremental_vacuum; PRAGMA wal_checkpoint(TRUNCATE);")
    }
}

#[cfg(test)]
impl Store {
    fn blob(&self, id: &str) -> Result<Option<Vec<u8>>> {
        self.find_blob(id)?.map(|(row, _)| self.blob_piece(row, id, 0)).transpose()
    }

    pub fn count(&self, table: &str) -> i64 {
        self.db.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0)).unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_database_from_before_keeps_its_mail() {
        let path = std::env::temp_dir().join(format!("ghosting-old-{}.db", std::process::id()));
        let p = path.to_str().unwrap();
        drop(Store::open(p, 1 << 30).unwrap());
        Connection::open(p).unwrap().execute_batch("ALTER TABLE queue DROP COLUMN quiet; INSERT INTO queue(dev, at, payload) VALUES('bob', 1, 'x');").unwrap();
        for _ in 0..2 {
            assert!(Store::open(p, 1 << 30).unwrap().newest("bob").unwrap() > 0);
        }
        for end in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{p}{end}"));
        }
    }

    #[test]
    fn tickets_are_kept_once_and_go_away() {
        let mut s = Store::open(":memory:", 1 << 30).unwrap();
        let add = |t: &str, id: &str, x: &str| Add { ticket: t.into(), id: id.into(), sealed: x.into(), more: false };
        assert_eq!(s.answer(&add("a", "1", "x"), "y").unwrap(), Put::Unknown);
        for _ in 0..2 {
            assert_eq!(s.report(&add("a", "1", "help"), None).unwrap(), Put::Ok);
        }
        assert_eq!(s.report(&add("b", "1", "web"), Some("web, for them")).unwrap(), Put::Ok);
        let n = s.tickets().unwrap();
        assert!(n.len() == 2 && n[0].ticket == "b" && n[0].web && !n[1].web && n[1].first == "help" && !n[1].answered);
        assert!(s.thread("a", 0, false).unwrap().unwrap().notes.is_empty(), "the app keeps its own words");
        s.answer(&add("a", "2", "for them"), "for me").unwrap();
        let (them, me) = (s.thread("a", 0, false).unwrap().unwrap(), s.thread("a", 0, true).unwrap().unwrap());
        assert!(them.notes.len() == 1 && them.notes[0].desk && them.notes[0].sealed == "for them" && s.thread("a", them.notes[0].n, false).unwrap().unwrap().notes.is_empty());
        assert!(me.notes.iter().map(|k| (k.desk, k.sealed.as_str())).eq([(false, "help"), (true, "for me")]));
        let l = s.tickets().unwrap();
        assert!(l[0].ticket == "a" && l[0].answered && l[0].first == "help" && !l[1].answered);

        s.close("a", true).unwrap();
        assert!(s.thread("a", 0, false).unwrap().unwrap().closed);
        s.answer(&add("a", "3", "bye"), "bye.").unwrap();
        assert!(s.thread("a", 0, false).unwrap().unwrap().closed, "an answer doesn't open it");
        s.report(&add("a", "4", "again"), None).unwrap();
        assert!(!s.thread("a", 0, false).unwrap().unwrap().closed);
        s.close("a", true).unwrap();
        s.expire_at(hour() + CLOSED_HOURS + 1).unwrap();
        assert!(s.thread("a", 0, true).unwrap().is_none() && s.count("notes") == 1);
        s.expire_at(hour() + SILENT_HOURS + 1).unwrap();
        assert_eq!((s.count("tickets"), s.count("notes")), (0, 0));

        for i in 0..MAX_WEB {
            assert_eq!(s.report(&add(&i.to_string(), "1", "x"), Some("x.")).unwrap(), Put::Ok);
        }
        assert_eq!(s.report(&add("one more", "1", "x"), Some("x.")).unwrap(), Put::Full);
        assert_eq!(s.report(&add("from the app", "1", "x"), None).unwrap(), Put::Ok, "the website can't keep the app out");
        for i in 0..MAX_NOTES {
            s.report(&add("from the app", &i.to_string(), "x"), None).unwrap();
        }
        assert_eq!(s.report(&add("from the app", "z", "x"), None).unwrap(), Put::Full);
        s.delete_ticket("from the app").unwrap();
        assert_eq!(s.count("notes"), MAX_WEB);
    }

    #[test]
    fn copies_of_accounts_have_a_room_of_their_own() {
        let mut s = Store::open(":memory:", 10 << 20).unwrap();
        let mut put = |id: &str, n: usize| s.put_safe(id, n, &vec![7; n][..]).unwrap();
        assert_eq!(put("a", 1 << 20), Put::Ok);
        assert_eq!(put("b", 3 << 19), Put::Full, "two tenths of everything");
        assert_eq!(put("a", 3 << 19), Put::Ok, "its own old one doesn't count");
        assert!(s.put_safe("a", 5, &b"abc"[..]).is_err());
        assert_eq!(s.safe("a").unwrap().unwrap().len(), 3 << 19, "half of a new one doesn't replace it");
        assert!(s.room().unwrap(), "attachments still fit");
        s.expire_at(hour() + SAFE_HOURS).unwrap();
        assert!(s.safe("a").unwrap().is_some());
        s.expire_at(hour() + SAFE_HOURS + 1).unwrap();
        assert!(s.safe("a").unwrap().is_none());
        assert_eq!(s.put_safe("c", 3, &b"abc"[..]).unwrap(), Put::Ok);
        s.drop_safe("c").unwrap();
        assert_eq!(s.count("safes"), 0);
    }

    #[test]
    fn mailbox_and_blobs_are_emptied() {
        let mut s = Store::open(":memory:", 1 << 30).unwrap();
        assert_eq!(s.put("bob", "x", false).unwrap(), Put::Unknown);
        s.hello("bob").unwrap();
        for p in ["1", "2", "3"] {
            assert_eq!(s.put("bob", p, false).unwrap(), Put::Ok);
        }
        let q = s.queued("bob", 0).unwrap();
        assert_eq!(q.iter().map(|m| m.1.as_str()).collect::<Vec<_>>(), ["1", "2", "3"]);
        s.ack("eve", q[0].0).unwrap();
        assert_eq!(s.queued("bob", 0).unwrap().len(), 3, "only the owner can delete");
        s.ack("bob", q[0].0).unwrap();
        assert_eq!(s.queued("bob", 0).unwrap().len(), 2);

        // done can come before the sender has said how many there are
        s.put_blob("b", 4, &b"data"[..]).unwrap();
        s.count_blob("b", None).unwrap();
        assert!(s.blob("b").unwrap().is_some());
        s.count_blob("b", Some(2)).unwrap();
        assert!(s.blob("b").unwrap().is_some());
        s.count_blob("b", None).unwrap();
        assert!(s.blob("b").unwrap().is_none());

        assert!(s.put_blob("half", 9, &b"data"[..]).is_err() && s.blob("half").unwrap().is_none(), "cut off: nothing stays");
        s.put_blob("old", 4, &b"data"[..]).unwrap();
        s.expire_at(hour() + KEEP_HOURS + 1).unwrap();
        assert!(s.blob("old").unwrap().is_none() && s.queued("bob", 0).unwrap().is_empty());
        assert_eq!(s.put("bob", "still known", false).unwrap(), Put::Ok);

        s.expire_at(hour() + KEEP_HOURS + 1).unwrap();
        s.put("bob", "receipt", true).unwrap();
        assert!(s.newest("bob").unwrap() == 0 && s.queued("bob", 0).unwrap().len() == 1, "delivered, but wakes nobody");

        let mut s = Store::open(":memory:", 10 << 20).unwrap();
        s.hello("bob").unwrap();
        let mut n = 0;
        while s.put_blob(&format!("{n}"), 1 << 20, std::io::repeat(7)).is_ok_and(|p| p == Put::Ok) {
            n += 1;
        }
        assert!((5..=7).contains(&n) && !s.room().unwrap(), "{n}");
        let big = "x".repeat(1 << 20);
        while s.put("bob", &big, false).unwrap() == Put::Ok {
            n += 1;
        }
        assert!((8..=10).contains(&n), "{n}: attachments leave room for messages");
        assert_eq!(s.queued("bob", 0).unwrap().len(), 1, "big ones one by one");
        s.hello("eve").unwrap();
        assert_eq!(s.count("devs"), 2, "and those for keys");
        s.max_bytes = 0;
        s.hello("mallory").unwrap();
        s.hello("bob").unwrap();
        assert_eq!(s.count("devs"), 2, "full: nobody new, but whoever is here stays");
    }
}
