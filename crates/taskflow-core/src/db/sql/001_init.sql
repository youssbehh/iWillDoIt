CREATE TABLE statuses (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE,
    color       TEXT NOT NULL DEFAULT '#8a8f98',
    position    INTEGER NOT NULL DEFAULT 0,
    is_done     INTEGER NOT NULL DEFAULT 0 CHECK (is_done IN (0, 1)),
    is_archived INTEGER NOT NULL DEFAULT 0 CHECK (is_archived IN (0, 1))
);

INSERT INTO statuses (name, color, position, is_done, is_archived) VALUES
    ('À faire',    '#8a8f98', 0, 0, 0),
    ('En cours',   '#3b82f6', 1, 0, 0),
    ('En attente', '#f59e0b', 2, 0, 0),
    ('Bloqué',     '#ef4444', 3, 0, 0),
    ('Terminé',    '#22c55e', 4, 1, 0),
    ('Archivé',    '#64748b', 5, 1, 1);

CREATE TABLE categories (
    id    INTEGER PRIMARY KEY,
    name  TEXT NOT NULL UNIQUE,
    color TEXT NOT NULL DEFAULT '#6366f1'
);

CREATE TABLE tags (
    id    INTEGER PRIMARY KEY,
    name  TEXT NOT NULL UNIQUE COLLATE NOCASE,
    color TEXT NOT NULL DEFAULT '#0ea5e9'
);

