//! Mesures de performance du cœur (à lancer en Release) :
//!   cargo run --release -p taskflow-core --example bench -- <dossier> <nombre_de_tâches>
//! Crée une base de démonstration dans <dossier> (jamais dans les données réelles)
//! puis chronomètre ouverture, listes, recherche et fiche complète.

use std::time::Instant;

use taskflow_core::store::LabelKind;
use taskflow_core::*;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let dir = args.get(1).expect("usage : bench <dossier> <n>");
    let n: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1000);
    let paths = Paths::at(dir);
    let mut store = Store::open(paths.clone())?;
    let existing = store.count_tasks(&TaskQuery { include_done: true, include_subtasks: true, ..Default::default() })? as usize;
    if existing < n {
        let t = Instant::now();
        let clients: Vec<i64> = (0..50)
            .map(|i| store.create_client(&ClientInput { name: format!("Client {i}"), company: format!("Société {i}"), ..Default::default() }))
            .collect::<Result<_>>()?;
        let projects: Vec<i64> = (0..20)
            .map(|i| store.create_project(&ProjectInput { name: format!("Projet {i}"), ..Default::default() }))
            .collect::<Result<_>>()?;
        let tags: Vec<i64> = ["support", "facturation", "dev", "réunion", "urgent-client"]
            .iter()
            .map(|t| store.ensure_label(LabelKind::Tag, t))
            .collect::<Result<_>>()?;
        let statuses = store.list_statuses()?;
        let words = ["analyser", "corriger", "facture", "export", "client", "rapport", "réunion", "serveur", "écran", "paiement"];
        for i in existing..n {
            let w = |k: usize| words[(i * 7 + k * 3) % words.len()];
            let id = store.create_task(&NewTask {
                title: format!("{} {} n°{i}", w(0), w(1)),
                description: format!("Description détaillée de la tâche {i} : {} {} {}.", w(2), w(3), w(4)),
                priority: Priority::from_i64((i % 5) as i64),
                status_id: Some(statuses[i % 5].id),
                project_id: Some(projects[i % projects.len()]),
                client_ids: vec![clients[i % clients.len()]],
                tag_ids: vec![tags[i % tags.len()]],
                due_date: Some(format!("2027-{:02}-{:02}", i % 12 + 1, i % 28 + 1)),
                steps: (0..(i % 4)).map(|k| format!("Étape {k}")).collect(),
                ..Default::default()
            })?;
            if i % 10 == 0 {
                for k in 0..2 {
                    store.create_task(&NewTask { title: format!("Sous-tâche {k} de n°{i}"), parent_id: Some(id), ..Default::default() })?;
                }
            }
        }
        println!("création de {} tâches : {:.0} ms", n - existing, ms(t));
    }
    drop(store);

    let t = Instant::now();
    let store = Store::open(paths)?;
    println!("ouverture de la base : {:.2} ms", ms(t));

    let t = Instant::now();
    let all = store.list_tasks(&TaskQuery { include_done: true, ..Default::default() })?;
    println!("liste complète ({} tâches) : {:.2} ms", all.len(), ms(t));

    let t = Instant::now();
    let page = store.list_tasks(&TaskQuery { limit: Some(100), ..Default::default() })?;
    println!("première page (100) : {:.2} ms", ms(t));
    assert!(!page.is_empty());

    for q in ["facture", "client 1", "écran paie", "zzz"] {
        let t = Instant::now();
        let r = store.list_tasks(&TaskQuery { search: Some(q.into()), include_done: true, limit: Some(200), ..Default::default() })?;
        println!("recherche « {q} » ({} résultats) : {:.2} ms", r.len(), ms(t));
    }

    let t = Instant::now();
    let urgent = store.list_tasks(&TaskQuery { view: View::Urgent, ..Default::default() })?;
    println!("vue Urgentes ({}) : {:.2} ms", urgent.len(), ms(t));

    let t = Instant::now();
    let kanban = store.list_tasks(&TaskQuery { sort: Sort::Kanban, include_done: true, ..Default::default() })?;
    println!("Kanban ({}) : {:.2} ms", kanban.len(), ms(t));

    let t = Instant::now();
    let d = store.task_detail(all[all.len() / 2].id)?;
    println!("fiche complète (« {} ») : {:.2} ms", d.task.title, ms(t));

    let t = Instant::now();
    store.dashboard()?;
    println!("tableau de bord : {:.2} ms", ms(t));

    let size = std::fs::metadata(store.paths().db())?.len();
    println!("taille de la base : {:.1} Mo", size as f64 / 1_048_576.0);
    Ok(())
}
