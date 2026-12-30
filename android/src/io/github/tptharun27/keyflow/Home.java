package io.github.tptharun27.keyflow;

import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.net.Uri;
import android.os.*;
import android.util.Base64;
import android.view.*;
import android.webkit.*;
import android.widget.FrameLayout;
import org.json.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;

public final class Home extends Activity {
    static final String ORIGIN="https://keyflow.invalid";
    static final int CAMERA=42, PICK=43;
    private final ExecutorService work=Executors.newFixedThreadPool(3);
    private WebView web;
    private WebMessagePort port;
    private volatile String peer;
    private int scanning;
    private final Updates updates=new Updates();
    private static final Set<String> files=new HashSet<>(Arrays.asList("index.html","app.js","style.css","cipher.js","mark.png"));
    @Override public void onCreate(Bundle b) {
        super.onCreate(b);
        if(Build.VERSION.SDK_INT>=33){
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT,this::onBackPressed);
        }
        FrameLayout shell=new FrameLayout(this);
        web=new WebView(this);
        shell.addView(web,new FrameLayout.LayoutParams(-1,-1));
        setContentView(shell);
        shell.setOnApplyWindowInsetsListener((v,w)->{
            if(Build.VERSION.SDK_INT>=30){
                android.graphics.Insets i=w.getInsets(WindowInsets.Type.systemBars()|WindowInsets.Type.ime()|WindowInsets.Type.displayCutout());
                v.setPadding(i.left,i.top,i.right,i.bottom);
            }
            return w;
        });
        web.setBackgroundColor(Color.rgb(16,21,21));
        WebSettings settings=web.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_NEVER_ALLOW);
        settings.setSupportMultipleWindows(false);
        WebView.setWebContentsDebuggingEnabled(false);
        CookieManager.getInstance().setAcceptCookie(false);
        web.setWebViewClient(new WebViewClient(){
            @Override public boolean shouldOverrideUrlLoading(WebView v,WebResourceRequest r){return true;}
            @Override public WebResourceResponse shouldInterceptRequest(WebView v,WebResourceRequest r){
                Uri u=r.getUrl();
                String file=u.getLastPathSegment();
                if(file!=null && files.contains(file) && (ORIGIN+"/"+file).equals(u.toString())){
                    String mime=file.endsWith(".js")?"text/javascript":file.endsWith(".css")?"text/css":file.endsWith(".png")?"image/png":"text/html";
                    Map<String,String> headers=new HashMap<>();
                    headers.put("Content-Security-Policy","default-src 'none'; img-src 'self' blob:; style-src 'self'; script-src 'self'; base-uri 'none'; form-action 'none'; frame-src 'none'");
                    headers.put("Cache-Control","no-store");
                    try{return new WebResourceResponse(mime,"UTF-8",200,"OK",headers,getAssets().open(file));}
                    catch(IOException ignored){}
                }
                return new WebResourceResponse("text/plain","UTF-8",403,"Blocked",null,null);
            }
            @Override public void onPageFinished(WebView v,String url){
                if(!(ORIGIN+"/index.html").equals(url)||port!=null)return;
                WebMessagePort[] channel=web.createWebMessageChannel();
                port=channel[0];
                port.setWebMessageCallback(new WebMessagePort.WebMessageCallback(){
                    @Override public void onMessage(WebMessagePort p,WebMessage m){handle(m.getData());}
                });
                web.postWebMessage(new WebMessage("KeyFlow",new WebMessagePort[]{channel[1]}),Uri.parse(ORIGIN));
            }
        });
        web.loadUrl(ORIGIN+"/index.html");
    }

    private void handle(String data){
        if(data==null||data.length()>1700000)return;
        try{
            JSONObject m=new JSONObject(data);
            int id=m.getInt("id");
            String action=m.getString("action");
            String arg=m.optString("value","");
            if(action.equals("scan")||action.equals("pick")){
                if(scanning!=0){reply(id,null,"Already scanning.");return;}
                scanning=id;
                if(action.equals("pick")){
                    Intent pick=new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("image/*");
                    startActivityForResult(pick,PICK);
                }else if(checkSelfPermission(android.Manifest.permission.CAMERA)!=PackageManager.PERMISSION_GRANTED)
                    requestPermissions(new String[]{android.Manifest.permission.CAMERA},CAMERA);
                else startActivityForResult(new Intent(this,Scanner.class),CAMERA);
                return;
            }
            if(action.equals("back")){moveTaskToBack(true);return;}
            if(action.equals("paste")){
                ClipboardManager cm=getSystemService(ClipboardManager.class);
                ClipData clip=cm.getPrimaryClip();
                CharSequence text=clip==null||clip.getItemCount()==0?null:clip.getItemAt(0).getText();
                if(text!=null&&text.length()>200000){reply(id,null,"Clipboard text is too long.");return;}
                reply(id,text==null?"":text.toString(),null);return;
            }
            if(action.equals("theme")){
                boolean light=arg.equals("light");
                int surface=Color.parseColor(light?"#F5F7F6":"#101515");
                if(Build.VERSION.SDK_INT<35){
                    getWindow().setStatusBarColor(surface);
                    getWindow().setNavigationBarColor(surface);
                }
                getWindow().getDecorView().setSystemUiVisibility(light?View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR|View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR:0);
                ((View)web.getParent()).setBackgroundColor(surface);
                reply(id,true,null);return;
            }
            final String endpoint=peer;
            work.execute(()->{
                try{
                    switch(action){
                        case "post": reply(id,Link.post(endpoint,arg),null);break;
                        case "check": reply(id,updates.check(),null);break;
                        case "install": updates.install(this,arg);reply(id,true,null);break;
                        default: reply(id,null,"Unsupported action.");
                    }
                }catch(Exception e){reply(id,null,action.equals("post")?
                    "PC unreachable. Check private Wi-Fi and phone access.":
                    "Update unavailable. Check GitHub connectivity and the release files.");}
            });
        }catch(Exception e){
            if(scanning!=0)finishScan(null);
        }
    }
    private void reply(int id,Object value,String error){
        runOnUiThread(()->{
            if(port==null||isFinishing())return;
            try{port.postMessage(new WebMessage(new JSONObject().put("id",id).put("result",value).put("error",error).toString()));}
            catch(Exception ignored){}
        });
    }
    @Override public void onRequestPermissionsResult(int request,String[] permissions,int[] results){
        super.onRequestPermissionsResult(request,permissions,results);
        if(request==CAMERA && results.length>0 && results[0]==PackageManager.PERMISSION_GRANTED)
            startActivityForResult(new Intent(this,Scanner.class),CAMERA);
        else finishScan(null);
    }
    @Override protected void onActivityResult(int code,int result,Intent data){
        super.onActivityResult(code,result,data);
        if(code!=PICK&&code!=CAMERA)return;
        if(result!=RESULT_OK||data==null){finishScan(null);return;}
        if(code==CAMERA)finishScan(data.getStringExtra("qr"));
        else work.execute(()->{
            String found=Scanner.fromImage(getContentResolver(),data.getData());
            runOnUiThread(()->finishScan(found));
        });
    }
    private void finishScan(String qr){
        int id=scanning;scanning=0;
        String address=Link.address(qr);
        if(address==null){reply(id,null,qr==null?"Scan canceled. Allow camera access or select a QR image.":"Choose a current KeyFlow QR from a private network.");return;}
        peer=address;
        try{reply(id,new JSONObject().put("key",qr.substring(qr.length()-64)).put("model",Build.MODEL),null);}
        catch(JSONException e){reply(id,null,"Could not scan.");}
    }
    @Override public void onBackPressed(){
        if(port!=null)reply(0,"back",null);else super.onBackPressed();
    }
    @Override public boolean onKeyUp(int keyCode, KeyEvent event){
        if(keyCode==KeyEvent.KEYCODE_BACK){onBackPressed();return true;}
        return super.onKeyUp(keyCode,event);
    }
    @Override protected void onDestroy(){
        if(port!=null){port.close();port=null;}
        work.shutdownNow();
        web.destroy();
        super.onDestroy();
    }
}
