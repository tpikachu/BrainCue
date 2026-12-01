-- BrainCue 3, schema 2 (M2): first run, Home, the setup sheet and Settings.

-- The résumé a profile was set up with (first run), shown as "Default résumé".
ALTER TABLE profiles ADD COLUMN resume_doc_id INTEGER REFERENCES documents(id) ON DELETE SET NULL;

-- What parsing produced: original size, text length, and whether the text was
-- cut at the stored-text limit.
ALTER TABLE documents ADD COLUMN bytes INTEGER NOT NULL DEFAULT 0;
ALTER TABLE documents ADD COLUMN chars INTEGER NOT NULL DEFAULT 0;
ALTER TABLE documents ADD COLUMN truncated INTEGER NOT NULL DEFAULT 0;

-- A one-line name for the recent list ("Acme · Backend Engineer").
ALTER TABLE sessions ADD COLUMN title TEXT NOT NULL DEFAULT '';

CREATE INDEX documents_by_profile ON documents(profile_id);
CREATE INDEX sessions_by_profile_kind ON sessions(profile_id, kind, started_at);
