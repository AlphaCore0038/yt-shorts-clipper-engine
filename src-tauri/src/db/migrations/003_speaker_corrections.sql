-- Explicit speaker identities per project (stable across corrections).
CREATE TABLE IF NOT EXISTS speakers (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    is_superseded INTEGER NOT NULL DEFAULT 0,   -- 1 if merged into another speaker
    merged_into TEXT REFERENCES speakers(id),   -- NULL unless is_superseded=1
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_speakers_project ON speakers(project_id);
CREATE INDEX IF NOT EXISTS idx_speakers_name ON speakers(name);

-- Stable word identities with original diarisation assignments preserved.
CREATE TABLE IF NOT EXISTS word_speaker_assignments (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    job_id TEXT NOT NULL REFERENCES jobs(id) ON DELETE CASCADE,
    segment_index INTEGER NOT NULL,            -- index within transcription result
    word_index INTEGER NOT NULL,               -- index within segment
    original_speaker_id TEXT NOT NULL REFERENCES speakers(id),  -- diarisation model assignment, NEVER overwritten
    corrected_speaker_id TEXT REFERENCES speakers(id),          -- user override, NULL = resolve via original_speaker_id chain
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    version INTEGER NOT NULL DEFAULT 1,
    UNIQUE(job_id, segment_index, word_index)
);

CREATE INDEX IF NOT EXISTS idx_word_speaker_assignments_project ON word_speaker_assignments(project_id);
CREATE INDEX IF NOT EXISTS idx_word_speaker_assignments_job ON word_speaker_assignments(job_id);
CREATE INDEX IF NOT EXISTS idx_word_speaker_assignments_word ON word_speaker_assignments(job_id, segment_index, word_index);

-- Append-only correction history (never updated in place).
CREATE TABLE IF NOT EXISTS speaker_correction_history (
    id TEXT PRIMARY KEY,
    project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
    job_id TEXT REFERENCES jobs(id) ON DELETE CASCADE,        -- NULL for project-level ops (rename, merge)
    segment_index INTEGER,
    word_index INTEGER,
    speaker_id TEXT REFERENCES speakers(id),        -- speaker affected (NULL for project-level ops)
    old_speaker_name TEXT NOT NULL,   -- preserved name before correction
    new_speaker_name TEXT NOT NULL,   -- preserved name after correction
    operation TEXT NOT NULL,          -- "rename", "merge", "word_override"
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_speaker_correction_history_project ON speaker_correction_history(project_id);
CREATE INDEX IF NOT EXISTS idx_speaker_correction_history_job ON speaker_correction_history(job_id);
