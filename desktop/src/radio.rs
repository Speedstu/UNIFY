
fn canonical(t:&Track)->String {
 static CLEAN:std::sync::OnceLock<Regex>=std::sync::OnceLock::new();
 let re=CLEAN.get_or_init(||Regex::new(r"(?i)\s*[\(\[].*?(official|audio|video|lyrics|sped up|slowed|remix|bass boosted|feat|ft\.|radio edit|extended|nightcore|avec).*?[\)\]]").unwrap());
 let title=t.title.to_lowercase();let title=re.replace_all(&title,"");
 title.chars().filter(|c|c.is_alphanumeric()).collect()
}
fn same_song(a:&Track,b:&Track)->bool{
 let x=canonical(a);let y=canonical(b);
 x==y||(x.len().min(y.len())>=8 && (x.contains(&y)||y.contains(&x)))
}
fn tokens(v:&str)->HashSet<String>{v.to_lowercase().split(|c:char|!c.is_alphanumeric()).filter(|x|x.len()>2&&!matches!(*x,"the"|"and"|"official"|"audio"|"video"|"music"|"lyrics"|"version"|"feat"|"avec")).map(str::to_owned).collect()}
fn similarity(seed:&Track,t:&Track)->i32{
 let a=tokens(&seed.artist);let b=tokens(&t.artist);let x=tokens(&seed.title);let y=tokens(&t.title);
 let mut score=if seed.source==t.source{3}else{0};
 if !a.is_empty()&&a==b{score+=36}else{score+=(a.intersection(&b).count() as i32)*12}
 score+=(x.intersection(&y).count() as i32)*8;
 for tag in ["phonk","techno","house","sped up","slowed","bass boosted","drift","remix","trap","nightcore","hardstyle","ambient"]{if seed.title.to_lowercase().contains(tag)&&t.title.to_lowercase().contains(tag){score+=12}}
 score
}
fn yt_radio(st:&State,seed:&Track)->R<Vec<Track>>{
 let home=st.http.get("https://music.youtube.com").send().map_err(err)?.error_for_status().map_err(err)?.text().map_err(err)?;
 let capture=|k:&str|Regex::new(&format!(r#""{}"\s*:\s*"([^"]+)""#,k)).ok().and_then(|re|re.captures(&home)).map(|c|c[1].to_owned());
 let version=capture("INNERTUBE_CLIENT_VERSION").or_else(||capture("INNERTUBE_CONTEXT_CLIENT_VERSION")).unwrap_or("1.20261125.01.00".into());
 let key=capture("INNERTUBE_API_KEY").unwrap_or_default();
 let mut endpoint=Url::parse("https://music.youtube.com/youtubei/v1/next").map_err(err)?;
 endpoint.query_pairs_mut().append_pair("prettyPrint","false");if !key.is_empty(){endpoint.query_pairs_mut().append_pair("key",&key);}
 let mut client=json!({"clientName":"WEB_REMIX","clientVersion":version,"hl":"fr","gl":"FR"});if let Some(v)=capture("VISITOR_DATA"){client["visitorData"]=json!(v);}
 let v:Value=st.http.post(endpoint).header("Origin","https://music.youtube.com").header("Referer","https://music.youtube.com/").header("X-YouTube-Client-Name","67").header("X-YouTube-Client-Version",&version).json(&json!({"context":{"client":client},"videoId":seed.video,"playlistId":format!("RDAMVM{}",seed.video),"isAudioOnly":true,"tunerSettingValue":"AUTOMIX_SETTING_NORMAL"})).send().map_err(err)?.error_for_status().map_err(err)?.json().map_err(err)?;
 let mut rows=vec![];walk(&v,"playlistPanelVideoRenderer",&mut rows);let mut out=vec![];
 for r in rows{let id=s(&r["videoId"]);if !vid(id)||id==seed.video{continue}let title=runs(&r["title"]);if title.is_empty(){continue}
 let artist=runs(&r["shortBylineText"]);let length=runs(&r["lengthText"]);let art=r["thumbnail"]["thumbnails"].as_array().and_then(|a|a.last()).map(|x|https(s(&x["url"]))).unwrap_or_default();
 out.push(Track{id:format!("yt:{id}"),source:"yt".into(),title,artist,url:format!("https://music.youtube.com/watch?v={id}"),video:id.into(),art,duration:dur(&length) as f64});
 }Ok(out)
}
fn sc_radio(st:&State,seed:&Track)->R<Vec<Track>>{
 let id=sc_id(st)?;
 let num=if let Some(n)=seed.id.strip_prefix("sc:").filter(|x|x.bytes().all(|c|c.is_ascii_digit())){n.to_owned()}else{let v=get(&st.http,"https://api-v2.soundcloud.com/resolve",&[("url",&seed.url),("client_id",&id)])?;v["id"].as_u64().ok_or("SoundCloud ID unavailable")?.to_string()};
 let v=get(&st.http,&format!("https://api-v2.soundcloud.com/tracks/{num}/related"),&[("limit","30"),("client_id",&id)])?;
 let mut out=vec![];for x in v["collection"].as_array().into_iter().flatten(){let num=x["id"].as_u64().unwrap_or(0);let t=Track{id:format!("sc:{num}"),source:"sc".into(),title:s(&x["title"]).into(),artist:s(&x["user"]["username"]).into(),url:s(&x["permalink_url"]).into(),art:https(s(&x["artwork_url"])),video:String::new(),duration:x["duration"].as_f64().unwrap_or(0.)/1000.};if num>0&&!t.title.is_empty()&&valid(&t){out.push(t)}}Ok(out)
}
fn radio_candidates(st:&State,seed:&Track)->(Vec<Track>,String){
 let key=("radio".into(),seed.id.clone());
 if let Ok(c)=st.cache.lock(){if let Some((at,v))=c.get(&key){if at.elapsed()<Duration::from_secs(900){return (v.clone(),"cache".into())}}}
 let (mut out,mut mode)=match seed.source.as_str(){"yt"=>(yt_radio(st,seed).unwrap_or_default(),"YouTube Music radio"),"sc"=>(sc_radio(st,seed).unwrap_or_default(),"SoundCloud related"),_=>(vec![],"bibliothèque")};
 if out.len()<5&&seed.source!="local"{let query=format!("{} {}",seed.artist,seed.title);let (v,_)=search(st,&query,"all");out.extend(v.into_iter().filter(|t|similarity(seed,t)>=18));mode="recherche similaire";}
 let mut seen=HashSet::new();out.retain(|t|valid(t)&&t.id!=seed.id&&!same_song(seed,t)&&seen.insert(t.id.clone()));
 if let Ok(mut c)=st.cache.lock(){if c.len()>200{c.clear()}c.insert(key,(Instant::now(),out.clone()));}
 (out,mode.into())
}
