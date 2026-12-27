package irisflare;

import irisflare.Slide.V;
import static java.lang.Math.*;

/** One animation gate per cast. All positions are in the original shot's local frame. */
public class VfxNozzle {
    V root, inlet, mouth, upper, lower, special, head;
    double action=-1, duration=3, launch=-1, release=-1, low=Double.POSITIVE_INFINITY, peak=0;
    boolean jawDriven, finished;
    double high=0;
    int emitted=-1, palette=0;
    void read(double now) {}
    void flame(V pos,V vel) {}
    void emit(VfxInferno fx){
        if(fx==null || finished || launch<0 || fx.mode!=0 || fx.t<fx.p.launch() || fx.t>=3.70)return;
        double infernoTime=((VfxPulseAccess)(Object)fx.p).vfx$infernoTime();
        double elapsed=infernoTime-launch;
        if(!Double.isFinite(elapsed) || elapsed<0)return;
        int tick=(int)floor(elapsed*20+1e-6);
        if(tick<=emitted)return;
        emitted=tick;
        int seed=tick*97+13;
        double tail=VfxInferno.smooth((fx.t-3.18)/.56);
        double lo=max(.20,tail+.035);
        double hi=min(.91,fx.travel-.025);
        if(hi>lo){
            int count=6+(int)(VfxInferno.rnd(seed)*3);
            for(int i=0;i<count;i++){
                int k=seed+i*17;
                double f=lo+(hi-lo)*(i+VfxInferno.rnd(k+1))/count;
                double angle=i*2.399963229728653+tick*1.13+(VfxInferno.rnd(k+3)-.5)*.65;
                V dir=fx.radial(angle);
                double env=sqrt(VfxInferno.sat((fx.travel-f)*13)*VfxInferno.sat((f-tail)*7));
                double r=fx.radius(f)*env*(1.62+.54*VfxInferno.rnd(k+5));
                V pos=fx.center(f).add(dir.mul(r)).add(0,.03*fx.size*VfxInferno.rnd(k+7),0);
                double down=.028+.037*VfxInferno.rnd(k+9);
                double out=.008+.018*VfxInferno.rnd(k+11);
                double lift=.012+.022*VfxInferno.rnd(k+13);
                flame(pos,fx.axis.mul(down).add(dir.mul(out)).add(0,lift,0));
            }
        }
        if(fx.t>=fx.p.hit() && elapsed>=.25){
            int hitCount=3+(int)(VfxInferno.rnd(seed+401)*2);
            for(int i=0;i<hitCount;i++){
                int k=seed+403+i*19;
                double angle=i*(VfxInferno.TAU/hitCount)+tick*1.37+(VfxInferno.rnd(k)-.5)*.8;
                V dir=fx.radial(angle);
                double r=fx.size*(.22+.52*VfxInferno.rnd(k+1));
                double back=fx.size*(.05+.22*VfxInferno.rnd(k+2));
                V pos=fx.target.add(dir.mul(r)).sub(fx.axis.mul(back)).add(0,fx.size*(.04+.18*VfxInferno.rnd(k+3)),0);
                double out=.020+.038*VfxInferno.rnd(k+4);
                double kick=.008+.028*VfxInferno.rnd(k+5);
                double lift=.018+.034*VfxInferno.rnd(k+6);
                flame(pos,dir.mul(out).sub(fx.axis.mul(kick)).add(0,lift,0));
            }
        }
    }

    double update(double now,V fallback){
        read(now);
        double age=action>=0?action:max(0,now-.349);
        double cue=min(1.25,duration*.42);
        boolean separate=special!=null && (mouth==null || special.sub(mouth).len()>.075);
        V origin=separate?special:mouth!=null?mouth:head;
        boolean pair=!separate && upper!=null && lower!=null && mouth!=null;
        double gap=0;
        if(pair){
            // Distance between the two front teeth relative to the hinge-to-tip length.
            double reach=upper.sub(mouth).len();
            pair=reach>.025;
            if(pair){
                gap=upper.sub(lower).len()/reach;
                low=min(low,gap);
                high=max(high,gap);
                if(gap>2.4)pair=false;
                else origin=upper.add(lower).mul(.5);
            }
        }
        if(release<0 && origin!=null && !(jawDriven && pair && gap<peak*.66)){
            root=origin;
            inlet=pair?mouth:null;
        }
        if(root==null)root=fallback;
        if(launch<0){
            boolean opened=pair && gap>.48 && gap-low>.20;
            // Static jaw markers and models without a hinged jaw use the action cue.
            boolean ready=opened && age>=cue*.54 || age>=cue && (!pair || gap>.55)
                || age>=cue+.14 && pair && high-low<.025 && gap>.24;
            if(!ready){
                if(now>2.40)finished=true;
                // Only small inward sparks while waiting. No flame or impact.
                return origin==null?-1:.45*VfxInferno.sat((age-cue+.46)/.46);
            }
            launch=now;
            jawDriven=opened;
        }
        peak=max(peak,gap);
        double elapsed=now-launch;
        if(release<0 && (elapsed>=1.05 || now>=3.02 ||
                (jawDriven && pair && gap<peak*.66) ||
                (age>duration*.76 && elapsed>.32)))release=now;
        // A quarter-second flight, then the local 2+2 frame impact. The tail
        // disconnects when the jaw closes, keeping the last open-mouth origin.
        if(elapsed<.25)return .68+elapsed*(1.19-.68)/.25;
        if(elapsed<.35)return 1.19+elapsed-.25;
        double sustain=1.29+(elapsed-.35)*2.35;
        if(release<0)return sustain;
        double cut=max(release,launch+.35);
        return 3.18+(now-cut)*1.25;
    }
}
