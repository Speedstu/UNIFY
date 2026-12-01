package tech.speedstu.unify;

import android.app.Activity;
import android.os.Bundle;
import android.content.Intent;
import android.net.Uri;
import android.graphics.Color;
import android.webkit.*;
import android.view.*;
import android.widget.*;
import android.content.ActivityNotFoundException;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;
import org.json.JSONTokener;

public final class MainActivity extends Activity {
    static { System.loadLibrary("unify_android"); }
    private static native String startNative(String dataDir);
    private WebView web;

    // Prefer the highest same-resolution mode up to 144 Hz, only for this window.
    private float requestedHz=60f;
    private void requestFluidDisplay(){
        Display display=getWindowManager().getDefaultDisplay();
        Display.Mode current=display.getMode(),best=current;
        for(Display.Mode mode:display.getSupportedModes()){
            if(mode.getPhysicalWidth()==current.getPhysicalWidth()&&mode.getPhysicalHeight()==current.getPhysicalHeight()
                &&mode.getRefreshRate()<=144.5f&&mode.getRefreshRate()>best.getRefreshRate())best=mode;
        }
        requestedHz=best.getRefreshRate();
        WindowManager.LayoutParams p=getWindow().getAttributes();
        if(p.preferredDisplayModeId!=best.getModeId()){p.preferredDisplayModeId=best.getModeId();getWindow().setAttributes(p);}
        if(web!=null&&android.os.Build.VERSION.SDK_INT>=35){
            // Reflective call keeps older system/WebView implementations compatible.
            try{View.class.getMethod("setRequestedFrameRate",float.class).invoke(web,requestedHz);}catch(ReflectiveOperationException ignored){}
        }
    }
    private void showRefreshDiagnostics(){
        float actual=getWindowManager().getDefaultDisplay().getRefreshRate();
        new android.app.AlertDialog.Builder(this).setTitle("Fluidité de l'écran")
          .setMessage(String.format(java.util.Locale.FRANCE,"Mode demandé : %.1f Hz\nMode écran actuel : %.1f Hz\nLe taux d'images rendu peut être inférieur ; OriginOS et le WebView restent décisionnaires.",requestedHz,actual))
          .setPositiveButton("OK",null).show();
    }

    private UpdateManager updater;
    private boolean mediaVisible=false;
    private String mediaSource="";
    private long nextMediaUpdate=0;
    private boolean mediaQueryPending=false;
    private long mediaQueryAt=0;
    boolean isVisibleForMedia(){return mediaVisible;}
    void mediaCommand(String cmd,long position,String id){if(web==null)return;if(!mediaVisible&&"yt".equals(mediaSource)&&!"pause".equals(cmd))return;web.evaluateJavascript("window.androidMediaCommand&&androidMediaCommand("+org.json.JSONObject.quote(cmd)+","+position+","+org.json.JSONObject.quote(id==null?"":id)+")",null);}
    private void updateMedia(){if(web==null||android.os.SystemClock.elapsedRealtime()<nextMediaUpdate)return;long now=android.os.SystemClock.elapsedRealtime();if(mediaQueryPending&&now-mediaQueryAt<2000)return;mediaQueryPending=true;mediaQueryAt=now;nextMediaUpdate=now+500;web.evaluateJavascript("window.androidMediaSnapshot?androidMediaSnapshot():''",value->{mediaQueryPending=false;try{String s=decoded(value);if(!s.isEmpty()){org.json.JSONObject d=new org.json.JSONObject(s);mediaSource=d.optString("source");if(!mediaVisible&&"yt".equals(mediaSource)&&d.optBoolean("playing")){mediaCommand("pause",0,null);d.put("playing",false);}UnifyMediaService.update(this,d);}}catch(Exception ignored){}});}

    private final android.os.Handler pumpHandler=new android.os.Handler(android.os.Looper.getMainLooper());
    private boolean pumpActive=false;
    private static String decoded(String value) throws Exception {
        Object v=new JSONTokener(value==null?"null":value).nextValue();
        return v instanceof String?(String)v:"";
    }
    private final Runnable pump=new Runnable(){
        @Override public void run(){if(!pumpActive||web==null)return;updateMedia();if(pumpActive)pumpHandler.postDelayed(this,500);}
    };
    private String address, authority;
    private ValueCallback<Uri[]> pendingFiles;
    private String pendingExport;
    private static final int FILES=40, EXPORT=41;

