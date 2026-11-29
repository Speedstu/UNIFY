#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct SyncConfig {
    folder: String,
    base: String,
    status: String,
}
fn snapshot(l: &Library) -> Library {
    let mut x = l.clone();
    x.current = None;
    x.radio_seed=None;
    x.context.clear();
    x.played.clear();
    x.nav.clear();x.nav_index=0;x.plan.clear();x.plan_for.clear();x.smart_session=false;
    x.tracks.retain(|_, t| t.source != "local");
    let has = |id: &String| x.tracks.contains_key(id);
    x.liked.retain(has);
    x.history.retain(has);
    x.queue.retain(has);
    for p in x.playlists.values_mut() {
        p.ids.retain(has)
    }
    x.stats.retain(|id, _| x.tracks.contains_key(id));
    x
}
fn fp(l: &Library) -> String {
    hash(&serde_json::to_vec(l).unwrap_or_default())
}
fn apply_snapshot(local: &Library, mut remote: Library) -> Library {
    let is_local = |id: &String| local.tracks.get(id).is_some_and(|t| t.source == "local");
    for (id, t) in &local.tracks {
        if t.source == "local" {
            remote.tracks.insert(id.clone(), t.clone());
        }
    }
    for (a, b) in [
        (&mut remote.liked, &local.liked),
        (&mut remote.history, &local.history),
        (&mut remote.queue, &local.queue),
    ] {
        for id in b.iter().filter(|x| is_local(x)) {
            if !a.contains(id) {
                a.push(id.clone())
            }
        }
    }
    for (id, p) in &local.playlists {
        let ids = p
            .ids
            .iter()
            .filter(|id| is_local(id))
            .cloned()
            .collect::<Vec<_>>();
        if !ids.is_empty() {
            let entry = remote
                .playlists
                .entry(id.clone())
                .or_insert_with(|| Playlist {
                    name: p.name.clone(),
                    ids: vec![],
                });
            for id in ids {
                if !entry.ids.contains(&id) {
                    entry.ids.push(id)
                }
            }
        }
    }
    for (id, n) in &local.stats {
        if is_local(id) {
            remote.stats.insert(id.clone(), *n);
        }
    }
    remote.nav=local.nav.clone();remote.nav_index=local.nav_index;remote.plan=local.plan.clone();remote.plan_for=local.plan_for.clone();remote.smart_session=local.smart_session;remote.radio_seed=local.radio_seed.clone();
    remote.current = local
        .current
        .clone()
        .filter(|id| remote.tracks.contains_key(id));
    remote
}
fn sync_config(st: &State) -> SyncConfig {
    fs::read(st.root.join("sync.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}
fn sync_run(st: &State, mode: &str) -> R<SyncConfig> {
    let _guard = st.sync.lock().map_err(err)?;
    let mut cfg = sync_config(st);
    if cfg.folder.is_empty() {
        cfg.status = "Désactivée".into();
        return Ok(cfg);
    }
    let result: R<String> = (|| {
        let folder = PathBuf::from(&cfg.folder);
        if !folder.is_dir() {
            return Err("Dossier partagé indisponible".into());
        }
        let remote_path = folder.join("unify-library.json");
        let mut l = st.lib.lock().map_err(err)?;
        let local = snapshot(&l);
        let lh = fp(&local);
        let remote = if remote_path.exists() {
            let bytes = fs::read(&remote_path).map_err(err)?;
            if bytes.len() > 5_000_000 {
                return Err("Bibliothèque distante trop volumineuse".into());
            }
            let r: Library = serde_json::from_slice(&bytes).map_err(err)?;
            if !validate(&r) {
                return Err("Bibliothèque distante invalide".into());
            }
            Some(snapshot(&r))
        } else {
            None
        };
        let rh = remote.as_ref().map(fp).unwrap_or_default();
        let decision = if mode == "push" {
            "push"
        } else if mode == "pull" {
            "pull"
        } else if remote.is_none() {
            if cfg.base.is_empty() {
                "push"
            } else {
                "conflict"
            }
        } else if lh == rh {
            "same"
        } else if cfg.base.is_empty() {
            if local.tracks.is_empty() && local.playlists.is_empty() {
                "pull"
            } else {
                "conflict"
            }
        } else if lh == cfg.base {
            "pull"
        } else if rh == cfg.base {
            "push"
        } else {
            "conflict"
        };
        match decision {
            "same" => {
                cfg.base = lh;
                Ok("À jour".into())
            }
            "push" => {
                let tmp = folder.join(format!(
                    ".unify-{}-{}.tmp",
                    std::process::id(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_nanos()
                ));
                fs::write(&tmp, serde_json::to_vec_pretty(&local).map_err(err)?).map_err(err)?;
                if let Err(e) = fs::rename(&tmp, &remote_path) {
                    let _ = fs::remove_file(tmp);
                    return Err(err(e));
                }
                cfg.base = lh;
                Ok("Bibliothèque envoyée".into())
            }
            "pull" => {
                let r = remote.ok_or("Aucune bibliothèque distante")?;
                let merged = apply_snapshot(&l, r);
                save(&st.root.join("library.json"), &merged)?;
                *l = merged;
                cfg.base = fp(&snapshot(&l));
                Ok("Bibliothèque récupérée".into())
            }
            _ => Err(
                "Conflit : changements sur les deux appareils. Choisis Envoyer ou Récupérer."
                    .into(),
            ),
        }
    })();
    cfg.status = result.unwrap_or_else(|e| e);
    save(&st.root.join("sync.json"), &cfg)?;
    Ok(cfg)
}
fn sync_set(st: &State, folder: &str) -> R<SyncConfig> {
    {
        let _g = st.sync.lock().map_err(err)?;
        let mut cfg = sync_config(st);
        let folder = folder.trim();
        if !folder.is_empty() && !Path::new(folder).is_dir() {
            return Err("Sélectionne un dossier existant".into());
        }
        if cfg.folder != folder {
            cfg.folder = folder.into();
            cfg.base = String::new();
            cfg.status = "Configuration mise à jour".into();
            save(&st.root.join("sync.json"), &cfg)?;
        }
    }
    sync_run(st, "auto")
}
