package com.mberehulka.printstudio;

import android.app.*;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.widget.Toast;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.*;
import java.util.concurrent.*;
import java.util.regex.*;
import javax.net.ssl.HttpsURLConnection;
import org.json.*;

/** Public Android release feed. The installed APK certificate is the trust anchor. */
final class Updates {
    static final int PERMISSION=940;
    private static final String REPO="mberehulka/print-studio";
    private static final String FEED="https://api.github.com/repos/"+REPO+"/releases?per_page=100";
    private static final Pattern APK=Pattern.compile("Print-Studio-([1-9][0-9]{0,9})\\.apk");
    private static final int LIMIT=128*1024*1024;
    private final Studio app;
    private final ExecutorService worker=Executors.newSingleThreadExecutor();
    private boolean busy,foreground,pt;
    private Runnable pending;
    private Release waiting;

    Updates(Studio app){this.app=app;}
    void resume(){
        foreground=true;
        Runnable action=pending;
        pending=null;
        if(action!=null)action.run();
    }
    void pause(){foreground=false;}
    void close(){worker.shutdownNow();pending=null;}
    private String tr(String en,String br){return pt?br:en;}
    private void toast(String message){Toast.makeText(app,message,Toast.LENGTH_LONG).show();}
    private void ui(Runnable action){
        app.runOnUiThread(()->{
            if(app.isFinishing()||app.isDestroyed())return;
            if(foreground)action.run();else pending=action;
        });
    }
    private void failed(Exception e,boolean show){
        ui(()->{
            busy=false;
            if(show)toast(tr("Update failed — ","Falha na atualização — ")+e.getMessage());
        });
    }

    static final class Release {
        final int code;
        final String url,sha;
        final long size;
        Release(int code,String url,long size,String sha){
            this.code=code;this.url=url;this.size=size;this.sha=sha;
        }
    }
    static Release select(JSONArray feed)throws JSONException{
        Release best=null;
        for(int i=0;i<feed.length();i++){
            JSONObject release=feed.getJSONObject(i);
            if(release.optBoolean("draft"))continue;
            JSONArray assets=release.optJSONArray("assets");
            if(assets==null)continue;
            for(int j=0;j<assets.length();j++){
                JSONObject asset=assets.getJSONObject(j);
                Matcher match=APK.matcher(asset.optString("name"));
                if(!match.matches())continue;
                long code=Long.parseLong(match.group(1));
                if(code>Integer.MAX_VALUE || (best!=null && best.code>=code))continue;
                if(!release.optString("tag_name").equals("android-"+code))continue;
                String url="https://github.com/"+REPO+"/releases/download/android-"+code+"/"+match.group();
                if(!url.equals(asset.optString("browser_download_url")))continue;
                long size=asset.optLong("size");
                String digest=asset.optString("digest");
                if(size<=0 || size>LIMIT || !digest.matches("sha256:[a-fA-F0-9]{64}"))
                    throw new JSONException("Invalid APK metadata");
                best=new Release((int)code,url,size,digest.substring(7));
            }
        }
        return best;
    }

    private static HttpsURLConnection connect(String address)throws IOException{
        URL url=new URL(address);
        for(int redirects=0;redirects<5;redirects++){
            String host=url.getHost();
            if(!url.getProtocol().equals("https") || !(host.equals("github.com") ||
                host.equals("api.github.com") || host.endsWith(".githubusercontent.com")))
                throw new IOException("Unexpected download host");
            HttpsURLConnection c=(HttpsURLConnection)url.openConnection();
            c.setInstanceFollowRedirects(false);
            c.setConnectTimeout(15000);
            c.setReadTimeout(30000);
            c.setRequestProperty("User-Agent","Print-Studio-Android");
            int status=c.getResponseCode();
            if(status==200)return c;
            String location=c.getHeaderField("Location");
            c.disconnect();
            if(status<300 || status>=400 || location==null)throw new IOException("GitHub HTTP "+status);
            url=new URL(url,location);
        }
        throw new IOException("Too many redirects");
    }
    private static Release latest()throws Exception{
        HttpsURLConnection c=connect(FEED);
        try(InputStream in=c.getInputStream();ByteArrayOutputStream out=new ByteArrayOutputStream()){
            byte[] buf=new byte[16384];
            int n;
            while((n=in.read(buf))!=-1){
                if(out.size()+n>4194304)throw new IOException("Release list too large");
                out.write(buf,0,n);
            }
            return select(new JSONArray(new String(out.toByteArray(),StandardCharsets.UTF_8)));
        }finally{c.disconnect();}
    }
    private PackageInfo installed()throws Exception{
        return app.getPackageManager().getPackageInfo(app.getPackageName(),flags());
    }
    private static int flags(){
        return Build.VERSION.SDK_INT>=28?PackageManager.GET_SIGNING_CERTIFICATES:PackageManager.GET_SIGNATURES;
    }
    private static long version(PackageInfo info){
        return Build.VERSION.SDK_INT>=28?info.getLongVersionCode():info.versionCode;
    }
    private static Signature[] signers(PackageInfo info){
        return Build.VERSION.SDK_INT>=28?info.signingInfo.getApkContentsSigners():info.signatures;
    }
    private File file(){return new File(app.getCacheDir(),"verified-update.apk");}
    private void verify(Release r)throws Exception{
        File apk=file();
        if(apk.length()!=r.size)throw new IOException("Incomplete APK");
        MessageDigest digest=MessageDigest.getInstance("SHA-256");
        try(InputStream in=new FileInputStream(apk)){
            byte[] buf=new byte[65536];
            int n;
            while((n=in.read(buf))!=-1)digest.update(buf,0,n);
        }
        StringBuilder hex=new StringBuilder();
        for(byte b:digest.digest())hex.append(String.format(Locale.ROOT,"%02x",b&255));
        if(!r.sha.equalsIgnoreCase(hex.toString()))throw new IOException("APK checksum mismatch");
        PackageInfo current=installed();
        PackageInfo next=app.getPackageManager().getPackageArchiveInfo(apk.getPath(),flags());
        if(next==null || !app.getPackageName().equals(next.packageName) ||
            version(next)!=r.code || version(next)<=version(current) ||
            signers(current).length==0 || !Arrays.equals(signers(current),signers(next)))
            throw new IOException("APK package, version or signer mismatch");
    }