    @Override public void onCreate(Bundle saved) {
        super.onCreate(saved);UnifyMediaService.attach(this);updater=new UpdateManager(this);
        getWindow().setStatusBarColor(Color.rgb(15,15,16));
        getWindow().setNavigationBarColor(Color.rgb(15,15,16));
        getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        setVolumeControlStream(android.media.AudioManager.STREAM_MUSIC);
        FrameLayout root=new FrameLayout(this);
        root.setBackgroundColor(Color.rgb(14,14,15));
        TextView loading=new TextView(this);
        loading.setText("UNIFY\nChargement…");
        loading.setTextColor(Color.WHITE);
        loading.setTextSize(20);
        loading.setGravity(Gravity.CENTER);
        root.addView(loading,new FrameLayout.LayoutParams(-1,-1));
        setContentView(root);requestFluidDisplay();
        new Thread(()->{
            String result;
            try { result=startNative(getFilesDir().getAbsolutePath()); }
            catch(Throwable e){result="ERROR: "+e.getMessage();}
            final String value=result;
            runOnUiThread(()->{
                if(isFinishing()||isDestroyed())return;
                if(value==null||!value.startsWith("http://127.0.0.1:")){
                    loading.setText("Impossible de démarrer UNIFY.\n"+value);return;
                }
                address=value;authority=Uri.parse(address).getAuthority();
                createWeb(root,loading);
            });
        }).start();
    }
    private void createWeb(FrameLayout root,TextView loading) {
        web=new WebView(this);
        web.setBackgroundColor(Color.rgb(9,9,9));
        requestFluidDisplay();
        WebSettings settings=web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setMediaPlaybackRequiresUserGesture(false);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(true);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setSupportZoom(false);
        settings.setBuiltInZoomControls(false);
        settings.setDisplayZoomControls(false);
        settings.setJavaScriptCanOpenWindowsAutomatically(false);
        CookieManager.getInstance().setAcceptCookie(true);
        CookieManager.getInstance().setAcceptThirdPartyCookies(web,true);
        web.setWebViewClient(new WebViewClient(){
            @Override public boolean shouldOverrideUrlLoading(WebView v,WebResourceRequest req){
                if(!req.isForMainFrame())return false;
                Uri u=req.getUrl();
                if("http".equals(u.getScheme())&&authority.equals(u.getAuthority()))return false;
                if("unify".equals(u.getScheme())){
                    if("export".equals(u.getHost()))exportLibrary();
                    else if("update".equals(u.getHost())&&updater!=null)updater.check(true);
                    else if("display".equals(u.getHost()))showRefreshDiagnostics();
                    else if("source".equals(u.getHost()))openSource(u.getQueryParameter("url"));
                    return true;
                }
                if("https".equals(u.getScheme()))openSource(u.toString());
                return true;
            }
            @Override public void onPageFinished(WebView v,String url){
                loading.setVisibility(View.GONE);
            }
            @Override public void onReceivedError(WebView v,WebResourceRequest req,WebResourceError error){
                if(req.isForMainFrame()){
                    loading.setText("UNIFY : "+error.getDescription());
                    loading.setVisibility(View.VISIBLE);
                }
            }
        });
        web.setWebChromeClient(new WebChromeClient(){
            @Override public boolean onShowFileChooser(WebView view,ValueCallback<Uri[]> callback,FileChooserParams params){
                if(pendingFiles!=null)pendingFiles.onReceiveValue(null);
                pendingFiles=callback;
                Intent i=new Intent(Intent.ACTION_OPEN_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                String[] types=params.getAcceptTypes();
                String mime="*/*";
                if(types!=null&&types.length>0&&types[0]!=null&&types[0].startsWith("audio/"))mime="audio/*";
                else if(types!=null&&types.length>0&&types[0]!=null&&types[0].contains("json"))mime="application/json";
                i.setType(mime);
                i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE,params.getMode()==FileChooserParams.MODE_OPEN_MULTIPLE);
                try{startActivityForResult(i,FILES);}
                catch(ActivityNotFoundException e){pendingFiles.onReceiveValue(null);pendingFiles=null;return false;}
                return true;
            }
            @Override public boolean onJsPrompt(WebView view,String url,String message,String defaultValue,JsPromptResult result){
                // The built-in dialog is restricted to the local UI.
                if(!authority.equals(Uri.parse(url).getAuthority())){result.cancel();return true;}
                return super.onJsPrompt(view,url,message,defaultValue,result);
            }
        });
        root.addView(web,0,new FrameLayout.LayoutParams(-1,-1));
        web.loadUrl(address);pumpActive=true;pumpHandler.post(pump);pumpHandler.postDelayed(()->{if(mediaVisible&&updater!=null)updater.check(false);},1800);
    }
    private void openSource(String value){
        if(value==null)return;
        Uri u=Uri.parse(value);
        String host=u.getHost();
        if(!"https".equals(u.getScheme())||host==null)return;
        if(!(host.equals("soundcloud.com")||host.equals("www.soundcloud.com")||host.equals("on.soundcloud.com")||host.equals("m.soundcloud.com")))return;
        try{startActivity(new Intent(Intent.ACTION_VIEW,u));}catch(ActivityNotFoundException ignored){}
    }
    private void exportLibrary(){
        if(web==null)return;
        web.evaluateJavascript("window.androidExportString || ''",value->{
            try{
                Object v=new JSONTokener(value).nextValue();
                if(!(v instanceof String)||((String)v).isEmpty())throw new Exception();
                pendingExport=(String)v;
                Intent i=new Intent(Intent.ACTION_CREATE_DOCUMENT);
                i.addCategory(Intent.CATEGORY_OPENABLE);
                i.setType("application/json");i.putExtra(Intent.EXTRA_TITLE,"unify-library.json");
                startActivityForResult(i,EXPORT);
            }catch(Exception e){Toast.makeText(this,"Export indisponible",Toast.LENGTH_SHORT).show();}
        });
    }
    @Override protected void onActivityResult(int request,int result,Intent data){
        super.onActivityResult(request,result,data);
        if(request==FILES&&pendingFiles!=null){
            Uri[] values=null;
            if(result==RESULT_OK&&data!=null){
                if(data.getClipData()!=null){
                    int count=data.getClipData().getItemCount();
                    values=new Uri[count];for(int i=0;i<count;i++)values[i]=data.getClipData().getItemAt(i).getUri();
                }else if(data.getData()!=null)values=new Uri[]{data.getData()};
            }
            pendingFiles.onReceiveValue(values);pendingFiles=null;
        }
        if(request==EXPORT){
            if(result==RESULT_OK&&data!=null&&data.getData()!=null&&pendingExport!=null){
                try(OutputStream out=getContentResolver().openOutputStream(data.getData(),"wt")){
                    if(out==null)throw new Exception();out.write(pendingExport.getBytes(StandardCharsets.UTF_8));Toast.makeText(this,"Bibliothèque exportée",Toast.LENGTH_SHORT).show();
                }catch(Exception e){Toast.makeText(this,"Échec de l'export",Toast.LENGTH_SHORT).show();}
            }
            pendingExport=null;
        }
    }
    @Override public void onBackPressed(){
        if(web==null){super.onBackPressed();return;}
        web.evaluateJavascript("(function(){if(!document.getElementById('menuSheet').hidden){closeTrackMenu();return true}if(document.body.classList.contains('drawer-open')){document.body.classList.remove('drawer-open');return true}if(!document.getElementById('np').hidden){closeNp();return true}if(typeof page!=='undefined'&&page!=='home'){render('home','','all');return true}return false})()",value->{if(!"true".equals(value))super.onBackPressed();});
    }
    @Override protected void onPause(){
        super.onPause();mediaVisible=false;
    }
    @Override protected void onResume(){super.onResume();mediaVisible=true;requestFluidDisplay();if(web!=null)web.onResume();if(updater!=null){updater.resume();if(web!=null)updater.check(false);}}
    @Override protected void onDestroy(){UnifyMediaService.detach(this);stopService(new Intent(this,UnifyMediaService.class));pumpActive=false;pumpHandler.removeCallbacks(pump);if(web!=null){web.stopLoading();web.destroy();web=null;}super.onDestroy();}
}