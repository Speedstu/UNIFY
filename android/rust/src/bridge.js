'use strict';
const $=id=>document.getElementById(id);
let stateRevision=0;let page='home',q='',source='all',context=[],state={},track=null,yt=null,sc=null,local=null,epoch=0,renderEpoch=0,playing=false,position=0,duration=0,volume=75,lyrics=[],ctx=null,filters=[],gain=null,fade=Number(localStorage.getItem('unify-rust-fade')||0),eq=JSON.parse(localStorage.getItem('unify-rust-eq')||'[0,0,0,0,0]'),fading=false,tail=null;
const fmt=n=>Math.floor((n||0)/60)+':'+String(Math.floor((n||0)%60)).padStart(2,'0');
let toastTimer;
function toast(t){$('toast').textContent=t;$('toast').style.display='block';clearTimeout(toastTimer);toastTimer=setTimeout(()=>$('toast').style.display='none',4500)}
async function api(url,body){let r=await fetch(url,body===undefined?{}:{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify(body)});let j=await r.json();if(!r.ok)throw Error(j.error||'Erreur');return j}
function stateUI(){if(window.studioState)studioState(); $('shuffle').classList.toggle('on',!!state.shuffle);$('repeat').classList.toggle('on',!!state.repeat);if(window.paintTransport)paintTransport();else $('repeat').textContent=state.repeat===2?'↻1':'↻'}
async function render(p=page,query=q,filter=source){page=p;q=query;source=filter;let n=++renderEpoch,revision=stateRevision;if(p==='search'&&query){$('view').textContent='Recherche SoundCloud…';$('view').setAttribute('aria-busy','true')}try{let r=await api('/api/page?'+new URLSearchParams({page:p,q:query,source:filter}));if(n!==renderEpoch)return;if(revision===stateRevision)state=r.state;context=r.context||[];$('view').removeAttribute('aria-busy');$('view').innerHTML=r.html;$('playlists').innerHTML=r.playlists;document.querySelectorAll('[data-page]').forEach(x=>x.classList.toggle('active',x.dataset.page===p));refreshVisibleState();stateUI();if(window.studioRender)studioRender();if(p==='settings'){setupEq();showSync();}if(p==='lyrics'&&lyrics.length)paintLyrics();}catch(e){if(n===renderEpoch){$('view').removeAttribute('aria-busy');$('view').textContent=e.message;toast(e.message)}}}
let seeking=false,seekPending=null,seekTimer=null,loadingAudio=false,wantsPlay=false,audioWatchdog=0,positionRequest=0,lastPositionRequest=0;
function displayPosition(){return seeking?duration*Number($('seek').value)/1000:seekPending?seekPending.target:position}
function acceptPosition(t){if(!Number.isFinite(t)||t<0)return;if(playing&&!seekPending&&!seeking&&t+1<position)return;position=t;if(seekPending&&Math.abs(t-seekPending.target)<1.5){seekPending=null;clearTimeout(seekTimer)}update()}
let progressFrame=0,progressAnchor=0,progressAt=0,lastUiKey='',lastTransportKey='';
function setText(id,value){let el=$(id);if(el.textContent!==value)el.textContent=value}
function paintProgress(value){let el=$('seek').previousElementSibling;if(el)el.style.transform='scaleX('+Math.max(0,Math.min(1,duration?value/duration:0))+')'}
function progressLoop(now){progressFrame=0;if(!playing||loadingAudio||document.hidden||seeking||seekPending)return;paintProgress(Math.min(duration,progressAnchor+Math.min(1.0,Math.max(0,(now-progressAt)/1000))));progressFrame=requestAnimationFrame(progressLoop)}
function update(){
 if(window.studioTick)studioTick();
 let transportKey=[playing,loadingAudio,state.repeat,state.shuffle,state.radio,state.smart_session].join('/');
 if(transportKey!==lastTransportKey){lastTransportKey=transportKey;if(window.paintTransport)paintTransport();else setText('toggle',playing?'Ⅱ':'▶')}
 let p=displayPosition(),uiKey=fmt(p)+' / '+fmt(duration);
 if(uiKey!==lastUiKey){lastUiKey=uiKey;setText('elapsed',fmt(p));setText('total',fmt(duration));setText('clock',uiKey)}
 document.body.classList.toggle('audio-loading',loadingAudio);if(!seeking){let value=duration?Math.max(0,Math.min(1000,Math.round(p/duration*1000))):0;if(Number($('seek').value)!==value)$('seek').value=value;}
 progressAnchor=p;progressAt=performance.now();paintProgress(p);
 if(playing&&!loadingAudio&&!document.hidden&&!seeking&&!seekPending&&!progressFrame&&!matchMedia('(prefers-reduced-motion: reduce)').matches)progressFrame=requestAnimationFrame(progressLoop);
 if(page==='lyrics'&&lyrics.length)paintLyrics();
}
document.addEventListener('visibilitychange',()=>{if(document.hidden&&progressFrame){cancelAnimationFrame(progressFrame);progressFrame=0;}else if(!document.hidden)update()});
function clear(){epoch++;clearTimeout(audioWatchdog);loadingAudio=false;wantsPlay=false;positionRequest=0;lastPositionRequest=0;seeking=false;seekPending=null;clearTimeout(seekTimer);if(tail){tail.stop();tail=null;}if(yt){try{yt.destroy()}catch{}yt=null}if(sc){try{sc.pause()}catch{}sc=null}if(local){local.pause();local.removeAttribute('src');local.load();local=null}if(ctx){ctx.close().catch(()=>{});ctx=null;filters=[];gain=null}$('embed').replaceChildren();playing=false;position=0;duration=0;lyrics=[];fading=false;}
function waitFor(test,fn,e){let count=0;const check=()=>{if(e!==epoch)return;if(test())fn();else if(count++<80)setTimeout(check,150);else{loadingAudio=false;wantsPlay=false;update();toast('Lecteur source indisponible. Ouvre le lien officiel.')}};check()}
function start(t,overlap=0){let old=null;if(overlap>0&&local&&t?.source==="local"){old={audio:local,context:ctx,gain};local=null;ctx=null;}clear();if(old){let stop=()=>{old.audio.pause();old.audio.removeAttribute("src");old.audio.load();old.context?.close().catch(()=>{});};tail={stop};if(old.gain&&old.context){old.gain.gain.cancelScheduledValues(old.context.currentTime);old.gain.gain.setValueAtTime(old.gain.gain.value,old.context.currentTime);old.gain.gain.linearRampToValueAtTime(0,old.context.currentTime+overlap);}setTimeout(()=>{stop();if(tail?.stop===stop)tail=null;},overlap*1000+100);}track=t;duration=t?.duration||0;loadingAudio=!!t;wantsPlay=!!t;if(window.studioTrack)studioTrack(t);if(!t){$('provider').hidden=true;$('sourceLink').hidden=true;$('title').textContent='Aucun titre';$('artist').textContent='';$('art').removeAttribute('src');update();return}const e=epoch;audioWatchdog=setTimeout(()=>{if(e===epoch&&loadingAudio){loadingAudio=false;wantsPlay=false;update();toast('Chargement trop long. Réessaie avec Lecture.')}},18000);$('title').textContent=t.title;$('artist').textContent=t.artist;if(t.art&&t.art.startsWith('https://'))$('art').src=t.art;else $('art').removeAttribute('src');duration=t.duration||0;$('sourceLink').href=t.url;$('sourceLink').textContent=t.source==='sc'?'SoundCloud ↗':t.source==='yt'?'YouTube Music ↗':'';$('sourceLink').hidden=t.source==='local';$('provider').dataset.source=t.source;$('provider').hidden=t.source==='local';
if(t.source==='sc'){let f=document.createElement('iframe');f.height=166;f.allow='autoplay';f.src='https://w.soundcloud.com/player/?'+new URLSearchParams({url:t.url,auto_play:'false',visual:'false'});$('embed').append(f);waitFor(()=>window.SC&&SC.Widget,()=>{sc=SC.Widget(f);let ev=SC.Widget.Events;sc.bind(ev.READY,()=>{if(e!==epoch)return;sc.setVolume(volume);if(wantsPlay)sc.play();sc.getDuration(x=>{if(e===epoch&&x>0){duration=x/1000;update()}})});sc.bind(ev.PLAY,()=>{if(e===epoch){if(!wantsPlay){sc.pause();return}clearTimeout(audioWatchdog);loadingAudio=false;playing=true;update()}});sc.bind(ev.PAUSE,()=>{if(e===epoch){playing=false;loadingAudio=false;wantsPlay=false;update()}});sc.bind(ev.PLAY_PROGRESS,x=>{if(e===epoch){acceptPosition(x.currentPosition/1000)}});sc.bind(ev.SEEK,x=>{if(e===epoch&&Number.isFinite(x?.currentPosition))acceptPosition(x.currentPosition/1000)});sc.bind(ev.FINISH,()=>{if(e===epoch){playing=false;update();act('ended')}});sc.bind(ev.ERROR,()=>{if(e!==epoch)return;clearTimeout(audioWatchdog);playing=false;loadingAudio=false;wantsPlay=false;update();toast('Ce titre ne peut pas être lu sur SoundCloud. Essaie le suivant.')});},e)}
else{local=new Audio(t.url);local.preload='auto';local.volume=volume/100;try{ctx=new AudioContext();let n=ctx.createMediaElementSource(local);filters=[60,250,1000,4000,12000].map((f,i)=>{let b=ctx.createBiquadFilter();b.type='peaking';b.frequency.value=f;b.Q.value=1;b.gain.value=eq[i]||0;return b});for(let b of filters){n.connect(b);n=b}gain=ctx.createGain();n.connect(gain);gain.connect(ctx.destination);if(window.studioAnalyser)studioAnalyser(ctx,gain);if(overlap>0){gain.gain.setValueAtTime(0,ctx.currentTime);gain.gain.linearRampToValueAtTime(1,ctx.currentTime+overlap)}ctx.resume().catch(()=>{})}catch{}local.onloadedmetadata=()=>{if(e===epoch){duration=local.duration;update()}};local.onplaying=()=>{if(e===epoch){clearTimeout(audioWatchdog);loadingAudio=false;playing=true;wantsPlay=true;update()}};local.onwaiting=()=>{if(e===epoch&&wantsPlay){loadingAudio=true;update()}};local.onpause=()=>{if(e===epoch){playing=false;loadingAudio=false;wantsPlay=false;update()}};local.ontimeupdate=()=>{if(e===epoch){acceptPosition(local.currentTime);if(!seeking&&!seekPending&&fade>0&&gain&&duration>fade&&duration-position<=fade&&!fading){fading=true;act("transition","",{overlap:Math.max(.1,duration-position)});}}};local.onended=()=>{if(e===epoch)act('ended')};local.onerror=()=>{if(e===epoch){clearTimeout(audioWatchdog);playing=false;loadingAudio=false;wantsPlay=false;update();toast('Fichier audio indisponible')}};local.play().catch(()=>{if(e===epoch){loadingAudio=false;wantsPlay=false;update();toast('Appuie sur lecture pour démarrer')}}); }
if('mediaSession'in navigator){try{navigator.mediaSession.metadata=new MediaMetadata({title:t.title,artist:t.artist,artwork:t.art?[{src:t.art}]:[]});}catch{}}
update()}
let actionChain=Promise.resolve(),navBusy=false;
function act(action,id='',extra={}){let navigation=['play','next','prev','ended','transition'].includes(action);if(navigation&&navBusy)return Promise.resolve(false);if(navigation){navBusy=true;document.querySelectorAll('footer [data-action=next],footer [data-action=prev]').forEach(x=>x.disabled=true)}let work=async()=>{try{let r=await api('/api/action',{action,id,context,page,...extra});stateRevision++;state=r.state;stateUI();if(navigation){if(r.changed&&r.track)start(r.track,action==='transition'?(extra.overlap||0):0);else if(action==='ended'){playing=false;update()}else if(action==='next')toast('Aucun autre titre disponible dans cette sequence');else if(action==='prev'){if(track){$('seek').value=0;seekCommit()}else toast('Aucun titre precedent')}}if(window.studioUpcoming)studioUpcoming(r.upcoming||[]);if(navigation||['like','queue','repeat','shuffle','radio','autoplay'].includes(action)){refreshVisibleState();if(!navigation&&['queue','like'].includes(action)&&['liked','queue','library'].includes(page))await render();}else await render();return !!r.changed}catch(e){toast(e.message);return false}finally{if(navigation){navBusy=false;document.querySelectorAll('footer [data-action=next],footer [data-action=prev]').forEach(x=>x.disabled=false)}}};let result=actionChain.then(work,work);actionChain=result.catch(()=>{});return result}
function refreshVisibleState(){document.querySelectorAll('.track[data-id]').forEach(x=>x.classList.toggle('current',x.dataset.id===track?.id));document.querySelectorAll('button[data-action=like]').forEach(x=>{let yes=!!state.liked?.includes(x.dataset.id);x.textContent=yes?'♥':'♡';x.setAttribute('aria-pressed',String(yes))});}
function toggle(){if(!track){let id=state.current||state.queue?.[0]||state.liked?.[0]||state.history?.[0];if(id)act('play',id);else toast('Recherche un titre');return}if(local){if(local.paused&&!wantsPlay){wantsPlay=true;loadingAudio=true;update();ctx?.resume();local.play().catch(e=>{wantsPlay=false;loadingAudio=false;update();toast(e.message)})}else{wantsPlay=false;local.pause()}}else if(yt){playing?yt.pauseVideo():yt.playVideo()}else if(sc){if(playing||loadingAudio&&wantsPlay){wantsPlay=false;loadingAudio=false;sc.pause();update()}else{wantsPlay=true;loadingAudio=true;sc.play();update()}}else if(loadingAudio){wantsPlay=false;loadingAudio=false;update()}else if(track)start(track)}
$('toggle').onclick=toggle;
const seekBar=$('seek');
function seekCommit(){if(!track||!Number.isFinite(duration)||duration<=0){seeking=false;update();return}let target=Math.max(0,Math.min(duration,duration*Number(seekBar.value)/1000));seeking=false;seekPending={target};clearTimeout(seekTimer);try{if(local)local.currentTime=target;else if(yt&&typeof yt.seekTo==='function')yt.seekTo(target,true);else if(sc)sc.seekTo(Math.round(target*1000));else throw Error('Lecteur pas encore prêt');}catch(e){seekPending=null;toast(e.message)}seekTimer=setTimeout(()=>{if(seekPending){seekPending=null;update()}},4000);update()}
let seekPointer=null;
function seekPreview(e){let r=seekBar.getBoundingClientRect();seekBar.value=Math.round(Math.max(0,Math.min(1,(e.clientX-r.left)/r.width))*1000);update()}
seekBar.style.touchAction='none';
seekBar.addEventListener('pointerdown',e=>{if(e.button!==0||seekPointer!==null)return;e.preventDefault();seekBar.focus({preventScroll:true});seekPointer=e.pointerId;seeking=true;seekPending=null;clearTimeout(seekTimer);seekPreview(e)});
window.addEventListener('pointermove',e=>{if(seekPointer===e.pointerId&&e.buttons&1)seekPreview(e)},true);
window.addEventListener('pointerup',e=>{if(seekPointer!==e.pointerId)return;seekPreview(e);seekPointer=null;seekCommit()},true);
seekBar.addEventListener('pointercancel',()=>{seekPointer=null;seeking=false;update()});
window.addEventListener('blur',()=>{if(seekPointer!==null){seekPointer=null;seekCommit()}});
seekBar.addEventListener('input',()=>{if(seekPointer===null){seeking=true;update()}});
seekBar.addEventListener('change',()=>{if(seekPointer===null)seekCommit()});
$('volume').oninput=()=>{volume=Number($('volume').value);if(local)local.volume=volume/100;if(yt)yt.setVolume(volume);if(sc)sc.setVolume(volume)};
setInterval(()=>{if(yt&&typeof yt.getCurrentTime==='function'){try{duration=yt.getDuration()||duration;acceptPosition(yt.getCurrentTime()||0)}catch{}}else if(sc&&playing){const e=epoch,now=performance.now();if(positionRequest&&now-lastPositionRequest<1800)return;positionRequest++;let request=now;positionRequest=request;lastPositionRequest=now;try{sc.getPosition(ms=>{if(e===epoch&&request===positionRequest){positionRequest=0;if(Number.isFinite(ms))acceptPosition(ms/1000)}})}catch{positionRequest=0}}},800);
function setupEq(){let c=$('crossfade');if(c){c.value=fade;c.oninput=()=>{fade=Number(c.value);localStorage.setItem('unify-rust-fade',fade)}}let box=$('eq');if(!box)return;[60,250,1000,4000,12000].forEach((f,i)=>{let l=document.createElement('label');l.textContent=f+' Hz';let x=document.createElement('input');x.type='range';x.min=-12;x.max=12;x.value=eq[i]||0;x.oninput=()=>{eq[i]=Number(x.value);if(filters[i])filters[i].gain.value=eq[i];localStorage.setItem('unify-rust-eq',JSON.stringify(eq))};l.append(x);box.append(l)})}
let lyricDom=null,lyricData=null,lyricIndex=-2;
function paintLyrics(){let el=$('lyrictext');if(!el)return;let i=lyrics.findLastIndex(x=>x.time<=position);if(el!==lyricDom||lyrics!==lyricData){lyricDom=el;lyricData=lyrics;lyricIndex=-2;let f=document.createDocumentFragment();lyrics.forEach((x,n)=>{let line=document.createElement('div');line.textContent=x.text;line.dataset.line=n;f.append(line)});el.replaceChildren(f)}if(i!==lyricIndex){el.querySelector('.on')?.classList.remove('on');if(i>=0)el.querySelector('[data-line="'+i+'"]')?.classList.add('on');lyricIndex=i}}
document.addEventListener('click',async e=>{let b=e.target.closest('button');if(!b)return;try{if(b.dataset.page){render(b.dataset.page,'','all');return}if(b.dataset.action){let a=b.dataset.action;if(a==='track-menu'){showTrackMenu(b);return}if(a==='playlist-rename'){let name=prompt('Nouveau nom',state.playlists?.[b.dataset.id]?.name||'');if(name)act(a,b.dataset.id,{name});return}if(a==='delete-playlist'){if(confirm('Supprimer cette playlist ?')){await act(a,b.dataset.id);render('library','','all')}return}if(a==='playlist-remove'){act(a,b.dataset.id,{playlist:b.dataset.playlist});return}if(a==='playlist-add'){let p=Object.entries(state.playlists||{});if(!p.length){toast('Crée une playlist d’abord');return}let n=Number(prompt(p.map((x,i)=>(i+1)+'. '+x[1].name).join('\n')))-1;if(p[n])act(a,b.dataset.id,{playlist:p[n][0]});}else act(a,b.dataset.id);return}
switch(b.id){case 'newPlaylistInline':case 'newPlaylist':{let name=prompt('Nom de la playlist');if(name)act('new-playlist','',{name});break}
case 'link':{let url=prompt('Lien SoundCloud');if(url){await api('/api/link',{url});render('library','','all')}break}
case 'syncon':{let r=await api('/api/sync',{mode:'configure',folder:$("syncfolder").value});$("syncstatus").textContent=r.status;break} case 'syncpush':case 'syncpull':{if(confirm('Remplacer la bibliothèque '+(b.id==='syncpush'?'distante':'locale')+' ?')){let r=await api('/api/sync',{mode:b.id==='syncpush'?'push':'pull'});toast(r.status);render();}break} case 'fpsTest':testFrameCadence();break; case 'displayInfo':location.href='unify://display';break; case 'checkUpdate':location.href='unify://update';break; case 'export':{let data=await api('/api/export');window.androidExportString=JSON.stringify(data,null,2);location.href='unify://export';break}
case 'import':$('importfile').click();break;
case 'lyrics':{if(!track){toast('Choisis un titre');break}let t=track;let r=await api('/api/lyrics?'+new URLSearchParams({title:t.title,artist:t.artist,duration:Math.round(duration)}));if(track!==t)return;if(r.syncedLyrics){lyrics=r.syncedLyrics.split('\n').flatMap(line=>{let m=line.match(/^\[(\d+):(\d+(?:\.\d+)?)\](.*)$/);return m?[{time:Number(m[1])*60+Number(m[2]),text:m[3]}]:[]}).sort((a,b)=>a.time-b.time);paintLyrics()}else $('lyrictext').textContent=r.plainLyrics||'Paroles indisponibles';break}
}}catch(e){toast(e.message)}});
document.addEventListener('submit',e=>{if(e.target.id==='searchform'){e.preventDefault();let d=new FormData(e.target);render('search',String(d.get('q')),String(d.get('source')))}});
document.addEventListener('change',async e=>{try{if(e.target.id==='files'){for(let f of e.target.files){let r=await fetch('/api/upload?'+new URLSearchParams({name:f.name}),{method:'POST',body:f});let j=await r.json();if(!r.ok)throw Error(j.error)}render('offline','','all')}if(e.target.id==='importfile'){let l=JSON.parse(await e.target.files[0].text());if(confirm('Remplacer la bibliothèque actuelle ?')){await api('/api/import',l);render('library','','all')}}}catch(e){toast(e.message)}});
document.addEventListener('keydown',e=>{if(['INPUT','TEXTAREA','SELECT','BUTTON'].includes(e.target.tagName))return;if(e.code==='Space'){e.preventDefault();toggle()}if(e.code==='ArrowRight'&&e.ctrlKey)act('next');if(e.code==='ArrowLeft'&&e.ctrlKey)act('prev')});
if('mediaSession'in navigator){for(let [k,f] of [['play',()=>{if(!playing&&!wantsPlay)toggle()}],['pause',()=>{if(playing||wantsPlay)toggle()}],['nexttrack',()=>act('next')],['previoustrack',()=>act('prev')]])try{navigator.mediaSession.setActionHandler(k,f)}catch{}}
render();

