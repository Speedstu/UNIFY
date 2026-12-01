'use strict';
let npLyricOffset=0,npLyricRate=1,npLyricReference=0,npLyricEstimated=false,npLyricAutoRate=true,npLyricSettings={},npTab='lyrics',npLyrics=[],npPlain='',npLoaded='',npLoading=false,npLast=-2,npRequest=0,npRadioItems=[],npRadioSeed='',npAnalyser=null,npBins=null,npLastRadio='';
function studioState(){let on=!!(state.radio||state.smart_session||state.shuffle);for(let id of ['radioBtn','npRadio'])$(id)?.classList.toggle('on',on);$('npRadio').textContent=on?'✦ Radio active':'✦ Radio';$('npLike').textContent=track&&state.liked?.includes(track.id)?'♥':'♡';$('npLike').setAttribute('aria-label',track&&state.liked?.includes(track.id)?'Retirer des favoris':'Ajouter aux favoris');$('npLike').classList.toggle('on',!!track&&state.liked?.includes(track.id));}
function studioRender(){document.querySelectorAll('.track.current').forEach(x=>{if(x.dataset.id!==track?.id)x.classList.remove('current')});if(track)document.querySelectorAll('.track[data-id]').forEach(x=>{if(x.dataset.id===track.id&&!x.classList.contains('current'))x.classList.add('current')});if(!$('np').hidden&&npTab==='queue')drawQueue();}
function studioTrack(t){npLyricOffset=0;npLyricRate=1;npLyricReference=0;npLyricEstimated=false;npLyricAutoRate=true;npAnalyser=null;npBins=null;npLyrics=[];npPlain='';npLoaded='';npLoading=false;npLast=-2;npRequest++;npRadioItems=[];npRadioSeed='';if(!t){$('np').hidden=true;document.body.classList.remove('np-open');return}if(t.art?.startsWith('https://')){let art=t.art.includes('.sndcdn.com/')?t.art.replace('-large.','-t500x500.'):t.art;$('npArt').onerror=()=>{if($('npArt').src!==t.art)$('npArt').src=t.art;else $('npArt').removeAttribute('src')};$('npArt').src=art;}else $('npArt').removeAttribute('src');$('npTitle').textContent=t.title;$('npSource').hidden=t.source==='local';$('npArtist').textContent=t.artist+' · '+(t.source==='sc'?'SoundCloud':'Audio local');studioState();studioRender();if(!$('np').hidden){selectNp('lyrics');loadNpLyrics()}if(state.radio||state.smart_session||state.shuffle||state.autoplay)prefetchRadio();}
function studioAnalyser(c,g){try{npAnalyser=c.createAnalyser();npAnalyser.fftSize=256;npAnalyser.smoothingTimeConstant=.82;g.connect(npAnalyser);npBins=new Uint8Array(npAnalyser.frequencyBinCount)}catch{}}
let playerMotion=0,playerGhost=null,playerAnimations=[];
function cancelPlayerMotion(){playerMotion++;for(const a of playerAnimations)a.cancel();playerAnimations=[];playerGhost?.remove();playerGhost=null;$('npArt').style.visibility='';$('art').style.visibility=''}
function animatePlayer(open){
 cancelPlayerMotion();let token=playerMotion,np=$('np'),from=(open?$('art'):$('npArt')),rect=from.getBoundingClientRect(),src=from.getAttribute('src'),reduce=matchMedia('(prefers-reduced-motion: reduce)').matches;
 if(open){np.hidden=false;document.body.classList.add('np-open');np.scrollTop=0;selectNp('lyrics');loadNpLyrics()}else{document.body.classList.remove('np-open');np.hidden=true}
 if(window.paintTransport)paintTransport();
 if(reduce||!Element.prototype.animate)return;
 let to=open?$('npArt'):$('art'),end=to.getBoundingClientRect();
 let panel=open?np:$('view');
 playerAnimations.push(panel.animate(open?[{opacity:.55,transform:'translateY(22px) scale(.98)'},{opacity:1,transform:'none'}]:[{opacity:.8,transform:'scale(.985)'},{opacity:1,transform:'none'}],{duration:open?420:280,easing:'cubic-bezier(.16,1,.3,1)'}));
 if(!src||rect.width<1||end.width<1)return;
 let clone=document.createElement('img');clone.src=src;clone.alt='';Object.assign(clone.style,{position:'fixed',left:end.left+'px',top:end.top+'px',width:end.width+'px',height:end.height+'px',objectFit:'cover',borderRadius:open?'24px':'12px',zIndex:'30',pointerEvents:'none',transformOrigin:'top left'});document.body.append(clone);playerGhost=clone;to.style.visibility='hidden';
 let dx=rect.left-end.left,dy=rect.top-end.top,sx=rect.width/end.width,sy=rect.height/end.height;
 let anim=clone.animate([{transform:'translate('+dx+'px,'+dy+'px) scale('+sx+','+sy+')',opacity:.98},{transform:'translate(0,0) scale(1)',opacity:1}],{duration:open?460:360,easing:'cubic-bezier(.18,.85,.23,1)',fill:'forwards'});playerAnimations.push(anim);anim.finished.catch(()=>{}).then(()=>{if(token===playerMotion){clone.remove();playerGhost=null;to.style.visibility='';playerAnimations=[]}});
}
function openNp(){if(!track){toast('Choisis un morceau');return}animatePlayer($('np').hidden)}
function closeNp(){if(!$('np').hidden)animatePlayer(false)}
function selectNp(tab){npTab=tab;for(const x of document.querySelectorAll('[data-nptab]'))x.classList.toggle('selected',x.dataset.nptab===tab);for(const [id,t] of [['npLyrics','lyrics'],['npVisual','visual'],['npQueue','queue']])$(id).hidden=tab!==t;if(tab==='lyrics'&&track){if(npLoaded===track.id){drawNpLyrics();if(!npLyrics.length&&!npPlain)selectNp('visual')}else loadNpLyrics()}if(tab==='queue'){drawQueue();prefetchRadio()}}
function lyricVariants(t){let clean=t.title.replace(/\s*[\[(][^\])]*(?:official|audio|video|lyrics|sped up|slowed|bass boosted|remix|nightcore)[^\])]*[\])]/gi,'').replace(/\s+(?:sped up|slowed|bass boosted|official video)\s*$/i,'').trim();let v=[[t.title,t.artist]];if(clean!==t.title)v.push([clean,t.artist]);if(clean.includes(' - ')){let [a,...b]=clean.split(' - ');if(b.length)v.push([b.join(' - '),a])}return v}
async function loadNpLyrics(){if(!track||npLoading||npLoaded===track.id)return;let t=track,n=++npRequest;npLoading=true;$('npLyrics').textContent='Recherche des paroles…';let data;for(let [title,artist] of lyricVariants(t)){try{data=await api('/api/lyrics?'+new URLSearchParams({title,artist,duration:Math.round(t.duration||duration||0)}));if(data?.syncedLyrics)break;}catch{}if(n!==npRequest)return}
if(n!==npRequest)return;npLoading=false;npLoaded=t.id;npLyricReference=Number(data?.duration)||0;restoreLyricTiming(t);if(data?.syncedLyrics){npLyrics=data.syncedLyrics.split('\n').flatMap(line=>{let m=line.match(/^\[(\d+):(\d+(?:\.\d+)?)\](.*)$/);return m?[{time:Number(m[1])*60+Number(m[2]),text:m[3]}]:[]}).sort((a,b)=>a.time-b.time)}npPlain=data?.plainLyrics||'';drawNpLyrics();if(!npLyrics.length&&!npPlain&&npTab==='lyrics'&&!$('np').hidden)selectNp('visual')}
function drawNpLyrics(){let el=$('npLyrics');el.replaceChildren();npLast=-2;if(npLyrics.length){npLyrics.forEach((line,i)=>{let d=document.createElement('div');d.className='lyline';d.textContent=line.text||'♪';d.dataset.i=i;d.onclick=()=>{if(duration>0){$('seek').value=Math.round(Math.max(0,Math.min(duration,(line.time-npLyricOffset)/npLyricRate))/duration*1000);seekCommit()}};d.oncontextmenu=e=>{e.preventDefault();npLyricOffset=line.time-position*npLyricRate;saveLyricTiming();refreshLyricTiming()};el.append(d)});addLyricControls(el);studioTick()}else if(npPlain){let d=document.createElement('div');d.className='plainline';d.textContent=npPlain;el.append(d)}else{el.textContent='Aucune parole trouvée pour ce morceau.';let b=document.createElement('button');b.textContent='Ouvrir le visualiseur';b.onclick=()=>selectNp('visual');el.append(document.createElement('br'),b)}}
function studioTick(){if(document.hidden||$('np').hidden||npTab!=='lyrics'||!npLyrics.length)return;if(npLyricAutoRate)deriveLyricRate();let i=npLyrics.findLastIndex(l=>l.time<=position*npLyricRate+npLyricOffset+.15);if(i===npLast)return;npLast=i;let el=$('npLyrics');el.querySelector('.active')?.classList.remove('active');let row=el.querySelector('[data-i="'+i+'"]');if(row){row.classList.add('active');let box=el.getBoundingClientRect(),line=row.getBoundingClientRect();el.scrollTo({top:Math.max(0,el.scrollTop+line.top-box.top-el.clientHeight*.35),behavior:'smooth'})}}
async function prefetchRadio(force=false){if(!track)return;let seed=state.radio_seed||track.id;if(npRadioSeed===seed&&!force&&npRadioItems.length)return;npRadioSeed=seed;try{let r=await api('/api/radio');if(npRadioSeed!==seed)return;npRadioItems=r.tracks||[];npLastRadio=r.mode||'';if(npTab==='queue')drawQueue()}catch{if(npRadioSeed===seed)npRadioSeed=''}}
function drawQueue(){let el=$('npQueue');el.replaceChildren();let addLabel=x=>{let d=document.createElement('div');d.className='npsectionlabel';d.textContent=x;el.append(d)};let add=(t,isQueue=false)=>{let b=document.createElement('button');b.className='npqueueitem';let im=document.createElement('img');if(t.art?.startsWith('https://'))im.src=t.art;else im.style.visibility='hidden';let sp=document.createElement('span'),title=document.createElement('b'),artist=document.createElement('small');title.textContent=t.title;artist.textContent=t.artist;sp.append(title,artist);b.append(im,sp);b.onclick=()=>act('play',t.id,isQueue?{page:'queue',context:state.queue||[]}:{page:'radio-plan'});el.append(b)};let list=(state.queue||[]).map(id=>state.tracks?.[id]).filter(Boolean);addLabel('ORDRE DE LECTURE');let manualIds=new Set(list.map(t=>t.id));let shown=npRadioItems.length?npRadioItems:list;if(!shown.length){let d=document.createElement('p');d.className='muted';d.textContent=track?.source==='local'?'Radio indisponible pour les fichiers locaux.':npRadioSeed?'Recherche de suggestions…':'Aucune suggestion disponible.';el.append(d)}else shown.slice(0,25).forEach(t=>add(t,manualIds.has(t.id)))}
async function toggleRadio(forceOn=false){if(!track){let id=state.history?.[0]||state.liked?.[0];if(!id){toast('Choisis un titre pour démarrer la radio');render('search','','all');return}await act('play',id)}if(!forceOn||!(state.radio||state.smart_session||state.shuffle))await act('radio');studioState();if(state.radio||state.smart_session||state.shuffle){toast('Radio intelligente activée');prefetchRadio(true)}else toast('Radio désactivée')}
$('nowOpen').addEventListener('click',e=>{if(!e.target.closest('a'))openNp()});$('nowOpen').addEventListener('keydown',e=>{if(e.key==='Enter'||e.key===' '){e.preventDefault();e.stopPropagation();openNp()}});$('nowExpand').onclick=openNp;document.querySelector('footer').addEventListener('click',e=>{if(!e.target.closest('button,input,a,.now,.timeline'))openNp()});$('npClose').onclick=closeNp;$('radioBtn').onclick=()=>toggleRadio();$('npRadio').onclick=()=>toggleRadio();$('npLike').onclick=()=>track&&act('like',track.id);$('npAdd').onclick=()=>{if(track){act('queue',track.id);toast('Ajouté à la file')}};document.querySelectorAll('[data-nptab]').forEach(b=>b.onclick=()=>selectNp(b.dataset.nptab));document.addEventListener('click',e=>{if(e.target.closest('#homeRadio'))toggleRadio(true);if(e.target.closest('aside button[data-page],#bottomNav button[data-page]'))closeNp();if(e.target.closest('#shuffle'))setTimeout(()=>{if(state.shuffle)prefetchRadio(true)},600)});document.addEventListener('keydown',e=>{if(e.key==='Escape')closeNp()});
$('quickSearch').addEventListener('submit',e=>{e.preventDefault();let val=$('quickInput').value.trim();if(val){closeNp();render('search',val,'all')}});
let visFrame=0,visLast=0,visRaf=0;
function visualFrame(now){visRaf=0;if(!playing||document.hidden||$('np').hidden||npTab!=='visual')return;let delta=now-visLast;if(delta>=33){visLast=now;visFrame+=Math.min(.1,delta/1000)*1.3;let t=visFrame,W=54,H=20,chars=' .:-=+*#%@',out=[];let real=!!npAnalyser&&track?.source==='local';if(real)npAnalyser.getByteFrequencyData(npBins);setText('visMode',real?'LIVE FFT':'AMBIENCE');setText('visLabel',real?'Spectre audio réel · FFT 256':'Animation d’ambiance · non réactive au signal distant');for(let y=0;y<H;y++){let row='';for(let x=0;x<W;x++){let u=(x-W/2)/(W/2),v=(y-H/2)/(H/2);let a=real?(npBins[Math.floor(x/W*Math.min(72,npBins.length))]||0)/255:(.28+.18*Math.sin(t*1.1+x*.28)+.15*Math.sin(t*.6-x*.12));let ring=Math.abs(Math.sqrt(u*u+(v*.92)**2)-(.53+.09*Math.sin(t*1.3+u*5)));let ribbon=Math.abs(v-(.35*Math.sin(u*6+t)+.17*Math.sin(u*12-t*.7)));let power=Math.max(0,1-ring*13)*.75+Math.max(0,1-ribbon*9)*(.45+a*.5);if(Math.abs(v)<a*.75&&Math.abs(u)<.88&&x%3===0)power+=.28;row+=chars[Math.min(chars.length-1,Math.floor(power*(chars.length-1)))]}out.push(row)}$('ascii').textContent=out.join('\n')}visRaf=requestAnimationFrame(visualFrame)}
function ensureVisual(){if(!visRaf&&!document.hidden&&!$('np').hidden&&npTab==='visual'&&playing){visLast=performance.now();visRaf=requestAnimationFrame(visualFrame)}}
setInterval(()=>{if(!playing||document.hidden||$('np').hidden||npTab!=='visual'){if(visRaf)cancelAnimationFrame(visRaf);visRaf=0;return}ensureVisual()},250);
document.addEventListener('visibilitychange',()=>{if(document.hidden&&visRaf){cancelAnimationFrame(visRaf);visRaf=0;}else ensureVisual()});


