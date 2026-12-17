package com.mberehulka.printstudio;


import android.os.*;
import android.print.*;
import java.io.*;
import java.util.*;
import java.util.concurrent.*;
import org.json.*;

final class Sheets extends PrintDocumentAdapter {
    final String name;
    final File output;
    final int count;
    final PrintAttributes attrs;
    // Only the Rust job thread reads these requests and writes the output file.
    private final BlockingQueue<Write> writes=new LinkedBlockingQueue<>();
    private volatile boolean finished,aborted,preview;
    private volatile Write active;
    volatile PrintJob job;
    volatile String failure;
    private static final class Write {
        final ParcelFileDescriptor fd;
        final CancellationSignal stop;
        final WriteResultCallback cb;
        final PageRange[] ranges;
        final JSONArray spec;
        Write(ParcelFileDescriptor fd,CancellationSignal stop,WriteResultCallback cb,PageRange[] ranges,JSONArray spec){
            this.fd=fd;this.stop=stop;this.cb=cb;this.ranges=ranges;this.spec=spec;
        }
        void cancel(){
            try{fd.close();}catch(IOException ignored){}
            cb.onWriteCancelled();
        }
    }
    private PrintAttributes selected;

    Sheets(JSONArray a) throws JSONException {
        output=new File(a.getString(1));
        name=a.getString(2);
        count=a.getInt(3);
        JSONArray mm=a.getJSONArray(4);
        int w=(int)Math.round(mm.getDouble(0)*1000/25.4);
        int h=(int)Math.round(mm.getDouble(1)*1000/25.4);
        PrintAttributes.MediaSize media=new PrintAttributes.MediaSize("studio","Print Studio",w,h);
        for(PrintAttributes.MediaSize size:new PrintAttributes.MediaSize[]{
            PrintAttributes.MediaSize.ISO_A3,PrintAttributes.MediaSize.ISO_A4,PrintAttributes.MediaSize.ISO_A5,
            PrintAttributes.MediaSize.ISO_A6,PrintAttributes.MediaSize.NA_LETTER,PrintAttributes.MediaSize.NA_LEGAL}){
            if(Math.abs(size.getWidthMils()-Math.min(w,h))<10 && Math.abs(size.getHeightMils()-Math.max(w,h))<10)
                media=w>h?size.asLandscape():size;
        }
        attrs=new PrintAttributes.Builder().setMediaSize(media).setMinMargins(PrintAttributes.Margins.NO_MARGINS)
            .setColorMode(PrintAttributes.COLOR_MODE_COLOR).setDuplexMode(a.getInt(5)).build();
    }
    @Override public void onLayout(PrintAttributes old,PrintAttributes next,CancellationSignal stop,LayoutResultCallback cb,Bundle extra){
        boolean draft=extra!=null && extra.getBoolean(EXTRA_PRINT_PREVIEW,false);
        boolean changed=preview!=draft || !next.equals(selected);
        selected=next;
        preview=draft;
        if(stop.isCanceled()){cb.onLayoutCancelled();return;}
        String filename=name.toLowerCase(Locale.ROOT).endsWith(".pdf")?name:name+".pdf";
        cb.onLayoutFinished(new PrintDocumentInfo.Builder(filename).setPageCount(count)
            .setContentType(PrintDocumentInfo.CONTENT_TYPE_DOCUMENT).build(),changed);
    }
    @Override public void onWrite(PageRange[] ranges,ParcelFileDescriptor fd,CancellationSignal stop,WriteResultCallback cb){
        PrintAttributes.MediaSize media=selected.getMediaSize();
        if(media==null)media=attrs.getMediaSize();
        PrintAttributes.Margins m=selected.getMinMargins();
        if(m==null)m=PrintAttributes.Margins.NO_MARGINS;
        JSONArray geometry=new JSONArray();
        for(int mils:new int[]{media.getWidthMils(),media.getHeightMils(),m.getLeftMils(),m.getTopMils(),m.getRightMils(),m.getBottomMils()})
            geometry.put(Float.valueOf(mils*0.072f));
        JSONArray pages=new JSONArray();
        for(int i=0;i<count;i++){
            for(PageRange range:ranges)if(range.getStart()<=i && i<=range.getEnd()){pages.put(i);break;}
        }
        Write request=new Write(fd,stop,cb,ranges,new JSONArray().put(geometry).put(pages).put(preview));
        if(finished || aborted || stop.isCanceled())request.cancel();
        else writes.add(request);
    }
    String next() throws Exception {
        if(failure!=null)throw new IOException(failure);
        if(finished || aborted){
            if(aborted || job==null || job.isCancelled() || job.isFailed())return JSONObject.quote("cancel");
            return JSONObject.quote("done");
        }
        active=writes.poll(250,TimeUnit.MILLISECONDS);
        if(active==null)return "null";
        if(active.stop.isCanceled()){active.cancel();active=null;return "null";}
        return active.spec.toString();
    }
    boolean stopped(){return finished || aborted || active==null || active.stop.isCanceled();}
    void complete(String error){
        Write w=active;
        if(w==null)return;
        boolean cancelled=stopped();
        try(OutputStream out=new ParcelFileDescriptor.AutoCloseOutputStream(w.fd)){
            if(!cancelled && error==null){
                try(InputStream in=new FileInputStream(output)){
                    byte[] buf=new byte[65536];
                    int n;
                    while(!stopped() && (n=in.read(buf))!=-1)out.write(buf,0,n);
                }
            }
        }catch(IOException e){error=e.toString();}
        cancelled|=stopped();
        active=null;
        output.delete();
        if(cancelled)w.cb.onWriteCancelled();
        else if(error!=null)w.cb.onWriteFailed(error);
        else w.cb.onWriteFinished(w.ranges);
    }
    void abort(){
        aborted=true;
        if(active!=null)complete("Cancelled");
        Write w;
        while((w=writes.poll())!=null)w.cancel();
    }
    @Override public void onFinish(){
        finished=true;
        Write w;
        while((w=writes.poll())!=null)w.cancel();
    }
}
