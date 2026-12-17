-- Tab Shelf schema, v1.
-- Times are ISO-8601 UTC text, always `YYYY-MM-DDTHH:MM:SS.mmmZ`, so string order is time order.
-- IDs are ULIDs. Every mutable row carries a `version` that goes up by one on each write.

CREATE TABLE folders (
  id          TEXT PRIMARY KEY,
  name        TEXT NOT NULL,
  note        TEXT,
  created_at  TEXT NOT NULL,
  updated_at  TEXT NOT NULL,
  archived_at TEXT,
  version     INTEGER NOT NULL DEFAULT 1
);

CREATE TABLE folder_tags (
  folder_id TEXT NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
  tag       TEXT NOT NULL,
  PRIMARY KEY (folder_id, tag)
);
CREATE INDEX folder_tags_tag ON folder_tags(tag);

CREATE TABLE links (
  id           TEXT PRIMARY KEY,
  folder_id    TEXT REFERENCES folders(id),
  url          TEXT NOT NULL,
  title        TEXT NOT NULL,
  position     REAL NOT NULL,
  stashed_at   TEXT NOT NULL,
  stashed_from TEXT,
  updated_at   TEXT NOT NULL,
  archived_at  TEXT,
  deleted_at   TEXT,
  version      INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX links_folder ON links(folder_id, position);

CREATE TABLE visits (
  link_id    TEXT NOT NULL REFERENCES links(id) ON DELETE CASCADE,
  visited_at TEXT NOT NULL
);
CREATE INDEX visits_link ON visits(link_id, visited_at);

CREATE TABLE tokens (
  id               TEXT PRIMARY KEY,
  label            TEXT NOT NULL,
  access_client_id TEXT NOT NULL UNIQUE,
  kind             TEXT NOT NULL CHECK (kind IN ('extension', 'ai')),
  mode             TEXT NOT NULL DEFAULT 'propose' CHECK (mode IN ('read', 'propose', 'write')),
  show_dates       INTEGER NOT NULL DEFAULT 0,
  max_batch        INTEGER NOT NULL DEFAULT 200,
  created_at       TEXT NOT NULL,
  last_used_at     TEXT,
  revoked_at       TEXT
);

CREATE TABLE token_scopes (
  token_id  TEXT NOT NULL REFERENCES tokens(id) ON DELETE CASCADE,
  folder_id TEXT NOT NULL REFERENCES folders(id) ON DELETE CASCADE,
  PRIMARY KEY (token_id, folder_id)
);

CREATE TABLE stash_batches (
  batch_id   TEXT PRIMARY KEY,
  token_id   TEXT REFERENCES tokens(id),
  created_at TEXT NOT NULL
);

CREATE TABLE batches (
  id         TEXT PRIMARY KEY,
  actor      TEXT NOT NULL,
  summary    TEXT,
  status     TEXT NOT NULL CHECK (status IN ('proposed', 'applied', 'rejected', 'conflict', 'undone')),
  undoes     TEXT REFERENCES batches(id),
  created_at TEXT NOT NULL,
  decided_at TEXT
);

CREATE TABLE changes (
  id           INTEGER PRIMARY KEY,
  batch_id     TEXT NOT NULL REFERENCES batches(id) ON DELETE CASCADE,
  entity       TEXT NOT NULL CHECK (entity IN ('link', 'folder')),
  entity_id    TEXT NOT NULL,
  op           TEXT NOT NULL,
  base_version INTEGER,
  before_json  TEXT,
  after_json   TEXT NOT NULL
);

-- Always empty outside a batch. Each change in an edit batch first inserts `version = base_version`
-- here; a stale or missing row inserts 0, the CHECK fails, and D1 rolls back the whole batch.
CREATE TABLE version_guard (
  ok INTEGER NOT NULL CHECK (ok = 1)
);

CREATE TABLE access_log (
  id       INTEGER PRIMARY KEY,
  token_id TEXT NOT NULL REFERENCES tokens(id),
  at       TEXT NOT NULL,
  endpoint TEXT NOT NULL,
  folders  TEXT,
  items    INTEGER NOT NULL
);