const icons={
 shuffle:'<path d="M3 5h2c5 0 7 14 12 14h4M17 15l4 4-4 4M3 19h2c2 0 3-2 5-5m3-4c1-3 3-5 5-5h3m-4-4 4 4-4 4"/>',
 prev:'<path d="M5 5v14"/><path d="m19 5-12 7 12 7z" fill="currentColor" stroke="none"/>',
 next:'<path d="M19 5v14"/><path d="m5 5 12 7-12 7z" fill="currentColor" stroke="none"/>',
 play:'<path d="m8 4 13 8L8 20z" fill="currentColor" stroke="none"/>',
 pause:'<path d="M8 5v14M16 5v14" stroke-width="4"/>',
 repeat:'<path d="m17 2 4 4-4 4M3 11V8a2 2 0 0 1 2-2h16M7 22l-4-4 4-4m14-1v3a2 2 0 0 1-2 2H3"/>',
 repeat1:'<path d="m17 2 4 4-4 4M3 11V8a2 2 0 0 1 2-2h16M7 22l-4-4 4-4m14-1v3a2 2 0 0 1-2 2H3"/><path d="m11 10 2-1v6" stroke-width="1.5"/>',
 radio:'<circle cx="12" cy="12" r="2" fill="currentColor"/><path d="M8 8a6 6 0 0 0 0 8m8-8a6 6 0 0 1 0 8M5 5a10 10 0 0 0 0 14M19 5a10 10 0 0 1 0 14"/>',
 up:'<path d="m6 15 6-6 6 6"/>',down:'<path d="m6 9 6 6 6-6"/>',
 volume:'<path d="M3 9h4l5-4v14l-5-4H3zM16 9a4 4 0 0 1 0 6m3-9a8 8 0 0 1 0 12"/>'
};
function iconSet(el,name,label){if(!el)return;if(el.dataset.icon!==name){el.innerHTML='<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">'+icons[name]+'</svg>';el.dataset.icon=name}if(label){el.setAttribute('aria-label',label);el.title=label}}
function paintTransport(){iconSet($('shuffle'),'shuffle','Lecture aleatoire intelligente');iconSet(document.querySelector('footer [data-action=prev]'),'prev','Morceau precedent');iconSet($('toggle'),playing?'pause':'play',playing?'Pause':'Lecture');iconSet(document.querySelector('footer [data-action=next]'),'next','Morceau suivant');iconSet($('repeat'),state.repeat===2?'repeat1':'repeat',state.repeat===2?'Repeter ce titre':state.repeat===1?'Repeter la file':'Repetition desactivee');iconSet($('radioBtn'),'radio','Radio intelligente');iconSet($('nowExpand'),$('np').hidden?'up':'down','En cours de lecture');iconSet($('npClose'),'down','Reduire le lecteur');iconSet(document.querySelector('footer .volume>span:not(#clock)'),'volume','Volume');$('shuffle').setAttribute('aria-pressed',String(!!state.shuffle));$('radioBtn').setAttribute('aria-pressed',String(!!(state.radio||state.smart_session||state.shuffle)));}
function studioUpcoming(items){npRadioItems=items;if(npTab==='queue'&&!$('np').hidden)drawQueue();}
paintTransport();

