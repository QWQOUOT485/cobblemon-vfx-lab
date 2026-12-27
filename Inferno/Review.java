package irisflare;
import java.awt.*;
import java.awt.image.BufferedImage;
import java.util.*;
import java.io.*;
import javax.imageio.ImageIO;
import irisflare.Slide.V;

public class Review implements Slide.Surface, Emitter {
    // Simple test jaw. Ground special angle keys, with a synthetic moving neck.
    static final class Ember {
        V pos,vel;
        double age;
        final double life;
        final boolean hot;
        Ember(V pos,V vel,double life,boolean hot){this.pos=pos;this.vel=vel;this.life=life;this.hot=hot;}
    }
    final ArrayList<Ember> embers=new ArrayList<>();
    int emberSeed=0;
    final Nozzle nozzle=new Nozzle(){
        @Override void flame(V pos,V vel){
            double life=.42+.18*Inferno.rnd(1901+emberSeed++);
            embers.add(new Ember(pos,vel,life,(emberSeed&1)==0));
        }
    };
    public Nozzle nozzle(){return nozzle;}
    static double angle(double t){
        double[] keys={0,.5417,1.1667,1.25,1.4167,1.5417,1.7083,1.9167,2.125,2.4167,2.6667,3};
        double[] values={21.26,12.26,5.54,83.16,85.82,80.82,85.02,79.66,79.36,41.75,27.88,21.26};
        for(int i=1;i<keys.length;i++)if(t<keys[i])
            return values[i-1]+(values[i]-values[i-1])*Inferno.sat((t-keys[i-1])/(keys[i]-keys[i-1]));
        return values[values.length-1];
    }
    void jawBone(V a,V b,int color){
        V w=new V(0,0,.14), u=b.sub(a).cross(w).unit().mul(.055);
        V[] edge={u.add(w),u.sub(w),w.add(u).mul(-1),w.sub(u)};
        for(int i=0;i<4;i++){
            V m=edge[i],n=edge[(i+1)%4];
            quad(a.add(m),a.add(n),b.add(n),b.add(m),color+0x0b0b0b*i);
        }
        quad(b.add(edge[0]),b.add(edge[1]),b.add(edge[2]),b.add(edge[3]),color);
    }
    record Face(int[] x,int[] y,int rgb,double z){}
    ArrayList<Face> faces=new ArrayList<>();
    int view;
    double scale;
    V right,up,eye;
    static final int VARIANT=parseVariant();
    static int parseVariant(){
        String raw=System.getProperty("variant","0").trim();
        if("1".equals(raw))return 1;
        if("2".equals(raw))return 2;
        return 0;
    }
    static int peak=0;
    Review(int view){
        this.view=view;
        nozzle.palette=VARIANT;
        eye=(view==0?new V(-.13,.14,1):view==1?new V(.15,1,.1):new V(-1,.35,.68)).unit();
        right=(view==1?new V(1,0,0):new V(eye.z(),0,-eye.x())).unit();
        up=eye.cross(right).unit();
        scale=view==2?46:63;
    }
    int x(V a){return (int)Math.round(440+scale*right.dot(a.add(4.3,-1.1,0)));}
    int y(V a){return (int)Math.round((view==2?214:178)-scale*up.dot(a.add(4.3,-1.1,0)));}
    public void quad(V a,V b,V c,V d,int color){
        double z=eye.dot(a.add(b).add(c).add(d));
        if(!Double.isFinite(z))throw new AssertionError("invalid geometry");
        faces.add(new Face(new int[]{x(a),x(b),x(c),x(d)},new int[]{y(a),y(b),y(c),y(d)},color,z));
    }
    void line(Graphics2D g,V a,V b){g.drawLine(x(a),y(a),x(b),y(b));}
    void block(double x,double y,double r,double h,int c){
        for(int i=0;i<4;i++){
            V a=new V(x+(i==0||i==3?-r:r),y,i<2?-r:r);
            int k=(i+1)%4;
            V b=new V(x+(k==0||k==3?-r:r),y,k<2?-r:r);
            quad(a,b,b.add(0,h,0),a.add(0,h,0),c+0x070707*i);
        }
        quad(new V(x-r,y+h,-r),new V(x+r,y+h,-r),new V(x+r,y+h,r),new V(x-r,y+h,r),c+0x353535);
    }
    BufferedImage image(int frame,boolean wire){
        faces.clear();
        double t=frame/60.;
        BufferedImage img=new BufferedImage(880,350,BufferedImage.TYPE_INT_RGB);
        Graphics2D g=img.createGraphics();
        g.setPaint(new GradientPaint(0,0,new Color(view==1?0x617c93:0x10101c),0,350,new Color(view==1?0x9eafb7:0x22263c)));
        g.fillRect(0,0,880,350);
        g.setColor(new Color(view==1?0x9babb8:0x36364a));
        for(int i=-20;i<20;i++){
            line(g,new V(i,0,-15),new V(i,0,15));
            line(g,new V(-20,0,i),new V(12,0,i));
        }
        double age=Math.max(0,t-.349),open=Math.toRadians(angle(age))*.5;
        double lean=Inferno.smooth((age-.88)/.37)*(1-Inferno.smooth((age-2.12)/.59));
        double pitch=.62-.60*lean;
        V hinge=new V(-8.6+lean*.73,2.04-.67*lean+.10*Math.sin(t*7),.28*Math.sin(t*4));
        nozzle.mouth=nozzle.special=hinge;
        nozzle.upper=hinge.add(.61*Math.cos(pitch+open),.61*Math.sin(pitch+open),0);
        nozzle.lower=hinge.add(.61*Math.cos(pitch-open),.61*Math.sin(pitch-open),0);
        nozzle.action=age;
        if(frame==0){embers.clear();emberSeed=0;}
        double dt=1/60.,ticks=dt*20.;
        for(int i=embers.size()-1;i>=0;i--){
            Ember e=embers.get(i);
            e.age+=dt;
            if(e.age>=e.life){embers.remove(i);continue;}
            e.pos=e.pos.add(e.vel.mul(ticks));
            e.vel=e.vel.mul(Math.pow(.90,ticks)).add(0,.0012*ticks,0);
        }
        double end=view==2?2.7:1.76;
        new Pulse(this,t,9,1.58,end,false,eye.mul(15),0).play();
        peak=Math.max(peak,faces.size());
        if(!wire){
            block(-9,0,.37,1.33,0x4f374a);
            jawBone(new V(-9,1.22,0),hinge,0x905449);
            block(0,end-.48,.32,.96,0x274055);
            jawBone(hinge,nozzle.upper,0xbe6945);
            jawBone(hinge,nozzle.lower,0xa75434);
        }
        faces.sort(Comparator.comparingDouble(Face::z));
        for(Face f:faces){
            g.setColor(new Color(f.rgb()));
            if(wire)g.drawPolygon(f.x(),f.y(),4);
            else g.fillPolygon(f.x(),f.y(),4);
        }
        if(!wire){
            int emberHot=VARIANT==1?0x1E88FF:VARIANT==2?0xF53D12:0xFF6508;
            int emberCool=VARIANT==1?0x1644B8:VARIANT==2?0xBF122A:0xDD3D08;
            int emberMid=VARIANT==1?0x4BE3FF:VARIANT==2?0xFFC02B:0xFFBC2E;
            int emberBright=VARIANT==1?0xD6F8FF:VARIANT==2?0xFFF0A6:0xFFE87A;
            for(Ember e:embers){
                double lifeK=1-e.age/e.life;
                int px=x(e.pos),py=y(e.pos);
                int p=Math.max(1,(int)Math.round(scale*(.012+.022*lifeK)));
                if(lifeK<.25){
                    g.setColor(new Color(e.hot?emberHot:emberCool));
                    g.fillRect(px-p,py-2*p,2*p,4*p);
                    g.fillRect(px-2*p,py-p,4*p,2*p);
                    g.setColor(new Color(emberMid));
                    g.fillRect(px-p,py-p,2*p,2*p);
                }else{
                    g.setColor(new Color(e.hot?emberHot:emberCool));
                    g.fillRect(px-p,py-3*p,2*p,6*p);
                    g.fillRect(px-2*p,py-2*p,4*p,4*p);
                    g.fillRect(px-3*p,py-p,6*p,2*p);
                    g.setColor(new Color(lifeK>.45?emberBright:emberMid));
                    g.fillRect(px-p,py-2*p,2*p,4*p);
                    g.fillRect(px-2*p,py-p,4*p,2*p);
                }
            }
        }
        g.setFont(new Font("Monospaced",Font.BOLD,15));
        g.setColor(Color.WHITE);
        g.drawString(String.format(Locale.ROOT,"SAN   /   INFERNO      %s       %03d   ·   %.3f s",new String[]{"SIDE","TOP ","3/4 "}[view],frame,t),20,25);
        g.drawString(String.format(Locale.ROOT,"JAW %02.0f deg    %s",angle(age),nozzle.launch<0?"HOLD":nozzle.release<0?"JET":"TAIL"),555,25);
        g.dispose();
        return img;
    }
    static void save(BufferedImage image,String file)throws Exception{ImageIO.write(image,"png",new File("review/"+file+".png"));}
    public static void main(String[] args)throws Exception{
        new File("review").mkdirs();
        Review[] cameras={new Review(0),new Review(1),new Review(2)};
        if(args.length>0){
            BufferedImage maps=new BufferedImage(840,242,1);
            Graphics2D g=maps.createGraphics();
            for(int i=0;i<4;i++){
                for(int y=0;y<192;y++)for(int x=0;x<192;x++){
                    double u=x/192.,v=y/192.;
                    double q=switch(i){case 1->Inferno.mask(u,v);case 2->Inferno.dissolve(u,v);default->.5+.5*Inferno.distort(u,v);};
                    maps.setRGB(i*210+8+x,8+y,i==0?Inferno.tint(Inferno.ramp(.5+.5*Inferno.wave(v)),VARIANT):0x010101*(int)(255*q));
                }
                g.drawString(new String[]{"DIFFUSE","MASK","DISSOLVE","DISTORT"}[i],i*210+8,225);
            }
            g.dispose();save(maps,"channels");
            for(int i=0;i<3;i++){for(int f=0;f<123;f++)cameras[i].image(f,true);save(cameras[i].image(123,true),"wire"+i);}
            return;
        }
        for(int i=0;i<252;i++){
            BufferedImage both=new BufferedImage(880,700,1);
            Graphics2D g=both.createGraphics();
            g.drawImage(cameras[0].image(i,false),0,0,null);
            g.drawImage(cameras[1].image(i,false),0,350,null);
            g.dispose();
            save(both,String.format("f%03d",i));
            BufferedImage angle=cameras[2].image(i,false);
            if(i==91||i==98||i==109||i==124||i==172||i==192)save(angle,"angle"+i);
        }
        System.out.println("Peak "+peak+" quads");
    }
}
