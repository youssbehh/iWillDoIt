-- Dessins du tableau blanc : traits libres, formes, flèches, textes et liens entre tâches.
CREATE TABLE board_items (
    id         INTEGER PRIMARY KEY,
    board_id   INTEGER NOT NULL REFERENCES boards (id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK (kind IN ('stroke', 'rect', 'ellipse', 'line', 'arrow', 'text', 'link')),
    points     TEXT NOT NULL DEFAULT '',
    x1         REAL NOT NULL DEFAULT 0,
    y1         REAL NOT NULL DEFAULT 0,
    x2         REAL NOT NULL DEFAULT 0,
    y2         REAL NOT NULL DEFAULT 0,
    color      TEXT NOT NULL DEFAULT '#1f2937',
    width      REAL NOT NULL DEFAULT 3,
    text       TEXT NOT NULL DEFAULT '',
    from_task  INTEGER REFERENCES tasks (id) ON DELETE CASCADE,
    to_task    INTEGER REFERENCES tasks (id) ON DELETE CASCADE,
    created_at TEXT NOT NULL
);
CREATE INDEX idx_board_items_board ON board_items (board_id, id);
