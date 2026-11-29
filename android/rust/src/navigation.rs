
fn nav_normalize(l:&mut Library){
 if l.nav.len()>1000{let n=l.nav.len()-1000;l.nav.drain(..n);l.nav_index=l.nav_index.saturating_sub(n);}
 if l.nav.is_empty() || l.nav.get(l.nav_index)!=l.current.as_ref(){l.nav.clear();l.nav_index=0;if let Some(id)=l.current.clone(){l.nav.push(id)}}
}
fn record_play(l:&mut Library,id:String,append:bool){
 if append {if l.nav.is_empty(){l.nav.push(id.clone());l.nav_index=0;}else{l.nav.truncate(l.nav_index+1);l.nav.push(id.clone());l.nav_index=l.nav.len()-1;}}
 played(l,id);
}
fn smart_mode(l:&Library)->bool{(l.radio||l.smart_session||l.shuffle)&&l.current.as_ref().and_then(|id|l.tracks.get(id)).is_some_and(|t|t.source!="local")}
fn plan_clear(l:&mut Library){l.plan.clear();l.plan_for.clear();}
fn plan_available(l:&Library)->bool{!l.plan.is_empty()}
fn prep_plan(st:&State,force:bool)->R<()>{
 let (seed,anchor,blocked,liked,prior,recent_tracks)={
 let l=st.lib.lock().map_err(err)?;
 if !force&&!smart_mode(&l)&&!l.autoplay{return Ok(())}
 if plan_available(&l){return Ok(())}
 let seed=l.radio_seed.as_ref().or(l.current.as_ref()).and_then(|id|l.tracks.get(id)).cloned();
 let Some(seed)=seed else{return Ok(())};if seed.source=="local"{return Ok(())}
 let anchor=l.current.clone();
 let mut blocked=HashSet::new();for id in l.history.iter().take(35).chain(l.nav.iter()).chain(l.queue.iter()){if let Some(t)=l.tracks.get(id){blocked.insert(canonical(t));}}
 (seed,anchor,blocked,l.liked.clone(),l.plan_for.clone(),l.history.iter().take(35).filter_map(|id|l.tracks.get(id).cloned()).collect::<Vec<_>>())
 };
 let mut origin=seed.clone();let (mut candidates,_)=radio_candidates(st,&seed);
 if prior==seed.id || !candidates.iter().any(|t|!blocked.contains(&canonical(t))){
  let alternate={let l=st.lib.lock().map_err(err)?;l.current.as_ref().and_then(|id|l.tracks.get(id)).filter(|t|t.id!=seed.id).cloned()};
  if let Some(t)=alternate{let (more,_)=radio_candidates(st,&t);if more.iter().any(|t|!blocked.contains(&canonical(t))){origin=t;candidates=more;}}
 }
 let mut seen=blocked;let mut scored=vec![];
 for (rank,t) in candidates.into_iter().enumerate(){
 if !supported(&t)||!valid(&t)||same_song(&seed,&t)||same_song(&origin,&t)||recent_tracks.iter().any(|r|same_song(r,&t))||!seen.insert(canonical(&t)){continue}
 let weight=100-(rank.min(45) as i32)*2+similarity(&seed,&t)+if liked.contains(&t.id){8}else{0};
 if !scored.iter().any(|(_,other)|same_song(other,&t)){scored.push((weight,t));}
 }
 scored.sort_by_key(|x|std::cmp::Reverse(x.0));
 // Keep the most relevant songs first; a weighted draw within the leading candidates
 // creates a stable sequence, not a fresh lottery on each button press.
 let mut out=vec![];let mut entropy=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos() as u64;
 while !scored.is_empty()&&out.len()<25{
 let k=scored.len().min(5);let weights=scored[..k].iter().map(|x|x.0.max(1) as u64).sum::<u64>();
 entropy=entropy.wrapping_mul(6364136223846793005).wrapping_add(1);let mut n=(entropy>>16)%weights;let mut idx=0;
 for (i,(w,_)) in scored[..k].iter().enumerate(){let w=(*w).max(1) as u64;if n<w{idx=i;break}n-=w;}
 out.push(scored.remove(idx).1);
 }
 let mut l=st.lib.lock().map_err(err)?;
 if l.current==anchor&&l.plan.is_empty(){l.plan=out;l.plan_for=origin.id;save(&st.root.join("library.json"),&*l)?;}Ok(())
}
fn upcoming(l:&Library)->Vec<Track>{
 let mut out=vec![];
 if !l.nav.is_empty(){for id in l.nav.iter().skip(l.nav_index.saturating_add(1)){if let Some(t)=l.tracks.get(id){out.push(t.clone());}}}
 for id in &l.queue{if let Some(t)=l.tracks.get(id){out.push(t.clone());}}
 if smart_mode(l){out.extend(l.plan.iter().cloned());}
 else if let Some(i)=l.current.as_ref().and_then(|id|l.context.iter().position(|v|v==id)){for id in l.context.iter().skip(i+1){if let Some(t)=l.tracks.get(id){out.push(t.clone());}}if l.autoplay{out.extend(l.plan.iter().cloned());}}
 out
}
fn should_prepare(l:&Library,cmd:&str)->bool{
 if !matches!(cmd,"next"|"ended")||l.current.is_none()||!l.queue.is_empty()||l.nav_index+1<l.nav.len()||(cmd=="ended"&&l.repeat==2){return false}
 if smart_mode(l){return l.plan.is_empty()}
 l.autoplay&&l.context.last()==l.current.as_ref()&&l.repeat!=1&&l.plan.is_empty()
}
fn advance(st:&State,l:&mut Library,cmd:&str)->R<bool>{
 nav_normalize(l);
 if cmd=="prev"{if l.nav_index==0{return Ok(false)}l.nav_index-=1;let id=l.nav[l.nav_index].clone();record_play(l,id,false);return Ok(true)}
 if cmd=="ended"&&l.repeat==2{return Ok(l.current.is_some())}
 if l.nav_index+1<l.nav.len(){let id=l.nav[l.nav_index+1].clone();if cmd=="transition"&&!l.tracks.get(&id).is_some_and(|t|t.source=="local"){return Ok(false)}l.nav_index+=1;record_play(l,id,false);return Ok(true)}
 let manual=l.queue.iter().position(|id|l.tracks.contains_key(id));
 let mut from_plan=false;let mut reset=false;
 let pick=if let Some(i)=manual{Some(l.queue[i].clone())}else if smart_mode(l){from_plan=true;l.plan.first().map(|t|t.id.clone())}else{
 let normal=next_pick(st,l,cmd);
 if let Some((id,_,r))=normal{reset=r;Some(id)}else if l.autoplay&&!l.plan.is_empty(){from_plan=true;l.plan.first().map(|t|t.id.clone())}else{None}
 };
 if let Some(id)=pick{
 if from_plan{let t=l.plan.first().cloned().ok_or("Plan indisponible")?;if cmd=="transition"&&t.source!="local"{return Ok(false)}remember(l,t);l.plan.remove(0);}
 else if cmd=="transition"&&!l.tracks.get(&id).is_some_and(|t|t.source=="local"){return Ok(false)}
 if !ensure(st,l,&id){return Err("Titre indisponible".into())}
 if let Some(i)=manual{l.queue.remove(i);l.plan.retain(|t|t.id!=id);}
 if reset{l.played.clear()}record_play(l,id,true);return Ok(true)
 }
 if cmd=="ended"{return Ok(false)}
 Ok(false)
}
