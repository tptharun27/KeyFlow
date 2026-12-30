package io.github.tptharun27.keyflow;
import com.google.zxing.*;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import java.util.Collections;

final class Decode {
    static String qr(LuminanceSource image) {
        try {
            BinaryBitmap frame=new BinaryBitmap(new HybridBinarizer(image));
            return new QRCodeReader().decode(frame,Collections.singletonMap(DecodeHintType.TRY_HARDER,true)).getText();
        } catch (Exception e){return null;}
    }
}