CREATE TABLE projects (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    color       TEXT NOT NULL DEFAULT '#6366f1',
    status      TEXT NOT NULL DEFAULT 'active' CHECK (status IN ('active', 'paused', 'done', 'archived')),
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE clients (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL,
    company     TEXT NOT NULL DEFAULT '',
    email       TEXT NOT NULL DEFAULT '',
    phone       TEXT NOT NULL DEFAULT '',
    description TEXT NOT NULL DEFAULT '',
    notes       TEXT NOT NULL DEFAULT '',
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);
CREATE INDEX idx_clients_name ON clients (name COLLATE NOCASE);

CREATE TABLE tasks (
    id              INTEGER PRIMARY KEY,
    uid             TEXT NOT NULL UNIQUE,
    parent_id       INTEGER REFERENCES tasks (id) ON DELETE CASCADE,
    title           TEXT NOT NULL CHECK (length(title) > 0),
    description     TEXT NOT NULL DEFAULT '',
    notes           TEXT NOT NULL DEFAULT '',
    priority        INTEGER NOT NULL DEFAULT 1 CHECK (priority BETWEEN 0 AND 4),
    status_id       INTEGER NOT NULL REFERENCES statuses (id),
    category_id     INTEGER REFERENCES categories (id) ON DELETE SET NULL,
    project_id      INTEGER REFERENCES projects (id) ON DELETE SET NULL,
    start_date      TEXT,
    due_date        TEXT,
    start_time      TEXT,
    end_time        TEXT,
    time_spent_secs INTEGER NOT NULL DEFAULT 0,
    timer_started_at TEXT,
    kanban_pos      REAL NOT NULL DEFAULT 0,
    is_mine         INTEGER NOT NULL DEFAULT 1 CHECK (is_mine IN (0, 1)),
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    completed_at    TEXT,
    deleted_at      TEXT
);
CREATE INDEX idx_tasks_status ON tasks (status_id, kanban_pos) WHERE deleted_at IS NULL;
CREATE INDEX idx_tasks_due ON tasks (due_date) WHERE deleted_at IS NULL;
CREATE INDEX idx_tasks_project ON tasks (project_id) WHERE deleted_at IS NULL;
CREATE INDEX idx_tasks_parent ON tasks (parent_id);
CREATE INDEX idx_tasks_priority ON tasks (priority) WHERE deleted_at IS NULL;
CREATE INDEX idx_tasks_deleted ON tasks (deleted_at);

CREATE TABLE task_tags (
    task_id INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    tag_id  INTEGER NOT NULL REFERENCES tags (id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, tag_id)
) WITHOUT ROWID;
CREATE INDEX idx_task_tags_tag ON task_tags (tag_id);

CREATE TABLE task_clients (
    task_id   INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    client_id INTEGER NOT NULL REFERENCES clients (id) ON DELETE CASCADE,
    PRIMARY KEY (task_id, client_id)
) WITHOUT ROWID;
CREATE INDEX idx_task_clients_client ON task_clients (client_id);

CREATE TABLE notes (
    id         INTEGER PRIMARY KEY,
    task_id    INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    kind       TEXT NOT NULL DEFAULT 'note' CHECK (kind IN ('note', 'comment')),
    content    TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE INDEX idx_notes_task ON notes (task_id, created_at);

CREATE TABLE steps (
    id           INTEGER PRIMARY KEY,
    task_id      INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    title        TEXT NOT NULL CHECK (length(title) > 0),
    description  TEXT NOT NULL DEFAULT '',
    done         INTEGER NOT NULL DEFAULT 0 CHECK (done IN (0, 1)),
    due_date     TEXT,
    position     INTEGER NOT NULL DEFAULT 0,
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    completed_at TEXT
);
CREATE INDEX idx_steps_task ON steps (task_id, position);

CREATE TABLE attachments (
    id          INTEGER PRIMARY KEY,
    uid         TEXT NOT NULL UNIQUE,
    task_id     INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    note_id     INTEGER REFERENCES notes (id) ON DELETE SET NULL,
    file_name   TEXT NOT NULL,
    stored_name TEXT NOT NULL UNIQUE,
    mime        TEXT NOT NULL,
    size        INTEGER NOT NULL,
    sha256      TEXT NOT NULL,
    is_image    INTEGER NOT NULL DEFAULT 0,
    width       INTEGER,
    height      INTEGER,
    created_at  TEXT NOT NULL
);
CREATE INDEX idx_attachments_task ON attachments (task_id);

CREATE TABLE history (
    id        INTEGER PRIMARY KEY,
    task_id   INTEGER REFERENCES tasks (id) ON DELETE CASCADE,
    at        TEXT NOT NULL,
    action    TEXT NOT NULL,
    field     TEXT,
    old_value TEXT,
    new_value TEXT,
    origin    TEXT NOT NULL DEFAULT 'user' CHECK (origin IN ('user', 'claude', 'system')),
    tool      TEXT,
    result    TEXT
);
CREATE INDEX idx_history_task ON history (task_id, at);
CREATE INDEX idx_history_origin ON history (origin, at);

CREATE TABLE reminders (
    id             INTEGER PRIMARY KEY,
    task_id        INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    kind           TEXT NOT NULL CHECK (kind IN ('at', 'before_due', 'on_due', 'overdue')),
    remind_at      TEXT,
    offset_minutes INTEGER NOT NULL DEFAULT 0,
    fired_at       TEXT,
    created_at     TEXT NOT NULL
);
CREATE INDEX idx_reminders_pending ON reminders (fired_at, remind_at);

CREATE TABLE time_entries (
    id         INTEGER PRIMARY KEY,
    task_id    INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    started_at TEXT NOT NULL,
    ended_at   TEXT NOT NULL,
    seconds    INTEGER NOT NULL
);
CREATE INDEX idx_time_entries_task ON time_entries (task_id);

CREATE TABLE templates (
    id         INTEGER PRIMARY KEY,
    name       TEXT NOT NULL UNIQUE,
    payload    TEXT NOT NULL,
    created_at TEXT NOT NULL
);

CREATE TABLE boards (
    id         INTEGER PRIMARY KEY,
    name       TEXT NOT NULL,
    pan_x      REAL NOT NULL DEFAULT 0,
    pan_y      REAL NOT NULL DEFAULT 0,
    zoom       REAL NOT NULL DEFAULT 1,
    created_at TEXT NOT NULL
);

CREATE TABLE board_cards (
    board_id INTEGER NOT NULL REFERENCES boards (id) ON DELETE CASCADE,
    task_id  INTEGER NOT NULL REFERENCES tasks (id) ON DELETE CASCADE,
    x        REAL NOT NULL DEFAULT 0,
    y        REAL NOT NULL DEFAULT 0,
    w        REAL NOT NULL DEFAULT 200,
    h        REAL NOT NULL DEFAULT 140,
    color    TEXT NOT NULL DEFAULT '#fde68a',
    z        INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (board_id, task_id)
) WITHOUT ROWID;

CREATE TABLE board_groups (
    id       INTEGER PRIMARY KEY,
    board_id INTEGER NOT NULL REFERENCES boards (id) ON DELETE CASCADE,
    name     TEXT NOT NULL,
    x        REAL NOT NULL DEFAULT 0,
    y        REAL NOT NULL DEFAULT 0,
    w        REAL NOT NULL DEFAULT 480,
    h        REAL NOT NULL DEFAULT 320,
    color    TEXT NOT NULL DEFAULT '#e2e8f0'
);

CREATE TABLE settings (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
) WITHOUT ROWID;

CREATE VIRTUAL TABLE search_index USING fts5 (
    body,
    content = '',
    contentless_delete = 1,
    tokenize = 'unicode61 remove_diacritics 2'
);
