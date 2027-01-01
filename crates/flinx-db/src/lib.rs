use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("SQLite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbStats {
    pub clipboard_count: i64,
    pub snippet_count: i64,
    pub db_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipboardItem {
    pub id: i64,
    pub kind: String,
    pub content: String,
    pub preview: String,
    pub content_hash: String,
    pub source_app: Option<String>,
    pub pinned: bool,
    #[serde(default)]
    pub tag: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snippet {
    pub id: i64,
    pub title: String,
    pub keyword: Option<String>,
    pub body: String,
    pub category: String,
    pub usage_count: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertSnippetInput {
    pub id: Option<i64>,
    pub title: String,
    pub keyword: Option<String>,
    pub body: String,
    pub category: String,
}

fn default_script_mode() -> String {
    "text".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptCommand {
    pub id: i64,
    pub title: String,
    pub keyword: Option<String>,
    pub shell: String,
    pub script: String,
    pub working_dir: Option<String>,
    #[serde(default = "default_script_mode")]
    pub mode: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertScriptInput {
    pub id: Option<i64>,
    pub title: String,
    pub keyword: Option<String>,
    pub shell: String,
    pub script: String,
    pub working_dir: Option<String>,
    #[serde(default = "default_script_mode")]
    pub mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncBundle {
    pub version: String,
    pub exported_at: i64,
    pub settings: HashMap<String, String>,
    pub snippets: Vec<Snippet>,
    pub scripts: Vec<ScriptCommand>,
    pub pinned_clipboard: Vec<ClipboardItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncImportSummary {
    pub settings_restored: usize,
    pub snippets_merged: usize,
    pub scripts_merged: usize,
    pub pinned_merged: usize,
}

pub struct FlinxDb {
    conn: Connection,
    path: String,
}

impl FlinxDb {
    pub fn open(path: impl AsRef<Path>) -> Result<Self, DbError> {
        let path_ref = path.as_ref();
        if let Some(parent) = path_ref.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let conn = Connection::open(path_ref)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;

        let db = Self {
            conn,
            path: path_ref.to_string_lossy().to_string(),
        };
        db.migrate()?;
        db.seed_default_snippets()?;
        db.seed_default_scripts()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<(), DbError> {
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS clipboard_items (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                kind TEXT NOT NULL CHECK(kind IN ('text', 'code', 'image', 'file')),
                content TEXT NOT NULL,
                preview TEXT NOT NULL,
                content_hash TEXT NOT NULL,
                source_app TEXT,
                pinned INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE UNIQUE INDEX IF NOT EXISTS idx_clipboard_hash
                ON clipboard_items(content_hash);

            CREATE TABLE IF NOT EXISTS image_cleanup (
                path TEXT PRIMARY KEY,
                digest TEXT NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_clipboard_image_path
                ON clipboard_items(content COLLATE NOCASE) WHERE kind IN ('image', 'file');
            CREATE TRIGGER IF NOT EXISTS clipboard_image_deleted
            AFTER DELETE ON clipboard_items WHEN OLD.kind = 'image'
            BEGIN
                INSERT OR IGNORE INTO image_cleanup(path, digest)
                VALUES (OLD.content, OLD.content_hash);
            END;

            CREATE INDEX IF NOT EXISTS idx_clipboard_pin_updated
                ON clipboard_items(pinned DESC, updated_at DESC);

            CREATE VIRTUAL TABLE IF NOT EXISTS clipboard_fts USING fts5(
                content,
                preview,
                content='clipboard_items',
                content_rowid='id'
            );

            CREATE TRIGGER IF NOT EXISTS clipboard_ai AFTER INSERT ON clipboard_items BEGIN
                INSERT INTO clipboard_fts(rowid, content, preview)
                VALUES (new.id, new.content, new.preview);
            END;

            CREATE TRIGGER IF NOT EXISTS clipboard_ad AFTER DELETE ON clipboard_items BEGIN
                INSERT INTO clipboard_fts(clipboard_fts, rowid, content, preview)
                VALUES('delete', old.id, old.content, old.preview);
            END;

            CREATE TRIGGER IF NOT EXISTS clipboard_au AFTER UPDATE ON clipboard_items BEGIN
                INSERT INTO clipboard_fts(clipboard_fts, rowid, content, preview)
                VALUES('delete', old.id, old.content, old.preview);
                INSERT INTO clipboard_fts(rowid, content, preview)
                VALUES (new.id, new.content, new.preview);
            END;

            CREATE TABLE IF NOT EXISTS snippets (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL,
                keyword TEXT UNIQUE,
                body TEXT NOT NULL,
                category TEXT NOT NULL DEFAULT 'general',
                usage_count INTEGER NOT NULL DEFAULT 0,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS launch_history (
                target_key TEXT PRIMARY KEY,
                launch_count INTEGER NOT NULL DEFAULT 0,
                last_used_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS query_boost (
                query TEXT NOT NULL,
                target_key TEXT NOT NULL,
                count INTEGER NOT NULL DEFAULT 0,
                last_used_at INTEGER NOT NULL,
                PRIMARY KEY (query, target_key)
            );

            CREATE TABLE IF NOT EXISTS scripts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                title TEXT NOT NULL,
                keyword TEXT UNIQUE,
                shell TEXT NOT NULL DEFAULT 'powershell',
                script TEXT NOT NULL,
                working_dir TEXT,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            "#,
        )?;

        // Safe additive column migration for v0.3.0 clipboard tags
        let has_tag: bool = {
            let mut stmt = self.conn.prepare("PRAGMA table_info(clipboard_items)")?;
            let cols: Vec<String> = stmt
                .query_map([], |r| r.get::<_, String>(1))?
                .filter_map(Result::ok)
                .collect();
            cols.iter().any(|c| c == "tag")
        };
        if !has_tag {
            self.conn.execute_batch(
                "ALTER TABLE clipboard_items ADD COLUMN tag TEXT;
                 CREATE INDEX IF NOT EXISTS idx_clipboard_tag ON clipboard_items(tag);",
            )?;
        }

        // Safe additive column migration for v0.3.0 Script Filter mode
        let has_script_mode: bool = {
            let mut stmt = self.conn.prepare("PRAGMA table_info(scripts)")?;
            let cols: Vec<String> = stmt
                .query_map([], |r| r.get::<_, String>(1))?
                .filter_map(Result::ok)
                .collect();
            cols.iter().any(|c| c == "mode")
        };
        if !has_script_mode {
            self.conn.execute_batch(
                "ALTER TABLE scripts ADD COLUMN mode TEXT NOT NULL DEFAULT 'text';",
            )?;
        }
        Ok(())
    }

    fn seed_default_snippets(&self) -> Result<(), DbError> {
        let seeded: Option<String> = self.get_setting("defaults_seeded")?;
        if seeded.is_some() {
            return Ok(());
        }
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM snippets", [], |r| r.get(0))?;
        if count == 0 {
            let defaults = [
                (
                    "Code Review Prompt",
                    Some("cr"),
                    "请帮我 Review 以下代码，重点关注边界条件、并发安全、性能瓶颈与潜在 Bug，并给出最小化修改建议：\n\n{{clipboard}}",
                    "ai",
                ),
                (
                    "Git Commit (Conventional)",
                    Some("gc"),
                    "feat({{date}}): ",
                    "git",
                ),
                (
                    "Daily Log Header",
                    Some("log"),
                    "## {{date}} {{time}}\n- Done:\n- Next:\n",
                    "general",
                ),
                (
                    "UUID Inline",
                    Some("id"),
                    "{{uuid}}",
                    "dev",
                ),
            ];
            for (title, kw, body, cat) in defaults {
                let _ = self.upsert_snippet(UpsertSnippetInput {
                    id: None,
                    title: title.to_string(),
                    keyword: kw.map(|s| s.to_string()),
                    body: body.to_string(),
                    category: cat.to_string(),
                });
            }
        }
        self.set_setting("defaults_seeded", "1")?;
        Ok(())
    }

    pub fn seed_default_scripts(&self) -> Result<(), DbError> {
        let seeded: Option<String> = self.get_setting("scripts_seeded")?;
        if seeded.is_some() {
            return Ok(());
        }
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM scripts", [], |r| r.get(0))?;
        if count == 0 {
            let defaults = [
                (
                    "本机公网 IP 查询",
                    Some("pubip"),
                    "powershell",
                    "(Invoke-RestMethod -Uri 'https://api.ipify.org?format=json' -TimeoutSec 5).ip",
                ),
                (
                    "系统运行时间与磁盘概览",
                    Some("sysinfo"),
                    "powershell",
                    "Get-PSDrive -PSProvider FileSystem | ForEach-Object { \"{0}:\\ 可用 {1} GB / 已用 {2} GB\" -f $_.Name, [math]::Round($_.Free/1GB,1), [math]::Round($_.Used/1GB,1) }",
                ),
                (
                    "当前目录 Git 状态",
                    Some("gst"),
                    "powershell",
                    "git status -sb",
                ),
            ];
            for (title, kw, shell, script) in defaults {
                let _ = self.upsert_script(UpsertScriptInput {
                    id: None,
                    title: title.to_string(),
                    keyword: kw.map(|s| s.to_string()),
                    shell: shell.to_string(),
                    script: script.to_string(),
                    working_dir: None,
                    mode: "text".to_string(),
                });
            }
        }
        self.set_setting("scripts_seeded", "1")?;
        Ok(())
    }

    pub fn stats(&self) -> Result<DbStats, DbError> {
        let clipboard_count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM clipboard_items", [], |r| r.get(0))?;
        let snippet_count: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM snippets", [], |r| r.get(0))?;

        Ok(DbStats {
            clipboard_count,
            snippet_count,
            db_path: self.path.clone(),
        })
    }

    /// Insert a new clipboard item or bump its timestamp if content_hash already exists.
    pub fn upsert_clipboard_item(
        &self,
        kind: &str,
        content: &str,
        preview: &str,
        content_hash: &str,
        source_app: Option<&str>,
        max_history: usize,
    ) -> Result<ClipboardItem, DbError> {
        let now = Utc::now().timestamp_millis();
        self.conn.execute(
            r#"
            INSERT INTO clipboard_items (kind, content, preview, content_hash, source_app, pinned, created_at, updated_at)
            VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?6)
            ON CONFLICT(content_hash) DO UPDATE SET
                updated_at = excluded.updated_at,
                source_app = COALESCE(excluded.source_app, clipboard_items.source_app),
                preview = excluded.preview
            "#,
            params![kind, content, preview, content_hash, source_app, now],
        )?;

        if max_history > 0 {
            self.prune_clipboard(max_history)?;
        }

        let item = self.conn.query_row(
            r#"
            SELECT id, kind, content, preview, content_hash, source_app, pinned, tag, created_at, updated_at
            FROM clipboard_items
            WHERE content_hash = ?1
            "#,
            params![content_hash],
            row_to_clipboard_item,
        )?;
        Ok(item)
    }

    fn prune_clipboard(&self, max_history: usize) -> Result<usize, DbError> {
        let deleted = self.conn.execute(
            r#"
            DELETE FROM clipboard_items
            WHERE pinned = 0 AND id NOT IN (
                SELECT id FROM clipboard_items
                WHERE pinned = 0
                ORDER BY updated_at DESC, id DESC
                LIMIT ?1
            )
            "#,
            params![max_history as i64],
        )?;
        Ok(deleted)
    }

    pub fn get_clipboard_item(&self, id: i64) -> Result<Option<ClipboardItem>, DbError> {
        self.conn
            .query_row(
                r#"
                SELECT id, kind, content, preview, content_hash, source_app, pinned, tag, created_at, updated_at
                FROM clipboard_items
                WHERE id = ?1
                "#,
                params![id],
                row_to_clipboard_item,
            )
            .optional()
            .map_err(DbError::from)
    }

    pub fn list_clipboard_items(
        &self,
        query: Option<&str>,
        kind_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ClipboardItem>, DbError> {
        self.list_clipboard_items_filtered(query, kind_filter, None, limit)
    }

    pub fn list_clipboard_items_filtered(
        &self,
        query: Option<&str>,
        kind_filter: Option<&str>,
        tag_filter: Option<&str>,
        limit: usize,
    ) -> Result<Vec<ClipboardItem>, DbError> {
        let limit_i64 = limit.clamp(1, 5000) as i64;
        let q = query.map(str::trim).unwrap_or("");
        let kind = kind_filter.filter(|k| !k.is_empty() && *k != "all");
        let tag = tag_filter.map(str::trim).filter(|t| !t.is_empty() && *t != "all");

        if q.is_empty() {
            return self.list_clipboard_recent(kind, tag, limit_i64);
        }

        if let Some(fts_query) = build_fts_query(q) {
            match self.search_clipboard_fts(&fts_query, kind, tag, limit_i64) {
                Ok(found) if !found.is_empty() => return Ok(found),
                _ => {}
            }
        }

        self.search_clipboard_like(q, kind, tag, limit_i64)
    }

    pub fn set_clipboard_tag(&self, id: i64, tag: Option<&str>) -> Result<(), DbError> {
        let clean = tag.map(str::trim).filter(|t| !t.is_empty());
        self.conn.execute(
            "UPDATE clipboard_items SET tag = ?1 WHERE id = ?2",
            params![clean, id],
        )?;
        Ok(())
    }

    pub fn list_clipboard_tags(&self) -> Result<Vec<String>, DbError> {
        let mut out = Vec::new();
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT tag FROM clipboard_items WHERE tag IS NOT NULL AND tag != '' ORDER BY tag ASC",
        )?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    fn list_clipboard_recent(
        &self,
        kind: Option<&str>,
        tag: Option<&str>,
        limit: i64,
    ) -> Result<Vec<ClipboardItem>, DbError> {
        let mut items = Vec::new();
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, kind, content, preview, content_hash, source_app, pinned, tag, created_at, updated_at
            FROM clipboard_items
            WHERE (?1 IS NULL OR kind = ?1)
              AND (?2 IS NULL OR tag = ?2)
            ORDER BY pinned DESC, updated_at DESC, id DESC
            LIMIT ?3
            "#,
        )?;
        let rows = stmt.query_map(params![kind, tag, limit], row_to_clipboard_item)?;
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    fn search_clipboard_fts(
        &self,
        fts_query: &str,
        kind: Option<&str>,
        tag: Option<&str>,
        limit: i64,
    ) -> Result<Vec<ClipboardItem>, DbError> {
        let mut items = Vec::new();
        let mut stmt = self.conn.prepare(
            r#"
            SELECT c.id, c.kind, c.content, c.preview, c.content_hash, c.source_app, c.pinned, c.tag, c.created_at, c.updated_at
            FROM clipboard_items c
            JOIN clipboard_fts f ON c.id = f.rowid
            WHERE clipboard_fts MATCH ?1
              AND (?2 IS NULL OR c.kind = ?2)
              AND (?3 IS NULL OR c.tag = ?3)
            ORDER BY c.pinned DESC, c.updated_at DESC, c.id DESC
            LIMIT ?4
            "#,
        )?;
        let rows = stmt.query_map(params![fts_query, kind, tag, limit], row_to_clipboard_item)?;
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    fn search_clipboard_like(
        &self,
        query: &str,
        kind: Option<&str>,
        tag: Option<&str>,
        limit: i64,
    ) -> Result<Vec<ClipboardItem>, DbError> {
        let pattern = format!("%{}%", query);
        let mut items = Vec::new();
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, kind, content, preview, content_hash, source_app, pinned, tag, created_at, updated_at
            FROM clipboard_items
            WHERE (?1 IS NULL OR kind = ?1)
              AND (?2 IS NULL OR tag = ?2)
              AND (content LIKE ?3 OR preview LIKE ?3 OR COALESCE(source_app, '') LIKE ?3 OR COALESCE(tag, '') LIKE ?3)
            ORDER BY pinned DESC, updated_at DESC, id DESC
            LIMIT ?4
            "#,
        )?;
        let rows = stmt.query_map(params![kind, tag, pattern, limit], row_to_clipboard_item)?;
        for row in rows {
            items.push(row?);
        }
        Ok(items)
    }

    pub fn toggle_pin_clipboard(&self, id: i64) -> Result<bool, DbError> {
        self.conn.execute(
            "UPDATE clipboard_items SET pinned = CASE WHEN pinned = 1 THEN 0 ELSE 1 END WHERE id = ?1",
            params![id],
        )?;
        let pinned: i64 = self.conn.query_row(
            "SELECT pinned FROM clipboard_items WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )?;
        Ok(pinned == 1)
    }

    pub fn track_image(&self, path: &str, digest: &str) -> Result<(), DbError> {
        self.conn.execute(
            "INSERT OR IGNORE INTO image_cleanup(path, digest) VALUES (?1, ?2)",
            params![path, digest],
        )?;
        Ok(())
    }

    pub fn pending_images(&self) -> Result<Vec<(String, String)>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT path, digest FROM image_cleanup c WHERE NOT EXISTS (
                SELECT 1 FROM clipboard_items i WHERE i.kind IN ('image', 'file')
                AND i.content = c.path COLLATE NOCASE
            )",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn forget_image(&self, path: &str) -> Result<(), DbError> {
        self.conn.execute("DELETE FROM image_cleanup WHERE path = ?1", [path])?;
        Ok(())
    }

    pub fn image_references(&self) -> Result<Vec<String>, DbError> {
        let mut stmt = self.conn.prepare(
            "SELECT content FROM clipboard_items WHERE kind IN ('image', 'file')",
        )?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn list_unpinned_image_items_oldest(&self) -> Result<Vec<(i64, String)>, DbError> {
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, content
            FROM clipboard_items
            WHERE kind = 'image' AND pinned = 0
            ORDER BY updated_at ASC, id ASC
            "#,
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn delete_clipboard_item(&self, id: i64) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM clipboard_items WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn clear_unpinned_clipboard(&self) -> Result<usize, DbError> {
        let count = self
            .conn
            .execute("DELETE FROM clipboard_items WHERE pinned = 0", [])?;
        Ok(count)
    }

    // ---- Snippets ----

    pub fn upsert_snippet(&self, input: UpsertSnippetInput) -> Result<Snippet, DbError> {
        let now = Utc::now().timestamp_millis();
        let keyword = input
            .keyword
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());
        let category = if input.category.trim().is_empty() {
            "general".to_string()
        } else {
            input.category.trim().to_string()
        };

        let id = if let Some(existing_id) = input.id {
            self.conn.execute(
                r#"
                UPDATE snippets
                SET title = ?1, keyword = ?2, body = ?3, category = ?4, updated_at = ?5
                WHERE id = ?6
                "#,
                params![input.title.trim(), keyword, input.body, category, now, existing_id],
            )?;
            existing_id
        } else {
            self.conn.execute(
                r#"
                INSERT INTO snippets (title, keyword, body, category, usage_count, created_at, updated_at)
                VALUES (?1, ?2, ?3, ?4, 0, ?5, ?5)
                "#,
                params![input.title.trim(), keyword, input.body, category, now],
            )?;
            self.conn.last_insert_rowid()
        };

        let snippet = self.conn.query_row(
            r#"
            SELECT id, title, keyword, body, category, usage_count, created_at, updated_at
            FROM snippets WHERE id = ?1
            "#,
            params![id],
            row_to_snippet,
        )?;
        Ok(snippet)
    }

    pub fn list_snippets(&self, query: Option<&str>) -> Result<Vec<Snippet>, DbError> {
        let q = query.map(str::trim).unwrap_or("");
        let mut items = Vec::new();
        if q.is_empty() {
            let mut stmt = self.conn.prepare(
                r#"
                SELECT id, title, keyword, body, category, usage_count, created_at, updated_at
                FROM snippets
                ORDER BY usage_count DESC, updated_at DESC
                "#,
            )?;
            let rows = stmt.query_map([], row_to_snippet)?;
            for row in rows {
                items.push(row?);
            }
        } else {
            let pattern = format!("%{}%", q);
            let mut stmt = self.conn.prepare(
                r#"
                SELECT id, title, keyword, body, category, usage_count, created_at, updated_at
                FROM snippets
                WHERE title LIKE ?1 OR COALESCE(keyword, '') LIKE ?1 OR body LIKE ?1 OR category LIKE ?1
                ORDER BY usage_count DESC, updated_at DESC
                "#,
            )?;
            let rows = stmt.query_map(params![pattern], row_to_snippet)?;
            for row in rows {
                items.push(row?);
            }
        }
        Ok(items)
    }

    pub fn delete_snippet(&self, id: i64) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM snippets WHERE id = ?1", params![id])?;
        Ok(())
    }

    pub fn increment_snippet_usage(&self, id: i64) -> Result<(), DbError> {
        let now = Utc::now().timestamp_millis();
        self.conn.execute(
            "UPDATE snippets SET usage_count = usage_count + 1, updated_at = ?1 WHERE id = ?2",
            params![now, id],
        )?;
        Ok(())
    }

    // ---- Settings ----

    pub fn get_setting(&self, key: &str) -> Result<Option<String>, DbError> {
        self.conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |r| r.get(0),
            )
            .optional()
            .map_err(DbError::from)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<(), DbError> {
        self.conn.execute(
            r#"
            INSERT INTO settings (key, value) VALUES (?1, ?2)
            ON CONFLICT(key) DO UPDATE SET value = excluded.value
            "#,
            params![key, value],
        )?;
        Ok(())
    }

    pub fn get_all_settings(&self) -> Result<HashMap<String, String>, DbError> {
        let mut map = HashMap::new();
        let mut stmt = self.conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (k, v) = row?;
            map.insert(k, v);
        }
        Ok(map)
    }

    // ---- Frecency & Query Learning (adaptive ranking) ----

    pub fn record_launch(&self, target_key: &str, query: Option<&str>) -> Result<(), DbError> {
        let now = Utc::now().timestamp_millis();
        self.conn.execute(
            r#"
            INSERT INTO launch_history (target_key, launch_count, last_used_at)
            VALUES (?1, 1, ?2)
            ON CONFLICT(target_key) DO UPDATE SET
                launch_count = launch_count + 1,
                last_used_at = excluded.last_used_at
            "#,
            params![target_key, now],
        )?;

        if let Some(q) = query.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
            self.conn.execute(
                r#"
                INSERT INTO query_boost (query, target_key, count, last_used_at)
                VALUES (?1, ?2, 1, ?3)
                ON CONFLICT(query, target_key) DO UPDATE SET
                    count = count + 1,
                    last_used_at = excluded.last_used_at
                "#,
                params![q, target_key, now],
            )?;
        }
        Ok(())
    }

    /// Returns frecency boost score map keyed by `target_key`.
    pub fn get_frecency_boosts(&self, query: Option<&str>) -> Result<HashMap<String, i32>, DbError> {
        let mut boosts = HashMap::new();
        let now = Utc::now().timestamp_millis();

        let mut stmt = self
            .conn
            .prepare("SELECT target_key, launch_count, last_used_at FROM launch_history")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        for row in rows {
            let (key, count, last_used) = row?;
            let age_hours = ((now - last_used).max(0) / 3_600_000) as i32;
            let recency = if age_hours < 2 {
                120
            } else if age_hours < 24 {
                70
            } else if age_hours < 168 {
                30
            } else {
                10
            };
            let freq = (count.min(30) as i32) * 15;
            boosts.insert(key, recency + freq);
        }

        if let Some(q) = query.map(|s| s.trim().to_lowercase()).filter(|s| !s.is_empty()) {
            let mut qstmt = self.conn.prepare(
                "SELECT target_key, count FROM query_boost WHERE query = ?1",
            )?;
            let qrows = qstmt.query_map(params![q], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?))
            })?;
            for row in qrows {
                let (key, count) = row?;
                let entry = boosts.entry(key).or_insert(0);
                *entry += 250 + (count.min(10) as i32) * 40;
            }
        }

        Ok(boosts)
    }

    // ---- Custom Script Commands ----

    pub fn upsert_script(&self, input: UpsertScriptInput) -> Result<ScriptCommand, DbError> {
        let now = Utc::now().timestamp_millis();
        let keyword = input
            .keyword
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty());
        let shell = if input.shell.trim().is_empty() {
            "powershell".to_string()
        } else {
            input.shell.trim().to_lowercase()
        };
        let working_dir = input
            .working_dir
            .map(|d| d.trim().to_string())
            .filter(|d| !d.is_empty());
        let mode = if input.mode.trim().eq_ignore_ascii_case("script_filter") {
            "script_filter".to_string()
        } else {
            "text".to_string()
        };

        let id = if let Some(existing_id) = input.id {
            self.conn.execute(
                r#"
                UPDATE scripts
                SET title = ?1, keyword = ?2, shell = ?3, script = ?4, working_dir = ?5, mode = ?6, updated_at = ?7
                WHERE id = ?8
                "#,
                params![
                    input.title.trim(),
                    keyword,
                    shell,
                    input.script,
                    working_dir,
                    mode,
                    now,
                    existing_id
                ],
            )?;
            existing_id
        } else {
            self.conn.execute(
                r#"
                INSERT INTO scripts (title, keyword, shell, script, working_dir, mode, created_at, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)
                "#,
                params![input.title.trim(), keyword, shell, input.script, working_dir, mode, now],
            )?;
            self.conn.last_insert_rowid()
        };

        let row = self.conn.query_row(
            r#"
            SELECT id, title, keyword, shell, script, working_dir, mode, created_at, updated_at
            FROM scripts WHERE id = ?1
            "#,
            params![id],
            row_to_script,
        )?;
        Ok(row)
    }

    pub fn list_scripts(&self) -> Result<Vec<ScriptCommand>, DbError> {
        let mut out = Vec::new();
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, title, keyword, shell, script, working_dir, mode, created_at, updated_at
            FROM scripts
            ORDER BY updated_at DESC
            "#,
        )?;
        let rows = stmt.query_map([], row_to_script)?;
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_script(&self, id: i64) -> Result<Option<ScriptCommand>, DbError> {
        self.conn
            .query_row(
                r#"
                SELECT id, title, keyword, shell, script, working_dir, mode, created_at, updated_at
                FROM scripts WHERE id = ?1
                "#,
                params![id],
                row_to_script,
            )
            .optional()
            .map_err(DbError::from)
    }

    pub fn delete_script(&self, id: i64) -> Result<(), DbError> {
        self.conn
            .execute("DELETE FROM scripts WHERE id = ?1", params![id])?;
        Ok(())
    }

    // ---- Export / Import / Cross-Device Sync Bundle ----

    pub fn export_sync_bundle(&self, app_version: &str) -> Result<SyncBundle, DbError> {
        const PORTABLE_KEYS: &[&str] = &[
            "max_history",
            "ignored_apps",
            "workspace_roots",
            "custom_redact_rules",
            "shortcuts",
            "theme",
            "privacy_mask",
            "web_search_engines",
            "text_expander_enabled",
            "text_expander_prefix",
            "panel_opacity",
        ];

        let all_settings = self.get_all_settings()?;
        let mut settings = HashMap::new();
        for k in PORTABLE_KEYS {
            if let Some(v) = all_settings.get(*k) {
                settings.insert((*k).to_string(), v.clone());
            }
        }

        let snippets = self.list_snippets(None)?;
        let scripts = self.list_scripts()?;

        let mut pinned_clipboard = Vec::new();
        let mut stmt = self.conn.prepare(
            r#"
            SELECT id, kind, content, preview, content_hash, source_app, pinned, tag, created_at, updated_at
            FROM clipboard_items
            WHERE pinned = 1 AND kind IN ('text', 'code')
            ORDER BY updated_at DESC
            LIMIT 100
            "#,
        )?;
        let rows = stmt.query_map([], row_to_clipboard_item)?;
        for r in rows {
            pinned_clipboard.push(r?);
        }

        Ok(SyncBundle {
            version: app_version.to_string(),
            exported_at: Utc::now().timestamp_millis(),
            settings,
            snippets,
            scripts,
            pinned_clipboard,
        })
    }

    pub fn import_sync_bundle(&self, bundle: &SyncBundle) -> Result<SyncImportSummary, DbError> {
        const PORTABLE_KEYS: &[&str] = &[
            "max_history",
            "ignored_apps",
            "workspace_roots",
            "custom_redact_rules",
            "shortcuts",
            "theme",
            "privacy_mask",
            "web_search_engines",
            "text_expander_enabled",
            "text_expander_prefix",
            "panel_opacity",
        ];

        let mut settings_restored = 0usize;
        for (k, v) in &bundle.settings {
            if PORTABLE_KEYS.contains(&k.as_str()) {
                self.set_setting(k, v)?;
                settings_restored += 1;
            }
        }

        // Idempotent merge of snippets (match by keyword or title+body)
        let existing_snips = self.list_snippets(None)?;
        let mut snippets_merged = 0usize;
        for s in &bundle.snippets {
            let match_id = existing_snips
                .iter()
                .find(|e| {
                    (s.keyword.is_some() && e.keyword == s.keyword)
                        || (e.title == s.title && e.body == s.body)
                })
                .map(|e| e.id);
            let _ = self.upsert_snippet(UpsertSnippetInput {
                id: match_id,
                title: s.title.clone(),
                keyword: s.keyword.clone(),
                body: s.body.clone(),
                category: s.category.clone(),
            })?;
            snippets_merged += 1;
        }

        // Idempotent merge of scripts (match by keyword or title+script)
        let existing_scripts = self.list_scripts()?;
        let mut scripts_merged = 0usize;
        for sc in &bundle.scripts {
            let match_id = existing_scripts
                .iter()
                .find(|e| {
                    (sc.keyword.is_some() && e.keyword == sc.keyword)
                        || (e.title == sc.title && e.script == sc.script)
                })
                .map(|e| e.id);
            let _ = self.upsert_script(UpsertScriptInput {
                id: match_id,
                title: sc.title.clone(),
                keyword: sc.keyword.clone(),
                shell: sc.shell.clone(),
                script: sc.script.clone(),
                working_dir: sc.working_dir.clone(),
                mode: sc.mode.clone(),
            })?;
            scripts_merged += 1;
        }

        // Idempotent merge of pinned text/code clipboard items
        let mut pinned_merged = 0usize;
        for item in &bundle.pinned_clipboard {
            if item.kind != "text" && item.kind != "code" {
                continue;
            }
            let upserted = self.upsert_clipboard_item(
                &item.kind,
                &item.content,
                &item.preview,
                &item.content_hash,
                item.source_app.as_deref(),
                0,
            )?;
            self.conn.execute(
                "UPDATE clipboard_items SET pinned = 1, tag = COALESCE(?1, tag) WHERE id = ?2",
                params![item.tag, upserted.id],
            )?;
            pinned_merged += 1;
        }

        Ok(SyncImportSummary {
            settings_restored,
            snippets_merged,
            scripts_merged,
            pinned_merged,
        })
    }
}

fn row_to_script(r: &rusqlite::Row<'_>) -> rusqlite::Result<ScriptCommand> {
    Ok(ScriptCommand {
        id: r.get(0)?,
        title: r.get(1)?,
        keyword: r.get(2)?,
        shell: r.get(3)?,
        script: r.get(4)?,
        working_dir: r.get(5)?,
        mode: r.get(6)?,
        created_at: r.get(7)?,
        updated_at: r.get(8)?,
    })
}

fn row_to_clipboard_item(r: &rusqlite::Row<'_>) -> rusqlite::Result<ClipboardItem> {
    Ok(ClipboardItem {
        id: r.get(0)?,
        kind: r.get(1)?,
        content: r.get(2)?,
        preview: r.get(3)?,
        content_hash: r.get(4)?,
        source_app: r.get(5)?,
        pinned: r.get::<_, i64>(6)? != 0,
        tag: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

fn row_to_snippet(r: &rusqlite::Row<'_>) -> rusqlite::Result<Snippet> {
    Ok(Snippet {
        id: r.get(0)?,
        title: r.get(1)?,
        keyword: r.get(2)?,
        body: r.get(3)?,
        category: r.get(4)?,
        usage_count: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}

fn build_fts_query(input: &str) -> Option<String> {
    let tokens: Vec<String> = input
        .split_whitespace()
        .filter_map(|tok| {
            let clean: String = tok
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if clean.len() >= 2 {
                Some(format!("\"{}\"*", clean))
            } else {
                None
            }
        })
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" AND "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn temp_db() -> (FlinxDb, std::path::PathBuf) {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let tmp = std::env::temp_dir().join(format!("flinx_test_{}_{}.db", std::process::id(), n));
        let _ = std::fs::remove_file(&tmp);
        let db = FlinxDb::open(&tmp).expect("open db");
        (db, tmp)
    }

    #[test]
    fn initializes_schema_and_default_snippets() {
        let (db, path) = temp_db();
        let stats = db.stats().expect("stats");
        assert_eq!(stats.clipboard_count, 0);
        assert!(stats.snippet_count >= 4);
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn clipboard_upsert_dedup_search_and_prune() {
        let (db, path) = temp_db();
        let item1 = db
            .upsert_clipboard_item("code", "fn main() { println!(\"hello\"); }", "fn main()", "h1", Some("Code.exe"), 2)
            .expect("insert 1");
        db.toggle_pin_clipboard(item1.id).expect("pin 1");

        db.upsert_clipboard_item("text", "你好世界 Rust 工具", "你好世界", "h2", Some("WeChat.exe"), 2)
            .expect("insert 2");
        db.upsert_clipboard_item("text", "third entry token", "third entry", "h3", None, 2)
            .expect("insert 3");
        db.upsert_clipboard_item("text", "fourth entry", "fourth entry", "h4", None, 2)
            .expect("insert 4");

        // Pinned item1 + 2 unpinned items (h3, h4) = 3 items
        let all = db.list_clipboard_items(None, None, 50).expect("list");
        assert_eq!(all.len(), 3);
        assert!(all[0].pinned);

        // FTS5 search
        let fts = db.list_clipboard_items(Some("println"), None, 20).expect("fts");
        assert_eq!(fts.len(), 1);
        assert_eq!(fts[0].content_hash, "h1");

        // Re-insert CJK and test LIKE fallback
        db.upsert_clipboard_item("text", "中文脱敏测试", "中文脱敏测试", "h5", None, 10)
            .expect("insert cjk");
        let cjk = db.list_clipboard_items(Some("脱敏"), None, 20).expect("cjk");
        assert_eq!(cjk.len(), 1);

        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn settings_roundtrip() {
        let (db, path) = temp_db();
        db.set_setting("max_history", "300").expect("set");
        assert_eq!(db.get_setting("max_history").unwrap().as_deref(), Some("300"));
        let all = db.get_all_settings().expect("all");
        assert_eq!(all.get("max_history").map(String::as_str), Some("300"));
        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn clipboard_special_chars_clear_unpinned_and_snippet_crud() {
        let (db, path) = temp_db();
        let p1 = db
            .upsert_clipboard_item("text", "sk-proj-abc1234567890", "sk-proj-abc", "hs1", Some("Code.exe"), 50)
            .unwrap();
        db.toggle_pin_clipboard(p1.id).unwrap();
        db.upsert_clipboard_item("text", "192.168.1.100:8080/api?a=1&b=2", "192.168.1.100", "hs2", None, 50)
            .unwrap();

        // Special-character queries must never trigger FTS5 syntax errors
        let r1 = db.list_clipboard_items(Some("sk-proj-"), None, 20).unwrap();
        assert_eq!(r1.len(), 1);
        let r2 = db.list_clipboard_items(Some("192.168.1.100"), None, 20).unwrap();
        assert_eq!(r2.len(), 1);
        let r3 = db.list_clipboard_items(Some("\"unclosed OR AND *"), None, 20).unwrap();
        assert!(r3.is_empty());

        // Clear unpinned preserves pinned
        let cleared = db.clear_unpinned_clipboard().unwrap();
        assert_eq!(cleared, 1);
        let remaining = db.list_clipboard_items(None, None, 20).unwrap();
        assert_eq!(remaining.len(), 1);
        assert!(remaining[0].pinned);

        // Snippet CRUD + usage increment
        let s = db
            .upsert_snippet(UpsertSnippetInput {
                id: None,
                title: "Deploy Note".to_string(),
                keyword: Some("dep".to_string()),
                body: "Deploy {{date}}".to_string(),
                category: "ops".to_string(),
            })
            .unwrap();
        db.increment_snippet_usage(s.id).unwrap();
        let found = db.list_snippets(Some("dep")).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].usage_count, 1);

        // Update existing snippet
        let updated = db
            .upsert_snippet(UpsertSnippetInput {
                id: Some(s.id),
                title: "Deploy Note v2".to_string(),
                keyword: Some("dep".to_string()),
                body: "Deploy v2 {{date}}".to_string(),
                category: "ops".to_string(),
            })
            .unwrap();
        assert_eq!(updated.title, "Deploy Note v2");

        db.delete_snippet(s.id).unwrap();
        assert!(db.list_snippets(Some("dep")).unwrap().is_empty());

        drop(db);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sync_bundle_export_and_idempotent_import() {
        let (db1, path1) = temp_db();
        db1.set_setting("theme", "light").unwrap();
        let pinned = db1
            .upsert_clipboard_item("code", "let x = 42;", "let x = 42;", "pin_hash_1", Some("Code.exe"), 50)
            .unwrap();
        db1.toggle_pin_clipboard(pinned.id).unwrap();

        let bundle = db1.export_sync_bundle("0.2.0").expect("export");
        assert_eq!(bundle.settings.get("theme").map(String::as_str), Some("light"));
        assert_eq!(bundle.pinned_clipboard.len(), 1);
        assert!(bundle.snippets.len() >= 4);
        assert!(bundle.scripts.len() >= 3);

        // Import into a clean second DB, then import again to verify idempotency
        let (db2, path2) = temp_db();
        let sum1 = db2.import_sync_bundle(&bundle).expect("import 1");
        assert_eq!(sum1.pinned_merged, 1);
        assert_eq!(db2.get_setting("theme").unwrap().as_deref(), Some("light"));
        let snip_count_after_1 = db2.list_snippets(None).unwrap().len();
        let script_count_after_1 = db2.list_scripts().unwrap().len();

        let _sum2 = db2.import_sync_bundle(&bundle).expect("import 2");
        assert_eq!(db2.list_snippets(None).unwrap().len(), snip_count_after_1);
        assert_eq!(db2.list_scripts().unwrap().len(), script_count_after_1);

        drop(db1);
        drop(db2);
        let _ = std::fs::remove_file(path1);
        let _ = std::fs::remove_file(path2);
    }

    #[test]
    fn clipboard_tags_and_filtering() {
        let (db, path) = temp_db();
        let a = db
            .upsert_clipboard_item("code", "SELECT * FROM users;", "SELECT", "t1", None, 100)
            .unwrap();
        let b = db
            .upsert_clipboard_item("text", "meeting notes", "meeting", "t2", None, 100)
            .unwrap();
        db.set_clipboard_tag(a.id, Some("SQL")).unwrap();
        db.set_clipboard_tag(b.id, Some("工作")).unwrap();

        let tags = db.list_clipboard_tags().unwrap();
        assert_eq!(tags, vec!["SQL".to_string(), "工作".to_string()]);

        let filtered = db
            .list_clipboard_items_filtered(None, None, Some("SQL"), 50)
            .unwrap();
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, a.id);
        assert_eq!(filtered[0].tag.as_deref(), Some("SQL"));

        // Regression: tag filter must apply in SQL BEFORE LIMIT so older tagged rows are never dropped
        db.upsert_clipboard_item("text", "newer 1", "newer 1", "t3", None, 100)
            .unwrap();
        db.upsert_clipboard_item("text", "newer 2", "newer 2", "t4", None, 100)
            .unwrap();
        let older_tagged = db
            .list_clipboard_items_filtered(None, None, Some("SQL"), 1)
            .unwrap();
        assert_eq!(older_tagged.len(), 1);
        assert_eq!(older_tagged[0].id, a.id);

        db.set_clipboard_tag(a.id, None).unwrap();
        assert_eq!(db.list_clipboard_tags().unwrap(), vec!["工作".to_string()]);

        drop(db);
        let _ = std::fs::remove_file(path);
    }
}