async function showSync(){try{let r=await api("/api/sync");if($("syncfolder")){$("syncfolder").value=r.folder||"";$("syncstatus").textContent=r.status||"Désactivée"}}catch{}}
$("sourceLink").onclick=e=>{e.preventDefault();if(track&&track.source!=="local")location.href="unify://source?url="+encodeURIComponent(track.url)};setInterval(()=>{if(page==="settings")showSync()},10000);
function androidMediaSnapshot(){
 if(!track)return '';
 return JSON.stringify({id:track.id,title:track.title,artist:track.artist,art:track.art||'',source:track.source,playing:!!playing,loading:!!loadingAudio,position:Number(position)||0,duration:Number(duration)||0,liked:!!state.liked?.includes(track.id),queue:(typeof npRadioItems!=='undefined'?npRadioItems:[]).slice(0,30).map(t=>({id:t.id,title:t.title,artist:t.artist}))});
}
function androidMediaCommand(cmd,ms,id){
 if(cmd==='play'){if(!playing&&!wantsPlay)toggle()}
 else if(cmd==='pause'){if(playing||wantsPlay)toggle()}
 else if(cmd==='seek'&&duration>0){$('seek').value=Math.round(Math.max(0,Math.min(1,ms/1000/duration))*1000);seekCommit()}
 else if(['next','prev','shuffle','repeat'].includes(cmd))act(cmd)
 else if(cmd==='queue-play'&&id)act('play',id,{page:'radio-plan'})
 else if((cmd==='like-on'||cmd==='like-off')&&track){let liked=!!state.liked?.includes(track.id);if(liked!==(cmd==='like-on'))act('like',track.id)}
}

