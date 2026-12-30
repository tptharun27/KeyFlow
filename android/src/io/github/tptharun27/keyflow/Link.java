package io.github.tptharun27.keyflow;

import java.io.*;
import java.net.*;
import java.util.Base64;
import java.util.regex.*;

final class Link {
    private static final Pattern QR=Pattern.compile("http://(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3})\\.(\\d{1,3}):(\\d{4,5})/#kf=[a-f0-9]{64}");
    static String address(String qr){
        if(qr==null||qr.length()>112)return null;
        Matcher m=QR.matcher(qr);
        if(!m.matches())return null;
        int[] n=new int[5];
        for(int i=0;i<n.length;i++){
            String v=m.group(i+1);
            n[i]=Integer.parseInt(v);
            if(!v.equals(String.valueOf(n[i])) || (i<4&&n[i]>255))return null;
        }
        if(n[4]<1024 || n[4]>65535 || !(n[0]==10 || n[0]==172&&n[1]>=16&&n[1]<=31 || n[0]==192&&n[1]==168))return null;
        return qr.substring(0,qr.indexOf("/#"))+"/phone";
    }
    static byte[] read(InputStream stream,int max)throws IOException{
        try(InputStream input=stream;ByteArrayOutputStream out=new ByteArrayOutputStream()){
            byte[] buf=new byte[16384];
            int len;
            while((len=input.read(buf))!=-1){
                if(out.size()+len>max)throw new IOException("Response too large");
                out.write(buf,0,len);
            }
            return out.toByteArray();
        }
    }
    static String post(String address,String arg)throws IOException{
        if(address==null)throw new IOException();
        byte[] body=Base64.getDecoder().decode(arg);
        HttpURLConnection c=(HttpURLConnection)new URL(address).openConnection(Proxy.NO_PROXY);
        try{
            c.setInstanceFollowRedirects(false);c.setUseCaches(false);
            c.setConnectTimeout(4500);c.setReadTimeout(8000);
            c.setRequestMethod("POST");c.setDoOutput(true);
            c.setFixedLengthStreamingMode(body.length);
            c.setRequestProperty("Content-Type","application/octet-stream");
            c.setRequestProperty("X-KeyFlow","1");
            try(OutputStream o=c.getOutputStream()){o.write(body);}
            int code=c.getResponseCode();
            if(code!=200)return Integer.toString(code);
            return "200:"+Base64.getEncoder().encodeToString(read(c.getInputStream(),66000));
        }finally{c.disconnect();}
    }
}