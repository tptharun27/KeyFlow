package io.github.tptharun27.keyflow;
import android.content.*;
import android.database.*;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import java.io.*;

public final class ApkFile extends ContentProvider {
    static final Uri URI=Uri.parse("content://io.github.tptharun27.keyflow.update/update.apk");
    static final String TYPE="application/vnd.android.package-archive";
    @Override public boolean onCreate(){return true;}
    @Override public String getType(Uri uri){return URI.equals(uri)?TYPE:null;}
    @Override public ParcelFileDescriptor openFile(Uri uri,String mode)throws FileNotFoundException{
        if(!URI.equals(uri)||!"r".equals(mode))throw new FileNotFoundException();
        return ParcelFileDescriptor.open(new File(getContext().getCacheDir(),"update.apk"),ParcelFileDescriptor.MODE_READ_ONLY);
    }
    @Override public Cursor query(Uri uri,String[] columns,String s,String[] args,String order){
        if(!URI.equals(uri))return null;
        MatrixCursor cursor=new MatrixCursor(new String[]{"_display_name","_size"});
        cursor.addRow(new Object[]{"KeyFlow.apk",new File(getContext().getCacheDir(),"update.apk").length()});
        return cursor;
    }
    @Override public Uri insert(Uri u,ContentValues v){throw new UnsupportedOperationException();}
    @Override public int update(Uri u,ContentValues v,String s,String[] a){throw new UnsupportedOperationException();}
    @Override public int delete(Uri u,String s,String[] a){throw new UnsupportedOperationException();}
}