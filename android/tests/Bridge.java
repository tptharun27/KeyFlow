package io.github.tptharun27.keyflow;

import java.io.*;
import java.awt.image.BufferedImage;
import java.util.Base64;
import javax.imageio.ImageIO;
import com.google.zxing.RGBLuminanceSource;

// Desktop JVM fixture only. The production camera only accepts private LAN hosts.
public final class Bridge {
    public static void main(String[] args) throws Exception {
        String host="http://127.0.0.1:"+Integer.parseInt(args[0]);
        BufferedReader reader=new BufferedReader(new InputStreamReader(System.in));
        String line;
        while((line=reader.readLine())!=null) {
            if(line.startsWith("qr ")){
                BufferedImage img=ImageIO.read(new ByteArrayInputStream(Base64.getDecoder().decode(line.substring(3))));
                int w=img.getWidth(), h=img.getHeight();
                String qr=Decode.qr(new RGBLuminanceSource(w,h,img.getRGB(0,0,w,h,null,0,w)));
                if(qr==null||!qr.startsWith(host+"/#kf="))throw new AssertionError("QR decode");
                String valid=qr.replace(host,"http://192.168.0.28:8765");
                if(!"http://192.168.0.28:8765/phone".equals(Link.address(valid)))throw new AssertionError("Private endpoint");
                for(String bad:new String[]{qr,valid+"x",valid.replace("192.168","8.8"),valid.replace("8765","80"),
                        valid.replace("8765","99999"),valid.replace("192.168","172.32"),valid.replace("28:","028:")})
                    if(Link.address(bad)!=null)throw new AssertionError("Bad host accepted");
                System.out.println(qr.substring(qr.length()-64));
            }else System.out.println(Link.post(host+"/phone",line));
        }
    }
}