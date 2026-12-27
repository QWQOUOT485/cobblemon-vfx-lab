package irisflare;

import static java.lang.Math.*;
import irisflare.Slide.V;
import irisdrive.Impulse;

/** Unlit faceted flame in SAN shot coordinates. All units in blocks. */
public final class VfxInferno {
    static final int INK=0x570C12, RED=0xC5220B, FIRE=0xFF6508, SUN=0xFFD447, HOT=0xFFFCE8;
    static final double TAU=2*PI;
    // Convert the four local flash frames through the same retime as Pulse.
    static final double FLASH=Impulse.FLAMETHROWER.sample(61/60.0);
    static final double INVERT=Impulse.FLAMETHROWER.sample(63/60.0);
    static final double CLEAR=Impulse.FLAMETHROWER.sample(65/60.0);
    final Pulse p;
    final V root,target,axis,up,side,inlet;
    final boolean live;
    final double t,size,travel;
    final int mode,palette;
    static double sat(double x){return max(0,min(1,x));}
    static double smooth(double x){x=sat(x);return x*x*(3-2*x);}
    static double rnd(int n){int x=n*0x9e3779b9;x=(x^(x>>>16))*0x7feb352d;return ((x^(x>>>15))&65535)/65536.;}
    static double wave(double x){return sin(TAU*x);}
    // Tileable procedural channels, sampled in moving UVs by the mesh.
    static double distort(double u,double v){return .6*wave(2*u+v)+.4*wave(3*u-2*v);}
    static double dissolve(double u,double v){return .5+.26*wave(u+3*v+.16*wave(u-v))+.15*wave(3*u-5*v)+.09*wave(7*u+v);}
    static double mask(double u,double v){return sat(.52+.6*wave(2*v+u+.14*distort(u,v)));}
    static int ramp(double x){return x<.13?INK:x<.34?RED:x<.58?FIRE:x<.78?SUN:HOT;}
    static int tint(int rgb,int palette){
        if(palette==1)return switch(rgb){
            case INK->0x0B1A47;
            case RED->0x1644B8;
            case FIRE->0x1E88FF;
            case SUN->0x4BE3FF;
            case HOT->0xE8FAFF;
            default->rgb;
        };
        if(palette==2)return switch(rgb){
            case INK->0x470714;
            case RED->0xBF122A;
            case FIRE->0xF53D12;
            case SUN->0xFFC02B;
            case HOT->0xFFF9EE;
            default->rgb;
        };
        return rgb;
    }

