package io.github.tptharun27.keyflow;

import android.app.Activity;
import android.content.*;
import android.content.pm.*;
import android.net.Uri;
import android.provider.Settings;
import android.widget.Toast;
import java.io.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.Arrays;
import javax.net.ssl.HttpsURLConnection;
import org.json.*;

final class Updates {
    private static final String repo="tptharun27/KeyFlow";
    private static final String current="3.0.1";
    private JSONObject asset;
    private String version;
    private byte[] load(String address,int max)throws Exception{
        URL url=new URL(address);
        for(int i=0;i<4;i++){
            HttpsURLConnection c=(HttpsURLConnection)url.openConnection();
            try{
                c.setRequestProperty("User-Agent","KeyFlow-Android/"+current);
                c.setConnectTimeout(12000);c.setReadTimeout(30000);c.setUseCaches(false);
                c.setInstanceFollowRedirects(false);
                int status=c.getResponseCode();
                if(status==200)return Link.read(c.getInputStream(),max);
                if(status!=301&&status!=302&&status!=307&&status!=308)throw new IOException();
                url=new URL(url,c.getHeaderField("Location"));
                if(!url.getProtocol().equals("https")||!Arrays.asList("release-assets.githubusercontent.com","objects.githubusercontent.com").contains(url.getHost()))throw new IOException();
            }finally{c.disconnect();}
        }
        throw new IOException();
    }
    private boolean newer(String latest)throws Exception{
        if(!latest.matches("(0|[1-9][0-9]{0,4})(\\.(0|[1-9][0-9]{0,4})){2}"))throw new IOException();
        String[] a=latest.split("\\."),b=current.split("\\.");
        for(int i=0;i<3;i++){
            int delta=Integer.parseInt(a[i])-Integer.parseInt(b[i]);
            if(delta!=0)return delta>0;
        }
        return false;
    }
    synchronized JSONObject check()throws Exception{
        asset=null;
        JSONObject release=new JSONObject(new String(load("https://api.github.com/repos/"+repo+"/releases/latest",1000000),StandardCharsets.UTF_8));
        String tag=release.getString("tag_name");
        if(release.getBoolean("prerelease")||release.getBoolean("draft")||!tag.startsWith("v"))throw new IOException();
        String v=tag.substring(1);
        if(!newer(v))return new JSONObject().put("available",false);
        String file="KeyFlow-"+v+"-Android.apk";
        JSONArray files=release.getJSONArray("assets");
        for(int i=0;i<files.length();i++){
            JSONObject info=files.getJSONObject(i);
            if(file.equals(info.getString("name")) &&
              ("https://github.com/"+repo+"/releases/download/"+tag+"/"+file).equals(info.getString("browser_download_url"))
              && info.getString("digest").matches("sha256:[0-9a-f]{64}")&&info.getLong("size")>0&&info.getLong("size")<=48000000){
                asset=info;version=v;
                return new JSONObject().put("version",v).put("available",true);
            }
        }
        throw new IOException();
    }
    synchronized void install(Activity a,String requested)throws Exception{
        if(asset==null||!requested.equals(version))throw new IOException();
        PackageManager pm=a.getPackageManager();
        if(!pm.canRequestPackageInstalls()){
            a.runOnUiThread(()->{
                Toast.makeText(a,"Allow KeyFlow to install updates, then tap Install again.",Toast.LENGTH_LONG).show();
                a.startActivity(new Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,Uri.parse("package:"+a.getPackageName())));
            });
            return;
        }
        int size=asset.getInt("size");
        byte[] bytes=load(asset.getString("browser_download_url"),size);
        StringBuilder digest=new StringBuilder("sha256:");
        for(byte b:MessageDigest.getInstance("SHA-256").digest(bytes))digest.append(String.format("%02x",b&255));
        if(bytes.length!=size||!asset.getString("digest").equals(digest.toString()))throw new IOException();
        File temp=new File(a.getCacheDir(),"candidate.apk");
        try(FileOutputStream out=new FileOutputStream(temp)){out.write(bytes);}
        PackageInfo installed=pm.getPackageInfo(a.getPackageName(),PackageManager.GET_SIGNING_CERTIFICATES);
        PackageInfo next=pm.getPackageArchiveInfo(temp.getPath(),PackageManager.GET_SIGNING_CERTIFICATES);
        if(next==null||!next.packageName.equals(a.getPackageName())||!requested.equals(next.versionName)
            ||next.getLongVersionCode()<=installed.getLongVersionCode()||next.signingInfo==null||
            !Arrays.equals(installed.signingInfo.getApkContentsSigners(),next.signingInfo.getApkContentsSigners())){
            temp.delete();throw new IOException();
        }
        if(!temp.renameTo(new File(a.getCacheDir(),"update.apk")))throw new IOException();
        a.runOnUiThread(()->{
            try{a.startActivity(new Intent(Intent.ACTION_VIEW).setDataAndType(ApkFile.URI,ApkFile.TYPE)
                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION));}
            catch(ActivityNotFoundException e){Toast.makeText(a,"Android installer unavailable.",Toast.LENGTH_LONG).show();}
        });
    }
}