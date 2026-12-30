//! État partagé de l'application (thread de l'interface uniquement).

use std::cell::{RefCell, RefMut};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::ComponentHandle;
use taskflow_core::{Paths, Store};

use crate::platform::hotkeys::Hotkeys;
use crate::{Api, FloatWindow, MainWindow};

#[derive(Default)]
pub struct UiState {
    pub view: i32,
    pub mode: i32,
    pub search: String,
    pub sort: i32,
    pub show_done: bool,
    pub project_filter: Option<i64>,
    pub client_filter: Option<i64>,
    pub selected: Option<i64>,
    pub status_ids: Vec<i64>,
    pub project_ids: Vec<i64>,
    pub client_ids: Vec<i64>,
    pub client_page_ids: Vec<i64>,
    pub client_search: String,
    pub client_selected: Option<i64>,
    pub project_page_ids: Vec<i64>,
    pub project_selected: Option<i64>,
    pub board_id: i64,
    pub backups: Vec<PathBuf>,
    pub focus: Option<i64>,
    pub data_version: i64,
    pub confirm: Option<(String, Instant)>,
    pub toast_at: Option<Instant>,
    pub expanded: std::collections::HashSet<i64>,
    pub link_start: Option<i64>,
    pub float_view: i32,
}

pub struct App {
    store: RefCell<Store>,
    pub paths: Paths,
    pub ui: slint::Weak<MainWindow>,
    pub float: slint::Weak<FloatWindow>,
    pub st: RefCell<UiState>,
    pub hotkeys: RefCell<Option<Hotkeys>>,
    pub update: RefCell<Option<crate::updater::Release>>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

pub fn install(app: Rc<App>) {
    APP.with(|a| *a.borrow_mut() = Some(app));
}

/// Exécute `f` avec l'application, si elle est prête (thread de l'interface).
pub fn with_app(f: impl FnOnce(&Rc<App>)) {
    let app = APP.with(|a| a.borrow().clone());
    if let Some(app) = app {
        f(&app);
    }
}

impl App {
    pub fn new(store: Store, ui: &MainWindow, float: &FloatWindow) -> Rc<App> {
        let paths = store.paths().clone();
        let mut st = UiState { view: 2, ..Default::default() };
        st.data_version = store.data_version();
        Rc::new(App {
            store: RefCell::new(store),
            paths,
            ui: ui.as_weak(),
            float: float.as_weak(),
            st: RefCell::new(st),
            hotkeys: RefCell::new(None),
            update: RefCell::new(None),
        })
    }

    pub fn store(&self) -> RefMut<'_, Store> {
        self.store.borrow_mut()
    }

    pub fn ui(&self) -> MainWindow {
        self.ui.upgrade().expect("fenêtre principale")
    }

    pub fn toast(&self, msg: impl Into<String>) {
        let ui = self.ui();
        ui.global::<Api>().set_toast(crate::i18n::tr(&msg.into()).into());
        self.st.borrow_mut().toast_at = Some(Instant::now());
    }

    pub fn error(&self, e: impl std::fmt::Display) {
        self.toast(format!("⚠ {}", crate::i18n::tr(&e.to_string())));
    }

    /// Exige un second clic dans les 5 secondes pour les actions irréversibles.
    pub fn confirm(&self, key: &str, message: &str) -> bool {
        let mut st = self.st.borrow_mut();
        if let Some((k, at)) = &st.confirm {
            if k == key && at.elapsed() < Duration::from_secs(5) {
                st.confirm = None;
                return true;
            }
        }
        st.confirm = Some((key.to_string(), Instant::now()));
        drop(st);
        self.toast(message);
        false
    }

    pub fn selected(&self) -> Option<i64> {
        self.st.borrow().selected
    }

    /// Projet donné aux tâches créées sans filtre de projet ; aucun s'il a été supprimé ou archivé.
    pub fn default_project(&self) -> Option<i64> {
        let id = self.store().setting_or(DEFAULT_PROJECT_KEY, "").trim().parse::<i64>().ok()?;
        self.st.borrow().project_ids.contains(&id).then_some(id)
    }
}

pub const DEFAULT_PROJECT_KEY: &str = "tasks.default_project";

/// Rend un résultat : en cas d'erreur, l'affiche dans le bandeau.
pub trait Report<T> {
    fn report(self, app: &App) -> Option<T>;
}

impl<T, E: std::fmt::Display> Report<T> for Result<T, E> {
    fn report(self, app: &App) -> Option<T> {
        match self {
            Ok(v) => Some(v),
            Err(e) => {
                app.error(e);
                None
            }
        }
    }
}
