fn cached_track(st: &State, id: &str) -> Option<Track> {
    st.cache
        .lock()
        .ok()?
        .values()
        .flat_map(|(_, a)| a.iter())
        .find(|t| t.id == id)
        .cloned()
}
fn ensure(st: &State, l: &mut Library, id: &str) -> bool {
    if let Some(t)=l.tracks.get(id) {
        return supported(t);
    }
    if let Some(t) = cached_track(st, id).filter(supported) {
        remember(l, t);
    }
    l.tracks.contains_key(id)
}
fn played(l: &mut Library, id: String) {
    l.current = Some(id.clone());
    l.history.retain(|x| x != &id);
    l.history.insert(0, id.clone());
    l.history.truncate(500);
    *l.stats.entry(id.clone()).or_default() += 1;
    if !l.played.contains(&id) {
        l.played.push(id);
    }
}
fn next_pick(st: &State, l: &Library, cmd: &str) -> Option<(String, Option<usize>, bool)> {
    let current = l.current.as_deref();
    if matches!(cmd, "ended" | "transition") && l.repeat == 2 {
        return current.map(|x| (x.to_string(), None, false));
    }
    if cmd == "prev" {
        return l
            .history
            .iter()
            .find(|x| Some(x.as_str()) != current)
            .cloned()
            .map(|x| (x, None, false));
    }
    if let Some((i, id)) = l
        .queue
        .iter()
        .enumerate()
        .find(|(_, id)| l.tracks.contains_key(*id))
    {
        return Some((id.clone(), Some(i), false));
    }
    let mut ids = l
        .context
        .iter()
        .filter(|id| l.tracks.contains_key(*id) || cached_track(st, id).is_some())
        .cloned()
        .collect::<Vec<_>>();
    // Never use unrelated library tracks as an implicit fallback.
    let mut seen = HashSet::new();
    ids.retain(|x| seen.insert(x.clone()));
    if ids.is_empty() {
        return None;
    }
    if l.shuffle {
        let mut options = ids
            .iter()
            .filter(|id| Some(id.as_str()) != current && !l.played.contains(*id))
            .cloned()
            .collect::<Vec<_>>();
        let mut reset = false;
        if options.is_empty() && (l.repeat == 1 || l.autoplay) {
            options = ids
                .iter()
                .filter(|id| Some(id.as_str()) != current)
                .cloned()
                .collect();
            reset = true;
        }
        if options.is_empty() {
            return None;
        }
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .subsec_nanos() as usize;
        return Some((options[n % options.len()].clone(), None, reset));
    }
    let i = current.and_then(|id| ids.iter().position(|x| x == id)).or_else(||l.nav.iter().take(l.nav_index+1).rev().find_map(|id|ids.iter().position(|x|x==id)));
    if let Some(i) = i {
        if i + 1 < ids.len() {
            return Some((ids[i + 1].clone(), None, false));
        }
    } else {
        return Some((ids[0].clone(), None, false));
    }
    if l.repeat == 1 {
        return Some((ids[0].clone(), None, true));
    }
    None
}
fn action(st: &State, v: Value) -> R<Value> {
    let cmd = s(&v["action"]);
    let id = s(&v["id"]).to_owned();
    let _gate=st.nav_gate.lock().map_err(err)?;
    if matches!(cmd,"play"|"like"|"queue"|"playlist-add")&&archived_id(&id){return Err("Source retirée de cette édition Android.".into())}
    let prepare={let l=st.lib.lock().map_err(err)?;should_prepare(&l,cmd)};
    if prepare{prep_plan(st,true)?;}
    let mut l = st.lib.lock().map_err(err)?;clean_session(&mut l);
    if matches!(cmd,"play"|"like"|"queue"|"playlist-add"){if let Some(t)=l.plan.iter().find(|t|t.id==id).cloned(){remember(&mut l,t);}}
    if matches!(cmd, "play" | "like" | "queue" | "playlist-add") && !ensure(st, &mut l, &id) {
        return Err("Titre absent. Actualise la recherche.".into());
    }
    nav_normalize(&mut l); let mut changed=false;
    match cmd {
        "play" => {
            let context = v["context"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .filter(|x| !archived_id(x) && (l.tracks.get(*x).is_some_and(supported) || cached_track(st, x).is_some_and(|t|supported(&t))))
                        .take(2000)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let from=s(&v["page"]); let in_plan=from=="radio-plan"&&l.plan.iter().any(|t|t.id==id);
            if in_plan { l.plan.retain(|t|t.id!=id); } else if from!="queue"{l.context=context; l.radio_seed=Some(id.clone()); l.smart_session=l.tracks.get(&id).is_some_and(|t|t.source!="local") && (from=="home"||from=="search"||from=="discover"||from=="history"||from.starts_with("artist:")||from.is_empty()); plan_clear(&mut l);l.played.clear();}
            if from=="queue" && l.current.is_none(){l.radio_seed=Some(id.clone());l.smart_session=l.tracks.get(&id).is_some_and(|t|t.source!="local");}
            if s(&v["page"]) == "queue" {
                if let Some(i) = l.queue.iter().position(|x| x == &id) {
                    l.queue.remove(i);
                }
            }
            record_play(&mut l,id,true); changed=true;
        }
        "like" => {
            if l.liked.contains(&id) {
                l.liked.retain(|x| x != &id)
            } else {
                l.liked.push(id)
            }
        }
        "queue" => {
            if l.queue.len() < 20000 {
                l.queue.push(id)
            }
        }
        "new-playlist" => {
            let name = s(&v["name"]).trim();
            if name.is_empty() || name.len() > 300 || l.playlists.len() >= 1000 {
                return Err("Nom ou limite de playlist invalide".into());
            }
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let key = hash(format!("{name}:{stamp}").as_bytes());
            l.playlists.insert(
                key,
                Playlist {
                    name: name.into(),
                    ids: vec![],
                },
            );
        }
        "playlist-add" => {
            let p = l
                .playlists
                .get_mut(s(&v["playlist"]))
                .ok_or("Playlist absente")?;
            if !p.ids.contains(&id) {
                p.ids.push(id)
            }
        }
        "playlist-remove" => {
            let p = l
                .playlists
                .get_mut(s(&v["playlist"]))
                .ok_or("Playlist absente")?;
            p.ids.retain(|x| x != &id)
        }
        "playlist-rename" => {
            let name = s(&v["name"]).trim();
            if name.is_empty() || name.len() > 300 {
                return Err("Nom invalide".into());
            }
            l.playlists.get_mut(&id).ok_or("Playlist absente")?.name = name.into();
        }
        "radio" => {let on=smart_mode(&l);l.radio=!on;l.smart_session=false;if on{l.shuffle=false;}else{l.radio_seed=l.current.clone();}plan_clear(&mut l);},
        "shuffle" => {
            l.shuffle = !l.shuffle; if !l.shuffle{l.smart_session=false;l.radio=false;}else{l.radio_seed=l.current.clone();}plan_clear(&mut l);
            l.played.clear();
            if let Some(id) = l.current.clone() {
                l.played.push(id)
            }
        }
        "repeat" => l.repeat = (l.repeat + 1) % 3,
        "autoplay" => l.autoplay = !l.autoplay,
        "next" | "ended" | "prev" | "transition" => {changed=advance(st,&mut l,cmd)?;}
        "remove-queue" => {
            if let Some(i) = l.queue.iter().position(|x| x == &id) {
                l.queue.remove(i);
            }
        }
        "queue-up" | "queue-down" => {
            if let Some(i) = l.queue.iter().position(|x| x == &id) {
                let j = if cmd == "queue-up" {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(l.queue.len() - 1)
                };
                l.queue.swap(i, j)
            }
        }
        "delete-playlist" => {
            l.playlists.remove(&id);
        }
        _ => return Err("Action inconnue".into()),
    }
    save(&st.root.join("library.json"), &*l)?;
    Ok(json!({"state":visible_library(&l),"track":l.current.as_ref().and_then(|id|l.tracks.get(id)),"changed":changed,"upcoming":upcoming(&l)}))
}