    public static void render(Pulse p){
        if(p.d<=.01)return;
        VfxNozzle pose=p.q instanceof VfxEmitter emitter?emitter.vfx$nozzle():null;
        double time=pose==null?p.t:pose.update(((VfxPulseAccess)(Object)p).vfx$infernoTime(),p.along(0));
        if(time<=0 || time>=p.duration() || (pose!=null && pose.finished))return;
        VfxInferno effect=new VfxInferno(p,pose,time);
        effect.draw();
        if(pose!=null)pose.emit(effect);
    }
    VfxInferno(Pulse p,VfxNozzle pose,double time){
        this.p=p;t=time;live=pose!=null; inlet=live?pose.inlet:null;
        palette=pose==null?0:pose.palette;
        root=pose==null?p.along(0):pose.root;target=p.along(1);
        V delta=target.sub(root);
        axis=delta.len()>.0001?delta.unit():new V(1,0,0);
        V across=axis.cross(new V(0,1,0));
        side=across.len()>.001?across.unit():new V(0,0,1);
        up=side.cross(axis).unit();
        size=min(1.26,max(.28,target.sub(root).len()*.18));
        travel=sat((t-p.launch())/(p.hit()-p.launch()));
        if(live && pose.launch<0)mode=0;
        else if(pose==null)mode=t<FLASH||t>=CLEAR?0:t<INVERT?1:2;
        else {
            double frames=(((VfxPulseAccess)(Object)p).vfx$infernoTime()-pose.launch-.25)*60+1e-7;
            mode=frames<0||frames>=4?0:frames<2?1:2;
        }
    }
    V radial(double a){return up.mul(cos(a)).add(side.mul(sin(a)));}
    void face(V a,V b,V c,V d,int rgb){
        p.quad(a,b,c,d,tint(rgb,palette));
    }
    int flash(int rgb,boolean edge){
        if(mode==0)return rgb;
        return (mode==1)==edge?0xffffff:0x030306;
    }
    // Two intersecting diamond planes give a spark thickness along its whole flight.
    void shard(V origin,V delta,double width,int color){
        V tip=origin.add(delta),mid=origin.add(delta.mul(.37));
        V n=delta.cross(side);
        if(n.len()<1e-5)n=delta.cross(axis);
        if(n.len()<1e-6 || width<.001)return;
        V w=n.unit().mul(width);
        face(origin,mid.add(w),tip,mid.sub(w),color);
        V h=delta.cross(w).unit().mul(width*.76);
        face(origin,mid.add(h),tip,mid.sub(h),color);
    }
    void ring(V center,double r,double width,double spin,int color,int breaks){
        int count=p.lite?24:48;
        for(int j=0;j<count;j++){
            double f=(double)j/count,k=(f*breaks)%1;
            if(k>.79)continue;
            double w=width*(.22+.78*sin(PI*k/.8));
            double tilt=t<p.launch()?(.60*wave(spin*.15+.13)):.16;
            V a=radial(spin+TAU*f).add(axis.mul(tilt*cos(spin+TAU*f)));
            V b=radial(spin+TAU*(j+1)/count).add(axis.mul(tilt*cos(spin+TAU*(j+1)/count)));
            face(center.add(a.mul(r)),center.add(b.mul(r)),center.add(b.mul(r+w)),center.add(a.mul(r+w)),color);
        }
    }
    void charge(){
        double u=t/p.launch();
        for(int i=0;i<(p.lite?13:28);i++){
            double age=(u*1.8+rnd(i))%1;
            double a=i*2.4+age*1.5;
            double r=size*(1-age)*min(1,u*4)*(live?.57:1.15);
            V source=root.add(radial(a).mul(r)).add(axis.mul((.45+wave(i*.23)*.61)*r));
            shard(source,root.sub(source).mul(.32),.026*size*sin(PI*age),i%3==0?FIRE:SUN);
        }
        if(live)return;
        double heat=smooth(u*1.2)*1.23;
        for(int i=0;i<12;i++){
            V dir=radial(i*TAU/12+u*5).add(axis.mul(wave(i*.37+u)));
            shard(root.sub(dir.mul(.12*size*heat)),dir.mul((.25+.13*wave(i*.41+t*5))*size*heat),.105*size*heat,i%3==0?FIRE:SUN);
        }
        if(u>.55){
            double a=sat((u-.55)/.45);
            ring(root,size*(1.09-.87*a),size*.086,u*6,SUN,3);
            ring(root.add(axis.mul(size*.16)),size*(.84-.55*a),size*.065,-u*5,HOT,4);
            shard(root.sub(axis.mul(size*.25*a)),axis.mul(size*1.08*a),size*.092,HOT);
            shard(root.sub(up.mul(size*.55*a)),up.mul(size*1.1*a),size*.104,HOT);
            shard(root.sub(side.mul(size*.55*a)),side.mul(size*1.1*a),size*.104,HOT);
        }
    }
    double pressure(double f){
        double phase=(t-.68)*2.6-f*1.38;
        return pow(.5+.5*wave(phase),5);
    }
    V along(double f){return root.add(target.sub(root).mul(f));}
    V center(double f){
        double swing=.062*size*sin(PI*f);
        return along(f).add(up.mul(swing*wave(2*f-3*t))).add(side.mul(swing*wave(f-2*t)));
    }
    double radius(double f){
        return size*((.11+.30*f+.048*wave(2*f-2.4*t)+.13*pressure(f)+.08*pow(f,5))*(.48+.52*smooth(f*9))*(1-.65*smooth((f-.87)/.13)));
    }
    void jet(){
        double tail=smooth((t-3.18)/.56);
        if(tail>=travel)return;
        int steps=p.lite?17:32, sides=p.lite?6:9;
        // White core; broken, flame-shaped mantles independently peel downstream.
        for(int layer=0;layer<4;layer++){
            V[] prev=new V[sides+1],row=new V[sides+1];
            for(int i=0;i<=steps;i++){
                double f=tail+(travel-tail)*i/steps;
                double u=1.65*f-1.78*t;
                double head=travel<1?smooth((travel-f)*13):1;
                double base=tail>0?smooth((f-tail)*7):1;
                double r=radius(f)*(.67+.34*layer)*sqrt(head*base);
                V c=center(f);
                for(int j=0;j<=sides;j++){
                    double v=(double)j/sides+layer*.19;
                    double uv=u+.13*distort(u,v);
                    double noise=dissolve(uv,v);
                    double angle=TAU*v+f*2.8-t*2+.15*distort(u,v);
                    double spike=layer*.20*(noise-.25);
                    double cut=mask(uv,v)+.34*noise;
                    double crest=layer==0?0:smooth((cut-.41-.15*layer)*2);
                    double lean=size*layer*.15*crest*base*head*sat((travel-f)*7);
                    if(layer>0)spike+=.22*crest-.13;
                    row[j]=c.add(radial(angle).mul(r*(1+spike))).add(axis.mul(lean)).add(0,layer*.034*size*noise,0);
                    if(i==0||j==0)continue;
                    if(layer==0 && tail>0 && noise<.72*(1-smooth((f-tail)*4)))continue;
                    if(layer!=0 && cut<.22+layer*.265+.36*tail+.25*smooth((f-.78)/.2))continue;
                    double light=.82-.195*layer+.26*(noise-.5)+.10*pressure(f)-.085*(layer==3?1:0);
                    int col=ramp(light);
                    if(f>.82)col=flash(col,layer<2);
                    face(prev[j-1],prev[j],row[j],row[j-1],col);
                }
                V[] temp=prev;prev=row;row=temp;
            }
        }
        // Detached tapered crests, pointing downrange and lifting off the mantle.
        for(int j=0;j<(p.lite?18:36);j++){
            double f=(rnd(91+j)+t*(.88+.42*rnd(j)))%1;
            if(f<=tail||f>=travel)continue;
            double a=j*2.4+f*1.7;
            double power=sat((travel-f)*8)*sat((f-tail)*12);
            V dir=radial(a);
            double rr=radius(f)*power;
            V start=center(f).add(dir.mul(rr*1.14));
            V delta=center(min(travel,f+.08+.1*rnd(j))).sub(center(f)).add(dir.mul(rr*.93)).add(0,.22*size,0);
            int col=j%4==0?SUN:j%3==0?RED:FIRE;
            shard(start,delta,rr*.26*power,f>.82?flash(col,j%3==0):col);
        }
        // Detached hot ember slipstream outside the mantle silhouette.
        double shotLen=target.sub(root).len();
        for(int i=0;i<(p.lite?140:200);i++){
            double s1=rnd(401+i),s2=rnd(607+i),s3=rnd(811+i),s4=rnd(919+i);
            boolean flake=i%13==0,flame=!flake&&i%3==0;
            double speed=flake?1.05+.55*s1:flame?.68+.52*s1:.78+.62*s1;
            double life=(t*speed+s2*2.3)%1;
            double f0=.095+.56*s3;
            double span=min(.955-f0,.22+.36*s4);
            if(span<=.04)continue;
            double f=f0+life*span;
            if(f<=max(.09,tail)||f>=min(.96,travel))continue;
            double env=smooth((f-max(.09,tail))*10)*smooth((min(.96,travel)-f)*11)
                *smooth(life/.16)*(1-smooth((life-.68)/.32));
            if(env<.02)continue;
            double rr=radius(f);
            double a=(i%5)*1.256+.52*(rnd(541+i)-.5)+f*2.1-t*.65+(.35+.30*s3)*life;
            V dir=radial(a);
            double distR=rr*(1.58+(1.02+.24*rnd(1031+i))*smooth(life));
            double lift=size*(.04+.26*life+.20*life*life)*(.55+.75*rnd(1151+i));
            V pos=center(f).add(dir.mul(distR)).add(0,lift,0);
            V tangent=axis.add(dir.mul(.18+.16*life)).add(0,.14+.28*life,0).unit();
            double s5=rnd(1217+i),s6=rnd(1291+i);
            double w=size*env*(flake?.042+.016*s5:flame?.026+.016*s5:.016+.010*s5);
            double len=size*(.45+.55*env)*(flake?.22+.14*s6:flame?.13+.11*s6:.08+.09*s6);
            len=min(len,max(0,(min(.99,travel)-f)*shotLen));
            if(len<.002)continue;
            V delta=tangent.mul(len);
            if(flake||flame){
                int outer=life>.68?RED:FIRE;
                int core=life<.35?HOT:SUN;
                shard(pos,delta,w,f>.82?flash(outer,false):outer);
                shard(pos.add(delta.mul(.08)),delta.mul(.72),w*.58,f>.82?flash(core,true):core);
            }else{
                int col=life<.28?HOT:life<.74?SUN:FIRE;
                shard(pos,delta,w,f>.82?flash(col,true):col);
            }
        }
    }
    // Lift broad flakes along a ballistic path. Offset births follow the dying root.
    void shed(){
        for(int i=0;i<(p.lite?84:120);i++){
            double origin=.08+.86*rnd(i+157);
            double born=3.04+origin*.46-.09*rnd(i+18);
            double lifetime=min(.36+.28*rnd(i+121),4.14-born);
            if(lifetime<=.08)continue;
            double k=(t-born)/lifetime;
            if(k<=0||k>=1)continue;
            V dir=radial(2.4*i+.35*wave(i*.31));
            V a=along(origin).add(dir.mul(size*(.28+k*.56)))
                .add(axis.mul(size*k*(.57+rnd(i+13)))).add(0,size*(k*.58+k*k*.97),0);
            double env=smooth(k/.14)*(1-smooth((k-.52)/.48));
            double sc=rnd(i+50),sv=rnd(i+211);
            double w=size*env*(sc<.35?.026+.034*sv:sc<.82?.052+.068*sv:.095+.065*sv);
            V tongue=axis.mul((1-k)*.55).add(0,.21+.46*k,0).add(dir.mul(.18));
            shard(a,tongue.mul(w*5),w,k<.48?FIRE:k<.84?RED:INK);
            shard(a,tongue.mul(w*3),w*.73,k<.35?HOT:k<.7?SUN:FIRE);
        }
        // Tiny rising glowing cinders after detachment; all visibly expire before t=4.18.
        for(int i=0;i<(p.lite?78:110);i++){
            double origin=.08+.86*rnd(i+613);
            double born=3.08+origin*.42+.12*rnd(i+677);
            double lifetime=min(.30+.26*rnd(i+733),4.15-born);
            if(lifetime<=.08)continue;
            double k=(t-born)/lifetime;
            if(k<=0||k>=1)continue;
            V dir=radial(2.4*i+1.1*rnd(i+751));
            double sway=.055*size*sin(k*TAU*(1.2+rnd(i+907))+i);
            V c=along(origin).add(dir.mul(size*(.22+(.48+.32*rnd(i+797))*k)))
                .add(axis.mul(size*(.22+.42*rnd(i+853))*(k-.35*k*k)))
                .add(0,size*(.65*k+(.95+.75*rnd(i+953))*k*k),0).add(side.mul(sway));
            double env=smooth(k/.12)*(1-smooth((k-.45)/.55));
            double cw=size*(.011+.015*rnd(i+991))*env;
            double cl=size*(.032+.046*rnd(i+1019))*(.45+.55*env);
            V drift=dir.mul(.16*(1-k)).add(axis.mul(.18*(1-k))).add(0,.85+.45*k,0).unit();
            double glow=1-k+.22*wave(t*(4+3*rnd(i+1063))+i*.37);
            shard(c,drift.mul(cl),cw,glow>.68?HOT:glow>.42?SUN:glow>.18?FIRE:RED);
        }
    }
    void impact(){
        double age=t-p.hit();
        double relief=1-smooth((age-2.27)/.46);
        double kick=exp(-max(0,age)*5);
        double force=size*(.67+kick*.52+.18*pressure(1))*relief;
        if(mode!=0){
            for(int j=0;j<19;j++){
                V dir=radial(j*2.4);
                V from=target.add(dir.mul(size*.18));
                V spear=dir.mul(size*(.64+.94*rnd(785+j))).add(axis.mul(size*(rnd(450+j)-.47)*1.25));
                shard(from,spear,size*.145,flash(RED,false));
                shard(from.add(axis.mul(.08*size)),spear.mul(1.17),size*.045,flash(SUN,true));
            }
        }
        if(age>=0 && age<.44){
            ring(target.add(axis.mul(-.1)),size*(.64+1.7*sqrt(age/.44)),size*.15*(1-age/.44),age*3,flash(SUN,true),5);
        }
        // Staggered radial fan of red-orange chips with hot centers along ballistic paths.
        if(age>=0 && age<.85){
            for(int j=0;j<(p.lite?50:72);j++){
                double delay=.02+.18*rnd(1409+j);
                double flight=.36+.28*rnd(1483+j);
                double k=(age-delay)/flight;
                if(k<=0||k>=1)continue;
                double a=(j%8)*(TAU/8)+(rnd(1543+j)-.5)*.48+.12*wave(j*.37);
                double spd=1.65+1.85*rnd(1601+j),vy0=1.05+.75*rnd(1721+j),g=1.85;
                V vel=radial(a).mul(spd).add(axis.mul(-.35-.95*rnd(1663+j)));
                V at=target.add(vel.mul(size*(.08+k*(.85+.15*kick)))).add(0,size*(vy0*k-g*k*k),0);
                V dir=vel.add(0,vy0-2*g*k,0).unit();
                double env=smooth(k/.08)*(1-smooth((k-.58)/.42));
                double w=size*(.048+.055*rnd(1777+j))*env;
                V chip=dir.mul(size*(.18+.26*rnd(1823+j))*(.55+.45*env));
                shard(at,chip,w,flash(j%3==0?RED:FIRE,false));
                shard(at.add(chip.mul(.08)),chip.mul(.78),w*.62,flash(k<.38?HOT:SUN,true));
            }
        }
        for(int j=0;j<(p.lite?14:27);j++){
            double life=(age*2.5+rnd(j+19))%1;
            if(life<0)continue;
            V spoke=radial(j*2.4+life*.5).add(axis.mul(rnd(50+j)*1.1-.78));
            V from=target.add(spoke.mul(.21*force));
            V extension=spoke.mul(force*(.45+1.03*rnd(j+93))*sin(PI*life)).add(0,force*life*.94,0);
            double w=force*(1-life)*.27;
            shard(from,extension,w,flash(j%3==0?RED:FIRE,false));
            shard(from,extension.mul(.8),w*.82,flash(j%2==0?HOT:SUN,true));
        }
        for(int j=0;j<(p.lite?130:186);j++){
            double delay=(j%3==0?.08:.82)*rnd(319+j);
            double flight=.5+.35*rnd(j+8);
            double cycle=max(0,floor((age-delay)/.86));
            double born=delay+cycle*.86;
            double k=(age-born)/flight;
            if(k<=0||k>=1||born>2.52)continue;
            V vel=radial(2.4*j).mul(1.1+rnd(j)*1.38).add(axis.mul(1.8*rnd(j+90)-1.24));
            V at=target.add(vel.mul(size*k)).add(0,size*(1.48*k-1.24*k*k),0);
            double env=smooth(k/.06)*(1-k)*relief;
            V delta=vel.add(0,1.48-2.48*k,0).mul(size*.205*env);
            double w=size*(.032+.038*rnd(j+401))*env;
            if(j%3==0)shard(at,delta.mul(1.12),w*1.22,flash(k<.55?FIRE:RED,false));
            shard(at,delta,w,flash(k<.4?HOT:k<.75?SUN:FIRE,true));
        }
    }
    void draw(){
        if(t<p.launch()){charge();return;}
        double age=t-p.launch();
        if(age<.16){
            double snap=(1-age/.16)*(live?.36:1);
            shard(root.sub(up.mul(size*.55*snap)),up.mul(size*1.1*snap),size*.104*snap,HOT);
            shard(root.sub(axis.mul(size*.25*snap)),axis.mul(size*1.08*snap),size*.092*snap,HOT);
        }
        if(age<.28)ring(root.add(axis.mul(size*age)),size*(.24+age*3.4),.12*size*(1-age/.28),age*4,SUN,3);
        if(inlet!=null && t<3.18){
            V feed=root.sub(inlet);
            double width=min(size*.07,feed.len()*.21);
            V seed=inlet.add(feed.mul(.13));
            V flame=feed.mul(.87).add(axis.mul(width*1.6));
            shard(seed,flame,width*1.38,SUN);
            shard(seed,flame.mul(1.03),width,HOT);
        }
        jet();
        if(t>2.94)shed();
        if(t>=p.hit()-1e-8 || mode!=0)impact();
    }
}
