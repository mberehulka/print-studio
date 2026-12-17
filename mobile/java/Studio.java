package com.mberehulka.printstudio;

import android.app.*;
import android.content.*;
import android.database.Cursor;
import android.graphics.*;
import android.graphics.pdf.*;
import android.net.Uri;
import android.os.*;
import android.print.*;
import android.provider.*;
import android.widget.EditText;
import java.io.*;
import java.nio.ByteBuffer;
import java.nio.file.*;
import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.AtomicInteger;
import org.json.*;

public class Studio extends NativeActivity {
    private final Queue<JSONArray> events = new ConcurrentLinkedQueue<>();
    private final Map<Integer,PdfRenderer> docs = new ConcurrentHashMap<>();
    private final AtomicInteger ids = new AtomicInteger();
    private final ExecutorService io = Executors.newSingleThreadExecutor();
    private volatile Uri exportTree, exportPdf;
    private volatile Sheets sheets;
    private final Updates updates=new Updates(this);
    private volatile boolean documentOpened;

    boolean idleForUpdate(){return !documentOpened;}
    @Override protected void onResume(){
        super.onResume();
        updates.resume();
    }
    @Override protected void onPause(){
        updates.pause();
        super.onPause();
    }
    @Override protected void onDestroy(){
        updates.close();
        super.onDestroy();
    }

