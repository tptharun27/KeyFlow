package io.github.tptharun27.keyflow;
import android.app.Activity;
import android.content.*;
import android.graphics.*;
import android.hardware.Camera;
import android.net.Uri;
import android.os.Bundle;
import android.view.*;
import android.widget.*;
import com.google.zxing.*;
import java.io.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicBoolean;

@SuppressWarnings("deprecation")
public final class Scanner extends Activity implements SurfaceHolder.Callback {
    private Camera camera;
    private SurfaceView view;
    private final ExecutorService decoding=Executors.newSingleThreadExecutor();
    private final AtomicBoolean reading=new AtomicBoolean();
    @Override public void onCreate(Bundle state){
        super.onCreate(state);
        FrameLayout root=new FrameLayout(this);
        root.setBackgroundColor(Color.BLACK);
        view=new SurfaceView(this);
        view.getHolder().addCallback(this);
        root.addView(view,new FrameLayout.LayoutParams(-1,-1,Gravity.CENTER));
        root.addView(new View(this){
            @Override protected void onDraw(Canvas c){
                Paint paint=new Paint(Paint.ANTI_ALIAS_FLAG);
                int w=getWidth(),h=getHeight(),s=(int)(Math.min(w,h)*.74);
                int x=(w-s)/2,y=(h-s)/2;
                paint.setColor(0x9908100f);
                c.drawRect(0,0,w,y,paint);c.drawRect(0,y+s,w,h,paint);
                c.drawRect(0,y,x,y+s,paint);c.drawRect(x+s,y,w,y+s,paint);
                paint.setStyle(Paint.Style.STROKE);paint.setStrokeWidth(6);
                paint.setColor(0xff65e6c0);
                c.drawRoundRect(x,y,x+s,y+s,22,22,paint);
            }
        });
        TextView tip=new TextView(this);
        tip.setText("Scan the QR code on your PC");
        tip.setTextSize(19);tip.setTextColor(Color.WHITE);tip.setGravity(Gravity.CENTER);
        FrameLayout.LayoutParams top=new FrameLayout.LayoutParams(-1,-2,Gravity.TOP);
        top.topMargin=dp(65);root.addView(tip,top);
        Button cancel=new Button(this);
        cancel.setText("Cancel");cancel.setOnClickListener(v->finish());
        FrameLayout.LayoutParams bottom=new FrameLayout.LayoutParams(dp(144),dp(56),Gravity.CENTER_HORIZONTAL|Gravity.BOTTOM);
        bottom.bottomMargin=dp(52);root.addView(cancel,bottom);
        setContentView(root);
    }
    private int dp(int value){return (int)(getResources().getDisplayMetrics().density*value);}
    @Override public void surfaceCreated(SurfaceHolder h){start();}
    @Override public void surfaceChanged(SurfaceHolder h,int f,int w,int d){}
    @Override public void surfaceDestroyed(SurfaceHolder h){release();}
    @Override protected void onResume(){super.onResume();if(view.getHolder().getSurface().isValid())start();}
    @Override protected void onPause(){release();super.onPause();}
    @Override protected void onDestroy(){decoding.shutdownNow();super.onDestroy();}
    private void release(){
        if(camera!=null){camera.setPreviewCallback(null);camera.release();camera=null;}
    }
    private void start(){
        if(camera!=null||isFinishing())return;
        try{
            camera=Camera.open();
            camera.setDisplayOrientation(90);
            Camera.Parameters p=camera.getParameters();
            Camera.Size best=p.getPreviewSize();
            for(Camera.Size candidate:p.getSupportedPreviewSizes()){
                if(candidate.width==1280 && candidate.height==720){best=candidate;break;}
            }
            p.setPreviewSize(best.width,best.height);
            p.setPreviewFormat(ImageFormat.NV21);
            if(p.getSupportedFocusModes().contains("continuous-picture"))p.setFocusMode("continuous-picture");
            camera.setParameters(p);
            final int width=best.width,height=best.height;
            int screen=getResources().getDisplayMetrics().widthPixels;
            view.setLayoutParams(new FrameLayout.LayoutParams(screen,screen*width/height,Gravity.CENTER));
            camera.setPreviewDisplay(view.getHolder());
            camera.setPreviewCallback((bytes,c)->{
                if(bytes==null||!reading.compareAndSet(false,true))return;
                decoding.execute(()->{
                    try{
                        String found=Decode.qr(new PlanarYUVLuminanceSource(bytes,width,height,0,0,width,height,false));
                        if(Link.address(found)!=null)runOnUiThread(()->{
                            if(!isFinishing()&&camera!=null){setResult(RESULT_OK,new Intent().putExtra("qr",found));finish();}
                        });
                    }finally{reading.set(false);}
                });
            });
            camera.startPreview();
        }catch(Exception e){release();finish();}
    }
    static String fromImage(ContentResolver resolver,Uri uri){
        if(uri==null||!"content".equals(uri.getScheme()))return null;
        try{
            BitmapFactory.Options o=new BitmapFactory.Options();
            o.inJustDecodeBounds=true;
            try(InputStream in=resolver.openInputStream(uri)){BitmapFactory.decodeStream(in,null,o);}
            if(o.outWidth<=0||o.outHeight<=0)return null;
            o.inSampleSize=1;
            while(Math.max(o.outWidth,o.outHeight)/o.inSampleSize>2048)o.inSampleSize*=2;
            o.inJustDecodeBounds=false;
            Bitmap bmp;
            try(InputStream in=resolver.openInputStream(uri)){bmp=BitmapFactory.decodeStream(in,null,o);}
            if(bmp==null)return null;
            int w=bmp.getWidth(),h=bmp.getHeight();
            int[] rgb=new int[w*h];bmp.getPixels(rgb,0,w,0,0,w,h);bmp.recycle();
            return Decode.qr(new RGBLuminanceSource(w,h,rgb));
        }catch(Exception ex){return null;}
    }
}