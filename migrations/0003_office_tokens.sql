-- The office engine's tokens (docs/files.md, 「Office files」): each kept by its SHA-256, opening one file to one
-- reader until it ends.
CREATE TABLE office_tokens (
  digest TEXT PRIMARY KEY,
  file_id TEXT NOT NULL,
  reader TEXT NOT NULL,
  owner TEXT NOT NULL,
  place TEXT NOT NULL,
  path TEXT NOT NULL,
  share_id INTEGER,
  may_write INTEGER NOT NULL,
  name TEXT,
  expires_at INTEGER NOT NULL
);
