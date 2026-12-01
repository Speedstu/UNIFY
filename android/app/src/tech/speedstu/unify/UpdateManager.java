package tech.speedstu.unify;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.*;
import android.provider.Settings;
import android.provider.OpenableColumns;
import android.widget.Toast;
import org.json.*;
import java.net.*;
import java.io.*;
import java.security.MessageDigest;
import java.util.Arrays;

public final class UpdateManager {
    private static final String API="https://api.github.com/repos/Speedstu/UNIFY/releases/latest";
    private final MainActivity activity;
    private final android.content.SharedPreferences prefs;
    private boolean busy=false;
    private static final long LIMIT=64L*1024*1024;
    UpdateManager(MainActivity a){activity=a;prefs=a.getSharedPreferences("updates",0);}
    private void toast(String s){Toast.makeText(activity,s,Toast.LENGTH_LONG).show();}
    private boolean alive(){return !activity.isFinishing()&&!activity.isDestroyed();}
    private static long version(PackageInfo p){return Build.VERSION.SDK_INT>=28?p.getLongVersionCode():p.versionCode;}
    private String assetName(){return activity.getPackageName().equals("cn.missevan")?"UNIFY-OriginOS.apk":"UNIFY-Android.apk";}
    private long installed() throws Exception{return version(activity.getPackageManager().getPackageInfo(activity.getPackageName(),0));}
    private static boolean hostAllowed(URL u){String h=u.getHost();return "https".equals(u.getProtocol())&&("api.github.com".equals(h)||"github.com".equals(h)||h.endsWith(".githubusercontent.com"));}
    private static HttpURLConnection connect(String link) throws Exception {
        URL u=new URL(link);
        for(int i=0;i<6;i++){
            if(!hostAllowed(u)||u.getUserInfo()!=null||(u.getPort()!=-1&&u.getPort()!=443))throw new IOException("Adresse de mise à jour non autorisée");
            HttpURLConnection c=(HttpURLConnection)u.openConnection();c.setInstanceFollowRedirects(false);c.setConnectTimeout(12000);c.setReadTimeout(20000);
            c.setRequestProperty("User-Agent","UNIFY-Android-Updater");c.setRequestProperty("Accept","application/vnd.github+json");
            int status=c.getResponseCode();
            if(status>=300&&status<400){String next=c.getHeaderField("Location");c.disconnect();if(next==null)throw new IOException("Redirection invalide");u=new URL(u,next);continue;}
            if(status!=200){c.disconnect();throw new IOException("GitHub HTTP "+status);}
            return c;
        }
        throw new IOException("Trop de redirections");
    }
    private static byte[] read(String url,long limit)throws Exception{
        HttpURLConnection c=connect(url);
        try(InputStream in=c.getInputStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){
            byte[] b=new byte[8192];int n;while((n=in.read(b))!=-1){if(out.size()+n>limit)throw new IOException("Réponse trop volumineuse");out.write(b,0,n);}return out.toByteArray();
        }finally{c.disconnect();}
    }
    private static long code(String tag){
        if(!tag.matches("v[0-9]{1,3}\\.[0-9]\\.[0-9]"))return -1;
        String[] parts=tag.substring(1).split("\\.");return Long.parseLong(parts[0])*100+Long.parseLong(parts[1])*10+Long.parseLong(parts[2]);
    }
    void check(boolean manual){
        if(activity.getPackageName().endsWith(".preview")||activity.getPackageName().equals("com.tencent.qqmusic")){if(manual)toast("Édition de test : mises à jour officielles désactivées.");return;}
        if(busy)return;
        if(!manual&&System.currentTimeMillis()-prefs.getLong("last",0)<6*60*60*1000L)return;
        busy=true;
        new Thread(()->{
            try{
                JSONObject release=new JSONObject(new String(read(API,1024*1024),"UTF-8"));
                String tag=release.getString("tag_name");long target=code(tag);
                if(target<0)throw new IOException("Version invalide");
                if(target<=installed()){
                    activity.runOnUiThread(()->{busy=false;prefs.edit().putLong("last",System.currentTimeMillis()).apply();if(manual&&alive())toast("UNIFY est à jour.");});return;
                }
                JSONObject asset=null;JSONArray assets=release.getJSONArray("assets");
                for(int i=0;i<assets.length();i++){JSONObject a=assets.getJSONObject(i);if(assetName().equals(a.optString("name"))){asset=a;break;}}
                if(asset==null)throw new IOException("APK de cette édition absent");
                String url=asset.getString("browser_download_url"),digest=asset.optString("digest","");
                String notes=release.optString("body","");if(notes.length()>1800)notes=notes.substring(0,1800)+"…";
                final String message=notes;
                activity.runOnUiThread(()->{
                    busy=false;if(!alive())return;
                    prefs.edit().putLong("last",System.currentTimeMillis()).apply();
                    new AlertDialog.Builder(activity).setTitle("UNIFY "+tag.substring(1)+" disponible")
                        .setMessage(message.isEmpty()?"Une nouvelle version est prête.":message)
                        .setPositiveButton("Mettre à jour",(d,w)->download(url,digest,target))
                        .setNegativeButton("Plus tard",(d,w)->{}).show();
                });
            }catch(Exception e){activity.runOnUiThread(()->{busy=false;if(manual&&alive())toast("Vérification impossible : "+e.getMessage());});}
        },"unify-update-check").start();
    }
    private File apk(){return new File(activity.getCacheDir(),"unify-update.apk");}
    private void download(String url,String digest,long target){
        if(busy)return;busy=true;
        ProgressDialog dialog=new ProgressDialog(activity);dialog.setTitle("Mise à jour UNIFY");dialog.setMessage("Téléchargement et vérification…");dialog.setCancelable(false);dialog.show();
        new Thread(()->{
            try{
                File f=apk();HttpURLConnection c=connect(url);MessageDigest sha=MessageDigest.getInstance("SHA-256");
                try(InputStream in=c.getInputStream();FileOutputStream out=new FileOutputStream(f)){
                    byte[] buf=new byte[32768];long total=0;int n;while((n=in.read(buf))!=-1){total+=n;if(total>LIMIT)throw new IOException("APK trop volumineux");sha.update(buf,0,n);out.write(buf,0,n);}if(total==0)throw new IOException("APK vide");
                }finally{c.disconnect();}
                StringBuilder hash=new StringBuilder();for(byte b:sha.digest())hash.append(String.format(java.util.Locale.ROOT,"%02x",b&255));
                if(digest.startsWith("sha256:")&&!digest.substring(7).equalsIgnoreCase(hash.toString()))throw new IOException("Empreinte invalide");
                PackageManager pm=activity.getPackageManager();
                PackageInfo candidate=pm.getPackageArchiveInfo(f.getAbsolutePath(),PackageManager.GET_SIGNATURES);
                PackageInfo current=pm.getPackageInfo(activity.getPackageName(),PackageManager.GET_SIGNATURES);
                if(candidate==null||!activity.getPackageName().equals(candidate.packageName)||version(candidate)!=target||version(candidate)<=version(current)||candidate.signatures==null||current.signatures==null||!Arrays.equals(candidate.signatures,current.signatures))throw new IOException("Identité, version ou signature APK incorrecte");
                activity.runOnUiThread(()->{busy=false;if(!alive())return;dialog.dismiss();prefs.edit().putBoolean("pending",true).apply();install();});
            }catch(Exception e){apk().delete();activity.runOnUiThread(()->{busy=false;if(alive()){dialog.dismiss();toast("Mise à jour refusée : "+e.getMessage());}});}
        },"unify-update-download").start();
    }
    void resume(){if(prefs.getBoolean("pending",false)&&apk().isFile()&&(Build.VERSION.SDK_INT<26||activity.getPackageManager().canRequestPackageInstalls()))install();}
    private void install(){
        if(!alive())return;
        if(Build.VERSION.SDK_INT>=26&&!activity.getPackageManager().canRequestPackageInstalls()){
            new AlertDialog.Builder(activity).setTitle("Autoriser l'installation").setMessage("Android demande ton accord pour installer la mise à jour depuis UNIFY.").setPositiveButton("Paramètres",(d,w)->{
                try{activity.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,Uri.parse("package:"+activity.getPackageName())));}catch(Exception e){toast("Autorise les installations depuis UNIFY dans les paramètres.");}
            }).setNegativeButton("Plus tard",(d,w)->prefs.edit().remove("pending").apply()).show();return;
        }
        prefs.edit().remove("pending").apply();
        try{
            Uri uri=Uri.parse("content://"+activity.getPackageName()+".updates/unify-update.apk");
            Intent i=new Intent(Intent.ACTION_VIEW).setDataAndType(uri,"application/vnd.android.package-archive").addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            activity.startActivity(i);
        }catch(Exception e){toast("Impossible d'ouvrir l'installateur Android.");}
    }
    public static final class ApkProvider extends ContentProvider{
        @Override public boolean onCreate(){return true;}
        private File file(Uri u)throws FileNotFoundException{if(!"/unify-update.apk".equals(u.getPath()))throw new FileNotFoundException();return new File(getContext().getCacheDir(),"unify-update.apk");}
        @Override public ParcelFileDescriptor openFile(Uri u,String mode)throws FileNotFoundException{if(!"r".equals(mode))throw new FileNotFoundException();return ParcelFileDescriptor.open(file(u),ParcelFileDescriptor.MODE_READ_ONLY);}
        @Override public String getType(Uri u){return "application/vnd.android.package-archive";}
        @Override public Cursor query(Uri u,String[] p,String s,String[] a,String sort){try{File f=file(u);String[] cols=p==null?new String[]{OpenableColumns.DISPLAY_NAME,OpenableColumns.SIZE}:p;MatrixCursor c=new MatrixCursor(cols);Object[] row=new Object[cols.length];for(int i=0;i<cols.length;i++){if(OpenableColumns.DISPLAY_NAME.equals(cols[i]))row[i]=f.getName();else if(OpenableColumns.SIZE.equals(cols[i]))row[i]=f.length();}c.addRow(row);return c;}catch(Exception e){return null;}}
        @Override public Uri insert(Uri u,ContentValues v){throw new UnsupportedOperationException();}
        @Override public int update(Uri u,ContentValues v,String s,String[] a){throw new UnsupportedOperationException();}
        @Override public int delete(Uri u,String s,String[] a){throw new UnsupportedOperationException();}
    }
}