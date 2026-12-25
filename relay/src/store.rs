//! What the relay keeps: sealed envelopes and attachments until they are fetched, and public keys.
//! No sender, no exact time, no IP address. Everything has an expiry.
use proto::{DeviceList, PreKeys, SignedKey, SignedList, MAX_BLOB};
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
const MAIL: i64 = 9;
const KEYS: i64 = 10;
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

    /// `reads`: the sender says how many devices will fetch it. None: one of them is done.
    pub fn count_blob(&self, id: &str, reads: Option<u32>) -> Result<()> {
        match reads {
            Some(n) => self.db.execute("UPDATE blobs SET reads = ?2 WHERE id = ?1", params![id, n])?,
            None => self.db.execute("UPDATE blobs SET done = done + 1 WHERE id = ?1", [id])?,
        };
        self.db.execute("DELETE FROM blobs WHERE id = ?1 AND done >= reads", [id]).map(|_| ())
    }

    pub fn expire(&self) -> Result<()> {
        self.expire_at(hour())
    }

    fn expire_at(&self, hour: i64) -> Result<()> {
        self.db.execute("DELETE FROM queue WHERE at < ?1", [hour - KEEP_HOURS])?;
        self.db.execute("DELETE FROM blobs WHERE at < ?1", [hour - KEEP_HOURS])?;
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