let cadenceRunning=false;
function testFrameCadence(){
 if(cadenceRunning)return;let rail=$('fpsTestTrack'),dot=$('fpsTestDot'),label=$('fpsResult'),button=$('fpsTest');if(!rail||!dot||!label||!button)return;
 cadenceRunning=true;rail.hidden=false;button.disabled=true;label.textContent='Mesure de la cadence WebView en cours…';
 let width=Math.max(0,rail.clientWidth-20),start=null,previous=null,intervals=[];
 function finish(message){cadenceRunning=false;if(button.isConnected){button.disabled=false;label.textContent=message}}
 function frame(now){
  if(document.hidden||!rail.isConnected){finish('Test interrompu');return}
  if(start===null){start=now;previous=now}
  let elapsed=now-start;dot.style.transform='translateX('+width*(.5-.5*Math.cos(elapsed/240))+ 'px)';
  if(elapsed>300&&previous!==null&&now>previous)intervals.push(now-previous);
  previous=now;
  if(elapsed<2600){requestAnimationFrame(frame);return}
  let sorted=intervals.slice().sort((a,b)=>a-b),mean=intervals.reduce((a,b)=>a+b,0)/Math.max(1,intervals.length),p95=sorted[Math.min(sorted.length-1,Math.floor(sorted.length*.95))];
  finish(intervals.length?'Cadence des callbacks : '+(1000/mean).toFixed(1)+' Hz · intervalle p95 : '+p95.toFixed(1)+' ms. Ce test ne mesure pas toutes les images réellement affichées.':'Mesure indisponible');
 }
 requestAnimationFrame(frame);
}

