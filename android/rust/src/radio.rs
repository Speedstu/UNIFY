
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
fn sc_radio(st:&State,seed:&Track)->R<Vec<Track>>{
 let id=sc_id(st)?;
 let num=if let Some(n)=seed.id.strip_prefix("sc:").filter(|x|x.bytes().all(|c|c.is_ascii_digit())){n.to_owned()}else{let v=get(&st.http,"https://api-v2.soundcloud.com/resolve",&[("url",&seed.url),("client_id",&id)])?;v["id"].as_u64().ok_or("SoundCloud ID unavailable")?.to_string()};
 let v=get(&st.http,&format!("https://api-v2.soundcloud.com/tracks/{num}/related"),&[("limit","30"),("client_id",&id)])?;
 let mut out=vec![];for x in v["collection"].as_array().into_iter().flatten(){let num=x["id"].as_u64().unwrap_or(0);let t=Track{id:format!("sc:{num}"),source:"sc".into(),title:s(&x["title"]).into(),artist:s(&x["user"]["username"]).into(),url:s(&x["permalink_url"]).into(),art:https(s(&x["artwork_url"])),video:String::new(),duration:x["duration"].as_f64().unwrap_or(0.)/1000.};if num>0&&!t.title.is_empty()&&valid(&t){out.push(t)}}Ok(out)
}
fn radio_candidates(st:&State,seed:&Track)->(Vec<Track>,String){
 let key=("radio".into(),seed.id.clone());
 if let Ok(c)=st.cache.lock(){if let Some((at,v))=c.get(&key){if at.elapsed()<Duration::from_secs(900){return (v.clone(),"cache".into())}}}
 let (mut out,mut mode)=match seed.source.as_str(){"sc"=>(sc_radio(st,seed).unwrap_or_default(),"SoundCloud related"),_=>(vec![],"bibliothèque")};
 if out.len()<5&&seed.source=="sc"{let query=format!("{} {}",seed.artist,seed.title);let (v,_)=search(st,&query,"all");out.extend(v.into_iter().filter(|t|similarity(seed,t)>=18));mode="recherche similaire";}
 let mut seen=HashSet::new();out.retain(|t|supported(t)&&valid(t)&&t.id!=seed.id&&!same_song(seed,t)&&seen.insert(t.id.clone()));
 if let Ok(mut c)=st.cache.lock(){if c.len()>200{c.clear()}c.insert(key,(Instant::now(),out.clone()));}
 (out,mode.into())
}
