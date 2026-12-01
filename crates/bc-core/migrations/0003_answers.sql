-- BrainCue 3, schema 3 (M5): grounding chunks, prepared answer sets, and the
-- link from a session to its prepared set.

-- Each document's text cut into passages when it is added (the local index's
-- unit). Offsets are character positions in documents.text.
CREATE TABLE doc_chunks (
  id          INTEGER PRIMARY KEY,
  document_id INTEGER NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
  ord         INTEGER NOT NULL,
  start_char  INTEGER NOT NULL,
  end_char    INTEGER NOT NULL,
  text        TEXT NOT NULL
);
CREATE INDEX doc_chunks_by_doc ON doc_chunks(document_id, ord);

-- A hash of the document's text: part of a prepared set's key, so an edited
-- document never reuses answers written from the old text.
ALTER TABLE documents ADD COLUMN content_hash TEXT NOT NULL DEFAULT '';

-- A prepared set: ~30 likely questions and their answers, keyed by
-- everything that changes them (profile, scenario, JD, documents, settings,
-- prompt version). An unchanged sheet reuses its set; nothing is paid twice.
CREATE TABLE prepared_sets (
  key                 TEXT PRIMARY KEY,
  profile_id          INTEGER NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  status              TEXT NOT NULL,          -- generating | ready | partial | failed | stopped
  planned             INTEGER NOT NULL,
  input_tokens        INTEGER NOT NULL DEFAULT 0,
  cached_input_tokens INTEGER NOT NULL DEFAULT 0,
  output_tokens       INTEGER NOT NULL DEFAULT 0,
  created_at          INTEGER NOT NULL DEFAULT (unixepoch()),
  updated_at          INTEGER NOT NULL DEFAULT (unixepoch())
);

CREATE TABLE prepared_items (
  id           INTEGER PRIMARY KEY,
  set_key      TEXT NOT NULL REFERENCES prepared_sets(key) ON DELETE CASCADE,
  ord          INTEGER NOT NULL,
  question     TEXT NOT NULL,
  answer       TEXT,                           -- null until generated
  sources_json TEXT NOT NULL DEFAULT '[]',
  UNIQUE (set_key, ord)
);

-- Prepared answers are stored with the session: the set it used.
ALTER TABLE sessions ADD COLUMN prepared_key TEXT;