function closeTrackMenu(){$('menuSheet').hidden=true;$('menuCard').replaceChildren()}
function showTrackMenu(button){
 const id=button.dataset.id,row=button.closest('article'),title=row?.querySelector('.track b')?.textContent||'Morceau',artist=row?.querySelector('.track small')?.textContent||'';
 const card=$('menuCard');card.replaceChildren();
 const grip=document.createElement('div');grip.className='grip';const h=document.createElement('h3');h.textContent=title;const sub=document.createElement('p');sub.textContent=artist;card.append(grip,h,sub);
 const add=(label,fn)=>{const b=document.createElement('button');b.textContent=label;b.onclick=e=>{e.stopPropagation();fn()};card.append(b)};
 add('♡  '+(state.liked?.includes(id)?'Retirer des favoris':'Ajouter aux favoris'),()=>{closeTrackMenu();act('like',id)});
 add('＋  Ajouter à la file',()=>{closeTrackMenu();act('queue',id);toast('Ajouté à la file')});
 add('▤  Ajouter à une playlist',()=>{card.replaceChildren(grip,h,sub);let entries=Object.entries(state.playlists||{});if(!entries.length)add('Créer une playlist',()=>{closeTrackMenu();$('newPlaylist').click()});for(let [pid,p] of entries)add(p.name,()=>{closeTrackMenu();act('playlist-add',id,{playlist:pid})});add('Annuler',closeTrackMenu)});
 if(row?.querySelector('[data-action=playlist-remove]'))add('Retirer de cette playlist',()=>{closeTrackMenu();act('playlist-remove',id,{playlist:row.querySelector('[data-action=playlist-remove]').dataset.playlist})});
 if(row?.querySelector('[data-action=remove-queue]'))for(let [a,n] of [['queue-up','Monter dans la file'],['queue-down','Descendre dans la file'],['remove-queue','Retirer de la file']])add(n,()=>{closeTrackMenu();act(a,id)});
 add('Fermer',closeTrackMenu);$('menuSheet').hidden=false;
}
$('menuSheet').addEventListener('click',e=>{if(e.target===$('menuSheet'))closeTrackMenu()});