function deriveLyricRate(){
 let d=duration||track?.duration||0,ref=npLyricReference;
 npLyricEstimated=ref>0&&d>0&&Math.abs(ref-d)>4;
 // For a full-length edited song, estimate tempo from duration. A short excerpt
 // cannot be mapped to the original by scaling its entire timeline.
 npLyricRate=npLyricEstimated&&d/ref>=.67&&d/ref<=1.5&&/sped|speed|slow|nightcore/i.test(track?.title||'')?ref/d:1;
}
function restoreLyricTiming(t){
 try{npLyricSettings=JSON.parse(localStorage.getItem('unify-lyric-timing-v1')||'{}')}catch{npLyricSettings={}}
 deriveLyricRate();let v=npLyricSettings[t.id];
 if(v){npLyricOffset=Number(v.offset)||0;npLyricAutoRate=v.auto!==false;if(!npLyricAutoRate)npLyricRate=Math.max(.4,Math.min(2.5,Number(v.rate)||1))}
}
function saveLyricTiming(){if(!track)return;npLyricSettings[track.id]={offset:npLyricOffset,rate:npLyricRate,auto:npLyricAutoRate};try{localStorage.setItem('unify-lyric-timing-v1',JSON.stringify(npLyricSettings))}catch{}}
function refreshLyricTiming(){let status=$('lyricTimingStatus');if(status)status.textContent=(npLyricEstimated?'Version modifiee / extrait : timing estime. ':'')+'Decalage '+(npLyricOffset>=0?'+':'')+npLyricOffset.toFixed(1)+' s · vitesse '+npLyricRate.toFixed(2)+'x';npLast=-2;studioTick()}
function addLyricControls(el){
 let bar=document.createElement('div');bar.className='lyricTiming';let status=document.createElement('small');status.id='lyricTimingStatus';bar.append(status);
 let controls=document.createElement('div');let button=(label,title,fn)=>{let b=document.createElement('button');b.textContent=label;b.title=title;b.onclick=fn;controls.append(b)};
 button('− 0,5 s','Retarder les paroles',()=>{npLyricOffset-=.5;saveLyricTiming();refreshLyricTiming()});
 button('+ 0,5 s','Avancer les paroles',()=>{npLyricOffset+=.5;saveLyricTiming();refreshLyricTiming()});
 button('− vitesse','Ralentir les paroles',()=>{npLyricAutoRate=false;npLyricRate=Math.max(.4,npLyricRate-.05);saveLyricTiming();refreshLyricTiming()});
 button('+ vitesse','Accelerer les paroles',()=>{npLyricAutoRate=false;npLyricRate=Math.min(2.5,npLyricRate+.05);saveLyricTiming();refreshLyricTiming()});
 button('Reset','Reinitialiser le timing',()=>{npLyricOffset=0;npLyricAutoRate=true;deriveLyricRate();saveLyricTiming();refreshLyricTiming()});
 bar.append(controls);let help=document.createElement('small');help.textContent='Appui long sur une ligne : la synchroniser avec la lecture actuelle.';bar.append(help);el.prepend(bar);refreshLyricTiming();
}