    @Override public void onCreate(Bundle state) {
        documentOpened=!Intent.ACTION_MAIN.equals(getIntent().getAction());
        super.onCreate(state);
        getWindow().getDecorView().setOnApplyWindowInsetsListener((view,insets)->{
            events.add(new JSONArray().put(7).put(new JSONArray().put(insets.getSystemWindowInsetLeft())
                .put(insets.getSystemWindowInsetTop()).put(insets.getSystemWindowInsetRight()).put(insets.getSystemWindowInsetBottom())));
            return view.onApplyWindowInsets(insets);
        });
        receive(getIntent());
    }
    @Override public void onNewIntent(Intent intent) {
        super.onNewIntent(intent);
        receive(intent);
    }
    private void receive(Intent intent) {
        if (Intent.ACTION_VIEW.equals(intent.getAction()) || Intent.ACTION_SEND.equals(intent.getAction())
                || Intent.ACTION_SEND_MULTIPLE.equals(intent.getAction())) importFiles(1,intent);
    }
    private void pick(int mode) {
        boolean tree = mode==2 || mode==5;
        Intent intent = new Intent(tree?Intent.ACTION_OPEN_DOCUMENT_TREE:Intent.ACTION_OPEN_DOCUMENT);
        if (!tree) {
            intent.addCategory(Intent.CATEGORY_OPENABLE);
            intent.setType(mode==3?"image/png":mode==4?"image/*":"*/*");
            intent.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, mode!=3);
        }
        startActivityForResult(intent,mode);
    }
    @Override protected void onActivityResult(int mode,int result,Intent data) {
        super.onActivityResult(mode,result,data);
        if(mode==Updates.PERMISSION){updates.permissionResult();return;}
        if(result==RESULT_OK && data!=null) importFiles(mode,data);
    }
    private void importFiles(int mode,Intent intent) {
        documentOpened=true;
        io.execute(()->{
            try {
                Uri uri=intent.getData();
                List<Uri> files=new ArrayList<>();
                if(mode==5 || mode==8) {
                    if(uri==null || !"content".equals(uri.getScheme()))throw new IOException("Invalid destination");
                    if(mode==5)exportTree=uri;else exportPdf=uri;
                    events.add(new JSONArray().put(5).put(new JSONArray().put(temp().toString())));
                    return;
                }
                if(mode==2){
                    Uri children=DocumentsContract.buildChildDocumentsUriUsingTree(uri,DocumentsContract.getTreeDocumentId(uri));
                    try(Cursor c=getContentResolver().query(children,new String[]{"document_id","mime_type","_display_name"},null,null,null)){
                        while(c.moveToNext()) if(c.getString(1).startsWith("image/") || c.getString(2).matches("(?i).*\\.(qoi|tga|webp|tiff?|heic)$"))
                            files.add(DocumentsContract.buildDocumentUriUsingTree(uri,c.getString(0)));
                    }
                }else if(intent.getClipData()!=null){
                    ClipData clip=intent.getClipData();
                    for(int i=0;i<clip.getItemCount();i++) files.add(clip.getItemAt(i).getUri());
                }else if(uri!=null) files.add(uri);
                else if(Intent.ACTION_SEND_MULTIPLE.equals(intent.getAction())) files.addAll(intent.<Uri>getParcelableArrayListExtra(Intent.EXTRA_STREAM));
                else files.add(intent.getParcelableExtra(Intent.EXTRA_STREAM));

                JSONArray paths=new JSONArray();
                File dir=mode==3?Files.createTempDirectory(getFilesDir().toPath(),"watermark").toFile():temp();
                for(Uri u:files){
                    if(u==null || !"content".equals(u.getScheme())) throw new IOException("Expected a document URI");
                    String name="document";
                    try(Cursor c=getContentResolver().query(u,new String[]{OpenableColumns.DISPLAY_NAME},null,null,null)){
                        if(c!=null && c.moveToFirst() && c.getString(0)!=null) name=c.getString(0);
                    }
                    name=name.replace('/','_').replace('\\','_');
                    if(name.isEmpty() || name.equals(".") || name.equals("..")) throw new IOException("Invalid file name");
                    if(!name.contains(".")){
                        String mime=getContentResolver().getType(u);
                        if("application/pdf".equals(mime)) name+=".pdf";
                        else if("application/epub+zip".equals(mime)) name+=".epub";
                        else if(mime!=null && mime.startsWith("image/")) name+=".jpg";
                        else name+=".cbz";
                    }
                    File file=new File(dir,name);
                    for(int i=1;file.exists();i++)file=new File(dir,i+"-"+name);
                    try(InputStream in=getContentResolver().openInputStream(u)){Files.copy(in,file.toPath());}
                    paths.put(file.toString());
                }
                if(paths.length()==0)throw new IOException("No pictures found");
                events.add(new JSONArray().put(mode).put(paths));
            }catch(Exception e){error(e);}
        });
    }
    private void error(Exception e){events.add(new JSONArray().put(0).put(e.toString()));}
    private File temp() throws IOException{return Files.createTempDirectory(getCacheDir().toPath(),"job").toFile();}
    private void destination(String format,String filename) {
        if(!format.equals("PDF")){pick(5);return;}
        Intent create=new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
            .setType("application/pdf").putExtra(Intent.EXTRA_TITLE,filename);
        startActivityForResult(create,8);
    }
    private void copy(File source,Uri dest) throws IOException {
        if(dest==null)throw new IOException("No destination");
        try(OutputStream out=getContentResolver().openOutputStream(dest,"wt")){
            if(out==null)throw new IOException("Unable to open destination");
            Files.copy(source.toPath(),out);
        }
    }
    private void exportImage(File source,String name,String ext) throws Exception {
        Uri tree=exportTree;
        Uri root=DocumentsContract.buildDocumentUriUsingTree(tree,DocumentsContract.getTreeDocumentId(tree));
        Uri dest=DocumentsContract.createDocument(getContentResolver(),root,ext.equals("png")?"image/png":"image/jpeg",name);
        copy(source,dest);
    }
    private void keyboard(boolean password) {
        EditText text=new EditText(this);
        if(password)text.setInputType(129);
        AlertDialog dialog=new AlertDialog.Builder(this).setTitle("Print Studio").setView(text)
            .setPositiveButton(android.R.string.ok,(d,i)->events.add(new JSONArray().put(6).put(text.getText().toString())))
            .setNegativeButton(android.R.string.cancel,(d,i)->events.add(new JSONArray().put(6)))
            .setOnCancelListener(d->events.add(new JSONArray().put(6))).create();
        text.requestFocus();
        dialog.getWindow().setSoftInputMode(5);
        dialog.show();
    }
    private JSONArray openPdf(String path,String password)throws Exception{
        ParcelFileDescriptor fd=ParcelFileDescriptor.open(new File(path),ParcelFileDescriptor.MODE_READ_ONLY);
        PdfRenderer doc;
        try {
            doc=Build.VERSION.SDK_INT>=35 && !password.isEmpty()
                ?new PdfRenderer(fd,new LoadParams.Builder().setPassword(password).build()):new PdfRenderer(fd);
        } catch(SecurityException e){
            fd.close();
            throw new IOException(Build.VERSION.SDK_INT>=35?"password":"Encrypted PDFs require Android 15 or later");
        } catch(Exception e){fd.close();throw e;}
        try {
            int count=doc.getPageCount();
            if(count<1)throw new IOException("Empty PDF");
            JSONArray first=measure(doc,0);
            int id=ids.incrementAndGet();
            docs.put(id,doc);
            return new JSONArray().put(id).put(count).put(first);
        }catch(Exception e){doc.close();throw e;}
    }
    private JSONArray measure(PdfRenderer doc,int i)throws IOException{
        try(PdfRenderer.Page page=doc.openPage(i)){
            if(page.getWidth()<=0 || page.getHeight()<=0)throw new IOException("Invalid PDF page size");
            return new JSONArray().put(page.getWidth()).put(page.getHeight());
        }
    }
    private void render(JSONArray a,ByteBuffer buffer)throws Exception{
        try(PdfRenderer.Page page=docs.get(a.getInt(1)).openPage(a.getInt(2))){
            JSONArray r=a.getJSONArray(3);
            int w=a.getInt(4),h=a.getInt(5);
            Bitmap bm=Bitmap.createBitmap(w,h,Bitmap.Config.ARGB_8888);
            try{
                bm.eraseColor(Color.WHITE);
                Matrix m=new Matrix();
                m.setRectToRect(new RectF((float)r.getDouble(0)*page.getWidth(),(float)r.getDouble(1)*page.getHeight(),
                    (float)r.getDouble(2)*page.getWidth(),(float)r.getDouble(3)*page.getHeight()),new RectF(0,0,w,h),Matrix.ScaleToFit.FILL);
                page.render(bm,null,m,PdfRenderer.Page.RENDER_MODE_FOR_PRINT);
                bm.copyPixelsToBuffer(buffer);
            }finally{bm.recycle();}
        }
    }
    public String command(String request,ByteBuffer buffer) {
        try{
            JSONArray a=new JSONArray(request);
            switch(a.getString(0)){
                case "init":return new JSONArray().put(getFilesDir().toString()).put(Locale.getDefault().getLanguage()).toString();
                case "updates":
                    boolean manual=a.getBoolean(1),auto=a.getBoolean(2),pt=a.getBoolean(3);
                    runOnUiThread(()->updates.check(manual,auto,pt));break;
                case "poll":return String.valueOf(events.poll());
                case "pick":int mode=a.getInt(1);runOnUiThread(()->pick(mode));break;
                case "keyboard":boolean password=a.getBoolean(1);runOnUiThread(()->keyboard(password));break;
                case "temp":return JSONObject.quote(temp().toString());
                case "destination":
                    String format=a.getString(1),filename=a.getString(2);
                    runOnUiThread(()->destination(format,filename));break;
                case "pdfExport":copy(new File(a.getString(1)),exportPdf);break;
                case "imageExport":exportImage(new File(a.getString(1)),a.getString(2),a.getString(3));break;
                case "measure":return measure(docs.get(a.getInt(1)),a.getInt(2)).toString();
                case "pdf":return openPdf(a.getString(1),a.getString(2)).toString();
                case "close":docs.remove(a.getInt(1)).close();break;
                case "render":render(a,buffer);break;
                case "size":
                    BitmapFactory.Options opt=new BitmapFactory.Options();
                    opt.inJustDecodeBounds=true;
                    BitmapFactory.decodeFile(a.getString(1),opt);
                    if(opt.outWidth<=0 || opt.outHeight<=0)throw new IOException("Unsupported image");
                    return new JSONArray().put(opt.outWidth).put(opt.outHeight).toString();
                case "photo":
                    BitmapFactory.Options opts=new BitmapFactory.Options();
                    opts.inPremultiplied=false;
                    opts.inPreferredConfig=Bitmap.Config.ARGB_8888;
                    if(a.getBoolean(2))opts.inPreferredColorSpace=ColorSpace.get(ColorSpace.Named.SRGB);
                    Bitmap photo=BitmapFactory.decodeFile(a.getString(1),opts);
                    if(photo==null)throw new IOException("Cannot decode image");
                    try{photo.copyPixelsToBuffer(buffer);}finally{photo.recycle();}
                    break;
                case "next":return sheets.next();
                case "stopped":return String.valueOf(sheets.stopped());
                case "complete":sheets.complete(a.isNull(1)?null:a.getString(1));break;
                case "abort":sheets.abort();break;
                case "print":
                    Sheets batch=new Sheets(a);
                    sheets=batch;
                    runOnUiThread(()->{
                        try{
                            batch.job=getSystemService(PrintManager.class).print(batch.name,batch,batch.attrs);
                            if(batch.job==null)batch.failure="Android printing unavailable";
                        }catch(Exception e){batch.failure=e.toString();}
                    });
                    break;
            }
            return "null";
        }catch(Exception | OutOfMemoryError e){
            return "{\"error\":"+JSONObject.quote(e.getMessage()==null?e.toString():e.getMessage())+"}";
        }
    }
}
