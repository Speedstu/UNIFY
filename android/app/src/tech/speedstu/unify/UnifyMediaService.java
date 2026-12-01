package tech.speedstu.unify;

import android.app.*;
import android.content.*;
import android.content.pm.ApplicationInfo;
import android.graphics.*;
import android.media.MediaMetadata;
import android.media.Rating;
import android.media.browse.MediaBrowser;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.*;
import android.service.media.MediaBrowserService;
import org.json.*;
import java.util.*;
import java.net.*;
import java.io.*;
import java.lang.ref.WeakReference;

public final class UnifyMediaService extends MediaBrowserService {
    private static UnifyMediaService instance;
    private static WeakReference<MainActivity> activity=new WeakReference<>(null);
    private static final String CHANNEL="unify_music";
    private static final int NOTICE=601;
    private static final String VIVO_SUPPORT="vivomusicmix.media.metadata.support_event";
    private static final String VIVO_QUEUE="vivomusicmix_current_list";
    private static final long VIVO_BASIC=1L|2L|4L|64L|128L|256L;
    private static final String VIVO_MODE="vivomusicmix.media.metadata.LOOP_MODE";
    private static final String VIVO_MODE_ACTION="vivomusicmix.media.action.PLAY_MODE";
    private static final long VIVO_SEEK=1L<<4;
    private long lastNotificationAt=0;
    private MediaSession session;
    private String currentId="", artworkUrl="", source="";
    private Bitmap art;
    private boolean foreground=false;
    private static JSONObject pendingSnapshot;
    private long lastStateAt=0,lastPositionMs=0;
    private int lastPlaybackState=-1;
    private BroadcastReceiver noisyReceiver;
    private final android.util.LruCache<String,Bitmap> artCache=new android.util.LruCache<String,Bitmap>(6*1024*1024){@Override protected int sizeOf(String k,Bitmap b){return b.getByteCount();}};
    private JSONObject last;
    private PendingIntent open;
    private final Handler handler=new Handler(Looper.getMainLooper());
    private static final java.util.concurrent.ExecutorService artworkExecutor=java.util.concurrent.Executors.newSingleThreadExecutor();
    private final LinkedHashMap<Long,String> queueIds=new LinkedHashMap<>();
    static void attach(MainActivity a){activity=new WeakReference<>(a);}
    static void detach(MainActivity a){if(activity.get()==a)activity.clear();}
    static void update(MainActivity a,JSONObject data){
        if(data==null||data.optString("id").isEmpty())return;
        if(instance==null){pendingSnapshot=data;if(a.isVisibleForMedia()){try{a.startService(new Intent(a,UnifyMediaService.class));}catch(Exception ignored){}}return;}
        instance.publish(data);
    }
    private void command(String cmd, long position, String id){
        MainActivity a=activity.get();
        if(a!=null)a.mediaCommand(cmd,position,id);
    }
    @Override public void onCreate(){
        super.onCreate();instance=this;
        NotificationManager nm=getSystemService(NotificationManager.class);
        if(Build.VERSION.SDK_INT>=26)nm.createNotificationChannel(new NotificationChannel(CHANNEL,"UNIFY · Lecture musicale",NotificationManager.IMPORTANCE_LOW));
        open=PendingIntent.getActivity(this,0,new Intent(this,MainActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP|Intent.FLAG_ACTIVITY_CLEAR_TOP),PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_UPDATE_CURRENT);
        session=new MediaSession(this,"UNIFY");
        session.setSessionActivity(open);
        session.setFlags(MediaSession.FLAG_HANDLES_MEDIA_BUTTONS|MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS);
        session.setRatingType(Rating.RATING_HEART);
        session.setPlaybackToLocal(new android.media.AudioAttributes.Builder().setUsage(android.media.AudioAttributes.USAGE_MEDIA).setContentType(android.media.AudioAttributes.CONTENT_TYPE_MUSIC).build());
        session.setCallback(new MediaSession.Callback(){
            @Override public void onPlay(){command("play",0,null);}
            @Override public void onPause(){command("pause",0,null);}
            @Override public void onStop(){command("pause",0,null);}
            @Override public void onSkipToNext(){command("next",0,null);}
            @Override public void onSkipToPrevious(){command("prev",0,null);}
            @Override public void onSeekTo(long p){command("seek",p,null);}
            @Override public void onSetRating(Rating rating){if(rating!=null&&rating.isRated())command(rating.hasHeart()?"like-on":"like-off",0,null);}
            @Override public void onSkipToQueueItem(long id){String item=queueIds.get(id);if(item!=null)command("queue-play",0,item);}
            @Override public void onPlayFromMediaId(String id,Bundle e){if(queueIds.containsValue(id))command("queue-play",0,id);}
            @Override public void onCustomAction(String action,Bundle e){if("unify.shuffle".equals(action))command("shuffle",0,null);else if("unify.repeat".equals(action))command("repeat",0,null);else if(VIVO_MODE_ACTION.equals(action)&&e!=null){int mode=e.getInt(VIVO_MODE,0);if(mode>=1&&mode<=3)command("mode",mode,null);}}
        },handler);
        setSessionToken(session.getSessionToken());
        noisyReceiver=new BroadcastReceiver(){@Override public void onReceive(Context c,Intent i){if(android.media.AudioManager.ACTION_AUDIO_BECOMING_NOISY.equals(i.getAction()))command("pause",0,null);}};
        IntentFilter noisy=new IntentFilter(android.media.AudioManager.ACTION_AUDIO_BECOMING_NOISY);
        if(Build.VERSION.SDK_INT>=33)registerReceiver(noisyReceiver,noisy,Context.RECEIVER_NOT_EXPORTED);else registerReceiver(noisyReceiver,noisy);
        if(pendingSnapshot!=null){JSONObject d=pendingSnapshot;pendingSnapshot=null;publish(d);}
    }
    @Override public int onStartCommand(Intent intent,int flags,int id){
        // All notification commands use the private receiver below.
        return START_NOT_STICKY;
    }
    private boolean trusted(String pkg,int uid){
        if(uid==android.os.Process.myUid()||uid==1000)return true;
        try{
            String[] pkgs=getPackageManager().getPackagesForUid(uid);
            if(pkgs==null||!Arrays.asList(pkgs).contains(pkg))return false;
            ApplicationInfo info=getPackageManager().getApplicationInfo(pkg,0);
            return (info.flags&(ApplicationInfo.FLAG_SYSTEM|ApplicationInfo.FLAG_UPDATED_SYSTEM_APP))!=0;
        }catch(Exception e){return false;}
    }
    @Override public BrowserRoot onGetRoot(String client,int uid,Bundle hints){return trusted(client,uid)?new BrowserRoot("com.vivo.musicwidgetmix".equals(client)?"origin_island_music_card":"unify.queue",null):null;}
    @Override public void onLoadChildren(String parent,Result<List<MediaBrowser.MediaItem>> result){
        ArrayList<MediaBrowser.MediaItem> items=new ArrayList<>();
        if(("unify.queue".equals(parent)||VIVO_QUEUE.equals(parent))&&session.getController().getQueue()!=null){
            List<MediaSession.QueueItem> queue=session.getController().getQueue();
            for(int i=0;i<queue.size();i++){android.media.MediaDescription description=queue.get(i).getDescription();if(VIVO_QUEUE.equals(parent)&&i==queue.size()-1){Bundle extras=new Bundle();extras.putBoolean("vivomusicmix_key_has_more",false);extras.putInt("vivomusicmix_key_media_page",1);description=new android.media.MediaDescription.Builder().setMediaId(description.getMediaId()).setTitle(description.getTitle()).setSubtitle(description.getSubtitle()).setExtras(extras).build();}items.add(new MediaBrowser.MediaItem(description,MediaBrowser.MediaItem.FLAG_PLAYABLE));}
        }
        result.sendResult(items);
    }
    private long position(JSONObject d){return Math.max(0,Math.round(d.optDouble("position",0)*1000));}
    private long duration(JSONObject d){return Math.max(0,Math.round(d.optDouble("duration",0)*1000));}
    private String queueHash="";
    private void publish(JSONObject d){
        if(session==null)return;
        String id=d.optString("id"),url=d.optString("art");
        boolean change=!id.equals(currentId), metadataChange=change||last==null||duration(d)!=duration(last)||d.optBoolean("liked")!=last.optBoolean("liked")||d.optBoolean("shuffle")!=last.optBoolean("shuffle")||d.optInt("repeat")!=last.optInt("repeat")||!d.optString("title").equals(last.optString("title"))||!d.optString("artist").equals(last.optString("artist"));
        boolean statusChange=last==null||d.optBoolean("playing")!=last.optBoolean("playing")||d.optBoolean("loading")!=last.optBoolean("loading");
        source=d.optString("source");currentId=id;last=d;
        if(change||!url.equals(artworkUrl)){art=null;artworkUrl=url;metadataChange=true;loadArtwork(id,url);}
        if(metadataChange)metadata();
        JSONArray q=d.optJSONArray("queue");String qh=q==null?"":q.toString();
        if(!qh.equals(queueHash)){
            queueHash=qh;queueIds.clear();ArrayList<MediaSession.QueueItem> list=new ArrayList<>();
            if(q!=null)for(int i=0;i<Math.min(q.length(),30);i++){JSONObject t=q.optJSONObject(i);if(t==null)continue;String tid=t.optString("id");if(tid.isEmpty())continue;long qi=i+1;queueIds.put(qi,tid);
                android.media.MediaDescription description=new android.media.MediaDescription.Builder().setMediaId(tid).setTitle(t.optString("title")).setSubtitle(t.optString("artist")).build();
                list.add(new MediaSession.QueueItem(description,qi));}
            session.setQueue(list);notifyChildrenChanged("unify.queue");notifyChildrenChanged(VIVO_QUEUE);
        }
        long actions=PlaybackState.ACTION_PLAY|PlaybackState.ACTION_PAUSE|PlaybackState.ACTION_PLAY_PAUSE|PlaybackState.ACTION_STOP|PlaybackState.ACTION_SKIP_TO_NEXT|PlaybackState.ACTION_SKIP_TO_PREVIOUS|PlaybackState.ACTION_SEEK_TO|PlaybackState.ACTION_SET_RATING|PlaybackState.ACTION_SKIP_TO_QUEUE_ITEM|PlaybackState.ACTION_PLAY_FROM_MEDIA_ID;
        long now=SystemClock.elapsedRealtime();long pos=Math.min(duration(d)>0?duration(d):Long.MAX_VALUE,position(d));
        int playState=d.optBoolean("loading")?PlaybackState.STATE_BUFFERING:d.optBoolean("playing")?PlaybackState.STATE_PLAYING:PlaybackState.STATE_PAUSED;
        long predicted=lastPositionMs+(lastPlaybackState==PlaybackState.STATE_PLAYING?now-lastStateAt:0);
        boolean publishState=change||statusChange||lastPlaybackState!=playState||Math.abs(pos-predicted)>900||now-lastStateAt>=2000;
        PlaybackState.Builder b=new PlaybackState.Builder().setActions(actions)
            .setState(playState,pos,playState==PlaybackState.STATE_PLAYING?1f:0f,now);
        b.addCustomAction("unify.shuffle","Aléatoire",android.R.drawable.ic_menu_rotate);
        b.addCustomAction("unify.repeat","Répétition",android.R.drawable.ic_menu_revert);
        if(publishState){session.setPlaybackState(b.build());lastStateAt=now;lastPositionMs=pos;lastPlaybackState=playState;}if(!session.isActive())session.setActive(true);
        if(change||statusChange||metadataChange||(d.optBoolean("playing")&&SystemClock.elapsedRealtime()-lastNotificationAt>=3000))notification();
    }
    private void metadata(){
        JSONObject d=last;if(d==null)return;
        MediaMetadata.Builder b=new MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_MEDIA_ID,currentId)
            .putString(MediaMetadata.METADATA_KEY_TITLE,d.optString("title"))
            .putString(MediaMetadata.METADATA_KEY_DISPLAY_TITLE,d.optString("title"))
            .putString(MediaMetadata.METADATA_KEY_ARTIST,d.optString("artist"))
            .putString(MediaMetadata.METADATA_KEY_DISPLAY_SUBTITLE,d.optString("artist"))
            .putString(MediaMetadata.METADATA_KEY_ALBUM_ARTIST,d.optString("artist"))
            .putString(MediaMetadata.METADATA_KEY_ALBUM,d.optString("artist"))
            .putString(MediaMetadata.METADATA_KEY_DISPLAY_DESCRIPTION,d.optString("title")+" · "+d.optString("artist"))
            .putLong(VIVO_MODE,d.optBoolean("shuffle")?3L:d.optInt("repeat")==2?2L:1L)
            .putLong(MediaMetadata.METADATA_KEY_DURATION,duration(d))
            .putLong(VIVO_SUPPORT,VIVO_BASIC|(duration(d)>0?VIVO_SEEK:0L))
            .putRating(MediaMetadata.METADATA_KEY_RATING,Rating.newHeartRating(d.optBoolean("liked")))
            .putRating(MediaMetadata.METADATA_KEY_USER_RATING,Rating.newHeartRating(d.optBoolean("liked")));
        if(artworkUrl.startsWith("https://")){b.putString(MediaMetadata.METADATA_KEY_ART_URI,artworkUrl);b.putString(MediaMetadata.METADATA_KEY_ALBUM_ART_URI,artworkUrl);b.putString(MediaMetadata.METADATA_KEY_DISPLAY_ICON_URI,artworkUrl);}
        if(art!=null){b.putBitmap(MediaMetadata.METADATA_KEY_ART,art);b.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART,art);b.putBitmap(MediaMetadata.METADATA_KEY_DISPLAY_ICON,art);}
        MediaMetadata metadata=b.build();session.setMetadata(metadata);android.util.Log.d("UNIFY-Media","Published metadata: titlePresent="+!d.optString("title").isEmpty()+", artistPresent="+!d.optString("artist").isEmpty()+", durationMs="+duration(d)+", artwork="+(art!=null));
    }
    private void loadArtwork(String id,String url){
        if(!url.startsWith("https://"))return;
        Bitmap cached=artCache.get(url);if(cached!=null){art=cached;return;}
        artworkExecutor.execute(()->{
            Bitmap bitmap=null;
            try{
                URL u=new URL(url);String host=u.getHost();
                if(!(host.endsWith(".ytimg.com")||host.endsWith(".ggpht.com")||host.endsWith(".googleusercontent.com")||host.endsWith(".sndcdn.com")))return;
                HttpURLConnection c=(HttpURLConnection)u.openConnection();c.setInstanceFollowRedirects(false);c.setConnectTimeout(5000);c.setReadTimeout(5000);
                try(InputStream in=c.getInputStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){
                    byte[] buf=new byte[8192];int n;while((n=in.read(buf))!=-1){if(out.size()+n>4000000)return;out.write(buf,0,n);}byte[] bytes=out.toByteArray();BitmapFactory.Options opts=new BitmapFactory.Options();opts.inJustDecodeBounds=true;BitmapFactory.decodeByteArray(bytes,0,bytes.length,opts);opts.inSampleSize=Math.max(1,Math.max(opts.outWidth,opts.outHeight)/512);opts.inJustDecodeBounds=false;bitmap=BitmapFactory.decodeByteArray(bytes,0,bytes.length,opts);
                }finally{c.disconnect();}
            }catch(Exception ignored){}
            final Bitmap image=bitmap;
            handler.post(()->{if(instance==this&&image!=null&&id.equals(currentId)&&url.equals(artworkUrl)){artCache.put(url,image);art=image;metadata();notification();}});
        });
    }
    public static final class Controls extends BroadcastReceiver {
        @Override public void onReceive(Context c,Intent i){UnifyMediaService s=instance;if(s!=null){String cmd=i.getStringExtra("command");if(Arrays.asList("play","pause","prev","next").contains(cmd))s.command(cmd,0,null);}}
    }
    private PendingIntent action(String cmd,int id){
        return PendingIntent.getBroadcast(this,id,new Intent(this,Controls.class).putExtra("command",cmd),PendingIntent.FLAG_UPDATE_CURRENT|PendingIntent.FLAG_IMMUTABLE);
    }
    private void notification(){
        if(last==null)return;boolean playing=last.optBoolean("playing");lastNotificationAt=SystemClock.elapsedRealtime();
        Notification.Builder b=Build.VERSION.SDK_INT>=26?new Notification.Builder(this,CHANNEL):new Notification.Builder(this);
        b.setSmallIcon(android.R.drawable.ic_media_play).setContentTitle(last.optString("title")).setContentText(last.optString("artist")).setSubText("UNIFY")
            .setContentIntent(open).setVisibility(Notification.VISIBILITY_PUBLIC).setOnlyAlertOnce(true).setShowWhen(false).setOngoing(playing)
            .setCategory(Notification.CATEGORY_TRANSPORT).setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0,1,2))
            .addAction(android.R.drawable.ic_media_previous,"Précédent",action("prev",1))
            .addAction(playing?android.R.drawable.ic_media_pause:android.R.drawable.ic_media_play,playing?"Pause":"Lecture",action(playing?"pause":"play",2))
            .addAction(android.R.drawable.ic_media_next,"Suivant",action("next",3));
        Bundle details=new Bundle();details.putCharSequence(Notification.EXTRA_BIG_TEXT,last.optString("artist")+" – "+last.optString("title"));b.addExtras(details);
        if(duration(last)>0){int max=(int)Math.min(Integer.MAX_VALUE,duration(last));int progress=(int)Math.min(max,position(last));b.setProgress(max,progress,false);}
        if(art!=null)b.setLargeIcon(art);
        try{
            if((playing||last.optBoolean("loading"))&&!"yt".equals(source)){if(!foreground){startForeground(NOTICE,b.build());foreground=true;}else getSystemService(NotificationManager.class).notify(NOTICE,b.build());}
            else{if(foreground){stopForeground(false);foreground=false;}getSystemService(NotificationManager.class).notify(NOTICE,b.build());}
        }catch(Exception ex){android.util.Log.w("UNIFY-Media","Notification publication failed",ex);}
    }
    @Override public void onDestroy(){
        if(instance==this)instance=null;pendingSnapshot=null;
        if(noisyReceiver!=null){try{unregisterReceiver(noisyReceiver);}catch(Exception ignored){}noisyReceiver=null;}
        if(session!=null){session.setActive(false);session.release();session=null;}
        if(foreground)stopForeground(true);getSystemService(NotificationManager.class).cancel(NOTICE);
        super.onDestroy();
    }
}