use serde::{Deserialize, Serialize};

use crate::error::{invalid, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    #[default]
    Normal,
    High,
    Urgent,
    Critical,
}

impl Priority {
    pub const ALL: [Priority; 5] =
        [Priority::Low, Priority::Normal, Priority::High, Priority::Urgent, Priority::Critical];

    pub fn as_i64(self) -> i64 {
        self as i64
    }
    pub fn from_i64(v: i64) -> Priority {
        match v {
            i64::MIN..=0 => Priority::Low,
            1 => Priority::Normal,
            2 => Priority::High,
            3 => Priority::Urgent,
            _ => Priority::Critical,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Priority::Low => "low",
            Priority::Normal => "normal",
            Priority::High => "high",
            Priority::Urgent => "urgent",
            Priority::Critical => "critical",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Priority::Low => "Basse",
            Priority::Normal => "Normale",
            Priority::High => "Haute",
            Priority::Urgent => "Urgente",
            Priority::Critical => "Critique",
        }
    }
    pub fn parse(s: &str) -> Result<Priority> {
        let p = match s.trim().to_lowercase().as_str() {
            "low" | "basse" | "0" => Priority::Low,
            "normal" | "normale" | "1" => Priority::Normal,
            "high" | "haute" | "2" => Priority::High,
            "urgent" | "urgente" | "3" => Priority::Urgent,
            "critical" | "critique" | "4" => Priority::Critical,
            other => return Err(invalid(format!("priorité inconnue : {other}"))),
        };
        Ok(p)
    }
    pub fn is_urgent(self) -> bool {
        self >= Priority::Urgent
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    User,
    Claude,
    System,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::User => "user",
            Origin::Claude => "claude",
            Origin::System => "system",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Status {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub position: i64,
    pub is_done: bool,
    pub is_archived: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Label {
    pub id: i64,
    pub name: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Project {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub color: String,
    pub status: String,
    pub created_at: String,
    pub updated_at: String,
    pub task_count: i64,
    pub open_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Client {
    pub id: i64,
    pub name: String,
    pub company: String,
    pub email: String,
    pub phone: String,
    pub description: String,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
    pub task_count: i64,
    pub open_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ClientInput {
    pub name: String,
    pub company: String,
    pub email: String,
    pub phone: String,
    pub description: String,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectInput {
    pub name: String,
    pub description: String,
    pub color: String,
    pub status: String,
}

/// Ligne compacte utilisée par les listes, le Kanban, les post-it et MCP.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TaskSummary {
    pub id: i64,
    pub uid: String,
    pub parent_id: Option<i64>,
    pub title: String,
    pub priority: Priority,
    pub status_id: i64,
    pub status: String,
    pub status_color: String,
    pub is_done: bool,
    pub due_date: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub project_id: Option<i64>,
    pub project: Option<String>,
    pub project_color: Option<String>,
    pub clients: Vec<String>,
    pub tags: Vec<String>,
    pub steps_done: i64,
    pub steps_total: i64,
    pub attachment_count: i64,
    pub kanban_pos: f64,
    pub overdue: bool,
    pub timer_running: bool,
    pub time_spent_secs: i64,
    pub created_at: String,
    pub updated_at: String,
    pub deleted_at: Option<String>,
    pub subtasks_done: i64,
    pub subtasks_total: i64,
}

impl TaskSummary {
    pub fn progress_percent(&self) -> i64 {
        if self.steps_total == 0 {
            0
        } else {
            self.steps_done * 100 / self.steps_total
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Task {
    pub id: i64,
    pub uid: String,
    pub parent_id: Option<i64>,
    pub title: String,
    pub description: String,
    pub notes: String,
    pub priority: Priority,
    pub status: Option<Status>,
    pub category: Option<Label>,
    pub project_id: Option<i64>,
    pub project: Option<String>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub time_spent_secs: i64,
    pub timer_started_at: Option<String>,
    pub is_mine: bool,
    pub tags: Vec<Label>,
    pub clients: Vec<Label>,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
    pub deleted_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TaskDetail {
    pub task: Task,
    pub steps: Vec<Step>,
    pub notes: Vec<Note>,
    pub attachments: Vec<Attachment>,
    pub subtasks: Vec<TaskSummary>,
    pub reminders: Vec<Reminder>,
    pub steps_done: i64,
    pub steps_total: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Step {
    pub id: i64,
    pub task_id: i64,
    pub title: String,
    pub description: String,
    pub done: bool,
    pub due_date: Option<String>,
    pub position: i64,
    pub created_at: String,
    pub updated_at: String,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Note {
    pub id: i64,
    pub task_id: i64,
    pub kind: String,
    pub content: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Attachment {
    pub id: i64,
    pub uid: String,
    pub task_id: i64,
    pub note_id: Option<i64>,
    pub file_name: String,
    pub stored_name: String,
    pub mime: String,
    pub size: i64,
    pub sha256: String,
    pub is_image: bool,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HistoryEntry {
    pub id: i64,
    pub task_id: Option<i64>,
    pub task_title: Option<String>,
    pub at: String,
    pub action: String,
    pub field: Option<String>,
    pub old_value: Option<String>,
    pub new_value: Option<String>,
    pub origin: String,
    pub tool: Option<String>,
    pub result: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReminderKind {
    At,
    BeforeDue,
    OnDue,
    Overdue,
}

impl ReminderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ReminderKind::At => "at",
            ReminderKind::BeforeDue => "before_due",
            ReminderKind::OnDue => "on_due",
            ReminderKind::Overdue => "overdue",
        }
    }
    pub fn parse(s: &str) -> Result<Self> {
        Ok(match s {
            "at" => ReminderKind::At,
            "before_due" => ReminderKind::BeforeDue,
            "on_due" => ReminderKind::OnDue,
            "overdue" => ReminderKind::Overdue,
            o => return Err(invalid(format!("type de rappel inconnu : {o}"))),
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reminder {
    pub id: i64,
    pub task_id: i64,
    pub kind: ReminderKind,
    pub remind_at: Option<String>,
    pub offset_minutes: i64,
    pub fired_at: Option<String>,
}

/// Rappel arrivé à échéance, prêt à être notifié.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DueReminder {
    pub reminder_id: i64,
    pub task_id: i64,
    pub title: String,
    pub kind: ReminderKind,
    pub due_date: Option<String>,
    pub priority: Priority,
}

/// Brouillon de tâche : création rapide, création complète, modèles et import.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct NewTask {
    pub title: String,
    pub description: String,
    pub notes: String,
    pub priority: Priority,
    pub status_id: Option<i64>,
    pub category_id: Option<i64>,
    pub project_id: Option<i64>,
    pub parent_id: Option<i64>,
    pub start_date: Option<String>,
    pub due_date: Option<String>,
    pub start_time: Option<String>,
    pub end_time: Option<String>,
    pub tag_ids: Vec<i64>,
    pub client_ids: Vec<i64>,
    pub steps: Vec<String>,
    pub is_mine: Option<bool>,
}

/// Modification partielle d'une tâche. `Some(None)` efface un champ facultatif.
#[derive(Debug, Clone, Default)]
pub struct TaskPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub notes: Option<String>,
    pub priority: Option<Priority>,
    pub status_id: Option<i64>,
    pub category_id: Option<Option<i64>>,
    pub project_id: Option<Option<i64>>,
    pub parent_id: Option<Option<i64>>,
    pub start_date: Option<Option<String>>,
    pub due_date: Option<Option<String>>,
    pub start_time: Option<Option<String>>,
    pub end_time: Option<Option<String>>,
    pub is_mine: Option<bool>,
    pub tag_ids: Option<Vec<i64>>,
    pub client_ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum View {
    Today,
    Upcoming,
    #[default]
    All,
    Urgent,
    Mine,
    Archived,
    Trash,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    #[default]
    Smart,
    Created,
    Due,
    Priority,
    Status,
    Updated,
    Title,
    Kanban,
}

#[derive(Debug, Clone, Default)]
pub struct TaskQuery {
    pub view: View,
    pub search: Option<String>,
    pub project_id: Option<i64>,
    pub client_id: Option<i64>,
    pub status_id: Option<i64>,
    pub category_id: Option<i64>,
    pub tag_ids: Vec<i64>,
    pub min_priority: Option<Priority>,
    pub include_done: bool,
    pub include_subtasks: bool,
    pub overdue_only: bool,
    pub sort: Sort,
    pub descending: bool,
    pub limit: Option<i64>,
    pub offset: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Template {
    pub id: i64,
    pub name: String,
    pub payload: NewTask,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Board {
    pub id: i64,
    pub name: String,
    pub pan_x: f64,
    pub pan_y: f64,
    pub zoom: f64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardCard {
    pub board_id: i64,
    pub task_id: i64,
    pub title: String,
    pub priority: Priority,
    pub status: String,
    pub is_done: bool,
    pub steps_done: i64,
    pub steps_total: i64,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub color: String,
    pub z: i64,
    pub due_date: Option<String>,
    pub attachment_count: i64,
    pub subtasks_done: i64,
    pub subtasks_total: i64,
    pub tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoardGroup {
    pub id: i64,
    pub board_id: i64,
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Dashboard {
    pub open_tasks: i64,
    pub in_progress: i64,
    pub due_today: i64,
    pub overdue: i64,
    pub urgent: i64,
    pub done_last_7_days: i64,
    pub clients: i64,
    pub projects: i64,
    pub by_status: Vec<(String, i64)>,
    pub top_urgent: Vec<TaskSummary>,
    pub due_soon: Vec<TaskSummary>,
}

/// Élément dessiné sur un tableau blanc. `points` : suite « x,y » séparée par des espaces
/// (trait libre) ; `x1,y1,x2,y2` : boîte ou extrémités (formes, flèches, texte).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct BoardItem {
    pub id: i64,
    pub board_id: i64,
    pub kind: String,
    pub points: String,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    pub color: String,
    pub width: f64,
    pub text: String,
    pub from_task: Option<i64>,
    pub to_task: Option<i64>,
}
