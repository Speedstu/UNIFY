#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use regex::Regex;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};
use url::Url;
type R<T> = Result<T, String>;
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn s(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}
fn esc(x: &str) -> String {
    x.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
fn vid(v: &str) -> bool {
    v.len() == 11
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
fn hash(v: &[u8]) -> String {
    format!("{:x}", Sha256::digest(v))
}
fn https(v: &str) -> String {
    if v.starts_with("https://") {
        v.into()
    } else {
        String::new()
    }
}
fn dur(v: &str) -> u64 {
    v.split(':')
        .try_fold(0u64, |a, x| {
            x.parse::<u64>()
                .ok()
                .map(|b| a.saturating_mul(60).saturating_add(b))
        })
        .unwrap_or(0)
}
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
struct Track {
    id: String,
    source: String,
    title: String,
    artist: String,
    url: String,
    video: String,
    art: String,
    duration: f64,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Playlist {
    name: String,
    ids: Vec<String>,
}
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct Library {
    tracks: BTreeMap<String, Track>,
    liked: Vec<String>,
    history: Vec<String>,
    queue: Vec<String>,
    playlists: BTreeMap<String, Playlist>,
    stats: BTreeMap<String, u64>,
    shuffle: bool,
    repeat: u8,
    autoplay: bool,
    current: Option<String>,
    context: Vec<String>,
    played: Vec<String>,
    radio_seed: Option<String>,
    radio: bool,
    smart_session: bool,
    nav: Vec<String>,
    nav_index: usize,
    plan: Vec<Track>,
    plan_for: String,
}
fn valid(t: &Track) -> bool {
    if t.id.is_empty()
        || t.id.len() > 2048
        || t.title.len() > 2000
        || t.artist.len() > 2000
        || !t.duration.is_finite()
        || t.duration < 0.0
    {
        return false;
    }
    match t.source.as_str() {
        "yt" => {
            vid(&t.video)
                && t.url == format!("https://music.youtube.com/watch?v={}", t.video)
                && t.id == format!("yt:{}", t.video)
        }
        "sc" => {
            Url::parse(&t.url).ok().is_some_and(|u| {
                u.scheme() == "https"
                    && matches!(
                        u.host_str(),
                        Some(
                            "soundcloud.com"
                                | "www.soundcloud.com"
                                | "m.soundcloud.com"
                                | "on.soundcloud.com"
                        )
                    )
                    && u.username().is_empty()
                    && u.password().is_none()
                    && u.port().is_none()
            }) && t.id.starts_with("sc")
        }
        "local" => {
            t.id.starts_with("local:")
                && t.id[6..].len() == 64
                && t.id[6..].bytes().all(|c| c.is_ascii_hexdigit())
                && t.url == format!("/audio/{}", &t.id[6..])
        }
        _ => false,
    }
}
fn validate(l: &Library) -> bool {
    l.tracks.len() <= 20000
        && l.tracks.iter().all(|(id, t)| id == &t.id && valid(t))
        && l.repeat <= 2
        && l.playlists.len() <= 1000
        && l.liked.len() <= 20000
        && l.history.len() <= 20000
        && l.queue.len() <= 20000
        && l.nav.len() <= 2000 && l.plan.len() <= 100 && l.plan.iter().all(valid)
}
struct State {
    lib: Mutex<Library>,
    root: PathBuf,
    http: Client,
    cache: Mutex<HashMap<(String, String), (Instant, Vec<Track>)>>,
    sc: Mutex<Option<String>>,
    sync: Mutex<()>,
    nav_gate: Mutex<()>,
}
fn save(path: &Path, v: &impl Serialize) -> R<()> {
    let bytes = serde_json::to_vec_pretty(v).map_err(err)?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, bytes).map_err(err)?;
    fs::rename(&tmp, path).map_err(err)
}
fn load(path: &Path) -> Option<Library> {
    serde_json::from_slice(&fs::read(path).ok()?).ok()
}
fn get(c: &Client, url: &str, q: &[(&str, &str)]) -> R<Value> {
    c.get(url)
        .query(q)
        .send()
        .map_err(err)?
        .error_for_status()
        .map_err(err)?
        .json()
        .map_err(err)
}
fn walk<'a>(v: &'a Value, key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(o) => {
            for (k, v) in o {
                if k == key {
                    out.push(v)
                } else {
                    walk(v, key, out)
                }
            }
        }
        Value::Array(a) => {
            for v in a {
                walk(v, key, out)
            }
        }
        _ => {}
    }
}
fn runs(v: &Value) -> String {
    v["runs"]
        .as_array()
        .map(|a| a.iter().map(|x| s(&x["text"])).collect::<Vec<_>>().join(""))
        .unwrap_or_default()
}
fn yt_parse(v: &Value) -> Vec<Track> {
    let mut rows = vec![];
    walk(v, "musicResponsiveListItemRenderer", &mut rows);
    let mut seen = HashSet::new();
    rows.into_iter()
        .filter_map(|r| {
            let mut video = s(&r["playlistItemData"]["videoId"]);
            if !vid(video) {
                let mut ids = vec![];
                walk(r, "watchEndpoint", &mut ids);
                video = ids
                    .into_iter()
                    .map(|x| s(&x["videoId"]))
                    .find(|x| vid(x))
                    .unwrap_or("");
            }
            if !vid(video) || !seen.insert(video.to_string()) {
                return None;
            }
            let title =
                runs(&r["flexColumns"][0]["musicResponsiveListItemFlexColumnRenderer"]["text"]);
            if title.is_empty() {
                return None;
            }
            let second = &r["flexColumns"][1]["musicResponsiveListItemFlexColumnRenderer"]["text"];
            let mut artist = String::new();
            let mut duration = 0;
            if let Some(a) = second["runs"].as_array() {
                for x in a {
                    let text = s(&x["text"]);
                    let page = s(&x["navigationEndpoint"]["browseEndpoint"]
                        ["browseEndpointContextSupportedConfigs"]
                        ["browseEndpointContextMusicConfig"]["pageType"]);
                    if page == "MUSIC_PAGE_TYPE_ARTIST" {
                        if !artist.is_empty() {
                            artist.push_str(", ")
                        }
                        artist.push_str(text)
                    }
                    if text.contains(':') && text.chars().all(|c| c.is_ascii_digit() || c == ':') {
                        duration = dur(text)
                    }
                }
            }
            if artist.is_empty() {
                artist = runs(second)
                    .split(" • ")
                    .find(|x| !matches!(*x, "Song" | "Video" | "Titre" | "Vidéo"))
                    .unwrap_or("YouTube Music")
                    .to_string();
            }
            let art = r["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"]
                .as_array()
                .and_then(|a| a.last())
                .map(|x| https(s(&x["url"])))
                .unwrap_or_default();
            Some(Track {
                id: format!("yt:{video}"),
                source: "yt".into(),
                title,
                artist,
                url: format!("https://music.youtube.com/watch?v={video}"),
                video: video.into(),
                art,
                duration: duration as f64,
            })
        })
        .take(24)
        .collect()
}
fn yt(st: &State, q: &str) -> R<Vec<Track>> {
    let home = st
        .http
        .get("https://music.youtube.com")
        .send()
        .map_err(err)?
        .error_for_status()
        .map_err(err)?
        .text()
        .map_err(err)?;
    let capture = |k: &str| {
        Regex::new(&format!(r#""{}"\s*:\s*"([^"]+)""#, k))
            .ok()
            .and_then(|re| re.captures(&home))
            .map(|c| c[1].to_owned())
    };
    let version = capture("INNERTUBE_CLIENT_VERSION")
        .or_else(|| capture("INNERTUBE_CONTEXT_CLIENT_VERSION"))
        .unwrap_or("1.20261125.01.00".into());
    let key = capture("INNERTUBE_API_KEY").unwrap_or_default();
    let mut endpoint = Url::parse("https://music.youtube.com/youtubei/v1/search").map_err(err)?;
    endpoint
        .query_pairs_mut()
        .append_pair("prettyPrint", "false");
    if !key.is_empty() {
        endpoint.query_pairs_mut().append_pair("key", &key);
    }
    let mut client = json!({"clientName":"WEB_REMIX","clientVersion":version,"hl":"fr","gl":"FR"});
    if let Some(v) = capture("VISITOR_DATA") {
        client["visitorData"] = json!(v);
    }
    let request = |filter: bool| -> R<Value> {
        let mut body = json!({"context":{"client":client},"query":q});
        if filter {
            body["params"] = json!("EgWKAQIIAWoKEAkQBRAKEAMQBA==");
        }
        st.http
            .post(endpoint.clone())
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("X-YouTube-Client-Name", "67")
            .header("X-YouTube-Client-Version", &version)
            .json(&body)
            .send()
            .map_err(err)?
            .error_for_status()
            .map_err(err)?
            .json()
            .map_err(err)
    };
    let mut tracks = yt_parse(&request(true)?);
    if tracks.is_empty() {
        tracks = yt_parse(&request(false)?);
    }
    Ok(tracks)
}
fn sc_id(st: &State) -> R<String> {
    let mut slot = st.sc.lock().map_err(err)?;
    if let Some(v) = slot.as_ref() {
        return Ok(v.clone());
    }
    let page = st
        .http
        .get("https://soundcloud.com/")
        .send()
        .map_err(err)?
        .error_for_status()
        .map_err(err)?
        .text()
        .map_err(err)?;
    let scripts = Regex::new(r#"<script[^>]+src=["']([^"']+)["']"#).map_err(err)?;
    let pat =
        Regex::new(r#"(?:client_id|clientId)\s*:\s*["']([A-Za-z0-9]{32})["']"#).map_err(err)?;
    let urls = scripts
        .captures_iter(&page)
        .filter_map(|m| Url::parse(&m[1]).ok())
        .filter(|u| {
            u.scheme() == "https" && u.host_str().is_some_and(|h| h.ends_with(".sndcdn.com"))
        })
        .collect::<Vec<_>>();
    for url in urls.into_iter().rev().take(25) {
        if let Ok(res) = st.http.get(url).send() {
            if let Ok(js) = res.text() {
                if let Some(c) = pat.captures(&js) {
                    let id = c[1].to_owned();
                    *slot = Some(id.clone());
                    return Ok(id);
                }
            }
        }
    }
    Err("Identifiant public SoundCloud introuvable".into())
}
fn sc(st: &State, q: &str) -> R<Vec<Track>> {
    let mut data = None;
    for _ in 0..2 {
        let id = sc_id(st)?;
        match get(
            &st.http,
            "https://api-v2.soundcloud.com/search/tracks",
            &[("q", q), ("limit", "24"), ("client_id", &id)],
        ) {
            Ok(v) => {
                data = Some(v);
                break;
            }
            Err(_) => {
                *st.sc.lock().map_err(err)? = None;
            }
        }
    }
    let v = data.ok_or("Recherche SoundCloud indisponible")?;
    let mut result = vec![];
    for x in v["collection"].as_array().into_iter().flatten() {
        let url = s(&x["permalink_url"]);
        let title = s(&x["title"]);
        let id = x["id"].as_u64().unwrap_or(0);
        if title.is_empty() || id == 0 {
            continue;
        }
        let t = Track {
            id: format!("sc:{id}"),
            source: "sc".into(),
            title: title.into(),
            artist: s(&x["user"]["username"]).into(),
            url: url.into(),
            art: https(s(&x["artwork_url"])),
            video: String::new(),
            duration: x["duration"].as_f64().unwrap_or(0.) / 1000.,
        };
        if valid(&t) {
            result.push(t)
        }
    }
    Ok(result)
}
fn provider(st: &State, p: &str, q: &str) -> R<Vec<Track>> {
    let key = (p.to_string(), q.to_lowercase());
    if let Some((at, v)) = st.cache.lock().map_err(err)?.get(&key) {
        if at.elapsed() < Duration::from_secs(180) {
            return Ok(v.clone());
        }
    }
    let v = if p == "yt" { yt(st, q) } else { sc(st, q) }?;
    let mut c = st.cache.lock().map_err(err)?;
    if c.len() > 200 {
        c.clear()
    }
    c.insert(key, (Instant::now(), v.clone()));
    Ok(v)
}
fn search(st: &State, q: &str, source: &str) -> (Vec<Track>, Vec<String>) {
    let (a, b) = thread::scope(|scope| {
        let a = scope.spawn(|| {
            if matches!(source, "all" | "yt") {
                provider(st, "yt", q)
            } else {
                Ok(vec![])
            }
        });
        let b = scope.spawn(|| {
            if matches!(source, "all" | "sc") {
                provider(st, "sc", q)
            } else {
                Ok(vec![])
            }
        });
        (
            a.join()
                .unwrap_or_else(|_| Err("Erreur YouTube Music".into())),
            b.join().unwrap_or_else(|_| Err("Erreur SoundCloud".into())),
        )
    });
    let mut errors = vec![];
    let a = a.unwrap_or_else(|e| {
        errors.push(format!("YouTube Music : {e}"));
        vec![]
    });
    let b = b.unwrap_or_else(|e| {
        errors.push(format!("SoundCloud : {e}"));
        vec![]
    });
    let mut out = vec![];
    for i in 0..a.len().max(b.len()) {
        if let Some(t) = a.get(i) {
            out.push(t.clone())
        }
        if let Some(t) = b.get(i) {
            out.push(t.clone())
        }
    }
    (out, errors)
}
fn remember(l: &mut Library, t: Track) {
    if valid(&t) && l.tracks.len() < 20000 {
        l.tracks.insert(t.id.clone(), t);
    }
}
fn link(v: &str) -> R<Track> {
    let u = Url::parse(v).map_err(err)?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
    {
        return Err("Lien HTTPS invalide".into());
    }
    match u.host_str() {
        Some(
            "music.youtube.com" | "www.youtube.com" | "youtube.com" | "m.youtube.com" | "youtu.be",
        ) => {
            let video = if u.host_str() == Some("youtu.be") {
                u.path().trim_matches('/').to_owned()
            } else {
                u.query_pairs()
                    .find(|(k, _)| k == "v")
                    .map(|(_, v)| v.into_owned())
                    .unwrap_or_default()
            };
            if !vid(&video) {
                return Err("Vidéo invalide".into());
            }
            Ok(Track {
                id: format!("yt:{video}"),
                source: "yt".into(),
                title: video.clone(),
                artist: "YouTube Music".into(),
                url: format!("https://music.youtube.com/watch?v={video}"),
                art: format!("https://i.ytimg.com/vi/{video}/hqdefault.jpg"),
                video,
                duration: 0.,
            })
        }
        Some(
            "soundcloud.com" | "www.soundcloud.com" | "m.soundcloud.com" | "on.soundcloud.com",
        ) => {
            let url = format!("https://{}{}", u.host_str().unwrap(), u.path());
            Ok(Track {
                id: format!("scurl:{url}"),
                source: "sc".into(),
                title: u
                    .path()
                    .split('/')
                    .filter(|x| !x.is_empty())
                    .last()
                    .unwrap_or("SoundCloud")
                    .replace('-', " "),
                artist: "SoundCloud".into(),
                url,
                ..Track::default()
            })
        }
        _ => Err("Source non reconnue".into()),
    }
}
fn metadata(st: &State, t: &mut Track) {
    let endpoint = if t.source == "yt" {
        "https://www.youtube.com/oembed"
    } else {
        "https://soundcloud.com/oembed"
    };
    if let Ok(v) = get(&st.http, endpoint, &[("url", &t.url), ("format", "json")]) {
        if !s(&v["title"]).is_empty() {
            t.title = s(&v["title"]).into()
        }
        if !s(&v["author_name"]).is_empty() {
            t.artist = s(&v["author_name"]).into()
        }
        if !s(&v["thumbnail_url"]).is_empty() {
            t.art = https(s(&v["thumbnail_url"]));
        }
    }
}
fn rows(l: &Library, tracks: &[Track], p: &str) -> String {
    let mut html = String::new();
    for t in tracks {
        let id = esc(&t.id);
        let art = https(&t.art);
        let cover = if art.is_empty() {
            "<span class='cover'>♪</span>".into()
        } else {
            format!(
                "<img class='cover' loading='lazy' src='{}' alt=''>",
                esc(&art)
            )
        };
        html.push_str(&format!("<article><button class='track' data-action='play' data-id='{id}'>{cover}<span><b>{}</b><small>{} · {}</small></span></button><button data-action='like' data-id='{id}' title='Favori'>{}</button><button data-action='queue' data-id='{id}' title='Ajouter à la file'>＋</button><button data-action='playlist-add' data-id='{id}' title='Ajouter à une playlist'>▤</button><small>{}:{:02}</small>{}</article>",esc(&t.title),esc(&t.artist),match t.source.as_str(){"yt"=>"YouTube Music","sc"=>"SoundCloud",_=>"Local"},if l.liked.contains(&t.id){"♥"}else{"♡"},t.duration as u64/60,t.duration as u64%60,if p=="queue"{format!("<button data-action='queue-up' data-id='{id}'>↑</button><button data-action='queue-down' data-id='{id}'>↓</button><button data-action='remove-queue' data-id='{id}'>×</button>")}else if let Some(p)=p.strip_prefix("playlist:"){format!("<button data-action='playlist-remove' data-id='{id}' data-playlist='{}'>×</button>",esc(p))}else{String::new()}));
    }
    if html.is_empty() {
        html = "<p class='muted'>Aucun titre pour le moment.</p>".into()
    }
    html
}
fn page(st: &State, p: &str, q: &str, source: &str) -> R<Value> {
    let mut remote = vec![];
    let mut errors = vec![];
    if p == "search" && !q.is_empty() && source != "local" {
        (remote, errors) = search(st, q, source);
    }
    let l = st.lib.lock().map_err(err)?;
    let find = |ids: &[String]| {
        ids.iter()
            .filter_map(|id| l.tracks.get(id).cloned())
            .collect::<Vec<_>>()
    };
    let mut list = match p {
        "liked" => find(&l.liked),
        "history" => find(&l.history),
        "queue" => find(&l.queue),
        "offline" => l
            .tracks
            .values()
            .filter(|x| x.source == "local")
            .cloned()
            .collect(),
        "search" => {
            let needle = q.to_lowercase();
            let mut x = remote;
            let mut seen = x.iter().map(|t| t.id.clone()).collect::<HashSet<_>>();
            for t in l.tracks.values() {
                if (source == "all" || t.source == source)
                    && (format!("{} {}", t.title, t.artist)
                        .to_lowercase()
                        .contains(&needle))
                    && seen.insert(t.id.clone())
                {
                    x.push(t.clone())
                }
            }
            x
        }
        "discover" => {
            let mut a = l.tracks.values().cloned().collect::<Vec<_>>();
            a.sort_by_key(|t| std::cmp::Reverse(l.stats.get(&t.id).copied().unwrap_or(0)));
            a
        }
        "home" => {
            let mut a = find(&l.history);
            if a.is_empty() {
                a = find(&l.liked)
            }
            a
        }
        _ => {
            if let Some(id) = p.strip_prefix("playlist:") {
                l.playlists
                    .get(id)
                    .map(|p| find(&p.ids))
                    .unwrap_or_default()
            } else if let Some(a) = p.strip_prefix("artist:") {
                l.tracks
                    .values()
                    .filter(|t| t.artist == a)
                    .cloned()
                    .collect()
            } else {
                l.tracks.values().cloned().collect()
            }
        }
    };
    if p == "library" {
        list.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    }
    let title = match p {
        "home" => "Accueil",
        "search" => "Recherche",
        "liked" => "Titres aimés",
        "history" => "Historique",
        "queue" => "File d’attente",
        "discover" => "Pour vous",
        "artists" => "Artistes",
        "stats" => "Statistiques",
        "offline" => "Fichiers locaux",
        "settings" => "Paramètres",
        "lyrics" => "Paroles",
        "library" => "Bibliothèque",
        _ => p
            .strip_prefix("playlist:")
            .and_then(|id| l.playlists.get(id))
            .map(|x| x.name.as_str())
            .or_else(|| p.strip_prefix("artist:"))
            .unwrap_or("Bibliothèque"),
    };
    let mut html = format!("<h1>{}</h1>", esc(title));
    if p == "search" {
        html.push_str(&format!("<form id='searchform'><input name='q' value='{}' placeholder='Titre, artiste…' required><select name='source'>{}</select><button>Rechercher</button></form>",esc(q),["all","yt","sc","local"].iter().map(|x|format!("<option value='{x}' {}>{}</option>",if source==*x{"selected"}else{""},match *x{"yt"=>"YouTube Music","sc"=>"SoundCloud","local"=>"Fichiers locaux",_=>"Toutes les sources"})).collect::<String>()));
    }
    for e in errors {
        html.push_str(&format!("<p class='warning'>{}</p>", esc(&e)))
    }
    if let Some(id) = p.strip_prefix("playlist:") {
        html.push_str(&format!("<button data-action='playlist-rename' data-id='{}'>Renommer</button> <button data-action='delete-playlist' data-id='{}'>Supprimer</button>",esc(id),esc(id)));
    }
    if p == "settings" {
        html.push_str("<h2>Bibliothèque</h2><button id='export'>Exporter JSON</button> <button id='import'>Importer JSON</button><input id='importfile' type='file' accept='.json' hidden><h2>Sources</h2><p>Recherche publique Rust. Les lecteurs officiels peuvent diffuser des publicités.</p><h2>Synchronisation multi-appareils</h2><p>Choisis un dossier partagé (OneDrive, NAS, etc.). Les fichiers audio personnels restent locaux.</p><input id='syncfolder' placeholder='Chemin du dossier partagé'><button id='syncon'>Activer</button><button id='syncpush'>Envoyer</button><button id='syncpull'>Récupérer</button><p id='syncstatus' class='muted'></p><h2>Audio local</h2><label>Crossfade <input id='crossfade' type='range' min='0' max='12' value='0'></label><div id='eq'></div><h2>Lecture</h2><button data-action='autoplay'>Basculer lecture automatique</button>");
    } else if p == "artists" {
        let mut artists = BTreeMap::<String, usize>::new();
        for t in l.tracks.values() {
            *artists.entry(t.artist.clone()).or_default() += 1;
        }
        for (a, n) in artists {
            html.push_str(&format!("<article><button class='track' data-page='artist:{}'><span class='cover'>♫</span><span><b>{}</b><small>{} titres</small></span></button></article>",esc(&a),esc(&a),n));
        }
    } else if p == "stats" {
        let total: u64 = l.stats.values().sum();
        html.push_str(&format!("<div class='metricgrid'><div><small>Lectures</small><h2>{}</h2></div><div><small>Titres aimés</small><h2>{}</h2></div><div><small>Playlists</small><h2>{}</h2></div></div><h2>Les plus écoutés</h2>",total,l.liked.len(),l.playlists.len()));
        let mut top = l
            .tracks
            .values()
            .filter(|t| l.stats.contains_key(&t.id))
            .cloned()
            .collect::<Vec<_>>();
        top.sort_by_key(|t| std::cmp::Reverse(l.stats.get(&t.id).copied().unwrap_or(0)));
        for t in top.into_iter().take(20) {
            html.push_str(&format!("<article><button class='track' data-action='play' data-id='{}'><span><b>{}</b><small>{}</small></span></button><small>{} lectures</small></article>",esc(&t.id),esc(&t.title),esc(&t.artist),l.stats.get(&t.id).unwrap_or(&0)));
        }
    } else if p == "lyrics" {
        html.push_str("<p id='lyrictext'>Choisis un titre puis recherche ses paroles.</p><button id='lyrics'>Rechercher les paroles</button>")
    } else {
        if p == "offline" {
            html.push_str("<p>Importer tes fichiers audio personnels.</p><input id='files' type='file' accept='audio/*' multiple>")
        }
        if p == "home" {
            html.push_str("<div class='homehero'><small>UNIFY RADIO</small><h2>Ta musique, sans interruption.</h2><p>Découvre des morceaux similaires à ce que tu écoutes.</p><button id='homeRadio'>✦ Lancer la radio</button></div><h2>Écoutés récemment</h2>")
        }
        html.push_str(&rows(&l, &list, p));
    }
    let context = list.iter().map(|t| &t.id).collect::<Vec<_>>();
    let nav = l
        .playlists
        .iter()
        .map(|(id, p)| {
            format!(
                "<button data-page='playlist:{}'>{}</button>",
                esc(id),
                esc(&p.name)
            )
        })
        .collect::<String>();
    Ok(json!({"html":html,"playlists":nav,"state":&*l,"context":context}))
}
include!("radio.rs");
include!("navigation.rs");
include!("actions.rs");
fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).unwrap()
}
fn reply(r: Request, status: u16, mime: &str, data: impl Into<Vec<u8>>) {
    let _ = r.respond(
        Response::from_data(data)
            .with_status_code(StatusCode(status))
            .with_header(header("Content-Type", mime))
            .with_header(header("Cache-Control", "no-store"))
            .with_header(header("X-Content-Type-Options", "nosniff")),
    );
}
fn jr(r: Request, status: u16, v: Value) {
    reply(r, status, "application/json; charset=utf-8", v.to_string())
}
fn body(r: &mut Request, max: u64) -> R<Vec<u8>> {
    let mut bytes = vec![];
    r.as_reader()
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() as u64 > max {
        return Err("Taille maximale dépassée".into());
    }
    Ok(bytes)
}
fn rb(r: &mut Request) -> R<Value> {
    serde_json::from_slice(&body(r, 5_000_000)?).map_err(err)
}
fn param(u: &Url, k: &str) -> String {
    u.query_pairs()
        .find(|(x, _)| x == k)
        .map(|(_, v)| v.into_owned())
        .unwrap_or_default()
}
fn audio(r: Request, st: &State, id: &str) {
    if id.len() != 64 || !id.bytes().all(|c| c.is_ascii_hexdigit()) {
        reply(r, 404, "text/plain", "Not found");
        return;
    }
    let path = st.root.join("audio").join(id);
    let Ok(mut f) = fs::File::open(&path) else {
        reply(
            r,
            404,
            "text/plain",
            "Audio non disponible sur cet appareil",
        );
        return;
    };
    let size = f.metadata().map(|x| x.len()).unwrap_or(0);
    let mime = fs::read_to_string(path.with_extension("mime"))
        .unwrap_or("application/octet-stream".into());
    let range = r
        .headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .map(|h| h.value.as_str().to_string());
    let (start, end, partial) = if let Some(v) = range {
        let Some((a, b)) = v.strip_prefix("bytes=").and_then(|x| x.split_once('-')) else {
            reply(r, 416, "text/plain", "Range invalide");
            return;
        };
        if size == 0 {
            reply(r, 416, "text/plain", "Range invalide");
            return;
        }
        let start = if a.is_empty() {
            size.saturating_sub(b.parse().unwrap_or(0))
        } else {
            a.parse().unwrap_or(size)
        };
        let end = if a.is_empty() || b.is_empty() {
            size - 1
        } else {
            b.parse::<u64>().unwrap_or(0).min(size - 1)
        };
        if start > end || start >= size {
            reply(r, 416, "text/plain", "Range invalide");
            return;
        }
        (start, end, true)
    } else {
        (0, size.saturating_sub(1), false)
    };
    let len = if size == 0 { 0 } else { end - start + 1 };
    let _ = f.seek(SeekFrom::Start(start));
    let mut response = Response::new(
        StatusCode(if partial { 206 } else { 200 }),
        vec![
            header("Content-Type", &mime),
            header("Accept-Ranges", "bytes"),
        ],
        f.take(len),
        Some(len as usize),
        None,
    );
    if partial {
        response.add_header(header(
            "Content-Range",
            &format!("bytes {start}-{end}/{size}"),
        ));
    }
    let _ = r.respond(response);
}
fn handle(mut r: Request, st: &State) {
    let raw = r.url().to_string();
    let Ok(u) = Url::parse(&format!("http://localhost{raw}")) else {
        jr(r, 400, json!({"error":"URL invalide"}));
        return;
    };
    let path = u.path();
    let method = r.method().clone();
    let host = r
        .headers()
        .iter()
        .find(|h| h.field.equiv("Host"))
        .map(|h| h.value.as_str())
        .unwrap_or("");
    if !(host.starts_with("127.0.0.1:") || host.starts_with("localhost:")) {
        jr(r, 403, json!({"error":"Hôte non autorisé"}));
        return;
    }
    if method == Method::Post {
        if let Some(origin) = r.headers().iter().find(|h| h.field.equiv("Origin")) {
            if origin.value.as_str() != format!("http://{host}") {
                jr(r, 403, json!({"error":"Origine interdite"}));
                return;
            }
        }
    }
    if method == Method::Get {
        match path {
            "/" => {
                reply(
                    r,
                    200,
                    "text/html; charset=utf-8",
                    include_str!("shell.html"),
                );
                return;
            }
            "/studio.js" => {reply(r,200,"application/javascript; charset=utf-8",include_str!("studio.js"));return;}
            "/bridge.js" => {
                reply(
                    r,
                    200,
                    "application/javascript; charset=utf-8",
                    include_str!("bridge.js"),
                );
                return;
            }
            "/api/page" => {
                match page(
                    st,
                    &param(&u, "page"),
                    &param(&u, "q").chars().take(150).collect::<String>(),
                    &param(&u, "source"),
                ) {
                    Ok(v) => jr(r, 200, v),
                    Err(e) => jr(r, 500, json!({"error":e})),
                }
                return;
            }
            "/api/radio" => { let _gate=st.nav_gate.lock().unwrap(); let _=prep_plan(st,false); let l=st.lib.lock().unwrap(); let tracks=upcoming(&l); jr(r,200,json!({"tracks":tracks,"mode":if smart_mode(&l){"radio"}else{"sequence"}})); return; }
            "/api/export" => {
                let l = st.lib.lock().unwrap();
                jr(r, 200, json!(&*l));
                return;
            }
            "/api/sync" => {
                jr(r, 200, json!(sync_config(st)));
                return;
            }
            "/api/search" => {
                let q = param(&u, "q");
                let source = param(&u, "source");
                let (t, e) = search(
                    st,
                    &q.chars().take(150).collect::<String>(),
                    if source.is_empty() { "all" } else { &source },
                );
                jr(r, 200, json!({"tracks":t,"errors":e}));
                return;
            }
            "/api/lyrics" => {
                let title = param(&u, "title");
                let artist = param(&u, "artist");
                let dur = param(&u, "duration");
                let mut p = vec![
                    ("track_name", title.as_str()),
                    ("artist_name", artist.as_str()),
                ];
                if !dur.is_empty() && dur != "0" {
                    p.push(("duration", &dur));
                }
                let v = get(&st.http, "https://lrclib.net/api/get", &p).or_else(|_| {
                    let data = get(
                        &st.http,
                        "https://lrclib.net/api/search",
                        &[("track_name", &title), ("artist_name", &artist)],
                    )?;
                    data.as_array()
                        .and_then(|a| {
                            a.iter().filter(|x| {
                                s(&x["trackName"]).eq_ignore_ascii_case(&title)
                                    && s(&x["artistName"]).eq_ignore_ascii_case(&artist)
                            }).max_by_key(|x| {
                                let target=dur.parse::<f64>().unwrap_or(0.0);
                                let d=x["duration"].as_f64().unwrap_or(0.0);
                                let delta=if target>0.0{(target-d).abs().min(1000.0) as i32}else{0};
                                (if !s(&x["syncedLyrics"]).is_empty(){2000}else{0})-delta
                            })
                        })
                        .cloned()
                        .ok_or_else(|| "Paroles introuvables".to_string())
                });
                match v {
                    Ok(v) => jr(r, 200, v),
                    Err(e) => jr(r, 404, json!({"error":e})),
                };
                return;
            }
            _ => {
                if let Some(id) = path.strip_prefix("/audio/") {
                    audio(r, st, id);
                    return;
                }
            }
        }
    }
    if method == Method::Post {
        let result: R<Value> = (|| match path {
            "/api/action" => action(st, rb(&mut r)?),
            "/api/open-source" => {
                let v = rb(&mut r)?;
                let id = s(&v["id"]);
                let l = st.lib.lock().map_err(err)?;
                let t = l.tracks.get(id).ok_or("Titre absent")?;
                if t.source == "local" {
                    return Err("Audio local".into());
                }
                webbrowser::open(&t.url).map_err(err)?;
                Ok(json!({"ok":true}))
            }
            "/api/sync" => {
                let v = rb(&mut r)?;
                let cfg = match s(&v["mode"]) {
                    "configure" => sync_set(st, s(&v["folder"]))?,
                    "push" => sync_run(st, "push")?,
                    "pull" => sync_run(st, "pull")?,
                    _ => sync_run(st, "auto")?,
                };
                Ok(json!(cfg))
            }
            "/api/link" => {
                let v = rb(&mut r)?;
                let mut t = link(s(&v["url"]))?;
                metadata(st, &mut t);
                let mut l = st.lib.lock().map_err(err)?;
                remember(&mut l, t.clone());
                save(&st.root.join("library.json"), &*l)?;
                Ok(json!(t))
            }
            "/api/import" => {
                let v = rb(&mut r)?;
                let mut l: Library = serde_json::from_value(v).map_err(err)?;
                l.tracks.retain(|_, t| t.source != "local" || valid(t));
                l.liked.retain(|id| l.tracks.contains_key(id));
                l.history.retain(|id| l.tracks.contains_key(id));
                l.queue.retain(|id| l.tracks.contains_key(id));
                for p in l.playlists.values_mut() {
                    p.ids.retain(|id| l.tracks.contains_key(id))
                }
                if !validate(&l) {
                    return Err("Bibliothèque invalide".into());
                }
                let mut old = st.lib.lock().map_err(err)?;
                let mut l = l;
                for (id, t) in &old.tracks {
                    if t.source == "local" {
                        l.tracks.entry(id.clone()).or_insert_with(|| t.clone());
                    }
                }
                save(&st.root.join("library.json"), &l)?;
                *old = l;
                Ok(json!({"ok":true}))
            }
            "/api/upload" => {
                let name = param(&u, "name");
                let mime = match name
                    .rsplit('.')
                    .next()
                    .unwrap_or("")
                    .to_lowercase()
                    .as_str()
                {
                    "mp3" => "audio/mpeg",
                    "wav" => "audio/wav",
                    "flac" => "audio/flac",
                    "ogg" => "audio/ogg",
                    "m4a" | "aac" => "audio/mp4",
                    "opus" => "audio/ogg",
                    _ => return Err("Format audio non reconnu".into()),
                };
                let bytes = body(&mut r, 200_000_000)?;
                if bytes.is_empty() {
                    return Err("Fichier vide".into());
                }
                let id = hash(&bytes);
                let dir = st.root.join("audio");
                fs::create_dir_all(&dir).map_err(err)?;
                fs::write(dir.join(&id), bytes).map_err(err)?;
                fs::write(dir.join(&id).with_extension("mime"), mime).map_err(err)?;
                let t = Track {
                    id: format!("local:{id}"),
                    source: "local".into(),
                    title: Path::new(&name)
                        .file_stem()
                        .and_then(|x| x.to_str())
                        .unwrap_or("Audio local")
                        .into(),
                    artist: "Fichier local".into(),
                    url: format!("/audio/{id}"),
                    ..Track::default()
                };
                let mut l = st.lib.lock().map_err(err)?;
                remember(&mut l, t.clone());
                save(&st.root.join("library.json"), &*l)?;
                Ok(json!(t))
            }
            _ => Err("Route inconnue".into()),
        })();
        match result {
            Ok(v) => jr(r, 200, v),
            Err(e) => jr(r, 400, json!({"error":e})),
        };
        return;
    }
    reply(r, 404, "text/plain", "Not found");
}
include!("sync_impl.rs");
fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let base = std::env::var_os("UNIFY_STATE")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::current_exe()
                .unwrap_or_else(|_| PathBuf::from("."))
                .parent()
                .unwrap_or(Path::new("."))
                .join("data")
        });
    fs::create_dir_all(&base).expect("data directory");
    let client=Client::builder().user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/145.0.0.0 Safari/537.36").timeout(Duration::from_secs(14)).build().expect("HTTP client");
    let library = load(&base.join("library.json"))
        .filter(validate)
        .unwrap_or_default();
    let st = Arc::new(State {
        lib: Mutex::new(library),
        root: base,
        http: client,
        cache: Mutex::new(HashMap::new()),
        sc: Mutex::new(None),
        sync: Mutex::new(()),
        nav_gate: Mutex::new(()),
    });
    if args.get(1).map(String::as_str) == Some("--search") {
        let q = args.get(2).map(String::as_str).unwrap_or("Daft Punk");
        let (t, e) = search(&st, q, "all");
        println!("{}", json!({"tracks":t,"errors":e}));
        return;
    }
    let sync_state = st.clone();
    thread::spawn(move || loop {
        thread::sleep(Duration::from_secs(8));
        let _ = sync_run(&sync_state, "auto");
    });
    let port = std::env::var("PORT").unwrap_or("8765".into());
    let server = Server::http(format!("127.0.0.1:{port}")).expect("Port déjà utilisé");
    let address = format!("http://localhost:{port}");
    println!("UNIFY Rust · {address}");
    let no_open = args.iter().any(|a| a == "--no-open");
    let browser = args.iter().any(|a| a == "--browser");
    #[cfg(windows)]
    if !no_open && !browser {
        let state = st.clone();
        thread::spawn(move || {
            for r in server.incoming_requests() {
                let st = state.clone();
                thread::spawn(move || handle(r, &st));
            }
        });
        desktop(&address, &st.root);
        return;
    }
    if !no_open {
        let addr = address.clone();
        thread::spawn(move || {
            let _ = webbrowser::open(&addr);
        });
    }
    for r in server.incoming_requests() {
        let st = st.clone();
        thread::spawn(move || handle(r, &st));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ids() {
        assert!(vid("dQw4w9WgXcQ"));
        assert!(!vid("bad"));
        assert!(valid(&link("https://youtu.be/dQw4w9WgXcQ").unwrap()));
        assert!(link("https://example.com/a").is_err());
    }
    #[test]
    fn parse() {
        let v = json!({"musicResponsiveListItemRenderer":{"playlistItemData":{"videoId":"dQw4w9WgXcQ"},"flexColumns":[{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Test"}]}}},{"musicResponsiveListItemFlexColumnRenderer":{"text":{"runs":[{"text":"Artist"},{"text":"3:24"}]}}}]}});
        let t = yt_parse(&v);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].duration, 204.);
    }
    #[test]
    fn escaping() {
        assert_eq!(esc("<a>"), "&lt;a&gt;");
        assert_eq!(dur("1:01:02"), 3662);
    }
    #[test]
    fn invalid_library() {
        let mut l = Library::default();
        l.repeat = 3;
        assert!(!validate(&l));
    }
}

#[cfg(windows)]
fn desktop(address: &str, root: &Path) {
    use tao::{
        dpi::LogicalSize,
        event::{Event, WindowEvent},
        event_loop::{ControlFlow, EventLoop},
        window::WindowBuilder,
    };
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("UNIFY Music")
        .with_inner_size(LogicalSize::new(1200., 820.))
        .with_min_inner_size(LogicalSize::new(720., 500.))
        .build(&event_loop)
        .expect("Window");
    let mut context = wry::WebContext::new(Some(root.join("webview")));
    let _webview = wry::WebViewBuilder::new_with_web_context(&mut context)
        .with_url(address)
        .build(&window)
        .expect("WebView2 indisponible; utilise --browser");
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *flow = ControlFlow::Exit;
        }
    });
}
