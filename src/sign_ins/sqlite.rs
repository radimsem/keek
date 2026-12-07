use rusqlite::Connection;

/// The first `NOT NULL` column of `table` without a default that `filled` leaves out.
pub(super) fn unknown_required_column(
    store: &Connection,
    table: &str,
    filled: &[&str],
) -> rusqlite::Result<Option<String>> {
    let mut statement = store.prepare(&format!("PRAGMA table_info({table})"))?;
    let columns = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, String>("name")?,
                row.get::<_, bool>("notnull")?,
                row.get::<_, Option<String>>("dflt_value")?,
                row.get::<_, i64>("pk")?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(columns
        .into_iter()
        .find(|(name, not_null, default, pk)| {
            *not_null && default.is_none() && *pk == 0 && !filled.contains(&name.as_str())
        })
        .map(|(name, ..)| name))
}