$('drawerToggle').onclick=()=>document.body.classList.toggle('drawer-open');
$('drawerShade').onclick=()=>document.body.classList.remove('drawer-open');
document.querySelector('aside').addEventListener('click',e=>{if(e.target.closest('button'))document.body.classList.remove('drawer-open')});
document.querySelector('#np').addEventListener('contextmenu',e=>{if(e.target.closest('.lyline'))e.preventDefault()});

$('npSource').onclick=()=>{if(track&&track.source!=='local')location.href='unify://source?url='+encodeURIComponent(track.url)};
let lyricHold=null,lyricHoldFired=false,holdX=0,holdY=0;
$('npLyrics').addEventListener('pointerdown',e=>{let row=e.target.closest('.lyline');if(!row||e.pointerType!=='touch')return;holdX=e.clientX;holdY=e.clientY;lyricHoldFired=false;clearTimeout(lyricHold);lyricHold=setTimeout(()=>{let line=npLyrics[Number(row.dataset.i)];if(line){lyricHoldFired=true;npLyricOffset=line.time-position*npLyricRate;saveLyricTiming();refreshLyricTiming();toast('Paroles synchronisées')}},600)});
$('npLyrics').addEventListener('pointermove',e=>{if(Math.abs(e.clientX-holdX)+Math.abs(e.clientY-holdY)>12)clearTimeout(lyricHold)});
for(let name of ['pointerup','pointercancel'])$('npLyrics').addEventListener(name,()=>clearTimeout(lyricHold));
$('npLyrics').addEventListener('click',e=>{if(lyricHoldFired){e.preventDefault();e.stopImmediatePropagation();lyricHoldFired=false}},true);

$('npMore').onclick=()=>showTrackMenu(null,track);
