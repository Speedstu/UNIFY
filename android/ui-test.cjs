// Real Chromium layout/interaction test with synthetic audio-provider events.
const { chromium }=require('playwright');
const fs=require('node:fs');const path=require('node:path');
const assert=require('node:assert/strict');
const root=path.join(__dirname,'rust','src');
const tracks=[{id:'sc:1',source:'sc',title:'Night Drive',artist:'Test artist',art:'https://unify.test/art.svg',url:'https://soundcloud.com/test/one',duration:180},{id:'sc:2',source:'sc',title:'Midnight City',artist:'Test artist',art:'https://unify.test/art.svg',url:'https://soundcloud.com/test/two',duration:220}];
let current=null,liked=[],queue=[],nav=[],index=-1,requests=0;
const state=()=>({current,tracks:Object.fromEntries(tracks.map(t=>[t.id,t])),liked,queue,playlists:{},history:nav.slice().reverse(),smart_session:true,shuffle:false,radio:true,repeat:0});
const row=t=>"<article><button class='track' data-action='play' data-id='"+t.id+"'><span class='cover'>♫</span><span><b>"+t.title+"</b><small>"+t.artist+"</small></span></button><button data-action='like' data-id='"+t.id+"'>♡</button><button data-action='track-menu' data-id='"+t.id+"'>⋯</button></article>";
const widget="window.SC={Widget:function(){let events={},time=0,active=false;const emit=(n,v)=>{if(events[n])events[n](v)};return {bind(n,f){events[n]=f;if(n==='READY')setTimeout(()=>emit(n),10)},play(){active=true;emit('PLAY')},pause(){active=false;emit('PAUSE')},getDuration(f){f(180000)},getPosition(f){if(active)time+=800;f(time)},setVolume(){},seekTo(n){time=n;emit('SEEK',{currentPosition:time})}}}};SC.Widget.Events=Object.fromEntries(['READY','PLAY','PAUSE','PLAY_PROGRESS','SEEK','FINISH','ERROR'].map(x=>[x,x]));";
(async()=>{let b=await chromium.launch({headless:true,args:['--no-sandbox']});try{
 let p=await b.newPage({viewport:{width:393,height:873},deviceScaleFactor:1,isMobile:true,hasTouch:true});let errors=[];p.on('pageerror',e=>errors.push(e.message));
 await p.route('**/*',async r=>{let u=new URL(r.request().url()),p=u.pathname;let json=x=>r.fulfill({json:x});
 if(u.hostname==='w.soundcloud.com'){if(p.endsWith('api.js'))return r.fulfill({contentType:'application/javascript',body:widget});return r.fulfill({contentType:'text/html',body:'<html></html>'})}
 if(u.hostname!=='unify.test')return r.abort();
 if(p==='/art.svg')return r.fulfill({contentType:'image/svg+xml',body:'<svg xmlns="http://www.w3.org/2000/svg" width="300" height="300"><rect width="300" height="300" fill="#343434"/><circle cx="150" cy="150" r="95" fill="#ddd"/></svg>'});
 if(p==='/')return r.fulfill({contentType:'text/html',body:fs.readFileSync(path.join(root,'shell.html'),'utf8')});
 if(p==='/bridge.js'||p==='/studio.js')return r.fulfill({contentType:'application/javascript',body:fs.readFileSync(path.join(root,p.slice(1)),'utf8')});
 if(p==='/api/page'){requests++;return json({state:state(),context:tracks.map(t=>t.id),html:'<h1>'+u.searchParams.get('page')+'</h1>'+tracks.map(row).join(''),playlists:''})}
 if(p==='/api/radio')return json({tracks:tracks.filter(t=>t.id!==current),mode:'test'});
 if(p==='/api/lyrics')return json({syncedLyrics:'[00:00.00]Test line one\n[00:30.00]Test line two',duration:180});
 if(p==='/api/action'){let a=r.request().postDataJSON();let changed=false;if(a.action==='play'){current=a.id;nav.splice(index+1);nav.push(current);index=nav.length-1;changed=true}else if(a.action==='next'){if(index+1<nav.length)current=nav[++index];else{current=tracks.find(t=>t.id!==current).id;nav.push(current);index++}changed=true}else if(a.action==='prev'&&index>0){current=nav[--index];changed=true}else if(a.action==='like'){liked=liked.includes(a.id)?liked.filter(x=>x!==a.id):[...liked,a.id]}else if(a.action==='queue'){queue.push(a.id)}return json({state:state(),track:tracks.find(t=>t.id===current),changed,upcoming:tracks.filter(t=>t.id!==current)})}
 return json({});
 });
 await p.goto('https://unify.test');await p.locator('.track').first().waitFor();
 let n=requests;await p.locator('.track').first().click();await p.waitForFunction(()=>playing===true);
 assert.equal(requests,n,'play must not rebuild page');
 assert.equal(await p.locator('#title').textContent(),'Night Drive');
 await p.locator('#nowOpen').click();await p.locator('#np').waitFor();assert.equal(await p.locator('#bottomNav button').count(),3);await p.waitForFunction(()=>playerGhost===null);
 await p.waitForFunction(()=>npLyrics.length===2);
 await p.waitForFunction(()=>document.getElementById('np').getAnimations().every(a=>a.playState!=='running'));
 let geometry=await p.evaluate(()=>{let f=document.querySelector('footer').getBoundingClientRect(),v=document.querySelector('#np').getBoundingClientRect(),c=document.querySelector('.controls').getBoundingClientRect();return {footer:f.bottom,view:v.bottom,footerTop:f.top,controls:c.bottom,viewport:innerHeight,width:document.documentElement.scrollWidth,inner:innerWidth}});
 assert.ok(geometry.footer<=geometry.viewport+1&&geometry.view<=geometry.footerTop+1&&geometry.controls<=geometry.footer+1&&geometry.width<=geometry.inner+1,JSON.stringify(geometry));
 await p.locator('#seek').evaluate(el=>{el.value=500;seekCommit()});await p.waitForFunction(()=>position>=89&&position<110);await p.waitForFunction(()=>npLast===1);
 await p.locator('footer [data-action=next]').click();await p.waitForFunction(()=>track.id==='sc:2'&&playing);
 await p.locator('footer [data-action=prev]').click();await p.waitForFunction(()=>track.id==='sc:1'&&playing);
 await p.locator('#toggle').click();await p.waitForFunction(()=>!playing);
 await p.locator('#toggle').click();await p.waitForFunction(()=>playing);
 await p.screenshot({path:'ci-ui-player.png'});await p.locator('#npClose').click();await p.waitForFunction(()=>playerGhost===null);
 await p.locator('[data-action=track-menu]').first().click();await p.locator('#menuSheet').waitFor();await p.getByRole('button',{name:'Ajouter aux favoris'}).click();await p.locator('#menuSheet').waitFor({state:'hidden'});await p.waitForFunction(()=>state.liked.includes('sc:1'));
 await p.screenshot({path:'ci-ui-home.png'});
 await p.setViewportSize({width:320,height:640});assert.ok(await p.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'narrow viewport overflow');
 assert.deepEqual(errors,[]);console.log('PASS: load, play without rerender, full player geometry, seek, lyric timing, next/previous, pause/resume, action sheet, narrow screen, no page exceptions');
 }finally{await b.close()}})().catch(e=>{console.error(e);process.exit(1)});
