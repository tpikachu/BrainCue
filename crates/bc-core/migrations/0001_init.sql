-- BrainCue 3, schema 1 (M1): every table PLAN §5 names. Columns that later
-- milestones need arrive in later migrations; nothing here is final copy.

CREATE TABLE profiles (
  id          INTEGER PRIMARY KEY,
  name        TEXT NOT NULL,
  created_at  INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE documents (
  id          INTEGER PRIMARY KEY,
  profile_id  INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  name        TEXT NOT NULL,
  kind        TEXT NOT NULL,             -- pdf | docx | txt
  text        TEXT NOT NULL DEFAULT '',
  created_at  INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE sessions (
  id          INTEGER PRIMARY KEY,
  profile_id  INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  kind        TEXT NOT NULL,             -- interview | coding | meeting | assessment | mock
  scenario    TEXT,
  setup_json  TEXT NOT NULL DEFAULT '{}',
  started_at  INTEGER NOT NULL DEFAULT (unixepoch()),
  ended_at    INTEGER
);

CREATE TABLE turns (
  id          INTEGER PRIMARY KEY,
  session_id  INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  speaker     TEXT NOT NULL,             -- them | me
  text        TEXT NOT NULL,
  started_ms  INTEGER,
  ended_ms    INTEGER
);

CREATE TABLE answers (
  id          INTEGER PRIMARY KEY,
  session_id  INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  turn_id     INTEGER REFERENCES turns(id) ON DELETE SET NULL,
  question    TEXT NOT NULL,
  answer      TEXT NOT NULL,
  path        TEXT NOT NULL,             -- prepared | speculative | fresh
  created_at  INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE prepared_answers (
  id          INTEGER PRIMARY KEY,
  session_id  INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
  question    TEXT NOT NULL,
  answer      TEXT NOT NULL,
  created_at  INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE settings (
  key         TEXT PRIMARY KEY,
  value       TEXT NOT NULL
);

-- Secrets are stored ENCRYPTED (DPAPI, current-user scope); never plaintext.
CREATE TABLE secrets (
  name        TEXT PRIMARY KEY,
  ciphertext  BLOB NOT NULL,
  updated_at  INTEGER NOT NULL
);

-- Per-question timing records (as 2.x metrics/latency.ts), WITHOUT text.
CREATE TABLE latency (
  id          INTEGER PRIMARY KEY,
  session_id  INTEGER REFERENCES sessions(id) ON DELETE CASCADE,
  path        TEXT NOT NULL,
  question_end_ms INTEGER,
  first_sentence_ms INTEGER,
  detail_json TEXT NOT NULL DEFAULT '{}',
  created_at  INTEGER NOT NULL DEFAULT (unixepoch())
);