    void check(boolean manual,boolean automatic,boolean portuguese){
        if(busy){
            if(manual)toast(tr("Update check in progress","Verificação em andamento"));
            return;
        }
        pt=portuguese;
        busy=true;
        if(manual)toast(tr("Checking GitHub…","Verificando o GitHub…"));
        worker.execute(()->{
            try{
                Release r=latest();
                long current=version(installed());
                ui(()->{
                    busy=false;
                    if(r==null || r.code<=current){
                        if(manual)toast(r==null?tr("No Android release published yet.","Nenhuma versão Android publicada ainda."):
                            tr("Print Studio is up to date.","O Print Studio está atualizado."));
                        return;
                    }
                    if(automatic && !manual){download(r,true);return;}
                    new AlertDialog.Builder(app).setTitle(tr("Print Studio update","Atualização do Print Studio"))
                        .setMessage(tr("Download Android build ","Baixar versão Android ")+r.code+" ("+
                            String.format(Locale.ROOT,"%.1f MB",r.size/1048576.0)+")?")
                        .setPositiveButton(tr("Download","Baixar"),(d,i)->download(r,false))
                        .setNegativeButton(tr("Later","Depois"),null).show();
                });
            }catch(Exception e){failed(e,manual);}
        });
    }
    private void download(Release r,boolean automatic){
        if(busy)return;
        busy=true;
        toast(tr("Downloading update…","Baixando atualização…"));
        worker.execute(()->{
            try{
                HttpsURLConnection c=connect(r.url);
                try(InputStream in=c.getInputStream();OutputStream out=new FileOutputStream(file())){
                    byte[] buf=new byte[65536];
                    long total=0;
                    int n;
                    while((n=in.read(buf))!=-1){
                        total+=n;
                        if(total>r.size || Thread.currentThread().isInterrupted())throw new IOException("Download interrupted");
                        out.write(buf,0,n);
                    }
                }finally{c.disconnect();}
                verify(r);
                ui(()->{
                    busy=false;
                    if(automatic && app.idleForUpdate() && app.getPackageManager().canRequestPackageInstalls()){
                        install(r,true);
                    }else{
                        new AlertDialog.Builder(app).setTitle(tr("Update ready","Atualização pronta"))
                            .setMessage(tr("Installing will close Print Studio. Android may ask you to allow installs from this app.",
                                "A instalação fechará o Print Studio. O Android pode pedir permissão para instalar por este aplicativo."))
                            .setPositiveButton(tr("Install","Instalar"),(d,i)->install(r,false))
                            .setNegativeButton(tr("Later","Depois"),null).show();
                    }
                });
            }catch(Exception e){file().delete();failed(e,true);}
        });
    }
    void permissionResult(){
        Release r=waiting;
        waiting=null;
        if(r==null)return;
        if(app.getPackageManager().canRequestPackageInstalls())install(r,false);
        else toast(tr("Installation permission was not granted.","Permissão de instalação não concedida."));
    }
    private void install(Release r,boolean automatic){
        if(!app.getPackageManager().canRequestPackageInstalls()){
            waiting=r;
            try{
                app.startActivityForResult(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    Uri.parse("package:"+app.getPackageName())),PERMISSION);
            }catch(Exception e){waiting=null;failed(e,true);}
            return;
        }
        busy=true;
        worker.execute(()->{
            PackageInstaller installer=app.getPackageManager().getPackageInstaller();
            int sessionId=-1;
            try{
                verify(r);
                PackageInstaller.SessionParams params=new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
                params.setAppPackageName(app.getPackageName());
                params.setSize(r.size);
                if(automatic && Build.VERSION.SDK_INT>=31)
                    params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED);
                sessionId=installer.createSession(params);
                try(PackageInstaller.Session session=installer.openSession(sessionId)){
                    try(InputStream in=new FileInputStream(file());OutputStream out=session.openWrite("base.apk",0,r.size)){
                        byte[] buf=new byte[65536];
                        int n;
                        while((n=in.read(buf))!=-1)out.write(buf,0,n);
                        session.fsync(out);
                    }
                    Intent result=new Intent(app,InstallResult.class);
                    int flags=PendingIntent.FLAG_UPDATE_CURRENT;
                    if(Build.VERSION.SDK_INT>=31)flags|=PendingIntent.FLAG_MUTABLE;
                    PendingIntent callback=PendingIntent.getBroadcast(app,sessionId,result,flags);
                    session.commit(callback.getIntentSender());
                }
                ui(()->busy=false);
            }catch(Exception e){
                if(sessionId!=-1)try{installer.abandonSession(sessionId);}catch(Exception ignored){}
                failed(e,true);
            }
        });
    }
}
