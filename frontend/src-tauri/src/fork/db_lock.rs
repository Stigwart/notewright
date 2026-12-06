//! FORK: taking SQLite's write lock without colliding with another writer.
//!
//! The database runs in rollback-journal mode with sqlx's default 5 s busy
//! timeout. A plain `BEGIN` is deferred: the transaction takes a read lock at
//! its first read and asks for the write lock only at its first write. If
//! another connection holds the write lock at that moment, SQLite returns
//! "database is locked" (code 5) **at once**, without waiting the busy
//! timeout, because two readers both waiting to write would deadlock.
//!
//! A transaction that reads before it writes therefore begins with
//! [`begin_write`] (`BEGIN IMMEDIATE`): the write lock is taken up front, and
//! taking it waits for the busy timeout like any single write does.

use sqlx::{Sqlite, SqlitePool, Transaction};

/// Begins a transaction that holds the write lock from the start
/// (`BEGIN IMMEDIATE`). Use it for every transaction that reads and then
/// writes; one whose first statement writes is safe with a plain `begin`.
pub async fn begin_write(pool: &SqlitePool) -> Result<Transaction<'static, Sqlite>, sqlx::Error> {
    pool.begin_with("BEGIN IMMEDIATE").await
}

/// The SQLite result code of a database error ("5" busy, "6" locked, or an
/// extended code such as "517"), or `None` for any other error.
pub fn sqlite_code(error: &sqlx::Error) -> Option<i32> {
    error
        .as_database_error()
        .and_then(|e| e.code())
        .and_then(|code| code.parse().ok())
}

