//! One transaction type over both backends.
//!
//! A conditional write and its lock check must commit together. The SQL is
//! written once with `?` placeholders; the Postgres arm numbers them. Rows
//! come back as text columns (`CAST(... AS TEXT)` in the query), which keeps
//! the helper free of per-type decoding.
//!
//! Every `sql` passed here is built only from code constants and
//! whitelisted table names; every value goes in as a [`Bind`]. That is why
//! the text is handed to sqlx as [`sqlx::AssertSqlSafe`].

use sqlx::Row;

use super::DbPool;

/// A bound value.
pub(crate) enum Bind<'a> {
    Text(&'a str),
    Int(i64),
}

pub(crate) enum Tx {
    Sqlite(sqlx::Transaction<'static, sqlx::Sqlite>),
    Postgres(sqlx::Transaction<'static, sqlx::Postgres>),
}

impl Tx {
    pub(crate) async fn begin(pool: &DbPool) -> sqlx::Result<Self> {
        Ok(match pool {
            DbPool::Sqlite(p) => Tx::Sqlite(p.begin().await?),
            DbPool::Postgres(p) => Tx::Postgres(p.begin().await?),
        })
    }

    /// Serialise every transaction that names `key` until this one ends.
    /// Postgres runs READ COMMITTED, so two transactions can both read "no
    /// lock" and then both act; an advisory lock held to commit makes the
    /// check and the act one step per key. SQLite needs nothing: the first
    /// statement of each of these transactions is a write, which takes the
    /// database write lock.
    pub(crate) async fn serialize_on(&mut self, key: &str) -> sqlx::Result<()> {
        match self {
            Tx::Sqlite(_) => Ok(()),
            Tx::Postgres(tx) => {
                sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
                    .bind(key)
                    .execute(&mut **tx)
                    .await?;
                Ok(())
            }
        }
    }

    /// Run a statement; the number of rows it changed.
    pub(crate) async fn execute(&mut self, sql: &str, binds: &[Bind<'_>]) -> sqlx::Result<u64> {
        match self {
            Tx::Sqlite(tx) => {
                let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
                for b in binds {
                    q = match b {
                        Bind::Text(s) => q.bind(*s),
                        Bind::Int(i) => q.bind(*i),
                    };
                }
                Ok(q.execute(&mut **tx).await?.rows_affected())
            }
            Tx::Postgres(tx) => {
                let numbered = number_placeholders(sql);
                let mut q = sqlx::query(sqlx::AssertSqlSafe(numbered));
                for b in binds {
                    q = match b {
                        Bind::Text(s) => q.bind(*s),
                        Bind::Int(i) => q.bind(*i),
                    };
                }
                Ok(q.execute(&mut **tx).await?.rows_affected())
            }
        }
    }

    /// Run a query whose every selected column is text; one `Vec` per row.
    pub(crate) async fn fetch_texts(
        &mut self,
        sql: &str,
        binds: &[Bind<'_>],
    ) -> sqlx::Result<Vec<Vec<String>>> {
        match self {
            Tx::Sqlite(tx) => {
                let mut q = sqlx::query(sqlx::AssertSqlSafe(sql));
                for b in binds {
                    q = match b {
                        Bind::Text(s) => q.bind(*s),
                        Bind::Int(i) => q.bind(*i),
                    };
                }
                let rows = q.fetch_all(&mut **tx).await?;
                rows.iter()
                    .map(|r| {
                        (0..r.columns().len())
                            .map(|i| r.try_get::<String, _>(i))
                            .collect::<sqlx::Result<Vec<String>>>()
                    })
                    .collect()
            }
            Tx::Postgres(tx) => {
                let numbered = number_placeholders(sql);
                let mut q = sqlx::query(sqlx::AssertSqlSafe(numbered));
                for b in binds {
                    q = match b {
                        Bind::Text(s) => q.bind(*s),
                        Bind::Int(i) => q.bind(*i),
                    };
                }
                let rows = q.fetch_all(&mut **tx).await?;
                rows.iter()
                    .map(|r| {
                        (0..r.columns().len())
                            .map(|i| r.try_get::<String, _>(i))
                            .collect::<sqlx::Result<Vec<String>>>()
                    })
                    .collect()
            }
        }
    }

    pub(crate) async fn commit(self) -> sqlx::Result<()> {
        match self {
            Tx::Sqlite(tx) => tx.commit().await,
            Tx::Postgres(tx) => tx.commit().await,
        }
    }

    pub(crate) async fn rollback(self) -> sqlx::Result<()> {
        match self {
            Tx::Sqlite(tx) => tx.rollback().await,
            Tx::Postgres(tx) => tx.rollback().await,
        }
    }
}

/// `?` placeholders to Postgres `$1, $2, ...`. The statements in this crate
/// carry no literal `?` inside a string.
fn number_placeholders(sql: &str) -> String {
    let mut out = String::with_capacity(sql.len() + 8);
    let mut n = 0;
    for ch in sql.chars() {
        if ch == '?' {
            n += 1;
            out.push('$');
            out.push_str(&n.to_string());
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::number_placeholders;

    #[test]
    fn placeholders_are_numbered_in_order() {
        assert_eq!(
            number_placeholders("UPDATE t SET a = ?, b = ? WHERE c = ?"),
            "UPDATE t SET a = $1, b = $2 WHERE c = $3"
        );
    }
}