/// True for SQLITE_BUSY (5) and SQLITE_LOCKED (6), extended codes included:
/// another connection had the lock, and the same work may succeed later.
pub fn is_busy(error: &sqlx::Error) -> bool {
    sqlite_code(error).is_some_and(|code| matches!(code & 0xff, 5 | 6))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    use super::test_support::FileDb;
    use super::*;
    use crate::fork::export::store::test_support::insert_meeting;

    async fn read_then_write(
        mut tx: Transaction<'static, Sqlite>,
        meeting_id: &str,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("SELECT 1 FROM meetings WHERE id = ?")
            .bind(meeting_id)
            .fetch_optional(&mut *tx)
            .await?;
        sqlx::query("UPDATE meetings SET title = 'Renamed' WHERE id = ?")
            .bind(meeting_id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await
    }

    #[tokio::test]
    async fn a_deferred_read_then_write_fails_at_once_while_another_connection_writes() {
        let db = FileDb::new().await;
        insert_meeting(&db.pool, "m1", "Sync", "2026-12-05T10:00:00+00:00", None).await;
        let holder = db.hold_write_lock("m1").await;
        let tx = db.pool.begin().await.unwrap();
        let error = read_then_write(tx, "m1").await.unwrap_err();
        assert_eq!(sqlite_code(&error), Some(5));
        assert!(is_busy(&error));
        holder.release().await;
    }

    #[tokio::test]
    async fn begin_write_waits_for_the_other_connection() {
        let db = FileDb::new().await;
        insert_meeting(&db.pool, "m1", "Sync", "2026-12-05T10:00:00+00:00", None).await;
        let holder = db.hold_write_lock("m1").await;
        let committing = holder.committing();
        let release = holder.release_after(Duration::from_millis(200));
        let tx = begin_write(&db.pool).await.unwrap();
        assert!(
            committing.load(Ordering::SeqCst),
            "the write lock is only granted once the other writer lets go"
        );
        read_then_write(tx, "m1").await.unwrap();
        release.await.unwrap();
        let (title, folder): (String, Option<String>) =
            sqlx::query_as("SELECT title, folder_path FROM meetings WHERE id = 'm1'")
                .fetch_one(&db.pool)
                .await
                .unwrap();
        assert_eq!(title, "Renamed");
        assert_eq!(folder.as_deref(), Some("moved"), "both writes are kept");
    }

    #[test]
    fn only_busy_and_locked_count_as_busy() {
        assert!(!is_busy(&sqlx::Error::RowNotFound));
        assert!(!is_busy(&sqlx::Error::InvalidArgument("x".into())));
        assert_eq!(sqlite_code(&sqlx::Error::PoolTimedOut), None);
    }
}

#[cfg(test)]
pub(crate) mod test_support {
    //! A database file opened as the app opens it (several connections, the
    //! default 5 s busy timeout, rollback journal), and a second connection
    //! that holds the write lock, as the export does while it writes.

    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::Duration;

    use sqlx::migrate::MigrateDatabase;
    use sqlx::sqlite::SqliteConnectOptions;
    use sqlx::{Connection, Sqlite, SqliteConnection, SqlitePool};
    use tokio::sync::oneshot;
    use tokio::task::JoinHandle;

    pub struct FileDb {
        _dir: tempfile::TempDir,
        pub path: String,
        pub pool: SqlitePool,
    }

    impl FileDb {
        /// The app's own way (`database::manager`): `create_database`, then
        /// `SqlitePool::connect` with the default options, then migrations.
        pub async fn new() -> FileDb {
            let dir = tempfile::tempdir().unwrap();
            let path = dir
                .path()
                .join("meeting_minutes.sqlite")
                .to_string_lossy()
                .to_string();
            Sqlite::create_database(&path).await.unwrap();
            let pool = SqlitePool::connect(&path).await.unwrap();
            sqlx::migrate!("./migrations").run(&pool).await.unwrap();
            FileDb {
                _dir: dir,
                path,
                pool,
            }
        }

        /// Another pool on the same file with the given busy timeout (zero:
        /// a locked database fails at once, so a retry is quick to test).
        pub async fn pool_with_busy_timeout(&self, timeout: Duration) -> SqlitePool {
            let options = SqliteConnectOptions::new()
                .filename(&self.path)
                .busy_timeout(timeout);
            SqlitePool::connect_with(options).await.unwrap()
        }

        /// Another connection takes the write lock (`BEGIN IMMEDIATE` and an
        /// update of the meeting's folder, as the export writes it) and keeps
        /// it until released. Returns once the lock is held.
        pub async fn hold_write_lock(&self, meeting_id: &str) -> Holder {
            let mut conn = SqliteConnection::connect(&self.path).await.unwrap();
            let (locked_tx, locked_rx) = oneshot::channel();
            let (release_tx, release_rx) = oneshot::channel::<()>();
            let committing = Arc::new(AtomicBool::new(false));
            let flag = committing.clone();
            let meeting_id = meeting_id.to_string();
            let task = tokio::spawn(async move {
                sqlx::query("BEGIN IMMEDIATE")
                    .execute(&mut conn)
                    .await
                    .unwrap();
                sqlx::query("UPDATE meetings SET folder_path = 'moved' WHERE id = ?")
                    .bind(&meeting_id)
                    .execute(&mut conn)
                    .await
                    .unwrap();
                locked_tx.send(()).unwrap();
                // Also let go if the holder is dropped (a failed test).
                let _ = release_rx.await;
                flag.store(true, Ordering::SeqCst);
                sqlx::query("COMMIT").execute(&mut conn).await.unwrap();
                conn.close().await.unwrap();
            });
            locked_rx.await.unwrap();
            Holder {
                release: release_tx,
                task,
                committing,
            }
        }
    }

    pub struct Holder {
        release: oneshot::Sender<()>,
        task: JoinHandle<()>,
        committing: Arc<AtomicBool>,
    }

    impl Holder {
        /// Set once the holder starts to commit, that is to let go of the lock.
        pub fn committing(&self) -> Arc<AtomicBool> {
            self.committing.clone()
        }

        /// Lets go of the lock now; returns once committed.
        pub async fn release(self) {
            let _ = self.release.send(());
            self.task.await.unwrap();
        }

        /// Lets go of the lock after `after`, in the background; the handle
        /// ends once committed.
        pub fn release_after(self, after: Duration) -> JoinHandle<()> {
            tokio::spawn(async move {
                tokio::time::sleep(after).await;
                self.release().await;
            })
        }
    }
}
